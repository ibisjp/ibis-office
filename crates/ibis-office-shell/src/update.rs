// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Automatic update (todo-fix #35; macOS, Windows and Linux).
//!
//! At startup (ツール > 設定… > 起動時に更新を確かめる, on unless turned off) a
//! background task reads version.txt on GitHub. If this platform's version
//! there is newer than the one built in (`IBIS_VERSION`), it downloads that
//! version's zip and asks 「ibisOffice の新しいバージョンが見つかりました。更新しますか？」.
//! On 「はい」 the zip is unpacked, the new app is checked, and
//! `ibisOfficeUpdater` from the new app is started; ibisOffice quits, the
//! updater swaps the installed copy for the new one and starts it (see
//! `crates/ibis-office-updater`).
//!
//! - macOS: the whole `ibisOffice.app` is replaced (replacing the executable
//!   alone would break the signature). The unpacked app must be signed by
//!   ibis inc.'s team and accepted by Gatekeeper (`codesign --verify --deep
//!   --strict`, `spctl -a -t exec`) before anything in it is run.
//! - Windows (the code signature is not checked yet): the zip's SHA-256 must
//!   equal the one in the `.sha256` file beside it on the Releases page.
//! - Linux: the AppImage (`ibisOffice-<version>-Linux.AppImage`, no zip) must
//!   match its `.sha256` the same way and be an AppImage; it takes the place
//!   of the one running (`APPIMAGE`, renamed over it in its folder, which a
//!   running program allows) and is started; no updater is needed. Its
//!   runtime unpacks the new version at that start (`crates/ibis-appimage`).
//! - Not done: from a build run out of `target/` (or on Linux not from its
//!   AppImage), from a folder the user cannot write to, or from macOS's App
//!   Translocation (the log says which, and a window asks to install it again
//!   by hand).
//! - Two attempts at one version that did not end in that version running
//!   stop the offers (a window says so once).
//!
//! Every step goes to `updater.log` (`ibis_office_updater::log`). Downloading
//! and unpacking use the system's `curl` and `ditto` (`tar` on Windows; the
//! hashes `certutil` on Windows, `sha256sum` on Linux).
//! For the tests: `IBIS_UPDATE_URL_BASE` replaces the GitHub addresses,
//! `IBIS_UPDATE_DIR` the folders of the files, `IBIS_UPDATE_AUTO_YES=1`
//! answers 「はい」, and `IBIS_UPDATE_SKIP_SIGNATURE=1` skips the signature
//! check, only in an app that is not signed by ibis inc. itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::Duration;

use gpui_kit::{App, AsyncApp, ClipboardItem, PromptButton, PromptLevel};
use ibis_office_updater::log::Log;
use ibis_office_updater::{paths, version};

use crate::{i18n, settings};

/// This build's version (version.txt's line for this platform at build time).
const CURRENT: &str = env!("IBIS_VERSION");
const VERSION_URL: &str = "https://raw.githubusercontent.com/ibisjp/ibis-office/main/version.txt";
const RELEASES_URL: &str = "https://github.com/ibisjp/ibis-office/releases";
/// Attempts at one version after which no more offers are made.
const MAX_ATTEMPTS: u32 = 2;
/// ibis inc.'s Apple developer team.
#[cfg(target_os = "macos")]
const TEAM_ID: &str = "SQ8CQKBW45";

const CHECK_KEY: &str = "app.check-updates";
const ATTEMPT_KEY: &str = "app.update-attempt";

/// The start-up alert of a version this copy cannot update to by itself was shown in this process.
static MANUAL_ALERTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why this copy cannot update itself, which says what the alert tells the user to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualKind {
    /// macOS runs the app from App Translocation: move it to Applications and open it again.
    Translocated,
    /// A Flatpak: the bundle of the new version is installed again with `flatpak install`.
    Flatpak,
    /// A build from the source (run out of `target/`, or a Linux binary that is not an AppImage): update the source and build again.
    Source,
    /// The application folder cannot be written to (permission denied): ask an administrator (K0292).
    NotWritable,
    /// Any other: the updates failed twice, or another error occurred. Download and install it again.
    Other,
}

/// Whether this process runs in a Flatpak (`/.flatpak-info`, or FLATPAK_ID). `IBIS_FLATPAK` = `1` / `0` overrides it (the tests).
fn is_flatpak() -> bool {
    match env("IBIS_FLATPAK").as_deref() {
        Some("1") => true,
        Some(_) => false,
        None => Path::new("/.flatpak-info").exists() || env("FLATPAK_ID").is_some(),
    }
}

/// The bundle's name as scripts/bundle-flatpak.sh writes it (`ibisOffice-<version>-Linux-<arch>.flatpak`; arch x86_64 or aarch64).
fn flatpak_file(version: &str) -> String {
    format!("ibisOffice-{version}-Linux-{}.flatpak", std::env::consts::ARCH)
}

/// The command that installs the new Flatpak bundle (the user downloads the file first).
fn flatpak_command(version: &str) -> String {
    format!("flatpak install --user --bundle {}", flatpak_file(version))
}

/// Whether the start-up check's `found` asks for the alert now (once per process): Some(the kind of the wording).
fn startup_alert(found: &Found) -> Option<ManualKind> {
    match found {
        Found::Manual { kind, .. } if !MANUAL_ALERTED.swap(true, std::sync::atomic::Ordering::SeqCst) => Some(*kind),
        _ => None,
    }
}

/// Whether to look for updates at startup (settings; on unless turned off).
pub(crate) fn check_enabled() -> bool {
    settings::get(CHECK_KEY).as_deref() != Some("0")
}

pub(crate) fn set_check_enabled(on: bool) {
    settings::set(CHECK_KEY, if on { "1" } else { "0" });
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn log_for(version: &str) -> Option<Log> {
    Some(Log::new(paths::log_file()?, version))
}

ibis_tls::thread_local! {
    /// The last thing 更新のログを表示 said instead of showing the log (for the tests).
    static LOG_NOTICE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// What 更新のログを表示 last said instead of showing the log (the tests').
pub fn log_notice_for_test() -> Option<String> {
    LOG_NOTICE.with(|n| n.borrow().clone())
}

/// ヘルプ > 更新のログを表示: show `updater.log` in a document window (K0125). Not the folder: a copy of its text, read only, with no file (`BaseEditor::update_log`), so that
/// nothing written there can overwrite the log and the update process can go on appending to it, truncating it and removing it. Pressed again, the window that has it reads the log
/// again and comes to the front. No log yet (or an empty one), or one that cannot be read: it says so and opens nothing, makes no folder and no file.
pub fn reveal_log(cx: &mut App) {
    LOG_NOTICE.with(|n| *n.borrow_mut() = None);
    let notice = |cx: &mut App, text: String| {
        LOG_NOTICE.with(|n| *n.borrow_mut() = Some(text.clone()));
        cx.spawn(async move |cx: &mut AsyncApp| {
            prompt(cx, PromptLevel::Info, i18n::text("help.update-log").to_string(), text, vec![PromptButton::ok("OK")]).await;
        })
        .detach();
    };
    let Some(path) = paths::log_file() else {
        notice(cx, i18n::text("fix.update.log-none").to_string());
        return;
    };
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => {}
        Ok(meta) if meta.is_file() => return notice(cx, i18n::text("fix.update.log-none").to_string()),
        Ok(_) => return notice(cx, i18n::format("fix.update.log-unreadable", &[("reason", &"not a file")])),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return notice(cx, i18n::text("fix.update.log-none").to_string()),
        Err(e) => return notice(cx, i18n::format("fix.update.log-unreadable", &[("reason", &e.to_string())])),
    }
    // A log that cannot be opened for reading is told before a window is made for it.
    if let Err(e) = std::fs::File::open(&path) {
        return notice(cx, i18n::format("fix.update.log-unreadable", &[("reason", &e.to_string())]));
    }
    // The window that shows it already: read again, in front.
    for window in cx.windows() {
        let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::editor::BaseEditor>().ok()).ok().flatten();
        if let Some(editor) = editor
            && editor.read(cx).update_log
        {
            let again = path.clone();
            window
                .update(cx, |_, window, cx| {
                    window.activate_window();
                    editor.update(cx, |e, cx| e.open_path(again, None, window, cx))
                })
                .ok();
            return;
        }
    }
    crate::app::open_path_in_app(path, cx);
}

// ---- Start-up ----------------------------------------------------------

/// What the background check found.
#[derive(Clone, Debug)]
enum Found {
    /// This copy is the latest.
    Nothing,
    /// The check could not be made (no network, no version.txt line, the download failed) or this copy is a build that does
    /// not update itself and says nothing (never: a build from the source and a Flatpak are `Manual`). Silent at start-up; the user's own check says so.
    Failed,
    /// The zip of `version` is downloaded.
    Ready { version: String, zip: PathBuf },
    /// There is a newer version this copy cannot update to by itself. `kind`: why, which the alert's words follow (App Translocation:
    /// move the app to Applications; a Flatpak or a build from the source: what to do for each).
    Manual { version: String, kind: ManualKind },
}

struct FlightSlot {
    result: Mutex<Option<Found>>,
    ready: Condvar,
}

/// Coalesces overlapping update checks in this process so `background_check`, `check_now` and rapid repeat calls share
/// one network check / download instead of racing on the same update folder (#433).
struct SingleFlight {
    active: Mutex<Option<Arc<FlightSlot>>>,
}

impl SingleFlight {
    const fn new() -> Self {
        Self { active: Mutex::new(None) }
    }

    fn run(&self, work: impl FnOnce() -> Found) -> Found {
        enum Role {
            Leader(Arc<FlightSlot>),
            Follower(Arc<FlightSlot>),
        }
        let role = {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = active.as_ref() {
                Role::Follower(Arc::clone(slot))
            } else {
                let slot = Arc::new(FlightSlot { result: Mutex::new(None), ready: Condvar::new() });
                *active = Some(Arc::clone(&slot));
                Role::Leader(slot)
            }
        };
        match role {
            Role::Follower(slot) => {
                let mut res = slot.result.lock().unwrap_or_else(|e| e.into_inner());
                while res.is_none() {
                    res = slot.ready.wait(res).unwrap_or_else(|e| e.into_inner());
                }
                res.clone().unwrap_or(Found::Failed)
            }
            Role::Leader(slot) => {
                // Drop guard clears the active slot and wakes followers even if `work` panics.
                struct Finish<'a> {
                    flight: &'a SingleFlight,
                    slot: Arc<FlightSlot>,
                    result: Option<Found>,
                }
                impl Drop for Finish<'_> {
                    fn drop(&mut self) {
                        let outcome = self.result.take().unwrap_or(Found::Failed);
                        {
                            let mut res = self.slot.result.lock().unwrap_or_else(|e| e.into_inner());
                            *res = Some(outcome);
                        }
                        {
                            let mut active = self.flight.active.lock().unwrap_or_else(|e| e.into_inner());
                            if active.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &self.slot)) {
                                *active = None;
                            }
                        }
                        self.slot.ready.notify_all();
                    }
                }
                let mut finish = Finish { flight: self, slot, result: None };
                let found = work();
                finish.result = Some(found.clone());
                found
            }
        }
    }
}

