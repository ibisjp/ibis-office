// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129: every mark of a text is drawn, and with the letter it is written after. In `test/editing/k0129-marks-scripts.docx` (`scripts/corpus/k0129_marks_scripts_docx.py`) words that end in a mark,
//! in Thaana, Hebrew, Arabic, Syriac, N'Ko, Thai, Devanagari, and Latin and kana with combining marks, are in one run, in two that part between two letters, and in two that part between a letter
//! and its mark, in left to right and right to left paragraphs. The marks of the last letter of a Thaana word were not drawn, the others were on the letter beside theirs.

use crate::docx::flow_layout::Item;
use crate::render::rich_text::{drawn_with_previous, is_cluster_extender, joins_previous};
use ibis_doc_model::flow::FlowRunKind;

/// The glyphs a text is drawn as, as the screen and the PDF draw it (`page_view`): the clusters of an `Item::Text`, without what it leaves out at its start; all of an `Item::Scaled`.
fn drawn(item: &Item) -> Vec<String> {
    let (text, whole) = match item {
        Item::Text { text, .. } => (text, false),
        Item::Scaled { text, .. } => (text, true),
        _ => return Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    let mut prev = None;
    let mut open = false;
    for c in text.chars() {
        let joined = if whole { prev.is_some() && joins_previous(prev, c) } else { drawn_with_previous(prev, c) };
        match out.last_mut() {
            Some(last) if joined && open => last.push(c),
            _ if joined => {}
            _ => {
                out.push(c.to_string());
                open = true;
            }
        }
        prev = Some(c);
    }
    out.retain(|cluster| cluster.chars().any(is_cluster_extender));
    out
}

/// The clusters of a text that have marks, sorted.
fn marked(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = chars.chunk_by(|a, b| joins_previous(Some(*a), *b)).map(|cluster| cluster.iter().collect::<String>()).filter(|cluster| cluster.chars().any(is_cluster_extender)).collect();
    out.sort();
    out
}

/// The pages of a document, laid out as they are exported.
fn pages_of(presentation: &ibis_doc_model::Presentation) -> std::sync::Arc<crate::docx::flow_layout::Pagination> {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let resources = cx.update(|app| {
        let mut resources = crate::render::shape_view::Resources::new(presentation, app);
        resources.print = true;
        resources.exact = true;
        resources.preload.wait_all();
        resources
    });
    crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources)
}

/// The text of each paragraph that has one, and the clusters with marks each line is drawn in.
fn written_and_drawn(data: &[u8]) -> (Vec<String>, Vec<Vec<String>>) {
    let presentation = ibis_formats::read(data).expect("a document");
    let flow = presentation.flow.as_ref().expect("a flowing document");
    let pages = pages_of(&presentation);
    // Each paragraph is a line: its texts come before its `Item::Line`.
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut line: Vec<String> = Vec::new();
    for item in pages.pages.iter().flat_map(|page| page.items.iter()) {
        match item {
            Item::Line { .. } => {
                line.sort();
                lines.push(std::mem::take(&mut line));
            }
            item => line.extend(drawn(item)),
        }
    }
    let written: Vec<String> = ibis_doc_model::flow_command::all_paragraphs(flow).iter().map(|p| p.runs.iter().map(|r| if let FlowRunKind::Text(text) = &r.kind { text.as_str() } else { "" }).collect::<String>()).filter(|text| !text.is_empty()).collect();
    (written, lines)
}

#[test]
fn k0129_every_mark_is_drawn_with_its_letter() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    let path = ibis_doc_model::test_fixture::require("editing/k0129-marks-scripts.docx");
    let (written, lines) = written_and_drawn(&std::fs::read(path).expect("the file"));
    assert_eq!(written.len(), 60, "the paragraphs of the file");
    assert!(lines.len() >= written.len(), "{} lines of {} paragraphs", lines.len(), written.len());
    let wrong: Vec<String> = written
        .iter()
        .zip(&lines)
        .enumerate()
        .filter(|(_, (text, line))| marked(text) != **line)
        .map(|(n, (text, line))| format!("{n}: {:?} drawn as {:?}", marked(text), line))
        .collect();
    assert!(wrong.is_empty(), "{} lines\n{}", wrong.len(), wrong.join("\n"));
}

/// A picture of several characters whose joiner, sign and selector are in a run of another typeface is one picture: the sign is not drawn by itself over the letter after it.
#[test]
fn k0129_a_picture_across_runs_is_drawn_once() {
    let mut package = ibis_formats::ibis_ooxml::Package::open(ibis_formats::blank_file_for_locale(ibis_formats::Kind::Document, "en").expect("a new file")).expect("a package");
    let xml = String::from_utf8(package.read("word/document.xml").expect("the body")).expect("XML");
    let run = |font: &str, text: &str| format!(r#"<w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#);
    let paragraph = format!("<w:p>{}{}</w:p>", run("Apple Color Emoji", "\u{1F9B8}"), run("Arial", "\u{200D}\u{2642}\u{FE0F} Clark"));
    let at = xml.find("<w:body>").expect("a body") + "<w:body>".len();
    package.set_bytes("word/document.xml", format!("{}{paragraph}{}", &xml[..at], &xml[at..]).into_bytes());
    let (written, lines) = written_and_drawn(&package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved"));
    assert_eq!(written[0], "\u{1F9B8}\u{200D}\u{2642}\u{FE0F} Clark");
    assert_eq!(lines[0], ["\u{1F9B8}\u{200D}\u{2642}\u{FE0F}"]);
}

/// The comma after an Arabic word is on its left (Word 365's PDF of the file: the word's left end at 192.0 pt, the comma at 185.7 pt), not on its right, where the text system put it as the end of
/// a word given to it by itself.
#[test]
fn k0129_the_comma_of_an_arabic_word_is_on_its_left() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    let path = ibis_doc_model::test_fixture::require("editing/k0129-marks-scripts.docx");
    let presentation = ibis_formats::read(&std::fs::read(path).expect("the file")).expect("a document");
    let pages = pages_of(&presentation);
    let mut commas = 0;
    for page in &pages.pages {
        for item in page.items.iter() {
            let Item::Scaled { x: word, y, text, .. } = item else { continue };
            assert!(!text.contains('\u{60c}'), "{text:?} is drawn whole with its comma");
            if !text.starts_with("\u{645}\u{64e}\u{631}") {
                continue;
            }
            let comma = page.items.iter().find_map(|item| match item {
                Item::Text { x, y: line, text, offsets, .. } if (line - y).abs() < 1.0 => text.chars().position(|c| c == '\u{60c}').map(|k| x + offsets[k]),
                _ => None,
            });
            assert!(comma.is_some_and(|comma| comma < *word), "the comma at {comma:?}, the word at {word}");
            commas += 1;
        }
    }
    assert_eq!(commas, 6);
}
