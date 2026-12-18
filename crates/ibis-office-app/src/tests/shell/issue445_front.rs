// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #445 (design: `tasks/doc/test-design/issue-445.md`, T10 to T16): the window that shows a file handed to the running app is the one asked to come to the front.
//! A headless test has no front, so it looks at what `front::bring_to_front` was asked for. (T17 is `front::tests::issue445_t17`.)
use crate::shell::app::open_path_from_launch;
use crate::shell::editor::BaseEditor;
use crate::shell::front;
use crate::shell::scenario::{Scenario, fixture};
use crate::shell::settings::{MultipleFilesMode, MultipleFilesModeGuard};
use gpui_kit::{AnyWindowHandle, Entity};
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue445_t10_the_start_window_that_takes_the_file", the_start_window_that_takes_the_file),
        ("shell::issue445_t11_the_new_window", the_new_window),
        ("shell::issue445_t12_the_window_that_gets_the_tab", the_window_that_gets_the_tab),
        ("shell::issue445_t13_with_the_settings_open", with_the_settings_open),
        ("shell::issue445_t14_three_files_one_after_another", three_files_one_after_another),
        ("shell::issue445_t15_behind_when_asked", behind_when_asked),
        ("shell::issue445_t16_a_file_that_is_open", a_file_that_is_open),
    ]
}

const MODES: [MultipleFilesMode; 2] = [MultipleFilesMode::Window, MultipleFilesMode::Tab];

/// A file of each screen.
fn files() -> Vec<PathBuf> {
    ["test/editing/docx-report.docx", "test/editing/xlsx-wrap-sweep.xlsx", "test/editing/pptx-plan.pptx"].iter().map(|f| fixture(f)).collect()
}

fn editors(s: &mut Scenario) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
    s.with_app(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|w| {
                let root = w.downcast::<gpui_kit::component::Root>()?;
                let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
                Some((w, editor))
            })
            .collect()
    })
}

/// The windows with a tab of `path`, the document read.
fn showing(s: &mut Scenario, path: &std::path::Path) -> Vec<AnyWindowHandle> {
    let all = editors(s);
    s.with_app(|cx| all.into_iter().filter(|(_, e)| e.read(cx).tab_index_for_path(path).is_some() && e.read(cx).has_document && !e.read(cx).loading).map(|(w, _)| w).collect())
}

/// Hands `path` over as a second start does, and the window that was asked to the front by it.
fn hand_over(s: &mut Scenario, path: &std::path::Path) -> Option<u64> {
    front::take_asked();
    let p = path.to_path_buf();
    s.with_app(move |cx| open_path_from_launch(p, cx));
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        if !showing(s, path).is_empty() {
            break;
        }
    }
    front::take_asked()
}

/// `path` is in one window, and that window was asked to the front.
fn assert_in_front(s: &mut Scenario, path: &std::path::Path, asked: Option<u64>, what: &str) {
    let shows = showing(s, path);
    assert_eq!(shows.len(), 1, "{what}: one window shows the file");
    assert_eq!(asked, Some(shows[0].window_id().as_u64()), "{what}: the window that shows it is asked to the front");
}

fn the_start_window_that_takes_the_file() {
    for mode in MODES {
        let _mode = MultipleFilesModeGuard::new(mode);
        for path in files() {
            let mut s = Scenario::start_view();
            let asked = hand_over(&mut s, &path);
            assert_eq!(s.window_count(), 1, "{mode:?} {path:?}: the start window is the document's");
            assert_in_front(&mut s, &path, asked, &format!("{mode:?} {path:?}"));
        }
    }
}

fn the_new_window() {
    let _mode = MultipleFilesModeGuard::separate_windows();
    let files = files();
    for (i, path) in files.iter().enumerate() {
        let mut s = Scenario::open(&files[(i + 1) % files.len()].to_string_lossy());
        let asked = hand_over(&mut s, path);
        assert_eq!(s.window_count(), 2, "{path:?}");
        assert_in_front(&mut s, path, asked, &format!("{path:?}"));
    }
}

fn the_window_that_gets_the_tab() {
    let _mode = MultipleFilesModeGuard::tabs();
    let files = files();
    for (i, path) in files.iter().enumerate() {
        let mut s = Scenario::open(&files[(i + 1) % files.len()].to_string_lossy());
        let asked = hand_over(&mut s, path);
        assert_eq!(s.window_count(), 1, "{path:?}");
        assert_in_front(&mut s, path, asked, &format!("{path:?}"));
    }
}

fn with_the_settings_open() {
    let files = files();
    for mode in MODES {
        let _mode = MultipleFilesModeGuard::new(mode);
        for start in [true, false] {
            let mut s = if start { Scenario::start_view() } else { Scenario::open(&files[0].to_string_lossy()) };
            let first = s.with(|e, _| e.settings.is_some());
            assert!(!first);
            s.update(|e, window, cx| e.open_settings(0, window, cx));
            assert!(s.with(|e, _| e.settings.is_some()), "the settings are open");
            let asked = hand_over(&mut s, &files[1]);
            let what = format!("{mode:?}, {}", if start { "start window" } else { "document window" });
            assert_in_front(&mut s, &files[1], asked, &what);
            assert!(s.with(|e, _| e.settings.is_some()), "{what}: the settings stay open");
        }
    }
}

fn three_files_one_after_another() {
    for mode in MODES {
        let _mode = MultipleFilesModeGuard::new(mode);
        let mut s = Scenario::start_view();
        front::take_asked();
        let all = files();
        // As one batch of a second start: none is waited for.
        for path in all.clone() {
            s.with_app(move |cx| open_path_from_launch(path, cx));
        }
        for _ in 0..80 {
            s.wait(25);
            s.settle();
            if all.iter().all(|p| !showing(&mut s, p).is_empty()) {
                break;
            }
        }
        for path in &all {
            assert_eq!(showing(&mut s, path).len(), 1, "{mode:?}: {path:?} is open");
        }
        assert_in_front(&mut s, &all[2], front::take_asked(), &format!("{mode:?}"));
    }
}

fn behind_when_asked() {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            front::end_background();
        }
    }
    let _back = Back;
    let files = files();
    for mode in MODES {
        let _mode = MultipleFilesModeGuard::new(mode);
        for start in [true, false] {
            front::end_background();
            let mut s = if start { Scenario::start_view() } else { Scenario::open(&files[0].to_string_lossy()) };
            front::set_background(true);
            let asked = hand_over(&mut s, &files[1]);
            assert_eq!(showing(&mut s, &files[1]).len(), 1, "{mode:?}, start window {start}: the file is open");
            assert_eq!(asked, None, "{mode:?}, start window {start}: nothing is asked to the front");
        }
    }
}

fn a_file_that_is_open() {
    let files = files();
    for mode in MODES {
        let _mode = MultipleFilesModeGuard::new(mode);
        // Both by their own paths (`Scenario::open` shows a copy).
        let mut s = Scenario::start_view();
        hand_over(&mut s, &files[0]);
        hand_over(&mut s, &files[1]);
        let windows = s.window_count();
        for path in &files[..2] {
            let asked = hand_over(&mut s, path);
            assert_eq!(s.window_count(), windows, "{mode:?} {path:?}: no window is added");
            assert_in_front(&mut s, path, asked, &format!("{mode:?} {path:?}"));
        }
    }
}
