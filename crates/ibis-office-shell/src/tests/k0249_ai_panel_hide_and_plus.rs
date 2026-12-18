// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0249 (design `tasks/doc/test-design/K0249.md`):
//! - Hide the top model dropdown (`ai-panel-model`) as soon as the AI responds (including while streaming
//!   the first response chunks, and keep it hidden on non-connection local errors after a response);
//! - Keep the bottom model picker (`ai-panel-models`) working for switching models;
//! - Restore the top model dropdown on a new session and hide it again when the AI responds;
//! - Use the `+` icon (`Material("add")`) for the new-session button (`ai-panel-new-session`) at the right
//!   end of the sidebar title bar (left of `×`), without breaking untouched states or existing K0207 / K0229 behavior.
//!
//! All network calls stay on `127.0.0.1` (local fake / gated SSE server) with an isolated `IBIS_SETTINGS_DIR`.
use super::{Scenario, button_probe as buttons};
use crate::ai::chat::ChatMsg;
use crate::ai::client::fake::{FakeAi, Recorded};
use gpui_kit::*;
use serde_json::{Value, json};
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// All K0249 scenarios (T1–T5).
pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::k0249_t1_top_model_hides_as_soon_as_ai_responds_while_streaming",
            t1_hide_as_soon_as_streaming_responds,
        ),
        (
            "shell::k0249_t2_non_connection_error_keeps_top_model_hidden_and_bottom_picker_switches_model",
            t2_non_connection_error_and_bottom_switch,
        ),
        (
            "shell::k0249_t3_new_session_restores_top_model_and_stop_before_vs_after_response",
            t3_new_session_and_stop_boundaries,
        ),
        (
            "shell::k0249_t4_new_session_button_draws_plus_icon_in_light_dark_and_narrow",
            t4_plus_icon_light_dark_narrow_and_screens,
        ),
        (
            "shell::k0249_t5_untouched_states_connection_error_host_other_window_and_other_sidebar",
            t5_untouched_states,
        ),
    ]
}

const CONNECTION: &str = "K0249接続";
const MODEL_A: &str = "k0249-model-a";
const MODEL_B: &str = "k0249-model-b";
const NEW: &str = "ai-panel-new-session";
const ATTACH: &str = "ai-panel-attach";
const MODELS: &str = "ai-panel-models";
const GEAR: &str = "ai-panel-ai-settings";
const CLOSE: &str = "panel-close";
const TOP_CONNECTION: &str = "ai-panel-connection";
const TOP_MODEL: &str = "ai-panel-model";

/// Isolated settings directory for this scenario (restored on drop).
struct Fresh {
    dir: std::path::PathBuf,
}

impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: scenarios run sequentially on the main thread.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Self { dir }
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        // SAFETY: scenarios run sequentially on the main thread.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Clone, Copy)]
enum GateMode {
    /// Hold the connection open before sending any response bytes (for stop-before-response).
    HoldBeforeFirstChunk,
    /// Flush the first SSE text chunk immediately, then hold the stream open until released.
    HoldAfterFirstChunk,
    /// Respond normally and finish immediately.
    Immediate,
}

/// Deterministic local SSE server on `127.0.0.1:0` so scenarios can inspect the UI while a response is mid-stream.
struct GatedSse {
    port: u16,
    release: Arc<AtomicBool>,
    first_chunk_sent: Arc<AtomicBool>,
    posts: Arc<AtomicUsize>,
    mode: Arc<AtomicUsize>,
}

impl GatedSse {
    fn encode(mode: GateMode) -> usize {
        match mode {
            GateMode::HoldBeforeFirstChunk => 0,
            GateMode::HoldAfterFirstChunk => 1,
            GateMode::Immediate => 2,
        }
    }

