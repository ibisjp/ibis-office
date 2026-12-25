// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Android's Back and the logo's release have one entrance each (`tasks/doc/test-design/android-back-and-splash-black.md`, BK5 and BS3), looked for in the source with a plain search.
//!
//! Back: the key `androidback` is written by `gpui-android` in two places (the IME bridge's Back and the hardware key), `IbisActivity` hands every Back to `nativeOnBack` and
//! calls `moveTaskToBack` only from `moveToBack` (which the app's `LeaveApp` asks for), the receiver of `AndroidBack` is the app's one (`back_button::init`), and that receiver is the only
//! caller of `handle_back` and of `move_task_to_back`.
//! The logo: `hide_splash` is called in one place, under `splash::splash_may_go`, and no count of turns of the main loop decides it.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" && entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Lines (not comments) of the files under `crates/<name>/src` that contain `needle`, as `file:line`.
fn find(krate: &str, needle: &str) -> Vec<String> {
    let mut files = Vec::new();
    rust_files(&root().join("crates").join(krate).join("src"), &mut files);
    let mut hits = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            if code.contains(needle) {
                hits.push(format!("{}:{}", file.file_name().unwrap().to_string_lossy(), i + 1));
            }
        }
    }
    hits
}

#[test]
fn bk5_one_entrance_for_back() {
    // (1) `androidback` is written in two places of gpui-android, and nothing else there takes the Back key.
    assert_eq!(find("gpui-android", "\"androidback\"").len(), 2, "gpui-android writes the key androidback in the IME bridge's Back and the hardware key only: {:?}", find("gpui-android", "\"androidback\""));
    assert_eq!(find("gpui-android", "== Keycode::Back").len(), 1, "one place takes the hardware Back: {:?}", find("gpui-android", "== Keycode::Back"));
    // (2) The activity hands every Back to the app, and goes to the back only when the app asks (apps/ is not in the public tree: skipped there).
    if let Some(java) = ibis_doc_model::test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java") {
        let on_back = java.split("public void onBackPressed()").nth(1).and_then(|s| s.split('}').next()).expect("onBackPressed");
        assert!(on_back.contains("nativeOnBack()") && !on_back.contains("super.onBackPressed") && !on_back.contains("finish(") && !on_back.contains("moveTaskToBack"), "onBackPressed only calls nativeOnBack");
        assert_eq!(java.matches("moveTaskToBack").count(), 1, "moveTaskToBack is called from moveToBack only");
        assert_eq!(java.matches("nativeOnBack()").count(), 3, "nativeOnBack: the declaration, the callback (Android 13+) and onBackPressed");
    }
    // (3) One receiver of the action, the app's: no element takes AndroidBack with its own `on_action`.
    assert!(find("ibis-office-shell", "AndroidBack").iter().all(|h| !h.starts_with("editor.rs")), "no element's on_action takes AndroidBack: {:?}", find("ibis-office-shell", "AndroidBack"));
    assert_eq!(find("ibis-office-shell", "cx.on_action(|_: &crate::actions::AndroidBack").len(), 1, "the app's one receiver");
    // `handle_back` is called by `android_back` only (the scenarios call it as a decision, from their own files).
    assert_eq!(find("ibis-office-shell", ".handle_back(").len(), 1, "handle_back is called by android_back only: {:?}", find("ibis-office-shell", ".handle_back("));
    // (5) The app goes to the back from one place.
    assert_eq!(find("ibis-office-shell", "gpui_android::move_task_to_back()").len(), 1, "one place asks the task to go to the back: {:?}", find("ibis-office-shell", "gpui_android::move_task_to_back()"));
    assert!(find("ibis-office-app", "gpui_android::move_task_to_back()").is_empty(), "the app's crate does not ask it itself");
}

#[test]
fn bs3_the_logo_is_released_by_one_condition() {
    assert_eq!(find("gpui-android", "hide_splash()").iter().filter(|h| h.starts_with("platform.rs")).count(), 1, "the main loop calls hide_splash in one place");
    let platform = read("crates/gpui-android/src/platform.rs");
    let at = platform.find("jni_bridge::hide_splash()").expect("the call");
    let before = &platform[at.saturating_sub(300)..at];
    assert!(before.contains("splash_may_go"), "the call is under splash::splash_may_go");
    assert!(!platform.contains("frames_drawn"), "no count of the loop's turns decides it");
    // The frames are counted from what `dispatch_frame` says it did.
    assert!(read("crates/gpui-android/src/window.rs").contains("pub fn dispatch_frame(&self) -> bool"), "dispatch_frame says whether it drew");
    // The activity holds its first draw (and so the system's splash screen, Android 12 and later) until the app says a frame is ready: the black that showed after the logo was the
    // surface before the app's first frame, which the system's splash left to.
    let Some(java) = ibis_doc_model::test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java") else { return };
    assert!(java.contains("addOnPreDrawListener(holdFirstDraw)") && java.contains("private void releaseFirstDraw()"), "the first draw is held");
    let hide = java.split("public void hideSplash()").nth(1).expect("hideSplash");
    assert!(hide.split("});").next().unwrap_or("").contains("releaseFirstDraw()"), "hideSplash lets the first draw go");
}
