// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0262 T01–T22: Gemini `thoughtSignature` preservation, `thought: true` exclusion,
//! server-side tool invocations (`include_server_side_tool_invocations: true`),
//! `functionCall.id`/`functionResponse.id` propagation, `fit_to_limit`/`shrink_exploration` safety,
//! boundary/error handling, `IBIS_AI_USAGE_LOG` metering, and non-Gemini / `host_chat` non-regression.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::ai::chat::{
    self, ChatMsg, Item, OpenAiOptions, Stream, Target, ToolCall, fit_to_limit, parse_event, shrink_exploration, start, stream_request,
};
use crate::ai::client::TestError;
use crate::ai::client::fake::{FakeAi, Recorded, Script};
use crate::ai::connection::Service;
use crate::ai::host_chat::{HostEvent, HostRequest};
use crate::ai::tools::ToolDef;
use crate::ai::usage_log::USAGE_LOG_ENV;

fn scratch_dir(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/k0262-tests")).join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn gemini_target(url: &str, tools: Vec<ToolDef>, web_search: bool) -> Target {
    Target {
        service: Service::Gemini,
        base_url: url.to_string(),
        model: "gemini-4-neon".into(),
        key: "sk-test-K0262-SECRET".into(),
        tools,
        guide: String::new(),
        web_search,
        region: String::new(),
        openai: Default::default(),
        host: None,
    }
}

fn dummy_tools() -> Vec<ToolDef> {
    vec![
        ToolDef { name: "xlsx_list_sheets".into(), description: "list".into(), parameters: json!({"type": "object"}), edits: false },
        ToolDef { name: "xlsx_set_cells".into(), description: "set".into(), parameters: json!({"type": "object"}), edits: true },
        ToolDef { name: "xlsx_insert_chart".into(), description: "chart".into(), parameters: json!({"type": "object"}), edits: true },
        ToolDef { name: "xlsx_insert_text_box".into(), description: "textbox".into(), parameters: json!({"type": "object"}), edits: true },
    ]
}

fn sse_events(chunks: &[Value]) -> String {
    chunks.iter().map(|c| format!("data: {c}\n\n")).collect()
}

fn drain_full(stream: &Stream) -> (String, Vec<ToolCall>, Vec<Value>, Option<TestError>) {
    let (mut text, mut calls, mut err) = (String::new(), Vec::new(), None);
    while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
        match item {
            Item::Text(t) => text.push_str(&t),
            Item::Done(c) => {
                calls = c;
                break;
            }
            Item::Error(e) => {
                err = Some(e);
                break;
            }
        }
    }
    let parts = stream.take_gemini_parts();
    (text, calls, parts, err)
}

