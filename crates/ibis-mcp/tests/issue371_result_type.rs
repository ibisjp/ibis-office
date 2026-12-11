// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #371 (`tasks/doc/test-design/issue-371.md`): a request of 2026-07-28 is answered with what that version requires of every result (`resultType`)
//! and of the cacheable ones (`ttlMs`, `cacheScope`), a version the server does not speak is `UnsupportedProtocolVersionError`, `ping` is gone from 2026-07-28,
//! and the 2025-11-25 answers are as they were. T numbers are the design's.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

const MODERN: &str = "2026-07-28";

fn talk(service: Service, lines: &[String]) -> Vec<Value> {
    let input = lines.join("\n") + "\n";
    let mut output = Vec::new();
    ibis_mcp::serve(service, Cursor::new(input.into_bytes()), &mut output).unwrap();
    String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

/// The params of a 2026-07-28 request, as Kiro sends them (the version, the client's capabilities and name in `_meta`).
fn modern(mut params: Value) -> Value {
    if params.is_null() {
        params = json!({});
    }
    params["_meta"] = json!({ "io.modelcontextprotocol/protocolVersion": MODERN, "io.modelcontextprotocol/clientCapabilities": {}, "io.modelcontextprotocol/clientInfo": { "name": "t", "version": "1" } });
    params
}

fn answer(server: &mut ibis_mcp::Server, line: String) -> Value {
    serde_json::from_str(&server.handle(&line).unwrap()).unwrap()
}

fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}

/// The fields 2026-07-28 requires of a cacheable result (T04, T05).
fn assert_cacheable(result: &Value, what: &str) {
    assert_eq!(result["resultType"], "complete", "{what}: {result}");
    assert!(result["ttlMs"].as_u64().is_some(), "{what}: ttlMs is a whole number of 0 or more");
    assert_eq!(result["cacheScope"], "private", "{what}: the list depends on how this user started the server (protocol.rs CACHE_SCOPE)");
}

