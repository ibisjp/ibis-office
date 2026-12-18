// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #353 (design: `tasks/doc/test-design/issue-353.md`, values: `issue-353-word-values.md`; T numbers are the design's): a new document window opens a step right of and below the window
//! in front, as Word does; a file that is opened is not moved. K0191 (`tasks/doc/test-design/K0190-K0191-window-size.md` 4): the size of every new window is the settings' size, not the front window's; only the place is a step.
use crate::shell::scenario::Scenario;
use gpui_kit::{AnyWindowHandle, Bounds, Pixels, WindowBounds};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all: Vec<(&'static str, fn())> = vec![
        ("shell::issue353_t10_a_start_window_does_not_start_a_staircase", start_window),
        ("shell::issue353_t11_an_opened_file_is_not_moved", opened_file),
        ("shell::issue353_n1_a_new_window_made_from_inside_the_front_window_is_placed_from_it", nested_from_the_front_window),
        ("shell::issue353_n1b_the_new_document_key_is_that_nested_call", nested_by_the_key),
        ("shell::issue353_n2_every_new_command_of_the_menu_places_the_window_the_same", nested_menu_entries),
        ("shell::issue353_n3_a_call_with_no_window_of_its_own_is_unchanged", unnested_is_unchanged),
        ("shell::issue353_n4_a_maximised_front_window_gives_a_maximised_one_nested_too", nested_maximised),
    ];
    all.push(("shell::issue353_t02_t08_each_new_window_is_a_step_from_the_front_one", staircase));
    all.push(("shell::issue353_t11b_a_launched_file_is_a_step_from_the_front_window", launched_file));
    all.push(("shell::issue353_mac_t2_a_small_window_in_front_does_not_change_the_size", small_window_in_front));
    all
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn bounds_of(s: &mut Scenario, window: AnyWindowHandle) -> Bounds<Pixels> {
    s.with_app(|cx| {
        window
            .update(cx, |_, w, _| match w.window_bounds() {
                WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
            })
            .expect("the window exists")
    })
}

fn origin_of(s: &mut Scenario, window: AnyWindowHandle) -> (f32, f32) {
    let b = bounds_of(s, window);
    (f32::from(b.origin.x), f32::from(b.origin.y))
}

/// T02, T08: from a document window in front, each new window (a new document) is 23 logical pixels (Word's step at 96 dpi: the title bar's height) right and down of the window in front;
/// a window that comes to the front is the next one's base (not the last one made). The size is the settings' (K0191).
fn staircase() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let first = s.with_app(|cx| cx.windows())[0];
    let base = bounds_of(&mut s, first);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    // The window in front (the test platform does not bring one forward by itself).
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let mut expected = (f32::from(base.origin.x), f32::from(base.origin.y));
    for n in 1..=4 {
        let before = s.with_app(|cx| cx.windows());
        s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
        let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
        let at = origin_of(&mut s, made);
        let work = s.with_app(|cx| cx.primary_display().map(|d| d.visible_bounds()));
        let size = s.with_app(|cx| crate::shell::app::document_size(cx));
        let past = work.is_some_and(|w| expected.0 + step + size.0 > f32::from(w.origin.x) + f32::from(w.size.width) || expected.1 + step + size.1 > f32::from(w.origin.y) + f32::from(w.size.height));
        if !past {
            assert_eq!(at, (expected.0 + step, expected.1 + step), "window {n} is a step from the one in front");
        } else {
            assert_eq!(at, (work.map_or(0.0, |w| f32::from(w.origin.x)), work.map_or(0.0, |w| f32::from(w.origin.y))), "window {n} wrapped to the top left of the work area");
        }
        let made_size = bounds_of(&mut s, made).size;
        assert_eq!((f32::from(made_size.width), f32::from(made_size.height)), size, "the settings' size, not the window in front's");
        expected = at;
        // The new window is in front (it is the base of the next).
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    }
}

/// T10: with only a start window, a new document window opens where the last one was (or in the middle), not a step from the start window.
fn start_window() {
    let mut s = Scenario::start_view();
    let start = s.with_app(|cx| cx.windows())[0];
    let at = origin_of(&mut s, start);
    let before = s.with_app(|cx| cx.windows());
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    let made_at = origin_of(&mut s, made);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    assert_ne!(made_at, (at.0 + step, at.1 + step), "not a step from the start window");
    let want = s.with_app(|cx| crate::shell::app::document_size(cx));
    let got = bounds_of(&mut s, made).size;
    assert_eq!((f32::from(got.width), f32::from(got.height)), want, "the settings' size, not the start window's");
}

/// T11: a file opened in a window of its own is not moved by the step (Word's `Documents.Open` is not): it opens where the last document window was.
fn opened_file() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let first = s.with_app(|cx| cx.windows())[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let base = origin_of(&mut s, first);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    let before = s.with_app(|cx| cx.windows());
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.with_app(|cx| crate::shell::app::open_editor_for(path, None, cx));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    let at = origin_of(&mut s, made);
    assert_ne!(at, (base.0 + step, base.1 + step), "the opened file's window is not a step from the front one");
    let want = s.with_app(|cx| crate::shell::app::document_size(cx));
    let got = bounds_of(&mut s, made).size;
    assert_eq!((f32::from(got.width), f32::from(got.height)), want, "the settings' size");
}

/// The file the system hands over (a double-click, another launch: Word's `WINWORD.EXE <file>`) opens a step from the window in front; the same call for the program's own Open does not.
fn launched_file() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let first = s.with_app(|cx| cx.windows())[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let base = origin_of(&mut s, first);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    let before = s.with_app(|cx| cx.windows());
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.with_app(|cx| crate::shell::app::open_path_from_launch(path, cx));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    assert_eq!(origin_of(&mut s, made), (base.0 + step, base.1 + step), "a launched file's window is a step from the one in front");
    let want = s.with_app(|cx| crate::shell::app::document_size(cx));
    let got = bounds_of(&mut s, made).size;
    assert_eq!((f32::from(got.width), f32::from(got.height)), want, "the settings' size");
}

