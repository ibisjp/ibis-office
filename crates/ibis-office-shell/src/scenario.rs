// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Scenario tests: a user's series of steps done through the window —
//! clicks, keys, the menus, the toolbar, the sidebar — with the window's
//! state, the model and the saved file checked along the way
//! (`tasks/doc/editing-plan.md` §2.4.1).
//!
//! The window runs headless (GPUI's test support, as `ui_snapshot.rs`), at
//! the size you set, and is drawn after each step, so what a step sees is
//! what a user would. Write a scenario as a `#[test]` in your format's
//! directory (`src/<format>/scenarios.rs`, see `tasks/doc/editing-status.md`)
//! as a plain function, and list it in `FormatEditor::scenarios` (they run
//! from `tests/scenarios.rs` on the main thread, which GPUI's Mac platform
//! needs; `cargo test --release` runs them):
//!
//! ```ignore
//! use crate::scenario::Scenario;
//!
//! pub(crate) fn type_into_a_new_text_box_and_make_it_bold() {
//!     let mut s = Scenario::open("test/editing/pptx-plan.pptx");
//!     s.toolbar("tool-text");                       // a toolbar button, by id
//!     s.drag((400.0, 520.0), (700.0, 580.0));       // window coordinates
//!     s.type_text("Hello");
//!     s.key("escape");
//!     s.toolbar("bold");
//!     assert!(s.toolbar_state("bold").unwrap().on);
//!     s.menu("file.save");                          // a menu item, by id
//!     let saved = s.reopen();                       // the file read again
//! }
//! ```
//!
//! Steps: [`Scenario::click`], [`double_click`](Scenario::double_click),
//! [`drag`](Scenario::drag), [`right_click`](Scenario::right_click),
//! [`shift_click`](Scenario::shift_click), [`click_shape`](Scenario::click_shape) (a
//! shape of the slide by index, at its middle), [`key`](Scenario::key)
//! (`"cmd-b"`, `"enter"`), [`type_text`](Scenario::type_text),
//! [`ime`](Scenario::ime) (composing, then committing, through the format's
//! input hooks), [`toolbar`](Scenario::toolbar), [`menu`](Scenario::menu),
//! [`page`](Scenario::page), [`save_as`](Scenario::save_as),
//! [`screenshot`](Scenario::screenshot). Checks: [`with`](Scenario::with)
//! (read the editor and its model), [`toolbar_state`](Scenario::toolbar_state),
//! [`menu_state`](Scenario::menu_state), [`status_texts`](Scenario::status_texts),
//! [`reopen`](Scenario::reopen). Anything else: [`update`](Scenario::update)
//! (the editor, its window and context).
//!
//! Scenarios run one at a time, on the main thread. [`Scenario::open`]
//! opens a copy of the test file (in `target/scenario/<test name>/`), so
//! saving never changes the test files; a scenario that changes a file
//! under `test/` anyway fails.

#![allow(dead_code)] // The driver's API, for the formats' scenarios.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::chrome::{MenuEntry, ToolItem};
use crate::editor::BaseEditor;
use crate::format::with_format;
use crate::scenario_paths::slash_name;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

ibis_tls::thread_local! {
    /// The scale of the windows the scenarios open from now on (`with_window_scale`); `None`: the test platform's own (2).
    static WINDOW_SCALE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with every scenario window it opens at the display scale `scale` (1 for a plain screen, 3 for a dense one), the scale set before the file is loaded in it.
pub fn with_window_scale<R>(scale: f32, f: impl FnOnce() -> R) -> R {
    // (Put back also when `f` fails: the next scenarios of the run would be drawn at its scale.)
    struct Back(Option<f32>);
    impl Drop for Back {
        fn drop(&mut self) {
            WINDOW_SCALE.with(|s| s.set(self.0));
        }
    }
    let _back = Back(WINDOW_SCALE.with(|s| s.replace(Some(scale))));
    f()
}

// The shell's own scenarios (they name no format); the app lists them with the formats' (`scenario_list.rs`).
#[path = "tests/button_probe.rs"]
pub mod button_probe;
#[path = "tests/row_probe.rs"]
pub mod row_probe;
#[path = "tests/ui_text_probe.rs"]
pub mod ui_text_probe;
#[path = "tests/title_buttons.rs"]
pub mod title_buttons_scenarios;
#[path = "tests/popup_guard.rs"]
pub mod popup_guard_scenarios;
#[path = "tests/settings_dialog.rs"]
pub mod settings_dialog_scenarios;
#[path = "tests/k0193_ai_select.rs"]
pub mod k0193_ai_select_scenarios;
#[path = "tests/k0194_ai_reach.rs"]
pub mod k0194_ai_reach_scenarios;
#[path = "tests/k0195_web_search.rs"]
pub mod k0195_web_search_scenarios;
#[path = "tests/k0196_ai_new_document.rs"]
pub mod k0196_ai_new_document_scenarios;
#[path = "tests/k0206_send_limit.rs"]
pub mod k0206_send_limit_scenarios;
#[path = "tests/k0207_ai_panel_look.rs"]
pub mod k0207_ai_panel_look_scenarios;
#[path = "tests/k0212_host_folder.rs"]
pub mod k0212_host_folder_scenarios;
#[path = "tests/k0248_tool_limit.rs"]
pub mod k0248_tool_limit_scenarios;
#[path = "tests/k0249_ai_panel_hide_and_plus.rs"]
pub mod k0249_ai_panel_hide_and_plus_scenarios;
#[path = "tests/toolbar_overflow.rs"]
pub mod toolbar_overflow_scenarios;
#[path = "tests/start_menu.rs"]
pub mod start_menu_scenarios;
#[path = "tests/segment_control_ui.rs"]
pub mod segment_control_ui;
#[path = "tests/k0215_fit_dropdown.rs"]
pub mod k0215_fit_dropdown;
#[path = "tests/input_components_rendering.rs"]
pub mod input_components_rendering;
#[path = "tests/menu_viewport.rs"]
pub mod menu_viewport;

/// What the system's frameworks autoreleased during a scenario (the URLs and strings of font and file lookups: 350 000
/// of them after 40 scenarios). The scenarios run on a thread with no run loop, which would never drain them.
struct AutoreleasePool(#[cfg(target_os = "macos")] *mut objc::runtime::Object);

impl AutoreleasePool {
    fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            use objc::{class, msg_send, sel, sel_impl};
            // SAFETY: NSAutoreleasePool new/drain on this thread, released before the scenario's thread data is.
            return Self(unsafe { msg_send![class!(NSAutoreleasePool), new] });
        }
        #[cfg(not(target_os = "macos"))]
        Self()
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        {
            use objc::{msg_send, sel, sel_impl};
            // SAFETY: the pool made by `new`.
            unsafe {
                let _: () = msg_send![self.0, drain];
            }
        }
    }
}

/// Write the ids of a format's menu items to `tasks/doc/<file>` (read by `scripts/gen-<format>-ribbon-map.py`), only when the
/// environment variable `IBIS_DUMP_MENU_IDS` is set: the scenarios do not rewrite a file of the repository on every run.
pub fn dump_menu_ids(file: &str, ids: &[String]) {
    if std::env::var_os("IBIS_DUMP_MENU_IDS").is_some() {
        std::fs::write(repo_root().join("tasks/doc").join(file), ids.join("\n")).unwrap();
    }
}

