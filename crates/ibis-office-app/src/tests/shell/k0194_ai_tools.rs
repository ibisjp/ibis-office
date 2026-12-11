// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0194 A1 to A4 (design `tasks/doc/test-design/K0194.md`): the AI Assistant and the MCP server have one set of tools. On each screen, every tool of the catalog (the MCP server's) is within the AI's
//! reach: told to it at once, or found by the two tools that find tools (`app_list_tool_categories`, then `app_list_category_tools`); every tool the AI is told about is one of the catalog; and the tools
//! that were not in the AI's old chosen core run in the window (a chart and a shape on the sheet: the user's own ask).
use super::Scenario;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0194_a1_every_tool_of_the_catalog_is_within_the_ais_reach_on_each_screen", a1_every_tool_in_reach),
        ("shell::k0194_a2_every_tool_the_ai_is_told_about_is_one_of_the_catalog", a2_only_catalog_tools),
        ("shell::k0194_a3_tools_outside_the_old_core_run_in_the_window", a3_outside_the_old_core_run),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const FILES: [(&str, &str); 3] = [("docx", "test/editing/docx-report.docx"), ("xlsx", "test/editing/xlsx-sales.xlsx"), ("pptx", "test/editing/pptx-plan.pptx")];

/// The AI Assistant's own tools for the MCP server (a prompt to the Assistant, its runs): the Assistant does not send prompts to itself (the design's section 4).
const NOT_FOR_THE_AI: [&str; 3] = ["app_add_assistant_prompt", "app_get_assistant_status", "app_get_assistant_result"];

fn window_id(s: &mut Scenario) -> String {
    s.update(|_, _, cx| format!("w{}", cx.entity_id().as_u64()))
}

fn tool(s: &mut Scenario, id: &str, name: &str, args: Value) -> Result<Value, String> {
    let (id, name) = (id.to_string(), name.to_string());
    s.with_app(move |app| ibis_office_shell::ai::tools::call(app, &id, &name, &args))
}

/// What the AI can reach on a screen: the tools it is told about, and those the categories list.
fn reach(s: &mut Scenario, screen: &str, id: &str) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = ibis_office_shell::ai::tools::definitions(screen).into_iter().map(|t| t.name).collect();
    let cats = tool(s, id, "app_list_tool_categories", json!({})).unwrap_or_else(|e| panic!("{screen}: the categories: {e}"));
    for c in cats["categories"].as_array().cloned().unwrap_or_default() {
        let listed = tool(s, id, "app_list_category_tools", json!({ "category": c["id"] })).unwrap_or_else(|e| panic!("{screen}: the category {}: {e}", c["id"]));
        for t in listed["tools"].as_array().cloned().unwrap_or_default() {
            names.insert(t["name"].as_str().unwrap_or_default().to_string());
        }
    }
    names
}

/// A1: on each screen the AI reaches every tool of the catalog for that screen and every `app_` tool (but the Assistant's own); the two that find tools are told at once.
fn a1_every_tool_in_reach() {
    for (screen, file) in FILES {
        let mut s = Scenario::open(file);
        let id = window_id(&mut s);
        let told: Vec<String> = ibis_office_shell::ai::tools::definitions(screen).into_iter().map(|t| t.name).collect();
        for finder in ["app_list_tool_categories", "app_list_category_tools"] {
            assert!(told.iter().any(|n| n == finder), "{screen}: the AI is told about {finder}: {told:?}");
        }
        let reach = reach(&mut s, screen, &id);
        let missing: Vec<&str> = ibis_doc_service::catalog()
            .iter()
            .map(|t| t.name)
            .filter(|n| (n.starts_with(&format!("{screen}_")) || n.starts_with("app_")) && !NOT_FOR_THE_AI.contains(n))
            .filter(|n| !reach.contains(*n))
            .collect();
        assert!(missing.is_empty(), "{screen}: the AI cannot reach {} tools of the catalog: {missing:?}", missing.len());
    }
}

/// A2: every tool the AI is told about or finds is a tool of the catalog (the MCP server has it too), the folder's tools included.
fn a2_only_catalog_tools() {
    let catalog: BTreeSet<&str> = ibis_doc_service::catalog().iter().map(|t| t.name).collect();
    for (screen, file) in FILES {
        let mut s = Scenario::open(file);
        let id = window_id(&mut s);
        let reach = reach(&mut s, screen, &id);
        let extra: Vec<&String> = reach.iter().filter(|n| !catalog.contains(n.as_str())).collect();
        assert!(extra.is_empty(), "{screen}: the AI has tools the MCP server does not: {extra:?}");
    }
}

/// A3: tools the AI could not use before (they were outside its chosen core) run in the window: a chart and a shape on the sheet, the styles of a document, the layouts of a presentation.
fn a3_outside_the_old_core_run() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let id = window_id(&mut s);
    let charts = |s: &mut Scenario| tool(s, &id, "xlsx_list_charts", json!({ "sheet": "月次売上" })).map(|v| v.to_string()).unwrap_or_else(|e| e);
    let before = charts(&mut s);
    tool(&mut s, &id, "xlsx_insert_chart", json!({ "sheet": "月次売上", "kind": "column", "data_range": "A1:C6", "title": "K0194 グラフ" })).unwrap_or_else(|e| panic!("the chart: {e}"));
    s.settle();
    let after = charts(&mut s);
    assert!(after.contains("K0194 グラフ") && after != before, "the chart is on the sheet: {after}");
    tool(&mut s, &id, "xlsx_insert_shape", json!({ "sheet": "月次売上", "kind": "rect", "frame": { "x": 300, "y": 40, "width": 120, "height": 60 }, "text": "K0194 図形" })).unwrap_or_else(|e| panic!("the shape: {e}"));
    s.settle();
    let shapes = tool(&mut s, &id, "xlsx_list_shapes", json!({ "sheet": "月次売上" })).map(|v| v.to_string()).unwrap_or_else(|e| e);
    assert!(shapes.contains("K0194 図形"), "the shape is on the sheet: {shapes}");
    // One undo of the window takes the shape away (the edit is the window's own).
    s.update(|e, window, cx| e.undo(&crate::shell::actions::Undo, window, cx));
    let shapes = tool(&mut s, &id, "xlsx_list_shapes", json!({ "sheet": "月次売上" })).map(|v| v.to_string()).unwrap_or_else(|e| e);
    assert!(!shapes.contains("K0194 図形"), "one undo took the shape away: {shapes}");
    drop(s);
    for (file, name) in [("test/editing/docx-report.docx", "docx_list_styles"), ("test/editing/pptx-plan.pptx", "pptx_list_layouts")] {
        let mut s = Scenario::open(file);
        let id = window_id(&mut s);
        let r = tool(&mut s, &id, name, json!({}));
        assert!(r.is_ok(), "{name} runs in the window: {r:?}");
    }
}
