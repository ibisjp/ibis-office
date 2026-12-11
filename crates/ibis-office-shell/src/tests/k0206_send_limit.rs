// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0206 (design `tasks/doc/test-design/K0206.md`; the numbers are that document's): the limit of one send of the AI Assistant.
//! - A (the user's 「A.」): a send that would go over the limit is made shorter first (the old turns, the document's words the tools read), not refused: L1 to L8;
//! - B (the user's 「B.」): the limit is a field of the settings' AI page (the common number row), kept in the settings file, within a range: B1 to B3, B5; with the host's limit the field
//!   shows it, cannot be changed and says the host decides it: B7.
//!
//! A fake AI on this computer (`FakeAi`, OpenAI-compatible) receives the sends; the host's limit (`maxChars` of `aiGetStatus`) is a `MemoryHost`. What a send holds is counted as the app counts
//! it (`chat::sent_characters_with`: the system words with the screen's guide, every turn's words, a call's name and arguments): in the body, every message's `content` and every call's name
//! and arguments.
//!
//! The marks they read (the implementer draws them): `ai-panel-shortened` (the line in the panel that says the send was made shorter), the number field `settings-ai-send-limit`
//! (`chrome::number_field::input_of`). The range of the field is the design's section 3 (`MIN`, `MAX`).
use super::{Scenario, button_probe as buttons};
use crate::ai::chat::{ChatMsg, Role};
use crate::ai::client::fake::{FakeAi, Recorded};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0206_l1_l2_l6_a_long_conversation_is_sent_shorter_with_the_latest_ask_whole", l1_l2_l6_long_conversation),
        ("shell::k0206_l3_the_panel_says_the_send_was_made_shorter", l3_the_panel_says_so),
        ("shell::k0206_l4_the_words_the_tools_read_are_made_shorter_and_every_call_keeps_its_result", l4_large_reads),
        ("shell::k0206_l5_an_ask_too_long_by_itself_is_not_sent_and_stays_in_the_input", l5_the_ask_alone_is_too_long),
        ("shell::k0206_l7_the_send_log_has_what_was_sent", l7_send_log),
        ("shell::k0206_l8_through_the_host_the_hosts_limit_is_kept", l8_host),
        ("shell::k0206_b1_the_ai_page_has_the_limit_field_with_80000", b1_the_field),
        ("shell::k0206_b2_a_limit_typed_is_kept_and_used", b2_typed_and_kept),
        ("shell::k0206_b3_the_limit_stays_within_its_range", b3_range),
        ("shell::k0206_b5_at_390_the_limit_field_is_there", b5_narrow),
        ("shell::k0206_b7_with_the_hosts_limit_the_field_shows_it_and_cannot_be_changed", b7_host_field),
    ]
}

/// The range of the field (design section 3; the commander confirms the numbers).
const MIN: usize = 1_000;
const MAX: usize = 1_000_000;
const DEFAULT: usize = 80_000;
const FIELD: &str = "settings-ai-send-limit";
const NOTE: &str = "ai-panel-shortened";
const LATEST: &str = "最新の依頼 K0206-LATEST-7d2a";
const PREV_Q: &str = "直前の質問 K0206-PREV-Q";
const PREV_A: &str = "直前の答え K0206-PREV-A";
/// The limit of the A tests: well above the system words with a screen's guide, well below the conversations they make.
const LIMIT: usize = 30_000;

/// The settings of this scenario only (a folder of its own; none of the user's).
struct Fresh;
impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the scenarios run one at a time on the main thread; nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Fresh
    }
}
impl Drop for Fresh {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
        crate::i18n::show(crate::i18n::Language::Japanese);
    }
}

/// What the fake AI does next, from the results of the tools since the user's last words: a tool to call, or `None` to answer 「了解」.
type Brain = Arc<dyn Fn(&[String]) -> Option<(String, Value)> + Send + Sync>;

