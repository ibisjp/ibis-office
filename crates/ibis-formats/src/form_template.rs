// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/270)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Populate tagged plain-text fields in a DOCX form template.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use ibis_ooxml::zip::{Archive, Writer};
use roxmltree::{Document, Node};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Error;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(crate) const PREFIX: &str = "ibis.form.";

/// Whether `id` can be a form field's ID: ASCII letters, digits, `.`, `_` and `-`.
pub(crate) fn valid_field_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_w_tag(node: Node, name: &str) -> bool {
    crate::package::is_word_ns(node.tag_name().namespace()) && node.tag_name().name() == name
}

fn w_attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name && crate::package::is_word_ns(a.namespace())).map(|a| a.value())
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|n| is_w_tag(*n, name))
}

struct Field<'a, 'input> {
    id: &'a str,
    control: Node<'a, 'input>,
    run: Node<'a, 'input>,
    text: Node<'a, 'input>,
}

fn fields<'a, 'input>(xml: &'a Document<'input>) -> Result<Vec<Field<'a, 'input>>, Error> {
    let mut fields = Vec::new();
    for node in xml.descendants().filter(|n| is_w_tag(*n, "sdt")) {
        let Some(id) = child(node, "sdtPr")
            .and_then(|props| child(props, "tag"))
            .and_then(|tag| w_attr(tag, "val"))
            .and_then(|tag| tag.strip_prefix(PREFIX))
        else {
            continue;
        };
        let unsupported = || Error::new(format!("Unsupported form field: {id}"));
        let content = child(node, "sdtContent").ok_or_else(unsupported)?;
        let run = child(content, "r").ok_or_else(unsupported)?;
        let text = child(run, "t").ok_or_else(unsupported)?;
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            || !node
                .parent()
                .is_some_and(|parent| is_w_tag(parent, "p"))
            || content.children().filter(Node::is_element).count() != 1
            || run
                .children()
                .filter(Node::is_element)
                .any(|n| n != text && !is_w_tag(n, "rPr"))
        {
            return Err(unsupported());
        }
        fields.push(Field {
            id,
            control: node,
            run,
            text,
        });
    }
    if fields.is_empty() {
        return Err(Error::new("No tagged DOCX form fields"));
    }
    Ok(fields)
}

fn package(bytes: &[u8]) -> Result<(Archive, String), Error> {
    let archive = Archive::new(Arc::from(bytes)).map_err(|e| Error::new(e.to_string()))?;
    let mut parts = archive
        .entries()
        .iter()
        .filter(|entry| entry.name == "word/document.xml");
    let document = parts
        .next()
        .ok_or_else(|| Error::new("Missing word/document.xml"))?;
    if parts.next().is_some() || document.size > 16 * 1024 * 1024 {
        return Err(Error::new("Unsupported DOCX main part"));
    }
    let xml = archive
        .read(document)
        .map_err(|e| Error::new(e.to_string()))?;
    let xml = String::from_utf8(xml).map_err(|e| Error::new(e.to_string()))?;
    Ok((archive, xml))
}

/// List the field IDs in the main document, including occurrence counts.
pub fn inspect(bytes: &[u8]) -> Result<BTreeMap<String, usize>, Error> {
    let (_, xml) = package(bytes)?;
    let xml = Document::parse(&xml).map_err(|e| Error::new(e.to_string()))?;
    let mut counts = BTreeMap::new();
    for field in fields(&xml)? {
        *counts.entry(field.id.to_owned()).or_default() += 1;
    }
    Ok(counts)
}

/// What a field of the form definition says (#270): its `type` (`text`, `date-ja`, `number`), the most characters the document may
/// show for it (`maxChars`), and, for a number, the Excel number format code that makes the text of the document (`format`, as in a cell;
/// `General` when absent). In the definition a field is either the type alone as a string (`"text"`) or `{type, maxChars, format}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    pub kind: String,
    pub max_chars: Option<usize>,
    pub format: Option<String>,
}

