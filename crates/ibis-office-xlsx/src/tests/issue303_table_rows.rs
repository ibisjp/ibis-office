// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #303: a row more at the bottom of a table. Design: `tasks/doc/test-design/303.md` (T1... are its numbers); the behaviour is Excel 365's
//! (`ListRows.Add` through COM on 2026-11-26): Tab in the bottom-right cell adds a row (above the 集計行, which moves down), the calculated column's formula and
//! the number format of the row above come with it, one Undo; the handle at the table's bottom-right corner is dragged to resize it.
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellRange, CellValue};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue303_t1_tab_in_the_bottom_right_cell_adds_a_row", t1_tab_adds_a_row),
        ("xlsx::issue303_t2_one_undo_takes_the_row_back", t2_undo),
        ("xlsx::issue303_t3_with_a_totals_row_the_row_comes_in_above_it", t3_totals_row),
        ("xlsx::issue303_t4_one_undo_takes_the_row_above_the_totals_back", t4_totals_undo),
        ("xlsx::issue303_t5_tab_elsewhere_does_not_change_the_table", t5_tab_elsewhere),
        ("xlsx::issue303_t6_the_new_row_has_the_table_style_and_the_number_format", t6_style),
        ("xlsx::issue303_t7_the_handle_dragged_down_adds_rows", t7_drag_down),
        ("xlsx::issue303_t8_the_handle_dragged_up_shrinks_and_not_past_the_heading", t8_drag_up),
        ("xlsx::issue303_t9_cells_pasted_under_the_table_take_it_in", t9_paste),
        ("xlsx::issue303_t10_the_grown_table_is_saved", t10_saved),
        ("xlsx::issue303_t11_text_from_another_app_pasted_under_the_table_takes_it_in", t11_external_text),
        ("xlsx::issue303_t12_cells_cut_and_pasted_under_the_table_take_it_in", t12_cut),
        ("xlsx::issue303_t13_values_pasted_under_the_table_take_it_in", t13_values),
        ("xlsx::issue303_t14_columns_pasted_right_of_the_table_take_it_in", t14_right),
        ("xlsx::issue303_t15_a_gap_or_the_diagonal_or_formats_alone_take_nothing", t15_no_growth),
        ("xlsx::issue303_t16_special_paste_of_values_takes_it_in", t16_special),
        ("xlsx::issue303_t17_undo_takes_the_growth_first_then_the_paste", t17_undo),
        ("xlsx::issue303_t18_columns_pasted_right_are_one_undo_step", t18_right_undo),
        ("xlsx::issue303_t19_the_saved_table_has_both_refs", t19_refs),
        ("xlsx::issue303_t20_the_paste_options_keep_the_growth", t20_options),
    ]
}

/// A new sheet with the table A1:C4 (headings 名・数・倍; 倍 a calculated column `=B2*2`); the numbers in B have the format `0.00`.
fn plain() -> Scenario {
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    for (cell, text) in [("A1", "名"), ("B1", "数"), ("C1", "倍"), ("A2", "a"), ("B2", "1"), ("A3", "b"), ("B3", "2"), ("A4", "c"), ("B4", "3")] {
        s.click_cell(cell);
        s.enter(text, "enter");
    }
    s.update(|e, _, cx| {
        e.make_table(CellRange { first_row: 0, last_row: 3, first_column: 0, last_column: 2 }, true, cx).unwrap();
    });
    s.click_cell("C2");
    s.enter("=B2*2", "enter");
    assert_eq!(s.formula("C4").as_deref(), Some("B4*2"), "the calculated column fills");
    s.update(|e, _, cx| {
        e.run_sheet(
            vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetFormat {
                sheet: e.current_slide,
                ranges: vec![CellRange { first_row: 1, last_row: 3, first_column: 1, last_column: 1 }],
                change: ibis_doc_model::sheet_command::StyleChange::NumberFormat("0.00".into()),
            })],
            cx,
        );
    });
    s
}

