// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use ibis_doc_model::{EmuRect, Shape, ShapeKind};
#[test]
fn office_native_shape_clipboard_retains_geometry_and_text() {
    let opened =
        ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Presentation).unwrap()).unwrap();
    let mut p = opened.presentation;
    let id = p.new_shape_id();
    let shape = Shape::text_box(
        id,
        EmuRect {
            x: 1234,
            y: 5678,
            width: 4000000,
            height: 1000000,
        },
        "Editable native text",
    );
    let bytes = ibis_formats::shape_clipboard::write_gvml(&p, &[shape]).unwrap();
    if let Ok(path) = std::env::var("IBIS_GVML_OUT") {
        std::fs::write(path, &bytes).unwrap();
    }
    let restored = ibis_formats::shape_clipboard::read_gvml(bytes).unwrap();
    let shapes = &restored.presentation.slides[0].shapes;
    assert_eq!(shapes.len(), 1);
    assert_eq!(
        shapes[0].text_body().unwrap().text(),
        "Editable native text"
    );
    assert!(!matches!(shapes[0].kind, ShapeKind::Picture(_)));
    assert_eq!(shapes[0].frame.width, 4000000);
}
#[test]
fn office_native_clipboard_fixture_when_provided() {
    let Ok(path) = std::env::var("IBIS_GVML_FILE") else {
        return;
    };
    let opened = ibis_formats::shape_clipboard::read_gvml(std::fs::read(path).unwrap()).unwrap();
    assert!(!opened.presentation.slides[0].shapes.is_empty());
    assert!(
        opened.presentation.slides[0]
            .shapes
            .iter()
            .any(|s| s.text_body().is_some_and(|t| !t.text().is_empty()))
    );
    assert!(
        opened.presentation.slides[0]
            .shapes
            .iter()
            .all(|s| !matches!(s.kind, ShapeKind::Picture(_)))
    );
}
/// GitHub issue #367 (W4a: Office pastes a slide's group as a group): a group copied is a group of the clipboard (`a:grpSp`) and a group when read back,
/// a group inside it too.
#[test]
fn a_group_copied_is_a_group_read_back() {
    use ibis_doc_model::{GroupMember, ShapeGroup};
    let opened = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Presentation).unwrap()).unwrap();
    let mut p = opened.presentation;
    let shapes: Vec<Shape> = (0..3)
        .map(|i| Shape::text_box(p.new_shape_id(), EmuRect { x: 100_000 * i, y: 200_000 * i, width: 1_000_000, height: 500_000 }, &format!("box {i}")))
        .collect();
    let inner = ShapeGroup::from_shape_ids("5", "inner", &[shapes[1].id, shapes[2].id]);
    let outer = ShapeGroup { children: vec![GroupMember::Shape(shapes[0].id), GroupMember::Group(Box::new(inner))], ..ShapeGroup::from_shape_ids("4", "outer", &[]) };
    let bytes = ibis_formats::shape_clipboard::write_gvml_grouped(&p, &shapes, &[outer]).unwrap();
    let restored = ibis_formats::shape_clipboard::read_gvml(bytes).unwrap();
    let slide = &restored.presentation.slides[0];
    assert_eq!(slide.shapes.len(), 3);
    assert_eq!(slide.groups.len(), 1, "one group: {:?}", slide.groups);
    let g = &slide.groups[0];
    assert_eq!(g.name, "outer");
    assert!(matches!(&g.children[..], [GroupMember::Shape(_), GroupMember::Group(inner)] if inner.children.len() == 2 && inner.name == "inner"), "{g:?}");
    // Not grouped: as before.
    let plain = ibis_formats::shape_clipboard::read_gvml(ibis_formats::shape_clipboard::write_gvml(&p, &shapes).unwrap()).unwrap();
    assert!(plain.presentation.slides[0].groups.is_empty());
}
/// K0132 T33 (2026-12-06): a run in the theme's font (no typeface of its own, `+mn-lt` on the clipboard) is read back with no typeface of its own, so the file pasted
/// in gives it its theme's font (Office's paste, Use Destination Theme), not the clipboard's blank presentation's Aptos written in the run.
#[test]
fn a_theme_font_stays_a_reference_through_the_clipboard() {
    let opened = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Presentation).unwrap()).unwrap();
    let mut p = opened.presentation;
    let id = p.new_shape_id();
    let mut shape = Shape::text_box(id, EmuRect { x: 0, y: 0, width: 4_000_000, height: 1_000_000 }, "ab");
    if let ShapeKind::TextBox(body) = &mut shape.kind {
        for r in body.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
            r.style.font = None;
            r.style.fallback_font = None;
        }
    }
    let bytes = ibis_formats::shape_clipboard::write_gvml(&p, &[shape]).unwrap();
    let restored = ibis_formats::shape_clipboard::read_gvml(bytes).unwrap();
    let body = restored.presentation.slides[0].shapes[0].text_body().unwrap().clone();
    let fonts: Vec<_> = body.paragraphs.iter().flat_map(|p| p.runs.iter().map(|r| (r.text.clone(), r.style.font.clone(), r.style.fallback_font.clone()))).collect();
    assert!(fonts.iter().all(|(_, f, b)| f.is_none() && b.is_none()), "the runs follow the theme of where they are pasted: {fonts:?}");
    assert_eq!((body.style.font.clone(), body.style.fallback_font.clone()), (None, None), "and the body's own style too");
}
