// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A docx text box's list items (GitHub issue #385 T8 and its follow-up): the level of a paragraph's list is decided as the body's paragraphs decide it
//! (`Numbering::level_of`): the paragraph's own `numPr` over its style's, and `numId` 0 takes the paragraph out of the list its style puts it in.
use ibis_doc_model::{Block, FlowRunKind, ShapeKind};
use ibis_ooxml::{Package, SaveOptions};

const DOC: &str = "test/editing/issue385-bullets.docx";

/// issue385-bullets.docx with a paragraph style `ListB` (a list item of the list 1, by its style) and the text box's paragraph given as `ppr`.
fn with_text_box_ppr(ppr: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut package = Package::open(std::fs::read(root.join(DOC)).unwrap()).unwrap();
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:styleId="ListB"><w:name w:val="ListB"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style></w:styles>"#;
    package.set_bytes("word/styles.xml", styles.as_bytes().to_vec());
    package.set_override("word/styles.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml").unwrap();
    package.add_relationship("word/document.xml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles", "styles.xml", false).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let old = "<w:txbxContent><w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>";
    assert!(xml.contains(old));
    package.set_bytes("word/document.xml", xml.replacen(old, &format!("<w:txbxContent><w:p><w:pPr>{ppr}</w:pPr>"), 1).into_bytes());
    package.save(SaveOptions::default()).unwrap()
}

/// The bullets of the paragraphs of the text boxes of the document: (has a bullet, its symbol typeface).
fn text_box_bullets(data: Vec<u8>) -> Vec<(bool, Option<String>)> {
    let opened = ibis_formats::open(data).unwrap();
    let flow = opened.presentation.flow.as_deref().unwrap();
    let mut out = Vec::new();
    let mut blocks: Vec<&Block> = flow.body.iter().collect();
    while let Some(b) = blocks.pop() {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let FlowRunKind::Shape(s) = &r.kind
                        && let ShapeKind::Auto(a) = &s.kind
                        && let Some(body) = &a.text
                    {
                        out.extend(body.paragraphs.iter().map(|q| (q.bullet.is_some(), q.bullet.as_ref().and_then(|b| b.symbol.as_ref()).map(|s| s.font.clone()))));
                    }
                }
            }
            Block::Table(t) => blocks.extend(t.rows.iter().flat_map(|r| r.cells.iter().flat_map(|c| c.blocks.iter()))),
        }
    }
    out
}

#[test]
fn a_text_box_paragraph_in_a_list_by_its_style_has_the_bullet() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    assert_eq!(text_box_bullets(with_text_box_ppr("<w:pStyle w:val=\"ListB\"/>")), vec![(true, Some("Symbol".to_string()))]);
}

#[test]
fn numid_0_takes_a_text_box_paragraph_out_of_the_list_its_style_puts_it_in() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    assert_eq!(text_box_bullets(with_text_box_ppr("<w:pStyle w:val=\"ListB\"/><w:numPr><w:numId w:val=\"0\"/></w:numPr>")), vec![(false, None)]);
}

#[test]
fn a_text_box_paragraph_with_its_own_numpr_has_the_bullet() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    assert_eq!(text_box_bullets(with_text_box_ppr("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>")), vec![(true, Some("Symbol".to_string()))]);
}
