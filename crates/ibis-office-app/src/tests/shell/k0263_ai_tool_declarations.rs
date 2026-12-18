// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0263 scenarios (`tasks/doc/test-design/K0263-ai-tool-declarations.md`):
//! T05–T12, T15, T16, T19 covering dynamic tool promotion across all 4 providers (Gemini, OpenAI Chat & Responses,
//! Claude, Bedrock) + HostRequest, cross-format `app_add_document` / `app_open_document` auto-promotion and optional
//! `document_id` editing, deduplication/error/forbidden guards, session reset & tab switching, ApplyMode Auto/Ask,
//! K0262 thoughtSignature interop, and safety invariants.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use ibis_doc_service::categories::NOT_FOR_THE_AI;
use ibis_formats::Kind;
use serde_json::{Value, json};

use crate::shell::actions::Undo;
use crate::shell::ai::chat::Role;
use crate::shell::ai::client::fake::{FakeAi, Recorded};
use crate::shell::ai::connection::{self, ApiFormat, ApplyMode, Connection, Service, Status};
use crate::shell::ai::host_chat::HostEvent;
use crate::shell::ai::tools;
use crate::shell::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::scenario::Scenario;
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0263_t05_dynamic_promotion_gemini_wire_json", t05_gemini_promotion),
        ("shell::k0263_t06_dynamic_promotion_openai_chat_and_responses_wire_json", t06_openai_promotion),
        ("shell::k0263_t07_dynamic_promotion_claude_wire_json", t07_claude_promotion),
        ("shell::k0263_t08_dynamic_promotion_bedrock_and_host_wire_json", t08_bedrock_and_host_promotion),
        ("shell::k0263_t09_cross_format_xlsx_creates_and_edits_docx_via_document_id", t09_cross_format_add_document),
        ("shell::k0263_t10_cross_format_open_document_auto_promotes_target_format", t10_cross_format_open_document),
        ("shell::k0263_t11_promotion_dedup_invalid_category_and_forbidden_guard", t11_dedup_invalid_forbidden),
        ("shell::k0263_t12_promotion_persists_across_turns_and_resets_on_new_session", t12_persist_reset_and_tab_switch),
        ("shell::k0263_t15_edit_tools_apply_mode_auto_ask_and_add_document_immediate", t15_apply_mode_auto_ask),
        ("shell::k0263_t16_k0262_thought_signature_combined_with_promotion_and_edits", t16_k0262_interop),
        ("shell::k0263_t19_omitted_document_id_active_only_and_safety_guards", t19_omitted_doc_id_and_safety),
    ]
}

struct FixedUrlGuard;
impl Drop for FixedUrlGuard {
    fn drop(&mut self) {
        connection::set_fixed_url_override_for_scenarios(None);
    }
}

fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = repo_root().join("target").join("k0263-scenarios").join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn copy_fixture(dir: &PathBuf, src: &str, dst_name: &str) -> PathBuf {
    let dst = dir.join(dst_name);
    let src_path = repo_root().join(src);
    std::fs::copy(&src_path, &dst).unwrap_or_else(|e| panic!("copy {}: {e}", src_path.display()));
    dst
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|ev| format!("data: {ev}\n\n")).collect()
}

fn bedrock_frame(kind: &str, payload: &str) -> Vec<u8> {
    let mut headers = Vec::new();
    for (name, value) in [(":event-type", kind), (":content-type", "application/json")] {
        headers.push(name.len() as u8);
        headers.extend_from_slice(name.as_bytes());
        headers.push(7);
        headers.extend_from_slice(&(value.len() as u16).to_be_bytes());
        headers.extend_from_slice(value.as_bytes());
    }
    let total = 12 + headers.len() + payload.len() + 4;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&(total as u32).to_be_bytes());
    out.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0u8; 4]); // prelude crc (ignored by take_frames)
    out.extend_from_slice(&headers);
    out.extend_from_slice(payload.as_bytes());
    out.extend_from_slice(&[0u8; 4]); // message crc
    out
}

fn gemini_decl_names(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("functionDeclarations").and_then(Value::as_array))
        .flatten()
        .filter_map(|d| d.get("name").and_then(Value::as_str).map(str::to_string))
        .collect()
}

fn assert_no_dups(names: &[String], ctx: &str) {
    let uniq: BTreeSet<&String> = names.iter().collect();
    assert_eq!(uniq.len(), names.len(), "{ctx}: duplicate tool declarations found");
}

fn setup_connection(id: &str, service: Service, base_url: String, model: &str, api_format: ApiFormat, mode: ApplyMode) -> FixedUrlGuard {
    connection::replace_vault_for_scenarios();
    let guard = FixedUrlGuard;
    if service.fixed_url().is_some() {
        connection::set_fixed_url_override_for_scenarios(Some(base_url.clone()));
    }
    connection::save(&Connection {
        id: id.into(),
        name: id.into(),
        service,
        base_url,
        env: None,
        status: Status::Connected,
        region: if service == Service::Bedrock { "ap-northeast-1".into() } else { String::new() },
        api_format,
        reasoning: String::new(),
    });
    connection::save_key(id, "sk-test-K0263-KEY");
    connection::set_last_model(id, model);
    connection::select(id);
    connection::set_web_search_enabled(false);
    connection::set_apply_mode(mode);
    guard
}

