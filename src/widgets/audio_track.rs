use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use crate::theme::{ACCENT, CYAN, BG_WIDGET, BG_DARK, TEXT_PRIMARY, TEXT_MUTED, WARNING, SUCCESS};

pub struct AudioTrackCtx {
    pub video_duration: f64,
    pub audio_duration: f64,
    pub offset_sec: f64,
    pub position: f64,
    /// Signed drag range lower bound (negative = skip into the audio).
    pub min_offset: f64,
}

pub struct AudioTrackResult {
    pub new_offset: Option<f64>,
}

/// Second lane under the video timeline: draggable audio block.
/// X axis = video timeline (0..video_duration). Block = [offset .. offset+audio_dur].
pub fn audio_track(ui: &mut egui::Ui, t: AudioTrackCtx) -> AudioTrackResult {
    let mut result = AudioTrackResult { new_offset: None };
    let video_dur = if t.video_duration > 0.0 { t.video_duration } else { 1.0 };
    let audio_dur = t.audio_duration.max(0.0);
    if audio_dur <= 0.0 {
        ui.label(egui::RichText::new("—").color(TEXT_MUTED).size(11.0));
        return result;
    }

    let bar_h = 34.0f32;
    let width = ui.available_width().max(100.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, bar_h + 16.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let bar = Rect::from_min_size(rect.min, Vec2::new(width, bar_h));
    let fx = |secs: f64| -> f32 {
        let f = (secs / video_dur).clamp(0.0, 1.0) as f32;
        bar.left() + f * bar.width()
    };

    painter.rect_filled(bar, Rounding::same(4.0), BG_WIDGET);
    painter.rect_filled(bar.shrink(1.0), Rounding::same(4.0), BG_DARK);

    // Audio block
    let a0 = fx(t.offset_sec);
    let a1 = fx(t.offset_sec + audio_dur);
    let block = Rect::from_min_max(Pos2::new(a0, bar.top()), Pos2::new(a1.max(a0 + 4.0), bar.bottom()));
    painter.rect_filled(block, Rounding::same(4.0), Color32::from_rgb(38, 90, 70));
    painter.rect_stroke(block, Rounding::same(4.0), Stroke::new(1.0_f32, CYAN));

    // Diagonal stripes hint that it's draggable
    let stripe = "🎵";
    painter.text(block.center(), Align2::CENTER_CENTER, stripe, FontId::proportional(14.0), Color32::WHITE);

    // Playhead (shared with video)
    let px = fx(t.position);
    painter.line_segment(
        [Pos2::new(px, bar.top() - 2.0), Pos2::new(px, bar.bottom() + 2.0)],
        Stroke::new(1.5_f32, Color32::WHITE),
    );

    // Drag the whole block to change offset (both directions if allowed)
    let resp = ui.interact(block, ui.id().with("audio_block"), Sense::drag());
    if resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            // Keep grab-offset stable: use drag delta converted to seconds.
            let delta_px = resp.drag_delta().x;
            let delta_sec = delta_px as f64 / bar.width() as f64 * video_dur;
            let max_offset = (video_dur - 0.1).max(t.min_offset);
            let v = (t.offset_sec + delta_sec).clamp(t.min_offset, max_offset);
            result.new_offset = Some((v * 20.0).round() / 20.0); // 0.05 s snap
            let _ = p;
        }
    }

    // Click on empty lane = jump offset so block starts there
    if response.clicked() {
        if let Some(p) = response.interact_pointer_pos() {
            let f = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) as f64;
            let max_offset = (video_dur - 0.1).max(t.min_offset);
            result.new_offset = Some((f * video_dur).clamp(t.min_offset, max_offset));
        }
    }

    // Labels
    painter.text(
        Pos2::new(rect.left() + 4.0, rect.bottom() - 1.0),
        Align2::LEFT_BOTTOM,
        format!("{:+.2}s", t.offset_sec),
        FontId::monospace(10.0),
        ACCENT,
    );
    painter.text(
        Pos2::new(rect.right() - 4.0, rect.bottom() - 1.0),
        Align2::RIGHT_BOTTOM,
        format!("aud {:.1}s", audio_dur),
        FontId::monospace(10.0),
        TEXT_PRIMARY,
    );
    let _ = TEXT_MUTED;
    let _ = WARNING;
    let _ = SUCCESS;
    result
}

// ═══════════════════════════════════════════════════════════════════════════
// Cut-tab audio lane: waveform block under the video lane.
// Same time axis as the video timeline. The block [offset .. offset+audio]
// is draggable when `draggable` (replacement audio → shared offset).
// Committed delete ranges dim on both lanes.
// ═══════════════════════════════════════════════════════════════════════════

pub struct CutAudioLaneCtx<'a> {
    pub video_duration: f64,
    pub audio_duration: f64,
    pub offset_sec: f64,
    pub position: f64,
    pub wave: Option<&'a egui::TextureHandle>,
    pub wave_loading: bool,
    pub draggable: bool,
    /// Signed drag range lower bound (negative = skip into the audio).
    pub min_offset: f64,
    pub delete_ranges: &'a [(f64, f64)],
    pub lane_label: &'a str,
}

