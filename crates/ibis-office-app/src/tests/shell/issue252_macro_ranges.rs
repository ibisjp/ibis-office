// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #252: a macro changes the sheet and the cells it names, and nothing else
//! (`tasks/doc/test-design/issue252-0814-macro-ranges.md`). Every scenario compares all the cells of all the sheets, the hidden ones too.

use std::collections::BTreeMap;

use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, ShapeId, ShapeKind, Sheet, SheetCommand, SlideId, StyleChange};
use ibis_office_xlsx::ext::*;
use ibis_office_xlsx::vba_bridge::{self, VbaRunError};
use ibis_office_xlsx::vba_loader::{self, VbaCallError, VbaRuntime};
use ibis_office_xlsx::vba_ui::VbaUserFormControl;
use serde_json::json;

use super::Scenario;

const DIR: &str = "test/fixtures/issue252-macro-ranges";
/// The books whose shown worksheets are Data and Summary, whatever is before, between and after them.
const BOOKS: [&str; 7] = ["plain", "hidden-first", "hidden-middle", "hidden-last", "hidden-two", "very-hidden-first", "chart-first"];
const SHOWN: [&str; 2] = ["Data", "Summary"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue252_ranges_a1_a_sheet_is_read_and_written_by_its_name", a1_by_name),
        ("shell::issue252_ranges_a2_the_active_sheet_is_the_one_shown", a2_active_sheet),
        ("shell::issue252_ranges_a3_rows_names_and_deletion_reach_the_named_sheet", a3_structure),
        ("shell::issue252_ranges_a4_an_added_sheet_takes_its_own_cells", a4_added_sheet),
        ("shell::issue252_ranges_a5_the_first_sheet_by_number", a5_by_number),
        ("shell::issue252_ranges_b1_insert_and_delete_of_a_part_of_lines_are_refused", b1_part_refused),
        ("shell::issue252_ranges_b2_nothing_moves_when_the_macro_goes_on_after_the_error", b2_resume_next),
        ("shell::issue252_ranges_b3_whole_rows_and_columns_are_inserted_and_deleted", b3_whole_lines),
        ("shell::issue252_ranges_c1_clearing_reaches_every_used_cell", c1_clear_all),
        ("shell::issue252_ranges_c2_clearing_keeps_or_takes_the_format", c2_formats),
        ("shell::issue252_ranges_c3_cells_written_by_the_same_macro_are_cleared", c3_same_macro),
        ("shell::issue252_ranges_n1_a_number_counts_the_hidden_sheets", n1_number_counts_hidden),
        ("shell::issue252_ranges_n2_a_hidden_sheet_is_read_and_not_changed", n2_hidden_not_changed),
        ("shell::issue252_ranges_n3_a_sheet_is_added_before_the_active_one_with_a_free_name", n3_added_place_and_name),
        ("shell::issue252_ranges_n4_a_sheet_is_added_beside_the_one_named", n4_added_beside),
        ("shell::issue252_ranges_h1_what_the_book_cannot_take_is_refused", h1_refused),
        ("shell::issue252_ranges_h2_a_threaded_comment_is_never_lost_silently", h2_threaded_comment),
        ("shell::issue252_ranges_h3_activate_and_select_are_followed", h3_activate),
        ("shell::issue252_ranges_r1_a_recorded_macro_names_the_edited_sheet", r1_recorder),
        ("shell::issue252_ranges_f1_a_form_that_cannot_write_says_so", f1_form),
        ("shell::issue252_ranges_w1_a_held_sheet_stays_the_same_sheet", w1_held_sheet),
        ("shell::issue252_ranges_w2_a_held_deleted_sheet_is_an_error", w2_held_deleted),
        ("shell::issue252_ranges_k1_a_code_name_is_the_files", k1_code_name),
        ("shell::issue252_ranges_k2_a_code_name_after_the_sheets_changed_is_refused", k2_code_name_after_change),
        ("shell::issue252_ranges_k3_a_sheet_without_a_code_name_has_none", k3_no_code_name),
        ("shell::issue252_ranges_w3_a_name_of_a_deleted_sheet_is_an_error", w3_name_of_deleted),
        ("shell::issue252_ranges_v1_a_text_given_to_value_is_read_as_excel_does", v1_value_text),
        ("shell::issue252_ranges_p1_a_held_range_follows_its_cells", p1_held_ranges),
        ("shell::issue252_ranges_p2_for_each_over_rows_deleted_on_the_way", p2_for_each_deleting),
        ("shell::issue252_ranges_j1_sort_and_autofill_of_formulas_are_refused", j1_sort_autofill),
        ("shell::issue252_ranges_j2_a_formula_never_becomes_its_value_silently", j2_formulas_kept),
    ]
}

type Cells = BTreeMap<(u32, u32), String>;
type Book = BTreeMap<String, Cells>;

fn runtime() -> VbaRuntime {
    vba_loader::load_from_path(&crate::scenario_list::vba_dll::path()).expect("load ibis_vba")
}

fn open(book: &str) -> Scenario {
    let mut s = Scenario::open(&format!("{DIR}/{book}.xlsx"));
    s.settle();
    s
}

fn text(t: &str) -> String {
    format!("{:?}", CellValue::Text(t.into()))
}

fn number(n: f64) -> String {
    format!("{:?}", CellValue::Number(n))
}

/// A formula's cell has the formula after its value, so that one turned into its value is seen.
fn cells_of(sheet: &Sheet) -> Cells {
    sheet
        .cells
        .iter()
        .filter(|c| c.value != CellValue::Empty || c.formula.is_some())
        .map(|c| ((c.row, c.column), c.formula.as_ref().map_or_else(|| format!("{:?}", c.value), |f| formula_cell(&c.value, f))))
        .collect()
}

fn formula_cell(value: &CellValue, formula: &str) -> String {
    format!("{value:?} ={}", formula.trim_start_matches('='))
}

/// The filled cells of every worksheet by the sheet's name, the hidden sheets' too. The page of a sheet is found by its id.
fn book(s: &mut Scenario) -> Book {
    s.with(|e, _| {
        let pres = e.presentation();
        let wb = pres.workbook.as_deref().expect("a workbook");
        wb.sheets
            .iter()
            .filter(|w| !w.other)
            .map(|w| {
                let cells = match w.slide {
                    Some(id) => {
                        let slide = pres.slides.iter().find(|p| p.id == id).expect("the sheet's page");
                        slide.shapes.iter().find_map(|sh| if let ShapeKind::Sheet(sheet) = &sh.kind { Some(cells_of(sheet)) } else { None }).expect("the page's cells")
                    }
                    None => cells_of(w.hidden.as_deref().expect("a hidden sheet's cells")),
                };
                (w.name.clone(), cells)
            })
            .collect()
    })
}

fn slide_named(s: &mut Scenario, name: &str) -> SlideId {
    s.with(|e, _| e.presentation().workbook.as_deref().and_then(|wb| wb.sheets.iter().find(|w| w.name == name)).and_then(|w| w.slide)).expect("a shown sheet")
}

fn show(s: &mut Scenario, name: &str) {
    let id = slide_named(s, name);
    s.update(move |e, window, cx| e.select_slide(id, window, cx));
    s.settle();
}

/// Runs `body` as a macro.
fn run(s: &mut Scenario, rt: &VbaRuntime, body: &str) -> Result<(), VbaRunError> {
    let mods = json!({ "modules": [{ "name": "M", "kind": "standard", "source": format!("Public Sub Main()\n{body}\nEnd Sub\n") }] });
    let result = s.update(|e, _, cx| vba_bridge::run_macro_in_editor(e, rt, None, Some(&mods), "proc", "Main", cx)).map(|_| ());
    s.settle();
    result
}

fn undo(s: &mut Scenario) {
    let undone = s.update(|e, _, cx| {
        let ok = e.document.undo();
        cx.notify();
        ok
    });
    assert!(undone, "there is a step to undo");
    s.settle();
}

fn undo_steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_steps())
}

fn put(s: &mut Scenario, sheet: &str, cells: impl Iterator<Item = (u32, u32, f64)>) {
    let sheet = slide_named(s, sheet);
    let edits = cells.map(|(row, column, n)| CellEdit { row, column, input: CellInput::Value(CellValue::Number(n)) }).collect();
    s.update(|e, _, cx| {
        e.document.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).expect("the cells are set");
        cx.notify();
    });
    s.settle();
}

