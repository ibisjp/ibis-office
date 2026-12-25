// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0318 (design: tasks/doc/test-design/K0318.md): the commands read and write a hidden and a very hidden sheet as they do a shown one, and it stays hidden (Excel's VBA does the same). `hidden.xlsx`
//! and `shown.xlsx` are the same workbook but for the states of `Hid` and `Very`: a command must do in the one what it does in the other.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service, catalog};
use serde_json::{Value, json};

const SHEETS: [&str; 2] = ["Hid", "Very"];

/// The reads of one sheet (the arguments besides the sheet).
fn reads() -> Vec<(&'static str, Value)> {
    vec![
        ("xlsx_get_used_range", json!({})),
        ("xlsx_get_cells", json!({ "range": "A1:J14", "kind": "value" })),
        ("xlsx_get_cells", json!({ "range": "A1:J14", "kind": "formula" })),
        ("xlsx_get_cells", json!({ "range": "A1:J14", "kind": "text" })),
        ("xlsx_get_cells", json!({ "range": "A1:J14", "kind": "format" })),
        ("xlsx_find_text", json!({ "query": "apple" })),
        ("xlsx_get_page_setup", json!({})),
        ("xlsx_get_sheet_view", json!({})),
        ("xlsx_list_charts", json!({})),
        ("xlsx_list_comments", json!({})),
        ("xlsx_list_conditional_formats", json!({})),
        ("xlsx_list_hyperlinks", json!({})),
        ("xlsx_list_tables", json!({})),
        ("xlsx_list_validations", json!({})),
    ]
}

/// The edits of one sheet, each done to the workbook of the file.
fn edits() -> Vec<(&'static str, Value)> {
    vec![
        ("xlsx_set_cells", json!({ "range": "B2:B3", "values": [[7], ["=B2+1"]] })),
        ("xlsx_clear_cells", json!({ "range": "B2:B3", "what": "all" })),
        ("xlsx_set_format", json!({ "range": "A1:C1", "bold": true, "number_format": "0.00" })),
        ("xlsx_set_borders", json!({ "range": "A1:C5", "edges": ["outline"], "style": "thin" })),
        ("xlsx_insert_rows", json!({ "at": 2, "count": 2 })),
        ("xlsx_delete_rows", json!({ "at": 2 })),
        ("xlsx_insert_columns", json!({ "at": "B" })),
        ("xlsx_delete_columns", json!({ "at": "A" })),
        ("xlsx_set_size", json!({ "axis": "row", "at": 2, "size": 40 })),
        ("xlsx_hide_rows", json!({ "at": 2 })),
        ("xlsx_hide_columns", json!({ "at": "B" })),
        ("xlsx_merge_cells", json!({ "range": "A7:B8" })),
        ("xlsx_sort_range", json!({ "range": "A1:B5", "keys": [{ "column": "A" }], "has_header": true })),
        ("xlsx_copy_cells", json!({ "range": "A1:B2", "to": "A8" })),
        ("xlsx_move_cells", json!({ "range": "A5:B5", "to": "A8" })),
        ("xlsx_replace_text", json!({ "find": "apple", "replace": "plum" })),
        ("xlsx_remove_duplicates", json!({ "range": "A1:A5", "has_header": true })),
        ("xlsx_apply_subtotal", json!({ "range": "A1:B5", "group_by": "A", "function": "sum", "columns": ["B"] })),
        ("xlsx_insert_chart", json!({ "kind": "column_clustered", "data_range": "A1:B5" })),
        ("xlsx_insert_shape", json!({ "kind": "rect", "frame": { "x": 10, "y": 100, "width": 60, "height": 30 } })),
        ("xlsx_set_validation", json!({ "range": "A7", "kind": "list", "items": ["a", "b"] })),
        ("xlsx_add_conditional_format", json!({ "range": "B2:B5", "rule": { "type": "duplicate" }, "format": { "fill": "#FF0000" } })),
        ("xlsx_set_auto_filter", json!({ "range": "A1:B5" })),
        ("xlsx_set_table", json!({ "range": "A1:B5", "name": "Fruit" })),
        ("xlsx_set_hyperlink", json!({ "range": "A3", "url": "https://example.org/" })),
        ("xlsx_add_comment", json!({ "cell": "A4", "text": "new" })),
        ("xlsx_set_page_setup", json!({ "orientation": "landscape" })),
        ("xlsx_set_protection", json!({ "value": true })),
        // The tab's colour is the sheet's (VBA's Worksheet.Tab), not the window's.
        ("xlsx_set_sheet_view", json!({ "tab_color": "#00AA00" })),
    ]
}

