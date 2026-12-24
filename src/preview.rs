use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const PREVIEW_FPS: f32 = 25.0;
const PREVIEW_MAX_WIDTH: f32 = 800.0;
const AUDIO_RATE: u32 = 44100;
const AUDIO_CHANNELS: u16 = 2;
const NO_WINDOW: u32 = 0x08000000;

// ═══════════════════════════════════════════════════════════════════════════
// Shared state (visible to the decode threads)
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Clone)]
pub struct VideoFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub pts: f64,
}

pub struct SharedPlayer {
    pub ffmpeg_path: PathBuf,
    pub path: Option<PathBuf>,
    pub out_w: u32,
    pub out_h: u32,
    pub playing: bool,
    pub seek_req: Option<f64>,
    pub start_pos: f64,
    pub stop: bool,
    pub eof: bool,
    pub version: u64,
    pub frame: Option<Arc<VideoFrame>>,
}

// ═══════════════════════════════════════════════════════════════════════════
// Audio (rodio)
// ═══════════════════════════════════════════════════════════════════════════

struct AudioPlayback {
    gen: Arc<AtomicU64>,
    sink: rodio::Sink,
    #[allow(dead_code)]
    shared: Arc<AudioShared>,
    _thread: Option<JoinHandle<()>>,
}

/// Ring buffer shared between the decode thread (producer) and the rodio source
/// (consumer). Always reports a fixed rate/channel count, so rodio's position
/// tracking stays accurate and no 44100 Hz mono silence gets injected between
/// buffers (that queue behaviour corrupted `Sink::get_pos` and could glitch).
struct AudioShared {
    ring: Mutex<VecDeque<f32>>,
    consumed: AtomicU64,
}

impl AudioShared {
    fn new() -> Arc<AudioShared> {
        Arc::new(AudioShared {
            ring: Mutex::new(VecDeque::with_capacity(1 << 16)),
            consumed: AtomicU64::new(0),
        })
    }

    /// Backlog currently waiting in the ring (seconds).
    fn backlog(&self, rate: u32) -> f64 {
        let len = self.ring.lock().unwrap().len() as f64;
        len / (rate as f64 * AUDIO_CHANNELS as f64)
    }
}

/// Single continuous rodio source fed from `AudioShared`. Never ends; plays
/// silence while the ring is empty so the Sink stays alive without rodio's
/// queue-based keep-alive silence.
struct RingAudioSource {
    shared: Arc<AudioShared>,
    rate: u32,
}

impl Iterator for RingAudioSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        let s = self.shared.as_ref();
        let v = s.ring.lock().unwrap().pop_front().unwrap_or(0.0);
        s.consumed.fetch_add(1, Ordering::Relaxed);
        Some(v)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

impl rodio::Source for RingAudioSource {
    fn current_frame_len(&self) -> Option<usize> {
        Some(2048)
    }

