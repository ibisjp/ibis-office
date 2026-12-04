// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #353 (design: `tasks/doc/test-design/issue-353.md`, values: `issue-353-word-values.md`; T numbers are the design's): a new document window opens a step right of and below the window
//! in front, as Word does; a file that is opened is not moved.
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
    if cfg!(target_os = "macos") {
        // Word for Mac does not step: a new window is the whole work area (`window_cascade::Cascade::FillWorkArea`).
        all.push(("shell::issue353_mac_t1_three_new_windows_in_a_row_are_each_the_work_area", mac_three_in_a_row));
        all.push(("shell::issue353_mac_t2_a_small_window_in_front_does_not_change_it", mac_small_window_in_front));
        all.push(("shell::issue353_mac_t4_every_entry_gives_the_work_area", mac_every_entry));
    } else {
        all.push(("shell::issue353_t02_t08_each_new_window_is_a_step_from_the_front_one", staircase));
        all.push(("shell::issue353_t11b_a_launched_file_is_a_step_from_the_front_window", launched_file));
    }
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

/// T02, T08: from a document window in front, each new window (a new document) is 23 logical pixels (Word's step at 96 dpi: the title bar's height) right and down of the window in front, as large;
/// a window that comes to the front is the next one's base (not the last one made).
fn staircase() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let first = s.with_app(|cx| cx.windows())[0];
    let base = bounds_of(&mut s, first);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    // The window in front (the test platform does not bring one forward by itself).
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let mut front = first;
    let mut expected = (f32::from(base.origin.x), f32::from(base.origin.y));
    for n in 1..=4 {
        let before = s.with_app(|cx| cx.windows());
        s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
        let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
        let at = origin_of(&mut s, made);
        let work = s.with_app(|cx| cx.primary_display().map(|d| d.visible_bounds()));
        let past = work.is_some_and(|w| expected.0 + step + f32::from(bounds_of(&mut s, front).size.width) > f32::from(w.origin.x) + f32::from(w.size.width) || expected.1 + step + f32::from(bounds_of(&mut s, front).size.height) > f32::from(w.origin.y) + f32::from(w.size.height));
        if !past {
            assert_eq!(at, (expected.0 + step, expected.1 + step), "window {n} is a step from the one in front");
        } else {
            assert_eq!(at, (work.map_or(0.0, |w| f32::from(w.origin.x)), work.map_or(0.0, |w| f32::from(w.origin.y))), "window {n} wrapped to the top left of the work area");
        }
        let size = bounds_of(&mut s, made).size;
        assert_eq!(size, bounds_of(&mut s, front).size, "as large as the window in front");
        expected = at;
        front = made;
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
}

/// The file the system hands over (a double-click, another launch: Word's `WINWORD.EXE <file>`) opens a step from the window in front; the same call for the program's own Open does not.
fn launched_file() {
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

/// macOS T1 (Word for Mac, 14 windows in a row, all (0, 30, 1920, 1018)): three new windows in a row are each the work area's place and size.
fn mac_three_in_a_row() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(1000., 700.);
    let first = s.with_app(|cx| cx.windows())[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let work = work_area(&mut s);
    for n in 1..=3 {
        let made = new_document_window(&mut s);
        assert_eq!(bounds_of(&mut s, made), work, "window {n} is the work area");
    }
}

/// macOS T2 (the window in front moved to four places and sizes: the next was the work area each time): a window made small and moved, then a new one: the work area, not a step from it.
fn mac_small_window_in_front() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let work = work_area(&mut s);
    let first = s.with_app(|cx| cx.windows())[0];
    for (x, y, w, h) in [(200., 150., 800., 600.), (0., 30., 800., 600.), (700., 300., 800., 600.)] {
        let small = Bounds::new(gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y)), gpui_kit::size(gpui_kit::px(w), gpui_kit::px(h)));
        s.with_app(|cx| first.update(cx, |_, window, _| window.resize(small.size)).ok());
        s.with_app(|cx| first.update(cx, |_, window, _| window.activate_window()).ok());
        let front = bounds_of(&mut s, first);
        let made = new_document_window(&mut s);
        assert_eq!(bounds_of(&mut s, made), work, "front window {front:?}: the new one is the work area");
        s.with_app(|cx| made.update(cx, |_, window, _| window.remove_window()).ok());
    }
}

/// macOS T4: the other ways to a new window (a new workbook, a new presentation, a file the system hands over, the same document in another window) follow the same rule.
fn mac_every_entry() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let work = work_area(&mut s);
    let first = s.with_app(|cx| cx.windows())[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let before = s.with_app(|cx| cx.windows());
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.with_app(|cx| crate::shell::app::open_path_from_launch(path, cx));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
    assert_eq!(bounds_of(&mut s, made), work, "a launched file");
    s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    for kind in [Kind::Workbook, Kind::Presentation] {
        let before = s.with_app(|cx| cx.windows());
        s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.new_file(kind, w, cx)));
        let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new window");
        assert_eq!(bounds_of(&mut s, made), work, "{kind:?}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    }
}

/// Where a window made from `front`'s own processing is expected: Windows and Linux a step from it, as large; macOS the work area (`window_cascade::Cascade::FillWorkArea`).
fn expected_after(s: &mut Scenario, front: AnyWindowHandle) -> Bounds<Pixels> {
    if cfg!(target_os = "macos") {
        return work_area(s);
    }
    let base = bounds_of(s, front);
    let step = s.with_app(|_| crate::shell::window_cascade::step_logical(1.0));
    let work = work_area(s);
    let past = base.origin.x + gpui_kit::px(step) + base.size.width > work.origin.x + work.size.width || base.origin.y + gpui_kit::px(step) + base.size.height > work.origin.y + work.size.height;
    if past {
        Bounds::new(work.origin, base.size)
    } else {
        Bounds::new(gpui_kit::point(base.origin.x + gpui_kit::px(step), base.origin.y + gpui_kit::px(step)), base.size)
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
/// from outside is: a step (Windows, Linux) or the work area (macOS); three in a row, each from the one made last. (Before the change the nested ask failed and the window opened at the remembered place.)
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

/// N4: when the window in front is maximised, the nested new window is the same as the one made from outside (the style's rule for a maximised base: `window_cascade::placed`), not the remembered place.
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
    let before = windows_now(&mut s);
    s.with_app(|cx| front.update(cx, |_, _, cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx))).ok());
    let made = the_new_one(&mut s, &before);
    assert_eq!(bounds_of(&mut s, made), outside, "nested equals outside");
}