#[test]
fn mcp_2026_tools_list_has_result_type_and_cache_fields() {
    // T01, T05 (normal and read-only), T16 (the same order twice).
    for read_only in [false, true] {
        let mut server = ibis_mcp::Server::new(Service::new(&[], read_only, Limits::default()));
        let first = answer(&mut server, request(1, "tools/list", modern(json!({}))));
        assert_cacheable(&first["result"], &format!("tools/list read_only={read_only}"));
        let second = answer(&mut server, request(2, "tools/list", modern(json!({}))));
        let names = |a: &Value| a["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(!names(&first).is_empty());
        assert_eq!(names(&first), names(&second), "T16: the same order");
    }
}

#[test]
fn mcp_2026_server_discover_is_complete_and_cacheable() {
    // T04: with and without the version in `_meta` (a stdio client probes with server/discover).
    let answers = talk(Service::new(&[], false, Limits::default()), &[request(1, "server/discover", modern(json!({}))), request(2, "server/discover", json!({}))]);
    for a in &answers {
        assert_cacheable(&a["result"], "server/discover");
        assert_eq!(a["result"]["supportedVersions"], json!([MODERN, "2025-11-25"]));
        assert!(a["result"]["capabilities"]["tools"].is_object());
    }
}

#[test]
fn mcp_2026_tools_call_results_are_complete_success_error_and_content() {
    // T02 and T17.
    if !fixtures_present() { return; }
    let dir = sandbox("issue371-call", &["autospace-letters.docx"]);
    let mut server = ibis_mcp::Server::new(Service::new(std::slice::from_ref(&dir), false, Limits::default()));
    let call = |id: u64, name: &str, arguments: Value| request(id, "tools/call", modern(json!({ "name": name, "arguments": arguments })));
    let version = answer(&mut server, call(1, "app_get_version", json!({})));
    assert_eq!(version["result"]["isError"], false, "{version}");
    assert_eq!(version["result"]["resultType"], "complete");
    assert!(version["result"].get("ttlMs").is_none(), "tools/call is not cacheable");
    let missing = answer(&mut server, call(2, "app_open_document", json!({ "path": dir.join("no-such.docx").to_string_lossy() })));
    assert_eq!(missing["result"]["isError"], true, "{missing}");
    assert_eq!(missing["result"]["resultType"], "complete", "a tool's error is a result too");
    let opened = answer(&mut server, call(3, "app_open_document", json!({ "path": dir.join("autospace-letters.docx").to_string_lossy() })));
    let id = opened["result"]["structuredContent"]["document_id"].as_str().unwrap().to_string();
    let text = answer(&mut server, call(4, "docx_get_text", json!({ "document_id": id, "format": "plain" })));
    assert_eq!(text["result"]["resultType"], "complete");
    assert!(text["result"]["_meta"]["io.ibisoffice/untrusted-content"].is_string(), "T17: the notice stays");
}

#[test]
fn mcp_2026_every_tool_answers_a_complete_result() {
    // T03: every tool the server offers (and those of read-only), called without arguments, from the list (not written out by hand).
    for read_only in [false, true] {
        let mut server = ibis_mcp::Server::new(Service::new(&[], read_only, Limits::default()));
        let list = answer(&mut server, request(1, "tools/list", modern(json!({}))));
        let names: Vec<String> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        for (i, name) in names.iter().enumerate() {
            let a = answer(&mut server, request(i as u64 + 2, "tools/call", modern(json!({ "name": name }))));
            assert_eq!(a["result"]["resultType"], "complete", "{name} (read_only={read_only}): {a}");
            assert!(a["result"]["content"].is_array(), "{name}");
        }
    }
}

#[test]
fn mcp_2026_ping_is_gone_and_versions_not_spoken_are_refused() {
    // T06 (ping was removed by 2026-07-28: "method not found"; 2025-11-25's ping is answered as before) and T07.
    let mut lines = vec![request(1, "ping", modern(json!({}))), request(2, "ping", json!({}))];
    let asked = [json!("1900-01-01"), json!("2026-12-31"), json!(""), json!(20260728)];
    for (i, v) in asked.iter().enumerate() {
        lines.push(request(10 + i as u64, "tools/list", json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": v } })));
    }
    let answers = talk(Service::new(&[], false, Limits::default()), &lines);
    assert_eq!(answers[0]["error"]["code"], -32601, "{}", answers[0]);
    assert!(answers[0].get("result").is_none());
    assert_eq!(answers[1]["result"], json!({}), "2025-11-25's ping is as it was");
    for (i, v) in asked.iter().enumerate() {
        let a = &answers[2 + i];
        if let Some(text) = v.as_str() {
            assert_eq!(a["error"]["code"], -32022, "{v}: {a}");
            assert_eq!(a["error"]["data"]["supported"], json!([MODERN, "2025-11-25"]));
            assert_eq!(a["error"]["data"]["requested"], text);
        } else {
            assert_eq!(a["error"]["code"], -32602, "a version that is not a string is a wrong parameter: {a}");
        }
    }
}

#[test]
fn mcp_2025_answers_are_as_they_were() {
    // T09 (the 2025-11-25 conversation: no field of 2026-07-28 added), T10 (the handshake's answers), T12 (server/discover and initialize in one process).
    if !fixtures_present() { return; }
    let answers = talk(
        Service::new(&[], false, Limits::default()),
        &[
            request(1, "server/discover", json!({})),
            request(2, "initialize", json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } })),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
            request(3, "tools/list", json!({})),
            request(4, "tools/call", json!({ "name": "app_get_version", "arguments": {} })),
            request(5, "tools/call", json!({ "name": "app_open_document", "arguments": { "path": "no-such.docx" } })),
            request(6, "tools/list", modern(json!({}))),
        ],
    );
    assert_eq!(answers.len(), 6);
    assert_eq!(answers[0]["result"]["resultType"], "complete", "T12: server/discover is of 2026-07-28");
    assert_eq!(answers[1]["result"]["protocolVersion"], "2025-11-25");
    assert!(answers[1]["result"]["capabilities"]["tools"].is_object() && answers[1]["result"]["serverInfo"]["name"] == "ibisOffice");
    for a in &answers[1..5] {
        let r = &a["result"];
        assert!(r.get("resultType").is_none() && r.get("ttlMs").is_none() && r.get("cacheScope").is_none(), "T09: 2025-11-25 is not changed: {r}");
    }
    let tools = answers[2]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["name"].is_string() && t["inputSchema"]["type"] == "object"));
    assert_eq!(answers[3]["result"]["isError"], false);
    assert!(answers[3]["result"]["content"].is_array() && answers[3]["result"]["structuredContent"].is_object());
    assert_eq!(answers[4]["result"]["isError"], true);
    assert_eq!(tools.len(), answers[5]["result"]["tools"].as_array().unwrap().len(), "T12: the same tools after the handshake, in 2026-07-28's form");
    assert_eq!(answers[5]["result"]["resultType"], "complete");
    // T10: the handshake answers 2025-11-25 to every version it is asked (2026-07-28 has no handshake), and a handshake of 2026-07-28's `_meta` is no method.
    let asked = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25", MODERN];
    let mut lines: Vec<String> = asked.iter().enumerate().map(|(i, v)| request(i as u64, "initialize", json!({ "protocolVersion": v }))).collect();
    lines.push(request(9, "initialize", json!({})));
    lines.push(request(10, "initialize", modern(json!({ "protocolVersion": MODERN }))));
    let answers = talk(Service::new(&[], false, Limits::default()), &lines);
    for a in &answers[..6] {
        assert_eq!(a["result"]["protocolVersion"], "2025-11-25", "{a}");
    }
    assert_eq!(answers[6]["error"]["code"], -32601);
}

#[test]
fn mcp_2026_errors_have_no_result_type_and_notifications_no_answer() {
    // T15: the bad messages of 2025-11-25's test, of 2026-07-28 too.
    let lines = [
        "{not json".to_string(),
        "[1,2]".to_string(),
        request(1, "nothing/here", modern(json!({}))),
        request(2, "tools/call", modern(json!({ "arguments": {} }))),
        request(3, "tools/call", modern(json!({ "name": "no_such_tool" }))),
        json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": modern(json!({ "requestId": 1 })) }).to_string(),
        request(4, "tools/list", modern(json!({}))),
    ];
    let answers = talk(Service::new(&[], false, Limits::default()), &lines);
    assert_eq!(answers.len(), 6, "the notification has no answer");
    for (a, code) in answers.iter().zip([-32700, -32600, -32601, -32602, -32602]) {
        assert_eq!(a["error"]["code"], code, "{a}");
        assert!(a.get("result").is_none() && a["error"].get("resultType").is_none() && a.get("resultType").is_none());
    }
    assert_eq!(answers[5]["result"]["resultType"], "complete", "the server goes on");
}
