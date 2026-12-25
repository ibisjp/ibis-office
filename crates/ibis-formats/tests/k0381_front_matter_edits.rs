// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0381: a property of a Markdown file changed in the editor is in the front matter that is saved; what was not changed is there as it was written, byte for byte.

use std::sync::Arc;

use ibis_doc_model::{CellDirection, FlowDocument, Rgb};
use ibis_formats::markdown::{export_presentation_to_markdown, open_markdown};

/// The front matter (between its rules) of `front` opened, `edit`ed and saved; the document as the saved file opens is given to `check`.
fn saved(front: &str, edit: impl Fn(&mut FlowDocument)) -> (String, FlowDocument) {
    let mut p = open_markdown(format!("---\n{front}---\n\nbody\n").into_bytes()).unwrap().presentation;
    let mut doc = (**p.flow.as_ref().unwrap()).clone();
    edit(&mut doc);
    p.flow = Some(Arc::new(doc));
    let md = export_presentation_to_markdown(&p).unwrap();
    let again = (**open_markdown(md.clone().into_bytes()).unwrap().presentation.flow.as_ref().unwrap()).clone();
    let inner = md.strip_prefix("---\n").and_then(|m| m.split_once("---\n")).map_or("", |(f, _)| f);
    (inner.to_string(), again)
}

/// Each line, what the user changes, the line it becomes (`None`: no line), with a comment, a key this program does not know and a list around it.
type Case = (&'static str, fn(&mut FlowDocument), Option<&'static str>);

const A3: fn(&mut FlowDocument) = |d| d.page.size = ibis_doc_model::EmuSize::new(297 * 36_000, 420 * 36_000);
const CASES: &[Case] = &[
    ("title: 'old: one'", |d| d.properties.title = Some("new: two".into()), Some("title: 'new: two'")),
    ("title: old", |d| d.properties.title = Some("a: \"b\"".into()), Some("title: \"a: \\\"b\\\"\"")),
    ("title: old", |d| d.properties.title = None, None),
    ("subtitle: old", |d| d.properties.subject = Some("new".into()), Some("subtitle: new")),
    ("Subject: old", |d| d.properties.subject = Some("new".into()), Some("Subject: new")),
    ("subject: old", |d| d.properties.subject = None, None),
    ("author: \"old\"", |d| d.properties.creator = Some("new".into()), Some("author: \"new\"")),
    ("creator: old", |d| d.properties.creator = Some(String::new()), None),
    ("keywords: a, b", |d| d.properties.keywords = Some("c".into()), Some("keywords: c")),
    ("tags: [a, b]", |d| d.properties.keywords = Some("a, c".into()), Some("tags: [a, c]")),
    ("tags: [a, b]", |d| d.properties.keywords = None, None),
    ("description: old", |d| d.properties.description = Some("new\nline".into()), Some("description: new line")),
    ("summary: old", |d| d.properties.description = None, None),
    ("category: old", |d| d.properties.category = Some("new".into()), Some("category: new")),
    ("category: old", |d| d.properties.category = None, None),
    ("company: old", |d| d.properties.company = Some("new".into()), Some("company: new")),
    ("company: old", |d| d.properties.company = None, None),
    ("lang: ja", |d| d.properties.language = Some("en-US".into()), Some("lang: en-US")),
    ("language: ja", |d| d.properties.language = None, None),
    ("size: A5", A3, Some("size: A3")),
    ("paper: A5", A3, Some("paper: A3")),
    ("orientation: landscape", |d| d.page.size = ibis_doc_model::EmuSize::new(d.page.size.height, d.page.size.width), Some("orientation: portrait")),
    ("margin_top: 10mm", |d| d.page.top = 20 * 36_000, Some("margin_top: 20mm")),
    ("margin_bottom: 1cm", |d| d.page.bottom = 20 * 36_000, Some("margin_bottom: 20mm")),
    ("margin_left: 10mm", |d| d.page.left = 20 * 36_000, Some("margin_left: 20mm")),
    ("margin_right: 10mm", |d| d.page.right = 254 * 3_600, Some("margin_right: 25.4mm")),
    ("columns: 3", |d| d.page.columns.count = 2, Some("columns: 2")),
    ("columns: 3", |d| d.page.columns.count = 1, Some("columns: 1")),
    ("column_separator: true", |d| d.page.columns.separator = false, Some("column_separator: false")),
    ("direction: vertical", |d| d.page.direction = CellDirection::LrTb, Some("direction: horizontal")),
    ("line_numbers: true", |d| d.page.line_numbers = None, None),
    ("header: old", |d| d.header = vec![], None),
    ("footer: old", |d| d.footer = vec![], None),
    ("watermark: old", |d| d.watermark.as_mut().unwrap().text = "new".into(), Some("watermark: new")),
    ("watermark: old", |d| d.watermark = None, None),
    ("page_color: \"#112233\"", |d| d.page_color = Some(Rgb(0x445566)), Some("page_color: \"#445566\"")),
    ("page-color: '#112233'", |d| d.page_color = None, None),
    ("track_changes: true", |d| d.track_changes = false, Some("track_changes: false")),
    ("style_set: formal", |d| d.style_set_preset = None, None),
    ("paragraph_spacing: tight", |d| d.paragraph_spacing_preset = None, None),
    ("font: Meiryo", |d| set_font(d, "Yu Gothic"), Some("font: Yu Gothic")),
    ("font_size: 12pt", |d| set_size(d, 1450), Some("font_size: 14.5pt")),
];

