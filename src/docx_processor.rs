use crate::caption::{
    HeadingKind, detect_heading, extract_caption_body, extract_table_caption_body,
    format_caption_text, format_table_caption_text, is_caption_style_id, strip_trailing_dot,
};
use crate::rules::EskdRules;
use crate::xml_tree::{XmlElement, XmlNode, parse_xml, serialize_xml};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

#[derive(Debug, Clone, Default)]
pub struct ConversionStats {
    pub paragraphs_formatted: usize,
    pub figures_found: usize,
    pub captions_normalized: usize,
    pub captions_inserted: usize,
    pub tables_found: usize,
    pub table_captions_normalized: usize,
    pub table_captions_inserted: usize,
    pub table_paragraphs_formatted: usize,
    pub headings_formatted: usize,
    pub sections_margined: usize,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct ConversionResult {
    pub output_bytes: Vec<u8>,
    pub stats: ConversionStats,
}

pub fn convert_docx_bytes(input: &[u8], rules: &EskdRules) -> Result<ConversionResult, String> {
    let started = std::time::Instant::now();
    let reader = Cursor::new(input);
    let mut archive = ZipArchive::new(reader).map_err(|_| {
        "Не удалось открыть файл. Убедитесь, что это корректный документ .docx".to_string()
    })?;

    if archive.by_name("word/document.xml").is_err() {
        return Err(
            "В архиве отсутствует word/document.xml. Выберите файл Microsoft Word (.docx)"
                .to_string(),
        );
    }

    let mut stats = ConversionStats::default();
    let mut out_buffer = Vec::with_capacity(input.len() + 16_384);
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut out_buffer));
        let entry_count = archive.len();

        for idx in 0..entry_count {
            let mut file = archive
                .by_index(idx)
                .map_err(|err| format!("Ошибка чтения элемента архива: {err}"))?;
            let name = file
                .name()
                .map_err(|err| format!("Ошибка имени элемента архива: {err}"))?
                .into_owned();

            if name == "word/document.xml" {
                let mut xml = String::new();
                file.read_to_string(&mut xml)
                    .map_err(|err| format!("Ошибка чтения word/document.xml: {err}"))?;
                let transformed = transform_document_xml(&xml, rules, &mut stats)?;
                let options = SimpleFileOptions::default().compression_method(file.compression());
                writer
                    .start_file(&name, options)
                    .map_err(|err| format!("Ошибка записи word/document.xml: {err}"))?;
                writer
                    .write_all(transformed.as_bytes())
                    .map_err(|err| format!("Ошибка сохранения word/document.xml: {err}"))?;
            } else if name == "word/styles.xml" && rules.normalize_styles_defaults {
                let mut xml = String::new();
                file.read_to_string(&mut xml)
                    .map_err(|err| format!("Ошибка чтения word/styles.xml: {err}"))?;
                let transformed = transform_styles_xml(&xml, rules)?;
                let options = SimpleFileOptions::default().compression_method(file.compression());
                writer
                    .start_file(&name, options)
                    .map_err(|err| format!("Ошибка записи word/styles.xml: {err}"))?;
                writer
                    .write_all(transformed.as_bytes())
                    .map_err(|err| format!("Ошибка сохранения word/styles.xml: {err}"))?;
            } else {
                writer
                    .raw_copy_file(file)
                    .map_err(|err| format!("Ошибка копирования {name}: {err}"))?;
            }
        }

        writer
            .finish()
            .map_err(|err| format!("Ошибка финализации .docx архива: {err}"))?;
    }

    stats.elapsed_ms = started.elapsed().as_millis();
    Ok(ConversionResult {
        output_bytes: out_buffer,
        stats,
    })
}

