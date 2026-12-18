// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0264: shared icon button (`icon_button` / `floating_icon_button`) and shared floating toast (`BaseEditor::show_toast`).
//! Design: `tasks/doc/test-design/K0264-icon-button-toast.md` (T01–T02, T04–T12; T03 = existing `shell::k0193_*`; T13–T15 = `scripts/lint-shared-parts.py`).
use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::*;
use ibis_doc_model::{Command, SheetCommand};

use crate::shell::ai::chat::ChatMsg;
use crate::shell::ai::connection::{self, Connection, Service, Status};
use crate::shell::chrome::{FORCED_SIDEBAR, SidebarPanel, TOAST_PROBE_ID, floating_icon_button, icon_button};
use crate::shell::dialog::DialogMode;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{Scenario, button_probe as buttons, repo_root};
use crate::xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0264_t01_shared_icon_button_variants_and_themes", t01_shared_icon_button_variants_and_themes),
        ("shell::k0264_t02_ai_copy_button_uses_shared_icon_button_and_copies", t02_ai_copy_button_uses_shared_icon_button_and_copies),
        ("shell::k0264_t04_ai_to_bottom_uses_shared_icon_button", t04_ai_to_bottom_uses_shared_icon_button),
        ("shell::k0264_t05_xlsx_names_panel_uses_shared_icon_button", t05_xlsx_names_panel_uses_shared_icon_button),
        ("shell::k0264_t06_ai_copy_button_shows_localized_toast", t06_ai_copy_button_shows_localized_toast),
        ("shell::k0264_t07_ai_copy_shortcut_toast_and_empty_noop", t07_ai_copy_shortcut_toast_and_empty_noop),
        ("shell::k0264_t08_toast_auto_dismiss_and_generation_guard", t08_toast_auto_dismiss_and_generation_guard),
        ("shell::k0264_t09_toast_does_not_steal_focus_or_block_input", t09_toast_does_not_steal_focus_or_block_input),
        ("shell::k0264_t10_toast_i18n_all_19_languages", t10_toast_i18n_all_19_languages),
        ("shell::k0264_t11_icon_button_and_toast_dark_and_narrow", t11_icon_button_and_toast_dark_and_narrow),
        ("shell::k0264_t12_copy_toast_preserves_doc_dirty_undo_and_status", t12_copy_toast_preserves_doc_dirty_undo_and_status),
    ]
}

const SAMPLE_REPLY: &str = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november";

#[derive(Default)]
struct ButtonClicks {
    ghost: usize,
    float_circle: usize,
    float_round: usize,
    disabled: usize,
}

thread_local! {
    static CLICKS: RefCell<Rc<RefCell<ButtonClicks>>> = RefCell::new(Rc::new(RefCell::new(ButtonClicks::default())));
}

/// Restores global test state (forced sidebar, language) even on panic.
struct EnvGuard {
    prev_lang: Language,
}

impl EnvGuard {
    fn new() -> Self {
        Self { prev_lang: i18n::language() }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        FORCED_SIDEBAR.with(|slot| slot.set(None));
        CLICKS.with(|c| *c.borrow_mut() = Rc::new(RefCell::new(ButtonClicks::default())));
        i18n::show(self.prev_lang);
    }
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
        let px_ = ((x * self.scale).max(0.0) as u32).min(self.width.saturating_sub(1));
        let max_y = (self.pixels.len() / (self.width as usize * 4)).saturating_sub(1) as u32;
        let py_ = ((y * self.scale).max(0.0) as u32).min(max_y);
        let i = ((py_ * self.width + px_) * 4) as usize;
        [self.pixels[i] as i32, self.pixels[i + 1] as i32, self.pixels[i + 2] as i32]
    }
}

fn diff_pixels_in(before: &Picture, after: &Picture, b: Bounds<Pixels>) -> usize {
    let x0 = f32::from(b.left()) + 2.0;
    let x1 = f32::from(b.right()) - 2.0;
    let y0 = f32::from(b.top()) + 2.0;
    let y1 = f32::from(b.bottom()) - 2.0;
    let mut changed = 0usize;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let a = before.at(x, y);
            let c = after.at(x, y);
            if (a[0] - c[0]).abs() + (a[1] - c[1]).abs() + (a[2] - c[2]).abs() > 15 {
                changed += 1;
            }
            x += 2.0;
        }
        y += 2.0;
    }
    changed
}