    fn start(initial: GateMode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind gated sse");
        let port = listener.local_addr().expect("local addr").port();
        let release = Arc::new(AtomicBool::new(false));
        let first_chunk_sent = Arc::new(AtomicBool::new(false));
        let posts = Arc::new(AtomicUsize::new(0));
        let mode = Arc::new(AtomicUsize::new(Self::encode(initial)));
        let (rel, sent, pcount, m) = (release.clone(), first_chunk_sent.clone(), posts.clone(), mode.clone());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let (rel, sent, pcount, m) = (rel.clone(), sent.clone(), pcount.clone(), m.clone());
                std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    let head_end = loop {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break at + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
                    let first_line = head.lines().next().unwrap_or("");
                    let method = first_line.split_whitespace().next().unwrap_or("");
                    let content_len = head
                        .lines()
                        .filter_map(|l| l.split_once(':'))
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    while buf.len() < head_end + content_len {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                    }
                    if method != "POST" {
                        let body = json!({ "data": [{ "id": MODEL_A }, { "id": MODEL_B }] }).to_string();
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                        return;
                    }
                    pcount.fetch_add(1, Ordering::SeqCst);
                    let cur_mode = m.load(Ordering::SeqCst);
                    if cur_mode == 0 {
                        // Hold before sending any SSE payload until released or timed out.
                        let deadline = Instant::now() + Duration::from_secs(10);
                        while !rel.load(Ordering::SeqCst) && Instant::now() < deadline {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        let sse = format!(
                            "data: {}\n\ndata: [DONE]\n\n",
                            json!({"choices":[{"delta":{"content":"遅延応答"}}]})
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{sse}"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                        return;
                    }
                    let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
                    let first = format!(
                        "data: {}\n\n",
                        json!({"choices":[{"delta":{"content":"最初のレスポンスです。"}}]})
                    );
                    if stream.write_all(headers.as_bytes()).is_err()
                        || stream.write_all(first.as_bytes()).is_err()
                        || stream.flush().is_err()
                    {
                        return;
                    }
                    sent.store(true, Ordering::SeqCst);
                    if cur_mode == 1 {
                        let deadline = Instant::now() + Duration::from_secs(10);
                        while !rel.load(Ordering::SeqCst) && Instant::now() < deadline {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    let rest = format!(
                        "data: {}\n\ndata: [DONE]\n\n",
                        json!({"choices":[{"delta":{"content":"続きの本文。"}}]})
                    );
                    let _ = stream.write_all(rest.as_bytes());
                    let _ = stream.flush();
                });
            }
        });
        Self { port, release, first_chunk_sent, posts, mode }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    fn set_mode(&self, mode: GateMode) {
        self.first_chunk_sent.store(false, Ordering::SeqCst);
        self.release.store(false, Ordering::SeqCst);
        self.mode.store(Self::encode(mode), Ordering::SeqCst);
    }

    fn release_stream(&self) {
        self.release.store(true, Ordering::SeqCst);
    }
}

impl Drop for GatedSse {
    fn drop(&mut self) {
        self.release.store(true, Ordering::SeqCst);
    }
}

fn fake_two_models() -> FakeAi {
    FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": MODEL_A }, { "id": MODEL_B }] }).to_string(), vec![]);
        }
        (
            200,
            format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":{"content":"了解しました"}}]})
            ),
            vec![],
        )
    }))
}

fn setup_connection(url: &str) {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k249".into(),
        name: CONNECTION.into(),
        service: Service::Compat,
        base_url: url.to_string(),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k249");
    connection::set_last_model("k249", MODEL_A);
    connection::set_apply_mode(ApplyMode::Auto);
}

