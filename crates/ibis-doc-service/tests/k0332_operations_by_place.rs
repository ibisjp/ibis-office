// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0332: a range with its sheet on both sides (`Data!A1:Data!B2`), each operation against each place a formula is kept in: a cell, a defined name, a conditional format, a data validation. After the operation,
//! undone, saved and opened again; and calculated again when a cell it reads changes. (The references are those Excel's own workbook has after the same operations: test/fixtures/k0332/excel.tsv, the name `Both`.)

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

const SHEETS: [&str; 5] = ["Data", "My Data", "データ", "Other", "Calc"];

struct T {
    s: Service,
    dir: std::path::PathBuf,
    x: String,
}

impl T {
    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = json!(self.x);
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn open(&mut self, name: &str) {
        let path = self.dir.join(name);
        self.x = self.s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    }

    /// The range over `sheet` in every place: the cells F1 (absolute) and F2 (relative, quoted as ibisWorks writes it), the name Both, the rules of B1:B3.
    fn book(&mut self, sheet: &str) {
        self.open("blank.xlsx");
        let first = self.call("xlsx_list_sheets", json!({}))["sheets"][0]["name"].as_str().unwrap().to_string();
        self.call("xlsx_rename_sheet", json!({ "sheet": first, "name": SHEETS[0] }));
        for (i, name) in SHEETS.iter().enumerate() {
            if i > 0 {
                self.call("xlsx_add_sheet", json!({ "name": name, "index": i }));
            }
            if i < 4 {
                let values: Vec<Vec<usize>> = (1..=6).map(|r| (1..=3).map(|c| (i + 1) * 100 + r * 10 + c).collect()).collect();
                self.call("xlsx_set_cells", json!({ "sheet": name, "range": "A1:C6", "values": values }));
            }
        }
        let prefix = if sheet.contains(' ') { format!("'{sheet}'") } else { sheet.to_string() };
        let range = format!("{prefix}!$A$2:{prefix}!$B$4");
        self.call("xlsx_add_name", json!({ "name": "Both", "refers_to": format!("={range}") }));
        self.call("xlsx_set_cells", json!({ "sheet": "Calc", "range": "E1:F3", "values": [[1, format!("=SUM({range})")], [2, format!("=SUM('{sheet}'!A2:'{sheet}'!B4)")], [3, "=SUM(Both)"]] }));
        self.call("xlsx_add_conditional_format", json!({ "sheet": "Calc", "range": "B1:B3", "rule": { "type": "expression", "formula": format!("SUM({range})>0") }, "format": { "bold": true } }));
        self.call("xlsx_add_conditional_format", json!({ "sheet": "Calc", "range": "B1:B3", "rule": { "type": "cell_value", "operator": "greater_than", "formula1": format!("SUM({range})") }, "format": { "bold": true } }));
        self.call("xlsx_set_validation", json!({ "sheet": "Calc", "range": "B1:B3", "kind": "whole", "operator": "less_than", "formula1": format!("=SUM({range})") }));
    }

