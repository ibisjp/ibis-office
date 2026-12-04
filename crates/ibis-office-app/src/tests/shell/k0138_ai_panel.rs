// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0138, the AI panel (designs `K0138-ai-scroll-to-bottom.md` S1 to S11, `K0138-ai-auto-apply.md` P1 to P6, L1 to L3): the 「いちばん下へ」 button and the motion that takes the conversation to its end, and the
//! sources' one place of the default of applying and of the motion.
use super::Scenario;
use ibis_office_shell::ai::chat::ChatMsg;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0138_s1_the_button_is_there_only_when_the_conversation_can_scroll_down", button_only_when_it_can_scroll),
        ("shell::k0138_s4_s6_the_conversation_glides_to_its_end_speeding_up_and_the_person_wins", glide_and_the_person_wins),
        ("shell::k0138_s5_s11_p6_one_motion_one_send_one_default", one_place_each),
        ("shell::k0138_r1_r2_r5_the_progress_line_counts_from_one_and_goes_when_the_work_ends", progress_line),
        ("shell::k0138_r7_the_glide_is_a_third_of_a_second", glide_time),
        ("shell::k0138_w1_w4_the_busy_mark_is_one_drawn_ring_used_in_both_waits", busy_mark_rule),
    ]
}

/// The panel with a connection (without one it shows the guide and has no conversation to scroll): a fake connection in the scenario's own settings (nothing is sent; the address is a port nobody listens on).
fn open_panel() -> Scenario {
    use ibis_office_shell::ai::connection::{self, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k38p".into(), name: "k38p".into(), service: Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k38p");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn fill(s: &mut Scenario, count: usize) {
    s.update(move |e, _, cx| {
        for n in 0..count {
            e.ai_chat.messages.push(if n % 2 == 0 { ChatMsg::user(format!("質問 {n}")) } else { ChatMsg::assistant(format!("### 答え {n}\n\n- 一つめ\n- 二つめ\n\n本文 {n}")) });
        }
        cx.notify();
    });
    for _ in 0..4 {
        s.settle();
    }
}

fn offset(s: &mut Scenario) -> f32 {
    s.with(|e, _| f32::from(e.ai_chat.scroll.offset().y))
}

fn can_scroll_down(s: &mut Scenario) -> bool {
    s.with(|e, _| e.ai_can_scroll_down())
}

/// S1: a short conversation has nothing below: no button. A long one, at the top, can scroll down: the button. At the end (within a pixel): none again.
fn button_only_when_it_can_scroll() {
    let mut s = open_panel();
    assert!(!can_scroll_down(&mut s), "an empty conversation has no button");
    fill(&mut s, 2);
    assert!(!can_scroll_down(&mut s), "a short one has none");
    fill(&mut s, 40);
    s.update(|e, _, cx| {
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
        cx.notify();
    });
    s.settle();
    let (max, at, bounds) = s.with(|e, _| (e.ai_chat.scroll.max_offset(), e.ai_chat.scroll.offset(), e.ai_chat.scroll.bounds()));
    assert!(can_scroll_down(&mut s), "at the top of a long conversation: the button (max {max:?}, at {at:?}, bounds {bounds:?})");
    s.update(|e, _, cx| {
        let end = -e.ai_chat.scroll.max_offset().y;
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), end));
        cx.notify();
    });
    s.settle();
    assert!(!can_scroll_down(&mut s), "at the end: no button");
    s.update(|e, _, cx| {
        let end = -e.ai_chat.scroll.max_offset().y;
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), end + gpui_kit::px(40.)));
        cx.notify();
    });
    s.settle();
    assert!(can_scroll_down(&mut s), "a little above the end: the button");
}

/// S4, S6: the button takes the view to its end, each frame's step larger than the one before; the button is gone at the end. A person who moves the view in the middle stops the motion.
fn glide_and_the_person_wins() {
    let mut s = open_panel();
    fill(&mut s, 60);
    s.update(|e, _, cx| {
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
        cx.notify();
    });
    s.settle();
    assert!(can_scroll_down(&mut s));
    let end = s.with(|e, _| -f32::from(e.ai_chat.scroll.max_offset().y));
    s.update(|e, window, cx| e.ai_scroll_to_bottom(window, cx));
    let mut positions = vec![offset(&mut s)];
    for _ in 0..60 {
        s.wait(15);
        positions.push(offset(&mut s));
        if (*positions.last().unwrap() - end).abs() < 0.5 {
            break;
        }
    }
    s.settle();
    let last = *positions.last().unwrap();
    assert!((last - end).abs() < 1.0, "the view is at its end: {last} of {end}");
    assert!(!can_scroll_down(&mut s), "the button is gone at the end");
    let steps: Vec<f32> = positions.windows(2).map(|w| (w[0] - w[1]).max(0.)).collect();
    let moving: Vec<f32> = steps.iter().copied().filter(|d| *d > 0.).collect();
    assert!(moving.len() >= 5, "the motion takes frames: {steps:?}");
    let half = moving.len() / 2;
    let (early, late): (f32, f32) = (moving[..half].iter().sum(), moving[moving.len() - half..].iter().sum());
    assert!(late > early * 1.5, "it speeds up: the first half covers {early}, the last half {late} ({steps:?})");
    // S6: the person moves the view in the middle of a motion: the motion stops there.
    s.update(|e, _, cx| {
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
        cx.notify();
    });
    s.settle();
    s.update(|e, window, cx| e.ai_scroll_to_bottom(window, cx));
    for _ in 0..6 {
        s.wait(15);
    }
    let mid = offset(&mut s);
    assert!(mid < 0. && mid > end + 1., "in the middle of the motion: {mid}");
    let theirs = mid + 30.;
    s.update(move |e, _, cx| {
        e.ai_chat.scroll.set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(theirs)));
        cx.notify();
    });
    for _ in 0..20 {
        s.wait(15);
    }
    assert!((offset(&mut s) - theirs).abs() < 1.0, "the motion stopped where the person put the view: {} (theirs {theirs})", offset(&mut s));
}

