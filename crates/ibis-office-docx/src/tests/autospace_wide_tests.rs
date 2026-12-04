// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #304 (design: `tasks/doc/test-design/issue-304.md`): the quarter em between Japanese text and Latin letters (`autoSpaceDE`) is put beside the characters Word puts it
//! beside, for 62 characters of `test/editing/autospace-wide.docx` (each between kana, or between Latin letters; Yu Gothic 10.5 pt, left aligned, compatibility mode 15). The expectations are
//! Word's (Windows, Microsoft 365: the issue's table, and the PDF of the same file made by Word's COM, `scripts/corpus/office_truth_win.ps1`), T1 to T5 of the design.

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue304_t1_latin_side_letters_get_the_quarter_em", t1_latin_side as fn()),
        ("docx::issue304_t2_japanese_side_characters_match_word", t2_japanese_side),
        ("docx::issue304_t6_t7_the_quarter_em_follows_the_size_and_autospace_off", t6_t7_size_and_off),
    ]
}

/// The characters between kana that Word spaces (the quarter em before and after).
const LATIN_SPACED: &str = "ªºÀÆÐØßÿĀĲſƀǍɐəΆΑωЁБяђℓÅℏµǅ";
/// The characters between kana that Word does not space.
const LATIN_NOT: &str = "ʰ×÷¡¿";
/// The characters between Latin letters that Word spaces.
const JAPANESE_SPACED: &str = "〳〴〵㌃㍿𠮷ｧｱｶﾝﾞﾟヶヵ漢ｰ";
/// The characters between Latin letters that Word does not space.
const JAPANESE_NOT: &str = "ゝゞヽヾ゛゜ー㐂々〆〇〃㊤・";

/// Each character of the pages' text in the order of the text: (character, x of its left edge, the advance of its glyph, the size of its text).
fn characters(s: &mut Scenario) -> Vec<(char, f32, f32, f32)> {
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut chars = Vec::new();
        for page in &pages.pages {
            for it in &page.items {
                if let Item::Text { x, text, offsets, font, size, .. } = it {
                    let units: Vec<char> = text.chars().collect();
                    // (`offsets` is one for each character of the text.)
                    for (k, c) in units.iter().enumerate() {
                        chars.push((*c, x + offsets[k], e.resources.text_width(&c.to_string(), font, *size), *size));
                    }
                }
            }
        }
        chars
    })
}

/// The room around `x` that is not the glyphs' own, in each place `x` is between `around` and `around` (the distance from the left edge of the one before to that of the one after,
/// less their glyphs' advances): the two quarter ems if the spaces are there, 0 if not.
fn rooms(chars: &[(char, f32, f32, f32)], x: char, around: char) -> Vec<(f32, f32)> {
    (1..chars.len() - 1)
        .filter(|&i| chars[i].0 == x && chars[i - 1].0 == around && chars[i + 1].0 == around)
        .map(|i| (chars[i].3, chars[i + 1].1 - chars[i - 1].1 - chars[i - 1].2 - chars[i].2))
        .collect()
}

fn check(chars: &[(char, f32, f32, f32)], set: &str, around: char, spaced: bool, failures: &mut Vec<String>) {
    for x in set.chars() {
        let places = rooms(chars, x, around);
        if places.is_empty() {
            failures.push(format!("{x} (U+{:04X}): not found between {around}", x as u32));
            continue;
        }
        for (size, room) in places {
            // Two quarter ems if Word spaces it, and none if not (0.25 pt of tolerance, the design's R7).
            let want = if spaced { size / 2.0 } else { 0.0 };
            if (room - want).abs() > 0.25 {
                failures.push(format!("{x} (U+{:04X}) between {around}: the room is {room:.2} pt, Word's {want:.2} pt ({})", x as u32, if spaced { "spaced" } else { "not spaced" }));
            }
        }
    }
}

/// T1: the 32 characters between kana (the Latin side), the room beside them as Word's.
fn t1_latin_side() {
    let mut s = Scenario::open("test/editing/autospace-wide.docx");
    let chars = characters(&mut s);
    let mut failures = Vec::new();
    check(&chars, LATIN_SPACED, 'か', true, &mut failures);
    check(&chars, LATIN_NOT, 'か', false, &mut failures);
    assert!(failures.is_empty(), "{} of the Latin side differ from Word:\n{}", failures.len(), failures.join("\n"));
}

/// T2: the 30 characters between Latin letters (the Japanese side), the room beside them as Word's.
fn t2_japanese_side() {
    let mut s = Scenario::open("test/editing/autospace-wide.docx");
    let chars = characters(&mut s);
    let mut failures = Vec::new();
    check(&chars, JAPANESE_SPACED, 'n', true, &mut failures);
    check(&chars, JAPANESE_NOT, 'n', false, &mut failures);
    assert!(failures.is_empty(), "{} of the Japanese side differ from Word:\n{}", failures.len(), failures.join("\n"));
}

/// T6 and T7: `test/editing/autospace-sizes.docx` has `かAかXかnか` in Yu Gothic, MS Mincho and MS Gothic at 8, 10.5, 16 and 28 pt (12 paragraphs, `autoSpaceDE` on) and in two more with
/// `autoSpaceDE` off (Yu Gothic 10.5, MS Mincho 16). Word's PDF of the file (Windows, Microsoft 365 16.0.20625): each gap beside a Latin letter is wider than the glyph by a quarter of
/// the size, in every font and size (8 pt: 2.0, 10.5: 2.63, 16: 4.0, 28: 6.94 to 7.0 pt), and by nothing when it is off (10.56 = the 10.5 pt kana's advance).
fn t6_t7_size_and_off() {
    let mut s = Scenario::open("test/editing/autospace-sizes.docx");
    let chars = characters(&mut s);
    assert_eq!(chars.len(), 14 * 7, "fourteen paragraphs of seven characters");
    let mut failures = Vec::new();
    for p in 0..14 {
        let row = &chars[p * 7..p * 7 + 7];
        let on = p < 12;
        for i in [1usize, 3, 5] {
            let size = row[i].3;
            let want = if on { size / 4.0 } else { 0.0 };
            let before = row[i].1 - row[i - 1].1 - row[i - 1].2;
            let after = row[i + 1].1 - row[i].1 - row[i].2;
            for (side, got) in [("before", before), ("after", after)] {
                if (got - want).abs() > 0.25 {
                    failures.push(format!("paragraph {p} {} {size} pt, {side} {}: the room is {got:.2} pt, Word's {want:.2} pt", row[i - 1].0, row[i].0));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} gaps differ from Word:
{}", failures.len(), failures.join("
"));
}
