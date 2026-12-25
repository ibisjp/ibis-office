// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0456: a drawn shape (`a:custGeom`) is the same shape after it is put in a file and the file opened again. The design is `tasks/doc/test-design/K0456.md` (T01... are its numbers); the files are made by
//! `scripts/gen_drawing_fixtures.py`.

use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_model::{Block, Color, Command, Document, EmuSize, FlowCommand, FlowPos, FlowRunKind, Geometry, Guide, Outline, Presentation, Rgb, Shape, ShapeKind, TextBody};
use ibis_formats::{Kind, SaveOptions};
use ibis_ooxml::{Package, XmlDocument};

const KINDS: [(&str, Kind); 3] = [("pptx", Kind::Presentation), ("xlsx", Kind::Workbook), ("docx", Kind::Document)];
const NAMES: [&str; 8] = ["one", "two", "formula", "curves", "paths", "none", "preset", "preset-plain"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(kind: &str) -> Vec<u8> {
    std::fs::read(root().join(format!("test/fixtures/k0456/shapes.{kind}"))).expect("the fixture")
}

fn part_of(kind: &str) -> &'static str {
    match kind {
        "pptx" => "ppt/slides/slide1.xml",
        "xlsx" => "xl/drawings/drawing1.xml",
        _ => "word/document.xml",
    }
}

/// The drawn shapes (and presets) of the slides, the sheets or the body, in their order.
fn shapes(p: &Presentation) -> Vec<Shape> {
    let flow = p.flow.iter().flat_map(|f| &f.body).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None });
    let inline = flow.flat_map(|p| &p.runs).filter_map(|r| if let FlowRunKind::Shape(s) = &r.kind { Some(&**s) } else { None });
    p.slides.iter().flat_map(|s| &s.shapes).chain(inline).filter(|s| matches!(s.kind, ShapeKind::Auto(_))).cloned().collect()
}

fn geometry(s: &Shape) -> &Geometry {
    let ShapeKind::Auto(a) = &s.kind else { panic!("a shape") };
    &a.geometry
}

/// What a geometry draws in two sizes of different proportions, and where its text goes.
fn drawn(g: &Geometry) -> Vec<(Vec<Outline>, (f64, f64, f64, f64))> {
    let Geometry::Formula(f) = g else { panic!("a formula, not {g:?}") };
    [(1000.0, 800.0), (500.0, 2000.0)].into_iter().map(|(w, h)| (f.outline(w, h), g.text_rect(w, h))).collect()
}

/// A blank file of `kind` with `shapes` put in (as a paste does), saved.
fn put_in(kind: Kind, shapes: &[Shape]) -> Vec<u8> {
    let opened = ibis_formats::open(ibis_formats::blank_file(kind).unwrap()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    for (i, shape) in shapes.iter().enumerate() {
        if kind == Kind::Document {
            let Block::Paragraph(p) = &document.presentation().flow.as_ref().unwrap().body[0] else { panic!("a paragraph") };
            let at = FlowPos::new(p.id, 0);
            let (size, offset) = (EmuSize::new(shape.frame.width, shape.frame.height), (300_000 + (i as i64 % 3) * 1_900_000, 300_000 + (i as i64 / 3) * 1_200_000));
            let colour = |rgb| Color::opaque(Rgb(rgb));
            let put = FlowCommand::InsertShape { at, size, geometry: geometry(shape).clone(), fill: Some(colour(0x4472c4)), line: Some((colour(0xc00000), 12_700)) };
            document.execute(vec![Command::Flow(put), Command::Flow(FlowCommand::SetShapeGeometry { at, size: None, offset: Some(offset) })]).unwrap();
        } else {
            let mut shape = shape.clone();
            shape.id = document.ids().new_shape_id();
            let (slide, index) = (document.presentation().slides[0].id, document.presentation().slides[0].shapes.len());
            document.execute(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }]).unwrap();
        }
    }
    opened.source.save(document.presentation(), SaveOptions::default()).unwrap()
}

/// Those put in, told by their widths (1,000,000 EMU and 100,000 more each) from what a blank file has, in the order of the file they came from.
fn found(bytes: &[u8], wanted: &[Shape]) -> Vec<Shape> {
    let read = shapes(&ibis_formats::read(bytes).unwrap());
    wanted.iter().map(|w| read.iter().find(|s| (s.frame.width - w.frame.width).abs() < 10_000 && (s.frame.height - w.frame.height).abs() < 10_000).unwrap_or_else(|| panic!("the shape {} wide", w.frame.width)).clone()).collect()
}

fn check(what: &str, wanted: &[Shape], got: &[Shape], wrong: &mut Vec<String>) {
    assert_eq!(wanted.len(), got.len(), "{what}");
    for ((w, g), name) in wanted.iter().zip(got).zip(NAMES) {
        if drawn(geometry(w)) != drawn(geometry(g)) {
            wrong.push(format!("{what}: {name}"));
        }
    }
}