/// The edits that take away what `Hid` has in the file (`Very` has none of them).
fn edits_of_hid() -> Vec<(&'static str, Value)> {
    vec![("xlsx_unmerge_cells", json!({ "range": "G1:H1" })), ("xlsx_delete_comment", json!({ "cell": "B3" })), ("xlsx_delete_conditional_format", json!({ "index": 0 }))]
}

/// What belongs to the window (VBA's Window: ActiveWindow.FreezePanes, .Zoom, .DisplayGridlines …): a hidden sheet has none.
fn of_the_window() -> Vec<(&'static str, Value)> {
    vec![
        ("xlsx_set_freeze_panes", json!({ "cell": "B2" })),
        ("xlsx_set_sheet_view", json!({ "zoom": 150 })),
        ("xlsx_set_sheet_view", json!({ "gridlines": false })),
        ("xlsx_set_sheet_view", json!({ "headings": false })),
        ("xlsx_set_sheet_view", json!({ "show_formulas": true })),
        ("xlsx_set_sheet_view", json!({ "show_zeros": false })),
        // Not half done: the colour is not set when the zoom cannot be.
        ("xlsx_set_sheet_view", json!({ "tab_color": "#00AA00", "zoom": 150 })),
    ]
}

/// The tools with a `sheet` that have a test of their own below.
const APART: [&str; 9] = ["xlsx_show_sheet", "xlsx_hide_sheet", "xlsx_delete_sheet", "xlsx_rename_sheet", "xlsx_move_sheet", "xlsx_copy_sheet", "xlsx_show_rows", "xlsx_show_columns", "xlsx_set_chart"];
const APART_TOO: [&str; 1] = ["xlsx_delete_chart"];

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["hidden.xlsx", "shown.xlsx"] {
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0318-hidden-sheets").join(f), dir.join(f)).unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    /// The call's result, or the code of its error.
    fn ask(&mut self, x: &str, tool: &str, args: &Value) -> Result<Value, String> {
        let mut args = args.clone();
        args["document_id"] = json!(x);
        self.s.call(tool, &args).map_err(|e| e.code.to_string())
    }

    fn call(&mut self, x: &str, tool: &str, args: Value) -> Value {
        self.ask(x, tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn open(&mut self, name: &str) -> String {
        self.s.call("app_open_document", &json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string()
    }

    fn close(&mut self, x: &str) {
        self.call(x, "app_close_document", json!({ "discard": true }));
    }

    fn reopen(&mut self, x: &str, name: &str) -> String {
        let path = self.dir.join(name).to_string_lossy().into_owned();
        self.call(x, "app_save_document", json!({ "path": path, "overwrite": "force" }));
        self.open(name)
    }

    fn states(&mut self, x: &str) -> Vec<(String, String)> {
        self.call(x, "xlsx_list_sheets", json!({}))["sheets"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap().into(), s["state"].as_str().unwrap().into())).collect()
    }

    /// All that is read of a sheet.
    fn dump(&mut self, x: &str, sheet: &str) -> Vec<(String, Result<Value, String>)> {
        reads()
            .into_iter()
            .map(|(tool, mut args)| {
                args["sheet"] = json!(sheet);
                let read = self.ask(x, tool, &args).map(plain);
                (format!("{tool} {args}"), read)
            })
            .collect()
    }

    fn all(&mut self, x: &str) -> Vec<(String, Result<Value, String>)> {
        let names = self.ask(x, "xlsx_list_names", &json!({})).map(plain);
        ["Front", "Hid", "Very", "Two", "Last"].iter().flat_map(|s| self.dump(x, s)).chain([("names".to_string(), names)]).collect()
    }
}

/// `value` without what differs from document to document (the document's and the shapes' ids, the revision).
fn plain(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(k, _)| !matches!(k.as_str(), "document_id" | "revision" | "shape" | "shape_id" | "chart" | "id")).map(|(k, v)| (k, plain(v))).collect()),
        Value::Array(list) => Value::Array(list.into_iter().map(plain).collect()),
        v => v,
    }
}

