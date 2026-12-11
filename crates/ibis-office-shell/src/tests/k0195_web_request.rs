// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0195 (design `tasks/doc/test-design/K0195.md`; the numbers are that document's): with 「AIがWeb検索を使う」 on, a send asks the service for its own web search and the reading of a page (the
//! services' built-in tools), and with it off it does not; what the service says while it searches is not taken for a call of one of ibisOffice's tools. A fake service on this computer
//! (`FakeAi`) receives the requests; nothing leaves the machine. The real services are the request `tasks/doc/requests/K0195-real-check.md`.
//! - W1 to W4: the request of each service (Claude: `web_search` and `web_fetch`; OpenAI: `web_search`; Gemini: `google_search` and `url_context`; an OpenAI-compatible address: none), on and off;
//! - W5 to W8: the answers while the service searches (Claude's `server_tool_use` and its result, Claude's `pause_turn`, Gemini's grounding, OpenAI's `web_search_call`);
//! - W9: a search and a call of ibisOffice's tool in one answer: the one call, whole;
//! - S3: the words of the check box, and the note that the service may charge for a search (the commander's answer 3, 2026-12-08).
//!
//! The send's switch is `chat::Target::web_search` (section 3 of the design).
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::ai::chat::{self, ChatMsg, Item, Stream, Target, ToolCall};
use crate::ai::client::fake::{FakeAi, Recorded};
use crate::ai::connection::Service;
use crate::ai::tools::ToolDef;

fn demo_tools() -> Vec<ToolDef> {
    vec![ToolDef { name: "xlsx_get_cells".into(), description: "cells".into(), parameters: json!({"type": "object", "properties": {"sheet": {"type": "string"}}, "required": ["sheet"]}), edits: false }]
}

fn target(service: Service, url: &str, web_search: bool) -> Target {
    Target { service, base_url: url.to_string(), model: "m".into(), key: "sk-test-K0195".into(), tools: demo_tools(), guide: String::new(), region: String::new(), openai: Default::default(), host: None, web_search }
}

fn drain(stream: &Stream) -> (String, Vec<ToolCall>, Option<String>) {
    let (mut text, mut calls, mut error) = (String::new(), Vec::new(), None);
    while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
        match item {
            Item::Text(t) => text.push_str(&t),
            Item::Done(c) => {
                calls = c;
                break;
            }
            Item::Error(e) => {
                error = Some(format!("{e:?}"));
                break;
            }
        }
    }
    (text, calls, error)
}

fn fake(answer: impl Into<String>) -> FakeAi {
    let answer: String = answer.into();
    FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "POST" { (200, answer.clone(), vec![]) } else { (200, json!({ "data": [{ "id": "m" }] }).to_string(), vec![]) }))
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

/// The bodies of the questions the fake was sent (POST), as JSON.
fn bodies(fake: &FakeAi) -> Vec<Value> {
    fake.all().into_iter().filter(|r| r.method == "POST").map(|r| serde_json::from_str(&r.body).unwrap_or_default()).collect()
}

/// Send "調べて" to `t` and give back the request's body.
fn sent(service: Service, base: impl Fn(&FakeAi) -> String, answer: &str, web_search: bool) -> Value {
    let fake = fake(answer);
    let t = target(service, &base(&fake), web_search);
    let (_, _, error) = drain(&chat::start(&t, &[ChatMsg::user("https://example.com/k0195 を読んで、調べて")]).expect("the send starts"));
    assert!(error.is_none(), "{service:?}: {error:?}");
    bodies(&fake).into_iter().next().expect("a request")
}

fn tools_of(body: &Value) -> Vec<Value> {
    body["tools"].as_array().cloned().unwrap_or_default()
}

const CLAUDE_END: &str = "data: {\"type\":\"message_stop\"}\n\n";
const GEMINI_END: &str = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"x\"}]}}]}\n\n";
const CHAT_END: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]\n\n";