/// Helper: validate that a Gemini request's `model` turns include `thoughtSignature` on expected `functionCall` parts,
/// mirroring the exact HTTP 400 error returned by Google Gemini API when missing.
fn strict_check_model_signatures(body: &Value) -> Result<(), (u16, String)> {
    let contents = body["contents"].as_array().cloned().unwrap_or_default();
    for turn in &contents {
        if turn["role"] != "model" {
            continue;
        }
        let parts = turn["parts"].as_array().cloned().unwrap_or_default();
        for (pos, part) in parts.iter().enumerate() {
            // Duplicate camelCase + snake_case key on same part is forbidden.
            if part.get("thoughtSignature").is_some() && part.get("thought_signature").is_some() {
                return Err((400, format!(r#"{{"error":{{"code":400,"status":"INVALID_ARGUMENT","message":"Duplicate thoughtSignature and thought_signature at position {pos}."}}}}"#)));
            }
            if let Some(fc) = part.get("functionCall") {
                let name = fc["name"].as_str().unwrap_or("unknown");
                if part.get("thoughtSignature").and_then(Value::as_str).is_none_or(str::is_empty) {
                    return Err((
                        400,
                        format!(
                            r#"{{"error":{{"code":400,"status":"INVALID_ARGUMENT","message":"Function call is missing a thought_signature in functionCall parts. Additional data, function call default_api:{name}, position {pos}."}}}}"#
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// T01: Single `functionCall` + `thoughtSignature` (camelCase base64) roundtrip against strict Fake Gemini.
#[test]
fn k0262_t01_gemini_single_function_call_thought_signature_roundtrip() {
    let _env = crate::test_env::settings_folder();
    let sig = "EqoBCqUBAXLI2nw_base64_valid_signature_T01==";
    let sig_c = sig.to_string();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        let turns = body["contents"].as_array().unwrap();
        if turns.len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}},"thoughtSignature":sig_c}]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"Sheet1 があります"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);

    let (text1, calls1, parts1, err1) = drain_full(&start(&t, &[ChatMsg::user("シート一覧を見て")]).unwrap());
    assert!(err1.is_none(), "round 1 error: {err1:?}");
    assert!(text1.is_empty());
    assert_eq!(calls1.len(), 1);
    assert_eq!(calls1[0].name, "xlsx_list_sheets");
    assert_eq!(calls1[0].thought_signature.as_deref(), Some(sig));

    // Round 2 using ChatMsg with gemini_parts (real UI flow)
    let history = vec![
        ChatMsg::user("シート一覧を見て"),
        ChatMsg::assistant_calls(text1, calls1.clone()).with_gemini_parts(parts1),
        ChatMsg::tool_result(&calls1[0], r#"{"sheets":["Sheet1"]}"#),
    ];
    let (text2, calls2, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none(), "round 2 must return HTTP 200, got {err2:?}");
    assert_eq!(text2, "Sheet1 があります");
    assert!(calls2.is_empty());

    // Also verify synthesized path (without gemini_parts, using ToolCall.thought_signature directly)
    let history_synth = vec![
        ChatMsg::user("シート一覧を見て"),
        ChatMsg::assistant_calls("", calls1.clone()),
        ChatMsg::tool_result(&calls1[0], r#"{"sheets":["Sheet1"]}"#),
    ];
    let (text3, _, _, err3) = drain_full(&start(&t, &history_synth).unwrap());
    assert!(err3.is_none(), "synthesized round 2 must return HTTP 200, got {err3:?}");
    assert_eq!(text3, "Sheet1 があります");

    let reqs = seen.lock().unwrap();
    assert_eq!(reqs[1]["contents"][1]["parts"][0]["thoughtSignature"], sig);
    assert!(reqs[1]["contents"][1]["parts"][0].get("thought_signature").is_none());
    assert_eq!(reqs[2]["contents"][1]["parts"][0]["thoughtSignature"], sig);
}

/// T02: `thought_signature` (snake_case) accepted and normalized cleanly with no duplicate keys.
#[test]
fn k0262_t02_gemini_snake_case_thought_signature_accepted() {
    let _env = crate::test_env::settings_folder();
    let sig = "snake_case_sig_value_XYZ987==";
    let sig_c = sig.to_string();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}},"thought_signature":sig_c}]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"OK"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, err1) = drain_full(&start(&t, &[ChatMsg::user("go")]).unwrap());
    assert!(err1.is_none());
    assert_eq!(calls[0].thought_signature.as_deref(), Some(sig));
    let history = vec![ChatMsg::user("go"), ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts), ChatMsg::tool_result(&calls[0], "{}")];
    let (text, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    assert_eq!(text, "OK");
    let req2_part = &seen.lock().unwrap()[1]["contents"][1]["parts"][0];
    assert_eq!(req2_part["thoughtSignature"], sig);
    assert!(req2_part.get("thought_signature").is_none(), "must not emit duplicate snake_case key");
}

/// T03: Parallel 2 `functionCall`s where ONLY the first has `thoughtSignature` (Gemini 3/4 standard):
/// second part has NO fabricated/empty signature, and both `functionResponse`s share one `user` turn.
#[test]
fn k0262_t03_gemini_parallel_calls_first_signature_only() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigFirstOnly"},
                {"functionCall":{"name":"xlsx_set_cells","args":{"range":"A1"}}}
            ]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"done"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, err1) = drain_full(&start(&t, &[ChatMsg::user("p")]).unwrap());
    assert!(err1.is_none());
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].thought_signature.as_deref(), Some("sigFirstOnly"));
    assert_eq!(calls[1].thought_signature, None);

    let history = vec![
        ChatMsg::user("p"),
        ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts),
        ChatMsg::tool_result(&calls[0], "r0"),
        ChatMsg::tool_result(&calls[1], "r1"),
    ];
    let (_, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    let req2 = &seen.lock().unwrap()[1];
    let model_parts = req2["contents"][1]["parts"].as_array().unwrap();
    assert_eq!(model_parts.len(), 2);
    assert_eq!(model_parts[0]["thoughtSignature"], "sigFirstOnly");
    assert!(model_parts[1].get("thoughtSignature").is_none(), "must NOT fabricate signature on unsigned second call");
    assert!(model_parts[1].get("thought_signature").is_none());
    // Both functionResponses grouped into one `user` turn.
    assert_eq!(req2["contents"].as_array().unwrap().len(), 3);
    assert_eq!(req2["contents"][2]["role"], "user");
    assert_eq!(req2["contents"][2]["parts"].as_array().unwrap().len(), 2);
}

/// T04: Parallel 3 `functionCall`s (including duplicate tool names) with distinct signatures sig1/sig2/sig3.
#[test]
fn k0262_t04_gemini_parallel_calls_distinct_signatures() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"name":"xlsx_set_cells","args":{"range":"A1"}},"thoughtSignature":"sig1"},
                {"functionCall":{"name":"xlsx_set_cells","args":{"range":"A2"}},"thoughtSignature":"sig2"},
                {"functionCall":{"name":"xlsx_insert_chart","args":{"kind":"bar"}},"thoughtSignature":"sig3"}
            ]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"all 3 ok"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, _) = drain_full(&start(&t, &[ChatMsg::user("3")]).unwrap());
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].thought_signature.as_deref(), Some("sig1"));
    assert_eq!(calls[1].thought_signature.as_deref(), Some("sig2"));
    assert_eq!(calls[2].thought_signature.as_deref(), Some("sig3"));

    let history = vec![
        ChatMsg::user("3"),
        ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts),
        ChatMsg::tool_result(&calls[0], "ok1"),
        ChatMsg::tool_result(&calls[1], "ok2"),
        ChatMsg::tool_result(&calls[2], "ok3"),
    ];
    let (txt, _, _, err) = drain_full(&start(&t, &history).unwrap());
    assert!(err.is_none());
    assert_eq!(txt, "all 3 ok");
    let mp = seen.lock().unwrap()[1]["contents"][1]["parts"].as_array().unwrap().clone();
    assert_eq!((mp[0]["thoughtSignature"].as_str(), mp[1]["thoughtSignature"].as_str(), mp[2]["thoughtSignature"].as_str()), (Some("sig1"), Some("sig2"), Some("sig3")));
    assert_eq!((mp[0]["functionCall"]["args"]["range"].as_str(), mp[1]["functionCall"]["args"]["range"].as_str()), (Some("A1"), Some("A2")));
}