fn first_difference(a: &[(String, Result<Value, String>)], b: &[(String, Result<Value, String>)]) -> Option<String> {
    a.iter().zip(b).find(|(a, b)| a != b).map(|(a, b)| format!("{}: {:?}, not {:?}", a.0, a.1, b.1).chars().take(500).collect())
}

fn states_of_the_file() -> Vec<(String, String)> {
    [("Front", "visible"), ("Hid", "hidden"), ("Very", "very_hidden"), ("Two", "visible"), ("Last", "visible")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// T01: every tool that takes a sheet is in one of the lists above (a new one must be added here).
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t01_every_tool_with_a_sheet_is_tested() {
    let mut tested: Vec<&str> = reads().iter().chain(&edits()).chain(&edits_of_hid()).chain(&of_the_window()).map(|t| t.0).collect();
    tested.extend(APART);
    tested.extend(APART_TOO);
    let missing: Vec<&str> = catalog().iter().filter(|t| t.name.starts_with("xlsx_") && (t.schema)()["properties"].get("sheet").is_some() && !tested.contains(&t.name)).map(|t| t.name).collect();
    assert!(missing.is_empty(), "not tested on a hidden sheet: {missing:?}");
}

/// T02: every read of a hidden and of a very hidden sheet gives what it gives of the shown one, and changes nothing.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t02_every_read_of_a_hidden_sheet_is_that_of_the_shown_one() {
    let mut t = T::new("k0318_t02");
    let (h, s) = (t.open("hidden.xlsx"), t.open("shown.xlsx"));
    let mut failed = Vec::new();
    for sheet in SHEETS {
        for ((what, a), (_, b)) in t.dump(&h, sheet).into_iter().zip(t.dump(&s, sheet)) {
            assert!(b.is_ok(), "{what} of the shown sheet: {b:?}");
            if a != b {
                failed.push(format!("{what}: {a:?}").chars().take(300).collect::<String>());
            }
        }
    }
    assert!(failed.is_empty(), "{} reads:\n{}", failed.len(), failed.join("\n"));
    assert_eq!(t.states(&h), states_of_the_file());
    assert_eq!(t.call(&h, "app_get_document_info", json!({}))["dirty"], false);
}

/// T03: every edit of a hidden and of a very hidden sheet does what it does to the shown one, in the sheet and in the others (their formulas, the names, the charts); the sheet stays hidden; one undo takes it
/// back, a redo gives it again; it is there after saving and opening again.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t03_every_edit_of_a_hidden_sheet_is_that_of_the_shown_one() {
    let mut t = T::new("k0318_t03");
    let mut failed = Vec::new();
    for sheet in SHEETS {
        for (tool, mut args) in edits().into_iter().chain(if sheet == "Hid" { edits_of_hid() } else { Vec::new() }) {
            args["sheet"] = json!(sheet);
            let (h, s) = (t.open("hidden.xlsx"), t.open("shown.xlsx"));
            let base = t.all(&h);
            let shown = t.ask(&s, tool, &args);
            assert!(shown.is_ok(), "{tool} {args} of the shown sheet: {shown:?}");
            let result = (|| {
                let edit = t.ask(&h, tool, &args).map_err(|e| e.to_string())?;
                if edit["can_undo"] != true {
                    return Err("nothing to undo".to_string());
                }
                let (expect, done) = (t.all(&s), t.all(&h));
                if let Some(d) = first_difference(&done, &expect) {
                    return Err(d);
                }
                if t.states(&h) != states_of_the_file() {
                    return Err(format!("the states: {:?}", t.states(&h)));
                }
                let undo = t.call(&h, "app_undo_document", json!({}));
                if undo["can_undo"] != false {
                    return Err("more than one step to undo".into());
                }
                if let Some(d) = first_difference(&t.all(&h), &base) {
                    return Err(format!("undone: {d}"));
                }
                t.call(&h, "app_redo_document", json!({}));
                if let Some(d) = first_difference(&t.all(&h), &expect) {
                    return Err(format!("done again: {d}"));
                }
                let (ry, sy) = (t.reopen(&h, &format!("h-{sheet}-{tool}.xlsx")), t.reopen(&s, &format!("s-{sheet}-{tool}.xlsx")));
                let (read, expect, states) = (t.all(&ry), t.all(&sy), t.states(&ry));
                t.close(&ry);
                t.close(&sy);
                if states != states_of_the_file() {
                    return Err(format!("opened again, the states: {states:?}"));
                }
                first_difference(&read, &expect).map_or(Ok(()), |d| Err(format!("opened again: {d}")))
            })();
            if let Err(e) = result {
                failed.push(format!("{tool} {args}: {e}"));
            }
            t.close(&h);
            t.close(&s);
        }
    }
    assert!(failed.is_empty(), "{} edits:\n{}", failed.len(), failed.join("\n"));
}

