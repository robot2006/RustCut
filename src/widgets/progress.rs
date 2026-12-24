use eframe::egui::{self, Rounding, Stroke, Vec2};
use crate::theme::{ACCENT, BG_DARK, BORDER, SUCCESS, WARNING, ERROR_CLR, TEXT_PRIMARY, TEXT_MUTED};
use crate::state::ProcessProgress;
use crate::i18n::tr;
use crate::state::Language;

pub fn progress_bar(ui: &mut egui::Ui, progress: &ProcessProgress, lang: Language) {
    let t = tr(lang);

    // Frame for the progress bar area
    egui::Frame::none()
        .fill(BG_DARK)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            // Top row: Status and Speed
            ui.horizontal(|ui| {
                if progress.running {
                    ui.label(egui::RichText::new(t.running_msg).color(WARNING).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !progress.speed.is_empty() {
                            ui.label(egui::RichText::new(format!("{}: {}", t.speed_label, progress.speed)).color(ACCENT));
                        }
                    });
                } else if progress.finished {
                    if progress.success {
                        ui.label(egui::RichText::new(t.process_finished).color(SUCCESS).strong());
                    } else {
                        ui.label(egui::RichText::new(t.process_failed).color(ERROR_CLR).strong());
                        ui.label(egui::RichText::new(&progress.error_msg).color(ERROR_CLR));
                    }
                } else {
                    ui.label(egui::RichText::new(t.system_ready).color(TEXT_MUTED));
                }
            });

            ui.add_space(8.0);

            // Custom painted progress bar
            let desired_size = Vec2::new(ui.available_width(), 12.0);
            let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
            
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().visuals.clone();
                let bg_color = visuals.extreme_bg_color;
                
                // Draw background
                ui.painter().rect(
                    rect,
                    Rounding::same(6.0),
                    bg_color,
                    Stroke::new(1.0_f32, BORDER),
                );

                // Draw fill
                if progress.percent > 0.0 {
                    let fill_width = (progress.percent / 100.0) * rect.width();
                    let mut fill_rect = rect;
                    fill_rect.max.x = fill_rect.min.x + fill_width;
                    
                    let fill_color = if progress.success { SUCCESS } else if progress.error_msg.is_empty() { ACCENT } else { ERROR_CLR };
                    
                    ui.painter().rect(
                        fill_rect,
                        Rounding::same(6.0),
                        fill_color,
                        Stroke::NONE,
                    );
                }
            }

            ui.add_space(8.0);

            // Bottom row: Percentage, ETA, Frame
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{:.1}%", progress.percent)).color(TEXT_PRIMARY).strong());
                
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if progress.running {
                        if !progress.eta.is_empty() && progress.eta != "---" {
                            ui.label(egui::RichText::new(format!("{}: {}", t.eta_label, progress.eta)).color(TEXT_MUTED));
                        }
                        if progress.current_frame > 0 {
                            ui.label(egui::RichText::new(format!("{}: {}", t.frame_label, progress.current_frame)).color(TEXT_MUTED));
                            ui.add_space(8.0);
                        }
                    }
                });
            });
        });
}