fn send_prompt(s: &mut Scenario, prompt: &str) {
    let text = prompt.to_string();
    s.update(move |e, w, cx| {
        if e.ai_panel.is_none() {
            e.toggle_ai_panel(w, cx);
        }
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value(&text, w, cx));
        }
        e.ai_send(w, cx);
    });
}

fn wait_idle_or_proposal(s: &mut Scenario, stop_on_proposal: bool) {
    for _ in 0..350 {
        if s.with(|e, _| e.ai_chat.has_folder_question()) {
            s.update(|e, _, cx| e.ai_answer_folder(true, cx));
            s.settle();
            continue;
        }
        let done = s.with(|e, _| {
            if e.ai_chat.error().is_some() {
                return true;
            }
            if stop_on_proposal && e.ai_chat.proposal().is_some() {
                return true;
            }
            !e.ai_chat.is_busy() && e.ai_chat.proposal().is_none() && !e.ai_chat.has_folder_question()
        });
        if done {
            break;
        }
        s.wait(25);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

/// T05: Dynamic promotion on Gemini — `app_list_category_tools("docx-text")` promotes all `docx-text`
/// tools into Turn 2 `functionDeclarations` with zero duplicates, and Turn 2 can call a promoted tool.
fn t05_gemini_promotion() {
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body.clone());
        let n = posts_c.lock().unwrap().len();
        let ev = match n {
            1 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"c1","name":"app_list_category_tools","args":{"category":"docx-text"}},"thoughtSignature":"sig1"}]}}]}),
            _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"promoted ok"}]}}]}),
        };
        (200, sse(&[ev]), vec![])
    }));
    let _g = setup_connection("k263-t05", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    send_prompt(&mut s, "docx-text を確認して");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 2, "expected 2 Gemini POSTs");
    let turn1 = gemini_decl_names(&reqs[0]);
    let turn2 = gemini_decl_names(&reqs[1]);
    assert_no_dups(&turn1, "T05 turn1");
    assert_no_dups(&turn2, "T05 turn2");
    assert!(!turn1.iter().any(|n| n == "docx_insert_text"), "Turn 1 XLSX must not include docx_insert_text");
    assert!(turn1.iter().any(|n| n == "xlsx_set_cells"), "Turn 1 XLSX must include xlsx_set_cells");
    for expected in tools::category_definitions("docx-text") {
        assert!(turn2.iter().any(|n| n == &expected.name), "Turn 2 missing promoted tool {}", expected.name);
    }
}

/// T06: Dynamic promotion on OpenAI Chat Completions (`/chat/completions`) and Responses API (`/responses`).
fn t06_openai_promotion() {
    for (fmt, expected_suffix) in [(ApiFormat::Chat, "/chat/completions"), (ApiFormat::Responses, "/responses")] {
        let posts = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
        let posts_c = posts.clone();
        let is_resp = fmt == ApiFormat::Responses;
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
            if r.method != "POST" {
                return (200, json!({"data":[{"id":"gpt-5"}]}).to_string(), vec![]);
            }
            let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
            posts_c.lock().unwrap().push((r.path.clone(), body));
            let n = posts_c.lock().unwrap().len();
            if is_resp {
                let s = if n == 1 {
                    sse(&[
                        json!({"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","call_id":"oa1","name":"app_list_category_tools"}}),
                        json!({"type":"response.function_call_arguments.delta","output_index":0,"delta":r#"{"category":"docx-text"}"#}),
                        json!({"type":"response.completed","response":{}}),
                    ])
                } else {
                    sse(&[
                        json!({"type":"response.output_text.delta","delta":"done"}),
                        json!({"type":"response.completed","response":{}}),
                    ])
                };
                (200, s, vec![])
            } else {
                let chunk = if n == 1 {
                    json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"oa1","function":{"name":"app_list_category_tools","arguments":r#"{"category":"docx-text"}"#}}]}}]})
                } else {
                    json!({"choices":[{"delta":{"content":"done"}}]})
                };
                (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
            }
        }));
        let _g = setup_connection(&format!("k263-t06-{fmt:?}"), Service::OpenAi, format!("{}/v1", fake.url()), "gpt-5", fmt, ApplyMode::Auto);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        send_prompt(&mut s, "docx-text を確認して");
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.ai_chat.error().is_none()), "{fmt:?} err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));

        let reqs = posts.lock().unwrap();
        assert_eq!(reqs.len(), 2, "{fmt:?}: expected 2 POSTs");
        assert!(reqs[1].0.ends_with(expected_suffix), "path {} should end with {expected_suffix}", reqs[1].0);
        let extract = |v: &Value| -> Vec<String> {
            v["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    if is_resp {
                        t.get("name").and_then(Value::as_str)
                    } else {
                        t.pointer("/function/name").and_then(Value::as_str)
                    }
                    .map(str::to_string)
                })
                .collect()
        };
        let t1 = extract(&reqs[0].1);
        let t2 = extract(&reqs[1].1);
        assert_no_dups(&t2, &format!("T06 {fmt:?} turn2"));
        assert!(t2.len() <= 128, "{fmt:?} must stay <= 128, got {}", t2.len());
        assert!(!t1.iter().any(|n| n == "docx_insert_text"));
        for expected in tools::category_definitions("docx-text") {
            assert!(t2.iter().any(|n| n == &expected.name), "{fmt:?} Turn 2 missing {}", expected.name);
        }
    }
}