/// Run the scenarios whose names contain one of `filter` (all without
/// one), except those whose names contain a `filter` starting with `!`
/// (`!pptx::gradient`), printing each result as libtest does. The exit
/// status: 0 when all pass.
pub fn run(args: &[String], all: fn() -> Vec<(&'static str, fn())>, ignored: fn() -> Vec<(&'static str, fn())>) -> i32 {
    crate::external::begin_test_run();
    // An export starts the app again with `--export` and the file. The runner, started so by mistake, would take what follows for parts of scenarios' names, and those scenarios export again: a copy of
    // it under another name grew to 40 processes and 25 GB (2026-12-16).
    if args.iter().any(|a| a == "--export") {
        eprintln!("scenarios: --export is for the ibisOffice program, this is the scenario runner: nothing was run");
        return 2;
    }
    crate::native_shape_clipboard::simulate(None);
    crate::native_shape_clipboard::simulate_html(None);
    if args.iter().any(|arg|matches!(arg.as_str(),"--help"|"-h")) {
        println!("Usage: scenarios [--list] [--ignored | --include-ignored] [name ...] [!excluded-name ...]");
        return 0;
    }
    let only_ignored = args.iter().any(|a| a == "--ignored");
    let include_ignored = args.iter().any(|a| a == "--include-ignored");
    let filter: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let (skip, take): (Vec<&String>, Vec<&String>) = filter.into_iter().partition(|f| f.starts_with('!'));
    let matches = |name: &str| {
        (take.is_empty() || take.iter().any(|f| name.contains(f.as_str())))
            && !skip.iter().any(|f| name.contains(&f[1..]))
    };
    let source: Vec<_> = if only_ignored {
        ignored()
    } else if include_ignored {
        all().into_iter().chain(ignored()).collect()
    } else {
        all()
    };
    let chosen: Vec<_> = source.into_iter().filter(|(name, _)| matches(name)).collect();
    if args.iter().any(|a| a == "--list") {
        // Names only, one per line, so a caller can run them in separate processes.
        for (name, _) in &chosen { println!("{name}"); }
        return 0;
    }
    let skipped_ignored: Vec<_> = if !only_ignored && !include_ignored {
        ignored().into_iter().filter(|(name, _)| matches(name)).collect()
    } else {
        Vec::new()
    };
    println!("\nrunning {} scenarios", chosen.len() + skipped_ignored.len());
    for (name, _) in &skipped_ignored {
        println!("scenario {name} ... ignored");
    }
    let mut failed = Vec::new();
    // The settings and the rest of the user's data are in a folder of this process, empty at its start (`scenario_folder`): what an earlier run left there changed what the scenarios draw (K0020: a
    // formula-bar font left in it drew the bar's text bold and the pixel test of the thick line failed in one worktree and not in another), and so did another run at the same time.
    crate::app_data::share_scenario_folder();
    // The test files must come out as they went in (a scenario works on
    // copies of them, `Scenario::open`). One scenario's after is the next
    // one's before (listing them takes 0.1 s, twice per scenario was a
    // minute of the 333).
    let mut before = test_files();
    let mut skipped_files = 0usize;
    for (name, f) in &chosen {
        crate::native_shape_clipboard::simulate(None);
        // No HTML table from an earlier scenario's copy (and none from the real clipboard).
        crate::native_shape_clipboard::simulate_html(None);
        CURRENT.with(|c| *c.borrow_mut() = name.to_string());
        crate::app_data::share_scenario_folder();
        // Blinking, unless the whole run is made with the caret always drawn or never (the scenarios whose result the two change take a picture in the middle of a blink).
        crate::caret::hold(match std::env::var("IBIS_SCENARIO_CARET").as_deref() {
            Ok("shown") => Some(true),
            Ok("hidden") => Some(false),
            _ => None,
        });
        // What one scenario sets (typing corrections, the user's name, the backup copy) is not the next one's start.
        // The scenarios' machine has a touch screen (the narrow window's bars at the bottom, as they were); one that asks for a machine with a mouse alone says so (K0131, 2026-12-01).
        ibis_office_base::touch_mode::set_device_touch_override(Some(true));
        // What this process knew of the AI keys is not the next scenario's, nor is a connection it saved: the settings folder is the whole run's, and a connection left in it (nine files of
        // scenarios make one) drew the AI assistant's panel with its connection in `k0283_t50_..._docx_4of12`, which draws the panel's first view alone (2026-12-24).
        crate::ai::connection::replace_vault_for_scenarios();
        use crate::ai::connection::{APPLY_MODE_KEY, LIST_KEY, SELECTED_KEY, SEND_KEY_KEY, SEND_LOG_KEY, WEB_SEARCH_KEY};
        for connection in crate::ai::connection::list() {
            crate::ai::connection::delete(&connection.id);
        }
        for key in [LIST_KEY, SELECTED_KEY, APPLY_MODE_KEY, SEND_KEY_KEY, SEND_LOG_KEY, WEB_SEARCH_KEY] {
            crate::settings::remove(key);
        }
        crate::autocorrect::reset();
        crate::user_name::reset();
        crate::backup_copy::reset();
        crate::kept_file_notice::reset();
        ibis_office_base::kept_file::fault::reset();
        crate::access_key::reset_for_test();
        crate::recent_files::reset_for_test();
        crate::autorecover::reset_config_for_scenarios();
        // The limited grid is a setting that is read once and kept (`LIMITED_GRID_CACHE`): a scenario that turned it on (by a press, by the setting) and did not put it back made the next one draw the
        // + buttons (grid-add-row, grid-add-column) at the edge of the sheet (the gate of 2026-12-09: b2_08_08 and b3_01_06_09 failed in a whole run and passed alone). Each scenario starts from the
        // app's own (off), and the cache is read again. (Here, before the scenario's function, not where a `Scenario` is made: a scenario puts the setting as it wants it and then opens its sheet.)
        crate::settings::remove(crate::settings_dialog::LIMITED_GRID_KEY);
        crate::settings_dialog::note_limited_grid_changed();
        crate::settings_dialog::reset_last_category_for_test();
        ibis_office_base::touch_mode::reset_for_test();
        // A panel a scenario forces on every window (a scenario that failed before it took the panel away left its modal dialog over the next ones: 11 of the 13 failures of `chunk_aj`, the
        // whole run of 2026-12-15, were scenarios after `edit20261028_segment_motion`).
        crate::chrome::FORCED_SIDEBAR.with(|slot| slot.set(None));
        // The appearance a scenario fixed by hand (`palette::force`): `k0269_t17` ended with the light one fixed, and the dark window of `issue380_t18_t19` was light (2026-12-16).
        crate::palette::set_host_theme(None);
        // What a scenario draws (the picture caches of the main thread, the limit, the downscale switch) is not the next one's start.
        ibis_office_render::forget_pictures_for_test();
        let started = crate::clock::Instant::now();
        let pool = AutoreleasePool::new();
        crate::links::CAPTURE_URLS.with(|s|*s.borrow_mut()=Some(Vec::new()));
        let watchdog = Watchdog::start(name);
        let result = std::panic::catch_unwind(f);
        // A scenario that needed a file this tree does not have, or a typeface this PC does not have, ends as skipped (`test_fixture::require`, `skip_for_typeface`): it counts as passed, and is listed.
        let skipped = match &result {
            Err(payload) => payload.downcast_ref::<ibis_doc_model::test_fixture::Skipped>().map(|s| s.0.clone()),
            Ok(()) => None,
        };
        let result = if skipped.is_some() { Ok(()) } else { result };
        drop(watchdog);
        crate::links::CAPTURE_URLS.with(|s|*s.borrow_mut()=None);
        drop(pool);
        let took = started.elapsed();
        let after = test_files();
        let changed = changed_files(&before, &after);
        before = after;
        for path in &changed {
            println!("scenario {name}: changed a test file: {path}");
        }
        let ok = result.is_ok() && changed.is_empty();
        // The time it took (scripts/check-main.py lists the slowest).
        match &skipped {
            Some(what) => {
                skipped_files += 1;
                println!("scenario {name} ... skipped: needs {what} ({:.2}s)", took.as_secs_f64());
            }
            None => println!("scenario {name} ... {} ({:.2}s)", if ok { "ok" } else { "FAILED" }, took.as_secs_f64()),
        }
        // IBIS_SCENARIO_MEM=1: the process's memory (`footprint`'s total, as the system counts it) after each scenario, to find what a
        // scenario leaves behind.
        if std::env::var_os("IBIS_SCENARIO_MEM").is_some()
            && let Ok(out) = std::process::Command::new("footprint").args(["-p", &std::process::id().to_string()]).output()
            && let Some(line) = String::from_utf8_lossy(&out.stdout).lines().find(|l| l.contains("Footprint:"))
        {
            println!("scenario-mem {name} {}", line.split("Footprint:").nth(1).unwrap_or("").trim());
        }
        if !ok {
            failed.push(*name);
        }
    }
    // Every id the scenarios asked the UI tables for is in them (an id not
    // in them would be shown as it is), and the log of the texts asked for
    // (`IBIS_I18N_LOG=<file>`).
    // No id is drawn as it is on the screen (a string the UI laid out that is
    // an id of the tables: a label that was not translated).
    if let Some(id) = drawn_text::ids_drawn().into_iter().next() {
        println!("scenario i18n: the id {id:?} was drawn on the screen as it is");
        failed.push("i18n: an id drawn as it is");
    }
    let missing = crate::i18n::log::missing_ids();
    for id in &missing {
        println!("scenario i18n: the id {id:?} is not in the tables");
    }
    if !missing.is_empty() {
        failed.push("i18n: ids missing from the tables");
    }
    // Every icon the scenarios drew is bundled: a name with no file under icons/material/ is a 404 in the Web version (K0037).
    let lost_icons = crate::icons::missing_icon_requests();
    for path in &lost_icons {
        println!("scenario icons: {path:?} is not bundled (add it to icons/material/, see its README)");
    }
    if !lost_icons.is_empty() {
        failed.push("icons: names with no bundled file");
    }
    if let Some(path) = std::env::var_os("IBIS_I18N_LOG") {
        let _ = std::fs::write(path, crate::i18n::log::lines().join("\n") + "\n");
    }
    // IBIS_SCENARIO_HOLD=1: wait here (for `heap`/`vmmap` on the process, to see what the scenarios left in memory).
    if std::env::var_os("IBIS_SCENARIO_HOLD").is_some() {
        println!("scenario-hold pid {}", std::process::id());
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    println!(
        "\nscenario result: {}. {} passed; {} failed; {} ignored; {} of the passed were skipped for a file or a typeface that is not here",
        if failed.is_empty() { "ok" } else { "FAILED" },
        chosen.len() - failed.len(),
        failed.len(),
        skipped_ignored.len(),
        skipped_files
    );
    for name in &failed {
        println!("    {name}");
    }
    crate::app_data::end_scenario_folder();
    if failed.is_empty() { 0 } else { 1 }
}

ibis_tls::thread_local! {
    /// The scenario running (for the screenshots' folder).
    static CURRENT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The test files under the repository's `test/` (those git tracks, and new
/// files git does not ignore), each with its size and modification time
/// (nanoseconds): a scenario that writes, adds or removes one changes these.
/// Ignored files (`test/coverage/out`, `test/private`, ...) are left out, and
/// the contents are not read: reading every file of `test/` before and after
/// each scenario took gigabytes per scenario where `test/coverage/out` is
/// large. Without git, the files under `test/` except `test/coverage/out`
/// and `test/private`.
fn test_files() -> std::collections::BTreeMap<String, (u64, u128)> {
    let root = repo_root();
    let stamp = |path: &Path| {
        std::fs::metadata(path).ok().map(|m| {
            let time = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            (m.len(), time)
        })
    };
    let mut out = std::collections::BTreeMap::new();
    let listed = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "test"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    if let Some(listed) = listed {
        for name in listed.stdout.split(|&b| b == 0).filter(|n| !n.is_empty()) {
            let name = String::from_utf8_lossy(name).into_owned();
            // A tracked file that is gone: (0, 0), different from any file.
            let s = stamp(&root.join(&name)).unwrap_or((0, 0));
            out.insert(name, s);
        }
        return out;
    }
    let skip = [root.join("test/coverage/out"), root.join("test/private")];
    let mut dirs = vec![root.join("test")];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() && !skip.contains(&path) => dirs.push(path),
                Ok(t) if t.is_file() => {
                    out.insert(slash_name(path.strip_prefix(&root).unwrap_or(&path)), stamp(&path).unwrap_or((0, 0)));
                }
                _ => {}
            }
        }
    }
    out
}

/// The files added, removed or changed from `before` to `after`.
fn changed_files(before: &std::collections::BTreeMap<String, (u64, u128)>, after: &std::collections::BTreeMap<String, (u64, u128)>) -> Vec<String> {
    let mut out: Vec<String> = before.iter().filter(|(path, hash)| after.get(*path) != Some(hash)).map(|(path, _)| path.clone()).collect();
    out.extend(after.keys().filter(|path| !before.contains_key(*path)).cloned());
    out
}

/// The repository's root (for the test files' paths).
pub fn repo_root() -> PathBuf {
    crate::plain_path::canonical(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).expect("the repository")
}

/// Whether the file `path` is `bytes` already.
fn has_bytes(path: &Path, bytes: &[u8]) -> bool {
    std::fs::metadata(path).is_ok_and(|data| data.len() == bytes.len() as u64) && std::fs::read(path).is_ok_and(|now| now == bytes)
}

/// Make `path` (in `target/scenario-input`) with `bytes` in it, for a scenario to open, and its folder. A file that has them already is left as it is: another program (a virus checker, the search's index)
/// may still be reading the one written a moment ago, and Windows then lets no one write it (os error 32). Any other file is written, and what goes wrong is the caller's to end at.
pub fn write_input(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let (path, bytes) = (path.as_ref(), bytes.as_ref());
    if has_bytes(path, bytes) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, bytes)
}

/// The work the processor has done on this thread so far, in a unit of the system's own (nanoseconds, or cycles on Windows): only for the difference of two and the ratio of two differences. It does not
/// grow while another thread or another program has the processor. None where it cannot be had.
pub fn thread_work() -> Option<u64> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
        }
        let mut cycles = 0u64;
        // SAFETY: the calling thread's own handle, and the place of a u64.
        let ok = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        (ok != 0).then_some(cycles)
    }
    #[cfg(unix)]
    {
        #[repr(C)]
        struct TimeSpec {
            seconds: std::ffi::c_long,
            nanoseconds: std::ffi::c_long,
        }
        unsafe extern "C" {
            fn clock_gettime(clock: std::ffi::c_int, time: *mut TimeSpec) -> std::ffi::c_int;
        }
        // CLOCK_THREAD_CPUTIME_ID, by the system's own header.
        const THREAD_CLOCK: std::ffi::c_int = if cfg!(target_vendor = "apple") { 16 } else { 3 };
        let mut time = TimeSpec { seconds: 0, nanoseconds: 0 };
        // SAFETY: the place of a `timespec` (two longs on the 64-bit systems the scenarios run on).
        let failed = unsafe { clock_gettime(THREAD_CLOCK, &mut time) };
        (failed == 0).then(|| time.seconds as u64 * 1_000_000_000 + time.nanoseconds as u64)
    }
}

/// The processor time this process has used, all its threads together, in seconds: the difference of two says how much work was done between them, where the time that passed also has the
/// waits for other programs (builds on the same PC). None where it cannot be had. (Windows counts it in steps of 1/64 s.)
pub fn processor_seconds() -> Option<f32> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetProcessTimes(process: isize, created: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        }
        let (mut created, mut ended, mut kernel, mut user) = (0u64, 0u64, 0u64, 0u64);
        // SAFETY: the process's own handle, and four places of a FILETIME's size (two u32, low first: a little-endian u64).
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut ended, &mut kernel, &mut user) };
        (ok != 0).then(|| ((kernel + user) as f64 / 1e7) as f32)
    }
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn clock() -> std::ffi::c_long;
        }
        // SAFETY: C's `clock` takes nothing; POSIX counts a million to a second.
        let count = unsafe { clock() };
        (count >= 0).then(|| (count as f64 / 1e6) as f32)
    }
}

/// A test file of the company's own (`test/editing/...`, from the repository's root): the path, or the scenario ends as skipped when this tree does not have it (GitHub issue #348).
pub fn fixture(path: &str) -> PathBuf {
    if let Some(relative) = path.strip_prefix("test/") {
        ibis_doc_model::test_fixture::require(relative);
    }
    repo_root().join(path)
}

/// The folder name of a scenario (its test's name, `xlsx::sec002_protect_sheet`): `:` is not allowed in a Windows file name.
pub fn folder_name(test: &str) -> String {
    if cfg!(windows) { test.replace("::", "__") } else { test.to_string() }
}

/// The scenario's folder, `target/scenario/<test>/`: the same path the scenario itself writes to (use it, not a path written out, in a test that reads
/// what the scenario saved).
pub fn scenario_dir(test: &str) -> PathBuf {
    repo_root().join("target/scenario").join(folder_name(test))
}

/// What a toolbar button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolState {
    pub on: bool,
    pub enabled: bool,
}

/// A window with a document in it, driven step by step.
/// The order in which the operating system adds its mouse events to a finger's moves (K0131): a phone's touch layer promotes a finger to a mouse in ways that differ between devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsMouseOrder {
    /// A `MouseMove` before each `Moved`.
    BeforeMoved,
    /// A `MouseMove` after each `Moved`.
    AfterMoved,
    /// One hover (a `MouseMove` with no button) before the finger goes down.
    HoverBeforeStarted,
    /// One hover 100 ms after the finger is lifted (inside half a second: still the finger's).
    HoverAfterEnded,
    /// One hover after the finger is lifted and the content has stopped coasting (a second and a half; the frames of a coast are the finger's use of the window): a real hover.
    HoverLongAfterEnded,
}

/// All five orders.
pub const OS_MOUSE_ORDERS: [OsMouseOrder; 5] = [OsMouseOrder::BeforeMoved, OsMouseOrder::AfterMoved, OsMouseOrder::HoverBeforeStarted, OsMouseOrder::HoverAfterEnded, OsMouseOrder::HoverLongAfterEnded];

/// What has just happened in a `finger_swipe`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipePhase {
    Hover,
    Down,
    Step(u32),
    Up,
}

