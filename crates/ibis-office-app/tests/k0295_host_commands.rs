// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0295: the calls a page that embeds the browser version gives an AI agent (ibisWorks' agent drives an ibisOffice in a hidden iframe of the same origin,
//! `attachIframe`). Design: `tasks/doc/test-design/K0295.md`. This file holds the parts that need no browser: what the bridge's types and the embedding
//! documents promise (T01–T05), and the tool that writes MCP's `tools/list` for the browser test to compare with (`scripts/test-web-k0295.mjs`, T10).
//! The calls themselves are tried in the browser (the design's 4: `scripts/test-web-k0295.mjs`).

use std::path::Path;

use serde_json::{Value, json};

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text of `interface <name> { ... }` in `www/ibisoffice-host.ts` (to the first line that is a lone `}`).
fn interface(name: &str) -> String {
    let text = read("www/ibisoffice-host.ts");
    let start = text.find(&format!("export interface {name} ")).unwrap_or_else(|| panic!("www/ibisoffice-host.ts has no interface {name}"));
    let body = &text[start..];
    let end = body.find("\n}").expect("the interface ends");
    body[..end].to_string()
}

/// The calls ibisWorks' agent uses (its adapter `AgentOfficeCommandsAdapter` reads them from the handle): the requirement's (1), (2) and (4).
const CALLS: [&str; 11] = [
    "listCommandCategories",
    "listCommands",
    "runCommand",
    "newDocument",
    "openBytes",
    "setRange",
    "getRangeTsv",
    "insertChart",
    "addSlide",
    "insertPicture",
    "exportBytes",
];

/// T01: the handle a page gets from `attachIframe` (and `mount`) has every call of the requirement, in the types a page imports.
#[test]
fn k0295_t01_the_handle_has_every_call() {
    let handle = interface("IbisOfficeHandle");
    let missing: Vec<&str> = CALLS.iter().copied().filter(|c| !handle.contains(&format!("{c}("))).collect();
    assert!(missing.is_empty(), "IbisOfficeHandle lacks {missing:?}");
}

/// T02: a tool of the list says its name, what it does, its arguments' JSON Schema, whether it only reads and whether its result holds the document's
/// text (data, not instructions: the requirement's `returnsContent`).
#[test]
fn k0295_t02_a_tool_carries_name_description_schema_and_flags() {
    let text = read("www/ibisoffice-host.ts");
    for field in ["name: string", "description: string", "inputSchema", "readOnly: boolean", "returnsContent: boolean"] {
        assert!(text.contains(field), "the tool type lacks {field}");
    }
}

/// T03: a failure is a value an AI can read and correct (a code, a message, the line when there is one), not an exception only.
#[test]
fn k0295_t03_a_failure_has_a_code_a_message_and_a_line() {
    let text = read("www/ibisoffice-host.ts");
    for field in ["ok: false", "code: string", "message: string", "line?: number"] {
        assert!(text.contains(field), "the result type lacks {field}");
    }
}

/// T04: the calls take an abort signal and a time limit (the requirement's 時間の上限と中止).
#[test]
fn k0295_t04_run_command_takes_a_signal_and_a_time_limit() {
    let handle = interface("IbisOfficeHandle");
    let at = handle.find("runCommand(").expect("runCommand");
    let line = &handle[at..at + handle[at..].find('\n').unwrap_or(handle.len() - at)];
    assert!(line.contains("AbortSignal") && line.contains("timeoutMs"), "runCommand's options: {line}");
}

/// T05: the embedding documents (English and Japanese) describe every call, as they describe the existing ones.
#[test]
fn k0295_t05_the_embedding_documents_describe_the_calls() {
    for path in ["publish/docs/web-embedding.md", "publish/docs/web-embedding-ja.md"] {
        let text = read(path);
        let missing: Vec<&str> = CALLS.iter().copied().filter(|c| !text.contains(c)).collect();
        assert!(missing.is_empty(), "{path} does not describe {missing:?}");
    }
}

/// T05b: the bridge passes only values a structured clone keeps (JSON and `ArrayBuffer`): no function, `Map`, `Date` or class in the new calls' types.
#[test]
fn k0295_t05b_the_calls_take_and_give_json_and_array_buffers_only() {
    let handle = interface("IbisOfficeHandle");
    for c in CALLS {
        let at = handle.find(&format!("{c}(")).unwrap_or_else(|| panic!("no {c}"));
        let line = &handle[at..at + handle[at..].find('\n').unwrap_or(handle.len() - at)];
        for bad in ["=>", "Map<", "Set<", "Date", "Blob", "File)", "HTMLElement"] {
            assert!(!line.contains(bad), "{c} passes a {bad}: {line}");
        }
    }
}

/// T05c (provisional answers Q1, Q6 and Q7 from ibisWorks, 2026-12-21, not yet confirmed by the user): getRangeTsv takes `format: 'value' | 'display'`,
/// insertPicture takes `slideIndex`, and the documents give runCommand's default time limit (60 seconds).
#[test]
fn k0295_t05c_provisional_arguments_are_in_the_types_and_documents() {
    let handle = interface("IbisOfficeHandle");
    let line_of = |c: &str| -> String {
        let at = handle.find(&format!("{c}(")).unwrap_or_else(|| panic!("no {c}"));
        handle[at..].lines().next().unwrap_or("").to_string()
    };
    let tsv = line_of("getRangeTsv");
    assert!(tsv.contains("format") && tsv.contains("'value'") && tsv.contains("'display'"), "getRangeTsv lacks format 'value' | 'display': {tsv}");
    let picture = line_of("insertPicture");
    assert!(picture.contains("slideIndex"), "insertPicture lacks slideIndex: {picture}");
    for doc in ["publish/docs/web-embedding.md", "publish/docs/web-embedding-ja.md"] {
        let text = read(doc);
        let run = text.lines().filter(|l| l.contains("runCommand")).collect::<Vec<_>>().join("\n");
        assert!(run.contains("60"), "{doc} does not give runCommand's default time limit of 60 seconds");
    }
}

/// Writes MCP's `tools/list` (the same server as `ibisOffice --mcp`, no folder allowed) to `target/k0295/mcp-tools.json`, for the browser test's T10
/// (`listCommands` gives the same names, descriptions and schemas). A tool, not a test of ibisOffice.
#[test]
#[ignore = "tool: writes target/k0295/mcp-tools.json for scripts/test-web-k0295.mjs"]
fn k0295_write_mcp_tools_list() {
    let service = ibis_doc_service::Service::new(&[], false, ibis_doc_service::Limits::default());
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "k0295", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    let mut output = Vec::new();
    ibis_mcp::serve(service, std::io::Cursor::new(input.into_bytes()), &mut output).expect("the server answers");
    let list = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|v| v["id"] == 2)
        .expect("the answer to tools/list");
    let tools = list["result"]["tools"].as_array().expect("tools").clone();
    assert!(tools.len() > 100, "{} tools", tools.len());
    let with_category: Vec<Value> = tools
        .into_iter()
        .map(|mut t| {
            let name = t["name"].as_str().unwrap().to_string();
            t["category"] = json!(ibis_doc_service::categories::category_of(&name));
            t
        })
        .collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k0295");
    std::fs::create_dir_all(&dir).unwrap();
    let categories: Vec<Value> = ibis_doc_service::categories::CATEGORIES.iter().map(|c| json!({ "id": c.id, "title": c.title, "description": c.description })).collect();
    std::fs::write(dir.join("mcp-tools.json"), serde_json::to_string_pretty(&json!({ "tools": with_category, "categories": categories })).unwrap()).unwrap();
}
