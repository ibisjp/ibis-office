// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0429: after rows, columns or sheets are put in, taken out or moved, cells are moved, sorted or taken out as duplicates, every formula has the value the whole
//! workbook calculated again gives it. (`=Items[@Count]*2` of another sheet and `=SUMIFS(D!A:A,D!$C:$C,D!C3)` kept their old values: their text did not change.)
//! K0430: `=SUM(D!$A$2:A2)` keeps its `$` when a row is put in.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

/// The formulas of row 2 of the sheet `F`, copied down to row 14. (`D` has numbers, words and the table Items in E1:E13, `Jan` to `Mar` a column of numbers.)
const FORMULAS: &[&str] = &[
    "=Items[@Count]*2",
    "=SUM(Items[Count])",
    "=ROWS(Items)",
    "=SUM(Items[[#Headers],[#Data],[Count]])",
    "=SUMIFS(D!A:A,D!$C:$C,D!C2)",
    "=SUM(D!2:2)",
    "=D!A2+1",
    "=SUM(D!$A$2:A2)",
    "=SUM(Counts)",
    "=ROWS(Counts)",
    "=COUNT(Twice)",
    "=SUM(Jan:Mar!A2)",
    "=ROW()+COLUMN()",
    "=INDEX(D!A:A,ROW())",
    "=COUNTIF(D!C:C,\"fig\")",
    "=SHEET(Mar!A1)+SHEETS()",
    "=SUM(A2:F2)",
    "=IFERROR(VLOOKUP(\"fig\",D!C:E,3,FALSE),0)",
    "=Items[@Count]&FORMULATEXT(G2)",
    // (Reported by the ibisWorks team: old values after rows and columns came and went.)
    "=SUM(D!B:B)",
    "=INDEX(D!B:B,4)",
];

