// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0262 T23 (`tasks/doc/test-design/K0262-gemini-thought-signature.md`):
//! Full AI panel UI roundtrip (`ai_send` -> `ai_poll` -> `ai_run_round` -> `ai_apply_proposal` -> `ai_start`)
//! against a strict Gemini FakeAi that rejects any missing `thoughtSignature` with HTTP 400,
//! verifying both `ApplyMode::Auto` and `ApplyMode::Ask`, `thought: true` exclusion from chat bubbles,
//! server-side tool part preservation, and spreadsheet edit application.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::shell::ai::chat::Role;
use crate::shell::ai::client::fake::{FakeAi, Recorded};
use crate::shell::ai::connection::{self, ApplyMode, Connection, Service, Status};
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0262_t23_chat_ui_roundtrip_preserves_signature_and_hides_thought", k0262_t23_chat_ui_roundtrip)]
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|ev| format!("data: {ev}\n\n")).collect()
}

/// Validates that every `model` turn in Gemini `contents` containing a `functionCall`
/// carries a non-empty `thoughtSignature` on at least its first `functionCall` part.
fn check_strict_gemini_signatures(body: &Value) -> Result<(), (u16, String)> {
    let contents = body.get("contents").and_then(Value::as_array).ok_or((400, "missing contents".into()))?;
    for (i, turn) in contents.iter().enumerate() {
        if turn.get("role").and_then(Value::as_str) != Some("model") {
            continue;
        }
        let parts = turn.get("parts").and_then(Value::as_array).ok_or((400, format!("model[{i}] missing parts")))?;
        let mut first_fc = true;
        for part in parts {
            if part.get("functionCall").is_some() {
                if first_fc {
                    let sig = part.get("thoughtSignature").and_then(Value::as_str).unwrap_or("");
                    if sig.is_empty() {
                        return Err((
                            400,
                            r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","message":"Function call is missing a thought_signature in functionCall parts."}}"#
                                .into(),
                        ));
                    }
                    first_fc = false;
                }
            }
        }
    }
    Ok(())
}

struct FixedUrlGuard;
impl Drop for FixedUrlGuard {
    fn drop(&mut self) {
        connection::set_fixed_url_override_for_scenarios(None);
    }
}

