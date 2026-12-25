// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #469: a click on the line of a group (the bracket beside the grouped rows, above the grouped columns) closes that group, as
//! Excel does, without looking for its − button. Independent test design: `tasks/doc/test-design/issue-469.md` (T01–T12 + T13 from E1/E2).
//!
//! Where a line is: Excel's measured outline bar (`tasks/doc/requests/2026-11-24-291-outline-measure-result.md`, 100 %): the level `n` button
//! starts 2 px + 23 px × (n − 1) into the strip and its line is 2 px wide, 8 px into the button (`2 + 23 (n − 1) + 8 .. + 10`); the line runs
//! along the group's rows (columns). A test presses the middle of the line: 11 px + 23 px × (n − 1) into the strip.

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{Command, ProtectionAllowed, SheetCommand, SheetProtection};

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue469_t01_a_click_on_a_row_groups_line_closes_it", t01_row_line_closes),
        ("xlsx::issue469_t02_anywhere_along_the_line_first_middle_last", t02_anywhere_along_the_line),
        ("xlsx::issue469_t03_the_inner_line_closes_only_the_inner_group", t03_nested),
        ("xlsx::issue469_t04_a_click_on_a_column_groups_line_closes_it", t04_column_line_closes),
        ("xlsx::issue469_t05_a_click_where_no_line_is_does_nothing", t05_no_line_no_change),
        ("xlsx::issue469_t06_closing_by_the_line_is_one_undo_step", t06_undo_redo),
        ("xlsx::issue469_t07_the_other_groups_cells_and_selection_stay", t07_untouched),
        ("xlsx::issue469_t08_totals_above_the_line_still_closes_its_group", t08_summary_above),
        ("xlsx::issue469_t09_a_protected_sheet_refuses_as_the_button_does", t09_protected),
        ("xlsx::issue469_t10_the_closed_group_opens_by_its_plus_and_is_saved", t10_plus_and_save),
        ("xlsx::issue469_t11_a_group_of_one_row_and_a_group_at_row_1", t11_edges),
        ("xlsx::issue469_t12_pairs_of_axis_level_place_and_totals", t12_pairs),
        ("xlsx::issue469_t13_hit_width_matches_excel_5px_band", t13_hit_width_and_nested_gap),
    ]
}

fn new_sheet() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    for row in 1..=24 {
        s.click_cell(&format!("A{row}"));
        s.enter(&row.to_string(), "enter");
    }
    s
}

fn column_name(i: u32) -> String {
    ibis_doc_model::cell_name(i - 1, 0).trim_end_matches('1').to_string()
}

/// Group the rows (columns) `first..=last` (1-based) as a user does: rows by their cells in column A and データ > グループ化, columns by their
/// headers and the header's menu.
fn group(s: &mut Scenario, axis: Axis, first: u32, last: u32) {
    match axis {
        Axis::Rows => {
            s.click_cell(&format!("A{first}"));
            for _ in first..last {
                s.key("shift-down");
            }
            s.menu("xlsx.group");
        }
        Axis::Columns => {
            let a = s.header(&column_name(first));
            s.click(a);
            let b = s.header(&column_name(last));
            s.shift_click(b);
            s.header_menu(&column_name(first), "xlsx.header-group-columns");
        }
    }
    // Move selection to an ungrouped cell that stays visible in both `new_sheet()` and `xlsx-sales.xlsx` (without scrolling rows 3–6 off screen).
    s.click_cell("K11");
}

fn name(axis: Axis, i: u32) -> String {
    match axis {
        Axis::Rows => i.to_string(),
        Axis::Columns => column_name(i),
    }
}

fn is_hidden(s: &mut Scenario, axis: Axis, i: u32) -> bool {
    s.size_pt(&name(axis, i)) == 0.0
}

fn hidden_set(s: &mut Scenario, axis: Axis, upto: u32) -> Vec<u32> {
    (1..=upto).filter(|&i| is_hidden(s, axis, i)).collect()
}

/// The painted line start (offset into the outline strip, 2 px wide) for `level` (1-based) on the current sheet.
fn line_start(s: &mut Scenario, level: u32) -> (f32, f32) {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let b = crate::shell::sheet_metrics::outline_button_size(sheet);
        (2.0 + b * (level - 1) as f32 + (b / 2.0).floor() - 3.0, b)
    })
}