fn transform_document_xml(
    xml: &str,
    rules: &EskdRules,
    stats: &mut ConversionStats,
) -> Result<String, String> {
    let mut roots = parse_xml(xml)?;
    let doc_el = roots
        .iter_mut()
        .find_map(|node| match node {
            XmlNode::Element(el) if el.name == "w:document" => Some(el),
            _ => None,
        })
        .ok_or_else(|| "В word/document.xml не найден корневой тег w:document".to_string())?;

    let body = doc_el
        .child_element_mut("w:body")
        .ok_or_else(|| "В word/document.xml не найден тег w:body".to_string())?;

    let expanded = if rules.format_figures {
        split_mixed_image_paragraphs(std::mem::take(&mut body.children))
    } else {
        std::mem::take(&mut body.children)
    };

    let mut new_children: Vec<XmlNode> = Vec::with_capacity(expanded.len() + 12);
    let mut figure_index = 0usize;
    let mut table_index = 0usize;
    let mut idx = 0usize;

    while idx < expanded.len() {
        let node = &expanded[idx];
        let XmlNode::Element(el) = node else {
            new_children.push(node.clone());
            idx += 1;
            continue;
        };

        if el.name == "w:sectPr" {
            let mut sect = el.clone();
            if rules.apply_page_margins {
                apply_section_properties(&mut sect, rules);
                stats.sections_margined += 1;
            }
            new_children.push(XmlNode::Element(sect));
            idx += 1;
            continue;
        }

        if el.name == "w:tbl" {
            stats.tables_found += 1;
            if rules.table_captions {
                handle_table_caption(&mut new_children, el, &mut table_index, rules, stats);
            }
            let mut tbl = el.clone();
            if rules.format_tables {
                format_table_element(&mut tbl, rules, stats);
            }
            new_children.push(XmlNode::Element(tbl));
            idx += 1;
            continue;
        }

        if el.name != "w:p" {
            new_children.push(node.clone());
            idx += 1;
            continue;
        }

        if rules.format_figures && paragraph_has_image(el) {
            figure_index += 1;
            stats.figures_found += 1;

            let mut img_p = el.clone();
            format_image_paragraph(&mut img_p, rules);
            apply_inline_sect_pr_if_present(&mut img_p, rules, stats);
            new_children.push(XmlNode::Element(img_p));

            let mut look = idx + 1;
            while look < expanded.len() && is_ignorable_between_paragraphs(&expanded[look]) {
                look += 1;
            }

            let caption_candidate = if look < expanded.len() {
                match &expanded[look] {
                    XmlNode::Element(next_p)
                        if next_p.name == "w:p" && !paragraph_has_image(next_p) =>
                    {
                        let style = paragraph_style_id(next_p);
                        let text = paragraph_plain_text(next_p);
                        extract_caption_body(&text, is_caption_style_id(style))
                    }
                    _ => None,
                }
            } else {
                None
            };

            if let Some(body_text) = caption_candidate {
                let caption_text = format_caption_text(figure_index, &body_text, rules);
                if body_text.trim().is_empty() {
                    stats.captions_inserted += 1;
                } else {
                    stats.captions_normalized += 1;
                }
                push_blank_lines(&mut new_children, rules);
                let mut cap_p = match &expanded[look] {
                    XmlNode::Element(orig) => orig.clone(),
                    _ => XmlElement::new("w:p"),
                };
                replace_paragraph_with_caption(
                    &mut cap_p,
                    &caption_text,
                    rules.caption_alignment,
                    false,
                    rules,
                );
                apply_inline_sect_pr_if_present(&mut cap_p, rules, stats);
                new_children.push(XmlNode::Element(cap_p));
                stats.paragraphs_formatted += 1;

                let mut after = look + 1;
                while after < expanded.len() && is_ignorable_between_paragraphs(&expanded[after]) {
                    after += 1;
                }
                if after < expanded.len() && !is_sect_pr_node(&expanded[after]) {
                    push_blank_lines(&mut new_children, rules);
                }
                idx = after;
            } else {
                let caption_text = format_caption_text(figure_index, "", rules);
                stats.captions_inserted += 1;
                push_blank_lines(&mut new_children, rules);
                new_children.push(XmlNode::Element(make_caption_paragraph(
                    &caption_text,
                    rules.caption_alignment,
                    false,
                    rules,
                )));
                stats.paragraphs_formatted += 1;

                if look < expanded.len() && !is_sect_pr_node(&expanded[look]) {
                    push_blank_lines(&mut new_children, rules);
                }
                idx = look;
            }
            continue;
        }

        if is_blank_paragraph(el) {
            let mut blank_p = el.clone();
            format_blank_paragraph(&mut blank_p, rules);
            apply_inline_sect_pr_if_present(&mut blank_p, rules, stats);
            new_children.push(XmlNode::Element(blank_p));
            idx += 1;
            continue;
        }

        let style = paragraph_style_id(el);
        let text = paragraph_plain_text(el);

        if rules.format_figures {
            if let Some(body_text) = extract_caption_body(&text, is_caption_style_id(style)) {
                figure_index += 1;
                stats.captions_normalized += 1;
                let caption_text = format_caption_text(figure_index, &body_text, rules);
                let mut cap_p = el.clone();
                replace_paragraph_with_caption(
                    &mut cap_p,
                    &caption_text,
                    rules.caption_alignment,
                    false,
                    rules,
                );
                apply_inline_sect_pr_if_present(&mut cap_p, rules, stats);
                new_children.push(XmlNode::Element(cap_p));
                stats.paragraphs_formatted += 1;
                idx += 1;
                continue;
            }
        }

        if rules.table_captions && extract_table_caption_body(&text, false).is_some() {
            let mut cap_p = el.clone();
            format_body_paragraph(&mut cap_p, rules);
            apply_inline_sect_pr_if_present(&mut cap_p, rules, stats);
            new_children.push(XmlNode::Element(cap_p));
            stats.paragraphs_formatted += 1;
            idx += 1;
            continue;
        }

        if rules.format_headings {
            if let Some(kind) = detect_heading(&text, style) {
                let mut heading_p = el.clone();
                format_heading_paragraph(&mut heading_p, kind, rules);
                apply_inline_sect_pr_if_present(&mut heading_p, rules, stats);
                new_children.push(XmlNode::Element(heading_p));
                stats.headings_formatted += 1;
                stats.paragraphs_formatted += 1;
                idx += 1;
                continue;
            }
        }

        let mut body_p = el.clone();
        format_body_paragraph(&mut body_p, rules);
        apply_inline_sect_pr_if_present(&mut body_p, rules, stats);
        new_children.push(XmlNode::Element(body_p));
        stats.paragraphs_formatted += 1;
        idx += 1;
    }

    body.children = new_children;
    serialize_xml(&roots)
}

fn handle_table_caption(
    new_children: &mut Vec<XmlNode>,
    tbl: &XmlElement,
    table_index: &mut usize,
    rules: &EskdRules,
    stats: &mut ConversionStats,
) {
    let mut prev_pos = new_children.len();
    while prev_pos > 0 && is_ignorable_between_paragraphs(&new_children[prev_pos - 1]) {
        prev_pos -= 1;
    }

    let matched_body = if prev_pos > 0 {
        match &new_children[prev_pos - 1] {
            XmlNode::Element(prev_p) if prev_p.name == "w:p" => {
                let style = paragraph_style_id(prev_p);
                let text = paragraph_plain_text(prev_p);
                extract_table_caption_body(&text, is_caption_style_id(style))
            }
            _ => None,
        }
    } else {
        None
    };

    if let Some(body_text) = matched_body {
        *table_index += 1;
        let caption_text = format_table_caption_text(*table_index, &body_text, rules);
        if body_text.trim().is_empty() {
            stats.table_captions_inserted += 1;
        } else {
            stats.table_captions_normalized += 1;
        }
        let target_idx = prev_pos - 1;
        new_children.truncate(target_idx + 1);
        if let Some(XmlNode::Element(cap_p)) = new_children.get_mut(target_idx) {
            replace_paragraph_with_caption(
                cap_p,
                &caption_text,
                rules.table_caption_alignment,
                true,
                rules,
            );
        }
        return;
    }

    if is_borderless_layout_table(tbl) {
        return;
    }

    *table_index += 1;
    stats.table_captions_inserted += 1;
    let caption_text = format_table_caption_text(*table_index, "", rules);
    new_children.push(XmlNode::Element(make_caption_paragraph(
        &caption_text,
        rules.table_caption_alignment,
        true,
        rules,
    )));
    stats.paragraphs_formatted += 1;
}

