// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The room of an emoji made of several characters on a line: the width of the glyphs it is drawn in, not of its first character (a flag or a keycap had the text after it, and the
//! paragraph mark, over it). The numbers are Windows Word 365's PDFs of 2026-12-16, whose typeface for them, Segoe UI Emoji, is on Windows only.

#[cfg(windows)]
use crate::docx_k0192_phase_h6::{LETTER_SECT, build_docx_with, export_pdf_pages, font_styles, settings_compat};

#[test]
#[cfg(windows)]
fn the_text_after_a_flag_or_a_keycap_starts_where_word_has_it() {
    // The emoji, and how far after the line's start the text after it and after three of them is, at 10.5 and 24 pt.
    let rows: [(&str, [f32; 4]); 7] = [
        ("\u{1f1ef}\u{1f1f5}", [8.06, 24.02, 18.26, 54.74]),
        ("\u{1f1ef}\u{1f1f5}\u{1f1fa}\u{1f1f8}", [18.14, 54.26, 41.30, 123.77]),
        ("1\u{fe0f}\u{20e3}", [14.54, 43.34, 33.02, 98.90]),
        ("#\u{fe0f}\u{20e3}", [14.54, 43.34, 33.02, 98.90]),
        ("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f466}", [13.22, 39.62, 30.02, 90.14]),
        ("\u{1f44d}\u{1f3fd}", [14.54, 43.34, 33.02, 98.90]),
        ("\u{1f600}", [14.54, 43.34, 33.02, 98.90]),
    ];
    for (at, size) in [(0, 21), (2, 48)] {
        let mut body = String::new();
        for (i, (emoji, _)) in rows.iter().enumerate() {
            body += &format!("<w:p><w:r><w:t>{emoji}QA{i}</w:t></w:r></w:p><w:p><w:r><w:t>{emoji}{emoji}{emoji}QB{i}</w:t></w:r></w:p>");
        }
        let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", size, "")), &[]);
        let pages = export_pdf_pages(&docx, &format!("emoji_cluster_width_{size}"));
        for (i, (emoji, word)) in rows.iter().enumerate() {
            for (name, want) in [(format!("QA{i}"), word[at]), (format!("QB{i}"), word[at + 1])] {
                // (In the file's order: the last character of a flag is told at the place of the letter after it, too.)
                let wanted: Vec<char> = name.chars().collect();
                let x = pages.iter().find_map(|p| p.chars.windows(3).find(|w| w.iter().map(|c| c.ch).eq(wanted.iter().copied()))).unwrap_or_else(|| panic!("no {name}"))[0].rect_pt.x0 - 72.0;
                assert!((x - want).abs() < 0.5, "{emoji} {name} at {} pt: {x:.2}, Word {want:.2}", size as f32 / 2.0);
            }
        }
    }
}
