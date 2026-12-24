use crate::state::*;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

// ═══════════════════════════════════════════════════════════════════════════
// Helpers
// ═══════════════════════════════════════════════════════════════════════════

pub fn get_auto_output_path(input: &Path, out_dir: Option<&Path>, ext: &str) -> PathBuf {
    let dir = out_dir.unwrap_or_else(|| input.parent().unwrap());
    let stem = input.file_stem().unwrap().to_string_lossy();
    let ext_dot = if ext.starts_with('.') {
        ext.to_string()
    } else {
        format!(".{ext}")
    };

    // Always derive an "_edited" name and never reuse the source filename: even
    // if the user picked an output folder, `video.mp4` → `video_edited.mp4`,
    // and if that exists → `video_edited_2.mp4`, `video_edited_3.mp4`, ...
    let mut out = dir.join(format!("{stem}_edited{ext_dot}"));
    let mut counter = 2;
    while out.exists() {
        out = dir.join(format!("{stem}_edited_{counter}{ext_dot}"));
        counter += 1;
    }
    out
}

// ═══════════════════════════════════════════════════════════════════════════
// Media Probe
// ═══════════════════════════════════════════════════════════════════════════

/// Probe a media file using ffprobe (single JSON call) and populate AppState fields.
pub fn probe_input(state: &mut AppState) {
    let path = match state.input_paths.get(state.current_input_index) {
        Some(p) => p.clone(),
        None => return,
    };

    // File size
    state.input_size_mb = std::fs::metadata(&path)
        .map(|m| m.len() as f64 / 1_048_576.0)
        .unwrap_or(0.0);

    let ffprobe = state.get_ffprobe_path();

    // Single JSON probe: format + streams (replaces 4 separate ffprobe calls)
    let mut cmd = Command::new(&ffprobe);
    cmd.args(["-v", "error", "-show_format", "-show_streams", "-of", "json"])
        .arg(&path);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let Ok(out) = cmd.output() else { return };
    let Ok(json): Result<serde_json::Value, _> = serde_json::from_slice(&out.stdout) else { return };

    // format: duration + bit_rate
    if let Some(fmt) = json.get("format") {
        if let Some(d) = fmt.get("duration").and_then(|v| v.as_str()).and_then(|s| s.parse::<f64>().ok()) {
            state.input_duration_sec = d;
            state.probe_success = true;
        } else if let Some(d) = fmt.get("duration").and_then(|v| v.as_f64()) {
            state.input_duration_sec = d;
            state.probe_success = true;
        }
        if let Some(br) = fmt.get("bit_rate").and_then(|v| v.as_str()).and_then(|s| s.parse::<f64>().ok()) {
            state.input_bitrate_kbps = (br / 1000.0) as u32;
        }
    }

    state.has_audio_stream = false;
    state.has_video_stream = false;
    state.audio_bitrate_kbps_detected = 192;
    state.input_codec = String::new();
    state.input_resolution = String::new();
    state.input_width = 0;
    state.input_height = 0;

    if let Some(streams) = json.get("streams").and_then(|v| v.as_array()) {
        // Does the file carry real audio? Needed for the cover-art heuristic below.
        let file_has_audio = streams.iter().any(|s| {
            s.get("codec_type").and_then(|v| v.as_str()) == Some("audio")
        });
        for s in streams {
            let codec_type = s.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
            if codec_type == "video" && !state.has_video_stream {
                let codec = s.get("codec_name").and_then(|v| v.as_str()).unwrap_or("");
                // Embedded cover art (mp3 APIC etc.) probes as a "video" stream
                // (mjpeg 1000×1000…). It is NOT playable video: the preview
                // hits instant EOF on its single frame and kills audio too.
                let attached = s.get("disposition")
                    .and_then(|d| d.get("attached_pic"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) == 1;
                let nb_frames = s.get("nb_frames").and_then(|v| v.as_str()).unwrap_or("");
                let image_codec = matches!(codec, "mjpeg" | "png" | "bmp" | "gif" | "webp");
                if attached || (image_codec && file_has_audio && nb_frames == "1") {
                    continue; // cover art — skip, not real video
                }
                state.has_video_stream = true;
                state.input_codec = codec.to_string();
                let w = s.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let h = s.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                state.input_width = w;
                state.input_height = h;
                if w > 0 && h > 0 {
                    state.input_resolution = format!("{}×{}", w, h);
                }
            } else if codec_type == "audio" && !state.has_audio_stream {
                state.has_audio_stream = true;
                if let Some(br) = s.get("bit_rate").and_then(|v| v.as_str()).and_then(|s| s.parse::<f64>().ok()) {
                    state.audio_bitrate_kbps_detected = (br / 1000.0) as u32;
                }
            }
        }
    }
}

/// Probe a single audio file duration (for replace-audio lane sizing).
pub fn probe_audio_duration(state: &AppState, path: &Path) -> f64 {
    let mut cmd = Command::new(state.get_ffprobe_path());
    cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    cmd.output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
        .unwrap_or(0.0)
}

// ═══════════════════════════════════════════════════════════════════════════
// Video Filter Chain Builder
// ═══════════════════════════════════════════════════════════════════════════

fn build_video_filters(state: &AppState) -> Vec<String> {
    let mut filters = Vec::new();

    // Scale (resolution)
    if let Some(scale) = state.resolution.to_scale_filter() {
        filters.push(format!("scale={}", scale));
    }

    // Aspect ratio (setdar)
    if let Some(dar) = state.aspect_ratio.to_dar_arg() {
        filters.push(format!("setdar={}", dar));
    }

    filters
}

/// Escape a path for an ffmpeg filter argument (Windows drive colon, slashes).
pub fn escape_filter_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").replace(':', "\\:")
}

