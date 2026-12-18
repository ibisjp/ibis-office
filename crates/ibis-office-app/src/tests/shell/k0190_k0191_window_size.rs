// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0190 and K0191 (design: `tasks/doc/test-design/K0190-K0191-window-size.md`; T numbers are the design's): the start window opens as wide as its view needs; every new document window, and a start window that
//! becomes a document, is the settings' size; the size and place are kept when changed, when a window closes and when the app quits.
use crate::shell::scenario::Scenario;
use gpui_kit::{AnyWindowHandle, Bounds, Pixels, WindowBounds};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0190_t3_t4_the_start_window_is_the_start_views_width_whatever_the_settings_are", start_window_width),
        ("shell::k0191_t12_t14_new_windows_are_the_settings_size_not_the_front_windows", new_windows_are_the_settings_size),
        ("shell::k0191_t16_t19_an_opened_file_and_a_launched_file_are_the_settings_size", opened_and_launched_are_the_settings_size),
        ("shell::k0191_t25_t26_a_start_window_that_becomes_a_document_is_the_settings_size", start_window_becomes_the_settings_size),
        ("shell::k0191_t29_a_start_window_that_stays_a_start_window_is_not_resized", failed_open_does_not_resize),
        ("shell::k0191_t36_t37_t40_the_size_is_kept_when_changed_and_when_the_app_quits", size_is_kept),
        ("shell::k0191_t41_t43_a_start_window_and_a_stepped_new_window_do_not_change_the_settings", settings_are_not_changed_by_placing),
        ("shell::k0190_t1_t2_t9_the_start_windows_width_is_where_the_right_pane_starts_to_shrink", boundary_width_is_measured),
        ("shell::k0190_t10_the_start_window_is_no_higher_than_the_work_area", start_window_height),
        ("shell::k0191_t18_a_file_dropped_on_a_window_goes_into_that_window", drop_goes_into_the_dropped_window),
        ("shell::k0191_t33_every_way_to_a_document_window_gives_the_settings_size", every_entry_gives_the_settings_size),
        ("shell::k0191_t15_t17_t20_t22_t24_the_other_entries_give_the_settings_size", the_other_entries),
        ("shell::k0191_t28_t30_t31_t42_reuse_stays_in_the_work_area_and_is_kept", reuse_details),
        ("shell::k0191_t45_t46_a_broken_or_off_screen_setting_gives_a_window_on_the_screen", broken_settings),
    ]
}

const SETTINGS_SIZE: &str = "110,90,1111,777";

fn plain(window: WindowBounds) -> Bounds<Pixels> {
    match window {
        WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
    }
}

fn bounds_of(s: &mut Scenario, window: AnyWindowHandle) -> Bounds<Pixels> {
    s.with_app(|cx| window.update(cx, |_, w, _| plain(w.window_bounds())).expect("the window exists"))
}

fn size_of(s: &mut Scenario, window: AnyWindowHandle) -> (f32, f32) {
    let b = bounds_of(s, window);
    (f32::from(b.size.width), f32::from(b.size.height))
}

fn windows_now(s: &mut Scenario) -> Vec<AnyWindowHandle> {
    s.with_app(|cx| cx.windows())
}

fn the_new_one(s: &mut Scenario, before: &[AnyWindowHandle]) -> AnyWindowHandle {
    s.settle();
    windows_now(s).into_iter().find(|w| !before.contains(w)).expect("a new window")
}

fn settings_size(s: &mut Scenario) -> (f32, f32) {
    crate::shell::settings::set(crate::shell::app::WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    s.with_app(|cx| crate::shell::app::document_size(cx))
}

fn work_area(s: &mut Scenario) -> Bounds<Pixels> {
    s.with_app(|cx| cx.primary_display().map(|d| d.visible_bounds())).expect("a display")
}

/// T3, T4 (R4): the start window is `START_WINDOW_WIDTH` wide (the layout's own widths), at the start of the app (no file) and when a second start with no file asks for one with a 900 x 600 document window in front, whatever
/// the settings say (1600 x 1000 here); a display too narrow for it gets the display's width (T7).
fn start_window_width() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(900., 600.);
    crate::shell::settings::set(crate::shell::app::WINDOW_BOUNDS_KEY, "10,10,1600,1000");
    let work = work_area(&mut s);
    let want = crate::shell::start_view::START_WINDOW_WIDTH.min(f32::from(work.size.width));
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let started = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, started).0, want, "the app's start with no file");
    s.with_app(|cx| started.update(cx, |_, w, _| w.remove_window()).ok());
    let front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_editor(None, None, cx));
    let second = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, second).0, want, "a second start with no file, with a document in front");
}

