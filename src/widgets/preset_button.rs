use eframe::egui::{self, Rounding, Stroke, Vec2};
use crate::theme::{BG_ELEVATED, BORDER, WARNING, TEXT_MUTED};
use crate::i18n::tr;
use crate::state::Language;

pub fn preset_card(ui: &mut egui::Ui, title: &str, desc: &str, icon: &str, hover_color: egui::Color32) -> egui::Response {
    // Fixed width so preset cards don't push against the scrollbar
    let width = 320.0_f32.min(ui.available_width() - 8.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 48.0), egui::Sense::click());
    
    let is_hovered = response.hovered();
    
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().visuals.clone();
        
        let bg_color = if is_hovered {
            visuals.widgets.hovered.bg_fill
        } else {
            BG_ELEVATED
        };
        
        let stroke = if is_hovered {
            Stroke::new(1.0_f32, hover_color)
        } else {
            Stroke::new(1.0_f32, BORDER)
        };

        ui.painter().rect(
            rect,
            Rounding::same(8.0),
            bg_color,
            stroke,
        );

        let icon_rect = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::new(24.0, 24.0));
        ui.painter().text(
            icon_rect.center(),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(20.0),
            egui::Color32::WHITE,
        );

        let text_pos = rect.min + Vec2::new(48.0, 10.0);
        ui.painter().text(
            text_pos,
            egui::Align2::LEFT_TOP,
            title,
            egui::FontId::proportional(14.0),
            if is_hovered { hover_color } else { egui::Color32::WHITE },
        );

        let desc_pos = rect.min + Vec2::new(48.0, 26.0);
        ui.painter().text(
            desc_pos,
            egui::Align2::LEFT_TOP,
            desc,
            egui::FontId::proportional(11.0),
            TEXT_MUTED,
        );
    }
    
    response
}

pub fn preset_button(ui: &mut egui::Ui, lang: Language) -> egui::Response {
    let t = tr(lang);
    preset_card(ui, t.old_tv_preset, t.old_tv_desc, "📺", WARNING)
}