/// The sheet with a 集計行: Table1 = A1:C6 (headings Item・Qty・Twice, Twice calculated, 集計行 on row 6).
fn totals() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-table.xlsx");
    s.size(1200., 800.);
    s
}

fn range(s: &mut Scenario) -> CellRange {
    s.with(|e, _| e.current_sheet().unwrap().1.tables[0].range)
}

fn t1_tab_adds_a_row() {
    let mut s = plain();
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 3, first_column: 0, last_column: 2 });
    s.click_cell("C4");
    s.key("tab");
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 4, first_column: 0, last_column: 2 });
    assert_eq!(s.formula("C5").as_deref(), Some("B5*2"), "the calculated column's formula comes down");
    assert_eq!(s.selected(), "A5", "the cell goes to the first of the new row");
    assert_eq!(s.value("A5"), CellValue::Empty);
}

fn t2_undo() {
    let mut s = plain();
    s.click_cell("C4");
    s.key("tab");
    s.key("cmd-z");
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 3, first_column: 0, last_column: 2 });
    assert_eq!(s.formula("C5"), None);
    s.key("cmd-shift-z");
    assert_eq!(range(&mut s).last_row, 4);
    assert_eq!(s.formula("C5").as_deref(), Some("B5*2"));
}

fn t3_totals_row() {
    let mut s = totals();
    s.click_cell("C5");
    s.key("tab");
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 6, first_column: 0, last_column: 2 });
    let (totals_rows, header) = s.with(|e, _| {
        let t = &e.current_sheet().unwrap().1.tables[0];
        (t.totals_rows, t.header_rows)
    });
    assert_eq!((totals_rows, header), (1, 1));
    assert_eq!(s.shown("A7"), "Total", "the 集計行 moved down");
    assert_eq!(s.value("A6"), CellValue::Empty, "the new row is empty");
    assert!(s.formula("C6").is_some_and(|f| f.contains("Qty")), "the calculated column's formula comes down: {:?}", s.formula("C6"));
    assert_eq!(s.formula("B7").as_deref().map(|f| f.contains("SUBTOTAL")), Some(true));
    assert_eq!(s.selected(), "A6");
}

fn t4_totals_undo() {
    let mut s = totals();
    s.click_cell("C5");
    s.key("tab");
    s.key("cmd-z");
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 5, first_column: 0, last_column: 2 });
    assert_eq!(s.shown("A6"), "Total");
    assert_eq!(s.formula("C6"), None);
}

fn t5_tab_elsewhere() {
    let mut s = plain();
    s.click_cell("B4");
    s.key("tab");
    assert_eq!(range(&mut s).last_row, 3);
    assert_eq!(s.selected(), "C4");
    drop(s);
    let mut s = totals();
    s.click_cell("C6");
    s.key("tab");
    assert_eq!(range(&mut s).last_row, 5, "Tab in the 集計行 adds nothing");
}

fn t6_style() {
    let mut s = plain();
    s.click_cell("C4");
    s.key("tab");
    let (fill4, fill5, format5) = s.with(|e, _| {
        let sheet = e.current_sheet().unwrap().1;
        let fill = |r: u32| sheet.cell(r, 0).map(|c| sheet.styles[c.style as usize].fill);
        (fill(3), fill(4), sheet.cell(4, 1).map(|c| sheet.styles[c.style as usize].number_format.clone()))
    });
    assert_ne!(fill4, fill5, "the stripes go on");
    assert_eq!(format5.as_deref(), Some("0.00"), "the number format of the row above carries on");
}

/// The window position of the table's bottom-right corner (its handle is just inside it).
fn corner(s: &mut Scenario, last_column: u32, last_row: u32) -> (f32, f32) {
    s.with(move |e, _| {
        let a = e.cell_center(last_column, last_row).unwrap();
        let b = e.cell_center(last_column + 1, last_row + 1).unwrap();
        (f32::from(a.x + b.x) / 2.0, f32::from(a.y + b.y) / 2.0)
    })
}

