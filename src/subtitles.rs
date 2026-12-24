use crate::state::SubtitleEntry;
use std::path::{Path, PathBuf};

/// Parse SRT/VTT timestamp. Accepts "HH:MM:SS,mmm" / "HH:MM:SS.mmm" and also
/// the WebVTT-style 2-part "MM:SS.mmm" (common in short .vtt files).
pub fn parse_timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let sec: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let sec: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + sec)
        }
        _ => None,
    }
}

pub fn format_timestamp(secs: f64) -> String {
    let s = secs.max(0.0);
    let ms = ((s.fract() * 1000.0).round() as u64).min(999);
    let total = s.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let sec = total % 60;
    format!("{:02}:{:02}:{:02},{:03}", h, m, sec, ms)
}

/// Minimal SRT parser: splits on blank lines, expects index + " --> " line.
/// Falls back to an ASS/SSA "Dialogue:" parser when the alias looks like
/// Advanced SubStation (which has no "-->" timing lines).
pub fn parse_srt(path: &Path) -> Vec<SubtitleEntry> {
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    // Handle BOM + CRLF
    let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if content.lines().any(|l| l.trim_start().starts_with("Dialogue:")) {
        return parse_ass_content(&content);
    }
    let mut out = Vec::new();
    for block in content.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        if lines.len() < 2 {
            continue;
        }
        // Find the timing line (usually lines[1], but be tolerant)
        let mut timing_idx = None;
        for (i, l) in lines.iter().enumerate() {
            if l.contains("-->") {
                timing_idx = Some(i);
                break;
            }
        }
        let Some(ti) = timing_idx else { continue };
        let timing = lines[ti];
        let parts: Vec<&str> = timing.split("-->").collect();
        if parts.len() != 2 {
            continue;
        }
        let (Some(a), Some(b)) = (parse_timestamp(parts[0]), parse_timestamp(parts[1].split_whitespace().next().unwrap_or(""))) else {
            continue;
        };
        let text = lines[ti + 1..].join("\n").trim().to_string();
        if text.is_empty() {
            continue;
        }
        out.push(SubtitleEntry { start_sec: a, end_sec: b.max(a + 0.1), text });
    }
    out.sort_by(|a, b| a.start_sec.partial_cmp(&b.start_sec).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Parse ASS/SSA "Dialogue:" lines:
/// ASS:  Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text
/// SSA:  Marked,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text
/// The Text field may contain commas, so everything from field 10 on is text.
/// Override tags {\...} are stripped; the Assy \N / \n become real newlines.
fn parse_ass_content(content: &str) -> Vec<SubtitleEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let Some(l) = line.strip_prefix("Dialogue:") else { continue };
        let parts: Vec<&str> = l.split(',').collect();
        if parts.len() < 10 {
            continue;
        }
        // ASS and SSA both put Start at index 1, End at index 2, Text at 10+.
        let Some(start) = parse_timestamp(parts[1]) else { continue };
        let Some(end) = parse_timestamp(parts[2]) else { continue };
        let raw = parts[9..].join(",");
        // Strip {\override} blocks and map hard breaks.
        let mut text = String::new();
        let mut in_tag = false;
        for ch in raw.chars() {
            match ch {
                '{' => { in_tag = true; }
                '}' => { in_tag = false; }
                _ if in_tag => {}
                _ => text.push(ch),
            }
        }
        let text = text
            .replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " ")
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        out.push(SubtitleEntry { start_sec: start, end_sec: end.max(start + 0.1), text });
    }
    out.sort_by(|a, b| a.start_sec.partial_cmp(&b.start_sec).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Active subtitle at video position + user offset.
pub fn current_subtitle<'a>(entries: &'a [SubtitleEntry], pos_sec: f64, offset_sec: f64) -> Option<&'a SubtitleEntry> {
    let t = pos_sec + offset_sec;
    entries.iter().find(|e| t >= e.start_sec && t <= e.end_sec)
}

/// Write a shifted copy of entries (for burn-in with offset).
pub fn write_shifted_srt(entries: &[SubtitleEntry], offset_sec: f64, out_path: &Path) -> std::io::Result<()> {
    let mut s = String::new();
    for (i, e) in entries.iter().enumerate() {
        let a = (e.start_sec + offset_sec).max(0.0);
        let b = (e.end_sec + offset_sec).max(a + 0.1);
        s.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, format_timestamp(a), format_timestamp(b), e.text));
    }
    std::fs::write(out_path, s)
}