fn centre(b: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0))
}

fn fresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn open_ai_panel_on(file: &str) -> Scenario {
    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k264".into(),
        name: "k264".into(),
        service: Service::Compat,
        base_url: "http://127.0.0.1:9/v1".into(),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k264");
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn put_messages(s: &mut Scenario, messages: Vec<ChatMsg>) {
    s.update(move |e, _, cx| {
        e.ai_chat.messages = messages;
        cx.notify();
    });
    for _ in 0..3 {
        s.settle();
    }
}

fn select_bubble(s: &mut Scenario, index: usize) {
    fresh(s);
    let b = buttons::bounds(&format!("ai-bubble-{index}"))
        .unwrap_or_else(|| panic!("missing ai-bubble-{index} (probes: {:?})", buttons::all()));
    let from = (f32::from(b.left()) + 3.0, f32::from(b.top()) + 14.0);
    let to = (f32::from(b.right()) - 3.0, f32::from(b.bottom()) - 8.0);
    s.drag(from, to);
}

fn read_clipboard(s: &mut Scenario) -> String {
    s.with(|_, cx| cx.read_from_clipboard().and_then(|i| i.text())).unwrap_or_default()
}

fn set_clipboard(s: &mut Scenario, value: &str) {
    let value = value.to_string();
    s.update(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(value)));
}

fn set_appearance(s: &mut Scenario, appearance: WindowAppearance) {
    s.with_app(move |app| crate::shell::palette::follow(appearance, None, app));
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn render_k0264_panel(_: &mut BaseEditor, _: &mut Window, _: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let c1 = CLICKS.with(|c| c.borrow().clone());
    let c2 = c1.clone();
    let c3 = c1.clone();
    let c4 = c1.clone();
    let body = h_flex()
        .gap_3()
        .p_4()
        .child(
            icon_button("k0264-ghost", "edit")
                .tooltip("Ghost edit")
                .probe("k0264-ghost")
                .on_click(move |_, _, _| c1.borrow_mut().ghost += 1),
        )
        .child(
            floating_icon_button("k0264-float-circle", "arrow_downward")
                .circle()
                .tooltip("Float circle")
                .probe("k0264-float-circle")
                .on_click(move |_, _, _| c2.borrow_mut().float_circle += 1),
        )
        .child(
            floating_icon_button("k0264-float-round", "content_copy")
                .rounded_px(6.)
                .tooltip("Float rounded")
                .probe("k0264-float-round")
                .on_click(move |_, _, _| c3.borrow_mut().float_round += 1),
        )
        .child(
            icon_button("k0264-disabled", "delete")
                .disabled(true)
                .tooltip("Disabled delete")
                .probe("k0264-disabled")
                .on_click(move |_, _, _| c4.borrow_mut().disabled += 1),
        );
    Some(SidebarPanel { title: "K0264 IconButton".into(), body: body.into_any_element() })
}

/// T01: Shared `icon_button` (Ghost) and `floating_icon_button` (Floating Circle & Rounded)
/// hover feedback, click firing, disabled blocking, and Light/Dark rendering.
fn t01_shared_icon_button_variants_and_themes() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let clicks = Rc::new(RefCell::new(ButtonClicks::default()));
    CLICKS.with(|slot| *slot.borrow_mut() = clicks.clone());

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    FORCED_SIDEBAR.with(|slot| {
        slot.set(Some((render_k0264_panel, "k0264_icon_button", DialogMode::Modal)));
    });
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();

    for (idx, appearance) in [WindowAppearance::Light, WindowAppearance::Dark].into_iter().enumerate() {
        set_appearance(&mut s, appearance);
        fresh(&mut s);

        let b_ghost = buttons::bounds("k0264-ghost").expect("k0264-ghost bounds");
        let b_circle = buttons::bounds("k0264-float-circle").expect("k0264-float-circle bounds");
        let b_round = buttons::bounds("k0264-float-round").expect("k0264-float-round bounds");
        let b_disabled = buttons::bounds("k0264-disabled").expect("k0264-disabled bounds");
        assert!(buttons::disabled_ids().iter().any(|id| id == "k0264-disabled"), "disabled probe must be recorded");

        // Move pointer away, capture baseline, then hover ghost & floating buttons and verify visual change.
        s.hover((10.0, 10.0));
        s.settle();
        let before = Picture::take(&mut s, 1200.);
        s.hover(centre(b_ghost));
        s.settle();
        let after_ghost = Picture::take(&mut s, 1200.);
        assert!(
            diff_pixels_in(&before, &after_ghost, b_ghost) > 5,
            "appearance {appearance:?}: ghost icon_button must visually change on hover"
        );

        s.hover((10.0, 10.0));
        s.settle();
        let before_float = Picture::take(&mut s, 1200.);
        s.hover(centre(b_round));
        s.settle();
        let after_float = Picture::take(&mut s, 1200.);
        assert!(
            diff_pixels_in(&before_float, &after_float, b_round) > 5,
            "appearance {appearance:?}: floating_icon_button must visually change on hover"
        );

        // Click each button; disabled button must not fire.
        s.click(centre(b_ghost));
        s.click(centre(b_circle));
        s.click(centre(b_round));
        s.click(centre(b_disabled));
        s.settle();

        let expected = idx + 1;
        let state = clicks.borrow();
        assert_eq!(state.ghost, expected, "ghost click count");
        assert_eq!(state.float_circle, expected, "float_circle click count");
        assert_eq!(state.float_round, expected, "float_round click count");
        assert_eq!(state.disabled, 0, "disabled button must not fire on_click");
    }

    set_appearance(&mut s, WindowAppearance::Light);
}

