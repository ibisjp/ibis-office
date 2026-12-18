// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0250 (design `tasks/doc/test-design/K0250.md`): when Gemini sends both Built-in tools (`google_search`, `url_context`) and
//! Function calling (`functionDeclarations`) in the same request, `tool_config.include_server_side_tool_invocations` (or its camelCase
//! equivalent) must be enabled (`true`) so models like `gemini-4-neon` do not reject the request with HTTP 400 `INVALID_ARGUMENT`.
//! A local fake server (`FakeAi`) on `127.0.0.1` is used; nothing leaves the machine.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::ai::chat::{self, ChatMsg, Item, OpenAiOptions, Stream, Target, ToolCall};
use crate::ai::client::TestError;
use crate::ai::client::fake::{FakeAi, Recorded};
use crate::ai::connection::{self, Service};
use crate::ai::tools::ToolDef;

const GEMINI_400_MIXED_TOOLS: &str = r#"{"error":{"code":400,"message":"Please enable tool_config.include_server_side_tool_invocations to use Built-in tools with Function calling.","status":"INVALID_ARGUMENT"}}"#;

fn demo_tools() -> Vec<ToolDef> {
    vec![ToolDef {
        name: "xlsx_get_cells".into(),
        description: "Read cells from a sheet".into(),
        parameters: json!({
            "type": "object",
            "properties": {"sheet": {"type": "string"}},
            "required": ["sheet"]
        }),
        edits: false,
    }]
}

fn multi_screen_tools() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "docx_get_text".into(),
            description: "Read document text".into(),
            parameters: json!({"type": "object", "properties": {"from": {"type": "integer"}}}),
            edits: false,
        },
        ToolDef {
            name: "xlsx_get_cells".into(),
            description: "Read spreadsheet cells".into(),
            parameters: json!({"type": "object", "properties": {"sheet": {"type": "string"}}, "required": ["sheet"]}),
            edits: false,
        },
        ToolDef {
            name: "pptx_get_slide".into(),
            description: "Read presentation slide".into(),
            parameters: json!({"type": "object", "properties": {"index": {"type": "integer"}}, "required": ["index"]}),
            edits: false,
        },
    ]
}

fn target(service: Service, url: &str, model: &str, web_search: bool, tools: Vec<ToolDef>) -> Target {
    Target {
        service,
        base_url: url.to_string(),
        model: model.to_string(),
        key: "sk-test-K0250-SECRET".into(),
        tools,
        guide: String::new(),
        web_search,
        region: String::new(),
        openai: OpenAiOptions::default(),
        host: None,
    }
}

fn drain(stream: &Stream) -> (String, Vec<ToolCall>, Option<TestError>) {
    let (mut text, mut calls, mut error) = (String::new(), Vec::new(), None);
    while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
        match item {
            Item::Text(t) => text.push_str(&t),
            Item::Done(c) => {
                calls = c;
                break;
            }
            Item::Error(e) => {
                error = Some(e);
                break;
            }
        }
    }
    (text, calls, error)
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

fn post_requests(fake: &FakeAi) -> Vec<Recorded> {
    fake.all().into_iter().filter(|r| r.method == "POST").collect()
}

fn post_bodies(fake: &FakeAi) -> Vec<Value> {
    post_requests(fake).into_iter().map(|r| serde_json::from_str(&r.body).unwrap_or_default()).collect()
}

fn tools_of(body: &Value) -> Vec<Value> {
    body["tools"].as_array().cloned().unwrap_or_default()
}

fn has_gemini_builtin_tools(body: &Value) -> bool {
    tools_of(body).iter().any(|t| {
        t.get("google_search").is_some()
            || t.get("googleSearch").is_some()
            || t.get("url_context").is_some()
            || t.get("urlContext").is_some()
    })
}

fn has_gemini_function_declarations(body: &Value) -> bool {
    tools_of(body)
        .iter()
        .any(|t| t.get("functionDeclarations").is_some() || t.get("function_declarations").is_some())
}

