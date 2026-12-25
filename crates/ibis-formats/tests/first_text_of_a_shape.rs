// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Text typed for the first time in a shape of a slide or a sheet whose file gives it no place for text (no `txBody`, as other programs write and as the files of K0456 are): the save was refused on a
//! slide ("changes of the kind of a shape... cannot be saved yet") when the shape was typed in.

use ibis_doc_model::{Command, Document, ShapeKind, TextAlign, TextBody};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

#[test]
fn the_first_text_of_a_shape_is_saved() {
    for (kind, part, prefix) in [("pptx", "ppt/slides/slide1.xml", "p"), ("xlsx", "xl/drawings/drawing1.xml", "xdr")] {
        let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0456/shapes.{kind}"))).unwrap();
        let opened = ibis_formats::open(bytes).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        let slide = document.presentation().slides[0].id;
        let ids: Vec<_> = document.presentation().slides[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Auto(_))).map(|s| s.id).collect();
        assert!(ids.len() >= 7, "{kind}: setup: {:?}", document.presentation().slides[0].shapes);
        // What the screen does: an empty body, then the letters in it (`give_text_body`).
        for (i, &shape) in ids.iter().enumerate() {
            let old = document.presentation().slides[0].shape(shape).unwrap().clone();
            assert!(old.text_body().is_none(), "{kind}: setup");
            let ShapeKind::Auto(mut auto) = old.kind else { panic!("a shape") };
            let mut body = TextBody::in_a_shape();
            body.splice(0, 0, &format!("text {i}\nsecond"));
            body.paragraphs[1].align = Some(TextAlign::Right);
            auto.text = Some(body);
            document.execute(vec![Command::SetShapeKind { slide, shape, kind: Box::new(ShapeKind::Auto(auto)) }]).unwrap();
        }
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap_or_else(|e| panic!("{kind}: refused: {e:?}"));
        let read = ibis_formats::open(saved.clone()).unwrap();
        let kept = read.presentation.slides[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Auto(_)));
        assert_eq!(kept.clone().count(), ids.len(), "{kind}");
        for (i, shape) in kept.enumerate() {
            let body = shape.text_body().unwrap_or_else(|| panic!("{kind}: shape {i} has its text"));
            assert_eq!(body.text(), format!("text {i}\nsecond"), "{kind}");
            assert_eq!(body.paragraphs.iter().map(|p| p.align.unwrap_or(body.style.align)).collect::<Vec<_>>(), [TextAlign::Center, TextAlign::Right], "{kind}");
        }
        // After the shape's look, once.
        let xml = String::from_utf8(Package::open(saved).unwrap().read(part).unwrap().to_vec()).unwrap();
        for shape in xml.split(&format!("<{prefix}:sp>")).skip(1).chain(xml.split(&format!("<{prefix}:sp ")).skip(1)) {
            let shape = shape.split(&format!("</{prefix}:sp>")).next().unwrap();
            let (look, text) = (shape.find(&format!("</{prefix}:spPr>")).unwrap(), shape.find(&format!("<{prefix}:txBody>")).unwrap());
            assert!(look < text && shape.matches("txBody>").count() == 2, "{kind}: {shape}");
        }
        // The text taken out again: the shape is one with no text.
        let mut without = Document::new(read.presentation.clone());
        let first = |p: &ibis_doc_model::Presentation| p.slides[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Auto(_))).unwrap().clone();
        let shape = first(without.presentation());
        let ShapeKind::Auto(mut auto) = shape.kind else { panic!("a shape") };
        auto.text = None;
        let slide = without.presentation().slides[0].id;
        without.execute(vec![Command::SetShapeKind { slide, shape: shape.id, kind: Box::new(ShapeKind::Auto(auto)) }]).unwrap();
        let saved = read.source.save(without.presentation(), SaveOptions::default()).unwrap();
        assert!(first(&ibis_formats::read(&saved).unwrap()).text_body().is_none(), "{kind}");
    }
}
