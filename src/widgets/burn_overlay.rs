use eframe::egui::{self, Color32, Rect, Vec2, Pos2};
use crate::state::AppState;

// ═══════════════════════════════════════════════════════════════════════════
// WYSIWYG burn preview
//
// Draws the active subtitle ON the video frame exactly as the ffmpeg
// `subtitles` filter would burn it: same text size, same distance from the
// bottom (MarginV), same side margins (MarginL/R) and — when enabled — the
// same opaque black box behind the text.
//
// Why the mapping is exact: the UI style fields are REAL video pixels, the
// preview frame is the same video scaled to the on-screen rect, so a simple
// factor `screen_h / video_h` converts every pixel measurement. (This way
// nobody has to know about libass's internal 288-line PlayRes scale the way
// it was needed for manual force_style tuning.)
// ═══════════════════════════════════════════════════════════════════════════

/// Render the video player texture + burn overlay into `ui`.
pub fn show_video_with_subtitle(
    ui: &mut egui::Ui,
    state: &mut AppState,
    max_h: f32,
) -> Option<egui::Rect> {
    let tex = state.player.texture.as_ref()?;
    let rect = show_video_texture_only(ui, tex, max_h);

    // Active subtitle at the playhead (+ user time offset), same as the burn.
    let video_h = state.subtitle_render_height();
    if video_h > 0 {
        if let Some(cur) = crate::subtitles::current_subtitle(
            &state.subtitle_entries,
            state.player.position,
            state.subtitle_offset_sec,
        ) {
            let frame = SubTextureFrame {
                text: cur.text.clone(),
                rect,
                video_h: video_h as f32,
            };
            draw_burn_text(ui, state, &frame);
        }
    }
    Some(rect)
}

/// Aspect-correct texture display (same limits the Cut tab used before).
fn show_video_texture_only(
    ui: &mut egui::Ui,
    tex: &egui::TextureHandle,
    max_h: f32,
) -> Rect {
    let max = Vec2::new(ui.available_width().max(100.0), max_h.max(60.0));
    let resp = ui.add(egui::Image::new(tex).max_size(max).maintain_aspect_ratio(true));
    resp.rect
}

struct SubTextureFrame {
    text: String,
    rect: Rect,
    video_h: f32,
}

fn draw_burn_text(ui: &mut egui::Ui, state: &AppState, f: &SubTextureFrame) {
    let painter = ui.painter().clone();
    let scale = f.rect.height() / f.video_h.max(1.0);

    let font_px = ((state.subtitle_font_size as f32) * scale).clamp(8.0, 80.0);
    let margin_v = (state.subtitle_margin_v_px as f32) * scale;
    let margin_h = (state.subtitle_margin_h_px as f32) * scale;

    let wrap_w = (f.rect.width() - 2.0 * margin_h).max(50.0);
    let galley = painter.layout(
        f.text.clone(),
        egui::FontId::proportional(font_px),
        Color32::WHITE,
        wrap_w,
    );

    let g = galley.size();
    // Alignment=2 (bottom-center): MarginV is the distance between the video
    // bottom edge and the BOTTOM of the text/box — matches libass exactly.
    let tx = f.rect.center().x - g.x / 2.0;
    let ty = f.rect.bottom() - margin_v - g.y;

    if state.subtitle_box {
        // Box (BorderStyle=4): padding around the text, box extends to the
        // bottom margin just like libass does.
        let pad_x = font_px * 0.45;
        let pad_y = font_px * 0.28;
        let alpha = (state.subtitle_box_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let bg = Rect::from_min_max(
            Pos2::new(tx - pad_x, ty - pad_y),
            Pos2::new(
                (tx + g.x + pad_x).min(f.rect.right() - 1.0),
                (ty + g.y + pad_y).min(f.rect.bottom() - 1.0),
            ),
        );
        painter.rect_filled(bg, egui::Rounding::same(2.0), Color32::from_black_alpha(alpha));
        painter.galley(Pos2::new(tx, ty), galley, Color32::WHITE);
    } else {
        // No box (BorderStyle=1): draw a 4-direction black outline first.
        let o = (font_px * 0.08).clamp(1.0, 3.0);
        for (dx, dy) in [(o, 0.0), (-o, 0.0), (0.0, o), (0.0, -o)] {
            let black = painter.layout(
                f.text.clone(),
                egui::FontId::proportional(font_px),
                Color32::BLACK,
                wrap_w,
            );
            painter.galley(Pos2::new(tx + dx, ty + dy), black, Color32::BLACK);
        }
        painter.galley(Pos2::new(tx, ty), galley, Color32::WHITE);
    }
}
