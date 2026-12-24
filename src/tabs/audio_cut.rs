use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED};
use crate::i18n::tr;
use crate::widgets::timeline::{timeline, TimelineCtx};
use crate::preview::fmt_time;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    ui.label(RichText::new(t.audio_cut_hint).color(TEXT_MUTED).size(12.0));
    ui.add_space(4.0);

    // Load player for current file (works for audio-only too: video thread idles, audio plays)
    let ffmpeg = state.get_ffmpeg_path();
    if let Some(path) = state.input_paths.get(state.current_input_index).cloned() {
        let first_load = state.player.loaded_path.as_ref() != Some(&path);
        if first_load {
            state.player.load(path.clone(), state.input_width, state.input_height, state.input_duration_sec, ffmpeg);
            if first_load && state.audio_cut_out_sec <= 0.0 {
                state.audio_cut_in_sec = 0.0;
                state.audio_cut_out_sec = state.input_duration_sec;
            }
        }
        state.player.duration = state.input_duration_sec;
    }

    // This tab auditions the CURRENT file itself: never the Convert-tab
    // replacement.
    state.player.set_replace_preview(None, 0.0);

    let dur = state.input_duration_sec.max(0.001);
    state.audio_cut_in_sec = state.audio_cut_in_sec.clamp(0.0, state.input_duration_sec.max(0.0));
    state.audio_cut_out_sec = state.audio_cut_out_sec.clamp(0.0, state.input_duration_sec.max(0.0));
    if state.audio_cut_in_sec >= state.audio_cut_out_sec && state.input_duration_sec > 0.0 {
        state.audio_cut_out_sec = (state.audio_cut_in_sec + 0.1).min(state.input_duration_sec);
    }

    // Transport
    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            let play_label = if state.player.playing { t.pause } else { t.play };
            let play_btn = egui::Button::new(play_label).min_size(egui::Vec2::new(112.0, 0.0));
            if ui.add(play_btn).clicked() {
                let p = state.player.playing;
                state.player.play_until = None;
                state.player.set_playing(!p);
            }
            if ui.button(t.play_segment).clicked() {
                if state.audio_cut_out_sec > state.audio_cut_in_sec {
                    state.player.play_until = Some(state.audio_cut_out_sec);
                    state.player.seek(state.audio_cut_in_sec);
                    state.player.set_playing(true);
                }
            }
            ui.separator();
            ui.label(RichText::new(format!("{} / {}", fmt_time(state.player.position), fmt_time(state.player.duration))).monospace().color(TEXT_MUTED));
        });
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        let res = timeline(
            ui,
            TimelineCtx {
                position: state.player.position,
                duration: state.player.duration.max(0.001),
                in_sec: state.audio_cut_in_sec,
                out_sec: state.audio_cut_out_sec,
                thumbs: None,
                delete_ranges: &[],
            },
        );
        if let Some(pos) = res.new_position {
            state.player.seek(pos);
        }
        if let Some(v) = res.new_in {
            state.audio_cut_in_sec = v.clamp(0.0, state.input_duration_sec.max(0.0));
        }
        if let Some(v) = res.new_out {
            state.audio_cut_out_sec = v.clamp(0.0, state.input_duration_sec.max(0.0));
        }
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.set_in).clicked() {
                state.audio_cut_in_sec = state.player.position;
            }
            if ui.button(t.set_out).clicked() {
                state.audio_cut_out_sec = state.player.position;
            }
            ui.separator();
            ui.label(RichText::new(t.in_label).color(TEXT_MUTED));
            ui.add(egui::DragValue::new(&mut state.audio_cut_in_sec).speed(0.1).range(0.0..=dur));
            ui.label(RichText::new(t.out_label).color(TEXT_MUTED));
            ui.add(egui::DragValue::new(&mut state.audio_cut_out_sec).speed(0.1).range(0.0..=dur));
        });
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        section_header(ui, t.audio_format_label);
        ui.horizontal(|ui| {
            ui.radio_value(&mut state.audio_cut_format, "mp3".to_string(), "MP3");
            ui.radio_value(&mut state.audio_cut_format, "wav".to_string(), "WAV");
            ui.radio_value(&mut state.audio_cut_format, "m4a".to_string(), "M4A");
            ui.radio_value(&mut state.audio_cut_format, "flac".to_string(), "FLAC");
        });
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.select_folder).clicked() {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    state.audio_cut_output_dir = Some(folder);
                }
            }
            if let Some(p) = &state.audio_cut_output_dir {
                ui.label(p.to_string_lossy());
            } else {
                ui.label(RichText::new(t.auto_folder).color(TEXT_MUTED));
            }
        });
    });
}
