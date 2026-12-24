use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED};
use crate::i18n::tr;

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    styled_group(ui, |ui| {
        section_header(ui, t.chunk_size);
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut state.split_chunk_size_mb).speed(10.0));
            ui.label("MB");
        });
        ui.label(RichText::new(t.fat32_hint).color(TEXT_MUTED));
    });
    
    ui.add_space(8.0);

    styled_group(ui, |ui| {
        if ui.button(t.select_folder).clicked() {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                state.output_dir_split = Some(folder);
            }
        }
        if let Some(p) = &state.output_dir_split {
            ui.label(p.to_string_lossy());
        }
    });
}
