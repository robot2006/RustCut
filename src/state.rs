use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::fs;

use crate::preview::VideoPlayer;

// ── Language ────────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Language {
    Hungarian,
    English,
}

// ── Navigation ──────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AppTab {
    Convert,
    Split,
    ExtractAudio,
    Cut,
    AudioCut,
    Tools,
    Settings,
}

// ── Cut (multi-range delete only) ───────────────────────────────────────────

// ── Hardware / Codec ────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum HardwareMode {
    Cpu,
    NvidiaGpu,
    AmdGpu,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Codec {
    H264,
    H265,
    VP9,
}

// ── Quality ─────────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum QualityMode {
    MatchInput,
    CustomBitrate,
    TargetFileSize,
}

// ── Audio ───────────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AudioMode {
    Copy,
    ReEncode,
    Remove,
    Replace,
    Opus,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum ExtractMode {
    SameAsSource,
    Custom,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AudioChannels {
    Stereo,
    Surround51,
}

impl AudioChannels {
    pub fn to_channel_count(&self) -> u8 {
        match self {
            AudioChannels::Stereo => 2,
            AudioChannels::Surround51 => 6,
        }
    }
}

// ── Resolution ──────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Resolution {
    Source,
    UHD4K,
    FHD1080,
    HD720,
    SD480,
}

impl Resolution {
    pub fn label(&self) -> &'static str {
        match self {
            Resolution::Source  => "Forrás / Source",
            Resolution::UHD4K  => "4K (3840\u{00d7}2160)",
            Resolution::FHD1080 => "1080p (1920\u{00d7}1080)",
            Resolution::HD720  => "720p (1280\u{00d7}720)",
            Resolution::SD480  => "480p (854\u{00d7}480)",
        }
    }

    pub fn to_scale_filter(&self) -> Option<String> {
        match self {
            Resolution::Source  => None,
            Resolution::UHD4K  => Some("-2:2160".to_string()),
            Resolution::FHD1080 => Some("-2:1080".to_string()),
            Resolution::HD720  => Some("-2:720".to_string()),
            Resolution::SD480  => Some("-2:480".to_string()),
        }
    }
}

// ── Framerate ───────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Framerate {
    Source,
    Fps60,
    Fps50,
    Fps30,
    Fps25,
    Fps24,
}

impl Framerate {
    pub fn label(&self) -> &'static str {
        match self {
            Framerate::Source => "Forrás / Source",
            Framerate::Fps60  => "60 fps",
            Framerate::Fps50  => "50 fps",
            Framerate::Fps30  => "30 fps",
            Framerate::Fps25  => "25 fps",
            Framerate::Fps24  => "24 fps",
        }
    }

    pub fn to_value(&self) -> Option<f64> {
        match self {
            Framerate::Source => None,
            Framerate::Fps60  => Some(60.0),
            Framerate::Fps50  => Some(50.0),
            Framerate::Fps30  => Some(30.0),
            Framerate::Fps25  => Some(25.0),
            Framerate::Fps24  => Some(24.0),
        }
    }
}

// ── Aspect Ratio ────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AspectRatio {
    Source,
    Ratio16x9,
    Ratio4x3,
    Ratio1x1,
}

impl AspectRatio {
    pub fn label(&self) -> &'static str {
        match self {
            AspectRatio::Source    => "Forrás / Source",
            AspectRatio::Ratio16x9 => "16:9",
            AspectRatio::Ratio4x3  => "4:3",
            AspectRatio::Ratio1x1  => "1:1",
        }
    }

    pub fn to_dar_arg(&self) -> Option<&'static str> {
        match self {
            AspectRatio::Source    => None,
            AspectRatio::Ratio16x9 => Some("16/9"),
            AspectRatio::Ratio4x3  => Some("4/3"),
            AspectRatio::Ratio1x1  => Some("1/1"),
        }
    }
}

// ── GIF Scale ───────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum GifScale {
    Source,
    Scale720,
    Scale480,
    Scale320,
    Scale240,
}

impl GifScale {
    pub fn label(&self) -> &'static str {
        match self {
            GifScale::Source   => "Forrás / Source",
            GifScale::Scale720 => "720px",
            GifScale::Scale480 => "480px",
            GifScale::Scale320 => "320px",
            GifScale::Scale240 => "240px",
        }
    }

    pub fn to_width(&self) -> Option<u32> {
        match self {
            GifScale::Source   => None,
            GifScale::Scale720 => Some(720),
            GifScale::Scale480 => Some(480),
            GifScale::Scale320 => Some(320),
            GifScale::Scale240 => Some(240),
        }
    }
}