fn center(s: &mut Scenario, column: u32, row: u32) -> (f32, f32) {
    s.with(move |e, _| {
        let a = e.cell_center(column, row).unwrap();
        (f32::from(a.x), f32::from(a.y))
    })
}

fn t7_drag_down() {
    let mut s = plain();
    s.click_cell("B2");
    let (cx, cy) = corner(&mut s, 2, 3);
    let to = center(&mut s, 2, 5);
    s.screenshot("issue303-before");
    s.drag((cx - 3.0, cy - 3.0), to);
    assert_eq!(range(&mut s), CellRange { first_row: 0, last_row: 5, first_column: 0, last_column: 2 });
    assert_eq!(s.formula("C6").as_deref(), Some("B6*2"));
    s.screenshot("issue303-after");
    s.key("cmd-z");
    assert_eq!(range(&mut s).last_row, 3, "one Undo");
}

fn t8_drag_up() {
    let mut s = plain();
    s.click_cell("B2");
    let (cx, cy) = corner(&mut s, 2, 3);
    let to = center(&mut s, 2, 2);
    s.drag((cx - 3.0, cy - 3.0), to);
    assert_eq!(range(&mut s).last_row, 2, "shrinks by one row");
    // Not past the headings: the table keeps its one row of data.
    s.click_cell("B2");
    let (cx, cy) = corner(&mut s, 2, 2);
    let to = center(&mut s, 2, 0);
    s.drag((cx - 3.0, cy - 3.0), to);
    assert_eq!(range(&mut s).last_row, 1);
}

fn t9_paste() {
    let mut s = plain();
    s.click_cell("A2");
    s.key("shift-down");
    s.key("shift-right");
    s.key("cmd-c");
    s.click_cell("A5");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_row, 5, "two rows pasted under the table");
    assert_eq!(s.value("A5"), CellValue::Text("a".into()), "the pasted value stays");
    assert_eq!(s.formula("C5").as_deref(), Some("B5*2"));
}

fn t10_saved() {
    let mut s = plain();
    s.click_cell("C4");
    s.key("tab");
    s.save_as("issue303.xlsx");
    let back = s.reopen();
    let t = &ibis_doc_model::sheet_calc::sheet_of_slide(back.slides.iter().find(|x| ibis_doc_model::sheet_calc::sheet_of_slide(x).is_some_and(|sh| !sh.tables.is_empty())).unwrap()).unwrap().tables[0];
    assert_eq!(t.range, CellRange { first_row: 0, last_row: 4, first_column: 0, last_column: 2 });
    assert_eq!(t.columns.len(), 3);
}

/// #303 reopened: a paste that is not a plain copy (text from another app, a cut, 値の貼り付け) under the table takes it in as the typed cell and the copied cells do.
fn t11_external_text() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x	5
y	6
".to_string())));
    s.click_cell("A5");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_row, 5, "two rows of text pasted under the table");
    assert_eq!(s.value("A6"), CellValue::Text("y".into()));
}

fn t12_cut() {
    let mut s = plain();
    s.click_cell("E2");
    s.enter("z", "enter");
    s.click_cell("E2");
    s.key("cmd-x");
    s.click_cell("A5");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_row, 4, "the cut cell under the table takes a row");
    assert_eq!(s.value("A5"), CellValue::Text("z".into()));
}

fn t13_values() {
    let mut s = plain();
    s.click_cell("A2");
    s.key("shift-down");
    s.key("cmd-c");
    s.click_cell("A5");
    s.key("cmd-shift-v");
    assert_eq!(range(&mut s).last_row, 5, "plain paste of two rows");
    s.key("cmd-z");
    assert_eq!(range(&mut s).last_row, 3, "one undo takes the paste and the rows back");
}