/// The `subtitles` filter fragment using the AppState style (size, margins,
/// box toggle, opacity) so burn output and preview are identical.
pub fn subtitle_filter(state: &AppState, sub_path: &Path) -> String {
    let escaped = escape_filter_path(sub_path);
    format!(
        "subtitles='{}':force_style='{}'",
        escaped,
        state.subtitle_force_style()
    )
}

fn build_video_filters_with_subs(state: &AppState, sub_path: &Path) -> Vec<String> {
    let mut filters = build_video_filters(state);
    filters.push(subtitle_filter(state, sub_path));
    filters
}

// ═══════════════════════════════════════════════════════════════════════════
// Command Builders
// ═══════════════════════════════════════════════════════════════════════════

/// Central video encoder selection — honors GPU choice everywhere.
/// VP9 has no NVENC/AMF path in stock ffmpeg, so it always falls back to CPU.
pub fn encoder_name(state: &AppState) -> &'static str {
    match (state.hw_mode, state.codec) {
        (_, Codec::VP9) => "libvpx-vp9",
        (HardwareMode::Cpu, Codec::H264) => "libx264",
        (HardwareMode::Cpu, Codec::H265) => "libx265",
        (HardwareMode::NvidiaGpu, Codec::H264) => "h264_nvenc",
        (HardwareMode::NvidiaGpu, Codec::H265) => "hevc_nvenc",
        (HardwareMode::AmdGpu, Codec::H264) => "h264_amf",
        (HardwareMode::AmdGpu, Codec::H265) => "hevc_amf",
    }
}

pub fn is_gpu_active(state: &AppState) -> bool {
    state.hw_mode != HardwareMode::Cpu && state.codec != Codec::VP9
}

/// Full-GPU decode? NVIDIA + h264/hevc input can decode on GPU (NVDEC) via
/// `-hwaccel cuda`, so decode + scale + encode all stay on the card.
/// Otherwise decode/scale run on CPU even when NVENC encodes (high CPU %).
pub fn use_cuda_decode(state: &AppState) -> bool {
    state.hw_mode == HardwareMode::NvidiaGpu
        && state.codec != Codec::VP9
        && (state.input_codec == "h264" || state.input_codec == "hevc")
}

/// Push `-hwaccel cuda` input options. MUST come before the first `-i`.
pub fn push_cuda_hwaccel(cmd: &mut Command) {
    cmd.arg("-hwaccel").arg("cuda").arg("-hwaccel_output_format").arg("cuda");
}