fn normal(d: &mut FlowDocument, f: impl Fn(&mut ibis_doc_model::RunFormat)) {
    let id = d.styles.default_paragraph.clone().unwrap();
    f(&mut Arc::make_mut(&mut d.styles).styles.get_mut(&id).unwrap().run);
}
fn set_font(d: &mut FlowDocument, font: &str) {
    normal(d, |r| {
        r.font = Some(font.into());
    });
}
fn set_size(d: &mut FlowDocument, size: u32) {
    normal(d, |r| r.size = Some(size));
}

#[test]
fn k0381_each_key_unchanged_changed_and_taken_out() {
    for (line, edit, new) in CASES {
        let front = |line: &str| format!("# a comment\nunknown:   \"kept  as is\"\n{line}aliases:\n  - one\n  - two\n");
        let whole = front(&format!("{line}\n"));
        assert_eq!(saved(&whole, |_| {}).0, whole, "not changed: {line}");
        let expected = front(&new.map_or(String::new(), |n| format!("{n}\n")));
        let (now, again) = saved(&whole, edit);
        assert_eq!(now, expected, "changed: {line}");
        // The saved file is not changed by another save.
        assert_eq!(saved(&now, |_| {}).0, now, "saved again: {line}");
        drop(again);
        // Alone, with no key that is not known.
        let alone = format!("{line}\n");
        assert_eq!(saved(&alone, |_| {}).0, alone, "alone, not changed: {line}");
        assert_eq!(saved(&alone, edit).0, new.map_or(String::new(), |n| format!("{n}\n")), "alone, changed: {line}");
    }
}

#[test]
fn k0381_sections_parts_and_new_lines() {
    let section = "page:\n  size: A5   \n  # a comment\n  orientation: landscape\ntitle: t\n";
    assert_eq!(saved(section, |_| {}).0, section);
    let (now, again) = saved(section, |d| d.page.size = ibis_doc_model::EmuSize::new(297 * 36_000, 420 * 36_000));
    assert_eq!(now, "page:\n  size: A3   \n  # a comment\n  orientation: portrait\ntitle: t\n");
    assert_eq!(again.page.size.width, 297 * 36_000);
    assert_eq!(saved("page: { size: A5, orientation: landscape }\n", |d| d.page.size = ibis_doc_model::EmuSize::new(420 * 36_000, 297 * 36_000)).0, "page: { size: A3, orientation: landscape }\n");
    assert_eq!(saved("margins:\n  top: 10mm\n  left: 12mm\n", |d| d.page.left = 36_000 * 15).0, "margins:\n  top: 10mm\n  left: 15mm\n");
    assert_eq!(saved("margins: 10mm\n", |d| { for s in [&mut d.page.top, &mut d.page.bottom, &mut d.page.left, &mut d.page.right] { *s = 36_000 * 15; } }).0, "margins: 15mm\n");
    let (now, again) = saved("margins: narrow\n", |d| d.page.left = 36_000 * 15);
    assert_eq!((now.as_str(), again.page.left), ("margins: narrow\nmargin_left: 15mm\n", 36_000 * 15));
    // A list of tags is not read as keywords, and stays; the keywords given get their own line. A text over several lines goes as a whole.
    assert_eq!(saved("tags:\n  - a\n  - b\nx: 1\n", |d| d.properties.keywords = Some("k".into())).0, "tags:\n  - a\n  - b\nx: 1\nkeywords: k\n");
    assert_eq!(saved("description: |\n  one\n  two\nx: 1\n", |d| d.properties.description = Some("three".into())).0, "description: three\nx: 1\n");
    assert_eq!(saved("title:\nx: 1\n", |d| d.properties.title = Some("new".into())).0, "title: new\nx: 1\n");
    // Two names of one property: both go.
    assert_eq!(saved("title: t\nauthor: a\ncreator: b\n", |d| d.properties.creator = None).0, "title: t\n");
    // Lines for what had none.
    let (now, _) = saved("x: 1\n", |d| {
        d.properties.title = Some("new".into());
        d.page.columns.count = 2;
        d.page.left = 36_000 * 15;
    });
    assert_eq!(now, "x: 1\ntitle: new\nmargin_left: 15mm\ncolumns: 2\n");
}
