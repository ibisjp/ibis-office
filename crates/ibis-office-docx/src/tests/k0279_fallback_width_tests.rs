// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0279 U1..U5, U8..U9: a character the run's typeface lacks (─ U+2500 and the other box drawing characters in Segoe UI; Thai and Hindi letters in Times
//! New Roman) is drawn in the typeface Word draws it in (the table of `fallback_typeface_in`: ─ in Arial, ┌ in ＭＳ ゴシック; Thai/Hindi in Leelawadee UI /
//! Nirmala UI), and takes that glyph's advance. It was drawn in the text system's fallback and measured at half an em, so ── and Thai/Hindi letters ran into
//! the next character, in a column and in a line (EPUB books whose Latin face is Segoe UI; `k0129-cs-runs.docx`). A character the typeface has keeps its own
//! advance, combining marks keep zero advance, and one no typeface has a glyph for keeps half an em.

use super::flow_layout::Item;
use super::issue380_tests::make;
use crate::shell::scenario::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0279_u1_u3_a_character_the_typeface_lacks_takes_the_fallbacks_advance", a_character_the_typeface_lacks_takes_the_fallbacks_advance),
        ("docx::k0279_u4_u5_characters_the_typeface_has_and_ones_no_typeface_has", characters_the_typeface_has_and_ones_no_typeface_has),
        ("docx::k0279_u3_a_box_drawing_character_carries_the_typeface_before_it", a_box_drawing_character_carries_the_typeface_before_it),
        ("docx::k0279_u8_thai_and_hindi_fallback_letters_take_shaped_advance", thai_and_hindi_fallback_letters_take_shaped_advance),
        ("docx::k0279_u9_combining_marks_stay_zero_and_unassigned_stays_half_em", combining_marks_stay_zero_and_unassigned_stays_half_em),
    ]
}

const SIZE: f32 = 10.5;
const FONTS: &str = r#"<w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:eastAsia="游ゴシック"/>"#;

