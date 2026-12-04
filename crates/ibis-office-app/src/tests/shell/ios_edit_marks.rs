// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The document's editing marks (the blue ↵ of a paragraph's end and a line break, ↓, the tab's →, ¶) are boxes on iOS (the report: the marks look right on a Mac).
//! A Mac's font database finds a font with the character by itself (Apple Symbols, Menlo, STIX); on iOS the database holds only the fonts the app adds
//! (`IOS_SYSTEM_FONTS`: Hiragino Sans, PingFang, SF, Apple Color Emoji) and the bundled UI font, and none of them has ↵ (U+21B5: it is in Apple Symbols, Menlo, STIX, Symbol
//! of the iOS system, checked in the simulator's runtime). The iOS fonts cannot be had on a Mac, so the test is on what can: the list the app adds names a font
//! that has every mark's character (Apple Symbols), and that font's file, where it is (a Mac has it), really has them.
use crate::{ANDROID_SYSTEM_FONTS, IOS_SYSTEM_FONTS};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::ios_edit_marks_the_added_fonts_have_every_editing_mark", marks_covered),
        ("shell::k0058_the_bands_outside_the_safe_area_are_the_colours_of_the_rows_beside_them", edge_colors_of_the_rows),
        ("shell::android_edit_marks_the_added_fonts_have_every_editing_mark", android_marks_covered),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The characters of the editing marks: ↵ and ↓ (a Japanese document's paragraph end and line break), ¶ (the others' paragraph end), → (a tab), the dot of a space.
const MARKS: [char; 5] = ['\u{21b5}', '\u{2193}', '\u{b6}', '\u{2192}', '\u{b7}'];

fn marks_covered() {
    let names: Vec<String> = IOS_SYSTEM_FONTS.iter().map(|n| n.to_string_lossy().into_owned()).collect();
    assert!(names.iter().any(|n| n == "AppleSymbols"), "iOS adds Apple Symbols, the font that has ↵ (U+21B5): {names:?}");
    // Apple Symbols' own file, where this machine has it: it has every mark.
    let path = std::path::Path::new("/System/Library/Fonts/Apple Symbols.ttf");
    if let Ok(data) = std::fs::read(path) {
        let face = ttf_parser::Face::parse(&data, 0).expect("Apple Symbols is a font");
        for c in MARKS {
            assert!(face.glyph_index(c).is_some(), "Apple Symbols has {c:?} (U+{:04X})", c as u32);
        }
    }
}

/// K0058 (iOS): the band above the safe area is the title row's colour and the band below is the colour of the last row: the toolbar's and the menu bar's (the app's), the status bar's (the theme's
/// title bar), the worksheet's formula bar's (the window's background); under the keyboard it is not seen. The function is `shell::safe_area::edge_colors`, the last row is what
/// `BaseEditor::bottom_row_kind` says of the layout.
fn edge_colors_of_the_rows() {
    use crate::shell::safe_area::{BottomRow, edge_colors};
    let (app, background, status) = (0xf8fafd, 0xffffff, 0xeeeeee);
    assert_eq!(edge_colors(true, BottomRow::Status, app, background, status), (app, status), "a document with a status bar last: the band is the status bar's");
    assert_eq!(edge_colors(true, BottomRow::Bars, app, background, status), (app, app), "a narrow window's bars last");
    assert_eq!(edge_colors(true, BottomRow::Plain, app, background, status), (app, background), "the formula bar last");
    assert_eq!(edge_colors(false, BottomRow::Keyboard, app, background, status), (background, app), "no title row: the window's background above");
    // The layout of a narrow touch window with a document: the bars are at the bottom, so they are last; with the keyboard up the keyboard is; the formula bar of a worksheet is after the bars.
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Document);
    s.size(390., 844.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    let kinds = s.with(|e, _| {
        (
            e.bottom_row_kind(true, true, false, false, false),
            e.bottom_row_kind(true, true, false, false, true),
            e.bottom_row_kind(true, false, true, false, true),
            e.bottom_row_kind(false, true, false, false, false),
        )
    });
    assert_eq!(kinds, (BottomRow::Bars, BottomRow::Plain, BottomRow::Keyboard, BottomRow::Status));
}

/// The same on Android (the marks were invisible there too): the fonts the app reads from `/system/fonts` include NotoSansSymbols-Regular-Subsetted.ttf, which holds ↵ ↓ → in
/// Android 11 and in Android 17 (their cmaps were read from the OPPO CPH2099 and the emulator). No Mac has that file, so the test is on the list.
fn android_marks_covered() {
    assert!(
        ANDROID_SYSTEM_FONTS.iter().any(|p| p.ends_with("/NotoSansSymbols-Regular-Subsetted.ttf")),
        "Android adds the symbols font that has ↵ (U+21B5): {ANDROID_SYSTEM_FONTS:?}"
    );
}