struct T {
    s: Service,
    dir: PathBuf,
    x: String,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::write(dir.join("blank.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
        let s = Service::new(&[dir.clone()], false, Limits::default());
        let mut t = Self { s, dir, x: String::new() };
        t.book();
        t
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = json!(self.x);
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn book(&mut self) {
        let path = self.dir.join("blank.xlsx");
        if !self.x.is_empty() {
            self.call("app_close_document", json!({ "discard": true }));
        }
        self.x = self.s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        let first = self.call("xlsx_list_sheets", json!({}))["sheets"][0]["name"].as_str().unwrap().to_string();
        self.call("xlsx_rename_sheet", json!({ "sheet": first, "name": "D" }));
        for name in ["F", "Jan", "Feb", "Mar"] {
            self.call("xlsx_add_sheet", json!({ "name": name }));
        }
        // (Row 9 has the values of row 8: a place whose content stays the same though its row moved.)
        let words = ["pear", "fig", "apple"];
        let rows: Vec<Value> = (0..12u32).map(|r| if r == 7 { 6 } else { r }).map(|r| json!([(r * 7 + 1) % 31, r * r + 2, words[r as usize % 3], null, r + 3])).collect();
        self.call("xlsx_set_cells", json!({ "sheet": "D", "range": "A1:E1", "values": [["num", "sq", "word", null, "Count"]] }));
        self.call("xlsx_set_cells", json!({ "sheet": "D", "range": "A2:E13", "values": rows }));
        self.call("xlsx_set_table", json!({ "sheet": "D", "range": "E1:E13", "name": "Items" }));
        for (n, name) in ["Jan", "Feb", "Mar"].into_iter().enumerate() {
            let rows: Vec<Value> = (0..14).map(|r| json!([(n + 1) * 100 + r])).collect();
            self.call("xlsx_set_cells", json!({ "sheet": name, "range": "A1:A14", "values": rows }));
        }
        self.call("xlsx_add_name", json!({ "name": "Counts", "refers_to": "=D!$B$2:$B$13" }));
        self.call("xlsx_add_name", json!({ "name": "Twice", "refers_to": "=Items[Count]*2" }));
        let last = (b'A' + FORMULAS.len() as u8 - 1) as char;
        self.call("xlsx_set_cells", json!({ "sheet": "F", "range": format!("A2:{last}2"), "values": [FORMULAS] }));
        for row in 3..=14 {
            self.call("xlsx_copy_cells", json!({ "sheet": "F", "range": format!("A2:{last}2"), "to": format!("A{row}") }));
        }
        // The sheet of the data has formulas too, which move with their rows.
        self.call("xlsx_set_cells", json!({ "sheet": "D", "range": "G2:I2", "values": [["=E2*10", "=SUM(E:E)", "=SUM(E$2:E2)"]] }));
        for row in 3..=13 {
            self.call("xlsx_copy_cells", json!({ "sheet": "D", "range": "G2:I2", "to": format!("G{row}") }));
        }
    }

    /// What every formula of the workbook says and shows.
    fn all(&mut self) -> Vec<(String, String, String)> {
        let sheets: Vec<String> = self.call("xlsx_list_sheets", json!({}))["sheets"].as_array().unwrap().iter().filter(|s| s["state"] == json!("visible")).map(|s| s["name"].as_str().unwrap().to_string()).collect();
        let mut out = Vec::new();
        for sheet in sheets {
            let [values, formulas] = ["value", "formula"].map(|kind| self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": "A1:X20", "kind": kind }))["rows"].clone());
            for (r, row) in formulas.as_array().unwrap().iter().enumerate() {
                for (c, f) in row.as_array().unwrap().iter().enumerate() {
                    if f.as_str().is_some_and(|f| f.starts_with('=')) {
                        out.push((format!("{sheet}!{}{}", (b'A' + c as u8) as char, r + 1), f.as_str().unwrap().to_string(), values[r][c].to_string()));
                    }
                }
            }
        }
        out
    }

    fn fresh_everywhere(&mut self, what: &str, wrong: &mut Vec<String>) {
        let edited = self.all();
        assert!(edited.len() > 100, "{what}: {} formulas", edited.len());
        self.call("xlsx_calculate_workbook", json!({}));
        let again = self.all();
        assert_eq!(edited.len(), again.len());
        let bad: Vec<_> = edited.iter().zip(&again).filter(|(a, b)| a != b).map(|(a, b)| format!("{} {} is {}, calculated again {}", a.0, a.1, a.2, b.2)).collect();
        if !bad.is_empty() {
            wrong.push(format!("{what}: {} formulas, {}", bad.len(), bad[..bad.len().min(4)].join("; ")));
        }
    }
}

/// Each edit that moves, takes away or puts in cells, on a workbook of its own.
#[test]
fn k0429_every_edit_that_moves_cells_calculates_what_sees_them() {
    let edits: Vec<(&str, Value)> = vec![
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 4 })),
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 1 })),
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 9, "count": 3 })),
        ("xlsx_insert_rows", json!({ "sheet": "F", "at": 3 })),
        ("xlsx_insert_rows", json!({ "sheet": "Feb", "at": 2 })),
        ("xlsx_delete_rows", json!({ "sheet": "D", "at": 9, "count": 2 })),
        ("xlsx_delete_rows", json!({ "sheet": "D", "at": 8 })),
        ("xlsx_delete_rows", json!({ "sheet": "D", "at": 13 })),
        ("xlsx_delete_rows", json!({ "sheet": "F", "at": 5 })),
        ("xlsx_delete_rows", json!({ "sheet": "Feb", "at": 2 })),
        ("xlsx_insert_columns", json!({ "sheet": "D", "at": 1 })),
        ("xlsx_insert_columns", json!({ "sheet": "D", "at": 4 })),
        ("xlsx_insert_columns", json!({ "sheet": "F", "at": 3 })),
        ("xlsx_delete_columns", json!({ "sheet": "D", "at": 2 })),
        ("xlsx_delete_columns", json!({ "sheet": "D", "at": 4 })),
        ("xlsx_delete_columns", json!({ "sheet": "F", "at": 2 })),
        ("xlsx_sort_range", json!({ "sheet": "D", "range": "A1:C13", "keys": [{ "column": "A" }], "has_header": true })),
        ("xlsx_sort_range", json!({ "sheet": "D", "range": "E1:E13", "keys": [{ "column": "E", "order": "descending" }], "has_header": true })),
        ("xlsx_sort_range", json!({ "sheet": "F", "range": "A2:H14", "keys": [{ "column": "G" }], "has_header": false })),
        ("xlsx_remove_duplicates", json!({ "sheet": "D", "range": "A1:C13", "has_header": true })),
        ("xlsx_remove_duplicates", json!({ "sheet": "D", "range": "C1:C13", "has_header": true })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "A3:C5", "to": "A20" })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "C2:C13", "to": "K2" })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "E1:E13", "to": "E3" })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "A2:A4", "to": "B8" })),
        ("xlsx_move_cells", json!({ "sheet": "F", "range": "A2:C4", "to": "A17" })),
        ("xlsx_move_sheet", json!({ "sheet": "Feb", "index": 0 })),
        ("xlsx_move_sheet", json!({ "sheet": "Mar", "index": 2 })),
        ("xlsx_add_sheet", json!({ "name": "New", "index": 3 })),
        ("xlsx_copy_sheet", json!({ "sheet": "Feb", "name": "Copy" })),
        ("xlsx_copy_sheet", json!({ "sheet": "D", "name": "Copy" })),
        ("xlsx_rename_sheet", json!({ "sheet": "Feb", "name": "Second" })),
        ("xlsx_rename_sheet", json!({ "sheet": "D", "name": "The data" })),
        ("xlsx_delete_sheet", json!({ "sheet": "Feb" })),
        ("xlsx_delete_sheet", json!({ "sheet": "D" })),
        ("xlsx_hide_sheet", json!({ "sheet": "Feb" })),
        ("xlsx_hide_sheet", json!({ "sheet": "D" })),
    ];
    let mut t = T::new("k0429-edits");
    let mut wrong = Vec::new();
    t.fresh_everywhere("the workbook as made", &mut wrong);
    for (tool, args) in edits {
        t.book();
        let before = t.all();
        let what = format!("{tool} {args}");
        t.call(tool, args);
        t.fresh_everywhere(&what, &mut wrong);
        // Undone, the workbook is what it was (the calculation above is an edit of its own).
        t.call("app_undo_document", json!({}));
        while t.all() != before {
            let undone = t.call("app_undo_document", json!({}));
            assert_eq!(undone["undone"], json!(1), "{what}: not the workbook before");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The two that were found: Excel's values.
#[test]
fn k0429_a_table_row_and_a_whole_column_after_rows_come_and_go() {
    let mut t = T::new("k0429-found");
    // The data as K0324's workbook has it.
    let words = ["pear", "fig", "apple"];
    let rows: Vec<Value> = (0..30).map(|r| json!([(r * 7 + 1) % 31, r * r + 2, words[r % 3], null, r + 3])).collect();
    t.call("xlsx_add_sheet", json!({ "name": "Data" }));
    t.call("xlsx_set_cells", json!({ "sheet": "Data", "range": "A1:E1", "values": [["num", "sq", "word", null, "Count"]] }));
    t.call("xlsx_set_cells", json!({ "sheet": "Data", "range": "A2:E31", "values": rows }));
    t.call("xlsx_set_table", json!({ "sheet": "Data", "range": "E1:E31", "name": "Rows" }));
    t.call("xlsx_set_cells", json!({ "sheet": "Jan", "range": "C10", "values": [["=Rows[@Count]*2"]] }));
    t.call("xlsx_set_cells", json!({ "sheet": "Jan", "range": "D3", "values": [["=SUMIFS(Data!A:A,Data!$C:$C,Data!C3)"]] }));
    let value = |t: &mut T, cell: &str| t.call("xlsx_get_cells", json!({ "sheet": "Jan", "range": cell, "kind": "value" }))["rows"][0][0].as_f64().unwrap();
    assert_eq!((value(&mut t, "C10"), value(&mut t, "D3")), (22.0, 157.0));
    t.call("xlsx_delete_rows", json!({ "sheet": "Data", "at": 9, "count": 2 }));
    assert_eq!(value(&mut t, "D3"), 138.0);
    t.call("app_undo_document", json!({}));
    t.call("xlsx_insert_rows", json!({ "sheet": "Data", "at": 4 }));
    assert_eq!(value(&mut t, "C10"), 20.0);
}

/// K0430: an area of one cell keeps the `$` of each corner when rows and columns come and go.
#[test]
fn k0430_a_running_total_keeps_its_corners() {
    let mut t = T::new("k0430");
    let formula = |t: &mut T, cell: &str| t.call("xlsx_get_cells", json!({ "sheet": "F", "range": cell, "kind": "formula" }))["rows"][0][0].as_str().unwrap().to_string();
    assert_eq!(formula(&mut t, "H2"), "=SUM(D!$A$2:A2)");
    for (tool, args, first, third) in [
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 4 }), "=SUM(D!$A$2:A2)", "=SUM(D!$A$2:A5)"),
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 1 }), "=SUM(D!$A$3:A3)", "=SUM(D!$A$3:A5)"),
        ("xlsx_delete_rows", json!({ "sheet": "D", "at": 3, "count": 2 }), "=SUM(D!$A$2:A2)", "=SUM(D!$A$2:A2)"),
        ("xlsx_insert_columns", json!({ "sheet": "D", "at": 1 }), "=SUM(D!$B$2:B2)", "=SUM(D!$B$2:B4)"),
    ] {
        t.call(tool, args.clone());
        assert_eq!((formula(&mut t, "H2").as_str(), formula(&mut t, "H4").as_str()), (first, third), "{tool} {args}");
        t.call("app_undo_document", json!({}));
    }
}

