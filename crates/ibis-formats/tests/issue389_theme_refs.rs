// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389: the shapes of `test/editing/issue389-shapes.{docx,xlsx,pptx}` (scripts/test-data/make-issue389-shapes.py) are read with the theme references of their colours
//! (`a:schemeClr` of the fill, the line, the gradient's stops, the shadow, the text and the style's `fillRef`/`lnRef`), and an RGB (`a:srgbClr`, S7) with none: what a change of the
//! colour scheme works out again (tasks/doc/test-design/issue-389.md, R1 and R2).
use ibis_doc_model::{Fill, FlowRunKind, Shape, ShapeKind};

fn shapes(format: &str) -> Vec<Shape> {
    let data = std::fs::read(format!("{}/../../test/editing/issue389-shapes.{format}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let p = ibis_formats::read(&data).unwrap();
    if let Some(flow) = &p.flow {
        let mut out = Vec::new();
        for b in &flow.body {
            if let ibis_doc_model::Block::Paragraph(para) = b {
                for r in &para.runs {
                    if let FlowRunKind::Shape(s) = &r.kind {
                        out.push((**s).clone());
                    }
                }
            }
        }
        return out;
    }
    p.slides.iter().flat_map(|s| s.shapes.clone()).collect()
}

fn named(shapes: &[Shape], name: &str) -> ibis_doc_model::AutoShape {
    shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::Auto(a) if a.text.as_ref().is_some_and(|t| t.text().trim() == name) => Some(a.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{name}"))
}

#[test]
fn the_shapes_keep_their_theme_references() {
    let mut all_missing = Vec::new();
    for format in ["docx", "xlsx", "pptx"] {
        let all = shapes(format);
        let mut missing = Vec::new();
        let fill = |a: &ibis_doc_model::AutoShape| match &a.fill {
            Fill::Solid(c) => c.theme_ref().map(|t| t.name.name()),
            _ => None,
        };
        let line = |a: &ibis_doc_model::AutoShape| a.stroke.as_ref().and_then(|s| s.color.theme_ref().map(|t| t.name.name()));
        let s1 = named(&all, "S1");
        if fill(&s1) != Some("accent1") { missing.push("S1 fill"); }
        if line(&named(&all, "S2")) != Some("accent2") { missing.push("S2 line"); }
        match &named(&all, "S3").fill {
            Fill::Linear { stops, .. } if stops.iter().all(|s| s.color.theme_ref().is_some()) => {}
            _ => missing.push("S3 stops"),
        }
        let s4 = named(&all, "S4");
        if fill(&s4) != Some("accent1") { missing.push("S4 fill (fillRef)"); }
        if line(&s4) != Some("accent1") { missing.push("S4 line (lnRef)"); }
        let s5 = named(&all, "S5");
        let run = s5.text.as_ref().unwrap().paragraphs.iter().flat_map(|p| &p.runs).find(|r| !r.text.trim().is_empty()).unwrap().clone();
        if run.style.color_theme.is_none() { missing.push("S5 text"); }
        if named(&all, "S6").shadow.as_ref().and_then(|s| s.color.theme_ref()).is_none() { missing.push("S6 shadow"); }
        if fill(&named(&all, "S7")).is_some() { missing.push("S7 is an RGB"); }
        if fill(&named(&all, "S8")) != Some("accent1") { missing.push("S8 fill"); }
        if !missing.is_empty() {
            all_missing.push(format!("{format}: {missing:?}"));
        }
    }
    assert!(all_missing.is_empty(), "{all_missing:#?}");
}
