// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The YAML front matter a file came with, written back with what was changed (K0381). Its text is read again as it was opened, and each property the reader knows is compared with the
//! document's: one that is the same keeps its line as it is (and so do comments, the order and the keys this program does not know), a changed one gets the new value on its line, one that was
//! taken out loses its line, and one the text has no line for gets a line at the end.

use ibis_doc_model::{CellDirection, FlowDocument, LineNumberRestart};

use super::{Emu, EMU_PER_MM, quote_yaml_if_needed, unquote_yaml};

/// A property of the front matter.
struct Field {
    /// Its keys in the order they are read: the first there is counts. (`section.key` is a line in a section, or a part of `section: { key: value }`.) The first top-level one is what a new line has.
    keys: &'static [&'static str],
    value: fn(&FlowDocument) -> Option<String>,
    /// A changed value is written though the text has no line for it. Not for what the document's defaults decide (its fonts are by the locale it was opened in).
    add: bool,
}

fn text(value: &Option<String>) -> Option<String> {
    value.clone().filter(|v| !v.is_empty())
}

fn length(emu: Emu) -> Option<String> {
    let mm = format!("{:.2}", emu as f64 / EMU_PER_MM);
    Some(format!("{}mm", mm.trim_end_matches('0').trim_end_matches('.')))
}

fn normal(doc: &FlowDocument) -> Option<&ibis_doc_model::RunFormat> {
    doc.styles.default_paragraph.as_ref().and_then(|id| doc.styles.styles.get(id)).map(|s| &s.run)
}

const FIELDS: &[Field] = &[
    Field { keys: &["title"], value: |d| text(&d.properties.title), add: true },
    Field { keys: &["subtitle", "subject"], value: |d| text(&d.properties.subject), add: true },
    Field { keys: &["author", "creator"], value: |d| text(&d.properties.creator), add: true },
    Field { keys: &["keywords", "tags"], value: |d| text(&d.properties.keywords), add: true },
    Field { keys: &["description", "summary"], value: |d| text(&d.properties.description), add: true },
    Field { keys: &["category"], value: |d| text(&d.properties.category), add: true },
    Field { keys: &["company"], value: |d| text(&d.properties.company), add: true },
    Field { keys: &["lang", "language"], value: |d| text(&d.properties.language), add: true },
    Field { keys: &["size", "paper", "page.size", "page.paper"], value: |d| {
        let size = d.page.size;
        super::paper_size_name(size.width.min(size.height), size.width.max(size.height)).map(str::to_string)
    }, add: true },
    Field { keys: &["orientation", "page.orientation"], value: |d| Some(if d.page.size.width > d.page.size.height { "landscape" } else { "portrait" }.into()), add: true },
    Field { keys: &["margin_top", "page.margins.top", "margins.top"], value: |d| length(d.page.top), add: true },
    Field { keys: &["margin_bottom", "page.margins.bottom", "margins.bottom"], value: |d| length(d.page.bottom), add: true },
    Field { keys: &["margin_left", "page.margins.left", "margins.left"], value: |d| length(d.page.left), add: true },
    Field { keys: &["margin_right", "page.margins.right", "margins.right"], value: |d| length(d.page.right), add: true },
    Field { keys: &["page_grid"], value: |d| Some(d.page.doc_grid_type.ooxml().to_string()), add: false },
    Field { keys: &["page_line_pitch"], value: |d| d.page.line_pitch.map(|p| format!("{:.2}pt", p as f64 / 12700.0)), add: false },
    Field { keys: &["page_char_space_4096pt"], value: |d| d.page.char_space.map(|s| ((s as f64 * 4096.0 / 12700.0).round() as i64).to_string()), add: false },
    Field { keys: &["columns", "page.columns"], value: |d| Some(d.page.columns.count.max(1).to_string()), add: true },
    Field { keys: &["column_separator", "page.column_separator"], value: |d| Some(d.page.columns.separator.to_string()), add: true },
    Field { keys: &["direction", "text_direction", "page.direction"], value: |d| Some(if d.page.direction == CellDirection::TbRl { "vertical" } else { "horizontal" }.into()), add: true },
    Field { keys: &["line_numbers", "page.line_numbers"], value: |d| d.page.line_numbers.as_ref().map(|l| if l.restart == LineNumberRestart::Continuous { "continuous" } else { "true" }.into()), add: true },
    Field { keys: &["font", "font_family"], value: |d| normal(d).and_then(|r| text(&r.font)), add: false },
    Field { keys: &["east_asian_font"], value: |d| normal(d).and_then(|r| text(&r.east_asian_font)), add: false },
    Field { keys: &["font_size"], value: |d| normal(d).and_then(|r| r.size).map(|s| format!("{}pt", f64::from(s) / 100.0)), add: false },
    Field { keys: &["style_set"], value: |d| d.style_set_preset.map(|p| super::style_set_name(p).into()), add: true },
    Field { keys: &["paragraph_spacing"], value: |d| d.paragraph_spacing_preset.map(|p| super::paragraph_spacing_name(p).into()), add: true },
    Field { keys: &["header"], value: |d| (!d.linked[0]).then(|| super::serialize_header_footer(&d.header)).filter(|t| !t.is_empty()), add: true },
    Field { keys: &["footer"], value: |d| (!d.linked[1]).then(|| super::serialize_header_footer(&d.footer)).filter(|t| !t.is_empty()), add: true },
    Field { keys: &["watermark"], value: |d| d.watermark.as_ref().map(|w| w.text.clone()).filter(|t| !t.is_empty()), add: true },
    Field { keys: &["page_color"], value: |d| d.page_color.map(|c| format!("#{:06X}", c.0)), add: true },
    Field { keys: &["track_changes"], value: |d| Some(d.track_changes.to_string()), add: true },
];