/// Inspects `tool_config.include_server_side_tool_invocations` (or camelCase `toolConfig.includeServerSideToolInvocations`).
/// Accepts either protobuf JSON casing, rejects duplicate casings and non-boolean values.
fn server_side_tool_invocations_flag(body: &Value) -> Option<bool> {
    let has_snake_cfg = body.get("tool_config").is_some();
    let has_camel_cfg = body.get("toolConfig").is_some();
    assert!(!(has_snake_cfg && has_camel_cfg), "both tool_config and toolConfig were sent: {body}");
    let cfg = body.get("tool_config").or_else(|| body.get("toolConfig"))?;
    let has_snake_key = cfg.get("include_server_side_tool_invocations").is_some();
    let has_camel_key = cfg.get("includeServerSideToolInvocations").is_some();
    assert!(!(has_snake_key && has_camel_key), "both snake_case and camelCase flags were sent: {cfg}");
    let val = cfg
        .get("include_server_side_tool_invocations")
        .or_else(|| cfg.get("includeServerSideToolInvocations"))?;
    Some(val.as_bool().unwrap_or_else(|| panic!("include_server_side_tool_invocations must be a boolean, got {val}")))
}

/// Checks whether a Gemini request complies with the `gemini-4-neon` rule:
/// Built-in tools + Function calling requires `include_server_side_tool_invocations == true`.
fn gemini_request_valid_for_strict_model(body: &Value) -> bool {
    if has_gemini_builtin_tools(body) && has_gemini_function_declarations(body) {
        let cfg = body.get("tool_config").or_else(|| body.get("toolConfig"));
        let flag = cfg.and_then(|c| {
            c.get("include_server_side_tool_invocations")
                .or_else(|| c.get("includeServerSideToolInvocations"))
                .and_then(Value::as_bool)
        });
        flag == Some(true)
    } else {
        true
    }
}

/// A fake Gemini server enforcing the `gemini-4-neon` 400 validation rule before calling `on_ok`.
fn strict_gemini_fake(on_ok: impl Fn(&Recorded, &Value) -> (u16, String) + Send + Sync + 'static) -> FakeAi {
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({"models": []}).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        if !gemini_request_valid_for_strict_model(&body) {
            return (400, GEMINI_400_MIXED_TOOLS.to_string(), vec![]);
        }
        let (status, payload) = on_ok(r, &body);
        (status, payload, vec![])
    }))
}

fn gemini_text_sse(text: &str) -> String {
    sse(&[json!({"candidates": [{"content": {"role": "model", "parts": [{"text": text}]}}]})])
}

/// T1 (R1): Connecting to Gemini `gemini-4-neon` with web search ON (Built-in tools) and ibisOffice tools (Function calling)
/// enables `tool_config.include_server_side_tool_invocations: true` and succeeds without HTTP 400.
#[test]
fn k0250_t1_gemini_4_neon_builtin_and_function_calling_succeeds() {
    let _env = crate::test_env::settings_folder();
    let fake = strict_gemini_fake(|_, _| (200, gemini_text_sse("gemini-4-neon から応答しました")));
    let t = target(Service::Gemini, &fake.url(), "gemini-4-neon", true, demo_tools());
    let (text, calls, error) = drain(&chat::start(&t, &[ChatMsg::user("こんにちは")]).expect("send starts"));
    assert!(error.is_none(), "expected HTTP 200 on gemini-4-neon, got error: {error:?}");
    assert_eq!(text, "gemini-4-neon から応答しました");
    assert!(calls.is_empty(), "no client tool calls expected: {calls:?}");
    let bodies = post_bodies(&fake);
    assert_eq!(bodies.len(), 1);
    assert!(has_gemini_builtin_tools(&bodies[0]), "built-in tools must remain present: {}", bodies[0]);
    assert!(has_gemini_function_declarations(&bodies[0]), "functionDeclarations must remain present: {}", bodies[0]);
    assert_eq!(
        server_side_tool_invocations_flag(&bodies[0]),
        Some(true),
        "tool_config.include_server_side_tool_invocations must be true: {}",
        bodies[0]
    );
}

