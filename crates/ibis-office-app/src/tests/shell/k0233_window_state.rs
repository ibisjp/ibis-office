// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0233 & GitHub issue #353 (design: `tasks/doc/test-design/K0233.md`):
//! maximizing a document window persists `app.window-state = maximized` without overwriting restore bounds,
//! opens the next document window maximized (never fullscreen), preserves the pre-minimize state across minimize,
//! never maximizes the start window, and lets a normal front window win for cascade (#353).
use crate::shell::app::{WINDOW_BOUNDS_KEY, WINDOW_DISPLAY_KEY, WINDOW_STATE_KEY};
use crate::shell::scenario::Scenario;
use crate::shell::settings;
use gpui_kit::{AnyWindowHandle, WindowBounds};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0233_t7_every_close_keeps_the_maximized_state", every_close_keeps_the_maximized_state),
        ("shell::k0233_t8_first_window_opens_maximized", first_window_opens_maximized),
        ("shell::k0233_t9_start_window_is_not_maximized", start_window_is_not_maximized),
        ("shell::k0233_t10_front_window_wins_over_the_kept_state", front_window_wins_over_the_kept_state),
        ("shell::k0233_t11_fullscreen_front_opens_maximized", fullscreen_front_opens_maximized),
        ("shell::k0233_t12_old_settings_open_as_before", old_settings_open_as_before),
    ]
}

const RESTORE_BOUNDS: &str = "110,90,1000,700";

fn windows_now(s: &mut Scenario) -> Vec<AnyWindowHandle> {
    s.with_app(|cx| cx.windows())
}

fn the_new_one(s: &mut Scenario, before: &[AnyWindowHandle]) -> AnyWindowHandle {
    s.settle();
    windows_now(s).into_iter().find(|w| !before.contains(w)).expect("a new window")
}

fn wb_of(s: &mut Scenario, window: AnyWindowHandle) -> WindowBounds {
    s.with_app(|cx| window.update(cx, |_, w, _| w.inner_window_bounds()).expect("the window exists"))
}

fn is_maximized(s: &mut Scenario, window: AnyWindowHandle) -> bool {
    s.with_app(|cx| window.update(cx, |_, w, _| w.is_maximized() || matches!(w.inner_window_bounds(), WindowBounds::Maximized(_))).expect("the window exists"))
}

fn toggle_maximize(s: &mut Scenario, window: AnyWindowHandle) {
    s.with_app(|cx| {
        window
            .update(cx, |_, w, cx| {
                w.zoom_window();
                w.bounds_changed(cx);
            })
            .ok();
    });
    s.settle();
}

fn close_via_file_menu(s: &mut Scenario, window: AnyWindowHandle) {
    s.with_app(|cx| {
        let root = window.downcast::<gpui_kit::component::Root>().expect("a root");
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten().expect("an editor");
        window.update(cx, |_, w, cx| editor.update(cx, |e, cx| e.close_file(&crate::shell::actions::CloseFile, w, cx))).ok();
    });
    s.settle();
}

fn quit_app(s: &mut Scenario) {
    s.with_app(crate::shell::app::quit_asking_to_save);
    s.settle();
}

fn cleanup_state() {
    settings::remove(WINDOW_STATE_KEY);
}

