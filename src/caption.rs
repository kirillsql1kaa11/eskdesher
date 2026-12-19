use crate::rules::EskdRules;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadingKind {
    Structural,
    Section,
}

const STRUCTURAL_HEADINGS: &[&str] = &[
    "введение",
    "заключение",
    "содержание",
    "оглавление",
    "аннотация",
    "реферат",
    "определения",
    "обозначения и сокращения",
    "термины и определения",
    "список литературы",
    "список использованных источников",
    "список использованной литературы",
    "список источников",
    "библиографический список",
    "выводы",
];

pub fn format_caption_text(index: usize, body: &str, rules: &EskdRules) -> String {
    format_labeled_caption(
        rules.caption_prefix,
        index,
        rules.caption_separator,
        body,
        rules.placeholder_caption,
    )
}

pub fn format_table_caption_text(index: usize, body: &str, rules: &EskdRules) -> String {
    format_labeled_caption(
        rules.table_caption_prefix,
        index,
        rules.table_caption_separator,
        body,
        rules.table_placeholder_caption,
    )
}

fn format_labeled_caption(
    prefix: &str,
    index: usize,
    separator: &str,
    body: &str,
    placeholder: &str,
) -> String {
    let clean = body.trim();
    if clean.is_empty() {
        format!("{prefix} {index}{separator}{placeholder}")
    } else {
        format!("{prefix} {index}{separator}{clean}")
    }
}

pub fn extract_caption_body(text: &str, is_caption_style: bool) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(body) = match_prefixed_caption(
        trimmed,
        &["рисунок", "рис.", "рис", "figure", "fig.", "fig"],
    ) {
        return Some(body);
    }

    if is_caption_style && extract_table_caption_body(trimmed, false).is_none() {
        return Some(trimmed.to_string());
    }

    None
}

pub fn extract_table_caption_body(text: &str, is_caption_style: bool) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(body) = match_prefixed_caption(trimmed, &["таблица", "табл.", "табл", "table"]) {
        return Some(body);
    }

    if is_caption_style && extract_caption_body(trimmed, false).is_none() {
        return Some(trimmed.to_string());
    }

    None
}

pub fn detect_heading(text: &str, style_id: Option<&str>) -> Option<HeadingKind> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 110 {
        return None;
    }
    if trimmed.ends_with([';', ',', ':']) {
        return None;
    }

    let without_dot = strip_trailing_dot(trimmed);
    let lower = without_dot.to_lowercase();

    if STRUCTURAL_HEADINGS.contains(&lower.as_str()) {
        return Some(HeadingKind::Structural);
    }
    if lower.starts_with("приложение ") && trimmed.chars().count() <= 80 {
        return Some(HeadingKind::Structural);
    }

    if let Some(style) = style_id {
        let style_lower = style.to_lowercase();
        if style_lower.starts_with("heading")
            || style_lower.starts_with("заголовок")
            || style_lower == "title"
        {
            return Some(HeadingKind::Section);
        }
    }

    if is_numbered_heading(&without_dot) {
        return Some(HeadingKind::Section);
    }

    None
}

pub fn strip_trailing_dot(text: &str) -> String {
    let trimmed = text.trim_end();
    if trimmed.ends_with('.') && !trimmed.ends_with("..") {
        trimmed[..trimmed.len() - 1].trim_end().to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_numbered_heading(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    let mut digits = 0usize;
    let mut segments = 1usize;
    let mut last_dot = false;

    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            digits += 1;
            last_dot = false;
            chars.next();
        } else if ch == '.' && digits > 0 && !last_dot {
            segments += 1;
            last_dot = true;
            chars.next();
        } else {
            break;
        }
    }

    if digits == 0 || segments > 4 {
        return false;
    }
    if last_dot && segments == 1 {
        return false;
    }

    let mut saw_space = false;
    while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == '\u{00A0}') {
        saw_space = true;
        chars.next();
    }
    if !saw_space {
        return false;
    }

    let rest: String = chars.collect();
    let rest = rest.trim();
    if rest.chars().count() < 2 {
        return false;
    }

    let Some(first) = rest.chars().next() else {
        return false;
    };
    if !first.is_alphabetic() || !first.is_uppercase() {
        return false;
    }

    if rest.contains(". ") {
        return false;
    }

    true
}

fn match_prefixed_caption(text: &str, prefixes: &[&str]) -> Option<String> {
    let rest = prefixes
        .iter()
        .find_map(|prefix| strip_ci_prefix(text, prefix))?;

    let mut chars = rest.chars().peekable();
    if matches!(chars.peek(), Some(ch) if ch.is_alphabetic()) {
        return None;
    }

    while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == '\u{00A0}' || *ch == '№') {
        chars.next();
    }

    let mut saw_digit = false;
    let mut ended_with_dot = false;
    while matches!(chars.peek(), Some(ch) if ch.is_ascii_digit() || *ch == '.') {
        if let Some(ch) = chars.next() {
            if ch.is_ascii_digit() {
                saw_digit = true;
                ended_with_dot = false;
            } else {
                ended_with_dot = true;
            }
        }
    }

    if !saw_digit {
        return None;
    }

    while matches!(chars.peek(), Some(ch) if ch.is_whitespace() || *ch == '\u{00A0}') {
        chars.next();
    }

    match chars.peek().copied() {
        None => Some(String::new()),
        Some('-' | '–' | '—' | '−' | ':' | '.') => {
            chars.next();
            let body: String = chars.collect();
            Some(clean_caption_body(&body))
        }
        Some(_) if ended_with_dot => {
            let body: String = chars.collect();
            Some(clean_caption_body(&body))
        }
        Some(_) => None,
    }
}

