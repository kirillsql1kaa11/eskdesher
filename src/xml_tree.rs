use quick_xml::Reader;
use quick_xml::Writer;
use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesCData, BytesDecl, BytesEnd, BytesPI, BytesRef, BytesStart, BytesText, Event};
use std::io::Cursor;

#[derive(Debug, Clone)]
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
    CData(String),
    Comment(String),
    PI(String),
    Decl {
        version: String,
        encoding: Option<String>,
        standalone: Option<String>,
    },
    DocType(String),
    GeneralRef(String),
}

#[derive(Debug, Clone)]
pub struct XmlElement {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
}

impl XmlElement {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn with_attr(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.set_attr(key, value);
        self
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        let value = value.into();
        if let Some((_, existing)) = self.attrs.iter_mut().find(|(k, _)| k == &key) {
            *existing = value;
        } else {
            self.attrs.push((key, value));
        }
    }

    pub fn remove_attr(&mut self, key: &str) {
        self.attrs.retain(|(k, _)| k != key);
    }

    pub fn child_element(&self, name: &str) -> Option<&XmlElement> {
        self.children.iter().find_map(|node| match node {
            XmlNode::Element(el) if el.name == name => Some(el),
            _ => None,
        })
    }

    pub fn child_element_mut(&mut self, name: &str) -> Option<&mut XmlElement> {
        self.children.iter_mut().find_map(|node| match node {
            XmlNode::Element(el) if el.name == name => Some(el),
            _ => None,
        })
    }

    pub fn ensure_child_element_mut(&mut self, name: &str) -> &mut XmlElement {
        if let Some(idx) = self
            .children
            .iter()
            .position(|node| matches!(node, XmlNode::Element(el) if el.name == name))
        {
            match &mut self.children[idx] {
                XmlNode::Element(el) => el,
                _ => unreachable!(),
            }
        } else {
            self.children.push(XmlNode::Element(XmlElement::new(name)));
            match self.children.last_mut() {
                Some(XmlNode::Element(el)) => el,
                _ => unreachable!(),
            }
        }
    }

    pub fn upsert_ordered_child(&mut self, element: XmlElement, rank: fn(&str) -> usize) {
        if let Some(idx) = self
            .children
            .iter()
            .position(|node| matches!(node, XmlNode::Element(el) if el.name == element.name))
        {
            self.children[idx] = XmlNode::Element(element);
            return;
        }
        let target_rank = rank(&element.name);
        let insert_idx = self
            .children
            .iter()
            .position(|node| matches!(node, XmlNode::Element(el) if rank(&el.name) > target_rank))
            .unwrap_or(self.children.len());
        self.children.insert(insert_idx, XmlNode::Element(element));
    }

    pub fn text_content(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            match child {
                XmlNode::Text(t) | XmlNode::CData(t) => out.push_str(t),
                XmlNode::GeneralRef(r) => {
                    if let Some(resolved) = decode_general_ref(r) {
                        out.push_str(&resolved);
                    }
                }
                XmlNode::Element(el) => out.push_str(&el.text_content()),
                _ => {}
            }
        }
        out
    }

    pub fn has_any_descendant(&self, names: &[&str]) -> bool {
        for child in &self.children {
            if let XmlNode::Element(el) = child {
                if names.contains(&el.name.as_str()) || el.has_any_descendant(names) {
                    return true;
                }
            }
        }
        false
    }
}

