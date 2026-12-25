// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290: a run off the character grid (`FlowRunStyle::snap_to_grid`, an Ichitaro document's characters of property 0x14 bit 8) is set at its characters'
//! size while the lines keep the grid (`tasks/doc/test-design/K0290-row-rules-pitch.md` B7). In an Ichitaro document, a table's row has its text in the
//! middle of its box, and the table is drawn that much higher, so that the text of a table whose rows are alike stays where it was and its rules move up
//! (`tasks/doc/test-design/K0290-row-box.md` D2, D6). A row of exact height whose text (spaces too) is larger than its paragraph mark is taller by the
//! difference, as a line on the page's grid is (`tasks/doc/test-design/K0290-row-grow-spacing.md` F7).

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, BorderStyle, FlowBorder, FlowCell, FlowParagraph, FlowRow, FlowRowLine, FlowRun, FlowRunKind, FlowTable, LineHeight, Rgb, RowHeight};
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0290_b7_a_run_off_the_grid_goes_by_its_size", a_run_off_the_grid_goes_by_its_size),
        ("docx::k0290_d2_an_ichitaro_row_has_its_text_in_the_middle", an_ichitaro_row_has_its_text_in_the_middle),
        ("docx::k0290_d6_rows_alike_keep_their_text_and_lift_their_rules", rows_alike_keep_their_text_and_lift_their_rules),
        ("docx::k0290_f7_a_row_is_taller_by_its_larger_text", a_row_is_taller_by_its_larger_text),
    ]
}

fn run(text: &str, on_grid: bool) -> FlowRun {
    let mut run = FlowRun { kind: FlowRunKind::Text(text.into()), ..FlowRun::default() };
    run.style.size = 1200;
    run.style.east_asian_font = Some("ＭＳ 明朝".into());
    run.style.snap_to_grid = on_grid;
    run
}

/// The baselines of the text of the first page.
fn baselines(items: &[Item]) -> Vec<f32> {
    items.iter().filter_map(|item| match item {
        Item::Text { y, text, .. } if !text.trim().is_empty() => Some(*y),
        _ => None,
    }).collect()
}

/// The y of the horizontal rules of the first page (thin, wide rectangles), their middles.
fn rules(items: &[Item]) -> Vec<f32> {
    items.iter().filter_map(|item| match item {
        Item::Rect { y, w, h, .. } if *h <= 2.0 && w > h => Some(y + h / 2.0),
        _ => None,
    }).collect()
}

fn line() -> FlowBorder {
    FlowBorder { width: 7_620, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None }
}

/// A paragraph of `text` at `size` (hundredths of a point), its mark at `size` too, in lines of exactly `height` (EMU).
fn paragraph(id: u32, text: &str, size: u32, height: i64) -> FlowParagraph {
    let mut run = run(text, true);
    run.style.size = size;
    let mut p = FlowParagraph { id, line: LineHeight::Exact(height), runs: vec![run], ..FlowParagraph::default() };
    p.mark.size = size;
    p
}