/// T2 (R1, R2): All four combinations of (`web_search` ON/OFF) x (`tools` non-empty/empty) on Gemini:
/// `include_server_side_tool_invocations: true` is sent when Built-in tools and Function calling are combined,
/// and omitted in the other three non-combined cases.
#[test]
fn k0250_t2_gemini_tool_config_only_when_combined() {
    let _env = crate::test_env::settings_folder();
    let send_case = |web_search: bool, tools: Vec<ToolDef>| -> Value {
        let fake = strict_gemini_fake(|_, _| (200, gemini_text_sse("ok")));
        let t = target(Service::Gemini, &fake.url(), "gemini-4-neon", web_search, tools);
        let (text, _, error) = drain(&chat::start(&t, &[ChatMsg::user("test")]).expect("send starts"));
        assert!(error.is_none() && text == "ok", "web_search={web_search}: {error:?}");
        post_bodies(&fake).into_iter().next().expect("one POST body")
    };

    // 1) Built-in tools + Function calling -> flag must be true.
    let both = send_case(true, demo_tools());
    assert!(has_gemini_builtin_tools(&both), "combined must include built-in tools: {both}");
    assert!(has_gemini_function_declarations(&both), "combined must include functionDeclarations: {both}");
    assert_eq!(server_side_tool_invocations_flag(&both), Some(true), "combined must enable flag: {both}");

    // 2) Function calling only (web_search = false, tools non-empty) -> no built-in tools, no flag.
    let fn_only = send_case(false, demo_tools());
    assert!(!has_gemini_builtin_tools(&fn_only), "web_search=false must omit built-in tools: {fn_only}");
    assert!(has_gemini_function_declarations(&fn_only), "functionDeclarations must remain: {fn_only}");
    assert_eq!(server_side_tool_invocations_flag(&fn_only), None, "fn-only must not set include_server_side_tool_invocations: {fn_only}");

    // 3) Built-in tools only (web_search = true, tools empty) -> no functionDeclarations, no flag.
    let web_only = send_case(true, Vec::new());
    assert!(has_gemini_builtin_tools(&web_only), "web-only must include built-in tools: {web_only}");
    assert!(!has_gemini_function_declarations(&web_only), "web-only must omit functionDeclarations: {web_only}");
    assert_eq!(server_side_tool_invocations_flag(&web_only), None, "web-only must not set include_server_side_tool_invocations: {web_only}");

    // 4) Neither (web_search = false, tools empty) -> no tools, no tool_config.
    let neither = send_case(false, Vec::new());
    assert!(neither.get("tools").is_none(), "neither must omit tools: {neither}");
    assert!(neither.get("tool_config").is_none() && neither.get("toolConfig").is_none(), "neither must omit tool_config: {neither}");
}

