#[derive(Debug, Clone)]
pub struct EskdRules {
    pub font_name: &'static str,
    pub font_size_half_points: u32,
    pub font_color_hex: &'static str,
    pub body_alignment: &'static str,
    pub first_line_indent_twips: u32,
    pub line_spacing_twips: u32,
    pub space_before_twips: u32,
    pub space_after_twips: u32,
    pub figure_alignment: &'static str,
    pub caption_alignment: &'static str,
    pub caption_prefix: &'static str,
    pub caption_separator: &'static str,
    pub placeholder_caption: &'static str,
    pub blank_lines_around_caption: usize,
    pub normalize_styles_defaults: bool,
    pub format_tables: bool,
}

impl Default for EskdRules {
    fn default() -> Self {
        Self {
            font_name: "Times New Roman",
            font_size_half_points: 28,
            font_color_hex: "000000",
            body_alignment: "both",
            first_line_indent_twips: 850,
            line_spacing_twips: 240,
            space_before_twips: 0,
            space_after_twips: 0,
            figure_alignment: "center",
            caption_alignment: "center",
            caption_prefix: "Рисунок",
            caption_separator: " - ",
            placeholder_caption: "Подпись рисунка",
            blank_lines_around_caption: 1,
            normalize_styles_defaults: true,
            format_tables: true,
        }
    }
}

impl EskdRules {
    pub fn summary_chips(&self) -> Vec<String> {
        let pt = self.font_size_half_points / 2;
        vec![
            format!("{} · {} пт", self.font_name, pt),
            "Чёрный цвет".to_string(),
            "По ширине · 1,5 см".to_string(),
            "Одинарный · 0 / 0 пт".to_string(),
            format!("{} N{}Подпись", self.caption_prefix, self.caption_separator),
        ]
    }
}