/// A table of one column 150 pt wide whose rows are exactly `height` (EMU) with `texts` at `size`, each with rules above and below drawn as ibis-jtd
/// draws an Ichitaro table's rules: lines of the row (`FlowRow::lines`) on its top and bottom edges, the cells without borders.
fn table(texts: &[&str], size: u32, height: i64) -> FlowTable {
    FlowTable {
        id: 900,
        columns: vec![150 * 12_700],
        rows: texts
            .iter()
            .enumerate()
            .map(|(i, text)| FlowRow {
                id: 901 + i as u32,
                height: RowHeight::Exact(height),
                cells: vec![FlowCell { id: 950 + i as u32, span: 1, blocks: vec![Block::Paragraph(paragraph(1000 + i as u32, text, size, height))], ..Default::default() }],
                lines: [0, 10_000].into_iter().map(|y| FlowRowLine { x1: 0, y1: y, x2: 10_000, y2: y, border: line() }).collect(),
                cant_split: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The items of the first page of the open document with `body`, Ichitaro's (`ichitaro`) or not.
fn page(s: &mut Scenario, body: Vec<Block>, ichitaro: bool) -> Vec<Item> {
    s.with(|e, _| {
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = ichitaro.then_some(880);
        doc.body = body.clone();
        super::flow_layout::pages(&Arc::new(doc), &e.resources).pages[0].items.clone()
    })
}

/// D2: a row of exactly 14.73 pt with a line of 12 pt text, as ibis-jtd reads police 09's (the row and its paragraph's lines of the row's height): in an
/// Ichitaro document the baseline is 0.88 x 12 + (14.73 - 12) / 2 = 11.92 pt below the rule above it (Ichitaro's PDF: 11.88), the rule (14.73 - 12) / 2
/// = 1.365 pt above the top of the page's text, where the row starts. A Word document's row is where it was: its rule on the top of the text.
fn an_ichitaro_row_has_its_text_in_the_middle() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let top = s.with(|e, _| super::flow_layout::pt(e.flow().expect("a document").page.top));
    let body = vec![Block::Table(table(&["委任者"], 1200, 187_071)), Block::Paragraph(FlowParagraph { id: 2000, ..FlowParagraph::default() })];
    let rule_and_text = |s: &mut Scenario, ichitaro: bool| -> (f32, f32) {
        let items = page(s, body.clone(), ichitaro);
        let (texts, rules) = (baselines(&items), rules(&items));
        assert_eq!(texts.len(), 1, "one line of text: {texts:?}");
        (rules.iter().copied().fold(f32::MAX, f32::min), texts[0])
    };
    let (rule, text) = rule_and_text(&mut s, true);
    assert!((text - rule - 11.92).abs() < 0.1, "the baseline is 11.92 pt below the rule: {rule} {text}");
    assert!((top - rule - 1.365).abs() < 0.1, "the rule is 1.365 pt above the top of the text: {rule} {top}");
    let (rule, _) = rule_and_text(&mut s, false);
    assert!((rule - top).abs() < 0.01, "a Word document's rule is on the top of the text, as it was: {rule} {top}");
}

/// D6: between two paragraphs in lines of 16.80 pt of 10.48 pt text, a table of two rows of the same (madoguti's): in an Ichitaro document every line's
/// text is 16.80 pt below the one before it, in the table and after it, as it was; the rule above the table is (16.80 - 10.48) / 2 = 3.16 pt higher than
/// the table's first row's box was, 0.88 x 10.48 + 3.16 = 12.38 pt above that row's baseline. The underline of the second row's text is the text's,
/// not the box's: it stays under its baseline.
fn rows_alike_keep_their_text_and_lift_their_rules() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let (size, height) = (1048, 213_343);
    let mut rows = table(&["一の欄", "二の欄"], size, height);
    if let Block::Paragraph(p) = &mut rows.rows[1].cells[0].blocks[0] {
        p.runs[0].style.underline = true;
    }
    let body = vec![
        Block::Paragraph(paragraph(1, "前の行", size, height)),
        Block::Table(rows),
        Block::Paragraph(paragraph(2, "後の行", size, height)),
    ];
    let items = page(&mut s, body, true);
    let mut texts = baselines(&items);
    texts.sort_by(f32::total_cmp);
    texts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    assert_eq!(texts.len(), 4, "four lines of text: {texts:?}");
    for pair in texts.windows(2) {
        assert!((pair[1] - pair[0] - 16.80).abs() < 0.05, "the lines are 16.80 pt apart: {texts:?}");
    }
    let top = rules(&items).into_iter().fold(f32::MAX, f32::min);
    assert!((texts[1] - top - 12.38).abs() < 0.1, "the rule above the table is 12.38 pt above its first baseline: {top} {texts:?}");
    // The rules are on the rows' edges, lifted: 12.38 pt above a row's baseline and 16.80 - 12.38 = 4.42 below it. The underline is between.
    let under = rules(&items).into_iter().filter(|y| *y > texts[2] && *y < texts[2] + 3.0).count();
    assert_eq!(under, 1, "the underline is under the second row's baseline, as the text is: {:?} {texts:?}", rules(&items));
}

/// B7: on a page with a character grid that adds 0.96 pt to each character (alps 111's: 35 characters of 12 pt in 453.6 pt), the characters of a run on the
/// grid advance 12.96 pt and those of a run off it 12.0 pt; the lines are as far apart either way.
fn a_run_off_the_grid_goes_by_its_size() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let laid_out = |s: &mut Scenario, on_grid: bool| -> Vec<Item> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = Some(880);
            (doc.page.doc_grid_type, doc.page.char_space, doc.page.line_pitch) = (ibis_doc_model::DocGridType::LinesAndChars, Some(12_192), Some(222_504));
            // (A paragraph on the page's grid, as ibis-jtd reads one: `snap_to_grid` of a derived default is false,
            // and `mark.size` carries alps 111's 12 pt page grid base size (`K0290-grid-added-scale.md` R1-4).)
            let paragraph = |id| {
                let mut p = FlowParagraph { id, line: LineHeight::Exact(222_504), snap_to_grid: true, runs: vec![run("あいうえおかきくけこ", on_grid)], ..FlowParagraph::default() };
                p.mark.size = 1200;
                Block::Paragraph(p)
            };
            doc.body = vec![paragraph(1000), paragraph(1001)];
            super::flow_layout::pages(&Arc::new(doc), &e.resources).pages[0].items.clone()
        })
    };
    let measure = |items: &[Item]| -> (Vec<f32>, Vec<f32>) {
        let mut advances = Vec::new();
        let mut starts = Vec::new();
        for item in items {
            if let Item::Text { x, offsets, text, .. } = item {
                if text.trim().is_empty() {
                    continue;
                }
                starts.extend(offsets.iter().map(|o| x + o));
            }
        }
        starts.sort_by(f32::total_cmp);
        starts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        for pair in starts.windows(2).take(8) {
            advances.push(pair[1] - pair[0]);
        }
        (advances, baselines(items))
    };
    let (on, on_lines) = measure(&laid_out(&mut s, true));
    let (off, off_lines) = measure(&laid_out(&mut s, false));
    assert!(on.iter().all(|a| (a - 12.96).abs() < 0.05), "a run on the grid advances 12.96 pt: {on:?}");
    assert!(off.iter().all(|a| (a - 12.0).abs() < 0.05), "a run off the grid advances 12.0 pt: {off:?}");
    let gap = |lines: &[f32]| {
        let mut ys = lines.to_vec();
        ys.sort_by(f32::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        ys[1] - ys[0]
    };
    assert!((gap(&on_lines) - gap(&off_lines)).abs() < 0.01 && (gap(&on_lines) - 17.52).abs() < 0.05, "the lines are 17.52 pt apart either way: {on_lines:?} {off_lines:?}");
}