/// T3 (R1, R3): Multi-turn Function calling round-trip with web search ON on `gemini-4-neon`:
/// both the initial request and the `functionResponse` follow-up carry `include_server_side_tool_invocations: true`.
#[test]
fn k0250_t3_gemini_multi_turn_tool_round_trip_with_web_search() {
    let _env = crate::test_env::settings_folder();
    let fake = strict_gemini_fake(|_, body| {
        let has_fn_response = body["contents"]
            .as_array()
            .is_some_and(|turns| turns.iter().any(|turn| turn.to_string().contains("functionResponse")));
        if has_fn_response {
            (200, gemini_text_sse("Sheet1 の集計は 42 です"))
        } else {
            let call_evt = json!({
                "candidates": [{
                    "content": {
                        "role": "model",
                        "parts": [{"functionCall": {"name": "xlsx_get_cells", "args": {"sheet": "Sheet1"}}}]
                    }
                }]
            });
            (200, sse(&[call_evt]))
        }
    });
    let t = target(Service::Gemini, &fake.url(), "gemini-4-neon", true, demo_tools());

    // Turn 1: user asks -> model calls xlsx_get_cells.
    let (_, calls, error) = drain(&chat::start(&t, &[ChatMsg::user("Sheet1 を調べて")]).expect("turn 1 starts"));
    assert!(error.is_none(), "turn 1 failed: {error:?}");
    assert_eq!(calls.len(), 1, "expected 1 tool call: {calls:?}");
    assert_eq!(calls[0].name, "xlsx_get_cells");
    let args: Value = serde_json::from_str(&calls[0].args).expect("valid JSON args");
    assert_eq!(args["sheet"], "Sheet1");

    // Turn 2: send functionResponse -> model returns final text.
    let history = vec![
        ChatMsg::user("Sheet1 を調べて"),
        ChatMsg::assistant_calls("", calls.clone()),
        ChatMsg::tool_result(&calls[0], r#"{"sum":42}"#),
    ];
    let (text, calls2, error2) = drain(&chat::start(&t, &history).expect("turn 2 starts"));
    assert!(error2.is_none(), "turn 2 failed: {error2:?}");
    assert!(calls2.is_empty(), "turn 2 should finish without further calls: {calls2:?}");
    assert_eq!(text, "Sheet1 の集計は 42 です");

    let bodies = post_bodies(&fake);
    assert_eq!(bodies.len(), 2, "expected 2 POST requests");
    for (idx, body) in bodies.iter().enumerate() {
        assert_eq!(
            server_side_tool_invocations_flag(body),
            Some(true),
            "turn {} must enable include_server_side_tool_invocations: {body}",
            idx + 1
        );
    }
    let turns = bodies[1]["contents"].as_array().expect("contents array");
    assert!(turns[1]["parts"][0].get("functionCall").is_some(), "turn 2 keeps model functionCall");
    assert_eq!(turns[2]["parts"][0]["functionResponse"]["name"], "xlsx_get_cells");
}

/// T4 (R1, R4): When `include_server_side_tool_invocations: true` is enabled and Gemini responds with server-side tool invocation
/// and response parts (`toolCall`, `toolResponse`, `executableCode`, `codeExecutionResult`, `groundingMetadata`, `urlContextMetadata`),
/// text is streamed intact and server-side tool parts are never mistaken for client-side `functionCall` invocations.
#[test]
fn k0250_t4_gemini_server_side_tool_invocation_response_parts() {
    let _env = crate::test_env::settings_folder();

    // Case A: Server-side search/code parts interleaved with multi-chunk text, NO client functionCall.
    let answer_text_only = sse(&[
        json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {"toolCall": {"id": "srv_1", "toolType": "GOOGLE_SEARCH_WEB", "args": {"queries": ["ibisOffice K0250"]}}},
                        {"toolResponse": {"id": "srv_1", "toolType": "GOOGLE_SEARCH_WEB", "response": {"results": [{"url": "https://example.com"}]}}}
                    ]
                }
            }]
        }),
        json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {"executableCode": {"language": "PYTHON", "code": "print(1+1)"}},
                        {"codeExecutionResult": {"outcome": "OUTCOME_OK", "output": "2\n"}},
                        {"text": "検索結果の要約: "}
                    ]
                },
                "groundingMetadata": {"webSearchQueries": ["ibisOffice K0250"]},
                "urlContextMetadata": {"urlMetadata": [{"retrievedUrl": "https://example.com", "urlRetrievalStatus": "URL_RETRIEVAL_STATUS_SUCCESS"}]}
            }]
        }),
        json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [{"text": "正常に取得できました。"}]
                }
            }]
        }),
    ]);
    let fake_a = strict_gemini_fake(move |_, _| (200, answer_text_only.clone()));
    let t_a = target(Service::Gemini, &fake_a.url(), "gemini-4-neon", true, demo_tools());
    let (text_a, calls_a, err_a) = drain(&chat::start(&t_a, &[ChatMsg::user("最新情報を調べて")]).expect("starts"));
    assert!(err_a.is_none(), "Case A error: {err_a:?}");
    assert_eq!(text_a, "検索結果の要約: 正常に取得できました。");
    assert!(calls_a.is_empty(), "server-side toolCall/toolResponse must not become client ToolCall: {calls_a:?}");

    // Case B: Server-side toolCall + toolResponse followed by a client-side functionCall in the same answer.
    let answer_with_client_call = sse(&[
        json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {"toolCall": {"id": "srv_2", "toolType": "URL_CONTEXT", "args": {"url": "https://example.com"}}},
                        {"toolResponse": {"id": "srv_2", "toolType": "URL_CONTEXT", "response": {"status": "OK"}}},
                        {"text": "表を確認します。"}
                    ]
                }
            }]
        }),
        json!({
            "candidates": [{
                "content": {
                    "role": "model",
                    "parts": [
                        {"functionCall": {"name": "xlsx_get_cells", "args": {"sheet": "Summary"}}}
                    ]
                }
            }]
        }),
    ]);
    let fake_b = strict_gemini_fake(move |_, _| (200, answer_with_client_call.clone()));
    let t_b = target(Service::Gemini, &fake_b.url(), "gemini-4-neon", true, demo_tools());
    let (text_b, calls_b, err_b) = drain(&chat::start(&t_b, &[ChatMsg::user("調べて表を確認して")]).expect("starts"));
    assert!(err_b.is_none(), "Case B error: {err_b:?}");
    assert_eq!(text_b, "表を確認します。");
    assert_eq!(calls_b.len(), 1, "only client functionCall must be emitted: {calls_b:?}");
    assert_eq!(calls_b[0].name, "xlsx_get_cells");
    assert!(!calls_b[0].id.is_empty(), "client call id must be populated");
    let args_b: Value = serde_json::from_str(&calls_b[0].args).expect("valid args JSON");
    assert_eq!(args_b, json!({"sheet": "Summary"}));
}