fn decode_general_ref(reference: &str) -> Option<String> {
    if let Some(resolved) = resolve_predefined_entity(reference) {
        return Some(resolved.to_string());
    }
    if let Some(hex) = reference.strip_prefix("#x").or_else(|| reference.strip_prefix("#X")) {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    if let Some(dec) = reference.strip_prefix('#') {
        let code = dec.parse::<u32>().ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    None
}

pub fn parse_xml(input: &str) -> Result<Vec<XmlNode>, String> {
    let mut reader = Reader::from_str(input);
    let mut stack: Vec<XmlElement> = Vec::new();
    let mut roots: Vec<XmlNode> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_string();
                let attrs = read_attrs(&e)?;
                stack.push(XmlElement {
                    name,
                    attrs,
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().to_string();
                let attrs = read_attrs(&e)?;
                let node = XmlNode::Element(XmlElement {
                    name,
                    attrs,
                    children: Vec::new(),
                });
                push_node(&mut stack, &mut roots, node);
            }
            Ok(Event::End(_)) => {
                let el = stack
                    .pop()
                    .ok_or_else(|| "Нарушена структура XML: лишний закрывающий тег".to_string())?;
                push_node(&mut stack, &mut roots, XmlNode::Element(el));
            }
            Ok(Event::Text(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::Text(e.as_ref().to_string()));
            }
            Ok(Event::CData(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::CData(e.as_ref().to_string()));
            }
            Ok(Event::Comment(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::Comment(e.as_ref().to_string()));
            }
            Ok(Event::PI(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::PI(e.as_ref().to_string()));
            }
            Ok(Event::Decl(e)) => {
                let version = e
                    .version()
                    .map_err(|err| format!("Ошибка версии XML: {err}"))?
                    .into_owned();
                let encoding = match e.encoding() {
                    Some(res) => Some(
                        res.map_err(|err| format!("Ошибка кодировки XML: {err}"))?
                            .into_owned(),
                    ),
                    None => None,
                };
                let standalone = match e.standalone() {
                    Some(res) => Some(
                        res.map_err(|err| format!("Ошибка standalone XML: {err}"))?
                            .into_owned(),
                    ),
                    None => None,
                };
                push_node(
                    &mut stack,
                    &mut roots,
                    XmlNode::Decl {
                        version,
                        encoding,
                        standalone,
                    },
                );
            }
            Ok(Event::DocType(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::DocType(e.as_ref().to_string()));
            }
            Ok(Event::GeneralRef(e)) => {
                push_node(&mut stack, &mut roots, XmlNode::GeneralRef(e.as_ref().to_string()));
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(format!("Ошибка разбора XML: {err}")),
        }
    }

    if !stack.is_empty() {
        return Err("Нарушена структура XML: не закрыт один из тегов".to_string());
    }

    Ok(roots)
}

fn read_attrs(e: &BytesStart<'_>) -> Result<Vec<(String, String)>, String> {
    let mut attrs = Vec::new();
    for attr in e.attributes().with_checks(false) {
        let attr = attr.map_err(|err| format!("Ошибка атрибута XML: {err}"))?;
        let key = attr.key.as_ref().to_string();
        let value = attr
            .normalized_value(XmlVersion::Explicit1_0)
            .map_err(|err| format!("Ошибка значения атрибута XML: {err}"))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(attrs)
}

fn push_node(stack: &mut [XmlElement], roots: &mut Vec<XmlNode>, node: XmlNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

pub fn serialize_xml(nodes: &[XmlNode]) -> Result<String, String> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    for node in nodes {
        write_node(&mut writer, node, 0)?;
    }
    let bytes = writer.into_inner().into_inner();
    String::from_utf8(bytes).map_err(|err| format!("Ошибка сериализации UTF-8 XML: {err}"))
}

fn write_node(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    node: &XmlNode,
    depth: usize,
) -> Result<(), String> {
    match node {
        XmlNode::Element(el) => {
            let mut start = BytesStart::new(el.name.as_str());
            for (k, v) in &el.attrs {
                start.push_attribute((k.as_str(), v.as_str()));
            }
            if el.children.is_empty() {
                writer
                    .write_event(Event::Empty(start))
                    .map_err(|err| format!("Ошибка записи XML-тега: {err}"))?;
            } else {
                writer
                    .write_event(Event::Start(start))
                    .map_err(|err| format!("Ошибка записи XML-тега: {err}"))?;
                for child in &el.children {
                    write_node(writer, child, depth + 1)?;
                }
                writer
                    .write_event(Event::End(BytesEnd::new(el.name.as_str())))
                    .map_err(|err| format!("Ошибка закрытия XML-тега: {err}"))?;
            }
        }
        XmlNode::Text(text) => {
            if depth == 0 && text.trim().is_empty() {
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                writer
                    .write_event(Event::Text(BytesText::from_escaped(normalized)))
                    .map_err(|err| format!("Ошибка записи текста XML: {err}"))?;
            } else {
                writer
                    .write_event(Event::Text(BytesText::new(text)))
                    .map_err(|err| format!("Ошибка записи текста XML: {err}"))?;
            }
        }
        XmlNode::CData(text) => {
            writer
                .write_event(Event::CData(BytesCData::new(text)))
                .map_err(|err| format!("Ошибка записи CDATA: {err}"))?;
        }
        XmlNode::Comment(text) => {
            writer
                .write_event(Event::Comment(BytesText::new(text)))
                .map_err(|err| format!("Ошибка записи комментария XML: {err}"))?;
        }
        XmlNode::PI(text) => {
            writer
                .write_event(Event::PI(BytesPI::new(text)))
                .map_err(|err| format!("Ошибка записи PI XML: {err}"))?;
        }
        XmlNode::Decl {
            version,
            encoding,
            standalone,
        } => {
            let decl = BytesDecl::new(
                version.as_str(),
                encoding.as_deref(),
                standalone.as_deref(),
            );
            writer
                .write_event(Event::Decl(decl))
                .map_err(|err| format!("Ошибка записи заголовка XML: {err}"))?;
        }
        XmlNode::DocType(text) => {
            writer
                .write_event(Event::DocType(BytesText::new(text)))
                .map_err(|err| format!("Ошибка записи DOCTYPE: {err}"))?;
        }
        XmlNode::GeneralRef(reference) => {
            writer
                .write_event(Event::GeneralRef(BytesRef::new(reference)))
                .map_err(|err| format!("Ошибка записи XML-сущности: {err}"))?;
        }
    }
    Ok(())
}
