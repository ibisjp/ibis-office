// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0456: a drawn shape (`a:custGeom`) put in a document, a presentation, a workbook or on the clipboard keeps its adjust values (`a:avLst`), which its guides refer to.
use std::sync::Arc;

use ibis_doc_model::{AutoShape, Block, Command, Document, EmuRect, EmuSize, Fill, FlowCommand, FlowPos, FlowRunKind, FormulaGeometry, Geometry, GeometryDef, GeometryPath, Guide, MediaFormat, PathFill, PathOp, Picture, Presentation, Shape, ShapeKind};
use ibis_formats::Kind;
use ibis_ooxml::SaveOptions;

/// A triangle whose top is at 30 % of the width, by an adjust value: as the reader gives one of a file.
fn drawn() -> Geometry {
    let guide = |name: &str, formula: &str| Guide { name: name.into(), formula: formula.into() };
    let ops = vec![PathOp::MoveTo("x1".into(), "t".into()), PathOp::LineTo("r".into(), "b".into()), PathOp::LineTo("l".into(), "b".into()), PathOp::Close];
    Geometry::Formula(FormulaGeometry {
        preset: None,
        adjust: Vec::new(),
        def: Arc::new(GeometryDef {
            adjust: vec![guide("adj", "val 30000")],
            guides: vec![guide("x1", "*/ w adj 100000")],
            paths: vec![GeometryPath { width: 0, height: 0, fill: PathFill::Normal, stroke: true, ops }],
            text_rect: Some(["l", "t", "r", "b"].map(str::to_string)),
            ..Default::default()
        }),
    })
}

/// Where the top of the triangle is, of a shape 1000 wide.
fn top(geometry: &Geometry) -> f64 {
    let Geometry::Formula(f) = geometry else { panic!("a drawn shape, not {geometry:?}") };
    f.outline(1000.0, 1000.0)[0].subpaths[0].points[0].0
}

/// The geometry of the shape put in, told by its size from what a blank file has (the places of a title and a text).
fn geometry_in(shapes: &[Shape]) -> Geometry {
    let all: Vec<_> = shapes.iter().filter_map(|s| if let ShapeKind::Auto(a) = &s.kind { Some((s.frame.width, &a.geometry)) } else { None }).collect();
    all.iter().find(|(width, _)| (width - 1_000_000).abs() < 10_000).map(|(_, g)| (*g).clone()).unwrap_or_else(|| panic!("the shape, in {all:?}"))
}

fn new_shape(p: &mut Presentation) -> Shape {
    Shape::new(p.new_shape_id(), EmuRect::new(0, 0, 1_000_000, 1_000_000), ShapeKind::Auto(AutoShape::new(drawn(), Fill::None, None)))
}

#[test]
fn a_drawn_shape_put_in_a_file_keeps_its_adjust_values() {
    assert_eq!(top(&drawn()), 300.0);
    let mut wrong = Vec::new();
    let mut look = |name: &str, geometry: Geometry| {
        if top(&geometry) != 300.0 {
            wrong.push(format!("{name}: {}", top(&geometry)));
        }
    };
    for kind in [Kind::Presentation, Kind::Workbook] {
        let opened = ibis_formats::open(ibis_formats::blank_file(kind).unwrap()).unwrap();
        let mut model = opened.presentation.clone();
        let shape = new_shape(&mut model);
        let mut document = Document::new(model);
        let (slide, index) = (document.presentation().slides[0].id, document.presentation().slides[0].shapes.len());
        document.execute(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }]).unwrap();
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
        look(&format!("{kind:?}"), geometry_in(&ibis_formats::read(&saved).unwrap().slides[0].shapes));
    }
    {
        let opened = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        let Block::Paragraph(p) = &document.presentation().flow.as_ref().unwrap().body[0] else { panic!("a paragraph") };
        let at = FlowPos::new(p.id, 0);
        document.execute(vec![Command::Flow(FlowCommand::InsertShape { at, size: EmuSize::new(1_000_000, 1_000_000), geometry: drawn(), fill: None, line: None })]).unwrap();
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
        let read = ibis_formats::read(&saved).unwrap();
        let shapes: Vec<Shape> = read.flow.as_ref().unwrap().body.iter().flat_map(|b| if let Block::Paragraph(p) = b { p.runs.clone() } else { Vec::new() }).filter_map(|r| if let FlowRunKind::Shape(s) = r.kind { Some(*s) } else { None }).collect();
        look("Document", geometry_in(&shapes));
    }
    {
        let mut model = ibis_formats::blank(Kind::Presentation);
        let shape = new_shape(&mut model);
        let bytes = ibis_formats::shape_clipboard::write_gvml(&model, &[shape]).unwrap();
        look("clipboard", geometry_in(&ibis_formats::shape_clipboard::read_gvml(bytes).unwrap().presentation.slides[0].shapes));
    }
    assert!(wrong.is_empty(), "the top is at 300, not at {wrong:?}");
}

/// A PNG of one pixel.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

/// K0457: a picture cut to a shape, put in a presentation or a workbook, is still cut to it when the file is opened again: it was written as a rectangle, or with round corners only.
#[test]
fn a_picture_cut_to_a_shape_put_in_a_file_keeps_the_shape() {
    let preset = |name: &str| ibis_formats::preset_geometry(name).unwrap();
    let mut star = preset("star5");
    let Geometry::Formula(f) = &mut star else { panic!("a star is drawn by a formula") };
    f.adjust = vec![Guide { name: "adj".into(), formula: "val 30000".into() }];
    // (its shape and its corners, and what they are when read)
    let round = Geometry::RoundRect { radius: 30_000 };
    let cases = [
        ((None, 0), (None, 0)),
        ((None, 20_000), (None, 20_000)),
        ((Some(round), 0), (None, 30_000)),
        ((Some(Geometry::Ellipse), 0), (Some(Geometry::Ellipse), 0)),
        ((Some(star.clone()), 0), (Some(star), 0)),
        ((Some(drawn()), 0), (Some(drawn()), 0)),
    ];
    let mut wrong = Vec::new();
    for kind in [Kind::Presentation, Kind::Workbook] {
        for ((geometry, corner), want) in &cases {
            let opened = ibis_formats::open(ibis_formats::blank_file(kind).unwrap()).unwrap();
            let mut document = Document::new(opened.presentation.clone());
            let media = document.ids().add_media(MediaFormat::Png, PNG);
            let mut picture = Picture::new(media);
            (picture.geometry, picture.corner) = (geometry.clone(), *corner);
            let shape = Shape::new(document.ids().new_shape_id(), EmuRect::new(0, 0, 1_000_000, 1_000_000), ShapeKind::Picture(picture));
            let (slide, index) = (document.presentation().slides[0].id, document.presentation().slides[0].shapes.len());
            document.execute(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }]).unwrap();
            let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
            let read = ibis_formats::read(&saved).unwrap();
            let now = read.slides[0].shapes.iter().find_map(|s| if let ShapeKind::Picture(p) = &s.kind { Some((p.geometry.clone(), p.corner)) } else { None }).expect("the picture");
            if now != *want {
                wrong.push(format!("{kind:?}, {geometry:?}, corners {corner}: {now:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