/// T07: Dynamic promotion on Claude (`/v1/messages`, `tools[*].name` / `input_schema`).
fn t07_claude_promotion() {
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"data":[{"id":"claude-sonnet-4-5"}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body);
        let n = posts_c.lock().unwrap().len();
        let out = if n == 1 {
            sse(&[
                json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"cl1","name":"app_list_category_tools","input":{}}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":r#"{"category":"docx-text"}"#}}),
                json!({"type":"message_stop"}),
            ])
        } else {
            sse(&[
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"claude ok"}}),
                json!({"type":"message_stop"}),
            ])
        };
        (200, out, vec![])
    }));
    let _g = setup_connection("k263-t07", Service::Claude, fake.url(), "claude-sonnet-4-5", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    send_prompt(&mut s, "docx-text を確認して");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let names = |v: &Value| -> Vec<String> {
        v["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect()
    };
    let t1 = names(&reqs[0]);
    let t2 = names(&reqs[1]);
    assert_no_dups(&t2, "T07 turn2");
    assert!(!t1.iter().any(|n| n == "docx_insert_text"));
    for expected in tools::category_definitions("docx-text") {
        assert!(t2.iter().any(|n| n == &expected.name), "Claude Turn 2 missing {}", expected.name);
    }
    let docx_tool = reqs[1]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "docx_insert_text").unwrap();
    assert!(docx_tool.pointer("/input_schema/properties/document_id").is_some(), "Claude input_schema keeps optional document_id");
}

