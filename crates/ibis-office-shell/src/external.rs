// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one gate for what the app starts or opens outside itself: another app (Word, Excel, PowerPoint, Preview, the
//! system's PDF app), a URL in the browser, a folder in Finder or Explorer, the updater, a tool of the desktop.
//!
//! In a test run (the scenarios, the unit tests: `running_under_test`) nothing is started: the gate records what would
//! have been (`launched`) and says no, so a scenario that presses every menu item (`menu_every_item_is_bound_and_acts_*`)
//! cannot open Word on the user's Mac (it did, 2026-11-11), and a scenario can still check that the item asked for it.
//! The app's own headless export (`--export`, a child process of ibisOffice itself) is not outside and does not come here.

#[cfg(not(target_family = "wasm"))]
use std::sync::Mutex;

use gpui_kit::App;

/// What the gate kept from starting, in order: what a test run asked for.
#[cfg(not(target_family = "wasm"))]
static LAUNCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Set by the scenario runner as it starts (`begin_test_run`).
#[cfg(not(target_family = "wasm"))]
static TEST_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This process runs the scenarios, whatever its file is named: a runner copied to `scen-new.exe` was taken for the app by its name, and started Word, the browser and itself (2026-12-16).
#[cfg(not(target_family = "wasm"))]
pub fn begin_test_run() {
    TEST_RUN.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether this is a test run: a test program (`is_test_program`), or the headless switch (`IBIS_HEADLESS`). Not by the arguments: a file named `latest.docx` is an argument too (GitHub issue #19).
#[cfg(not(target_family = "wasm"))]
pub fn running_under_test() -> bool {
    is_test_program() || std::env::var_os("IBIS_HEADLESS").is_some()
}

/// Whether this program is a test program, not the app: the scenario runner says so itself (`begin_test_run`), any other is told by its name. The one place that decides it: what the app may start
/// (`may_launch`), the program that exports (`file_actions::export_program`, the AI's) and the pictures of a slide's zooms all ask here.
#[cfg(not(target_family = "wasm"))]
pub fn is_test_program() -> bool {
    if TEST_RUN.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    let exe = std::env::current_exe().ok();
    is_test_program_name(exe.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or(""))
}

/// Whether a program of this name is a test program: cargo names those `<crate or test file>-<16 hex digits>`. Every other name is the app, which a user may have renamed (`ibisOffice (1).exe`,
/// `ibisOffice latest.exe`, `ibisOffice-20261216.exe`: the last two were taken for test programs, and could not export or open a link); also the iOS app `IbisOffice` and Android's `app_process64` (K0087).
#[cfg(not(target_family = "wasm"))]
fn is_test_program_name(name: &str) -> bool {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    // On Windows cargo-shim starts every test program under a fixed name, `ibis-test-run[-2…-4].exe` (`scripts/cargo-shim/fixed-name-runner.py`): without this the gate
    // was open in every such run, and a test could have started an app or the browser.
    if name == "ibis-test-run" || name.strip_prefix("ibis-test-run-").is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) {
        return true;
    }
    name.rsplit_once('-').is_some_and(|(_, hash)| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether `what` (a few words saying what would start: `open -a …/Word.app …`, `url https://…`) may be started now. In a
/// test run it is recorded and the answer is no; the caller then does nothing (or what it does when the start fails).
pub fn may_launch(what: impl FnOnce() -> String) -> bool {
    #[cfg(not(target_family = "wasm"))]
    if running_under_test() {
        let what = what();
        log::info!("test run: not started: {what}");
        LAUNCHED.lock().unwrap_or_else(|e| e.into_inner()).push(what);
        return false;
    }
    let _ = what;
    true
}

/// What the gate kept from starting since the last call, taken out (for a test to check that an item asked to open
/// something).
#[cfg(not(target_family = "wasm"))]
pub fn take_launched() -> Vec<String> {
    std::mem::take(&mut *LAUNCHED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `url` opened by the system (the browser, or the app of a file URL), through the gate.
///
/// With a host (`host.rs`) the link is the host's to open (`openUrl`: it checks the scheme and opens the tab with `noopener,noreferrer`, so
/// that is in one place); a host that gave no `openUrl`, or switched `features.openLinks` off, has no links to open. Only https, http and
/// mailto go to the host.
pub fn open_url(url: &str, cx: &App) {
    if crate::host::is_connected() {
        if !crate::host::options().open_links || !crate::host::is_allowed_url(url) {
            return;
        }
        let Some(bridge) = crate::host::bridge_with(|c| c.open_url) else { return };
        let url = url.to_string();
        cx.spawn(async move |_| {
            if let Err(failure) = bridge.open_url(url).await {
                log::warn!("the host did not open the link: {:?}", failure.message);
            }
        })
        .detach();
        return;
    }
    if may_launch(|| format!("url {url}")) {
        cx.open_url(url);
    }
}

/// `path` opened by the system's app for it (a folder in Finder or Explorer), through the gate.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn open_with_system(path: &std::path::Path, cx: &App) {
    if may_launch(|| format!("open {}", path.display())) {
        cx.open_with_system(path);
    }
}

/// `path` shown in Finder or Explorer, through the gate.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn reveal_path(path: &std::path::Path, cx: &App) {
    if may_launch(|| format!("reveal {}", path.display())) {
        cx.reveal_path(path);
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::{may_launch, take_launched};

    #[test]
    fn a_test_program_starts_nothing_and_the_gate_says_what_it_kept() {
        let _ = take_launched();
        assert!(!may_launch(|| "open -a Word.app a.docx".into()));
        assert_eq!(take_launched(), ["open -a Word.app a.docx"]);
        assert!(take_launched().is_empty());
    }

    /// The names of the app, as built, as renamed by a user or by the browser that downloaded it, and as the systems call it (K0087: the iOS app's executable is `IbisOffice`, the Android process
    /// `app_process64`); and the names of test programs, cargo's and cargo-shim's.
    #[test]
    fn a_test_program_is_told_by_cargos_name_and_no_name_of_the_app_is_one() {
        for (name, test_program) in [
            ("ibisOffice.exe", false),
            ("ibisOffice", false),
            ("ibisOffice-debug.exe", false),
            ("ibisOffice (1).exe", false),
            ("ibisOffice latest.exe", false),
            ("ibisOffice-20261216.exe", false),
            ("ibisOffice-test.exe", false),
            ("office.exe", false),
            ("IbisOffice", false),
            ("app_process64", false),
            ("app_process32", false),
            ("ibis-office-app", false),
            ("scenarios-eaed3d21c63e5346.exe", true),
            ("scenarios-eaed3d21c63e5346", true),
            ("ibis_office_shell-0123456789abcdef.exe", true),
            ("ibis-test-run.exe", true),
            ("ibis-test-run-2.exe", true),
            ("ibis-test-run-4.exe", true),
        ] {
            assert_eq!(super::is_test_program_name(name), test_program, "{name}");
        }
    }
}