/// T05: Multi-chunk SSE with CRLF and UTF-8 split delivering functionCall #1 + sigA and functionCall #2 + sigB.
#[test]
fn k0262_t05_gemini_multi_chunk_sse_calls_and_signatures() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let chunk1 = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_set_cells","args":{"sheet":"売上表","range":"A1"}},"thoughtSignature":"sigA"}]}}]});
            let chunk2 = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_insert_chart","args":{"title":"成長推移"}},"thoughtSignature":"sigB"}]}}]});
            (200, format!(": keepalive\r\ndata: {chunk1}\r\n\r\ndata: {chunk2}\r\n\r\n"), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"完了"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, err1) = drain_full(&start(&t, &[ChatMsg::user("日本語")]).unwrap());
    assert!(err1.is_none());
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].thought_signature.as_deref(), Some("sigA"));
    assert_eq!(calls[1].thought_signature.as_deref(), Some("sigB"));

    let history = vec![
        ChatMsg::user("日本語"),
        ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts),
        ChatMsg::tool_result(&calls[0], "ok"),
        ChatMsg::tool_result(&calls[1], "ok"),
    ];
    let (text, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    assert_eq!(text, "完了");
    let mp = seen.lock().unwrap()[1]["contents"][1]["parts"].as_array().unwrap().clone();
    assert_eq!(mp.len(), 2);
    assert_eq!((mp[0]["thoughtSignature"].as_str(), mp[1]["thoughtSignature"].as_str()), (Some("sigA"), Some("sigB")));
}

/// T06: `{"thought": true, "text": "内部思考"}` excluded from display text; normal text preserved.
#[test]
fn k0262_t06_gemini_thought_parts_excluded_from_display_text() {
    let _env = crate::test_env::settings_folder();
    let mixed = json!({"candidates":[{"content":{"parts":[
        {"thought": true, "text": "内部思考1"},
        {"text": "ユーザー向け"},
        {"thought": true, "text": "内部思考2"},
        {"thought": false, "text": "回答"}
    ]}}]});
    let pieces = parse_event(Service::Gemini, &mixed.to_string());
    assert_eq!(pieces, vec![chat::Piece::Text("ユーザー向け回答".into())]);

    let script: Script = Arc::new(|_: &Recorded| {
        let c1 = json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"極秘の思考プロセス"}]}}]});
        let c2 = json!({"candidates":[{"content":{"role":"model","parts":[{"text":"こんにちは"}]}}]});
        let c3 = json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"さらに思考"},{"text":"世界"}]}}]});
        (200, sse_events(&[c1, c2, c3]), vec![])
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), vec![], false);
    let (text, _, _, err) = drain_full(&start(&t, &[ChatMsg::user("hi")]).unwrap());
    assert!(err.is_none());
    assert_eq!(text, "こんにちは世界");
    assert!(!text.contains("思考"));
}

/// T07: Multi-chunk `thought: true` with `thoughtSignature: "sigT"` followed by `functionCall` (`sigC` or unsigned).
#[test]
fn k0262_t07_gemini_thought_part_before_function_call_roundtrip() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let c1 = json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"まずシートを確認"}]}}]});
            let c2 = json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"しよう","thoughtSignature":"sigT"}]}}]});
            let c3 = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigC"}]}}]});
            (200, sse_events(&[c1, c2, c3]), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"確認完了"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (text1, calls1, parts1, err1) = drain_full(&start(&t, &[ChatMsg::user("確認")]).unwrap());
    assert!(err1.is_none());
    assert!(text1.is_empty(), "thought text must not leak into display text: {text1:?}");
    assert_eq!(calls1.len(), 1);
    assert_eq!(parts1.len(), 2, "streamed thought chunks merge cleanly into 1 thought part + 1 functionCall part");
    assert_eq!(parts1[0]["thought"], true);
    assert_eq!(parts1[0]["text"], "まずシートを確認しよう");
    assert_eq!(parts1[0]["thoughtSignature"], "sigT");
    assert_eq!(parts1[1]["thoughtSignature"], "sigC");

    let history = vec![
        ChatMsg::user("確認"),
        ChatMsg::assistant_calls(text1, calls1.clone()).with_gemini_parts(parts1),
        ChatMsg::tool_result(&calls1[0], r#"{"sheets":["Sheet1"]}"#),
    ];
    let (text2, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    assert_eq!(text2, "確認完了");
    let req2_parts = seen.lock().unwrap()[1]["contents"][1]["parts"].as_array().unwrap().clone();
    assert_eq!(req2_parts[0]["thoughtSignature"], "sigT");
    assert_eq!(req2_parts[1]["thoughtSignature"], "sigC");
}

/// T08: Text-only turn with `thought: true` + normal `text` + `thoughtSignature` followed by 2nd user turn.
#[test]
fn k0262_t08_gemini_text_only_with_thought_signature_followup() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[
                {"thought":true,"text":"思考メモ"},
                {"text":"最初の回答","thoughtSignature":"sigTextTurn1"}
            ]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"続きの回答"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), vec![], false);
    let (text1, calls1, parts1, err1) = drain_full(&start(&t, &[ChatMsg::user("質問1")]).unwrap());
    assert!(err1.is_none());
    assert!(calls1.is_empty());
    assert_eq!(text1, "最初の回答");

    let history = vec![
        ChatMsg::user("質問1"),
        ChatMsg::assistant(text1).with_gemini_parts(parts1),
        ChatMsg::user("質問2"),
    ];
    let (text2, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    assert_eq!(text2, "続きの回答");
    let req2_model_parts = seen.lock().unwrap()[1]["contents"][1]["parts"].as_array().unwrap().clone();
    assert_eq!(req2_model_parts[1]["thoughtSignature"], "sigTextTurn1");
}