/// The middle of the line of level `level` at row (column) `i` (1-based).
fn on_line(s: &mut Scenario, axis: Axis, level: u32, i: u32) -> (f32, f32) {
    let (ox, oy) = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().origin);
    let (start, _) = line_start(s, level);
    let lane = start + 1.0;
    match axis {
        Axis::Rows => {
            let y = s.with(|e, _| e.cell_center(0, i - 1).expect("the row on screen").y);
            (ox + lane, f32::from(y))
        }
        Axis::Columns => {
            let x = s.with(|e, _| e.cell_center(i - 1, 0).expect("the column on screen").x);
            (f32::from(x), oy + lane)
        }
    }
}

fn snapshot(s: &mut Scenario) -> String {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        format!("{:?}|{:?}|{:?}", sheet.cells, sheet.outline_rows, sheet.outline_columns)
    })
}

/// T01 (R01): rows 3–6 grouped; a click on the line beside row 4 hides rows 3–6, as the − on row 7 does; rows 2 and 7 stay.
fn t01_row_line_closes() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 6);
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![3, 4, 5, 6], "the click on the line does not close rows 3–6");
}

/// T02 (R02): the line takes a click along all its length: beside the group's first row (where the hook is), its middle and its last row.
fn t02_anywhere_along_the_line() {
    for (where_, row) in [("first", 3), ("middle", 5), ("last", 8)] {
        let mut s = new_sheet();
        group(&mut s, Axis::Rows, 3, 8);
        let p = on_line(&mut s, Axis::Rows, 1, row);
        s.click(p);
        assert_eq!(hidden_set(&mut s, Axis::Rows, 12), (3..=8).collect::<Vec<_>>(), "a click on the line at its {where_} row ({row}) does not close the group");
    }
}

/// T03 (R03): rows 3–10 in a group and 5–7 in a group inside it: the level-2 line beside row 6 closes only 5–7; then the level-1 line beside
/// row 4 closes 3–10.
fn t03_nested() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 10);
    group(&mut s, Axis::Rows, 5, 7);
    let p = on_line(&mut s, Axis::Rows, 2, 6);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![5, 6, 7], "the inner line closes rows 5–7 only");
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), (3..=10).collect::<Vec<_>>(), "the outer line closes rows 3–10");
}

/// T04 (R04): columns C–F grouped; a click on the line above column D hides C–F.
fn t04_column_line_closes() {
    let mut s = new_sheet();
    group(&mut s, Axis::Columns, 3, 6);
    let p = on_line(&mut s, Axis::Columns, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Columns, 10), vec![3, 4, 5, 6], "the click on the line does not close columns C–F");
}

/// T05 (R05): a click in the outline strip where there is no line (beside a row that is in no group, in the level-2 lane of a level-1 group,
/// beside the summary row) changes nothing: no row hidden, the document and the selected cell the same.
fn t05_no_line_no_change() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 6);
    group(&mut s, Axis::Rows, 12, 14);
    let before = snapshot(&mut s);
    let cell = s.selected();
    let beside_row_1 = on_line(&mut s, Axis::Rows, 1, 1);
    let lane_2 = on_line(&mut s, Axis::Rows, 2, 4);
    let row_10 = on_line(&mut s, Axis::Rows, 1, 10);
    for (what, p) in [("beside row 1", beside_row_1), ("in the level-2 lane", lane_2), ("beside row 10, between the groups", row_10)] {
        s.click(p);
        assert!(hidden_set(&mut s, Axis::Rows, 20).is_empty(), "a click {what} hid rows");
        assert_eq!(snapshot(&mut s), before, "a click {what} changed the sheet");
        assert_eq!(s.selected(), cell, "a click {what} moved the selection");
    }
}

/// T06 (R06): closing by the line is one step: undo shows rows 3–6 again, redo hides them.
fn t06_undo_redo() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 6);
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![3, 4, 5, 6]);
    s.key("secondary-z");
    assert!(hidden_set(&mut s, Axis::Rows, 12).is_empty(), "undo does not show the rows again");
    s.key("secondary-shift-z");
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![3, 4, 5, 6], "redo does not hide them");
}