/// A value of the text: the bytes of its line that hold it, and the lines after it that are still its (a block scalar, a list).
struct Entry {
    key: String,
    line: usize,
    value: std::ops::Range<usize>,
    more: usize,
    /// A part of `section: { key: value }`.
    part: bool,
}

fn key_of(text: &str) -> String {
    unquote_yaml(text).to_ascii_lowercase().replace('-', "_")
}

/// Every value of the text by its key, as `apply_frontmatter` reads them.
fn entries(lines: &[String]) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    let mut section: Option<String> = None;
    for (n, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let top = !line.starts_with([' ', '\t']);
        let Some(colon) = line.find(':').filter(|_| !(top && trimmed.starts_with("- "))) else {
            continue;
        };
        let key = key_of(&line[..colon]);
        let from = colon + 1 + (line[colon + 1..].len() - line[colon + 1..].trim_start().len());
        let value = from.min(line.trim_end().len())..line.trim_end().len();
        if !top {
            if let Some(section) = &section {
                found.push(Entry { key: format!("{section}.{key}"), line: n, value, more: 0, part: false });
            }
            continue;
        }
        section = value.is_empty().then(|| key.clone());
        let more = lines[n + 1..].iter().take_while(|l| l.starts_with([' ', '\t', '-'])).count();
        let written = &line[value.clone()];
        if let Some(inner) = written.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
            let mut at = value.start + 1;
            for part in inner.split(',') {
                if let Some(colon) = part.find(':') {
                    let after = &part[colon + 1..];
                    let start = at + colon + 1 + (after.len() - after.trim_start().len());
                    found.push(Entry { key: format!("{key}.{}", key_of(&part[..colon])), line: n, value: start..(start + after.trim().len()), more: 0, part: true });
                }
                at += part.len() + 1;
            }
        }
        found.push(Entry { key, line: n, value, more, part: false });
    }
    found
}

/// `value` as YAML on one line, in the quotes or the list brackets of `old`.
fn written(value: &str, old: &str) -> String {
    let value = value.split(['\r', '\n']).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    if old.starts_with('[') && old.ends_with(']') {
        return format!("[{value}]");
    }
    if old.starts_with('\'') && !value.contains(['\'', '\\', '"']) {
        return format!("'{value}'");
    }
    if old.starts_with('"') || value.starts_with(['"', '\'', '|', '>', '&', '*', '!', '%', '@', '`', '-', '?']) {
        return format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
    }
    quote_yaml_if_needed(&value)
}

/// The front matter `raw` (without its rules, each line ended) with the properties of `doc` where they are not what `raw` says. `read`: the document `raw` gives.
pub(super) fn updated(raw: &str, read: &FlowDocument, doc: &FlowDocument, form: bool) -> String {
    let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
    let changed = |f: &&Field| (f.value)(read) != (f.value)(doc);
    // `margins: 20mm` and the four sides still the same: the one line.
    let sides = [doc.page.top, doc.page.bottom, doc.page.left, doc.page.right];
    let is_side = |f: &Field| f.keys[0].starts_with("margin_");
    let any_side = |list: &[Entry]| list.iter().any(|e| FIELDS.iter().any(|f| is_side(f) && f.keys.contains(&e.key.as_str())));
    let now = entries(&lines);
    let one = now.iter().find(|e| e.key == "margins" || e.key == "page.margins").filter(|e| !e.value.is_empty() && !lines[e.line][e.value.clone()].starts_with('{') && !any_side(&now));
    let mut sides_done = false;
    if let Some(e) = one
        && sides.iter().all(|s| *s == sides[0])
        && FIELDS.iter().filter(changed).any(is_side)
    {
        let new = length(sides[0]).unwrap_or_default();
        lines[e.line].replace_range(e.value.clone(), &new);
        sides_done = true;
    }
    for field in FIELDS.iter().filter(changed) {
        if sides_done && is_side(field) {
            continue;
        }
        let list = entries(&lines);
        // (The reader takes the last of two lines with one key.)
        let of_field = || field.keys.iter().filter_map(|key| list.iter().rfind(|e| e.key == *key));
        match (field.value)(doc) {
            Some(value) => match of_field().find(|e| !e.value.is_empty()).or_else(|| of_field().find(|e| e.more == 0)) {
                Some(e) => {
                    let old = lines[e.line][e.value.clone()].to_string();
                    let new = written(&value, &old);
                    let new = if e.value.is_empty() && !lines[e.line].ends_with(' ') { format!(" {new}") } else { new };
                    lines[e.line].replace_range(e.value.clone(), &new);
                    lines.drain(e.line + 1..e.line + 1 + e.more);
                }
                None if field.add || form => lines.push(format!("{}: {}", field.keys[0], written(&value, ""))),
                None => {}
            },
            // Every line of it: one that was not read as another came before it would be read now.
            None => {
                let mut gone: Vec<&Entry> = list.iter().filter(|e| field.keys.contains(&e.key.as_str())).collect();
                gone.sort_by_key(|e| std::cmp::Reverse((e.line, e.value.start)));
                for e in gone {
                    if e.part {
                        lines[e.line].replace_range(e.value.clone(), "\"\"");
                    } else {
                        lines.drain(e.line..e.line + 1 + e.more);
                    }
                }
            }
        }
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}