/// T04: what belongs to the window is refused for a hidden sheet, by its own code, and nothing is changed.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t04_what_belongs_to_the_window_is_not_supported_on_a_hidden_sheet() {
    let mut t = T::new("k0318_t04");
    let x = t.open("hidden.xlsx");
    for sheet in SHEETS {
        for (tool, mut args) in of_the_window() {
            args["sheet"] = json!(sheet);
            assert_eq!(t.ask(&x, tool, &args), Err("not_supported_on_hidden_sheet".to_string()), "{tool} {args}");
            assert_eq!(t.call(&x, "app_get_document_info", json!({}))["dirty"], false, "{tool} {args}: nothing is changed");
            args["sheet"] = json!("Two");
            assert!(t.ask(&x, tool, &args).is_ok(), "{tool} {args}: a shown sheet takes it");
            t.call(&x, "app_undo_document", json!({}));
        }
    }
}

/// T05: the formulas, the name and the chart that look at a hidden sheet follow its cells, by hand too when the calculation is manual.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t05_formulas_and_names_follow_the_cells_of_a_hidden_sheet() {
    let mut t = T::new("k0318_t05");
    let x = t.open("hidden.xlsx");
    let front = |t: &mut T, x: &str| t.call(x, "xlsx_get_cells", json!({ "sheet": "Front", "range": "G1:G4" }))["rows"].clone();
    assert_eq!(front(&mut t, &x), json!([[406.0], [406.0], [806.0], [1206.0]]));
    t.call(&x, "xlsx_set_cells", json!({ "sheet": "Hid", "range": "B2", "values": [[1000]] }));
    t.call(&x, "xlsx_set_cells", json!({ "sheet": "Very", "range": "B2", "values": [["=Hid!B2+1"]] }));
    let after = json!([[1306.0], [1306.0], [1607.0], [1206.0]]);
    assert_eq!(front(&mut t, &x), after);
    let y = t.reopen(&x, "t05.xlsx");
    assert_eq!(front(&mut t, &y), after, "opened again");
    // Manual calculation: only when asked.
    t.call(&y, "xlsx_set_calculation", json!({ "mode": "manual" }));
    t.call(&y, "xlsx_set_cells", json!({ "sheet": "Hid", "range": "B2", "values": [[2000]] }));
    assert_eq!(front(&mut t, &y), after, "manual: not yet");
    t.call(&y, "xlsx_calculate_workbook", json!({}));
    assert_eq!(front(&mut t, &y), json!([[2306.0], [2306.0], [2607.0], [1206.0]]), "calculated");
    // Cells copied from a shown sheet to a hidden one and back.
    t.call(&x, "xlsx_copy_cells", json!({ "sheet": "Two", "range": "A2:B2", "to": "A10", "to_sheet": "Hid" }));
    assert_eq!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Hid", "range": "A10:B10" }))["rows"], json!([["pear", 300.0]]));
    t.call(&x, "xlsx_copy_cells", json!({ "sheet": "Very", "range": "A3:B3", "to": "A10", "to_sheet": "Two" }));
    assert_eq!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Two", "range": "A10:B10" }))["rows"], json!([["apple", 201.0]]));
}