/// A1: read and written by name, in the same run too. Only the named sheet changes, and one undo takes it back.
fn a1_by_name() {
    let rt = runtime();
    for file in BOOKS {
        for name in SHOWN {
            let mut s = open(file);
            let before = book(&mut s);
            run(
                &mut s,
                &rt,
                &format!(
                    "    Worksheets(\"{name}\").Range(\"C1\").Value = Worksheets(\"{name}\").Range(\"A1\").Value & \"!\"\n    Worksheets(\"{name}\").Range(\"C3\").Value = Worksheets(\"{name}\").Range(\"C1\").Value & \"?\"\n    Worksheets(\"{name}\").Range(\"C4\").Value = Worksheets(\"{name}\").Name"
                ),
            )
            .unwrap_or_else(|e| panic!("A1 {file} {name}: {e}"));
            let mut expected = before.clone();
            let cells = expected.get_mut(name).unwrap();
            cells.insert((0, 2), text(&format!("{name}!")));
            cells.insert((2, 2), text(&format!("{name}!?")));
            cells.insert((3, 2), text(name));
            assert_eq!(book(&mut s), expected, "A1 {file} {name}");
            undo(&mut s);
            assert_eq!(book(&mut s), before, "A1 {file} {name}: undone");
        }
    }
}

/// A2: `ActiveSheet` and a range of no sheet are the sheet on the screen.
fn a2_active_sheet() {
    let rt = runtime();
    for file in BOOKS {
        for name in SHOWN {
            let mut s = open(file);
            show(&mut s, name);
            let mut expected = book(&mut s);
            run(&mut s, &rt, "    ActiveSheet.Range(\"C1\").Value = ActiveSheet.Name\n    Range(\"C2\").Value = Range(\"A1\").Value").unwrap_or_else(|e| panic!("A2 {file} {name}: {e}"));
            let cells = expected.get_mut(name).unwrap();
            cells.insert((0, 2), text(name));
            cells.insert((1, 2), text(name));
            assert_eq!(book(&mut s), expected, "A2 {file} {name}");
        }
    }
}

/// A3: a row inserted, a sheet renamed, a sheet deleted.
fn a3_structure() {
    let rt = runtime();
    for file in BOOKS {
        for name in SHOWN {
            let mut s = open(file);
            let before = book(&mut s);

            run(&mut s, &rt, &format!("    Worksheets(\"{name}\").Rows(1).Insert")).unwrap_or_else(|e| panic!("A3 {file} {name} insert: {e}"));
            let mut expected = before.clone();
            expected.insert(name.into(), before[name].iter().map(|(&(r, c), v)| ((r + 1, c), v.clone())).collect());
            assert_eq!(book(&mut s), expected, "A3 {file} {name}: a row inserted");
            undo(&mut s);

            run(&mut s, &rt, &format!("    Worksheets(\"{name}\").Name = \"Renamed\"\n    Worksheets(\"Renamed\").Range(\"C1\").Value = 1")).unwrap_or_else(|e| panic!("A3 {file} {name} rename: {e}"));
            let mut expected = before.clone();
            let mut cells = expected.remove(name).unwrap();
            cells.insert((0, 2), number(1.0));
            expected.insert("Renamed".into(), cells);
            assert_eq!(book(&mut s), expected, "A3 {file} {name}: renamed");
            undo(&mut s);

            run(&mut s, &rt, &format!("    Worksheets(\"{name}\").Delete")).unwrap_or_else(|e| panic!("A3 {file} {name} delete: {e}"));
            let mut expected = before.clone();
            expected.remove(name);
            assert_eq!(book(&mut s), expected, "A3 {file} {name}: deleted");
            undo(&mut s);
            assert_eq!(book(&mut s), before, "A3 {file} {name}: undone");
        }
    }
}

/// A4: a sheet the macro adds, and the sheets that were there, in one run.
fn a4_added_sheet() {
    let rt = runtime();
    for file in BOOKS {
        let mut s = open(file);
        let before = book(&mut s);
        run(
            &mut s,
            &rt,
            "    Dim w As Object\n    Set w = Worksheets.Add\n    w.Name = \"Made\"\n    w.Range(\"A1\").Value = \"new\"\n    Worksheets(\"Data\").Range(\"C1\").Value = 1\n    Worksheets(\"Summary\").Range(\"C1\").Value = 2\n    Worksheets(\"Made\").Range(\"A2\").Value = Worksheets(\"Summary\").Range(\"A1\").Value",
        )
        .unwrap_or_else(|e| panic!("A4 {file}: {e}"));
        let mut expected = before.clone();
        expected.insert("Made".into(), Cells::from([((0, 0), text("new")), ((1, 0), text("Summary"))]));
        expected.get_mut("Data").unwrap().insert((0, 2), number(1.0));
        expected.get_mut("Summary").unwrap().insert((0, 2), number(2.0));
        assert_eq!(book(&mut s), expected, "A4 {file}");
        undo(&mut s);
        assert_eq!(book(&mut s), before, "A4 {file}: one undo");
    }
}

/// A5: `Worksheets(1)` where no hidden worksheet is before the first shown one (a chart sheet is not one of `Worksheets`).
fn a5_by_number() {
    let rt = runtime();
    for file in ["plain", "hidden-middle", "hidden-last", "chart-first"] {
        let mut s = open(file);
        let mut expected = book(&mut s);
        run(&mut s, &rt, "    Worksheets(1).Range(\"C1\").Value = Worksheets(1).Name").unwrap_or_else(|e| panic!("A5 {file}: {e}"));
        expected.get_mut("Data").unwrap().insert((0, 2), text("Data"));
        assert_eq!(book(&mut s), expected, "A5 {file}");
    }
}

/// Data with 6 × 6 numbers, each its own.
fn grid() -> Scenario {
    let mut s = open("plain");
    put(&mut s, "Data", (0..6).flat_map(|r| (0..6).map(move |c| (r, c, f64::from(r * 10 + c)))));
    s
}

/// B1: a range that is not whole rows or whole columns is refused with 1004, whatever the Shift; nothing changes, what the macro did before it neither.
fn b1_part_refused() {
    let rt = runtime();
    let mut s = grid();
    let before = book(&mut s);
    let steps = undo_steps(&mut s);
    // The last two are a row and a column but for one cell.
    for range in ["A2:C2", "B2", "A1:C3", "B2:XFD2", "B1:B1048575"] {
        for op in ["Delete", "Insert"] {
            for shift in ["", " Shift:=xlUp", " Shift:=xlToLeft", " Shift:=xlDown", " Shift:=xlToRight"] {
                let statement = format!("Worksheets(\"Data\").Range(\"{range}\").{op}{shift}");
                let result = run(&mut s, &rt, &format!("    Worksheets(\"Data\").Range(\"H9\").Value = 1\n    {statement}"));
                assert!(matches!(result, Err(VbaRunError::Call(VbaCallError::Runtime { number: 1004, .. }))), "B1 {statement}: 1004 expected, got {result:?}");
                assert_eq!(book(&mut s), before, "B1 {statement}: nothing changes");
                assert_eq!(undo_steps(&mut s), steps, "B1 {statement}: no step to undo");
            }
        }
    }
}

/// B2: under `On Error Resume Next` the refused statement alone is without effect, in what the macro reads too.
fn b2_resume_next() {
    let rt = runtime();
    for op in ["Delete", "Insert", "Delete Shift:=xlUp", "Insert Shift:=xlDown"] {
        let mut s = grid();
        let mut expected = book(&mut s);
        run(
            &mut s,
            &rt,
            &format!("    On Error Resume Next\n    Worksheets(\"Data\").Range(\"A2:C2\").{op}\n    Worksheets(\"Data\").Range(\"H1\").Value = Err.Number\n    Worksheets(\"Data\").Range(\"H2\").Value = Worksheets(\"Data\").Range(\"B3\").Value"),
        )
        .unwrap_or_else(|e| panic!("B2 {op}: {e}"));
        let cells = expected.get_mut("Data").unwrap();
        cells.insert((0, 7), number(1004.0));
        cells.insert((1, 7), number(21.0));
        assert_eq!(book(&mut s), expected, "B2 {op}");
    }
}

/// B3: whole rows and whole columns go on as before.
fn b3_whole_lines() {
    let rt = runtime();
    // (the statement, of rows, the first line, the count, inserted)
    let cases = [
        ("Rows(2).Delete", true, 1, 1, false),
        ("Rows(2).Delete Shift:=xlUp", true, 1, 1, false),
        ("Rows(2).Insert", true, 1, 1, true),
        ("Rows(2).Insert Shift:=xlDown", true, 1, 1, true),
        ("Range(\"B2\").EntireRow.Delete", true, 1, 1, false),
        ("Range(\"B2:C3\").EntireRow.Insert", true, 1, 2, true),
        ("Range(\"2:3\").Delete", true, 1, 2, false),
        ("Range(\"A2:XFD2\").Delete", true, 1, 1, false),
        ("Columns(\"B\").Delete", false, 1, 1, false),
        ("Columns(2).Delete Shift:=xlToLeft", false, 1, 1, false),
        ("Columns(\"B\").Insert", false, 1, 1, true),
        ("Columns(\"B\").Insert Shift:=xlToRight", false, 1, 1, true),
        ("Range(\"B2\").EntireColumn.Insert", false, 1, 1, true),
        ("Range(\"B2:C3\").EntireColumn.Delete", false, 1, 2, false),
        ("Range(\"B:C\").Delete", false, 1, 2, false),
        ("Range(\"B1:B1048576\").Delete", false, 1, 1, false),
    ];
    for (statement, rows, first, count, insert) in cases {
        let mut s = grid();
        let before = book(&mut s);
        run(&mut s, &rt, &format!("    Worksheets(\"Data\").{statement}")).unwrap_or_else(|e| panic!("B3 {statement}: {e}"));
        let moved = |line: u32| -> Option<u32> {
            match (insert, line) {
                (_, l) if l < first => Some(l),
                (true, l) => Some(l + count),
                (false, l) if l < first + count => None,
                (false, l) => Some(l - count),
            }
        };
        let mut expected = before.clone();
        expected.insert(
            "Data".into(),
            before["Data"].iter().filter_map(|(&(r, c), v)| Some((if rows { (moved(r)?, c) } else { (r, moved(c)?) }, v.clone()))).collect(),
        );
        assert_eq!(book(&mut s), expected, "B3 {statement}");
        undo(&mut s);
        assert_eq!(book(&mut s), before, "B3 {statement}: undone");
    }
}