/// T12, T13, T14 (R6): a new document window (the key, the file menu's lines) is the settings' size wherever the window in front is and whatever its size (900 x 600).
fn new_windows_are_the_settings_size() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(900., 600.);
    let want = settings_size(&mut s);
    let mut front = windows_now(&mut s)[0];
    s.with_app(|cx| front.update(cx, |_, w, _| w.activate_window()).ok());
    for n in 0..3 {
        let before = windows_now(&mut s);
        s.key(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
        let made = the_new_one(&mut s, &before);
        assert_eq!(size_of(&mut s, made), want, "new window {n} by the key");
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
        front = made;
    }
    for id in ["file.new.document", "file.new.workbook", "file.new.presentation"] {
        let before = windows_now(&mut s);
        s.menu(id);
        let made = the_new_one(&mut s, &before);
        assert_eq!(size_of(&mut s, made), want, "{id}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
        front = made;
    }
    let _ = front;
}

/// T16, T19 (R6): a file opened from inside the program and a file the system hands over open in the settings' size.
fn opened_and_launched_are_the_settings_size() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(900., 600.);
    let want = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    let other = crate::shell::scenario::fixture("test/editing/xlsx-wrap-scales.xlsx");
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_editor_for(path.clone(), None, cx));
    let opened = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, opened), want, "an opened file");
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_path_from_launch(other, cx));
    let launched = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, launched), want, "a launched file");
}

/// T25, T26 (R8): the start window (a window of its own, its width the start view's) that a file is opened in, or a new document is made in, is the settings' size afterwards (as far as the work area holds it from the
/// window's own top left: the platform layer cannot move a window), in the same window.
fn start_window_becomes_the_settings_size() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let want = settings_size(&mut s);
    for how in ["path", "new"] {
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
        let start = the_new_one(&mut s, &before);
        let count = windows_now(&mut s).len();
        if how == "path" {
            let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
            s.with_app(|cx| crate::shell::app::open_path_in_app(path, cx));
        } else {
            s.with_app(|cx| {
                let root = start.downcast::<gpui_kit::component::Root>().expect("a root");
                let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten().expect("an editor");
                start.update(cx, |_, w, cx| editor.update(cx, |e, cx| e.new_file(Kind::Document, w, cx))).ok();
            });
        }
        s.settle();
        assert_eq!(windows_now(&mut s).len(), count, "{how}: no window was added");
        let got = size_of(&mut s, start);
        assert_eq!(got, want, "{how}: the start window became the settings' size");
        s.with_app(|cx| start.update(cx, |_, w, _| w.remove_window()).ok());
    }
}

/// T29 (R8): a file that cannot be read (a path with no file) leaves the start window as it was.
fn failed_open_does_not_resize() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let _ = settings_size(&mut s);
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let start = the_new_one(&mut s, &before);
    let was = size_of(&mut s, start);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k0191");
    std::fs::create_dir_all(&dir).unwrap();
    let missing = dir.join("broken.xlsx");
    let _ = std::fs::remove_file(&missing);
    s.with_app(|cx| crate::shell::app::open_path_in_app(missing, cx));
    s.settle();
    assert_eq!(size_of(&mut s, start), was, "the start window is not resized by a failed open");
}

/// T36, T37, T40 (R10, D7): a size the person changed is kept at once enough for the next window, and when the app quits.
fn size_is_kept() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let _ = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    // A window the app made (the scenario's own first window has no watcher of its size), its size changed by the person (the platform's resize event is simulated).
    let before = windows_now(&mut s);
    s.key(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
    let changed = the_new_one(&mut s, &before);
    resize_like_a_person(&mut s, changed, 1000., 700.);
    // Quitting keeps what was changed last.
    crate::shell::app::flush_pending_bounds();
    let kept = crate::shell::settings::get(crate::shell::app::WINDOW_BOUNDS_KEY).unwrap_or_default();
    let parts: Vec<&str> = kept.split(',').collect();
    assert_eq!((parts.get(2).copied(), parts.get(3).copied()), (Some("1000"), Some("700")), "kept: {kept}");
    // The next new window is that size.
    s.with_app(|cx| changed.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.key(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
    let made = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, made), (1000., 700.), "the next new window");
    // A second window changed after it: the last change is the one kept (T40).
    resize_like_a_person(&mut s, made, 1300., 900.);
    crate::shell::app::flush_pending_bounds();
    let kept = crate::shell::settings::get(crate::shell::app::WINDOW_BOUNDS_KEY).unwrap_or_default();
    assert!(kept.ends_with(",1300,900"), "kept: {kept}");
}