static CHECK_FLIGHT: SingleFlight = SingleFlight::new();

ibis_tls::thread_local! {
    /// The newer version the start-up check found (kept for the About window's 「新しいバージョンがあります。」 button, which asks
    /// the question again whatever was answered, or the setting 起動時に更新を確かめる says, at start-up).
    static AVAILABLE: std::cell::RefCell<Option<Found>> = const { std::cell::RefCell::new(None) };
    /// For the tests: the versions the question was asked about again.
    /// A check of the user's own is running (a second click while it runs does nothing).
    static CHECKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// For the tests: how many times the user's own check was asked for.
    #[cfg(any(test, feature = "scenarios"))]
    static CHECKED_NOW: std::cell::RefCell<u32> = const { std::cell::RefCell::new(0) };
    #[cfg(any(test, feature = "scenarios"))]
    static ALERTS: std::cell::RefCell<Vec<ManualKind>> = const { std::cell::RefCell::new(Vec::new()) };
    #[cfg(any(test, feature = "scenarios"))]
    static ASKED_AGAIN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The newer version the start-up check found, if it did.
pub fn available_version() -> Option<String> {
    AVAILABLE.with(|a| match a.borrow().as_ref() {
        Some(Found::Ready { version, .. } | Found::Manual { version, .. }) => Some(version.clone()),
        _ => None,
    })
}

/// For the tests (no network): what the start-up check would have found.
#[cfg(any(test, feature = "scenarios"))]
pub fn set_available_for_test(version: Option<&str>) {
    AVAILABLE.with(|a| *a.borrow_mut() = version.map(|v| Found::Ready { version: v.to_string(), zip: PathBuf::new() }));
}

/// For the tests (no network): the start-up check found a version this copy cannot update to by itself.
#[cfg(any(test, feature = "scenarios"))]
pub fn set_manual_for_test(version: &str, kind: ManualKind) {
    AVAILABLE.with(|a| *a.borrow_mut() = Some(Found::Manual { version: version.to_string(), kind }));
}

/// For the tests: the start-up check's result is `found` (Manual: `Some(translocated)`); the alert is shown as at start-up
/// (once in a process). `reset` forgets the alerts of before (a new process).
#[cfg(any(test, feature = "scenarios"))]
pub fn startup_manual_for_test(kind: ManualKind, reset: bool) {
    if reset {
        MANUAL_ALERTED.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let found = Found::Manual { version: "99.0.0".into(), kind };
    if let Some(kind) = startup_alert(&found) {
        ALERTS.with(|a| a.borrow_mut().push(kind));
    }
}

/// For the tests: the alerts shown (by the kind of their wording), oldest first.
#[cfg(any(test, feature = "scenarios"))]
pub fn alerts_for_test() -> Vec<ManualKind> {
    ALERTS.with(|a| a.borrow().clone())
}

/// For the tests: how many updates were counted as attempts at `version` (a copy that cannot update itself counts none).
#[cfg(any(test, feature = "scenarios"))]
pub fn attempts_for_test(version: &str) -> u32 {
    attempts(version)
}

/// For the tests: the unusable-copy result of the check for `latest` (as `check` makes it).
#[cfg(any(test, feature = "scenarios"))]
pub fn unusable_copy_for_test(latest: &str, reason: &str) -> bool {
    matches!(unusable_copy(latest, reason), Found::Manual { .. })
}

/// For the tests: the kind of alert `unusable_copy` gives for `reason`.
#[cfg(any(test, feature = "scenarios"))]
pub fn unusable_kind_for_test(latest: &str, reason: &str) -> Option<ManualKind> {
    match unusable_copy(latest, reason) {
        Found::Manual { kind, .. } => Some(kind),
        _ => None,
    }
}

/// For the tests: the words of the alert of `kind` for `version` (title, detail), and the command the Flatpak alert copies.
#[cfg(any(test, feature = "scenarios"))]
pub fn alert_words_for_test(kind: ManualKind, version: &str) -> (String, String, Option<String>) {
    let (title, detail, _) = alert_words(kind, version);
    (title, detail, (kind == ManualKind::Flatpak).then(|| flatpak_command(version)))
}

/// For the tests: `flatpak` instead of the real detection.
#[cfg(any(test, feature = "scenarios"))]
pub fn is_flatpak_for_test() -> bool {
    is_flatpak()
}

/// For the tests: how many times 更新を確認 was used.
#[cfg(any(test, feature = "scenarios"))]
pub fn checked_now_for_test() -> u32 {
    CHECKED_NOW.with(|c| *c.borrow())
}

/// For the tests: the versions the question was asked about again, oldest first.
#[cfg(any(test, feature = "scenarios"))]
pub fn asked_again_for_test() -> Vec<String> {
    ASKED_AGAIN.with(|a| a.borrow().clone())
}

/// Ask the question the start-up check asked (「新しいバージョンが見つかりました。更新しますか？」) again. A click asks
/// whatever was answered before and whatever the setting says: an update that was refused is still there.
pub(crate) fn offer_again(cx: &mut App) {
    let _ = &cx;
    let Some(found) = AVAILABLE.with(|a| a.borrow().clone()) else { return };
    #[cfg(any(test, feature = "scenarios"))]
    {
        match &found {
            Found::Ready { version, .. } => ASKED_AGAIN.with(|a| a.borrow_mut().push(version.clone())),
            // The click always gets the alert (the once-per-process limit is the start-up's).
            Found::Manual { kind, .. } => ALERTS.with(|a| a.borrow_mut().push(*kind)),
            Found::Nothing | Found::Failed => {}
        }
        return;
    }
    #[allow(unreachable_code)]
    cx.spawn(async move |cx: &mut AsyncApp| match found {
        Found::Ready { version, zip } => offer(cx, version, zip, true).await,
        Found::Manual { version, kind } => show_failed(cx, kind, &version).await,
        Found::Nothing | Found::Failed => {}
    })
    .detach();
}

/// ヘルプ > 更新を確認 / the start page's 更新を確認: the user's own check, whatever the setting 起動時に更新を確かめる says
/// and whether the start-up question was refused. A newer version asks the update question; none says so (「最新です」);
/// a check that could not be made says so too. Never on iOS and Android (`check_inner`). Not in the browser (no updater there; the caller does not show it).
pub fn check_now(cx: &mut App) {
    #[cfg(any(test, feature = "scenarios"))]
    {
        let _ = &cx;
        CHECKED_NOW.with(|c| *c.borrow_mut() += 1);
        return;
    }
    #[allow(unreachable_code)]
    {
        if CHECKING.with(|c| c.replace(true)) {
            return;
        }
        // Advance the UI check epoch so any in-flight `background_check` knows the user's check took ownership of the prompt.
        CHECK_EPOCH.with(|e| e.set(e.get().wrapping_add(1)));
        cx.spawn(async move |cx: &mut AsyncApp| {
            // A version the start-up check found and downloaded is asked about at once.
            let known = AVAILABLE.with(|a| a.borrow().clone());
            let found = match known {
                Some(found @ (Found::Ready { .. } | Found::Manual { .. })) => found,
                _ => {
                    let found = cx.background_executor().spawn(async { check() }).await;
                    LAST_BACKGROUND.with(|l| l.set(Some(crate::clock::unix_millis())));
                    found
                }
            };
            if matches!(found, Found::Ready { .. } | Found::Manual { .. }) {
                AVAILABLE.with(|a| *a.borrow_mut() = Some(found.clone()));
                cx.update(|cx| cx.refresh_windows());
            }
            match found {
                Found::Ready { version, zip } => offer(cx, version, zip, true).await,
                Found::Manual { version, kind } => show_failed(cx, kind, &version).await,
                Found::Nothing => {
                    let detail = i18n::format("fix.update.latest.detail", &[("current", &CURRENT)]);
                    prompt(cx, PromptLevel::Info, i18n::text("fix.update.latest").to_string(), detail, vec![PromptButton::ok("OK")]).await;
                }
                Found::Failed => {
                    let log = paths::log_file().map(|p| p.display().to_string()).unwrap_or_default();
                    let detail = format!("{}\n\n{}", i18n::text("fix.update.check-failed.detail"), i18n::format("fix.update.log-path", &[("log", &log)]));
                    prompt(cx, PromptLevel::Warning, i18n::text("fix.update.check-failed").to_string(), detail, vec![PromptButton::ok("OK")]).await;
                }
            }
            CHECKING.with(|c| c.set(false));
        })
        .detach();
    }
}

/// Called once the first window is open: look for an update without delaying anything. The check is made whatever the setting
/// 起動時に更新を確かめる says (the start window's 「ibisOffice を更新する」 button needs it); the setting only decides whether
/// the question 「更新しますか？」 is asked by itself.
pub fn start(cx: &mut App) {
    background_check(cx, check_enabled(), Duration::from_secs(3));
}

/// A start window was opened (at launch or by the logo): look for an update in the background, unless that was done lately.
/// Nothing is asked; the window shows 「ibisOffice を更新する」 once a newer version is known. Not in the browser.
pub(crate) fn check_for_start_window(cx: &mut App) {
    background_check(cx, false, Duration::ZERO);
}

/// Minutes during which a check that was made is not made again.
const RECHECK_MILLIS: u64 = 30 * 60 * 1000;

ibis_tls::thread_local! {
    /// A background check is running.
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// When the last background check was started (`clock::unix_millis`).
    static LAST_BACKGROUND: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// Incremented whenever `check_now` takes over, so an overlapping `background_check` does not show a duplicate prompt.
    static CHECK_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn background_check(cx: &mut App, ask: bool, delay: Duration) {
    // No network in the tests.
    #[cfg(any(test, feature = "scenarios"))]
    {
        let _ = (&cx, ask, delay);
        return;
    }
    #[allow(unreachable_code)]
    {
        let now = crate::clock::unix_millis();
        // A newer version is already known; or a check (background or user-initiated) was made lately or is running.
        if available_version().is_some() || BACKGROUND.with(|b| b.get()) || CHECKING.with(|c| c.get()) {
            return;
        }
        if LAST_BACKGROUND.with(|l| l.get()).is_some_and(|last| now.saturating_sub(last) < RECHECK_MILLIS) {
            return;
        }
        let epoch = CHECK_EPOCH.with(|e| e.get());
        BACKGROUND.with(|b| b.set(true));
        LAST_BACKGROUND.with(|l| l.set(Some(now)));
        cx.spawn(async move |cx: &mut AsyncApp| {
            if !delay.is_zero() {
                // Not while the app is starting.
                cx.background_executor().timer(delay).await;
                if available_version().is_some() || CHECKING.with(|c| c.get()) || CHECK_EPOCH.with(|e| e.get()) != epoch {
                    BACKGROUND.with(|b| b.set(false));
                    return;
                }
            }
            let found = cx.background_executor().spawn(async { check() }).await;
            BACKGROUND.with(|b| b.set(false));
            if matches!(found, Found::Ready { .. } | Found::Manual { .. }) {
                AVAILABLE.with(|a| *a.borrow_mut() = Some(found.clone()));
                // The start window shows its button.
                cx.update(|cx| cx.refresh_windows());
            }
            // If `check_now` joined this same flight, it owns presenting the single prompt to the user.
            if !ask || CHECKING.with(|c| c.get()) || CHECK_EPOCH.with(|e| e.get()) != epoch {
                return;
            }
            match found {
                Found::Nothing | Found::Failed => {}
                found @ Found::Manual { .. } => {
                    // At every start, once in the process: the alert has the download button, so an update that cannot be made
                    // by the app is still reached.
                    if let Some(kind) = startup_alert(&found) {
                        if let Found::Manual { version, .. } = &found {
                            show_failed(cx, kind, version).await;
                        }
                    }
                }
                Found::Ready { version, zip } => offer(cx, version, zip, false).await,
            }
        })
        .detach();
    }
}

/// The steps up to the downloaded zip (run off the main thread), coalesced across overlapping callers in this process.
fn check() -> Found {
    run_check_with(|| installed_copy().map(|_| ()))
}

fn run_check_with(install_ok: impl FnOnce() -> Result<(), String>) -> Found {
    CHECK_FLIGHT.run(|| check_inner(install_ok))
}

fn check_inner(install_ok: impl FnOnce() -> Result<(), String>) -> Found {
    // iOS and Android: the store updates the app, so nothing is read from the network, whoever asks (every check comes through here).
    // The same on a system version.txt has no line for.
    if crate::mobile_os::is_mobile_os() || version::PLATFORM.is_empty() {
        return Found::Nothing;
    }
    cleanup_old_files();
    clear_attempts_if_updated();

    let url = env("IBIS_UPDATE_URL_BASE").map(|base| format!("{}/version.txt", base.trim_end_matches('/'))).unwrap_or_else(|| VERSION_URL.to_string());
    let text = match fetch_text(&url) {
        Ok(text) => text,
        Err(reason) => return check_failed(&format!("version.txt could not be read: {reason}")),
    };
    let Some(latest) = version::find(&text, version::PLATFORM) else {
        return check_failed(&format!("version.txt has no line for {}", version::PLATFORM));
    };
    if !version::is_newer(&latest, CURRENT) {
        return Found::Nothing;
    }
    let Some(log) = log_for(&latest) else { return Found::Failed };
    log.ok("check", &format!("a newer version: {latest} (current {CURRENT})"));

    if attempts(&latest) >= MAX_ATTEMPTS {
        log.info("check", &format!("{MAX_ATTEMPTS} attempts at {latest} did not end in it running: no more offers"));
        return Found::Manual { version: latest, kind: ManualKind::Other };
    }
    if let Err(reason) = install_ok() {
        log.fail("check", &format!("this copy cannot update itself: {reason}"));
        return unusable_copy(&latest, &reason);
    }

    match download(&log, &latest) {
        Ok(zip) => Found::Ready { version: latest, zip },
        Err(err) => {
            log.fail("download", &err);
            Found::Failed
        }
    }
}

/// The check ended with no answer: the reason goes to the log (#501), under the version that runs (the new one is not known).
fn check_failed(reason: &str) -> Found {
    if let Some(log) = log_for(CURRENT) {
        log.fail("check", reason);
    }
    Found::Failed
}

/// The result when this copy cannot update itself (`reason` of `installed_copy`). Not an attempt (`count_attempt` is for updates
/// that were started and failed): at every start the alert with the download button is shown, once per process.
fn unusable_copy(latest: &str, reason: &str) -> Found {
    let kind = if reason.contains("App Translocation") {
        ManualKind::Translocated
    } else if reason.starts_with("a Flatpak") {
        ManualKind::Flatpak
    } else if reason.starts_with("a build run") {
        ManualKind::Source
    } else if reason.contains(" is not writable") {
        ManualKind::NotWritable
    } else {
        ManualKind::Other
    };
    Found::Manual { version: latest.to_string(), kind }
}

/// Folders of finished or older updates left in the update folder (an updater on Windows cannot remove the folder it runs from).
fn cleanup_old_files() {
    let Some(root) = paths::update_root() else { return };
    let Ok(entries) = std::fs::read_dir(&root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if version::valid(&name) && !version::is_newer(&name, CURRENT) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

// ---- Attempts ----------------------------------------------------------

/// How many times an update to `version` was started.
fn attempts(version: &str) -> u32 {
    let stored = settings::get(ATTEMPT_KEY).unwrap_or_default();
    match stored.split_once(':') {
        Some((v, n)) if v == version => n.parse().unwrap_or(0),
        _ => 0,
    }
}

fn count_attempt(version: &str) {
    settings::set(ATTEMPT_KEY, &format!("{version}:{}", attempts(version) + 1));
}

/// Running the version an attempt was for (or a newer one): that attempt worked.
fn clear_attempts_if_updated() {
    let stored = settings::get(ATTEMPT_KEY).unwrap_or_default();
    if let Some((v, _)) = stored.split_once(':')
        && !version::is_newer(v, CURRENT)
    {
        settings::set(ATTEMPT_KEY, "");
    }
}

// ---- Where this copy is installed --------------------------------------

/// How many files the install folder holds that no version of ibisOffice distributed (the user's own). Windows only: the folder is the
/// user's too there; the macOS .app and the Linux AppImage are one unit with nothing of the user's in them.
fn user_files_in_install_folder() -> Option<usize> {
    if !cfg!(windows) {
        return None;
    }
    let dir = installed_copy().ok()?;
    Some(ibis_office_updater::swap::user_files(&dir, &ibis_office_updater::swap::parse_list(ibis_office_updater::swap::DISTRIBUTED)).len())
}

/// The old version an update moved aside (`<installed>.update-backup`) is removed at the first start of a new version (called by the
/// startup migration, once per upgrade). The updater removes it itself once the new version runs, but it cannot while the old
/// `ibisOffice.exe` still runs (Windows: "os error 5", about 100 MB left); the new version's first start is when it is safe. Failures
/// are only logged: the next update replaces the leftover anyway.
pub(crate) fn remove_leftover_backup() {
    let Ok(dir) = installed_copy() else { return };
    std::thread::spawn(move || {
        let backup = ibis_office_updater::swap::backup_of(&dir);
        if !backup.exists() {
            return;
        }
        #[cfg(target_os = "macos")]
        let result = ibis_office_updater::swap::cleanup(&dir);
        #[cfg(not(target_os = "macos"))]
        let result = if backup.is_dir() { ibis_office_updater::swap::cleanup_files(&dir) } else { std::fs::remove_file(&backup).map_err(|e| e.to_string()) };
        if let Some(log) = log_for(env!("IBIS_VERSION")) {
            match result {
                Ok(()) => log.ok("leftover-backup", &format!("removed {} at the first start of the new version", backup.display())),
                Err(e) => log.fail("leftover-backup", &format!("could not remove {}: {e} (the next update replaces it)", backup.display())),
            }
        }
    });
}

/// The installed copy to replace: the `.app` (macOS), the folder of `ibisOffice.exe` (Windows) or the AppImage (Linux), or why it cannot be.
fn installed_copy() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let exe = crate::plain_path::canonical(&exe).unwrap_or(exe);
    let text = exe.to_string_lossy().replace('\\', "/");
    // A Flatpak is updated by installing the new bundle again (the sandbox's folders are not the app's to replace).
    if is_flatpak() {
        return Err("a Flatpak (it is updated by installing the new bundle: flatpak install --user --bundle)".into());
    }
    if text.contains("/target/release/") || text.contains("/target/debug/") || text.contains("/target/dist/") {
        return Err("a build run from the source tree".into());
    }
    #[cfg(target_os = "macos")]
    let app = {
        if text.contains("/AppTranslocation/") {
            return Err("running from macOS's App Translocation (move ibisOffice.app to Applications and open it from there)".into());
        }
        // Contents/MacOS/ibisOffice -> the .app.
        let app = exe.parent().and_then(Path::parent).and_then(Path::parent).map(Path::to_path_buf);
        match app {
            Some(app) if app.extension().is_some_and(|e| e == "app") => app,
            _ => return Err(format!("{} is not inside an .app", exe.display())),
        }
    };
    // The AppImage its runtime started this copy from.
    #[cfg(target_os = "linux")]
    let app = match env("APPIMAGE") {
        Some(appimage) => PathBuf::from(appimage),
        None => return Err("a build run without its AppImage (APPIMAGE is not set)".into()),
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let app = exe.parent().map(Path::to_path_buf).ok_or("no folder")?;
    let parent = app.parent().ok_or("no parent folder")?;
    probe_writable(parent, &app)?;
    Ok(app)
}

/// Whether the update can do what it needs to do. Windows (`swap::install_files`): a backup *folder* `<app>.update-backup` is made beside the
/// app folder (so `parent` must allow making a folder, not a file: a standard user can make a folder in `C:\` but not a file, #268) and the
/// files inside the app folder are replaced (so `app` must allow writing a file). macOS and Linux: a copy is made beside the app, so a file
/// is written in `parent`.
#[cfg(windows)]
fn probe_writable(parent: &Path, app: &Path) -> Result<(), String> {
    let dir = parent.join(format!(".ibis-update-probe-{}", std::process::id()));
    match std::fs::create_dir(&dir) {
        Ok(()) => {
            let _ = std::fs::remove_dir(&dir);
        }
        Err(err) => return Err(format!("{} is not writable (a folder cannot be made in it): {err}", parent.display())),
    }
    let file = app.join(format!(".ibis-update-probe-{}", std::process::id()));
    match std::fs::write(&file, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&file);
            Ok(())
        }
        Err(err) => Err(format!("{} is not writable: {err}", app.display())),
    }
}

#[cfg(not(windows))]
fn probe_writable(parent: &Path, _app: &Path) -> Result<(), String> {
    let probe = parent.join(format!(".ibis-update-probe-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(err) => Err(format!("{} is not writable: {err}", parent.display())),
    }
}

// ---- Downloading -------------------------------------------------------

fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// Run a command, with its output as the error when it fails.
fn run(command: &mut Command) -> Result<String, String> {
    let out = command.output().map_err(|e| format!("{:?}: {e}", command.get_program()))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        return Ok(stdout);
    }
    Err(format!("{:?} {}: {} {}", command.get_program(), out.status, stdout.trim(), String::from_utf8_lossy(&out.stderr).trim()))
}

fn curl(url: &str, max_seconds: u32) -> Command {
    let mut curl = command("curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--connect-timeout", "10", "--max-time", &max_seconds.to_string()]);
    if env("IBIS_UPDATE_URL_BASE").is_none() {
        // Only https, also after a redirect.
        curl.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    curl.arg(url);
    curl
}

fn fetch_text(url: &str) -> Result<String, String> {
    run(&mut curl(url, 20))
}

/// The file of `version` on the Releases page: a zip, or on Linux the AppImage itself.
fn zip_name(version: &str) -> String {
    let extension = if cfg!(target_os = "linux") { "AppImage" } else { "zip" };
    format!("ibisOffice-{version}-{}.{extension}", version::PLATFORM)
}

/// Whether this PC is a Windows ARM64 one, whichever build (ARM64 or x64 under emulation) is running (#282). `IBIS_WINDOWS_ARM64` = `1` / `0` overrides it (the tests).
fn windows_arm64_pc() -> bool {
    match env("IBIS_WINDOWS_ARM64").as_deref() {
        Some("1") => return true,
        Some(_) => return false,
        None => {}
    }
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64};
        use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
        let mut process = IMAGE_FILE_MACHINE::default();
        let mut native = IMAGE_FILE_MACHINE::default();
        // SAFETY: both out parameters are valid for the call; the pseudo handle of the current process needs no closing.
        let ok = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut native)) };
        ok.is_ok() && native == IMAGE_FILE_MACHINE_ARM64
    }
    #[cfg(not(windows))]
    false
}

