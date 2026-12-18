// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0207 (design `tasks/doc/test-design/K0207.md`; the numbers are that document's): the look of the AI Assistant's panel.
//! - N1 to N3: a button that starts a new session at the right end of the panel's title row, left of ✕ (the common part's place for parts of the title, T1: another panel uses it too); it
//!   empties the conversation of the window and the next ask goes without the earlier turns;
//! - H1 to H4: the connection's and the model's dropdowns at the top show until the first ask of a session is answered without a connection error, and then hide; an error shows them again; so
//!   does a new session;
//! - P1, P2: under the input, ＋ (attach, an icon without a frame), then the model's icon, then the gear, left to right; the gear opens the settings' AI page, the model's icon the list of the
//!   models; the icons are drawn in light and dark;
//! - M1: at the phone's width (390, K0061) the buttons are inside the window;
//! - N4 (the commander's answer 1, 2026-12-08): a new session while an answer comes stops it and empties; H5 (answer 2): through the host, whose panel has neither dropdown at the top (the host's
//!   name only), the bottom has no model and no gear either.
//!
//! The marks they read (the implementer draws them through the common parts): `ai-panel-new-session` (in the title row), `ai-panel-attach`, `ai-panel-models`, `ai-panel-ai-settings` (the
//! bottom row), `sidebar-close` (there now). The common part's way: `SidebarPanel::title_actions(parts)` (the parts of the title row, left of ✕, in the order given). Whether the dropdowns show is
//! read from the words drawn (the connection's name and the model's name, made unique here). 
use super::{Scenario, button_probe as buttons};
use crate::ai::chat::ChatMsg;
use crate::ai::client::fake::{FakeAi, Recorded};
use crate::chrome::{FORCED_SIDEBAR, SidebarPanel};
use gpui_kit::*;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0207_n1_the_new_session_button_is_at_the_right_of_the_title_left_of_close", n1_place),
        ("shell::k0207_n2_a_new_session_empties_the_conversation_and_the_next_ask_has_no_earlier_turns", n2_new_session),
        ("shell::k0207_n3_a_new_session_is_the_windows_own", n3_per_window),
        ("shell::k0207_n4_a_new_session_while_an_answer_comes_stops_it_and_empties", n4_while_busy),
        ("shell::k0207_t1_another_panel_puts_parts_in_its_title_left_of_close", t1_other_panel),
        ("shell::k0207_h1_the_dropdowns_show_until_the_first_ask_is_answered_and_then_hide", h1_hide_after_answer),
        ("shell::k0207_h2_with_a_connection_error_the_dropdowns_stay", h2_error_keeps),
        ("shell::k0207_h3_an_error_after_they_hid_shows_them_again", h3_error_shows_again),
        ("shell::k0207_h4_a_new_session_shows_them_again", h4_new_session_shows),
        ("shell::k0207_h5_through_the_host_the_bottom_has_no_model_and_no_gear", h5_host),
        ("shell::k0207_p1_the_icons_are_drawn_and_the_attach_button_has_no_frame_in_light_and_dark", p1_icons_light_dark),
        ("shell::k0207_p2_plus_then_model_then_gear_and_what_they_open", p2_bottom_row),
        ("shell::k0207_m1_at_390_the_buttons_are_inside_the_window", m1_narrow),
    ]
}

const CONNECTION: &str = "K0207接続";
const MODEL: &str = "k0207-model-x";
const NEW: &str = "ai-panel-new-session";
const ATTACH: &str = "ai-panel-attach";
const MODELS: &str = "ai-panel-models";
const GEAR: &str = "ai-panel-ai-settings";
const CLOSE: &str = "panel-close";
/// The dropdowns at the top (they are there now).
const TOP_CONNECTION: &str = "ai-panel-connection";
const TOP_MODEL: &str = "ai-panel-model";

/// A fake AI that answers 「了解」, or fails with 500 from the `fail_from`-th send on (counted from 1; 0: never).
fn fake(fail_from: usize) -> FakeAi {
    let n = Arc::new(AtomicUsize::new(0));
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": MODEL }] }).to_string(), vec![]);
        }
        let k = n.fetch_add(1, Ordering::SeqCst) + 1;
        if fail_from != 0 && k >= fail_from {
            return (500, json!({ "error": { "message": "K0207 down" } }).to_string(), vec![]);
        }
        (200, format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content":"了解"}}]})), vec![])
    }))
}