/// The characters of the first page with where each starts along its line (x in a line, y in a column) and the font it is drawn in.
fn chars_of_styled(text: &str, rpr: &str, vertical: bool, name: &str) -> (Vec<(char, f32)>, Vec<(char, gpui_kit::Font)>, Scenario) {
    let p = format!(r#"<w:p><w:r><w:rPr>{rpr}</w:rPr><w:t>{text}</w:t></w:r></w:p>"#);
    let path = make(name, &p, "");
    if vertical {
        let file = crate::shell::scenario::repo_root().join(&path);
        let mut package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&file).unwrap()).unwrap();
        let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
        package.set_bytes("word/document.xml", xml.replace(r#" w:gutter="0"/>"#, r#" w:gutter="0"/><w:textDirection w:val="tbRl"/>"#).into_bytes());
        std::fs::write(&file, package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
    }
    let mut s = Scenario::open(&path);
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let mut at = Vec::new();
    let mut fonts = Vec::new();
    for item in &pages.pages[0].items {
        let (x, y, t, offsets, font): (f32, f32, &str, Option<&[f32]>, &gpui_kit::Font) = match item {
            Item::Text { x, y, text, offsets, font, .. } => (*x, *y, text.as_ref(), Some(offsets.as_ref()), font),
            Item::Scaled { x, y, text, font, .. } | Item::Turned { x, y, text, font, .. } => (*x, *y, text.as_ref(), None, font),
            _ => continue,
        };
        for (k, c) in t.chars().enumerate() {
            let off = offsets.and_then(|o| o.get(k)).copied().unwrap_or(0.0);
            let along = if vertical { y + off } else { x + off };
            at.push((c, along));
            fonts.push((c, font.clone()));
        }
    }
    (at, fonts, s)
}

fn chars_of(text: &str, vertical: bool, name: &str) -> (Vec<(char, f32)>, Vec<(char, gpui_kit::Font)>, Scenario) {
    chars_of_styled(text, &format!(r#"{FONTS}<w:sz w:val="21"/>"#), vertical, name)
}

/// The advance the text system's shaper gives `c` alone in `font` at `size`: the glyph it is drawn with, in the typeface it falls back to.
fn drawn_advance_at(s: &mut Scenario, font: &gpui_kit::Font, c: char, size: f32) -> f32 {
    s.with(|e, _| {
        let text = c.to_string();
        let run = gpui_kit::TextRun { len: text.len(), font: font.clone(), color: gpui_kit::black(), background_color: None, underline: None, strikethrough: None };
        f32::from(e.resources.window_text_system().shape_line(text.into(), gpui_kit::px(size), &[run], None).width)
    })
}

fn drawn_advance(s: &mut Scenario, font: &gpui_kit::Font, c: char) -> f32 {
    drawn_advance_at(s, font, c, SIZE)
}

fn a_character_the_typeface_lacks_takes_the_fallbacks_advance() {
    // U1 in a column, U2 in a line, U3 the other box drawing characters. Word 365's PDFs (tasks/doc/m98-fallback-isolated.tsv, K0279 rows; w-box2: あ──そ in
    // Segoe UI): ─ in Arial (0.705 em), ┌ ━ in ＭＳ ゴシック (an em), and the next box drawing character carries the typeface (┐ │ in ＭＳ ゴシック).
    for vertical in [true, false] {
        for (k, (text, face, em)) in [("あ──そ", "Arial", 0.705), ("あ┌┐そ", "ゴシック", 1.0), ("あ━│そ", "ゴシック", 1.0)].into_iter().enumerate() {
            let name = format!("k0279-fallback-{}-{k}", if vertical { "v" } else { "h" });
            let (at, fonts, mut s) = chars_of(text, vertical, &name);
            let start = at.iter().position(|(c, _)| *c == 'あ').expect("あ");
            let line: Vec<(char, f32)> = at[start..start + 4].to_vec();
            // (A column's box drawing characters are turned items, placed otherwise than its text items: the step between the two of them, and the span from あ to そ.)
            let mut drawn = [0.0; 3];
            for i in 0..3 {
                drawn[i] = drawn_advance(&mut s, &fonts[start + i].1, line[i].0);
            }
            for i in 1..3 {
                let (c, font) = (line[i].0, &fonts[start + i].1);
                assert!(font.family.contains(face), "{name}: {c:?} is drawn in {face} as Word does ({})", font.family);
                if cfg!(windows) {
                    assert!((drawn[i] - SIZE * em).abs() < SIZE * 0.01, "{name}: {c:?} advances {em} em as in Word's PDF ({})", drawn[i]);
                }
            }
            let step = line[2].1 - line[1].1;
            assert!((step - drawn[1]).abs() < 0.05, "{name}: {:?} advances {step}, the glyph it is drawn with {}", line[1].0, drawn[1]);
            let span = line[3].1 - line[0].1;
            let want: f32 = drawn.iter().sum();
            assert!((span - want).abs() < 0.05, "{name}: あ to そ is {span}, the glyphs drawn {want}: the next character does not run into them");
        }
    }
}

fn a_box_drawing_character_carries_the_typeface_before_it() {
    // U3: Word 365's PDF of ibisOffice's docx of a Segoe UI EPUB (K0279, 2026-12-18, tasks/doc/reports/2026-12-18-k0279-u2500-epub-results.md): in x─┌x both are
    // Arial (┌ set apart is ＭＳ ゴシック, but Arial has it, so it takes the ─'s Arial), in x┌─x both ＭＳ ゴシック, and ┌──┬──┐ is all ＭＳ ゴシック. The carrying
    // over asks whether the typeface before has the character (`office_glyph_ranges.tsv`, which did not know 2500-259F: ┌ went to its table's ＭＳ ゴシック).
    for vertical in [true, false] {
        for (k, (text, faces)) in [("x─┌x", ["Arial"; 2]), ("x┌─x", ["ゴシック"; 2]), ("x┌──┬──┐x", ["ゴシック"; 2])].into_iter().enumerate() {
            let name = format!("k0279-carry-{}-{k}", if vertical { "v" } else { "h" });
            let (_, fonts, _s) = chars_of(text, vertical, &name);
            let start = fonts.iter().position(|(c, _)| *c == 'x').expect("x");
            let boxes: Vec<&(char, gpui_kit::Font)> = fonts[start + 1..].iter().take_while(|(c, _)| *c != 'x').collect();
            assert_eq!(boxes.len(), text.chars().count() - 2, "{name}: the box drawing characters");
            for (i, (c, font)) in boxes.iter().enumerate() {
                let face = faces[i.min(1)];
                assert!(font.family.contains(face), "{name}: {c:?} is drawn in {face} as Word does ({})", font.family);
            }
        }
    }
}

fn characters_the_typeface_has_and_ones_no_typeface_has() {
    let (_, fonts, mut s) = chars_of("あAa1", false, "k0279-fallback-has");
    let font = fonts.iter().find(|(c, _)| *c == 'A').expect("A").1.clone();
    // U4 (and the check that nothing changes): across representative Latin and Japanese typefaces, every character the typeface has keeps its exact
    // `text_system.advance` width; missing CJK characters (`c >= 0x2e80`) stay `size` (1.0 em); combining marks stay `0.0`; unassigned `U+0378` stays `size * 0.5`.
    let latin_samples = ['A', 'a', '1', ' ', '-', 'é', '(', ')', '%', '£'];
    let jp_samples = ['A', 'a', '1', ' ', 'あ', 'ア', '漢', '。', '（', '※'];
    s.with(|e, _| {
        for (face, samples, missing_cjk) in [
            ("Segoe UI", latin_samples.as_slice(), &['あ', 'ア', '漢', '。'][..]),
            ("Times New Roman", latin_samples.as_slice(), &['あ', 'ア', '漢', '。'][..]),
            ("Calibri", latin_samples.as_slice(), &['あ', 'ア', '漢', '。'][..]),
            ("ＭＳ 明朝", jp_samples.as_slice(), &[][..]),
            ("ＭＳ ゴシック", jp_samples.as_slice(), &[][..]),
            ("游ゴシック", jp_samples.as_slice(), &[][..]),
        ] {
            let f = e.resources.font(&ibis_doc_model::TextStyle { font: Some(face.into()), font_size: (SIZE * 100.0) as u32, ..Default::default() });
            let id = e.resources.text_system().resolve_font(&f);
            for &c in samples {
                let Ok(adv) = e.resources.text_system().advance(id, gpui_kit::px(SIZE), c) else { continue };
                let own = f32::from(adv.width);
                let width = e.resources.text_width(&c.to_string(), &f, SIZE);
                assert!((width - own).abs() < 1e-4, "{face} {c:?}: {width} != own advance {own}");
            }
            for &c in missing_cjk {
                if e.resources.text_system().advance(id, gpui_kit::px(SIZE), c).is_err() {
                    let width = e.resources.text_width(&c.to_string(), &f, SIZE);
                    assert!((width - SIZE).abs() < 1e-4, "{face} missing CJK {c:?} (c >= 0x2e80) must stay 1.0 em ({SIZE}), got {width}");
                }
            }
            for mark in ['\u{0301}', '\u{0E35}', '\u{0E48}', '\u{093F}', '\u{094D}'] {
                let width = e.resources.text_width(&mark.to_string(), &f, SIZE);
                assert!(width.abs() < 1e-4, "{face} combining mark U+{:04X} must stay 0.0, got {width}", mark as u32);
            }
            let unassigned = e.resources.text_width("\u{0378}", &f, SIZE);
            assert!((unassigned - SIZE * 0.5).abs() < 1e-4, "{face} U+0378 must stay 0.5 em ({}), got {unassigned}", SIZE * 0.5);
        }
        // U5: Segoe UI font resolved from layout keeps 0.5 em for U+0378 (and second call hits the `None` cache identically).
        for _ in 0..2 {
            let width = e.resources.text_width("\u{0378}", &font, SIZE);
            assert!((width - SIZE * 0.5).abs() < 1e-4, "U+0378: half an em ({width})");
        }
        // Cache key includes explicit `font.fallbacks`: two fonts with the same primary FontId (`Segoe UI`) but different fallback lists must not collide.
        if cfg!(windows) {
            let mut f_arial = font.clone();
            f_arial.fallbacks = Some(gpui_kit::FontFallbacks::from_fonts(vec!["Arial".into()]));
            let mut f_gothic = font.clone();
            f_gothic.fallbacks = Some(gpui_kit::FontFallbacks::from_fonts(vec!["MS Gothic".into()]));
            let w_arial = e.resources.text_width("─", &f_arial, SIZE);
            let w_gothic = e.resources.text_width("─", &f_gothic, SIZE);
            assert!((w_gothic - w_arial).abs() > 2.0, "fallback cache must separate Arial ({w_arial}) and MS Gothic ({w_gothic})");
        }
    });
}

fn thai_and_hindi_fallback_letters_take_shaped_advance() {
    // U8 (tasks/doc/requests/2026-12-17-K0129-fallback-letters.md §1): Times New Roman lacks Thai and Devanagari, so before K0279 they were measured
    // at 0.5 em (14.0 pt at 28 pt, 5.25 pt at Bold 10.5 pt) while drawn in Leelawadee UI / Nirmala UI (Word 365: ก 16.08 / 6.6 pt, क 24.12 / 9.6 pt).
    let tnr = r#"<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman" w:eastAsia="Times New Roman"/>"#;
    let cases = [
        ("thai-28", "กก", format!(r#"{tnr}<w:sz w:val="56"/><w:szCs w:val="56"/>"#), 28.0_f32, 16.08_f32),
        ("thai-105b", "กก", format!(r#"{tnr}<w:b/><w:bCs/><w:sz w:val="21"/><w:szCs w:val="21"/>"#), 10.5_f32, 6.6_f32),
        ("hindi-28", "कक", format!(r#"{tnr}<w:sz w:val="56"/><w:szCs w:val="56"/>"#), 28.0_f32, 24.12_f32),
        ("hindi-105b", "कक", format!(r#"{tnr}<w:b/><w:bCs/><w:sz w:val="21"/><w:szCs w:val="21"/>"#), 10.5_f32, 9.6_f32),
    ];
    for (tag, text, rpr, size, word_pt) in cases {
        let name = format!("k0279-u8-{tag}");
        let (at, fonts, mut s) = chars_of_styled(text, &rpr, false, &name);
        assert!(at.len() >= 2, "{name}: laid out chars {at:?}");
        let step = at[1].1 - at[0].1;
        let drawn = drawn_advance_at(&mut s, &fonts[0].1, at[0].0, size);
        assert!((step - drawn).abs() <= 0.05, "{name}: step {step:.3} must match drawn_advance {drawn:.3}");
        if cfg!(windows) {
            assert!((step - word_pt).abs() <= 0.5, "{name}: step {step:.3} must be within 0.5 pt of Word 365 ({word_pt})");
        }
    }
    // Multi-character Thai and Hindi words also advance each base character by its shaped fallback advance (not 0.5 em).
    for (tag, word) in [("sawasdee", "สวัสดี"), ("hindi", "हिन्दी")] {
        let rpr = format!(r#"{tnr}<w:sz w:val="56"/><w:szCs w:val="56"/>"#);
        let name = format!("k0279-u8-{tag}");
        let (at, fonts, mut s) = chars_of_styled(word, &rpr, false, &name);
        let bases: Vec<usize> = at.iter().enumerate().filter(|&(_, &(c, _))| !crate::render::rich_text::is_cluster_extender(c)).map(|(i, _)| i).collect();
        assert!(bases.len() >= 2, "{name}: expected multiple bases in {at:?}");
        for pair in bases.windows(2) {
            let (i, j) = (pair[0], pair[1]);
            let step = at[j].1 - at[i].1;
            let drawn = drawn_advance_at(&mut s, &fonts[i].1, at[i].0, 28.0);
            assert!((step - drawn).abs() <= 0.05, "{name}: {:?}->{:?} step {step:.3} != drawn {drawn:.3}", at[i].0, at[j].0);
        }
    }
}

fn combining_marks_stay_zero_and_unassigned_stays_half_em() {
    // U9: Thai tone/vowel marks (ที่ ญี่ปุ่น) and Hindi combining marks (कि, हिन्दी) must stay width 0 (never expanded to 0.5 em),
    // while an unassigned code point (U+0378) remains 0.5 em.
    let rpr = r#"<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman" w:eastAsia="Times New Roman"/><w:sz w:val="56"/><w:szCs w:val="56"/>"#;
    let (at, fonts, mut s) = chars_of_styled("ที่ ญี่ปุ่น कि हिन्दीx", rpr, false, "k0279-u9-marks");
    let tnr = fonts[0].1.clone();
    // 1. text_width of combining marks alone and attached to a base (checked twice to exercise caching).
    s.with(|e, _| {
        for _ in 0..2 {
            for (base, combined) in [("ท", "ที่"), ("ญ", "ญี่"), ("ป", "ปุ่"), ("क", "कि"), ("द", "दी")] {
                let w_base = e.resources.text_width(base, &tnr, 28.0);
                let w_comb = e.resources.text_width(combined, &tnr, 28.0);
                assert!((w_comb - w_base).abs() < 1e-4, "{combined:?} ({w_comb}) must match base {base:?} ({w_base})");
            }
            for mark in ['\u{0E35}', '\u{0E48}', '\u{0E38}', '\u{093F}', '\u{0940}', '\u{094D}'] {
                let w = e.resources.text_width(&mark.to_string(), &tnr, 28.0);
                assert!(w.abs() < 1e-4, "combining mark U+{:04X} must have zero width, got {w}", mark as u32);
            }
            let unassigned = e.resources.text_width("\u{0378}", &tnr, 28.0);
            assert!((unassigned - 14.0).abs() < 1e-4, "U+0378 must stay 0.5 em (14.0), got {unassigned}");
        }
    });
    // 2. Layout positions: every combining mark advances by 0.0 (the character after it starts at the mark's x, never +0.5 em).
    for k in 0..at.len().saturating_sub(1) {
        if crate::render::rich_text::is_cluster_extender(at[k].0) {
            let adv = at[k + 1].1 - at[k].1;
            assert!(adv.abs() < 1e-4, "mark U+{:04X} at {k} advanced by {adv:.3} (expected 0.0)", at[k].0 as u32);
        }
    }
}