/// The files of `version` this PC can use, the best first: a Windows ARM64 PC takes `ibisOffice-<version>-Windows-arm64.zip` and, where the
/// release has none, the x64 zip (it runs under emulation). The other platforms have the one file.
fn zip_names(version: &str) -> Vec<String> {
    if cfg!(windows) && windows_arm64_pc() {
        vec![format!("ibisOffice-{version}-{}-arm64.zip", version::PLATFORM), zip_name(version)]
    } else {
        vec![zip_name(version)]
    }
}

fn zip_url(name: &str, version: &str) -> String {
    match env("IBIS_UPDATE_URL_BASE") {
        Some(base) => format!("{}/{name}", base.trim_end_matches('/')),
        None => format!("https://github.com/ibisjp/ibis-office/releases/download/v{version}/{name}"),
    }
}

/// The first 64 hex digits in a `.sha256` file (`<hex>  <file name>` or just `<hex>`), lower case.
fn parse_sha256(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_ascii_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

pub(crate) fn sha256_of(file: &Path) -> Result<String, String> {
    #[cfg(windows)]
    let out = run(command("certutil").args(["-hashfile"]).arg(file).arg("SHA256"))?;
    // coreutils, on every Linux (shasum is Perl's).
    #[cfg(target_os = "linux")]
    let out = run(command("sha256sum").arg(file))?;
    #[cfg(not(any(windows, target_os = "linux")))]
    let out = run(command("shasum").args(["-a", "256"]).arg(file))?;
    hash_in_output(&out).ok_or_else(|| format!("no hash in the output: {out}"))
}

/// The hash in the output of `certutil` (a line of the hash, maybe with
/// spaces between its bytes, after a heading), `sha256sum` and `shasum`
/// (the hash, then the file's name).
fn hash_in_output(out: &str) -> Option<String> {
    let is_hash = |word: &String| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit());
    out.lines().find_map(|line| {
        let first = line.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
        let joined = line.split_whitespace().collect::<String>().to_ascii_lowercase();
        [first, joined].into_iter().find(is_hash)
    })
}

