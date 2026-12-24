use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED};
use crate::i18n::tr;
use crate::preview::fmt_time;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    styled_group(ui, |ui| {
        ui.radio_value(&mut state.active_tool, ActiveTool::Fixer, t.quick_fix_label);
        ui.add_space(4.0);
        section_header(ui, t.fixer_title);
        ui.label(RichText::new(t.fixer_desc).size(12.0));
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        ui.radio_value(&mut state.active_tool, ActiveTool::Subtitle, t.subtitle_burn_label);
        ui.add_space(4.0);
        section_header(ui, t.subtitle_title);
        ui.label(RichText::new(t.subtitle_desc).size(12.0));
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            if ui.button(t.select_subtitle).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Subtitle", &["srt", "vtt", "ass", "ssa"])
                    .pick_file()
                {
                    let entries = crate::subtitles::parse_srt(&path);
                    state.subtitle_entries = entries;
                    state.subtitle_loaded_path = Some(path.clone());
                    state.subtitle_path = Some(path);
                    state.subtitle_selected = None;
                    // Sub file handy → burn-in-combine defaults ON.
                    state.subtitle_burn_in_convert = true;
                }
            }
            if let Some(p) = &state.subtitle_path {
                ui.label(RichText::new(format!("{} ({} sor)", p.file_name().unwrap_or_default().to_string_lossy(), state.subtitle_entries.len())).color(TEXT_MUTED).size(11.0));
            } else {
                ui.label(RichText::new(t.no_subtitle).color(TEXT_MUTED));
            }
        });

        egui::Grid::new("subtitle_base_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label(t.font_size_label);
            ui.add(egui::Slider::new(&mut state.subtitle_font_size, 12..=200));
            ui.end_row();
        });
        ui.label(RichText::new(t.burn_quality_hint).color(TEXT_MUTED).size(11.0));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t.subtitle_offset_label).color(TEXT_MUTED).size(11.0));
            ui.add(egui::DragValue::new(&mut state.subtitle_offset_sec).speed(0.1).range(-60.0..=60.0));
            if ui.button("0").clicked() {
                state.subtitle_offset_sec = 0.0;
            }
            if ui.button(t.subtitle_save_shifted).clicked() {
                if !state.subtitle_entries.is_empty() {
                    if let Some(out) = rfd::FileDialog::new().add_filter("SRT", &["srt"]).save_file() {
                        if crate::subtitles::write_shifted_srt(&state.subtitle_entries, state.subtitle_offset_sec, &out).is_ok() {
                            state.status_msg = t.subtitle_saved_msg.to_string();
                        }
                    }
                }
            }
            // Safety net for lane/text edits: re-parse the source file.
            if ui.button(t.subtitle_reload).clicked() {
                if let Some(src) = state.subtitle_loaded_path.clone() {
                    state.subtitle_entries = crate::subtitles::parse_srt(&src);
                    state.subtitle_selected = None;
                }
            }
        });

        ui.add_space(6.0);

        // ── Style: position (real video pixels), box toggle + opacity ──
        section_header(ui, t.sub_style_title);
        egui::Grid::new("subtitle_style_grid").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label(t.sub_margin_v_label);
            ui.add(egui::Slider::new(&mut state.subtitle_margin_v_px, 0..=400));
            ui.end_row();

            ui.label(t.sub_margin_h_label);
            ui.add(egui::Slider::new(&mut state.subtitle_margin_h_px, 0..=600));
            ui.end_row();

            ui.label(t.sub_box_label);
            ui.checkbox(&mut state.subtitle_box, "");
            ui.end_row();

            if state.subtitle_box {
                ui.label(t.sub_box_opacity);
                ui.add(egui::Slider::new(&mut state.subtitle_box_opacity, 0.1..=1.0));
                ui.end_row();
            }
        });
        ui.add_space(4.0);

        // ── Live preview: load current video into shared player, overlay active line ──
        section_header(ui, t.subtitle_preview_title);
        let ffmpeg = state.get_ffmpeg_path();
        if let Some(path) = state.input_paths.get(state.current_input_index).cloned() {
            let first_load = state.player.loaded_path.as_ref() != Some(&path);
            let dims_ready = state.input_width > 0 && (state.player.src_w != state.input_width || state.player.src_h != state.input_height);
            if first_load || dims_ready {
                state.player.load(path, state.input_width, state.input_height, state.input_duration_sec, ffmpeg);
            }
            state.player.duration = state.input_duration_sec;
        }
        // Subtitle timing needs the ORIGINAL track.
        state.player.set_replace_preview(None, 0.0);

        if state.subtitle_entries.is_empty() {
            if state.subtitle_path.is_some() {
                ui.label(RichText::new(t.subtitle_no_preview).color(crate::theme::WARNING).size(11.0));
            } else {
                ui.label(RichText::new(t.subtitle_no_preview).color(TEXT_MUTED).size(11.0));
            }
        } else {
            ui.horizontal(|ui| {
                let play_label = if state.player.playing { t.pause } else { t.play };
                let play_btn = egui::Button::new(play_label).min_size(egui::Vec2::new(112.0, 0.0));
                if ui.add(play_btn).clicked() {
                    state.player.set_playing(!state.player.playing);
                }
                if ui.button("⏮").clicked() {
                    state.player.seek(0.0);
                }
                ui.label(RichText::new(fmt_time(state.player.position)).monospace().color(TEXT_MUTED));
                if let Some(cur) = crate::subtitles::current_subtitle(&state.subtitle_entries, state.player.position, 0.0) {
                    ui.label(RichText::new(format!("SRT: {}", fmt_time(cur.start_sec))).color(TEXT_MUTED).size(11.0));
                }
            });
            // Timeline scrub
            let mut pos = state.player.position;
            ui.add(egui::Slider::new(&mut pos, 0.0..=state.player.duration.max(0.001)).text(""));
            if (pos - state.player.position).abs() > 0.001 {
                state.player.seek(pos);
            }

            // Video frame WITH the burn preview overlay (same style as export).
            crate::widgets::burn_overlay::show_video_with_subtitle(ui, state, 300.0);

            // ── Selected-line editor (timing lane lives in the Cut tab) ──
            let n = state.subtitle_entries.len();
            if n == 0 {
                ui.label(RichText::new(t.sub_select_hint).color(TEXT_MUTED).size(11.0));
            } else {
                let mut sel = state.subtitle_selected.unwrap_or(0).min(n - 1);
                ui.horizontal(|ui| {
                    if ui.button("<").clicked() {
                        sel = (sel + n - 1) % n;
                    }
                    ui.label(RichText::new(format!("{}/{}", sel + 1, n)).monospace().color(TEXT_MUTED));
                    if ui.button(">").clicked() {
                        sel = (sel + 1) % n;
                    }
                    ui.separator();
                    if ui.button(t.sub_delete).clicked() {
                        state.subtitle_entries.remove(sel);
                        let m = state.subtitle_entries.len();
                        state.subtitle_selected = if m == 0 { None } else { Some(sel.min(m - 1)) };
                    }
                });
                state.subtitle_selected = Some(sel);
                let dur_max = state.player.duration.max(state.input_duration_sec).max(0.001);
                if let Some(e) = state.subtitle_entries.get_mut(sel) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t.sub_start).color(TEXT_MUTED));
                        ui.add(egui::DragValue::new(&mut e.start_sec).speed(0.1).range(0.0..=dur_max));
                        ui.label(RichText::new(t.sub_end).color(TEXT_MUTED));
                        ui.add(egui::DragValue::new(&mut e.end_sec).speed(0.1).range(0.0..=dur_max));
                    });
                    if e.end_sec < e.start_sec + 0.2 {
                        e.end_sec = e.start_sec + 0.2;
                    }
                    ui.label(RichText::new(t.sub_text).color(TEXT_MUTED));
                    ui.add(egui::TextEdit::multiline(&mut e.text).desired_rows(2));
                }
            }
        }
    });
}