/// The panel open on `file`, with one connection to `url` (named `CONNECTION`, its model `MODEL`).
fn open_on(url: &str, file: &str) -> Scenario {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k207".into(), name: CONNECTION.into(), service: Service::Compat, base_url: url.to_string(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k207");
    connection::set_last_model("k207", MODEL);
    connection::set_apply_mode(ApplyMode::Auto);
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn open_with(fake: &FakeAi) -> Scenario {
    open_on(&format!("{}/v1", fake.url()), "test/editing/xlsx-sales.xlsx")
}

fn send(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..300 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the work did not end");
}

/// Draw again with the probe's record and the words' record emptied.
fn redraw(s: &mut Scenario) {
    buttons::clear();
    crate::scenario::forget_drawn_texts();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// Whether the connection's and the model's dropdowns at the top are drawn (by their ids: a name drawn in an earlier frame is not laid out again, so the record of the words would miss it).
fn dropdowns_shown(s: &mut Scenario) -> (bool, bool) {
    redraw(s);
    (buttons::bounds(TOP_CONNECTION).is_some(), buttons::bounds(TOP_MODEL).is_some())
}

fn bounds(s: &mut Scenario, id: &str) -> Bounds<Pixels> {
    redraw(s);
    buttons::bounds(id).unwrap_or_else(|| panic!("{id} is drawn"))
}

fn f(p: Pixels) -> f32 {
    f32::from(p)
}

fn middle_y(b: &Bounds<Pixels>) -> f32 {
    f(b.top()) + f(b.size.height) / 2.
}

fn has_error(s: &mut Scenario) -> bool {
    s.with(|e, _| e.ai_chat.error().is_some())
}

/// N1 (R1): the new session's button is in the title row (its middle on the line of ✕'s middle), at its right end: left of ✕ and next to it.
fn n1_place() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    let new = bounds(&mut s, NEW);
    let close = bounds(&mut s, CLOSE);
    assert!((middle_y(&new) - middle_y(&close)).abs() <= 4., "in the title row: {new:?} {close:?}");
    assert!(f(new.right()) <= f(close.left()) + 0.5, "left of ✕: {new:?} {close:?}");
    assert!(f(close.left()) - f(new.right()) <= 12., "next to ✕ (the right end of the row): {new:?} {close:?}");
    s.screenshot("k0207-title");
}

/// N2 (R2): with a conversation and an error card, the button empties the conversation and the card; the next ask is sent with no earlier turn (the system's words and the ask only).
fn n2_new_session() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    send(&mut s, "前の質問 K0207-OLD");
    assert_eq!(s.with(|e, _| e.ai_chat.messages.len()), 2, "setup: a question and its answer");
    redraw(&mut s);
    buttons::click(&mut s, NEW);
    s.settle();
    assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "the conversation is empty");
    assert!(!has_error(&mut s));
    send(&mut s, "新しい質問 K0207-NEW");
    let last: Value = f0.all().into_iter().filter(|r| r.method == "POST").last().map(|r| serde_json::from_str(&r.body).unwrap()).unwrap();
    let roles: Vec<&str> = last["messages"].as_array().unwrap().iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(roles, ["system", "user"], "no earlier turn: {last}");
    assert!(!last.to_string().contains("K0207-OLD"));
}

/// N3 (R3): a new session in one window leaves the conversation of another window's panel as it was.
fn n3_per_window() {
    let _separate = crate::settings::MultipleFilesModeGuard::separate_windows();
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    s.update(|e, _, cx| {
        e.ai_chat.messages = vec![ChatMsg::user("表計算の窓の質問"), ChatMsg::assistant("表計算の窓の答え")];
        cx.notify();
    });
    let path = crate::scenario::repo_root().join("test/editing/docx-report.docx");
    s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx));
    s.wait(1500);
    s.settle();
    assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Document), "the document's window");
    s.update(|e, window, cx| {
        e.toggle_ai_panel(window, cx);
        e.ai_chat.messages = vec![ChatMsg::user("文書の窓の質問")];
        cx.notify();
    });
    s.settle();
    redraw(&mut s);
    buttons::click(&mut s, NEW);
    s.settle();
    assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "this window's conversation is empty");
    assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Workbook), "the workbook's window");
    assert_eq!(s.with(|e, _| e.ai_chat.messages.len()), 2, "the other window's conversation is as it was");
}

