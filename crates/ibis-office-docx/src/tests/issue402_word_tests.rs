// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #402, T13 (tasks/doc/test-design/issue-402-ole-object-preview.md): the embedded objects Word made
//! (`test/editing/docx-ole-objects.docx`, `scripts/issue402/t0b_word.ps1`: Excel worksheets, `Excel.Sheet.12`, their previews EMF) in the
//! body, lowered 3 pt, in a table's cell, the header, a footnote and a text box are read as their preview pictures, each where Word put it.
//! (Their places against Word's PDF, (c), wait for Word's PDF export, which hangs on a development PC since 2026-12-08.)

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue402_objects_in_cells_headers_footnotes_text_boxes", objects_in_cells_headers_footnotes_text_boxes),
        ("docx::issue402_object_in_a_text_box", object_in_a_text_box),
    ]
}

/// (None left: the text box's object is read since its content is read as the body's blocks, A ①.)
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// How many pictures `story` holds, at any depth (in tables, in text boxes).
fn pictures(story: &impl std::fmt::Debug) -> usize {
    format!("{story:?}").matches("Picture { media:").count()
}

/// The first paragraph's text box (its shape's runs).
fn text_box_pictures(doc: &ibis_doc_model::FlowDocument) -> usize {
    let first = doc.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p) } else { None }).expect("a paragraph");
    first.runs.iter().filter(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::Shape(_))).map(pictures).sum()
}

/// T13 (b): Word's objects are pictures of their stories: three in the body (the paragraph, the lowered one, the table's cell), one in
/// the header, one in the footnote; the lowered one is lowered 3 pt (`w:position` -6 half points). (The text box's: below.)
fn objects_in_cells_headers_footnotes_text_boxes() {
    let mut s = Scenario::open("test/editing/docx-ole-objects.docx");
    let doc = s.document();
    let each: Vec<usize> = doc.body.iter().map(pictures).collect();
    assert_eq!(pictures(&doc.body) - text_box_pictures(&doc), 3, "the body's, block by block: {each:?}");
    let headers: usize = [&doc.header, &doc.header_first, &doc.header_even].iter().map(|h| pictures(h)).sum::<usize>()
        + doc.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { p.section.as_ref() } else { None }).map(|s| pictures(&s.parts)).sum::<usize>();
    assert_eq!(headers, 1, "the header's");
    let notes: usize = doc.footnotes.iter().map(|n| pictures(&n.blocks)).sum();
    assert_eq!(notes, 1, "the footnote's");
    let lowered = ibis_doc_model::flow_command::all_paragraphs(&doc)
        .into_iter()
        .find(|p| p.text().starts_with("下げた"))
        .expect("the lowered object's paragraph")
        .runs
        .iter()
        .find(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::Picture { .. }))
        .map(|r| r.format.raise)
        .expect("its picture");
    assert_eq!(lowered, Some(-6), "lowered 3 pt");
}

/// T13 (b), the text box: its object is a picture of the box's blocks (its content read as the body's, A ①), and laid out in the box.
pub(crate) fn object_in_a_text_box() {
    let mut s = Scenario::open("test/editing/docx-ole-objects.docx");
    let doc = s.document();
    assert_eq!(text_box_pictures(&doc), 1, "the text box's object");
    let laid = s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        pages.pages.iter().flat_map(|p| p.shape_texts.values()).flat_map(|items| items.iter()).filter(|i| matches!(i, crate::flow_layout::Item::Picture { .. })).count()
    });
    assert_eq!(laid, 1, "the object laid out in its text box");
}
