use eframe::egui::{self, RichText, Rounding, Stroke};
use crate::theme::{BG_ELEVATED, BORDER, ACCENT, TEXT_MUTED};
use crate::state::{AppState, FileThumb};
use std::path::{Path, PathBuf};
use std::process::Command;

fn ensure_thumbnail(ctx: &egui::Context, state: &mut AppState, path: &Path) {
    if let Some(f) = state.file_thumbs.get(path) {
        if f.tex.is_some() || f.loading {
            return;
        }
    }

    let png = crate::preview::thumbnail_png_path(path);
    if png.exists() {
        if let Ok(img) = image::open(&png) {
            let rgba = img.into_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let pixels: Vec<egui::Color32> = rgba.into_raw()
                .chunks_exact(4)
                .map(|c| egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
                .collect();
            // Unique texture id per file — same "thumb" id overwrote all rows.
            let tex_id = format!("thumb_{:x}", crate::preview::path_hash(path));
            let tex = ctx.load_texture(tex_id, egui::ColorImage { size, pixels }, egui::TextureOptions::LINEAR);
            state.file_thumbs.insert(path.to_path_buf(), FileThumb { loading: false, tex: Some(tex) });
        }
        return;
    }

    state.file_thumbs.insert(path.to_path_buf(), FileThumb { loading: true, tex: None });

    let ffmpeg = state.get_ffmpeg_path();
    let png2 = png;
    let path2 = path.to_path_buf();
    std::thread::spawn(move || {
        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-y").arg("-ss").arg("1").arg("-i").arg(&path2)
            .arg("-vf").arg("scale=160:90")
            .arg("-frames:v").arg("1")
            .arg("-an").arg(&png2);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let _ = cmd.status();
    });
}

/// Render the file rows. Returns `(to_remove, to_select)` queued indices.
fn file_rows(
    ui: &mut egui::Ui,
    state: &mut AppState,
    paths: &[PathBuf],
    can_remove: bool,
    select_hint: &str,
) -> (Option<usize>, Option<usize>) {
    let mut to_remove = None;
    let mut to_select = None;

    for (idx, path) in paths.iter().enumerate() {
        let filename = path.file_name().unwrap_or_default().to_string_lossy();

        ui.horizontal(|ui| {
            if let Some(f) = state.file_thumbs.get(path) {
                if let Some(tex) = &f.tex {
                    ui.add(egui::Image::new(tex).fit_to_exact_size(egui::Vec2::new(96.0, 54.0)));
                }
            }

            let is_current = idx == state.current_input_index;

            if is_current {
                ui.label(RichText::new("▶").color(ACCENT));
            } else {
                ui.label(" ");
            }

            // Clickable filename: switch the active file (probe + fresh A-B).
            let name_resp = ui.add(
                egui::Label::new(RichText::new(filename).color(if is_current { ACCENT } else { TEXT_MUTED }))
                    .sense(egui::Sense::click()),
            );
            if name_resp.clicked() && !is_current {
                to_select = Some(idx);
            }
            if name_resp.hovered() && !is_current {
                name_resp.on_hover_text(select_hint);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(can_remove, egui::Button::new("X")).clicked() {
                    to_remove = Some(idx);
                }
            });
        });
    }

    (to_remove, to_select)
}

