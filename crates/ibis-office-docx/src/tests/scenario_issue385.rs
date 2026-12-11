// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #385 (design: `tasks/doc/test-design/issue-385.md`): a bullet of Symbol U+F0B7 was drawn as a box on macOS, whose Symbol.ttf
//! has no (3,0) table: the typeface was taken because it is installed. A bullet of a symbol typeface is drawn in it only where it has the
//! glyph; else the character that stands in for it (•). The test document: `scripts/test-data/make-issue385.py`.
//!
//! What each test expects depends on what this system's typeface has (`Resources::symbol_bullet`, the one question; T1 tests both
//! answers): Windows' Symbol has U+F0B7 (T5), macOS's has not (T3), a Linux or the browser has no Symbol (T4) unless one is added.

use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_office_render::symbol_glyph::SymbolBullet;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue385_t3_symbol_without_the_glyph_draws_the_stand_in", t3 as fn()),
        ("docx::issue385_t4_no_symbol_draws_the_stand_in", t4),
        ("docx::issue385_t5_windows_symbol_keeps_its_own_glyph", t5),
        ("docx::issue385_t6_other_levels_are_unchanged", t6),
        ("docx::issue385_t7_text_starts_where_word_starts_it", t7),
        ("docx::issue385_t8_bullet_in_a_text_box", t8),
        ("docx::issue385_t16_zoom_and_dark", t16),
    ]
}

const DOC: &str = "test/editing/issue385-bullets.docx";
const TEST_FONT: &str = "test/editing/fonts/symbol-without-f0b7.ttf";

/// The characters drawn on the pages (each a text item: its first character, the family it is drawn in, its x and the x of the text after it on
/// the line), in order.
fn drawn(s: &mut Scenario) -> Vec<(String, String, f32)> {
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    pages
        .pages
        .iter()
        .flat_map(|p| p.items.iter().chain(p.shape_texts.values().flat_map(|items| items.iter())))
        .filter_map(|i| match i {
            super::flow_layout::Item::Text { x, text, font, .. } | super::flow_layout::Item::Scaled { x, text, font, .. } => Some((text.to_string(), font.family.to_string(), *x)),
            _ => None,
        })
        .collect()
}

fn answer(s: &mut Scenario, face: &str, code: char) -> SymbolBullet {
    s.with(|e, _| e.resources.symbol_bullet(face, code))
}

/// The bullet drawn before the text `text` (the last text item before the one that starts it) and the x of the text.
fn bullet_before<'a>(items: &'a [(String, String, f32)], text: &str) -> (&'a (String, String, f32), f32) {
    let at = items.iter().position(|(t, _, _)| t.starts_with(text)).unwrap_or_else(|| panic!("{text:?} is drawn: {items:?}"));
    let bullet = items[..at].iter().rev().find(|(t, _, _)| !t.trim().is_empty()).expect("a bullet before it");
    (bullet, items[at].2)
}

/// The first level's bullet is drawn as `answer` says: the glyph in Symbol, or • (never U+F0B7 in a typeface that has no glyph for it).
fn check_first_level(s: &mut Scenario, what: &str) {
    let items = drawn(s);
    let (bullet, _) = bullet_before(&items, "first level");
    match answer(s, "Symbol", '\u{f0b7}') {
        SymbolBullet::Own(c) => {
            assert_eq!(bullet.0, c.to_string(), "{what}: Symbol's own glyph");
            assert_eq!(bullet.1, "Symbol", "{what}: in Symbol");
        }
        SymbolBullet::StandIn(c) => {
            assert_eq!(c, '•');
            assert_eq!(bullet.0, "•", "{what}: the stand-in, not U+F0B7 (a box)");
            assert_ne!(bullet.1, "Symbol", "{what}: not in the Symbol that has no glyph for it");
        }
    }
    assert!(!items.iter().any(|(t, f, _)| t.contains('\u{f0b7}') && f != "Symbol"), "{what}: no U+F0B7 in another typeface");
}

/// T3: where the Symbol here has no U+F0B7 (macOS's; elsewhere the test's typeface named Symbol is added where none is installed), the
/// bullet is •. Windows' Symbol has the glyph: there the test is skipped (T5 tests it).
fn t3() {
    let mut s = Scenario::open(DOC);
    let installed = s.with(|e, _| e.resources.has_typeface("Symbol"));
    if !installed {
        let font = std::fs::read(crate::shell::scenario::repo_root().join(TEST_FONT)).expect("the test's typeface");
        assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
        assert!(s.with(|e, _| e.resources.has_typeface("Symbol")), "the test's Symbol is installed now");
    }
    if matches!(answer(&mut s, "Symbol", '\u{f0b7}'), SymbolBullet::Own(_)) {
        eprintln!("skipped: this system's Symbol has U+F0B7 (Windows; T5)");
        return;
    }
    // The typeface is here, the glyph is not.
    assert!(s.with(|e, _| e.resources.has_typeface("Symbol")));
    check_first_level(&mut s, "Symbol without the glyph");
}

