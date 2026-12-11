// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #291 (2026-12-05): the − / + buttons of the outline stay inside their total row (column), off the rows, columns and headers around them, and the
//! group's line stops before the button (Excel 365 at 96 DPI, `tasks/doc/test-design/issue-291.md` 8.2; X15-X17, X20-X22).
//!
//! The book is Excel's sample of the design: rows of 13.5 pt (18 px at 100 %), rows 2-4 and 6-8 grouped (totals 5 and 9), columns C-E grouped (total F).
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{Command, SheetCommand};

use super::SheetSteps;
use crate::ext::*;
use crate::headers::HeaderGeometry;
use crate::outline_gutter::{OutlineAction, OutlineButton};
use crate::shell::scenario::Scenario;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue291_x15_row_buttons_stay_inside_their_row_and_the_line_stops_at_them", x15_rows),
        ("xlsx::issue291_x16_column_buttons_stay_inside_their_column_and_off_the_header", x16_columns),
        ("xlsx::issue291_x17_plus_buttons_of_collapsed_groups_do_not_touch_the_headers", x17_collapsed),
        ("xlsx::issue291_x20_tall_and_short_summary_rows", x20_tall_and_short),
        ("xlsx::issue291_x21_a_narrow_summary_column", x21_narrow_column),
        ("xlsx::issue291_x22_gap_between_the_buttons_and_the_row_header", x22_gap),
    ]
}

const PT: i64 = ibis_doc_model::EMU_PER_POINT;

fn size(s: &mut Scenario, axis: Axis, first: u32, last: u32, emu: i64) {
    s.update(move |e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetSize { sheet, axis, first, last, size: emu })], cx);
    });
    s.settle();
}

fn book(zoom: f32) -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    for row in 1..=12 {
        s.click_cell(&format!("A{row}"));
        s.enter(&row.to_string(), "enter");
    }
    size(&mut s, Axis::Rows, 0, 30, PT * 27 / 2);
    for (first, last) in [(2, 4), (6, 8)] {
        s.click_cell(&format!("A{first}"));
        for _ in first..last {
            s.key("shift-down");
        }
        s.menu("xlsx.group");
    }
    let c = s.header("C");
    s.click(c);
    let e = s.header("E");
    s.shift_click(e);
    s.header_menu("C", "xlsx.header-group-columns");
    if zoom != 1.0 {
        s.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
    }
    // Back to the top left (the zoom keeps the selection in view, which scrolls rows 1-5 away at 200 %).
    s.key("ctrl-home");
    s.settle();
    s
}

fn geometry(s: &mut Scenario) -> HeaderGeometry {
    s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().clone())
}

fn toggle(g: &HeaderGeometry, axis: Axis, first: u32) -> OutlineButton {
    *g.outline_buttons
        .iter()
        .find(|b| matches!(b.action, OutlineAction::Toggle { axis: a, first: f, .. } if a == axis && f == first))
        .unwrap_or_else(|| panic!("the button of the group from {first} ({axis:?}): {:?}; rows {:?}", g.outline_buttons, g.rows))
}

fn span(g: &HeaderGeometry, axis: Axis, index: u32) -> (f32, f32) {
    let list = if axis == Axis::Rows { &g.rows } else { &g.columns };
    list.iter().find(|r| r.0 == index).map(|r| (r.1, r.2)).expect("on screen")
}

fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The button inside its row: from the row's top to its grid line (its last pixel), and no line in it.
fn row_button_inside(g: &HeaderGeometry, first: u32, total: u32, what: &str) -> OutlineButton {
    let b = toggle(g, Axis::Rows, first);
    let (top, bottom) = span(g, Axis::Rows, total);
    assert!(b.rect.1 >= top && b.rect.1 + b.rect.3 <= bottom - 1.0, "{what}: the button {:?} is inside row {} ({top}..{bottom}, its grid line at {})", b.rect, total + 1, bottom - 1.0);
    for line in &g.outline_lines {
        assert!(!overlaps(*line, b.rect), "{what}: the line {line:?} runs into the button {:?}", b.rect);
    }
    b
}

