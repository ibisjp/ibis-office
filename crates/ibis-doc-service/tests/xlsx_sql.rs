// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #263 stage 2: the `xlsx_*_sql_query` tools. A SQL query over files is added and loaded, listed, refreshed over changed files (rows before
//! and after), refused when a check is over its limit or a file is outside the allowed folder, and kept through saving and opening again. T11 (Excel opens
//! the saved file and saves it again, the values stay and so does the definition) is by hand: `t11_prepare`, then `scripts/t11-excel.ps1`'s steps, then `t11_check`.
#![cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("orders.csv"), "id,store_id,amount\n1,1,100\n2,1,50.5\n3,2,10\n").unwrap();
    std::fs::write(dir.join("stores.csv"), "id,region\n1,East\n2,West\n").unwrap();
    dir.canonicalize().unwrap()
}

fn service(dir: &Path) -> (Service, String) {
    let mut s = Service::new(&[dir.to_path_buf()], false, Limits::default());
    std::fs::write(dir.join("book.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let id = s.call("app_open_document", &json!({ "path": dir.join("book.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    (s, id)
}

fn add_args(id: &str, dir: &Path, checks: Value) -> Value {
    json!({
        "document_id": id, "name": "Report",
        "sql": "SELECT s.region AS region, SUM(o.amount) AS total FROM orders o JOIN stores s ON o.store_id = s.id GROUP BY s.region ORDER BY s.region",
        "inputs": [{ "alias": "orders", "path": dir.join("orders.csv").to_string_lossy() }, { "alias": "stores", "path": dir.join("stores.csv").to_string_lossy() }],
        "checks": checks,
    })
}

fn cell(s: &mut Service, id: &str, sheet: &str, range: &str) -> Value {
    s.call("xlsx_get_cells", &json!({ "document_id": id, "sheet": sheet, "range": range })).unwrap()
}

#[test]
fn a_sql_query_is_added_listed_refreshed_and_kept() {
    let dir = folder("sql-tools");
    let (mut s, id) = service(&dir);
    let r = s.call("xlsx_add_sql_query", &add_args(&id, &dir, json!([]))).unwrap();
    assert_eq!(r["rows"], 2);
    let list = s.call("xlsx_list_sql_queries", &json!({ "document_id": id })).unwrap();
    assert_eq!(list["queries"][0]["name"], "Report");
    assert_eq!(list["queries"][0]["inputs"][1]["file"], "stores.csv");
    let text = list.to_string();
    assert!(!text.contains("doc-service-tests"), "no folder is kept: {text}");
    let sheet = list["queries"][0]["sheet"].as_str().unwrap().to_string();
    let values = cell(&mut s, &id, &sheet, "A1:B3").to_string();
    assert!(values.contains("East") && values.contains("150.5") && values.contains("West"), "{values}");
    // The files change (a third store's order): the refresh says the rows before and after.
    std::fs::write(dir.join("stores.csv"), "id,region\n1,East\n2,West\n9,North\n").unwrap();
    std::fs::write(dir.join("orders.csv"), "id,store_id,amount\n1,1,100\n2,1,50.5\n3,2,10\n4,9,7\n").unwrap();
    let r = s.call("xlsx_refresh_sql_query", &json!({ "document_id": id, "name": "Report", "paths": [dir.join("orders.csv").to_string_lossy(), dir.join("stores.csv").to_string_lossy()] })).unwrap();
    assert_eq!((r["rows_before"].as_i64(), r["rows_after"].as_i64()), (Some(2), Some(3)));
    // Kept through saving and opening again.
    s.call("app_save_document", &json!({ "document_id": id, "path": dir.join("saved.xlsx").to_string_lossy(), "overwrite": true })).unwrap();
    let y = s.call("app_open_document", &json!({ "path": dir.join("saved.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let again = s.call("xlsx_list_sql_queries", &json!({ "document_id": y })).unwrap();
    assert_eq!(again["queries"][0]["sql"], list["queries"][0]["sql"]);
    // A missing file for an input is refused.
    let err = s.call("xlsx_refresh_sql_query", &json!({ "document_id": y, "name": "Report", "paths": [dir.join("orders.csv").to_string_lossy()] })).unwrap_err();
    assert!(err.message.contains("stores.csv"), "{err}");
}

#[test]
fn a_check_over_its_limit_and_a_file_outside_the_allowed_folder_are_refused() {
    let dir = folder("sql-refused");
    let (mut s, id) = service(&dir);
    std::fs::write(dir.join("orders.csv"), "id,store_id,amount\n1,1,100\n4,9,7\n").unwrap();
    let check = json!([{ "name": "unmatched", "sql": "SELECT COUNT(*) FROM orders o LEFT JOIN stores s ON o.store_id = s.id WHERE s.id IS NULL", "max": 0 }]);
    let err = s.call("xlsx_add_sql_query", &add_args(&id, &dir, check)).unwrap_err();
    assert_eq!(err.code, "check_failed");
    assert!(s.call("xlsx_list_sql_queries", &json!({ "document_id": id })).unwrap()["queries"].as_array().unwrap().is_empty(), "nothing was loaded");
    let other = folder("sql-outside");
    let mut args = add_args(&id, &dir, json!([]));
    args["inputs"][0]["path"] = json!(other.join("orders.csv").to_string_lossy());
    assert_eq!(s.call("xlsx_add_sql_query", &args).unwrap_err().code, "not_allowed_path");
    let mut bad = add_args(&id, &dir, json!([]));
    bad["sql"] = json!("DROP TABLE orders");
    assert!(s.call("xlsx_add_sql_query", &bad).is_err());
}

/// T11, step 1 (by hand): the workbook with a SQL query, saved for Excel to open.
#[test]
#[ignore = "by hand with Excel"]
fn t11_prepare() {
    let dir = folder("t11");
    let (mut s, id) = service(&dir);
    s.call("xlsx_add_sql_query", &add_args(&id, &dir, json!([]))).unwrap();
    s.call("app_save_document", &json!({ "document_id": id, "path": dir.join("t11-in.xlsx").to_string_lossy(), "overwrite": true })).unwrap();
}

/// T11, step 3 (by hand): the file Excel saved again still has the values and the query's definition.
#[test]
#[ignore = "by hand with Excel"]
fn t11_check() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/t11").canonicalize().unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    let id = s.call("app_open_document", &json!({ "path": dir.join("t11-out.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let list = s.call("xlsx_list_sql_queries", &json!({ "document_id": id })).unwrap();
    eprintln!("T11 after Excel: {list}");
    assert_eq!(list["queries"][0]["name"], "Report", "the definition survived Excel's save");
    let sheet = list["queries"][0]["sheet"].as_str().unwrap().to_string();
    let values = cell(&mut s, &id, &sheet, "A1:B3").to_string();
    assert!(values.contains("East") && values.contains("150.5"), "{values}");
}

/// K0402: a query's protected sheet is not written again, whatever its protection allows; a query is added (on a new sheet) while another sheet is protected.
#[test]
fn k0402_a_protected_sheet_is_not_written_again_by_its_query() {
    let dir = folder("sql-protected");
    let (mut s, id) = service(&dir);
    let first = s.call("xlsx_list_sheets", &json!({ "document_id": id })).unwrap()["sheets"][0]["name"].clone();
    s.call("xlsx_set_protection", &json!({ "document_id": id, "sheet": first, "value": true, "allow": {} })).unwrap();
    s.call("xlsx_add_sql_query", &add_args(&id, &dir, json!([]))).unwrap();
    let sheet = s.call("xlsx_list_sql_queries", &json!({ "document_id": id })).unwrap()["queries"][0]["sheet"].as_str().unwrap().to_string();
    s.call("xlsx_set_protection", &json!({ "document_id": id, "sheet": sheet, "value": true, "allow": { "format_cells": true, "insert_rows": true, "objects": true } })).unwrap();
    std::fs::write(dir.join("orders.csv"), "id,store_id,amount\n1,1,7\n").unwrap();
    let before = cell(&mut s, &id, &sheet, "A1:B3");
    let refresh = json!({ "document_id": id, "name": "Report", "paths": [dir.join("orders.csv").to_string_lossy(), dir.join("stores.csv").to_string_lossy()] });
    let err = s.call("xlsx_refresh_sql_query", &refresh).unwrap_err();
    assert!(err.code == "sheet_protected" && err.message.contains(&sheet), "{err}");
    assert_eq!(cell(&mut s, &id, &sheet, "A1:B3"), before, "nothing is changed");
    s.call("xlsx_set_protection", &json!({ "document_id": id, "sheet": sheet, "value": false })).unwrap();
    s.call("xlsx_refresh_sql_query", &refresh).unwrap();
}