/// T08: Dynamic promotion on Bedrock (`toolConfig.tools[*].toolSpec.name`) AND Host (`HostRequest.tools`).
fn t08_bedrock_and_host_promotion() {
    // 1) Bedrock binary event stream over FakeAi::start_bytes (signed with temporary test AWS credentials)
    struct AwsEnvGuard {
        prev: Vec<(&'static str, Option<std::ffi::OsString>)>,
    }
    impl Drop for AwsEnvGuard {
        fn drop(&mut self) {
            for (k, v) in &self.prev {
                // SAFETY: scenario runner executes tests sequentially on main thread.
                unsafe {
                    match v {
                        Some(val) => std::env::set_var(k, val),
                        None => std::env::remove_var(k),
                    }
                }
            }
        }
    }
    let _aws_guard = {
        let keys = ["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN", "AWS_PROFILE"];
        let prev = keys.iter().map(|&k| (k, std::env::var_os(k))).collect();
        // SAFETY: scenario runner executes tests sequentially on main thread.
        unsafe {
            std::env::set_var("AWS_ACCESS_KEY_ID", "AKIDTESTK0263");
            std::env::set_var("AWS_SECRET_ACCESS_KEY", "SECRET-TEST-KEY-K0263");
            std::env::set_var("AWS_SESSION_TOKEN", "TOKEN-TEST-K0263");
            std::env::remove_var("AWS_PROFILE");
        }
        AwsEnvGuard { prev }
    };
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start_bytes(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, b"{}".to_vec(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body);
        let n = posts_c.lock().unwrap().len();
        let mut bytes = Vec::new();
        if n == 1 {
            bytes.extend_from_slice(&bedrock_frame("contentBlockStart", r#"{"contentBlockIndex":0,"start":{"toolUse":{"toolUseId":"br1","name":"app_list_category_tools"}}}"#));
            bytes.extend_from_slice(&bedrock_frame("contentBlockDelta", r#"{"contentBlockIndex":0,"delta":{"toolUse":{"input":"{\"category\":\"docx-text\"}"}}}"#));
            bytes.extend_from_slice(&bedrock_frame("messageStop", r#"{"stopReason":"tool_use"}"#));
        } else {
            bytes.extend_from_slice(&bedrock_frame("contentBlockDelta", r#"{"contentBlockIndex":0,"delta":{"text":"bedrock ok"}}"#));
            bytes.extend_from_slice(&bedrock_frame("messageStop", r#"{"stopReason":"end_turn"}"#));
        }
        (200, bytes, vec![])
    }));
    {
        let _g = setup_connection("k263-t08-br", Service::Bedrock, fake.url(), "anthropic.claude-test-v1:0", ApiFormat::Auto, ApplyMode::Auto);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        send_prompt(&mut s, "docx-text を確認して");
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.ai_chat.error().is_none()), "Bedrock err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));
    }
    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 2, "Bedrock expected 2 POSTs");
    let br_names = |v: &Value| -> Vec<String> {
        v.pointer("/toolConfig/tools").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.pointer("/toolSpec/name").and_then(Value::as_str).map(str::to_string)).collect()
    };
    let bt1 = br_names(&reqs[0]);
    let bt2 = br_names(&reqs[1]);
    assert_no_dups(&bt2, "T08 Bedrock turn2");
    assert!(!bt1.iter().any(|n| n == "docx_insert_text"));
    for expected in tools::category_definitions("docx-text") {
        assert!(bt2.iter().any(|n| n == &expected.name), "Bedrock Turn 2 missing {}", expected.name);
    }

    // 2) Host (`Via::Host` / `HostRequest.tools`)
    let host_reqs = Arc::new(Mutex::new(Vec::<Value>::new()));
    let host_reqs_c = host_reqs.clone();
    let mem = MemoryHost::new();
    mem.set_ai(
        AiStatus { enabled: true, label: Some("host".into()), destination: Some("works.example.jp".into()), max_chars: None },
        move |req| {
            let mut log = host_reqs_c.lock().unwrap();
            log.push(req.to_json());
            if log.len() == 1 {
                vec![
                    HostEvent::ToolCall { index: 0, id: Some("h1".into()), name: Some("app_list_category_tools".into()), args: r#"{"category":"docx-text"}"#.into() },
                    HostEvent::Done,
                ]
            } else {
                vec![HostEvent::Text("host ok".into()), HostEvent::Done]
            }
        },
    );
    let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
    host::install(Rc::new(mem), caps, HostOptions::default());
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, _, cx| e.host_refresh_ai(cx));
        for _ in 0..100 {
            if crate::shell::ai::host_ai::available() {
                break;
            }
            s.wait(15);
        }
        send_prompt(&mut s, "docx-text を確認して");
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.ai_chat.error().is_none()), "Host err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));
    }
    host::uninstall();
    let hlog = host_reqs.lock().unwrap();
    assert_eq!(hlog.len(), 2, "Host expected 2 requests");
    let h_names = |v: &Value| -> Vec<String> { v["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect() };
    let ht1 = h_names(&hlog[0]);
    let ht2 = h_names(&hlog[1]);
    assert_no_dups(&ht2, "T08 Host turn2");
    assert!(!ht1.iter().any(|n| n == "docx_insert_text"));
    for expected in tools::category_definitions("docx-text") {
        assert!(ht2.iter().any(|n| n == &expected.name), "Host Turn 2 missing {}", expected.name);
    }
}

/// T09: Cross-format creation from XLSX -> `app_add_document({"kind":"document"})` auto-promotes all `docx_*`
/// tools with optional `document_id` -> Turn 2 writes text & table into the new DOCX via `document_id`
/// and saves it -> original XLSX stays untouched.
fn t09_cross_format_add_document() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("t09");
    let sales = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "sales.xlsx");

    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let created_doc_id = Arc::new(Mutex::new(String::new()));
    let created_doc_id_c = created_doc_id.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body.clone());
        let fn_resps: Vec<&Value> = body["contents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("parts").and_then(Value::as_array))
            .flatten()
            .filter_map(|p| p.get("functionResponse"))
            .collect();
        let ev = match fn_resps.len() {
            0 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"c1","name":"app_add_document","args":{"kind":"docx"}},"thoughtSignature":"sigAdd"}]}}]}),
            1 => {
                let res: Value = serde_json::from_str(fn_resps[0].pointer("/response/result").and_then(Value::as_str).unwrap_or("{}")).unwrap_or_default();
                let new_id = res["document_id"].as_str().expect("app_add_document returns document_id").to_string();
                *created_doc_id_c.lock().unwrap() = new_id.clone();
                json!({"candidates":[{"content":{"role":"model","parts":[
                    {"functionCall":{"id":"c2","name":"docx_insert_text","args":{"document_id": new_id, "at": {"paragraph": 0, "offset": 0}, "text": "K0263 Cross-Format Report"}},"thoughtSignature":"sigText"},
                    {"functionCall":{"id":"c3","name":"docx_insert_table","args":{"document_id": new_id, "at": {"paragraph": 0, "offset": 0}, "rows": 2, "columns": 2, "cells": [["A", "B"], ["1", "2"]]}},"thoughtSignature":"sigTbl"}
                ]}}]})
            }
            3 => {
                let new_id = created_doc_id_c.lock().unwrap().clone();
                json!({"candidates":[{"content":{"role":"model","parts":[
                    {"functionCall":{"id":"c4","name":"docx_get_text","args":{"document_id": new_id}},"thoughtSignature":"sigReadText"},
                    {"functionCall":{"id":"c5","name":"docx_get_table","args":{"document_id": new_id, "table": 0}},"thoughtSignature":"sigReadTbl"}
                ]}}]})
            }
            _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"DOCX を作成して本文と表を書き込みました"}]}}]}),
        };
        (200, sse(&[ev]), vec![])
    }));

    let _g = setup_connection("k263-t09", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open(&sales.to_string_lossy());
    s.size(1200., 800.);
    send_prompt(&mut s, "docx で作って");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "T09 err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 4, "expected 4 Gemini POSTs");
    // Turn 2 must have docx_* tools promoted AND optional `document_id` in parameters.properties
    let t2_decls = reqs[1]["tools"].as_array().unwrap().iter().find_map(|t| t.get("functionDeclarations").and_then(Value::as_array)).unwrap();
    let t2_names: BTreeSet<&str> = t2_decls.iter().filter_map(|d| d["name"].as_str()).collect();
    assert!(t2_names.contains("docx_insert_text") && t2_names.contains("docx_insert_table"));
    let ins_decl = t2_decls.iter().find(|d| d["name"] == "docx_insert_text").unwrap();
    assert!(ins_decl.pointer("/parameters/properties/document_id").is_some(), "document_id must remain in properties");
    let req_fields: Vec<&str> = ins_decl.pointer("/parameters/required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    assert!(!req_fields.contains(&"document_id"), "document_id must be optional");

    // Verify Turn 4 request carries successful read-back results of the newly created DOCX's text and 2x2 table.
    let turn4_resps: Vec<String> = reqs[3]["contents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("parts").and_then(Value::as_array))
        .flatten()
        .filter_map(|p| p.pointer("/functionResponse/response/result").and_then(Value::as_str).map(str::to_string))
        .collect();
    assert!(turn4_resps.iter().any(|r| r.contains("K0263 Cross-Format Report")), "new DOCX text read-back missing: {turn4_resps:?}");
    assert!(turn4_resps.iter().any(|r| r.contains("\"A\"") && r.contains("\"B\"")), "new DOCX table read-back missing: {turn4_resps:?}");

    // Original XLSX (tab 0) must remain completely clean; new DOCX (tab 1) is dirty with edits.
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "original XLSX tab 0 must stay untouched");
    assert!(s.with(|e, _| e.tab_is_dirty_at(1)), "new DOCX tab 1 must hold the written edits");
}

/// T10: Cross-format `app_open_document` from DOCX opens PPTX & XLSX -> auto-promotes `pptx_*` and `xlsx_*`
/// into the next turn's `Target.tools` while active window remains DOCX, and edits via returned `document_id`.
fn t10_cross_format_open_document() {
    let dir = temp_dir("t10");
    let main_docx = copy_fixture(&dir, "test/editing/docx-report.docx", "main.docx");
    let target_pptx = copy_fixture(&dir, "test/editing/pptx-plan.pptx", "plan.pptx");
    let target_xlsx = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "sales.xlsx");
    let pptx_s = target_pptx.to_string_lossy().to_string();
    let xlsx_s = target_xlsx.to_string_lossy().to_string();

    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body.clone());
        let n = posts_c.lock().unwrap().len();
        let fn_resps: Vec<&Value> = body["contents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("parts").and_then(Value::as_array))
            .flatten()
            .filter_map(|p| p.get("functionResponse"))
            .collect();
        let ev = match n {
            1 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"o1","name":"app_open_document","args":{"path": pptx_s}},"thoughtSignature":"sigP"}]}}]}),
            2 => {
                let res: Value = serde_json::from_str(fn_resps[0].pointer("/response/result").and_then(Value::as_str).unwrap_or("{}")).unwrap_or_default();
                let pid = res["document_id"].as_str().expect("pptx document_id").to_string();
                json!({"candidates":[{"content":{"role":"model","parts":[
                    {"functionCall":{"id":"o2","name":"pptx_list_slides","args":{"document_id": pid}},"thoughtSignature":"sigP2"},
                    {"functionCall":{"id":"o3","name":"app_open_document","args":{"path": xlsx_s}},"thoughtSignature":"sigX"}
                ]}}]})
            }
            3 => {
                let res: Value = serde_json::from_str(fn_resps[2].pointer("/response/result").and_then(Value::as_str).unwrap_or("{}")).unwrap_or_default();
                let xid = res["document_id"].as_str().expect("xlsx document_id").to_string();
                json!({"candidates":[{"content":{"role":"model","parts":[
                    {"functionCall":{"id":"o4","name":"xlsx_set_cells","args":{"document_id": xid, "sheet": "月次売上", "range": "A1", "values": [["K0263-T10"]]}},"thoughtSignature":"sigX2"}
                ]}}]})
            }
            _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"T10 ok"}]}}]}),
        };
        (200, sse(&[ev]), vec![])
    }));

    let _g = setup_connection("k263-t10", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open(&main_docx.to_string_lossy());
    s.size(1200., 800.);
    send_prompt(&mut s, "pptx と xlsx を開いて操作して");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "T10 err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 4);
    let t1 = gemini_decl_names(&reqs[0]);
    let t2 = gemini_decl_names(&reqs[1]);
    let t3 = gemini_decl_names(&reqs[2]);
    assert!(!t1.iter().any(|n| n == "pptx_list_slides" || n == "xlsx_set_cells"));
    assert!(t2.iter().any(|n| n == "pptx_list_slides"), "Turn 2 auto-promoted pptx_*");
    assert!(t3.iter().any(|n| n == "xlsx_set_cells"), "Turn 3 auto-promoted xlsx_*");
    assert_no_dups(&t3, "T10 turn3");
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "active DOCX window stays untouched");
}