/// A panel other than the AI's that puts two parts in its title row through the common part.
fn other_panel(_: &mut crate::editor::BaseEditor, _: &mut Window, _: &mut Context<crate::editor::BaseEditor>) -> Option<SidebarPanel> {
    let parts = vec![
        crate::chrome::action_button("k0207-other-a").icon(crate::icons::Material("refresh")).into_any_element(),
        crate::chrome::action_button("k0207-other-b").icon(crate::icons::Material("settings")).into_any_element(),
    ];
    Some(SidebarPanel { title: "K0207".into(), body: div().child("K0207 body").into_any_element() }.title_actions(parts))
}

/// T1 (R4): the common part's title row takes parts for any panel: two parts of another panel are in its title row, left of ✕, in the order given (the first left of the second).
fn t1_other_panel() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    FORCED_SIDEBAR.with(|slot| slot.set(Some((other_panel, "k0207-other", crate::dialog::DialogMode::Sidebar))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
    let (a, b, close) = (bounds(&mut s, "k0207-other-a"), bounds(&mut s, "k0207-other-b"), bounds(&mut s, CLOSE));
    for p in [&a, &b] {
        assert!((middle_y(p) - middle_y(&close)).abs() <= 4., "in the title row: {p:?} {close:?}");
    }
    assert!(f(a.right()) <= f(b.left()) + 0.5 && f(b.right()) <= f(close.left()) + 0.5, "in the order given, then ✕: {a:?} {b:?} {close:?}");
    FORCED_SIDEBAR.with(|slot| slot.set(None));
}

/// H1 (R5): the dropdowns are drawn before the first ask; the ask answered without an error, they are not; the bottom's model and gear stay.
fn h1_hide_after_answer() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    assert_eq!(dropdowns_shown(&mut s), (true, true), "before the first ask");
    send(&mut s, "こんにちは");
    assert!(!has_error(&mut s));
    assert_eq!(dropdowns_shown(&mut s), (false, false), "hidden once answered");
    redraw(&mut s);
    assert!(buttons::bounds(MODELS).is_some() && buttons::bounds(GEAR).is_some(), "the bottom's model and gear stay");
}

/// H2 (R6): the first ask ends in a connection error (nothing listens at the address): the dropdowns stay, to change the connection.
fn h2_error_keeps() {
    let _probe = buttons::Probe::new();
    let mut s = open_on("http://127.0.0.1:9/v1", "test/editing/xlsx-sales.xlsx");
    send(&mut s, "こんにちは");
    assert!(has_error(&mut s), "setup: an error card");
    assert_eq!(dropdowns_shown(&mut s), (true, true), "they stay with the error");
}

/// H3 (R6): after they hid, an ask that ends in an error shows them again.
fn h3_error_shows_again() {
    let _probe = buttons::Probe::new();
    let f2 = fake(2);
    let mut s = open_with(&f2);
    send(&mut s, "一つ目");
    assert_eq!(dropdowns_shown(&mut s), (false, false), "setup: hidden");
    send(&mut s, "二つ目");
    assert!(has_error(&mut s), "setup: the second ends in an error");
    assert_eq!(dropdowns_shown(&mut s), (true, true), "shown again");
}

/// H4 (R5, R2): a new session shows them again, until its first ask is answered.
fn h4_new_session_shows() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    send(&mut s, "一つ目");
    assert_eq!(dropdowns_shown(&mut s), (false, false), "setup: hidden");
    redraw(&mut s);
    buttons::click(&mut s, NEW);
    s.settle();
    assert_eq!(dropdowns_shown(&mut s), (true, true), "a new session shows them");
    send(&mut s, "新しいセッションの一つ目");
    assert_eq!(dropdowns_shown(&mut s), (false, false), "and they hide after its first answer");
}

