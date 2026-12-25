// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290 (`tasks/doc/test-design/K0290-table-look.md`): an Ichitaro document's tables are drawn as Ichitaro draws them. No grid lines on the screen,
//! whatever the switch (A1; a Word document's keep them, A2); each rule one rectangle, a ruled row's rule on the line of the cells' (A10); on the
//! screen, each rule one thickness and one shade along its length (A6). A document is Ichitaro's when its reader says where its exact lines' baselines
//! are (`FlowDocument::exact_line_baseline_em`, only `ibis-jtd` does).

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, BorderStyle, FlowBorder, FlowCell, FlowParagraph, FlowRow, FlowRowLine, FlowRun, FlowRunKind, FlowTable, Rgb, RowHeight};
use std::sync::Arc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0290_a1_an_ichitaro_table_has_no_grid_lines", an_ichitaro_table_has_no_grid_lines),
        ("docx::k0290_a10_a_rule_down_the_rows_is_one_rectangle", a_rule_down_the_rows_is_one_rectangle),
        ("docx::k0290_a6_a_rule_is_one_thickness_on_the_screen", a_rule_is_one_thickness_on_the_screen),
        ("docx::k0290_a9_an_ichitaro_cell_line_over_its_room_stands_over_both_sides", a_cell_line_over_its_room_stands_over_both_sides),
    ]
}

const PT: i64 = 12_700;
/// The window's width (points) of the screen's check.
const WIDTH: f32 = 1200.0;

fn line() -> FlowBorder {
    FlowBorder { width: 7_620, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None }
}