/// T11: Edge cases — duplicate category calls yield 0 duplicates, invalid category errors do not corrupt
/// existing tools, and `app-assistant` never promotes `NOT_FOR_THE_AI`.
fn t11_dedup_invalid_forbidden() {
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body);
        let n = posts_c.lock().unwrap().len();
        let ev = match n {
            1 => json!({"candidates":[{"content":{"role":"model","parts":[
                {"functionCall":{"id":"c1","name":"app_list_category_tools","args":{"category":"docx-text"}},"thoughtSignature":"s1"},
                {"functionCall":{"id":"c2","name":"app_list_category_tools","args":{"category":"docx-text"}},"thoughtSignature":"s2"},
                {"functionCall":{"id":"c3","name":"app_list_category_tools","args":{"category":"no-such-category"}},"thoughtSignature":"s3"},
                {"functionCall":{"id":"c4","name":"app_list_category_tools","args":{"category":"app-assistant"}},"thoughtSignature":"s4"}
            ]}}]}),
            _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"edge ok"}]}}]}),
        };
        (200, sse(&[ev]), vec![])
    }));
    let _g = setup_connection("k263-t11", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    send_prompt(&mut s, "端ケース");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()));

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let t2 = gemini_decl_names(&reqs[1]);
    assert_no_dups(&t2, "T11 turn2");
    assert!(t2.iter().any(|n| n == "xlsx_set_cells"), "initial tools preserved");
    assert!(t2.iter().any(|n| n == "docx_insert_text"), "valid category promoted");
    for forbidden in NOT_FOR_THE_AI {
        assert!(!t2.iter().any(|n| n == forbidden), "forbidden {forbidden} must never promote");
    }
}

