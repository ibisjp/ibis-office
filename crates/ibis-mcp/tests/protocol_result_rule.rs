// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #371, T14 (`tasks/doc/test-design/issue-371.md`, R6): a result is made in one place of `protocol.rs` (where what a version requires of results
//! is added), and every request the server answers, read from the source, carries `resultType` when asked in 2026-07-28; a request added later is in this
//! test without anyone writing it here.

use std::io::Cursor;

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn source() -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/protocol.rs")).unwrap()
}

/// The requests of `Server::request`'s `match method`: the string patterns of its arms.
fn methods(source: &str) -> Vec<String> {
    let start = source.find("fn request(").expect("Server::request");
    let body = &source[start..];
    let body = &body[body.find("match method").expect("match method")..];
    let end = body.find("\n    fn ").unwrap_or(body.len());
    let mut found = Vec::new();
    for line in body[..end].lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix('"')
            && let Some((name, after)) = rest.split_once('"')
            && (after.trim_start().starts_with("=>") || after.trim_start().starts_with("if "))
            && !found.iter().any(|f| f == name)
        {
            found.push(name.to_string());
        }
    }
    found
}

#[test]
fn mcp_results_are_made_in_one_place() {
    let source = source();
    let made = source.matches("\"result\":").count();
    assert_eq!(made, 1, "a result is made only in Server::reply (protocol.rs), where the fields of its version are added");
    let reply = &source[source.find("fn reply(").unwrap()..];
    assert!(reply[..reply.find("\n    fn ").unwrap()].contains("\"result\":"), "the one place is Server::reply");
}

#[test]
fn mcp_every_request_answered_in_2026_has_result_type() {
    let names = methods(&source());
    for expected in ["initialize", "server/discover", "ping", "tools/list", "tools/call"] {
        assert!(names.iter().any(|n| n == expected), "the source reader finds {expected}: {names:?}");
    }
    let meta = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
    let lines: Vec<String> = names.iter().enumerate().map(|(i, m)| json!({ "jsonrpc": "2.0", "id": i, "method": m, "params": { "_meta": meta, "name": "app_get_version" } }).to_string()).collect();
    let mut output = Vec::new();
    ibis_mcp::serve(Service::new(&[], false, Limits::default()), Cursor::new((lines.join("\n") + "\n").into_bytes()), &mut output).unwrap();
    let answers: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers.len(), names.len());
    for (name, a) in names.iter().zip(&answers) {
        match a.get("result") {
            // A result of 2026-07-28 has resultType; one that may be cached has ttlMs and cacheScope.
            Some(r) => {
                assert_eq!(r["resultType"], "complete", "{name}: {a}");
                if ["server/discover", "tools/list"].contains(&name.as_str()) {
                    assert!(r["ttlMs"].is_u64() && r["cacheScope"].is_string(), "{name}: {a}");
                }
            }
            // What 2026-07-28 has not (the handshake, ping) is "no method".
            None => assert_eq!(a["error"]["code"], -32601, "{name}: {a}"),
        }
    }
}