/// Why a value cannot go in a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    /// The value does not fit the type (not a number, not a date).
    Invalid,
    /// The text of the document would have `chars` characters, more than `max`.
    TooLong { chars: usize, max: usize },
}

impl FieldSpec {
    /// The spec of one entry of `fields`: a type string, or an object with `type` and optionally `maxChars` and `format`.
    pub fn from_json(value: &Value) -> Result<Self, Error> {
        let bad = |what: &str| Error::new(format!("Invalid field definition: {what}"));
        let (kind, max_chars, format) = match value {
            Value::String(kind) => (kind.as_str(), None, None),
            Value::Object(map) => {
                if let Some(key) = map.keys().find(|k| !matches!(k.as_str(), "type" | "maxChars" | "format")) {
                    return Err(bad(key));
                }
                let kind = map.get("type").and_then(Value::as_str).ok_or_else(|| bad("type"))?;
                let max = match map.get("maxChars") {
                    None => None,
                    Some(v) => Some(v.as_u64().filter(|n| *n > 0).and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad("maxChars"))?),
                };
                let format = match map.get("format") {
                    None => None,
                    Some(v) => Some(v.as_str().ok_or_else(|| bad("format"))?),
                };
                (kind, max, format)
            }
            _ => return Err(bad("a field is a type or an object")),
        };
        if !matches!(kind, "text" | "date-ja" | "number") {
            return Err(bad(kind));
        }
        if format.is_some() && kind != "number" {
            return Err(bad("format is for the type number"));
        }
        Ok(Self { kind: kind.to_owned(), max_chars, format: format.map(str::to_owned) })
    }

    /// The text the document shows for `value` (a number is read as a plain decimal and shown with the format), or why the value is
    /// refused as the wrong type. The length is not looked at; see [`FieldSpec::show`].
    pub fn shown(&self, value: &str) -> Result<String, Violation> {
        Ok(match self.kind.as_str() {
            "text" => value.replace("\r\n", "\n").replace('\r', "\n"),
            "date-ja" => japanese_date(value).ok_or(Violation::Invalid)?,
            _ => {
                let n = parse_number(value).ok_or(Violation::Invalid)?;
                let code = self.format.as_deref().unwrap_or("General");
                ibis_calc::numfmt::format_text_only(&ibis_calc::value::CellValue::Number(n), code, false)
            }
        })
    }

    /// The text the document shows for `value`, or why the value is refused. `maxChars` counts the characters of the shown text, not the
    /// line breaks. A value is never cut short.
    pub fn show(&self, value: &str) -> Result<String, Violation> {
        let text = self.shown(value)?;
        self.check_length(&text)?;
        Ok(text)
    }

    /// Whether the text the document shows is within `maxChars` (line breaks are not counted).
    pub fn check_length(&self, shown: &str) -> Result<(), Violation> {
        match self.max_chars {
            Some(max) => {
                let chars = shown.chars().filter(|c| *c != '\n' && *c != '\r').count();
                if chars > max { Err(Violation::TooLong { chars, max }) } else { Ok(()) }
            }
            None => Ok(()),
        }
    }
}