// ── Batch ───────────────────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum ActiveTool {
    Fixer,
    Subtitle,
}

// ── Subtitles ───────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct SubtitleEntry {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

// ── Process Progress ────────────────────────────────────────────────────────

pub struct ProcessProgress {
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub current_frame: u64,
    pub fps: f32,
    pub running: bool,
    pub finished: bool,
    pub success: bool,
    pub error_msg: String,
    pub cancel_requested: bool,
}

impl Default for ProcessProgress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            current_frame: 0,
            fps: 0.0,
            running: false,
            finished: false,
            success: false,
            error_msg: String::new(),
            cancel_requested: false,
        }
    }
}

impl ProcessProgress {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

// ── Helpers ─────────────────────────────────────────────────────────────────

/// Whether a path is a cover-art image (for MP3 → MP4 slideshow).
pub fn is_image_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| ["jpg", "jpeg", "png", "webp", "bmp", "gif"].contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Extension-based video vs audio split (for smart drop wiring).
pub fn is_video_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            [
                "mp4", "mkv", "avi", "mov", "webm", "ts", "m4v", "mpg", "mpeg", "wmv", "flv",
                "mts", "m2ts", "3gp",
            ]
            .contains(&e.to_lowercase().as_str())
        })
        .unwrap_or(false)
}

pub fn is_audio_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| ["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"].contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Extension-based subtitle files (drag & drop target).
pub fn is_subtitle_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| ["srt", "vtt", "ass", "ssa"].contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Signed offset limits for replacement audio: delay up to the video end,
/// or skip into the audio (negative) while keeping ≥1 s audible.
pub fn replace_offset_limits(video_dur: f64, audio_dur: f64) -> (f64, f64) {
    let lo = -((audio_dur - 1.0).max(0.0));
    (lo, video_dur.max(0.0))
}

/// Whether a path is a supported media file (video or audio) by extension.
pub fn is_supported_media_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            [
                "mp4", "mkv", "avi", "mov", "webm", "ts", "m4v", "mpg", "mpeg", "wmv", "flv",
                "mts", "m2ts", "3gp", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus",
            ]
            .contains(&e.to_lowercase().as_str())
        })
        .unwrap_or(false)
}

pub fn get_tool_dir() -> PathBuf {
    let mut path = dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir());
    path.push("RustCut");
    let _ = fs::create_dir_all(&path);

    // Migration from the old app name: carry over saved settings (language,
    // ffmpeg path) so upgrading AetherCut → RustCut keeps the configuration.
    let files = ["language.txt", "ffmpeg_path.txt", "subs_shifted.srt"];
    for f in files {
        let new_file = path.join(f);
        if !new_file.exists() {
            if let Some(old_dir) = dirs::data_local_dir() {
                let old_file = old_dir.join("AetherCut").join(f);
                if old_file.exists() {
                    let _ = fs::copy(&old_file, &new_file);
                }
            }
        }
    }
    path
}

// ── Main Application State ─────────────────────────────────────────────────

pub struct FileThumb {
    pub loading: bool,
    pub tex: Option<eframe::egui::TextureHandle>,
}

pub struct AppState {
    // General
    pub lang: Language,
    pub current_tab: AppTab,
    pub status_msg: String,
    pub show_preview: bool,

    // Input file info (from ffprobe)
    pub input_paths: Vec<PathBuf>,
    pub current_input_index: usize,
    pub input_duration_sec: f64,
    pub input_bitrate_kbps: u32,
    pub audio_bitrate_kbps_detected: u32,
    pub input_size_mb: f64,
    pub input_codec: String,
    pub input_resolution: String,
    pub input_width: u32,
    pub input_height: u32,
    pub has_audio_stream: bool,
    pub has_video_stream: bool,
    pub probe_success: bool,

    // Video preview / player
    pub player: VideoPlayer,

    // Convert settings
    pub output_path_convert: Option<PathBuf>,
    pub replace_audio_path: Option<PathBuf>,
    pub cover_image_path: Option<PathBuf>,
    pub replace_audio_offset_sec: f64,
    pub replace_audio_volume: f32,
    pub replace_audio_mix: bool,
    pub replace_audio_duration_sec: f64,
    pub hw_mode: HardwareMode,
    pub codec: Codec,
    pub quality_mode: QualityMode,
    pub audio_mode: AudioMode,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub target_size_mb: f64,
    pub resolution: Resolution,
    pub framerate: Framerate,
    pub aspect_ratio: AspectRatio,
    pub audio_channels: AudioChannels,