    fn channels(&self) -> u16 {
        AUDIO_CHANNELS
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// VideoPlayer
// ═══════════════════════════════════════════════════════════════════════════

pub struct VideoPlayer {
    shared: Arc<Mutex<SharedPlayer>>,
    cond: Arc<Condvar>,
    decode_thread: Option<JoinHandle<()>>,
    pub texture: Option<TextureHandle>,
    pub loaded_path: Option<PathBuf>,
    pub src_w: u32,
    pub src_h: u32,
    pub ffmpeg_path: PathBuf,
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
    pub volume: f32,
    pub audio_enabled: bool,
    pub audio_failed: bool,
    audio_rate: u32,
    pub sheet_tex: Option<TextureHandle>,
    sheet_png: Option<PathBuf>,
    sheet_loading: bool,
    audio: Option<AudioPlayback>,
    audio_stream: Option<rodio::OutputStream>,
    audio_handle: Option<rodio::OutputStreamHandle>,
    session_start_pos: f64,
    session_start_instant: Option<Instant>,
    last_upload_pts: f64,
    last_upload_version: u64,
    pub play_until: Option<f64>,
    /// Replacement-audio audition (Cut tab): preview plays this file at
    /// video-time `position` ↔ replacement-time `(position - offset)`.
    preview_replace: Option<ReplacePreview>,
    /// Waiting for the playhead to reach the replacement offset (silent until then).
    replace_waiting: bool,
}

/// Replacement audio source armed for preview (video ↔ replacement mapping).
#[derive(Clone, Debug, PartialEq)]
pub struct ReplacePreview {
    pub path: PathBuf,
    pub offset_sec: f64,
}

fn sheet_path_for(path: &Path) -> PathBuf {
    let mut dir = dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir());
    dir.push("RustCut");
    let _ = fs::create_dir_all(&dir);
    dir.push(format!("sheet_{:016x}.png", path_hash(path)));
    dir
}

impl VideoPlayer {
    pub fn new(ffmpeg_path: PathBuf) -> Self {
        let shared = Arc::new(Mutex::new(SharedPlayer {
            ffmpeg_path,
            path: None,
            out_w: 0,
            out_h: 0,
            playing: false,
            seek_req: None,
            start_pos: 0.0,
            stop: false,
            eof: false,
            version: 0,
            frame: None,
        }));
        let cond = Arc::new(Condvar::new());

        let decode_thread = {
            let shared = shared.clone();
            let cond = cond.clone();
            thread::spawn(move || video_decode_loop(shared, cond))
        };

        Self {
            shared,
            cond,
            decode_thread: Some(decode_thread),
            texture: None,
            loaded_path: None,
            src_w: 0,
            src_h: 0,
            ffmpeg_path: PathBuf::from("ffmpeg.exe"),
            duration: 0.0,
            position: 0.0,
            playing: false,
            volume: 1.0,
            audio_enabled: true,
            audio_failed: false,
            audio_rate: 44100,
            sheet_tex: None,
            sheet_png: None,
            sheet_loading: false,
            audio: None,
            audio_stream: None,
            audio_handle: None,
            session_start_pos: 0.0,
            session_start_instant: None,
            last_upload_pts: -1.0,
            last_upload_version: 0,
            play_until: None,
            preview_replace: None,
            replace_waiting: false,
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded_path.is_some()
    }

    pub fn load(&mut self, path: PathBuf, w: u32, h: u32, duration: f64, ffmpeg_path: PathBuf) {
        let (pw, ph) = preview_size(w, h);
        self.ffmpeg_path = ffmpeg_path.clone();
        self.loaded_path = Some(path.clone());
        self.src_w = w;
        self.src_h = h;
        self.duration = duration;
        self.position = 0.0;
        self.session_start_pos = 0.0;
        self.session_start_instant = None;
        self.playing = false;
        self.texture = None;
        self.last_upload_pts = -1.0;
        self.last_upload_version = 0;
        self.play_until = None;

        {
            let mut s = self.shared.lock().unwrap();
            s.ffmpeg_path = ffmpeg_path;
            s.path = Some(path.clone());
            s.out_w = pw;
            s.out_h = ph;
            s.eof = false;
            s.version += 1;
            s.seek_req = Some(0.0);
            s.start_pos = 0.0;
        }
        self.cond.notify_all();

        self.stop_audio();

        // Contact sheet for the timeline (per-file hash, no cross-file race).
        // Audio-only files have no video frames — skip generation entirely
        // (otherwise the timeline would wait on a sheet that never arrives).
        self.sheet_tex = None;
        if pw == 0 || ph == 0 {
            self.sheet_loading = false;
            self.sheet_png = None;
        } else {
            self.sheet_loading = true;
            let out = sheet_path_for(&path);
            // Reuse cached sheet if fresh enough; otherwise regenerate.
            let needs_gen = !out.exists();
            self.sheet_png = Some(out.clone());
            let ffmpeg = self.ffmpeg_path.clone();
            let duration = self.duration;
            let src_path = path.clone();
            thread::spawn(move || {
                if !needs_gen {
                    return;
                }
                let _ = fs::remove_file(&out);
                // Seek-sampled strip: 10 fast `-ss` grabs + tile. The old
                // single-pass `fps=1/N` filter DECODED THE WHOLE FILE (minutes
                // of 80% CPU on a 2-hour video) just for 10 thumbnails.
                let n = 10usize;
                let mut parts: Vec<PathBuf> = Vec::new();
                let tmpdir = std::env::temp_dir();
                let tag = path_hash(&src_path);
                for i in 0..n {
                    // Spread across 2%..98% (skip black first/last frames).
                    let t = if duration > 0.0 {
                        duration * (0.02 + 0.96 * (i as f64 / n as f64))
                    } else {
                        0.0
                    };
                    let part = tmpdir.join(format!("RustCut_sheet_{}_{}.png", tag, i));
                    let mut cmd = Command::new(&ffmpeg);
                    cmd.arg("-y")
                        .arg("-ss").arg(format!("{:.2}", t))
                        .arg("-i").arg(&src_path)
                        .arg("-frames:v").arg("1")
                        .arg("-vf").arg("scale=180:101")
                        .arg("-an").arg(&part);
                    #[cfg(target_os = "windows")]
                    cmd.creation_flags(NO_WINDOW);
                    if cmd.status().is_ok() && part.exists() {
                        parts.push(part);
                    }
                }
                if parts.len() < 2 {
                    for p in &parts {
                        let _ = fs::remove_file(p);
                    }
                    return;
                }
                let mut cmd = Command::new(&ffmpeg);
                cmd.arg("-y");
                for p in &parts {
                    cmd.arg("-i").arg(p);
                }
                let mut fc = String::new();
                for i in 0..parts.len() {
                    fc.push_str(&format!("[{}:v]", i));
                }
                fc.push_str(&format!("tile={}x1:padding=4", parts.len()));
                cmd.arg("-filter_complex").arg(&fc).arg(&out);
                #[cfg(target_os = "windows")]
                cmd.creation_flags(NO_WINDOW);
                let _ = cmd.status();
                for p in &parts {
                    let _ = fs::remove_file(p);
                }
            });
        }
    }

    /// Stop playback and drop all preview state (frame, texture, audio, loaded
    /// file). Keeps the decode thread alive; it just waits for the next load.
    pub fn clear(&mut self) {
        self.stop_audio();
        self.playing = false;
        self.session_start_instant = None;
        self.session_start_pos = 0.0;
        self.texture = None;
        self.loaded_path = None;
        self.duration = 0.0;
        self.position = 0.0;
        self.src_w = 0;
        self.src_h = 0;
        self.sheet_tex = None;
        self.last_upload_pts = -1.0;
        self.last_upload_version = 0;
        self.play_until = None;
        self.preview_replace = None;
        self.replace_waiting = false;
        {
            let mut s = self.shared.lock().unwrap();
            s.path = None;
            s.playing = false;
            s.eof = false;
            s.frame = None;
            s.seek_req = None;
            s.version += 1;
        }
        self.cond.notify_all();
    }

    pub fn set_playing(&mut self, on: bool) {
        if on == self.playing {
            return;
        }
        if on {
            // No file loaded → ignore (otherwise the timer would run with 0 duration).
            if !self.is_loaded() {
                return;
            }
            // At (or past) the end → restart from the beginning like normal
            // players do. Without this, pressing Play at EOF instantly hits
            // EOF again and looks "stuck".
            if self.duration > 0.0 && self.position >= self.duration - 0.05 {
                self.position = 0.0;
            }
        }
        self.playing = on;
        if on {
            self.session_start_pos = self.position;
            self.session_start_instant = Some(Instant::now());
            self.start_audio();
            {
                let mut s = self.shared.lock().unwrap();
                s.eof = false;
                s.version += 1;
                s.seek_req = Some(self.position);
                s.playing = true;
            }
            self.cond.notify_all();
        } else {
            self.session_start_instant = None;
            self.replace_waiting = false;
            self.stop_audio();
            {
                let mut s = self.shared.lock().unwrap();
                s.playing = false;
            }
            self.cond.notify_all();
        }
    }

    pub fn seek(&mut self, pos: f64) {
        let pos = pos.clamp(0.0, if self.duration > 0.0 { self.duration } else { pos });
        self.position = pos;
        self.session_start_pos = pos;
        self.session_start_instant = if self.playing { Some(Instant::now()) } else { None };
        if self.playing {
            self.start_audio();
        }
        {
            let mut s = self.shared.lock().unwrap();
            s.eof = false;
            s.version += 1;
            s.seek_req = Some(pos);
            s.playing = self.playing;
        }
        self.cond.notify_all();
    }

    /// Jump the VIDEO ONLY (preview audio keeps playing straight through).
    /// Used for skipping delete ranges while a replacement bed plays on:
    /// the export lays replacement continuously, so the audition must too.
    pub fn seek_video_only(&mut self, pos: f64) {
        let pos = pos.clamp(0.0, if self.duration > 0.0 { self.duration } else { pos });
        self.position = pos;
        self.session_start_pos = pos;
        self.session_start_instant = if self.playing { Some(Instant::now()) } else { None };
        // NOTE: start_audio() deliberately NOT called — replacement keeps time.
        {
            let mut s = self.shared.lock().unwrap();
            s.eof = false;
            s.version += 1;
            s.seek_req = Some(pos);
            s.playing = self.playing;
        }
        self.cond.notify_all();
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        if let Some(a) = &self.audio {
            a.sink.set_volume(self.volume);
        }
    }

    /// Arm/clear the replacement-audio audition (called every frame by the tab).
    /// Only a file *change* restarts playback; offset drags just update the
    /// mapping (the tab restarts audition explicitly on drag release).
    pub fn set_replace_preview(&mut self, path: Option<PathBuf>, offset_sec: f64) {
        let next = path.map(|p| ReplacePreview { path: p, offset_sec });
        let path_changed = self.preview_replace.as_ref().map(|r| &r.path)
            != next.as_ref().map(|r| &r.path);
        self.preview_replace = next;
        if path_changed {
            self.replace_waiting = false;
            if self.playing {
                self.start_audio();
            }
        }
    }

    /// Stop + restart preview audio from the current position (audition edits).
    pub fn restart_audio(&mut self) {
        if !self.playing || !self.is_loaded() {
            return;
        }
        self.stop_audio();
        self.start_audio();
    }

    fn start_audio(&mut self) {
        if !self.audio_enabled {
            return;
        }
        // Replacement audition: video time p ↔ replacement time (p − offset).
        // The original track stays muted so you hear exactly the alignment.
        if let Some(rep) = self.preview_replace.clone() {
            let rt = self.position - rep.offset_sec;
            if rt < 0.0 {
                // Replacement hasn't started yet at this video position —
                // stay silent; update() kicks it off at the offset.
                self.stop_audio();
                self.replace_waiting = true;
                return;
            }
            self.replace_waiting = false;
            self.start_audio_from(&rep.path, rt);
            return;
        }
        self.replace_waiting = false;
        let Some(path) = self.loaded_path.clone() else {
            return;
        };
        let pos = self.position;
        self.start_audio_from(&path, pos);
    }

    /// Feed a rodio sink from `ffmpeg -ss pos -i path` (PCM pipe).
    fn start_audio_from(&mut self, path: &PathBuf, pos: f64) {
        let path = path.clone();
        let ffmpeg = self.ffmpeg_path.clone();
        let volume = self.volume;

        if let Some(old) = &self.audio {
            old.sink.pause();
            old.gen.fetch_add(1, Ordering::SeqCst);
        }

        if self.audio_stream.is_none() {
            match rodio::OutputStream::try_default() {
                Ok((stream, handle)) => {
                    // rodio's mixer runs at the device's native sample rate and does NOT
                    // resample, so we must feed it at that rate or the audio speeds up
                    // (~9% on 48 kHz devices) and the buffer periodically underruns.
                    self.audio_rate = device_sample_rate().unwrap_or(AUDIO_RATE);
                    self.audio_handle = Some(handle.clone());
                    self.audio_stream = Some(stream);
                }
                Err(_) => {
                    self.audio_failed = true;
                    return;
                }
            }
        }
        let handle = self.audio_handle.as_ref().cloned().unwrap();
        let shared = AudioShared::new();
        let source = RingAudioSource {
            shared: shared.clone(),
            rate: self.audio_rate,
        };
        let Ok(sink) = rodio::Sink::try_new(&handle) else {
            self.audio_failed = true;
            return;
        };
        sink.set_volume(volume);
        sink.append(source);

        let gen = Arc::new(AtomicU64::new(1));
        let gen_c = gen.clone();
        let rate = self.audio_rate;
        let shared_c = shared.clone();

        let thread = thread::spawn(move || {
            let mut cmd = Command::new(&ffmpeg);
            cmd.arg("-ss").arg(format!("{:.3}", pos))
                .arg("-i").arg(&path)
                .arg("-f").arg("s16le")
                .arg("-ac").arg(AUDIO_CHANNELS.to_string())
                .arg("-ar").arg(rate.to_string())
                .arg("-vn").arg("-sn").arg("pipe:1");
            cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
            #[cfg(target_os = "windows")]
            cmd.creation_flags(NO_WINDOW);

            let Ok(mut child) = cmd.spawn() else { return };
            let Some(stdout) = child.stdout.take() else { return };
            let mut reader = std::io::BufReader::new(stdout);
            let mut buf = vec![0u8; 16384];

            loop {
                if gen_c.load(Ordering::SeqCst) != 1 {
                    let _ = child.kill();
                    break;
                }
                let n = read_full(&mut reader, &mut buf);
                if n <= 0 {
                    let _ = child.kill();
                    break;
                }
                let n = n as usize;
                let samples: Vec<f32> = buf[..n]
                    .chunks_exact(2)
                    .map(|c| {
                        let v = i16::from_le_bytes([c[0], c[1]]);
                        (v as f32) / 32768.0
                    })
                    .collect();
                if !samples.is_empty() {
                    shared_c.ring.lock().unwrap().extend(samples);
                }
                let backlog = shared_c.backlog(rate);
                if backlog > 0.6 {
                    thread::sleep(Duration::from_secs_f64((backlog - 0.4).min(0.5)));
                }
            }
        });

        self.audio = Some(AudioPlayback {
            gen,
            sink,
            shared,
            _thread: Some(thread),
        });
        self.audio_failed = false;
    }

    fn stop_audio(&mut self) {
        if let Some(a) = &self.audio {
            // stop() (not just pause()): drops the infinite ring-buffer source
            // too, so no orphaned audio can survive file removal / clear().
            a.sink.stop();
            a.gen.fetch_add(1, Ordering::SeqCst);
        }
        self.audio = None;
    }

    /// Advance playback state, upload new frames & contact sheet. Call every frame.
    pub fn update(&mut self, ctx: &egui::Context) {
        if self.playing {
            if let Some(inst) = self.session_start_instant {
                self.position = self.session_start_pos + inst.elapsed().as_secs_f64();
                if self.duration > 0.0 && self.position > self.duration {
                    self.position = self.duration;
                }
            }
            // Auto-stop at the end of a selected segment ("play segment").
            if let Some(end) = self.play_until {
                if self.position >= end {
                    self.play_until = None;
                    self.set_playing(false);
                    self.seek(end);
                }
            }
            // Replacement starts later than the playhead: kick it off on time.
            if self.replace_waiting {
                if let Some(rep) = self.preview_replace.clone() {
                    if self.position >= rep.offset_sec {
                        self.replace_waiting = false;
                        self.start_audio();
                    }
                } else {
                    self.replace_waiting = false;
                }
            }
            // Keep the UI refreshed while playing. Request a repaint on EVERY
            // update: throttling this to ~60 fps on a 144 Hz monitor caused the
            // request to be skipped on alternating vsyncs, so the event loop
            // fell asleep for hundreds of milliseconds (visible stutter).
            ctx.request_repaint();
        }

        // Texture upload — every repaint when a new frame is available. There is NO
        // extra time throttle here: it must never coincide with the repaint interval,
        // otherwise uploads alternate with skips and the preview halves its frame rate
        // (visible stutter). The `changed` check already skips redundant uploads.
        let frame = {
            let s = self.shared.lock().unwrap();
            (s.frame.clone(), s.eof && self.playing, s.version)
        };
        let (frame, eof, version) = frame;
        if eof {
            self.set_playing(false);
            self.position = self.duration;
        }
        if let Some(f) = frame {
            let changed = f.pts != self.last_upload_pts
                || self.texture.is_none()
                || version != self.last_upload_version;
            if changed {
                let img = ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.rgba);
                if let Some(tex) = self.texture.as_mut() {
                    tex.set(img, TextureOptions::LINEAR);
                } else {
                    self.texture = Some(ctx.load_texture("preview", img, TextureOptions::LINEAR));
                }
                self.last_upload_pts = f.pts;
                self.last_upload_version = version;
            }
        }

        // Contact sheet texture
        if self.sheet_tex.is_none() && self.sheet_loading {
            if let Some(png) = &self.sheet_png {
                if png.exists() {
                    if let Ok(img) = image::open(png) {
                        let rgba = img.into_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let pixels: Vec<Color32> = rgba.into_raw()
                            .chunks_exact(4)
                            .map(|c| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
                            .collect();
                        self.sheet_tex = Some(ctx.load_texture("sheet", ColorImage { size, pixels }, TextureOptions::LINEAR));
                    }
                    self.sheet_loading = false;
                }
            }
        }
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        if let Some(a) = &self.audio {
            a.gen.fetch_add(1, Ordering::SeqCst);
        }
        {
            let mut s = self.shared.lock().unwrap();
            s.stop = true;
        }
        self.cond.notify_all();
        if let Some(t) = self.decode_thread.take() {
            let _ = t.join();
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Video decode thread
// ═══════════════════════════════════════════════════════════════════════════

fn video_decode_loop(shared: Arc<Mutex<SharedPlayer>>, cond: Arc<Condvar>) {
    loop {
        let mut s = shared.lock().unwrap();
        while !s.stop && (s.path.is_none() || (!s.playing && s.seek_req.is_none())) {
            s = cond.wait(s).unwrap();
        }
        if s.stop {
            break;
        }
        let path = s.path.clone().unwrap();
        let (w, h) = (s.out_w, s.out_h);
        let start_pos = s.seek_req.take().unwrap_or(0.0);
        s.start_pos = start_pos;
        s.eof = false;
        let version = s.version;
        // Audio-only file (mp3/wav): no video frames. Park the thread until
        // next seek/load instead of spinning on `continue`.
        let audio_only = w == 0 || h == 0;
        drop(s);

        if audio_only {
            let mut s = shared.lock().unwrap();
            while !s.stop && s.version == version && s.seek_req.is_none() {
                s = cond.wait(s).unwrap();
            }
            continue;
        }

        let mut cmd = Command::new(&shared.lock().unwrap().ffmpeg_path);
        cmd.arg("-ss").arg(format!("{:.3}", start_pos))
            .arg("-i").arg(&path)
            .arg("-vf").arg(format!("scale={}:{},fps={}", w, h, PREVIEW_FPS))
            .arg("-pix_fmt").arg("rgba")
            .arg("-f").arg("rawvideo")
            .arg("-an").arg("-sn").arg("pipe:1");
        cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
        #[cfg(target_os = "windows")]
        cmd.creation_flags(NO_WINDOW);

        let Ok(mut child) = cmd.spawn() else {
            set_eof(&shared);
            continue;
        };
        let Some(stdout) = child.stdout.take() else {
            kill_child(&mut child);
            continue;
        };
        let mut reader = std::io::BufReader::with_capacity(1 << 20, stdout);
        let frame_bytes = w as usize * h as usize * 4;
        let frame_dur = 1.0 / PREVIEW_FPS as f64;
        let session_start = Instant::now();
        let mut index: u64 = 0;

        'session: loop {
            // Realtime pacing — wait until it's time to read frame `index`, in small
            // steps so a seek / load / pause is handled promptly. Reading exactly at
            // each frame's slot keeps the output cadence perfectly even.
            loop {
                let remaining = (index as f64 * frame_dur) - session_start.elapsed().as_secs_f64();
                if remaining <= 0.0 {
                    break;
                }
                thread::sleep(Duration::from_secs_f64(remaining.min(0.02)));
                let stale = {
                    let s = shared.lock().unwrap();
                    s.stop || s.version != version || s.seek_req.is_some() || !s.playing
                };
                if stale {
                    kill_child(&mut child);
                    break 'session;
                }
            }

            let mut buf = vec![0u8; frame_bytes];
            let n = read_full(&mut reader, &mut buf);
            if n <= 0 {
                set_eof(&shared);
                kill_child(&mut child);
                break;
            }

            let pts = start_pos + index as f64 * frame_dur;
            index += 1;

            // Superseded by a seek / load / stop?
            {
                let s = shared.lock().unwrap();
                if s.stop || s.version != version || s.seek_req.is_some() {
                    drop(s);
                    kill_child(&mut child);
                    break;
                }
            }

            let playing = {
                let mut s = shared.lock().unwrap();
                s.frame = Some(Arc::new(VideoFrame {
                    width: w as usize,
                    height: h as usize,
                    rgba: buf,
                    pts,
                }));
                s.eof = false;
                s.playing
            };

            if !playing {
                // Paused: show this frame, then wait for resume / seek.
                kill_child(&mut child);
                break;
            }
        }
    }
}

fn set_eof(shared: &Arc<Mutex<SharedPlayer>>) {
    let mut s = shared.lock().unwrap();
    s.eof = true;
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
}

fn read_full<R: std::io::Read>(r: &mut R, buf: &mut [u8]) -> isize {
    let mut n = 0usize;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return -1,
        }
    }
    n as isize
}

fn device_sample_rate() -> Option<u32> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    use rodio::SupportedStreamConfig;
    let host = rodio::cpal::default_host();
    let device = host.default_output_device()?;
    let config: SupportedStreamConfig = device.default_output_config().ok()?;
    Some(config.sample_rate().0)
}

fn preview_size(w: u32, h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let scale = (PREVIEW_MAX_WIDTH / w as f32).min(1.0);
    let pw = (w as f32 * scale).max(2.0) as u32;
    let ph = (h as f32 * scale).max(2.0) as u32;
    let pw = pw - (pw % 2);
    let ph = ph - (ph % 2);
    (pw.max(2), ph.max(2))
}

pub fn fmt_time(secs: f64) -> String {
    let secs = if secs < 0.0 || secs.is_nan() { 0.0 } else { secs };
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

/// Ensure a file's thumbnail PNG exists (asynchronously).
pub fn path_hash(path: &Path) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    path.to_string_lossy().hash(&mut h);
    h.finish()
}

pub fn thumbnail_png_path(path: &Path) -> PathBuf {
    let mut dir = dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir());
    dir.push("RustCut");
    let _ = fs::create_dir_all(&dir);
    dir.push(format!("thumb_{:016x}.png", path_hash(path)));
    dir
}
