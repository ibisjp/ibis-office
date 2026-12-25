// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Bringing the app to the front: the one place that does it (`ibisOffice --background`, test design B02/B03).
//!
//! `--background` opens the windows without making the app the front one and without giving the keyboard focus to a window, so that a check can run while the user works in
//! another app. The flag is the mode of the start (and of the files handed to it afterwards) until the user brings the app forward by hand (the Dock's icon, the window list, a file
//! opened from a menu): `by_user` ends it. A second start that hands a file over says its own `--background` (`single_instance`), which replaces the mode.
//!
//! Every call that makes the app the active one (`App::activate`, a window's `activate_window`, a new window's `focus`) that a start or an open causes goes through
//! `bring_to_front`; `tests::b03_*` reads the sources and fails for any other call of them, except the ones the user makes by hand (listed there with the reason).

use gpui_kit::{AnyWindowHandle, App};
use std::sync::atomic::{AtomicBool, Ordering};

static BACKGROUND: AtomicBool = AtomicBool::new(false);

/// Whether starts and opens keep the app behind (`--background`).
pub fn background() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

/// `--background` given (or not) at a start, or by a second start that hands a file over.
pub fn set_background(on: bool) {
    BACKGROUND.store(on, Ordering::Relaxed);
}

/// The user brought the app forward by hand: what is opened from now on comes to the front as usual.
pub fn end_background() {
    set_background(false);
}

/// Make `window` (the one that shows what was opened) and the app the front ones, unless the mode is `--background`. Returns whether it did.
/// The window has to be named: on Windows the app has no front of its own (`App::activate` does nothing there), only a window is brought forward (#445).
pub fn bring_to_front(cx: &mut App, window: AnyWindowHandle) -> bool {
    if background() {
        return false;
    }
    #[cfg(any(test, feature = "scenarios"))]
    ASKED.store(window.window_id().as_u64(), Ordering::Relaxed);
    activate(cx, Some(window));
    true
}

/// The window last asked to come to the front (a headless test has no front to look at), forgotten when it is read.
#[cfg(any(test, feature = "scenarios"))]
pub fn take_asked() -> Option<u64> {
    Some(ASKED.swap(0, Ordering::Relaxed)).filter(|id| *id != 0)
}

#[cfg(any(test, feature = "scenarios"))]
static ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A front that the user asked for by hand (the Dock's icon, a window chosen in the list, a file opened from the Open dialog): ends the `--background` mode and brings forward.
pub fn by_user(cx: &mut App, window: Option<AnyWindowHandle>) {
    end_background();
    activate(cx, window);
}

fn activate(cx: &mut App, window: Option<AnyWindowHandle>) {
    if let Some(window) = window {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    }
    cx.activate(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B02: in the mode nothing is brought forward; out of it, it is.
    #[test]
    fn b02_the_mode_stops_bringing_forward() {
        let before = background();
        set_background(true);
        assert!(background());
        end_background();
        assert!(!background());
        set_background(before);
    }

    /// B03: the sources that start or open do not activate the app anywhere but here.
    #[test]
    fn b03_only_front_rs_activates_for_a_start_or_an_open() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        // The calls of a window's `activate_window` that the user makes by hand: the window list, the About, the update and settings dialogs the user opened, the editor's
        // own commands, the sheet transfer's target, and the open_guard's own window the user asked to open again (it ends the mode first). None of them is caused by a start or by a file handed over.
        let by_hand = ["window_switcher.rs", "about.rs", "update.rs", "settings_dialog.rs", "editor.rs", "sheet_transfer.rs", "open_guard.rs", "front.rs",
            // The scenarios' driver (not in a shipped build): it stands for the user's click on the window.
            "scenario.rs"];
        let mut found = Vec::new();
        for entry in walk(&crates) {
            let name = entry.file_name().unwrap().to_string_lossy().to_string();
            // One separator on every system (on Windows the walk gives `\`, and "/tests/" matched nothing).
            let path = entry.to_string_lossy().replace('\\', "/");
            if !name.ends_with(".rs") || path.contains("/tests/") || path.contains("/target/") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&entry) else { continue };
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                let has_window_focus = code.match_indices("focus: true,").any(|(idx, _)| {
                    idx == 0 || !code.as_bytes()[idx - 1].is_ascii_alphanumeric() && code.as_bytes()[idx - 1] != b'_'
                });
                let activates = code.contains("cx.activate(") || (code.contains("activate_window(") && !by_hand.contains(&name.as_str())) || has_window_focus;
                if activates && name != "front.rs" {
                    found.push(format!("{path}:{}", n + 1));
                }
            }
        }
        assert!(found.is_empty(), "activation outside front.rs (use bring_to_front or by_user): {found:?}");
    }

    /// #445 T17: what opens a document says which window shows it. `bring_to_front` takes a window, not an `Option`, so no caller can leave it out; and every way a file or a window is
    /// opened (a second start, the Explorer, the Dock, recent files, a new window, a tab) ends in one of these, each asking for its window.
    #[test]
    fn issue445_t17_every_way_to_open_names_its_window() {
        let source = |name: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(name)).unwrap().replace("\r\n", "\n");
        let body = |text: &str, head: &str| {
            let at = text.find(head).unwrap_or_else(|| panic!("{head} is there"));
            text[at..at + text[at..].find("\n}\n").expect("the end of the function")].to_string()
        };
        let front = source("front.rs");
        assert!(front.contains("pub fn bring_to_front(cx: &mut App, window: AnyWindowHandle) -> bool {"), "the window is not left out");
        let app = source("app.rs");
        assert!(body(&app, "fn spawn_editor_window(").contains("crate::front::bring_to_front(cx, window.into());"), "a new window");
        let open = body(&app, "fn open_path_with(");
        // The start window that takes the file, the window that gets the tab, and (raised by the guard) the one that has the file already; the rest open a new window.
        assert_eq!(open.matches("return;").count(), 3, "a way out of open_path_with was added: ask for its window");
        assert_eq!(open.matches("crate::front::bring_to_front(cx, window);").count(), 2, "{open}");
        assert!(open.contains("crate::open_guard::raise_if_open(&path, None, cx)"));
        assert_eq!(app.matches("cx.open_window(").count(), 1, "app.rs opens windows in one place");
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        if let Ok(read) = std::fs::read_dir(dir) {
            for e in read.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n == "target" || n == ".git") {
                        continue;
                    }
                    out.extend(walk(&p));
                } else {
                    out.push(p);
                }
            }
        }
        out
    }
}