/// W1 (R5, R7): Claude: on, the tools have the service's `web_search` and `web_fetch` (their `type` the dated name, `web_search_…`, `web_fetch_…`) next to ibisOffice's own (with `input_schema`);
/// off, neither.
#[test]
fn k0195_w1_claude_asks_for_web_search_and_web_fetch() {
    let on = tools_of(&sent(Service::Claude, |f| f.url(), CLAUDE_END, true));
    let named = |tools: &[Value], name: &str, kind: &str| tools.iter().any(|t| t["name"] == name && t["type"].as_str().is_some_and(|k| k.starts_with(kind)));
    assert!(named(&on, "web_search", "web_search_"), "web_search: {on:?}");
    assert!(named(&on, "web_fetch", "web_fetch_"), "web_fetch (a URL the person gives is read): {on:?}");
    assert!(on.iter().any(|t| t["name"] == "xlsx_get_cells" && t["input_schema"].is_object()), "ibisOffice's tools are still there: {on:?}");
    let off = tools_of(&sent(Service::Claude, |f| f.url(), CLAUDE_END, false));
    assert!(off.iter().all(|t| t["name"] != "web_search" && t["name"] != "web_fetch" && t.get("type").is_none()), "off: only ibisOffice's tools: {off:?}");
}

/// W2 (R5, R7): Gemini: on, the tools have `google_search` and `url_context` (each an entry of its own) and the `functionDeclarations` of ibisOffice's tools; off, only the declarations.
#[test]
fn k0195_w2_gemini_asks_for_google_search_and_url_context() {
    let on = tools_of(&sent(Service::Gemini, |f| f.url(), GEMINI_END, true));
    assert!(on.iter().any(|t| t.get("google_search").is_some()), "google_search: {on:?}");
    assert!(on.iter().any(|t| t.get("url_context").is_some()), "url_context (a URL the person gives is read): {on:?}");
    assert!(on.iter().any(|t| t["functionDeclarations"][0]["name"] == "xlsx_get_cells"), "ibisOffice's tools are still there: {on:?}");
    let off = tools_of(&sent(Service::Gemini, |f| f.url(), GEMINI_END, false));
    assert!(off.iter().all(|t| t.get("google_search").is_none() && t.get("url_context").is_none() && t.get("googleSearch").is_none() && t.get("urlContext").is_none()), "off: {off:?}");
}

/// W3 (R5, R7): OpenAI: on, the request asks for the service's web search (Responses: a tool whose `type` is `web_search…`; Chat Completions: `web_search_options`), and ibisOffice's tools are
/// still there; off, neither. (OpenAI's web search also opens a page whose URL it is given: the real check, K0195-real-check.md.)
#[test]
fn k0195_w3_openai_asks_for_web_search() {
    let answer = "data: {\"type\":\"response.completed\",\"response\":{}}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]\n\n";
    let searches = |body: &Value| tools_of(body).iter().any(|t| t["type"].as_str().is_some_and(|k| k.starts_with("web_search"))) || body.get("web_search_options").is_some();
    let ours = |body: &Value| tools_of(body).iter().any(|t| t["name"] == "xlsx_get_cells" || t["function"]["name"] == "xlsx_get_cells");
    let on = sent(Service::OpenAi, |f| format!("{}/v1", f.url()), answer, true);
    assert!(searches(&on), "web search: {on}");
    assert!(ours(&on), "ibisOffice's tools are still there: {on}");
    let off = sent(Service::OpenAi, |f| format!("{}/v1", f.url()), answer, false);
    assert!(!searches(&off), "off: {off}");
    assert!(ours(&off));
}

/// W4 (R8): an OpenAI-compatible address (Ollama, LM Studio, …: what it can do is not known) is not asked for a built-in tool even when the box is on: the tools are ibisOffice's functions
/// only, and the send works as before.
#[test]
fn k0195_w4_a_compatible_address_gets_no_built_in_tool() {
    let body = sent(Service::Compat, |f| format!("{}/v1", f.url()), CHAT_END, true);
    let tools = tools_of(&body);
    assert!(!tools.is_empty() && tools.iter().all(|t| t["type"] == "function"), "functions only: {tools:?}");
    assert!(body.get("web_search_options").is_none(), "{body}");
}