/// T12: Promotion persists across next user turn (`shrink_exploration`), resets on `ai_new_session`,
/// and aligns/resets cleanly on manual switch to a different format tab.
fn t12_persist_reset_and_tab_switch() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        posts_c.lock().unwrap().push(body);
        let n = posts_c.lock().unwrap().len();
        let ev = if n == 1 {
            json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"c1","name":"app_list_category_tools","args":{"category":"pptx-slides"}},"thoughtSignature":"s1"}]}}]})
        } else {
            json!({"candidates":[{"content":{"role":"model","parts":[{"text":"ok"}]}}]})
        };
        (200, sse(&[ev]), vec![])
    }));
    let _g = setup_connection("k263-t12", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    // 1) First ask promotes pptx-slides
    send_prompt(&mut s, "pptx-slides を確認");
    wait_idle_or_proposal(&mut s, false);
    // 2) Second user ask (triggers shrink_exploration): promoted pptx-slides MUST still be declared
    send_prompt(&mut s, "続けて");
    wait_idle_or_proposal(&mut s, false);
    // 3) ai_new_session clears promoted tools
    s.update(|e, _, cx| e.ai_new_session(cx));
    send_prompt(&mut s, "新しい会話");
    wait_idle_or_proposal(&mut s, false);

    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 4);
    let after_shrink = gemini_decl_names(&reqs[2]);
    assert!(after_shrink.iter().any(|n| n == "pptx_list_slides"), "promotion must persist across shrink_exploration");
    let after_reset = gemini_decl_names(&reqs[3]);
    assert!(!after_reset.iter().any(|n| n == "pptx_list_slides"), "ai_new_session must reset promoted tools");

    // 4) Manual switch to a DOCX tab aligns initial tool set to DOCX and clears stale promotions
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.select_tab(1, w, cx);
    });
    s.settle();
    let docx_defs: BTreeSet<String> = s.with(|e, _| e.ai_tool_defs_for_scenarios().into_iter().map(|t| t.name).collect());
    assert!(docx_defs.contains("docx_insert_text") && !docx_defs.contains("xlsx_set_cells"));
}