/// Time-shift fragment for replacement audio (signed offset, ms-precise).
/// Positive = delay the start (gap at the beginning); negative = skip into
/// the file (video@0 ↔ audio@|offset|). Sample-accurate via adelay/atrim.
pub fn replace_shift_filter(offset_sec: f64) -> String {
    if offset_sec >= 0.0 {
        let ms = (offset_sec * 1000.0).round() as i64;
        format!("adelay={ms}|{ms}")
    } else {
        format!("atrim=start={:.3},asetpts=PTS-STARTPTS", -offset_sec)
    }
}

/// Apply encoder + GPU-tuned preset args. Must be called after inputs, before output.
/// `cuda_frames`: decoded frames stay on GPU → skip `-pix_fmt` (it would force
/// a download back to CPU).
pub fn apply_video_encoder(cmd: &mut Command, state: &AppState, cuda_frames: bool) {
    let enc = encoder_name(state);
    cmd.arg("-c:v").arg(enc);
    match enc {
        "h264_nvenc" | "hevc_nvenc" => {
            // p4 = balanced (p1 fastest … p7 slowest/best).
            cmd.arg("-preset").arg("p4").arg("-tune").arg("hq");
        }
        "h264_amf" | "hevc_amf" => {
            cmd.arg("-quality").arg("balanced");
        }
        "libx264" | "libx265" => {
            cmd.arg("-preset").arg("medium");
        }
        _ => {}
    }
    if !cuda_frames {
        cmd.arg("-pix_fmt").arg("yuv420p");
    }
}

/// Apply the Convert-tab bitrate/quality settings to any re-encoding command
/// (video part only). Used by both the Convert and the Subtitle-burn paths so
/// preset + burn share one quality selection.
pub fn apply_bitrate_mode(cmd: &mut Command, state: &AppState, match_input_floor: u32) {
    if state.codec == Codec::VP9 {
        cmd.arg("-crf").arg("30").arg("-b:v").arg("0");
    } else {
        match state.quality_mode {
            QualityMode::MatchInput => {
                cmd.arg("-b:v").arg(format!("{}k", state.input_bitrate_kbps.max(match_input_floor)));
            }
            QualityMode::CustomBitrate => {
                cmd.arg("-b:v").arg(format!("{}k", state.video_bitrate_kbps));
            }
            QualityMode::TargetFileSize => {
                cmd.arg("-b:v").arg(format!("{}k", state.calculate_target_bitrate()));
            }
        }
    }
}

