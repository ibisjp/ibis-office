// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0248 (design `tasks/doc/test-design/K0248.md`): configurable per-turn AI tool-calling round limit
//! ("1回のターンで呼ぶツールの上限") on the Settings > AI page right after "1回の送信の文字数の上限".
//!
//! All 6 scenarios (T1–T6) use a local `FakeAi` on `127.0.0.1` and an isolated `IBIS_SETTINGS_DIR`; nothing leaves
//! this machine and the user's real settings are untouched.
use super::{Scenario, button_probe as buttons};
use crate::ai::chat::Role;
use crate::ai::client::fake::{FakeAi, Recorded};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0248_t1_ai_page_has_tool_limit_spinner_after_send_limit", t1_field_placement_and_spinner),
        ("shell::k0248_t2_typed_tool_limit_is_saved_and_reloaded", t2_typed_saved_and_reloaded),
        ("shell::k0248_t3_tool_limit_controls_ai_loop_and_exact_boundary", t3_loop_enforcement_and_exact_boundary),
        ("shell::k0248_t4_raised_tool_limit_above_100_allows_more_rounds", t4_raised_limit_above_100),
        ("shell::k0248_t5_range_clamping_invalid_file_values_and_narrow_width", t5_range_invalid_and_narrow),
        ("shell::k0248_t6_untouched_ai_settings_and_host_mode_preserved", t6_untouched_settings_and_host),
    ]
}

const KEY: &str = "app.ai.tool-limit";
const FIELD: &str = "settings-ai-tool-limit";
const FIELD_UP: &str = "settings-ai-tool-limit-up";
const FIELD_DOWN: &str = "settings-ai-tool-limit-down";
const SEND_FIELD: &str = "settings-ai-send-limit";
const SEND_UP: &str = "settings-ai-send-limit-up";
const DEFAULT: usize = 100;
const MIN: usize = 1;
const MAX: usize = 1_000;

/// Isolated settings directory for this scenario (restored on drop).
struct Fresh {
    dir: std::path::PathBuf,
}

impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: scenarios execute sequentially on the main thread.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Self { dir }
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        // SAFETY: scenarios execute sequentially on the main thread.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
        crate::i18n::show(crate::i18n::Language::Japanese);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open_ai_page(s: &mut Scenario) {
    s.update(|e, window, cx| e.open_settings(crate::settings_dialog::CATEGORY_AI, window, cx));
    s.settle();
}

fn close_settings(s: &mut Scenario) {
    s.key("escape");
    s.settle();
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn field_text_of(s: &mut Scenario, id: &str) -> String {
    let input = crate::chrome::number_field::input_of(id).unwrap_or_else(|| panic!("number field {id} is not drawn"));
    s.update(|_, _, cx| input.read(cx).value().to_string())
}

fn type_in_field_of(s: &mut Scenario, id: &str, text: &str) {
    let input = crate::chrome::number_field::input_of(id).unwrap_or_else(|| panic!("number field {id} is not drawn"));
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    s.type_text(text);
    s.key("enter");
    s.settle();
}

fn idle(s: &mut Scenario) {
    for _ in 0..1200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("AI chat did not become idle");
}

fn send(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
    idle(s);
}

fn setup_fake_connection(fake: &FakeAi) {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k248".into(),
        name: "k248".into(),
        service: Service::Compat,
        base_url: format!("{}/v1", fake.url()),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k248");
    connection::set_apply_mode(ApplyMode::Auto);
}

fn post_count(fake: &FakeAi) -> usize {
    fake.all().into_iter().filter(|r| r.method == "POST").count()
}

/// Fake AI that calls `tool_name(tool_args)` for `tool_rounds` consecutive responses, then returns `final_text`
/// (or loops forever if `tool_rounds == usize::MAX`).
fn looping_fake(tool_name: &'static str, tool_args: Value, tool_rounds: usize, final_text: &'static str) -> FakeAi {
    let turn_counter = Arc::new(AtomicUsize::new(0));
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let completed_rounds = messages[last_user..].iter().filter(|m| m["role"] == "tool").count();
        let seq = turn_counter.fetch_add(1, Ordering::Relaxed);
        let chunk = if completed_rounds < tool_rounds {
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":format!("k248_{seq}"),"function":{"name": tool_name, "arguments": tool_args.to_string()}}]}}]})
        } else {
            json!({"choices":[{"delta":{"content": final_text}}]})
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }))
}