/// T00: the three files have the same eight shapes, and the first is drawn from its value.
#[test]
fn t00_the_files_have_the_same_shapes() {
    let first = shapes(&ibis_formats::read(&fixture("pptx")).unwrap());
    assert_eq!(first.len(), NAMES.len());
    for (kind, _) in KINDS {
        let mut wrong = Vec::new();
        check(kind, &first, &shapes(&ibis_formats::read(&fixture(kind)).unwrap()), &mut wrong);
        assert!(wrong.is_empty(), "{wrong:?}");
    }
    let tops: Vec<f64> = first[..6].iter().map(|s| drawn(geometry(s))[0].0[0].subpaths[0].points[0].0).collect();
    assert_eq!(tops, [300.0, 200.0, 600.0, 300.0, 400.0, 500.0]);
}

/// T01: from each of the three formats to each, eight shapes: 72.
#[test]
fn t01_from_every_format_to_every_format() {
    let mut wrong = Vec::new();
    for (from, _) in KINDS {
        let source = shapes(&ibis_formats::read(&fixture(from)).unwrap());
        for (to, kind) in KINDS {
            check(&format!("{from} to {to}"), &source, &found(&put_in(kind, &source), &source), &mut wrong);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02: a shape with a value of its own over the file's (one changed, the same name twice, one the definition has not, a formula), in each format.
#[test]
fn t02_a_value_changed() {
    let guide = |name: &str, formula: &str| Guide { name: name.into(), formula: formula.into() };
    let own = [
        vec![guide("adj", "val 70000")],
        vec![guide("adj", "val 10000"), guide("adj", "val 80000")],
        vec![guide("other", "val 5")],
        vec![guide("adj", "*/ 100000 1 4")],
    ];
    let source = shapes(&ibis_formats::read(&fixture("pptx")).unwrap());
    for (to, kind) in KINDS {
        for values in &own {
            let mut shape = source[0].clone();
            let ShapeKind::Auto(a) = &mut shape.kind else { panic!() };
            let Geometry::Formula(f) = &mut a.geometry else { panic!() };
            f.adjust = values.clone();
            let wanted = [shape];
            let saved = put_in(kind, &wanted);
            assert_eq!(drawn(geometry(&found(&saved, &wanted)[0])), drawn(geometry(&wanted[0])), "{to}: {values:?}");
        }
    }
}

/// T03: a value of a shape the file has already changed in place.
#[test]
fn t03_a_value_changed_in_its_file() {
    fn change(s: &mut Shape) {
        if let ShapeKind::Auto(a) = &mut s.kind
            && let Geometry::Formula(f) = &mut a.geometry
            && f.preset.is_none()
            && f.def.adjust.iter().any(|g| g.name == "adj")
        {
            f.adjust = vec![Guide { name: "adj".into(), formula: "val 10000".into() }];
        }
    }
    for (kind, _) in KINDS {
        let opened = ibis_formats::open(fixture(kind)).unwrap();
        let mut now = opened.presentation.clone();
        now.slides.iter_mut().flat_map(|s| &mut s.shapes).for_each(change);
        if let Some(flow) = &mut now.flow {
            for block in &mut Arc::make_mut(flow).body {
                if let Block::Paragraph(p) = block {
                    p.runs.iter_mut().for_each(|r| if let FlowRunKind::Shape(s) = &mut r.kind { change(s) });
                }
            }
        }
        let saved = opened.source.save(&now, SaveOptions::default()).unwrap();
        let mut wrong = Vec::new();
        check(kind, &shapes(&now), &shapes(&ibis_formats::read(&saved).unwrap()), &mut wrong);
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

/// The `a:custGeom` and `a:prstGeom` of the part as they are written.
fn written(bytes: &[u8], part: &str) -> Vec<String> {
    let text = String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(part).unwrap()).unwrap();
    let mut out = Vec::new();
    for name in ["custGeom", "prstGeom"] {
        out.extend(text.split(&format!("<a:{name}")).skip(1).map(|rest| rest.split(&format!("</a:{name}>")).next().unwrap().to_string()));
    }
    out
}

/// T04: a shape that is only moved, resized, filled or typed in keeps its geometry as the file has it, handles and connection sites too.
#[test]
fn t04_a_shape_changed_otherwise_keeps_its_geometry_as_written() {
    for kind in ["pptx", "xlsx"] {
        let bytes = fixture(kind);
        let opened = ibis_formats::open(bytes.clone()).unwrap();
        let mut now = opened.presentation.clone();
        for shape in &mut now.slides[0].shapes {
            shape.frame.x += 50_000;
            shape.frame.width += 70_000;
            if let ShapeKind::Auto(a) = &mut shape.kind {
                a.fill = ibis_doc_model::Fill::None;
                let mut body = a.text.clone().unwrap_or_else(TextBody::default);
                body.splice(0, 0, "a");
                a.text = Some(body);
            }
        }
        let saved = opened.source.save(&now, SaveOptions::default()).unwrap();
        assert_ne!(saved, bytes, "{kind}: setup");
        assert_eq!(written(&saved, part_of(kind)), written(&bytes, part_of(kind)), "{kind}");
    }
}

/// T05: through the clipboard's drawing (what Office is given and gives), twice over.
#[test]
fn t05_through_the_clipboard() {
    use ibis_formats::shape_clipboard::{read_gvml, write_gvml};
    let mut wrong = Vec::new();
    for (from, _) in KINDS {
        let read = ibis_formats::read(&fixture(from)).unwrap();
        let source = shapes(&read);
        let once = read_gvml(write_gvml(&read, &source).unwrap()).unwrap().presentation;
        check(&format!("{from}, once"), &source, &shapes(&once), &mut wrong);
        let twice = read_gvml(write_gvml(&once, &shapes(&once)).unwrap()).unwrap().presentation;
        check(&format!("{from}, twice"), &source, &shapes(&twice), &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T06: the values written are the shape's: every one, once, in the definition's order; a formula stays the formula, a preset's values are not said when it has none, and a shape without any has an empty list.
#[test]
fn t06_the_values_are_written_once_as_they_are() {
    let expected: [&[(&str, &str)]; 8] = [
        &[("adj", "val 30000")],
        &[("adj1", "val 20000"), ("adj2", "val 60000")],
        &[("adj", "val 20000"), ("adj2", "*/ adj 3 1")],
        &[("adj", "val 30")],
        &[("adj", "val 40000")],
        &[],
        &[("adj1", "val 30000"), ("adj2", "val 70000")],
        &[],
    ];
    for (to, kind) in KINDS {
        let source = shapes(&ibis_formats::read(&fixture("pptx")).unwrap());
        for (shape, expected) in source.iter().zip(expected) {
            let saved = put_in(kind, std::slice::from_ref(shape));
            let package = Package::open(saved).unwrap();
            let part = package.names().filter(|n| n.ends_with(".xml") && (n.starts_with(part_of(to).trim_end_matches("1.xml")))).map(str::to_string).collect::<Vec<_>>();
            let mut seen = Vec::new();
            for name in part {
                let doc = XmlDocument::parse(&package.read(&name).unwrap()).unwrap();
                for list in doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "avLst") {
                    let values: Vec<(String, String)> = doc.elements(list).map(|g| (doc.attr(g, "name").unwrap().to_string(), doc.attr(g, "fmla").unwrap().to_string())).collect();
                    let cust = doc.parent(list).is_some_and(|p| doc.local_name(p) == "custGeom" || doc.attr(p, "prst") == Some("rightArrow"));
                    if cust {
                        seen.push(values);
                    }
                }
            }
            let expected: Vec<(String, String)> = expected.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            assert!(!seen.is_empty() && seen.iter().all(|v| *v == expected), "{to}: {seen:?}, not {expected:?}");
        }
    }
}

/// T07: handles and connection sites of a drawn shape are in the file it is put in (PowerPoint keeps them: a yellow handle, a connector's end).
#[test]
fn t07_handles_and_sites_are_kept() {
    let source = shapes(&ibis_formats::read(&fixture("pptx")).unwrap());
    for (to, kind) in [KINDS[0], KINDS[1]] {
        let saved = put_in(kind, &source[..1]);
        let package = Package::open(saved).unwrap();
        let text: String = package.names().filter(|n| n.starts_with(part_of(to).trim_end_matches("1.xml")) && n.ends_with(".xml")).map(|n| String::from_utf8(package.read(n).unwrap()).unwrap()).collect();
        assert!(text.contains("ahXY") && text.contains("<a:cxn "), "{to}");
    }
}

/// T08 (for D2, run by hand): the nine files of T01 in `target/k0456/put/`, `<from>-to.<to>`, for `scripts/corpus/office_drawings_win.ps1`.
#[test]
#[ignore = "K0456: writes the files for Office"]
fn t08_writes_the_files_for_office() {
    let dir = root().join("target/k0456/put");
    std::fs::create_dir_all(&dir).unwrap();
    for (from, _) in KINDS {
        let source = shapes(&ibis_formats::read(&fixture(from)).unwrap());
        for (to, kind) in KINDS {
            // In the places of the presentation's: four in a row (a document's have none).
            let placed: Vec<Shape> = source.iter().cloned().enumerate().map(|(i, mut s)| {
                (s.frame.x, s.frame.y) = (300_000 + (i as i64 % 4) * 1_900_000, 300_000 + (i as i64 / 4) * 1_200_000);
                s
            }).collect();
            std::fs::write(dir.join(format!("{from}-to.{to}")), put_in(kind, &placed)).unwrap();
        }
    }
}