pub struct Scenario {
    // Dropped in this order: the editor's handle before the application,
    // which checks that no handle is left.
    editor: Entity<BaseEditor>,
    window: WindowHandle<Root>,
    /// The windows this scenario was driving before `use_window_showing` moved it to another (their handles go before the application).
    parked: Vec<(Entity<BaseEditor>, WindowHandle<Root>)>,
    cx: HeadlessAppContext,
    name: String,
    shots: usize,
    /// The scale this window was given (`with_window_scale`), put on it again whenever the window's size is set (which asks the platform window for its own).
    scale: Option<f32>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Scenario {
    fn drop(&mut self) {
        // A scenario that failed inside `update` unwinds while its editor is still leased: updating it again here would
        // panic during the unwind and abort the whole run (Windows 0xc0000409, 2026-11-26). Leave the clean-up out then;
        // only that scenario's memory stays.
        if std::thread::panicking() {
            return;
        }
        // Close the window and let the application release the editor (its document, the pictures decoded for it and the
        // render caches): otherwise each scenario's whole world stays in memory (hundreds of MB for a document with pictures).
        let editor = self.editor.clone();
        self.cx.update(|app| editor.update(app, |e, _| { e.picture_watch = None; e.slide_hold = None; }));
        self.cx.update_window(self.window.into(), |_, window, _| window.remove_window()).ok();
        self.cx.run_until_parked();
    }
}

impl Scenario {
    /// Returns whether a `prompt_for_paths` ("Open") dialog is currently awaiting a response (K0189).
    pub fn did_prompt_for_paths(&self) -> bool {
        self.cx.did_prompt_for_paths()
    }

    /// Answers the pending `prompt_for_paths` dialog while exposing the exact `PathPromptOptions` passed to the platform (K0189).
    pub fn respond_path_prompt(&mut self, responder: impl FnOnce(&PathPromptOptions) -> Option<Vec<PathBuf>>) {
        self.cx.simulate_path_prompt_response(responder);
        self.settle();
    }

    /// Cancels the pending `prompt_for_paths` dialog and returns a clone of the `PathPromptOptions` it received (K0189).
    pub fn take_path_prompt_options(&mut self) -> Option<PathPromptOptions> {
        if !self.cx.did_prompt_for_paths() {
            return None;
        }
        let mut captured = None;
        self.cx.simulate_path_prompt_response(|options| {
            captured = Some(options.clone());
            None
        });
        self.settle();
        captured
    }

    /// Runs a closure with `&mut App` on the scenario's headless context (e.g. windowless `app::open_file_dialog`).
    pub fn update_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        self.cx.update(f)
    }

    /// The East Asian typefaces this PC has, of the candidates of its OS (the one place the tests that need "two East Asian typefaces" ask; GitHub issue #387).
    /// Windows: the Chinese, Korean and Japanese ones Office installs; macOS: Hiragino, PingFang, Apple SD Gothic Neo; Linux: Noto CJK. A candidate counts when it is installed
    /// and its font says it is East Asian (code pages), so a picked one goes to both slots.
    pub fn east_asian_typefaces(&mut self) -> Vec<String> {
        const CANDIDATES: &[&str] = if cfg!(windows) {
            &["NSimSun", "SimSun", "Microsoft YaHei", "Malgun Gothic", "SimHei", "MS Mincho", "\u{ff2d}\u{ff33} \u{660e}\u{671d}", "\u{ff2d}\u{ff33} \u{30b4}\u{30b7}\u{30c3}\u{30af}"]
        } else if cfg!(target_os = "macos") {
            &["Hiragino Sans", "Hiragino Kaku Gothic ProN", "Hiragino Mincho ProN", "PingFang SC", "PingFang TC", "Apple SD Gothic Neo"]
        } else {
            &["Noto Sans CJK JP", "Noto Sans CJK SC", "Noto Serif CJK JP", "Noto Sans CJK KR", "Noto Sans CJK TC"]
        };
        self.with(|e, _| {
            CANDIDATES.iter().filter(|n| e.resources.has_typeface(n) && e.resources.is_east_asian_code_page_typeface(n)).map(|n| n.to_string()).collect()
        })
    }
}

impl Scenario {
    /// A window (1200 × 720, the UI mock's size) with the file at `path`
    /// (from the repository's root) opened as 開く… opens it, with what
    /// saving needs. The file is copied to `target/scenario/<test name>/`
    /// first and the copy opened, so saving (⌘S) writes the copy, never the
    /// test file. Screenshots go to the same folder.
    pub fn open(path: &str) -> Self {
        Self::open_sized(path, 1200.0)
    }

    /// `open` in a window `width` points wide.
    pub fn open_sized(path: &str, width: f32) -> Self {
        let mut s = Self::open_loading_sized(path, width);
        // What a window finishes after the first frame (a workbook's other sheets fitted to their rows, #418) is finished, as it is
        // a moment after a file opens: the scenarios read the document as opened.
        s.update(|e, _, _| {
            e.confirm_rows(None);
        });
        s
    }

    /// `open`, with what the window finishes after the first frame still to do (a workbook's sheets other than the one shown not yet
    /// fitted to their rows, GitHub issue #418).
    pub fn open_loading(path: &str) -> Self {
        Self::open_loading_sized(path, 1200.0)
    }

    fn open_loading_sized(path: &str, width: f32) -> Self {
        let original = repo_root().join(path);
        // A document of the company's own (`test/editing/` ...) is not in the public repository: the scenario is skipped there (GitHub issue #348), not failed.
        if let Some(relative) = path.strip_prefix("test/") {
            ibis_doc_model::test_fixture::require(relative);
        }
        let mut s = Self::start_sized(width);
        let full = s.dir().join(original.file_name().expect("a file name"));
        // A file saved into this scenario's own folder (`save_as`) and reopened is already the copy: copying a file onto itself fails on Windows
        // (sharing violation) and could truncate it elsewhere.
        if std::fs::canonicalize(&original).ok() != std::fs::canonicalize(&full).ok() && !std::fs::read(&original).is_ok_and(|bytes| has_bytes(&full, &bytes)) {
            std::fs::copy(&original, &full).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
        // As a window opens a file (`open_path`): a workbook a sheet at a time (#418), whose rest `open` reads to its end.
        let mut loaded = crate::read_file::read_file_staged(&full).unwrap_or_else(|e| panic!("{path}: {e}"));
        let rest = loaded.rest.take();
        // The scenarios' points are for the zoom a format opens at (fit the slide, 141% for a page): the zoom a file was saved at (GitHub issue #237) is
        // not used here, so that the scenarios do not depend on how the test files were last zoomed; it has a scenario of its own.
        loaded.presentation.view_zoom = None;
        let name: SharedString = full.file_name().unwrap().to_string_lossy().into_owned().into();
        let mut facts = ibis_formats::save_format::SaveFacts::of(&loaded.presentation, Some(&name));
        if loaded.xml_view {
            facts.law = false;
        }
        let policy = ibis_formats::save_format::open_policy(facts, &name);
        s.update(|e, window, cx| {
            if let Some((format, bytes)) = loaded.foreign_original {
                e.load_foreign(format, loaded.presentation, name, bytes, loaded.jtd_gallery, window, cx);
                e.set_file_path(Some(full.clone()));
                e.refresh_window_title(window);
            } else if policy == ibis_formats::save_format::OpenPolicy::NewFromTemplate {
                let tmpl_name = crate::file_actions::new_file_name(facts.kind);
                e.load(loaded.presentation, tmpl_name, window, cx);
                e.set_loaded_source(loaded.source);
                e.path = None;
                e.document.set_file(None);
            } else if matches!(policy, ibis_formats::save_format::OpenPolicy::AskSaveAs(_)) {
                e.load(loaded.presentation, name, window, cx);
                e.set_loaded_source(loaded.source);
                e.path = None;
                e.document.set_file(None);
                e.origin_folder = full.parent().map(std::path::Path::to_path_buf);
                e.xml_view = loaded.xml_view;
                e.refresh_window_title(window);
            } else {
                e.load(loaded.presentation, name, window, cx);
                e.set_loaded_source(loaded.source);
                e.set_file_path(Some(full.clone()));
                e.refresh_window_title(window);
            }
            e.set_book_rest(rest, window);
            if full.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::is_slideshow) {
                with_format!(e, show_start(e, window, cx));
            }
        });
        s.settle();
        s
    }

