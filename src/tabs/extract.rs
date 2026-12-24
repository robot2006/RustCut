use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, SUCCESS};
use crate::i18n::tr;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.set_output).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Audio", &["mp3"])
                    .save_file()
                {
                    state.output_path_mp3 = Some(path);
                }
            }
            if let Some(p) = &state.output_path_mp3 {
                ui.label(p.to_string_lossy());
            }
        });
    });

    styled_group(ui, |ui| {
        section_header(ui, t.audio_label);
        ui.horizontal(|ui| {
            ui.radio_value(&mut state.extract_mode, ExtractMode::SameAsSource, t.same_as_source);
            ui.radio_value(&mut state.extract_mode, ExtractMode::Custom, t.custom_quality);
        });

        if state.extract_mode == ExtractMode::Custom {
            ui.add(egui::Slider::new(&mut state.mp3_quality, 0..=9).text(t.best_hint));
        } else if state.probe_success {
            ui.label(
                RichText::new(t.target_match_fmt.replace("{}", &state.audio_bitrate_kbps_detected.to_string()))
                    .color(SUCCESS)
            );
        }
    });
}