/// Per-directory mutex inside this process so two threads never race on the same update folder.
fn download_dir_lock(dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>> = OnceLock::new();
    // limit-ok: weak references are pruned once no download for that folder is active.
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.retain(|_, v| v.strong_count() > 0);
    if let Some(existing) = guard.get(dir).and_then(Weak::upgrade) {
        return existing;
    }
    let lock = Arc::new(Mutex::new(()));
    guard.insert(dir.to_path_buf(), Arc::downgrade(&lock));
    lock
}

/// Removes only this caller's unique `.part` file on error or panic, never touching the shared folder or another caller's file.
struct PartGuard(Option<PathBuf>);

impl PartGuard {
    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for PartGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Rename `part` to `zip`, tolerating a concurrent process that already published a verified `zip` on Windows.
fn publish_part(part: &Path, zip: &Path, expected_hash: Option<&str>) -> Result<(), String> {
    match std::fs::rename(part, zip) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            if zip.is_file() {
                let can_replace = match expected_hash {
                    Some(expected) => match sha256_of(zip) {
                        Ok(actual) if actual == expected => {
                            let _ = std::fs::remove_file(part);
                            return Ok(());
                        }
                        // Only delete `zip` when we actually verified its contents are stale/corrupt;
                        // do not unlink another process's active file on a transient read error.
                        Ok(_) => true,
                        Err(_) => false,
                    },
                    None => match std::fs::metadata(zip) {
                        Ok(meta) if meta.len() > 0 => {
                            let _ = std::fs::remove_file(part);
                            return Ok(());
                        }
                        Ok(_) => true,
                        Err(_) => false,
                    },
                };
                if can_replace {
                    let _ = std::fs::remove_file(zip);
                    if std::fs::rename(part, zip).is_ok() {
                        return Ok(());
                    }
                }
            }
            Err(format!("{}: {first_err}", zip.display()))
        }
    }
}

/// Download `version`'s zip (Linux: AppImage) into its update folder; on Windows and Linux it must match its `.sha256`.
fn download(log: &Log, version: &str) -> Result<PathBuf, String> {
    let dir = paths::update_dir(version).ok_or("no folder for the update")?;
    let lock = download_dir_lock(&dir);
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    download_unlocked(log, version, &dir)
}

/// Whether a download is checked against the release's `.sha256` file (and a file already downloaded is used again when it matches): on Windows and Linux.
/// On macOS the app in the zip is checked by its signature instead (`codesign --verify`, Gatekeeper) before anything in it is run, so the zip is downloaded
/// each time. The product and the tests read this one place (#433 T07).
const CHECKS_SHA256: bool = cfg!(any(windows, target_os = "linux"));

fn download_unlocked(log: &Log, version: &str, dir: &Path) -> Result<PathBuf, String> {
    static PART_SEQ: AtomicU64 = AtomicU64::new(1);

    // Keep the shared version folder intact instead of `remove_dir_all`, so concurrent callers never delete each other's files (#433).
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The best file first; a 404 (a release without the ARM64 zip) goes on to the next one.
    let names = zip_names(version);
    let mut found = None;
    for (index, name) in names.iter().enumerate() {
        let zip = dir.join(name);
        let url = zip_url(name, version);
        // Reuse an already-downloaded file when its SHA-256 matches the release's `.sha256`.
        if CHECKS_SHA256
            && let Ok(meta) = std::fs::metadata(&zip)
            && meta.is_file()
            && meta.len() > 0
            && let Ok(sha_text) = fetch_text(&format!("{url}.sha256"))
            && let Some(expected) = parse_sha256(&sha_text)
            && sha256_of(&zip).is_ok_and(|actual| actual == expected)
        {
            log.ok("download", &format!("reused verified {} ({} bytes)", zip.display(), meta.len()));
            return Ok(zip);
        }
        let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
        let part = dir.join(format!("{name}.part-{}-{seq}", std::process::id()));
        let part_guard = PartGuard(Some(part.clone()));
        log.start("download", &url);
        match run(curl(&url, 1800).arg("--output").arg(&part)) {
            Ok(_) => {
                let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                if size == 0 {
                    return Err("downloaded file is empty".into());
                }
                found = Some((name.clone(), part, part_guard, url, size));
                break;
            }
            Err(err) if err.contains("404") && index + 1 < names.len() => log.fail("download", &format!("{err} (trying {})", names[index + 1])),
            Err(err) => {
                // curl exit 22 with a 404: the version.txt was pushed before the release was made.
                let hint = if err.contains("404") { " (not published yet?)" } else { "" };
                return Err(format!("{err}{hint}"));
            }
        }
    }
    let (name, part, mut part_guard, url, size) = found.ok_or("no file to download")?;
    let zip = dir.join(&name);
    log.ok("download", &format!("{size} bytes"));

    let mut expected_hash = None;
    if CHECKS_SHA256 {
        log.start("verify-hash", "SHA-256 against the .sha256 file");
        let verified = (|| {
            let expected = parse_sha256(&fetch_text(&format!("{url}.sha256"))?).ok_or("the .sha256 file has no hash")?;
            let actual = sha256_of(&part)?;
            if expected == actual { Ok(expected) } else { Err(format!("the download's SHA-256 is {actual}, the .sha256 file says {expected}")) }
        })();
        match verified {
            Ok(expected) => {
                expected_hash = Some(expected);
                log.ok("verify-hash", "the hash matches");
            }
            Err(err) => return Err(format!("not installing: {err}")),
        }
    }
    publish_part(&part, &zip, expected_hash.as_deref())?;
    part_guard.disarm();
    Ok(zip)
}

// ---- Unpacking and checking --------------------------------------------

/// Whether the signature check may be skipped: asked for with `IBIS_UPDATE_SKIP_SIGNATURE=1` and this app is not itself ibis inc.'s signed one (so a release cannot be told to skip it).
#[cfg(target_os = "macos")]
fn signature_check_may_be_skipped() -> bool {
    if env("IBIS_UPDATE_SKIP_SIGNATURE").as_deref() != Some("1") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let info = run_stderr(command("codesign").args(["-dv", "--verbose=2"]).arg(exe));
    !info.contains(&format!("TeamIdentifier={TEAM_ID}"))
}

/// The error stream of a command (codesign writes its report there), whether or not it succeeds.
#[cfg(target_os = "macos")]
fn run_stderr(command: &mut Command) -> String {
    command.output().map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default()
}