    /// A window with a new, empty document of `kind` (not saveable yet).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn new_document(kind: ibis_formats::Kind) -> Self {
        let mut s = Self::start();
        s.update(|e, window, cx| e.load(ibis_formats::blank(kind), "Untitled".into(), window, cx));
        s
    }

    /// A window with a new, empty document of `kind` at `(width, height)`, settled once after sizing.
    #[allow(dead_code)]
    pub fn new_document_sized(kind: ibis_formats::Kind, width: f32, height: f32) -> Self {
        let mut s = Self::start_sized(width);
        s.size_without_settle(width, height);
        s.update(|e, window, cx| e.load(ibis_formats::blank(kind), "Untitled".into(), window, cx));
        s
    }

    /// A window showing the start view (no document), as the application
    /// opens.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn start_view() -> Self {
        let mut s = Self::start();
        s.settle();
        s
    }

    /// A window showing the start view with no frame settled yet (BS1 reads its first frame).
    pub fn start_unsettled() -> Self {
        Self::start()
    }

    /// The frame the window gives to the renderer now (the first one after `start_unsettled`).
    pub fn first_frame(&mut self) -> image::RgbaImage {
        self.cx.update_window(self.window.into(), |_, window, _| window.refresh()).ok();
        self.cx.run_until_parked();
        self.cx.capture_screenshot(self.window.into()).expect("a frame")
    }

    fn start() -> Self {
        Self::start_sized(1200.0)
    }

    fn start_sized(width: f32) -> Self {
        // Each scenario counts its new files from 1 (as a fresh session does), and starts on the machine's clock.
        crate::file_actions::reset_new_file_numbers();
        // No ⌘Q is waiting for answers (K0150).
        crate::app::cancel_pending_quit();
        crate::clock::use_test_clock(false);
        // The zoom the last window was at is kept in the scenarios' own settings file, which stays between runs: a file with no zoom of its own would
        // open at what an earlier scenario left (337% made the points of pptx scenarios miss the slide; GitHub issue #237). Each scenario starts from none.
        crate::settings::remove(crate::editor::LAST_ZOOM_KEY);
        // The size and place of the last window are in it too (K0191: the scenarios of the window size set it); each scenario starts from none.
        crate::settings::remove(crate::app::WINDOW_BOUNDS_KEY);
        crate::settings::remove(crate::app::WINDOW_DISPLAY_KEY);
        // The formula bar's font is a setting too: shell::settings_dropdown_mouse_matrix picks one in the list (the second item, which is a font
        // when shell::dialog_font_and_color_staging has put one in the recent fonts first) and leaves it, and the pixel test of the thick line
        // (xlsx::k0020_the_formula_bar_thick_line...) then drew the bar's text in it and failed in a whole run only (2026-11-24, found by
        // reducing the whole run's order to those two scenarios). Each scenario starts from the app's font.
        crate::settings::remove(crate::settings_dialog::FORMULA_BAR_FONT_KEY);
        // The scenarios from before K0149 open CSV files and test Excel's reading of them (a number, a date): their setting is on, unless a scenario has put it one way or the other (K0149's own).
        if crate::settings::get(crate::settings_dialog::CSV_EXCEL_COMPAT_KEY).is_none() {
            crate::settings::set(crate::settings_dialog::CSV_EXCEL_COMPAT_KEY, "1");
        }
        // A second Scenario opened while the first is alive (in one test) waits for it for ever: say so after 30 s.
        let mut waits = 0u32;
        let lock = loop {
            match ONE_AT_A_TIME.try_lock() {
                Ok(lock) => break lock,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    waits += 1;
                    assert!(waits < 1500, "a Scenario was opened while another is still alive (drop the first, or split the test): it would wait for ever");
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        };
        // The scenarios read the UI in Japanese, whatever the system's
        // language and the user's setting.
        crate::i18n::show(crate::i18n::Language::Japanese);
        // A new window is a new run: no use of fingers or a mouse so far (the value of the application is the first one).
        ibis_office_base::touch_mode::reset_evidence();
        let name = CURRENT.with(|c| c.borrow().clone());
        let name = folder_name(&name);
        let name = if name.is_empty() { "scenario".to_string() } else { name };
        // One text system for all the scenarios of the process: a new one for each (its fonts and glyph caches)
        // stayed in memory after the scenario, about 55 MB each, 5 GB in 90 scenarios.
        ibis_tls::thread_local! {
            // The platform is kept as long as its text system (headless: DirectWrite on Windows without upfront Direct3D/GUI setup, K0114).
            static TEXT_SYSTEM: (std::rc::Rc<dyn gpui_kit::Platform>, Arc<dyn gpui_kit::PlatformTextSystem>) = {
                let platform = gpui_kit::platform::current_platform(true);
                let text_system: Arc<dyn gpui_kit::PlatformTextSystem> = Arc::new(drawn_text::Logging { inner: platform.text_system() });
                (platform, text_system)
            };
        }
        let text_system = TEXT_SYSTEM.with(|t| t.1.clone());
        let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(crate::icons::Assets::new("")), crate::headless::headless_renderer);
        cx.allow_parking();
        cx.update(crate::app_hooks::app_init);
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<BaseEditor>>>> = Default::default();
        let set = slot.clone();
        let window = cx
            .open_window(size(px(width), px(720.)), move |window, app| {
                let view = app.new(|cx| BaseEditor::new(ibis_doc_model::Presentation::new(), window, cx));
                let focus = view.read(app).focus_handle.clone();
                focus.focus(window, app);
                *set.borrow_mut() = Some(view.clone());
                app.new(|cx| Root::new(view, window, cx))
            })
            .expect("a headless window");
        let editor = slot.borrow().clone().expect("the editor");
        // A window of another scale (`with_window_scale`): set before anything is loaded in it.
        let scale = WINDOW_SCALE.with(std::cell::Cell::get);
        if let Some(scale) = scale {
            cx.update_window(window.into(), |_, w, _| w.set_scale_factor(scale)).ok();
            cx.run_until_parked();
        }
        Self { editor, window, parked: Vec::new(), cx, name, shots: 0, scale, _lock: lock }
    }

    /// The app ends with its last window, as `run_native` makes it (here the request is recorded: `quit_requested`).
    #[allow(dead_code)] // For the formats' scenarios.
    /// The time the app keeps by hand (the taps of a double tap, `clock::Instant`) follows `advance_ms` from now on, not the machine's clock (it is off again for the next scenario).
    pub fn use_test_clock(&mut self) {
        crate::clock::use_test_clock(true);
    }

    pub fn quit_with_last_window(&mut self) {
        crate::app::QUIT_REQUESTED.store(false, std::sync::atomic::Ordering::Relaxed);
        self.cx.update(|app| app.on_window_closed(|cx, _| crate::app::quit_if_last_window_closed(cx)).detach());
    }

    /// After the last window was closed (after `quit_with_last_window`): the app was asked to end where an app ends with its last window, and was not on a Mac, where it stays (K0150).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn ended_with_last_window(&self) -> bool {
        self.quit_requested() == crate::app::last_window_closed_ends_the_app()
    }

    /// The app asked to quit (after `quit_with_last_window`).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn quit_requested(&self) -> bool {
        crate::app::QUIT_REQUESTED.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the app asked to quit since the last call; the question is reset (K0283: a press of 終了 among many).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn take_quit_requested(&self) -> bool {
        crate::app::QUIT_REQUESTED.swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    /// The selection as the system's input method sees it (UTF-16 offsets of the open document's text; `None`: no text input here).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn selected_range(&mut self) -> Option<std::ops::Range<usize>> {
        self.update_without_settle(|e, w, cx| with_format!(e, selected_text_range(e, true, w, cx))).map(|s| s.range)
    }

    /// Every window's bounds (left, top, width, height, rounded) and whether it is full screen, in the app's order, and which one is active
    /// (K0283: a press that arranges the windows).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn window_layout(&mut self) -> (Vec<(i32, i32, i32, i32, bool)>, Option<usize>) {
        self.cx.update(|app| {
            let windows = app.windows();
            let active = app.active_window().and_then(|a| windows.iter().position(|w| w.window_id() == a.window_id()));
            let bounds = windows
                .iter()
                .filter_map(|w| {
                    w.update(app, |_, window, _| {
                        let b = window.bounds();
                        (f32::from(b.origin.x).round() as i32, f32::from(b.origin.y).round() as i32, f32::from(b.size.width).round() as i32, f32::from(b.size.height).round() as i32, window.is_fullscreen())
                    })
                    .ok()
                })
                .collect();
            (bounds, active)
        })
    }

    /// Whether this scenario's window is still open (a press of 閉じる closes it).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn window_open(&mut self) -> bool {
        let id = self.window.window_id();
        self.cx.update(|app| app.windows().iter().any(|w| w.window_id() == id))
    }

    /// How many windows the app has open.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn window_count(&mut self) -> usize {
        self.cx.update(|app| app.windows().len())
    }

    /// Press the window's close button (the red button on a Mac, × elsewhere), as the platform does: the window goes if
    /// the editor lets it (`window_should_close`, registered by `open_window_sized`). Whether it closed.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn press_close_button(&mut self) -> bool {
        let editor = self.editor.clone();
        let close = self.cx.update_window(self.window.into(), |_, w, app| editor.update(app, |e, cx| e.window_should_close(w, cx))).expect("the window");
        if close {
            self.cx.update_window(self.window.into(), |_, w, _| w.remove_window()).expect("the window");
        }
        self.cx.run_until_parked();
        close
    }

    /// The window refreshes and draws once, without settling.
    #[allow(dead_code)] // For the scenarios that count what one draw does.
    pub fn draw_once(&mut self) {
        self.cx.update_window(self.window.into(), |_, window, _| window.refresh()).ok();
        self.cx.run_until_parked();
    }

    /// The window refreshes, is laid out and painted, and the frame is given to the renderer (the pixels are taken and thrown away), as a window on the screen does each frame: the passes that read
    /// back (`Window::read_back_offscreen`) are drawn only then. For the measurements of what a frame costs.
    #[allow(dead_code)] // For the benchmarks.
    pub fn render_frame(&mut self) {
        self.cx.update_window(self.window.into(), |_, window, _| window.refresh()).ok();
        self.cx.run_until_parked();
        let _ = self.cx.capture_screenshot(self.window.into());
        self.cx.run_until_parked();
    }

    /// K0426: the window's thread one turn at a time, as a window on the screen has it: between two turns the system can give the application a tap, in the middle of one it cannot. What the
    /// background threads have to do is done first and not counted (here it runs on this thread too). `between` is called after each turn, with the work of the turn (`thread_work`); it can give
    /// the window input, and what it does is counted as turns by `one_turn`. Ends when it returns false, or when nothing has asked for a turn in `idle` frames in a row.
    pub fn turns(&mut self, idle: usize, mut between: impl FnMut(&mut Self, u64) -> bool) {
        let executor = self.cx.background_executor().clone();
        let mut quiet = 0;
        while quiet < idle {
            while executor.dispatcher().as_test().expect("the scenarios' dispatcher").tick(true) {}
            let (mut ran, mut work) = self.one_turn(|_| executor.tick());
            if !ran {
                // Nothing to run now: the next frame, 16 ms on, with what was asked for it. What a timer brings on the way there is a turn of its own (`advance_clock` would run all of it, unseen).
                let mut timers = 0;
                for _ in 0..16 {
                    executor.dispatcher().as_test().expect("the scenarios' dispatcher").scheduler().clock().advance(std::time::Duration::from_millis(1));
                    loop {
                        while executor.dispatcher().as_test().expect("the scenarios' dispatcher").tick(true) {}
                        let (ran, work) = self.one_turn(|_| executor.tick());
                        if !ran {
                            break;
                        }
                        timers += 1;
                        if !between(self, work) {
                            return;
                        }
                    }
                }
                // Work that goes on by timers, and not one that comes now and then (the caret's).
                if timers > 1 {
                    quiet = 0;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
                (ran, work) = self.one_turn(|s| s.cx.update_window(s.window.into(), |_, window, app| window.simulate_next_frame(app)).unwrap_or(0) > 0);
            }
            if !ran {
                // A file that is loading is not quiet, however long its next turn waits.
                quiet = if self.with(|e, _| e.loading) { 0 } else { quiet + 1 };
                continue;
            }
            quiet = 0;
            if !between(self, work) {
                return;
            }
        }
    }

    /// `act` on the window's thread, and the work it was.
    pub fn one_turn<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> (R, u64) {
        let before = thread_work().expect("the thread's work");
        let r = act(self);
        (r, thread_work().expect("the thread's work").saturating_sub(before))
    }

    /// Let everything run and draw the window (a few frames, pictures decoded).
    pub fn settle(&mut self) {
        let preload = self.cx.update(|app| self.editor.read(app).resources.preload.clone());
        // A picture past the pixel budget, or let go of, is decoded when a frame asks for it and drawn by the frame after (#323 C05): the frames go on while pictures are being made.
        // (`IBIS_SETTLE_PASSES` is for finding out what the frames cost: 1 is the settling there was before.)
        let passes = std::env::var("IBIS_SETTLE_PASSES").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(20);
        for _ in 0..passes {
            preload.wait_all();
            let generation = preload.generation();
            for _ in 0..3 {
                self.cx.run_until_parked();
                self.cx.update_window(self.window.into(), |_, window, _| window.refresh()).ok();
            }
            preload.wait_all();
            if preload.generation() == generation {
                break;
            }
        }
        self.wait_for_assets();
    }

    /// Wait until GPUI has no asset load running (a picture the window drew for the first time is decoded on another
    /// thread: one inserted by the scenario is not the preload's), then draw once more with what they gave. A load still
    /// running after `ASSET_WAIT` fails the scenario, saying how many were left.
    fn wait_for_assets(&mut self) {
        const ASSET_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
        let started = crate::clock::Instant::now();
        let mut waited = false;
        loop {
            self.cx.run_until_parked();
            let loading = self.cx.update(|app| app.loading_asset_count());
            if loading == 0 {
                break;
            }
            assert!(started.elapsed() < ASSET_WAIT, "{loading} asset loads (pictures being decoded) still running after {} s", ASSET_WAIT.as_secs());
            waited = true;
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if waited {
            // The loads' ends asked the views that wait for them to be drawn again.
            self.cx.update_window(self.window.into(), |_, window, _| window.refresh()).ok();
            self.cx.run_until_parked();
        }
    }

    /// #384: `ms` milliseconds of frames, each drawn only when the application asks for one (a `notify`), as a window on the screen is: the clock goes on 16 ms at a time, the pictures
    /// being made are waited for, and nothing here refreshes the window (`settle`, `update`, `key` and `page` do, and draw what a real window would not draw). The screenshots read the
    /// last frame drawn (`capture_screenshot` does not draw).
    /// #384: what was asked for runs and the frames the application asked for are drawn, with no time passing and nothing waited for (the frame of a move, before its pictures are made).
    pub fn draw_requested(&mut self) {
        self.cx.run_until_parked();
    }

    /// The frames the window draws in the next `ms` milliseconds, as (the time in ms from now, the frame's pixels), one entry for each frame that was drawn (the number of `picture_cache::frame`
    /// moved), and no other: nothing here asks for a frame (`settle`, `update` and `key` do, and draw what a real window would not). The clock goes on 16 ms at a time, with 16 ms of real time
    /// for each step (the pictures are made on other threads, in real time). The pixels are what `capture_screenshot` reads: the last frame drawn. For the tests of a half-made slide that is
    /// seen (`tasks/doc/test-design/pptx-page-flicker.md`).
    pub fn record_frames(&mut self, ms: u64) -> Vec<(u64, image::RgbaImage)> {
        self.record_frames_since(ibis_office_base::picture_cache::frame(), ms)
    }

    /// Runs `act` and records every frame drawn by `act` itself (at `0 ms`) and in the next `ms` milliseconds (see `record_frames`): `HeadlessAppContext::update_window` flushes
    /// effects synchronously and draws dirty windows before returning, so capturing the frame counter before `act` catches the immediate frame too.
    pub fn record_frames_of(&mut self, ms: u64, act: impl FnOnce(&mut Self)) -> Vec<(u64, image::RgbaImage)> {
        let before = ibis_office_base::picture_cache::frame();
        act(self);
        self.record_frames_since(before, ms)
    }

    fn record_frames_since(&mut self, last: u64, ms: u64) -> Vec<(u64, image::RgbaImage)> {
        let mut out = Vec::new();
        self.step_frames(last, ms, |s, at| {
            if let Ok(image) = s.cx.capture_screenshot(s.window.into()) {
                out.push((at, image));
            }
        });
        out
    }

    /// `ms` milliseconds of real time. On macOS the system's main loop runs meanwhile, as the application's does: a video's player (AVFoundation) loads its file and starts from it, and stays at 0 ms
    /// for as long as the main thread only sleeps (#497's tests).
    fn real_time(ms: u64) {
        let span = std::time::Duration::from_millis(ms);
        #[cfg(target_os = "macos")]
        {
            let started = crate::clock::Instant::now();
            ibis_office_render::media_player::run_loop(span.as_secs_f64());
            // (The loop ends at once when nothing is registered with it.)
            std::thread::sleep(span.saturating_sub(started.elapsed()));
        }
        #[cfg(not(target_os = "macos"))]
        std::thread::sleep(span);
    }

    /// The clock moved on 16 ms at a time (with 16 ms of real time) for `ms`, nothing asked to draw; `drawn(self, ms from now)` for each frame drawn (the number of
    /// `picture_cache::frame` moved from `last`), at `0` for one drawn before the first step.
    fn step_frames(&mut self, mut last: u64, ms: u64, mut drawn: impl FnMut(&mut Self, u64)) {
        let now = ibis_office_base::picture_cache::frame();
        if now != last {
            last = now;
            drawn(self, 0);
        }
        let mut passed = 0;
        while passed < ms {
            self.cx.run_until_parked();
            self.cx.advance_clock(std::time::Duration::from_millis(16));
            self.cx.run_until_parked();
            passed += 16;
            let now = ibis_office_base::picture_cache::frame();
            if now != last {
                last = now;
                drawn(self, passed);
            }
            Self::real_time(16);
        }
    }

    /// #497: the times (ms from now) of the frames the window draws in the next `ms` milliseconds, as `record_frames` finds them, without taking their pixels (a video plays for
    /// seconds: a screenshot of each frame would be hundreds of MB). Nothing here asks for a frame or sends input; the clock goes on 16 ms at a time with 16 ms of real time.
    #[allow(dead_code)] // For the scenarios of a playing video.
    pub fn count_frames(&mut self, ms: u64) -> Vec<u64> {
        let mut out = Vec::new();
        self.step_frames(ibis_office_base::picture_cache::frame(), ms, |_, at| out.push(at));
        out
    }

    /// #497: the last frame drawn, as the screen shows it (`capture_screenshot` does not draw).
    #[allow(dead_code)] // For the scenarios of a playing video.
    pub fn last_frame(&mut self) -> Option<image::RgbaImage> {
        self.cx.capture_screenshot(self.window.into()).ok()
    }

    pub fn frames_on_request(&mut self, ms: u64) {
        let preload = self.cx.update(|app| self.editor.read(app).resources.preload.clone());
        let mut passed = 0;
        while passed < ms {
            preload.wait_all();
            self.cx.run_until_parked();
            self.cx.advance_clock(std::time::Duration::from_millis(16));
            self.cx.run_until_parked();
            passed += 16;
        }
    }

    /// Let `ms` milliseconds pass on the scenario's clock (it is simulated:
    /// timers fire when it is advanced, not when real time passes), then
    /// settle.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn wait(&mut self, ms: u64) {
        self.cx.advance_clock(std::time::Duration::from_millis(ms));
        self.settle();
    }

    /// #450: each CMYK JPEG of the document (at least `least` of them) is decoded by the preloader, with the colours `cmyk_jpeg` gives; none is left to GPUI, which makes plain colours of
    /// the inks. `what`: how the picture got in.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn check_cmyk_pictures(&mut self, least: usize, what: &str) {
        use ibis_office_render::cmyk_jpeg;
        let found: Vec<(ibis_doc_model::MediaId, std::sync::Arc<[u8]>)> = self.with(|e, _| e.presentation().media.iter().filter(|m| cmyk_jpeg::is_cmyk(&m.data)).map(|m| (m.id, m.data.clone())).collect());
        assert!(found.len() >= least, "{what}: {} CMYK pictures in the document, not {least}", found.len());
        for (id, data) in found {
            let pixels = cmyk_jpeg::jpeg_pixels(&data).expect("the picture").to_rgba8();
            let n = u64::from(pixels.width()) * u64::from(pixels.height());
            let sum = pixels.pixels().fold([0u64; 3], |s, p| [0, 1, 2].map(|i| s[i] + u64::from(p[i])));
            let want = sum.map(|s| (s / n) as u8);
            let started = ibis_office_base::clock::Instant::now();
            let got = loop {
                self.settle();
                if let Some(c) = self.with(|e, _| e.resources.mean_color(id)) {
                    break c;
                }
                assert!(started.elapsed().as_secs() < 20, "{what}: the preloader does not decode the picture {id:?}");
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            let got = [got.r(), got.g(), got.b()];
            assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 6), "{what}: the mean colour is {got:?}, the converter gives {want:?}");
        }
    }

    /// Run `f` on the editor, with its window and context, and nothing more (no frames are drawn: for the measurements that time what the frames after it do).
    #[allow(dead_code)] // For the benchmarks.
    pub fn update_without_settling<R>(&mut self, f: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> R) -> R {
        let editor = self.editor.clone();
        self.cx.update_window(self.window.into(), |_, window, app| editor.update(app, |e, cx| f(e, window, cx))).expect("the window")
    }

    /// Run `f` on the editor, with its window and context, then settle.
    pub fn update<R>(&mut self, f: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> R) -> R {
        let r = self.update_without_settle(f);
        self.settle();
        r
    }

    /// Run `f` on the editor without settling (for callers that immediately run their own draw or convergence loop).
    pub fn update_without_settle<R>(&mut self, f: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> R) -> R {
        let editor = self.editor.clone();
        self.cx.update_window(self.window.into(), |_, window, app| editor.update(app, |e, cx| f(e, window, cx))).expect("the window")
    }

    /// Read the editor (its model: `e.presentation()`, its state).
    pub fn with<R>(&mut self, f: impl FnOnce(&BaseEditor, &App) -> R) -> R {
        let editor = self.editor.clone();
        self.cx.update(|app| f(editor.read(app), app))
    }

    /// Read the editor along with its weak entity handle (no settling).
    pub fn with_weak<R>(&mut self, f: impl FnOnce(&BaseEditor, gpui::WeakEntity<BaseEditor>) -> R) -> R {
        let editor = self.editor.clone();
        let weak = editor.downgrade();
        self.cx.update(|app| f(editor.read(app), weak))
    }

    /// Query the window's registered input handler outside `BaseEditor`'s entity lease (matching iOS / Android platform calls).
    pub fn text_input_accepted(&mut self) -> Option<bool> {
        self.cx.update_window(self.window.into(), |_, window, app| window.text_input_accepted(app)).ok().flatten()
    }

    /// データの編集: type into the chart's data grid (the spreadsheet screen's editor in the pane) the name of
    /// series `series` (`index` None) or its `index`th value, as a number when `text` is one, else as text.
    /// The grid's cell is found from the ranges the series take their data from.
    pub fn chart_grid_set(&mut self, series: usize, index: Option<usize>, text: &str) {
        use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, SheetCommand};
        let (view, refs) = self.with(|e, _| {
            let open = e.chart_data_window().expect("the chart's data grid");
            (open.view.clone(), open.refs.clone())
        });
        let formula = match index {
            None => refs[series].name.clone(),
            Some(_) => refs[series].values.clone(),
        };
        let (_, range) = ibis_formats::parse_ref(formula.as_deref().expect("a range")).expect("a reference");
        let (row, column) = match index {
            None => (range.first_row, range.first_column),
            Some(i) if range.first_column == range.last_column => (range.first_row + i as u32, range.first_column),
            Some(i) => (range.first_row, range.first_column + i as u32),
        };
        let value = match text.parse::<f64>() {
            Ok(n) => CellValue::Number(n),
            Err(_) => CellValue::Text(text.into()),
        };
        self.with_app(|app| {
            view.update(app, |d, cx| {
                let slide = d.current_slide;
                d.run(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits: vec![CellEdit { row, column, input: CellInput::Value(value) }] })], cx);
            })
        });
        self.settle();
    }

    /// Run `f` with mutable access to the app context.
    pub fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        self.cx.update(f)
    }

    /// Drive another window of the app from now on (the keys, `update`, `with`): the first whose editor `pick` says yes to (a window the app opened itself, such as the update log's).
    /// The window driven before stays open. Whether there was one.
    #[allow(dead_code)] // For the scenarios of windows the app opens.
    pub fn use_window_showing(&mut self, pick: impl Fn(&BaseEditor) -> bool) -> bool {
        let found = self.cx.update(|app| {
            for handle in app.windows() {
                let Some(root) = handle.downcast::<Root>() else { continue };
                let editor = root.update(app, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
                if let Some(editor) = editor
                    && pick(editor.read(app))
                {
                    return Some((editor, root));
                }
            }
            None
        });
        let Some((editor, window)) = found else { return false };
        let old = (std::mem::replace(&mut self.editor, editor), std::mem::replace(&mut self.window, window));
        self.parked.push(old);
        let focus = self.cx.update(|app| self.editor.read(app).focus_handle.clone());
        self.cx.update_window(self.window.into(), |_, window, app| focus.focus(window, app)).ok();
        self.settle();
        true
    }

    /// Resize the window's content.
    pub fn size(&mut self, width: f32, height: f32) {
        self.size_without_settle(width, height);
        self.settle();
    }

    /// The page fitted to the width, as a phone's window opens a file (`narrow_open_zoom`). A scenario opens its file in a wide window and narrows it, which keeps the zoom of the wide one (141%): the text
    /// beside the middle of the page is then in a narrow window at 72 pixels an inch, and out of it at the 96 of Windows, Linux and the Web (#431).
    pub fn fit_page_as_a_phone(&mut self) {
        self.update(|e, window, cx| e.set_zoom(None, window, cx));
        self.settle();
    }

    /// Resize the window's content without settling (for callers that immediately run their own draw or convergence loop).
    pub fn size_without_settle(&mut self, width: f32, height: f32) {
        let scale = self.scale;
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                window.resize(size(px(width), px(height)));
                window.bounds_changed(app);
                if let Some(scale) = scale {
                    window.set_scale_factor(scale);
                }
            })
            .ok();
    }

    pub fn dispatch(&mut self, events: Vec<PlatformInput>) {
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                for event in events {
                    window.dispatch_event(event, app);
                }
            })
            .ok();
        self.settle();
    }

    /// `dispatch` without the settling after it: the events go to the window and the application's own requests are what draws (#384, with `frames_on_request`).
    pub fn dispatch_without_drawing(&mut self, events: Vec<PlatformInput>) {
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                for event in events {
                    window.dispatch_event(event, app);
                }
            })
            .ok();
    }

    /// `key` without the settling after it (#384, with `frames_on_request`).
    pub fn key_without_drawing(&mut self, keystroke: &str) {
        let keystroke = platform_keystroke(keystroke);
        let keystroke = Keystroke::parse(&keystroke).unwrap_or_else(|e| panic!("{keystroke}: {e:?}"));
        self.cx.update_window(self.window.into(), |_, window, app| window.dispatch_keystroke(keystroke, app)).ok();
    }

    fn press(position: Point<Pixels>, clicks: usize) -> Vec<PlatformInput> {
        vec![
            PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: clicks, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: clicks, ..Default::default() }),
        ]
    }

    /// A click of the POINTER at window position (`x`, `y`) in pixels: the pointer moves there first (a hover), then presses and releases. A finger's tap is `tap` (no hover first): a scenario that takes the
    /// touch for granted taps (`docs/rule/testRule.md` 9, and its file says `touch:` at the top).
    pub fn click(&mut self, (x, y): (f32, f32)) {
        self.dispatch(Self::press(point(px(x), px(y)), 1));
    }

    /// A finger's tap at (`x`, `y`): a press and a release and NOTHING before them (a finger does not move over a control first: no hover, as on iOS and Android; `click` moves the pointer there first).
    pub fn tap(&mut self, (x, y): (f32, f32)) {
        self.dispatch(Self::tap_events(point(px(x), px(y))));
    }

    /// The events of a finger's tap: the press and the release, nothing before them.
    pub fn tap_events(position: Point<Pixels>) -> Vec<PlatformInput> {
        vec![
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() }),
        ]
    }

    /// The raw event a finger makes (`TouchEvent`, as `gpui-ios` and `gpui-android` build it); finger `id` is any number that stays the same from `Started` to `Ended`.
    pub fn finger_event(id: u64, phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
        PlatformInput::Touch(TouchEvent { id: TouchId(id), phase, position: at, predicted_position: None, force: None })
    }

    /// A finger's tap at (`x`, `y`) made of RAW touch events (K0113 R8): down, 40 ms, up, 60 ms (inside a tap's time, so a second tap that follows is a second one and not a double).
    /// `tap` is the mouse events of a tap; a test of what a finger does (the platforms build `TouchEvent`s) uses this one (`docs/rule/testRule.md` 9).
    pub fn finger_tap(&mut self, (x, y): (f32, f32)) {
        self.finger_tap_at(point(px(x), px(y)));
    }

    /// [`finger_tap`](Self::finger_tap) at a point.
    pub fn finger_tap_at(&mut self, at: Point<Pixels>) {
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Started, at)]);
        self.advance_ms(40);
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Ended, at)]);
        self.advance_ms(60);
    }

    /// One finger from `from` to `to` in `ms` (steps of 16 ms), then still for 250 ms (so that nothing coasts), up, and the frames that settle after it.
    pub fn finger_drag(&mut self, from: (f32, f32), to: (f32, f32), ms: u64) {
        let (from, to) = (point(px(from.0), px(from.1)), point(px(to.0), px(to.1)));
        self.finger_drag_at(from, f32::from(to.x - from.x), f32::from(to.y - from.y), ms);
    }

    /// [`finger_drag`](Self::finger_drag) from a point by (`dx`, `dy`).
    pub fn finger_drag_at(&mut self, from: Point<Pixels>, dx: f32, dy: f32, ms: u64) {
        let steps = (ms / 16).max(1);
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Started, from)]);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.dispatch(vec![Self::finger_event(1, TouchPhase::Moved, point(from.x + px(dx * t), from.y + px(dy * t)))]);
            self.advance_ms(16);
        }
        self.advance_ms(250);
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Ended, point(from.x + px(dx), from.y + px(dy)))]);
        for _ in 0..40 {
            self.advance_ms(16);
        }
        self.settle();
    }

    /// A finger that goes down at (`x`, `y`), stays still for `ms`, and lifts (500 ms or more is the long press, the right click).
    pub fn finger_long_press(&mut self, (x, y): (f32, f32), ms: u64) {
        let at = point(px(x), px(y));
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Started, at)]);
        self.advance_ms(ms);
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Ended, at)]);
        self.advance_ms(60);
    }

    /// One finger's swipe from `from` to `to` in `steps` steps of `step_ms` (a `Started`, a `Moved` for each step, an `Ended`), with the mouse events the operating system adds to a finger's moves, in the
    /// order `os_mouse` says (K0131: the one place that makes them; a phone's real order is not known for all devices, so each of the five is tried). `each` is called after every step, after the
    /// lift and after the mouse event that comes late, with what has just happened: a test looks at what must not change.
    pub fn finger_swipe(&mut self, from: (f32, f32), to: (f32, f32), steps: u32, step_ms: u64, os_mouse: OsMouseOrder, mut each: impl FnMut(&mut Scenario, SwipePhase)) {
        let at = |t: f32| point(px(from.0 + (to.0 - from.0) * t), px(from.1 + (to.1 - from.1) * t));
        let mouse = |p: Point<Pixels>| PlatformInput::MouseMove(MouseMoveEvent { position: p, ..Default::default() });
        let start = at(0.0);
        if os_mouse == OsMouseOrder::HoverBeforeStarted {
            self.dispatch(vec![mouse(start)]);
            each(self, SwipePhase::Hover);
        }
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Started, start)]);
        each(self, SwipePhase::Down);
        for i in 1..=steps {
            let p = at(i as f32 / steps as f32);
            self.advance_ms(step_ms);
            let events = match os_mouse {
                OsMouseOrder::BeforeMoved => vec![mouse(p), Self::finger_event(1, TouchPhase::Moved, p)],
                OsMouseOrder::AfterMoved => vec![Self::finger_event(1, TouchPhase::Moved, p), mouse(p)],
                _ => vec![Self::finger_event(1, TouchPhase::Moved, p)],
            };
            self.dispatch(events);
            each(self, SwipePhase::Step(i));
        }
        let end = at(1.0);
        self.dispatch(vec![Self::finger_event(1, TouchPhase::Ended, end)]);
        each(self, SwipePhase::Up);
        // (The lift is taken in the frame after it: the hover that follows is judged after that.)
        self.settle();
        match os_mouse {
            OsMouseOrder::HoverAfterEnded => {
                self.advance_ms(100);
                self.dispatch(vec![mouse(end)]);
                each(self, SwipePhase::Hover);
            }
            OsMouseOrder::HoverLongAfterEnded => {
                for _ in 0..160 {
                    self.advance_ms(16);
                }
                self.settle();
                self.advance_ms(700);
                self.dispatch(vec![mouse(point(px(100.), px(100.)))]);
                each(self, SwipePhase::Hover);
            }
            _ => {}
        }
    }

    /// The events of the pointer's click: it moves there (the hover), then the press and the release.
    pub fn click_events(position: Point<Pixels>) -> Vec<PlatformInput> {
        Self::press(position, 1)
    }

    /// A pinch-to-zoom gesture on a trackpad at `(x, y)` with magnification `delta`.
    pub fn pinch(&mut self, (x, y): (f32, f32), delta: f32) {
        let position = point(px(x), px(y));
        self.dispatch(vec![PlatformInput::Pinch(PinchEvent {
            position,
            delta,
            modifiers: Modifiers::default(),
            phase: TouchPhase::Moved,
        })]);
    }

    /// A click with the right button (opens a context menu).
    pub fn right_click(&mut self, (x, y): (f32, f32)) {
        let position = point(px(x), px(y));
        self.dispatch(vec![
            PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position, click_count: 1, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Right, position, click_count: 1, ..Default::default() }),
        ]);
    }

    /// A click with `modifiers` held (⌘-click: `platform`).
    pub fn dispatch_click_with(&mut self, (x, y): (f32, f32), modifiers: Modifiers) {
        let position = point(px(x), px(y));
        self.dispatch(vec![
            PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, modifiers, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: 1, modifiers, ..Default::default() }),
        ]);
    }

    /// A click with Shift held.
    pub fn shift_click(&mut self, (x, y): (f32, f32)) {
        let position = point(px(x), px(y));
        let modifiers = Modifiers { shift: true, ..Default::default() };
        self.dispatch(vec![
            PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, modifiers, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, click_count: 1, modifiers, ..Default::default() }),
        ]);
    }

    /// A double click (starts editing a shape's text).
    pub fn double_click(&mut self, (x, y): (f32, f32)) {
        let at = point(px(x), px(y));
        let mut events = Self::press(at, 1);
        events.extend(Self::press(at, 2));
        self.dispatch(events);
    }

    /// A triple click (selects a paragraph in docx).
    pub fn triple_click(&mut self, (x, y): (f32, f32)) {
        let at = point(px(x), px(y));
        let mut events = Self::press(at, 1);
        events.extend(Self::press(at, 2));
        events.extend(Self::press(at, 3));
        self.dispatch(events);
    }

    /// Press at `from`, move to `to` and release.
    pub fn drag(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) {
        self.drag_with((x0, y0), (x1, y1), Modifiers::default());
    }

    /// Files dragged from the Finder and dropped at `at`.
    pub fn drop_files(&mut self, (x, y): (f32, f32), paths: Vec<PathBuf>) {
        let position = point(px(x), px(y));
        self.dispatch(vec![
            PlatformInput::FileDrop(FileDropEvent::Entered { position, paths: ExternalPaths(paths.into_iter().collect()) }),
            PlatformInput::FileDrop(FileDropEvent::Pending { position }),
            PlatformInput::FileDrop(FileDropEvent::Submit { position }),
        ]);
    }

    /// `drop_files` on another window of the app (a file dropped on `window`).
    pub fn drop_files_on(&mut self, window: AnyWindowHandle, (x, y): (f32, f32), paths: Vec<PathBuf>) {
        let position = point(px(x), px(y));
        self.cx
            .update_window(window, |_, w, app| {
                for event in [
                    PlatformInput::FileDrop(FileDropEvent::Entered { position, paths: ExternalPaths(paths.into_iter().collect()) }),
                    PlatformInput::FileDrop(FileDropEvent::Pending { position }),
                    PlatformInput::FileDrop(FileDropEvent::Submit { position }),
                ] {
                    w.dispatch_event(event, app);
                }
            })
            .ok();
        self.settle();
    }

    /// A drag with `modifiers` held (Option, Shift…).
    pub fn drag_with(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), modifiers: Modifiers) {
        let (from, to) = (point(px(x0), px(y0)), point(px(x1), px(y1)));
        self.dispatch(vec![
            PlatformInput::MouseMove(MouseMoveEvent { position: from, modifiers, ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, modifiers, ..Default::default() }),
            PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), modifiers, ..Default::default() }),
            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, modifiers, ..Default::default() }),
        ]);
    }

    /// With an insert mode armed (Insert > a shape, a line or a text box on the sheet), the click that places the object at its usual
    /// size, a little inside the workspace. Nothing when no mode is on.
    pub fn place_armed(&mut self) {
        let at = self.with(|e, _| (e.tool != crate::editor::Tool::Select).then(|| e.workspace_bounds.map(|b| (f32::from(b.origin.x) + 160.0, f32::from(b.origin.y) + 90.0))).flatten());
        if let Some(at) = at {
            self.click(at);
        }
    }

    /// With an insert mode armed, the drag that places the object at the size dragged out (200 x 100 px from where `place_armed` clicks): a size the person chose,
    /// which a text box keeps as its text grows (a click puts one that fits its text, K0142). Nothing when no mode is on.
    pub fn place_armed_by_drag(&mut self) {
        let at = self.with(|e, _| (e.tool != crate::editor::Tool::Select).then(|| e.workspace_bounds.map(|b| (f32::from(b.origin.x) + 160.0, f32::from(b.origin.y) + 90.0))).flatten());
        if let Some(at) = at {
            self.drag_through(&[at, (at.0 + 50.0, at.1 + 25.0), (at.0 + 200.0, at.1 + 100.0)]);
        }
    }

    /// Press at the first point, move through the others (the button down) and
    /// release at the last, as a hand drags, one move at a time.
    pub fn drag_through(&mut self, path: &[(f32, f32)]) {
        let at = |(x, y): (f32, f32)| point(px(x), px(y));
        let mut events = vec![
            PlatformInput::MouseMove(MouseMoveEvent { position: at(path[0]), ..Default::default() }),
            PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(path[0]), click_count: 1, ..Default::default() }),
        ];
        for &p in &path[1..] {
            events.push(PlatformInput::MouseMove(MouseMoveEvent { position: at(p), pressed_button: Some(MouseButton::Left), ..Default::default() }));
        }
        let last = at(*path.last().expect("a path"));
        events.push(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: last, click_count: 1, ..Default::default() }));
        self.dispatch(events);
    }

    /// Where the middle of shape `index` of the current slide is, in the window.
    pub fn shape_position(&mut self, index: usize) -> (f32, f32) {
        self.with(|e, _| {
            let shape = &e.slide().shapes[index];
            let layout = e.slide_layout().expect("the slide is laid out");
            let f = shape.frame;
            let x = layout.origin.x + layout.to_px(f.x + f.width / 2);
            let y = layout.origin.y + layout.to_px(f.y + f.height / 2);
            (f32::from(x), f32::from(y))
        })
    }

    /// A click on the middle of shape `index` of the current slide (what it does is `shape_click`'s: an empty shape is selected, a text box edited).
    pub fn click_shape(&mut self, index: usize) {
        let at = self.shape_position(index);
        self.click(at);
    }

    /// Select shape `index` of the current slide: a click on its middle (a text box, a placeholder or a shape's letters there put the
    /// caret in it: GitHub issue #366, `shape_click`), and Escape when it did, which leaves the shape selected.
    pub fn select_shape(&mut self, index: usize) {
        self.click_shape(index);
        if self.with(|e, _| e.text_editing().is_some()) {
            self.key("escape");
        }
    }

    /// A double click on shape `index` of the current slide (edits its text).
    pub fn double_click_shape(&mut self, index: usize) {
        let at = self.shape_position(index);
        self.double_click(at);
    }

    /// A key, as GPUI writes it: `"cmd-b"`, `"enter"`, `"shift-tab"`.
    pub fn key(&mut self, keystroke: &str) {
        self.key_without_settle(keystroke);
        self.settle();
    }

    /// Dispatch a keystroke without settling (for callers that follow with `draw_once`).
    pub fn key_without_settle(&mut self, keystroke: &str) {
        let keystroke = platform_keystroke(keystroke);
        let keystroke = Keystroke::parse(&keystroke).unwrap_or_else(|e| panic!("{keystroke}: {e:?}"));
        self.cx.update_window(self.window.into(), |_, window, app| window.dispatch_keystroke(keystroke, app)).ok();
    }

    /// A key press with every field of the keystroke given (`key_char` as the OS delivers it: Windows gives `Some("f")` for Alt+F),
    /// as `key` cannot say it.
    pub fn key_stroke(&mut self, keystroke: Keystroke) {
        self.cx.update_window(self.window.into(), |_, window, app| window.dispatch_keystroke(keystroke, app)).ok();
        self.settle();
    }

    /// A key press as the system gives it, `prefer_character_input` too (#455: Windows, AltGr with a key that types a character); true when something in the window took it.
    /// No character is typed (`key_stroke` types it after this says false).
    pub fn key_down(&mut self, event: KeyDownEvent) -> bool {
        let taken = self.cx.update_window(self.window.into(), |_, window, app| !window.dispatch_event(PlatformInput::KeyDown(event), app).propagate).expect("the window is open");
        self.settle();
        taken
    }

    /// K0168: dispatches `PlatformInput::KeyDown` through `intercept_keystrokes` without `dispatch_keystroke`'s
    /// synthetic `replace_text_in_range` fallback (matching macOS before `NSTextInputContext::handleEvent:`).
    pub fn dispatch_key_down(&mut self, keystroke: &str) {
        let keystroke = platform_keystroke(keystroke);
        let keystroke = Keystroke::parse(&keystroke).unwrap_or_else(|e| panic!("{keystroke}: {e:?}"));
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                window.dispatch_event(
                    PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }),
                    app,
                );
            })
            .ok();
        self.settle();
    }

    /// The modifier keys change to `modifiers` (Alt pressed or released on its own; the OS says so with no key press).
    pub fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.cx.update_window(self.window.into(), |_, window, app| { window.dispatch_event(PlatformInput::ModifiersChanged(ModifiersChangedEvent { modifiers, capslock: Capslock::default() }), app); }).ok();
        self.settle();
    }

    /// The release of a key (a focused button clicks on Enter/Space when the key is released).
    pub fn key_up(&mut self, keystroke: &str) {
        let keystroke = platform_keystroke(keystroke);
        let keystroke = Keystroke::parse(&keystroke).unwrap_or_else(|e| panic!("{keystroke}: {e:?}"));
        self.cx.update_window(self.window.into(), |_, window, app| { window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), app); }).ok();
        self.settle();
    }

    /// Type `text` a character at a time, as the keyboard does.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let key = c.to_lowercase().to_string();
            let keystroke = Keystroke { modifiers: Modifiers { shift: c.is_uppercase(), ..Default::default() }, key, key_char: Some(c.to_string()) };
            self.cx.update_window(self.window.into(), |_, window, app| window.dispatch_keystroke(keystroke, app)).ok();
        }
        self.settle();
    }

    /// `type_text` without the settling after it (#392, with `frames_on_request`): the keys as the system gives them, and only the frames the application asks for are drawn.
    pub fn type_text_without_drawing(&mut self, text: &str) {
        for c in text.chars() {
            let key = c.to_lowercase().to_string();
            let keystroke = Keystroke { modifiers: Modifiers { shift: c.is_uppercase(), ..Default::default() }, key, key_char: Some(c.to_string()) };
            self.cx.update_window(self.window.into(), |_, window, app| window.dispatch_keystroke(keystroke, app)).ok();
        }
    }

    /// The input method: `composing` shown (marked) at the caret, then
    /// `commit` put in, through the format's input hooks (the path the
    /// system's input method takes, `shell/input.rs`).
    pub fn ime(&mut self, composing: &str, commit: &str) {
        self.ime_compose(composing);
        self.ime_commit(commit);
    }

    /// The input method shows `composing` (marked) at the caret and keeps it there (not committed yet). It asks nothing of the input: where the candidates open is asked by `ime_ask_before_paint`.
    pub fn ime_compose(&mut self, composing: &str) {
        self.ime_compose_without_settle(composing);
        self.settle();
    }

    /// `ime_compose`, and nothing else runs.
    pub fn ime_compose_without_settle(&mut self, composing: &str) {
        let n = composing.encode_utf16().count();
        self.update_without_settle(|e, window, cx| {
            assert!(with_format!(e, wants_text_input(e, window, cx)), "the format takes no text input now");
            e.ime_replace_and_mark(None, composing, Some(n..n), window, cx);
        });
    }

    /// The input method marks `composing` and, in the same step with no paint between, asks where its last character is (macOS and Wayland ask so, right after the mark: `ime_candidate_bounds`), and gets the answer
    /// the platform would get (`None`: the input gives no rectangle). A paint after it (`settle`) is for the next question.
    pub fn ime_ask_before_paint(&mut self, composing: &str) -> Option<Bounds<Pixels>> {
        let n = composing.encode_utf16().count();
        self.update(|e, window, cx| {
            assert!(with_format!(e, wants_text_input(e, window, cx)), "the format takes no text input now");
            with_format!(e, replace_and_mark_text_in_range(e, None, composing, Some(n..n), window, cx));
            with_format!(e, bounds_for_range(e, n.saturating_sub(1)..n, Default::default(), window, cx))
        })
    }

    /// The order the input method of Google Japanese Input sends when a click takes the focus away from an input that is composing `field` (K0140): the focus goes to `other` (blur: what is composing is entered),
    /// comes back to `field` for a moment (focus), goes again (blur), comes back (focus), and only then the input method's own `insertText:` of the same `text`, which is late. Each step is the input part's
    /// own (`enter_composition` is its blur, `focus` its focus; the part's `on_blur` itself is not public and a scenario's window does not send it). The text is entered once.
    pub fn ime_blur_focus_late_commit(&mut self, field: &Entity<gpui_kit::component::input::InputState>, other: &Entity<gpui_kit::component::input::InputState>, text: &str) {
        use gpui_kit::EntityInputHandler as _;
        for _ in 0..2 {
            self.update(|_, window, cx| other.update(cx, |input, cx| input.focus(window, cx)));
            self.settle();
            self.update(|_, window, cx| field.update(cx, |input, cx| input.enter_composition(window, cx)));
            self.settle();
            self.update(|_, window, cx| field.update(cx, |input, cx| input.focus(window, cx)));
            self.settle();
        }
        let text = text.to_string();
        self.update(|_, window, cx| field.update(cx, |input, cx| input.replace_text_in_range(None, &text, window, cx)));
        self.settle();
    }

    /// The input method puts `commit` in (in place of the text it was composing).
    pub fn ime_commit(&mut self, commit: &str) {
        self.update(|e, window, cx| e.ime_replace_text(None, commit, window, cx));
    }

    /// K0168: number of times `PlatformWindow::complete_ime_composition` was called on this scenario window.
    pub fn ime_complete_count(&mut self) -> usize {
        self.update(|_, window, _| window.test_ime_complete_count())
    }

    /// K0168: resets the `PlatformWindow::complete_ime_composition` call counter.
    pub fn reset_ime_complete_count(&mut self) {
        self.update(|_, window, _| window.test_reset_ime_complete_count());
    }

    /// K0168: installs a fake OS IME responder invoked synchronously when `PlatformWindow::complete_ime_composition` runs.
    pub fn set_ime_complete_responder(&mut self, responder: Option<Box<dyn FnMut() -> Option<String>>>) {
        self.update(|_, window, _| window.test_set_ime_complete_responder(responder));
    }

    /// K0168: marks whether the fake OS window holds an unmarked popup/over-the-spot IME composition (e.g. Linux Fcitx5).
    pub fn set_has_os_ime_composition(&mut self, active: bool) {
        self.update(|_, window, _| window.test_set_has_os_ime_composition(active));
    }

    /// K0168: runs the window's close check (`BaseEditor::window_should_close`) as the OS close button does.
    pub fn simulate_window_should_close(&mut self) -> bool {
        self.update(|e, window, cx| e.window_should_close(window, cx))
    }

    /// K0168: sends an Alt modifier press+release (Alt alone) to move focus to the menu bar (Windows/Linux).
    pub fn tap_alt(&mut self) {
        self.update(|e, window, cx| {
            e.bar_alt_changed(Modifiers { alt: true, ..Default::default() }, window, cx);
            e.bar_alt_changed(Modifiers::default(), window, cx);
        });
        self.settle();
    }

    /// This scenario's window made the active one again (after a press opened another window in front of it), as a click on it does.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn bring_to_front(&mut self) {
        self.update(|_, window, cx| {
            window.activate_window();
            window.test_simulate_active_status_change(true);
            cx.notify();
        });
        self.settle();
    }

    /// K0168: simulates the OS window gaining or losing active status (focus moving to/from another window).
    pub fn simulate_window_active(&mut self, active: bool) {
        self.update(|_, window, cx| {
            window.test_simulate_active_status_change(active);
            cx.notify();
        });
        self.settle();
    }

    /// The toolbar's part with id `id` (as the format registered it).
    fn tool(&mut self, id: &str) -> Option<ToolItem> {
        self.with(|e, _| {
            e.toolbar_items().into_iter().find(|item| match item {
                ToolItem::Button(b) => b.id == id,
                ToolItem::Select { id: i, .. } => *i == id,
                _ => false,
            })
        })
    }

    /// Toolbar button `id` as it is now (its icon, whether it is a split button, ...).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn tool_button(&mut self, id: &str) -> Option<crate::chrome::ToolButton> {
        match self.tool(id)? {
            ToolItem::Button(b) => Some(b),
            _ => None,
        }
    }

    /// What toolbar button `id` shows, or `None` if the toolbar has none.
    pub fn toolbar_state(&mut self, id: &str) -> Option<ToolState> {
        match self.tool(id)? {
            ToolItem::Button(b) => Some(ToolState { on: b.on, enabled: b.enabled() }),
            ToolItem::Select { disabled, menu, .. } => Some(ToolState { on: false, enabled: !disabled && !menu.is_empty() }),
            _ => None,
        }
    }

    /// Press toolbar button `id` (it must be there and enabled). A button
    /// that opens a menu: use [`toolbar_menu`](Self::toolbar_menu).
    pub fn toolbar(&mut self, id: &str) {
        let Some(ToolItem::Button(b)) = self.tool(id) else { panic!("no toolbar button {id}") };
        assert!(b.enabled(), "toolbar button {id} is disabled");
        let handler = b.left_action().cloned().or(b.handler).unwrap_or_else(|| panic!("toolbar button {id} opens a menu; use toolbar_menu"));
        self.update(|e, window, cx| handler(e, window, cx));
    }

    /// The toolbar's part with id `id`, for a scenario to look at (another name than `tool`: the presentation's scenarios call the
    /// editor's `tool()`, which a public method of this name would hide).
    pub fn toolbar_part(&mut self, id: &str) -> Option<ToolItem> {
        self.tool(id)
    }

    /// Choose item `item` of the menu of toolbar button (or box) `id`.
    pub fn toolbar_menu(&mut self, id: &str, item: &str) {
        let menu = match self.tool(id) {
            Some(ToolItem::Button(b)) => b.menu.unwrap_or_default(),
            Some(ToolItem::Select { menu, .. }) => menu,
            _ => panic!("no toolbar button {id}"),
        };
        let handler = find_item(&menu, item).and_then(|i| i.enabled().then_some(i.handler.clone()).flatten()).unwrap_or_else(|| panic!("{id} has no enabled item {item}"));
        self.update(|e, window, cx| handler(e, window, cx));
    }

    /// Whether menu item `id` is enabled and checked, or `None` if no menu has it.
    pub fn menu_state(&mut self, id: &str) -> Option<(bool, bool)> {
        self.with(|e, _| {
            let mut menus = e.menus();
            menus.find_mut(id).map(|i| (i.enabled(), i.checked))
        })
    }

    /// Choose menu item `id` (it must be enabled).
    pub fn menu(&mut self, id: &str) {
        let handler = self.with(|e, _| {
            let mut menus = e.menus();
            let item = menus.find_mut(id).unwrap_or_else(|| panic!("no menu item {id}"));
            assert!(item.enabled(), "menu item {id} is disabled");
            item.handler.clone().expect("an enabled item has a handler")
        });
        self.update(|e, window, cx| handler(e, window, cx));
    }

    /// Show page (slide, sheet) `number`, 1-based.
    pub fn page(&mut self, number: usize) {
        self.update(|e, window, cx| e.show_slide_number(number, window, cx));
    }

    /// The status bar's texts (page, the format's items, the hint).
    pub fn status_texts(&mut self) -> Vec<String> {
        self.with(|e, _| e.status_texts().into_iter().map(|t| t.to_string()).collect())
    }

    /// Save to `path` (under `target/scenario/<test name>/` if relative), as
    /// 名前を付けて保存 does. Panics if saving fails.
    pub fn save_as(&mut self, path: &str) -> PathBuf {
        let path = if Path::new(path).is_absolute() { PathBuf::from(path) } else { self.dir().join(path) };
        // (A folder under target/ a test names is there only in a tree where another test has made it.)
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).expect("the folder to save in");
        }
        let target = path.clone();
        // save-entry-ok: the scenario driver writes a file for a test; the question is asked in the flows the tests drive by key
        self.update(|e, window, _| e.save_to(target, window)).unwrap_or_else(|err| panic!("saving failed: {err}"));
        // The dialog remembers the folder it saved to (the next new file's save dialog opens there).
        crate::save_location::remember_save_folder(&path);
        path
    }

    /// Replace the live editor document and source with its saved file.
    /// This also resets history through the ordinary file loading path.
    pub fn reload_saved(&mut self) {
        let path = self.with(|e, _| e.path.clone()).expect("the file has a path");
        let loaded = crate::read_file::read_file(&path).unwrap();
        let name: SharedString = path.file_name().unwrap().to_string_lossy().into_owned().into();
        self.update(|e, window, cx| {
            e.load(loaded.presentation, name, window, cx);
            e.set_loaded_source(loaded.source);
            e.set_file_path(Some(path));
        });
        self.settle();
    }

    /// The open dialog made `width` points wide, as dragging its edge makes it (K0215: a row at the width where it goes to two lines).
    pub fn set_dialog_width(&mut self, width: f32) {
        self.update(|e, _, cx| {
            if let Some(b) = e.dialog.bounds {
                e.dialog.bounds = Some(gpui::Bounds::new(b.origin, gpui::size(gpui::px(width), b.size.height)));
                e.dialog.user_resized = true;
                e.dialog.user_moved = true;
                cx.notify();
            }
        });
        self.settle();
    }
    /// The open dialog's width.
    pub fn dialog_width(&mut self) -> Option<f32> {
        self.with(|e, _| e.dialog.bounds.map(|b| f32::from(b.size.width)))
    }

    /// The formats the save dialog offers for this file now: (the name shown, the extensions).
    pub fn save_format_choices(&mut self) -> Vec<(String, Vec<String>)> {
        self.with(|e, _| e.save_formats().into_iter().map(|f| (f.label.to_string(), f.extensions)).collect())
    }

    /// The saved file (the file's path now) read again, as a new window would.
    pub fn reopen(&mut self) -> ibis_doc_model::Presentation {
        let path = self.with(|e, _| e.path.clone()).expect("the file has a path");
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        ibis_odf::read(&data).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    pub fn dir(&self) -> PathBuf {
        let dir = repo_root().join("target/scenario").join(&self.name);
        std::fs::create_dir_all(&dir).expect("the scenario's folder");
        dir
    }

    /// A picture of the window, as `target/scenario/<test>/<nn>-<label>.png`.
    /// The pointer moved to window position (`x`, `y`), no button down.
    #[allow(dead_code)] // For the scenarios.
    pub fn hover(&mut self, (x, y): (f32, f32)) {
        let position = point(px(x), px(y));
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), app);
            })
            .ok();
        self.settle();
    }

    /// The mouse wheel at window position (`x`, `y`): `dy` pixels, positive
    /// scrolling up (the content moving down), as a trackpad sends.
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn wheel(&mut self, at: (f32, f32), dy: f32) {
        self.wheel_xy(at, 0.0, dy);
    }

    /// `wheel` with a sideways amount `dx` too (positive scrolling left).
    pub fn wheel_xy(&mut self, (x, y): (f32, f32), dx: f32, dy: f32) {
        // Drawn as the window draws after an event: once, for the views
        // the event changed (not every view again, as `settle` does).
        let position = point(px(x), px(y));
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), app);
                window.dispatch_event(PlatformInput::ScrollWheel(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(dx), px(dy))), ..Default::default() }), app);
            })
            .ok();
        self.cx.run_until_parked();
    }

    /// The mouse wheel with the zoom modifier (`⌃⌘` on macOS) at window
    /// position (`x`, `y`): `lines` notches (negative zooming out).
    #[allow(dead_code)]
    pub fn wheel_zoom_lines(&mut self, (x, y): (f32, f32), lines: f32) {
        let position = point(px(x), px(y));
        let modifiers = Modifiers { platform: true, control: true, ..Default::default() };
        self.cx
            .update_window(self.window.into(), |_, window, app| {
                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, ..Default::default() }), app);
                window.dispatch_event(PlatformInput::ScrollWheel(ScrollWheelEvent { position, delta: ScrollDelta::Lines(point(0.0, lines)), modifiers, ..Default::default() }), app);
            })
            .ok();
        self.cx.run_until_parked();
    }

    /// Advance the simulated clock by `ms` milliseconds without settling
    /// extra frames (for 60fps 16ms event pacing).
    #[allow(dead_code)]
    pub fn advance_ms(&mut self, ms: u64) {
        crate::clock::advance_test_clock(ms);
        self.cx.advance_clock(std::time::Duration::from_millis(ms));
        self.cx.run_until_parked();
    }

    /// The window drawn now, without saving it: its width in pixels and
    /// its pixels (RGBA, row by row).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn picture(&mut self) -> (u32, Vec<u8>) {
        let image = self.cx.capture_screenshot(self.window.into()).expect("a screenshot");
        (image.width(), image.into_raw())
    }

    /// Run `f` on `view`, an editor in another window the app opened
    /// (`window`), then settle.
    pub fn update_in<R>(&mut self, window: AnyWindowHandle, view: &Entity<BaseEditor>, f: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> R) -> R {
        let r = self.cx.update_window(window, |_, w, app| view.update(app, |e, cx| f(e, w, cx))).expect("the window");
        self.settle();
        r
    }

    /// Run `f` in another window the app opened.
    pub fn update_window<R>(&mut self, window: AnyWindowHandle, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update_window(window, |_, w, app| f(w, app)).expect("the window")
    }

    /// Close another window the app opened, then settle.
    pub fn close_window(&mut self, window: AnyWindowHandle) {
        self.cx.update_window(window, |_, w, _| w.remove_window()).expect("the window");
        self.settle();
    }

    /// A screenshot of another window the app opened.
    pub fn screenshot_of(&mut self, window: AnyWindowHandle, label: &str) -> PathBuf {
        self.shots += 1;
        let path = self.dir().join(format!("{:02}-{label}.png", self.shots));
        let image = self.cx.capture_screenshot(window).expect("a screenshot");
        image.save(&path).expect("saving the screenshot");
        path
    }

    /// Where a picture named `label` is saved among this scenario's screenshots (no number put before it).
    #[allow(dead_code)] // For the formats' scenarios.
    pub fn screenshot_path(&mut self, label: &str) -> PathBuf {
        self.dir().join(format!("{label}.png"))
    }

    pub fn screenshot(&mut self, label: &str) -> PathBuf {
        self.shots += 1;
        let path = self.dir().join(format!("{:02}-{label}.png", self.shots));
        let image = self.cx.capture_screenshot(self.window.into()).expect("a screenshot");
        image.save(&path).expect("saving the screenshot");
        path
    }
}