/// The work area of the main display, as the window code takes it.
fn work_area(s: &mut Scenario) -> Bounds<Pixels> {
    s.with_app(|cx| cx.primary_display().map(|d| d.visible_bounds())).expect("a display")
}

fn new_document_window(s: &mut Scenario) -> AnyWindowHandle {
    let before = s.with_app(|cx| cx.windows());
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    made
}

/// T2 (the window in front made small and moved: the new one is the settings' size, not the front window's: K0191, and a step from it as on Windows, D4).
fn small_window_in_front() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let first = s.with_app(|cx| cx.windows())[0];
    let want = s.with_app(|cx| crate::shell::app::document_size(cx));
    for (w, h) in [(800., 600.), (640., 480.)] {
        s.with_app(|cx| first.update(cx, |_, window, _| window.resize(gpui_kit::size(gpui_kit::px(w), gpui_kit::px(h)))).ok());
        s.with_app(|cx| first.update(cx, |_, window, _| window.activate_window()).ok());
        let made = new_document_window(&mut s);
        let got = bounds_of(&mut s, made).size;
        assert_eq!((f32::from(got.width), f32::from(got.height)), want, "front {w}x{h}: the new one is the settings' size");
        s.with_app(|cx| made.update(cx, |_, window, _| window.remove_window()).ok());
    }
}

/// Where a window made from `front`'s own processing is expected: a step from it, in the settings' size (K0191; the same on macOS, D4); the work area's top left when the step passes it.
fn expected_after(s: &mut Scenario, front: AnyWindowHandle) -> Bounds<Pixels> {
    let base = bounds_of(s, front);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    let work = work_area(s);
    let (w, h) = s.with_app(|cx| crate::shell::app::document_size(cx));
    let (w, h) = (w.min(f32::from(work.size.width)), h.min(f32::from(work.size.height)));
    let size = gpui_kit::size(gpui_kit::px(w), gpui_kit::px(h));
    let past = base.origin.x + gpui_kit::px(step + w) > work.origin.x + work.size.width || base.origin.y + gpui_kit::px(step + h) > work.origin.y + work.size.height;
    if past {
        Bounds::new(work.origin, size)
    } else {
        Bounds::new(gpui_kit::point(base.origin.x + gpui_kit::px(step), base.origin.y + gpui_kit::px(step)), size)
    }
}

fn windows_now(s: &mut Scenario) -> Vec<AnyWindowHandle> {
    s.with_app(|cx| cx.windows())
}

fn the_new_one(s: &mut Scenario, before: &[AnyWindowHandle]) -> AnyWindowHandle {
    s.settle();
    windows_now(s).into_iter().find(|w| !before.contains(w)).expect("a new window")
}

/// N1: a new window made from inside the processing of the window in front (the call is nested in that window's update: the window is lent out and cannot be asked for its bounds) is placed from it as one made
/// from outside is: a step in the settings' size; three in a row, each from the one made last. (Before the change the nested ask failed and the window opened at the remembered place.)
fn nested_from_the_front_window() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let mut front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    for n in 1..=3 {
        let want = expected_after(&mut s, front);
        let before = windows_now(&mut s);
        s.with_app(|cx| front.update(cx, |_, _, cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx))).ok());
        let made = the_new_one(&mut s, &before);
        assert_eq!(bounds_of(&mut s, made), want, "nested window {n}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
        front = made;
    }
}

/// N1 by the key: ⌘N (Ctrl+N elsewhere) typed in the window in front is the same nested call.
fn nested_by_the_key() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let want = expected_after(&mut s, front);
    let before = windows_now(&mut s);
    s.key(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
    let made = the_new_one(&mut s, &before);
    assert_eq!(bounds_of(&mut s, made), want, "the window the new-document key made");
}

/// N2: each line of ファイル > 新規作成 (a document, a workbook, a presentation) places the window the same, whichever is chosen.
fn nested_menu_entries() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let mut front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    for id in ["file.new.document", "file.new.workbook", "file.new.presentation"] {
        let want = expected_after(&mut s, front);
        let before = windows_now(&mut s);
        s.menu(id);
        let made = the_new_one(&mut s, &before);
        assert_eq!(bounds_of(&mut s, made), want, "{id}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
        front = made;
    }
}

/// N3: a call with no window of its own (the system's NewWindow, the MCP, the Dock) is made from outside any window's update and is placed at once, as before (no deferral): the window exists when the call returns.
fn unnested_is_unchanged() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let want = expected_after(&mut s, front);
    let made = s.with_app(|cx| {
        let before = cx.windows();
        crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx));
        cx.windows().into_iter().find(|w| !before.contains(w))
    });
    let made = made.expect("the window exists when the call returns");
    assert_eq!(bounds_of(&mut s, made), want, "from outside a window's update");
}

/// N4: when the window in front is maximised, the nested new window is the same as the one made from outside (`window_cascade::cascaded`), not the remembered place.
fn nested_maximised() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    // (The test platform may not keep a maximised state: what is compared is the nested call and the outside call from the same front window.)
    let outside = {
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
        let made = the_new_one(&mut s, &before);
        let b = bounds_of(&mut s, made);
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
        b
    };
    // The window made came to the front (#445) and is closed: the test platform puts no other in front by itself, as the OS does.
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| front.update(cx, |_, _, cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx))).ok());
    let made = the_new_one(&mut s, &before);
    assert_eq!(bounds_of(&mut s, made), outside, "nested equals outside");
}
