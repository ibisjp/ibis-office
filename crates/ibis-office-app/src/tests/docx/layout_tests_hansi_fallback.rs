// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #188, the typeface a symbol that the `hAnsi` typeface lacks is drawn in depends on the `hAnsi` typeface: ⁕ ⁊ in Times New Roman for ＭＳ 明朝, ＭＳ Ｐ明朝, 游明朝,
//! in Segoe UI Symbol for メイリオ, Calibri and Century (Word 365 on this PC, 2026-11-27, `test/editing/hansi-fallback-symbols.docx`: 7 `hAnsi` typefaces × `あ⁕い`,
//! `あ⁊い`, `あ►い`, `あ↕い` at 20 pt). The distance from あ to い (pt) against Word's PDF. They need the typefaces (Windows only).

use crate::docx::flow_layout::Item;

/// Per `hAnsi` typeface (ＭＳ 明朝, ＭＳ Ｐ明朝, 游明朝, メイリオ, Calibri, Century, Times New Roman), the distance (pt) from the symbol to い in `あ⁕い`, `あ⁊い`, `あ►い`, `あ↕い` in Word:
/// the symbol's advance in the typeface Word draws it in.
const WORD: [[f32; 4]; 7] = [
    [10.104, 9.864, 10.104, 10.104],
    [10.104, 9.864, 8.904, 7.224],
    [10.104, 9.864, 19.824, 10.104],
    [13.704, 10.104, 17.304, 9.504],
    [13.704, 10.104, 12.024, 15.624],
    [13.704, 10.104, 19.824, 10.104],
    [10.104, 9.864, 19.824, 10.104],
];

#[test]
fn a_symbol_the_h_ansi_typeface_lacks_is_drawn_in_the_typeface_of_the_h_ansi_family_as_word() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let path = ibis_doc_model::test_fixture::require("editing/hansi-fallback-symbols.docx");
    let mut presentation = ibis_formats::read(&std::fs::read(path).expect("the file")).expect("a document");
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let resources = cx.update(|app| {
        let mut resources = crate::render::shape_view::Resources::new(&presentation, app);
        resources.print = true;
        resources.exact = true;
        resources.preload.wait_all();
        resources
    });
    crate::docx::flow_layout::update_fields_on_open(&mut presentation, &resources);
    let pages = crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources);
    let (mut a, mut i) = (Vec::new(), Vec::new());
    for item in pages.pages.iter().flat_map(|p| p.items.iter()) {
        let mut put = |x: f32, c: char| {
            if matches!(c, '\u{2055}' | '\u{204a}' | '\u{25ba}' | '\u{2195}') { a.push(x) } else if c == 'い' { i.push(x) }
        };
        match item {
            Item::Text { x, text, offsets, .. } => text.chars().zip(offsets.iter()).for_each(|(c, dx)| put(x + dx, c)),
            Item::Turned { x, text, .. } | Item::Scaled { x, text, .. } => text.chars().for_each(|c| put(*x, c)),
            _ => {}
        }
    }
    assert_eq!((a.len(), i.len()), (28, 28), "{a:?} {i:?}");
    let mut bad = Vec::new();
    for (k, word) in WORD.iter().flatten().enumerate() {
        let got = i[k] - a[k];
        if (got - word).abs() > 0.25 {
            bad.push(format!("typeface {} text {}: {got:.3} against Word {word}", k / 4, k % 4));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// GitHub issue #188 D1b: an upright character drawn in a typeface the run did not ask for (⁋ ⁕ ⁜ in Times New Roman for ＭＳ 明朝, in Segoe UI Symbol for Calibri) takes that
/// typeface's `sTypoAscender - sTypoDescender` down a column (0.909 and 0.938 em, not an em) and stands by its `sTypoAscender`; a † ⁄ in Calibri's glyphs keeps the em but stands by
/// Calibri's ascender. Word 365 on this PC (2026-12-02, `test/editing/vertical-symbol-advance-{mincho,calibri}.docx/.pdf`, `あ<c>あ` in columns, 10.5 pt, vertical): the symbol's
/// distance below the あ before it and the distance between the two あ (pt), by their PDF origins.
#[test]
fn an_upright_symbol_of_a_fallback_typeface_takes_its_typographic_advance_and_ascender_as_word() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    // (file, character, distance from the あ before to the symbol, distance between the two あ)
    const WORD: [(&str, char, f32, f32); 8] = [
        ("mincho", '\u{204b}', 8.76, 20.16),
        ("mincho", '\u{2055}', 8.76, 20.16),
        ("mincho", '\u{205c}', 8.76, 20.16),
        ("mincho", '\u{2044}', 10.56, 21.12),
        ("calibri", '\u{2055}', 9.12, 20.40),
        ("calibri", '\u{204b}', 9.12, 20.40),
        ("calibri", '\u{2020}', 9.36, 21.12),
        ("calibri", '\u{2044}', 9.36, 21.12),
    ];
    let mut bad = Vec::new();
    for file in ["mincho", "calibri"] {
        let path = ibis_doc_model::test_fixture::require(&format!("editing/vertical-symbol-advance-{file}.docx"));
        let mut presentation = ibis_formats::read(&std::fs::read(path).expect("the file")).expect("a document");
        let (_platform, mut cx) = crate::export::headless_app();
        cx.allow_parking();
        let resources = cx.update(|app| {
            let mut resources = crate::render::shape_view::Resources::new(&presentation, app);
            resources.print = true;
            resources.exact = true;
            resources.preload.wait_all();
            resources
        });
        crate::docx::flow_layout::update_fields_on_open(&mut presentation, &resources);
        let pages = crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources);
        let mut chars: Vec<(char, f32, f32)> = Vec::new();
        for item in pages.pages.iter().flat_map(|p| p.items.iter()) {
            if let Item::Text { x, y, text, offsets, .. } = item {
                chars.extend(text.chars().zip(offsets.iter()).map(|(c, dx)| (c, x + dx, *y)));
            }
        }
        for (_, c, from_before, between) in WORD.iter().filter(|w| w.0 == file) {
            let Some(s) = chars.iter().find(|g| g.0 == *c) else {
                bad.push(format!("{file} {c}: not drawn"));
                continue;
            };
            let kana: Vec<&(char, f32, f32)> = chars.iter().filter(|g| g.0 == 'あ' && (g.1 - s.1).abs() < 8.0).collect();
            let before = kana.iter().filter(|g| g.2 < s.2).max_by(|a, b| a.2.total_cmp(&b.2));
            let after = kana.iter().filter(|g| g.2 > s.2).min_by(|a, b| a.2.total_cmp(&b.2));
            let (Some(before), Some(after)) = (before, after) else {
                bad.push(format!("{file} {c}: no あ around it"));
                continue;
            };
            if ((s.2 - before.2) - from_before).abs() > 0.25 || ((after.2 - before.2) - between).abs() > 0.25 {
                bad.push(format!("{file} {c:?}: {:.2} below the あ, あ to あ {:.2}; Word {from_before} and {between}", s.2 - before.2, after.2 - before.2));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
