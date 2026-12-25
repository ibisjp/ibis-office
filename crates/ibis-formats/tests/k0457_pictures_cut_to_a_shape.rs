// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0457: a picture cut to a shape (an ellipse, a hexagon, a drawn one) is cut to it after it is put in a file and the file opened again. The design is `tasks/doc/test-design/K0457.md` (T01... are its
//! numbers); the files are made by `scripts/gen_drawing_fixtures.py`.

use std::path::PathBuf;

use ibis_doc_model::{Block, Color, Command, Crop, Document, FloatingAnchor, FlowCommand, FlowPos, FlowRunKind, Geometry, MediaFormat, Picture, PictureWrapType, Presentation, Rgb, Shape, ShapeKind, Stroke};
use ibis_formats::{Kind, SaveOptions};
use ibis_ooxml::{Package, XmlDocument};

const KINDS: [(&str, Kind); 3] = [("pptx", Kind::Presentation), ("xlsx", Kind::Workbook), ("docx", Kind::Document)];
const NAMES: [&str; 8] = ["rect", "ellipse", "round", "hexagon", "one", "curves", "ellipse-crop", "one-line"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(kind: &str) -> Vec<u8> {
    std::fs::read(root().join(format!("test/fixtures/k0457/pictures.{kind}"))).expect("the fixture")
}

/// A picture of a file, whichever of the two models has it: its size, what it is cut to, the part of it shown, its line, its bytes.
#[derive(Clone, Debug, PartialEq)]
struct Cut {
    width: i64,
    height: i64,
    shape: String,
    crop: Crop,
    line: bool,
    data: Vec<u8>,
}

/// What a shape is, whatever says it: a rounded rectangle is a picture's `corner` on a slide and a geometry in a document.
fn told(geometry: &Option<Geometry>, corner: u32) -> String {
    match geometry {
        Some(Geometry::Formula(f)) => format!("{:?}", [f.outline(1000.0, 800.0), f.outline(500.0, 2000.0)]),
        Some(Geometry::RoundRect { radius }) => format!("round {radius}"),
        Some(Geometry::Ellipse) => "ellipse".into(),
        Some(Geometry::Rect) | None if corner > 0 => format!("round {corner}"),
        Some(Geometry::Rect) | None => "rect".into(),
    }
}

fn cut(p: &Presentation, shape: &Shape, picture: &Picture) -> Cut {
    Cut { width: shape.frame.width, height: shape.frame.height, shape: told(&picture.geometry, picture.corner), crop: picture.crop, line: picture.stroke.is_some(), data: p.media(picture.media).unwrap().data.to_vec() }
}

fn cuts(p: &Presentation) -> Vec<Cut> {
    let mut out = Vec::new();
    for shape in p.slides.iter().flat_map(|s| &s.shapes) {
        if let ShapeKind::Picture(picture) = &shape.kind {
            out.push(cut(p, shape, picture));
        }
    }
    for block in p.flow.iter().flat_map(|f| &f.body) {
        let Block::Paragraph(q) = block else { continue };
        for run in &q.runs {
            match &run.kind {
                FlowRunKind::Shape(shape) => {
                    if let ShapeKind::Picture(picture) = &shape.kind {
                        out.push(cut(p, shape, picture));
                    }
                }
                FlowRunKind::Picture { media, size, look } => {
                    out.push(Cut { width: size.width, height: size.height, shape: told(&look.geometry, 0), crop: look.crop, line: look.stroke.is_some(), data: p.media(*media).unwrap().data.to_vec() });
                }
                _ => {}
            }
        }
    }
    out
}

/// The eight pictures of the presentation, as shapes, with the bytes of their picture.
fn source() -> (Vec<Shape>, Vec<u8>) {
    let read = ibis_formats::read(&fixture("pptx")).unwrap();
    let shapes: Vec<Shape> = read.slides[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Picture(_))).cloned().collect();
    let ShapeKind::Picture(first) = &shapes[0].kind else { unreachable!() };
    let data = read.media(first.media).unwrap().data.to_vec();
    (shapes, data)
}