/// The window's picture, as a function from a point (logical pixels) to its colour.
struct Picture {
    width: u32,
    scale: f32,
    pixels: Vec<u8>,
}

impl Picture {
    fn take(s: &mut Scenario) -> Self {
        let (width, pixels) = s.picture();
        let scale = width as f32 / 1200.;
        Self { width, scale, pixels }
    }
    fn at(&self, x: f32, y: f32) -> [i32; 3] {
        let (x, y) = ((x * self.scale) as u32, (y * self.scale) as u32);
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i] as i32, self.pixels[i + 1] as i32, self.pixels[i + 2] as i32]
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

/// How many points of the middle half of `b` differ from `ground` (an icon's ink).
fn ink(p: &Picture, b: &Bounds<Pixels>, ground: [i32; 3]) -> usize {
    let (l, t, w, h) = (f(b.left()), f(b.top()), f(b.size.width), f(b.size.height));
    let mut n = 0;
    let mut y = t + h * 0.25;
    while y < t + h * 0.75 {
        let mut x = l + w * 0.25;
        while x < l + w * 0.75 {
            if distance(p.at(x, y), ground) > 60 {
                n += 1;
            }
            x += 1.;
        }
        y += 1.;
    }
    n
}

/// P1 (R7, R8, R12): in light and dark, the four buttons have an icon drawn (ink in their middle); the attach button has no label (it is about as wide as high) and no frame: the middle of its top
/// and left edges is the colour just outside it.
fn p1_icons_light_dark() {
    let _probe = buttons::Probe::new();
    for dark in [false, true] {
        let f0 = fake(0);
        let mut s = open_with(&f0);
        s.with_app(|app| crate::palette::follow(if dark { WindowAppearance::Dark } else { WindowAppearance::Light }, None, app));
        s.settle();
        let all: Vec<(&str, Bounds<Pixels>)> = [NEW, ATTACH, MODELS, GEAR].into_iter().map(|id| (id, bounds(&mut s, id))).collect();
        let p = Picture::take(&mut s);
        for (id, b) in &all {
            // The ground: just above the button (the gap over the input, or the title row's ground over the new session's button).
            let ground = p.at(f(b.left()) + f(b.size.width) / 2., f(b.top()) - 2.);
            assert!(ink(&p, b, ground) >= 4, "dark {dark}: {id} has its icon drawn");
        }
        let a = all[1].1;
        let (w, h) = (f(a.size.width), f(a.size.height));
        assert!(w <= h * 1.3 + 2., "dark {dark}: the attach button is an icon, no label: {w} x {h}");
        let outside = p.at(f(a.left()) + w / 2., f(a.top()) - 2.);
        for (side, at) in [("top", p.at(f(a.left()) + w / 2., f(a.top()) + 0.5)), ("left", p.at(f(a.left()) + 0.5, f(a.top()) + h / 2.))] {
            assert!(distance(at, outside) <= 12, "dark {dark}: no frame at the {side} edge ({at:?} / {outside:?})");
        }
        s.screenshot(&format!("k0207-bottom-{}", if dark { "dark" } else { "light" }));
        s.with_app(|app| crate::palette::follow(WindowAppearance::Light, None, app));
        drop(s);
    }
}

/// P2 (R9, R10, R11): under the input, ＋, the model's icon and the gear are in one row, in that order left to right; the gear opens the settings on the AI page; the model's icon opens the list
/// of the models (the model in use and the line to type another are drawn).
fn p2_bottom_row() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    let (a, m, g) = (bounds(&mut s, ATTACH), bounds(&mut s, MODELS), bounds(&mut s, GEAR));
    assert!((middle_y(&a) - middle_y(&m)).abs() <= 4. && (middle_y(&m) - middle_y(&g)).abs() <= 4., "one row: {a:?} {m:?} {g:?}");
    assert!(f(a.right()) <= f(m.left()) + 0.5 && f(m.right()) <= f(g.left()) + 0.5, "＋, the model, the gear: {a:?} {m:?} {g:?}");
    let input = bounds(&mut s, "ai-panel-input");
    assert!(f(a.top()) >= f(input.bottom()) - 0.5, "under the input");
    crate::scenario::forget_drawn_texts();
    buttons::click(&mut s, MODELS);
    s.settle();
    let texts = crate::scenario::drawn_texts();
    let other = crate::i18n::text("shell.ai.panel.model-other").to_string();
    // (The model's name is drawn at the top too, so its layout may come from the cache; 「その他」 is only in the list.)
    assert!(texts.iter().any(|t| t.contains(&other)), "the list of the models is open: {texts:?}");
    s.key("escape");
    s.settle();
    redraw(&mut s);
    buttons::click(&mut s, GEAR);
    s.settle();
    assert_eq!(s.with(|e, _| e.settings.as_ref().map(|d| d.category)), Some(crate::settings_dialog::CATEGORY_AI), "the settings on the AI page");
}