fn open_panel_on(url: &str, file: &str) -> Scenario {
    setup_connection(url);
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn start_send(s: &mut Scenario, words: &str) {
    crate::scenario::forget_drawn_texts();
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
}

fn wait_idle(s: &mut Scenario) {
    for _ in 0..300 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("AI chat did not finish");
}

fn send_and_wait(s: &mut Scenario, words: &str) {
    start_send(s, words);
    wait_idle(s);
}

fn redraw(s: &mut Scenario) {
    buttons::clear();
    crate::scenario::forget_drawn_texts();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn top_model_shown(s: &mut Scenario) -> bool {
    redraw(s);
    buttons::bounds(TOP_MODEL).is_some()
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

/// Wait until the gated SSE server has flushed its first chunk and the UI has polled and rendered it while still streaming.
fn wait_until_streaming_responded(s: &mut Scenario, sse: &GatedSse) {
    for _ in 0..200 {
        s.wait(40);
        s.settle();
        std::thread::sleep(Duration::from_millis(15));
        if sse.first_chunk_sent.load(Ordering::SeqCst) {
            let texts = crate::scenario::drawn_texts();
            if texts.iter().any(|t| t.contains("最初のレスポンス")) {
                return;
            }
        }
    }
    panic!(
        "first streaming chunk did not appear in the panel while streaming (sent={}, busy={}, texts={:?})",
        sse.first_chunk_sent.load(Ordering::SeqCst),
        s.with(|e, _| e.ai_chat.is_busy()),
        crate::scenario::drawn_texts(),
    );
}

/// T1 (R1, R2): The top model dropdown is visible initially, hides as soon as the AI starts responding
/// (while the first response is still streaming, before `[DONE]`), and stays hidden after completion
/// while the bottom model picker stays visible.
fn t1_hide_as_soon_as_streaming_responds() {
    let _fresh = Fresh::new("k0249_t1");
    let _probe = buttons::Probe::new();
    let sse = GatedSse::start(GateMode::HoldAfterFirstChunk);
    let mut s = open_panel_on(&sse.url(), "test/editing/xlsx-sales.xlsx");

    assert!(top_model_shown(&mut s), "R1: top model dropdown is shown before first ask");

    start_send(&mut s, "K0249 ストリーミング開始確認");
    wait_until_streaming_responded(&mut s, &sse);

    assert!(s.with(|e, _| e.ai_chat.is_busy()), "setup: response is still streaming (not finished yet)");
    assert!(
        !top_model_shown(&mut s),
        "R2: top model dropdown must hide as soon as the AI responds (while streaming)"
    );
    redraw(&mut s);
    assert!(buttons::bounds(MODELS).is_some(), "R4: bottom model picker stays visible during streaming");

    sse.release_stream();
    wait_idle(&mut s);

    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "no error after completion");
    assert!(!top_model_shown(&mut s), "R2: top model dropdown remains hidden after completion");
    redraw(&mut s);
    assert!(buttons::bounds(MODELS).is_some(), "R4: bottom model picker remains visible after completion");
}

/// T2 (R3, R4): After the AI has responded and the top model dropdown is hidden, switching models via the
/// bottom model picker (`ai-panel-models`) actually sends the next request with the newly selected model;
/// and a subsequent non-connection local error (e.g. send-limit exceeded) must not re-show the top model dropdown.
fn t2_non_connection_error_and_bottom_switch() {
    let _fresh = Fresh::new("k0249_t2");
    let _probe = buttons::Probe::new();
    let f0 = fake_two_models();
    let mut s = open_panel_on(&format!("{}/v1", f0.url()), "test/editing/xlsx-sales.xlsx");

    // Let model list load from FakeAi `/models`.
    for _ in 0..40 {
        s.wait(25);
        std::thread::sleep(Duration::from_millis(10));
        if crate::ai::models::choices(&crate::ai::connection::selected().unwrap()).iter().any(|m| m == MODEL_B) {
            break;
        }
    }

    assert!(top_model_shown(&mut s), "setup: top model shown initially");
    send_and_wait(&mut s, "1回目の質問");
    assert!(!top_model_shown(&mut s), "setup: top model hidden after first response");

    // R4: Switch model from the bottom model picker (`ai-panel-models`) and verify the next POST uses MODEL_B.
    redraw(&mut s);
    buttons::click(&mut s, MODELS);
    s.settle();
    s.key("down");
    s.key("enter");
    s.settle();

    let selected = crate::ai::connection::selected().expect("connection selected");
    let default = crate::ai::connection::default_model_of(&selected);
    let in_use = crate::ai::models::model_in_use(&selected, &default);
    assert_eq!(in_use, MODEL_B, "R4: bottom model picker switched model to {MODEL_B}");

    send_and_wait(&mut s, "2回目の質問");
    let posts: Vec<Value> = f0
        .all()
        .into_iter()
        .filter(|r| r.method == "POST")
        .map(|r| serde_json::from_str(&r.body).expect("json body"))
        .collect();
    assert!(posts.len() >= 2, "two POST requests recorded");
    assert_eq!(posts[0]["model"].as_str(), Some(MODEL_A), "first ask used initial model");
    assert_eq!(posts[1]["model"].as_str(), Some(MODEL_B), "R4: second ask used model switched from bottom picker");

    // R3: Trigger a non-connection local error (`shell.ai.error.too-long`) in this already-responded session.
    crate::settings::set("app.ai.send-limit", "1000");
    let huge = "あ".repeat(1500);
    start_send(&mut s, &huge);
    s.settle();
    assert_eq!(
        s.with(|e, _| e.ai_chat.error().map(|err| err.summary)),
        Some("shell.ai.error.too-long"),
        "setup: local too-long error triggered"
    );
    assert!(
        !top_model_shown(&mut s),
        "R3: non-connection local error after AI response must not bring back the top model dropdown"
    );
    redraw(&mut s);
    assert!(buttons::bounds(MODELS).is_some(), "R4: bottom model picker stays visible");
}

/// T3 (R5, R6): Edge cases around stop timing and new session reset:
/// 1) Stopping BEFORE any AI response arrives leaves the top model dropdown visible (AI has not responded yet).
/// 2) Receiving a response chunk hides it immediately; stopping mid-stream keeps it hidden.
/// 3) Clicking the new-session button (`ai-panel-new-session`) restores the top model dropdown,
///    and the next AI response hides it again.
fn t3_new_session_and_stop_boundaries() {
    let _fresh = Fresh::new("k0249_t3");
    let _probe = buttons::Probe::new();
    let sse = GatedSse::start(GateMode::HoldBeforeFirstChunk);
    let mut s = open_panel_on(&sse.url(), "test/editing/xlsx-sales.xlsx");

    assert!(top_model_shown(&mut s), "setup: initially shown");

    // Edge case 1: Stop before any AI response bytes arrive.
    start_send(&mut s, "応答前に止める質問");
    for _ in 0..80 {
        s.wait(25);
        std::thread::sleep(Duration::from_millis(10));
        if sse.posts.load(Ordering::SeqCst) >= 1 && s.with(|e, _| e.ai_chat.is_busy()) {
            break;
        }
    }
    assert!(s.with(|e, _| e.ai_chat.is_busy()), "setup: request is in flight");
    s.update(|e, _, cx| e.ai_stop(cx));
    s.settle();
    assert!(!s.with(|e, _| e.ai_chat.is_busy()), "stopped");
    assert!(
        top_model_shown(&mut s),
        "R6: stopping before any AI response arrived must keep the top model dropdown visible"
    );

    // Edge case 2: Response starts streaming -> hides immediately -> stopping mid-stream keeps it hidden.
    sse.set_mode(GateMode::HoldAfterFirstChunk);
    start_send(&mut s, "途中で止める質問");
    wait_until_streaming_responded(&mut s, &sse);
    assert!(
        !top_model_shown(&mut s),
        "R2: top model dropdown hides as soon as first response chunk arrives"
    );
    s.update(|e, _, cx| e.ai_stop(cx));
    s.settle();
    sse.release_stream();
    assert!(
        !top_model_shown(&mut s),
        "R6: stopping after partial AI response arrived keeps the top model dropdown hidden"
    );

    // R5: New session restores the top model dropdown, and next response hides it again.
    redraw(&mut s);
    buttons::click(&mut s, NEW);
    s.settle();
    assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "new session emptied messages");
    assert!(top_model_shown(&mut s), "R5: new session restores the top model dropdown");

    sse.set_mode(GateMode::Immediate);
    send_and_wait(&mut s, "新しいセッションの質問");
    assert!(!top_model_shown(&mut s), "R5: top model dropdown hides again once AI responds in the new session");
}

struct Picture {
    width: u32,
    scale: f32,
    pixels: Vec<u8>,
}

impl Picture {
    fn take(s: &mut Scenario, logical_width: f32) -> Self {
        let (width, pixels) = s.picture();
        let scale = width as f32 / logical_width;
        Self { width, scale, pixels }
    }

    fn at(&self, x: f32, y: f32) -> [i32; 3] {
        let (x, y) = ((x * self.scale) as u32, (y * self.scale) as u32);
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i] as i32, self.pixels[i + 1] as i32, self.pixels[i + 2] as i32]
    }
}

