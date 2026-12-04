// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #328 (design: `tasks/doc/test-design/issue-328.md`): the line breaks of English text.

use crate::ext::*;
use crate::flow_layout::Item;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::issue328_t2_t3_line_breaks_match_word", t2_t3_line_breaks_match_word as fn())]
}

/// The text of each line of the first page, with the right edge of its last character (pt).
fn lines(s: &mut Scenario) -> Vec<(f32, String, f32)> {
    s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut rows: Vec<(f32, String, f32)> = Vec::new();
        for it in &pages.pages[0].items {
            if let Item::Text { x, y, text, offsets, font, size, .. } = it {
                // The room of the last character is the one the layout gave an earlier character of the same kind (a space of 游明朝 is the table's, not the drawn font's), the font's advance where there is none.
                let chars: Vec<char> = text.chars().collect();
                let last_room = chars.last().map_or(0.0, |&last| {
                    (0..chars.len().saturating_sub(1)).rev().find(|&j| chars[j] == last).map_or_else(|| e.resources.text_width(&last.to_string(), font, *size), |j| offsets[j + 1] - offsets[j])
                });
                let end = x + offsets.last().copied().unwrap_or(0.0) + last_room;
                match rows.iter_mut().find(|r| (r.0 - y).abs() < 0.5) {
                    Some(r) => {
                        r.1.push_str(text);
                        r.2 = r.2.max(end);
                    }
                    None => rows.push((*y, text.to_string(), end)),
                }
            }
        }
        rows
    })
}

/// The oracle: Word's PDFs of the four files (Windows, Microsoft 365 16.0.20625, `scripts/corpus/office_truth_win.ps1`; A4, margins of 30 mm, 游明朝 10.5 pt, Times New Roman and Calibri 11 pt for the Latin
/// letters, the sentence of GitHub issue #328): the last words of the three lines, and the right edge of the first two lines of the left-aligned ones (the pdf's line boxes, pt).
const WORD: &[(&str, [&str; 3], Option<[f32; 2]>)] = &[
    ("en-yumincho-left", ["the free", "of the", "grievances."], Some([502.6, 485.1])),
    ("en-yumincho-both", ["the free", "the people", "grievances."], None),
    ("en-times-left", ["free exercise", "peaceably to", "grievances."], Some([505.8, 500.5])),
    ("en-calibri-left", ["the free", "the people", "grievances."], Some([489.6, 510.7])),
];

/// T2, T3 (R1, R2): the lines of the sentence break where Word's do (the last words of each line), and the first two lines end where Word's do within half a point. On a Mac the report (0.8.10) had
/// the second line take the word "people" that Word leaves to the third: the break is the proof.
fn t2_t3_line_breaks_match_word() {
    let mut failures = Vec::new();
    for (file, ends, edges) in WORD {
        let mut s = Scenario::open(&format!("test/editing/{file}.docx"));
        let lines = lines(&mut s);
        if lines.len() != 3 {
            failures.push(format!("{file}: {} lines, Word's 3", lines.len()));
            continue;
        }
        for (k, want) in ends.iter().enumerate() {
            if !lines[k].1.trim_end().ends_with(want) {
                failures.push(format!("{file}: line {} ends \"...{}\", Word's \"...{want}\"", k + 1, lines[k].1.chars().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<String>()));
            }
        }
        if let Some(edges) = edges {
            for (k, want) in edges.iter().enumerate() {
                if (lines[k].2 - want).abs() > 0.5 {
                    failures.push(format!("{file}: line {} ends at {:.1} pt, Word's {want:.1}", k + 1, lines[k].2));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} differences from Word:
{}", failures.len(), failures.join("
"));
}