pub fn find_item<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a crate::chrome::MenuItem> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Item(item) if item.id == id => Some(item),
        MenuEntry::Item(item) => item.submenu.as_deref().and_then(|sub| find_item(sub, id)),
        MenuEntry::Submenu(sub) => find_item(&sub.items, id),
        MenuEntry::Palette(p) => p.find(id),
        _ => None,
    })
}

/// The lines of text the windows laid out since `forget_drawn_texts` (a scenario's way to read what a screen shows).
pub fn drawn_texts() -> Vec<String> {
    drawn_text::texts()
}

/// Starts the record of `drawn_texts` again from nothing.
pub fn forget_drawn_texts() {
    // (A line kept from before is not asked of the text system, so it would not be in the record.)
    ibis_office_render::shape_view::text_system_replaced();
    drawn_text::forget_texts();
}

/// What the scenarios' windows laid out as text: the text system the
/// headless windows use records every line it is asked to lay out, to find
/// the ids of the UI tables drawn as they are (an untranslated label).
mod drawn_text {
    use std::borrow::Cow;
    use std::collections::BTreeSet;
    use std::sync::{Arc, Mutex};

    use gpui_kit::{Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout, PlatformTextSystem, Pixels, RenderGlyphParams, Size, TextRenderingMode};

    static DRAWN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    /// Every line laid out since `forget_texts` (up to 160 bytes): what the screens of a language showed (K0129).
    static TEXTS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    pub(super) struct Logging {
        pub(super) inner: Arc<dyn PlatformTextSystem>,
    }