/// X15: at 100 % and 200 %, the − of rows 5 and 9 inside those rows, the lines stopping above them (on the total row's top grid line at the lowest).
fn x15_rows() {
    for zoom in [1.0, 2.0] {
        let mut s = book(zoom);
        let g = geometry(&mut s);
        for (first, total) in [(1, 4), (5, 8)] {
            let what = format!("X15 {}% row {}", zoom * 100.0, total + 1);
            let b = row_button_inside(&g, first, total, &what);
            let (top, bottom) = span(&g, Axis::Rows, total);
            // An 18 px row (36 at 200 %) is no lower than the button's 17 px: the button fills the row inside its grid lines (Excel 316..332 in 315..333).
            assert_eq!(b.rect.1, top, "{what}: from the row's top");
            assert!(bottom - 1.0 - (b.rect.1 + b.rect.3) <= 1.0, "{what}: to the grid line");
            for line in g.outline_lines.iter().filter(|l| l.0 < b.rect.0 + b.rect.2 && b.rect.0 < l.0 + l.2) {
                assert!(line.1 + line.3 <= top || line.1 >= bottom, "{what}: a line {line:?} in the button's column reaches into the total row {top}..{bottom}");
            }
        }
    }
}

/// X16: the − of column F inside F (left of its grid line), above the column headers; the line ends at its left edge.
fn x16_columns() {
    for zoom in [1.0, 2.0] {
        let mut s = book(zoom);
        let g = geometry(&mut s);
        let b = toggle(&g, Axis::Columns, 2);
        let (left, right) = span(&g, Axis::Columns, 5);
        let what = format!("X16 {}%", zoom * 100.0);
        assert!(b.rect.0 >= left && b.rect.0 + b.rect.2 <= right - 1.0, "{what}: the button {:?} inside F ({left}..{right})", b.rect);
        let middle = (left + right - 1.0) / 2.0;
        assert!((b.rect.0 + b.rect.2 / 2.0 - middle).abs() <= 1.0, "{what}: at F's middle");
        let headers_top = g.origin.1 + g.outline.1;
        assert!(b.rect.1 + b.rect.3 <= headers_top, "{what}: above the column headers ({headers_top})");
        for line in &g.outline_lines {
            assert!(!overlaps(*line, b.rect), "{what}: the line {line:?} runs into the button {:?}", b.rect);
        }
        let reach = g.outline_lines.iter().filter(|l| l.3 <= 2.0 && l.2 > 6.0).map(|l| l.0 + l.2).fold(0.0, f32::max);
        assert!((b.rect.0 - reach).abs() <= 1.0, "{what}: the line ends at the button's left edge ({reach} for {})", b.rect.0);
    }
}

/// X17: level 1 of both (the groups hidden): the + of rows 5 and 9 inside those rows, below the column headers; the + of F above them.
fn x17_collapsed() {
    let mut s = book(1.0);
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::ShowOutlineLevel { sheet, axis: Axis::Rows, level: 1 }),
                Command::Sheet(SheetCommand::ShowOutlineLevel { sheet, axis: Axis::Columns, level: 1 }),
            ],
            cx,
        );
    });
    s.settle();
    let g = geometry(&mut s);
    let headers_bottom = g.rows.first().map(|r| r.1).unwrap();
    for (first, total) in [(1, 4), (5, 8)] {
        let b = row_button_inside(&g, first, total, &format!("X17 row {}", total + 1));
        assert!(matches!(b.action, OutlineAction::Toggle { hide: false, .. }), "X17: a + (it shows the group)");
        assert!(b.rect.1 >= headers_bottom, "X17: below the column headers");
    }
    let b = toggle(&g, Axis::Columns, 2);
    let (left, right) = span(&g, Axis::Columns, 5);
    assert!(b.rect.0 >= left && b.rect.0 + b.rect.2 <= right - 1.0, "X17: the + of F inside F");
    assert!(b.rect.1 + b.rect.3 <= g.origin.1 + g.outline.1, "X17: the + of F above the column headers");
    assert!(b.rect.0 >= g.row_numbers.1, "X17: the + of F right of the row numbers");
}