/// T15: Initial edit tools (`xlsx_set_cells`, `xlsx_insert_chart`, `xlsx_insert_shape`) honor `ApplyMode::Auto`
/// (+ Ctrl+Z undo) and `ApplyMode::Ask` (proposal -> apply & reject), while `app_add_document` runs immediately
/// even in `ApplyMode::Ask`.
fn t15_apply_mode_auto_ask() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    // Part A: ApplyMode::Auto executes cell + chart + shape edits immediately, Undo reverts.
    {
        let step = Arc::new(Mutex::new(0usize));
        let step_c = step.clone();
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
            if r.method != "POST" {
                return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
            }
            let mut n = step_c.lock().unwrap();
            *n += 1;
            let ev = if *n == 1 {
                json!({"candidates":[{"content":{"role":"model","parts":[
                    {"functionCall":{"id":"e1","name":"xlsx_set_cells","args":{"sheet":"月次売上","range":"A1","values":[["T15-AUTO"]]}},"thoughtSignature":"s1"},
                    {"functionCall":{"id":"e2","name":"xlsx_insert_chart","args":{"sheet":"月次売上","kind":"column","data_range":"A1:C6","title":"T15 Chart"}},"thoughtSignature":"s2"},
                    {"functionCall":{"id":"e3","name":"xlsx_insert_shape","args":{"sheet":"月次売上","kind":"rect","frame":{"x":300,"y":40,"width":120,"height":60},"text":"T15 Box"}},"thoughtSignature":"s3"}
                ]}}]})
            } else {
                json!({"candidates":[{"content":{"role":"model","parts":[{"text":"auto done"}]}}]})
            };
            (200, sse(&[ev]), vec![])
        }));
        let _g = setup_connection("k263-t15-auto", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        send_prompt(&mut s, "表とグラフと図形を作って");
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.ai_chat.error().is_none()));
        assert!(s.with(|e, _| e.tab_is_dirty_at(0)));
        let wid = s.with(|e, _| e.tab(0).unwrap().document_id_string());
        let shapes_before = s.with_app({ let wid = wid.clone(); move |app| tools::call(app, &wid, "xlsx_list_shapes", &json!({"sheet":"月次売上"})) }).unwrap().to_string();
        assert!(shapes_before.contains("T15 Box"), "shape created: {shapes_before}");
        s.update(|e, w, cx| e.undo(&Undo, w, cx));
        s.settle();
        let shapes_after = s.with_app(move |app| tools::call(app, &wid, "xlsx_list_shapes", &json!({"sheet":"月次売上"}))).unwrap().to_string();
        assert!(!shapes_after.contains("T15 Box"), "Ctrl+Z reverted merged edit step: {shapes_after}");
    }

    // Part B: ApplyMode::Ask -> proposal shown for xlsx_set_cells (reject leaves clean; apply dirties),
    // while app_add_document runs immediately without proposal wait.
    {
        let step = Arc::new(Mutex::new(0usize));
        let step_c = step.clone();
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
            if r.method != "POST" {
                return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
            }
            let mut n = step_c.lock().unwrap();
            *n += 1;
            let ev = match *n {
                1 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"a1","name":"xlsx_set_cells","args":{"sheet":"月次売上","range":"A1","values":[["T15-REJECT"]]}},"thoughtSignature":"s1"}]}}]}),
                2 => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"rejected ok"}]}}]}),
                3 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"a2","name":"xlsx_set_cells","args":{"sheet":"月次売上","range":"A1","values":[["T15-APPLY"]]}},"thoughtSignature":"s2"}]}}]}),
                4 => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"applied ok"}]}}]}),
                5 => json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"a3","name":"app_add_document","args":{"kind":"docx"}},"thoughtSignature":"s3"}]}}]}),
                _ => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"doc added ok"}]}}]}),
            };
            (200, sse(&[ev]), vec![])
        }));
        let _g = setup_connection("k263-t15-ask", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Ask);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);

        // Reject path
        send_prompt(&mut s, "A1 を変更して 1");
        wait_idle_or_proposal(&mut s, true);
        assert!(s.with(|e, _| e.ai_chat.proposal().is_some()), "Ask mode shows proposal");
        s.update(|e, _, cx| e.ai_reject_proposal(cx));
        wait_idle_or_proposal(&mut s, false);
        assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "rejected proposal leaves sheet clean");

        // Apply path
        send_prompt(&mut s, "A1 を変更して 2");
        wait_idle_or_proposal(&mut s, true);
        assert!(s.with(|e, _| e.ai_chat.proposal().is_some()));
        s.update(|e, _, cx| e.ai_apply_proposal(cx));
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "applied proposal dirties sheet");

        // app_add_document immediate even in Ask mode
        let tabs_before = s.with(|e, _| e.tab_count());
        send_prompt(&mut s, "新しい文書を作って");
        wait_idle_or_proposal(&mut s, false);
        assert!(s.with(|e, _| e.ai_chat.proposal().is_none()), "app_add_document must NOT wait for proposal");
        assert_eq!(s.with(|e, _| e.tab_count()), tabs_before + 1, "new document tab created immediately");
    }
}