/// T06: a protected sheet refuses in the same way hidden or shown.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t06_protection_is_the_same_on_a_hidden_sheet() {
    let mut t = T::new("k0318_t06");
    let (h, s) = (t.open("hidden.xlsx"), t.open("shown.xlsx"));
    for sheet in SHEETS {
        for x in [&h, &s] {
            t.call(x, "xlsx_set_protection", json!({ "sheet": sheet, "value": true, "allow": { "format_cells": true } }));
        }
        for (tool, mut args) in edits() {
            args["sheet"] = json!(sheet);
            let (a, b) = (t.ask(&h, tool, &args), t.ask(&s, tool, &args));
            assert_eq!(a.as_ref().err(), b.as_ref().err(), "{tool} {args}");
            for (x, r) in [(&h, &a), (&s, &b)] {
                if r.is_ok() {
                    t.call(x, "app_undo_document", json!({}));
                }
            }
        }
    }
}

/// T07: a hidden sheet renamed, moved, copied, deleted; the numbers of the sheets count the shown ones, as before (`index` of xlsx_add_sheet and xlsx_move_sheet).
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t07_a_hidden_sheet_is_renamed_moved_copied_and_deleted() {
    let mut t = T::new("k0318_t07");
    for sheet in SHEETS {
        let state = if sheet == "Hid" { "hidden" } else { "very_hidden" };
        let x = t.open("hidden.xlsx");
        let place = |t: &mut T, x: &str, n: &str| t.states(x).iter().position(|s| s.0 == n);
        // Renamed: the formulas follow, it stays hidden.
        t.call(&x, "xlsx_rename_sheet", json!({ "sheet": sheet, "name": "New Name" }));
        assert_eq!(t.states(&x)[if sheet == "Hid" { 1 } else { 2 }], ("New Name".to_string(), state.to_string()));
        let cell = if sheet == "Hid" { "G1" } else { "G3" };
        assert_eq!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Front", "range": cell, "kind": "formula" }))["rows"], json!([["='New Name'!E1"]]));
        assert_eq!(t.call(&x, "app_undo_document", json!({}))["can_undo"], false);
        // Moved before the first shown sheet, and to the last place; an index past the shown sheets is refused as before.
        t.call(&x, "xlsx_move_sheet", json!({ "sheet": sheet, "index": 0 }));
        assert!(place(&mut t, &x, sheet) < place(&mut t, &x, "Front"), "{:?}", t.states(&x));
        t.call(&x, "xlsx_move_sheet", json!({ "sheet": sheet, "index": 2 }));
        assert!(place(&mut t, &x, sheet) > place(&mut t, &x, "Two"), "{:?}", t.states(&x));
        assert_eq!(t.ask(&x, "xlsx_move_sheet", &json!({ "sheet": "Front", "index": 3 })), Err("out_of_range".to_string()), "three sheets are shown");
        assert_eq!(t.states(&x).iter().find(|s| s.0 == sheet).unwrap().1, state);
        t.call(&x, "app_undo_document", json!({ "count": 2 }));
        assert_eq!(t.states(&x), states_of_the_file());
        // Deleted: what looked at it is #REF!.
        t.call(&x, "xlsx_delete_sheet", json!({ "sheet": sheet }));
        assert_eq!(place(&mut t, &x, sheet), None);
        assert!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Front", "range": cell, "kind": "formula" }))["rows"][0][0].as_str().unwrap().contains("#REF!"));
        let y = t.reopen(&x, &format!("t07-{sheet}.xlsx"));
        assert_eq!(t.states(&y), t.states(&x), "opened again");
        t.call(&x, "app_undo_document", json!({}));
        assert_eq!(t.states(&x), states_of_the_file());
        t.close(&x);
        t.close(&y);
    }
    // Copied: the copy is hidden too, as Excel's Worksheet.Copy makes it.
    let x = t.open("hidden.xlsx");
    t.call(&x, "xlsx_copy_sheet", json!({ "sheet": "Hid", "name": "Again" }));
    assert_eq!(t.states(&x).iter().find(|s| s.0 == "Again").unwrap().1, "hidden");
    assert_eq!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Again", "range": "B2:B5" }))["rows"], json!([[100.0], [101.0], [102.0], [103.0]]));
    // The number of a new sheet counts the shown ones: 1 is before `Two`.
    t.call(&x, "xlsx_add_sheet", json!({ "name": "Added", "index": 1 }));
    let shown: Vec<String> = t.states(&x).into_iter().filter(|s| s.1 == "visible").map(|s| s.0).collect();
    assert_eq!(shown, ["Front", "Added", "Two", "Last"]);
}