/// A plain decimal number (`-1234.5`, `1e3`); surrounding blanks are ignored, anything else (a thousands comma, a unit) is not a number.
pub fn parse_number(value: &str) -> Option<f64> {
    let t = value.trim();
    (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E')))
        .then(|| t.parse::<f64>().ok())
        .flatten()
        .filter(|n| n.is_finite())
}

/// The specs of the `fields` of a form definition, by ID.
pub fn field_specs(definition: &Value) -> Result<BTreeMap<String, FieldSpec>, Error> {
    definition["fields"]
        .as_object()
        .ok_or_else(|| Error::new("Missing field definitions"))?
        .iter()
        .map(|(id, v)| Ok((id.clone(), FieldSpec::from_json(v).map_err(|e| Error::new(format!("{id}: {e}")))?)))
        .collect()
}

/// Reiwa and Heisei dates (2019-05-01 onward, 1989-01-08 to 2019-04-30) from a
/// strict `YYYY-MM-DD` value; anything else (including dates that do not exist) is refused.
fn japanese_date(value: &str) -> Option<String> {
    let b = value.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let s = value.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > days {
        return None;
    }
    let (era, base) = if (year, month, day) >= (2019, 5, 1) {
        ("令和", 2018)
    } else if (year, month, day) >= (1989, 1, 8) {
        ("平成", 1988)
    } else {
        return None;
    };
    let y = year - base;
    let y = if y == 1 {
        "元".to_owned()
    } else {
        y.to_string()
    };
    Some(format!("{era}{y}年{month}月{day}日"))
}

fn write_text(value: &str) -> String {
    value
        .split('\n')
        .map(|line| {
            let text = line
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            format!(r#"<w:t xmlns:w="{W}" xml:space="preserve">{text}</w:t>"#)
        })
        .collect::<Vec<_>>()
        .join(&format!(r#"<w:br xmlns:w="{W}"/>"#))
}

fn same_form(definition: &Value, data: &Value) -> bool {
    let form = &definition["form"];
    form["id"].as_str().is_some_and(|id| !id.is_empty())
        && form["version"].as_u64().is_some_and(|v| v > 0)
        && *form == data["form"]
}

/// Rows that repeat (#270): in the definition, `"repeats": {"items": {"fields": {"name": "text", "price": {"type": "number"}}, "maxItems": 50}}`; in the template one table
/// row (`w:tr`) holds the plain-text fields tagged `ibis.form.items.name`, `ibis.form.items.price` (the group's name, a dot, the field's name); in the record
/// `"data": {"items": [{"name": "..", "price": ".."}, ...]}`. The row is written once for each item of the array (none: the row goes), each copy's fields tagged
/// `items.<n>.name` and so on (n from 0), and the definition and the record are widened to the same fields, so the rest of [`fill`] does not know of the repeat.
/// The group's fields are in no other row and none are left out of an item.
fn expand_repeats(xml: &mut String, definition: &Value, data: &Value) -> Result<(Value, Value), Error> {
    let mut definition = definition.clone();
    let mut data = data.clone();
    let Some(repeats) = definition.get("repeats").and_then(Value::as_object).cloned() else {
        return Ok((definition, data));
    };
    definition.as_object_mut().expect("an object").remove("repeats");
    for (group, spec) in repeats {
        if group.is_empty() || !group.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
            return Err(Error::new(format!("Invalid repeat name: {group}")));
        }
        let field_defs = spec["fields"].as_object().filter(|f| !f.is_empty()).ok_or_else(|| Error::new(format!("Repeat {group} has no fields")))?;
        let items = data["data"][&group].as_array().cloned().ok_or_else(|| Error::new(format!("Record has no list for repeat {group}")))?;
        if let Some(max) = spec["maxItems"].as_u64()
            && items.len() as u64 > max
        {
            return Err(Error::new(format!("Repeat {group} has {} items, more than maxItems {max}", items.len())));
        }
        let wanted: BTreeSet<&str> = field_defs.keys().map(String::as_str).collect();
        for (n, item) in items.iter().enumerate() {
            let have: BTreeSet<&str> = item.as_object().ok_or_else(|| Error::new(format!("Item {n} of repeat {group} is not an object")))?.keys().map(String::as_str).collect();
            if have != wanted {
                return Err(Error::new(format!("Item {n} of repeat {group} must have the fields of its definition")));
            }
        }
        let prefix = format!("{PREFIX}{group}.");
        // The one row that holds the group's fields.
        let document = Document::parse(xml).map_err(|e| Error::new(e.to_string()))?;
        let mut rows: Vec<Node> = Vec::new();
        for sdt in document.descendants().filter(|n| is_w_tag(*n, "sdt")) {
            let tag = child(sdt, "sdtPr").and_then(|p| child(p, "tag")).and_then(|t| w_attr(t, "val"));
            if tag.is_some_and(|t| t.starts_with(&prefix)) {
                let row = sdt.ancestors().find(|n| is_w_tag(*n, "tr")).ok_or_else(|| Error::new(format!("The fields of repeat {group} are not in a table row")))?;
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
        }
        let [row] = rows.as_slice() else { return Err(Error::new(format!("Repeat {group} must be in exactly one table row"))) };
        let row_xml = xml[row.range()].to_owned();
        for k in field_defs.keys() {
            if !row_xml.contains(&format!("w:val=\"{prefix}{k}\"")) {
                return Err(Error::new(format!("Repeat {group}: the row has no field {k}")));
            }
        }
        let range = row.range();
        let mut copies = String::new();
        for n in 0..items.len() {
            let mut copy = row_xml.clone();
            for k in field_defs.keys() {
                copy = copy.replace(&format!("w:val=\"{prefix}{k}\""), &format!("w:val=\"{prefix}{n}.{k}\""));
            }
            copies.push_str(&copy);
        }
        xml.replace_range(range, &copies);
        let fields = definition["fields"].as_object_mut().ok_or_else(|| Error::new("Missing field definitions"))?;
        let values = data["data"].as_object_mut().ok_or_else(|| Error::new("Missing record data"))?;
        values.remove(&group);
        for (n, item) in items.iter().enumerate() {
            for (k, field_spec) in field_defs {
                fields.insert(format!("{group}.{n}.{k}"), field_spec.clone());
                values.insert(format!("{group}.{n}.{k}"), item[k].clone());
            }
        }
    }
    Ok((definition, data))
}

/// A form definition for a template (#270; the screen's 「定義を作る」 and `docx_form make-definition`): every tagged field a `"text"` field, the form's ID and version 1, and
/// the digest of the template, so that [`fill`] takes the template and a record of its fields at once. The types, `maxChars` and `repeats` are written by hand afterwards.
pub fn make_definition(bytes: &[u8], form_id: &str) -> Result<Value, Error> {
    if form_id.is_empty() || !form_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(Error::new("Invalid form ID"));
    }
    let fields: serde_json::Map<String, Value> = inspect(bytes)?.into_keys().map(|id| (id, Value::from("text"))).collect();
    Ok(serde_json::json!({
        "form": {"id": form_id, "version": 1},
        "fields": fields,
        "templateSha256": format!("{:x}", Sha256::digest(bytes)),
    }))
}

/// [`make_definition`] as the JSON text of a file.
pub fn make_definition_json(bytes: &[u8], form_id: &str) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(&make_definition(bytes, form_id)?).map_err(|e| Error::new(e.to_string()))
}

/// The fields of a Markdown template as they will be in the DOCX it makes (`{{form:ID}}`: a plain-text content control tagged `ibis.form.ID`, #270, masanork's design).
pub fn inspect_markdown(bytes: &[u8]) -> Result<BTreeMap<String, usize>, Error> {
    inspect(&crate::markdown::import_markdown_to_docx_bytes(bytes)?)
}

/// Fill a Markdown template (the definition's `markdownTemplateSha256` is the digest of the Markdown file; `templateSha256` may stay for the DOCX one) from a record: the
/// Markdown is made into the DOCX and that is filled, as [`fill`] does a DOCX.
pub fn fill_markdown(markdown: &[u8], definition: &Value, data: &Value) -> Result<Vec<u8>, Error> {
    if definition["markdownTemplateSha256"].as_str() != Some(format!("{:x}", Sha256::digest(markdown)).as_str()) {
        return Err(Error::new("Markdown template does not match the form definition"));
    }
    let docx = crate::markdown::import_markdown_to_docx_bytes(markdown)?;
    let mut definition = definition.clone();
    definition["templateSha256"] = Value::from(format!("{:x}", Sha256::digest(&docx)));
    fill(&docx, &definition, data)
}

/// Merge a text form definition and versioned record into DOCX.
pub fn fill(bytes: &[u8], definition: &Value, data: &Value) -> Result<Vec<u8>, Error> {
    if !same_form(definition, data) {
        return Err(Error::new(
            "Record references a different form ID or version",
        ));
    }
    let digest = format!("{:x}", Sha256::digest(bytes));
    if definition["templateSha256"].as_str() != Some(digest.as_str()) {
        return Err(Error::new(
            "DOCX template does not match the form definition",
        ));
    }
    let (archive, mut xml) = package(bytes)?;
    let (definition, data) = expand_repeats(&mut xml, definition, data)?;
    let (definition, data) = (&definition, &data);
    let document = Document::parse(&xml).map_err(|e| Error::new(e.to_string()))?;
    let fields = fields(&document)?;
    let specs = field_specs(definition)?;
    let values = data["data"]
        .as_object()
        .ok_or_else(|| Error::new("Missing record data"))?;
    let ids: BTreeSet<&str> = fields.iter().map(|field| field.id).collect();
    if ids != specs.keys().map(String::as_str).collect()
        || ids != values.keys().map(String::as_str).collect()
    {
        return Err(Error::new(
            "Template, definition and record must have the same field IDs",
        ));
    }
    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut replacements = Vec::with_capacity(fields.len());
    for Field {
        id,
        control,
        run,
        text,
    } in fields
    {
        let replacement = specs[id]
            .show(values[id].as_str().ok_or_else(|| Error::new(format!("Invalid value or field type: {id}")))?)
            .map_err(|v| match v {
                Violation::TooLong { chars, max } => Error::new(format!("Field {id} has {chars} characters, more than maxChars {max}")),
                Violation::Invalid => Error::new(format!("Invalid value or field type: {id}")),
            })
            .and_then(|s| {
                s.chars()
                    .all(|c| matches!(c, '\t' | '\n') || c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
                    .then_some(s)
                    .ok_or_else(|| Error::new(format!("Invalid value or field type: {id}")))
            })?;
        let run_range = run.range();
        let text_range = text.range();
        let mut result = xml[run_range.start..text_range.start].to_owned();
        result.push_str(&write_text(&replacement));
        result.push_str(&xml[text_range.end..run_range.end]);
        replacements.push((control.range(), result));
    }
    for (range, value) in replacements.into_iter().rev() {
        xml.replace_range(range, &value);
    }

    Document::parse(&xml).map_err(|e| Error::new(e.to_string()))?;
    let mut output = Writer::new();
    output.set_comment(archive.comment());
    for entry in archive.entries() {
        if entry.name.starts_with("_xmlsignatures/") {
            return Err(Error::new("Signed DOCX templates are unsupported"));
        }
        let result = if entry.name == "word/document.xml" {
            output.add(&entry.name, entry.meta, xml.as_bytes())
        } else {
            output.copy(&archive, entry)
        };
        result.map_err(|e| Error::new(e.to_string()))?;
    }
    output.finish().map_err(|e| Error::new(e.to_string()))
}

/// One DOCX for each row of the CSV (the columns `form.id`, `form.version` and one for each field ID), filled from the template by the
/// form definition (JSON or YAML text). `docx_form fill-csv` and the input pane write the same bytes.
pub fn fill_csv(bytes: &[u8], definition: &str, csv: &str) -> Result<Vec<Vec<u8>>, Error> {
    let definition = crate::form_data::parse_structured(definition)?;
    crate::form_data::records_from_csv(csv.trim_start_matches('\u{feff}'))?
        .iter()
        .map(|record| fill(bytes, &definition, record))
        .collect()
}