/// Data with A1:A5000 and A1:KN1 (300 columns) filled, and the cells on both sides of the 4,097th row and the 257th column.
fn long() -> Scenario {
    let mut s = open("plain");
    let column = (0..5000).map(|r| (r, 0, f64::from(r)));
    let row = (1..300).map(|c| (0, c, f64::from(c)));
    let edges = [(4096, 1), (4097, 1), (4999, 299), (1, 256), (1, 257)].into_iter().map(|(r, c)| (r, c, 7.0));
    put(&mut s, "Data", column.chain(row).chain(edges));
    s
}

/// C1: the used cells of the range are cleared to the last one, those outside it stay, and one undo brings all back.
fn c1_clear_all() {
    let rt = runtime();
    // (the range, its first and last row and column)
    let ranges: [(&str, u32, u32, u32, u32); 7] = [
        ("Columns(\"A\")", 0, 1_048_575, 0, 0),
        ("Columns(1)", 0, 1_048_575, 0, 0),
        ("Rows(1)", 0, 0, 0, 16_383),
        ("Range(\"A2:A5000\")", 1, 4999, 0, 0),
        ("Range(\"A1:KN5000\")", 0, 4999, 0, 299),
        ("UsedRange", 0, 1_048_575, 0, 16_383),
        ("Cells", 0, 1_048_575, 0, 16_383),
    ];
    let mut s = long();
    let before = book(&mut s);
    for (range, r1, r2, c1, c2) in ranges {
        for op in ["ClearContents", "Clear"] {
            run(&mut s, &rt, &format!("    Worksheets(\"Data\").{range}.{op}")).unwrap_or_else(|e| panic!("C1 {range}.{op}: {e}"));
            let mut expected = before.clone();
            expected.get_mut("Data").unwrap().retain(|&(r, c), _| !((r1..=r2).contains(&r) && (c1..=c2).contains(&c)));
            // Not `assert_eq`: thousands of cells would be printed.
            let after = book(&mut s);
            let left: Vec<_> = after["Data"].keys().filter(|k| !expected["Data"].contains_key(k)).take(5).collect();
            let lost: Vec<_> = expected["Data"].keys().filter(|k| !after["Data"].contains_key(k)).take(5).collect();
            assert!(after == expected, "C1 {range}.{op}: not cleared {left:?}, cleared outside {lost:?}");
            undo(&mut s);
            assert!(book(&mut s) == before, "C1 {range}.{op}: one undo brings every cell back");
        }
    }
}

/// C2: `ClearContents` keeps the format of the last rows, `Clear` takes it with the value, `ClearFormats` leaves the value.
fn c2_formats() {
    let rt = runtime();
    let bold = |s: &mut Scenario, row: u32| {
        let id = slide_named(s, "Data");
        s.with(|e, _| {
            let slide = e.presentation().slides.iter().find(|p| p.id == id).unwrap();
            slide.shapes.iter().any(|sh| matches!(&sh.kind, ShapeKind::Sheet(sheet) if sheet.cell(row, 0).and_then(|c| sheet.styles.get(c.style as usize)).is_some_and(|st| st.bold)))
        })
    };
    const ROWS: [u32; 4] = [0, 4096, 4097, 4999];
    for (op, value_stays, bold_stays) in [("ClearContents", false, true), ("Clear", false, false), ("ClearFormats", true, false)] {
        let mut s = long();
        let sheet = slide_named(&mut s, "Data");
        s.update(|e, _, cx| {
            let ranges = vec![CellRange { first_row: 0, first_column: 0, last_row: 4999, last_column: 0 }];
            e.document.execute(vec![Command::Sheet(SheetCommand::SetFormat { sheet, ranges, change: StyleChange::Bold(true) })]).expect("bold");
            cx.notify();
        });
        s.settle();
        run(&mut s, &rt, &format!("    Worksheets(\"Data\").Columns(\"A\").{op}")).unwrap_or_else(|e| panic!("C2 {op}: {e}"));
        let cells = book(&mut s).remove("Data").unwrap();
        for row in ROWS {
            assert_eq!(cells.contains_key(&(row, 0)), value_stays, "C2 {op}: the value of row {}", row + 1);
            assert_eq!(bold(&mut s, row), bold_stays, "C2 {op}: the format of row {}", row + 1);
        }
        undo(&mut s);
        for row in ROWS {
            assert!(bold(&mut s, row), "C2 {op}: undone, row {} is bold", row + 1);
        }
    }
}

/// C3: cells the same macro has just written are cleared too, those it writes after the clearing stay.
fn c3_same_macro() {
    let rt = runtime();
    for op in ["ClearContents", "Clear"] {
        let mut s = open("plain");
        let before = book(&mut s);
        run(
            &mut s,
            &rt,
            &format!(
                "    Dim w As Object\n    Set w = Worksheets(\"Data\")\n    w.Range(\"A3\").Value = 3\n    w.Range(\"A6000\").Value = 1\n    w.Range(\"KZ9\").Value = 2\n    w.Range(\"A7000\").Formula = \"=1+1\"\n    w.Cells.{op}\n    w.Range(\"A6500\").Value = 9\n    w.Range(\"B1\").Value = w.Range(\"A6000\").Value & \"|\" & w.Range(\"A6500\").Value"
            ),
        )
        .unwrap_or_else(|e| panic!("C3 {op}: {e}"));
        let mut expected = before.clone();
        expected.insert("Data".into(), Cells::from([((0, 1), text("|9")), ((6499, 0), number(9.0))]));
        assert_eq!(book(&mut s), expected, "C3 {op}");
        undo(&mut s);
        assert_eq!(book(&mut s), before, "C3 {op}: undone");
    }
}

/// The error 1004 of the runtime.
fn is_1004(result: &Result<(), VbaRunError>) -> bool {
    matches!(result, Err(VbaRunError::Call(VbaCallError::Runtime { number: 1004, .. })))
}

/// Every sheet's name in the workbook's order, the hidden and the chart sheets' too.
fn order(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.presentation().workbook.as_deref().expect("a workbook").sheets.iter().map(|w| w.name.clone()).collect())
}

/// N1: `Worksheets(n)` and `Count` count the hidden sheets, as Excel does; a chart sheet is not one of them.
fn n1_number_counts_hidden() {
    let rt = runtime();
    let cases: [(&str, &[&str]); 7] = [
        ("plain", &["Data", "Summary"]),
        ("hidden-first", &["Secret", "Data", "Summary"]),
        ("hidden-middle", &["Data", "Secret", "Summary"]),
        ("hidden-last", &["Data", "Summary", "Secret"]),
        ("hidden-two", &["Secret", "Secret2", "Data", "Summary"]),
        ("very-hidden-first", &["Secret", "Data", "Summary"]),
        ("chart-first", &["Data", "Summary"]),
    ];
    for (file, names) in cases {
        let mut s = open(file);
        let mut expected = book(&mut s);
        let mut body = String::from("    Worksheets(\"Data\").Range(\"D1\").Value = Worksheets.Count");
        let cells = expected.get_mut("Data").unwrap();
        cells.insert((0, 3), number(names.len() as f64));
        for (i, name) in names.iter().enumerate() {
            // The name of the sheet, and its A1 (the same text), read by number.
            body += &format!("\n    Worksheets(\"Data\").Cells({n}, 5).Value = Worksheets({n}).Name\n    Worksheets(\"Data\").Cells({n}, 6).Value = Worksheets({n}).Range(\"A1\").Value", n = i + 1);
            cells.insert((i as u32, 4), text(name));
            cells.insert((i as u32, 5), text(name));
        }
        // Written by number.
        let summary = names.iter().position(|n| *n == "Summary").unwrap() + 1;
        body += &format!("\n    Worksheets({summary}).Range(\"C1\").Value = 1");
        expected.get_mut("Summary").unwrap().insert((0, 2), number(1.0));
        run(&mut s, &rt, &body).unwrap_or_else(|e| panic!("N1 {file}: {e}"));
        assert_eq!(book(&mut s), expected, "N1 {file}");
    }
}

