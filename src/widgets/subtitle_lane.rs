use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use crate::state::SubtitleEntry;
use crate::theme::{ACCENT, CYAN, BG_WIDGET, BG_DARK, TEXT_MUTED};

pub struct SubtitleLaneCtx<'a> {
    pub duration: f64,
    pub entries: &'a [SubtitleEntry],
    pub offset_sec: f64,
    pub position: f64,
    pub selected: Option<usize>,
}

pub struct SubtitleLaneResult {
    /// Clicked block index.
    pub select: Option<usize>,
    /// Timing edit: (index, new BASE start, new BASE end).
    pub time_edit: Option<(usize, f64, f64)>,
}

/// Subtitle lane on the video time axis (3rd lane under video + audio).
/// Blocks show EFFECTIVE times (base + global offset, = what burns/plays).
/// Drag body = move, drag edges = resize, click = select for text edit.
pub fn subtitle_lane(ui: &mut egui::Ui, t: SubtitleLaneCtx<'_>) -> SubtitleLaneResult {
    let mut result = SubtitleLaneResult { select: None, time_edit: None };
    let dur = if t.duration > 0.0 { t.duration } else { 1.0 };

    let bar_h = 44.0f32;
    let width = ui.available_width().max(100.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, bar_h), Sense::hover());
    let painter = ui.painter_at(rect);
    let bar = Rect::from_min_size(rect.min, Vec2::new(width, bar_h));
    let fx = |secs: f64| -> f32 {
        let f = (secs / dur).clamp(0.0, 1.0) as f32;
        bar.left() + f * bar.width()
    };

    painter.rect_filled(bar, Rounding::same(4.0), BG_WIDGET);
    painter.rect_filled(bar.shrink(1.0), Rounding::same(4.0), BG_DARK);

    for (idx, e) in t.entries.iter().enumerate() {
        let ds = e.start_sec + t.offset_sec;
        let de = e.end_sec + t.offset_sec;
        if de < 0.0 || ds > dur {
            continue;
        }
        let x0 = fx(ds);
        let x1 = fx(de).max(x0 + 3.0);
        let block = Rect::from_min_max(
            Pos2::new(x0, bar.top() + 2.0),
            Pos2::new(x1, bar.bottom() - 2.0),
        );
        let sel = t.selected == Some(idx);
        painter.rect_filled(
            block,
            Rounding::same(3.0),
            if sel {
                Color32::from_rgba_premultiplied(235, 60, 60, 140)
            } else {
                Color32::from_rgba_premultiplied(6, 182, 212, 90)
            },
        );
        if sel {
            painter.rect_stroke(block, Rounding::same(3.0), Stroke::new(1.5_f32, ACCENT));
        }

        // First line, if the block is wide enough.
        if block.width() > 40.0 {
            if let Some(first) = e.text.lines().next() {
                if !first.is_empty() {
                    let maxc = ((block.width() - 10.0) / 6.0).floor().max(1.0) as usize;
                    let txt: String = first.chars().take(maxc).collect();
                    painter.text(
                        block.left_top() + Vec2::new(5.0, 3.0),
                        Align2::LEFT_TOP,
                        txt,
                        FontId::proportional(10.0),
                        Color32::WHITE,
                    );
                }
            }
        }

        // Edge handles (7 px) + body.
        let edge = 7.0f32;
        let lz = Rect::from_min_max(block.min, Pos2::new((block.min.x + edge).min(block.max.x), block.max.y));
        let rz = Rect::from_min_max(
            Pos2::new((block.max.x - edge).max(block.min.x), block.min.y),
            block.max,
        );

        let rl = ui.interact(lz, ui.id().with(("sub_lane", idx, "l")), Sense::drag());
        if rl.dragged() {
            let d = rl.drag_delta().x as f64 / bar.width().max(1.0) as f64 * dur;
            let ns = (ds + d).clamp(0.0, (de - 0.2).max(0.0));
            result.time_edit = Some((idx, ns - t.offset_sec, de - t.offset_sec));
            result.select = Some(idx);
        }
        let rr = ui.interact(rz, ui.id().with(("sub_lane", idx, "r")), Sense::drag());
        if rr.dragged() {
            let d = rr.drag_delta().x as f64 / bar.width().max(1.0) as f64 * dur;
            let ne = (de + d).clamp((ds + 0.2).max(0.0), dur);
            result.time_edit = Some((idx, ds - t.offset_sec, ne - t.offset_sec));
            result.select = Some(idx);
        }
        let rb = ui.interact(block, ui.id().with(("sub_lane", idx, "b")), Sense::click_and_drag());
        if rb.clicked() {
            result.select = Some(idx);
        }
        if rb.dragged() {
            let d = rb.drag_delta().x as f64 / bar.width().max(1.0) as f64 * dur;
            let len = (de - ds).max(0.2);
            let ns = (ds + d).clamp(0.0, (dur - len).max(0.0));
            result.time_edit = Some((idx, ns - t.offset_sec, ns + len - t.offset_sec));
            result.select = Some(idx);
        }
    }

    // Playhead (shared with video).
    let px = fx(t.position);
    painter.line_segment(
        [Pos2::new(px, bar.top() - 2.0), Pos2::new(px, bar.bottom() + 2.0)],
        Stroke::new(1.5_f32, Color32::WHITE),
    );
    let _ = CYAN;
    let _ = TEXT_MUTED;
    result
}