fn resize_like_a_person(s: &mut Scenario, window: AnyWindowHandle, width: f32, height: f32) {
    s.with_app(|cx| {
        window
            .update(cx, |_, w, cx| {
                w.resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)));
                w.bounds_changed(cx);
            })
            .ok()
    });
    s.settle();
}

/// T41, T43 (R10, R11): placing a start window and making stepped windows do not change the settings.
fn settings_are_not_changed_by_placing() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let _ = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    let start = the_new_one(&mut s, &before);
    resize_like_a_person(&mut s, start, 900., 600.);
    crate::shell::app::flush_pending_bounds();
    assert_eq!(crate::shell::settings::get(crate::shell::app::WINDOW_BOUNDS_KEY).as_deref(), Some(SETTINGS_SIZE), "a start window's size is not kept");
    s.with_app(|cx| start.update(cx, |_, w, _| w.remove_window()).ok());
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    for _ in 0..3 {
        let before = windows_now(&mut s);
        s.key(if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" });
        let made = the_new_one(&mut s, &before);
        s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    }
    crate::shell::app::flush_pending_bounds();
    assert_eq!(crate::shell::settings::get(crate::shell::app::WINDOW_BOUNDS_KEY).as_deref(), Some(SETTINGS_SIZE), "stepped windows do not change the settings");
}

fn editor_of(s: &mut Scenario, window: AnyWindowHandle) -> gpui_kit::Entity<crate::shell::editor::BaseEditor> {
    s.with_app(|cx| {
        let root = window.downcast::<gpui_kit::component::Root>().expect("a root");
        root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten().expect("an editor")
    })
}

fn shows_document(s: &mut Scenario, window: AnyWindowHandle) -> bool {
    let editor = editor_of(s, window);
    s.with_app(|cx| editor.read(cx).has_document)
}

fn new_start_window(s: &mut Scenario) -> AnyWindowHandle {
    let before = windows_now(s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    the_new_one(s, &before)
}

fn right_pane_width(s: &mut Scenario, width: f32) -> (f32, f32) {
    s.size(width, 800.);
    crate::shell::scenario::button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let right = crate::shell::scenario::button_probe::bounds("start-right-pane").expect("the right pane is drawn");
    (f32::from(right.size.width), f32::from(right.right()))
}

/// T1, T2, T9 (R1, R2): the boundary is MEASURED: a start view made narrower a pixel at a time; its right pane keeps its width down to a width W, and is narrower below it. At W the space right of the pane is the layout's
/// padding. The start window opens at W (a number of the layout's own, not copied), with an update button shown or not.
fn boundary_width_is_measured() {
    for update in [None, Some("9.9.9")] {
        crate::shell::update::set_available_for_test(update);
        let _probe = crate::shell::scenario::button_probe::Probe::new();
        let mut s = Scenario::start_view();
        let wide = right_pane_width(&mut s, 1400.).0;
        let mut boundary = None;
        let mut w = 1200.0_f32;
        while w >= 800.0 {
            if right_pane_width(&mut s, w).0 < wide - 0.01 {
                boundary = Some(w + 1.0);
                break;
            }
            w -= 1.0;
        }
        let boundary = boundary.expect("the right pane shrinks somewhere");
        let (pane, right_edge) = right_pane_width(&mut s, boundary);
        assert!((pane - wide).abs() < 0.01, "at {boundary} the pane has its width");
        assert!((boundary - right_edge - crate::shell::start_view::COLUMN_PADDING).abs() < 0.51, "{update:?}: the space right of the pane at the boundary is the layout's padding ({boundary} - {right_edge})");
        let started = new_start_window(&mut s);
        let width = size_of(&mut s, started).0;
        assert!((width - boundary).abs() < 0.51, "{update:?}: the start window is {width} wide, the boundary is {boundary}");
    }
    crate::shell::update::set_available_for_test(None);
}

/// T10 (R3): the start window is no higher than the work area.
fn start_window_height() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let work = work_area(&mut s);
    let started = new_start_window(&mut s);
    let (_, h) = size_of(&mut s, started);
    assert_eq!(h, crate::shell::start_view::START_WINDOW_HEIGHT.min(f32::from(work.size.height)));
}

