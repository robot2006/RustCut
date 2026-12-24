use crate::state::ProcessProgress;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

/// Spawn an FFmpeg command in a background thread, parsing progress from stderr.
///
/// The `total_duration` is the input file's duration in seconds (for percentage calc).
/// Progress updates are written to the shared `ProcessProgress` via the Arc<Mutex<>>.
pub fn spawn_process(
    mut cmd: Command,
    progress: Arc<Mutex<ProcessProgress>>,
    total_duration: f64,
) {
    // Configure the process for progress capture
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());
    cmd.stdin(Stdio::null());

    // Hide the console window on Windows
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    // Reset progress
    if let Ok(mut p) = progress.lock() {
        p.reset();
        p.running = true;
    }

    thread::spawn(move || {
        let result = cmd.spawn();

        match result {
            Ok(mut child) => {
                // FFmpeg writes progress lines ending with \r (not \n) when
                // stderr is piped, so BufRead::lines() never yields until EOF
                // (that's why the bar jumped 0 -> 100%). Read raw bytes and
                // split on both \r and \n.
                if let Some(stderr) = child.stderr.take() {
                    let mut reader = stderr;
                    let mut buf = vec![0u8; 8192];
                    let mut pending = String::new();
                    loop {
                        // Cancel requested from UI?
                        if let Ok(p) = progress.lock() {
                            if p.cancel_requested {
                                break;
                            }
                        }
                        let n = match reader.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => n,
                            Err(_) => break,
                        };
                        let chunk = String::from_utf8_lossy(&buf[..n]);
                        pending.push_str(&chunk);
                        // Split on \r and \n, keep remainder
                        let bytes = pending.as_bytes();
                        let mut line_start = 0usize;
                        for (i, &b) in bytes.iter().enumerate() {
                            if b == b'\r' || b == b'\n' {
                                if i > line_start {
                                    let line = &pending[line_start..i];
                                    parse_progress_line(line, total_duration, &progress);
                                }
                                line_start = i + 1;
                            }
                        }
                        if line_start > 0 {
                            pending = pending[line_start..].to_string();
                        }
                        // Guard against unbounded growth (long non-progress line)
                        if pending.len() > 8192 {
                            parse_progress_line(&pending, total_duration, &progress);
                            pending.clear();
                        }
                    }
                    if !pending.trim().is_empty() {
                        parse_progress_line(&pending, total_duration, &progress);
                    }
                }

                // If cancel was requested, kill the child.
                let cancelled = progress.lock().map(|p| p.cancel_requested).unwrap_or(false);
                if cancelled {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Ok(mut p) = progress.lock() {
                        p.running = false;
                        p.finished = true;
                        p.success = false;
                        p.error_msg = "Cancelled by user".to_string();
                        p.cancel_requested = false;
                    }
                    return;
                }

                // Wait for the process to finish
                match child.wait() {
                    Ok(status) => {
                        if let Ok(mut p) = progress.lock() {
                            p.running = false;
                            p.finished = true;
                            p.success = status.success();
                            if status.success() {
                                p.percent = 100.0;
                            } else {
                                p.error_msg = format!("Exit code: {:?}", status.code());
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut p) = progress.lock() {
                            p.running = false;
                            p.finished = true;
                            p.success = false;
                            p.error_msg = format!("Wait error: {}", e);
                        }
                    }
                }
            }
            Err(e) => {
                if let Ok(mut p) = progress.lock() {
                    p.running = false;
                    p.finished = true;
                    p.success = false;
                    p.error_msg = format!("Spawn error: {}", e);
                }
            }
        }
    });
}