/// Build the standard video conversion command.
/// Audio-only input (mp3…) has no video track: plain conversion is refused
/// (None → "incomplete" status) unless a cover image is set, in which case a
/// still-image MP4 is built instead.
pub fn cmd_convert(state: &AppState) -> Option<Command> {
    if !state.has_video_stream && state.has_audio_stream {
        return cmd_cover_video(state);
    }
    let input = state.input_paths.get(state.current_input_index)?;
    let ext = if state.container == "webm" { "webm" } else { "mp4" };
    let output = get_auto_output_path(input, state.output_path_convert.as_deref(), ext);

    // Subtitle burn-in forces the CPU-side libass filter: CUDA frames would
    // still transfer automatically, but the GPU scale path (scale_cuda) must
    // be disabled, so the whole run drops to plain decode + CPU filters.
    let burning = state.subtitle_burn_in_convert && state.subtitle_path.is_some();
    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y").arg("-hide_banner").arg("-nostdin");
    // Full-GPU path: NVDEC decode keeps frames on the card.
    let cuda = use_cuda_decode(state) && !burning;
    if cuda {
        push_cuda_hwaccel(&mut cmd);
    }
    cmd.arg("-i").arg(input);

    // Audio replacement: CapCut-style offset + volume + mix.
    // Uses adelay (ms, sample-accurate) so 0.05 s precision dragging works.
    let replacing = state.audio_mode == AudioMode::Replace && state.replace_audio_path.is_some();
    if replacing {
        let a = state.replace_audio_path.as_ref().unwrap();
        cmd.arg("-i").arg(a);
    }

    apply_video_encoder(&mut cmd, state, cuda);

    // Bitrate / Quality (shared with the subtitle-burn path)
    apply_bitrate_mode(&mut cmd, state, 0);

    // FPS
    if let Some(fps) = state.framerate.to_value() {
        cmd.arg("-r").arg(format!("{}", fps));
    }

    // Video filters (scale, aspect, optional subtitle burn). On the CUDA path
    // scaling stays on the GPU via scale_cuda; a plain scale= would drag
    // frames back to CPU.
    let mut filters = build_video_filters(state);
    if burning {
        let sub = state.subtitle_path.as_ref().unwrap().clone();
        filters.push(subtitle_filter(state, &sub));
    }
    if cuda {
        filters = filters
            .into_iter()
            .map(|f| match f.strip_prefix("scale=") {
                Some(rest) => format!("scale_cuda={rest}"),
                None => f,
            })
            .collect();
    }
    if !filters.is_empty() {
        cmd.arg("-vf").arg(filters.join(","));
    }

    // Audio
    if replacing {
        let vol = state.replace_audio_volume.clamp(0.0, 2.0);
        let shift = replace_shift_filter(state.replace_audio_offset_sec);
        if state.replace_audio_mix && state.has_audio_stream {
            // Mix original + new (shifted) audio.
            let fc = format!(
                "[0:a]volume=1.0[a0];[1:a]{shift},volume={vol}[a1];[a0][a1]amix=inputs=2:duration=longest:dropout_transition=0[aout]"
            );
            cmd.arg("-filter_complex").arg(fc)
                .arg("-map").arg("0:v").arg("-map").arg("[aout]")
                .arg("-c:a").arg("aac")
                .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                .arg("-shortest");
        } else {
            // Pure replace: new audio shifted to offset, padded to video length.
            let fc = format!(
                "[1:a]{shift},volume={vol},apad[aout]"
            );
            cmd.arg("-filter_complex").arg(fc)
                .arg("-map").arg("0:v").arg("-map").arg("[aout]")
                .arg("-c:a").arg("aac")
                .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                .arg("-shortest");
        }
    } else {
        match state.audio_mode {
            AudioMode::Remove => { cmd.arg("-an"); }
            AudioMode::Copy   => { cmd.arg("-c:a").arg("copy"); }
            AudioMode::Replace => { return None; } // no file picked -> incomplete
            AudioMode::Opus   => {
                cmd.arg("-c:a").arg("libopus")
                    .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                    .arg("-ac").arg(state.audio_channels.to_channel_count().to_string());
            }
            _ => {
                cmd.arg("-c:a").arg("aac")
                    .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                    .arg("-ac").arg(state.audio_channels.to_channel_count().to_string());
            }
        }
    }

    cmd.arg(output);
    Some(cmd)
}

/// Build MP3 + cover image → MP4 (still-image slideshow for the audio length).
/// Returns None when no cover image is set — the UI then shows "incomplete".
pub fn cmd_cover_video(state: &AppState) -> Option<Command> {
    let input = state.input_paths.get(state.current_input_index)?;
    let cover = state.cover_image_path.as_ref()?;
    if !cover.is_file() {
        return None;
    }
    let output = get_auto_output_path(input, state.output_path_convert.as_deref(), "mp4");

    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y").arg("-hide_banner").arg("-nostdin");
    cmd.arg("-loop").arg("1").arg("-i").arg(cover);
    cmd.arg("-i").arg(input);
    // Image-loop input is CPU-decoded (single picture — negligible cost).
    let silent = state.audio_mode == AudioMode::Remove;
    if silent {
        cmd.arg("-map").arg("0:v").arg("-an");
    } else {
        cmd.arg("-map").arg("0:v").arg("-map").arg("1:a");
    }

    apply_video_encoder(&mut cmd, state, false);

    // Bitrate (same logic as convert; a still image needs very little).
    if state.codec == Codec::VP9 {
        cmd.arg("-crf").arg("30").arg("-b:v").arg("0");
    } else {
        match state.quality_mode {
            QualityMode::MatchInput => {
                cmd.arg("-b:v").arg(format!("{}k", state.input_bitrate_kbps.max(800)));
            }
            QualityMode::CustomBitrate => {
                cmd.arg("-b:v").arg(format!("{}k", state.video_bitrate_kbps));
            }
            QualityMode::TargetFileSize => {
                cmd.arg("-b:v").arg(format!("{}k", state.calculate_target_bitrate()));
            }
        }
    }

    if let Some(fps) = state.framerate.to_value() {
        cmd.arg("-r").arg(format!("{}", fps));
    }

    // Resolution/aspect settings also apply to the cover image.
    let filters = build_video_filters(state);
    if !filters.is_empty() {
        cmd.arg("-vf").arg(filters.join(","));
    }

    if !silent {
        cmd.arg("-c:a").arg("aac")
            .arg("-b:a").arg(format!("{}k", cover_audio_bitrate(state)))
            .arg("-ac").arg(state.audio_channels.to_channel_count().to_string());
    }
    cmd.arg("-shortest")
        .arg("-movflags").arg("+faststart")
        .arg(output);
    Some(cmd)
}