/// Unpacked and checked: the new copy and the updater inside it.
struct Unpacked {
    /// The new `.app` (macOS), folder (Windows) or AppImage (Linux).
    new: PathBuf,
    /// None on Linux, where ibisOffice puts the new AppImage in place itself.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    updater: PathBuf,
}

/// Check the AppImage downloaded (run off the main thread): an ELF program
/// with AppImage's mark, nothing to unpack.
#[cfg(target_os = "linux")]
fn unpack(log: &Log, _version: &str, appimage: &Path) -> Result<Unpacked, String> {
    use std::io::Read as _;
    log.start("verify-app", &appimage.display().to_string());
    let mut head = [0u8; 11];
    std::fs::File::open(appimage).and_then(|mut f| f.read_exact(&mut head)).map_err(|e| format!("{}: {e}", appimage.display()))?;
    if head[..4] != *b"\x7fELF" || head[8..11] != *b"AI\x02" {
        return Err(format!("{} is not an AppImage", appimage.display()));
    }
    log.ok("verify-app", "an AppImage");
    Ok(Unpacked { new: appimage.to_path_buf(), updater: PathBuf::new() })
}

/// Unpack `zip` and check what is in it (run off the main thread).
#[cfg(not(target_os = "linux"))]
fn unpack(log: &Log, version: &str, zip: &Path) -> Result<Unpacked, String> {
    let dir = zip.parent().ok_or("no folder")?.join("unpacked");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    log.start("unpack", &zip.display().to_string());
    #[cfg(target_os = "macos")]
    run(command("ditto").args(["-x", "-k"]).arg(zip).arg(&dir))?;
    #[cfg(not(target_os = "macos"))]
    run(command("tar").arg("-xf").arg(zip).arg("-C").arg(&dir))?;
    log.ok("unpack", &dir.display().to_string());

    #[cfg(target_os = "macos")]
    {
        let app = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("the zip has no .app")?;
        log.start("verify-app", &app.display().to_string());
        let plist = app.join("Contents/Info.plist");
        let found = run(command("/usr/libexec/PlistBuddy").args(["-c", "Print :CFBundleShortVersionString"]).arg(&plist))?;
        if found.trim() != version {
            return Err(format!("the new app is version {}, not {version}", found.trim()));
        }
        if signature_check_may_be_skipped() {
            log.info("verify-app", "the signature check is skipped (IBIS_UPDATE_SKIP_SIGNATURE, an app not signed by ibis inc.)");
        } else {
            run(command("codesign").args(["--verify", "--deep", "--strict"]).arg(&app)).map_err(|e| format!("codesign --verify: {e}"))?;
            let info = run_stderr(command("codesign").args(["-dv", "--verbose=2"]).arg(&app));
            if !info.contains(&format!("TeamIdentifier={TEAM_ID}")) {
                return Err(format!("the new app is not signed by team {TEAM_ID}"));
            }
            run(command("spctl").args(["-a", "-t", "exec"]).arg(&app)).map_err(|e| format!("spctl: {e}"))?;
        }
        let updater = app.join("Contents/MacOS/ibisOfficeUpdater");
        if !updater.is_file() {
            return Err("the new app has no ibisOfficeUpdater".into());
        }
        log.ok("verify-app", &format!("version {version}"));
        Ok(Unpacked { new: app, updater })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = version;
        // The zip holds one folder, ibisOffice\ (ibisOffice.exe, ibisOfficeUpdater.exe, Resources\).
        let folder = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).find(|p| p.join("ibisOffice.exe").is_file()).ok_or("the zip has no folder with ibisOffice.exe")?;
        let updater = folder.join("ibisOfficeUpdater.exe");
        if !updater.is_file() {
            return Err("the new folder has no ibisOfficeUpdater.exe".into());
        }
        log.ok("verify-app", &folder.display().to_string());
        Ok(Unpacked { new: folder, updater })
    }
}

// ---- Asking, then handing over -----------------------------------------

/// Whether any window has edits not yet saved (the same sign the close confirmation uses).
fn any_unsaved(cx: &mut App) -> bool {
    use crate::editor::BaseEditor;
    let mut unsaved = false;
    for window in cx.windows() {
        if let Some(root) = window.downcast::<gpui_kit::component::Root>() {
            let _ = root.update(cx, |root, _, app| {
                if let Ok(editor) = root.view().clone().downcast::<BaseEditor>() {
                    let editor = editor.read(app);
                    unsaved |= editor.has_document && editor.document.can_undo();
                }
            });
        }
    }
    unsaved
}

/// Show a prompt over the active window; the index of the button chosen.
async fn prompt(cx: &mut AsyncApp, level: PromptLevel, message: String, detail: String, buttons: Vec<PromptButton>) -> Option<usize> {
    let receiver = cx.update(|cx| {
        let window = cx.active_window().or_else(|| cx.windows().first().copied())?;
        window.update(cx, |_, window, cx| window.prompt(level, &message, Some(&detail), &buttons, cx)).ok()
    })?;
    receiver.await.ok()
}

/// The title, the detail and the buttons' captions of the alert for a copy that cannot update itself.
fn alert_words(kind: ManualKind, version: &str) -> (String, String, Vec<String>) {
    let open = i18n::text("fix.update.open-site").to_string();
    match kind {
        ManualKind::Flatpak => (
            i18n::format("fix.update.manual", &[("version", &version)]),
            i18n::format("fix.update.flatpak.detail", &[("command", &flatpak_command(version)), ("url", &RELEASES_URL)]),
            vec![open, i18n::text("fix.update.copy-command").to_string(), "OK".to_string()],
        ),
        ManualKind::Source => (
            i18n::format("fix.update.manual", &[("version", &version)]),
            i18n::format("fix.update.source.detail", &[("url", &RELEASES_URL)]),
            vec![open, "OK".to_string()],
        ),
        ManualKind::Translocated | ManualKind::NotWritable | ManualKind::Other => {
            let log = paths::log_file().map(|p| p.display().to_string()).unwrap_or_default();
            let body = match kind {
                ManualKind::Translocated => i18n::format("fix.update.translocated.detail", &[("url", &RELEASES_URL)]),
                ManualKind::NotWritable => i18n::text("fix.update.not-writable.detail").to_string(),
                _ => i18n::format("fix.update.failed.detail", &[("url", &RELEASES_URL)]),
            };
            (
                i18n::text("fix.update.failed").to_string(),
                format!("{body}\n\n{}", i18n::format("fix.update.log-path", &[("log", &log)])),
                vec![open, "OK".to_string()],
            )
        }
    }
}

async fn show_failed(cx: &mut AsyncApp, kind: ManualKind, version: &str) {
    let (title, detail, captions) = alert_words(kind, version);
    let mut captions = captions.into_iter();
    let mut buttons = vec![PromptButton::ok(captions.next().unwrap_or_default())];
    let copy = kind == ManualKind::Flatpak;
    if copy {
        buttons.push(PromptButton::ok(captions.next().unwrap_or_default()));
    }
    buttons.push(PromptButton::cancel(captions.next().unwrap_or_default()));
    match prompt(cx, PromptLevel::Warning, title, detail, buttons).await {
        Some(0) => cx.update(|cx| crate::external::open_url(RELEASES_URL, cx)),
        Some(1) if copy => cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(flatpak_command(version)))),
        _ => {}
    }
}

async fn offer(cx: &mut AsyncApp, version: String, zip: PathBuf, asked_by_user: bool) {
    // Not while there is work not saved: the app quits when the update starts. (Not at the user's own click: the question is
    // shown at once, and saying はい with work unsaved is turned away below.)
    while !asked_by_user && cx.update(|cx| any_unsaved(cx)) {
        cx.background_executor().timer(Duration::from_secs(30)).await;
    }
    let answer = if env("IBIS_UPDATE_AUTO_YES").as_deref() == Some("1") {
        Some(0)
    } else {
        let buttons = vec![PromptButton::ok(i18n::text("fix.update.yes")), PromptButton::cancel(i18n::text("fix.update.no"))];
        let mut detail = i18n::format("fix.update.found.detail", &[("version", &version), ("current", &CURRENT)]).to_string();
        // Windows: files of the user's in the install folder stay, but they are better elsewhere (GitHub issue #136).
        if let Some(count) = user_files_in_install_folder().filter(|n| *n > 0) {
            detail = format!("{detail}\n\n{}", i18n::plural("fix.update.user-files", Some(count as u64), &[("count", &count.to_string())]));
        }
        prompt(cx, PromptLevel::Info, i18n::text("fix.update.found").to_string(), detail, buttons).await
    };
    if answer != Some(0) {
        if let Some(log) = log_for(&version) {
            log.info("offer", "the user chose not to update now");
        }
        return;
    }
    if cx.update(|cx| any_unsaved(cx)) {
        // Edited while the question was open: ask again next time.
        if let Some(log) = log_for(&version) {
            log.info("offer", "there is unsaved work: not updating now");
        }
        return;
    }
    let zip_for_task = zip.clone();
    let version_for_task = version.clone();
    let unpacked = cx
        .background_executor()
        .spawn(async move {
            let log = log_for(&version_for_task).ok_or("no log")?;
            unpack(&log, &version_for_task, &zip_for_task).inspect_err(|err| log.fail("unpack", err))
        })
        .await;
    let Ok(unpacked) = unpacked else {
        // Counts as an attempt: a release that cannot be unpacked or checked must not be offered at every start.
        count_attempt(&version);
        show_failed(cx, ManualKind::Other, &version).await;
        return;
    };
    let version_for_start = version.clone();
    let started = cx.update(|cx| {
        let log = log_for(&version_for_start)?;
        match start_updater(&log, &version_for_start, &unpacked) {
            Ok(()) => {
                // The updater waits for this process to end.
                cx.quit();
                Some(())
            }
            Err(err) => {
                log.fail("start-updater", &err);
                None
            }
        }
    });
    if started.is_none() {
        show_failed(cx, ManualKind::Other, &version).await;
    }
}