/// N2: a hidden sheet is read; a change of it is refused and nothing of the macro is put in the book, what was before it neither.
fn n2_hidden_not_changed() {
    let rt = runtime();
    let changes = [
        "Range(\"C1\").Value = 1",
        "Range(\"C1\").Formula = \"=1+1\"",
        "Range(\"A1\").Font.Bold = True",
        "Range(\"A1\").ClearContents",
        "Rows(1).Delete",
        "Columns(1).Insert",
        "Rows(2).Hidden = True",
        "Range(\"A1:B1\").Merge",
        "Range(\"A1\").AddComment \"note\"",
        "Protect",
        "Name = \"Other\"",
        "Delete",
    ];
    for file in ["hidden-first", "hidden-middle", "hidden-last", "very-hidden-first"] {
        let mut s = open(file);
        let before = book(&mut s);
        let sheets = order(&mut s);
        let steps = undo_steps(&mut s);
        let by_number = sheets.iter().position(|n| n == "Secret").unwrap() + 1;
        for sheet in ["\"Secret\"".to_owned(), by_number.to_string()] {
            for change in changes {
                let result = run(&mut s, &rt, &format!("    Worksheets(\"Data\").Range(\"C1\").Value = Worksheets({sheet}).Range(\"A1\").Value\n    Worksheets({sheet}).{change}"));
                assert!(result.is_err(), "N2 {file} Worksheets({sheet}).{change}: refused");
                assert_eq!(book(&mut s), before, "N2 {file} Worksheets({sheet}).{change}: nothing changes");
                assert_eq!(order(&mut s), sheets, "N2 {file} Worksheets({sheet}).{change}: the sheets stay");
                assert_eq!(undo_steps(&mut s), steps, "N2 {file} Worksheets({sheet}).{change}: no step to undo");
            }
        }
        run(&mut s, &rt, "    Worksheets(\"Data\").Range(\"C1\").Value = Worksheets(\"Secret\").Range(\"A1\").Value").unwrap_or_else(|e| panic!("N2 {file}: reading a hidden sheet: {e}"));
        let mut expected = before;
        expected.get_mut("Data").unwrap().insert((0, 2), text("Secret"));
        assert_eq!(book(&mut s), expected, "N2 {file}: read");
    }
}

/// N3: `Worksheets.Add` puts the sheet at the end of the book, under a name no sheet has, also after a deletion in the same run.
fn n3_added_place_and_name() {
    let rt = runtime();
    for file in BOOKS.into_iter().chain(["hidden-sheet3"]) {
        for delete in [false, true] {
            let mut s = open(file);
            let before = book(&mut s);
            let sheets = order(&mut s);
            show(&mut s, "Summary");
            let first = if delete { "    Worksheets(\"Data\").Delete\n" } else { "" };
            run(&mut s, &rt, &format!("{first}    Dim a As Object, b As Object\n    Set a = Worksheets.Add\n    a.Range(\"A1\").Value = \"first\"\n    Set b = Worksheets.Add\n    b.Range(\"A1\").Value = \"second\"\n    Worksheets(\"Summary\").Range(\"C1\").Value = 1"))
                .unwrap_or_else(|e| panic!("N3 {file} delete={delete}: {e}"));
            let kept: Vec<String> = sheets.iter().filter(|n| !delete || *n != "Data").cloned().collect();
            let now = order(&mut s);
            assert_eq!(now.len(), kept.len() + 2, "N3 {file} delete={delete}: {now:?}");
            // Excel puts a sheet before the active one, and it is the active one then: the second is before the first.
            let at = kept.iter().position(|n| n == "Summary").unwrap();
            assert_eq!([&now[..at], &now[at + 2..]].concat(), kept, "N3 {file} delete={delete}: the added sheets are before Summary");
            let mut names: Vec<String> = now.iter().map(|n| n.to_lowercase()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), now.len(), "N3 {file} delete={delete}: every name is one sheet's: {now:?}");
            let mut expected = before.clone();
            if delete {
                expected.remove("Data");
            }
            expected.get_mut("Summary").unwrap().insert((0, 2), number(1.0));
            for (name, value) in now[at..at + 2].iter().zip(["second", "first"]) {
                expected.insert(name.clone(), Cells::from([((0, 0), text(value))]));
            }
            assert_eq!(book(&mut s), expected, "N3 {file} delete={delete}");
            undo(&mut s);
            assert_eq!(book(&mut s), before, "N3 {file} delete={delete}: one undo");
            assert_eq!(order(&mut s), sheets, "N3 {file} delete={delete}: the order is back");
        }
    }
}

/// N4: `Before`, `After` and `Count` (measured with Excel, build 20625): the sheets are there in the book, the one answered is the first of them, a sheet held
/// stays the same sheet, and a number counts the new ones. What Excel refuses is refused.
fn n4_added_beside() {
    let rt = runtime();
    // (arguments, how many, where, among the sheets there were)
    let cases = [
        ("", 1, "Summary", 0),
        ("Before:=Worksheets(\"Data\")", 1, "Data", 0),
        ("After:=Worksheets(\"Data\")", 1, "Data", 1),
        ("After:=Worksheets(Worksheets.Count)", 1, "", 0),
        ("Worksheets(\"Data\"), , 2", 2, "Data", 0),
        ("Count:=2", 2, "Summary", 0),
        ("After:=Worksheets(\"Data\"), Count:=3", 3, "Data", 1),
    ];
    for file in BOOKS {
        for (arguments, count, beside, behind) in cases {
            let mut s = open(file);
            show(&mut s, "Summary");
            let (before, sheets) = (book(&mut s), order(&mut s));
            run(&mut s, &rt, &format!("    Dim held As Object, w As Object\n    Set held = Worksheets(\"Summary\")\n    Set w = Worksheets.Add({arguments})\n    w.Range(\"A1\").Value = \"new\"\n    held.Range(\"C1\").Value = held.Index - w.Index\n    Sheets(w.Index).Range(\"A2\").Value = ActiveSheet.Name = w.Name"))
                .unwrap_or_else(|e| panic!("N4 {file} {arguments}: {e}"));
            let now = order(&mut s);
            let at = if beside.is_empty() { sheets.len() } else { sheets.iter().position(|n| n == beside).unwrap() + behind };
            assert_eq!(now.len(), sheets.len() + count, "N4 {file} {arguments}");
            assert_eq!([&now[..at], &now[at + count..]].concat(), sheets, "N4 {file} {arguments}: {now:?}");
            let mut expected = before.clone();
            let summary = now.iter().position(|n| n == "Summary").unwrap() as f64;
            expected.get_mut("Summary").unwrap().insert((0, 2), number(summary - at as f64));
            for (i, name) in now[at..at + count].iter().enumerate() {
                let cells = if i == 0 { Cells::from([((0, 0), text("new")), ((1, 0), format!("{:?}", CellValue::Bool(true)))]) } else { Cells::new() };
                expected.insert(name.clone(), cells);
            }
            assert_eq!(book(&mut s), expected, "N4 {file} {arguments}");
            undo(&mut s);
            assert_eq!((book(&mut s), order(&mut s)), (before, sheets), "N4 {file} {arguments}: one undo");
        }
    }
    let mut s = open("plain");
    let before = book(&mut s);
    for arguments in ["Worksheets(1), Worksheets(2)", "Count:=0", "Before:=1", "Type:=-4109"] {
        let result = run(&mut s, &rt, &format!("    Worksheets.Add {arguments}"));
        assert!(is_1004(&result), "N4 {arguments}: 1004 expected, got {result:?}");
        assert_eq!(book(&mut s), before, "N4 {arguments}: nothing changes");
    }
}

