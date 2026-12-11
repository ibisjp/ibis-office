// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #365 T18: a Word shape stored as `mc:AlternateContent` (DrawingML in `mc:Choice`, VML in `mc:Fallback`) whose fill
//! transparency is changed is saved with the new `a:alpha` in the choice and without the old VML copy, which kept the
//! old fill (its `fillcolor`, `o:opacity` and `o:gfxdata`). A save that does not touch the shape keeps the fallback.

use ibis_doc_model::{Command, Document, FlowCommand, FlowPos, FlowRunKind, Presentation, ShapeKind};
use ibis_formats::SaveOptions;

const FILE: &str = "editing/autospace-letters.docx";

fn the_shape(presentation: &Presentation) -> Option<(FlowPos, ibis_doc_model::Fill)> {
    fn walk(blocks: &[ibis_doc_model::Block]) -> Option<(FlowPos, ibis_doc_model::Fill)> {
        blocks.iter().find_map(|b| match b {
            ibis_doc_model::Block::Paragraph(p) => {
                let mut offset = 0;
                for run in &p.runs {
                    if let FlowRunKind::Shape(s) = &run.kind
                        && let ShapeKind::Auto(a) = &s.kind
                    {
                        return Some((FlowPos::new(p.id, offset), a.fill.clone()));
                    }
                    offset += run.len();
                }
                None
            }
            ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).find_map(|c| walk(&c.blocks)),
        })
    }
    walk(&presentation.flow.as_deref()?.body)
}

#[test]
fn issue365_t18_docx_vml_fallback() {
    let Some(folder) = ibis_doc_model::test_fixture::folder("editing") else { return };
    let data = std::fs::read(folder.parent().unwrap().join(FILE)).unwrap();
    let opened = ibis_formats::open(data.clone()).unwrap();
    let part = |bytes: &[u8]| ibis_formats::test_files::part_text(bytes, "word/document.xml").unwrap();
    assert!(part(&data).contains("<mc:Fallback>"), "the file has Word's VML copy");

    // Untouched: the fallback stays.
    let document = Document::new(opened.presentation.clone());
    let kept = part(&opened.source.save(document.presentation(), SaveOptions::default()).unwrap());
    assert!(kept.contains("<mc:Fallback>"), "a save that does not touch the shape keeps the fallback");

    let mut document = Document::new(opened.presentation.clone());
    let (at, fill) = the_shape(document.presentation()).expect("the shape");
    let fill = fill.with_alpha(ibis_doc_model::transparency::alpha_of_percent(50.).unwrap());
    document.execute(vec![Command::Flow(FlowCommand::SetShapeEffects { at, fill: Some(fill), shadow: None, glow: None, soft_edge: None, reflection: None })]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    let xml = part(&saved);
    assert!(xml.contains(r#"<a:alpha val="50000"/>"#), "the choice has the new transparency");
    assert!(!xml.contains("<mc:Fallback>"), "the old VML copy (no transparency) is not left beside it");
    assert!(xml.contains("<mc:AlternateContent>") && xml.contains("<mc:Choice"), "the choice is still there");
    let reread = ibis_formats::open(saved).unwrap();
    let (_, fill) = the_shape(&reread.presentation).expect("the shape read back");
    assert_eq!(fill.transparency_percent(), Some(50), "read back: 50 %");
}