/// T4: without a Symbol, the bullet is •.
fn t4() {
    let mut s = Scenario::open(DOC);
    if s.with(|e, _| e.resources.has_typeface("Symbol")) {
        eprintln!("skipped: this system has a Symbol (T3, T5)");
        return;
    }
    assert_eq!(answer(&mut s, "Symbol", '\u{f0b7}'), SymbolBullet::StandIn('•'));
    check_first_level(&mut s, "no Symbol");
}

/// T5: Windows' Symbol has U+F0B7: its own glyph is drawn, as before.
fn t5() {
    if !cfg!(windows) {
        eprintln!("skipped: Windows only");
        return;
    }
    let mut s = Scenario::open(DOC);
    assert_eq!(answer(&mut s, "Symbol", '\u{f0b7}'), SymbolBullet::Own('\u{f0b7}'), "Windows' Symbol has U+F0B7");
    check_first_level(&mut s, "Windows");
}

/// T6: the second level (Courier New "o") is not a symbol typeface's bullet; the third (Wingdings U+F0A7) is drawn as the one question says.
fn t6() {
    let mut s = Scenario::open(DOC);
    let items = drawn(&mut s);
    let (second, _) = bullet_before(&items, "second level");
    assert_eq!(second.0, "o", "the second level's bullet");
    let (third, _) = bullet_before(&items, "third level");
    match answer(&mut s, "Wingdings", '\u{f0a7}') {
        SymbolBullet::Own(c) => assert_eq!((third.0.as_str(), third.1.as_str()), (c.to_string().as_str(), "Wingdings"), "Wingdings' own glyph"),
        SymbolBullet::StandIn(c) => {
            assert_eq!(c, '▪');
            assert_eq!(third.0, "▪", "the stand-in of Wingdings U+F0A7");
        }
    }
}

/// T7: each level's text starts at its left indent (the tab after the bullet goes to the hanging indent's end, as Word's does when the bullet
/// is narrower than the hanging indent: 18 pt here), and the bullet is in the hanging indent; with the typeface's glyph or the stand-in alike.
fn t7() {
    let mut s = Scenario::open(DOC);
    let items = drawn(&mut s);
    // The margin is 72 pt; the left indents 36, 72 and 108 pt, the hanging indent 18 pt.
    for (text, left) in [("first level", 36.0), ("second level", 72.0), ("third level", 108.0)] {
        let (bullet, x) = bullet_before(&items, text);
        assert!((x - (72.0 + left)).abs() < 0.5, "{text} starts at the left indent: {x} against {}", 72.0 + left);
        assert!(bullet.2 >= 72.0 + left - 18.0 - 0.5 && bullet.2 < x, "{text}'s bullet is in the hanging indent: {}", bullet.2);
    }
}

/// T8: the bullet of a list in a text box asks the same question.
fn t8() {
    // The lines laid out once are kept and not laid out again: the record starts before the document is opened.
    crate::shell::scenario::forget_drawn_texts();
    let mut s = Scenario::open(DOC);
    let items = drawn(&mut s);
    if !items.iter().any(|(t, _, _)| t.starts_with("in a text box")) {
        // The text box is drawn as a shape (not laid out with the page's items): what the shape draws is what the screen lays out.
        s.screenshot("t8");
        let texts = crate::shell::scenario::drawn_texts();
        assert!(texts.iter().any(|t| t.contains("in a text box")), "the text box's text is drawn: {texts:?}");
        let want = match answer(&mut s, "Symbol", '\u{f0b7}') {
            SymbolBullet::Own(c) => c,
            SymbolBullet::StandIn(c) => c,
        };
        assert!(texts.iter().any(|t| t.contains(want)), "the text box's bullet {want:?} is drawn: {texts:?}");
        if want != '\u{f0b7}' {
            assert!(!texts.iter().any(|t| t.contains('\u{f0b7}')), "no U+F0B7 where Symbol has no glyph for it");
        }
        return;
    }
    let (bullet, _) = bullet_before(&items, "in a text box");
    match answer(&mut s, "Symbol", '\u{f0b7}') {
        SymbolBullet::Own(c) => assert_eq!(bullet.0, c.to_string()),
        SymbolBullet::StandIn(c) => assert_eq!(bullet.0, c.to_string()),
    }
}

/// T16: at 50, 100 and 200 % and on the dark page the bullet is the same character (the layout does not depend on them).
fn t16() {
    let mut s = Scenario::open(DOC);
    let first = bullet_before(&drawn(&mut s), "first level").0.0.clone();
    for zoom in [0.5, 1.0, 2.0] {
        s.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
        assert_eq!(bullet_before(&drawn(&mut s), "first level").0.0, first, "at {zoom}");
        s.screenshot(&format!("t16-{}", (zoom * 100.0) as u32));
    }
    s.update(|e, _, cx| e.toggle_dark_page(cx));
    s.settle();
    assert_eq!(bullet_before(&drawn(&mut s), "first level").0.0, first, "on the dark page");
    s.screenshot("t16-dark");
}