pub struct CutAudioLaneResult {
    pub new_offset: Option<f64>,
    pub drag_finished: bool,
}

pub fn cut_audio_lane(ui: &mut egui::Ui, t: CutAudioLaneCtx<'_>) -> CutAudioLaneResult {
    let mut result = CutAudioLaneResult { new_offset: None, drag_finished: false };
    let video_dur = if t.video_duration > 0.0 { t.video_duration } else { 1.0 };
    let audio_dur = t.audio_duration.max(0.0);

    let bar_h = 56.0f32;
    let label_h = 16.0f32;
    let width = ui.available_width().max(100.0);
    let (rect, _response) = ui.allocate_exact_size(Vec2::new(width, bar_h + label_h), Sense::hover());
    let painter = ui.painter_at(rect);
    let bar = Rect::from_min_size(rect.min, Vec2::new(width, bar_h));
    let fx = |secs: f64| -> f32 {
        let f = (secs / video_dur).clamp(0.0, 1.0) as f32;
        bar.left() + f * bar.width()
    };

    painter.rect_filled(bar, Rounding::same(4.0), BG_WIDGET);
    painter.rect_filled(bar.shrink(1.0), Rounding::same(4.0), BG_DARK);

    if audio_dur > 0.0 {
        // Audio block on the video time axis. Unclamped mapping: with a
        // negative offset the wave starts off-screen left (uv-cropped below).
        let span_px = (audio_dur / video_dur) as f32 * bar.width();
        let ux0 = bar.left() + (t.offset_sec / video_dur) as f32 * bar.width();
        let ux1 = ux0 + span_px.max(1.0);
        let vis0 = ux0.max(bar.left());
        let vis1 = ux1.min(bar.right()).max(vis0 + 4.0);
        let block = Rect::from_min_max(Pos2::new(vis0, bar.top()), Pos2::new(vis1, bar.bottom()));
        // Waveform stretched over the block (wave x-axis == audio time).
        if let Some(tex) = t.wave {
            let u0 = ((vis0 - ux0) / span_px.max(1.0)).clamp(0.0, 1.0);
            let u1 = ((vis1 - ux0) / span_px.max(1.0)).clamp(0.0, 1.0);
            painter.image(
                tex.id(),
                block.shrink(1.0),
                Rect::from_min_max(Pos2::new(u0, 0.0), Pos2::new(u1, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(block.shrink(1.0), Rounding::same(2.0), Color32::from_rgb(38, 90, 70));
            if t.wave_loading {
                painter.text(
                    block.center(),
                    Align2::CENTER_CENTER,
                    "~~~",
                    FontId::proportional(14.0),
                    TEXT_MUTED,
                );
            }
        }
        painter.rect_stroke(
            block,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, if t.draggable { CYAN } else { SUCCESS }),
        );

        // Delete ranges dim on the audio lane too (cut applies to both).
        for (s, e) in t.delete_ranges {
            let r = Rect::from_min_max(Pos2::new(fx(*s), bar.top()), Pos2::new(fx(*e), bar.bottom()));
            if r.width() > 1.0 {
                painter.rect_filled(r, Rounding::same(2.0), Color32::from_rgba_premultiplied(10, 10, 14, 150));
            }
        }

        // Drag the whole block to change offset (shared with Convert tab).
        if t.draggable {
            let resp = ui.interact(block, ui.id().with("cut_audio_block"), Sense::drag());
            if resp.dragged() {
                let delta_px = resp.drag_delta().x;
                let delta_sec = delta_px as f64 / bar.width() as f64 * video_dur;
                let max_offset = (video_dur - 0.1).max(t.min_offset);
                let v = (t.offset_sec + delta_sec).clamp(t.min_offset, max_offset);
                result.new_offset = Some((v * 20.0).round() / 20.0); // 0.05 s snap
            }
            if resp.drag_stopped() {
                result.drag_finished = true;
            }
            if resp.hovered() {
                resp.on_hover_text(t.lane_label);
            }
        }
    } else {
        painter.text(
            bar.center(),
            Align2::CENTER_CENTER,
            t.lane_label,
            FontId::proportional(12.0),
            TEXT_MUTED,
        );
    }

    // Playhead (shared with video).
    let px = fx(t.position);
    painter.line_segment(
        [Pos2::new(px, bar.top() - 2.0), Pos2::new(px, bar.bottom() + 2.0)],
        Stroke::new(1.5_f32, Color32::WHITE),
    );

    // Labels.
    painter.text(
        Pos2::new(rect.left() + 4.0, rect.bottom() - 1.0),
        Align2::LEFT_BOTTOM,
        t.lane_label,
        FontId::monospace(10.0),
        TEXT_MUTED,
    );
    if audio_dur > 0.0 {
        painter.text(
            Pos2::new(rect.right() - 4.0, rect.bottom() - 1.0),
            Align2::RIGHT_BOTTOM,
            format!("{:+.2}s", t.offset_sec),
            FontId::monospace(10.0),
            ACCENT,
        );
    }
    result
}