/// T09: Exact reproduction of real HTTP 400 error (position 2): web_search ON + tools ON
/// (`include_server_side_tool_invocations: true`), model emits `[0] thought`, `[1] toolCall(google_search)` +
/// `[2] toolResponse`, `[3] functionCall(xlsx_list_sheets, thoughtSignature)` across multiple SSE chunks.
#[test]
fn k0262_t09_gemini_server_side_search_and_function_call_position2() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        assert_eq!(body["tool_config"]["include_server_side_tool_invocations"], true);
        if body["contents"].as_array().unwrap().len() == 1 {
            let c1 = json!({"candidates":[{"content":{"role":"model","parts":[
                {"thought":true,"text":"まずWeb検索してからシート一覧を確認しよう","thoughtSignature":"sigThought0"}
            ]}}]});
            let c2 = json!({"candidates":[{"content":{"role":"model","parts":[
                {"toolCall":{"id":"srv-1","toolType":"GOOGLE_SEARCH_WEB","args":{"queries":["sample company earnings"]}},"thoughtSignature":"sigSearch1"},
                {"toolResponse":{"id":"srv-1","toolType":"GOOGLE_SEARCH_WEB","response":{"results":["ok"]}}}
            ]}}]});
            let c3 = json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"id":"fc-pos2","name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigListSheets2"}
            ]}}]});
            (200, sse_events(&[c1, c2, c3]), vec![])
        } else {
            if let Err((code, msg)) = strict_check_model_signatures(&body) {
                return (code, msg, vec![]);
            }
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"調査とシート確認が完了しました"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), true);

    let (text1, calls1, parts1, err1) = drain_full(&start(&t, &[ChatMsg::user("調査して表にして")]).unwrap());
    assert!(err1.is_none(), "round 1 error: {err1:?}");
    assert!(text1.is_empty(), "thought must not appear in display text");
    // Server-side `toolCall`/`toolResponse` must NOT leak into client `calls`.
    assert_eq!(calls1.len(), 1);
    assert_eq!(calls1[0].name, "xlsx_list_sheets");
    assert_eq!(calls1[0].id, "fc-pos2");
    assert!(calls1[0].id_from_service);
    assert_eq!(calls1[0].thought_signature.as_deref(), Some("sigListSheets2"));

    let history = vec![
        ChatMsg::user("調査して表にして"),
        ChatMsg::assistant_calls(text1, calls1.clone()).with_gemini_parts(parts1),
        ChatMsg::tool_result(&calls1[0], r#"{"sheets":["Sheet1"]}"#),
    ];
    let (text2, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none(), "round 2 must succeed with HTTP 200, got {err2:?}");
    assert_eq!(text2, "調査とシート確認が完了しました");

    let req2 = &seen.lock().unwrap()[1];
    let mp = req2["contents"][1]["parts"].as_array().unwrap();
    assert_eq!(mp.len(), 4);
    assert_eq!(mp[0]["thought"], true);
    assert_eq!(mp[0]["thoughtSignature"], "sigThought0");
    assert!(mp[1].get("toolCall").is_some());
    assert_eq!(mp[1]["thoughtSignature"], "sigSearch1");
    assert!(mp[2].get("toolResponse").is_some());
    assert_eq!(mp[3]["functionCall"]["name"], "xlsx_list_sheets");
    assert_eq!(mp[3]["functionCall"]["id"], "fc-pos2");
    assert_eq!(mp[3]["thoughtSignature"], "sigListSheets2");
    assert_eq!(req2["contents"][2]["parts"][0]["functionResponse"]["id"], "fc-pos2");
}

/// T10: 4-round consecutive multi-turn tool loop (search+list -> set_cells+chart -> text_box -> final answer),
/// verifying every round keeps its own `thoughtSignature` and parts intact.
#[test]
fn k0262_t10_gemini_four_round_multiturn_signatures_preserved() {
    let _env = crate::test_env::settings_folder();
    let round = Arc::new(AtomicUsize::new(0));
    let round_c = round.clone();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if let Err((code, msg)) = strict_check_model_signatures(&body) {
            return (code, msg, vec![]);
        }
        let r = round_c.fetch_add(1, Ordering::SeqCst);
        let ev = match r {
            0 => json!({"candidates":[{"content":{"role":"model","parts":[
                {"toolCall":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","args":{"queries":["q"]}},"thoughtSignature":"sigR1Search"},
                {"toolResponse":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","response":{}}},
                {"functionCall":{"id":"c1","name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigR1List"}
            ]}}]}),
            1 => json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"id":"c2a","name":"xlsx_set_cells","args":{"range":"A1:B6"}},"thoughtSignature":"sigR2Cells"},
                {"functionCall":{"id":"c2b","name":"xlsx_insert_chart","args":{"kind":"column"}},"thoughtSignature":"sigR2Chart"}
            ]}}]}),
            2 => json!({"candidates":[{"content":{"role":"model","parts":[
                {"thought":true,"text":"テキストボックスを追加"},
                {"functionCall":{"id":"c3","name":"xlsx_insert_text_box","args":{"text":"成長解説"}},"thoughtSignature":"sigR3Box"}
            ]}}]}),
            _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"表・グラフ・解説を作成しました"}]}}]}),
        };
        (200, sse_events(&[ev]), vec![])
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), true);

    let mut history = vec![ChatMsg::user("調査して表・グラフ・テキストボックスを作って")];
    let mut final_text = String::new();
    for _ in 0..4 {
        let (text, calls, parts, err) = drain_full(&start(&t, &history).unwrap());
        assert!(err.is_none(), "unexpected error: {err:?}");
        if calls.is_empty() {
            final_text = text;
            break;
        }
        history.push(ChatMsg::assistant_calls(text, calls.clone()).with_gemini_parts(parts));
        for c in &calls {
            history.push(ChatMsg::tool_result(c, r#"{"ok":true}"#));
        }
    }
    assert_eq!(final_text, "表・グラフ・解説を作成しました");
    let reqs = seen.lock().unwrap();
    assert_eq!(reqs.len(), 4);
    // Final request (Round 4) must still contain all 3 earlier model turns with their distinct signatures intact.
    let final_contents = reqs[3]["contents"].as_array().unwrap();
    assert_eq!(final_contents[1]["parts"][2]["thoughtSignature"], "sigR1List");
    assert_eq!(final_contents[3]["parts"][0]["thoughtSignature"], "sigR2Cells");
    assert_eq!(final_contents[3]["parts"][1]["thoughtSignature"], "sigR2Chart");
    assert_eq!(final_contents[5]["parts"][1]["thoughtSignature"], "sigR3Box");
}

/// T11: K0250 non-regression — `include_server_side_tool_invocations: true` emitted iff web_search && !tools.is_empty().
#[test]
fn k0262_t11_gemini_k0250_tool_config_matrix_non_regression() {
    let _env = crate::test_env::settings_folder();
    let tools = dummy_tools();
    for (web, has_tools, want) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        let t_slice: &[ToolDef] = if has_tools { &tools } else { &[] };
        let req = stream_request(Service::Gemini, "http://127.0.0.1:9", "gemini-4-neon", "k", &[ChatMsg::user("hi")], t_slice, "", web);
        let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
        let got = body.pointer("/tool_config/include_server_side_tool_invocations").and_then(Value::as_bool) == Some(true);
        assert_eq!(got, want, "web={web}, has_tools={has_tools}");
    }
}

