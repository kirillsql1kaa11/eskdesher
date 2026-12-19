use crate::rules::EskdRules;

pub fn format_caption_text(index: usize, body: &str, rules: &EskdRules) -> String {
    let clean = body.trim();
    if clean.is_empty() {
        format!(
            "{} {}{}{}",
            rules.caption_prefix, index, rules.caption_separator, rules.placeholder_caption
        )
    } else {
        format!(
            "{} {}{}{}",
            rules.caption_prefix, index, rules.caption_separator, clean
        )
    }
}

pub fn extract_caption_body(text: &str, is_caption_style: bool) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(body) = match_prefixed_caption(trimmed) {
        return Some(body);
    }

    if is_caption_style {
        return Some(trimmed.to_string());
    }

    None
}

fn match_prefixed_caption(text: &str) -> Option<String> {
    let rest = strip_ci_prefix(text, "рисунок")
        .or_else(|| strip_ci_prefix(text, "рис."))
        .or_else(|| strip_ci_prefix(text, "рис"))
        .or_else(|| strip_ci_prefix(text, "figure"))
        .or_else(|| strip_ci_prefix(text, "fig."))
        .or_else(|| strip_ci_prefix(text, "fig"))?;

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
    fn formats_normalized_caption() {
        let rules = EskdRules::default();
        assert_eq!(
            format_caption_text(2, "Блок-схема алгоритма", &rules),
            "Рисунок 2 - Блок-схема алгоритма"
        );
        assert_eq!(
            format_caption_text(1, "", &rules),
            "Рисунок 1 - Подпись рисунка"
        );
    }
}