/// A blank file of `kind` with the pictures put in, as a paste does; in a document floating, or in the line.
fn put_in(kind: Kind, shapes: &[Shape], data: &[u8], in_line: bool) -> Vec<u8> {
    let opened = ibis_formats::open(ibis_formats::blank_file(kind).unwrap()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let media = document.ids().add_media(MediaFormat::Png, data);
    for shape in shapes {
        let mut shape = shape.clone();
        if let ShapeKind::Picture(p) = &mut shape.kind {
            p.media = media;
        }
        if kind == Kind::Document {
            let flow = document.presentation().flow.as_ref().unwrap();
            let Block::Paragraph(p) = &flow.body[0] else { panic!("a paragraph") };
            let at = FlowPos::new(p.id, p.runs.iter().map(|r| r.len()).sum());
            shape.id = ibis_doc_model::ShapeId(flow.new_shape_id());
            shape.floating = Some(FloatingAnchor { offset_x: shape.frame.x, offset_y: shape.frame.y, relative_h: "column".into(), relative_v: "paragraph".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
            let mut commands = vec![Command::Flow(FlowCommand::InsertField { at, kind: FlowRunKind::Shape(Box::new(shape)) })];
            if in_line {
                commands.push(Command::Flow(FlowCommand::SetPictureWrap { at, wrap: PictureWrapType::Inline }));
            }
            document.execute(commands).unwrap();
        } else {
            shape.id = document.ids().new_shape_id();
            let (slide, index) = (document.presentation().slides[0].id, document.presentation().slides[0].shapes.len());
            document.execute(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }]).unwrap();
        }
    }
    opened.source.save(document.presentation(), SaveOptions::default()).unwrap()
}

fn check(what: &str, wanted: &[Cut], got: &[Cut], wrong: &mut Vec<String>) {
    assert_eq!(wanted.len(), got.len(), "{what}: the pictures");
    for ((w, g), name) in wanted.iter().zip(got).zip(NAMES) {
        // (A sheet's place is by its cells: an EMU or two.)
        let same = Cut { width: w.width, height: w.height, ..g.clone() } == *w && (w.width - g.width).abs() < 10_000 && (w.height - g.height).abs() < 10_000;
        if !same {
            let short = |c: &Cut| format!("{:.40} {:?} line {} {} x {}", c.shape, c.crop, c.line, c.width, c.height);
            wrong.push(format!("{what}, {name}: {}, not {}", short(g), short(w)));
        }
    }
}

/// T00: the three files are read as the same eight pictures.
#[test]
fn t00_the_files_have_the_same_pictures() {
    let first = cuts(&ibis_formats::read(&fixture("pptx")).unwrap());
    assert_eq!(first.len(), NAMES.len());
    assert_eq!([&first[0].shape, &first[1].shape, &first[2].shape], ["rect", "ellipse", "round 40000"]);
    assert!(first[3].shape != first[4].shape && first[4].shape != first[5].shape && first[6].crop.left == 10_000 && first[7].line);
    for (kind, _) in KINDS {
        let mut wrong = Vec::new();
        check(kind, &first, &cuts(&ibis_formats::read(&fixture(kind)).unwrap()), &mut wrong);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}

/// T01: the eight put in each format (a document: floating and in the line), 32.
#[test]
fn t01_a_picture_put_in_is_cut_to_its_shape() {
    let (shapes, data) = source();
    let wanted = cuts(&ibis_formats::read(&fixture("pptx")).unwrap());
    let mut wrong = Vec::new();
    for (to, kind) in KINDS {
        for in_line in [false, true] {
            if in_line && kind != Kind::Document {
                continue;
            }
            check(&format!("{to}{}", if in_line { ", in the line" } else { "" }), &wanted, &cuts(&ibis_formats::read(&put_in(kind, &shapes, &data, in_line)).unwrap()), &mut wrong);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02: through the clipboard's drawing (what Office is given and gives).
#[test]
fn t02_through_the_clipboard() {
    use ibis_formats::shape_clipboard::{read_gvml, write_gvml};
    let read = ibis_formats::read(&fixture("pptx")).unwrap();
    let once = read_gvml(write_gvml(&read, &source().0).unwrap()).unwrap().presentation;
    let mut wrong = Vec::new();
    check("the clipboard", &cuts(&read), &cuts(&once), &mut wrong);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The names in each picture's properties (`p:spPr`, `xdr:spPr`, `pic:spPr`) and its geometry's XML.
fn properties(bytes: &[u8], part: &str) -> Vec<(Vec<String>, String)> {
    let raw = String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(part).unwrap()).unwrap();
    let doc = XmlDocument::parse(raw.as_bytes()).unwrap();
    let names = doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "pic").filter_map(|n| doc.child(n, "spPr")).map(|n| doc.elements(n).map(|c| doc.local_name(c).to_string()).collect::<Vec<_>>());
    let own = raw.split("spPr>").filter(|t| t.contains("Geom")).map(|t| {
        let from = t.find("Geom").unwrap();
        t[from..t.rfind("Geom").unwrap()].to_string()
    });
    names.zip(own).collect()
}

/// T03: a picture of the file changed otherwise (its line, its crop; in a document its look is written again) keeps its cut as it is written, and has one geometry: a second one in `spPr` is a file Office
/// calls broken.
#[test]
fn t03_a_picture_changed_otherwise_keeps_its_cut() {
    for (kind, part) in [("pptx", "ppt/slides/slide1.xml"), ("xlsx", "xl/drawings/drawing1.xml"), ("docx", "word/document.xml")] {
        let bytes = fixture(kind);
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        let mut now = opened.presentation.clone();
        let line = Some(Stroke::solid(Color::opaque(Rgb(0x00ff00)), 25_400));
        for shape in now.slides.iter_mut().flat_map(|s| &mut s.shapes) {
            if let ShapeKind::Picture(p) = &mut shape.kind {
                (p.stroke, p.crop.top) = (line.clone(), 15_000);
            }
        }
        if let Some(flow) = &mut now.flow {
            for block in &mut std::sync::Arc::make_mut(flow).body {
                let Block::Paragraph(p) = block else { continue };
                for run in &mut p.runs {
                    match &mut run.kind {
                        FlowRunKind::Picture { look, .. } => (look.stroke, look.crop.top) = (line.clone(), 15_000),
                        FlowRunKind::Shape(s) => {
                            if let ShapeKind::Picture(p) = &mut s.kind {
                                (p.stroke, p.crop.top) = (line.clone(), 15_000);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        let saved = opened.source.save(&now, SaveOptions::default()).unwrap();
        let mut wrong = Vec::new();
        check(kind, &cuts(&now), &cuts(&ibis_formats::read(&saved).unwrap()), &mut wrong);
        for ((names, geometry), (was, name)) in properties(&saved, part).iter().zip(properties(&bytes, part).iter().zip(NAMES)) {
            if names.iter().filter(|n| n.ends_with("Geom")).count() != 1 || *geometry != was.1 {
                wrong.push(format!("{kind}, {name}: {names:?} {geometry:.80}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}

/// T04: a picture of a document cut to another shape (Word's crop to shape), and one cut made a rectangle again.
#[test]
fn t04_the_cut_changed_in_its_document() {
    let (shapes, _) = source();
    let geometry_of = |i: usize| if let ShapeKind::Picture(p) = &shapes[i].kind { p.geometry.clone().or((p.corner > 0).then_some(Geometry::RoundRect { radius: p.corner })) } else { unreachable!() };
    // rect -> ellipse, ellipse -> rect, round -> hexagon, hexagon -> drawn, drawn -> round, curves -> ellipse, ellipse -> drawn, drawn -> rect
    let next = [1, 0, 3, 4, 2, 1, 4, 0].map(geometry_of);
    let opened = ibis_formats::open(fixture("docx")).unwrap();
    let mut now = opened.presentation.clone();
    let mut i = 0;
    for block in &mut std::sync::Arc::make_mut(now.flow.as_mut().unwrap()).body {
        let Block::Paragraph(p) = block else { continue };
        for run in &mut p.runs {
            if let FlowRunKind::Picture { look, .. } = &mut run.kind {
                look.geometry = next[i].clone();
                i += 1;
            }
        }
    }
    assert_eq!(i, NAMES.len(), "setup");
    let saved = opened.source.save(&now, SaveOptions::default()).unwrap();
    let mut wrong = Vec::new();
    check("docx", &cuts(&now), &cuts(&ibis_formats::read(&saved).unwrap()), &mut wrong);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T06: the corners of a picture of a slide or a sheet made round (the styles of a video) while it is cut to a shape: `spPr` has one geometry, a round rectangle.
#[test]
fn t06_round_corners_of_a_cut_picture() {
    let mut wrong = Vec::new();
    for (kind, part) in [("pptx", "ppt/slides/slide1.xml"), ("xlsx", "xl/drawings/drawing1.xml")] {
        let opened = ibis_formats::open(fixture(kind)).unwrap();
        let mut now = opened.presentation.clone();
        for shape in now.slides.iter_mut().flat_map(|s| &mut s.shapes) {
            if let ShapeKind::Picture(p) = &mut shape.kind {
                p.corner = 20_000;
            }
        }
        let saved = opened.source.save(&now, SaveOptions::default()).unwrap();
        for ((names, _), (got, name)) in properties(&saved, part).iter().zip(cuts(&ibis_formats::read(&saved).unwrap()).iter().zip(NAMES)) {
            if names.iter().filter(|n| n.ends_with("Geom")).count() != 1 || got.shape != "round 20000" {
                wrong.push(format!("{kind}, {name}: {names:?} {:.40}", got.shape));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T05 (for D2, run by hand): the files of T01 in `target/k0457/put/`, for `scripts/corpus/office_drawings_win.ps1`.
#[test]
#[ignore = "K0457: writes the files for Office"]
fn t05_writes_the_files_for_office() {
    let dir = root().join("target/k0457/put");
    std::fs::create_dir_all(&dir).unwrap();
    let (shapes, data) = source();
    for (to, kind) in KINDS {
        std::fs::write(dir.join(format!("put.{to}")), put_in(kind, &shapes, &data, false)).unwrap();
    }
}