/// T02: AI selection copy button uses shared `floating_icon_button`, highlights on hover,
/// copies the selected text on click, and keeps the selection intact.
fn t02_ai_copy_button_uses_shared_icon_button_and_copies() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-shell/src/ai/select.rs")).expect("read select.rs");
    assert!(src.contains("floating_icon_button("), "ai/select.rs must use shared floating_icon_button");
    assert!(!src.contains("div().id(BUTTON_ID)"), "ai/select.rs must not hand-write div().id(BUTTON_ID)");

    for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
        let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
        set_appearance(&mut s, appearance);
        put_messages(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(SAMPLE_REPLY)]);
        select_bubble(&mut s, 1);

        fresh(&mut s);
        let btn = buttons::bounds("ai-panel-copy-selection").expect("ai-panel-copy-selection bounds");
        assert!(f32::from(btn.size.width) >= 24.0 && f32::from(btn.size.height) >= 24.0);

        s.hover((10.0, 10.0));
        s.settle();
        let before = Picture::take(&mut s, 1200.);
        s.hover(centre(btn));
        s.settle();
        let after = Picture::take(&mut s, 1200.);
        assert!(
            diff_pixels_in(&before, &after, btn) > 5,
            "appearance {appearance:?}: ai-panel-copy-selection must visually highlight on hover"
        );

        set_clipboard(&mut s, "K0264-sentinel");
        s.click(centre(btn));
        s.settle();
        let copied = read_clipboard(&mut s);
        assert!(copied.contains("alpha bravo"), "appearance {appearance:?}: expected copied text, got {copied:?}");
        // Selection remains active after copy click (K0193 contract).
        fresh(&mut s);
        assert!(buttons::bounds("ai-panel-copy-selection").is_some(), "selection copy button should remain visible");
        set_appearance(&mut s, WindowAppearance::Light);
    }
}