/// F7: a table of three rows of exactly 16.59 pt whose paragraphs grow as the page's grid lines do (houmukyoku 001188742's), the mark 10.49 pt, its second
/// row three spaces of `size`, then a paragraph. In an Ichitaro document the row is taller by what the spaces are larger than the mark: at 14.99 and
/// 20.01 pt the text after the table is 4.50 and 9.52 pt lower than at 10.49 (Ichitaro's PDFs of the copies: 4.56, 9.60), and the rule on the bottom of
/// the row with it; at 9 pt, smaller than the mark, not lower. A Word document's row stays as high.
fn a_row_is_taller_by_its_larger_text() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let height = 210_693;
    let after_table = |s: &mut Scenario, size: u32, ichitaro: bool| -> (f32, f32) {
        let mut rows = table(&["一", "　　　", "三"], 1049, height);
        for row in &mut rows.rows {
            if let Block::Paragraph(p) = &mut row.cells[0].blocks[0] {
                p.exact_line_grows = true;
            }
        }
        if let Block::Paragraph(p) = &mut rows.rows[1].cells[0].blocks[0] {
            p.runs[0].style.size = size;
        }
        let body = vec![Block::Table(rows), Block::Paragraph(paragraph(2, "後の行", 1049, height))];
        let items = page(s, body, ichitaro);
        let texts = baselines(&items);
        let mut edges = rules(&items);
        edges.sort_by(f32::total_cmp);
        edges.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        (texts.into_iter().fold(f32::MIN, f32::max), edges[2])
    };
    let (text, edge) = after_table(&mut s, 1049, true);
    for (size, lower) in [(1499, 4.50), (2001, 9.52), (900, 0.0)] {
        let (t, e) = after_table(&mut s, size, true);
        assert!((t - text - lower).abs() < 0.05, "at {size} the text after the table is {lower} pt lower: {text} {t}");
        assert!((e - edge - lower).abs() < 0.05, "at {size} the rule below the second row is {lower} pt lower: {edge} {e}");
    }
    let (word, _) = after_table(&mut s, 1049, false);
    let (t, _) = after_table(&mut s, 2001, false);
    assert!((t - word).abs() < 0.01, "a Word document's row is as high: {word} {t}");
}