/// S5, S11, P6 (a source rule): the motion is `scroll_glide` only (no other file moves a scroll view by a curve of its own in the AI panel); the button and every way to send call `ai_scroll_to_bottom`; the
/// default of the applying is decided in `connection::apply_mode` and nowhere else.
fn one_place_each() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    let chat = std::fs::read_to_string(root.join("ai/chat_ui.rs")).unwrap();
    let panel = std::fs::read_to_string(root.join("ai/panel.rs")).unwrap();
    assert!(chat.contains("self.ai_chat.glide.to_end("), "the motion is the shared Glide");
    for (name, text) in [("chat_ui.rs", &chat), ("panel.rs", &panel)] {
        assert!(!text.contains("eased(") && !text.contains(".powi("), "{name} has no curve of its own");
    }
    assert_eq!(chat.matches("self.ai_scroll_to_bottom(window, cx);").count(), 1, "the send calls it once (ai_send: the one place every way to send goes through)");
    assert!(chat.contains("e.ai_scroll_to_bottom(window, cx)"), "and so does the button");
    let connection = std::fs::read_to_string(root.join("ai/connection.rs")).unwrap();
    assert!(connection.contains("_ => ApplyMode::Auto") && connection.matches("pub fn apply_mode()").count() == 1, "the default is decided in apply_mode");
    for file in ["ai/chat_ui.rs", "ai/settings_page.rs", "ai/panel.rs"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(!text.contains("app.ai.apply-mode"), "{file} does not know the key of the setting");
    }
}

/// R1, R2, R5: the progress line counts the calls of a piece of work from 1 (one more for each, no total) with what the last does in words; a new piece of work starts at 1; when the line goes nothing of it is in the
/// conversation; the panel draws it (one line) and draws without it.
fn progress_line() {
    use ibis_office_shell::ai::chat_ui::Progress;
    let mut progress: Option<Progress> = None;
    for (want, tool) in [(1, "docx_get_paragraph"), (2, "docx_insert_table"), (3, "docx_get_text"), (4, "docx_set_run_format"), (5, "docx_delete_text")] {
        Progress::step(&mut progress, tool);
        let p = progress.clone().expect("a line");
        assert_eq!(p.n, want);
        assert!(!p.doing.contains("docx") && !p.doing.contains('_') && !p.doing.contains('{') && !p.doing.is_empty(), "words, not the tool: {}", p.doing);
    }
    // The panel: the line is drawn with a count and a doing, then gone.
    let mut s = open_panel();
    fill(&mut s, 2);
    let before = s.with(|e, _| e.ai_chat.messages.len());
    s.update(|e, _, cx| {
        e.ai_chat.progress = progress.clone();
        cx.notify();
    });
    for _ in 0..3 {
        s.settle();
    }
    assert_eq!(s.with(|e, _| e.ai_chat.progress().map(|p| p.n)), Some(5));
    s.update(|e, _, cx| {
        e.ai_chat.progress = None;
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.ai_chat.messages.len()), before, "the line added nothing to the conversation");
    // The source: no line of tool calls is kept or drawn any more (one progress row, no notes).
    let chat = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/ai/chat_ui.rs")).unwrap();
    assert!(!chat.contains("ai_chat.notes") && chat.matches("d.child(progress_row(progress, accent))").count() == 1, "one progress row and no notes");
    // The row is under the scrolling conversation (not in it) and does not shrink: it is there whatever the scroll and however long the conversation.
    assert!(chat.contains("d.child(progress_row(progress, accent))") && chat.contains(".flex_none()"), "the progress row stands under the conversation and keeps its height");
}

/// R7: the motion is 300 ms whatever the distance (the constant of `scroll_glide`).
fn glide_time() {
    assert_eq!(ibis_office_shell::scroll_glide::DURATION_MS, 300);
    assert_eq!(ibis_office_shell::scroll_glide::frames() as u64 * ibis_office_shell::scroll_glide::FRAME_MS, 300);
}

/// W1 to W4 (a source rule; the fade of the arc is the unit test of `busy_mark.rs`): the busy mark is ONE part, drawn (no Material icon: `sync` and `progress_activity` are one even colour), in the accent of the
/// theme, asking for the next frame only while it is drawn; the AI panel uses it in both of its waits (the line of progress and the wait after a send, the first words ending it).
fn busy_mark_rule() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    let mark = std::fs::read_to_string(root.join("busy_mark.rs")).unwrap();
    let chat = std::fs::read_to_string(root.join("ai/chat_ui.rs")).unwrap();
    let code: String = mark.split("#[cfg(test)]").next().unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    assert!(code.contains("window.request_animation_frame()") && code.contains("paint_path"), "drawn, a frame asked for while it is drawn");
    assert!(!code.contains("chrome::icon") && !code.contains("Material(") && !code.contains("with_animation"), "no icon of Material");
    assert_eq!(chat.matches("crate::busy_mark::busy_mark(").count(), 2, "the line of progress and the wait after a send");
    assert!(chat.contains("cx.theme().primary"), "in the accent of the theme");
    assert!(!chat.contains("shell.ai.panel.waiting"), "the 「…」 of the wait is the mark now");
}