fn is_borderless_layout_table(tbl: &XmlElement) -> bool {
    let Some(borders) = tbl
        .child_element("w:tblPr")
        .and_then(|pr| pr.child_element("w:tblBorders"))
    else {
        return false;
    };
    let sides = ["w:top", "w:left", "w:bottom", "w:right"];
    let mut found_any = false;
    for side in sides {
        if let Some(el) = borders.child_element(side) {
            found_any = true;
            let val = el.attr("w:val").unwrap_or("");
            if val != "none" && val != "nil" {
                return false;
            }
        } else {
            return false;
        }
    }
    found_any
}

fn apply_inline_sect_pr_if_present(
    p: &mut XmlElement,
    rules: &EskdRules,
    stats: &mut ConversionStats,
) {
    if !rules.apply_page_margins {
        return;
    }
    if let Some(ppr) = p.child_element_mut("w:pPr") {
        if let Some(sect) = ppr.child_element_mut("w:sectPr") {
            apply_section_properties(sect, rules);
            stats.sections_margined += 1;
        }
    }
}

fn apply_section_properties(sect: &mut XmlElement, rules: &EskdRules) {
    if rules.ensure_a4_size {
        let mut pg_sz = sect
            .child_element("w:pgSz")
            .cloned()
            .unwrap_or_else(|| XmlElement::new("w:pgSz"));
        let is_landscape = pg_sz.attr("w:orient") == Some("landscape");
        if is_landscape {
            pg_sz.set_attr("w:w", "16838");
            pg_sz.set_attr("w:h", "11906");
        } else {
            pg_sz.set_attr("w:w", "11906");
            pg_sz.set_attr("w:h", "16838");
        }
        sect.upsert_ordered_child(pg_sz, sect_pr_element_rank);
    }

    let mut pg_mar = sect
        .child_element("w:pgMar")
        .cloned()
        .unwrap_or_else(|| XmlElement::new("w:pgMar"));
    pg_mar.set_attr("w:top", rules.margin_top_twips.to_string());
    pg_mar.set_attr("w:right", rules.margin_right_twips.to_string());
    pg_mar.set_attr("w:bottom", rules.margin_bottom_twips.to_string());
    pg_mar.set_attr("w:left", rules.margin_left_twips.to_string());
    if pg_mar.attr("w:header").is_none() {
        pg_mar.set_attr("w:header", "708");
    }
    if pg_mar.attr("w:footer").is_none() {
        pg_mar.set_attr("w:footer", "708");
    }
    if pg_mar.attr("w:gutter").is_none() {
        pg_mar.set_attr("w:gutter", "0");
    }
    sect.upsert_ordered_child(pg_mar, sect_pr_element_rank);
}

fn transform_styles_xml(xml: &str, rules: &EskdRules) -> Result<String, String> {
    let mut roots = parse_xml(xml)?;
    let Some(styles_el) = roots.iter_mut().find_map(|node| match node {
        XmlNode::Element(el) if el.name == "w:styles" => Some(el),
        _ => None,
    }) else {
        return Ok(xml.to_string());
    };

    if let Some(doc_defaults) = styles_el.child_element_mut("w:docDefaults") {
        if let Some(rpr_default) = doc_defaults.child_element_mut("w:rPrDefault") {
            let rpr = rpr_default.ensure_child_element_mut("w:rPr");
            apply_run_properties(rpr, rules);
        }
        if let Some(ppr_default) = doc_defaults.child_element_mut("w:pPrDefault") {
            let ppr = ppr_default.ensure_child_element_mut("w:pPr");
            apply_spacing(ppr, rules);
        }
    }

    for child in &mut styles_el.children {
        if let XmlNode::Element(style) = child {
            if style.name != "w:style" {
                continue;
            }
            let is_paragraph = style.attr("w:type") == Some("paragraph");
            let is_normal = style.attr("w:styleId") == Some("Normal")
                || style.attr("w:default") == Some("1");
            if is_paragraph && is_normal {
                let ppr = style.ensure_child_element_mut("w:pPr");
                apply_spacing(ppr, rules);
                apply_justification(ppr, rules.body_alignment);
                apply_first_line_indent(ppr, rules.first_line_indent_twips);
                let rpr = style.ensure_child_element_mut("w:rPr");
                apply_run_properties(rpr, rules);
            }
        }
    }

    serialize_xml(&roots)
}