/// T04: AI "scroll to bottom" button uses shared `floating_icon_button` and scrolls to the end on click.
fn t04_ai_to_bottom_uses_shared_icon_button() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-shell/src/ai/chat_ui.rs")).expect("read chat_ui.rs");
    assert!(src.contains("floating_icon_button(\"ai-panel-to-bottom\""), "chat_ui.rs must use floating_icon_button");
    assert!(!src.contains("ai-to-bottom-group"), "old hand-written ai-to-bottom-group must be removed");
    assert!(!src.contains("ai-to-bottom-pressed"), "old hand-written ai-to-bottom-pressed must be removed");

    let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
    let messages: Vec<ChatMsg> = (0..28)
        .map(|i| {
            if i % 2 == 0 {
                ChatMsg::user(format!("質問 {i}: {SAMPLE_REPLY}"))
            } else {
                ChatMsg::assistant(format!("回答 {i}: {SAMPLE_REPLY} {SAMPLE_REPLY}"))
            }
        })
        .collect();
    put_messages(&mut s, messages);

    // Scroll to the top so `ai_can_scroll_down()` becomes true.
    s.update(|e, _, cx| {
        e.ai_chat.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    s.settle();
    assert!(s.with(|e, _| e.ai_can_scroll_down()), "conversation must be scrollable down");

    fresh(&mut s);
    let btn = buttons::bounds("ai-panel-to-bottom").expect("ai-panel-to-bottom probe must appear");
    s.click(centre(btn));
    // Let scroll_glide finish smoothly.
    for _ in 0..8 {
        s.wait(150);
    }
    assert!(!s.with(|e, _| e.ai_can_scroll_down()), "clicking ai-panel-to-bottom must scroll to the bottom");
}

/// T05: XLSX Name Manager row edit/delete buttons use shared `icon_button` (`plain_icon_button` removed).
fn t05_xlsx_names_panel_uses_shared_icon_button() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-xlsx/src/names_panel.rs")).expect("read names_panel.rs");
    assert!(!src.contains("fn plain_icon_button"), "local plain_icon_button helper must be removed");
    assert!(src.contains("chrome::icon_button("), "names_panel.rs must use chrome::icon_button");

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| {
        e.execute(
            vec![Command::Sheet(SheetCommand::SetName {
                name: "K0264Tax".into(),
                sheet: None,
                formula: Some("=0.1".into()),
            })],
            cx,
        );
        e.open_names(window, cx);
        cx.notify();
    });
    s.settle();

    fresh(&mut s);
    let edit_btn = buttons::bounds("names-edit-0").expect("names-edit-0 probe");
    let delete_btn = buttons::bounds("names-delete-0").expect("names-delete-0 probe");
    assert!(f32::from(edit_btn.size.width) >= 24.0 && f32::from(delete_btn.size.width) >= 24.0);

    // Click edit button -> opens modal names dialog (hiding the table row button behind modal).
    s.click(centre(edit_btn));
    s.settle();
    let dialog_open = s.with(|e, _| e.dialog.bounds.is_some());
    assert!(dialog_open, "clicking names-edit-0 must open the edit name modal dialog");

    // Close dialog with Escape, then click delete button -> removes K0264Tax.
    s.key("escape");
    s.settle();
    fresh(&mut s);
    let delete_btn = buttons::bounds("names-delete-0").expect("names-delete-0 probe after closing dialog");
    s.click(centre(delete_btn));
    s.settle();

    let still_exists = s.with(|e, _| {
        e.presentation()
            .workbook
            .as_ref()
            .is_some_and(|w| w.names.iter().any(|n| n.name == "K0264Tax"))
    });
    assert!(!still_exists, "clicking names-delete-0 must delete the defined name");
}

/// T06: Clicking the AI copy button displays localized shared Toast (`コピーしました。` in ja, `Copied.` in en).
fn t06_ai_copy_button_shows_localized_toast() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    i18n::show(Language::Japanese);
    let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
    put_messages(&mut s, vec![ChatMsg::assistant(SAMPLE_REPLY)]);
    select_bubble(&mut s, 0);

    fresh(&mut s);
    let btn = buttons::bounds("ai-panel-copy-selection").expect("copy button bounds");
    s.click(centre(btn));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_toast().map(|t| t.to_string())), Some("コピーしました。".to_string()));
    fresh(&mut s);
    assert!(buttons::bounds(TOAST_PROBE_ID).is_some(), "toast probe must be drawn");

    // Switch UI language to English and click copy again.
    i18n::show(Language::English);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    fresh(&mut s);
    let btn = buttons::bounds("ai-panel-copy-selection").expect("copy button bounds in en");
    s.click(centre(btn));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_toast().map(|t| t.to_string())), Some("Copied.".to_string()));
}

/// T07: Copy shortcut (`Ctrl+C` / `Cmd+C`) with AI selection shows Toast; copying with no selection does NOT show Toast.
fn t07_ai_copy_shortcut_toast_and_empty_noop() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    i18n::show(Language::Japanese);
    let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
    put_messages(&mut s, vec![ChatMsg::assistant(SAMPLE_REPLY)]);
    select_bubble(&mut s, 0);

    set_clipboard(&mut s, "K0264-before");
    s.key("cmd-c");
    s.settle();
    assert!(read_clipboard(&mut s).contains("alpha bravo"));
    assert_eq!(s.with(|e, _| e.active_toast().map(|t| t.to_string())), Some("コピーしました。".to_string()));

    // Wait for toast to auto-dismiss, clear selection, and verify empty copy does not trigger a toast.
    s.wait(3000);
    assert!(s.with(|e, _| e.active_toast().is_none()));
    s.click((100.0, 200.0));
    s.settle();
    let copied = s.update(|e, _, cx| e.ai_copy_selection(cx));
    s.settle();
    assert!(!copied, "ai_copy_selection with no selection must return false");
    assert!(s.with(|e, _| e.active_toast().is_none()), "empty copy must not display a toast");
}