/// Audio bitrate for the cover slideshow: MatchInput keeps the source rate
/// (320k stays 320k), otherwise the slider value.
fn cover_audio_bitrate(state: &AppState) -> u32 {
    match state.quality_mode {
        QualityMode::CustomBitrate => state.audio_bitrate_kbps,
        _ => state.audio_bitrate_kbps_detected.max(64),
    }
}

/// Build the file splitting command.
pub fn cmd_split(state: &AppState) -> Option<Command> {
    let input = state.input_paths.get(state.current_input_index)?;
    let out_dir = state.output_dir_split.as_deref().unwrap_or_else(|| input.parent().unwrap());

    if state.input_size_mb <= 0.0 || state.input_duration_sec <= 0.0 {
        return None;
    }

    let stem = input.file_stem().unwrap().to_string_lossy();
    let dur = (state.split_chunk_size_mb / state.input_size_mb) * state.input_duration_sec;
    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y")
        .arg("-i").arg(input)
        .arg("-c").arg("copy")
        .arg("-f").arg("segment")
        .arg("-segment_time").arg(format!("{:.2}", dur))
        .arg("-reset_timestamps").arg("1")
        .arg(out_dir.join(format!("{}_part_%03d.mp4", stem)));
    Some(cmd)
}

/// Build the audio extraction command.
pub fn cmd_extract_audio(state: &AppState) -> Option<Command> {
    let input = state.input_paths.get(state.current_input_index)?;
    let output = get_auto_output_path(input, state.output_path_mp3.as_deref(), "mp3");
    
    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y").arg("-i").arg(input)
        .arg("-vn")
        .arg("-c:a").arg("libmp3lame");

    if state.extract_mode == ExtractMode::SameAsSource && state.probe_success {
        cmd.arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps_detected));
    } else {
        cmd.arg("-q:a").arg(state.mp3_quality.to_string());
    }

    cmd.arg(output);
    Some(cmd)
}


// ═══════════════════════════════════════════════════════════════════════════
// Delete ranges (multi-segment cut)
// ═══════════════════════════════════════════════════════════════════════════

/// Clamp + drop empties + sort + merge overlapping ranges.
pub fn normalize_range_list(rs: Vec<(f64, f64)>, dur: f64) -> Vec<(f64, f64)> {
    let mut rs: Vec<(f64, f64)> = rs
        .into_iter()
        .filter_map(|(a, b)| {
            let s = a.clamp(0.0, dur);
            let e = b.clamp(0.0, dur);
            if e - s >= 0.05 {
                Some((s, e))
            } else {
                None
            }
        })
        .collect();
    rs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(Ordering::Equal));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (s, e) in rs {
        if let Some(last) = out.last_mut() {
            if s <= last.1 + 0.05 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        out.push((s, e));
    }
    out
}