/// X20: row 5 of 60 pt: the − at the row's middle, whole (Excel's row of 30 pt, 40 px, had it 11 px down); row 9 of 9 pt (12 px): the − cut to the row, not over rows 8 and 10.
fn x20_tall_and_short() {
    for zoom in [1.0, 2.0] {
        let mut s = book(zoom);
        size(&mut s, Axis::Rows, 4, 4, PT * 60);
        size(&mut s, Axis::Rows, 8, 8, PT * 9);
        s.key("ctrl-home");
        s.settle();
        let g = geometry(&mut s);
        let what = format!("X20 {}%", zoom * 100.0);
        let tall = row_button_inside(&g, 1, 4, &format!("{what} row 5"));
        let (top, bottom) = span(&g, Axis::Rows, 4);
        let expected = top + ((bottom - 1.0 - top - tall.rect.3) / 2.0).floor();
        assert!((tall.rect.1 - expected).abs() <= 1.0, "{what}: the − of the tall row at its middle ({} for {expected})", tall.rect.1);
        assert!(tall.rect.1 > top && tall.rect.3 == tall.rect.2, "{what}: the − of the tall row ({top}..{bottom}) is whole and not at its top: {:?}", tall.rect);
        let short = row_button_inside(&g, 5, 8, &format!("{what} row 9"));
        let (top, bottom) = span(&g, Axis::Rows, 8);
        assert_eq!((short.rect.1, short.rect.1 + short.rect.3), (top, bottom - 1.0), "{what}: the − of the short row cut to it");
    }
}

/// X21: column F 1.5 characters wide (16 px): the − inside F, not over E or G.
fn x21_narrow_column() {
    let mut s = book(1.0);
    size(&mut s, Axis::Columns, 5, 5, 16 * 9525);
    let g = geometry(&mut s);
    let b = toggle(&g, Axis::Columns, 2);
    let (left, right) = span(&g, Axis::Columns, 5);
    assert!(b.rect.0 >= left && b.rect.0 + b.rect.2 <= right - 1.0, "X21: the − {:?} inside F ({left}..{right})", b.rect);
    for line in &g.outline_lines {
        assert!(!overlaps(*line, b.rect), "X21: the line {line:?} runs into the button {:?}", b.rect);
    }
}

/// X22: the row strip is b x the level buttons + 5 px, and the last level button ends 3 px before the row numbers (Excel 100 %: 27..43, the numbers from 47).
fn x22_gap() {
    let mut s = book(1.0);
    let g = geometry(&mut s);
    let levels: Vec<OutlineButton> = g.outline_buttons.iter().copied().filter(|b| matches!(b.action, OutlineAction::Level { axis: Axis::Rows, .. })).collect();
    assert_eq!(levels.len(), 2, "X22: two levels, two buttons");
    let b = levels[0].rect.2;
    assert_eq!(g.outline.0, b * 2.0 + 5.0, "X22: the strip is b x 2 + 5");
    let end = levels.iter().map(|l| l.rect.0 + l.rect.2).fold(0.0, f32::max);
    assert!(g.row_numbers.0 - end >= 3.0, "X22: the buttons end {end}, the row numbers start {}", g.row_numbers.0);
    // Three levels: one group inside the first.
    s.click_cell("A3");
    s.key("shift-down");
    s.menu("xlsx.group");
    s.click_cell("G11");
    s.settle();
    let g = geometry(&mut s);
    let levels: Vec<OutlineButton> = g.outline_buttons.iter().copied().filter(|b| matches!(b.action, OutlineAction::Level { axis: Axis::Rows, .. })).collect();
    assert_eq!(levels.len(), 3);
    assert_eq!(g.outline.0, b * 3.0 + 5.0, "X22: the strip is b x 3 + 5");
    let end = levels.iter().map(|l| l.rect.0 + l.rect.2).fold(0.0, f32::max);
    assert!(g.row_numbers.0 - end >= 3.0, "X22: three levels: the buttons end {end}, the row numbers start {}", g.row_numbers.0);
}