/// T5 (R1, R5): Edge cases:
/// - Multiple tool declarations (docx/xlsx/pptx) combined with web search keep all declarations and enable the flag once.
/// - Works across Gemini model names (`gemini-4-neon`, `gemini-3.8-flash`, `gemini-flash-latest`), not hardcoded to one model.
/// - Another unrelated HTTP 400 (echoing the API key) is reported once without hanging or leaking the key.
#[test]
fn k0250_t5_gemini_multiple_tools_models_and_other_400() {
    let _env = crate::test_env::settings_folder();

    // Multiple tools + multiple model names.
    for model in ["gemini-4-neon", "gemini-3.8-flash", "gemini-flash-latest"] {
        let fake = strict_gemini_fake(|_, _| (200, gemini_text_sse("ok")));
        let t = target(Service::Gemini, &fake.url(), model, true, multi_screen_tools());
        let (text, _, error) = drain(&chat::start(&t, &[ChatMsg::user("確認")]).expect("starts"));
        assert!(error.is_none() && text == "ok", "model={model}: {error:?}");
        let body = post_bodies(&fake).into_iter().next().expect("POST body");
        assert_eq!(server_side_tool_invocations_flag(&body), Some(true), "model={model}: flag must be true: {body}");
        let decls = tools_of(&body)
            .into_iter()
            .find_map(|entry| entry.get("functionDeclarations").or_else(|| entry.get("function_declarations")).cloned())
            .and_then(|v| v.as_array().cloned())
            .expect("functionDeclarations array");
        let names: Vec<&str> = decls.iter().filter_map(|d| d["name"].as_str()).collect();
        assert_eq!(names, ["docx_get_text", "xlsx_get_cells", "pptx_get_slide"], "model={model}: all tools preserved");
    }

    // Unrelated HTTP 400 echoing the secret key: fails once, names model + 400, redacts key.
    let bad_400 = r#"{"error":{"code":400,"message":"Invalid argument for key sk-test-K0250-SECRET","status":"INVALID_ARGUMENT"}}"#;
    let fake_err = strict_gemini_fake(move |_, _| (400, bad_400.to_string()));
    let t_err = target(Service::Gemini, &fake_err.url(), "gemini-4-neon", true, demo_tools());
    let (_, _, error) = drain(&chat::start(&t_err, &[ChatMsg::user("bad")]).expect("starts"));
    let error = error.expect("unrelated 400 must surface as Item::Error");
    assert_eq!(post_requests(&fake_err).len(), 1, "must not retry an unrelated 400");
    assert!(error.detail.starts_with("gemini-4-neon: HTTP 400"), "model and status in detail: {}", error.detail);
    assert!(!error.detail.contains("sk-test-K0250-SECRET"), "API key must be redacted: {}", error.detail);
}

