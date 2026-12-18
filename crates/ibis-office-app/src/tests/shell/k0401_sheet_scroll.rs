// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #401 (test design tasks/doc/test-design/issue-401-web-scroll-memory.md T13, S2): a big sheet scrolled from the top to the bottom and back keeps a bounded number of
//! the parts of its layout (`SheetLayout::parts`, 64 rows each) and of the lines shaped for measuring (`SHAPED_TEXTS`), not one for every part and line scrolled past: the memory
//! (the wasm's linear memory in the browser, which never shrinks) does not grow with the distance scrolled. Before, every part made was kept until the sheet was laid out again.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0401_sheet_scroll_keeps_a_bounded_number_of_layout_parts", sheet_scroll_keeps_a_bounded_number_of_layout_parts as fn())]
}

const ROWS: usize = 100_000;
const COLUMNS: usize = 20;
/// The parts the screen shows (a 900 point window shows about 45 rows: one part or two) and the few kept around them for the next scroll: the bound of the design (T13).
const PARTS_BOUND: usize = 16;

fn sheet_scroll_keeps_a_bounded_number_of_layout_parts() {
    use std::fmt::Write as _;
    let path = crate::shell::scenario::repo_root().join("target/scenario-input/k0401-big.csv");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    // Made data: a word of a fixed list and numbers, different in every cell (so that every row has lines of its own to shape).
    let words = ["Item", "North", "South", "Total", "East", "West"];
    let mut csv = String::with_capacity(ROWS * COLUMNS * 10);
    for r in 0..ROWS {
        for c in 0..COLUMNS {
            if c > 0 {
                csv.push(',');
            }
            if c % 4 == 0 {
                write!(csv, "{}{r}", words[(r + c) % words.len()]).expect("text");
            } else {
                write!(csv, "{}.{}", r * 7 + c, (r + c) % 100).expect("text");
            }
        }
        csv.push('\n');
    }
    crate::shell::scenario::write_input(&path, csv).expect("the CSV");
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1200., 900.);
    s.settle();
    let at = (600., 450.);
    // The parts and lines other sheets' layouts keep (a scenario run before this one leaves its own): this sheet's are those over them.
    let (base_parts, base_shaped) = crate::xlsx::sheet_view::kept_counts();
    let mut most = (0, 0);
    let mut deepest = 0f32;
    let mut frames = 0;
    // Down to the bottom and back to the top: a wheel event of 4,000 points (about 200 rows) at a time, each drawn.
    for (direction, steps) in [(-4000.0, 520), (4000.0, 520)] {
        for _ in 0..steps {
            s.wheel(at, direction);
            deepest = deepest.max(-s.with(|e, _| f32::from(e.workspace_scroll.offset().y)));
            frames += 1;
            if frames % 100 == 0 {
                let (parts, shaped) = crate::xlsx::sheet_view::kept_counts();
                eprintln!("K0401 frame {frames}: {parts} parts, {shaped} shaped lines kept");
                most = (most.0.max(parts.saturating_sub(base_parts)), most.1.max(shaped.saturating_sub(base_shaped)));
            }
        }
    }
    // The rows are 15 points or more: the view went most of the way down the sheet.
    assert!(deepest > (ROWS as f32) * 15.0 * 0.8, "the view went down the sheet ({deepest} points)");
    assert!(s.with(|e, _| f32::from(e.workspace_scroll.offset().y)) > -1.0, "and back to the top");
    let (parts, shaped) = crate::xlsx::sheet_view::kept_counts();
    eprintln!("K0401 at the end: {parts} parts, {shaped} shaped lines kept; most {most:?}");
    assert!(most.0 <= PARTS_BOUND, "the parts kept stay near those in view, not one for every part scrolled past ({} of {} in the sheet)", most.0, ROWS / 64);
    // The lines shaped for measuring: those of the parts kept (a part of 64 rows of 20 columns has 1,280 cells), not every line scrolled past.
    assert!(most.1 <= PARTS_BOUND * 64 * COLUMNS, "the lines kept shaped stay those of the parts kept ({} lines)", most.1);
}