/// T18 (R6, R8): with two windows that a file may replace (a start window and an untouched new document), a file dropped on the second one goes into THAT one, and the start window stays a start window;
/// dropped on the start window it goes there and the window is the settings' size.
fn drop_goes_into_the_dropped_window() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let want = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let start = new_start_window(&mut s);
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let untouched = the_new_one(&mut s, &before);
    assert!(shows_document(&mut s, untouched) && !shows_document(&mut s, start));
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.drop_files_on(untouched, (300., 300.), vec![path.clone()]);
    s.settle();
    let editor = editor_of(&mut s, untouched);
    let opened = s.with_app(|cx| editor.read(cx).file_path().is_some());
    assert!(opened, "the dropped-on window has the file");
    assert!(!shows_document(&mut s, start), "the start window was not used");
    let other = crate::shell::scenario::fixture("test/editing/xlsx-wrap-scales.xlsx");
    s.drop_files_on(start, (300., 300.), vec![other]);
    s.settle();
    assert!(shows_document(&mut s, start), "dropped on the start window it goes there");
    assert_eq!(size_of(&mut s, start), want, "the start window became the settings' size");
}

/// T33 (R9): every way to a document window (new, open, launched, reuse of a start window by each way) gives the same size, in one table.
fn every_entry_gives_the_settings_size() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(900., 600.);
    let want = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    let sweep = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    let scales = crate::shell::scenario::fixture("test/editing/xlsx-wrap-scales.xlsx");
    type Entry = (&'static str, Box<dyn Fn(&mut gpui_kit::App)>);
    let new_ones: Vec<Entry> = vec![
        ("new document (window)", Box::new(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)))),
        ("new workbook (window)", Box::new(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Workbook, w, cx)))),
        ("new presentation (window)", Box::new(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Presentation, w, cx)))),
        ("new document (no window)", Box::new(|cx| crate::shell::app::new_file_window(Kind::Document, cx))),
        ("open", { let p = sweep.clone(); Box::new(move |cx| crate::shell::app::open_editor_for(p.clone(), None, cx)) }),
        ("launched", { let p = scales.clone(); Box::new(move |cx| crate::shell::app::open_path_from_launch(p.clone(), cx)) }),
    ];
    for (name, make) in &new_ones {
        s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
        let before = windows_now(&mut s);
        s.with_app(|cx| make(cx));
        let made = the_new_one(&mut s, &before);
        assert_eq!(size_of(&mut s, made), want, "{name}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
    }
    // A start window that becomes a document by each way (as far as the work area holds the settings' size from its top left).
    let reuse: Vec<(&str, Box<dyn Fn(&mut Scenario, AnyWindowHandle)>)> = vec![
        ("reuse by open", { let p = sweep.clone(); Box::new(move |s, _| s.with_app(|cx| crate::shell::app::open_path_in_app(p.clone(), cx))) }),
        ("reuse by launch", { let p = scales.clone(); Box::new(move |s, _| s.with_app(|cx| crate::shell::app::open_path_from_launch(p.clone(), cx))) }),
        ("reuse by drop", { let p = sweep.clone(); Box::new(move |s, w| s.drop_files_on(w, (300., 300.), vec![p.clone()])) }),
        ("reuse by new", Box::new(|s, w| { let e = editor_of(s, w); s.with_app(|cx| w.update(cx, |_, win, cx| e.update(cx, |e, cx| e.new_file(Kind::Workbook, win, cx))).ok()); })),
    ];
    for (name, how) in &reuse {
        let start = new_start_window(&mut s);
        how(&mut s, start);
        s.settle();
        assert!(shows_document(&mut s, start), "{name}: a document is in the window");
        assert_eq!(size_of(&mut s, start), want, "{name}");
        s.with_app(|cx| start.update(cx, |_, w, _| w.remove_window()).ok());
    }
}

/// T15, T17, T20, T22, T24 (R6): a new window with no window in front is the settings' size; a recent file with no window to take it; a window from the window menu; a new window while a start window is in front.
fn the_other_entries() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    s.size(900., 600.);
    let want = settings_size(&mut s);
    // T22: ウィンドウ > 新しいウィンドウ.
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.menu("window.new-window");
    let made = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, made), want, "the window menu's new window");
    // T24: a start window in front: a new document opens in the settings' size, not the start window's.
    let start = new_start_window(&mut s);
    s.with_app(|cx| start.update(cx, |_, w, _| w.activate_window()).ok());
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, made), want, "a new document with a start window in front");
    // T17, T20: a file opened into a new window (a recent file, the file named at launch).
    let before = windows_now(&mut s);
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.with_app(|cx| crate::open_window_with(cx, move |e, w, cx| e.open_path(path, None, w, cx)));
    let opened = the_new_one(&mut s, &before);
    assert_eq!(size_of(&mut s, opened), want, "a file opened as the app starts");
}