    /// (place, formula) of all of them, without the quotes of a sheet's name; the cells' values.
    fn places(&mut self) -> (Vec<(&'static str, String)>, Vec<Value>) {
        let last = self.call("xlsx_list_sheets", json!({}))["sheets"].as_array().unwrap().last().unwrap()["name"].clone();
        let mut out = Vec::new();
        let mut push = |place, v: &Value| out.push((place, v.as_str().unwrap_or("").trim_start_matches('=').replace('\'', "")));
        let cells = self.call("xlsx_get_cells", json!({ "sheet": last, "range": "F1:F3", "kind": "formula" }))["rows"].clone();
        push("cell", &cells[0][0]);
        push("cell, relative", &cells[1][0]);
        let names = self.call("xlsx_list_names", json!({}))["names"].clone();
        push("name", &names.as_array().unwrap().iter().find(|n| n["name"] == "Both").unwrap()["refers_to"]);
        let formats = self.call("xlsx_list_conditional_formats", json!({ "sheet": last }))["conditional_formats"].to_string();
        let mut found: Vec<String> = formats.split('"').filter(|s| s.starts_with("SUM(")).map(str::to_string).collect();
        found.sort_by_key(|s| s.ends_with('0'));
        assert_eq!(found.len(), 2, "{formats}");
        push("conditional format, cell value", &json!(found[0]));
        push("conditional format, formula", &json!(found[1]));
        push("validation", &self.call("xlsx_list_validations", json!({ "sheet": last }))["validations"][0]["formula1"].clone());
        let values = self.call("xlsx_get_cells", json!({ "sheet": last, "range": "F1:F3", "kind": "value" }))["rows"].as_array().unwrap().iter().map(|r| r[0].clone()).collect();
        (out, values)
    }
}

#[test]
fn k0332_every_operation_leaves_the_range_right_in_every_place() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0332_places");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    std::fs::write(dir.join("blank.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let mut t = T { s: Service::new(&[dir.clone()], false, Limits::default()), dir, x: String::new() };
    let mut wrong: Vec<String> = Vec::new();
    for (k, sheet) in SHEETS[..3].iter().enumerate() {
        // The sum of A2:B4 as entered: six cells.
        let sum = |rows: &[usize], columns: &[usize]| rows.iter().flat_map(|r| columns.iter().map(move |c| (k + 1) * 100 + r * 10 + c)).sum::<usize>() as f64;
        let whole = sum(&[2, 3, 4], &[1, 2]);
        let s = |x: &str| x.replace('S', sheet);
        // The operation, its tool, the range after it, the value.
        let operations: Vec<(&str, &str, Value, String, Option<f64>)> = vec![
            ("copy", "xlsx_copy_cells", json!({ "sheet": "Calc", "range": "F1:F3", "to": "H1" }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("sort", "xlsx_sort_range", json!({ "sheet": "Calc", "range": "E1:F1", "keys": [{ "column": "E", "order": "descending" }] }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("insert a row", "xlsx_insert_rows", json!({ "sheet": sheet, "at": 3 }), s("S!$A$2:S!$B$5"), Some(whole)),
            ("insert a column", "xlsx_insert_columns", json!({ "sheet": sheet, "at": "B" }), s("S!$A$2:S!$C$4"), Some(whole)),
            ("delete a row", "xlsx_delete_rows", json!({ "sheet": sheet, "at": 3 }), s("S!$A$2:S!$B$3"), Some(sum(&[2, 4], &[1, 2]))),
            ("delete a column", "xlsx_delete_columns", json!({ "sheet": sheet, "at": "A" }), s("S!#REF!:S!$A$4"), None),
            ("move the cells", "xlsx_move_cells", json!({ "sheet": sheet, "range": "A2:B4", "to": "H2" }), s("S!$H$2:S!$I$4"), Some(whole)),
            ("subtotals", "xlsx_apply_subtotal", json!({ "sheet": sheet, "range": "A1:C6", "group_by": "A", "function": "sum", "columns": ["C"] }), s("S!$A$2:S!$B$6"), None),
            ("rename the sheet", "xlsx_rename_sheet", json!({ "sheet": sheet, "name": "新 名" }), "新 名!$A$2:新 名!$B$4".to_string(), Some(whole)),
            ("delete the sheet", "xlsx_delete_sheet", json!({ "sheet": sheet }), "#REF!:#REF!".to_string(), None),
            ("insert a row elsewhere", "xlsx_insert_rows", json!({ "sheet": "Other", "at": 1 }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("delete a column elsewhere", "xlsx_delete_columns", json!({ "sheet": "Other", "at": "A" }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("move cells elsewhere", "xlsx_move_cells", json!({ "sheet": "Other", "range": "A1:B4", "to": "H2" }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("rename another sheet", "xlsx_rename_sheet", json!({ "sheet": "Other", "name": "A1" }), s("S!$A$2:S!$B$4"), Some(whole)),
            ("delete another sheet", "xlsx_delete_sheet", json!({ "sheet": "Other" }), s("S!$A$2:S!$B$4"), Some(whole)),
        ];
        for (i, (op, tool, args, range, value)) in operations.into_iter().enumerate() {
            t.book(sheet);
            let entered = t.places();
            t.call(tool, args);
            // Twice: what one operation wrote the next one reads.
            t.call("xlsx_insert_rows", json!({ "sheet": SHEETS[(k + 1) % 3], "at": 6 }));
            let mut check = |when: &str, (places, values): (Vec<(&'static str, String)>, Vec<Value>)| {
                for (place, formula) in places {
                    let want = if place == "cell, relative" { range.replace('$', "") } else { range.clone() };
                    // A rule in a file has the sheet once, or the error alone (Excel does not open the other).
                    let (one, error) = (want.rsplit_once(':').map(|(a, b)| format!("{a}:{}", b.rsplit('!').next().unwrap())).unwrap(), "#REF!".to_string());
                    let in_rule = when == "opened again" && (place.starts_with("conditional") || place == "validation");
                    let has = |w: &str| formula == w || formula.contains(&format!("({w})"));
                    if !(has(&want) || in_rule && (has(&one) || want.contains("#REF!") && has(&error))) {
                        wrong.push(format!("{sheet} | {op} | {place} | {when}: {formula}, not {want}"));
                    }
                }
                for (row, v) in values.iter().enumerate() {
                    let right = match value {
                        Some(n) => v.as_f64() == Some(n),
                        None if range.contains("#REF!") => v["error"] == "Ref",
                        // The subtotals: labels between the numbers, their sum is the same rows'.
                        None => v.as_f64().is_some(),
                    };
                    if !right {
                        wrong.push(format!("{sheet} | {op} | the value of F{} | {when}: {v}, not {value:?}", row + 1));
                    }
                }
            };
            check("after", t.places());
            let file = format!("{k}-{i}.xlsx");
            let path = t.dir.join(&file).to_string_lossy().to_string();
            t.call("app_save_document", json!({ "path": path }));
            let edited = t.x.clone();
            t.open(&file);
            check("opened again", t.places());
            t.call("app_close_document", json!({ "discard": true }));
            t.x = edited;
            t.call("app_undo_document", json!({}));
            t.call("app_undo_document", json!({}));
            if t.places() != entered {
                wrong.push(format!("{sheet} | {op} | undone: {:?}", t.places()));
            }
            t.call("app_close_document", json!({ "discard": true }));
        }
        // A cell at each end and one between: the sums follow.
        t.book(sheet);
        let mut now = whole;
        for (place, old) in [("A2", (k + 1) * 100 + 21), ("B3", (k + 1) * 100 + 32), ("B4", (k + 1) * 100 + 42)] {
            t.call("xlsx_set_cells", json!({ "sheet": sheet, "range": place, "values": [[old + 1000]] }));
            now += 1000.0;
            let values = t.places().1;
            if !values.iter().all(|v| v.as_f64() == Some(now)) {
                wrong.push(format!("{sheet} | {place} changed: {values:?}, not {now}"));
            }
        }
        t.call("app_close_document", json!({ "discard": true }));
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