/// W5 (R9): Claude searches (a `server_tool_use` block, its query in `input_json_delta`, a `web_search_tool_result` block), then answers in words: the words are read and no call of
/// ibisOffice's tools is made of the search (nothing nameless, nothing called `web_search`), and there is no error.
#[test]
fn k0195_w5_claudes_own_search_is_not_a_call_of_ibisoffices_tools() {
    let answer = sse(&[
        json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"srvtoolu_1","name":"web_search","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"query\":\"K0195\"}"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"web_search_tool_result","tool_use_id":"srvtoolu_1","content":[{"type":"web_search_result","url":"https://example.com/k0195","title":"K0195","encrypted_content":"abc"}]}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":"調べた結果です"}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
        json!({"type":"message_stop"}),
    ]);
    let fake = fake(answer);
    let (text, calls, error) = drain(&chat::start(&target(Service::Claude, &fake.url(), true), &[ChatMsg::user("調べて")]).unwrap());
    assert!(error.is_none(), "{error:?}");
    assert_eq!(text, "調べた結果です");
    assert!(calls.is_empty(), "the service's own search is not ibisOffice's to run: {calls:?}");
}

/// W6 (R9): Claude stops a long search with `stop_reason: pause_turn`: the send is not over; it is made again with what was said so far (the assistant's turn with the `server_tool_use` block),
/// and the words of the second answer come. The stream of `chat::start` ends (Done) only when the answer is complete.
#[test]
fn k0195_w6_claudes_pause_turn_is_continued() {
    let fake = FakeAi::start(Arc::new(|r: &Recorded| {
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let again = body["messages"].as_array().is_some_and(|m| m.iter().any(|t| t["role"] == "assistant" && t.to_string().contains("server_tool_use")));
        let events = if again {
            vec![
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"続きです"}}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
                json!({"type":"message_stop"}),
            ]
        } else {
            vec![
                json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"srvtoolu_2","name":"web_search","input":{}}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"query\":\"K0195\"}"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":"pause_turn"}}),
                json!({"type":"message_stop"}),
            ]
        };
        (200, sse(&events), vec![])
    }));
    let (text, calls, error) = drain(&chat::start(&target(Service::Claude, &fake.url(), true), &[ChatMsg::user("長く調べて")]).unwrap());
    assert!(error.is_none(), "{error:?}");
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(bodies(&fake).len(), 2, "asked again after pause_turn");
    assert!(text.contains("続きです"), "the words after the pause: {text:?}");
}

/// W7 (R9): Gemini answers with Google Search's grounding (`groundingMetadata`, the sources): the words are read, no call is made of it.
#[test]
fn k0195_w7_geminis_grounding_is_read_as_words() {
    let answer = sse(&[json!({"candidates":[{"content":{"role":"model","parts":[{"text":"検索した結果です"}]},"groundingMetadata":{"webSearchQueries":["K0195"],"groundingChunks":[{"web":{"uri":"https://example.com/k0195","title":"K0195"}}]},"urlContextMetadata":{"urlMetadata":[{"retrievedUrl":"https://example.com/k0195","urlRetrievalStatus":"URL_RETRIEVAL_STATUS_SUCCESS"}]}}]})]);
    let fake = fake(answer);
    let (text, calls, error) = drain(&chat::start(&target(Service::Gemini, &fake.url(), true), &[ChatMsg::user("調べて")]).unwrap());
    assert!(error.is_none(), "{error:?}");
    assert!(text.contains("検索した結果です"), "{text:?}");
    assert!(calls.is_empty(), "{calls:?}");
}