    // Split settings
    pub split_chunk_size_mb: f64,
    pub output_dir_split: Option<PathBuf>,

    // Extract Audio settings
    pub output_path_mp3: Option<PathBuf>,
    pub extract_mode: ExtractMode,
    pub mp3_quality: u8,

    // Cut / Trim settings
    pub cut_in_sec: f64,
    pub cut_out_sec: f64,
    pub cut_output_dir: Option<PathBuf>,
    pub file_thumbs: HashMap<PathBuf, FileThumb>,

    // Audio cut settings (hangfájl vágás, A-B)
    pub audio_cut_in_sec: f64,
    pub audio_cut_out_sec: f64,
    pub audio_cut_format: String,
    pub audio_cut_output_dir: Option<PathBuf>,

    // Cut timeline: multi delete ranges + undo/redo + audio wave cache
    pub cut_delete_ranges: Vec<(f64, f64)>,
    pub cut_undo_stack: Vec<Vec<(f64, f64)>>,
    pub cut_redo_stack: Vec<Vec<(f64, f64)>>,
    pub audio_wave_tex: Option<eframe::egui::TextureHandle>,
    pub audio_wave_png: Option<PathBuf>,
    pub audio_wave_loading: bool,
    pub audio_wave_for: Option<PathBuf>,

    // Tools
    pub subtitle_path: Option<PathBuf>,
    pub subtitle_font_size: u32,
    pub subtitle_offset_sec: f64,
    pub subtitle_margin_v_px: u32,
    pub subtitle_margin_h_px: u32,
    pub subtitle_box: bool,
    pub subtitle_box_opacity: f32,
    /// Burn subtitles during a Convert-tab run (preset + burn in one pass).
    pub subtitle_burn_in_convert: bool,
    pub subtitle_entries: Vec<SubtitleEntry>,
    pub subtitle_loaded_path: Option<PathBuf>,
    pub subtitle_selected: Option<usize>,
    pub tools_output_path: Option<PathBuf>,
    pub tools_input_path: Option<PathBuf>,
    pub active_tool: ActiveTool,

    // Container format (mp4 or webm)
    pub container: String,

    // Settings — external FFmpeg path (lightweight mode)
    pub ffmpeg_path: Option<PathBuf>,

    // Process monitoring (shared with background thread)
    pub process_progress: Arc<Mutex<ProcessProgress>>,
}

impl Default for AppState {
    fn default() -> Self {
        let lang = Self::load_language();
        let status_msg = if lang == Language::English {
            "\u{26a1} System ready".to_owned()
        } else {
            "\u{26a1} Rendszer k\u{00e9}sz".to_owned()
        };

        Self {
            lang,
            current_tab: AppTab::Convert,
            status_msg,
            show_preview: true,

            input_paths: Vec::new(),
            current_input_index: 0,
            input_duration_sec: 0.0,
            input_bitrate_kbps: 0,
            audio_bitrate_kbps_detected: 0,
            input_size_mb: 0.0,
            input_codec: String::new(),
            input_resolution: String::new(),
            input_width: 0,
            input_height: 0,
            has_audio_stream: false,
            has_video_stream: false,
            probe_success: false,

            player: VideoPlayer::new(PathBuf::from("ffmpeg.exe")),

            output_path_convert: None,
            replace_audio_path: None,
            cover_image_path: None,
            replace_audio_offset_sec: 0.0,
            replace_audio_volume: 1.0,
            replace_audio_mix: false,
            replace_audio_duration_sec: 0.0,
            hw_mode: HardwareMode::NvidiaGpu,
            codec: Codec::H264,
            quality_mode: QualityMode::MatchInput,
            audio_mode: AudioMode::Copy,
            video_bitrate_kbps: 4000,
            audio_bitrate_kbps: 192,
            target_size_mb: 50.0,
            resolution: Resolution::Source,
            framerate: Framerate::Source,
            aspect_ratio: AspectRatio::Source,
            audio_channels: AudioChannels::Stereo,

            split_chunk_size_mb: 3900.0,
            output_dir_split: None,

            output_path_mp3: None,
            extract_mode: ExtractMode::SameAsSource,
            mp3_quality: 2,

            cut_in_sec: 0.0,
            cut_out_sec: 0.0,
            cut_output_dir: None,
            file_thumbs: HashMap::new(),

            audio_cut_in_sec: 0.0,
            audio_cut_out_sec: 0.0,
            audio_cut_format: "mp3".to_string(),
            audio_cut_output_dir: None,

            cut_delete_ranges: Vec::new(),
            cut_undo_stack: Vec::new(),
            cut_redo_stack: Vec::new(),
            audio_wave_tex: None,
            audio_wave_png: None,
            audio_wave_loading: false,
            audio_wave_for: None,

            subtitle_path: None,
            // Real video pixels (the libass 288-line scale is converted
            // internally in `subtitle_force_style`). Defaults mirror the
            // tuned Sicario burn: 60 px text / 45 px bottom margin at 720p.
            subtitle_font_size: 60,
            subtitle_offset_sec: 0.0,
            subtitle_margin_v_px: 45,
            subtitle_margin_h_px: 10,
            subtitle_box: true,
            subtitle_box_opacity: 1.0,
            subtitle_burn_in_convert: false,
            subtitle_entries: Vec::new(),
            subtitle_loaded_path: None,
            subtitle_selected: None,
            tools_output_path: None,
            tools_input_path: None,
            active_tool: ActiveTool::Fixer,
            container: "mp4".to_string(),

            ffmpeg_path: Self::load_ffmpeg_path(),

            process_progress: Arc::new(Mutex::new(ProcessProgress::default())),
        }
    }
}

