// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Read-only inspection of an XML file: every element, attribute and text as a field, or the fields a local display definition (`*.view.json`, see `xml_view`) picks.
//! Values are never evaluated. GitHub issue #293; design `tasks/doc/design/293-xml-view.md`.
//!
//! The XML parts of masanork's `structured_preview.rs` (the fork's structured data preview), kept with their author; only the XML is taken.

use std::collections::BTreeMap;

pub mod xml_view;

const MAX_BYTES: usize = 1024 * 1024;
pub const SIZE_LIMIT_ERROR: &str = "Structured preview accepts files up to 1 MiB";
const MAX_FIELDS: usize = 1_000;
const MAX_DEPTH: usize = 32;

pub struct Field {
    pub name: String,
    pub path: String,
    pub value: String,
}

pub struct Preview {
    pub format: &'static str,
    pub fields: Vec<Field>,
}

/// Every element, attribute and text of the XML in `bytes`, in document order.
pub fn read(bytes: &[u8]) -> Result<Preview, String> {
    if bytes.len() > MAX_BYTES {
        return Err(SIZE_LIMIT_ERROR.into());
    }
    // Nested without end the file overflows the stack (GitHub issue #351): refused past `MAX_ELEMENT_NESTING`.
    if ibis_ooxml::nesting::element_nesting_exceeds(bytes, ibis_ooxml::nesting::MAX_ELEMENT_NESTING) {
        return Err("XML の要素の入れ子が深すぎます".into());
    }
    let mut fields = Vec::new();
    let doc = parse_xml(bytes)?;
    let root = doc.root_element();
    xml_fields(root, &format!("/{}", xml_name(root.tag_name().namespace(), root.tag_name().name())), 0, &mut fields)?;
    Ok(Preview { format: "XML", fields })
}

fn push(fields: &mut Vec<Field>, path: &str, name: &str, value: String) -> Result<(), String> {
    if fields.len() == MAX_FIELDS || path.len() > 4_096 {
        return Err("Structured preview is limited to 1,000 fields and 4 KiB paths".into());
    }
    fields.push(Field { name: name.into(), path: if path.is_empty() { "/".into() } else { path.into() }, value });
    Ok(())
}

fn check_depth(depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("Structured preview is limited to 32 levels".into());
    }
    Ok(())
}

fn parse_xml(bytes: &[u8]) -> Result<roxmltree::Document<'_>, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| "The preview requires UTF-8 text")?;
    let options = roxmltree::ParsingOptions { nodes_limit: 8_000, ..Default::default() };
    roxmltree::Document::parse_with_options(text, options).map_err(|_| "Invalid or unsupported XML".into())
}

fn xml_name(namespace: Option<&str>, local: &str) -> String {
    namespace.map_or_else(|| local.to_owned(), |ns| format!("{{{ns}}}{local}"))
}

fn xml_fields(node: roxmltree::Node<'_, '_>, path: &str, depth: usize, fields: &mut Vec<Field>) -> Result<(), String> {
    check_depth(depth)?;
    for attr in node.attributes() {
        let name = xml_name(attr.namespace(), attr.name());
        push(fields, &format!("{path}/@{name}"), attr.name(), attr.value().into())?;
    }
    let mut siblings = BTreeMap::<String, usize>::new();
    let mut text_index = 0;
    let mut has_elements = false;
    for child in node.children() {
        if child.is_element() {
            has_elements = true;
            let name = xml_name(child.tag_name().namespace(), child.tag_name().name());
            let index = siblings.entry(name.clone()).or_default();
            *index += 1;
            xml_fields(child, &format!("{path}/{name}[{index}]"), depth + 1, fields)?;
        } else if let Some(text) = child.text().filter(|text| child.is_text() && !text.trim().is_empty()) {
            text_index += 1;
            push(fields, &format!("{path}/#text[{text_index}]"), node.tag_name().name(), text.into())?;
        }
    }
    if !has_elements && text_index == 0 {
        push(fields, path, node.tag_name().name(), String::new())?;
    }
    Ok(())
}