/// T28, T30, T31, T42 (R8, R10, R12, R15): a start window near the work area's bottom right stays inside it when it becomes a document; an untouched new document window that a file opens in keeps its size; a new window has
/// its final size from the first (before anything settles); a size the person changes in a window that began as a start window is kept.
fn reuse_details() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let want = settings_size(&mut s);
    let first = windows_now(&mut s)[0];
    s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
    // T31: the window is its final size as soon as it is made.
    let before = windows_now(&mut s);
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = windows_now(&mut s).into_iter().find(|w| !before.contains(w)).expect("a new window");
    assert_eq!(size_of(&mut s, made), want, "T31: as soon as it is made");
    // T30: a file opened in that untouched new window leaves its size.
    let at = bounds_of(&mut s, made);
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.drop_files_on(made, (300., 300.), vec![path]);
    s.settle();
    assert_eq!(bounds_of(&mut s, made), at, "T30: an untouched new window keeps its size");
    // T28: a start window as far to the bottom right as it can be.
    let start = new_start_window(&mut s);
    let work = work_area(&mut s);
    s.with_app(|cx| start.update(cx, |_, w, _| w.resize(gpui_kit::size(gpui_kit::px(600.), gpui_kit::px(400.)))).ok());
    s.with_app(|cx| start.update(cx, |_, w, _| w.move_to(gpui_kit::point(work.origin.x + work.size.width - gpui_kit::px(600.), work.origin.y + work.size.height - gpui_kit::px(400.)))).ok());
    let stuck = bounds_of(&mut s, start);
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-scales.xlsx");
    s.with_app(|cx| crate::shell::app::open_path_in_app(path, cx));
    s.settle();
    let now = bounds_of(&mut s, start);
    assert!(now.origin.x >= work.origin.x - gpui_kit::px(0.5) && now.origin.y >= work.origin.y - gpui_kit::px(0.5), "T28: not left of or above the work area: {now:?}");
    assert!(now.origin.x + now.size.width <= work.origin.x + work.size.width + gpui_kit::px(0.5) && now.origin.y + now.size.height <= work.origin.y + work.size.height + gpui_kit::px(0.5), "T28: inside the work area: {now:?} in {work:?} (from {stuck:?})");
    assert_eq!((f32::from(now.size.width), f32::from(now.size.height)), want, "T28: and the settings' size, moved and not shrunk");
    // T42: that window's size, changed by the person, is kept like any document window's.
    resize_like_a_person(&mut s, start, 1234., 654.);
    crate::shell::app::flush_pending_bounds();
    assert!(crate::shell::settings::get(crate::shell::app::WINDOW_BOUNDS_KEY).unwrap_or_default().ends_with(",1234,654"), "T42");
}

/// T45, T46 (R12): a setting that is not four numbers, is not positive or not finite, or puts the window on a screen that is not there, gives a window on the screen (never a panic).
fn broken_settings() {
    let mut s = Scenario::open("test/editing/xlsx-kerned-wrap.xlsx");
    let work = work_area(&mut s);
    let first = windows_now(&mut s)[0];
    for value in ["", "abc", "1,2,3", "1,2,3,4,5", "0,0,0,0", "-5,-5,-100,-100", "NaN,0,900,600", "inf,0,900,600", "0,0,99999999,99999999", "5000,4000,900,600", "-4000,-3000,900,600"] {
        crate::shell::settings::set(crate::shell::app::WINDOW_BOUNDS_KEY, value);
        s.with_app(|cx| first.update(cx, |_, w, _| w.activate_window()).ok());
        let before = windows_now(&mut s);
        s.with_app(|cx| crate::shell::app::open_editor_for(crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx"), None, cx));
        let made = the_new_one(&mut s, &before);
        let b = bounds_of(&mut s, made);
        let inside = b.origin.x >= work.origin.x - gpui_kit::px(0.5) && b.origin.y >= work.origin.y - gpui_kit::px(0.5) && b.origin.x + b.size.width <= work.origin.x + work.size.width + gpui_kit::px(0.5) && b.origin.y + b.size.height <= work.origin.y + work.size.height + gpui_kit::px(0.5);
        assert!(inside && b.size.width > gpui_kit::px(0.) && b.size.height > gpui_kit::px(0.), "{value:?}: {b:?} is not inside {work:?}");
        s.with_app(|cx| made.update(cx, |_, w, _| w.remove_window()).ok());
    }
}