fn color_distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

/// Sample a 16x16 ink mask over the inner 64% of a button (comparing against the ground right above it).
fn ink_mask(p: &Picture, b: &Bounds<Pixels>, ground: [i32; 3]) -> Vec<bool> {
    let (l, t, w, h) = (f(b.left()), f(b.top()), f(b.size.width), f(b.size.height));
    let mut mask = Vec::with_capacity(16 * 16);
    for gy in 0..16 {
        let y = t + h * (0.18 + 0.64 * (gy as f32 + 0.5) / 16.0);
        for gx in 0..16 {
            let x = l + w * (0.18 + 0.64 * (gx as f32 + 0.5) / 16.0);
            mask.push(color_distance(p.at(x, y), ground) > 50);
        }
    }
    mask
}

fn jaccard(a: &[bool], b: &[bool]) -> f32 {
    let inter = a.iter().zip(b).filter(|(x, y)| **x && **y).count() as f32;
    let uni = a.iter().zip(b).filter(|(x, y)| **x || **y).count() as f32;
    if uni == 0.0 { 0.0 } else { inter / uni }
}

/// T4 (R7, R8): In light and dark themes, `ai-panel-new-session` at the right end of the title bar (left of `×`)
/// renders the `+` (`add`) icon — matching the `+` attach button's glyph shape — with no text label and no frame;
/// it stays inside the window at narrow width 390 and works across DOCX / XLSX / PPTX without breaking K0229 `×`.
fn t4_plus_icon_light_dark_narrow_and_screens() {
    let _fresh = Fresh::new("k0249_t4");
    let _probe = buttons::Probe::new();
    let f0 = fake_two_models();

    for dark in [false, true] {
        let mut s = open_panel_on(&format!("{}/v1", f0.url()), "test/editing/xlsx-sales.xlsx");
        s.with_app(|app| {
            crate::palette::follow(if dark { WindowAppearance::Dark } else { WindowAppearance::Light }, None, app)
        });
        s.settle();

        let new_b = bounds(&mut s, NEW);
        let close_b = bounds(&mut s, CLOSE);
        let attach_b = bounds(&mut s, ATTACH);

        // Placement: title row, right end, immediately left of `×`.
        assert!((middle_y(&new_b) - middle_y(&close_b)).abs() <= 4., "dark {dark}: in title row: {new_b:?} {close_b:?}");
        assert!(f(new_b.right()) <= f(close_b.left()) + 0.5, "dark {dark}: left of ×");
        assert!(f(close_b.left()) - f(new_b.right()) <= 12., "dark {dark}: adjacent to ×");

        // Icon-only (no text label) and frameless (ghost).
        let (nw, nh) = (f(new_b.size.width), f(new_b.size.height));
        assert!(nw <= nh * 1.3 + 2., "dark {dark}: icon-only (no label): {nw} x {nh}");

        let pic = Picture::take(&mut s, 1200.);
        let new_ground = pic.at(f(new_b.left()) + nw / 2., f(new_b.top()) - 2.);
        let attach_ground = pic.at(f(attach_b.left()) + f(attach_b.size.width) / 2., f(attach_b.top()) - 2.);

        for (side, at) in [
            ("top", pic.at(f(new_b.left()) + nw / 2., f(new_b.top()) + 0.5)),
            ("left", pic.at(f(new_b.left()) + 0.5, f(new_b.top()) + nh / 2.)),
        ] {
            assert!(
                color_distance(at, new_ground) <= 12,
                "dark {dark}: frameless at {side} edge ({at:?} vs {new_ground:?})"
            );
        }

        // Visual glyph check: `ai-panel-new-session` draws the `+` (`add`) icon just like `ai-panel-attach`.
        let new_mask = ink_mask(&pic, &new_b, new_ground);
        let attach_mask = ink_mask(&pic, &attach_b, attach_ground);
        let new_ink = new_mask.iter().filter(|b| **b).count();
        let attach_ink = attach_mask.iter().filter(|b| **b).count();
        assert!(new_ink >= 8 && attach_ink >= 8, "dark {dark}: both icons drawn (new={new_ink}, attach={attach_ink})");
        let sim = jaccard(&new_mask, &attach_mask);
        assert!(
            sim >= 0.75,
            "R7 (dark {dark}): new-session icon must match the `+` (`add`) glyph of attach (jaccard={sim:.3}, new_ink={new_ink}, attach_ink={attach_ink})"
        );

        s.with_app(|app| crate::palette::follow(WindowAppearance::Light, None, app));
        drop(s);
    }

    // Narrow window (390 px, K0061) and 3 screens (DOCX / XLSX / PPTX) + K0229 `×` close.
    for file in [
        "test/editing/docx-report.docx",
        "test/editing/xlsx-sales.xlsx",
        "test/editing/pptx-plan.pptx",
    ] {
        let mut s = open_panel_on(&format!("{}/v1", f0.url()), file);
        s.size(390., 800.);
        s.settle();
        for id in [NEW, CLOSE, MODELS] {
            let b = bounds(&mut s, id);
            assert!(
                f(b.left()) >= 0. && f(b.right()) <= 390.5 && f(b.top()) >= 0. && f(b.bottom()) <= 800.5,
                "{file}: {id} inside narrow 390px window: {b:?}"
            );
        }
        // K0229: clicking `×` closes the AI panel cleanly.
        redraw(&mut s);
        buttons::click(&mut s, CLOSE);
        s.settle();
        assert!(!s.with(|e, _| e.ai_panel_is_open()), "{file}: × closes AI panel cleanly");
    }
}