/// T1 (R1, R5): On fresh settings, the AI page displays `settings-ai-tool-limit` with default 100 right after
/// `settings-ai-send-limit` and before `settings-ai-apply-auto`, with working ▲▼ spinner buttons.
fn t1_field_placement_and_spinner() {
    let _fresh = Fresh::new("shell::k0248_t1");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let _probe = buttons::Probe::new();
    open_ai_page(&mut s);

    assert_eq!(digits(&field_text_of(&mut s, FIELD)), DEFAULT.to_string(), "default value must be 100");
    let send_up = buttons::bounds(SEND_UP).expect("send-limit spinner up must be drawn");
    let tool_up = buttons::bounds(FIELD_UP).expect("tool-limit spinner up must be drawn");
    let tool_down = buttons::bounds(FIELD_DOWN).expect("tool-limit spinner down must be drawn");
    let apply_auto = buttons::bounds("settings-ai-apply-auto").expect("apply-auto radio must be drawn");
    assert!(
        f32::from(send_up.origin.y) < f32::from(tool_up.origin.y),
        "tool-limit row must appear below send-limit row ({:?} vs {:?})",
        send_up.origin.y,
        tool_up.origin.y
    );
    assert!(
        f32::from(tool_down.origin.y) < f32::from(apply_auto.origin.y),
        "tool-limit row must appear above apply section ({:?} vs {:?})",
        tool_down.origin.y,
        apply_auto.origin.y
    );

    // Clicking spinner ▲ increments and saves immediately; clicking ▼ decrements back to 100.
    buttons::click(&mut s, FIELD_UP);
    s.settle();
    let after_up: usize = digits(&field_text_of(&mut s, FIELD)).parse().expect("numeric after ▲");
    assert!(after_up > DEFAULT, "clicking ▲ must increase value above {DEFAULT}, got {after_up}");
    assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some(after_up.to_string()), "▲ must persist to {KEY}");

    buttons::click(&mut s, FIELD_DOWN);
    s.settle();
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), DEFAULT.to_string(), "clicking ▼ must return to {DEFAULT}");
    assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some(DEFAULT.to_string()), "▼ must persist to {KEY}");
}

/// T2 (R2): Typing a value (25 + Enter) saves immediately to `app.ai.tool-limit`, stays on reopening Settings,
/// and survives reloading in a new Scenario window using the same settings directory.
fn t2_typed_saved_and_reloaded() {
    let _fresh = Fresh::new("shell::k0248_t2");
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        open_ai_page(&mut s);
        type_in_field_of(&mut s, FIELD, "25");
        assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some("25".to_string()), "saved immediately");
        close_settings(&mut s);
        open_ai_page(&mut s);
        assert_eq!(digits(&field_text_of(&mut s, FIELD)), "25", "shown after reopening settings");
        close_settings(&mut s);
    }
    // Reload in a brand-new window against the same persisted settings file.
    let mut s2 = Scenario::open("test/editing/docx-report.docx");
    s2.size(1200., 900.);
    open_ai_page(&mut s2);
    assert_eq!(digits(&field_text_of(&mut s2, FIELD)), "25", "persisted across window reload");
}

