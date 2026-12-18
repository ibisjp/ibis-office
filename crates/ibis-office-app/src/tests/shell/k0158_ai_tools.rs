// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0157 and K0158 T25, T28, T29 (design `tasks/doc/test-design/K0157-K0158-mcp-table-tools.md`): the AI Assistant has the new tools of a table's rows, columns and borders (the
//! catalog's, as the MCP server), and they change the document open in the window, which one undo of the window takes back.
use super::Scenario;
use serde_json::{Value, json};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0158_t28_the_assistant_reaches_the_table_tools", t28_the_assistant_reaches_the_tools),
        ("shell::k0158_t25_t29_the_assistant_runs_the_table_tools_in_the_window", t25_t29_the_assistant_runs_the_tools),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const NEW: [&str; 7] = ["pptx_insert_table_rows", "pptx_delete_table_rows", "pptx_insert_table_columns", "pptx_delete_table_columns", "pptx_delete_table", "pptx_set_table_borders", "docx_set_table_borders"];

fn window_id(s: &mut Scenario) -> String {
    s.update(|_, _, cx| format!("w{}", cx.entity_id().as_u64()))
}

fn tool(s: &mut Scenario, id: &str, name: &str, args: Value) -> Result<Value, String> {
    let (id, name) = (id.to_string(), name.to_string());
    s.with_app(move |app| ibis_office_shell::ai::tools::call(app, &id, &name, &args))
}

/// T28: on the document and the presentation screens, each new tool is one the AI is told about or finds in a category, with the MCP server's schema.
fn t28_the_assistant_reaches_the_tools() {
    for (screen, file) in [("docx", "test/editing/docx-report.docx"), ("pptx", "test/editing/pptx-plan.pptx")] {
        let mut s = Scenario::open(file);
        let id = window_id(&mut s);
        let mut found: Vec<Value> = ibis_office_shell::ai::tools::definitions(screen).into_iter().map(|t| json!({ "name": t.name })).collect();
        let cats = tool(&mut s, &id, "app_list_tool_categories", json!({})).unwrap_or_else(|e| panic!("{screen}: the categories: {e}"));
        for c in cats["categories"].as_array().cloned().unwrap_or_default() {
            let listed = tool(&mut s, &id, "app_list_category_tools", json!({ "category": c["id"] })).unwrap_or_else(|e| panic!("{screen}: {e}"));
            found.extend(listed["tools"].as_array().cloned().unwrap_or_default());
        }
        for name in NEW.iter().filter(|n| n.starts_with(screen)) {
            let entry = found.iter().find(|t| t["name"] == *name && t.get("inputSchema").is_some()).unwrap_or_else(|| panic!("{screen}: the AI finds {name}"));
            let catalog = ibis_doc_service::catalog().iter().find(|t| t.name == *name).unwrap();
            // K0263 R3: `expected_revision` is stripped, while `document_id` stays in `properties` as an optional string
            // (removed from `required` only) so the AI can target another document created/opened in the session.
            let mut schema = (catalog.schema)();
            schema["properties"].as_object_mut().unwrap().remove("expected_revision");
            if let Some(doc_id) = schema["properties"].as_object_mut().unwrap().get_mut("document_id") {
                *doc_id = entry["inputSchema"]["properties"]["document_id"].clone();
                assert_eq!(doc_id.get("type").and_then(Value::as_str), Some("string"));
                assert!(doc_id.get("description").and_then(Value::as_str).is_some_and(|s| !s.is_empty()));
            }
            schema["required"].as_array_mut().unwrap().retain(|r| r != "document_id");
            assert_eq!(entry["inputSchema"], schema, "{name}: the MCP server's schema");
        }
    }
}

/// T25, T29: the AI's call of `pptx_insert_table_rows`, `pptx_set_table_borders` and `docx_set_table_borders` changes the window's document; one undo of the window takes each back.
fn t25_t29_the_assistant_runs_the_tools() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = window_id(&mut s);
    let made = tool(&mut s, &id, "pptx_insert_table", json!({ "slide": 1, "rows": 2, "columns": 2, "cells": [["a", "b"], ["c", "d"]] })).unwrap_or_else(|e| panic!("the table: {e}"));
    let shape = made["shape"].as_u64().expect("the table's shape_id");
    let table = |s: &mut Scenario| tool(s, &id, "pptx_get_table", json!({ "slide": 1, "shape": shape })).unwrap_or_else(|e| panic!("{e}"));
    tool(&mut s, &id, "pptx_insert_table_rows", json!({ "slide": 1, "shape": shape, "at": 0, "count": 2 })).unwrap_or_else(|e| panic!("the rows: {e}"));
    s.settle();
    let rows = |t: &Value| t["rows"].as_array().unwrap().len();
    assert_eq!(rows(&table(&mut s)), 4, "two rows more in the window's table");
    let in_window = s.with(|e, _| e.presentation().slides[0].shapes.iter().find(|x| x.id.0 == shape).map(|x| match &x.kind {
        ibis_doc_model::ShapeKind::Table(t) => t.rows.len(),
        _ => 0,
    }));
    assert_eq!(in_window, Some(4), "the window's model has them");
    tool(&mut s, &id, "pptx_set_table_borders", json!({ "slide": 1, "shape": shape, "edges": ["outline"], "style": "dashed", "width": 2, "color": "#C00000" })).unwrap_or_else(|e| panic!("the borders: {e}"));
    s.settle();
    assert_eq!(table(&mut s)["rows"][0]["cells"][0]["borders"]["top"]["style"], "dashed");
    s.update(|e, window, cx| e.undo(&crate::shell::actions::Undo, window, cx));
    assert!(table(&mut s)["rows"][0]["cells"][0]["borders"]["top"]["style"] != "dashed", "one undo of the window takes the borders back");
    s.update(|e, window, cx| e.undo(&crate::shell::actions::Undo, window, cx));
    assert_eq!(rows(&table(&mut s)), 2, "and one more the rows");
    drop(s);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let id = window_id(&mut s);
    tool(&mut s, &id, "docx_insert_table", json!({ "at": { "paragraph": 0, "offset": 0 }, "rows": 2, "columns": 2 })).unwrap_or_else(|e| panic!("the table: {e}"));
    tool(&mut s, &id, "docx_set_table_borders", json!({ "table": 0, "edges": ["outline"], "style": "double", "width": 0.75 })).unwrap_or_else(|e| panic!("the borders: {e}"));
    s.settle();
    let borders = |s: &mut Scenario| tool(s, &id, "docx_get_table", json!({ "table": 0 })).unwrap_or_else(|e| panic!("{e}"))["borders"]["top"].clone();
    assert_eq!(borders(&mut s)["style"], "double");
    s.update(|e, window, cx| e.undo(&crate::shell::actions::Undo, window, cx));
    assert!(borders(&mut s)["style"] != "double", "one undo of the window takes the borders back");
}