/// T07 (R07): what the click is not about stays: the other group (rows 12–14) open, the cells' values, the levels, the selected cell, the
/// columns' widths.
fn t07_untouched() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 6);
    group(&mut s, Axis::Rows, 12, 14);
    let values: Vec<_> = (1..=24).map(|r| s.value(&format!("A{r}"))).collect();
    let widths: Vec<f32> = (1..=6).map(|c| s.size_pt(&column_name(c))).collect();
    let levels = s.with(|e, _| sheet_of_slide(e.slide()).unwrap().outline_rows.clone());
    let cell = s.selected();
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 20), vec![3, 4, 5, 6]);
    assert_eq!((1..=24).map(|r| s.value(&format!("A{r}"))).collect::<Vec<_>>(), values, "the cells changed");
    assert_eq!((1..=6).map(|c| s.size_pt(&column_name(c))).collect::<Vec<_>>(), widths, "the columns' widths changed");
    assert_eq!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().outline_rows.clone()), levels, "the groups' levels changed");
    assert_eq!(s.selected(), cell, "the selection moved");
}

/// T08 (R08): with the totals above the details (データ > アウトラインの設定, `xlsx.outline-summary-below` off) the summary row is row 2 and the
/// line runs along rows 3–6: a click beside row 5 closes them.
fn t08_summary_above() {
    let mut s = new_sheet();
    s.menu("xlsx.outline-summary-below");
    group(&mut s, Axis::Rows, 3, 6);
    let p = on_line(&mut s, Axis::Rows, 1, 5);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![3, 4, 5, 6], "with the totals above, the line does not close the group");
}

/// T09 (R09): on a protected sheet that does not allow formatting rows the line closes nothing (the − is refused there too); when it allows it,
/// the line closes the group.
fn t09_protected() {
    for (allow, want) in [(false, Vec::<u32>::new()), (true, vec![3, 4, 5, 6])] {
        let mut s = new_sheet();
        group(&mut s, Axis::Rows, 3, 6);
        s.update(move |e, _, cx| {
            let sheet = e.current_slide;
            let protection = SheetProtection { allowed: ProtectionAllowed { select_locked: true, select_unlocked: true, format_rows: allow, ..Default::default() }, ..Default::default() };
            e.run_sheet(vec![Command::Sheet(SheetCommand::SetProtection { sheet, protection: Some(protection) })], cx);
        });
        let p = on_line(&mut s, Axis::Rows, 1, 4);
        s.click(p);
        assert_eq!(hidden_set(&mut s, Axis::Rows, 12), want, "protected, formatting rows allowed: {allow}");
    }
}

/// T10 (R10): the group closed by its line opens by the + on row 7 (where row 3 was), and a closed group is saved closed.
fn t10_plus_and_save() {
    // (A new document cannot be saved yet: an opened file, as #291 X10.)
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    group(&mut s, Axis::Rows, 3, 6);
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![3, 4, 5, 6]);
    s.save_as("issue469-t10.xlsx");
    let saved = s.reopen();
    let sheet = sheet_of_slide(&saved.slides[0]).expect("a sheet").clone();
    assert!((2..6).all(|i| sheet.rows.get(i) == Some(&0)), "rows 3–6 are not hidden in the saved book");
    let (ox, _) = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().origin);
    let (_, b) = line_start(&mut s, 1);
    let y = s.with(|e, _| e.cell_center(0, 6).expect("row 7 on screen").y);
    s.click((ox + 2.0 + b / 2.0, f32::from(y)));
    assert!(hidden_set(&mut s, Axis::Rows, 12).is_empty(), "the + does not open the group closed by its line");
}

/// T11 (R11, edges): a group of one row (row 4) closes by its line; a group from row 1 (rows 1–3) closes by its line beside row 1.
fn t11_edges() {
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 4, 4);
    let p = on_line(&mut s, Axis::Rows, 1, 4);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![4], "a group of one row");
    drop(s);
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 1, 3);
    let p = on_line(&mut s, Axis::Rows, 1, 1);
    s.click(p);
    assert_eq!(hidden_set(&mut s, Axis::Rows, 12), vec![1, 2, 3], "a group from row 1");
}

