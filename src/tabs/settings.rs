use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED, SUCCESS, ERROR_CLR};
use crate::i18n::tr;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    styled_group(ui, |ui| {
        section_header(ui, t.language_label);
        ui.horizontal(|ui| {
            let mut lang_changed = false;
            if ui.radio_value(&mut state.lang, Language::Hungarian, "Magyar").changed() {
                lang_changed = true;
            }
            if ui.radio_value(&mut state.lang, Language::English, "English").changed() {
                lang_changed = true;
            }
            if lang_changed {
                state.save_language();
                if state.status_msg.starts_with("\u{26a1}") {
                    state.status_msg = if state.lang == Language::English {
                        "\u{26a1} System ready".to_string()
                    } else {
                        "\u{26a1} Rendszer k\u{00e9}sz".to_string()
                    };
                }
            }
        });
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        section_header(ui, t.build_mode_label);
        ui.horizontal(|ui| {
            if AppState::is_bundled_build() {
                ui.label(RichText::new(t.bundled_label).color(SUCCESS).strong());
            } else {
                ui.label(RichText::new(t.lightweight_label).color(TEXT_MUTED).strong());
            }
        });
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        section_header(ui, t.ffmpeg_path_label);
        
        if AppState::is_bundled_build() {
            ui.label(RichText::new("A beágyazott FFmpeg fájlokat használja. Nincs szükség beállításra. / Using bundled FFmpeg binaries. No setup needed.").color(TEXT_MUTED));
        } else {
            ui.horizontal(|ui| {
                ui.horizontal(|ui| {
                    if ui.button(t.select_ffmpeg_folder).clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            state.ffmpeg_path = Some(folder);
                            state.save_ffmpeg_path();
                        }
                    }
                    if state.ffmpeg_path.is_some() {
                        if ui.button("X (Visszaállítás)").clicked() {
                            state.ffmpeg_path = None;
                            state.save_ffmpeg_path();
                        }
                    }
                });
                
                if let Some(p) = &state.ffmpeg_path {
                    ui.label(p.to_string_lossy());
                }
            });
            
            ui.add_space(4.0);
            
            let ffmpeg = state.get_ffmpeg_path();
            let ffprobe = state.get_ffprobe_path();
            
            if ffmpeg.exists() && ffprobe.exists() {
                ui.label(RichText::new(t.path_valid).color(SUCCESS));
            } else if state.ffmpeg_path.is_some() {
                ui.label(RichText::new(t.path_invalid).color(ERROR_CLR));
            } else {
                ui.label(RichText::new("Kérjük, válaszd ki azt a mappát, ahol az ffmpeg.exe és ffprobe.exe található. / Please select the folder containing ffmpeg.exe and ffprobe.exe.").color(TEXT_MUTED).size(11.0));
            }
        }
    });

    ui.add_space(8.0);

    styled_group(ui, |ui| {
        section_header(ui, t.about_label);
        ui.label(RichText::new(t.version_info).strong());
        ui.label(RichText::new(t.app_desc).color(TEXT_MUTED));
    });
}