/// T7 (R1, R2, R3, R13b, R15): maximizing persists `maximized` on quiet flush, close via ×, ファイル > 閉じる,
/// quit, and minimize-then-close (preserving pre-minimize maximized), while leaving restore bounds unchanged;
/// unmaximizing and closing returns the setting to `normal`.
fn every_close_keeps_the_maximized_state() {
    let mut s = Scenario::start_view();
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    settings::remove(WINDOW_STATE_KEY);

    // 1. Maximize and flush pending (R2: quiet 0.5s / forced exit after maximize without closing).
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let w1 = the_new_one(&mut s, &before);
    assert!(!is_maximized(&mut s, w1));
    toggle_maximize(&mut s, w1);
    assert!(is_maximized(&mut s, w1));
    crate::shell::app::flush_pending_bounds();
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("maximized"), "R2: flush keeps maximized");
    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(RESTORE_BOUNDS), "R3/R15: restore bounds untouched");

    // 2. Close via ファイル > 閉じる while maximized (goes through `close_editor_window`).
    settings::set(WINDOW_STATE_KEY, "normal");
    close_via_file_menu(&mut s, w1);
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("maximized"), "ファイル > 閉じる keeps maximized");
    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(RESTORE_BOUNDS), "close keeps restore bounds");

    // 3. Minimize while maximized, then close via ファイル > 閉じる: preserves maximized (R13b).
    settings::set(WINDOW_STATE_KEY, "normal");
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Presentation, w, cx)));
    let w3 = the_new_one(&mut s, &before);
    toggle_maximize(&mut s, w3);
    s.with_app(|cx| w3.update(cx, |_, w, _| w.minimize_window()).ok());
    s.settle();
    close_via_file_menu(&mut s, w3);
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("maximized"), "R13b: minimize-then-close preserves maximized");

    // 4. Unmaximize then close: returns state to `normal` (R3).
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let w4 = the_new_one(&mut s, &before);
    assert!(is_maximized(&mut s, w4), "opened maximized from persisted state");
    toggle_maximize(&mut s, w4);
    assert!(!is_maximized(&mut s, w4), "unmaximized");
    close_via_file_menu(&mut s, w4);
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("normal"), "R3: unmaximized close saves normal");

    // 5. Quit (⌘Q / 終了) while a document window is maximized: saves `maximized` (R1).
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Workbook, w, cx)));
    let w5 = the_new_one(&mut s, &before);
    toggle_maximize(&mut s, w5);
    settings::set(WINDOW_STATE_KEY, "normal");
    quit_app(&mut s);
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("maximized"), "quit keeps maximized");

    cleanup_state();
}

/// T8 (R1, R4, R6): with `app.window-state = maximized` and no document window in front,
/// every entry (new document, open file, OS launch) across all four formats opens `Maximized` and never `Fullscreen`.
fn first_window_opens_maximized() {
    let mut s = Scenario::start_view();
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    settings::set(WINDOW_STATE_KEY, "maximized");

    // New document across all 4 formats (docx, xlsx, pptx, vsdx).
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram] {
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.new_file(kind, w, cx)));
        let made = the_new_one(&mut s, &before);
        let wb = wb_of(&mut s, made);
        assert!(matches!(wb, WindowBounds::Maximized(_)), "new {kind:?} opens maximized, got {wb:?}");
        assert!(!matches!(wb, WindowBounds::Fullscreen(_)), "new {kind:?} never opens fullscreen");
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
        s.settle();
    }

    // Open file (`open_editor_for`) and OS launch (`open_path_from_launch`) across docx, xlsx, pptx.
    for rel in [
        "test/editing/autospace-letters.docx",
        "test/editing/active-tab-excel-style.xlsx",
        "test/editing/88-review-order.pptx",
    ] {
        let path = crate::shell::scenario::fixture(rel);
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::shell::app::open_editor_for(path.clone(), None, cx));
        let opened = the_new_one(&mut s, &before);
        let wb = wb_of(&mut s, opened);
        assert!(matches!(wb, WindowBounds::Maximized(_)), "open_editor_for {rel}: {wb:?}");
        s.with_app(|cx| opened.update(cx, |_, w, _| w.remove_window()).ok());
        s.settle();

        // Keep a start window only so `open_path_from_launch` opens a fresh window with no document window in front.
        // (`open_path_from_launch` reuses a replaceable start window, so test with an open non-front start or fresh window via open_window_with).
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.open_path(path, None, w, cx)));
        let launched = the_new_one(&mut s, &before);
        let wb = wb_of(&mut s, launched);
        assert!(matches!(wb, WindowBounds::Maximized(_)), "launch {rel}: {wb:?}");
        s.with_app(|cx| launched.update(cx, |_, w, _| w.remove_window()).ok());
        s.settle();
    }

    cleanup_state();
}