/// H1: what has no way into the book is refused with 1004 when the macro runs in the editor. Run on a snapshot alone (the runtime's own tests, T13) it
/// goes on as before.
fn h1_refused() {
    let rt = runtime();
    let statements = [
        "ChartObjects.Add 10, 10, 300, 200",
        "ListObjects.Add 1, Worksheets(\"Data\").Range(\"A1:B2\"), , 1",
        "Shapes.AddShape 1, 10, 10, 50, 50",
        "Range(\"A1:B2\").AutoFilter",
        "Range(\"A1:B2\").AutoFilter Field:=2, Criteria1:=\">=1\"",
        "PageSetup.Orientation = 2",
        "PageSetup.PrintArea = \"$A$1:$B$2\"",
    ];
    let mut s = open("plain");
    let before = book(&mut s);
    let steps = undo_steps(&mut s);
    for statement in statements {
        let body = format!("    Worksheets(\"Data\").Range(\"C1\").Value = 1\n    Worksheets(\"Data\").{statement}");
        let result = run(&mut s, &rt, &body);
        assert!(is_1004(&result), "H1 {statement}: 1004 expected, got {result:?}");
        assert_eq!(book(&mut s), before, "H1 {statement}: nothing changes");
        assert_eq!(undo_steps(&mut s), steps, "H1 {statement}: no step to undo");

        let mut session = rt.new_session().expect("a session");
        session
            .load_modules_json(&json!({ "modules": [{ "name": "M", "kind": "standard", "source": format!("Public Sub Main()\n{body}\nEnd Sub\n") }] }))
            .expect("the module");
        let snapshot = json!({ "name": "Book1.xlsx", "sheets": [{ "name": "Data", "code_name": "Sheet1", "cells": [] }], "defined_names": [] });
        let alone = session.run_workbook_macro_json(&json!({ "mode": "proc", "proc_name": "Main", "snapshot": snapshot, "return_snapshot": true }));
        assert!(alone.is_ok(), "H1 {statement}: on a snapshot alone it runs: {alone:?}");
    }
    // The book has no pivot table and no shape to name: an error too, of any number.
    for statement in ["PivotTables(1).RefreshTable", "Shapes(1).Delete"] {
        assert!(run(&mut s, &rt, &format!("    Worksheets(\"Data\").{statement}")).is_err(), "H1 {statement}: an error");
        assert_eq!(book(&mut s), before, "H1 {statement}: nothing changes");
    }
}

/// H2: a threaded comment is put on the sheet or refused with 1004; a note goes on the sheet.
fn h2_threaded_comment() {
    let rt = runtime();
    let comments = |s: &mut Scenario| {
        let id = slide_named(s, "Data");
        s.with(|e, _| {
            let slide = e.presentation().slides.iter().find(|p| p.id == id).unwrap();
            slide.shapes.iter().find_map(|sh| if let ShapeKind::Sheet(sheet) = &sh.kind { Some((sheet.comments.len(), sheet.threads.len())) } else { None }).unwrap()
        })
    };
    let mut s = open("plain");
    let result = run(&mut s, &rt, "    Worksheets(\"Data\").Range(\"A1\").AddCommentThreaded \"thread\"");
    if result.is_ok() {
        assert_eq!(comments(&mut s).1, 1, "H2: it said it was done, and the comment is on the sheet");
    } else {
        assert!(is_1004(&result), "H2: 1004 expected, got {result:?}");
        assert_eq!(comments(&mut s), (0, 0), "H2: refused, nothing is on the sheet");
    }
    drop(s);
    let mut s = open("plain");
    run(&mut s, &rt, "    Worksheets(\"Data\").Range(\"A1\").AddComment \"note\"").expect("H2: a note");
    assert_eq!(comments(&mut s).0, 1, "H2: the note is on the sheet");
}

/// H3: `Activate` and `Select` are not refused, and the lines after them are on the sheet they show.
fn h3_activate() {
    let rt = runtime();
    for file in BOOKS {
        for verb in ["Activate", "Select"] {
            let mut s = open(file);
            show(&mut s, "Data");
            let mut expected = book(&mut s);
            run(&mut s, &rt, &format!("    Worksheets(\"Summary\").{verb}\n    Range(\"C1\").Value = ActiveSheet.Name\n    Range(\"C2\").Select\n    Worksheets(\"Data\").{verb}\n    Range(\"C3\").Value = ActiveSheet.Name")).unwrap_or_else(|e| panic!("H3 {file} {verb}: {e}"));
            expected.get_mut("Summary").unwrap().insert((0, 2), text("Summary"));
            expected.get_mut("Data").unwrap().insert((2, 2), text("Data"));
            assert_eq!(book(&mut s), expected, "H3 {file} {verb}");
        }
    }
}

/// R1: what is recorded on a sheet names that sheet, and played again with the other sheet shown changes that sheet.
fn r1_recorder() {
    let rt = runtime();
    let dll = crate::scenario_list::vba_dll::path();
    for file in BOOKS {
        for name in SHOWN {
            let mut s = open(file);
            show(&mut s, name);
            let before = book(&mut s);
            s.update(|e, w, cx| e.toggle_vba_macro_recording_with_dll(Some(dll.clone()), w, cx));
            let sheet = slide_named(&mut s, name);
            s.update(|e, _, cx| {
                let edits = vec![CellEdit { row: 4, column: 4, input: CellInput::Value(CellValue::Number(55.0)) }];
                e.run_sheet(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })], cx);
            });
            s.update(|e, w, cx| e.toggle_vba_macro_recording_with_dll(Some(dll.clone()), w, cx));
            let module = s.with(|e, _| e.wb().vba_project_modules.last().cloned()).expect("a recorded module");
            undo(&mut s);
            assert_eq!(book(&mut s), before, "R1 {file} {name}: the edit undone");

            show(&mut s, if name == "Data" { "Summary" } else { "Data" });
            let mods = json!({ "modules": [{ "name": module.name, "kind": "standard", "source": module.source }] });
            s.update(|e, _, cx| vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "RecordedMacro1", cx)).unwrap_or_else(|e| panic!("R1 {file} {name}: {e}\n{}", module.source));
            s.settle();
            let mut expected = before.clone();
            expected.get_mut(name).unwrap().insert((4, 4), number(55.0));
            assert_eq!(book(&mut s), expected, "R1 {file} {name}\n{}", module.source);
        }
    }
}

/// F1: a control of a form writes the cell of its `ControlSource`; where the book does not take it (a hidden sheet), an alert says so.
fn f1_form() {
    let dll = crate::scenario_list::vba_dll::path();
    for (source, target) in [("Summary!H1", Some("Summary")), ("Secret!H1", None)] {
        let mut s = open("hidden-first");
        let mut expected = book(&mut s);
        let control = VbaUserFormControl {
            name: "txtName".into(),
            kind: "TextBox".into(),
            caption: "Name".into(),
            value: String::new(),
            checked: false,
            numeric_value: 0,
            min: 0,
            max: 100,
            items: Vec::new(),
            selected_index: -1,
            control_source: Some(source.into()),
            group_name: None,
            text_input: None,
        };
        s.update(|e, w, cx| e.open_vba_userform_panel("UserForm1".into(), true, false, vec![control], Some(dll.clone()), w, cx));
        assert!(s.with(|e, _| e.alert.is_none()), "F1 {source}: opening the form says nothing");
        s.update(|e, _, cx| e.vba_userform_dispatch_action(json!({ "action": "set_value", "control": "txtName", "value": "typed" }), cx));
        if let Some(name) = target {
            expected.get_mut(name).unwrap().insert((0, 7), text("typed"));
        }
        assert_eq!(book(&mut s), expected, "F1 {source}");
        assert_eq!(s.with(|e, _| e.alert.is_some()), target.is_none(), "F1 {source}: an alert if, and only if, the cell was not written");
    }
}

/// W1: a sheet and its ranges held in variables stay the same sheet's when the sheets before it are deleted or others are added.
fn w1_held_sheet() {
    let rt = runtime();
    let steps = ["Worksheets(\"Data\").Delete", "Worksheets.Add", "Worksheets(\"Data\").Delete\n    Worksheets.Add", "Worksheets.Add\n    Worksheets(\"Data\").Delete"];
    for file in BOOKS {
        let mut s = open(file);
        let before = book(&mut s);
        for step in steps {
            run(
                &mut s,
                &rt,
                &format!(
                    "    Dim ws As Object, r As Object, f As Object\n    Set ws = Worksheets(\"Summary\")\n    Set r = ws.Range(\"C2\")\n    Set f = ws.Range(\"A1\").Font\n    {step}\n    ws.Range(\"C1\").Value = ws.Name\n    r.Value = 2\n    ws.Range(\"C3\").Value = r.Value\n    f.Bold = True\n    Worksheets(\"Summary\").Range(\"C4\").Value = 4"
                ),
            )
            .unwrap_or_else(|e| panic!("W1 {file} {step:?}: {e}"));
            let after = book(&mut s);
            let mut summary = before["Summary"].clone();
            summary.extend([((0, 2), text("Summary")), ((1, 2), number(2.0)), ((2, 2), number(2.0)), ((3, 2), number(4.0))]);
            assert_eq!(after["Summary"], summary, "W1 {file} {step:?}");
            for (name, cells) in &after {
                match before.get(name) {
                    Some(old) if name != "Summary" => assert_eq!(cells, old, "W1 {file} {step:?}: {name} is as it was"),
                    None => assert!(cells.is_empty(), "W1 {file} {step:?}: the added {name} is empty"),
                    _ => {}
                }
            }
            assert_eq!(after.contains_key("Data"), !step.contains("Delete"), "W1 {file} {step:?}");
            let id = slide_named(&mut s, "Summary");
            let bold = s.with(|e, _| {
                let slide = e.presentation().slides.iter().find(|p| p.id == id).unwrap();
                slide.shapes.iter().any(|sh| matches!(&sh.kind, ShapeKind::Sheet(sheet) if sheet.cell(0, 0).and_then(|c| sheet.styles.get(c.style as usize)).is_some_and(|st| st.bold)))
            });
            assert!(bold, "W1 {file} {step:?}: the held font is Summary's");
            undo(&mut s);
            assert_eq!(book(&mut s), before, "W1 {file} {step:?}: undone");
        }
    }
    // `Move`: done, or an error; never a success that moves nothing or writes on another sheet.
    let mut s = open("plain");
    let sheets = order(&mut s);
    let moved = run(&mut s, &rt, "    Dim ws As Object\n    Set ws = Worksheets(\"Summary\")\n    ws.Move Worksheets(\"Data\")\n    ws.Range(\"C1\").Value = 1");
    if moved.is_ok() {
        assert_ne!(order(&mut s), sheets, "W1 Move: it said it was done, and the sheet is moved");
        assert_eq!(book(&mut s)["Summary"].get(&(0, 2)), Some(&number(1.0)), "W1 Move: the held sheet is Summary");
    } else {
        assert_eq!(order(&mut s), sheets, "W1 Move: refused, the sheets stay");
        assert!(!book(&mut s)["Summary"].contains_key(&(0, 2)), "W1 Move: refused, nothing is written");
    }
}