/// T08: Toast auto-dismisses after ~2.5 s; a newer Toast supersedes the older timer via generation counter.
fn t08_toast_auto_dismiss_and_generation_guard() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    // Single toast: visible at t=0 and t=1000 ms, gone by t=3000 ms.
    s.update(|e, _, cx| e.show_toast("Toast A", cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_toast().map(|t| t.to_string())), Some("Toast A".to_string()));
    s.wait(1000);
    assert_eq!(s.with(|e, _| e.active_toast().map(|t| t.to_string())), Some("Toast A".to_string()));
    s.wait(2000);
    assert!(s.with(|e, _| e.active_toast().is_none()), "Toast A must dismiss after 2.5 s");
    assert!(s.with(|e, _| e.toast_bounds().is_none()), "toast_bounds must clear on dismiss");

    // Rapid overwrite: A at t=0, B at t=1500 -> at t=2700 (after A's 2500 ms expiry) B MUST remain visible!
    s.update(|e, _, cx| e.show_toast("Toast A", cx));
    s.settle();
    let gen_a = s.with(|e, _| e.toast_generation());
    s.wait(1500);
    s.update(|e, _, cx| e.show_toast("Toast B", cx));
    s.settle();
    let gen_b = s.with(|e, _| e.toast_generation());
    assert!(gen_b > gen_a, "generation must increase monotonically");

    s.wait(1200);
    assert_eq!(
        s.with(|e, _| e.active_toast().map(|t| t.to_string())),
        Some("Toast B".to_string()),
        "older timer from Toast A must NOT dismiss newer Toast B"
    );
    s.wait(1600);
    assert!(s.with(|e, _| e.active_toast().is_none()), "Toast B must dismiss after its own 2.5 s duration");
}

/// T09: Toast is non-modal — does not steal focus, does not block typing, and does not interfere with modal dialogs.
fn t09_toast_does_not_steal_focus_or_block_input() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
    s.update(|e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |input, cx| input.focus(window, cx));
        }
    });
    s.settle();
    assert!(
        s.update(|e, window, cx| e.ai_panel.as_ref().is_some_and(|p| p.input().read(cx).focus_handle(cx).is_focused(window))),
        "AI input must be focused before toast"
    );

    s.update(|e, _, cx| e.show_toast("コピーしました。", cx));
    s.settle();
    assert!(s.with(|e, _| e.active_toast().is_some()));

    // Focus must remain on the AI input.
    assert!(
        s.update(|e, window, cx| e.ai_panel.as_ref().is_some_and(|p| p.input().read(cx).focus_handle(cx).is_focused(window))),
        "showing toast must NOT steal focus from AI input"
    );

    // Typing while toast is visible must work normally.
    s.type_text("abc");
    s.settle();
    let typed = s.with(|e, cx| e.ai_panel.as_ref().map(|p| p.input().read(cx).value().to_string()).unwrap_or_default());
    assert!(typed.contains("abc"), "typing while toast is visible must reach input, got {typed:?}");

    // Opening and closing a dialog while toast is visible must succeed cleanly.
    s.menu("file.page-setup");
    s.settle();
    assert!(s.with(|e, _| e.dialog.bounds.is_some()), "modal dialog must open while toast is visible");
    s.key("escape");
    s.settle();
}

/// T10: `shell.toast.copied` exists with non-empty translation across all UI languages.
fn t10_toast_i18n_all_19_languages() {
    let langs: Vec<&str> = crate::shell::i18n::Language::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(langs.len(), 20);
    let base = repo_root().join("crates/ibis-office-base/i18n");
    for lang in langs {
        let path = base.join(lang).join("shell.tsv");
        let content = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let value = content
            .lines()
            .find_map(|line| {
                let mut cols = line.split('\t');
                let key = cols.next()?;
                let val = cols.next()?;
                (key == "shell.toast.copied").then(|| val.trim().to_string())
            })
            .unwrap_or_else(|| panic!("missing shell.toast.copied in {lang}/shell.tsv"));
        assert!(!value.is_empty(), "empty shell.toast.copied in {lang}/shell.tsv");
        if lang == "ja" {
            assert_eq!(value, "コピーしました。");
        }
        if lang == "en" {
            assert_eq!(value, "Copied.");
        }
    }
}