/// M1 (R13, K0061): at 390 wide the panel's new session, ＋, model, gear and ✕ are inside the window.
fn m1_narrow() {
    let _probe = buttons::Probe::new();
    let f0 = fake(0);
    let mut s = open_with(&f0);
    s.size(390., 800.);
    s.settle();
    for id in [NEW, ATTACH, MODELS, GEAR] {
        let b = bounds(&mut s, id);
        assert!(f(b.left()) >= 0. && f(b.right()) <= 390.5 && f(b.top()) >= 0. && f(b.bottom()) <= 800.5, "{id} is inside: {b:?}");
    }
    s.screenshot("k0207-390");
}

/// N4 (R17, the commander's answer 1): pressed while an answer is coming (the fake answers after 3 s), the new session stops the send and empties the conversation; the answer that comes later is
/// not put in it.
fn n4_while_busy() {
    let _probe = buttons::Probe::new();
    let slow = FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": MODEL }] }).to_string(), vec![]);
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
        (200, format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content":"遅い答え"}}]})), vec![])
    }));
    let mut s = open_with(&slow);
    s.update(|e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value("長い質問", window, cx));
        }
        e.ai_send(window, cx);
    });
    s.wait(300);
    assert!(s.with(|e, _| e.ai_chat.is_busy()), "setup: the answer is coming");
    redraw(&mut s);
    buttons::click(&mut s, NEW);
    s.settle();
    assert!(!s.with(|e, _| e.ai_chat.is_busy()), "the send is stopped");
    assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "the conversation is empty");
    s.wait(4000);
    s.settle();
    assert!(s.with(|e, _| e.ai_chat.messages.iter().all(|m| !m.text.contains("遅い答え"))), "the late answer is not put in the new session");
}

/// H5 (R18, the commander's answer 2): through the host (ibisWorks), the panel's top has the host's name and neither the connection's nor the model's dropdown (the host decides them, as the code
/// does now); the bottom follows the same rule: no model's icon, no gear. The new session's button and ＋ are there.
fn h5_host() {
    use crate::ai::host_chat::HostEvent;
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::rc::Rc;
    let _probe = buttons::Probe::new();
    crate::ai::connection::replace_vault_for_scenarios();
    let mem = MemoryHost::new();
    mem.set_ai(AiStatus { enabled: true, label: Some("K0207 host".into()), destination: Some("works.example.jp".into()), max_chars: None }, |_| vec![HostEvent::Text("了解".into()), HostEvent::Done]);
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
    redraw(&mut s);
    assert!(crate::ai::host_ai::available() && crate::ai::host_ai::label().as_deref() == Some("K0207 host") && s.with(|e, _| e.ai_panel.is_some()), "setup: the host's panel is open");
    assert!(buttons::bounds(TOP_CONNECTION).is_none() && buttons::bounds(TOP_MODEL).is_none(), "setup: the top has no dropdowns through the host (as now)");
    assert!(buttons::bounds(NEW).is_some(), "the new session's button");
    assert!(cfg!(target_family = "wasm") || buttons::bounds(ATTACH).is_some(), "＋");
    assert!(buttons::bounds(MODELS).is_none(), "no model's icon: the host decides the model");
    assert!(buttons::bounds(GEAR).is_none(), "no gear: the host decides the connection");
    drop(s);
    host::uninstall();
}
