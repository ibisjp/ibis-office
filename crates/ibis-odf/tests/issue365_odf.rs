// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #365 T20: the transparency of a shape's fill, its outline and a picture written to the OpenDocument files and read
//! back: `draw:opacity` (ODF 1.3 20.159), `svg:stroke-opacity` (20.398) and `draw:image-opacity` (20.110), in the .odp, the .ods
//! and the .odt (a picture). The opacity is the complement of the transparency (50 000 alpha is "50%").

use ibis_doc_model::{Alpha, Block, Color, Fill, FlowRunKind, Presentation, Rgb, ShapeKind, Stroke};

fn read(name: &str) -> Option<Presentation> {
    ibis_doc_model::test_fixture::bytes(&format!("editing/{name}")).map(|data| ibis_odf::read(&data).unwrap())
}

fn part(zip: &[u8], name: &str) -> String {
    let archive = ibis_formats::zip::Archive::new(zip).unwrap();
    String::from_utf8(archive.read(name).unwrap().unwrap()).unwrap()
}

/// The first slide's (or sheet's) first shape with a box and the first picture made translucent: fill 50 %, outline 30 %,
/// picture 40 % transparent. Their indexes.
fn make_translucent(p: &mut Presentation, slide: usize) -> (usize, Option<usize>) {
    let shapes = &mut p.slides[slide].shapes;
    let boxed = shapes.iter().position(|s| matches!(s.kind, ShapeKind::Auto(_))).expect("a shape");
    if let ShapeKind::Auto(a) = &mut shapes[boxed].kind {
        a.fill = Fill::Solid(Color { rgb: Rgb(0xC00000), alpha: Alpha::from_ooxml(50_000), theme: None });
        a.stroke = Some(Stroke::solid(Color { rgb: Rgb(0x1F4E79), alpha: Alpha::from_ooxml(70_000), theme: None }, 25_400));
    }
    let picture = shapes.iter().position(|s| matches!(s.kind, ShapeKind::Picture(_)));
    if let Some(i) = picture {
        if let ShapeKind::Picture(pic) = &mut shapes[i].kind {
            pic.effects.opacity = Some(60_000);
        }
    }
    (boxed, picture)
}

fn check_back(p: &Presentation, slide: usize, what: &str) {
    let shapes = &p.slides[slide].shapes;
    let translucent = shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Auto(a) => match &a.fill {
            Fill::Solid(c) if c.rgb == Rgb(0xC00000) => Some((c.alpha, a.stroke.as_ref().map(|st| st.color.alpha))),
            _ => None,
        },
        _ => None,
    });
    assert_eq!(translucent, Some((Alpha::from_ooxml(50_000), Some(Alpha::from_ooxml(70_000)))), "{what}: the fill at 50 % and the outline at 30 % read back");
}

fn picture_opacity(p: &Presentation, slide: usize) -> Option<Option<i32>> {
    p.slides[slide].shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Picture(pic) => Some(pic.effects.opacity),
        _ => None,
    })
}