/// Parse a single line of FFmpeg stderr output for progress data.
///
/// FFmpeg progress lines look like:
/// `frame=  120 fps= 60 q=28.0 size=    1024kB time=00:00:05.00 bitrate= 1677.7kbits/s speed=2.50x`
fn parse_progress_line(line: &str, total_duration: f64, progress: &Arc<Mutex<ProcessProgress>>) {
    // Only parse lines that contain "time=" (progress lines)
    if !line.contains("time=") {
        return;
    }

    let mut frame: Option<u64> = None;
    let mut fps: Option<f32> = None;
    let mut time_secs: Option<f64> = None;
    let mut speed: Option<String> = None;

    // Parse key=value pairs
    for part in line.split_whitespace() {
        if let Some(val) = part.strip_prefix("frame=") {
            frame = val.trim().parse().ok();
        } else if let Some(val) = part.strip_prefix("fps=") {
            fps = val.trim().parse().ok();
        } else if let Some(val) = part.strip_prefix("time=") {
            time_secs = Some(parse_time(val.trim()));
        } else if let Some(val) = part.strip_prefix("speed=") {
            speed = Some(val.trim().to_string());
        }
    }

    // Also try splitting by = for items like "frame=  120"
    // FFmpeg sometimes uses multiple spaces, so let's also try a regex-free approach
    if frame.is_none() || time_secs.is_none() {
        for segment in line.split('=') {
            let segment = segment.trim();
            // Check end of previous key
            if segment.ends_with("frame") {
                // next segment has the value
            }
        }
        // Fallback: split by known keys
        if let Some(idx) = line.find("frame=") {
            let after = &line[idx + 6..];
            let val_str: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == ' ').collect();
            if frame.is_none() {
                frame = val_str.trim().parse().ok();
            }
        }
        if let Some(idx) = line.find("fps=") {
            let after = &line[idx + 4..];
            let val_str: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ' ').collect();
            if fps.is_none() {
                fps = val_str.trim().parse().ok();
            }
        }
        if let Some(idx) = line.find("time=") {
            let after = &line[idx + 5..];
            let val_str: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == ':' || *c == '.' || *c == '-').collect();
            if time_secs.is_none() {
                time_secs = Some(parse_time(val_str.trim()));
            }
        }
        if let Some(idx) = line.find("speed=") {
            let after = &line[idx + 6..];
            let val_str: String = after.chars().take_while(|c| !c.is_whitespace()).collect();
            if speed.is_none() {
                speed = Some(val_str.trim().to_string());
            }
        }
    }

    // Update progress
    if let Ok(mut p) = progress.lock() {
        if let Some(f) = frame {
            p.current_frame = f;
        }
        if let Some(f) = fps {
            p.fps = f;
        }
        if let Some(s) = speed {
            p.speed = s;
        }
        if let Some(t) = time_secs {
            if total_duration > 0.0 && t >= 0.0 {
                p.percent = ((t / total_duration) * 100.0).min(99.9) as f32;

                // Calculate ETA
                if let Some(speed_val) = parse_speed(&p.speed) {
                    if speed_val > 0.0 {
                        let remaining = (total_duration - t) / speed_val;
                        p.eta = format_duration(remaining);
                    }
                }
            }
        }
    }
}

/// Parse FFmpeg time format "HH:MM:SS.ms" into seconds.
fn parse_time(time_str: &str) -> f64 {
    let parts: Vec<&str> = time_str.split(':').collect();
    if parts.len() == 3 {
        let hours: f64 = parts[0].parse().unwrap_or(0.0);
        let minutes: f64 = parts[1].parse().unwrap_or(0.0);
        let seconds: f64 = parts[2].parse().unwrap_or(0.0);
        hours * 3600.0 + minutes * 60.0 + seconds
    } else {
        time_str.parse().unwrap_or(0.0)
    }
}

/// Parse FFmpeg speed like "2.50x" into a float.
fn parse_speed(speed_str: &str) -> Option<f64> {
    speed_str
        .trim_end_matches('x')
        .trim()
        .parse::<f64>()
        .ok()
}

/// Format seconds into "MM:SS" or "HH:MM:SS".
fn format_duration(secs: f64) -> String {
    if secs < 0.0 || secs.is_nan() || secs.is_infinite() {
        return "---".to_string();
    }
    let total = secs as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}
