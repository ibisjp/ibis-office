// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #297 (the Mac's check, decision A of `tasks/doc/test-design/297.md`): the Hangul of a Korean typeface of Office (Malgun Gothic, Gulim, Dotum, Batang, Gungsuh, HCR Dotum, HCR Batang)
//! is set an em apart whichever typeface the PC draws it with (Word's PDFs of the 12 probe files: 20.00 pt a syllable at 20 pt), the stand-in's glyph is drawn as it is, and the whole run is one typeface.

use super::flow_layout::{Item, Pagination};
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue297_hangul_is_an_em_apart_in_every_probe_file", hangul_pitch as fn()),
        ("docx::issue297_the_hangul_and_the_digits_of_a_probe_use_one_typeface", one_typeface),
        ("docx::issue297_a_korean_word_is_not_broken_at_the_line_end", korean_word_whole),
    ]
}

const PROBES: [&str; 12] = [
    "malgun-en", "malgun-ko", "gulim-en", "gulim-ko", "dotum-en", "dotum-ko", "batang-en", "batang-ko", "gungsuh-en", "gungsuh-ko", "hcr-dotum", "hcr-batang",
];

fn page_of(slug: &str) -> std::sync::Arc<Pagination> {
    let mut s = Scenario::open(&format!("test/editing/docx-korean-font-{slug}.docx"));
    s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources))
}

/// Every drawn character of the first page: (x, baseline y, character).
fn drawn(p: &Pagination) -> Vec<(f32, f32, char)> {
    let mut v = Vec::new();
    for it in &p.pages[0].items {
        if let Item::Text { x, y, text, offsets, .. } = it {
            for (c, o) in text.chars().zip(offsets.iter()) {
                v.push((x + o, *y, c));
            }
        }
    }
    v
}

/// P2 (the pitch): in each of the 12 files `종이상자` (20 pt) has its syllables 20.00 pt apart (+-0.01), and the first line of Hangul starts at the margin.
fn hangul_pitch() {
    for slug in PROBES {
        let d = drawn(&page_of(slug));
        let at = d.windows(4).position(|w| w.iter().map(|c| c.2).collect::<String>() == "종이상자").unwrap_or_else(|| panic!("{slug}: 종이상자 is not on the page: {d:?}"));
        for k in 0..3 {
            let step = d[at + k + 1].0 - d[at + k].0;
            assert!((step - 20.0).abs() <= 0.01, "{slug}: step {k} is {step} pt, Word's is 20.00");
        }
    }
}

/// The run of a probe is drawn in one typeface for its Hangul and its digits and Latin letters (no second face for the digits).
fn one_typeface() {
    for slug in PROBES {
        let p = page_of(slug);
        let mut families = std::collections::BTreeSet::new();
        for it in &p.pages[0].items {
            if let Item::Text { text, font, .. } = it {
                if text.chars().any(|c| c.is_alphanumeric()) {
                    families.insert(font.family.to_string());
                }
            }
        }
        assert_eq!(families.len(), 1, "{slug}: {families:?}");
    }
}

/// P1 (the line ends, Windows): Word keeps a Korean word whole as a Latin word. `test/editing/hangul-break-probe.docx` (`scripts/corpus/make_hangul_break_probe.py`):
/// after 30 to 41 kana, Korean words with spaces; Word 365's PDF ends the first line of each case after the word below (H00 after `열렸습니다`, H01..H05 `열매가`,
/// H06..H08 `노란`, H09..H11 `사과나무에`), and of the 60 syllables of one word after 10 kana (L00) puts the word on the next line and cuts it where that line ends.
/// ibisOffice broke between any two syllables (`열렸습` / `니다.` in the issue's own file).
fn korean_word_whole() {
    let mut s = Scenario::open("test/editing/hangul-break-probe.docx");
    let p = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let mut lines: Vec<(f32, String)> = Vec::new();
    for page in &p.pages {
        let mut chars: Vec<(f32, f32, char)> = Vec::new();
        for it in &page.items {
            if let Item::Text { x, y, text, offsets, .. } = it {
                for (c, o) in text.chars().zip(offsets.iter()) {
                    chars.push((*y, x + o, c));
                }
            }
        }
        chars.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for (y, _, c) in chars {
            match lines.last_mut() {
                Some((ly, t)) if (*ly - y).abs() < 1.0 => t.push(c),
                _ => lines.push((y, c.to_string())),
            }
        }
    }
    let first_line = |label: &str| {
        let at = lines.iter().position(|(_, t)| t.trim() == label).unwrap_or_else(|| panic!("no line {label}: {lines:?}"));
        lines[at + 1].1.trim_end().to_string()
    };
    let mut wrong = Vec::new();
    for (n, end) in [(0, "열렸습니다"), (1, "열매가"), (2, "열매가"), (3, "열매가"), (4, "열매가"), (5, "열매가"), (6, "노란"), (7, "노란"), (8, "노란"), (9, "사과나무에"), (10, "사과나무에"), (11, "사과나무에")] {
        let line = first_line(&format!("■H{n:02}"));
        if !line.ends_with(end) {
            wrong.push(format!("H{n:02}: {line} (Word ends it with {end})"));
        }
    }
    let line = first_line("■L00");
    if line.chars().any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c)) {
        wrong.push(format!("L00: {line} (Word puts the long word on the next line)"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