    impl PlatformTextSystem for Logging {
        fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui_kit::Result<()> {
            self.inner.add_fonts(fonts)
        }
        fn all_font_names(&self) -> Vec<String> {
            self.inner.all_font_names()
        }
        fn font_id(&self, descriptor: &Font) -> gpui_kit::Result<FontId> {
            self.inner.font_id(descriptor)
        }
        fn font_metrics(&self, font_id: FontId) -> FontMetrics {
            self.inner.font_metrics(font_id)
        }
        fn font_data(&self, font_id: FontId) -> Option<(Arc<Vec<u8>>, u32)> {
            self.inner.font_data(font_id)
        }
        fn font_tables(&self, font_id: FontId, tags: &[[u8; 4]]) -> Option<(Arc<Vec<u8>>, u32)> {
            self.inner.font_tables(font_id, tags)
        }
        fn font_file(&self, font_id: FontId) -> Option<(std::path::PathBuf, u32)> {
            self.inner.font_file(font_id)
        }
        fn synthetic_style(&self, font_id: FontId) -> (bool, bool) {
            self.inner.synthetic_style(font_id)
        }
        fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui_kit::Result<Bounds<f32>> {
            self.inner.typographic_bounds(font_id, glyph_id)
        }
        fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui_kit::Result<Size<f32>> {
            self.inner.advance(font_id, glyph_id)
        }
        fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
            self.inner.glyph_for_char(font_id, ch)
        }
        fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> gpui_kit::Result<Bounds<DevicePixels>> {
            self.inner.glyph_raster_bounds(params)
        }
        fn rasterize_glyph(&self, params: &RenderGlyphParams, raster_bounds: Bounds<DevicePixels>) -> gpui_kit::Result<(Size<DevicePixels>, Vec<u8>)> {
            self.inner.rasterize_glyph(params, raster_bounds)
        }
        fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
            if text.len() < 160
                && let Ok(mut texts) = TEXTS.lock()
            {
                texts.insert(text.to_string());
            }
            if text.len() < 160 && text.contains('.')
                && let Ok(mut drawn) = DRAWN.lock()
            {
                drawn.insert(text.to_string());
            }
            self.inner.layout_line(text, font_size, runs)
        }
        fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
            self.inner.recommended_rendering_mode(font_id, font_size)
        }
        fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
            self.inner.glyph_dilation_for_color(color)
        }
    }

    pub(super) fn texts() -> Vec<String> {
        TEXTS.lock().map(|t| t.iter().cloned().collect()).unwrap_or_default()
    }

    pub(super) fn forget_texts() {
        if let Ok(mut t) = TEXTS.lock() {
            t.clear();
        }
    }

    /// The drawn strings that are ids of the tables.
    pub(super) fn ids_drawn() -> Vec<String> {
        DRAWN
            .lock()
            .map(|drawn| drawn.iter().filter(|s| crate::i18n::is_known_id(s)).cloned().collect())
            .unwrap_or_default()
    }
}