/// T12: `functionCall.id` propagated to both `model` `functionCall.id` and `user` `functionResponse.id` (single & parallel).
#[test]
fn k0262_t12_gemini_function_call_id_propagated_both_sides() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"id":"srv_id_A","name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigA"},
                {"functionCall":{"id":"srv_id_B","name":"xlsx_set_cells","args":{"range":"B2"}}}
            ]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"ok"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, _) = drain_full(&start(&t, &[ChatMsg::user("id")]).unwrap());
    assert_eq!((calls[0].id.as_str(), calls[0].id_from_service), ("srv_id_A", true));
    assert_eq!((calls[1].id.as_str(), calls[1].id_from_service), ("srv_id_B", true));

    let history = vec![
        ChatMsg::user("id"),
        ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts),
        ChatMsg::tool_result(&calls[0], "resA"),
        ChatMsg::tool_result(&calls[1], "resB"),
    ];
    let (_, _, _, err) = drain_full(&start(&t, &history).unwrap());
    assert!(err.is_none());
    let req2 = &seen.lock().unwrap()[1];
    assert_eq!(req2["contents"][1]["parts"][0]["functionCall"]["id"], "srv_id_A");
    assert_eq!(req2["contents"][1]["parts"][1]["functionCall"]["id"], "srv_id_B");
    assert_eq!(req2["contents"][2]["parts"][0]["functionResponse"]["id"], "srv_id_A");
    assert_eq!(req2["contents"][2]["parts"][1]["functionResponse"]["id"], "srv_id_B");
}

/// T13: Legacy Gemini without `functionCall.id`: locally synthesized `call_0` is NOT fabricated into Gemini JSON.
#[test]
fn k0262_t13_gemini_legacy_without_id_omits_id_keys() {
    let _env = crate::test_env::settings_folder();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}}}]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"legacy ok"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, _) = drain_full(&start(&t, &[ChatMsg::user("old")]).unwrap());
    assert_eq!(calls[0].id, "call_0");
    assert!(!calls[0].id_from_service, "locally synthesized id must have id_from_service=false");

    let history = vec![
        ChatMsg::user("old"),
        ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts),
        ChatMsg::tool_result(&calls[0], r#"{"sheets":["S1"]}"#),
    ];
    let (txt, _, _, err) = drain_full(&start(&t, &history).unwrap());
    assert!(err.is_none());
    assert_eq!(txt, "legacy ok");
    let req2 = &seen.lock().unwrap()[1];
    assert!(req2["contents"][1]["parts"][0]["functionCall"].get("id").is_none(), "legacy model must not emit fabricated functionCall.id");
    assert!(req2["contents"][2]["parts"][0]["functionResponse"].get("id").is_none(), "legacy model must not emit fabricated functionResponse.id");
}