/// Formulas whose result fills cells beside them: of one cell, of more, as many as the data say, of a table's column, one whose way is barred, and those that read what they fill.
#[test]
fn k0429_arrays_are_laid_out_again_when_cells_move() {
    let arrays = |t: &mut T| {
        t.book();
        t.call("xlsx_add_sheet", json!({ "name": "S" }));
        for (cell, formula) in [
            ("A2", "=D!A2:A7"),
            ("B2", "=SORT(D!B2:B13)"),
            ("C2", "=FILTER(D!A2:B13,D!C2:C13=\"fig\")"),
            ("F2", "=Items[Count]*2"),
            ("G2", "=SUM(A2#)"),
            ("G3", "=COUNT(D!A:A)"),
            ("G4", "=SUM(B2:B13)"),
            ("G5", "=ROWS(C2#)"),
            ("H2", "=SEQUENCE(4)"),
            ("I2", "=SEQUENCE(4)"),
            ("K2", "=UNIQUE(D!C:C)"),
            ("L2", "=D!A2:A2"),
        ] {
            t.call("xlsx_set_cells", json!({ "sheet": "S", "range": cell, "values": [[formula]] }));
        }
        // In the way of I2, beside the others.
        t.call("xlsx_set_cells", json!({ "sheet": "S", "range": "I4", "values": [["bar"]] }));
        t.call("xlsx_set_cells", json!({ "sheet": "S", "range": "N2", "values": [["loose"]] }));
    };
    let shown = |t: &mut T| t.call("xlsx_get_cells", json!({ "sheet": "S", "range": "A1:P25", "kind": "value" }))["rows"].clone();
    let edits: Vec<(&str, Value)> = vec![
        ("xlsx_insert_rows", json!({ "sheet": "D", "at": 4 })),
        ("xlsx_delete_rows", json!({ "sheet": "D", "at": 4, "count": 2 })),
        ("xlsx_insert_rows", json!({ "sheet": "S", "at": 1 })),
        ("xlsx_insert_rows", json!({ "sheet": "S", "at": 20 })),
        ("xlsx_insert_columns", json!({ "sheet": "S", "at": 1 })),
        ("xlsx_delete_rows", json!({ "sheet": "S", "at": 4 })),
        ("xlsx_sort_range", json!({ "sheet": "D", "range": "A1:C13", "keys": [{ "column": "A" }], "has_header": true })),
        ("xlsx_sort_range", json!({ "sheet": "D", "range": "E1:E13", "keys": [{ "column": "E", "order": "descending" }], "has_header": true })),
        ("xlsx_remove_duplicates", json!({ "sheet": "D", "range": "A1:C13", "has_header": true })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "A3:C5", "to": "A20" })),
        ("xlsx_move_cells", json!({ "sheet": "D", "range": "A2:A4", "to": "B8" })),
        // The bar goes: I2 fills its cells. The loose one comes: H2 is barred.
        ("xlsx_move_cells", json!({ "sheet": "S", "range": "I4", "to": "N9" })),
        ("xlsx_move_cells", json!({ "sheet": "S", "range": "N2", "to": "H4" })),
        ("xlsx_move_cells", json!({ "sheet": "S", "range": "N2", "to": "C20" })),
        // The formula itself goes with what it fills, to where a cell bars it and where none does.
        ("xlsx_move_cells", json!({ "sheet": "S", "range": "H2:H5", "to": "N10" })),
        ("xlsx_move_cells", json!({ "sheet": "S", "range": "L2", "to": "P2" })),
    ];
    let mut t = T::new("k0429-arrays");
    let mut wrong = Vec::new();
    arrays(&mut t);
    let whole = shown(&mut t);
    assert!(whole[2][0].is_number() && whole[3][7] == json!(3.0) && whole[1][8] != json!(1), "the arrays as made: {whole}");
    for (tool, args) in edits {
        arrays(&mut t);
        let what = format!("{tool} {args}");
        t.call(tool, args);
        let edited = shown(&mut t);
        t.fresh_everywhere(&what, &mut wrong);
        let again = shown(&mut t);
        if edited != again {
            wrong.push(format!("{what}: the cells show {edited}, calculated again {again}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