/// The scenarios are written on macOS (`"cmd-z"`). On Windows and Linux the same shortcut is Ctrl, so the leading `cmd` modifier
/// reads as `secondary` (GPUI: cmd on macOS, ctrl elsewhere). macOS keystrokes are left as written. (On Linux `cmd` as written was the Super key, which Undo and the
/// other shortcuts of the application do not use: 22 of the 25 `fix_docx_*` scenarios failed there.)
#[cfg(not(target_os = "macos"))]
fn platform_keystroke(keystroke: &str) -> String {
    let mut rest = keystroke;
    let mut out = String::new();
    // Modifiers come first, each followed by '-'; the key (which may itself be "-") is what remains.
    while let Some((head, tail)) = rest.split_once('-') {
        if tail.is_empty() || !matches!(head, "cmd" | "ctrl" | "alt" | "shift" | "secondary" | "fn") {
            break;
        }
        out.push_str(if head == "cmd" { "secondary" } else { head });
        out.push('-');
        rest = tail;
    }
    out.push_str(rest);
    out
}

#[cfg(target_os = "macos")]
fn platform_keystroke(keystroke: &str) -> String {
    keystroke.to_string()
}

/// A scenario that does not end within `IBIS_SCENARIO_TIMEOUT` seconds (default 900) stops the process, saying which one (a wait that never ends held a run
/// for 1 h 27 min once: k0065 q6b on a Mac). It counts seconds by sleeping, not with the clock the scenarios fake.
struct Watchdog(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Watchdog {
    fn start(name: &str) -> Self {
        let limit: u64 = std::env::var("IBIS_SCENARIO_TIMEOUT").ok().and_then(|v| v.parse().ok()).unwrap_or(900);
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (flag, name) = (done.clone(), name.to_string());
        std::thread::spawn(move || {
            for second in 1..=limit {
                std::thread::sleep(std::time::Duration::from_secs(1));
                if flag.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                // A scenario that takes long says so, with its name, so that a long one is told from one that does not end (the 11 `issue54_punct` ones take 90 to 200 s each, one after
                // another, and read the file again for each width: a run of them looked like a hang, 2026-12-01).
                if second % 60 == 0 {
                    println!("scenario {name} ... still running after {second} s (it stops at {limit} s, IBIS_SCENARIO_TIMEOUT)");
                }
            }
            println!("scenario {name} ... TIMED OUT after {limit} s (IBIS_SCENARIO_TIMEOUT)");
            ibis_office_base::end::now(2);
        });
        Self(done)
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