fn fake_with(brain: Brain) -> FakeAi {
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let results: Vec<String> = messages[last_user..].iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap_or_default().to_string()).collect();
        let chunk = match brain(&results) {
            Some((name, args)) => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":format!("c{}", results.len()),"function":{"name": name, "arguments": args.to_string()}}]}}]}),
            None => json!({"choices":[{"delta":{"content": "了解"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }))
}

fn words_only() -> Brain {
    Arc::new(|_| None)
}

fn open_with(fake: &FakeAi, path: &str) -> Scenario {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k206".into(), name: "k206".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k206");
    connection::set_apply_mode(ApplyMode::Auto);
    let mut s = Scenario::open(path);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn set_limit(limit: usize) {
    crate::settings::set(crate::ai::chat::SEND_LIMIT_KEY, &limit.to_string());
}

/// Put an earlier conversation in the panel: `old` pairs of a question and a long answer (about `old * 1000` characters), then the exchange just before (short).
fn earlier(s: &mut Scenario, old: usize) {
    s.update(move |e, _, cx| {
        for i in 0..old {
            e.ai_chat.messages.push(ChatMsg::user(format!("古い質問 {i}")));
            e.ai_chat.messages.push(ChatMsg::assistant(format!("古い答え {i} ") + &"あ".repeat(1000)));
        }
        e.ai_chat.messages.push(ChatMsg::user(PREV_Q));
        e.ai_chat.messages.push(ChatMsg::assistant(PREV_A));
        cx.notify();
    });
    s.settle();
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

fn idle(s: &mut Scenario) {
    for _ in 0..600 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the work did not end");
}

/// The bodies of the sends the fake received (POST), as JSON.
fn posts(fake: &FakeAi) -> Vec<Value> {
    fake.all().into_iter().filter(|r| r.method == "POST").map(|r| serde_json::from_str(&r.body).unwrap_or_default()).collect()
}

/// What a send held, as the app counts it: every message's words (the system words with the guide among them) and every call's name and arguments.
fn held(body: &Value) -> usize {
    body["messages"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|m| {
                    m["content"].as_str().map_or(0, |t| t.chars().count())
                        + m["tool_calls"].as_array().map_or(0, |calls| calls.iter().map(|c| c["function"]["name"].as_str().unwrap_or("").chars().count() + c["function"]["arguments"].as_str().unwrap_or("").chars().count()).sum())
                })
                .sum()
        })
        .unwrap_or(0)
}

/// The words of the messages of `role` in a send, in order.
fn said(body: &Value, role: &str) -> Vec<String> {
    body["messages"].as_array().map(|all| all.iter().filter(|m| m["role"] == role).filter_map(|m| m["content"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn error_of(s: &mut Scenario) -> Option<(&'static str, String)> {
    s.with(|e, _| e.ai_chat.error().map(|x| (x.summary, x.detail.clone())))
}

fn note_shown(s: &mut Scenario) -> bool {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::bounds(NOTE).is_some()
}

/// L1, L2, L6 (A; R1, R2, R3, R4, R7): an earlier conversation of about 90,000 characters and a limit of 30,000: the ask is sent (no error card), every send the fake received holds at most
/// the limit, the last of them ends with the ask whole and has the exchange just before word for word; the panel still shows the whole conversation (only what is sent is made shorter); a
/// second ask in the same conversation is sent the same way.
fn l1_l2_l6_long_conversation() {
    let _fresh = Fresh::new("shell::k0206_l1");
    let fake = fake_with(words_only());
    let mut s = open_with(&fake, "test/editing/docx-report.docx");
    set_limit(LIMIT);
    earlier(&mut s, 90);
    send(&mut s, LATEST);
    assert_eq!(error_of(&mut s), None, "L1: sent, not refused");
    let sent = posts(&fake);
    assert!(!sent.is_empty(), "L1: something was sent");
    for (i, body) in sent.iter().enumerate() {
        assert!(held(body) <= LIMIT, "L1: send {i} holds {} > {LIMIT}", held(body));
    }
    let last = sent.last().unwrap();
    assert_eq!(said(last, "user").last().map(String::as_str), Some(LATEST), "L1: the ask is the last of the user's words, whole");
    assert!(said(last, "user").iter().any(|t| t == PREV_Q) && said(last, "assistant").iter().any(|t| t == PREV_A), "L1: the exchange just before is there word for word: {last}");
    let shown: Vec<String> = s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect());
    assert!(shown.iter().any(|t| t == "古い質問 0") && shown.iter().any(|t| t.starts_with("古い答え 0 ") && t.chars().count() > 1000), "L2: the panel keeps the whole conversation");
    assert_eq!(s.with(|e, _| e.ai_chat.messages.last().map(|m| (m.role, m.text.clone()))), Some((Role::Assistant, "了解".to_string())), "L1: the answer came");
    let before = posts(&fake).len();
    send(&mut s, "次の依頼 K0206-NEXT");
    assert_eq!(error_of(&mut s), None, "L6: the next ask is sent too");
    let after = posts(&fake);
    assert!(after.len() > before && after[before..].iter().all(|b| held(b) <= LIMIT), "L6: within the limit");
    assert_eq!(said(after.last().unwrap(), "user").last().map(String::as_str), Some("次の依頼 K0206-NEXT"));
}

/// L3 (A; R5): a send made shorter is told in the panel (`ai-panel-shortened`, words in the 19 languages: K0206 B4 reads the tables); a send that fits is not.
fn l3_the_panel_says_so() {
    let _fresh = Fresh::new("shell::k0206_l3");
    // The marks are recorded only under a probe.
    let _probe = buttons::Probe::new();
    let fake = fake_with(words_only());
    let mut s = open_with(&fake, "test/editing/xlsx-sales.xlsx");
    set_limit(LIMIT);
    send(&mut s, "短い依頼");
    assert_eq!(error_of(&mut s), None);
    assert!(!note_shown(&mut s), "a send that fits says nothing of the kind");
    earlier(&mut s, 90);
    send(&mut s, LATEST);
    assert_eq!(error_of(&mut s), None);
    assert!(note_shown(&mut s), "the panel says the send was made shorter");
    s.screenshot("k0206-shortened");
}

/// L4 (A; R1, R3, R6): the AI reads a large range three times in one ask (15,000 characters each; the limit 30,000): the ask goes on to the answer (no error card), every send holds at most
/// the limit, the ask is whole in each, and every call of the AI in a send has its result (a call without its result is refused by the services).
fn l4_large_reads() {
    let _fresh = Fresh::new("shell::k0206_l4");
    let fake = fake_with(Arc::new(|results| (results.len() < 3).then(|| ("xlsx_get_cells".to_string(), json!({ "sheet": "K0206", "range": "A1:A10" })))));
    let mut s = open_with(&fake, "test/editing/xlsx-sales.xlsx");
    set_limit(LIMIT);
    let id = s.update(|e, _, cx| e.ai_window_id(cx));
    let rows: Vec<Vec<String>> = (0..10).map(|i| vec![format!("行{i} ") + &"い".repeat(1500)]).collect();
    let made = s.with_app(move |app| {
        crate::ai::tools::call(app, &id, "xlsx_add_sheet", &json!({ "name": "K0206" }))?;
        crate::ai::tools::call(app, &id, "xlsx_set_cells", &json!({ "sheet": "K0206", "range": "A1:A10", "values": rows }))
    });
    assert!(made.is_ok(), "setup: {made:?}");
    send(&mut s, LATEST);
    assert_eq!(error_of(&mut s), None, "sent to the end, not refused");
    let sent = posts(&fake);
    assert_eq!(sent.len(), 4, "three reads and the answer");
    for (i, body) in sent.iter().enumerate() {
        assert!(held(body) <= LIMIT, "send {i} holds {} > {LIMIT}", held(body));
        assert!(said(body, "user").last().map(String::as_str) == Some(LATEST), "send {i}: the ask is whole");
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        for call in messages.iter().filter_map(|m| m["tool_calls"].as_array()).flatten() {
            let id = &call["id"];
            assert!(messages.iter().any(|m| m["role"] == "tool" && &m["tool_call_id"] == id), "send {i}: the call {id} has its result");
        }
    }
}

/// L5 (A; R8): an ask that is over the limit by itself cannot be made shorter: nothing is sent, the error card says how many characters and the limit, and the ask stays in the input.
fn l5_the_ask_alone_is_too_long() {
    let _fresh = Fresh::new("shell::k0206_l5");
    let fake = fake_with(words_only());
    let mut s = open_with(&fake, "test/editing/docx-report.docx");
    set_limit(LIMIT);
    earlier(&mut s, 5);
    let ask = "う".repeat(LIMIT + 5_000);
    send(&mut s, &ask);
    assert!(posts(&fake).is_empty(), "nothing was sent");
    let (summary, detail) = error_of(&mut s).expect("an error card");
    assert!(summary.starts_with("shell.ai.error."), "{summary}");
    assert!(detail.contains(&LIMIT.to_string()), "the card says the limit: {detail}");
    assert_eq!(s.with(|e, cx| e.ai_panel.as_ref().map(|p| p.input().read(cx).value().chars().count())), Some(ask.chars().count()), "the ask stays in the input");
}

/// L7 (A; R9, R16): with the send log on, a send made shorter is logged with what was sent (at most the limit), not with what the conversation holds, and its line has the mark `shortened`
/// in its range (the commander's answer 4, 2026-12-08); a send that fits has no such mark.
fn l7_send_log() {
    let _fresh = Fresh::new("shell::k0206_l7");
    let fake = fake_with(words_only());
    let mut s = open_with(&fake, "test/editing/docx-report.docx");
    set_limit(LIMIT);
    crate::ai::connection::set_send_log_enabled(true);
    let log = crate::ai::send_log::path().expect("the log's place");
    let lines = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default().lines().map(str::to_string).collect::<Vec<_>>();
    let first = lines(&log).len();
    send(&mut s, "短い依頼");
    let fits = lines(&log);
    assert!(fits.len() > first && fits[first..].iter().all(|l| !l.split('\t').nth(3).unwrap_or("").contains("shortened")), "a send that fits has no mark: {:?}", &fits[first..]);
    let before = fits.len();
    earlier(&mut s, 90);
    send(&mut s, LATEST);
    let after = lines(&log);
    assert!(after.len() > before, "the send is logged");
    for line in &after[before..] {
        let characters: usize = line.split('\t').nth(2).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("a line of the log: {line}"));
        assert!(characters <= LIMIT, "the log has what was sent: {line}");
    }
    assert!(after[before..].iter().any(|l| l.split('\t').nth(3).unwrap_or("").contains("shortened")), "the shortened send is marked: {:?}", &after[before..]);
    let sent = posts(&fake);
    let last: usize = after.last().unwrap().split('\t').nth(2).unwrap().parse().unwrap();
    assert_eq!(last, held(sent.last().unwrap()), "the count is the send's");
}

/// L8 (A; R10): through the host (`aiGetStatus` with `maxChars` 30,000; the user's setting 500,000): the conversation is made shorter to the host's limit; the host is handed the ask whole.
fn l8_host() {
    use crate::ai::host_chat::HostEvent;
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::rc::Rc;
    let _fresh = Fresh::new("shell::k0206_l8");
    crate::ai::connection::replace_vault_for_scenarios();
    set_limit(500_000);
    let mem = MemoryHost::new();
    mem.set_ai(AiStatus { enabled: true, label: Some("host AI".into()), destination: Some("works.example.jp".into()), max_chars: Some(LIMIT) }, |_| vec![HostEvent::Text("了解".into()), HostEvent::Done]);
    let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
    host::install(Rc::new(mem.clone()), caps, HostOptions::default());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if host::ai_status().is_some() {
            break;
        }
        s.wait(20);
    }
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    earlier(&mut s, 90);
    send(&mut s, LATEST);
    assert_eq!(error_of(&mut s), None, "handed to the host, not refused");
    let requests = mem.ai_requests();
    assert!(!requests.is_empty(), "the host was asked");
    for r in &requests {
        let held = r["system"].as_str().map_or(0, |t| t.chars().count()) + r["messages"].as_array().map_or(0, |all| all.iter().map(|m| m["text"].as_str().map_or(0, |t| t.chars().count())).sum());
        assert!(held <= LIMIT, "within the host's limit: {held}");
    }
    let last = requests.last().unwrap();
    let users: Vec<&str> = last["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "user").filter_map(|m| m["text"].as_str()).collect();
    assert_eq!(users.last().copied(), Some(LATEST), "the ask is whole");
    drop(s);
    host::uninstall();
}

fn open_ai_page(s: &mut Scenario) {
    s.update(|e, window, cx| e.open_settings(crate::settings_dialog::CATEGORY_AI, window, cx));
    s.settle();
}

fn close_settings(s: &mut Scenario) {
    s.key("escape");
    s.settle();
}

/// The field's text, as the window shows it.
fn field_text(s: &mut Scenario) -> String {
    let input = crate::chrome::number_field::input_of(FIELD).expect("the limit field is drawn");
    s.update(|_, _, cx| input.read(cx).value().to_string())
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn type_in_field(s: &mut Scenario, text: &str) {
    let input = crate::chrome::number_field::input_of(FIELD).expect("the limit field is drawn");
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

/// B1 (B; R11, R13): in fresh settings the AI page has the limit's field (the common number row), showing 80000 (the limit used now).
fn b1_the_field() {
    let _fresh = Fresh::new("shell::k0206_b1");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text(&mut s)), DEFAULT.to_string());
    assert_eq!(crate::ai::chat::send_limit(), DEFAULT);
    s.screenshot("k0206-field");
}

/// B2 (B; R12): 50000 typed (and Enter) is saved at once (`app.ai.send-limit`), used (`send_limit`), and shown when the settings are opened again.
fn b2_typed_and_kept() {
    let _fresh = Fresh::new("shell::k0206_b2");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    type_in_field(&mut s, "50000");
    assert_eq!(crate::settings::get(crate::ai::chat::SEND_LIMIT_KEY).as_deref().map(digits), Some("50000".to_string()), "saved");
    assert_eq!(crate::ai::chat::send_limit(), 50_000, "used");
    close_settings(&mut s);
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text(&mut s)), "50000", "shown again");
}

/// B3 (B; R14): typed below the least or above the most, the limit is the least or the most; a settings file whose value is empty, not a number, negative or below the least gives the default
/// (or the least) and the field shows what is used.
fn b3_range() {
    let _fresh = Fresh::new("shell::k0206_b3");
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    type_in_field(&mut s, "10");
    assert_eq!(crate::ai::chat::send_limit(), MIN, "below the least: the least");
    assert_eq!(digits(&field_text(&mut s)), MIN.to_string());
    type_in_field(&mut s, "99999999");
    assert_eq!(crate::ai::chat::send_limit(), MAX, "above the most: the most");
    assert_eq!(digits(&field_text(&mut s)), MAX.to_string());
    close_settings(&mut s);
    for (written, used) in [("", DEFAULT), ("abc", DEFAULT), ("-5", DEFAULT), ("500", MIN), ("5000000", MAX)] {
        crate::settings::set(crate::ai::chat::SEND_LIMIT_KEY, written);
        assert_eq!(crate::ai::chat::send_limit(), used, "the file says {written:?}");
        open_ai_page(&mut s);
        assert_eq!(digits(&field_text(&mut s)), used.to_string(), "the field shows what is used ({written:?})");
        close_settings(&mut s);
    }
}

/// B5 (B; R15, K0061): at the phone's width (390) the AI page has the field (its place is looked at in the picture `k0206-field-390`).
fn b5_narrow() {
    let _fresh = Fresh::new("shell::k0206_b5");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(390., 800.);
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text(&mut s)), DEFAULT.to_string());
    s.screenshot("k0206-field-390");
}

