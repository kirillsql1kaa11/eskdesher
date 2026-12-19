use eframe::egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(245, 247, 251);
pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255);
pub const DROP_BG: Color32 = Color32::from_rgb(249, 251, 255);
pub const DROP_BG_HOVER: Color32 = Color32::from_rgb(238, 244, 255);

pub const BORDER: Color32 = Color32::from_rgb(226, 232, 240);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(203, 213, 225);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(15, 23, 42);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(71, 85, 105);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

pub const ACCENT: Color32 = Color32::from_rgb(29, 78, 216);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(30, 64, 175);
pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(30, 58, 138);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(239, 246, 255);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(191, 219, 254);

pub const SUCCESS_BG: Color32 = Color32::from_rgb(236, 253, 245);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(167, 243, 208);
pub const SUCCESS_TEXT: Color32 = Color32::from_rgb(6, 95, 70);
pub const SUCCESS_DOT: Color32 = Color32::from_rgb(16, 185, 129);

pub const ERROR_BG: Color32 = Color32::from_rgb(254, 242, 242);
pub const ERROR_BORDER: Color32 = Color32::from_rgb(254, 202, 202);
pub const ERROR_TEXT: Color32 = Color32::from_rgb(153, 27, 27);

pub const DISABLED_BG: Color32 = Color32::from_rgb(226, 232, 240);
pub const DISABLED_TEXT: Color32 = Color32::from_rgb(148, 163, 184);

pub const CHIP_BG: Color32 = Color32::from_rgb(241, 245, 249);
pub const CHIP_TEXT: Color32 = Color32::from_rgb(51, 65, 85);

pub fn build_visuals() -> Visuals {
    let mut visuals = Visuals::light();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = SURFACE;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.bg_fill = ACCENT_SOFT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_BORDER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals
}

pub fn card_margin() -> Margin {
    Margin::symmetric(16, 14)
}

pub fn subtle_shadow() -> Shadow {
    Shadow {
        offset: [0, 2],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(10),
    }
}