fn run_panel_roundtrip(mode: ApplyMode, marker_value: &str) {
    let marker = marker_value.to_string();
    let seen_posts = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen_posts_c = seen_posts.clone();

    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            let models = json!({"models": [{"name": "models/gemini-4-neon", "supportedGenerationMethods": ["generateContent"]}]});
            return (200, models.to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        if let Err((code, msg)) = check_strict_gemini_signatures(&body) {
            return (code, msg, vec![]);
        }
        seen_posts_c.lock().unwrap().push(body.clone());

        let contents = body["contents"].as_array().cloned().unwrap_or_default();
        let fn_responses: Vec<&Value> = contents
            .iter()
            .filter_map(|c| c.get("parts").and_then(Value::as_array))
            .flatten()
            .filter_map(|p| p.get("functionResponse"))
            .collect();

        match fn_responses.len() {
            0 => {
                // Round 1: thought + server-side Google Search toolCall/toolResponse + signed functionCall(xlsx_list_sheets).
                let ev = json!({
                    "candidates": [{"content": {"role": "model", "parts": [
                        {"thought": true, "text": "INTERNAL_THOUGHT_ROUND1_SECRET", "thoughtSignature": "sigT23Thought1"},
                        {"toolCall": {"id": "gs-1", "toolType": "GOOGLE_SEARCH_WEB", "args": {"queries": ["ibisOffice"]}}, "thoughtSignature": "sigT23Search1"},
                        {"toolResponse": {"id": "gs-1", "toolType": "GOOGLE_SEARCH_WEB", "response": {"results": []}}},
                        {"functionCall": {"id": "fc-t23-1", "name": "xlsx_list_sheets", "args": {}}, "thoughtSignature": "sigT23ListSheets"}
                    ]}}]
                });
                (200, sse(&[ev]), vec![])
            }
            1 => {
                // Round 2: inspect first sheet from tool response, emit thought + signed functionCall(xlsx_set_cells).
                let result_str = fn_responses[0].pointer("/response/result").and_then(Value::as_str).unwrap_or("{}");
                let first_sheet = serde_json::from_str::<Value>(result_str)
                    .ok()
                    .and_then(|v| v["sheets"][0]["name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "Sheet1".to_string());
                let ev = json!({
                    "candidates": [{"content": {"role": "model", "parts": [
                        {"thought": true, "text": "INTERNAL_THOUGHT_ROUND2_SECRET"},
                        {"functionCall": {"id": "fc-t23-2", "name": "xlsx_set_cells", "args": {"sheet": first_sheet, "range": "A1", "values": [[marker]]}}, "thoughtSignature": "sigT23SetCells"}
                    ]}}]
                });
                (200, sse(&[ev]), vec![])
            }
            _ => {
                // Round 3: thought + visible final answer.
                let ev = json!({
                    "candidates": [{"content": {"role": "model", "parts": [
                        {"thought": true, "text": "INTERNAL_THOUGHT_ROUND3_SECRET"},
                        {"text": "セル A1 を更新しました"}
                    ]}}]
                });
                (200, sse(&[ev]), vec![])
            }
        }
    }));

    connection::replace_vault_for_scenarios();
    connection::set_fixed_url_override_for_scenarios(Some(fake.url()));
    let _url_guard = FixedUrlGuard;
    let conn_id = format!("k262-t23-{:?}", mode);
    connection::save(&Connection {
        id: conn_id.clone(),
        name: conn_id.clone(),
        service: Service::Gemini,
        base_url: fake.url(),
        env: None,
        status: Status::Connected,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::save_key(&conn_id, "sk-test-K0262-T23-KEY");
    connection::set_last_model(&conn_id, "gemini-4-neon");
    connection::select(&conn_id);
    connection::set_web_search_enabled(true);
    connection::set_apply_mode(mode);

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.toggle_ai_panel(w, cx);
    });
    s.settle();
    s.update(|e, w, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value("A1 を更新して", w, cx));
        }
        e.ai_send(w, cx);
    });

    if mode == ApplyMode::Ask {
        // Wait for proposal card, then click Apply.
        for _ in 0..300 {
            if s.with(|e, _| e.ai_chat.proposal().is_some() || e.ai_chat.error().is_some()) {
                break;
            }
            s.wait(30);
            s.settle();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            s.with(|e, _| e.ai_chat.error().is_none()),
            "Ask mode before proposal had error: {:?}",
            s.with(|e, _| e.ai_chat.error().cloned())
        );
        assert!(s.with(|e, _| e.ai_chat.proposal().is_some()), "Ask mode must show proposal for xlsx_set_cells");
        s.update(|e, _, cx| e.ai_apply_proposal(cx));
    }

    // Wait for completion.
    for _ in 0..300 {
        let done = s.with(|e, _| {
            !e.ai_chat.is_busy()
                && e.ai_chat.proposal().is_none()
                && (e.ai_chat.error().is_some()
                    || e.ai_chat.messages.iter().any(|m| m.role == Role::Assistant && m.text.contains("セル A1 を更新しました")))
        });
        if done {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    assert!(
        s.with(|e, _| e.ai_chat.error().is_none()),
        "mode={mode:?} must finish without HTTP 400 or other error, got: {:?}",
        s.with(|e, _| e.ai_chat.error().cloned())
    );
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "mode={mode:?} must apply spreadsheet edit to tab 0");

    // Verify final visible text and ZERO leakage of `thought: true` or `thoughtSignature` into chat messages.
    s.with(|e, _| {
        assert!(
            e.ai_chat.messages.iter().any(|m| m.role == Role::Assistant && m.text == "セル A1 を更新しました"),
            "final assistant message missing: {:?}",
            e.ai_chat.messages.iter().map(|m| (&m.role, &m.text)).collect::<Vec<_>>()
        );
        for msg in &e.ai_chat.messages {
            assert!(!msg.text.contains("INTERNAL_THOUGHT_"), "thought:true leaked into ChatMsg.text: {:?}", msg.text);
            assert!(!msg.text.contains("sigT23"), "thoughtSignature leaked into ChatMsg.text: {:?}", msg.text);
        }
    });

    // Verify all 3 POST requests reached FakeAi with intact signatures, server-side tool parts, and functionCall/Response ids.
    let posts = seen_posts.lock().unwrap();
    assert_eq!(posts.len(), 3, "mode={mode:?} must complete 3 Gemini POST rounds, got {}", posts.len());
    let round3 = &posts[2];
    let model1_parts = round3["contents"][1]["parts"].as_array().expect("round3 model1 parts");
    assert!(model1_parts.iter().any(|p| p.get("toolCall").is_some()), "server-side toolCall preserved in round 3");
    assert!(model1_parts.iter().any(|p| p.get("toolResponse").is_some()), "server-side toolResponse preserved in round 3");
    let fc1 = model1_parts.iter().find(|p| p.get("functionCall").is_some()).expect("fc1");
    assert_eq!(fc1["thoughtSignature"], "sigT23ListSheets");
    assert_eq!(fc1["functionCall"]["id"], "fc-t23-1");
    assert_eq!(round3["contents"][2]["parts"][0]["functionResponse"]["id"], "fc-t23-1");

    let model2_parts = round3["contents"][3]["parts"].as_array().expect("round3 model2 parts");
    let fc2 = model2_parts.iter().find(|p| p.get("functionCall").is_some()).expect("fc2");
    assert_eq!(fc2["thoughtSignature"], "sigT23SetCells");
    assert_eq!(fc2["functionCall"]["id"], "fc-t23-2");
    assert_eq!(round3["contents"][4]["parts"][0]["functionResponse"]["id"], "fc-t23-2");
}

fn k0262_t23_chat_ui_roundtrip() {
    run_panel_roundtrip(ApplyMode::Auto, "K0262-T23-AUTO");
    run_panel_roundtrip(ApplyMode::Ask, "K0262-T23-ASK");
}