/// Delete ranges for export: the committed list, or current A-B as fallback.
pub fn cut_export_ranges(state: &AppState) -> Vec<(f64, f64)> {
    let dur = state.input_duration_sec.max(0.0);
    let rs = if state.cut_delete_ranges.is_empty() {
        vec![(state.cut_in_sec, state.cut_out_sec)]
    } else {
        state.cut_delete_ranges.clone()
    };
    normalize_range_list(rs, dur)
}

/// Kept parts = complement of the delete ranges within [0, duration].
pub fn cut_keep_parts(state: &AppState) -> Vec<(f64, f64)> {
    let dur = state.input_duration_sec;
    let mut parts = Vec::new();
    let mut cur = 0.0;
    for (s, e) in cut_export_ranges(state) {
        if s - cur >= 0.05 {
            parts.push((cur, s));
        }
        cur = e.max(cur);
    }
    if dur - cur >= 0.05 {
        parts.push((cur, dur));
    }
    parts
}

// ═══════════════════════════════════════════════════════════════════════════
// Audio waveform cache (for the Cut-tab audio lane)
// ═══════════════════════════════════════════════════════════════════════════

/// Cache path of the waveform PNG for an audio source.
pub fn wave_png_path(src: &Path) -> PathBuf {
    let mut dir = crate::state::get_tool_dir();
    dir.push(format!("wave_{:016x}.png", crate::preview::path_hash(src)));
    dir
}

/// Spawn waveform generation once (showwavespic). The tab uploads the texture.
pub fn ensure_audio_wave(state: &mut AppState) {
    let Some(src) = state.audio_wave_for.clone() else {
        return;
    };
    if state.audio_wave_tex.is_some() || state.audio_wave_loading {
        return;
    }
    let png = wave_png_path(&src);
    if png.exists() {
        state.audio_wave_png = Some(png);
        return;
    }
    state.audio_wave_loading = true;
    state.audio_wave_png = Some(png.clone());
    let ffmpeg = state.get_ffmpeg_path();
    thread::spawn(move || {
        let mut cmd = Command::new(&ffmpeg);
        // Downmix to mono 8 kHz before the pic: the wave needs shape, not
        // fidelity, and this keeps filter/render cost trivial. (Packet decode
        // itself is one transient pass — unlike the old full video decode.)
        cmd.arg("-y")
            .arg("-i").arg(&src)
            .arg("-map").arg("0:a")
            .arg("-filter_complex").arg("aformat=channel_layouts=mono,aresample=8000,showwavespic=s=1200x64")
            .arg("-frames:v").arg("1")
            .arg(&png);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);
        let _ = cmd.status();
    });
}