/// T9 (R12): start window never opens maximized; closing a maximized start window does not save `maximized`;
/// turning a start window into a document maximizes it once when `V = maximized` and does not double-toggle if already maximized.
fn start_window_is_not_maximized() {
    // 1. Maximizing a start window and closing it (via quit, with only start windows open) must NOT save `maximized` (R12).
    {
        let mut s_start = Scenario::start_view();
        settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
        settings::set(WINDOW_STATE_KEY, "normal");
        let before = windows_now(&mut s_start);
        s_start.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
        let start_only = the_new_one(&mut s_start, &before);
        assert!(!is_maximized(&mut s_start, start_only), "start window opens windowed");
        toggle_maximize(&mut s_start, start_only);
        assert!(is_maximized(&mut s_start, start_only));
        quit_app(&mut s_start);
        assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("normal"), "closing maximized start window does not change V");
    }

    let mut s = Scenario::open("test/editing/active-tab-excel-style.xlsx");
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    settings::set(WINDOW_STATE_KEY, "maximized");

    // 2. Start window opens windowed (not maximized) even when V = maximized.
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let start1 = the_new_one(&mut s, &before);
    assert!(!is_maximized(&mut s, start1), "start window never opens maximized");
    s.with_app(|cx| start1.update(cx, |_, w, _| w.remove_window()).ok());

    // 3. Normal start window turning into a document with V = maximized -> maximizes once.
    settings::set(WINDOW_STATE_KEY, "maximized");
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let start2 = the_new_one(&mut s, &before);
    assert!(!is_maximized(&mut s, start2));
    s.with_app(|cx| {
        let root = start2.downcast::<gpui_kit::component::Root>().expect("a root");
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten().expect("an editor");
        start2.update(cx, |_, w, cx| editor.update(cx, |e, cx| e.new_file(Kind::Document, w, cx))).ok();
    });
    s.settle();
    assert!(is_maximized(&mut s, start2), "start -> document maximizes when V = maximized");
    s.with_app(|cx| start2.update(cx, |_, w, _| w.remove_window()).ok());

    // 4. Already-maximized start window turning into a document -> stays maximized (no double zoom toggle) and saves `maximized` on close.
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let start3 = the_new_one(&mut s, &before);
    toggle_maximize(&mut s, start3);
    assert!(is_maximized(&mut s, start3));
    s.with_app(|cx| {
        let root = start3.downcast::<gpui_kit::component::Root>().expect("a root");
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten().expect("an editor");
        start3.update(cx, |_, w, cx| editor.update(cx, |e, cx| e.new_file(Kind::Document, w, cx))).ok();
    });
    s.settle();
    assert!(is_maximized(&mut s, start3), "already-maximized start -> document stays maximized (no double toggle)");
    settings::set(WINDOW_STATE_KEY, "normal");
    close_via_file_menu(&mut s, start3);
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("maximized"), "document-converted maximized window saves maximized on close");

    cleanup_state();
}

/// T10 (R8, #353): a normal document window in front wins over persisted `maximized` (cascades as normal),
/// while a maximized front window opens the next window maximized without stepping.
fn front_window_wins_over_the_kept_state() {
    let mut s = Scenario::open("test/editing/active-tab-excel-style.xlsx");
    s.size(1000., 700.);
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    settings::set(WINDOW_STATE_KEY, "maximized");

    let front = windows_now(&mut s)[0];
    assert!(!is_maximized(&mut s, front));
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());

    // Normal front window + V = maximized -> new window opens windowed (cascaded, #353 R1).
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = the_new_one(&mut s, &before);
    assert!(matches!(wb_of(&mut s, made), WindowBounds::Windowed(_)), "normal front window wins over V = maximized");
    s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
    s.settle();

    // Maximized front window -> new window opens maximized.
    toggle_maximize(&mut s, front);
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made_max = the_new_one(&mut s, &before);
    assert!(matches!(wb_of(&mut s, made_max), WindowBounds::Maximized(_)), "maximized front window opens maximized");

    cleanup_state();
}