/// T6 (R1, R6): Untouched state stays untouched:
/// - Gemini mixed request keeps `x-goog-api-key` header (key never in URL), `system_instruction`, `contents`, and enables the flag.
/// - Non-Gemini providers (`OpenAi` Responses & Chat Completions, `Claude`, `Compat`) never receive `tool_config`, `toolConfig`,
///   `include_server_side_tool_invocations`, or `includeServerSideToolInvocations`, and keep their auth/beta headers.
/// - Default `web_search_enabled()` remains `true`.
#[test]
fn k0250_t6_untouched_providers_headers_and_defaults() {
    let _env = crate::test_env::settings_folder();
    assert!(connection::web_search_enabled(), "default app.ai.web-search must remain true");

    // Gemini: auth header, URL, system_instruction, contents, and K0250 flag intact.
    let gemini_fake = strict_gemini_fake(|_, _| (200, gemini_text_sse("ok")));
    let gemini_target = target(Service::Gemini, &gemini_fake.url(), "gemini-4-neon", true, demo_tools());
    let (_, _, err) = drain(&chat::start(&gemini_target, &[ChatMsg::user("check")]).expect("starts"));
    assert!(err.is_none(), "Gemini failed: {err:?}");
    let gemini_req = post_requests(&gemini_fake).into_iter().next().expect("Gemini POST");
    assert!(gemini_req.path.starts_with("/v1beta/models/gemini-4-neon:streamGenerateContent"), "path: {}", gemini_req.path);
    assert!(!gemini_req.path.contains("key=") && !gemini_req.path.contains("sk-test-K0250-SECRET"), "key must not be in URL");
    assert!(
        gemini_req.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-goog-api-key") && v == "sk-test-K0250-SECRET"),
        "x-goog-api-key header must stay intact"
    );
    let gemini_body: Value = serde_json::from_str(&gemini_req.body).expect("JSON");
    assert!(gemini_body["system_instruction"]["parts"][0]["text"].is_string(), "system_instruction intact");
    assert_eq!(gemini_body["contents"][0]["parts"][0]["text"], "check", "contents intact");
    assert_eq!(server_side_tool_invocations_flag(&gemini_body), Some(true), "K0250 flag must be enabled");

    // Non-Gemini HTTP providers must never receive Gemini's tool_config / include_server_side_tool_invocations.
    let assert_no_gemini_flag = |label: &str, body_str: &str| {
        let body: Value = serde_json::from_str(body_str).expect("JSON");
        assert!(body.get("tool_config").is_none(), "{label}: unexpected tool_config: {body}");
        assert!(body.get("toolConfig").is_none(), "{label}: unexpected toolConfig: {body}");
        assert!(
            !body_str.contains("include_server_side_tool_invocations") && !body_str.contains("includeServerSideToolInvocations"),
            "{label}: unexpected Gemini flag leaked: {body_str}"
        );
    };

    // OpenAI (web_search = true -> Responses API)
    let openai_resp_answer = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\ndata: {\"type\":\"response.completed\",\"response\":{}}\n\n";
    let openai_fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, openai_resp_answer.to_string(), vec![])));
    let openai_t = target(Service::OpenAi, &format!("{}/v1", openai_fake.url()), "gpt-6.2-astra", true, demo_tools());
    let (_, _, err) = drain(&chat::start(&openai_t, &[ChatMsg::user("check")]).expect("starts"));
    assert!(err.is_none(), "OpenAI Responses failed: {err:?}");
    let openai_req = post_requests(&openai_fake).into_iter().next().expect("OpenAI POST");
    assert_eq!(openai_req.path, "/v1/responses");
    assert!(openai_req.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer sk-test-K0250-SECRET"));
    assert_no_gemini_flag("OpenAI(Responses)", &openai_req.body);

    // OpenAI (web_search = false -> Chat Completions)
    let chat_ok = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
    let openai_cc_fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, chat_ok.to_string(), vec![])));
    let openai_cc_t = target(Service::OpenAi, &format!("{}/v1", openai_cc_fake.url()), "gpt-6.2-astra", false, demo_tools());
    let (_, _, err) = drain(&chat::start(&openai_cc_t, &[ChatMsg::user("check")]).expect("starts"));
    assert!(err.is_none(), "OpenAI Chat Completions failed: {err:?}");
    let openai_cc_req = post_requests(&openai_cc_fake).into_iter().next().expect("OpenAI CC POST");
    assert_eq!(openai_cc_req.path, "/v1/chat/completions");
    assert_no_gemini_flag("OpenAI(ChatCompletions)", &openai_cc_req.body);

    // Claude (web_search = true)
    let claude_ok = "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n";
    let claude_fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, claude_ok.to_string(), vec![])));
    let claude_t = target(Service::Claude, &claude_fake.url(), "claude-sonnet-5-5", true, demo_tools());
    let (_, _, err) = drain(&chat::start(&claude_t, &[ChatMsg::user("check")]).expect("starts"));
    assert!(err.is_none(), "Claude failed: {err:?}");
    let claude_req = post_requests(&claude_fake).into_iter().next().expect("Claude POST");
    assert_eq!(claude_req.path, "/v1/messages");
    assert!(claude_req.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-api-key") && v == "sk-test-K0250-SECRET"));
    assert!(claude_req.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("anthropic-beta") && v.contains("web-fetch")));
    assert_no_gemini_flag("Claude", &claude_req.body);

    // OpenAI-compatible (web_search = true)
    let compat_fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, chat_ok.to_string(), vec![])));
    let compat_t = target(Service::Compat, &format!("{}/v1", compat_fake.url()), "local-model", true, demo_tools());
    let (_, _, err) = drain(&chat::start(&compat_t, &[ChatMsg::user("check")]).expect("starts"));
    assert!(err.is_none(), "Compat failed: {err:?}");
    let compat_req = post_requests(&compat_fake).into_iter().next().expect("Compat POST");
    assert_eq!(compat_req.path, "/v1/chat/completions");
    assert_no_gemini_flag("Compat", &compat_req.body);
}
