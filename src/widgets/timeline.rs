use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use crate::theme::{ACCENT, CYAN, BG_WIDGET, BG_DARK, TEXT_PRIMARY, TEXT_MUTED, WARNING};

pub struct TimelineCtx<'a> {
    pub position: f64,
    pub duration: f64,
    pub in_sec: f64,
    pub out_sec: f64,
    pub thumbs: Option<&'a egui::TextureHandle>,
    /// Committed delete ranges (hatched dark overlay on both lanes).
    pub delete_ranges: &'a [(f64, f64)],
}

pub struct TimelineResult {
    pub new_position: Option<f64>,
    pub new_in: Option<f64>,
    pub new_out: Option<f64>,
}

pub fn timeline(ui: &mut egui::Ui, t: TimelineCtx<'_>) -> TimelineResult {
    let duration = if t.duration > 0.0 { t.duration } else { 1.0 };
    let bar_h = 46.0f32;
    let label_h = 32.0f32;
    let width = ui.available_width().max(100.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, bar_h + label_h), Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    let bar = Rect::from_min_size(rect.min, Vec2::new(width, bar_h));
    let fx = |secs: f64| -> f32 {
        let f = (secs / duration).clamp(0.0, 1.0) as f32;
        bar.left() + f * bar.width()
    };

    // Background + filmstrip
    painter.rect_filled(bar, Rounding::same(4.0), BG_WIDGET);
    if let Some(tex) = t.thumbs {
        painter.image(
            tex.id(),
            bar.shrink(1.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(bar.shrink(1.0), Rounding::same(4.0), BG_DARK);
    }

    // Committed delete ranges: dark striped overlay (export cuts these).
    for (s, e) in t.delete_ranges {
        let r = Rect::from_min_max(Pos2::new(fx(*s), bar.top()), Pos2::new(fx(*e), bar.bottom()));
        if r.width() > 1.0 {
            painter.rect_filled(r, Rounding::same(2.0), Color32::from_rgba_premultiplied(10, 10, 14, 150));
            painter.line_segment(
                [Pos2::new(r.left(), bar.top()), Pos2::new(r.left(), bar.bottom())],
                Stroke::new(1.5_f32, WARNING),
            );
            painter.line_segment(
                [Pos2::new(r.right(), bar.top()), Pos2::new(r.right(), bar.bottom())],
                Stroke::new(1.5_f32, WARNING),
            );
        }
    }

    // A → B highlight
    let in_x = fx(t.in_sec);
    let out_x = fx(t.out_sec);
    let sel = Rect::from_min_max(Pos2::new(in_x, bar.top()), Pos2::new(out_x, bar.bottom()));
    if sel.width() > 1.0 {
        painter.rect_filled(sel, Rounding::same(2.0), Color32::from_rgba_premultiplied(235, 60, 60, 45));
    }

    // A / B boundary lines
    painter.line_segment(
        [Pos2::new(in_x, bar.top()), Pos2::new(in_x, bar.bottom())],
        Stroke::new(2.0_f32, ACCENT),
    );
    painter.line_segment(
        [Pos2::new(out_x, bar.top()), Pos2::new(out_x, bar.bottom())],
        Stroke::new(2.0_f32, CYAN),
    );

    // Playhead
    let px = fx(t.position);
    painter.line_segment(
        [Pos2::new(px, bar.top()), Pos2::new(px, bar.bottom())],
        Stroke::new(2.0_f32, Color32::WHITE),
    );

    // Draggable A/B handles
    let mut result = TimelineResult { new_position: None, new_in: None, new_out: None };

    for (id_key, x, is_in) in [("in", in_x, true), ("out", out_x, false)] {
        let handle = Rect::from_center_size(Pos2::new(x, bar.center().y), Vec2::new(14.0, bar_h));
        let resp = ui.interact(handle, ui.id().with(id_key), Sense::drag());
        if resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let f = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64;
                let secs = f * duration;
                if is_in {
                    result.new_in = Some(secs.min(t.out_sec - 0.01).max(0.0));
                } else {
                    result.new_out = Some(secs.max(t.in_sec + 0.01).min(duration));
                }
            }
        }
    }

    // Click / drag on the bar seeks
    if response.clicked() || response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            let f = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64;
            result.new_position = Some(f * duration);
        }
    }

    // Labels — two rows so the A/B times don't overlap the playhead / duration.
    // Clamp the A/B x so the text never sticks out past the widget edges
    // (at 0.0 the centered label used to spill off the left, showing only ":00").
    let fmt = crate::preview::fmt_time;
    let row1 = rect.bottom() - 1.0;
    let row2 = rect.bottom() - 16.0;
    let in_txt = fmt(t.in_sec);
    let out_txt = fmt(t.out_sec);
    let half_w = |s: &str| -> f32 { s.len() as f32 * 3.0 + 4.0 };
    let clamp_x = |x: f32, h: f32| {
        let lo = rect.left() + h;
        let hi = (rect.right() - h).max(lo);
        x.clamp(lo, hi)
    };
    painter.text(
        Pos2::new(rect.left() + 4.0, row1),
        Align2::LEFT_BOTTOM,
        fmt(t.position),
        FontId::monospace(11.0),
        TEXT_PRIMARY,
    );
    painter.text(
        Pos2::new(rect.right() - 4.0, row1),
        Align2::RIGHT_BOTTOM,
        fmt(duration),
        FontId::monospace(11.0),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(clamp_x(in_x, half_w(&in_txt)), row2),
        Align2::CENTER_BOTTOM,
        in_txt,
        FontId::monospace(10.0),
        ACCENT,
    );
    painter.text(
        Pos2::new(clamp_x(out_x, half_w(&out_txt)), row2),
        Align2::CENTER_BOTTOM,
        out_txt,
        FontId::monospace(10.0),
        CYAN,
    );

    result
}