/// W2: what holds a deleted sheet is an error; no other sheet is read or written in its place.
fn w2_held_deleted() {
    let rt = runtime();
    for file in BOOKS {
        for name in SHOWN {
            let mut s = open(file);
            let before = book(&mut s);
            for statement in ["d.Range(\"C1\").Value = 1", "r.Value = 1", "f.Bold = True", "x = r.Value", "x = d.Name", "d.Rows(1).Insert", "d.Delete"] {
                let head = format!(
                    "    Dim d As Object, r As Object, f As Object, x As Variant\n    Set d = Worksheets(\"{name}\")\n    Set r = d.Range(\"C2\")\n    Set f = r.Font\n    Worksheets.Add\n    d.Delete\n"
                );
                let result = run(&mut s, &rt, &format!("{head}    {statement}"));
                assert!(matches!(result, Err(VbaRunError::Call(VbaCallError::Runtime { .. }))), "W2 {file} {name} {statement}: a runtime error, got {result:?}");
                assert_eq!(book(&mut s), before, "W2 {file} {name} {statement}: nothing changes");

                // Going on after the error: the addition and the deletion alone are done.
                run(&mut s, &rt, &format!("{head}    On Error Resume Next\n    {statement}")).unwrap_or_else(|e| panic!("W2 {file} {name} {statement} resumed: {e}"));
                let after = book(&mut s);
                assert!(!after.contains_key(name), "W2 {file} {name} {statement}: deleted");
                assert_eq!(after.len(), before.len(), "W2 {file} {name} {statement}: one deleted, one added");
                for (other, cells) in &after {
                    assert_eq!(cells, before.get(other).unwrap_or(&Cells::new()), "W2 {file} {name} {statement}: {other} is as it was");
                }
                undo(&mut s);
            }
        }
    }
}

/// W3: a defined name is the cells of its own sheet, and an error once that sheet is deleted: not the same cells of the active sheet.
fn w3_name_of_deleted() {
    let rt = runtime();
    let mut s = open("plain");
    show(&mut s, "Data");
    let before = book(&mut s);
    let add = "    ActiveWorkbook.Names.Add \"Total\", \"=Summary!$C$1\"\n";
    let result = run(&mut s, &rt, &format!("{add}    Worksheets(\"Summary\").Delete\n    Range(\"Total\").Value = 1"));
    assert!(is_1004(&result), "W3: 1004 expected, got {result:?}");
    assert_eq!(book(&mut s), before, "W3: nothing changes");
    run(&mut s, &rt, &format!("{add}    Range(\"Total\").Value = 1")).expect("W3: the sheet is there");
    let mut expected = before;
    expected.get_mut("Summary").unwrap().insert((0, 2), number(1.0));
    assert_eq!(book(&mut s), expected, "W3: written on the name's sheet");
}

/// V1: a text given to `Range.Value` is what Excel makes of it (measured with build 20625, `Range.Value2 = text`): a formula, a number, a date, with the
/// format it brings to a cell of General; text in a cell of the text format or after an apostrophe. The same from an array.
fn v1_value_text() {
    let rt = runtime();
    let date = 46024.0; // 2026/1/2
    // (what is given, the cell, its number format)
    let cases: [(&str, String, &str); 20] = [
        ("\"=1+2\"", formula_cell(&CellValue::Number(3.0), "1+2"), "General"),
        ("\"123\"", number(123.0), "General"),
        ("\"0123\"", number(123.0), "General"),
        ("\" 5 \"", number(5.0), "General"),
        ("\"+1\"", number(1.0), "General"),
        ("\"1,234\"", number(1234.0), "#,##0"),
        ("\"50%\"", number(0.5), "0%"),
        ("\"1/2/2026\"", number(date), "yyyy/m/d"),
        ("\"2026-01-02\"", number(date), "yyyy/m/d"),
        ("\"2026/1/2 12:00\"", number(date + 0.5), "yyyy/m/d h:mm"),
        ("\"TRUE\"", format!("{:?}", CellValue::Bool(true)), "General"),
        ("\"'0123\"", text("0123"), "General"),
        ("\"-x\"", text("-x"), "General"),
        ("\"+A2\"", text("+A2"), "General"),
        ("\"=\"", text("="), "General"),
        ("\"13/1/2026\"", text("13/1/2026"), "General"),
        ("\"abc\"", text("abc"), "General"),
        ("DateSerial(2026, 1, 2)", number(date), "yyyy/m/d"),
        ("TimeSerial(12, 0, 0)", number(0.5), "h:mm:ss AM/PM"),
        ("DateSerial(2026, 1, 2) + TimeSerial(12, 0, 0)", number(date + 0.5), "yyyy/m/d h:mm"),
    ];
    let mut s = open("plain");
    let mut expected = book(&mut s);
    // Column H one by one, column I from an array.
    let mut body = format!("    Dim a(1 To {}, 1 To 1)\n    With Worksheets(\"Data\")", cases.len());
    for (i, (given, cell, _)) in cases.iter().enumerate() {
        body += &format!("\n    .Cells({n}, 8).Value = {given}\n    a({n}, 1) = {given}", n = i + 1);
        for column in [7, 8] {
            expected.get_mut("Data").unwrap().insert((i as u32, column), cell.clone());
        }
    }
    // A cell of the text format keeps the text, one of another format keeps its format, and a formula given to a range moves with its cells.
    body += &format!(
        "\n    .Range(\"I1:I{}\").Value = a\n    .Range(\"K1:K2\").NumberFormat = \"@\"\n    .Range(\"K1\").Value = \"=1+2\"\n    .Range(\"K2\").Value = \"0123\"\n    .Range(\"K3\").NumberFormat = \"0.00\"\n    .Range(\"K3\").Value = \"1/2/2026\"\n    .Range(\"L1:L2\").Value = \"=H2\"\n    .Range(\"L3\").Value = 1\n    .Range(\"L3\").Value = \"\"\n    End With",
        cases.len()
    );
    let data = expected.get_mut("Data").unwrap();
    data.extend([
        ((0, 10), text("=1+2")),
        ((1, 10), text("0123")),
        ((2, 10), number(date)),
        ((0, 11), formula_cell(&CellValue::Number(123.0), "H2")),
        ((1, 11), formula_cell(&CellValue::Number(123.0), "H3")),
    ]);
    let before = book(&mut s);
    run(&mut s, &rt, &body).expect("V1");
    assert_eq!(book(&mut s), expected, "V1");
    let id = slide_named(&mut s, "Data");
    let format = |s: &mut Scenario, row: u32, column: u32| {
        s.with(|e, _| {
            let slide = e.presentation().slides.iter().find(|p| p.id == id).unwrap();
            let sheet = slide.shapes.iter().find_map(|sh| if let ShapeKind::Sheet(sheet) = &sh.kind { Some(sheet) } else { None }).unwrap();
            sheet.styles[sheet.cell(row, column).unwrap().style as usize].number_format.clone()
        })
    };
    for (i, (given, _, wanted)) in cases.iter().enumerate() {
        for column in [7, 8] {
            assert_eq!(format(&mut s, i as u32, column), *wanted, "V1 {given}: the format of column {column}");
        }
    }
    assert_eq!(format(&mut s, 2, 10), "0.00", "V1: a cell's own format stays");
    undo(&mut s);
    assert_eq!(book(&mut s), before, "V1: one undo");
    let result = run(&mut s, &rt, "    Range(\"H1\").Value = \"=A1+\"");
    assert!(is_1004(&result), "V1: a formula that cannot be read: 1004 expected, got {result:?}");
    assert_eq!(book(&mut s), before, "V1: nothing changes");
}