fn split_mixed_image_paragraphs(nodes: Vec<XmlNode>) -> Vec<XmlNode> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        let XmlNode::Element(el) = node else {
            out.push(node);
            continue;
        };
        if el.name != "w:p" || !paragraph_has_image(&el) {
            out.push(XmlNode::Element(el));
            continue;
        }
        if paragraph_plain_text(&el).trim().is_empty() {
            out.push(XmlNode::Element(el));
            continue;
        }

        let base_ppr = el.child_element("w:pPr").cloned();
        let mut text_children: Vec<XmlNode> = Vec::new();
        let mut image_children: Vec<XmlNode> = Vec::new();
        let emitted_start = out.len();

        let flush_text = |buf: &mut Vec<XmlNode>, out: &mut Vec<XmlNode>, ppr: &Option<XmlElement>| {
            if buf.is_empty() {
                return;
            }
            let mut p = XmlElement::new("w:p");
            if let Some(props) = ppr {
                let mut cloned = props.clone();
                cloned
                    .children
                    .retain(|c| !matches!(c, XmlNode::Element(e) if e.name == "w:sectPr"));
                p.children.push(XmlNode::Element(cloned));
            }
            p.children.append(buf);
            if !paragraph_plain_text(&p).trim().is_empty() {
                out.push(XmlNode::Element(p));
            }
        };

        let flush_image = |buf: &mut Vec<XmlNode>, out: &mut Vec<XmlNode>| {
            if buf.is_empty() {
                return;
            }
            let mut p = XmlElement::new("w:p");
            p.children.append(buf);
            out.push(XmlNode::Element(p));
        };

        for child in el.children {
            match child {
                XmlNode::Element(sub) if sub.name == "w:pPr" => {}
                XmlNode::Element(sub) if element_has_image(&sub) => {
                    if !text_children.is_empty() {
                        flush_text(&mut text_children, &mut out, &base_ppr);
                    }
                    image_children.push(XmlNode::Element(sub));
                    flush_image(&mut image_children, &mut out);
                }
                other => {
                    text_children.push(other);
                }
            }
        }

        flush_text(&mut text_children, &mut out, &base_ppr);

        if let Some(props) = base_ppr {
            if let Some(XmlNode::Element(sect_el)) = props
                .children
                .into_iter()
                .find(|c| matches!(c, XmlNode::Element(e) if e.name == "w:sectPr"))
            {
                if out.len() > emitted_start {
                    if let Some(XmlNode::Element(last_p)) = out.last_mut() {
                        let ppr = last_p.ensure_child_element_mut("w:pPr");
                        ppr.upsert_ordered_child(sect_el, ppr_element_rank);
                    }
                }
            }
        }
    }
    out
}

fn format_table_element(tbl: &mut XmlElement, rules: &EskdRules, stats: &mut ConversionStats) {
    for child in &mut tbl.children {
        if let XmlNode::Element(el) = child {
            if el.name == "w:p" {
                format_table_paragraph(el, rules);
                stats.table_paragraphs_formatted += 1;
            } else if el.name == "w:tr" || el.name == "w:tc" || el.name == "w:tbl" {
                format_table_element(el, rules, stats);
            }
        }
    }
}

fn format_table_paragraph(p: &mut XmlElement, rules: &EskdRules) {
    let ppr = ensure_ppr_first(p);
    apply_spacing(ppr, rules);
    apply_first_line_indent(ppr, 0);
    let rpr = ppr.ensure_child_element_mut("w:rPr");
    apply_run_properties(rpr, rules);
    apply_runs_in_container(p, rules, false);
}

fn format_heading_paragraph(p: &mut XmlElement, kind: HeadingKind, rules: &EskdRules) {
    if rules.heading_strip_trailing_dot {
        strip_trailing_dot_in_paragraph(p);
    }
    let ppr = ensure_ppr_first(p);
    if rules.heading_keep_next {
        ppr.upsert_ordered_child(XmlElement::new("w:keepNext"), ppr_element_rank);
    }
    apply_spacing(ppr, rules);
    match kind {
        HeadingKind::Structural => {
            apply_justification(ppr, "center");
            apply_first_line_indent(ppr, 0);
        }
        HeadingKind::Section => {
            apply_justification(ppr, "left");
            apply_first_line_indent(ppr, rules.first_line_indent_twips);
        }
    }
    let rpr = ppr.ensure_child_element_mut("w:rPr");
    apply_run_properties(rpr, rules);
    if rules.heading_bold {
        apply_bold(rpr);
    }
    apply_runs_in_container(p, rules, rules.heading_bold);
}