fn strip_ci_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut text_iter = text.char_indices();
    for expected in prefix.chars() {
        let (_, actual) = text_iter.next()?;
        if !actual.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    let end = text_iter.next().map(|(idx, _)| idx).unwrap_or(text.len());
    Some(&text[end..])
}

fn clean_caption_body(body: &str) -> String {
    let trimmed = body
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{00A0}' || ch == '-' || ch == '–' || ch == '—');
    trimmed.trim_end_matches('.').trim().to_string()
}

pub fn is_caption_style_id(style_id: Option<&str>) -> bool {
    let Some(id) = style_id else {
        return false;
    };
    let lower = id.to_lowercase();
    lower.contains("caption") || lower.contains("подпись")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_various_russian_caption_formats() {
        assert_eq!(
            extract_caption_body("Рисунок 1 - Схема цепи", false),
            Some("Схема цепи".to_string())
        );
        assert_eq!(
            extract_caption_body("Рис. 2. График зависимости.", false),
            Some("График зависимости".to_string())
        );
        assert_eq!(
            extract_caption_body("рис 12 — Интерфейс программы", false),
            Some("Интерфейс программы".to_string())
        );
        assert_eq!(
            extract_caption_body("Рисунок 3: Общий вид", false),
            Some("Общий вид".to_string())
        );
        assert_eq!(
            extract_caption_body("Рис. 1.2 - Узел крепления", false),
            Some("Узел крепления".to_string())
        );
        assert_eq!(
            extract_caption_body("Рис. 4", false),
            Some(String::new())
        );
    }

    #[test]
    fn parses_table_captions_and_rejects_prose() {
        assert_eq!(
            extract_table_caption_body("Таблица 3. Параметры сигнала.", false),
            Some("Параметры сигнала".to_string())
        );
        assert_eq!(
            extract_table_caption_body("Табл. 1 — Сравнение моделей", false),
            Some("Сравнение моделей".to_string())
        );
        assert_eq!(
            extract_table_caption_body("Таблица 2 содержит итоговые значения.", false),
            None
        );
    }

    #[test]
    fn detects_headings_accurately() {
        assert_eq!(detect_heading("ВВЕДЕНИЕ", None), Some(HeadingKind::Structural));
        assert_eq!(detect_heading("Заключение.", None), Some(HeadingKind::Structural));
        assert_eq!(
            detect_heading("Список использованных источников", None),
            Some(HeadingKind::Structural)
        );
        assert_eq!(detect_heading("Приложение А", None), Some(HeadingKind::Structural));
        assert_eq!(
            detect_heading("1.2 Архитектура модуля.", None),
            Some(HeadingKind::Section)
        );
        assert_eq!(
            detect_heading("2 Описание алгоритма", None),
            Some(HeadingKind::Section)
        );
        assert_eq!(detect_heading("Мой заголовок", Some("Heading1")), Some(HeadingKind::Section));
        assert_eq!(detect_heading("1. первый элемент списка;", None), None);
        assert_eq!(detect_heading("16.12.2026 г.", None), None);
        assert_eq!(detect_heading("5 дней до конца срока", None), None);
        assert_eq!(detect_heading("Обычный абзац:", None), None);
    }

    #[test]
    fn rejects_body_sentences_referencing_figures() {
        assert_eq!(
            extract_caption_body("Рисунок 1 показывает распределение нагрузки.", false),
            None
        );
        assert_eq!(
            extract_caption_body("Обычный абзац текста.", false),
            None
        );
        assert_eq!(
            extract_caption_body("Рисование схемы выполнено вручную.", false),
            None
        );
    }

    #[test]
    fn accepts_caption_style_without_prefix() {
        assert_eq!(
            extract_caption_body("Внешний вид стенда", true),
            Some("Внешний вид стенда".to_string())
        );
    }

    #[test]
    fn formats_normalized_captions() {
        let rules = EskdRules::default();
        assert_eq!(
            format_caption_text(2, "Блок-схема алгоритма", &rules),
            "Рисунок 2 - Блок-схема алгоритма"
        );
        assert_eq!(
            format_caption_text(1, "", &rules),
            "Рисунок 1 - Подпись рисунка"
        );
        assert_eq!(
            format_table_caption_text(1, "", &rules),
            "Таблица 1 - Название таблицы"
        );
    }
}