/// P1: a range the macro holds stays the same cells when rows and columns are put in or taken out (measured with Excel, build 20625), and is an error to
/// use when all of its cells are gone. Another sheet's do not move.
fn p1_held_ranges() {
    let rt = runtime();
    const HELD: [&str; 8] = ["A5", "A1:A3", "A3:B8", "5:5", "A:A", "A4", "A6", "B5"];
    let cases: [(&str, [&str; 8]); 9] = [
        ("Rows(3).Insert", ["A6", "A1:A4", "A4:B9", "6:6", "A:A", "A5", "A7", "B6"]),
        ("Range(\"5:6\").Insert", ["A7", "A1:A3", "A3:B10", "7:7", "A:A", "A4", "A8", "B7"]),
        ("Rows(3).Delete", ["A4", "A1:A2", "A3:B7", "4:4", "A:A", "A3", "A5", "B4"]),
        ("Rows(5).Delete", ["", "A1:A3", "A3:B7", "", "A:A", "A4", "A5", ""]),
        ("Range(\"1:3\").Delete", ["A2", "", "A1:B5", "2:2", "A:A", "A1", "A3", "B2"]),
        ("Range(\"4:9\").Delete", ["", "A1:A3", "A3:B3", "", "A:A", "", "", ""]),
        ("Columns(1).Insert", ["B5", "B1:B3", "B3:C8", "5:5", "B:B", "B4", "B6", "C5"]),
        ("Columns(1).Delete", ["", "", "A3:A8", "5:5", "", "", "", "A5"]),
        ("Range(\"A5\").EntireRow.Insert", ["A6", "A1:A3", "A3:B9", "6:6", "A:A", "A4", "A7", "B6"]),
    ];
    for (change, wanted) in cases {
        let mut s = open("plain");
        let mut body = String::from("    Dim i As Long\n");
        for (i, held) in HELD.iter().enumerate() {
            body += &format!("    Dim h{i} As Object, o{i} As Object\n    Set h{i} = Worksheets(\"Data\").Range(\"{held}\")\n    Set o{i} = Worksheets(\"Summary\").Range(\"{held}\")\n");
        }
        // (The address of whole rows is written as `A5:XFD5` for now: compared with that of the range wanted.)
        for (i, wanted) in wanted.iter().enumerate().filter(|(_, wanted)| !wanted.is_empty()) {
            body += &format!("    Worksheets(\"Summary\").Cells({}, 10).Value = \"'\" & Worksheets(\"Summary\").Range(\"{wanted}\").Address(False, False)\n    Worksheets(\"Summary\").Cells({}, 11).Value = \"'\" & Worksheets(\"Summary\").Range(\"{}\").Address(False, False)\n", i + 1, i + 1, HELD[i]);
        }
        body += &format!("    Worksheets(\"Data\").{change}\n    On Error Resume Next\n");
        for i in 0..HELD.len() {
            let n = i + 1;
            body += &format!("    Worksheets(\"Summary\").Cells({n}, 8).Value = \"'gone\"\n    Worksheets(\"Summary\").Cells({n}, 8).Value = \"'\" & h{i}.Address(False, False)\n    Worksheets(\"Summary\").Cells({n}, 9).Value = \"'\" & o{i}.Address(False, False)\n");
        }
        run(&mut s, &rt, &body).unwrap_or_else(|e| panic!("P1 {change}: {e}"));
        let now = book(&mut s);
        for (i, (held, wanted)) in HELD.iter().zip(wanted).enumerate() {
            let at = |column: u32| now["Summary"].get(&(i as u32, column)).cloned().unwrap_or_default();
            if wanted.is_empty() {
                assert_eq!(at(7), text("gone"), "P1 {change}: {held}");
            } else {
                assert_eq!(at(7), at(9), "P1 {change}: {held}");
                assert_eq!(at(8), at(10), "P1 {change}: {held} of the other sheet");
            }
        }
    }
    // Written through what is held, and through its font.
    let mut s = open("plain");
    let mut expected = book(&mut s);
    run(&mut s, &rt, "    Dim r As Object, f As Object\n    Set r = Range(\"H5\")\n    Set f = r.Font\n    Rows(1).Insert\n    r.Value = 7\n    f.Bold = True").expect("P1: written");
    let moved: Cells = expected["Data"].iter().map(|(&(r, c), v)| ((r + 1, c), v.clone())).chain([((5, 7), number(7.0))]).collect();
    expected.insert("Data".into(), moved);
    assert_eq!(book(&mut s), expected, "P1: written where the cell went");
    let result = run(&mut s, &rt, "    Dim r As Object\n    Set r = Range(\"H6\")\n    r.EntireRow.Delete\n    r.Value = 1");
    assert!(matches!(&result, Err(e) if e.to_string().contains("424")), "P1: 424 expected, got {result:?}");
    assert_eq!(book(&mut s), expected, "P1: nothing changes");
}

/// P2: `For Each` over a range whose rows are deleted on the way meets the cells Excel meets (measured, build 20625).
fn p2_for_each_deleting() {
    let rt = runtime();
    let cases = [("H1:H6", "c.Value = 2 Or c.Value = 3", "c.EntireRow.Delete", "1,2,4,5,6,"), ("H3:H6", "c.Value = 4", "Rows(1).Delete", "3,4,5,6,")];
    for (range, when, change, met) in cases {
        let mut s = open("plain");
        put(&mut s, "Data", (0..8).map(|r| (r, 7, f64::from(r) + 1.0)));
        run(&mut s, &rt, &format!("    Dim c As Object, met As String\n    For Each c In Range(\"{range}\")\n        met = met & c.Value & \",\"\n        If {when} Then {change}\n    Next\n    Worksheets(\"Summary\").Range(\"H1\").Value = \"'\" & met")).unwrap_or_else(|e| panic!("P2 {range}: {e}"));
        assert_eq!(book(&mut s)["Summary"][&(0, 7)], text(met), "P2 {range}: {change}");
    }
}

/// K1: a code name is the one of the file (`sheetPr@codeName`), whatever the place of the sheet; a hidden sheet's is read and not written; an edit of cells
/// leaves the code names, and a new book has Sheet1.
fn k1_code_name() {
    let rt = runtime();
    let mut s = open("code-names");
    put(&mut s, "Data", [(8, 8, 8.0)].into_iter());
    let mut expected = book(&mut s);
    run(&mut s, &rt, "    Sheet3.Range(\"C1\").Value = Sheet3.Name\n    Sheet1.Range(\"C1\").Value = Sheet1.Range(\"A1\").Value").expect("K1 code-names");
    expected.get_mut("Data").unwrap().insert((0, 2), text("Data"));
    expected.get_mut("Summary").unwrap().insert((0, 2), text("Summary"));
    assert_eq!(book(&mut s), expected, "K1 code-names");
    // Sheet2 is by place only: no sheet has it.
    assert!(run(&mut s, &rt, "    Sheet2.Range(\"C2\").Value = 1").is_err(), "K1: no sheet is Sheet2");
    assert_eq!(book(&mut s), expected, "K1: nothing changes");

    drop(s);
    let mut s = open("code-names-hidden");
    let mut expected = book(&mut s);
    run(&mut s, &rt, "    Sheet3.Range(\"C1\").Value = Sheet1.Range(\"A1\").Value\n    Sheet2.Range(\"C1\").Value = 2").expect("K1 code-names-hidden");
    expected.get_mut("Data").unwrap().insert((0, 2), text("Secret"));
    expected.get_mut("Summary").unwrap().insert((0, 2), number(2.0));
    assert_eq!(book(&mut s), expected, "K1 code-names-hidden");
    assert!(run(&mut s, &rt, "    Sheet3.Range(\"C2\").Value = 1\n    Sheet1.Range(\"C1\").Value = 1").is_err(), "K1: the hidden sheet is not written");
    assert_eq!(book(&mut s), expected, "K1 code-names-hidden: nothing changes");

    drop(s);
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.settle();
    run(&mut s, &rt, "    Sheet1.Range(\"C1\").Value = 1").expect("K1: a new book has Sheet1");
    let cells = book(&mut s);
    let first = order(&mut s).remove(0);
    assert_eq!(cells[&first], Cells::from([((0, 2), number(1.0))]), "K1: a new book");
}

