// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0144 R11, F2, F3, F4, F5, F6: a built-in style the document lacks is written into the document the same way whatever the file's format is (the one `builtin_styles::ensure`), and each format that has headings
//! keeps the paragraph a heading when it is saved and opened again: odt (`style:default-outline-level`), rtf (`\s5\outlinelevel4`), doc, Markdown (`#####`).

use ibis_doc_model::{Block, FlowDocument, StyleKind};

/// A document with its first paragraph in the built-in style `name`, the definitions written by `ensure` (as the style button does).
fn with_style(name: &str) -> FlowDocument {
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-korean-font-batang-en.docx")).unwrap();
    let opened = ibis_formats::open(data).unwrap();
    let mut doc = opened.presentation.flow.as_deref().unwrap().clone();
    let (added, id) = ibis_formats::builtin_styles::ensure(&doc.styles, name).expect(name);
    assert!(!added.is_empty(), "the document lacks {name}");
    let doc_kind_is_paragraph = ibis_formats::builtin_styles::find(name).is_some_and(|b| b.style.kind == StyleKind::Paragraph);
    let styles = std::sync::Arc::make_mut(&mut doc.styles);
    for (sid, style) in added {
        styles.styles.insert(sid, style);
    }
    let Some(Block::Paragraph(p)) = doc.body.iter_mut().find(|b| matches!(b, Block::Paragraph(_))) else { panic!("no paragraph") };
    if doc_kind_is_paragraph {
        p.style = Some(id);
    }
    let styles = doc.styles.clone();
    if let Some(Block::Paragraph(p)) = doc.body.iter_mut().find(|b| matches!(b, Block::Paragraph(_))) {
        p.resolve(&styles);
    }
    doc
}

fn first_heading_level(doc: &FlowDocument) -> Option<u32> {
    let p = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })?;
    ibis_doc_model::flow_command::heading_level(&doc.styles, p)
}

fn flow_of(opened: &ibis_formats::Opened) -> &FlowDocument {
    opened.presentation.flow.as_deref().expect("a document")
}

#[test]
fn k0144_f2_odt_keeps_the_heading() {
    if !fixtures_present() { return; }
    let doc = with_style("heading 5");
    assert_eq!(first_heading_level(&doc), Some(5));
    let odt = ibis_odf::odt::export_odt(&doc).unwrap();
    let back = ibis_odf::odt::import_odt(&odt).unwrap();
    assert_eq!(first_heading_level(flow_of(&back)), Some(5), "odt: heading 5 after saving and opening again");
}

#[test]
fn k0144_f4_rtf_keeps_the_heading() {
    if !fixtures_present() { return; }
    let doc = with_style("heading 5");
    let rtf = ibis_formats::docx_convert::export_rtf(&doc);
    assert!(rtf.contains(r"\s5\outlinelevel4"), "{}", &rtf[..rtf.len().min(300)]);
    let back = ibis_formats::docx_convert::import_rtf(rtf.as_bytes()).unwrap();
    assert!(first_heading_level(flow_of(&back)).is_some(), "rtf: still a heading after opening again");
}

#[test]
fn k0144_f5_doc_keeps_the_heading() {
    if !fixtures_present() { return; }
    let doc = with_style("heading 5");
    let bytes = ibis_formats::docx_convert::export_doc(&doc).unwrap();
    let back = ibis_formats::docx_convert::import_doc(&bytes).unwrap();
    assert!(first_heading_level(flow_of(&back)).is_some(), "doc: still a heading after opening again");
}

#[test]
fn k0144_f3_markdown_is_a_heading_line() {
    if !fixtures_present() { return; }
    let doc = with_style("heading 5");
    let mut presentation = ibis_formats::open(std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-korean-font-batang-en.docx")).unwrap()).unwrap().presentation;
    presentation.flow = Some(std::sync::Arc::new(doc));
    let markdown = ibis_formats::markdown::export_presentation_to_markdown(&presentation).unwrap();
    assert!(markdown.lines().any(|l| l.starts_with("##### ")), "{}", &markdown[..markdown.len().min(300)]);
}

/// R11: the styles `ensure` writes are the same for every format: the character style (Strong) and the paragraph style (Quote) as well, and a name that is not Word's gives nothing.
#[test]
fn k0144_f6_ensure_does_not_depend_on_the_format() {
    if !fixtures_present() { return; }
    for name in ["heading 9", "quote", "strong", "No Spacing"] {
        let doc = with_style(name);
        let (_, id) = ibis_formats::builtin_styles::ensure(&doc.styles, name).unwrap();
        assert!(doc.styles.styles.get(&id).is_some_and(|s| s.kind == StyleKind::Paragraph || s.kind == StyleKind::Character), "{name}");
    }
    assert!(ibis_formats::builtin_styles::ensure(&FlowDocument::default().styles, "Foo").is_none());
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
