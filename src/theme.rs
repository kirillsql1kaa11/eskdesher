use eframe::egui::{Color32, CornerRadius, Shadow, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub canvas: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub drop_hover: Color32,
    pub border: Color32,
    pub border_hover: Color32,
    pub divider: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub primary_bg: Color32,
    pub primary_hover: Color32,
    pub primary_pressed: Color32,
    pub primary_fg: Color32,
    pub secondary_bg: Color32,
    pub secondary_hover: Color32,
    pub disabled_bg: Color32,
    pub disabled_fg: Color32,
    pub toggle_off: Color32,
    pub toggle_knob: Color32,
    pub success_bg: Color32,
    pub success_border: Color32,
    pub success_fg: Color32,
    pub success_dot: Color32,
    pub warn_fg: Color32,
    pub error_bg: Color32,
    pub error_border: Color32,
    pub error_fg: Color32,
    pub shadow_color: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                mode,
                canvas: Color32::from_rgb(248, 249, 251),
                surface: Color32::from_rgb(255, 255, 255),
                surface_alt: Color32::from_rgb(244, 245, 247),
                drop_hover: Color32::from_rgb(239, 246, 255),
                border: Color32::from_rgb(230, 233, 239),
                border_hover: Color32::from_rgb(191, 219, 254),
                divider: Color32::from_rgb(239, 241, 245),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(82, 82, 91),
                text_muted: Color32::from_rgb(148, 163, 184),
                accent: Color32::from_rgb(37, 99, 235),
                accent_soft: Color32::from_rgb(239, 246, 255),
                accent_border: Color32::from_rgb(191, 219, 254),
                primary_bg: Color32::from_rgb(17, 24, 39),
                primary_hover: Color32::from_rgb(31, 41, 55),
                primary_pressed: Color32::from_rgb(3, 7, 18),
                primary_fg: Color32::WHITE,
                secondary_bg: Color32::from_rgb(244, 245, 247),
                secondary_hover: Color32::from_rgb(233, 236, 241),
                disabled_bg: Color32::from_rgb(233, 236, 241),
                disabled_fg: Color32::from_rgb(148, 163, 184),
                toggle_off: Color32::from_rgb(212, 216, 224),
                toggle_knob: Color32::WHITE,
                success_bg: Color32::from_rgb(236, 253, 245),
                success_border: Color32::from_rgb(167, 243, 208),
                success_fg: Color32::from_rgb(6, 95, 70),
                success_dot: Color32::from_rgb(16, 185, 129),
                warn_fg: Color32::from_rgb(146, 64, 14),
                error_bg: Color32::from_rgb(254, 242, 242),
                error_border: Color32::from_rgb(254, 202, 202),
                error_fg: Color32::from_rgb(153, 27, 27),
                shadow_color: Color32::from_black_alpha(9),
            },
            ThemeMode::Dark => Self {
                mode,
                canvas: Color32::from_rgb(14, 16, 21),
                surface: Color32::from_rgb(22, 25, 33),
                surface_alt: Color32::from_rgb(30, 34, 44),
                drop_hover: Color32::from_rgb(23, 37, 68),
                border: Color32::from_rgb(38, 43, 55),
                border_hover: Color32::from_rgb(59, 130, 246),
                divider: Color32::from_rgb(32, 37, 48),
                text_primary: Color32::from_rgb(244, 244, 245),
                text_secondary: Color32::from_rgb(161, 161, 170),
                text_muted: Color32::from_rgb(113, 113, 122),
                accent: Color32::from_rgb(59, 130, 246),
                accent_soft: Color32::from_rgb(23, 37, 68),
                accent_border: Color32::from_rgb(37, 99, 235),
                primary_bg: Color32::from_rgb(244, 244, 245),
                primary_hover: Color32::from_rgb(255, 255, 255),
                primary_pressed: Color32::from_rgb(212, 212, 216),
                primary_fg: Color32::from_rgb(12, 14, 18),
                secondary_bg: Color32::from_rgb(30, 34, 44),
                secondary_hover: Color32::from_rgb(41, 47, 60),
                disabled_bg: Color32::from_rgb(30, 34, 44),
                disabled_fg: Color32::from_rgb(82, 82, 91),
                toggle_off: Color32::from_rgb(52, 58, 74),
                toggle_knob: Color32::from_rgb(244, 244, 245),
                success_bg: Color32::from_rgb(12, 36, 28),
                success_border: Color32::from_rgb(20, 83, 60),
                success_fg: Color32::from_rgb(110, 231, 183),
                success_dot: Color32::from_rgb(52, 211, 153),
                warn_fg: Color32::from_rgb(251, 191, 36),
                error_bg: Color32::from_rgb(44, 18, 22),
                error_border: Color32::from_rgb(127, 29, 29),
                error_fg: Color32::from_rgb(252, 165, 165),
                shadow_color: Color32::from_black_alpha(60),
            },
        }
    }

    pub fn visuals(&self) -> Visuals {
        let mut visuals = match self.mode {
            ThemeMode::Light => Visuals::light(),
            ThemeMode::Dark => Visuals::dark(),
        };
        visuals.panel_fill = self.canvas;
        visuals.window_fill = self.surface;
        visuals.override_text_color = Some(self.text_primary);
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);
        visuals.window_shadow = Shadow::NONE;
        visuals.popup_shadow = Shadow::NONE;
        visuals
    }

    pub fn card_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 3],
            blur: 14,
            spread: 0,
            color: self.shadow_color,
        }
    }
}

pub fn detect_system_theme() -> ThemeMode {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("0x0") {
                return ThemeMode::Dark;
            }
            if text.contains("0x1") {
                return ThemeMode::Light;
            }
        }
    }
    ThemeMode::Light
}
