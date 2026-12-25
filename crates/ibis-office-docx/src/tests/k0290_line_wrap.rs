// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290 W1, W2, W4 and W6 (`tasks/doc/test-design/K0290-line-wrap.md`): how an Ichitaro document (`FlowDocument::exact_line_baseline_em`) breaks a line on
//! its grid of 40 characters. A stop that comes where the line is full hangs past the edge in a justified paragraph and in a left aligned one (Ichitaro's PDF
//! of fukushima seizo1reiyo6 p. 5: four half-width spaces, 「3 」, 37 characters and 「、」); a half-width katakana of ＭＳ ゴシック takes half a cell, as the
//! other half-width characters do (seizo1reimani2: 「ｲ.」 is one cell). A Word document of the same text keeps Word's breaks.

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, DocGridType, FlowAlign, FlowParagraph, FlowRun, FlowRunKind, LineHeight};
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0290_w1_w2_ichitaro_hangs_a_stop_after_a_full_line", ichitaro_hangs_a_stop_after_a_full_line),
        ("docx::k0290_w4_w6_ichitaro_half_width_katakana_take_half_a_cell", ichitaro_half_width_katakana_take_half_a_cell),
        ("docx::k0290_s1_s3_ichitaro_keeps_a_character_starting_before_the_edge", ichitaro_keeps_a_character_starting_before_the_edge),
        ("docx::k0290_s4_s7_a_character_off_the_cells_and_word_go_down", a_character_off_the_cells_and_word_go_down),
        ("docx::k0290_t3_ichitaro_right_edge_tab", ichitaro_right_edge_tab),
    ]
}

/// The text's size, 10.8 pt, in hundredths of a point.
const SIZE: u32 = 1080;
/// The grid's pitch, 12 pt, in EMU.
const PITCH: i64 = 152_400;
/// The line feed, 4.20 mm, in EMU.
const FEED: i64 = 151_200;
/// A4's width, in EMU, and the left margin.
const WIDTH: i64 = 7_560_310;
const LEFT: i64 = 720_000;

/// A paragraph of `text` in ＭＳ ゴシック, aligned `align`, kinsoku and the hanging of stops on, on the grid.
fn paragraph(text: &str, align: FlowAlign) -> FlowParagraph {
    let mut p = FlowParagraph { id: 1, line: LineHeight::Exact(FEED), align, kinsoku: true, overflow_punct: true, snap_to_grid: true, ..FlowParagraph::default() };
    p.mark.size = SIZE;
    p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
    let mut run = FlowRun { kind: FlowRunKind::Text(text.to_string()), ..FlowRun::default() };
    run.style.size = SIZE;
    run.style.east_asian_font = Some("ＭＳ ゴシック".into());
    run.style.font = Some("ＭＳ ゴシック".into());
    run.style.h_ansi_font = Some("ＭＳ ゴシック".into());
    p.runs.push(run);
    p
}