/// Build the multi-range delete command (Részkivágás).
/// Always re-encodes (filter_complex can't work with -c copy).
/// Needs a real video track — audio-only input belongs to Audio Cut.
pub fn cmd_cut(state: &AppState) -> Option<Command> {
    if !state.has_video_stream {
        return None;
    }
    let input = state.input_paths.get(state.current_input_index)?;
    let out = get_auto_output_path(input, state.cut_output_dir.as_deref(), "mp4");

    let ranges = cut_export_ranges(state);
    if ranges.is_empty() {
        return None; // nothing marked for deletion
    }
    let parts = cut_keep_parts(state);
    if parts.is_empty() {
        return None; // everything would be deleted
    }

    let mut cmd = Command::new(state.get_ffmpeg_path());
    let cuda = use_cuda_decode(state);
    // Replacement audio laid under the cut (continuous bed, shared offset).
    let replace = state.replace_audio_path.as_ref().filter(|p| p.is_file()).cloned();

    cmd.arg("-y").arg("-hide_banner").arg("-nostdin");
        if cuda {
            push_cuda_hwaccel(&mut cmd);
        }
        cmd.arg("-i").arg(input);
        if replace.is_some() {
            let r = replace.as_ref().unwrap();
            cmd.arg("-i").arg(r);
        }
        cmd.arg("-filter_complex");

            // Video: keep-parts chained (single part = plain trim).
            let mut fc = String::new();
            if parts.len() == 1 {
                let (s, e) = parts[0];
                fc.push_str(&format!(
                    "[0:v]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS[v]",
                    s, e
                ));
            } else {
                fc.push_str(&format!("[0:v]split={}", parts.len()));
                for i in 0..parts.len() {
                    fc.push_str(&format!("[v{}]", i));
                }
                fc.push(';');
                for (i, (s, e)) in parts.iter().enumerate() {
                    fc.push_str(&format!(
                        "[v{i}]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS[vC{i}];",
                        s, e, i = i
                    ));
                }
                for i in 0..parts.len() {
                    fc.push_str(&format!("[vC{i}]", i = i));
                }
                fc.push_str(&format!("concat=n={}:v=1:a=0[v]", parts.len()));
            }

            if replace.is_some() {
                // Continuous replacement bed under the cut video.
                let vol = state.replace_audio_volume.clamp(0.0, 2.0);
                let shift = replace_shift_filter(state.replace_audio_offset_sec);
                fc.push_str(&format!(";[1:a]{shift},volume={vol},apad[aout]"));
                cmd.arg(&fc)
                    .arg("-map").arg("[v]").arg("-map").arg("[aout]")
                    .arg("-c:a").arg("aac")
                    .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                    .arg("-shortest");
            } else if state.has_audio_stream {
                // Original audio cut at the same boundaries.
                if parts.len() == 1 {
                    let (s, e) = parts[0];
                    fc.push_str(&format!(
                        ";[0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS[a]",
                        s, e
                    ));
                } else {
                    fc.push_str(&format!("[0:a]asplit={}", parts.len()));
                    for i in 0..parts.len() {
                        fc.push_str(&format!("[a{}]", i));
                    }
                    fc.push(';');
                    for (i, (s, e)) in parts.iter().enumerate() {
                        fc.push_str(&format!(
                            "[a{i}]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS[aC{i}];",
                            s, e, i = i
                        ));
                    }
                    for i in 0..parts.len() {
                        fc.push_str(&format!("[aC{i}]", i = i));
                    }
                    fc.push_str(&format!("concat=n={}:v=0:a=1[a]", parts.len()));
                }
                cmd.arg(&fc).arg("-map").arg("[v]").arg("-map").arg("[a]");
            } else {
                cmd.arg(&fc).arg("-map").arg("[v]").arg("-an");
            }
            // NOTE: Copy is impossible with filter_complex — always re-encode here.
            // CUDA frames auto-transfer to the CPU filters; encode stays on GPU.
            apply_video_encoder(&mut cmd, state, cuda);
            cmd.arg("-crf").arg("18");
            if state.has_audio_stream && replace.is_none() {
                cmd.arg("-c:a").arg("aac").arg("-b:a").arg("192k");
            }
            cmd.arg("-movflags").arg("+faststart").arg(out);

    Some(cmd)
}

/// Build the audio-cut command (hangfájl A-B vágás).
pub fn cmd_audio_cut(state: &AppState) -> Option<Command> {
    let input = state.input_paths.get(state.current_input_index)?;
    if state.audio_cut_out_sec <= state.audio_cut_in_sec {
        return None;
    }
    let ext = match state.audio_cut_format.as_str() {
        "wav" => "wav",
        "flac" => "flac",
        "m4a" => "m4a",
        _ => "mp3",
    };
    let out = get_auto_output_path(input, state.audio_cut_output_dir.as_deref(), ext);
    let a = format!("{:.3}", state.audio_cut_in_sec);
    let b = format!("{:.3}", state.audio_cut_out_sec);
    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y").arg("-hide_banner").arg("-nostdin")
        .arg("-ss").arg(&a).arg("-to").arg(&b).arg("-i").arg(input)
        .arg("-vn");
    match ext {
        "wav" => { cmd.arg("-c:a").arg("pcm_s16le"); }
        "flac" => { cmd.arg("-c:a").arg("flac"); }
        "m4a" => { cmd.arg("-c:a").arg("aac").arg("-b:a").arg("192k"); }
        _ => { cmd.arg("-c:a").arg("libmp3lame").arg("-q:a").arg("2"); }
    }
    cmd.arg(out);
    Some(cmd)
}