/// T3 (R3): Setting the limit to 2 via Settings UI applies to the real AI tool-calling loop:
/// (a) an AI that keeps calling tools stops after 2 rounds with `shell.ai.error.tool-limit` whose detail reports 2 (not 100),
/// (b) an AI that finishes in exactly 2 tool rounds succeeds with no error.
fn t3_loop_enforcement_and_exact_boundary() {
    let _fresh = Fresh::new("shell::k0248_t3");

    // (a) Exceeding limit=2 stops on the 3rd tool call.
    {
        let fake = looping_fake("xlsx_get_cells", json!({"sheet": "月次売上", "range": "A1"}), usize::MAX, "never");
        setup_fake_connection(&fake);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        open_ai_page(&mut s);
        type_in_field_of(&mut s, FIELD, "2");
        close_settings(&mut s);

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        let before = post_count(&fake);
        send(&mut s, "A1を何度も読んで");

        let err = s.with(|e, _| e.ai_chat.error().cloned()).expect("must stop with tool-limit error");
        assert_eq!(err.summary, "shell.ai.error.tool-limit");
        assert!(err.detail.contains('2') && !err.detail.contains("100"), "detail must show configured limit 2, got: {}", err.detail);
        assert_eq!(post_count(&fake) - before, 3, "limit=2 allows 2 tool rounds + 1 final call that hits the cap (3 POSTs)");
        // Conversation remains well-formed: every assistant tool call has a matching Tool result.
        let (call_count, result_count) = s.with(|e, _| {
            let calls: usize = e.ai_chat.messages.iter().map(|m| m.calls.len()).sum();
            let results: usize = e.ai_chat.messages.iter().filter(|m| m.role == Role::Tool).count();
            (calls, results)
        });
        assert_eq!(call_count, result_count, "every tool call must have a matching tool_result");
    }

    // (b) Exact boundary: completing in exactly 2 tool rounds succeeds with no error.
    {
        let fake = looping_fake("xlsx_get_cells", json!({"sheet": "月次売上", "range": "A1"}), 2, "2往復で完了");
        setup_fake_connection(&fake);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        let before = post_count(&fake);
        send(&mut s, "2回読んで答えて");

        assert!(s.with(|e, _| e.ai_chat.error().is_none()), "exactly 2 rounds must succeed when limit=2");
        let last_text = s.with(|e, _| e.ai_chat.messages.last().map(|m| m.text.clone()).unwrap_or_default());
        assert_eq!(last_text, "2往復で完了");
        assert_eq!(post_count(&fake) - before, 3, "2 tool rounds + 1 final text response = 3 POSTs");
    }
}

/// T4 (R3): Raising the limit above the old hardcoded 100 (to 102) lets a 101-round tool sequence finish cleanly.
fn t4_raised_limit_above_100() {
    let _fresh = Fresh::new("shell::k0248_t4");
    let fake = looping_fake("docx_get_outline", json!({}), 101, "101往復完了");
    setup_fake_connection(&fake);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    type_in_field_of(&mut s, FIELD, "102");
    close_settings(&mut s);

    s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
    s.settle();
    let before = post_count(&fake);
    send(&mut s, "101回読んで答えて");

    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "101 tool rounds must succeed when limit is raised to 102");
    let last_text = s.with(|e, _| e.ai_chat.messages.last().map(|m| m.text.clone()).unwrap_or_default());
    assert_eq!(last_text, "101往復完了");
    assert_eq!(post_count(&fake) - before, 102, "101 tool rounds + 1 final answer = 102 POSTs");
}