/// Apply a queued row removal (probe refresh + preview reset).
fn apply_removal(state: &mut AppState, idx: usize) {
    let lang = state.lang;
    let removed: Option<PathBuf> = state.input_paths.get(idx).cloned();
    let was_current = idx == state.current_input_index;
    state.input_paths.remove(idx);
    // Drop the cached thumbnail so it can't leak or go stale.
    if let Some(p) = removed {
        state.file_thumbs.remove(&p);
    }

    if state.input_paths.is_empty() {
        // Full reset: no stale duration / badges / A-B points / status left
        // behind, and the player is stopped so no orphaned audio keeps playing.
        state.probe_success = false;
        state.current_input_index = 0;
        state.input_duration_sec = 0.0;
        state.input_bitrate_kbps = 0;
        state.audio_bitrate_kbps_detected = 0;
        state.input_size_mb = 0.0;
        state.input_codec.clear();
        state.input_resolution.clear();
        state.input_width = 0;
        state.input_height = 0;
        state.has_audio_stream = false;
        state.has_video_stream = false;
        state.cut_in_sec = 0.0;
        state.cut_out_sec = 0.0;
        state.audio_cut_in_sec = 0.0;
        state.audio_cut_out_sec = 0.0;
        state.player.clear();
        state.status_msg = crate::i18n::tr(lang).system_ready.to_string();
    } else {
        if idx < state.current_input_index {
            state.current_input_index -= 1;
        } else if was_current {
            state.current_input_index = state.current_input_index.min(state.input_paths.len() - 1);
            // Drop the stale preview of the removed file.
            state.player.clear();
        }
        crate::ffmpeg::probe_input(state);
    }
}
/// Apply a queued row selection: switch active file with a fresh timeline
/// context (probe + full-range A-B + cleared delete list).
fn apply_selection(state: &mut AppState, idx: usize) {
    if idx >= state.input_paths.len() || idx == state.current_input_index {
        return;
    }
    state.current_input_index = idx;
    crate::ffmpeg::probe_input(state);
    state.cut_in_sec = 0.0;
    state.cut_out_sec = state.input_duration_sec;
    state.audio_cut_in_sec = 0.0;
    state.audio_cut_out_sec = state.input_duration_sec;
    state.cut_delete_ranges.clear();
    state.cut_undo_stack.clear();
    state.cut_redo_stack.clear();
    state.on_input_selected();
}
pub fn file_card(ui: &mut egui::Ui, state: &mut AppState) {
    let t = crate::i18n::tr(state.lang);
    if state.input_paths.is_empty() {
        // Empty state: hint that drag & drop works.
        egui::Frame::none()
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::symmetric(12.0, 14.0))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t.drop_hint_title).size(15.0).strong().color(TEXT_MUTED));
                    ui.add_space(4.0);
                    ui.label(RichText::new(t.drop_hint_desc).size(12.0).color(TEXT_MUTED));
                });
            });
        return;
    }

    let paths: Vec<_> = state.input_paths.clone();
    for p in &paths {
        ensure_thumbnail(ui.ctx(), state, p);
    }

    egui::Frame::none()
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            ui.label(RichText::new(format!("{} ({} db)", t.selected_files_fmt, state.input_paths.len())).strong());
            ui.add_space(8.0);

            // Inner scroll ONLY for long lists. With a few files a nested
            // ScrollArea would swallow the mouse wheel (page feels stuck),
            // so short lists render plainly and the wheel reaches the page.
            // Removal is disabled while a batch is running (index shift would
            // corrupt the queue).
            let running = state.process_progress.lock().unwrap().running;
            let (to_remove, to_select) = if paths.len() > 6 {
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| file_rows(ui, state, &paths, !running, t.select_file_hint))
                    .inner
            } else {
                file_rows(ui, state, &paths, !running, t.select_file_hint)
            };

            if let Some(idx) = to_remove {
                apply_removal(state, idx);
            } else if let Some(idx) = to_select {
                // Selection is disabled while a batch is running (same reason).
                if !running {
                    apply_selection(state, idx);
                }
            }

            // Show details for the current active file
            if state.probe_success && state.input_paths.len() > 0 {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{:.2} MB", state.input_size_mb)).color(TEXT_MUTED).size(11.0));
                    ui.label(RichText::new("•").color(TEXT_MUTED));
                    ui.label(RichText::new(format!("{:.1}s", state.input_duration_sec)).color(TEXT_MUTED).size(11.0));

                    if !state.input_codec.is_empty() {
                        ui.label(RichText::new("•").color(TEXT_MUTED));
                        crate::theme::badge(ui, &state.input_codec, ACCENT);
                    }

                    if !state.input_resolution.is_empty() {
                        ui.add_space(4.0);
                        crate::theme::badge(ui, &state.input_resolution, ACCENT);
                    }

                    if !state.has_video_stream && state.has_audio_stream {
                        ui.add_space(4.0);
                        crate::theme::badge(ui, &format!("🎵 {}k", state.audio_bitrate_kbps_detected), ACCENT);
                    }
                });
            }
        });
}