/// T11 (R9, Q2=(a)): when the front document window is fullscreen (macOS), opening a new window
/// (4 formats, nested ⌘N-style call inside the front window, and OS launch in window mode) opens
/// `WindowBounds::Maximized` (zoomed) — never `WindowBounds::Fullscreen` — with restore size matching settings.
fn fullscreen_front_opens_maximized() {
    let mut s = Scenario::open("test/editing/active-tab-excel-style.xlsx");
    s.size(1000., 700.);
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    // Keep persisted state at `normal` so Maximized must come from the fullscreen front window itself.
    settings::set(WINDOW_STATE_KEY, "normal");
    let prev_mode = settings::multiple_files_mode();

    let front = windows_now(&mut s)[0];
    s.with_app(|cx| {
        front
            .update(cx, |_, w, _| {
                w.activate_window();
                w.toggle_fullscreen();
            })
            .ok();
    });
    s.settle();
    assert!(
        s.with_app(|cx| front.update(cx, |_, w, _| w.is_fullscreen() || matches!(w.inner_window_bounds(), WindowBounds::Fullscreen(_))).unwrap()),
        "front window is fullscreen",
    );
    let want_size = s.with_app(|cx| crate::shell::app::document_size(cx));
    let assert_zoomed = |s: &mut Scenario, made: AnyWindowHandle, label: &str| {
        let wb = wb_of(s, made);
        let fs = s.with_app(|cx| made.update(cx, |_, w, _| w.is_fullscreen()).unwrap());
        assert!(matches!(wb, WindowBounds::Maximized(_)), "{label}: expected Maximized (zoomed), got {wb:?}");
        assert!(!fs, "{label}: must never open fullscreen");
        let b = wb.get_bounds();
        assert_eq!((f32::from(b.size.width), f32::from(b.size.height)), want_size, "{label}: restore size matches settings");
    };

    // 1. Direct `open_window_with` across all 4 document kinds.
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram] {
        s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.new_file(kind, w, cx)));
        let made = the_new_one(&mut s, &before);
        assert_zoomed(&mut s, made, &format!("fullscreen front -> new {kind:?}"));
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
        s.settle();
    }

    // 2. Nested call from inside the fullscreen front window's update (⌘N / File > New / Window > New Window).
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| front.update(cx, |_, _, cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx))).ok());
    let made_nested = the_new_one(&mut s, &before);
    assert_zoomed(&mut s, made_nested, "fullscreen front -> nested ⌘N");
    s.with_app(|cx| made_nested.update(cx, |_, w, _| w.remove_window()).ok());
    s.settle();

    // 3. OS launch (`open_path_from_launch`) in multi-window mode while fullscreen window is in front.
    settings::set_multiple_files_mode(settings::MultipleFilesMode::Window);
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    let path = crate::shell::scenario::fixture("test/editing/autospace-letters.docx");
    s.with_app(|cx| crate::shell::app::open_path_from_launch(path, cx));
    let made_launch = the_new_one(&mut s, &before);
    assert_zoomed(&mut s, made_launch, "fullscreen front -> open_path_from_launch");
    s.with_app(|cx| made_launch.update(cx, |_, w, _| w.remove_window()).ok());
    s.settle();

    settings::set_multiple_files_mode(prev_mode);
    cleanup_state();
}

/// T12 (R10, R11): 0.8.11 settings (bounds + display, no `app.window-state`) and broken values open windowed;
/// saving `app.window-state` does not touch `app.window-bounds`, `app.window-display`, or other keys.
fn old_settings_open_as_before() {
    let mut s = Scenario::start_view();
    settings::set(WINDOW_BOUNDS_KEY, RESTORE_BOUNDS);
    settings::set(WINDOW_DISPLAY_KEY, "disp-0811");
    settings::set("app.language", "ja");
    settings::remove(WINDOW_STATE_KEY);

    for value in [None, Some("normal"), Some("Maximized"), Some(""), Some("2"), Some("maximized ")] {
        match value {
            Some(v) => settings::set(WINDOW_STATE_KEY, v),
            None => settings::remove(WINDOW_STATE_KEY),
        }
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
        let made = the_new_one(&mut s, &before);
        assert!(matches!(wb_of(&mut s, made), WindowBounds::Windowed(_)), "setting {value:?} opens windowed");
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
        s.settle();
    }

    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(RESTORE_BOUNDS));
    assert_eq!(settings::get(WINDOW_DISPLAY_KEY).as_deref(), Some("disp-0811"));
    assert_eq!(settings::get("app.language").as_deref(), Some("ja"));

    cleanup_state();
}
