#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

pub mod state;
pub mod i18n;
pub mod theme;
pub mod ffmpeg;
pub mod process;
pub mod preview;
pub mod subtitles;
pub mod tabs;
pub mod widgets;
pub mod app;

#[cfg(target_os = "windows")]
extern "system" {
    fn timeBeginPeriod(uPeriod: u32) -> u32;
}

#[cfg(feature = "bundled")]
const FFMPEG_BINARY: &[u8] = include_bytes!("../bin/ffmpeg.exe");
#[cfg(feature = "bundled")]
const FFPROBE_BINARY: &[u8] = include_bytes!("../bin/ffprobe.exe");

fn prepare_internal_tools() {
    #[cfg(feature = "bundled")]
    {
        let mut path = dirs::data_local_dir().unwrap_or_else(|| std::env::temp_dir());
        path.push("RustCut");
        let _ = std::fs::create_dir_all(&path);

        let ffm_p = path.join("ffmpeg.exe");
        let ffp_p = path.join("ffprobe.exe");

        if !ffm_p.exists() {
            std::fs::write(&ffm_p, FFMPEG_BINARY).ok();
        }
        if !ffp_p.exists() {
            std::fs::write(&ffp_p, FFPROBE_BINARY).ok();
        }
    }
}

fn main() -> Result<(), eframe::Error> {
    prepare_internal_tools();

    // 1 ms system timer resolution: without this, `thread::sleep` only wakes on a
    // ~15.6 ms grid, so video frames are published at irregular intervals and the
    // preview visibly stutters. Media players always request this.
    #[cfg(target_os = "windows")]
    unsafe {
        timeBeginPeriod(1);
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([950.0, 900.0])
        .with_min_inner_size([400.0, 300.0])
        .with_title("RustCut");

    let icon_bytes = include_bytes!("../assets/icon.png");
    if let Ok(image) = image::load_from_memory(icon_bytes) {
        let rgba = image.into_rgba8();
        let (width, height) = rgba.dimensions();
        viewport = viewport.with_icon(std::sync::Arc::new(egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        }));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "RustCut",
        options,
        Box::new(|_cc| Ok(Box::new(app::RustCutApp::default()))),
    )
}
