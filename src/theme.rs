use eframe::egui::{self, Color32, Rounding, Stroke, Vec2, RichText};

// ═══════════════════════════════════════════════════════════════════════════
// Color Palette — Premium Dark Theme
// ═══════════════════════════════════════════════════════════════════════════

pub const ACCENT: Color32         = Color32::from_rgb(235, 60, 60);    // Primary accent
pub const ACCENT_HOVER: Color32   = Color32::from_rgb(255, 80, 80);    // Lighter red
pub const ACCENT_DIM: Color32     = Color32::from_rgb(130, 40, 40);    // Dimmed accent
pub const BG_DARK: Color32        = Color32::from_rgb(13, 13, 18);     // Deepest bg
pub const BG_PANEL: Color32       = Color32::from_rgb(22, 22, 30);     // Panel bg
pub const BG_WIDGET: Color32      = Color32::from_rgb(30, 30, 42);     // Widget bg
pub const BG_HEADER: Color32      = Color32::from_rgb(18, 18, 26);     // Header bar
pub const BG_ELEVATED: Color32    = Color32::from_rgb(38, 38, 54);     // Elevated surface
pub const TEXT_PRIMARY: Color32   = Color32::from_rgb(232, 232, 237);  // Main text
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(136, 136, 160);  // Subtle text
pub const TEXT_MUTED: Color32     = Color32::from_rgb(85, 85, 102);    // Muted / hint
pub const SUCCESS: Color32        = Color32::from_rgb(34, 197, 94);    // Green
pub const WARNING: Color32        = Color32::from_rgb(245, 158, 11);   // Amber
pub const ERROR_CLR: Color32      = Color32::from_rgb(239, 68, 68);    // Red
pub const PURPLE: Color32         = Color32::from_rgb(139, 92, 246);   // Purple accent
pub const CYAN: Color32           = Color32::from_rgb(6, 182, 212);    // Cyan accent
pub const BORDER: Color32         = Color32::from_rgb(42, 42, 58);     // Subtle border
pub const BORDER_LIGHT: Color32   = Color32::from_rgb(55, 55, 75);     // Lighter border

pub const CORNER_RADIUS: f32 = 8.0;
pub const PANEL_RADIUS: f32 = 12.0;

// ═══════════════════════════════════════════════════════════════════════════
// Apply Theme
// ═══════════════════════════════════════════════════════════════════════════

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();

    // Background colors
    visuals.panel_fill = BG_DARK;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(8, 8, 12);
    visuals.faint_bg_color = BG_WIDGET;
    visuals.code_bg_color = Color32::from_rgb(18, 18, 28);

    // Selection
    visuals.selection.bg_fill = Color32::from_rgba_premultiplied(79, 142, 247, 60);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    // Hyperlinks
    visuals.hyperlink_color = ACCENT;

    // Window
    visuals.window_rounding = Rounding::same(PANEL_RADIUS);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 4.0),
        blur: 16.0,
        spread: 0.0,
        color: Color32::from_black_alpha(80),
    };
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);

    // Widgets — Inactive
    visuals.widgets.inactive.bg_fill = BG_WIDGET;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.inactive.rounding = Rounding::same(CORNER_RADIUS);
    visuals.widgets.inactive.weak_bg_fill = BG_WIDGET;

    // Widgets — Hovered
    visuals.widgets.hovered.bg_fill = BG_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(CORNER_RADIUS);
    visuals.widgets.hovered.weak_bg_fill = BG_ELEVATED;

    // Widgets — Active
    visuals.widgets.active.bg_fill = ACCENT_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(2.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = Rounding::same(CORNER_RADIUS);
    visuals.widgets.active.weak_bg_fill = ACCENT_DIM;

    // Widgets — Open (combo boxes, menus)
    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.rounding = Rounding::same(CORNER_RADIUS);
    visuals.widgets.open.weak_bg_fill = BG_ELEVATED;

    // Widgets — Non-interactive
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(0.5_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(CORNER_RADIUS);

    // Striped table rows
    visuals.striped = true;

    ctx.set_visuals(visuals);

    // Spacing
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(16.0);
    style.spacing.indent = 18.0;
    ctx.set_style(style);
}

// ═══════════════════════════════════════════════════════════════════════════
// Styled UI Helpers
// ═══════════════════════════════════════════════════════════════════════════

/// Render a styled panel / group with dark background and subtle border.
pub fn styled_group(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(12.0))
        .outer_margin(egui::Margin::symmetric(0.0, 4.0))
        .show(ui, |ui| {
            add_contents(ui);
        });
}

/// Render a subtle section header label.
pub fn section_header(ui: &mut egui::Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(text)
            .size(13.0)
            .color(TEXT_SECONDARY)
            .strong(),
    );
    ui.add_space(2.0);
}

/// A prominent accent-colored button.
pub fn accent_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text).color(Color32::WHITE).strong(),
    )
    .fill(ACCENT)
    .rounding(Rounding::same(CORNER_RADIUS))
    .min_size(Vec2::new(0.0, 32.0));
    ui.add(btn)
}

/// A full-width accent button (for start/process actions).
pub fn wide_accent_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text)
            .color(if enabled { Color32::WHITE } else { TEXT_MUTED })
            .strong()
            .size(15.0),
    )
    .fill(if enabled { ACCENT } else { BG_WIDGET })
    .rounding(Rounding::same(CORNER_RADIUS))
    .min_size(Vec2::new(ui.available_width(), 42.0));
    ui.add_enabled(enabled, btn)
}

/// Tab button — highlighted when active.
pub fn tab_button(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let (bg, fg) = if active {
        (ACCENT, Color32::WHITE)
    } else {
        (BG_WIDGET, TEXT_SECONDARY)
    };
    let btn = egui::Button::new(RichText::new(text).color(fg).size(13.0))
        .fill(bg)
        .rounding(Rounding::same(CORNER_RADIUS))
        .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn)
}

/// Render a colored status text at the bottom.
pub fn status_label(ui: &mut egui::Ui, text: &str) {
    let color = if text.contains('✅') {
        SUCCESS
    } else if text.contains('❌') {
        ERROR_CLR
    } else if text.contains('⏳') {
        WARNING
    } else {
        CYAN
    };
    ui.label(RichText::new(text).color(color).size(13.0));
}

/// A subtle info label with muted color.
pub fn info_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(TEXT_MUTED).size(11.0));
}

/// Render a badge-style label (e.g., "H.264", "AAC").
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(color.linear_multiply(0.15))
        .stroke(Stroke::new(1.0_f32, color.linear_multiply(0.4)))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.0).strong());
        });
}
