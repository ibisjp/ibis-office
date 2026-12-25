// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0402: a protected sheet refuses to the edit tools what it refuses on the screen (the rule is one: `ibis_doc_model::sheet_protection`), and nothing is changed.
use std::path::Path;

use ibis_doc_service::{Access, Limits, Service, catalog};
use serde_json::{Value, json};

/// What the sheet's protection is to a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Needs {
    /// The cells unlocked.
    Cells,
    /// The permission of the name.
    Permission(&'static str),
    /// The permission and the cells unlocked.
    PermissionAndCells(&'static str),
    /// Nothing: a protected sheet lets it be done.
    Nothing,
    /// The protection taken off: no permission allows it.
    Unprotected,
}

/// Every edit of one sheet.
fn table() -> Vec<(&'static str, Value, Needs)> {
    use Needs::*;
    vec![
        ("xlsx_set_cells", json!({ "range": "B2:B3", "values": [[7], ["=B2+1"]] }), Cells),
        ("xlsx_clear_cells", json!({ "range": "B2:B3", "what": "contents" }), Cells),
        ("xlsx_clear_cells", json!({ "range": "B2:B3", "what": "formats" }), PermissionAndCells("format_cells")),
        ("xlsx_replace_text", json!({ "find": "apple", "replace": "plum" }), Cells),
        ("xlsx_copy_cells", json!({ "range": "A1:B2", "to": "A8" }), Cells),
        ("xlsx_move_cells", json!({ "range": "A5:B5", "to": "A8" }), Cells),
        ("xlsx_remove_duplicates", json!({ "range": "A1:A5", "has_header": true }), Unprotected),
        ("xlsx_apply_subtotal", json!({ "range": "A1:B5", "group_by": "A", "function": "sum", "columns": ["B"] }), Unprotected),
        ("xlsx_sort_range", json!({ "range": "A1:B5", "keys": [{ "column": "A" }], "has_header": true }), PermissionAndCells("sort")),
        ("xlsx_set_auto_filter", json!({ "range": "A1:B5" }), Unprotected),
        ("xlsx_set_format", json!({ "range": "A1:C1", "bold": true }), Permission("format_cells")),
        ("xlsx_set_borders", json!({ "range": "A1:C5", "edges": ["outline"], "style": "thin" }), Permission("format_cells")),
        ("xlsx_insert_rows", json!({ "at": 2, "count": 2 }), Permission("insert_rows")),
        ("xlsx_delete_rows", json!({ "at": 2 }), PermissionAndCells("delete_rows")),
        ("xlsx_insert_columns", json!({ "at": "B" }), Permission("insert_columns")),
        ("xlsx_delete_columns", json!({ "at": "A" }), PermissionAndCells("delete_columns")),
        ("xlsx_set_size", json!({ "axis": "row", "at": 2, "size": 40 }), Permission("format_rows")),
        ("xlsx_set_size", json!({ "axis": "column", "at": 2, "size": 40 }), Permission("format_columns")),
        ("xlsx_hide_rows", json!({ "at": 2 }), Permission("format_rows")),
        ("xlsx_hide_columns", json!({ "at": "B" }), Permission("format_columns")),
        ("xlsx_show_rows", json!({ "at": 12 }), Permission("format_rows")),
        ("xlsx_show_columns", json!({ "at": "K" }), Permission("format_columns")),
        ("xlsx_set_hyperlink", json!({ "range": "A3", "url": "https://example.org/" }), PermissionAndCells("insert_hyperlinks")),
        ("xlsx_insert_shape", json!({ "kind": "rect", "frame": { "x": 10, "y": 100, "width": 60, "height": 30 } }), Permission("objects")),
        ("xlsx_insert_chart", json!({ "kind": "column", "data_range": "A1:B5" }), Permission("objects")),
        ("xlsx_set_chart", json!({ "chart": "CHART", "title": "t" }), Permission("objects")),
        ("xlsx_delete_chart", json!({ "chart": "CHART" }), Permission("objects")),
        ("xlsx_set_fill", json!({ "shapes": ["SHAPE"], "color": "#FF0000" }), Permission("objects")),
        ("xlsx_set_line", json!({ "shapes": ["SHAPE"], "width": 2 }), Permission("objects")),
        ("xlsx_merge_cells", json!({ "range": "A7:B8" }), Unprotected),
        ("xlsx_unmerge_cells", json!({ "range": "G1:H1" }), Unprotected),
        ("xlsx_set_validation", json!({ "range": "A7", "kind": "list", "items": ["a", "b"] }), Unprotected),
        ("xlsx_add_conditional_format", json!({ "range": "B2:B5", "rule": { "type": "duplicate" }, "format": { "fill": "#FF0000" } }), Permission("format_cells")),
        ("xlsx_delete_conditional_format", json!({ "index": 0 }), Permission("format_cells")),
        ("xlsx_set_table", json!({ "range": "A1:B5", "name": "Fruit" }), Unprotected),
        ("xlsx_add_comment", json!({ "cell": "A4", "text": "new" }), Permission("objects")),
        ("xlsx_delete_comment", json!({ "cell": "B3" }), Permission("objects")),
        ("xlsx_set_page_setup", json!({ "orientation": "landscape" }), Nothing),
        ("xlsx_set_sheet_view", json!({ "tab_color": "#00AA00" }), Nothing),
        ("xlsx_set_freeze_panes", json!({ "cell": "B2" }), Nothing),
        ("xlsx_set_protection", json!({ "value": false }), Nothing),
        ("xlsx_rename_sheet", json!({ "name": "New" }), Nothing),
        ("xlsx_copy_sheet", json!({}), Nothing),
        ("xlsx_move_sheet", json!({ "index": 0 }), Nothing),
        ("xlsx_hide_sheet", json!({}), Nothing),
        ("xlsx_delete_sheet", json!({}), Nothing),
    ]
}

/// The edit tools that are not in the table, and why.
const APART: [&str; 10] = [
    // Of the workbook, not of a sheet.
    "xlsx_add_sheet",
    "xlsx_add_name",
    "xlsx_delete_name",
    "xlsx_set_calculation",
    "xlsx_calculate_workbook",
    "xlsx_set_document_properties",
    // The undoing of xlsx_hide_sheet (the sheet's state, which the workbook's protection keeps): the same test.
    "xlsx_show_sheet",
    // They need a file of data: tests/xlsx_sql.rs.
    "xlsx_add_sql_query",
    "xlsx_refresh_sql_query",
    // Of the shapes as xlsx_set_fill is, but it needs a picture, which no tool puts on a sheet: k0402_a_hidden_protected_sheet_is_shown_and_its_picture_kept.
    "xlsx_set_picture_properties",
];

struct T {
    s: Service,
    x: String,
    chart: Value,
    shape: Value,
}

impl T {
    /// The workbook with a chart, a shape, a hidden row and a hidden column in `Hid`; protected with `allow` when it is given.
    fn new(allow: Option<Value>) -> Self {
        let mut t = Self::of("test/fixtures/k0318-hidden-sheets/shown.xlsx");
        t.chart = t.call("xlsx_insert_chart", json!({ "sheet": "Hid", "kind": "column", "data_range": "A1:B5" }))["chart"].clone();
        t.shape = t.call("xlsx_insert_shape", json!({ "sheet": "Hid", "kind": "rect", "frame": { "x": 10, "y": 200, "width": 60, "height": 30 } }))["shape"].clone();
        t.call("xlsx_hide_rows", json!({ "sheet": "Hid", "at": 12 }));
        t.call("xlsx_hide_columns", json!({ "sheet": "Hid", "at": "K" }));
        if let Some(allow) = allow {
            t.call("xlsx_set_protection", json!({ "sheet": "Hid", "value": true, "allow": allow }));
        }
        t
    }

    fn of(file: &str) -> Self {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file).canonicalize().unwrap();
        let mut s = Service::new(&[file.parent().unwrap().to_path_buf()], false, Limits::default());
        let x = s.call("app_open_document", &json!({ "path": file.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
        Self { s, x, chart: Value::Null, shape: Value::Null }
    }

    /// The call's result, or the code and the words of its error.
    fn ask(&mut self, tool: &str, args: &Value) -> Result<Value, (String, String)> {
        let mut args = args.clone();
        args["document_id"] = json!(self.x);
        if args["chart"] == "CHART" {
            args["chart"] = self.chart.clone();
        }
        if args["shapes"] == json!(["SHAPE"]) {
            args["shapes"] = json!([self.shape]);
        }
        if args["chart"].is_null() {
            args.as_object_mut().unwrap().remove("chart");
        }
        if args["shapes"].is_null() {
            args.as_object_mut().unwrap().remove("shapes");
        }
        self.s.call(tool, &args).map_err(|e| (e.code.to_string(), e.message))
    }

    fn call(&mut self, tool: &str, args: Value) -> Value {
        self.ask(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e:?}"))
    }

    /// The edit of the table on `Hid`.
    fn edit(&mut self, tool: &str, args: &Value) -> Result<Value, (String, String)> {
        let mut args = args.clone();
        args["sheet"] = json!("Hid");
        self.ask(tool, &args)
    }

    /// How many steps can be undone.
    fn steps(&mut self) -> usize {
        // (`T::new` left some.)
        let mut n = 1;
        while self.call("app_undo_document", json!({}))["can_undo"] == true {
            n += 1;
        }
        self.call("app_redo_document", json!({ "count": n }));
        n
    }

    fn cells(&mut self, sheet: &str) -> Value {
        self.call("xlsx_get_cells", json!({ "sheet": sheet, "range": "A1:J14", "kind": "formula" }))["rows"].clone()
    }
}

#[test]
fn k0402_every_edit_tool_of_a_sheet_is_in_the_table() {
    let table = table();
    for tool in catalog().iter().filter(|t| t.name.starts_with("xlsx_") && matches!(t.access, Access::Edit)) {
        assert_ne!(table.iter().any(|(name, _, _)| *name == tool.name), APART.contains(&tool.name), "{}: say in the table what a protected sheet is to it", tool.name);
    }
}

#[test]
fn k0402_a_sheet_that_allows_nothing_refuses_and_is_not_changed() {
    for (tool, args, needs) in table() {
        assert!(T::new(None).edit(tool, &args).is_ok(), "{tool} {args}: done on a sheet that is not protected");
        let mut t = T::new(Some(json!({})));
        let (before, steps) = (t.cells("Hid"), t.steps());
        let result = t.edit(tool, &args);
        if needs == Needs::Nothing {
            assert!(result.is_ok(), "{tool} {args}: {result:?}");
            continue;
        }
        let (code, words) = result.expect_err(tool);
        assert_eq!(code, "sheet_protected", "{tool} {args}: {words}");
        assert!(words.contains("Hid") && words.contains("Ask the user") && words.contains("xlsx_set_protection"), "{tool}: {words}");
        match needs {
            Needs::Permission(p) | Needs::PermissionAndCells(p) => assert!(words.contains(&format!("{{ \"{p}\": true }}")), "{tool}: {words}"),
            Needs::Unprotected => assert!(!words.contains("locked") && !words.contains("true }"), "{tool}: {words}"),
            _ => assert!(words.contains("locked"), "{tool}: {words}"),
        }
        assert_eq!((t.cells("Hid"), t.steps()), (before, steps), "{tool} {args}: nothing is changed, no step to undo");
        // What the words say to do lets it be done.
        t.call("xlsx_set_protection", json!({ "sheet": "Hid", "value": false }));
        assert!(t.edit(tool, &args).is_ok(), "{tool} {args}: the protection taken off");
    }
}

#[test]
fn k0402_the_permission_named_is_enough() {
    for (tool, args, needs) in table() {
        match needs {
            Needs::Permission(p) => {
                let result = T::new(Some(json!({ p: true }))).edit(tool, &args);
                assert!(result.is_ok(), "{tool} {args} with {p}: {result:?}");
            }
            // The cells are locked: the permission alone does not do (K0397, as Excel).
            Needs::PermissionAndCells(p) => {
                let (code, words) = T::new(Some(json!({ p: true }))).edit(tool, &args).expect_err(tool);
                assert!(code == "sheet_protected" && words.contains("locked"), "{tool}: {code} {words}");
            }
            _ => {}
        }
    }
}

#[test]
fn k0402_a_change_that_reaches_a_protected_sheet_from_elsewhere_is_refused_whole() {
    let mut t = T::new(Some(json!({})));
    let copy = t.ask("xlsx_copy_cells", &json!({ "sheet": "Two", "range": "A2:B2", "to": "A10", "to_sheet": "Hid" }));
    assert_eq!(copy.expect_err("into the protected sheet").0, "sheet_protected");
    t.call("xlsx_copy_cells", json!({ "sheet": "Hid", "range": "A2:B2", "to": "A10", "to_sheet": "Two" }));
    let before = (t.cells("Hid"), t.cells("Two"), t.cells("Very"));
    let all = t.ask("xlsx_replace_text", &json!({ "find": "apple", "replace": "plum" }));
    assert_eq!(all.expect_err("in all sheets").0, "sheet_protected");
    assert_eq!((t.cells("Hid"), t.cells("Two"), t.cells("Very")), before, "no sheet is changed, not half of them");
    t.call("xlsx_replace_text", json!({ "sheet": "Very", "find": "apple", "replace": "plum" }));
}

/// A protection with a password (set by Excel) is not taken off nor loosened, and the words do not say to try.
#[test]
fn k0402_a_password_is_not_gone_round() {
    let mut t = T::of("test/editing/xlsx-protected-by-excel.xlsx");
    let sheets = t.call("xlsx_list_sheets", json!({}));
    let sheet = sheets["sheets"].as_array().unwrap().iter().find(|s| s["protected"] == true).expect("a protected sheet")["name"].clone();
    for args in [json!({ "sheet": sheet, "value": false }), json!({ "sheet": sheet, "value": true, "allow": { "format_cells": true, "sort": true } })] {
        assert_eq!(t.ask("xlsx_set_protection", &args).expect_err("a password").0, "unsupported_operation", "{args}");
    }
    let (code, words) = t.ask("xlsx_set_format", &json!({ "sheet": sheet, "range": "A1", "bold": true })).expect_err("still protected");
    assert_eq!(code, "sheet_protected");
    assert!(words.contains("password") && !words.contains("xlsx_set_protection"), "{words}");
}

/// A protected sheet that is hidden is shown (that is the workbook's protection), and its picture is changed only with `objects`.
#[test]
fn k0402_a_hidden_protected_sheet_is_shown_and_its_picture_kept() {
    let mut t = T::of("test/fixtures/k0331-hidden-parts/hidden-parts.xlsx");
    t.call("xlsx_show_sheet", json!({ "sheet": "Hid" }));
    let shapes = |t: &mut T| t.call("xlsx_list_shapes", json!({ "sheet": "Hid" }))["shapes"].clone();
    let picture = shapes(&mut t).as_array().unwrap().iter().find(|s| s["kind"] == "picture").expect("a picture")["shape_id"].clone();
    let change = json!({ "shapes": [picture], "transparency": 0.5 });
    t.call("xlsx_set_protection", json!({ "sheet": "Hid", "value": true, "allow": { "objects": false } })); // (The file allows them.)
    let before = shapes(&mut t);
    let (code, words) = t.edit("xlsx_set_picture_properties", &change).expect_err("the objects are locked");
    assert!(code == "sheet_protected" && words.contains("{ \"objects\": true }"), "{code} {words}");
    assert_eq!(shapes(&mut t), before, "nothing is changed");
    t.call("xlsx_set_protection", json!({ "sheet": "Hid", "value": true, "allow": { "objects": true } }));
    t.edit("xlsx_set_picture_properties", &change).expect("allowed");
    assert_ne!(shapes(&mut t), before, "changed when it is allowed");
}