/// Put the new AppImage in the place of the one running and start it (Linux):
/// copied beside it, made executable, and renamed over it, so the AppImage is
/// at every moment either the old one or the new one whole.
#[cfg(target_os = "linux")]
fn start_updater(log: &Log, version: &str, unpacked: &Unpacked) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let old = installed_copy()?;
    count_attempt(version);
    let folder = old.parent().ok_or("no folder")?;
    let partial = folder.join(format!(".ibisOffice-{version}.partial-{}", std::process::id()));
    log.start("replace", &format!("{} -> {}", unpacked.new.display(), old.display()));
    let replaced = (|| {
        std::fs::copy(&unpacked.new, &partial).map_err(|e| format!("{}: {e}", partial.display()))?;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", partial.display()))?;
        std::fs::rename(&partial, &old).map_err(|e| format!("{}: {e}", old.display()))
    })();
    if let Err(err) = replaced {
        let _ = std::fs::remove_file(&partial);
        return Err(err);
    }
    log.ok("replace", "the new AppImage is in place");
    let mut app = command(&old.to_string_lossy());
    app.current_dir(std::env::temp_dir()) // temp-ok: only the folder the child starts in, nothing is made there
        .stdout(Stdio::null()).stderr(Stdio::null());
    // Not the variables this copy's runtime set: the new runtime sets its own.
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        app.env_remove(name);
    }
    if !crate::external::may_launch(|| format!("the new AppImage {}", old.display())) {
        return Ok(());
    }
    app.spawn().map_err(|e| format!("{}: {e}", old.display()))?;
    if let Some(dir) = paths::update_dir(version) {
        let _ = std::fs::remove_dir_all(dir);
    }
    log.ok("start", "the new version started; ibisOffice quits now");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn start_updater(log: &Log, version: &str, unpacked: &Unpacked) -> Result<(), String> {
    let old = installed_copy()?;
    let workdir = paths::update_dir(version).ok_or("no update folder")?;
    count_attempt(version);
    log.start("start-updater", &format!("{} for {} -> {}", unpacked.updater.display(), unpacked.new.display(), old.display()));
    let mut updater = command(&unpacked.updater.to_string_lossy());
    updater
        .args(["--pid", &std::process::id().to_string(), "--version", version, "--old"])
        .arg(&old)
        .arg("--new")
        .arg(&unpacked.new)
        .arg("--log")
        .arg(log.path())
        .arg("--workdir")
        .arg(&workdir)
        // Not inside the folder being replaced (Windows cannot rename a folder a process is in) or the one being removed.
        .current_dir(std::env::temp_dir()) // temp-ok: only the folder the child starts in, nothing is made there
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !crate::external::may_launch(|| format!("the updater {}", unpacked.updater.display())) {
        return Ok(());
    }
    updater.spawn().map_err(|e| format!("{}: {e}", unpacked.updater.display()))?;
    log.ok("start-updater", "started; ibisOffice quits now");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn a_sha256_file_names_the_hash_first() {
        let hash = "A".repeat(64);
        assert_eq!(parse_sha256(&format!("{hash}  ibisOffice-0.9.0-Windows.zip\n")), Some("a".repeat(64)));
        assert_eq!(parse_sha256(&hash), Some("a".repeat(64)));
        assert_eq!(parse_sha256("not a hash"), None);
        assert_eq!(parse_sha256(""), None);
    }

    #[test]
    fn the_hash_is_found_in_each_tool_s_output() {
        let hash = "ab".repeat(32);
        let spaced = hash.as_bytes().chunks(2).map(|b| std::str::from_utf8(b).unwrap()).collect::<Vec<_>>().join(" ");
        let certutil = format!("SHA256 hash of file x.zip:\r\n{spaced}\r\nCertUtil: -hashfile command completed successfully.\r\n");
        assert_eq!(hash_in_output(&certutil), Some(hash.clone()));
        assert_eq!(hash_in_output(&format!("{hash}  /tmp/a b/ibisOffice-0.9.0-Linux.AppImage.part\n")), Some(hash.clone()));
        assert_eq!(hash_in_output("nothing here\n"), None);
    }

    #[test]
    fn the_zip_is_named_for_the_version_and_platform() {
        let name = zip_name("0.9.0");
        assert!(name == "ibisOffice-0.9.0-macOS.zip" || name == "ibisOffice-0.9.0-Windows.zip" || name == "ibisOffice-0.9.0-Linux.AppImage");
    }

    #[test]
    fn a_windows_arm64_pc_prefers_the_arm64_zip_and_falls_back_to_the_x64_one() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: serialised by ENV_LOCK across tests in this module.
        unsafe { std::env::set_var("IBIS_WINDOWS_ARM64", "1") };
        let arm = zip_names("0.9.0");
        unsafe { std::env::set_var("IBIS_WINDOWS_ARM64", "0") };
        let plain = zip_names("0.9.0");
        unsafe { std::env::remove_var("IBIS_WINDOWS_ARM64") };
        assert_eq!(plain, vec![zip_name("0.9.0")]);
        if cfg!(windows) {
            assert_eq!(arm, vec!["ibisOffice-0.9.0-Windows-arm64.zip".to_string(), "ibisOffice-0.9.0-Windows.zip".to_string()]);
        } else {
            assert_eq!(arm, plain);
        }
    }

    // ---- #433 helpers --------------------------------------------------

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(1);
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-out/issue433-shell");
            let dir = root.join(format!("{label}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create test dir under target/test-out");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct EnvGuard {
        saved: Vec<(&'static str, Option<String>)>,
    }

    impl EnvGuard {
        fn set(pairs: &[(&'static str, Option<&str>)]) -> Self {
            let mut saved = Vec::with_capacity(pairs.len());
            for &(k, v) in pairs {
                saved.push((k, std::env::var(k).ok()));
                // SAFETY: all callers hold ENV_LOCK.
                match v {
                    Some(val) => unsafe { std::env::set_var(k, val) },
                    None => unsafe { std::env::remove_var(k) },
                }
            }
            Self { saved }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (k, prev) in self.saved.drain(..).rev() {
                // SAFETY: caller still holds ENV_LOCK until after this drops.
                match prev {
                    Some(val) => unsafe { std::env::set_var(k, val) },
                    None => unsafe { std::env::remove_var(k) },
                }
            }
        }
    }

    #[derive(Clone)]
    struct MockReply {
        status: u16,
        body: Vec<u8>,
        delay: Duration,
    }

    struct MockServer {
        base_url: String,
        routes: Arc<Mutex<HashMap<String, MockReply>>>,
        counts: Arc<Mutex<HashMap<String, usize>>>,
        zip_started: Arc<(Mutex<bool>, Condvar)>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start(routes: HashMap<String, MockReply>, watch_path: Option<String>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock update server");
            let addr = listener.local_addr().unwrap();
            listener.set_nonblocking(true).unwrap();

            let routes = Arc::new(Mutex::new(routes));
            let counts = Arc::new(Mutex::new(HashMap::new()));
            let zip_started = Arc::new((Mutex::new(false), Condvar::new()));
            let stop = Arc::new(AtomicBool::new(false));

            let routes_bg = Arc::clone(&routes);
            let counts_bg = Arc::clone(&counts);
            let started_bg = Arc::clone(&zip_started);
            let stop_bg = Arc::clone(&stop);

            let handle = std::thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let routes = Arc::clone(&routes_bg);
                            let counts = Arc::clone(&counts_bg);
                            let started = Arc::clone(&started_bg);
                            let watch = watch_path.clone();
                            std::thread::spawn(move || {
                                // Windows inherits the listener's non-blocking mode on accepted sockets.
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                                let mut req_bytes = Vec::new();
                                let mut chunk = [0u8; 1024];
                                while !req_bytes.windows(4).any(|w| w == b"\r\n\r\n") && req_bytes.len() < 16384 {
                                    match stream.read(&mut chunk) {
                                        Ok(0) | Err(_) => break,
                                        Ok(n) => req_bytes.extend_from_slice(&chunk[..n]),
                                    }
                                }
                                let req = String::from_utf8_lossy(&req_bytes);
                                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/").to_string();
                                *counts.lock().unwrap().entry(path.clone()).or_insert(0) += 1;
                                if watch.as_deref() == Some(path.as_str()) {
                                    let (lock, cv) = &*started;
                                    *lock.lock().unwrap() = true;
                                    cv.notify_all();
                                }
                                let reply = routes.lock().unwrap().get(&path).cloned();
                                match reply {
                                    Some(r) => {
                                        if !r.delay.is_zero() {
                                            std::thread::sleep(r.delay);
                                        }
                                        let reason = if r.status == 200 { "OK" } else { "Internal Server Error" };
                                        let header = format!(
                                            "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                            r.status,
                                            r.body.len()
                                        );
                                        let _ = stream.write_all(header.as_bytes());
                                        let _ = stream.write_all(&r.body);
                                    }
                                    None => {
                                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                    }
                                }
                                let _ = stream.flush();
                                let _ = stream.shutdown(std::net::Shutdown::Write);
                                let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                                while matches!(stream.read(&mut chunk), Ok(n) if n > 0) {}
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                        Err(_) => break,
                    }
                }
            });

            Self {
                base_url: format!("http://{addr}"),
                routes,
                counts,
                zip_started,
                stop,
                handle: Some(handle),
            }
        }

        fn wait_watched_started(&self, timeout: Duration) -> bool {
            let (lock, cv) = &*self.zip_started;
            let guard = lock.lock().unwrap();
            let (guard, _) = cv.wait_timeout_while(guard, timeout, |started| !*started).unwrap();
            *guard
        }

        fn count(&self, path: &str) -> usize {
            *self.counts.lock().unwrap().get(path).unwrap_or(&0)
        }

        fn set_route(&self, path: &str, reply: MockReply) {
            self.routes.lock().unwrap().insert(path.to_string(), reply);
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn test_payload_and_sha(dir: &Path, payload: &[u8]) -> String {
        let tmp = dir.join("_payload_hash.tmp");
        std::fs::write(&tmp, payload).expect("write payload for hashing");
        let hash = sha256_of(&tmp).expect("hash test payload");
        let _ = std::fs::remove_file(&tmp);
        hash
    }

    fn version_txt_for(version: &str) -> Vec<u8> {
        format!("{}\t{version}\n", version::PLATFORM).into_bytes()
    }

    fn leftover_part_files(dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains(".part")))
            .collect()
    }

    // ---- Why a check failed (#501) ---------------------------------------

    /// #501: a check that ends with no answer says why in updater.log, and the log has no password: not the one in the address, nor the one of a proxy curl names in its words.
    #[test]
    fn a_failed_check_leaves_its_reason_without_a_password() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("check-reason");
        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 503, body: Vec::new(), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);
        let address = server.base_url.replacen("http://", "http://made-up-name:made-up-word@", 1);
        // The lines the check adds to the log.
        let said = |proxy: Option<&str>| {
            let _env = EnvGuard::set(&[("IBIS_UPDATE_URL_BASE", Some(&address)), ("IBIS_UPDATE_DIR", Some(root.path().to_str().unwrap())), ("http_proxy", proxy), ("all_proxy", None), ("ALL_PROXY", None), ("no_proxy", None), ("NO_PROXY", None)]);
            let log = paths::log_file().unwrap();
            let _ = std::fs::remove_file(&log);
            assert!(matches!(check_inner(|| Ok(())), Found::Failed));
            let text = std::fs::read_to_string(&log).expect("a line in the log");
            assert_eq!(text.lines().count(), 1, "{text}");
            assert!(text.contains(&format!(" {CURRENT} check FAIL version.txt ")) && !text.contains("made-up"), "{text}");
            text
        };
        assert!(said(None).contains("503"));
        let of_proxy = said(Some("http://made-up-name:made-up word@127.0.0.1:1"));
        assert!(of_proxy.to_lowercase().contains("proxy"), "{of_proxy}");
        server.set_route("/version.txt", MockReply { status: 200, body: b"NoSuchSystem\t99.0.0\n".to_vec(), delay: Duration::ZERO });
        assert!(said(None).contains(version::PLATFORM));
    }

    // ---- iOS and Android: the store updates the app ---------------------

    /// On iOS and Android a check answers "nothing newer" and sends no request at all; the same check on a desktop reads version.txt.
    #[test]
    fn a_phone_never_asks_for_a_newer_version() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("mobile-no-check");
        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 200, body: version_txt_for("99.0.7"), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);
        let _env = EnvGuard::set(&[("IBIS_UPDATE_URL_BASE", Some(&server.base_url)), ("IBIS_UPDATE_DIR", Some(root.path().to_str().unwrap()))]);
        // `check_inner` and not `run_check_with`: the forced system is the thread's own, and a shared flight could be another thread's.
        let check = || check_inner(|| Err("not writable here".into()));
        {
            let _android = crate::mobile_os::ForcedAndroidOs::new();
            assert!(matches!(check(), Found::Nothing), "Android");
        }
        {
            let _ios = crate::mobile_os::ForcedMobileOs::new();
            assert!(matches!(check(), Found::Nothing), "iOS");
        }
        assert_eq!(server.counts.lock().unwrap().values().sum::<usize>(), 0, "no request of any kind");
        assert!(matches!(check(), Found::Manual { ref version, .. } if version == "99.0.7"), "a desktop still finds it");
        assert_eq!(server.count("/version.txt"), 1, "a desktop still asks");
    }

    // ---- T04: unwritable install folder (Program Files equivalent) -----

    #[test]
    fn issue433_t04_unwritable_folder_handled_safely() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("t04");
        let parent = root.path().join("install-root");
        let app = parent.join("ibisOffice");
        let update_dir = root.path().join("update-dir");
        std::fs::create_dir_all(&app).unwrap();
        let existing = app.join("ibisOffice.exe");
        std::fs::write(&existing, b"original-binary").unwrap();

        struct RestoreAcl(PathBuf);
        impl Drop for RestoreAcl {
            fn drop(&mut self) {
                #[cfg(windows)]
                {
                    let _ = Command::new("icacls").arg(&self.0).args(["/remove:d", "*S-1-1-0"]).output();
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
        let _restore = RestoreAcl(app.clone());
        #[cfg(windows)]
        {
            let out = Command::new("icacls").arg(&app).args(["/deny", "*S-1-1-0:(W)"]).output().expect("run icacls");
            assert!(out.status.success(), "icacls /deny failed: {}", String::from_utf8_lossy(&out.stderr));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555)).unwrap();
        }
        #[cfg(unix)]
        let _restore_parent = RestoreAcl(parent.clone());

        let err = probe_writable(&parent, &app).expect_err("read-only install folder must be rejected");
        let manual = unusable_copy("99.0.0", &err);
        assert!(matches!(manual, Found::Manual { ref version, kind: ManualKind::NotWritable } if version == "99.0.0"), "unexpected: {manual:?}");

        // End-to-end check path returns ManualKind::NotWritable without downloading, touching existing files, or counting attempts (K0292 T02).
        let prev_attempt = settings::get(ATTEMPT_KEY);
        settings::set(ATTEMPT_KEY, "");
        let zip_file = zip_name("99.0.0");
        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 200, body: version_txt_for("99.0.0"), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);
        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);
        let found = run_check_with(|| probe_writable(&parent, &app));
        assert!(matches!(found, Found::Manual { ref version, kind: ManualKind::NotWritable } if version == "99.0.0"), "unexpected: {found:?}");
        assert_eq!(server.count(&format!("/{zip_file}")), 0, "unwritable folder must not download zip");
        assert_eq!(std::fs::read(&existing).unwrap(), b"original-binary", "existing install files must remain intact");
        assert_eq!(attempts("99.0.0"), 0, "unwritable folder must not increment update attempts");
        settings::set(ATTEMPT_KEY, prev_attempt.as_deref().unwrap_or(""));
    }

    // ---- T05: check_now joins in-flight background download ------------

    #[test]
    fn issue433_t05_check_now_joins_inflight_background_download() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("t05");
        let update_dir = root.path().join("update-dir");
        let version = "99.0.5";
        let zip_file = zip_name(version);
        let zip_path = format!("/{zip_file}");
        let payload = b"PK\x03\x04issue433-t05-payload-bytes".to_vec();
        let hash = test_payload_and_sha(root.path(), &payload);

        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 200, body: version_txt_for(version), delay: Duration::ZERO });
        routes.insert(zip_path.clone(), MockReply { status: 200, body: payload.clone(), delay: Duration::from_millis(400) });
        routes.insert(format!("{zip_path}.sha256"), MockReply { status: 200, body: format!("{hash}  {zip_file}\n").into_bytes(), delay: Duration::ZERO });
        let server = MockServer::start(routes, Some(zip_path.clone()));

        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);
        settings::set(ATTEMPT_KEY, "");

        let bg = std::thread::spawn(|| run_check_with(|| Ok(())));
        assert!(server.wait_watched_started(Duration::from_secs(5)), "background download never started");
        // User clicks 更新を確認 while background download is still in flight.
        let manual = run_check_with(|| Ok(()));
        let bg_res = bg.join().expect("background thread panicked");

        let (Found::Ready { version: v1, zip: z1 }, Found::Ready { version: v2, zip: z2 }) = (bg_res, manual) else {
            panic!("both callers must receive Ready");
        };
        assert_eq!(v1, version);
        assert_eq!(v2, version);
        assert_eq!(z1, z2);
        assert_eq!(std::fs::read(&z1).unwrap(), payload);
        assert_eq!(server.count(&zip_path), 1, "zip must be downloaded only once");
        let log_text = std::fs::read_to_string(paths::log_file().unwrap()).unwrap_or_default();
        assert!(!log_text.contains("download FAIL"), "unexpected download FAIL in log:\n{log_text}");
        assert!(!log_text.contains("os error 2"), "unexpected os error 2 in log:\n{log_text}");
    }

    // ---- T06: rapid repeated checks download only once -----------------

    #[test]
    fn issue433_t06_rapid_repeated_checks_download_once() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("t06");
        let update_dir = root.path().join("update-dir");
        let version = "99.0.6";
        let zip_file = zip_name(version);
        let zip_path = format!("/{zip_file}");
        let payload = b"PK\x03\x04issue433-t06-rapid-checks".to_vec();
        let hash = test_payload_and_sha(root.path(), &payload);

        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 200, body: version_txt_for(version), delay: Duration::ZERO });
        routes.insert(zip_path.clone(), MockReply { status: 200, body: payload.clone(), delay: Duration::from_millis(400) });
        routes.insert(format!("{zip_path}.sha256"), MockReply { status: 200, body: format!("{hash}  {zip_file}\n").into_bytes(), delay: Duration::ZERO });
        let server = MockServer::start(routes, Some(zip_path.clone()));

        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);
        settings::set(ATTEMPT_KEY, "");

        // 1 leader (start) + 4 overlapping callers (check_for_start_window + 3 rapid check_now calls).
        let leader = std::thread::spawn(|| run_check_with(|| Ok(())));
        assert!(server.wait_watched_started(Duration::from_secs(5)), "leader download never started");
        let followers: Vec<_> = (0..4).map(|_| std::thread::spawn(|| run_check_with(|| Ok(())))).collect();
        let mut results = vec![leader.join().unwrap()];
        for f in followers {
            results.push(f.join().unwrap());
        }
        for res in results {
            assert!(matches!(res, Found::Ready { ref version, .. } if version == "99.0.6"), "unexpected result: {res:?}");
        }
        assert_eq!(server.count(&zip_path), 1, "rapid repeated checks must issue only 1 zip GET");
        let log_text = std::fs::read_to_string(paths::log_file().unwrap()).unwrap_or_default();
        assert!(!log_text.contains("FAIL"), "unexpected FAIL in log:\n{log_text}");
    }

    // ---- T07: concurrent download() and cross-process download_unlocked()

    #[test]
    fn issue433_t07_concurrent_download_does_not_clobber_part_file() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("t07");
        let update_dir = root.path().join("update-dir");
        let version = "99.0.7";
        let zip_file = zip_name(version);
        let zip_path = format!("/{zip_file}");
        let payload = b"PK\x03\x04issue433-t07-concurrent-payload".to_vec();
        let hash = test_payload_and_sha(root.path(), &payload);

        let mut routes = HashMap::new();
        routes.insert(zip_path.clone(), MockReply { status: 200, body: payload.clone(), delay: Duration::from_millis(200) });
        routes.insert(format!("{zip_path}.sha256"), MockReply { status: 200, body: format!("{hash}  {zip_file}\n").into_bytes(), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);

        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);

        // Part A: two threads racing inside the same process (`download` serialises via per-dir mutex; the second reuses the verified zip where `CHECKS_SHA256`).
        let barrier_a = Arc::new(std::sync::Barrier::new(2));
        let handles_a: Vec<_> = (0..2)
            .map(|_| {
                let b = Arc::clone(&barrier_a);
                std::thread::spawn(move || {
                    let log = log_for(version).unwrap();
                    b.wait();
                    download(&log, version)
                })
            })
            .collect();
        for h in handles_a {
            let zip = h.join().unwrap().expect("in-process concurrent download must succeed");
            assert_eq!(std::fs::read(&zip).unwrap(), payload);
        }
        // Where a download is checked by its `.sha256` the second one uses the verified zip again; on macOS each downloads it (`CHECKS_SHA256`).
        let downloads = if CHECKS_SHA256 { 1 } else { 2 };
        assert_eq!(server.count(&zip_path), downloads, "the second in-process download reuses the verified zip only where it is checked by its .sha256");

        // Part B: simulate two separate processes bypassing the in-process mutex (`download_unlocked`) with overlapping .part writes.
        let version_b = "99.0.8";
        let zip_file_b = zip_name(version_b);
        let zip_path_b = format!("/{zip_file_b}");
        server.set_route(&zip_path_b, MockReply { status: 200, body: payload.clone(), delay: Duration::from_millis(200) });
        server.set_route(&format!("{zip_path_b}.sha256"), MockReply { status: 200, body: format!("{hash}  {zip_file_b}\n").into_bytes(), delay: Duration::ZERO });
        let dir_b = paths::update_dir(version_b).unwrap();
        let barrier_b = Arc::new(std::sync::Barrier::new(2));
        let handles_b: Vec<_> = (0..2)
            .map(|_| {
                let b = Arc::clone(&barrier_b);
                let dir_b = dir_b.clone();
                std::thread::spawn(move || {
                    let log = log_for(version_b).unwrap();
                    b.wait();
                    download_unlocked(&log, version_b, &dir_b)
                })
            })
            .collect();
        for h in handles_b {
            let zip = h.join().unwrap().expect("cross-process concurrent download_unlocked must not hit os error 2");
            assert_eq!(std::fs::read(&zip).unwrap(), payload);
            assert_eq!(sha256_of(&zip).unwrap(), hash);
        }
        assert!(leftover_part_files(&dir_b).is_empty(), "leftover .part files in {}", dir_b.display());
        let log_text = std::fs::read_to_string(paths::log_file().unwrap()).unwrap_or_default();
        assert!(!log_text.contains("os error 2"), "unexpected os error 2 in log:\n{log_text}");
    }

    // ---- T08: failed download releases lock & temp files for retry -----

    #[test]
    fn issue433_t08_failed_download_releases_lock_and_allows_retry() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = TestDir::new("t08");
        let update_dir = root.path().join("update-dir");
        let version = "99.0.9";
        let zip_file = zip_name(version);
        let zip_path = format!("/{zip_file}");
        let good_payload = b"PK\x03\x04issue433-t08-good-payload".to_vec();
        let good_hash = test_payload_and_sha(root.path(), &good_payload);
        let bad_hash = "0".repeat(64);

        let mut routes = HashMap::new();
        // Subcase 1: SHA-256 mismatch.
        routes.insert(zip_path.clone(), MockReply { status: 200, body: good_payload.clone(), delay: Duration::ZERO });
        routes.insert(format!("{zip_path}.sha256"), MockReply { status: 200, body: format!("{bad_hash}  {zip_file}\n").into_bytes(), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);

        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);

        let log = log_for(version).unwrap();
        let dir = paths::update_dir(version).unwrap();

        if CHECKS_SHA256 {
            let err = download(&log, version).expect_err("SHA mismatch must fail");
            assert!(err.contains("SHA-256"), "unexpected error: {err}");
            assert!(leftover_part_files(&dir).is_empty(), "SHA mismatch must not leave .part behind");
        }

        // Subcase 2: 0-byte empty zip response.
        server.set_route(&zip_path, MockReply { status: 200, body: Vec::new(), delay: Duration::ZERO });
        let err = download(&log, version).expect_err("0-byte download must fail");
        assert!(err.contains("empty"), "unexpected error: {err}");
        assert!(leftover_part_files(&dir).is_empty(), "0-byte failure must not leave .part behind");

        // Subcase 3: HTTP 500 server error (simulated interrupted/failed transfer).
        server.set_route(&zip_path, MockReply { status: 500, body: b"boom".to_vec(), delay: Duration::ZERO });
        assert!(download(&log, version).is_err(), "HTTP 500 must fail");
        assert!(leftover_part_files(&dir).is_empty(), "HTTP 500 must not leave .part behind");

        // Immediate retry with healthy server must succeed with no stuck lock or stale temp file.
        server.set_route(&zip_path, MockReply { status: 200, body: good_payload.clone(), delay: Duration::ZERO });
        server.set_route(&format!("{zip_path}.sha256"), MockReply { status: 200, body: format!("{good_hash}  {zip_file}\n").into_bytes(), delay: Duration::ZERO });
        let zip = download(&log, version).expect("retry after failures must succeed");
        assert_eq!(std::fs::read(&zip).unwrap(), good_payload);
        assert!(leftover_part_files(&dir).is_empty(), "no leftover .part after retry success");
    }

    // ---- T09: untouched settings & existing update paths ---------------

    #[test]
    fn issue433_t09_untouched_settings_and_app_resources_unchanged() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_check = settings::get(CHECK_KEY);
        let prev_attempt = settings::get(ATTEMPT_KEY);

        // 1. app.check-updates ON/OFF toggles cleanly.
        set_check_enabled(false);
        assert!(!check_enabled());
        set_check_enabled(true);
        assert!(check_enabled());

        // 2. app.update-attempt 2-attempt cap stops automatic downloads and returns ManualKind::Other.
        let root = TestDir::new("t09");
        let update_dir = root.path().join("update-dir");
        let version = "99.0.10";
        let zip_file = zip_name(version);
        let mut routes = HashMap::new();
        routes.insert("/version.txt".into(), MockReply { status: 200, body: version_txt_for(version), delay: Duration::ZERO });
        let server = MockServer::start(routes, None);
        let _env = EnvGuard::set(&[
            ("IBIS_UPDATE_URL_BASE", Some(&server.base_url)),
            ("IBIS_UPDATE_DIR", Some(update_dir.to_str().unwrap())),
            ("IBIS_WINDOWS_ARM64", Some("0")),
        ]);

        settings::set(ATTEMPT_KEY, "");
        assert_eq!(attempts(version), 0);
        count_attempt(version);
        assert_eq!(attempts(version), 1);
        count_attempt(version);
        assert_eq!(attempts(version), MAX_ATTEMPTS);

        let found = run_check_with(|| Ok(()));
        assert!(matches!(found, Found::Manual { ref version, kind: ManualKind::Other } if version == "99.0.10"), "unexpected: {found:?}");
        assert_eq!(server.count(&format!("/{zip_file}")), 0, "max-attempts copy must not download zip");

        // 3. Existing macOS / Flatpak / source-build unusable_copy classification unchanged; unwritable is now NotWritable (K0292).
        assert!(matches!(unusable_copy("99.0.10", "running from macOS's App Translocation"), Found::Manual { kind: ManualKind::Translocated, .. }));
        assert!(matches!(unusable_copy("99.0.10", "a Flatpak (it is updated ...)"), Found::Manual { kind: ManualKind::Flatpak, .. }));
        assert!(matches!(unusable_copy("99.0.10", "a build run from the source tree"), Found::Manual { kind: ManualKind::Source, .. }));
        assert!(matches!(unusable_copy("99.0.10", "C:\\Program Files\\ibisOffice is not writable"), Found::Manual { kind: ManualKind::NotWritable, .. }));

        // Restore settings.
        settings::set(CHECK_KEY, prev_check.as_deref().unwrap_or("1"));
        settings::set(ATTEMPT_KEY, prev_attempt.as_deref().unwrap_or(""));
    }

    // ---- K0292: dedicated wording when install folder is not writable ---

    struct LangGuard(i18n::Language);
    impl Drop for LangGuard {
        fn drop(&mut self) {
            i18n::show(self.0);
        }
    }

    #[test]
    fn k0292_t01_unwritable_reasons_classify_as_not_writable() {
        for reason in [
            "C:\\Program Files is not writable (a folder cannot be made in it): Access is denied.",
            "C:\\Program Files\\ibisOffice is not writable: Access is denied.",
            "/Applications is not writable: Permission denied (os error 13)",
        ] {
            let found = unusable_copy("99.0.0", reason);
            assert!(
                matches!(found, Found::Manual { ref version, kind: ManualKind::NotWritable } if version == "99.0.0"),
                "{reason}: expected NotWritable, got {found:?}"
            );
        }
    }

    #[test]
    fn k0292_t03_ja_alert_uses_dedicated_not_writable_wording() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _lang = LangGuard(i18n::language());
        i18n::show(i18n::Language::Japanese);

        let (title, detail, command) = alert_words_for_test(ManualKind::NotWritable, "9.9.9");
        assert!(command.is_none());
        assert_eq!(title, i18n::text("fix.update.failed").as_ref());
        assert!(detail.contains("書き込み権限がありません。管理者に依頼してください。"), "detail: {detail}"); // i18n-ok: K0292 Japanese requirement check
        assert!(!detail.contains("ダウンロードのページから入れ直してください"), "must not use generic failed wording: {detail}"); // i18n-ok: K0292 negative check
        let log_prefix = i18n::format("fix.update.log-path", &[("log", &"")]);
        assert!(detail.contains(log_prefix.trim()), "log path line missing: {detail}");
    }

    #[test]
    fn k0292_t04_all_20_languages_have_not_writable_text() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _lang = LangGuard(i18n::language());

        i18n::show(i18n::Language::English);
        let en_text = i18n::text("fix.update.not-writable.detail").to_string();
        assert!(!en_text.trim().is_empty());

        assert_eq!(i18n::Language::ALL.len(), 20, "expected 20 languages");
        for lang in i18n::Language::ALL {
            i18n::show(lang);
            let dedicated = i18n::text("fix.update.not-writable.detail").to_string();
            let generic = i18n::format("fix.update.failed.detail", &[("url", &RELEASES_URL)]);
            assert!(!dedicated.trim().is_empty(), "{}: empty", lang.code());
            assert_ne!(dedicated, generic, "{}: must differ from generic detail", lang.code());
            if lang != i18n::Language::Japanese {
                assert!(
                    !dedicated.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)),
                    "{}: unexpected Japanese kana in {dedicated:?}",
                    lang.code()
                );
            }
            if lang != i18n::Language::English {
                assert_ne!(dedicated, en_text, "{}: untranslated English fallback", lang.code());
            }
        }
    }

    #[test]
    fn k0292_t09_not_writable_detail_has_no_github_url() {
        let _env_lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _lang = LangGuard(i18n::language());
        for lang in i18n::Language::ALL {
            i18n::show(lang);
            let (_, detail, _) = alert_words_for_test(ManualKind::NotWritable, "9.9.9");
            assert!(!detail.to_ascii_lowercase().contains("github"), "{}: unexpected github reference in {detail:?}", lang.code());
        }
    }

    #[test]
    fn k0292_t10_edge_reason_strings() {
        for other_reason in [
            "",
            "unknown error",
            "C:\\writable\\app failed to start",
        ] {
            assert!(
                matches!(unusable_copy("99.0.0", other_reason), Found::Manual { kind: ManualKind::Other, .. }),
                "{other_reason:?} must remain Other"
            );
        }
        assert!(
            matches!(
                unusable_copy("99.0.0", "C:\\Program Files (x86)\\アプリ テスト is not writable: Access is denied"), // i18n-ok: test path
                Found::Manual { kind: ManualKind::NotWritable, .. }
            ),
            "non-ASCII + spaces path must classify as NotWritable"
        );
    }
}
