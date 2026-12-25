// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #473, the rest: a docx text box's run of Word's automatic colour (`w:color w:val="auto"`) has no colour of its own in the text box (the box's text colour,
//! which a dark page colour turns light), and a run of an explicit black (`000000`) keeps its black (which stays black there, as in Word).
use ibis_doc_model::{Block, FlowRunKind, Rgb, ShapeKind};
use ibis_ooxml::{Package, SaveOptions};

const DOC: &str = "test/editing/issue385-bullets.docx";

/// issue385-bullets.docx with its text box's content replaced by one paragraph of three runs: automatic, explicit black, no colour.
fn with_text_box_runs() -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut package = Package::open(std::fs::read(root.join(DOC)).unwrap()).unwrap();
    let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    let start = xml.find("<w:txbxContent>").expect("a text box") + "<w:txbxContent>".len();
    let end = start + xml[start..].find("</w:txbxContent>").unwrap();
    let runs = r#"<w:p><w:r><w:rPr><w:color w:val="auto"/></w:rPr><w:t>A</w:t></w:r><w:r><w:rPr><w:color w:val="000000"/></w:rPr><w:t>B</w:t></w:r><w:r><w:t>C</w:t></w:r></w:p>"#;
    package.set_bytes("word/document.xml", format!("{}{runs}{}", &xml[..start], &xml[end..]).into_bytes());
    package.save(SaveOptions::default()).unwrap()
}

/// The colours of the runs of the first text box's first paragraph.
fn text_box_colours(data: Vec<u8>) -> Vec<Option<Rgb>> {
    let opened = ibis_formats::open(data).unwrap();
    let flow = opened.presentation.flow.as_deref().unwrap();
    let mut blocks: Vec<&Block> = flow.body.iter().collect();
    while let Some(b) = blocks.pop() {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let FlowRunKind::Shape(s) = &r.kind
                        && let ShapeKind::Auto(a) = &s.kind
                        && let Some(body) = &a.text
                    {
                        return body.paragraphs[0].runs.iter().map(|r| r.style.color).collect();
                    }
                }
            }
            Block::Table(t) => blocks.extend(t.rows.iter().flat_map(|r| r.cells.iter().flat_map(|c| c.blocks.iter()))),
        }
    }
    panic!("no text box");
}

#[test]
fn the_automatic_colour_of_a_text_box_run_is_no_colour_of_its_own_and_an_explicit_black_is_kept() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    assert_eq!(text_box_colours(with_text_box_runs()), vec![None, Some(Rgb(0x000000)), None], "automatic, explicit black, none");
}
