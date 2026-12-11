// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #66 on the Mac (ogasawara-k, 2026-12-04 and 12-06): the emoji of the BMP (⌛ ⏳ ⌚ ⏰ ⏱️ ⏲️ ✨ ⚽ …) overlapped the one before them. The text system does not load
//! Apple Color Emoji (a font with no 'm' glyph is skipped), so the advance of the emoji was not found and the measure fell back to half an em, while the line is drawn with the
//! system's own colour emoji typeface at one em. Numbers: M1 the width of an emoji of the BMP in the emoji typeface is one em, M2 with its selector U+FE0F as well.
//! M3 (the reporter's row ⌛⏳⌚⏰⏱️⏲️ at one em a glyph, in one line as Word has it) is read off the PDF of `test/editing/issue66/reporter.docx` (pdftotext -bbox: 14 pt pitch, 🕰️ on the next line).
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    if cfg!(target_os = "macos") {
        vec![("docx::issue66_m1_m2_bmp_emoji_are_one_em", widths as fn())]
    } else {
        Vec::new()
    }
}

fn emoji_font() -> gpui_kit::Font {
    gpui_kit::Font { family: "Apple Color Emoji".into(), features: Default::default(), fallbacks: None, weight: gpui_kit::FontWeight::NORMAL, style: gpui_kit::FontStyle::Normal }
}

fn widths() {
    let mut s = Scenario::open("test/editing/k0188/hidden-none.docx");
    s.with(|e, _| {
        let f = emoji_font();
        for t in ["⌛", "⏳", "⌚", "⏰", "✨", "⚽", "🎈"] {
            let w = e.resources.text_width(t, &f, 100.0);
            assert!((w - 100.0).abs() < 1.0, "M1 {t}: {w}");
        }
        for t in ["⏱\u{fe0f}", "⏲\u{fe0f}", "🕰\u{fe0f}", "✂\u{fe0f}"] {
            let w = e.resources.text_width(t, &f, 100.0);
            assert!((w - 100.0).abs() < 1.0, "M2 {t:?}: {w}");
        }
    });
}
