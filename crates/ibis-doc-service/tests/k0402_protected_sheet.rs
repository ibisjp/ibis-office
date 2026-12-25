// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0402 (design `tasks/doc/test-design/K0402.md`): what a protected sheet refuses to the tools, by permission, as Excel does.
//! The table is `test/fixtures/k0402/operations.json`: each operation with the permission that lets it through (`always`, `never`, or the name `xlsx_set_protection` gives it).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Access, Limits, Service, ToolError, catalog};
use serde_json::{Map, Value, json};

const PERMISSIONS: [&str; 13] = [
    "format_cells",
    "format_columns",
    "format_rows",
    "insert_columns",
    "insert_rows",
    "insert_hyperlinks",
    "delete_columns",
    "delete_rows",
    "sort",
    "auto_filter",
    "pivot_tables",
    "objects",
    "scenarios",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn table() -> Value {
    serde_json::from_slice(
        &std::fs::read(root().join("test/fixtures/k0402/operations.json")).unwrap(),
    )
    .unwrap()
}

struct Book {
    service: Service,
    id: String,
    dir: PathBuf,
    chart: Value,
    shape: Value,
}

impl Book {
    fn new(test: &str) -> Self {
        let dir = root().join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(
            root().join("test/editing/xlsx-sales.xlsx"),
            dir.join("book.xlsx"),
        )
        .unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut service = Service::new(std::slice::from_ref(&dir), false, Limits::default());
        let id = service
            .call(
                "app_open_document",
                &json!({ "path": dir.join("book.xlsx").to_string_lossy() }),
            )
            .unwrap()["document_id"]
            .as_str()
            .unwrap()
            .to_string();
        let mut book = Self {
            service,
            id,
            dir,
            chart: Value::Null,
            shape: Value::Null,
        };
        for step in table()["setup"].as_array().unwrap() {
            book.ok(step[0].as_str().unwrap(), &step[1]);
        }
        book.chart =
            book.ok("xlsx_list_charts", &json!({ "sheet": "P" }))["charts"][0]["shape"].clone();
        let shapes = book.ok("xlsx_list_shapes", &json!({ "sheet": "P" }));
        book.shape = shapes["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["shape_id"] != book.chart)
            .unwrap()["shape_id"]
            .clone();
        book
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, ToolError> {
        let mut args = self.filled(args);
        args["document_id"] = json!(self.id);
        self.service.call(tool, &args)
    }

    fn ok(&mut self, tool: &str, args: &Value) -> Value {
        self.call(tool, args)
            .unwrap_or_else(|e| panic!("{tool} {args}: {e:?}"))
    }

    /// `$chart` and `$shape` are the ids of the fixture's own.
    fn filled(&self, v: &Value) -> Value {
        match v {
            Value::String(s) if s == "$chart" => self.chart.clone(),
            Value::String(s) if s == "$shape" => self.shape.clone(),
            Value::Array(a) => a.iter().map(|x| self.filled(x)).collect(),
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| (k.clone(), self.filled(x)))
                    .collect::<Map<_, _>>(),
            ),
            other => other.clone(),
        }
    }

    fn protect(&mut self, allowed: &[&str]) {
        self.ok(
            "xlsx_set_protection",
            &json!({ "sheet": "P", "value": false }),
        );
        let allow: Map<String, Value> = PERMISSIONS
            .iter()
            .map(|p| (p.to_string(), json!(allowed.contains(p))))
            .collect();
        self.ok(
            "xlsx_set_protection",
            &json!({ "sheet": "P", "value": true, "allow": allow }),
        );
    }

    fn state(&mut self) -> Value {
        self.ok("app_get_document_info", &json!({}))["state"].clone()
    }
}

fn label(op: &Value) -> String {
    format!(
        "{} ({}, {})",
        op["name"].as_str().unwrap(),
        op["cell"].as_str().unwrap(),
        op["tool"].as_str().unwrap()
    )
}

/// T01: with no protection every operation of the table goes through (so that a refusal below is the protection's).
#[test]
fn k0402_t01_every_operation_works_on_an_open_sheet() {
    let mut book = Book::new("k0402_t01");
    let mut wrong = Vec::new();
    for op in table()["operations"].as_array().unwrap() {
        match book.call(op["tool"].as_str().unwrap(), &op["args"]) {
            Ok(_) => {
                book.ok("app_undo_document", &json!({}));
            }
            Err(e) => wrong.push(format!("{}: {e:?}", label(op))),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T02: for each operation, no permission, each of the 13 alone, and all of them: it goes through only as Excel lets it. A refusal has the code `sheet_protected` and changes nothing.
#[test]
fn k0402_t02_each_permission_lets_through_what_excel_does() {
    let mut book = Book::new("k0402_t02");
    let table = table();
    let mut modes: Vec<Vec<&str>> = vec![vec![], PERMISSIONS.to_vec()];
    modes.extend(PERMISSIONS.iter().map(|p| vec![*p]));
    let (mut wrong, mut tried) = (Vec::new(), 0);
    for mode in &modes {
        book.protect(mode);
        for op in table["operations"].as_array().unwrap() {
            let need = op["allowed"].as_str().unwrap();
            assert!(
                ["always", "never"].contains(&need) || PERMISSIONS.contains(&need),
                "{need}"
            );
            let want = need == "always" || mode.contains(&need);
            let before = book.state();
            let result = book.call(op["tool"].as_str().unwrap(), &op["args"]);
            tried += 1;
            match &result {
                Ok(_) if !want => wrong.push(format!("{} went through with {mode:?}", label(op))),
                Err(e) if want => {
                    wrong.push(format!("{} was refused with {mode:?}: {e:?}", label(op)))
                }
                Err(e) if e.code != "sheet_protected" => wrong.push(format!(
                    "{} with {mode:?}: the code is {}",
                    label(op),
                    e.code
                )),
                _ => {}
            }
            if result.is_ok() {
                book.ok("app_undo_document", &json!({}));
            } else if book.state() != before {
                wrong.push(format!(
                    "{} was refused with {mode:?} and changed the workbook",
                    label(op)
                ));
            }
        }
    }
    assert_eq!(tried, 15 * table["operations"].as_array().unwrap().len());
    assert!(
        wrong.is_empty(),
        "{} of {tried}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// T03: the protection read from a file counts the same, and the other sheets are not touched by it.
#[test]
fn k0402_t03_a_protection_from_a_file_and_the_other_sheets() {
    let mut book = Book::new("k0402_t03");
    book.protect(&["format_cells"]);
    let path = book.dir.join("saved.xlsx");
    book.ok(
        "app_save_document",
        &json!({ "path": path.to_string_lossy() }),
    );
    book.id = book
        .service
        .call(
            "app_open_document",
            &json!({ "path": path.to_string_lossy() }),
        )
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let put = |sheet: &str, cell: &str| json!({ "sheet": sheet, "range": cell, "values": [[1]] });
    assert_eq!(
        book.call("xlsx_set_cells", &put("P", "A3"))
            .unwrap_err()
            .code,
        "sheet_protected"
    );
    book.ok("xlsx_set_cells", &put("P", "F3"));
    book.ok(
        "xlsx_set_format",
        &json!({ "sheet": "P", "range": "A3", "bold": true }),
    );
    book.ok("xlsx_set_cells", &put("Other", "A3"));
    book.ok(
        "xlsx_copy_cells",
        &json!({ "sheet": "P", "range": "A1:B2", "to": "A5", "to_sheet": "Other" }),
    );
    assert_eq!(
        book.call(
            "xlsx_copy_cells",
            &json!({ "sheet": "Other", "range": "A3", "to": "A3", "to_sheet": "P" })
        )
        .unwrap_err()
        .code,
        "sheet_protected",
        "the sheet written to is the one that counts"
    );
    let before = book.state();
    let everywhere = book.call(
        "xlsx_replace_text",
        &json!({ "find": "Name", "replace": "Nom" }),
    );
    assert_eq!(
        everywhere.unwrap_err().code,
        "sheet_protected",
        "a replacement in every sheet, one of them protected"
    );
    assert_eq!(book.state(), before);
}

/// T04: every tool that edits a workbook is in the table, or in its list of those not measured with the reason. A new tool falls here until somebody says what a protected sheet does to it.
#[test]
fn k0402_t04_no_tool_is_left_out() {
    let table = table();
    let listed: Vec<&str> = table["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["tool"].as_str().unwrap())
        .collect();
    let others = table["not_measured_here"].as_object().unwrap();
    let edits: Vec<&str> = catalog()
        .iter()
        .filter(|t| t.name.starts_with("xlsx_") && matches!(t.access, Access::Edit))
        .map(|t| t.name)
        .collect();
    let left: Vec<&&str> = edits
        .iter()
        .filter(|t| !listed.contains(t) && !others.contains_key(**t))
        .collect();
    assert!(
        left.is_empty(),
        "say in test/fixtures/k0402/operations.json what a protected sheet does to {left:?}"
    );
    let gone: Vec<&str> = listed
        .iter()
        .copied()
        .chain(others.keys().map(String::as_str))
        .filter(|t| !edits.contains(t))
        .collect();
    assert!(gone.is_empty(), "no such tool: {gone:?}");
    assert!(
        others
            .values()
            .all(|v| v.as_str().is_some_and(|s| !s.is_empty()))
    );
}