/// Excel 365 (Range.PasteSpecial, measured 2026-11-30): two columns of values pasted at D2 make the table A1:E4; the heading of a new column is its name.
fn t14_right() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("p	q
r	s
".to_string())));
    s.click_cell("D2");
    s.key("cmd-v");
    let r = range(&mut s);
    assert_eq!((r.last_column, r.last_row), (4, 3), "two columns pasted at D2");
    assert_eq!(s.value("D2"), CellValue::Text("p".into()));
}

/// Excel: a paste with a gap (A6), on the diagonal (D5) or of formats alone (A5) does not change the table.
fn t15_no_growth() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("p	q
".to_string())));
    for cell in ["A6", "D5"] {
        s.click_cell(cell);
        s.key("cmd-v");
        assert_eq!((range(&mut s).last_row, range(&mut s).last_column), (3, 2), "pasted at {cell}");
    }
    s.click_cell("A2");
    s.key("cmd-c");
    s.click_cell("A5");
    s.update(|e, _, cx| e.paste_special(crate::clipboard::PasteSpecial::Formats, cx));
    assert_eq!(range(&mut s).last_row, 3, "formats alone");
}

fn t16_special() {
    let mut s = plain();
    s.click_cell("A2");
    s.key("shift-down");
    s.key("cmd-c");
    s.click_cell("A5");
    s.update(|e, _, cx| e.paste_special(crate::clipboard::PasteSpecial::Values, cx));
    assert_eq!(range(&mut s).last_row, 5, "values pasted by 形式を選択して貼り付け");
}

/// Excel (Microsoft's 「テーブルの自動拡張を元に戻す」): after a paste that grew the table, the first Undo takes the growth back (the pasted values stay), the second the paste.
fn t17_undo() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x	5
y	6
".to_string())));
    s.click_cell("A5");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_row, 5);
    s.key("cmd-z");
    assert_eq!(range(&mut s).last_row, 3, "the first Undo: the table is as it was");
    assert_eq!(s.value("A5"), CellValue::Text("x".into()), "the pasted cells stay");
    s.key("cmd-z");
    assert!(matches!(s.value("A5"), CellValue::Empty), "the second Undo: the paste");
    s.key("cmd-shift-z");
    s.key("cmd-shift-z");
    assert_eq!(range(&mut s).last_row, 5, "Redo twice: pasted and grown");
}

/// Two columns pasted right of the table: one Undo step takes both columns back.
fn t18_right_undo() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("p	q
r	s
".to_string())));
    s.click_cell("D2");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_column, 4);
    s.key("cmd-z");
    assert_eq!(range(&mut s).last_column, 2, "one Undo: both columns");
    assert_eq!(s.value("D2"), CellValue::Text("p".into()));
}

/// The table saved after a growth by paste: `ref` and the filter's `ref` both name the grown range.
fn t19_refs() {
    let mut s = plain();
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x	5
y	6
".to_string())));
    s.click_cell("A5");
    s.key("cmd-v");
    let path = s.save_as("issue303-paste.xlsx");
    let zip = std::fs::read(&path).unwrap();
    let xml = ["xl/tables/table1.xml", "xl/tables/table2.xml"].iter().find_map(|name| ibis_formats::test_files::part_text(&zip, name)).expect("a table part");
    assert!(xml.contains("ref=\"A1:C6\""), "the table's ref and the filter's: {xml}");
    assert_eq!(xml.matches("ref=\"A1:C6\"").count(), 2, "ref of the table and of the autoFilter: {xml}");
}

/// 貼り付けのオプション: ⌘V grew the table; changing the paste to 値 keeps it grown.
fn t20_options() {
    let mut s = plain();
    s.click_cell("A2");
    s.key("shift-down");
    s.key("cmd-c");
    s.click_cell("A5");
    s.key("cmd-v");
    assert_eq!(range(&mut s).last_row, 5);
    s.update(|e, _, cx| e.repaste_as(crate::clipboard::PasteSpecial::Values, cx));
    assert_eq!(range(&mut s).last_row, 5, "still grown after the paste is changed to values");
}