/// K2: once the sheets of an opened book are moved, added or renamed, its code names are refused with 1004: they may be another sheet's.
fn k2_code_name_after_change() {
    let rt = runtime();
    for change in ["move", "add", "rename"] {
        let mut s = open("code-names");
        let data = slide_named(&mut s, "Data");
        s.update(|e, _, cx| {
            let id = e.presentation().next_free_id();
            let command = match change {
                "move" => SheetCommand::MoveSheet { sheet: data, to: 1 },
                "add" => SheetCommand::AddSheet { index: 0, name: "Made".into(), sheet: SlideId(id), shape: ShapeId(id + 1) },
                _ => SheetCommand::RenameSheet { sheet: data, name: "Renamed".into() },
            };
            e.run_sheet(vec![Command::Sheet(command)], cx);
        });
        s.settle();
        let before = book(&mut s);
        assert_ne!(order(&mut s), ["Data", "Summary"], "K2 {change}: the sheets are changed");
        for code in ["Sheet1", "Sheet3"] {
            let result = run(&mut s, &rt, &format!("    Worksheets(\"Summary\").Range(\"D1\").Value = 1\n    {code}.Range(\"C1\").Value = 1"));
            assert!(is_1004(&result), "K2 {change} {code}: 1004 expected, got {result:?}");
            assert_eq!(book(&mut s), before, "K2 {change} {code}: nothing changes");
        }
        // By the sheet's name it goes on.
        run(&mut s, &rt, "    Worksheets(\"Summary\").Range(\"D1\").Value = 1").unwrap_or_else(|e| panic!("K2 {change}: by name: {e}"));
        // As the refusal says: saved and opened again, the code names go with their sheets.
        s.save_as("k2-saved.xlsx");
        s.reload_saved();
        s.settle();
        let mut expected = book(&mut s);
        run(&mut s, &rt, "    Sheet3.Range(\"H9\").Value = Sheet3.Name\n    Sheet1.Range(\"H9\").Value = Sheet1.Name").unwrap_or_else(|e| panic!("K2 {change}: opened again: {e}"));
        for name in [if change == "rename" { "Renamed" } else { "Data" }, "Summary"] {
            expected.get_mut(name).unwrap().insert((8, 7), text(name));
        }
        assert_eq!(book(&mut s), expected, "K2 {change}: opened again");
    }
}

/// K3: an opened sheet with no code name is not found by one, nor by its own name written as one.
fn k3_no_code_name() {
    let rt = runtime();
    for file in ["plain", "hidden-first", "hidden-sheet3", "code-names"] {
        let mut s = open(file);
        let before = book(&mut s);
        let words: &[&str] = if file == "code-names" { &["Data", "Summary"] } else { &["Sheet1", "Sheet2", "Sheet3", "Data", "Summary"] };
        for word in words {
            let result = run(&mut s, &rt, &format!("    {word}.Range(\"C1\").Value = 1"));
            assert!(result.is_err(), "K3 {file}: {word} is no sheet");
            assert_eq!(book(&mut s), before, "K3 {file} {word}: nothing changes");
        }
    }
}

/// Data with numbers in A1:A6 (3, 1, 2, 3, 1, 2), other numbers in D1:E6 and `=A1*2` … `=A6*2` in B1:B6.
fn with_formulas() -> Scenario {
    let mut s = open("plain");
    let a = [3.0, 1.0, 2.0, 3.0, 1.0, 2.0];
    put(&mut s, "Data", (0..6).flat_map(|r| [(r, 0, a[r as usize]), (r, 3, f64::from(6 - r)), (r, 4, f64::from(r))]));
    let sheet = slide_named(&mut s, "Data");
    s.update(|e, _, cx| {
        let edits = (0..6).map(|r| CellEdit { row: r, column: 1, input: CellInput::Formula(format!("A{}*2", r + 1)) }).collect();
        e.document.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).expect("the formulas are set");
        cx.notify();
    });
    s.settle();
    s
}

/// J1: `Sort` and `AutoFill` of formulas, and a sort by a second or a third key, are refused with 1004; values are sorted and filled as before.
fn j1_sort_autofill() {
    let rt = runtime();
    let mut s = with_formulas();
    let before = book(&mut s);
    assert!(before["Data"][&(0, 1)].ends_with("=A1*2"), "J1: the formulas are there: {}", before["Data"][&(0, 1)]);
    for statement in [
        "Range(\"A1:B6\").Sort Key1:=w.Range(\"A1\"), Order1:=1, Header:=2",
        "Range(\"B1:B6\").Sort Key1:=w.Range(\"B1\"), Order1:=2, Header:=2",
        "Range(\"D1:E6\").Sort Key1:=w.Range(\"D1\"), Order1:=1, Key2:=w.Range(\"E1\"), Order2:=1, Header:=2",
        "Range(\"D1:E6\").Sort Key1:=w.Range(\"D1\"), Order1:=1, Key2:=w.Range(\"E1\"), Order2:=1, Key3:=w.Range(\"D1\"), Order3:=1, Header:=2",
        "Range(\"B1\").AutoFill w.Range(\"B1:B9\")",
        "Range(\"B1:B2\").AutoFill Destination:=w.Range(\"B1:B9\"), Type:=1",
        "Range(\"A1:B1\").AutoFill w.Range(\"A1:B9\")",
        "Range(\"B1\").AutoFill w.Range(\"B1:C1\")",
    ] {
        let result = run(&mut s, &rt, &format!("    Dim w As Object\n    Set w = Worksheets(\"Data\")\n    w.Range(\"H1\").Value = 1\n    w.{statement}"));
        assert!(is_1004(&result), "J1 {statement}: 1004 expected, got {result:?}");
        assert_eq!(book(&mut s), before, "J1 {statement}: nothing changes");
    }
    run(
        &mut s,
        &rt,
        "    Dim w As Object\n    Set w = Worksheets(\"Data\")\n    w.Range(\"D1:E6\").Sort Key1:=w.Range(\"D1\"), Order1:=1, Header:=2\n    w.Range(\"G1\").Value = 10\n    w.Range(\"G2\").Value = 20\n    w.Range(\"G1:G2\").AutoFill Destination:=w.Range(\"G1:G4\")",
    )
    .expect("J1: values");
    let mut expected = before;
    let cells = expected.get_mut("Data").unwrap();
    for r in 0..6 {
        cells.insert((r, 3), number(f64::from(r + 1)));
        cells.insert((r, 4), number(f64::from(5 - r)));
    }
    for r in 0..4 {
        cells.insert((r, 6), number(f64::from(10 * (r + 1))));
    }
    assert_eq!(book(&mut s), expected, "J1: values are sorted and filled");
}

/// J2: a command that reads values and writes them does not leave the value of a formula in its place. Each is done as Excel does it (the formula stays, a
/// copied one has its references moved), or is an error and nothing changes.
fn j2_formulas_kept() {
    let rt = runtime();
    // (the statements, the cell a formula is copied to and that formula)
    let cases: [(&str, Option<((u32, u32), &str)>); 10] = [
        // The results 6, 2 and 4 are found in B; none is written in a formula but `2`.
        ("w.Range(\"B1:B6\").Replace What:=\"6\", Replacement:=\"9\", LookAt:=1", None),
        ("w.Range(\"B1:B6\").Replace What:=\"4\", Replacement:=\"9\", LookAt:=2", None),
        ("w.Range(\"A1:B6\").RemoveDuplicates Columns:=1, Header:=2", None),
        ("w.Range(\"B1\").Copy w.Range(\"H3\")", Some(((2, 7), "G3*2"))),
        ("w.Range(\"B1\").Copy\n    w.Range(\"H3\").PasteSpecial", Some(((2, 7), "G3*2"))),
        ("w.Range(\"B1\").Copy\n    w.Range(\"H3\").PasteSpecial -4123", Some(((2, 7), "G3*2"))),
        ("w.Range(\"B1\").Cut w.Range(\"H3\")", Some(((2, 7), "A1*2"))),
        ("w.Range(\"B6:B7\").FillDown", Some(((6, 1), "A7*2"))),
        ("w.Range(\"B1:C1\").FillRight", Some(((0, 2), "B1*2"))),
        ("w.Range(\"A1:B6\").TextToColumns", None),
    ];
    for (statement, target) in cases {
        let mut s = with_formulas();
        let before = book(&mut s);
        let result = run(&mut s, &rt, &format!("    Dim w As Object\n    Set w = Worksheets(\"Data\")\n    {statement}"));
        let after = book(&mut s);
        if result.is_err() {
            assert_eq!(after, before, "J2 {statement}: an error ({result:?}), and nothing changes");
            continue;
        }
        let duplicates = statement.contains("RemoveDuplicates");
        for r in 0..6 {
            let cell = after["Data"].get(&(r, 1));
            // Three rows stay without the duplicates; a cut cell is empty.
            if (duplicates && r >= 3) || (statement.contains(".Cut") && r == 0) {
                assert_eq!(cell, None, "J2 {statement}: B{} is empty", r + 1);
            } else {
                assert!(cell.is_some_and(|c| c.contains(" =")), "J2 {statement}: B{} is a formula still: {cell:?}", r + 1);
            }
        }
        if let Some((at, formula)) = target {
            let cell = after["Data"].get(&at);
            assert!(cell.is_some_and(|c| c.ends_with(&format!(" ={formula}"))), "J2 {statement}: ={formula} expected at {at:?}, got {cell:?}");
        }
    }
}