fn strip_trailing_dot_in_paragraph(p: &mut XmlElement) {
    for child in p.children.iter_mut().rev() {
        if let XmlNode::Element(el) = child {
            if el.name == "w:r" && strip_dot_from_run(el) {
                return;
            }
            if matches!(el.name.as_str(), "w:hyperlink" | "w:smartTag" | "w:ins") {
                for inner in el.children.iter_mut().rev() {
                    if let XmlNode::Element(run) = inner {
                        if run.name == "w:r" && strip_dot_from_run(run) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

fn strip_dot_from_run(run: &mut XmlElement) -> bool {
    for child in run.children.iter_mut().rev() {
        if let XmlNode::Element(t) = child {
            if t.name == "w:t" {
                let raw = t.text_content();
                if raw.trim().is_empty() {
                    continue;
                }
                let stripped = strip_trailing_dot(&raw);
                if stripped != raw {
                    t.children.clear();
                    t.children.push(XmlNode::Text(stripped));
                }
                return true;
            }
        }
    }
    false
}

fn format_body_paragraph(p: &mut XmlElement, rules: &EskdRules) {
    let ppr = ensure_ppr_first(p);
    apply_spacing(ppr, rules);
    apply_justification(ppr, rules.body_alignment);
    apply_first_line_indent(ppr, rules.first_line_indent_twips);
    let rpr = ppr.ensure_child_element_mut("w:rPr");
    apply_run_properties(rpr, rules);
    apply_runs_in_container(p, rules, false);
}

fn format_image_paragraph(p: &mut XmlElement, rules: &EskdRules) {
    let ppr = ensure_ppr_first(p);
    apply_spacing(ppr, rules);
    apply_justification(ppr, rules.figure_alignment);
    apply_first_line_indent(ppr, 0);
    let rpr = ppr.ensure_child_element_mut("w:rPr");
    apply_run_properties(rpr, rules);
}

fn format_blank_paragraph(p: &mut XmlElement, rules: &EskdRules) {
    let ppr = ensure_ppr_first(p);
    apply_spacing(ppr, rules);
    apply_first_line_indent(ppr, 0);
    let rpr = ppr.ensure_child_element_mut("w:rPr");
    apply_run_properties(rpr, rules);
}

fn make_blank_paragraph(rules: &EskdRules) -> XmlElement {
    let mut p = XmlElement::new("w:p");
    format_blank_paragraph(&mut p, rules);
    p
}

fn make_caption_paragraph(
    text: &str,
    alignment: &str,
    keep_next: bool,
    rules: &EskdRules,
) -> XmlElement {
    let mut p = XmlElement::new("w:p");
    replace_paragraph_with_caption(&mut p, text, alignment, keep_next, rules);
    p
}

fn replace_paragraph_with_caption(
    p: &mut XmlElement,
    text: &str,
    alignment: &str,
    keep_next: bool,
    rules: &EskdRules,
) {
    let sect_pr = p
        .child_element("w:pPr")
        .and_then(|ppr| ppr.child_element("w:sectPr"))
        .cloned();

    let mut ppr = XmlElement::new("w:pPr");
    if keep_next {
        ppr.upsert_ordered_child(XmlElement::new("w:keepNext"), ppr_element_rank);
    }
    apply_spacing(&mut ppr, rules);
    apply_justification(&mut ppr, alignment);
    apply_first_line_indent(&mut ppr, 0);
    let mut p_rpr = XmlElement::new("w:rPr");
    apply_run_properties(&mut p_rpr, rules);
    ppr.upsert_ordered_child(p_rpr, ppr_element_rank);
    if let Some(sect) = sect_pr {
        ppr.upsert_ordered_child(sect, ppr_element_rank);
    }

    let mut run = XmlElement::new("w:r");
    let mut rpr = XmlElement::new("w:rPr");
    apply_run_properties(&mut rpr, rules);
    run.children.push(XmlNode::Element(rpr));

    let mut t = XmlElement::new("w:t").with_attr("xml:space", "preserve");
    t.children.push(XmlNode::Text(text.to_string()));
    run.children.push(XmlNode::Element(t));

    p.children.clear();
    p.children.push(XmlNode::Element(ppr));
    p.children.push(XmlNode::Element(run));
}

fn push_blank_lines(out: &mut Vec<XmlNode>, rules: &EskdRules) {
    for _ in 0..rules.blank_lines_around_caption {
        out.push(XmlNode::Element(make_blank_paragraph(rules)));
    }
}

fn ensure_ppr_first(p: &mut XmlElement) -> &mut XmlElement {
    if let Some(idx) = p
        .children
        .iter()
        .position(|node| matches!(node, XmlNode::Element(el) if el.name == "w:pPr"))
    {
        if idx != 0 {
            let ppr = p.children.remove(idx);
            p.children.insert(0, ppr);
        }
    } else {
        p.children.insert(0, XmlNode::Element(XmlElement::new("w:pPr")));
    }
    match &mut p.children[0] {
        XmlNode::Element(el) => el,
        _ => unreachable!(),
    }
}

fn apply_spacing(ppr: &mut XmlElement, rules: &EskdRules) {
    let mut spacing = ppr
        .child_element("w:spacing")
        .cloned()
        .unwrap_or_else(|| XmlElement::new("w:spacing"));
    spacing.remove_attr("w:beforeLines");
    spacing.remove_attr("w:afterLines");
    spacing.remove_attr("w:beforeAutospacing");
    spacing.remove_attr("w:afterAutospacing");
    spacing.set_attr("w:before", rules.space_before_twips.to_string());
    spacing.set_attr("w:after", rules.space_after_twips.to_string());
    spacing.set_attr("w:line", rules.line_spacing_twips.to_string());
    spacing.set_attr("w:lineRule", "auto");
    ppr.upsert_ordered_child(spacing, ppr_element_rank);
}

fn apply_justification(ppr: &mut XmlElement, jc_val: &str) {
    let jc = XmlElement::new("w:jc").with_attr("w:val", jc_val);
    ppr.upsert_ordered_child(jc, ppr_element_rank);
}

fn apply_first_line_indent(ppr: &mut XmlElement, first_line_twips: u32) {
    let mut ind = XmlElement::new("w:ind");
    ind.set_attr("w:left", "0");
    ind.set_attr("w:right", "0");
    ind.set_attr("w:firstLine", first_line_twips.to_string());
    ppr.upsert_ordered_child(ind, ppr_element_rank);
}

fn apply_runs_in_container(el: &mut XmlElement, rules: &EskdRules, force_bold: bool) {
    for child in &mut el.children {
        if let XmlNode::Element(sub) = child {
            match sub.name.as_str() {
                "w:r" => {
                    let rpr = ensure_rpr_first(sub);
                    apply_run_properties(rpr, rules);
                    if force_bold {
                        apply_bold(rpr);
                    }
                }
                "w:hyperlink" | "w:smartTag" | "w:fldSimple" | "w:sdt" | "w:sdtContent"
                | "w:ins" => {
                    apply_runs_in_container(sub, rules, force_bold);
                }
                _ => {}
            }
        }
    }
}

fn ensure_rpr_first(run: &mut XmlElement) -> &mut XmlElement {
    if let Some(idx) = run
        .children
        .iter()
        .position(|node| matches!(node, XmlNode::Element(el) if el.name == "w:rPr"))
    {
        if idx != 0 {
            let rpr = run.children.remove(idx);
            run.children.insert(0, rpr);
        }
    } else {
        run.children.insert(0, XmlNode::Element(XmlElement::new("w:rPr")));
    }
    match &mut run.children[0] {
        XmlNode::Element(el) => el,
        _ => unreachable!(),
    }
}

fn apply_bold(rpr: &mut XmlElement) {
    rpr.upsert_ordered_child(XmlElement::new("w:b"), rpr_element_rank);
    rpr.upsert_ordered_child(XmlElement::new("w:bCs"), rpr_element_rank);
}

fn apply_run_properties(rpr: &mut XmlElement, rules: &EskdRules) {
    let mut rfonts = rpr
        .child_element("w:rFonts")
        .cloned()
        .unwrap_or_else(|| XmlElement::new("w:rFonts"));
    rfonts.remove_attr("w:asciiTheme");
    rfonts.remove_attr("w:hAnsiTheme");
    rfonts.remove_attr("w:cstheme");
    rfonts.remove_attr("w:eastAsiaTheme");
    rfonts.set_attr("w:ascii", rules.font_name);
    rfonts.set_attr("w:hAnsi", rules.font_name);
    rfonts.set_attr("w:cs", rules.font_name);
    rfonts.set_attr("w:eastAsia", rules.font_name);
    rpr.upsert_ordered_child(rfonts, rpr_element_rank);

    let color = XmlElement::new("w:color").with_attr("w:val", rules.font_color_hex);
    rpr.upsert_ordered_child(color, rpr_element_rank);

    let size_val = rules.font_size_half_points.to_string();
    let sz = XmlElement::new("w:sz").with_attr("w:val", &size_val);
    let sz_cs = XmlElement::new("w:szCs").with_attr("w:val", &size_val);
    rpr.upsert_ordered_child(sz, rpr_element_rank);
    rpr.upsert_ordered_child(sz_cs, rpr_element_rank);
}

fn paragraph_style_id(p: &XmlElement) -> Option<&str> {
    p.child_element("w:pPr")
        .and_then(|ppr| ppr.child_element("w:pStyle"))
        .and_then(|s| s.attr("w:val"))
}

fn paragraph_plain_text(p: &XmlElement) -> String {
    let mut out = String::new();
    collect_text_elements(p, &mut out);
    out
}

fn collect_text_elements(el: &XmlElement, out: &mut String) {
    for child in &el.children {
        if let XmlNode::Element(sub) = child {
            match sub.name.as_str() {
                "w:t" => out.push_str(&sub.text_content()),
                "w:tab" => out.push('\t'),
                "w:br" | "w:cr" => out.push(' '),
                "w:delText" | "w:instrText" | "w:pPr" | "w:rPr" | "w:drawing" | "w:pict" => {}
                _ => collect_text_elements(sub, out),
            }
        }
    }
}

fn paragraph_has_image(p: &XmlElement) -> bool {
    element_has_image(p)
}

const IMAGE_TAGS: &[&str] = &["w:drawing", "w:pict", "v:imagedata", "a:blip", "w:object"];

fn element_has_image(el: &XmlElement) -> bool {
    IMAGE_TAGS.contains(&el.name.as_str()) || el.has_any_descendant(IMAGE_TAGS)
}

fn is_ignorable_between_paragraphs(node: &XmlNode) -> bool {
    is_blank_paragraph_node(node) || matches!(node, XmlNode::Text(t) if t.trim().is_empty())
}

fn is_blank_paragraph_node(node: &XmlNode) -> bool {
    matches!(node, XmlNode::Element(el) if el.name == "w:p" && is_blank_paragraph(el))
}

fn is_blank_paragraph(p: &XmlElement) -> bool {
    !paragraph_has_image(p)
        && paragraph_plain_text(p).trim().is_empty()
        && !p.has_any_descendant(&["w:br", "w:sectPr"])
}

fn is_sect_pr_node(node: &XmlNode) -> bool {
    matches!(node, XmlNode::Element(el) if el.name == "w:sectPr")
}

fn ppr_element_rank(name: &str) -> usize {
    match name {
        "w:pStyle" => 1,
        "w:keepNext" => 2,
        "w:keepLines" => 3,
        "w:pageBreakBefore" => 4,
        "w:framePr" => 5,
        "w:widowControl" => 6,
        "w:numPr" => 7,
        "w:suppressLineNumbers" => 8,
        "w:pBdr" => 9,
        "w:shd" => 10,
        "w:tabs" => 11,
        "w:suppressAutoHyphens" => 12,
        "w:kinsoku" => 13,
        "w:wordWrap" => 14,
        "w:overflowPunct" => 15,
        "w:topLinePunct" => 16,
        "w:autoSpaceDE" => 17,
        "w:autoSpaceDN" => 18,
        "w:bidi" => 19,
        "w:adjustRightInd" => 20,
        "w:snapToGrid" => 21,
        "w:spacing" => 22,
        "w:ind" => 23,
        "w:contextualSpacing" => 24,
        "w:mirrorIndents" => 25,
        "w:suppressOverlap" => 26,
        "w:jc" => 27,
        "w:textDirection" => 28,
        "w:textAlignment" => 29,
        "w:textboxTightWrap" => 30,
        "w:outlineLvl" => 31,
        "w:divId" => 32,
        "w:cnfStyle" => 33,
        "w:rPr" => 34,
        "w:sectPr" => 35,
        "w:pPrChange" => 36,
        _ => 30,
    }
}

fn rpr_element_rank(name: &str) -> usize {
    match name {
        "w:rStyle" => 1,
        "w:rFonts" => 2,
        "w:b" => 3,
        "w:bCs" => 4,
        "w:i" => 5,
        "w:iCs" => 6,
        "w:caps" => 7,
        "w:smallCaps" => 8,
        "w:strike" => 9,
        "w:dstrike" => 10,
        "w:outline" => 11,
        "w:shadow" => 12,
        "w:emboss" => 13,
        "w:imprint" => 14,
        "w:noProof" => 15,
        "w:snapToGrid" => 16,
        "w:vanish" => 17,
        "w:webHidden" => 18,
        "w:color" => 19,
        "w:spacing" => 20,
        "w:w" => 21,
        "w:kern" => 22,
        "w:position" => 23,
        "w:sz" => 24,
        "w:szCs" => 25,
        "w:highlight" => 26,
        "w:u" => 27,
        "w:effect" => 28,
        "w:bdr" => 29,
        "w:shd" => 30,
        "w:fitText" => 31,
        "w:vertAlign" => 32,
        "w:rtl" => 33,
        "w:cs" => 34,
        "w:em" => 35,
        "w:lang" => 36,
        "w:eastAsianLayout" => 37,
        "w:specVanish" => 38,
        "w:oMath" => 39,
        "w:rPrChange" => 40,
        _ => 35,
    }
}

fn sect_pr_element_rank(name: &str) -> usize {
    match name {
        "w:headerReference" => 1,
        "w:footerReference" => 2,
        "w:footnotePr" => 3,
        "w:endnotePr" => 4,
        "w:type" => 5,
        "w:pgSz" => 6,
        "w:pgMar" => 7,
        "w:paperSrc" => 8,
        "w:pgBorders" => 9,
        "w:lnNumType" => 10,
        "w:pgNumType" => 11,
        "w:cols" => 12,
        "w:formProt" => 13,
        "w:vAlign" => 14,
        "w:noEndnote" => 15,
        "w:titlePg" => 16,
        "w:textDirection" => 17,
        "w:bidi" => 18,
        "w:rtlGutter" => 19,
        "w:docGrid" => 20,
        "w:printerSettings" => 21,
        "w:sectPrChange" => 22,
        _ => 15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::CompressionMethod;

    fn build_test_docx(document_xml: &str, styles_xml: &str, media: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut zw = ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zw.start_file("[Content_Types].xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#,
            )
            .unwrap();
            zw.start_file("word/document.xml", opts).unwrap();
            zw.write_all(document_xml.as_bytes()).unwrap();
            zw.start_file("word/styles.xml", opts).unwrap();
            zw.write_all(styles_xml.as_bytes()).unwrap();
            zw.start_file("word/media/image1.png", opts).unwrap();
            zw.write_all(media).unwrap();
            zw.finish().unwrap();
        }
        buf
    }

    fn read_entry(bytes: &[u8], name: &str) -> Vec<u8> {
        let mut ar = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut f = ar.by_name(name).unwrap();
        let mut out = Vec::new();
        f.read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn prolog_crlf_never_emits_escaped_cr_entity() {
        let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r><w:t>Привет</w:t></w:r></w:p><w:sectPr/></w:body></w:document>";
        let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>";
        let input = build_test_docx(doc, styles, b"");
        let result = convert_docx_bytes(&input, &EskdRules::default()).unwrap();
        let out_doc = String::from_utf8(read_entry(&result.output_bytes, "word/document.xml")).unwrap();
        let out_styles = String::from_utf8(read_entry(&result.output_bytes, "word/styles.xml")).unwrap();
        assert!(!out_doc.contains("&#13;"));
        assert!(!out_styles.contains("&#13;"));
        assert!(out_doc.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document"));
    }

    #[test]
    fn converts_body_figures_captions_tables_headings_and_margins() {
        let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
  <w:body>\
    <w:p><w:r><w:t>ВВЕДЕНИЕ.</w:t></w:r></w:p>\
    <w:p><w:r><w:t>1.1 Общая характеристика.</w:t></w:r></w:p>\
    <w:p>\
      <w:pPr>\
        <w:spacing w:before=\"120\" w:after=\"160\" w:line=\"276\" w:lineRule=\"auto\"/>\
        <w:ind w:left=\"200\" w:hanging=\"100\"/>\
        <w:jc w:val=\"left\"/>\
      </w:pPr>\
      <w:r>\
        <w:rPr>\
          <w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:asciiTheme=\"minorHAnsi\"/>\
          <w:b/>\
          <w:color w:val=\"FF0000\" w:themeColor=\"accent2\"/>\
          <w:sz w:val=\"22\"/>\
          <w:szCs w:val=\"22\"/>\
        </w:rPr>\
        <w:t xml:space=\"preserve\">Проверка текста &amp; спецсимволов &lt;1&gt;.</w:t>\
      </w:r>\
    </w:p>\
    <w:p><w:r><w:drawing><a:blip/></w:drawing></w:r></w:p>\
    <w:p><w:r><w:t>Рис. 7. Схема подключения.</w:t></w:r></w:p>\
    <w:p><w:r><w:t>Рисунок 1 показывает результат измерения.</w:t></w:r></w:p>\
    <w:p><w:r><w:t>Табл. 5. Параметры цепи.</w:t></w:r></w:p>\
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Ячейка таблицы</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
    <w:tbl><w:tblPr><w:tblBorders><w:top w:val=\"none\"/><w:left w:val=\"none\"/><w:bottom w:val=\"none\"/><w:right w:val=\"none\"/></w:tblBorders></w:tblPr><w:tr><w:tc><w:p><w:r><w:t>Подпись</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Данные</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
    <w:sectPr><w:pgMar w:top=\"567\" w:right=\"567\" w:bottom=\"567\" w:left=\"567\"/></w:sectPr>\
  </w:body>\
</w:document>";

        let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
  <w:docDefaults>\
    <w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Aptos\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault>\
    <w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault>\
  </w:docDefaults>\
  <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
    <w:pPr/>\
    <w:rPr/>\
  </w:style>\
</w:styles>";

        let fake_png = b"\x89PNG\r\n\x1a\nFAKE_IMAGE_DATA";
        let input = build_test_docx(doc, styles, fake_png);
        let result = convert_docx_bytes(&input, &EskdRules::default()).unwrap();

        assert_eq!(read_entry(&result.output_bytes, "word/media/image1.png"), fake_png);
        assert_eq!(result.stats.figures_found, 1);
        assert_eq!(result.stats.captions_normalized, 1);
        assert_eq!(result.stats.tables_found, 3);
        assert_eq!(result.stats.table_captions_normalized, 1);
        assert_eq!(result.stats.table_captions_inserted, 1);
        assert_eq!(result.stats.headings_formatted, 2);
        assert_eq!(result.stats.sections_margined, 1);

        let out_doc_xml =
            String::from_utf8(read_entry(&result.output_bytes, "word/document.xml")).unwrap();
        assert!(!out_doc_xml.contains("&#13;"));
        assert!(!out_doc_xml.contains("Продолжение таблицы"));

        let roots = parse_xml(&out_doc_xml).unwrap();
        let doc_el = roots
            .iter()
            .find_map(|n| match n {
                XmlNode::Element(el) if el.name == "w:document" => Some(el),
                _ => None,
            })
            .unwrap();
        let body = doc_el.child_element("w:body").unwrap();

        let p_items: Vec<&XmlElement> = body
            .children
            .iter()
            .filter_map(|n| match n {
                XmlNode::Element(el) if el.name == "w:p" => Some(el),
                _ => None,
            })
            .collect();

        assert_eq!(paragraph_plain_text(p_items[0]), "ВВЕДЕНИЕ");
        assert_eq!(
            p_items[0].child_element("w:pPr").unwrap().child_element("w:jc").unwrap().attr("w:val"),
            Some("center")
        );
        assert!(p_items[0].child_element("w:pPr").unwrap().child_element("w:keepNext").is_some());

        assert_eq!(paragraph_plain_text(p_items[1]), "1.1 Общая характеристика");
        assert_eq!(
            p_items[1].child_element("w:pPr").unwrap().child_element("w:ind").unwrap().attr("w:firstLine"),
            Some("850")
        );
        assert!(p_items[1].child_element("w:pPr").unwrap().child_element("w:keepNext").is_some());

        assert!(paragraph_plain_text(p_items[2]).contains("& спецсимволов <1>"));
        assert!(paragraph_has_image(p_items[3]));
        assert!(is_blank_paragraph(p_items[4]));
        assert_eq!(paragraph_plain_text(p_items[5]), "Рисунок 1 - Схема подключения");
        assert!(is_blank_paragraph(p_items[6]));
        assert_eq!(
            paragraph_plain_text(p_items[7]),
            "Рисунок 1 показывает результат измерения."
        );
        assert_eq!(paragraph_plain_text(p_items[8]), "Таблица 1 - Параметры цепи");
        assert_eq!(
            p_items[8].child_element("w:pPr").unwrap().child_element("w:jc").unwrap().attr("w:val"),
            Some("left")
        );
        assert!(p_items[8].child_element("w:pPr").unwrap().child_element("w:keepNext").is_some());
        assert_eq!(paragraph_plain_text(p_items[9]), "Таблица 2 - Название таблицы");

        let sect = body.child_element("w:sectPr").unwrap();
        let pg_mar = sect.child_element("w:pgMar").unwrap();
        assert_eq!(pg_mar.attr("w:left"), Some("1134"));
        assert_eq!(pg_mar.attr("w:right"), Some("850"));
        assert_eq!(pg_mar.attr("w:top"), Some("1134"));
        assert_eq!(pg_mar.attr("w:bottom"), Some("1134"));
    }

    #[test]
    fn converting_twice_is_idempotent() {
        let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
  <w:body>\
    <w:p><w:r><w:t>Введение.</w:t></w:r></w:p>\
    <w:p><w:r><w:t>Вводный абзац отчёта.</w:t></w:r></w:p>\
    <w:p><w:r><w:drawing><a:blip/></w:drawing></w:r></w:p>\
    <w:p><w:r><w:t>Рис. 2. Блок-схема.</w:t></w:r></w:p>\
    <w:p><w:r><w:t>Таблица 4. Сводка.</w:t></w:r></w:p>\
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Данные</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
    <w:p><w:r><w:t>Заключение по лабораторной работе.</w:t></w:r></w:p>\
    <w:sectPr/>\
  </w:body>\
</w:document>";
        let mut input = Vec::new();
        {
            let mut zw = ZipWriter::new(Cursor::new(&mut input));
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zw.start_file("word/document.xml", opts).unwrap();
            zw.write_all(doc.as_bytes()).unwrap();
            zw.finish().unwrap();
        }
        let rules = EskdRules::default();
        let first = convert_docx_bytes(&input, &rules).unwrap();
        let second = convert_docx_bytes(&first.output_bytes, &rules).unwrap();

        let extract_doc = |bytes: &[u8]| {
            let mut ar = ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut f = ar.by_name("word/document.xml").unwrap();
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            s
        };
        assert_eq!(extract_doc(&first.output_bytes), extract_doc(&second.output_bytes));
    }

    #[test]
    fn rejects_invalid_and_non_docx_archives() {
        assert!(convert_docx_bytes(b"not a zip", &EskdRules::default()).is_err());

        let mut buf = Vec::new();
        {
            let mut zw = ZipWriter::new(Cursor::new(&mut buf));
            zw.start_file("hello.txt", SimpleFileOptions::default()).unwrap();
            zw.write_all(b"hi").unwrap();
            zw.finish().unwrap();
        }
        assert!(convert_docx_bytes(&buf, &EskdRules::default()).is_err());
    }
}