/// W8 (R9): OpenAI (Responses) searches (`web_search_call` items, added and done) and answers in words: the words are read, no call is made of the search.
#[test]
fn k0195_w8_openais_web_search_call_is_not_a_call_of_ibisoffices_tools() {
    let answer = sse(&[
        json!({"type":"response.output_item.added","output_index":0,"item":{"type":"web_search_call","id":"ws_1","status":"in_progress"}}),
        json!({"type":"response.web_search_call.searching","output_index":0,"item_id":"ws_1"}),
        json!({"type":"response.output_item.done","output_index":0,"item":{"type":"web_search_call","id":"ws_1","status":"completed","action":{"type":"search","query":"K0195"}}}),
        json!({"type":"response.output_item.added","output_index":1,"item":{"type":"message","id":"msg_1","role":"assistant","content":[]}}),
        json!({"type":"response.output_text.delta","output_index":1,"delta":"検索しました"}),
        json!({"type":"response.completed","response":{}}),
    ]);
    let fake = fake(answer);
    let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()), true);
    t.openai = chat::OpenAiOptions { responses: true, ..Default::default() };
    let (text, calls, error) = drain(&chat::start(&t, &[ChatMsg::user("調べて")]).unwrap());
    assert!(error.is_none(), "{error:?}");
    assert_eq!(text, "検索しました");
    assert!(calls.is_empty(), "{calls:?}");
}

/// W9 (R9, R10): Claude searches and then calls ibisOffice's tool in the same answer (the search at index 0 and 1, the call at index 2): the one call comes whole (its name, its id, its
/// arguments, none of the search's query mixed in).
#[test]
fn k0195_w9_a_search_and_a_call_in_one_answer_give_the_one_call() {
    let answer = sse(&[
        json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"srvtoolu_3","name":"web_search","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"query\":\"K0195\"}"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"web_search_tool_result","tool_use_id":"srvtoolu_3","content":[]}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_9","name":"xlsx_get_cells","input":{}}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"sheet\":"}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"\"S1\"}"}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
        json!({"type":"message_stop"}),
    ]);
    let fake = fake(answer);
    let (_, calls, error) = drain(&chat::start(&target(Service::Claude, &fake.url(), true), &[ChatMsg::user("調べて表に書いて")]).unwrap());
    assert!(error.is_none(), "{error:?}");
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!((calls[0].id.as_str(), calls[0].name.as_str()), ("toolu_9", "xlsx_get_cells"));
    let args: Value = serde_json::from_str(&calls[0].args).unwrap_or_else(|e| panic!("the arguments are whole JSON ({e}): {}", calls[0].args));
    assert_eq!(args, json!({"sheet": "S1"}));
}

/// S3 (R1, R11): the label is 「AIがWeb検索を使う」 in Japanese, under a key of the AI page (`shell.ai.…`) that the page uses, and the English table has the key too. The page also has one
/// sentence saying the AI service may charge for web search (a Japanese value with 「Web検索」 and 「料金」, under a `shell.ai.…` key the page uses, in English too).
#[test]
fn k0195_s3_the_label_is_the_users_words() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-base/i18n");
    let read = |lang: &str| std::fs::read_to_string(base.join(lang).join("shell.tsv")).unwrap();
    let ja = read("ja");
    let key = ja.lines().find_map(|l| l.split_once('\t').filter(|(_, v)| *v == "AIがWeb検索を使う").map(|(k, _)| k.to_string())).expect("「AIがWeb検索を使う」 is in the Japanese table");
    assert!(key.starts_with("shell.ai."), "{key}");
    let page = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai/settings_page.rs")).unwrap();
    assert!(page.contains(&format!("\"{key}\"")), "the AI page uses {key}");
    assert!(read("en").lines().any(|l| l.split_once('\t').is_some_and(|(k, v)| k == key && !v.trim().is_empty())), "English has {key}");
    let note = ja
        .lines()
        .find_map(|l| l.split_once('\t').filter(|(k, v)| k.starts_with("shell.ai.") && (v.contains("Web検索") || v.contains("Web 検索")) && v.contains("料金")).map(|(k, _)| k.to_string()))
        .expect("the note about the charge for web search is in the Japanese table");
    assert!(page.contains(&format!("\"{note}\"")), "the AI page uses {note}");
    assert!(read("en").lines().any(|l| l.split_once('\t').is_some_and(|(k, v)| k == note && !v.trim().is_empty())), "English has {note}");
}