/// T11: Dark mode + 500 px narrow window: shared icon button and long Toast stay strictly inside window bounds.
fn t11_icon_button_and_toast_dark_and_narrow() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    let mut s = open_ai_panel_on("test/editing/xlsx-sales.xlsx");
    set_appearance(&mut s, WindowAppearance::Dark);
    s.size(500., 700.);
    put_messages(&mut s, vec![ChatMsg::assistant(SAMPLE_REPLY)]);
    select_bubble(&mut s, 0);

    let long_msg = "コピーしました。".repeat(16);
    s.update(move |e, _, cx| e.show_toast(long_msg, cx));
    s.settle();

    fresh(&mut s);
    let copy_b = buttons::bounds("ai-panel-copy-selection").expect("copy button bounds on narrow dark window");
    let toast_b = s.with(|e, _| e.toast_bounds()).expect("toast bounds on narrow dark window");

    for (name, b) in [("ai-panel-copy-selection", copy_b), ("shell-toast", toast_b)] {
        let left = f32::from(b.left());
        let right = f32::from(b.right());
        let top = f32::from(b.top());
        let bottom = f32::from(b.bottom());
        assert!(f32::from(b.size.width) > 0.0 && f32::from(b.size.height) > 0.0, "{name}: positive size ({b:?})");
        assert!(left >= 0.0 && right <= 500.5, "{name}: horizontal overflow on 500px window ({left}..{right})");
        assert!(top >= 0.0 && bottom <= 700.5, "{name}: vertical overflow on 700px window ({top}..{bottom})");
    }

    set_appearance(&mut s, WindowAppearance::Light);
}

/// T12: Across DOCX / XLSX / PPTX, copying & showing Toast leaves document dirty=false, Undo unchanged,
/// preserves `e.status` during and after auto-dismiss, and handles closing AI panel / new session safely.
fn t12_copy_toast_preserves_doc_dirty_undo_and_status() {
    let _guard = EnvGuard::new();
    let _probe = buttons::Probe::new();

    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = open_ai_panel_on(file);
        put_messages(&mut s, vec![ChatMsg::assistant(SAMPLE_REPLY)]);
        s.update(|e, _, cx| {
            e.status = Some("Saved status".into());
            cx.notify();
        });
        s.settle();

        let dirty_before = s.with(|e, _| e.document.is_dirty());
        let undo_before = s.with(|e, _| e.document.can_undo());
        assert!(!dirty_before, "{file}: document must start clean");

        select_bubble(&mut s, 0);
        fresh(&mut s);
        let btn = buttons::bounds("ai-panel-copy-selection").unwrap_or_else(|| panic!("{file}: missing copy button"));
        s.click(centre(btn));
        s.settle();

        assert!(s.with(|e, _| e.active_toast().is_some()), "{file}: toast must show");
        assert!(!s.with(|e, _| e.document.is_dirty()), "{file}: copy+toast must not dirty document");
        assert_eq!(s.with(|e, _| e.document.can_undo()), undo_before, "{file}: copy+toast must not alter Undo");
        assert_eq!(
            s.with(|e, _| e.status.as_deref().map(str::to_string)),
            Some("Saved status".to_string()),
            "{file}: e.status must remain intact while toast is shown"
        );

        s.wait(3000);
        assert!(s.with(|e, _| e.active_toast().is_none()), "{file}: toast must auto-dismiss");
        assert_eq!(
            s.with(|e, _| e.status.as_deref().map(str::to_string)),
            Some("Saved status".to_string()),
            "{file}: e.status must remain intact after toast auto-dismiss"
        );

        // Trigger toast again, then close AI panel and start a new AI session while toast timer is live.
        s.update(|e, window, cx| {
            e.show_toast("Toast during panel close", cx);
            e.toggle_ai_panel(window, cx);
            e.ai_new_session(cx);
        });
        s.settle();
        s.wait(3000);
        assert!(s.with(|e, _| e.active_toast().is_none()), "{file}: toast timer after panel close must dismiss cleanly");
    }
}