/// B7 (B; R17, the commander's answer 3, 2026-12-08): with the host's limit (`maxChars` 30,000 of `aiGetStatus`), the field shows 30000 and cannot be changed (a number typed is not taken: the
/// setting stays unwritten and the field shows 30000), and the row says that the host decides the limit (a line with 「上限」 that the page does not draw without the host).
fn b7_host_field() {
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::collections::BTreeSet;
    use std::rc::Rc;
    let _fresh = Fresh::new("shell::k0206_b7");
    crate::ai::connection::replace_vault_for_scenarios();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    crate::scenario::forget_drawn_texts();
    open_ai_page(&mut s);
    let without: BTreeSet<String> = crate::scenario::drawn_texts().into_iter().collect();
    close_settings(&mut s);
    drop(s);
    let mem = MemoryHost::new();
    mem.set_ai(AiStatus { enabled: true, label: Some("host AI".into()), destination: Some("works.example.jp".into()), max_chars: Some(LIMIT) }, |_| Vec::new());
    let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
    host::install(Rc::new(mem.clone()), caps, HostOptions::default());
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if host::ai_status().is_some() {
            break;
        }
        s.wait(20);
    }
    crate::scenario::forget_drawn_texts();
    open_ai_page(&mut s);
    assert_eq!(digits(&field_text(&mut s)), LIMIT.to_string(), "the field shows the host's limit");
    let with: BTreeSet<String> = crate::scenario::drawn_texts().into_iter().collect();
    let told: Vec<&String> = with.difference(&without).filter(|t| t.contains("上限")).collect();
    assert!(!told.is_empty(), "the row says the host decides the limit: new lines {:?}", with.difference(&without).collect::<Vec<_>>());
    type_in_field(&mut s, "50000");
    assert_eq!(crate::settings::get(crate::ai::chat::SEND_LIMIT_KEY), None, "nothing typed is taken");
    assert_eq!(digits(&field_text(&mut s)), LIMIT.to_string(), "the field still shows the host's limit");
    s.screenshot("k0206-host-field");
    drop(s);
    host::uninstall();
}