/// Build the remux / quick-fix command.
pub fn cmd_remux(state: &AppState) -> Option<Command> {
    let input = state.input_paths.get(state.current_input_index)?;
    let output = get_auto_output_path(input, state.tools_output_path.as_deref(), "mp4");
    
    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y")
        .arg("-i").arg(input)
        .arg("-c").arg("copy")
        .arg("-movflags").arg("+faststart")
        .arg(output);
    Some(cmd)
}

/// Build the subtitle burn command — now a full conversion command:
/// honors the Convert-tab encoder/quality settings (preset, GPU, bitrate,
/// audio mode) and burns the subtitle in the SAME pass, so users don't need
/// two runs to combine e.g. the Régi TV preset with a burned subtitle.
pub fn cmd_burn_subtitles(state: &AppState) -> Option<Command> {
    if !state.has_video_stream {
        return None;
    }
    let input = state.input_paths.get(state.current_input_index)?;
    let ext = if state.container == "webm" { "webm" } else { "mp4" };
    let output = get_auto_output_path(input, state.tools_output_path.as_deref(), ext);
    let subs = state.subtitle_path.as_ref()?;

    // Always burn from a normalized temp SRT built from the parsed entries
    // (time offset applied). This also handles .vtt sources cleanly.
    let burn_path: std::path::PathBuf = if !state.subtitle_entries.is_empty() {
        crate::subtitles::burn_srt_path(&state.subtitle_entries, state.subtitle_offset_sec).ok()?
    } else {
        subs.clone()
    };

    let mut cmd = Command::new(state.get_ffmpeg_path());
    cmd.arg("-y").arg("-hide_banner").arg("-nostdin");
    // Subtitle burn needs CPU-side libass filters → no hwaccel/hwdecoder here
    // (encode still honors the GPU choice via apply_video_encoder).
    cmd.arg("-i").arg(input);

    let filters = build_video_filters_with_subs(state, &burn_path);
    cmd.arg("-vf").arg(filters.join(","));

    apply_video_encoder(&mut cmd, state, false);
    apply_bitrate_mode(&mut cmd, state, 800);

    if let Some(fps) = state.framerate.to_value() {
        cmd.arg("-r").arg(format!("{}", fps));
    }

    // Audio handling aligned with the Convert tab (burn needs a re-encode,
    // so full-GPU copy of audio is still fine).
    match state.audio_mode {
        AudioMode::Remove => { cmd.arg("-an"); }
        AudioMode::Copy   => { cmd.arg("-c:a").arg("copy"); }
        AudioMode::Replace => {
            // Replacement audio needs a second input; fall back to copy
            // semantics when no file is wired (keeps the single-run burn).
            cmd.arg("-c:a").arg("copy");
        }
        AudioMode::Opus => {
            cmd.arg("-c:a").arg("libopus")
                .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                .arg("-ac").arg(state.audio_channels.to_channel_count().to_string());
        }
        _ => {
            cmd.arg("-c:a").arg("aac")
                .arg("-b:a").arg(format!("{}k", state.audio_bitrate_kbps))
                .arg("-ac").arg(state.audio_channels.to_channel_count().to_string());
        }
    }

    if ext == "mp4" {
        cmd.arg("-movflags").arg("+faststart");
    }
    cmd.arg(output);
    Some(cmd)
}

// ═══════════════════════════════════════════════════════════════════════════
// Preview Text
// ═══════════════════════════════════════════════════════════════════════════

/// Generate a human-readable preview of the command that would be run.
pub fn get_preview_text(state: &AppState) -> String {
    let cmd = match state.current_tab {
        AppTab::Convert      => cmd_convert(state),
        AppTab::Split        => cmd_split(state),
        AppTab::ExtractAudio => cmd_extract_audio(state),
        AppTab::Cut          => cmd_cut(state),
        AppTab::AudioCut     => cmd_audio_cut(state),
        AppTab::Tools        => match state.active_tool {
            ActiveTool::Fixer => cmd_remux(state),
            ActiveTool::Subtitle => cmd_burn_subtitles(state),
        },
        _ => None,
    };
    match cmd {
        Some(c) => format!("{:?}", c).replace('"', ""),
        None    => String::new(),
    }
}
