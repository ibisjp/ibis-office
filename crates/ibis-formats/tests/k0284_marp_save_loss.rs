// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0284: what saving a Marp deck as its Markdown would lose (`marp::loss::losses`). An edit the Markdown can say (a text typed, a theme chosen) is
//! no loss; one it cannot (a title moved or centred, a shape added, a slide's background) is listed for the slide it is on.

use ibis_doc_model::marp::MarpRole;
use ibis_doc_model::text::TextAlign;
use ibis_doc_model::{Fill, Presentation, Rgb, Shape, ShapeKind};
use ibis_formats::markdown::open_markdown_file;
use ibis_formats::marp::loss::{losses, Loss, LossKind};

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404")
}

fn deck(name: &str) -> Presentation {
    let data = std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let opened = open_markdown_file(data, Some(&dir())).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(opened.presentation.marp.is_some(), "{name} opens as a Marp deck");
    opened.presentation
}

/// The index on slide `slide` (0-based) of its shape of `role`.
fn shape_of(p: &Presentation, slide: usize, role: MarpRole) -> usize {
    let s = &p.slides[slide];
    let origin = p.marp.as_ref().unwrap();
    let roles = &origin.slides.iter().find(|o| o.id == s.id).unwrap().roles;
    s.shapes.iter().position(|sh| roles.iter().any(|(id, r)| *id == sh.id && *r == role)).unwrap_or_else(|| panic!("slide {} has a {role:?}", slide + 1))
}

fn body_mut(shape: &mut Shape) -> &mut ibis_doc_model::text::TextBody {
    match &mut shape.kind {
        ShapeKind::TextBox(body) => body,
        ShapeKind::Auto(auto) => auto.text.as_mut().expect("a text"),
        other => panic!("not a text: {other:?}"),
    }
}

fn found(p: &Presentation) -> Vec<Loss> {
    losses(p, Some(&dir()))
}

#[test]
fn k0284_u01_a_deck_not_edited_loses_nothing() {
    for name in ["basic.md", "directives.md", "heading-divider.md", "images.md", "overflow.md", "separators.md"] {
        let p = deck(name);
        assert_eq!(found(&p), Vec::new(), "{name}");
    }
}

#[test]
fn k0284_u02_a_text_typed_loses_nothing() {
    let mut p = deck("basic.md");
    let i = shape_of(&p, 0, MarpRole::Title);
    let body = body_mut(&mut p.slides[0].shapes[i]);
    let run = body.paragraphs[0].runs.last_mut().unwrap();
    run.text.push_str("（改）");
    assert_eq!(found(&p), Vec::new());
}

#[test]
fn k0284_u03_a_title_moved_is_a_loss_of_its_slide() {
    let mut p = deck("basic.md");
    let i = shape_of(&p, 2, MarpRole::Title);
    p.slides[2].shapes[i].frame.y += 914_400;
    assert_eq!(found(&p), vec![Loss { slide: 3, kind: LossKind::Position }]);
}

#[test]
fn k0284_u04_a_title_centred_is_a_loss_of_its_slide() {
    let mut p = deck("basic.md");
    let i = shape_of(&p, 2, MarpRole::Title);
    let body = body_mut(&mut p.slides[2].shapes[i]);
    let now = body.paragraphs[0].align;
    body.paragraphs[0].align = Some(if now == Some(TextAlign::Center) { TextAlign::Right } else { TextAlign::Center });
    assert_eq!(found(&p), vec![Loss { slide: 3, kind: LossKind::TextFormat }]);
}

#[test]
fn k0284_u05_a_shape_added_and_a_background_are_losses() {
    let mut p = deck("basic.md");
    let id = ibis_doc_model::ShapeId(900_000);
    let frame = p.slides[1].shapes[0].frame;
    p.slides[1].shapes.push(Shape::text_box(id, frame, "足した図形"));
    p.slides[3].background = Fill::Solid(ibis_doc_model::Color::opaque(Rgb::from_rgb(0x12, 0x34, 0x56)));
    let got = found(&p);
    assert!(got.contains(&Loss { slide: 2, kind: LossKind::Shapes }), "{got:?}");
    assert!(got.contains(&Loss { slide: 4, kind: LossKind::Slide }), "{got:?}");
    assert!(got.iter().all(|l| l.slide == 2 || l.slide == 4), "only the slides edited: {got:?}");
}

#[test]
fn k0284_u06_a_theme_chosen_loses_nothing() {
    let mut p = deck("basic.md");
    let gaia = ibis_formats::marp::themes::theme("gaia").unwrap();
    let fonts = p.theme_fonts.clone();
    p.apply(ibis_doc_model::Command::SetTheme { colors: gaia.colors.clone(), fonts }).unwrap();
    assert_eq!(found(&p), Vec::new());
}

#[test]
fn k0284_u07_a_text_replaced_after_a_latin_character_loses_nothing() {
    let mut p = deck("basic.md");
    let i = shape_of(&p, 1, MarpRole::Title);
    let (slide, shape) = (p.slides[1].id, p.slides[1].shapes[i].id);
    let text = body_mut(&mut p.slides[1].shapes[i]).text();
    let at = text.find("なぜ作ったか").expect("the words");
    let at = text[..at].chars().count();
    p.apply(ibis_doc_model::Command::ReplaceTextRange { slide, shape, at, remove: "なぜ作ったか".chars().count(), insert: "なぜ作ったのか".into() }).unwrap();
    let got = found(&p);
    assert_eq!(got, Vec::new());
}

#[test]
fn k0284_u08_a_text_set_whole_loses_nothing() {
    let mut p = deck("basic.md");
    let i = shape_of(&p, 0, MarpRole::Title);
    let (slide, shape) = (p.slides[0].id, p.slides[0].shapes[i].id);
    p.apply(ibis_doc_model::Command::SetText { slide, shape, text: "架空の新製品の紹介（改）".into() }).unwrap();
    let got = found(&p);
    assert_eq!(got, Vec::new());
}
