use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED};
use crate::i18n::tr;
use crate::widgets::timeline::{timeline, TimelineCtx};
use crate::widgets::audio_track::{cut_audio_lane, CutAudioLaneCtx};
use crate::widgets::subtitle_lane::{subtitle_lane, SubtitleLaneCtx};
use crate::preview::fmt_time;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    // Load / refresh the player for the current file
    let ffmpeg = state.get_ffmpeg_path();
    if let Some(path) = state.input_paths.get(state.current_input_index).cloned() {
        let first_load = state.player.loaded_path.as_ref() != Some(&path);
        let dims_ready = state.input_width > 0 && (state.player.src_w != state.input_width || state.player.src_h != state.input_height);
        if first_load || dims_ready {
            state.player.load(
                path.clone(),
                state.input_width,
                state.input_height,
                state.input_duration_sec,
                ffmpeg,
            );
            if first_load && state.cut_out_sec <= 0.0 {
                state.cut_out_sec = state.input_duration_sec;
            }
        }
        state.player.duration = state.input_duration_sec;
    }

    // Replacement-audio audition: the preview plays the replacement at the
    // shared offset (not the original track), so alignment is audible.
    if state.player.is_loaded() {
        let rp = state.replace_audio_path.clone();
        let off = state.replace_audio_offset_sec;
        state.player.set_replace_preview(rp, off);
    } else {
        state.player.set_replace_preview(None, 0.0);
    }

    let dur = state.input_duration_sec.max(0.001);
    state.cut_in_sec = state.cut_in_sec.clamp(0.0, state.input_duration_sec.max(0.0));
    state.cut_out_sec = state.cut_out_sec.clamp(0.0, state.input_duration_sec.max(0.0));
    if state.cut_in_sec >= state.cut_out_sec && state.input_duration_sec > 0.0 {
        state.cut_out_sec = (state.cut_in_sec + 0.1).min(state.input_duration_sec);
    }

    // ── Keyboard shortcuts ──
    // Space toggles play/pause (always). ← / → seek ±5 s, but only when no
    // text/number widget is focused so typing in the A/B DragValues still works.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
        let p = state.player.playing;
        state.player.play_until = None;
        state.player.set_playing(!p);
    }
    let focused = ui.memory(|m| m.focused().is_some());
    if !focused {
        let mut seek_delta = None;
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                seek_delta = Some(-5.0);
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                seek_delta = Some(5.0);
            }
        });
        if let Some(d) = seek_delta {
            let target = (state.player.position + d).clamp(0.0, state.player.duration.max(0.0));
            state.player.seek(target);
        }
    }

    // ── Video display ──
    styled_group(ui, |ui| {
        section_header(ui, t.preview_title);
        if let Some(tex) = &state.player.texture {
            let max = egui::Vec2::new(ui.available_width().max(100.0), 420.0);
            let _ = ui.add(egui::Image::new(tex).max_size(max).maintain_aspect_ratio(true));
            // Burn-style subtitle overlay on the video — the exact same
            // WYSIWYG renderer the Tools tab uses (size/margins/box/opacity
            // from the shared style, so preview == export everywhere).
            crate::widgets::burn_overlay::show_video_with_subtitle(ui, state, 420.0);
        } else {
            ui.label(RichText::new(t.no_preview).color(TEXT_MUTED));
        }

        if state.player.audio_failed {
            ui.label(RichText::new(t.no_audio_warning).color(crate::theme::WARNING));
        }

        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            if ui.button(t.to_start).clicked() {
                state.player.play_until = None;
                state.player.seek(0.0);
            }
            let play_label = if state.player.playing { t.pause } else { t.play };
            // Fixed min width: "Lejátszás" / "Szünet" differ in length, without
            // this the whole row (slider + time readout) shifts on every toggle.
            let play_btn = egui::Button::new(play_label).min_size(egui::Vec2::new(112.0, 0.0));
            if ui.add(play_btn).clicked() {
                let p = state.player.playing;
                state.player.play_until = None;
                state.player.set_playing(!p);
                ui.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
            if ui.button(t.step_forward).clicked() {
                state.player.seek((state.player.position + 10.0).min(state.player.duration.max(0.0)));
            }
            // Frame-step ±1/25 s (preview runs at 25 fps)
            if ui.button("◀ 1f").clicked() {
                state.player.seek((state.player.position - 0.04).max(0.0));
            }
            if ui.button("1f ▶").clicked() {
                state.player.seek((state.player.position + 0.04).min(state.player.duration.max(0.0)));
            }
            if ui.button(t.play_segment).clicked() {
                if state.cut_out_sec > state.cut_in_sec {
                    state.player.play_until = Some(state.cut_out_sec);
                    state.player.seek(state.cut_in_sec);
                    state.player.set_playing(true);
                    ui.memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                }
            }
            ui.separator();
            let mut vol = state.player.volume;
            ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).text(t.volume_label));
            state.player.set_volume(vol);
            ui.separator();
            ui.label(
                RichText::new(format!("{} / {}", fmt_time(state.player.position), fmt_time(state.player.duration)))
                    .monospace().color(TEXT_MUTED),
            );
        });
    });

    ui.add_space(8.0);

    // ── Timeline ──
    styled_group(ui, |ui| {
        let res = timeline(
            ui,
            TimelineCtx {
                position: state.player.position,
                duration: state.player.duration.max(0.001),
                in_sec: state.cut_in_sec,
                out_sec: state.cut_out_sec,
                thumbs: state.player.sheet_tex.as_ref(),
                delete_ranges: &state.cut_delete_ranges,
            },
        );
        if let Some(pos) = res.new_position {
            state.player.seek(pos);
        }
        if let Some(v) = res.new_in {
            state.cut_in_sec = v.clamp(0.0, state.input_duration_sec.max(0.0));
        }
        if let Some(v) = res.new_out {
            state.cut_out_sec = v.clamp(0.0, state.input_duration_sec.max(0.0));
        }
        if state.cut_in_sec >= state.cut_out_sec && state.input_duration_sec > 0.0 {
            if res.new_in.is_some() {
                state.cut_out_sec = (state.cut_in_sec + 0.1).min(state.input_duration_sec);
            } else if res.new_out.is_some() {
                state.cut_in_sec = (state.cut_out_sec - 0.1).max(0.0);
            }
        }
    });

    ui.add_space(8.0);

    // ── Audio lane (under the video lane, same time axis) ──
    styled_group(ui, |ui| {
        section_header(ui, t.audio_lane_title);

        // Replacement audio (draggable, shared offset with Convert) or the
        // original track (locked to the video).
        let lane_is_replace = state.replace_audio_path.is_some();
        let lane_src_opt: Option<std::path::PathBuf> = if lane_is_replace {
            state.replace_audio_path.clone()
        } else if state.has_audio_stream {
            state.input_paths.get(state.current_input_index).cloned()
        } else {
            None
        };
        let lane_audio_dur = if lane_is_replace {
            state.replace_audio_duration_sec.max(0.0)
        } else if state.has_audio_stream {
            state.input_duration_sec.max(0.0)
        } else {
            0.0
        };

        // Waveform cache: regenerate when the source changes, upload when ready.
        if state.audio_wave_for.as_ref() != lane_src_opt.as_ref() {
            state.audio_wave_tex = None;
            state.audio_wave_png = None;
            state.audio_wave_loading = false;
            state.audio_wave_for = lane_src_opt.clone();
        }
        if lane_src_opt.is_some() {
            crate::ffmpeg::ensure_audio_wave(state);
            if state.audio_wave_tex.is_none() && state.audio_wave_loading {
                if let Some(png) = state.audio_wave_png.clone() {
                    if png.exists() {
                        if let Ok(img) = image::open(&png) {
                            let rgba = img.into_rgba8();
                            let size = [rgba.width() as usize, rgba.height() as usize];
                            let pixels: Vec<egui::Color32> = rgba.into_raw()
                                .chunks_exact(4)
                                .map(|c| egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
                                .collect();
                            state.audio_wave_tex = Some(ui.ctx().load_texture(
                                "cut_wave",
                                egui::ColorImage { size, pixels },
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                        state.audio_wave_loading = false;
                    }
                }
            }
        }

        let lane_label = if lane_src_opt.is_none() {
            t.no_audio_lane
        } else if lane_is_replace {
            t.replace_lane_label
        } else {
            t.orig_audio_label
        };
        let (lo, hi) = crate::state::replace_offset_limits(
            state.input_duration_sec,
            lane_audio_dur,
        );
        let res = cut_audio_lane(
            ui,
            CutAudioLaneCtx {
                video_duration: state.player.duration.max(0.001),
                audio_duration: lane_audio_dur,
                offset_sec: if lane_is_replace { state.replace_audio_offset_sec } else { 0.0 },
                position: state.player.position,
                wave: state.audio_wave_tex.as_ref(),
                wave_loading: state.audio_wave_loading,
                draggable: lane_is_replace && lane_audio_dur > 0.0,
                min_offset: lo,
                delete_ranges: &state.cut_delete_ranges,
                lane_label,
            },
        );
        if let Some(v) = res.new_offset {
            state.replace_audio_offset_sec = v.clamp(lo, hi);
        }
        // Re-audition from the playhead when a drag is released.
        if res.drag_finished && state.player.playing {
            state.player.restart_audio();
        }
        // Numeric offset as well (shared with the Convert tab lane).
        if lane_is_replace && lane_audio_dur > 0.0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.replace_offset_label).color(TEXT_MUTED));
                ui.add(egui::DragValue::new(&mut state.replace_audio_offset_sec).speed(0.05).range(lo..=hi));
                if ui.button("0").clicked() {
                    state.replace_audio_offset_sec = 0.0;
                }
                ui.separator();
                // Drop the replacement here too: restores the original track.
                if ui.button(t.clear_replace).clicked() {
                    state.replace_audio_path = None;
                    state.replace_audio_duration_sec = 0.0;
                    state.replace_audio_offset_sec = 0.0;
                }
            });
        } else if lane_src_opt.is_none() {
            ui.label(RichText::new(t.no_audio_lane).color(TEXT_MUTED).size(11.0));
        }
    });

    ui.add_space(8.0);

    // ── Subtitle lane (3rd lane, same time axis: drag = move, edges = resize) ──
    styled_group(ui, |ui| {
        section_header(ui, t.sub_lane_title);
        ui.horizontal_wrapped(|ui| {
            if ui.button(t.select_subtitle).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Subtitle", &["srt"])
                    .pick_file()
                {
                    let entries = crate::subtitles::parse_srt(&path);
                    state.subtitle_entries = entries;
                    state.subtitle_loaded_path = Some(path.clone());
                    state.subtitle_path = Some(path);
                    state.subtitle_selected = None;
                }
            }
            if let Some(p) = &state.subtitle_path {
                ui.label(RichText::new(format!("{} ({} sor)", p.file_name().unwrap_or_default().to_string_lossy(), state.subtitle_entries.len())).color(TEXT_MUTED).size(11.0));
                if ui.button("X").clicked() {
                    state.subtitle_path = None;
                    state.subtitle_loaded_path = None;
                    state.subtitle_entries.clear();
                    state.subtitle_selected = None;
                }
            } else {
                ui.label(RichText::new(t.no_subtitle).color(TEXT_MUTED));
            }
            if ui.button(t.goto_subtitle).clicked() {
                state.current_tab = AppTab::Tools;
                state.active_tool = ActiveTool::Subtitle;
            }
        });
        if state.subtitle_entries.is_empty() {
            ui.label(RichText::new(t.subtitle_no_preview).color(TEXT_MUTED).size(11.0));
        } else {
            let lane_res = subtitle_lane(
                ui,
                SubtitleLaneCtx {
                    duration: state.player.duration.max(0.001),
                    entries: &state.subtitle_entries,
                    offset_sec: state.subtitle_offset_sec,
                    position: state.player.position,
                    selected: state.subtitle_selected,
                },
            );
            if let Some(i) = lane_res.select {
                state.subtitle_selected = Some(i);
            }
            if let Some((i, s, e)) = lane_res.time_edit {
                if let Some(en) = state.subtitle_entries.get_mut(i) {
                    en.start_sec = s.max(0.0);
                    en.end_sec = e.max(en.start_sec + 0.2);
                }
                state.subtitle_selected = Some(i);
            }
            // Compact readout of the selected line (full text edit lives in Tools).
            if let Some(sel) = state.subtitle_selected {
                if let Some(en) = state.subtitle_entries.get(sel) {
                    let first = en.text.lines().next().unwrap_or("");
                    ui.label(
                        RichText::new(format!(
                            "{}/{} | {} - {} | {}",
                            sel + 1,
                            state.subtitle_entries.len(),
                            fmt_time(en.start_sec + state.subtitle_offset_sec),
                            fmt_time(en.end_sec + state.subtitle_offset_sec),
                            first
                        ))
                        .monospace()
                        .color(TEXT_MUTED)
                        .size(11.0),
                    );
                }
            }
        }
    });

    ui.add_space(8.0);

    // ── A / B points ──
    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.set_in).clicked() {
                state.cut_in_sec = state.player.position;
            }
            if ui.button(t.set_out).clicked() {
                state.cut_out_sec = state.player.position;
            }
            ui.separator();
            ui.label(RichText::new(t.in_label).color(TEXT_MUTED));
            ui.add(egui::DragValue::new(&mut state.cut_in_sec).speed(0.1).range(0.0..=dur));
            ui.label(RichText::new(t.out_label).color(TEXT_MUTED));
            ui.add(egui::DragValue::new(&mut state.cut_out_sec).speed(0.1).range(0.0..=dur));
        });
    });

    ui.add_space(8.0);

    // ── Delete ranges + undo/redo ──
    styled_group(ui, |ui| {
        section_header(ui, t.delete_list_title);
        ui.horizontal_wrapped(|ui| {
            if ui.button(t.mark_delete).clicked() {
                let (a, b) = (state.cut_in_sec, state.cut_out_sec);
                state.cut_add_range(a, b);
            }
            ui.separator();
            if ui.add_enabled(!state.cut_undo_stack.is_empty(), egui::Button::new(t.undo_label)).clicked() {
                state.cut_undo();
            }
            if ui.add_enabled(!state.cut_redo_stack.is_empty(), egui::Button::new(t.redo_label)).clicked() {
                state.cut_redo();
            }
            if ui.button(t.clear_ranges).clicked() {
                state.cut_clear_ranges();
            }
        });
        if state.cut_delete_ranges.is_empty() {
            ui.label(RichText::new(t.empty_ranges).color(TEXT_MUTED).size(11.0));
        } else {
            let rows = state.cut_delete_ranges.clone();
            for (i, (s, e)) in rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} - {}", fmt_time(*s), fmt_time(*e)))
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                    if ui.button("X").clicked() {
                        state.cut_remove_range(i);
                    }
                });
            }
        }
        if state.cut_delete_ranges.is_empty() {
            ui.label(RichText::new(t.ranges_hint).color(TEXT_MUTED).size(11.0));
        }
        // Encode info: multi-cut always re-encodes with the Convert-tab choice.
        ui.label(RichText::new(format!("{}: {}", t.hardware_codec, crate::ffmpeg::encoder_name(state))).color(TEXT_MUTED).size(11.0));
    });

    ui.add_space(8.0);

    // ── Output folder ──
    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.select_folder).clicked() {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    state.cut_output_dir = Some(folder);
                }
            }
            if let Some(p) = &state.cut_output_dir {
                ui.label(p.to_string_lossy());
            } else {
                ui.label(RichText::new(t.auto_folder).color(TEXT_MUTED));
            }
        });
    });

    // Preview with deletes skipped: hop over committed ranges while playing
    // (segment audition via play_until is exempt on purpose).
    // With replacement armed the VIDEO jumps but the replacement bed keeps
    // playing straight — exactly like the export lays it.
    if state.player.playing
        && state.player.play_until.is_none()
        && !state.cut_delete_ranges.is_empty()
    {
        let pos = state.player.position;
        let mut jump: Option<f64> = None;
        for (s, e) in &state.cut_delete_ranges {
            if pos >= *s && pos < *e {
                jump = Some(*e);
                break;
            }
        }
        if let Some(j) = jump {
            let j = j.min(state.input_duration_sec.max(0.0));
            if state.replace_audio_path.is_some() {
                state.player.seek_video_only(j);
            } else {
                state.player.seek(j);
            }
        }
    }
}