pub fn shifted_temp_path() -> PathBuf {
    let mut dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
    dir.push("RustCut");
    let _ = std::fs::create_dir_all(&dir);
    dir.push("subs_shifted.srt");
    dir
}

// ── Unit tests (run with: cargo test) ──────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TEST_VTT: &str = "WEBVTT\n\n1\n00:00.500 --> 00:04.000\nEz a VTT els\u{151}sora\n\n2\n00:05.000 --> 00:09.500 position:50%\nM\u{00e9}g egy sor\n\n3\n00:11:00.000 --> 00:11:12.000\nHarmadik sor t\u{00e1}gabb form\u{00e1}tummal\n\n";

    #[test]
    fn vtt_two_part_timestamps() {
        assert!((parse_timestamp("00:00.500").unwrap() - 0.5).abs() < 1e-6);
        assert!((parse_timestamp("01:05.250").unwrap() - 65.25).abs() < 1e-6);
        assert!((parse_timestamp("01:05:03,120").unwrap() - 3903.12).abs() < 1e-6);
    }

    #[test]
    fn webvtt_hash_lines() {
        // Cue settings after the end time must not break the end parsing.
        let entries = parse_srt(&tmp_vtt_file());
        assert_eq!(entries.len(), 3);
        assert!((entries[0].start_sec - 0.5).abs() < 1e-6);
        assert!((entries[0].end_sec - 4.0).abs() < 1e-6);
        assert!((entries[2].start_sec - 660.0).abs() < 1e-6); // 00:11:00
        assert_eq!(entries[1].text, "M\u{00e9}g egy sor"); // " position:50%" must be dropped
        // WEBVTT header line must be skipped cleanly.
        assert!(!entries.iter().any(|e| e.text.contains("WEBVTT")));
    }

    #[test]
    fn burn_srt_is_normalized() {
        let entries = parse_srt(&tmp_vtt_file());
        let out = burn_srt_path(&entries, 0.0).expect("burn_srt_path should work");
        let content = std::fs::read_to_string(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        // Restarting numbering and normalized "HH:MM:SS,mmm" times, none empty.
        assert!(content.starts_with("1\n00:00:00,500 --> 00:00:04,000\n"));
        assert!(content.contains("00:11:00,000 --> 00:11:12,000"));
        assert!(!content.contains("WEBVTT"));
    }

    #[test]
    fn ass_dialogue_parsing() {
        let content = "[Script Info]\nFormat: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:05.00,Default,,0,0,0,,{\\i1}Els\\NASS sor{\\i0}, marad, commas ok\nDialogue: 0,0:00:06.00,0:00:08.50,Default,,0,0,0,,M\u{00e1}sodik ASS sor\n";
        let p = std::env::temp_dir().join("rustcut_parse_test.ass");
        std::fs::write(&p, content).unwrap();
        let entries = parse_srt(&p);
        assert_eq!(entries.len(), 2);
        assert!((entries[0].start_sec - 1.0).abs() < 1e-6);
        assert!((entries[0].end_sec - 5.0).abs() < 1e-6);
        assert_eq!(entries[0].text, "Els\nASS sor, marad, commas ok");
        assert_eq!(entries[1].text, "Második ASS sor");
    }

    fn tmp_vtt_file() -> PathBuf {
        let p = std::env::temp_dir().join("rustcut_parse_test.vtt");
        std::fs::write(&p, TEST_VTT).unwrap();
        p
    }
}

/// Path the burn should read: a normalized temp SRT built from the parsed
/// entries (offset applied). This makes non-SRT sources (.vtt, hybrid files)
/// deterministic — ffmpeg's libass gets a clean SRT every time — and keeps
/// preview == output. Returns None when there is nothing parsed.
pub fn burn_srt_path(entries: &[SubtitleEntry], offset_sec: f64) -> std::io::Result<PathBuf> {
    if entries.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "no entries"));
    }
    let tmp = shifted_temp_path();
    write_shifted_srt(entries, offset_sec, &tmp)?;
    Ok(tmp)
}
