// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0194 C5, C6 (design `tasks/doc/test-design/K0194.md`): the MCP server can be asked to work as the AI Assistant does, by categories (`--tool-categories`): `tools/list` then has the two tools
//! that find tools (and not the whole catalog), and a tool found in a category is called by its name. Without the option the server lists every tool, as before.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn run(extra: &[&str], calls: &[(&str, Value)]) -> Vec<Value> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests/k0194");
    std::fs::create_dir_all(&dir).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ibisOffice-mcp")).arg("--allow-dir").arg(&dir).args(extra).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).unwrap();
    for (i, (name, args)) in calls.iter().enumerate() {
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 2 + i, "method": "tools/call", "params": { "name": name, "arguments": args } })).unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "the server ran: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn names(list: &Value) -> Vec<String> {
    list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

/// The text of a tools/call result (the structured content, or the first text).
fn result_json(line: &Value) -> Value {
    if let Some(v) = line["result"].get("structuredContent") {
        return v.clone();
    }
    let text = line["result"]["content"][0]["text"].as_str().unwrap_or("null");
    serde_json::from_str(text).unwrap_or(Value::String(text.to_string()))
}

/// C5: without the option, every tool of the catalog and the two that find tools; with it, the two that find tools and far fewer than the catalog.
#[test]
fn k0194_c5_the_server_lists_by_categories_when_asked() {
    let all = names(&run(&[], &[])[0]);
    assert!(all.len() > 150, "every tool by default: {}", all.len());
    for finder in ["app_list_tool_categories", "app_list_category_tools"] {
        assert!(all.iter().any(|n| n == finder), "{finder} is there by default too");
    }
    let few = names(&run(&["--tool-categories"], &[])[0]);
    assert!(few.iter().any(|n| n == "app_list_tool_categories") && few.iter().any(|n| n == "app_list_category_tools"), "the two that find tools: {few:?}");
    assert!(few.len() <= 30, "far fewer than the catalog: {few:?}");
}

/// C6: with the option, a tool that `tools/list` does not show, found in a category, is called by its name and runs.
#[test]
fn k0194_c6_a_tool_found_in_a_category_is_called() {
    let lines = run(&["--tool-categories"], &[("app_list_tool_categories", json!({}))]);
    let listed = names(&lines[0]);
    let cats = result_json(&lines[1]);
    let ids: Vec<String> = cats["categories"].as_array().unwrap_or_else(|| panic!("{cats}")).iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
    // The category that holds app_list_documents (a tool with no document to open first).
    let calls: Vec<(&str, Value)> = ids.iter().map(|id| ("app_list_category_tools", json!({ "category": id }))).collect();
    let lines = run(&["--tool-categories"], &calls);
    let found = lines[1..].iter().map(result_json).any(|v| v.to_string().contains("\"app_list_documents\""));
    assert!(found, "app_list_documents is in a category");
    if !listed.iter().any(|n| n == "app_list_documents") {
        let lines = run(&["--tool-categories"], &[("app_list_documents", json!({}))]);
        assert!(lines[1]["result"]["isError"] != true && lines[1].get("error").is_none(), "a tool found in a category runs: {}", lines[1]);
    }
}