/// The characters of each line (by baseline) and their x, of a document of the one paragraph `p` on a grid of 40 characters of 12 pt; Ichitaro's
/// (`ichitaro`) or Word's.
fn lines(s: &mut Scenario, p: FlowParagraph, ichitaro: bool) -> Vec<(f32, Vec<(char, f32)>)> {
    s.with(|e, _| {
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = ichitaro.then_some(880);
        doc.compress_punctuation = false;
        doc.page.size.width = WIDTH;
        doc.page.left = LEFT;
        doc.page.right = WIDTH - LEFT - 40 * PITCH;
        doc.page.line_pitch = Some(FEED);
        doc.page.char_space = Some(PITCH - i64::from(SIZE) * 127);
        doc.page.doc_grid_type = DocGridType::LinesAndChars;
        // The grid's cell is the Normal style's size plus the added pitch: 10.8 + 1.2 = 12 pt.
        Arc::make_mut(&mut doc.styles).defaults_run.size = Some(SIZE);
        doc.body = vec![Block::Paragraph(p)];
        let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
        let mut out: Vec<(f32, Vec<(char, f32)>)> = Vec::new();
        for it in &pages.pages[0].items {
            if let Item::Text { x, y, text, offsets, .. } = it {
                let at = match out.iter().position(|(b, _)| (b - y).abs() < 0.05) {
                    Some(k) => k,
                    None => {
                        out.push((*y, Vec::new()));
                        out.len() - 1
                    }
                };
                for (k, c) in text.chars().enumerate() {
                    out[at].1.push((c, x + offsets.get(k).copied().unwrap_or(0.0)));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, cs) in &mut out {
            cs.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        out
    })
}

fn text_of(line: &(f32, Vec<(char, f32)>)) -> String {
    line.1.iter().map(|(c, _)| *c).filter(|c| !c.is_whitespace()).collect()
}

/// 36 characters: with 「3 」 and four half-width spaces before them and て after them they fill 40 cells.
const BODY: &str = "氏名を記載し、押印することに代えて、署名することができる。この場合におい"; // i18n-ok（試験の本文）

fn ichitaro_hangs_a_stop_after_a_full_line() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    assert_eq!(BODY.chars().count() + 1 + 3, 40, "the test's text");
    for align in [FlowAlign::Justify, FlowAlign::Left] {
        for stop in ['、', '。', '）'] {
            let text = format!("    3 {BODY}て{stop}次の行");
            // 4 half-width spaces and 「3 」 are 3 cells, then 37 characters (the 37th is て): the line is full, the stop hangs.
            let got = lines(&mut s, paragraph(&text, align), true);
            let first = got.first().map(text_of).unwrap_or_default();
            if !first.ends_with(&format!("て{stop}")) || got.len() != 2 {
                wrong.push(format!("{align:?} {stop}: the first line is {first:?} of {} lines, expected it to end with て{stop} and 2 lines", got.len()));
            }
            // The line's last stop is past the edge (its start at the edge, 40 cells from the left).
            let edge = LEFT as f32 / 12_700.0 + 40.0 * PITCH as f32 / 12_700.0;
            if let Some((_, x)) = got.first().and_then(|l| l.1.iter().rev().find(|(c, _)| *c == stop)) && (x - edge).abs() > 0.6 {
                wrong.push(format!("{align:?} {stop}: the stop starts at {x:.2}, expected the edge {edge:.2}"));
            }
            // Two more half-width spaces: て starts at the edge, in the 41st cell: it goes down, the stop with it (W2).
            let text = format!("      3 {BODY}て{stop}次の行");
            let got = lines(&mut s, paragraph(&text, align), true);
            let first = got.first().map(text_of).unwrap_or_default();
            if !first.ends_with('い') {
                wrong.push(format!("{align:?} {stop}, 41 cells: the first line is {first:?}, expected it to end with い"));
            }
        }
    }
    // A Word document of the same left aligned text keeps Word's rule of mode 15: a left aligned line hangs nothing (W6).
    let got = lines(&mut s, paragraph(&format!("    3 {BODY}て、次の行"), FlowAlign::Left), false);
    let first = got.first().map(text_of).unwrap_or_default();
    if !first.ends_with('い') {
        wrong.push(format!("Word, left aligned: the first line is {first:?}, expected it to end with い as before"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn ichitaro_half_width_katakana_take_half_a_cell() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let cell = PITCH as f32 / 12_700.0;
    // 「ｲ.」 and 「ｱｲ」: one cell each; the full-width character after them starts a cell later (W4).
    let got = lines(&mut s, paragraph("ｲ.あｱｲい", FlowAlign::Left), true);
    let xs: Vec<f32> = got.first().map(|l| l.1.iter().map(|(_, x)| *x).collect()).unwrap_or_default();
    if xs.len() == 6 {
        let steps = [xs[1] - xs[0], xs[2] - xs[1], xs[3] - xs[2], xs[4] - xs[3], xs[5] - xs[4]];
        let want = [cell / 2.0, cell / 2.0, cell, cell / 2.0, cell / 2.0];
        if steps.iter().zip(want).any(|(a, b)| (a - b).abs() > 0.02) {
            wrong.push(format!("Ichitaro: the advances of ｲ . あ ｱ ｲ are {steps:?}, expected {want:?}"));
        }
    } else {
        wrong.push(format!("Ichitaro: {} characters on the first line, expected 6", xs.len()));
    }
    // 「ｱｲ」 and 39 characters fill the 40 cells: one line (seizo1reimani2 p. 5).
    let full: String = std::iter::repeat_n('あ', 39).collect();
    let got = lines(&mut s, paragraph(&format!("ｱｲ{full}"), FlowAlign::Justify), true);
    if got.len() != 1 {
        wrong.push(format!("Ichitaro: ｱｲ and 39 characters take {} lines, expected 1", got.len()));
    }
    // A Word document keeps the whole added pitch on a half-width katakana (W6): ｲ is wider than . by half the added pitch.
    let got = lines(&mut s, paragraph("ｲ.あ", FlowAlign::Left), false);
    let xs: Vec<f32> = got.first().map(|l| l.1.iter().map(|(_, x)| *x).collect()).unwrap_or_default();
    let added = cell - SIZE as f32 / 100.0;
    if xs.len() != 3 || ((xs[1] - xs[0]) - (xs[2] - xs[1]) - added / 2.0).abs() > 0.02 {
        wrong.push(format!("Word: the positions of ｲ . あ are {xs:?}, expected ｲ to be wider than . by {:.3}", added / 2.0));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The first line of paragraph `text` (its characters, spaces left out, and their x), on the grid of 40 cells; Ichitaro's or Word's.
fn first_line(s: &mut Scenario, p: FlowParagraph, ichitaro: bool) -> (String, Vec<(char, f32)>, usize) {
    let got = lines(s, p, ichitaro);
    let first = got.first().cloned().unwrap_or_default();
    (text_of(&first), first.1.into_iter().filter(|(c, _)| !c.is_whitespace()).collect(), got.len())
}

/// S1 to S3 (`K0290-straddle.md`): after `k` half-width units (spaces and 「3 」) the characters of BODY start on half cells; the one that starts at 39.5 cells stays
/// on the line, half a cell past the edge, and a stop after it hangs; the one that starts at 40.0 cells goes down. The copies of syoyo (justified) and hanyo (left
/// aligned) in `test/ichitaro/k0290-a1`.
fn ichitaro_keeps_a_character_starting_before_the_edge() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let cell = PITCH as f32 / 12_700.0;
    let left = LEFT as f32 / 12_700.0;
    // (half-width units before BODY, the last character of the first line, the cell it starts at)
    let cases = [(7, "て、", 39.5), (9, "い", 39.5), (11, "お", 39.5), (8, "い", 39.0), (10, "お", 39.0)];
    for align in [FlowAlign::Justify, FlowAlign::Left] {
        for (k, end, at) in cases {
            let text = format!("{}3 {BODY}て、次の行", " ".repeat(k - 2));
            let (first, chars, n) = first_line(&mut s, paragraph(&text, align), true);
            if !first.ends_with(end) || n != 2 {
                wrong.push(format!("{align:?}, {k} half-width units: the first line is {first:?} of {n} lines, expected it to end with {end} and 2 lines"));
                continue;
            }
            let last = end.chars().next().unwrap_or(' ');
            if let Some((_, x)) = chars.iter().rev().find(|(c, _)| *c == last) {
                let want = left + at * cell;
                if (x - want).abs() > 0.6 {
                    wrong.push(format!("{align:?}, {k} half-width units: {last} starts at {x:.2}, expected {want:.2} ({at} cells)"));
                }
            }
        }
        // Spaces right after the straddling character and its hanging stop start the next line (seizo2yo p. 5: 「…において、      署名は…」).
        let text = format!("     3 {BODY}て、      次の行");
        let got = lines(&mut s, paragraph(&text, align), true);
        let first = got.first().map(text_of).unwrap_or_default();
        let second_x = got.get(1).and_then(|l| l.1.iter().find(|(c, _)| !c.is_whitespace())).map(|(_, x)| *x);
        if !first.ends_with("て、") || got.len() != 2 {
            wrong.push(format!("{align:?}, spaces after straddle: the first line is {first:?} of {} lines, expected it to end with て、 and 2 lines", got.len()));
        } else if let Some(x) = second_x
            && (x - (left + 3.0 * cell)).abs() > 0.6
        {
            wrong.push(format!("{align:?}, spaces after straddle: next line starts at {x:.2}, expected {:.2} (3 cells)", left + 3.0 * cell));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// S4: a character of another size is off the cells (9 pt: 9 + 1.2 pt); the 48th starts at 479.4 of the 480 pt and runs past the edge: it goes down, as in Ichitaro's
/// copies of syoyo p4 (n1 to n3). S7: a Word document sends down the character that would start half a cell before the edge.
fn a_character_off_the_cells_and_word_go_down() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let text: String = std::iter::repeat_n('あ', 50).collect();
    let mut p = paragraph(&text, FlowAlign::Left);
    for r in &mut p.runs {
        r.style.size = 900;
    }
    p.mark.size = 900;
    let (_, chars, _) = first_line(&mut s, p, true);
    if chars.len() != 47 {
        wrong.push(format!("Ichitaro, 9 pt: {} characters on the first line, expected 47", chars.len()));
    }
    // Word: no character of the first line runs past the edge (Ichitaro's keeps て there, S1).
    let edge = LEFT as f32 / 12_700.0 + 40.0 * PITCH as f32 / 12_700.0;
    let text = format!("     3 {BODY}て、次の行");
    for align in [FlowAlign::Justify, FlowAlign::Left] {
        let (first, chars, _) = first_line(&mut s, paragraph(&text, align), false);
        if let Some((c, x)) = chars.iter().rev().find(|(c, _)| !"、。）".contains(*c)) // i18n-ok（ぶら下げる文字の集合）
            && x + PITCH as f32 / 12_700.0 > edge + 0.6
        {
            wrong.push(format!("Word, {align:?}: the first line {first:?} ends with {c} at {x:.2}, past the edge {edge:.2}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// K0290 T3 (`tasks/doc/test-design/K0290-widow-tab-0x20.md` R4 & R5): in an Ichitaro document with 3-cell default tab stops on a 40-cell line,
/// (i) a tab starting before the right edge (`x < room`) whose stop lies past the edge stops at the right edge on the same line without creating a blank line,
/// (ii) a tab starting at/after the right edge (`x >= room`) wraps to the next line, and
/// (iii) 38 full-width chars + 2 tabs + 「う」 stops the second tab at the right edge and places 「う」 at the next line's left margin (`x == left`, not 3 cells in).
/// The same input in a Word document keeps K0192 H5-5 (a tab overflowing the right edge wraps to the next line).
fn ichitaro_right_edge_tab() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    let left = LEFT as f32 / 12_700.0;
    let tab_para = |lead_chars: usize, tabs: usize, tail: &str| -> FlowParagraph {
        let mut p = FlowParagraph {
            id: 1,
            line: LineHeight::Exact(FEED),
            align: FlowAlign::Justify,
            kinsoku: true,
            overflow_punct: true,
            snap_to_grid: true,
            ..FlowParagraph::default()
        };
        p.mark.size = SIZE;
        p.mark.east_asian_font = Some("ＭＳ ゴシック".into());
        let style = {
            let mut st = p.mark.clone();
            st.font = Some("ＭＳ ゴシック".into());
            st.h_ansi_font = Some("ＭＳ ゴシック".into());
            st
        };
        if lead_chars > 0 {
            p.runs.push(FlowRun { kind: FlowRunKind::Text("あ".repeat(lead_chars)), style: style.clone(), ..FlowRun::default() });
        }
        for _ in 0..tabs {
            p.runs.push(FlowRun { kind: FlowRunKind::Tab, style: style.clone(), ..FlowRun::default() });
        }
        if !tail.is_empty() {
            p.runs.push(FlowRun { kind: FlowRunKind::Text(tail.to_string()), style, ..FlowRun::default() });
        }
        p
    };
    let layout = |s: &mut Scenario, p: FlowParagraph, ichitaro: bool| -> (usize, Vec<(f32, Vec<(char, f32)>)>) {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            doc.compress_punctuation = false;
            doc.default_tab_stop = Some(3 * PITCH);
            doc.page.size.width = WIDTH;
            doc.page.left = LEFT;
            doc.page.right = WIDTH - LEFT - 40 * PITCH;
            doc.page.line_pitch = Some(FEED);
            doc.page.char_space = Some(PITCH - i64::from(SIZE) * 127);
            doc.page.doc_grid_type = DocGridType::LinesAndChars;
            Arc::make_mut(&mut doc.styles).defaults_run.size = Some(SIZE);
            doc.body = vec![Block::Paragraph(p)];
            let pages = super::flow_layout::pages(&Arc::new(doc), &e.resources);
            let line_count = pages.pages[0].items.iter().filter(|it| matches!(it, Item::Line { .. })).count();
            let mut rows: Vec<(f32, Vec<(char, f32)>)> = Vec::new();
            for it in &pages.pages[0].items {
                if let Item::Text { x, y, text, offsets, .. } = it {
                    let at = match rows.iter().position(|(b, _)| (b - y).abs() < 0.05) {
                        Some(k) => k,
                        None => {
                            rows.push((*y, Vec::new()));
                            rows.len() - 1
                        }
                    };
                    for (k, c) in text.chars().enumerate() {
                        rows[at].1.push((c, x + offsets.get(k).copied().unwrap_or(0.0)));
                    }
                }
            }
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            (line_count, rows)
        })
    };
    // (i) x < room: 39 chars + 1 tab (c09) and 12 chars + 10 tabs (c05 syoyo) stay on 1 line.
    let (n_39_t1, _) = layout(&mut s, tab_para(39, 1, ""), true);
    if n_39_t1 != 1 {
        wrong.push(format!("Ichitaro 39 chars + 1 tab: {n_39_t1} lines, expected 1"));
    }
    let (n_12_t10, _) = layout(&mut s, tab_para(12, 10, ""), true);
    if n_12_t10 != 1 {
        wrong.push(format!("Ichitaro 12 chars + 10 tabs (syoyo c05): {n_12_t10} lines, expected 1"));
    }
    // (ii) x >= room: 40 chars + 1 tab (c14) and 39 chars + 2 tabs (c11) wrap to 2 lines.
    let (n_40_t1, _) = layout(&mut s, tab_para(40, 1, ""), true);
    if n_40_t1 != 2 {
        wrong.push(format!("Ichitaro 40 chars + 1 tab (c14): {n_40_t1} lines, expected 2"));
    }
    let (n_39_t2, _) = layout(&mut s, tab_para(39, 2, ""), true);
    if n_39_t2 != 2 {
        wrong.push(format!("Ichitaro 39 chars + 2 tabs (c11): {n_39_t2} lines, expected 2"));
    }
    // (iii) 38 chars + 2 tabs + 'う' (c16): 2nd tab clamps at right edge and 'う' starts line 2 at left margin.
    let (n_38_t2_u, rows_38) = layout(&mut s, tab_para(38, 2, "う"), true);
    let u_x = rows_38.get(1).and_then(|r| r.1.iter().find(|(c, _)| *c == 'う')).map(|(_, x)| *x);
    if n_38_t2_u != 2 || !u_x.is_some_and(|x| (x - left).abs() <= 0.6) {
        wrong.push(format!("Ichitaro 38 chars + 2 tabs + う (c16): lines={n_38_t2_u}, u_x={u_x:?}, expected 2 lines with u at {left:.2}"));
    }
    // Word (K0192 H5-5): 39 chars + 1 tab wraps to 2 lines.
    let (n_word, _) = layout(&mut s, tab_para(39, 1, ""), false);
    if n_word != 2 {
        wrong.push(format!("Word 39 chars + 1 tab (K0192 H5-5): {n_word} lines, expected 2"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
