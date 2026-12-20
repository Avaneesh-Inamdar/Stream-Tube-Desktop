//! Tema OLED preto e proporcoes da UI para Stream-Tube-Desktop (egui).
//! Adicione `mod theme;` no `src/main.rs` e chame `theme::apply_oled_theme(ctx);` no startup/update.

use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals};

pub const BG_OLED: Color32 = Color32::from_rgb(0, 0, 0);
pub const SURFACE_SUBTLE: Color32 = Color32::from_rgb(18, 18, 18);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(30, 30, 30);
pub const SURFACE_ACTIVE: Color32 = Color32::from_rgb(42, 42, 42);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 38, 38);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 245, 245);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(160, 160, 160);
pub const ACCENT_RED: Color32 = Color32::from_rgb(255, 0, 51);

pub const CARD_RADIUS: u8 = 12;
pub const PILL_RADIUS: u8 = 18;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 64.0;
pub const SIDEBAR_EXPANDED_WIDTH: f32 = 220.0;

pub fn apply_oled_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_OLED;
    visuals.window_fill = BG_OLED;
    visuals.faint_bg_color = SURFACE_SUBTLE;
    visuals.extreme_bg_color = BG_OLED;

    visuals.widgets.noninteractive.bg_fill = BG_OLED;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(CARD_RADIUS);

    visuals.widgets.inactive.bg_fill = SURFACE_SUBTLE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(CARD_RADIUS);

    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(CARD_RADIUS);

    visuals.widgets.active.bg_fill = SURFACE_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_RED);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(CARD_RADIUS);

    let mut style: Style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.window_margin = Margin::same(12);
    ctx.set_style(style);
}