/// A table of columns `widths` (pt) and `rows` rows 20 pt high, its cells' sides `sides` (top, right, bottom, left).
fn table(widths: &[i64], rows: usize, sides: [Option<FlowBorder>; 4]) -> FlowTable {
    FlowTable {
        id: 900,
        columns: widths.iter().map(|w| w * PT).collect(),
        rows: (0..rows)
            .map(|r| FlowRow {
                id: 900 + r as u32,
                height: RowHeight::Exact(20 * PT),
                cells: widths
                    .iter()
                    .enumerate()
                    .map(|(c, _)| FlowCell { id: 950 + (r * widths.len() + c) as u32, span: 1, blocks: vec![Block::Paragraph(FlowParagraph { id: 1000 + (r * widths.len() + c) as u32, ..FlowParagraph::default() })], borders: sides, ..Default::default() })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The items of the first page of the open document with `table` as its body, Ichitaro's (`ichitaro`) or not.
fn page_items(s: &mut Scenario, table: &FlowTable, ichitaro: bool) -> Vec<Item> {
    s.with(|e, _| {
        assert!(e.resources.table_gridlines, "the grid lines are shown");
        let mut doc = (**e.flow().expect("a document")).clone();
        doc.exact_line_baseline_em = ichitaro.then_some(880);
        doc.body = vec![Block::Table(table.clone()), Block::Paragraph(FlowParagraph { id: 2000, ..FlowParagraph::default() })];
        super::flow_layout::pages(&Arc::new(doc), &e.resources).pages[0].items.clone()
    })
}

/// A1, A2: the cells of an Ichitaro table with no border have no side for the screen's grid lines with the switch on (`page_view` draws a grid line on
/// a bare side only); those of the same table in a Word document have.
fn an_ichitaro_table_has_no_grid_lines() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let t = table(&[100, 100], 3, [None; 4]);
    let bare = |items: &[Item]| items.iter().filter_map(|item| if let Item::Cell { bare, .. } = item { Some(*bare) } else { None }).collect::<Vec<u8>>();
    let ichitaro = bare(&page_items(&mut s, &t, true));
    assert_eq!(ichitaro.len(), 6, "the six cells are laid out");
    assert!(ichitaro.iter().all(|b| *b == 0), "no side of an Ichitaro cell is drawn as a grid line: {ichitaro:?}");
    assert!(bare(&page_items(&mut s, &t, false)).iter().all(|b| *b == 0xf), "a Word table's sides are all grid lines");
}

/// A10: the rule of each column's edge is one rectangle down the table, and a ruled row's rule on an edge (a share of the row in ten-thousandths:
/// 50 of 150 pt is 3333, a ten-thousandth short) is on the line of the cells' rule, not beside it.
fn a_rule_down_the_rows_is_one_rectangle() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut t = table(&[50, 100], 3, [None, Some(line()), None, Some(line())]);
    // The middle row is a ruled row: no cell borders, its rules drawn by the row.
    t.rows[1].cells.iter_mut().for_each(|cell| cell.borders = [None; 4]);
    t.rows[1].lines = [0, 3_333, 10_000].into_iter().map(|x| FlowRowLine { x1: x, y1: 0, x2: x, y2: 10_000, border: line() }).collect();
    let items = page_items(&mut s, &t, true);
    let vertical: Vec<(f32, f32, f32)> = items.iter().filter_map(|item| match item {
        Item::Rect { x, y, w, h, .. } if *w <= 2.0 && h > w => Some((*x, *y, y + h)),
        _ => None,
    }).collect();
    assert_eq!(vertical.len(), 3, "the three rules down the table are one rectangle each: {vertical:?}");
    for (_, from, to) in &vertical {
        // (The table's outer rules reach over the corners by half a rule: 60.6 pt.)
        assert!((to - from - 60.0).abs() <= 0.65, "each goes down the three rows: {vertical:?}");
    }
}

/// A6: tokushima 510969 at 100% and 237% (the zoom the user saw it at): each vertical rule of its table is one run of dark pixels as wide, from the same
/// pixel, in every row of pixels it goes down. The file is of the Ichitaro corpus (`test/ichitaro/corpus`, a copy of the public documents each machine
/// makes for itself, not in the test data's store): where it is not, the scenario says so and passes.
fn a_rule_is_one_thickness_on_the_screen() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/ichitaro/corpus/pref_tokushima_lg_jp_510969.jtd");
    if !file.exists() {
        eprintln!("k0290 A6: {} is not here; skipped", file.display());
        return;
    }
    let mut s = Scenario::open(&file.to_string_lossy());
    s.size(WIDTH, 900.0);
    let mut wrong = Vec::new();
    for zoom in [1.0f32, 2.37] {
        s.update(|e, window, cx| e.set_zoom(Some(zoom), window, cx));
        s.settle();
        // The table's rules on the page (points): vertical ones (x, top, bottom) and the heights of horizontal ones.
        let items = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages[0].items.clone());
        let vertical: Vec<(f32, f32, f32)> = items.iter().filter_map(|item| match item {
            Item::Rect { x, y, w, h, .. } if *w <= 2.0 && *h > 20.0 => Some((x + w / 2.0, *y, y + h)),
            _ => None,
        }).collect();
        let across: Vec<f32> = items.iter().filter_map(|item| match item {
            Item::Rect { y, w, h, .. } if *h <= 2.0 && *w > 20.0 => Some(y + h / 2.0),
            _ => None,
        }).collect();
        assert!(vertical.len() >= 4, "{zoom}: the table's vertical rules are found: {vertical:?}");
        let top = vertical.iter().map(|v| v.1).fold(f32::MAX, f32::min);
        s.update(|e, _, cx| e.scroll_into_view(0, top - 20.0, 200.0, cx));
        s.settle();
        let (origin, k) = s.with(|e, _| e.page_origin(0)).expect("the page shown");
        let (width, pixels) = s.picture();
        let scale = width as f32 / WIDTH;
        let height = (pixels.len() / 4 / width as usize) as i64;
        let dark = |px: i64, py: i64| {
            let i = (py as usize * width as usize + px as usize) * 4;
            px >= 0 && px < width as i64 && py >= 0 && py < height && pixels[i] < 128 && pixels[i + 1] < 128 && pixels[i + 2] < 128
        };
        let at = |x: f32, y: f32| (((f32::from(origin.x) + x * k) * scale).round() as i64, ((f32::from(origin.y) + y * k) * scale).round() as i64);
        for (x, from, to) in &vertical {
            let (cx, y0) = at(*x, *from);
            let (_, y1) = at(*x, *to);
            // The pixel rows down the rule, not near a horizontal rule (where the dark run is the crossing line's).
            let near_across = |py: i64| across.iter().any(|a| (at(*x, *a).1 - py).abs() <= 3);
            let mut runs = std::collections::BTreeSet::new();
            // Only the rows of pixels of the document's pane: below the ruler (140 pt down the window), above the scroll bar and the status bar
            // (60 pt from its bottom), which a rule going on past the window would meet.
            let (pane_top, pane_bottom) = ((140.0 * scale) as i64, height - (60.0 * scale) as i64);
            for py in (y0 + 3).max(pane_top)..(y1 - 3).min(pane_bottom) {
                if near_across(py) {
                    continue;
                }
                let Some(hit) = (0..=3).flat_map(|d| [cx - d, cx + d]).find(|px| dark(*px, py)) else {
                    runs.insert((-1, 0));
                    continue;
                };
                let (mut a, mut b) = (hit, hit);
                while dark(a - 1, py) {
                    a -= 1;
                }
                while dark(b + 1, py) {
                    b += 1;
                }
                runs.insert((a, b - a + 1));
            }
            if runs.len() > 1 {
                wrong.push(format!("{}%: the rule at x {x:.2} pt is drawn as {runs:?} (start, width in pixels)", zoom * 100.0));
            }
        }
        s.screenshot(&format!("k0290-a6-{}", (zoom * 100.0).round()));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A9: a line of an Ichitaro cell that is over its room by a closing bracket at its end keeps the bracket (it hangs) and stands with half of what it is
/// over on each side (Ichitaro's PDFs of tokushima 510969's age cell and two copies, `FlowLayouter::ichitaro_cell_overflow`); the same cell of a Word
/// document breaks the line before the bracket's character.
fn a_cell_line_over_its_room_stands_over_both_sides() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    // (A 54 pt column: 「（あいう）」 of 12 pt is 6 pt over it, less than the bracket, as the age cell is 5.63 pt over by its bracket.)
    let mut t = table(&[54], 1, [None, Some(line()), None, Some(line())]);
    t.rows[0].height = RowHeight::AtLeast(20 * PT);
    let mut run = FlowRun { kind: FlowRunKind::Text("（あいう）".into()), ..FlowRun::default() };
    run.style.size = 1200;
    run.style.east_asian_font = Some("ＭＳ 明朝".into());
    if let Block::Paragraph(p) = &mut t.rows[0].cells[0].blocks[0] {
        // As ibis-jtd reads a paragraph: justified, with kinsoku and hanging punctuation.
        (p.align, p.kinsoku, p.overflow_punct) = (ibis_doc_model::FlowAlign::Justify, true, true);
        p.runs.push(run);
    }
    let texts = |items: &[Item]| -> Vec<(f32, f32, f32)> {
        items.iter().filter_map(|item| match item {
            Item::Text { x, y, offsets, text, .. } if !text.trim().is_empty() => Some((*x, *y, x + offsets.last().copied().unwrap_or(0.0) + 12.0)),
            _ => None,
        }).collect()
    };
    // (On a character grid, as ibis-jtd reads the page of an Ichitaro document: tokushima 510969 has one of 11.34 pt.)
    let laid_out = |s: &mut Scenario, ichitaro: bool| -> Vec<Item> {
        s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.exact_line_baseline_em = ichitaro.then_some(880);
            (doc.page.doc_grid_type, doc.page.char_space) = (ibis_doc_model::DocGridType::LinesAndChars, Some(ibis_doc_model::Emu::default()));
            doc.body = vec![Block::Table(t.clone()), Block::Paragraph(FlowParagraph { id: 2000, ..FlowParagraph::default() })];
            super::flow_layout::pages(&Arc::new(doc), &e.resources).pages[0].items.clone()
        })
    };
    let items = laid_out(&mut s, true);
    let edge = items.iter().filter_map(|item| match item {
        Item::Rect { x, w, h, .. } if *w <= 2.0 && h > w => Some(x + w / 2.0),
        _ => None,
    }).fold(f32::MAX, f32::min);
    let laid = texts(&items);
    let lines: std::collections::BTreeSet<i32> = laid.iter().map(|t| (t.1 * 10.0).round() as i32).collect();
    assert_eq!(lines.len(), 1, "one line: {laid:?}");
    let (from, to) = (laid.iter().map(|t| t.0).fold(f32::MAX, f32::min), laid.iter().map(|t| t.2).fold(f32::MIN, f32::max));
    let over = (to - from) - 54.0;
    assert!(over > 1.0, "the line is over its room: {laid:?}");
    assert!((from - (edge - over / 2.0)).abs() < 0.5, "it starts half its overflow before the cell's edge {edge}: {laid:?}");
    let word = texts(&laid_out(&mut s, false));
    let lines: std::collections::BTreeSet<i32> = word.iter().map(|t| (t.1 * 10.0).round() as i32).collect();
    assert_eq!(lines.len(), 2, "a Word cell breaks the line: {word:?}");
}