impl AppState {
    /// Height in pixels the subtitle filter renders at. The `subtitles`/libass
    /// filter runs AFTER the scale filter, so a Convert-tab resolution choice
    /// (which uses `scale=-2:720` style = forced height) wins over the source.
    pub fn subtitle_render_height(&self) -> u32 {
        match self.resolution {
            Resolution::Source  => self.input_height,
            Resolution::UHD4K   => 2160,
            Resolution::FHD1080 => 1080,
            Resolution::HD720   => 720,
            Resolution::SD480   => 480,
        }
    }

    /// Build the `force_style` string for the ffmpeg `subtitles` filter.
    /// libass interprets style values against a 288-line internal PlayRes
    /// frame, so they scale up by (render_height / 288) on the real video —
    /// a MarginV of 18 is ≈ 45 px at 720p, FontSize 24 ≈ 60 px at 720p. The
    /// UI sliders here are REAL pixel values and get divided back down.
    pub fn subtitle_force_style(&self) -> String {
        let h = self.subtitle_render_height().max(1) as f64;
        let scale = (h / 288.0).max(0.01);
        let font = ((self.subtitle_font_size as f64) / scale).round().max(2.0) as u32;
        let mv = ((self.subtitle_margin_v_px as f64) / scale).round().max(0.0) as u32;
        let mh = ((self.subtitle_margin_h_px as f64) / scale).round().max(0.0) as u32;
        let mut s = format!(
            "FontSize={},PrimaryColour=&H00FFFFFF,Alignment=2,MarginV={},MarginL={},MarginR={}",
            font, mv, mh, mh
        );
        if self.subtitle_box {
            // ASS alpha: 00 = fully opaque, FF = invisible → opacity slider
            // maps 1.0 → &H00 (opaque box) and 0.0 → &HFF (transparent).
            let al = ((1.0 - self.subtitle_box_opacity.clamp(0.0, 1.0)) * 255.0).round() as u32;
            s.push_str(&format!(
                ",BorderStyle=4,Outline=0,Shadow=0,BackColour=&H{:02X}000000,",
                al
            ));
        } else {
            // Classic outlined captions: no box, black outline for readability.
            s.push_str(",BorderStyle=1,Outline=2,Shadow=0,");
        }
        s
    }

    /// Called right after the user picks files (not on START/queue advance).
    /// Audio-only files jump straight to the Audio Cut tab with A-B pre-filled.
    pub fn on_input_selected(&mut self) {
        if self.probe_success && !self.has_video_stream && self.has_audio_stream {
            self.current_tab = AppTab::AudioCut;
            self.audio_cut_in_sec = 0.0;
            self.audio_cut_out_sec = self.input_duration_sec;
        }
    }

    /// Snapshot the delete-range list for undo (clears redo).
    pub fn cut_push_undo(&mut self) {
        self.cut_undo_stack.push(self.cut_delete_ranges.clone());
        if self.cut_undo_stack.len() > 50 {
            self.cut_undo_stack.remove(0);
        }
        self.cut_redo_stack.clear();
    }

