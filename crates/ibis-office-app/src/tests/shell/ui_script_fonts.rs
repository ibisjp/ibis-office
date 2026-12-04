// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 Q3 / 2026-12-01: the UI's words in Arabic, Hebrew, Hindi and Thai are not drawn as boxes (.notdef) in the UI's typefaces on any OS: on Linux, the web and Android by the Noto Sans fonts the app adds
//! (`ui_fonts.rs`), on macOS and iOS by the system's own (this scenario asks it of macOS) (CoreText falls from the UI font to the system's Arabic, Hebrew, Devanagari and Thai typefaces). A scenario, not a `#[test]`: the Mac text system needs the main thread.
use crate::shell::scenario::Scenario;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0129_the_ui_words_of_ar_he_hi_th_are_not_boxes", the_ui_words_are_not_boxes as fn())]
}

/// The UI words of a language (the values of its table of the shell), the ones that have a letter of the script.
fn words(language: &str, in_script: fn(char) -> bool) -> Vec<String> {
    let root = crate::shell::scenario::repo_root();
    let text = std::fs::read_to_string(root.join("crates/ibis-office-base/i18n").join(language).join("shell.tsv")).unwrap_or_default();
    let mut out: Vec<String> = text
        .lines()
        .filter_map(|l| l.split_once('\t').map(|(_, v)| v.to_string()))
        .filter(|v| v.chars().any(in_script) && !v.contains('{') && !v.contains('\n'))
        .collect();
    out.sort();
    out.dedup();
    out.truncate(60);
    out
}

fn the_ui_words_are_not_boxes() {
    // The question is whether the system's own typefaces are enough (macOS, and iOS by the same text system): the other systems add the Noto fonts of `ui_fonts.rs` (their own test, K0129 T35) or have their own and are not asked here.
    if !cfg!(target_os = "macos") {
        eprintln!("skipped: this system adds its own UI fonts (ui_fonts.rs) or is not the one asked");
        return;
    }
    let scripts: [(&str, fn(char) -> bool); 4] = [
        ("ar", |c| ('\u{0600}'..='\u{06FF}').contains(&c)),
        ("he", |c| ('\u{0590}'..='\u{05FF}').contains(&c)),
        ("hi", |c| ('\u{0900}'..='\u{097F}').contains(&c)),
        ("th", |c| ('\u{0E00}'..='\u{0E7F}').contains(&c)),
    ];
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.update(move |_, window, cx| {
        let system = window.text_system();
        let theme_family = gpui_kit::component::Theme::global(cx).font_family.clone();
        let names = system.all_font_names();
        // The UI's typeface as this system sets it (the theme's), and the ones the apps name: Hiragino Sans (iOS), IBM Plex Sans (the bundled one, the web and the fallback).
        let mut families: Vec<SharedString> = vec![theme_family];
        for name in ["Hiragino Sans", "IBM Plex Sans"] {
            if names.iter().any(|n| n == name) {
                families.push(name.into());
            }
        }
        let mut checked = 0;
        for (language, in_script) in scripts {
            let list = words(language, in_script);
            assert!(!list.is_empty(), "{language}: the UI words are there");
            for family in &families {
                let font = gpui_kit::font(family.clone());
                for word in &list {
                    let run = TextRun { len: word.len(), font: font.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
                    let line = system.shape_line(SharedString::from(word.clone()), px(14.0), &[run], None);
                    for glyph in line.runs.iter().flat_map(|r| r.glyphs.iter()) {
                        let c = word[glyph.index..].chars().next().unwrap_or(' ');
                        // A letter of the script (not a space, a digit or a mark that a font may leave to the line) has a glyph.
                        if in_script(c) {
                            assert!(glyph.id.0 != 0, "{language} in {family}: {c:?} (U+{:X}) of {word:?} is a box (.notdef)", c as u32);
                        }
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "enough words were looked at: {checked}");
    });
}