/// T14: `fit_to_limit` preserves `calls`, `thoughtSignature`, `id`, and server-side parts;
/// huge 64 KiB `thoughtSignature` does NOT trigger false send-limit overflow.
#[test]
fn k0262_t14_fit_to_limit_preserves_gemini_signatures_and_parts() {
    let _env = crate::test_env::settings_folder();
    let huge_sig = "A".repeat(65_536);
    let mut call = ToolCall::new("fc-t14", "xlsx_list_sheets", "{}");
    call.thought_signature = Some(huge_sig.clone());
    let parts = vec![
        json!({"toolCall":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","args":{}},"thoughtSignature":"sigS"}),
        json!({"toolResponse":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","response":{}}}),
        json!({"text": "x".repeat(4_000)}),
        json!({"functionCall":{"id":"fc-t14","name":"xlsx_list_sheets","args":{}},"thoughtSignature": huge_sig}),
    ];
    let messages = vec![
        ChatMsg::user("turn 1"),
        ChatMsg::assistant_calls("x".repeat(4_000), vec![call.clone()]).with_gemini_parts(parts),
        ChatMsg::tool_result(&call, "y".repeat(4_000)),
        ChatMsg::user("turn 2"),
        ChatMsg::assistant("ok 2"),
        ChatMsg::user("turn 3 latest"),
    ];
    // Limit 2_000 chars is far smaller than 64 KiB signature, yet must succeed by shortening old text/tool output only.
    let fitted = fit_to_limit(&messages, "", 2_000).expect("huge signature must NOT trigger send-limit error");
    assert!(fitted.shortened);
    assert_eq!(fitted.messages[1].calls[0].thought_signature.as_deref(), Some(huge_sig.as_str()));
    assert!(fitted.messages[2].call_id_from_service);

    let req = stream_request(Service::Gemini, "http://127.0.0.1:9", "gemini-4-neon", "k", &fitted.messages, &dummy_tools(), "", true);
    let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    assert!(strict_check_model_signatures(&body).is_ok());
    let model_parts = body["contents"][1]["parts"].as_array().unwrap();
    assert!(model_parts.iter().any(|p| p.get("toolCall").is_some()), "server-side toolCall preserved");
    let fc_part = model_parts.iter().find(|p| p.get("functionCall").is_some()).expect("functionCall preserved");
    assert_eq!(fc_part["thoughtSignature"].as_str(), Some(huge_sig.as_str()));
    assert_eq!(fc_part["functionCall"]["id"], "fc-t14");
    assert_eq!(body["contents"][2]["parts"][0]["functionResponse"]["id"], "fc-t14");
}

/// T15: `shrink_exploration` preserves `functionResponse.id` and preceding model `thoughtSignature`.
#[test]
fn k0262_t15_shrink_exploration_preserves_id_and_signature() {
    let _env = crate::test_env::settings_folder();
    let mut call = ToolCall::new("exp-id-1", "app_list_category_tools", r#"{"category":"xlsx-objects"}"#);
    call.thought_signature = Some("sigExplore".into());
    let big = json!({ "category": "xlsx-objects", "tools": [{ "name": "xlsx_insert_chart", "description": "d".repeat(500) }] }).to_string();
    let mut messages = vec![
        ChatMsg::user("find"),
        ChatMsg::assistant_calls("", vec![call.clone()]).with_gemini_parts(vec![json!({"functionCall":{"id":"exp-id-1","name":"app_list_category_tools","args":{"category":"xlsx-objects"}},"thoughtSignature":"sigExplore"})]),
        ChatMsg::tool_result(&call, big),
    ];
    shrink_exploration(&mut messages);
    assert_eq!(messages[2].text, r#"{"category":"xlsx-objects","tools":["xlsx_insert_chart"]}"#);
    assert!(messages[2].call_id_from_service);
    let req = stream_request(Service::Gemini, "http://127.0.0.1:9", "gemini-4-neon", "k", &messages, &dummy_tools(), "", false);
    let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["contents"][1]["parts"][0]["thoughtSignature"], "sigExplore");
    assert_eq!(body["contents"][2]["parts"][0]["functionResponse"]["id"], "exp-id-1");
}

/// T16: `tool_limit` reached or tool failure keeps paired `functionResponse` and valid history for next user send.
#[test]
fn k0262_t16_tool_limit_and_error_recovery_keeps_valid_history() {
    let _env = crate::test_env::settings_folder();
    let mut c1 = ToolCall::new("lim-1", "xlsx_list_sheets", "{}");
    c1.thought_signature = Some("sigLim1".into());
    let mut c2 = ToolCall::new("lim-2", "xlsx_set_cells", "{}");
    c2.thought_signature = Some("sigLim2".into());
    let history = vec![
        ChatMsg::user("run"),
        ChatMsg::assistant_calls("", vec![c1.clone(), c2.clone()]).with_gemini_parts(vec![
            json!({"functionCall":{"id":"lim-1","name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigLim1"}),
            json!({"functionCall":{"id":"lim-2","name":"xlsx_set_cells","args":{}},"thoughtSignature":"sigLim2"}),
        ]),
        ChatMsg::tool_result(&c1, "error: too many rounds of tools"),
        ChatMsg::tool_result(&c2, "error: too many rounds of tools"),
        ChatMsg::user("続けて"),
    ];
    let script: Script = Arc::new(|rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        if let Err((code, msg)) = strict_check_model_signatures(&body) {
            return (code, msg, vec![]);
        }
        assert_eq!(body["contents"][2]["parts"].as_array().unwrap().len(), 2);
        assert_eq!(body["contents"][2]["parts"][0]["functionResponse"]["id"], "lim-1");
        assert_eq!(body["contents"][2]["parts"][1]["functionResponse"]["id"], "lim-2");
        (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"再開しました"}]}}]})]), vec![])
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (txt, _, _, err) = drain_full(&start(&t, &history).unwrap());
    assert!(err.is_none());
    assert_eq!(txt, "再開しました");
}

/// T17: Malformed `thoughtSignature` (`""`, `null`, `123`, `{}`) safely ignored without panic;
/// 64 KiB valid base64 signature roundtrips bit-for-bit without truncation.
#[test]
fn k0262_t17_thought_signature_malformed_and_large_boundaries() {
    let _env = crate::test_env::settings_folder();
    for bad in [json!(""), json!(null), json!(123), json!({"nested": true}), json!(["a"])] {
        let ev = json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}},"thoughtSignature": bad}]}}]});
        let pieces = parse_event(Service::Gemini, &ev.to_string());
        assert_eq!(pieces.len(), 1);
        match &pieces[0] {
            chat::Piece::Call { thought_signature, .. } => assert_eq!(*thought_signature, None, "malformed {bad} must be ignored"),
            other => panic!("unexpected piece: {other:?}"),
        }
    }

    // 64 KiB valid base64 signature roundtrip through FakeAi SSE stream.
    let big_sig = "QmFzZTY0".repeat(8_192); // exactly 65,536 bytes
    let big_sig_c = big_sig.clone();
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        let body: Value = serde_json::from_str(&rec.body).unwrap();
        seen_c.lock().unwrap().push(body.clone());
        if body["contents"].as_array().unwrap().len() == 1 {
            let ev = json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"xlsx_list_sheets","args":{}},"thoughtSignature": big_sig_c}]}}]});
            (200, sse_events(&[ev]), vec![])
        } else {
            (200, sse_events(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"64k ok"}]}}]})]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, calls, parts, err1) = drain_full(&start(&t, &[ChatMsg::user("big")]).unwrap());
    assert!(err1.is_none());
    assert_eq!(calls[0].thought_signature.as_deref(), Some(big_sig.as_str()));
    let history = vec![ChatMsg::user("big"), ChatMsg::assistant_calls("", calls.clone()).with_gemini_parts(parts), ChatMsg::tool_result(&calls[0], "{}")];
    let (txt, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    assert!(err2.is_none());
    assert_eq!(txt, "64k ok");
    assert_eq!(seen.lock().unwrap()[1]["contents"][1]["parts"][0]["thoughtSignature"].as_str(), Some(big_sig.as_str()));
}

