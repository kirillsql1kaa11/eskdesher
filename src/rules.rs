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
    pub apply_page_margins: bool,
    pub ensure_a4_size: bool,
    pub margin_left_twips: u32,
    pub margin_right_twips: u32,
    pub margin_top_twips: u32,
    pub margin_bottom_twips: u32,
    pub format_figures: bool,
    pub figure_alignment: &'static str,
    pub caption_alignment: &'static str,
    pub caption_prefix: &'static str,
    pub caption_separator: &'static str,
    pub placeholder_caption: &'static str,
    pub blank_lines_around_caption: usize,
    pub format_tables: bool,
    pub table_captions: bool,
    pub table_caption_prefix: &'static str,
    pub table_caption_separator: &'static str,
    pub table_caption_alignment: &'static str,
    pub table_placeholder_caption: &'static str,
    pub format_headings: bool,
    pub heading_strip_trailing_dot: bool,
    pub heading_bold: bool,
    pub heading_keep_next: bool,
    pub normalize_styles_defaults: bool,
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
            apply_page_margins: true,
            ensure_a4_size: true,
            margin_left_twips: 1134,
            margin_right_twips: 850,
            margin_top_twips: 1134,
            margin_bottom_twips: 1134,
            format_figures: true,
            figure_alignment: "center",
            caption_alignment: "center",
            caption_prefix: "Рисунок",
            caption_separator: " - ",
            placeholder_caption: "Подпись рисунка",
            blank_lines_around_caption: 1,
            format_tables: true,
            table_captions: true,
            table_caption_prefix: "Таблица",
            table_caption_separator: " - ",
            table_caption_alignment: "left",
            table_placeholder_caption: "Название таблицы",
            format_headings: true,
            heading_strip_trailing_dot: true,
            heading_bold: true,
            heading_keep_next: true,
            normalize_styles_defaults: true,
        }
    }
}

impl EskdRules {
    pub fn compact_summary(&self) -> String {
        let mut parts = vec!["TNR 14 пт".to_string(), "1,5 см".to_string()];
        if self.apply_page_margins {
            parts.push("Поля 2 см".to_string());
        }
        if self.format_figures {
            parts.push("Рисунки".to_string());
        }
        if self.table_captions {
            parts.push("Таблицы".to_string());
        }
        if self.format_headings {
            parts.push("Заголовки".to_string());
        }
        parts.join(" · ")
    }
}