/// T08: rows and columns hidden and shown again, and a chart set and deleted, on a hidden sheet.
#[test]
#[ignore = "K0318: 実装待ち"]
fn k0318_t08_rows_columns_and_the_chart_of_a_hidden_sheet() {
    let mut t = T::new("k0318_t08");
    let x = t.open("hidden.xlsx");
    let lines = |t: &mut T, x: &str| {
        let r = t.call(x, "xlsx_get_used_range", json!({ "sheet": "Hid" }));
        json!([r["hidden_rows"], r["hidden_columns"]])
    };
    t.call(&x, "xlsx_hide_rows", json!({ "sheet": "Hid", "at": 2 }));
    t.call(&x, "xlsx_hide_columns", json!({ "sheet": "Hid", "at": "B" }));
    assert_eq!(lines(&mut t, &x), json!([["2"], ["B"]]));
    t.call(&x, "xlsx_show_rows", json!({ "sheet": "Hid", "at": 2 }));
    t.call(&x, "xlsx_show_columns", json!({ "sheet": "Hid", "at": "B" }));
    assert_eq!(lines(&mut t, &x), json!([[], []]));
    let charts = |t: &mut T, x: &str| t.call(x, "xlsx_list_charts", json!({ "sheet": "Hid" }))["charts"].as_array().unwrap().clone();
    let id = charts(&mut t, &x)[0]["shape_id"].clone();
    t.call(&x, "xlsx_set_chart", json!({ "sheet": "Hid", "chart": id, "title": "Hidden sales" }));
    let y = t.reopen(&x, "t08.xlsx");
    assert_eq!(charts(&mut t, &y)[0]["title"], "Hidden sales");
    t.call(&x, "xlsx_delete_chart", json!({ "sheet": "Hid", "chart": id }));
    assert!(charts(&mut t, &x).is_empty());
    assert_eq!(t.states(&x), states_of_the_file());
}

/// T09 (a guard, right before too): a very hidden sheet is not shown by xlsx_show_sheet; without `sheet` the searches and the replacing go over the shown sheets only, as Excel's 検索と置換 in the whole workbook.
#[test]
fn k0318_t09_what_is_not_changed() {
    let mut t = T::new("k0318_t09");
    let x = t.open("hidden.xlsx");
    assert_eq!(t.ask(&x, "xlsx_show_sheet", &json!({ "sheet": "Very" })), Err("unsupported_operation".to_string()));
    let found = t.call(&x, "xlsx_find_text", json!({ "query": "pear" })).to_string();
    assert!(found.contains("Two") && !found.contains("Hid") && !found.contains("Very"), "{found}");
    t.call(&x, "xlsx_replace_text", json!({ "find": "pear", "replace": "kiwi" }));
    t.call(&x, "xlsx_show_sheet", json!({ "sheet": "Hid" }));
    assert_eq!(t.call(&x, "xlsx_get_cells", json!({ "sheet": "Hid", "range": "A2" }))["rows"], json!([["pear"]]));
    assert_eq!(t.ask(&x, "xlsx_get_cells", &json!({ "sheet": "Nowhere", "range": "A1" })), Err("no_such_sheet".to_string()));
}