/// T16: K0262 (`thought: true` exclusion + strict `thoughtSignature` validation) combined with
/// K0263 dynamic promotion (`app_list_category_tools`) and edit tool execution (`xlsx_set_cells`).
fn t16_k0262_interop() {
    let posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let posts_c = posts.clone();
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models":[{"name":"models/gemini-4-neon","supportedGenerationMethods":["generateContent"]}]}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        // Strict K0262 check: every model turn with functionCall must carry thoughtSignature
        for turn in body["contents"].as_array().into_iter().flatten() {
            if turn["role"] == "model" {
                for p in turn["parts"].as_array().into_iter().flatten() {
                    if p.get("functionCall").is_some() && p.get("thoughtSignature").and_then(Value::as_str).unwrap_or("").is_empty() {
                        return (400, r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","message":"missing thought_signature"}}"#.into(), vec![]);
                    }
                }
            }
        }
        posts_c.lock().unwrap().push(body);
        let n = posts_c.lock().unwrap().len();
        let ev = if n == 1 {
            json!({"candidates":[{"content":{"role":"model","parts":[
                {"thought":true,"text":"SECRET_T16_THOUGHT","thoughtSignature":"sigTh16"},
                {"functionCall":{"id":"k1","name":"app_list_category_tools","args":{"category":"docx-text"}},"thoughtSignature":"sigCat16"},
                {"functionCall":{"id":"k2","name":"xlsx_set_cells","args":{"sheet":"月次売上","range":"A1","values":[["T16-OK"]]}},"thoughtSignature":"sigSet16"}
            ]}}]})
        } else {
            json!({"candidates":[{"content":{"role":"model","parts":[
                {"thought":true,"text":"SECRET_T16_THOUGHT_2"},
                {"text":"T16 完了"}
            ]}}]})
        };
        (200, sse(&[ev]), vec![])
    }));
    let _g = setup_connection("k263-t16", Service::Gemini, fake.url(), "gemini-4-neon", ApiFormat::Auto, ApplyMode::Auto);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    send_prompt(&mut s, "K0262+K0263 結合");
    wait_idle_or_proposal(&mut s, false);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "T16 err: {:?}", s.with(|e, _| e.ai_chat.error().cloned()));
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)));
    s.with(|e, _| {
        assert!(e.ai_chat.messages.iter().any(|m| m.role == Role::Assistant && m.text == "T16 完了"));
        for m in &e.ai_chat.messages {
            assert!(!m.text.contains("SECRET_T16_THOUGHT"));
            assert!(!m.text.contains("sigCat16"));
        }
    });
    let reqs = posts.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let t2 = gemini_decl_names(&reqs[1]);
    assert!(t2.iter().any(|n| n == "docx_insert_text"), "Turn 2 carries promoted tools alongside thoughtSignature");
}

/// T19: Safety invariants — omitted `document_id` edits ONLY active tab, `NOT_FOR_THE_AI` 3 tools
/// are rejected even on direct `tools::call`, and PDF / VSDX screens do not panic on `ai_tool_defs()`.
fn t19_omitted_doc_id_and_safety() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("t19");
    let f1 = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "s1.xlsx");
    let f2 = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "s2.xlsx");
    let mut s = Scenario::open(&f1.to_string_lossy());
    s.size(1200., 800.);
    s.update({
        let f2 = f2.clone();
        move |e, w, cx| e.open_path_in_new_tab(f2, None, w, cx)
    });
    s.settle();
    // Active tab is tab 1 (s2.xlsx); tab 0 (s1.xlsx) is inactive.
    let active_id = s.with(|e, _| e.tab(1).unwrap().document_id_string());
    let res = s.with_app({
        let active_id = active_id.clone();
        move |app| tools::call(app, &active_id, "xlsx_set_cells", &json!({"sheet": "月次売上", "range": "A1", "values": [["ACTIVE-ONLY"]]}))
    });
    assert!(res.is_ok(), "active tab edit succeeded: {res:?}");
    assert!(s.with(|e, _| e.tab_is_dirty_at(1)), "active tab 1 dirtied");
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "inactive tab 0 must remain untouched");

    // NOT_FOR_THE_AI 3 tools refused even on direct tools::call
    for forbidden in NOT_FOR_THE_AI {
        let err = s.with_app({
            let active_id = active_id.clone();
            move |app| tools::call(app, &active_id, forbidden, &json!({}))
        });
        assert!(err.is_err(), "{forbidden} must be refused on direct tools::call");
    }
    drop(s);

    // PDF and VSDX screens (`screen_of(kind) == None`) must never panic on `ai_tool_defs_for_scenarios()`.
    let mut s_pdf = Scenario::open("test/editing/docx-smartart-word-align.pdf");
    let pdf_defs = s_pdf.with(|e, _| e.ai_tool_defs_for_scenarios());
    assert!(pdf_defs.is_empty());
    drop(s_pdf);

    let mut s_vsdx = Scenario::open("test/editing/k0230/visio-authored-picture.vsdx");
    let vsdx_defs = s_vsdx.with(|e, _| e.ai_tool_defs_for_scenarios());
    assert!(vsdx_defs.is_empty());
}