    pub fn cut_undo(&mut self) -> bool {
        if let Some(prev) = self.cut_undo_stack.pop() {
            self.cut_redo_stack.push(self.cut_delete_ranges.clone());
            self.cut_delete_ranges = prev;
            true
        } else {
            false
        }
    }

    pub fn cut_redo(&mut self) -> bool {
        if let Some(next) = self.cut_redo_stack.pop() {
            self.cut_undo_stack.push(self.cut_delete_ranges.clone());
            self.cut_delete_ranges = next;
            true
        } else {
            false
        }
    }

    /// Add an A-B range to the delete list (normalized/merged).
    pub fn cut_add_range(&mut self, a: f64, b: f64) {
        if b - a < 0.05 || self.input_duration_sec <= 0.0 {
            return;
        }
        self.cut_push_undo();
        let mut rs = self.cut_delete_ranges.clone();
        rs.push((a, b));
        self.cut_delete_ranges = crate::ffmpeg::normalize_range_list(rs, self.input_duration_sec);
    }

    pub fn cut_remove_range(&mut self, idx: usize) {
        if idx < self.cut_delete_ranges.len() {
            self.cut_push_undo();
            self.cut_delete_ranges.remove(idx);
        }
    }

    pub fn cut_clear_ranges(&mut self) {
        if !self.cut_delete_ranges.is_empty() {
            self.cut_push_undo();
            self.cut_delete_ranges.clear();
        }
    }

    /// Calculate video bitrate from target file size, accounting for audio.
    pub fn calculate_target_bitrate(&self) -> u32 {
        if self.input_duration_sec <= 0.0 {
            return 1000;
        }
        let total_kbits = self.target_size_mb * 8192.0;
        let audio_kbps = if self.audio_mode == AudioMode::Copy {
            self.audio_bitrate_kbps_detected as f64
        } else {
            self.audio_bitrate_kbps as f64
        };
        let video_kbits = total_kbits - (audio_kbps * self.input_duration_sec);
        (video_kbits / self.input_duration_sec).max(100.0) as u32
    }

    /// Resolve the path to ffmpeg.exe — bundled or external.
    pub fn get_ffmpeg_path(&self) -> PathBuf {
        if cfg!(feature = "bundled") {
            get_tool_dir().join("ffmpeg.exe")
        } else if let Some(ref dir) = self.ffmpeg_path {
            dir.join("ffmpeg.exe")
        } else {
            PathBuf::from("ffmpeg.exe") // Fallback: hope it's on PATH
        }
    }

    /// Resolve the path to ffprobe.exe — bundled or external.
    pub fn get_ffprobe_path(&self) -> PathBuf {
        if cfg!(feature = "bundled") {
            get_tool_dir().join("ffprobe.exe")
        } else if let Some(ref dir) = self.ffmpeg_path {
            dir.join("ffprobe.exe")
        } else {
            PathBuf::from("ffprobe.exe")
        }
    }

    /// Whether we are running the bundled build.
    pub fn is_bundled_build() -> bool {
        cfg!(feature = "bundled")
    }

    /// Load the saved FFmpeg path from local config
    fn load_ffmpeg_path() -> Option<PathBuf> {
        let config_file = get_tool_dir().join("ffmpeg_path.txt");
        if let Ok(content) = fs::read_to_string(&config_file) {
            let path = PathBuf::from(content.trim());
            if path.exists() {
                return Some(path);
            }
        }
        None
    }

    /// Save the current FFmpeg path to local config
    pub fn save_ffmpeg_path(&self) {
        let config_file = get_tool_dir().join("ffmpeg_path.txt");
        if let Some(ref path) = self.ffmpeg_path {
            let _ = std::fs::write(&config_file, path.to_string_lossy().as_ref());
        } else {
            let _ = std::fs::remove_file(&config_file);
        }
    }

    /// Load the saved language from local config
    pub fn load_language() -> Language {
        let config_file = get_tool_dir().join("language.txt");
        if let Ok(content) = fs::read_to_string(&config_file) {
            if content.trim() == "en" {
                return Language::English;
            }
        }
        Language::Hungarian
    }

    /// Save the current language to local config
    pub fn save_language(&self) {
        let config_file = get_tool_dir().join("language.txt");
        let lang_str = match self.lang {
            Language::English => "en",
            Language::Hungarian => "hu",
        };
        let _ = std::fs::write(&config_file, lang_str);
    }
}
