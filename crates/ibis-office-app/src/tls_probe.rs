// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! For tests on Android (feature `tls-probe`, `scripts/build-android.sh --tls-probe`; never in a build that is given out): how many of the
//! process's pthread keys are left, asked for from outside with system properties (`scripts/mobile-morning/run_android_tour.py`).
//!
//! - `setprop debug.ibis.tls_ballast 30` before the start: that many keys are taken first and kept, so what then runs has 30 fewer.
//! - `setprop debug.ibis.tls_count <a new word>`: counts, and writes `tls-probe: <word> left <n>` to the log.
//! - `setprop debug.ibis.command <a new number>:<id>`: runs the menu command of the document on the screen, as a click on it does, and writes
//!   `tls-probe: <number> ran <id>` (or `no <id>`); `<number>:*` writes the ids of the commands that are not dim.
//!
//! Counting takes every key that is left for a moment (there is no other way to ask): a thread that touches a thread-local value for the
//! first time in that moment ends the process. So it is asked for when nothing runs.

use std::ffi::{CString, c_char, c_int};

unsafe extern "C" {
    fn __system_property_get(name: *const c_char, value: *mut c_char) -> c_int;
}

fn property(name: &str) -> String {
    let name = CString::new(name).unwrap();
    // PROP_VALUE_MAX.
    let mut value = [0u8; 92];
    // SAFETY: `value` is as long as the longest value of a property and its end.
    let len = unsafe { __system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
    String::from_utf8_lossy(&value[..len.clamp(0, 91) as usize]).into_owned()
}

/// Takes up to `most` keys.
fn take(most: usize) -> Vec<libc::pthread_key_t> {
    let mut keys = Vec::with_capacity(most.min(4096)); // limit-ok: capped here at 4096, more keys than Android has (PTHREAD_KEYS_MAX is 128); the probe build only
    let mut key: libc::pthread_key_t = 0;
    // SAFETY: `key` is a place for a key; the keys have no destructor and nothing is stored under them.
    while keys.len() < most && unsafe { libc::pthread_key_create(&mut key, None) } == 0 {
        keys.push(key);
    }
    keys
}

fn left() -> usize {
    let keys = take(4096);
    for key in &keys {
        // SAFETY: taken just now.
        unsafe { libc::pthread_key_delete(*key) };
    }
    keys.len()
}

/// Call first in `android_main`.
pub fn start() {
    // Told each time (the activity may begin anew in the same process, which the tour looks for), but one ballast and one watcher a process.
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::info!("tls-probe: start left {} (again)", left());
        return;
    }
    log::info!("tls-probe: start left {}", left());
    let ballast = property("debug.ibis.tls_ballast").parse().unwrap_or(0);
    if ballast > 0 {
        // (Never given back.)
        log::info!("tls-probe: ballast {} taken, left {}", take(ballast).len(), left());
    }
    std::thread::Builder::new()
        .name("tls-probe".into())
        .spawn(|| {
            let mut last = property("debug.ibis.tls_count");
            loop {
                std::thread::sleep(std::time::Duration::from_millis(200));
                let asked = property("debug.ibis.tls_count");
                if asked != last {
                    log::info!("tls-probe: {asked} left {}", left());
                    last = asked;
                }
            }
        })
        .expect("the probe's thread");
}

/// Call when the application runs: does what `debug.ibis.command` says.
pub fn follow_commands(cx: &mut gpui_kit::gpui::App) {
    let mut last = property("debug.ibis.command");
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            let asked = property("debug.ibis.command");
            if asked != last {
                if let Some((number, id)) = asked.split_once(':') {
                    cx.update(|cx| run(number, id, cx));
                }
                last = asked;
            }
        }
    })
    .detach();
}

fn run(number: &str, id: &str, cx: &mut gpui_kit::gpui::App) {
    use crate::shell::chrome::MenuEntry;
    fn enabled(entries: &[MenuEntry], out: &mut Vec<String>) {
        for entry in entries {
            match entry {
                MenuEntry::Item(item) if !item.disabled => out.push(item.id.to_string()),
                // limit-ok: the menu tree the program builds in its own code (a few levels), not data of a file
                MenuEntry::Submenu(sub) => enabled(&sub.items, out),
                _ => {}
            }
        }
    }
    let ran = crate::shell::host_editor::with_editor(cx, |editor, window, cx| {
        let menus = editor.menus();
        if id == "*" {
            let mut ids = Vec::new();
            menus.menus.iter().for_each(|(_, entries)| enabled(entries, &mut ids));
            ids.iter().for_each(|id| log::info!("tls-probe: command {id}"));
            return true;
        }
        let handler = match menus.find_entry(id) {
            Some(MenuEntry::Item(item)) if !item.disabled => item.handler.clone(),
            _ => None,
        };
        handler.is_some_and(|handler| {
            handler(editor, window, cx);
            true
        })
    });
    log::info!("tls-probe: {number} {} {id}", if ran == Some(true) { "ran" } else { "no" });
}