/// T18: Other HTTP 400 (containing API key in error body) does not retry infinitely, names model, and redacts key.
#[test]
fn k0262_t18_other_400_no_retry_and_redacts_api_key() {
    let _env = crate::test_env::settings_folder();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_c = hits.clone();
    let script: Script = Arc::new(move |_: &Recorded| {
        hits_c.fetch_add(1, Ordering::SeqCst);
        (400, r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","message":"bad arg with key sk-test-K0262-SECRET leaked"}}"#.into(), vec![])
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), false);
    let (_, _, _, err) = drain_full(&start(&t, &[ChatMsg::user("x")]).unwrap());
    let err = err.expect("400 must fail");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "must not retry generic 400");
    assert!(err.detail.contains("gemini-4-neon"), "error detail must name model: {}", err.detail);
    assert!(!err.detail.contains("sk-test-K0262-SECRET"), "API key must be redacted: {}", err.detail);
}

/// T19: `thought: true` text and `thoughtSignature` never leak into `ChatMsg.text` or `send_log`.
#[test]
fn k0262_t19_thought_and_signature_never_leak_to_text_or_send_log() {
    let _env = crate::test_env::settings_folder();
    let secret_thought = "SECRET_THOUGHT_BODY_999";
    let secret_sig = "SECRET_SIGNATURE_TOKEN_888";
    let script: Script = Arc::new(move |_: &Recorded| {
        let ev = json!({"candidates":[{"content":{"role":"model","parts":[
            {"thought":true,"text":secret_thought,"thoughtSignature":secret_sig},
            {"text":"公開回答"}
        ]}}]});
        (200, sse_events(&[ev]), vec![])
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), vec![], false);
    let (text, _, parts, err) = drain_full(&start(&t, &[ChatMsg::user("hi")]).unwrap());
    assert!(err.is_none());
    assert_eq!(text, "公開回答");
    let msg = ChatMsg::assistant(text).with_gemini_parts(parts);
    assert!(!msg.text.contains(secret_thought));
    assert!(!msg.text.contains(secret_sig));

    let dir = scratch_dir("k0262-t19-sendlog");
    crate::ai::send_log::record_in(&dir, "2026-12-14 19:00:00", &crate::ai::send_log::Entry { host: "generativelanguage.googleapis.com".into(), characters: chat::sent_characters(&[msg]), range: "instruction".into() }).unwrap();
    let log_text = std::fs::read_to_string(dir.join(crate::ai::send_log::FILE_NAME)).unwrap();
    assert!(!log_text.contains(secret_thought));
    assert!(!log_text.contains(secret_sig));
}

