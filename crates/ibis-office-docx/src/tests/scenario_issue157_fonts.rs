// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #157 (stage 1): the browser version reads the downloaded fonts behind the first drawing and gives each one to the text system as it
//! comes (`add_fonts_now`). A document laid out before it came is laid out again, not kept from the caches (the widths of its text changed).

use crate::ext::*;
use crate::shell::scenario::Scenario;
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue157_a_document_is_laid_out_again_when_fonts_come_late", laid_out_again),
        ("docx::k0426_a_typeface_looked_for_before_it_came_is_found_after", found_after_it_came),
    ]
}

fn laid_out_again() {
    let mut s = Scenario::open("test/editing/autospace-letters.docx");
    let pages = |s: &mut Scenario| s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let first = pages(&mut s);
    assert!(Arc::ptr_eq(&first, &pages(&mut s)), "laid out once: the same pages while nothing changed");
    // A font arrives (Carlito, as セットアップ's download does): the generation moves and the pages are made again.
    let before = ibis_office_render::shape_view::fonts_generation();
    let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Bold.ttf")).expect("a font file");
    assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
    assert!(ibis_office_render::shape_view::fonts_generation() > before);
    let second = pages(&mut s);
    assert!(!Arc::ptr_eq(&first, &second), "the pages were laid out again for the new fonts");
    assert!(Arc::ptr_eq(&second, &pages(&mut s)), "and once");
}

/// K0426: what a typeface's name was found to be is kept in the open document; "not here" is not kept past the download of that typeface (each kind of answer: drawn, measured, the font made).
fn found_after_it_came() {
    // Carlito under a name no PC has, in its place in the `name` table.
    const NAME: &str = "K0426xy";
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (from, to) = (utf16("Carlito"), utf16(NAME));
    let mut font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).expect("a font file");
    let mut at = 0;
    while let Some(i) = font[at..].windows(from.len()).position(|w| w == from) {
        font[at + i..at + i + to.len()].copy_from_slice(&to);
        at += i + to.len();
    }
    let mut s = Scenario::open("test/editing/autospace-letters.docx");
    let asked = |s: &mut Scenario| {
        s.with(|e, _| {
            let style = ibis_doc_model::TextStyle { font: Some(NAME.into()), ..Default::default() };
            (e.resources.has_typeface(NAME), e.resources.has_typeface_itself(NAME), e.resources.font(&style).family.to_string() == NAME)
        })
    };
    assert_eq!(asked(&mut s), (false, false, false), "not on this PC");
    assert_eq!(asked(&mut s), (false, false, false), "the kept answer");
    // (Asked on a Mac only: `false` elsewhere.)
    let lacked = |s: &mut Scenario| s.with(|e, _| e.resources.mac_word_lacks_itself(NAME));
    assert_eq!(lacked(&mut s), cfg!(target_os = "macos"));
    assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
    assert_eq!(asked(&mut s), (true, true, true), "the open document takes the typeface that came");
    assert!(!lacked(&mut s), "and a Mac has it itself from then on");
}