/// T5 (R4, K0061): Range clamping (0 -> 1, 99999 -> 1000, spinner bounds at MIN/MAX), invalid settings file
/// values ("", "abc", "-5" -> 100; "0" -> 1; "5000" -> 1000), and narrow phone width (390×800).
fn t5_range_invalid_and_narrow() {
    let _fresh = Fresh::new("shell::k0248_t5");
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    let _probe = buttons::Probe::new();
    open_ai_page(&mut s);

    // Below MIN -> clamped to MIN, and ▼ stays at MIN.
    type_in_field_of(&mut s, FIELD, "0");
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), MIN.to_string(), "typing 0 clamps to {MIN}");
    assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some(MIN.to_string()));
    buttons::click(&mut s, FIELD_DOWN);
    s.settle();
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), MIN.to_string(), "▼ at MIN stays at {MIN}");

    // Above MAX -> clamped to MAX, and ▲ stays at MAX.
    type_in_field_of(&mut s, FIELD, "99999");
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), MAX.to_string(), "typing 99999 clamps to {MAX}");
    assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some(MAX.to_string()));
    buttons::click(&mut s, FIELD_UP);
    s.settle();
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), MAX.to_string(), "▲ at MAX stays at {MAX}");
    close_settings(&mut s);

    // Corrupt / out-of-range settings file values fall back safely and display the effective value.
    for (written, expected) in [("", DEFAULT), ("abc", DEFAULT), ("-5", DEFAULT), ("0", MIN), ("5000", MAX)] {
        crate::settings::set(KEY, written);
        open_ai_page(&mut s);
        assert_eq!(digits(&field_text_of(&mut s, FIELD)), expected.to_string(), "settings file {written:?} must show {expected}");
        close_settings(&mut s);
    }

    // Narrow phone width (390×800, K0061): field and spinner remain rendered.
    crate::settings::set(KEY, &DEFAULT.to_string());
    s.size(390., 800.);
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), DEFAULT.to_string(), "narrow width renders default");
    assert!(buttons::bounds(FIELD_UP).is_some() && buttons::bounds(FIELD_DOWN).is_some(), "narrow width renders spinner");
}

/// T6 (R8): Untouched state stays untouched — changing `settings-ai-tool-limit` leaves all other AI settings
/// unchanged, changing `settings-ai-send-limit` leaves `app.ai.tool-limit` unchanged, and host `maxChars`
/// disables only `settings-ai-send-limit` while leaving `settings-ai-tool-limit` editable.
fn t6_untouched_settings_and_host() {
    use crate::ai::connection::{self, ApplyMode, SendKey};
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::rc::Rc;

    let _fresh = Fresh::new("shell::k0248_t6");
    crate::settings::set(crate::ai::chat::SEND_LIMIT_KEY, "50000");
    connection::set_web_search_enabled(false);
    connection::set_send_key(SendKey::ShiftEnter);
    connection::set_apply_mode(ApplyMode::Auto);
    connection::set_send_log_enabled(true);

    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        open_ai_page(&mut s);
        type_in_field_of(&mut s, FIELD, "30");

        assert_eq!(crate::ai::chat::send_limit(), 50_000, "send-limit unchanged");
        assert_eq!(digits(&field_text_of(&mut s, SEND_FIELD)), "50000", "send-limit field unchanged");
        assert!(!connection::web_search_enabled(), "web-search unchanged");
        assert_eq!(connection::send_key(), SendKey::ShiftEnter, "send-key unchanged");
        assert_eq!(connection::apply_mode(), ApplyMode::Auto, "apply-mode unchanged");
        assert!(connection::send_log_enabled(), "send-log unchanged");

        // Changing send-limit leaves tool-limit intact.
        type_in_field_of(&mut s, SEND_FIELD, "60000");
        assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some("30".to_string()), "tool-limit unchanged after send-limit edit");
        assert_eq!(digits(&field_text_of(&mut s, FIELD)), "30", "tool-limit field unchanged");
        close_settings(&mut s);
    }

    // Host-managed maxChars disables only send-limit, NOT tool-limit.
    let mem = MemoryHost::new();
    mem.set_ai(AiStatus { enabled: true, label: Some("host AI".into()), destination: Some("works.example.jp".into()), max_chars: Some(30_000) }, |_| Vec::new());
    let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
    host::install(Rc::new(mem), caps, HostOptions::default());
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if host::ai_status().is_some() {
            break;
        }
        s.wait(20);
    }
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text_of(&mut s, SEND_FIELD)), "30000", "host maxChars shown in send-limit");
    type_in_field_of(&mut s, FIELD, "45");
    assert_eq!(crate::settings::get(KEY).as_deref().map(digits), Some("45".to_string()), "tool-limit stays editable under host maxChars");
    assert_eq!(digits(&field_text_of(&mut s, FIELD)), "45");
    drop(s);
    host::uninstall();
}
