// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0328 (rows and columns taken out): the formulas that see the cells through a name, a table, a name of a name, OFFSET and INDIRECT
//! have, right after the change (and its undo and redo), the values a whole calculation gives, and the file saved holds those values.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_ooxml::package::Package;
use serde_json::{Value, json};

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn call(&mut self, tool: &str, args: Value) -> Value {
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {} {}", e.code, e.message))
    }
}

/// What the formulas on `Out` show (A1:H1).
const FORMULAS: [&str; 8] = [
    "=SUM(Counts)",
    "=SUM(Twice)",
    "=SUM(Off)",
    "=SUM(Ind)",
    "=SUM(Sales[Amount])",
    "=SUM(TName)",
    "=SUM(Sales[Double])",
    "=COUNT(Counts)",
];

/// `Data`: A1:C13 a table Sales (Item, Amount 1..12, Double = [@Amount]*2); the names; `Out` the formulas.
fn book(t: &mut T, file: &str) -> String {
    std::fs::write(t.dir.join(file), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let x = t.call("app_open_document", json!({ "path": t.dir.join(file).to_string_lossy() }))["document_id"].as_str().unwrap().to_string();
    let first = t.call("xlsx_list_sheets", json!({ "document_id": x }))["sheets"][0]["name"].as_str().unwrap().to_string();
    t.call("xlsx_rename_sheet", json!({ "document_id": x, "sheet": first, "name": "Data" }));
    let mut rows = vec![vec![json!("Item"), json!("Amount"), json!("Double")]];
    rows.extend((1..=12).map(|v| vec![json!(format!("i{v}")), json!(v), json!("=[@Amount]*2")]));
    t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Data", "range": "A1:C13", "values": rows }));
    t.call("xlsx_set_table", json!({ "document_id": x, "sheet": "Data", "range": "A1:C13", "name": "Sales" }));
    for (name, to) in [("Counts", "=Data!$B$2:$B$13"), ("Twice", "=Counts*2"), ("Off", "=OFFSET(Data!$B$2,0,0,12,1)"), ("Ind", "=INDIRECT(\"Data!B2:B13\")"), ("TName", "=Sales[Amount]")] {
        t.call("xlsx_add_name", json!({ "document_id": x, "name": name, "refers_to": to }));
    }
    t.call("xlsx_add_sheet", json!({ "document_id": x, "name": "Out" }));
    t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Out", "range": "A1:H1", "values": [FORMULAS] }));
    x
}

fn shown(t: &mut T, x: &str) -> Value {
    t.call("xlsx_get_cells", json!({ "document_id": x, "sheet": "Out", "range": "A1:H1" }))["rows"][0].clone()
}

/// The values now, and those a whole calculation gives (then undone).
fn now_and_whole(t: &mut T, x: &str) -> (Value, Value) {
    let now = shown(t, x);
    t.call("xlsx_calculate_workbook", json!({ "document_id": x }));
    let whole = shown(t, x);
    t.call("app_undo_document", json!({ "document_id": x }));
    (now, whole)
}

/// The values the file saved holds for Out!A1:H1 (`<v>`).
fn saved_values(t: &mut T, x: &str, name: &str) -> Vec<String> {
    t.call("app_save_document", json!({ "document_id": x, "path": t.dir.join(name).to_string_lossy(), "overwrite": true }));
    let p = Package::open(std::fs::read(t.dir.join(name)).unwrap()).unwrap();
    let wb = String::from_utf8(p.read("xl/workbook.xml").unwrap()).unwrap();
    let rels = p.relationships("xl/workbook.xml").unwrap();
    let rid = wb.split("<sheet ").find(|s| s.contains("name=\"Out\"")).and_then(|s| s.split("r:id=\"").nth(1)).and_then(|s| s.split('"').next()).unwrap().to_string();
    let part = rels.iter().find(|r| r.id == rid).and_then(|r| r.target_part("xl/workbook.xml")).unwrap();
    let xml = String::from_utf8(p.read(&part).unwrap()).unwrap();
    xml.split("<c ").skip(1).filter_map(|c| c.split("<v>").nth(1).and_then(|v| v.split("</v>").next()).map(str::to_string)).collect()
}

#[test]
fn k0328_formulas_through_names_and_tables_after_rows_and_columns_are_taken_out() {
    let ops: Vec<(&str, Value)> = vec![
        ("a row of the range", json!({ "tool": "xlsx_delete_rows", "at": 5 })),
        ("two rows", json!({ "tool": "xlsx_delete_rows", "at": 3, "count": 2 })),
        ("the first row of the range", json!({ "tool": "xlsx_delete_rows", "at": 2 })),
        ("every row of the range", json!({ "tool": "xlsx_delete_rows", "at": 2, "count": 12 })),
        ("the column of the amounts", json!({ "tool": "xlsx_delete_columns", "at": "B" })),
        ("the column of the doubles", json!({ "tool": "xlsx_delete_columns", "at": "C" })),
        ("a row put in, then filled", json!({ "tool": "xlsx_insert_rows", "at": 5 })),
    ];
    let mut t = T::new("k0328_delete");
    let mut failed = Vec::new();
    for (i, (what, op)) in ops.iter().enumerate() {
        let x = book(&mut t, &format!("b{i}.xlsx"));
        let before = shown(&mut t, &x);
        let mut args = op.clone();
        let tool = args.as_object_mut().unwrap().remove("tool").unwrap();
        args["document_id"] = json!(x);
        args["sheet"] = json!("Data");
        t.call(tool.as_str().unwrap(), args);
        if tool == "xlsx_insert_rows" {
            t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": "Data", "range": "B5", "values": 100 }));
        }
        let (now, whole) = now_and_whole(&mut t, &x);
        if now != whole {
            failed.push(format!("{what}: {now} right after, {whole} calculated again"));
        }
        let saved = saved_values(&mut t, &x, &format!("s{i}.xlsx"));
        // An error is written as Excel writes it (`#REF!`).
        let want: Vec<String> = whole
            .as_array()
            .unwrap()
            .iter()
            .map(|v| match (v.as_f64(), v["error"].as_str()) {
                (Some(f), _) => format!("{f}"),
                (None, Some(e)) => format!("#{}!", e.to_uppercase()),
                _ => v.as_str().unwrap_or("").to_string(),
            })
            .collect();
        if saved != want {
            failed.push(format!("{what}: the file holds {saved:?}, not {want:?}"));
        }
        t.call("app_undo_document", json!({ "document_id": x }));
        if tool == "xlsx_insert_rows" {
            t.call("app_undo_document", json!({ "document_id": x }));
        }
        let back = shown(&mut t, &x);
        if back != before {
            failed.push(format!("{what}: {back} undone, not {before}"));
        }
        t.call("app_redo_document", json!({ "document_id": x }));
        let (now, whole) = now_and_whole(&mut t, &x);
        if now != whole {
            failed.push(format!("{what}: {now} done again, {whole} calculated again"));
        }
    }
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}