#[test]
fn t20_odp() {
    let Some(mut p) = read("pptx-picture-color-effects.pptx") else { return };
    let slide = p.slides.iter().position(|s| s.shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Picture(_)))).expect("a picture");
    if !p.slides[slide].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Auto(_))) {
        let mut boxed = p.slides[slide].shapes[0].clone();
        boxed.kind = ShapeKind::Auto(ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::None, None));
        boxed.id = ibis_doc_model::ShapeId(9_999);
        p.slides[slide].shapes.push(boxed);
    }
    make_translucent(&mut p, slide);
    let odp = ibis_odf::write_odp(&p).unwrap();
    let content = part(&odp, "content.xml");
    assert!(content.contains(r#"draw:opacity="50%""#), "the fill's opacity");
    assert!(content.contains(r#"svg:stroke-opacity="70%""#), "the outline's opacity");
    assert!(content.contains(r#"draw:image-opacity="60%""#), "the picture's opacity");
    let back = ibis_odf::read(&odp).unwrap();
    check_back(&back, slide, "odp");
    assert_eq!(picture_opacity(&back, slide), Some(Some(60_000)), "odp: the picture at 40 % reads back");
}

#[test]
fn t20_ods() {
    let Some(mut p) = read("xlsx-menu-states.xlsx") else { return };
    make_translucent(&mut p, 0);
    let ods = ibis_odf::write_ods(&p).unwrap();
    let content = part(&ods, "content.xml");
    assert!(content.contains(r#"draw:opacity="50%""#), "the fill's opacity");
    assert!(content.contains(r#"svg:stroke-opacity="70%""#), "the outline's opacity");
    let back = ibis_odf::read(&ods).unwrap();
    check_back(&back, 0, "ods");
    // A workbook with a picture (test/editing has no xlsx-png-picture.xlsx: reading a missing file first stops the test under IBIS_REQUIRE_FIXTURES).
    let Some(mut p) = read("xlsx-emf-picture.xlsx") else { return };
    let sheet = p.slides.iter().position(|s| s.shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Picture(_)))).expect("a picture");
    for s in &mut p.slides[sheet].shapes {
        if let ShapeKind::Picture(pic) = &mut s.kind {
            pic.effects.opacity = Some(60_000);
        }
    }
    let ods = ibis_odf::write_ods(&p).unwrap();
    assert!(part(&ods, "content.xml").contains(r#"draw:image-opacity="60%""#), "the picture's opacity");
    let back = ibis_odf::read(&ods).unwrap();
    assert_eq!(picture_opacity(&back, sheet), Some(Some(60_000)), "ods: the picture at 40 % reads back");
}

#[test]
fn t20_odt_picture() {
    let Some(mut p) = read("picture-only-line.docx") else { return };
    let doc = std::sync::Arc::make_mut(p.flow.as_mut().expect("a document"));
    let mut found = false;
    for b in &mut doc.body {
        if let Block::Paragraph(para) = b {
            for r in &mut para.runs {
                if let FlowRunKind::Picture { look, .. } = &mut r.kind {
                    look.effects.opacity = Some(60_000);
                    found = true;
                }
            }
        }
    }
    assert!(found, "the document has a picture");
    let odt = ibis_odf::export_docx_to_odt(&p).unwrap();
    assert!(part(&odt, "content.xml").contains(r#"draw:image-opacity="60%""#), "the picture's opacity");
    let back = ibis_odf::read(&odt).unwrap();
    let opacity = back.flow.as_ref().unwrap().body.iter().find_map(|b| match b {
        Block::Paragraph(para) => para.runs.iter().find_map(|r| match &r.kind {
            FlowRunKind::Picture { look, .. } => Some(look.effects.opacity),
            _ => None,
        }),
        _ => None,
    });
    assert_eq!(opacity, Some(Some(60_000)), "odt: the picture at 40 % reads back");
}

/// T20 with Q3: a gradient whose stops have their own transparency: ODF's transparency gradient (`draw:opacity`, ODF 1.3 16.40.21,
/// named by the fill's `draw:opacity-name`) from the first stop's to the last stop's, read back at the same alphas.
#[test]
fn t20_odp_gradient_stops() {
    let Some(mut p) = read("pptx-picture-color-effects.pptx") else { return };
    let mut boxed = p.slides[0].shapes[0].clone();
    boxed.id = ibis_doc_model::ShapeId(9_998);
    let stops = vec![
        ibis_doc_model::GradientStop { position: 0, color: Color { rgb: Rgb(0xC00000), alpha: Alpha::OPAQUE, theme: None } },
        ibis_doc_model::GradientStop { position: 100_000, color: Color { rgb: Rgb(0x0070C0), alpha: Alpha::from_ooxml(40_000), theme: None } },
    ];
    boxed.kind = ShapeKind::Auto(ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, Fill::Linear { angle: 0, scaled: false, stops }, None));
    p.slides[0].shapes.push(boxed);
    let odp = ibis_odf::write_odp(&p).unwrap();
    let all = part(&odp, "content.xml") + &part(&odp, "styles.xml");
    assert!(all.contains("draw:opacity-name="), "the fill names its transparency gradient");
    assert!(all.contains(r#"draw:start="100%""#) && all.contains(r#"draw:end="40%""#), "the transparency gradient from 0 % to 60 %");
    let back = ibis_odf::read(&odp).unwrap();
    let alphas = back.slides[0].shapes.iter().find_map(|s| match &s.kind {
        ShapeKind::Auto(a) => match &a.fill {
            Fill::Linear { stops, .. } if stops.first().is_some_and(|s| s.color.rgb == Rgb(0xC00000)) => Some(stops.iter().map(|s| s.color.alpha).collect::<Vec<_>>()),
            _ => None,
        },
        _ => None,
    });
    assert_eq!(alphas, Some(vec![Alpha::OPAQUE, Alpha::from_ooxml(40_000)]), "the stops' transparency read back");
}