/// T5 (R8 untouched-state guard):
/// - Connection error on the first ask keeps the top model dropdown visible (K0207 H2);
/// - Another window's AI panel state (top model visibility and conversation) is independent;
/// - Host-mediated AI (`MemoryHost`) still shows new-session and omits top/bottom model pickers (K0207 H5).
fn t5_untouched_states() {
    use crate::ai::host_chat::HostEvent;
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::rc::Rc;

    let _fresh = Fresh::new("k0249_t5");
    let _probe = buttons::Probe::new();

    // 1. Unreachable connection error keeps top dropdowns visible.
    {
        let mut s = open_panel_on("http://127.0.0.1:9/v1", "test/editing/xlsx-sales.xlsx");
        send_and_wait(&mut s, "接続エラー確認");
        assert!(s.with(|e, _| e.ai_chat.error().is_some()), "connection error recorded");
        assert!(top_model_shown(&mut s), "K0207 H2: connection error keeps top model dropdown");
    }

    // 2. Per-window independence: responding in window A does not hide top model in untouched window B.
    {
        let _separate = crate::settings::MultipleFilesModeGuard::separate_windows();
        let f0 = fake_two_models();
        let mut s = open_panel_on(&format!("{}/v1", f0.url()), "test/editing/xlsx-sales.xlsx");
        send_and_wait(&mut s, "表計算の窓で応答");
        assert!(!top_model_shown(&mut s), "window A hid top model after response");

        let path = crate::scenario::repo_root().join("test/editing/docx-report.docx");
        s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx));
        s.wait(1500);
        s.settle();
        assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Document), "switched to document window");
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        assert!(top_model_shown(&mut s), "untouched window B still shows top model dropdown");

        // Pressing new session in window B leaves window A's conversation intact.
        s.update(|e, _, cx| {
            e.ai_chat.messages = vec![ChatMsg::user("一時メッセージ")];
            cx.notify();
        });
        redraw(&mut s);
        buttons::click(&mut s, NEW);
        s.settle();
        assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "window B cleared");
        assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Workbook), "back to workbook window");
        assert_eq!(s.with(|e, _| e.ai_chat.messages.len()), 2, "window A conversation untouched");
    }

    // 3. Host-mediated AI omits both top and bottom model pickers while keeping new-session.
    {
        crate::ai::connection::replace_vault_for_scenarios();
        let mem = MemoryHost::new();
        mem.set_ai(
            AiStatus {
                enabled: true,
                label: Some("K0249 host".into()),
                destination: Some("works.example.jp".into()),
                max_chars: None,
            },
            |_| vec![HostEvent::Text("了解".into()), HostEvent::Done],
        );
        let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
        host::install(Rc::new(mem), caps, HostOptions::default());
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, _, cx| e.host_refresh_ai(cx));
        for _ in 0..100 {
            if host::ai_status().is_some() {
                break;
            }
            s.wait(20);
        }
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        redraw(&mut s);
        assert!(buttons::bounds(TOP_CONNECTION).is_none() && buttons::bounds(TOP_MODEL).is_none(), "host has no top dropdowns");
        assert!(buttons::bounds(NEW).is_some(), "host keeps new-session button");
        assert!(buttons::bounds(MODELS).is_none() && buttons::bounds(GEAR).is_none(), "host has no bottom model/gear");
        drop(s);
        host::uninstall();
    }
}