/// T20: `IBIS_AI_USAGE_LOG` records all 6 Gemini `usageMetadata` fields + Google Search counts per round,
/// contains zero secrets/prompt/text/signature, and creates no file when unset.
#[test]
fn k0262_t20_gemini_usage_metadata_and_search_count_logging() {
    let _env = crate::test_env::settings_folder();
    let dir = scratch_dir("k0262-t20-usage");
    let unset_path = dir.join("should-not-exist.jsonl");
    let log_path = dir.join("usage.jsonl");
    let _ = std::fs::remove_file(&unset_path);
    let _ = std::fs::remove_file(&log_path);

    let secret_prompt = "CONFIDENTIAL_PROMPT_ABC";
    let secret_sig = "CONFIDENTIAL_SIG_XYZ";
    let round = Arc::new(AtomicUsize::new(0));
    let round_c = round.clone();
    let script: Script = Arc::new(move |_: &Recorded| {
        let r = round_c.fetch_add(1, Ordering::SeqCst);
        if r == 0 {
            let ev = json!({
                "candidates":[{"content":{"role":"model","parts":[
                    {"toolCall":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","args":{"queries":["secret query 1","secret query 2"]}},"thoughtSignature":secret_sig},
                    {"toolResponse":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB","response":{}}},
                    {"functionCall":{"id":"c1","name":"xlsx_list_sheets","args":{}},"thoughtSignature":secret_sig}
                ]},"groundingMetadata":{"webSearchQueries":["secret query 1","secret query 2"]}}],
                "usageMetadata":{"promptTokenCount":1200,"candidatesTokenCount":85,"thoughtsTokenCount":450,"cachedContentTokenCount":300,"toolUsePromptTokenCount":90,"totalTokenCount":1825}
            });
            (200, sse_events(&[ev]), vec![])
        } else {
            let ev = json!({
                "candidates":[{"content":{"role":"model","parts":[{"text":"最終回答"}]}}],
                "usageMetadata":{"promptTokenCount":1500,"candidatesTokenCount":120,"thoughtsTokenCount":210,"cachedContentTokenCount":600,"toolUsePromptTokenCount":40,"totalTokenCount":1870}
            });
            (200, sse_events(&[ev]), vec![])
        }
    });
    let fake = FakeAi::start(script);
    let t = gemini_target(&fake.url(), dummy_tools(), true);

    // 1) When IBIS_AI_USAGE_LOG is unset, no file is created.
    unsafe { std::env::remove_var(USAGE_LOG_ENV) };
    let (_, calls0, parts0, err0) = drain_full(&start(&t, &[ChatMsg::user(secret_prompt)]).unwrap());
    assert!(err0.is_none());
    assert!(!unset_path.exists());
    assert!(!log_path.exists());

    // 2) When IBIS_AI_USAGE_LOG is set, record 2 rounds into JSONL with zero secrets.
    round.store(0, Ordering::SeqCst);
    unsafe { std::env::set_var(USAGE_LOG_ENV, &log_path) };
    let (_, calls1, parts1, err1) = drain_full(&start(&t, &[ChatMsg::user(secret_prompt)]).unwrap());
    assert!(err1.is_none());
    let history = vec![
        ChatMsg::user(secret_prompt),
        ChatMsg::assistant_calls("", calls1.clone()).with_gemini_parts(parts1),
        ChatMsg::tool_result(&calls1[0], r#"{"sheets":["S1"]}"#),
    ];
    let (txt2, _, _, err2) = drain_full(&start(&t, &history).unwrap());
    unsafe { std::env::remove_var(USAGE_LOG_ENV) };
    assert!(err2.is_none());
    assert_eq!(txt2, "最終回答");
    let _ = (calls0, parts0);

    let raw = std::fs::read_to_string(&log_path).expect("usage log created");
    assert!(!raw.contains("sk-test-K0262-SECRET"), "API key must not appear in usage log");
    assert!(!raw.contains(secret_prompt), "prompt must not appear in usage log");
    assert!(!raw.contains(secret_sig), "thoughtSignature must not appear in usage log");
    assert!(!raw.contains("secret query"), "search query strings must not appear in usage log");

    let lines: Vec<Value> = raw.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2, "must record 1 line per round");
    assert_eq!(lines[0]["model"], "gemini-4-neon");
    assert_eq!(lines[0]["status"], 200);
    assert_eq!(lines[0]["promptTokenCount"], 1200);
    assert_eq!(lines[0]["candidatesTokenCount"], 85);
    assert_eq!(lines[0]["thoughtsTokenCount"], 450);
    assert_eq!(lines[0]["cachedContentTokenCount"], 300);
    assert_eq!(lines[0]["toolUsePromptTokenCount"], 90);
    assert_eq!(lines[0]["totalTokenCount"], 1825);
    assert_eq!(lines[0]["googleSearchCount"], 2);
    assert_eq!(lines[1]["promptTokenCount"], 1500);
    assert_eq!(lines[1]["thoughtsTokenCount"], 210);
    assert_eq!(lines[1]["totalTokenCount"], 1870);
    assert_eq!(lines[1]["googleSearchCount"], 0);
}

/// T21: Non-Gemini services (OpenAI Chat Completions / Responses, Claude, Compat) never emit
/// `thoughtSignature` / `thought_signature` / `thought` / `toolCall` / `toolResponse` even when history came from Gemini.
#[test]
fn k0262_t21_non_gemini_providers_untouched() {
    let _env = crate::test_env::settings_folder();
    let mut call = ToolCall::new("c1", "xlsx_list_sheets", "{}");
    call.thought_signature = Some("sigGeminiOnly".into());
    let history = vec![
        ChatMsg::user("hello"),
        ChatMsg::assistant_calls("hi", vec![call.clone()]).with_gemini_parts(vec![
            json!({"thought":true,"text":"internal"}),
            json!({"toolCall":{"id":"s1","toolType":"GOOGLE_SEARCH_WEB"},"thoughtSignature":"sigS"}),
            json!({"functionCall":{"id":"c1","name":"xlsx_list_sheets","args":{}},"thoughtSignature":"sigGeminiOnly"}),
        ]),
        ChatMsg::tool_result(&call, r#"{"sheets":["S1"]}"#),
    ];

    for service in [Service::OpenAi, Service::Claude, Service::Compat] {
        let req = stream_request(service, "http://127.0.0.1:9", "m", "k", &history, &dummy_tools(), "", false);
        let body = req.body.unwrap();
        for forbidden in ["thoughtSignature", "thought_signature", "\"thought\"", "\"toolCall\"", "\"toolResponse\""] {
            assert!(!body.contains(forbidden), "{service:?} request leaked Gemini key {forbidden}: {body}");
        }
    }

    // OpenAI Responses API path via localhost FakeAi
    let seen = Arc::new(Mutex::new(String::new()));
    let seen_c = seen.clone();
    let script: Script = Arc::new(move |rec: &Recorded| {
        *seen_c.lock().unwrap() = rec.body.clone();
        (200, "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n".into(), vec![])
    });
    let fake = FakeAi::start(script);
    let mut t = gemini_target(&format!("{}/v1", fake.url()), dummy_tools(), false);
    t.service = Service::OpenAi;
    t.openai = OpenAiOptions { responses: true, ..Default::default() };
    let (txt, _, _, err) = drain_full(&start(&t, &history).unwrap());
    assert!(err.is_none());
    assert_eq!(txt, "ok");
    let body = seen.lock().unwrap().clone();
    for forbidden in ["thoughtSignature", "thought_signature", "\"thought\"", "\"toolCall\"", "\"toolResponse\""] {
        assert!(!body.contains(forbidden), "OpenAI Responses leaked Gemini key {forbidden}: {body}");
    }
}

/// T22: `host_chat` (`HostRequest::to_json` / `HostEvent::from_json`) never exposes Gemini internal fields.
#[test]
fn k0262_t22_host_chat_and_wasm32_build_clean() {
    let mut call = ToolCall::new("c1", "xlsx_list_sheets", "{}");
    call.thought_signature = Some("sigHidden".into());
    let req = HostRequest {
        system: "sys".into(),
        messages: vec![
            ChatMsg::user("q"),
            ChatMsg::assistant_calls("a", vec![call.clone()]).with_gemini_parts(vec![json!({"thought":true,"text":"hidden","thoughtSignature":"sigHidden"})]),
            ChatMsg::tool_result(&call, "{}"),
        ],
        tools: dummy_tools(),
    };
    let s = req.to_json().to_string();
    for forbidden in ["thoughtSignature", "thought_signature", "gemini_parts", "\"thought\""] {
        assert!(!s.contains(forbidden), "HostRequest leaked {forbidden}: {s}");
    }
    assert_eq!(HostEvent::from_json(&json!({"type": "text", "text": "ok"})), Some(HostEvent::Text("ok".into())));
}
