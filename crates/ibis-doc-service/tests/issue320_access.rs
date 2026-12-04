// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #320 (test design `tasks/doc/test-design/issue-320.md`, T10, T16, T18): an Access table as an input of `xlsx_add_sql_query`, with no new tool: the tool takes `.mdb` and
//! `.accdb` files and the table's name; the tool takes no password; a SELECT is all; a file outside the allowed folder, a `..` and a file that is not Access are refused with words.
#![cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn samples() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/access320");
    dir.is_dir().then(|| dir.canonicalize().unwrap())
}

fn setup(name: &str) -> Option<(Service, String, PathBuf)> {
    let samples = samples()?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    for file in ["ace-japanese.accdb", "ace-password.accdb", "jet4-types.mdb"] {
        std::fs::copy(samples.join(file), dir.join(file)).unwrap();
    }
    std::fs::write(dir.join("not-access.mdb"), b"SQLite format 3\0 this is not an Access file").unwrap();
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    std::fs::write(dir.join("book.xlsx"), ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let id = s.call("app_open_document", &json!({ "path": dir.join("book.xlsx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    Some((s, id, dir))
}

fn add(id: &str, dir: &Path, file: &str, table: &str, sql: &str) -> Value {
    json!({ "document_id": id, "name": format!("Access {}", table), "sql": sql, "inputs": [{ "alias": "t", "path": dir.join(file).to_string_lossy(), "table": table }] })
}

/// T16: the rows of an Access table come back by a SELECT, with a table whose name has a space and Japanese text; anything but a SELECT is refused.
#[test]
fn an_access_table_is_queried_by_the_sql_query_tool() {
    let Some((mut s, id, dir)) = setup("access-query") else { return };
    let r = s.call("xlsx_add_sql_query", &add(&id, &dir, "ace-japanese.accdb", "Order Details", "SELECT \"Item Name\", Quantity FROM t ORDER BY Quantity")).unwrap();
    assert_eq!(r["rows"], 2);
    let r = s.call("xlsx_add_sql_query", &add(&id, &dir, "ace-japanese.accdb", "売上 2026", "SELECT \"品名\" FROM t ORDER BY Id")).unwrap();
    assert_eq!(r["rows"], 2);
    let list = s.call("xlsx_list_sql_queries", &json!({ "document_id": id })).unwrap().to_string();
    assert!(list.contains("ace-japanese.accdb") && !list.contains("doc-service-tests"), "only the file's name is kept: {list}");
    for sql in ["INSERT INTO t VALUES (1, 'x', 1)", "ATTACH 'x' AS y", "PRAGMA table_info(t)", "DELETE FROM t"] {
        let err = s.call("xlsx_add_sql_query", &add(&id, &dir, "ace-japanese.accdb", "Order Details", sql)).unwrap_err();
        assert!(!err.message.is_empty(), "{sql}");
    }
}

/// T10: the tool has no password argument; a file with a password is refused with words (no internal mark in them).
#[test]
fn no_password_on_the_tool_and_words_for_a_protected_file() {
    let Some((mut s, id, dir)) = setup("access-password") else { return };
    let schema = (ibis_doc_service::catalog().iter().find(|t| t.name == "xlsx_add_sql_query").expect("the tool").schema)().to_string();
    assert!(!schema.to_lowercase().contains("password"), "the tool takes no password: {schema}");
    let err = s.call("xlsx_add_sql_query", &add(&id, &dir, "ace-password.accdb", "Secret", "SELECT * FROM t")).unwrap_err();
    assert!(err.message.to_lowercase().contains("password") && !err.message.contains('\u{1}'), "{err}");
}

/// T18: the paths: outside the allowed folders, with `..`, and a file that is not an Access database.
#[test]
fn the_paths_of_access_files_follow_the_same_rules() {
    let Some((mut s, id, dir)) = setup("access-paths") else { return };
    let outside = dir.parent().unwrap().join("outside-access.accdb");
    std::fs::copy(dir.join("ace-japanese.accdb"), &outside).unwrap();
    let args = json!({ "document_id": id, "name": "Out", "sql": "SELECT * FROM t", "inputs": [{ "alias": "t", "path": outside.to_string_lossy(), "table": "Memos" }] });
    assert!(s.call("xlsx_add_sql_query", &args).is_err(), "outside the allowed folder");
    let dotdot = format!("{}/../{}", dir.display(), outside.file_name().unwrap().to_string_lossy());
    let args = json!({ "document_id": id, "name": "Out", "sql": "SELECT * FROM t", "inputs": [{ "alias": "t", "path": dotdot, "table": "Memos" }] });
    assert!(s.call("xlsx_add_sql_query", &args).is_err(), "..");
    let err = s.call("xlsx_add_sql_query", &add(&id, &dir, "not-access.mdb", "T", "SELECT * FROM t")).unwrap_err();
    assert!(!err.message.is_empty());
    let _ = std::fs::remove_file(outside);
}