/// T12 (the design's 3): pairs of axis × level × where on the line × totals before or after.
fn t12_pairs() {
    // (axis, level, place: 0 first, 1 middle, 2 last, totals before)
    let pairs: [(Axis, u32, usize, bool); 6] = [
        (Axis::Rows, 1, 0, false),
        (Axis::Rows, 2, 1, true),
        (Axis::Rows, 1, 2, true),
        (Axis::Columns, 2, 0, true),
        (Axis::Columns, 1, 1, false),
        (Axis::Columns, 2, 2, false),
    ];
    for (n, (axis, level, place, before)) in pairs.into_iter().enumerate() {
        let mut s = new_sheet();
        if before {
            s.menu(if axis == Axis::Rows { "xlsx.outline-summary-below" } else { "xlsx.outline-summary-right" });
        }
        // Outer 3–10, inner 5–8: the level-2 group is 5–8.
        group(&mut s, axis, 3, 10);
        group(&mut s, axis, 5, 8);
        let (first, last) = if level == 1 { (3, 10) } else { (5, 8) };
        let at = [first, (first + last) / 2, last][place];
        let p = on_line(&mut s, axis, level, at);
        s.click(p);
        assert_eq!(hidden_set(&mut s, axis, 12), (first..=last).collect::<Vec<_>>(), "pair {n}: {axis:?}, level {level}, place {place}, totals before {before}");
    }
}

/// T13 (Excel 365 E1/E2 measured 5 px hit band `[line - 1, line + 4)` on both axes and nested gap miss).
fn t13_hit_width_and_nested_gap() {
    // Row line: painted at ox + line1..line1+2 (dx = 0, 1). Excel 365 hits dx = -1..=+3 and misses dx = -2, +4, hook far end +5, and gap between L1 and L2.
    let mut s = new_sheet();
    group(&mut s, Axis::Rows, 3, 10);
    group(&mut s, Axis::Rows, 5, 8);
    let (ox, _) = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().origin);
    let (l1, _) = line_start(&mut s, 1);
    let (l2, _) = line_start(&mut s, 2);
    let y6 = f32::from(s.with(|e, _| e.cell_center(0, 5).expect("row 6 on screen").y));
    let gap = (l1 + l2) / 2.0;
    for (label, x) in [("L1 dx=-2", ox + l1 - 2.0), ("L1 dx=+4", ox + l1 + 4.0), ("L1-L2 gap", ox + gap), ("L2 dx=-2", ox + l2 - 2.0), ("L2 dx=+4", ox + l2 + 4.0)] {
        s.click((x, y6));
        assert!(hidden_set(&mut s, Axis::Rows, 12).is_empty(), "row {label} (x={x}) must not close any group");
    }
    for (label, x, want) in [
        ("L1 dx=-1", ox + l1 - 1.0, (3..=10).collect::<Vec<_>>()),
        ("L1 dx=+3", ox + l1 + 3.0, (3..=10).collect::<Vec<_>>()),
        ("L2 dx=-1", ox + l2 - 1.0, (5..=8).collect::<Vec<_>>()),
        ("L2 dx=+3", ox + l2 + 3.0, (5..=8).collect::<Vec<_>>()),
    ] {
        s.click((x, y6));
        assert_eq!(hidden_set(&mut s, Axis::Rows, 12), want, "row {label} (x={x}) should close its group");
        s.key("secondary-z");
        assert!(hidden_set(&mut s, Axis::Rows, 12).is_empty(), "undo after {label}");
    }
    drop(s);

    // Column line: painted at oy + col_l1..col_l1+2 (dy = 0, 1). Hits dy = -1..=+3 and misses dy = -2, +4.
    let mut s = new_sheet();
    group(&mut s, Axis::Columns, 3, 6);
    let (_, oy) = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().origin);
    let (col_l1, _) = line_start(&mut s, 1);
    let x_d = f32::from(s.with(|e, _| e.cell_center(3, 0).expect("column D on screen").x));
    for (label, y) in [("col dy=-2", oy + col_l1 - 2.0), ("col dy=+4", oy + col_l1 + 4.0)] {
        s.click((x_d, y));
        assert!(hidden_set(&mut s, Axis::Columns, 10).is_empty(), "{label} must not close columns");
    }
    for (label, y) in [("col dy=-1", oy + col_l1 - 1.0), ("col dy=+3", oy + col_l1 + 3.0)] {
        s.click((x_d, y));
        assert_eq!(hidden_set(&mut s, Axis::Columns, 10), vec![3, 4, 5, 6], "{label} should close columns C–F");
        s.key("secondary-z");
        assert!(hidden_set(&mut s, Axis::Columns, 10).is_empty(), "undo after {label}");
    }
}
