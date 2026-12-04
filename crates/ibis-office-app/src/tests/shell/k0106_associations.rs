// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0106: 設定 > 拡張子の関連付け (Windows): the formats and their extensions are check boxes, the Explorer's thumbnail and preview have a switch
//! each; a change reaches the settings and the registry (a branch of the scenario's own, never the user's), and stays after the settings are read again.
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    #[cfg(windows)]
    return vec![
        ("shell::k0114_settings_associations_table_page", table_page),
        ("shell::k0114_the_whole_cell_is_the_target_of_a_press", whole_cell_is_the_target),
        ("shell::k0114_the_table_is_operated_by_the_keyboard", table_by_keyboard),
        ("shell::k0106_association_check_by_a_real_click_after_scrolling", click_after_scroll),
        ("shell::k0114_defaults_are_registered_and_a_second_start_writes_nothing", defaults_are_registered_and_a_second_start_writes_nothing),
        ("shell::k0114_office_as_the_other_maker", office_as_the_other_maker),
        ("shell::k0114_a_development_build_or_a_tool_start_registers_nothing_by_itself", no_automatic_registration_outside_a_distributed_start),
        ("shell::k0114_a_distribution_build_run_where_cargo_made_it_registers_nothing", a_cargo_output_registers_nothing),
        ("shell::k0114_a_replaced_office_handler_is_kept_by_the_migration", a_replaced_office_handler_is_kept_by_the_migration),
        ("shell::k0106_other_apps_handlers_are_shown", other_apps_note),
        ("shell::k0112_the_dll_is_looked_for_in_bin_first_then_beside_the_exe", dll_in_bin),
    ];
    #[cfg(not(windows))]
    return vec![];
}

#[cfg(windows)]
struct Finish(String);

#[cfg(windows)]
impl Drop for Finish {
    fn drop(&mut self) {
        crate::shell::settings_associations::finish_test_branch(&self.0);
        // The scenarios share one settings file: what the page wrote is taken away.
        for key in [crate::shell::settings_associations::EXTENSIONS_KEY, crate::shell::settings_associations::THUMBNAIL_KEY, crate::shell::settings_associations::PREVIEW_KEY] {
            crate::shell::settings::remove(key);
        }
        clear_settings();
    }
}

#[allow(dead_code)]
fn _unused(_: &mut Scenario) {}

/// A check cell low in the page is pressed by a real click after the page is scrolled with the wheel.
#[cfg(windows)]
fn click_after_scroll() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::scenario::button_probe as buttons;
    let _clean = table_scenario("scroll");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 600.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
    let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
    let inside = |b: gpui_kit::Bounds<gpui_kit::Pixels>| b.origin.y >= dialog.origin.y + gpui_kit::px(80.) && b.bottom() <= dialog.bottom() - gpui_kit::px(70.);
    let mid = |b: gpui_kit::Bounds<gpui_kit::Pixels>| (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
    let key = "settings-assoc-xdw-thumbnail";
    let before = buttons::bounds(key).expect("drawn");
    let centre = (f32::from(dialog.origin.x + dialog.size.width * 0.7), f32::from(dialog.origin.y + dialog.size.height * 0.5));
    for _ in 0..16 {
        if inside(buttons::bounds(key).unwrap()) {
            break;
        }
        s.wheel(centre, -120.);
        s.settle();
    }
    let after = buttons::bounds(key).unwrap();
    assert!(after.origin.y < before.origin.y, "the page scrolled: {before:?} -> {after:?}");
    assert!(inside(after), "the cell is in view now: {after:?} in {dialog:?}");
    s.click(mid(after));
    assert!(!model::value("xdw", Column::Thumbnail, &|_, _| false), "a real click on the cell");
    s.click(mid(buttons::bounds(key).unwrap()));
    assert!(model::value("xdw", Column::Thumbnail, &|_, _| false), "a second click puts it back");
}

/// This PC's machine-wide registry (Office's own handlers for pptx, docx and xlsx; read only): the page says another program has them.
#[cfg(windows)]
fn other_apps_note() {
    use crate::shell::settings_associations as assoc;
    // A run with `IBIS_SHELLEXT_TEST_BRANCH` set (the full run of the mornings) reads the branch, never the machine's or the user's registry: the machine's
    // handlers cannot be seen. What the check is for (another program's handler is seen as another program's) is then tried in the branch, with
    // one written there.
    if assoc::test_branch().is_some() {
        let _clean = table_scenario("other-in-branch");
        for ext in ["pptx", "docx", "xlsx"] {
            assert!(!matches!(assoc::state(ext, assoc::Kind::Thumbnail), assoc::State::Other(_)), "{ext}: nothing in the branch yet");
            assoc::put_other_handler(ext, assoc::Kind::Thumbnail, "{11111111-2222-3333-4444-555555555555}");
            assert!(matches!(assoc::state(ext, assoc::Kind::Thumbnail), assoc::State::Other(_)), "{ext}: the handler written in the branch is seen as another program's");
        }
        return;
    }
    let machine_has = |ext: &str| {
        std::process::Command::new("reg").args(["query", &format!(r"HKLM\SOFTWARE\Classes\.{ext}\ShellEx\{{e357fccd-a995-4576-b01f-234630154e96}}"), "/ve"]).output().is_ok_and(|o| o.status.success())
    };
    let mut seen = 0;
    for ext in ["pptx", "docx", "xlsx"] {
        if machine_has(ext) {
            seen += 1;
            assert!(matches!(assoc::state(ext, assoc::Kind::Thumbnail), assoc::State::Other(_)), "{ext}: the machine's handler is seen as another program's");
        }
    }
    println!("machine-wide thumbnail handlers seen: {seen}");
    // The page (on the user's own registry, nothing written) shows the note beside those extensions.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
    s.screenshot("associations-page-other-apps");
}

/// K0112: the distribution has the DLL in the folder bin (ibisOffice, bin, ibis_office_shellext.dll); a build that was not distributed has it beside the exe; neither: the place a distribution has it.
#[cfg(windows)]
fn dll_in_bin() {
    use crate::shell::settings_associations::dll_for;
    use std::path::Path;
    let dir = Path::new(r"C:\Apps\ibisOffice");
    let bin = dir.join("bin").join("ibis_office_shellext.dll");
    let beside = dir.join("ibis_office_shellext.dll");
    assert_eq!(dll_for(dir, |p| p == bin.as_path()), bin, "the distribution's place");
    assert_eq!(dll_for(dir, |p| p == beside.as_path()), beside, "a development build has it beside the exe");
    assert_eq!(dll_for(dir, |p| p == bin.as_path() || p == beside.as_path()), bin, "bin wins when both are there");
    assert_eq!(dll_for(dir, |_| false), bin, "nothing there: the place a distribution has it (the registration then says the DLL is missing)");
    // And the zip's own list has the path the script puts the DLL in.
    let list = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-updater/distributed-files.txt")).unwrap();
    assert!(list.lines().any(|l| l.trim() == "bin/ibis_office_shellext.dll"), "the updater's list of distributed files has bin/ibis_office_shellext.dll");
    let script = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/bundle-windows.ps1")).unwrap();
    assert!(script.contains(r#"Copy-Item "$built\ibis_office_shellext.dll" "$app\bin""#), "the bundle script puts the DLL in bin");
}

// ---- K0114: the table ---------------------------------------------------------------------------------------------------------------

/// The scenario's branch of the registry and the settings of the table, away when it ends (the guard `registry_guard` checks the user's own are as before).
#[cfg(windows)]
fn table_scenario(tag: &str) -> Finish {
    use crate::shell::assoc_model as model;
    use crate::shell::settings_associations as assoc;
    let branch = format!("scenario-{tag}-{}", std::process::id());
    assoc::use_test_branch(Some(&branch));
    clear_settings();
    let _ = model::MIGRATED_KEY;
    Finish(branch)
}

#[cfg(windows)]
fn clear_settings() {
    use crate::shell::assoc_model as model;
    crate::shell::settings::remove(model::MIGRATED_KEY);
    for key in model::OLD_KEYS {
        crate::shell::settings::remove(key);
    }
    for id in model::ids() {
        for column in model::Column::ALL {
            crate::shell::settings::remove(&model::key(id, column));
        }
    }
}

#[cfg(windows)]
fn open_table(s: &mut Scenario) {
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
}

/// Press the cell `key` with a real click, the page scrolled with the wheel until the cell is in view.
#[cfg(windows)]
fn click_in_view(s: &mut Scenario, key: &str) {
    use crate::shell::scenario::button_probe as buttons;
    let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
    let inside = |b: gpui_kit::Bounds<gpui_kit::Pixels>| b.origin.y >= dialog.origin.y + gpui_kit::px(80.) && b.bottom() <= dialog.bottom() - gpui_kit::px(70.);
    let centre = (f32::from(dialog.origin.x + dialog.size.width * 0.7), f32::from(dialog.origin.y + dialog.size.height * 0.5));
    for _ in 0..30 {
        let b = buttons::bounds(key).expect("drawn");
        if inside(b) {
            break;
        }
        s.wheel(centre, if b.origin.y > dialog.origin.y + dialog.size.height * 0.5 { -120. } else { 120. });
        s.settle();
    }
    let b = buttons::bounds(key).expect("drawn");
    assert!(inside(b), "{key} is in view: {b:?} in {dialog:?}");
    s.click((f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)));
}

/// K0114 A01 (the shape of the table), A04 (the "すべて" row), E01 (the CSV and TSV row): 14 rows of three check cells, three "すべて" cells, and
/// the state of a "すべて" cell follows its column (all on, mixed, all off); pressing it makes every row of the column the same.
#[cfg(windows)]
fn table_page() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::scenario::button_probe as buttons;
    let _clean = table_scenario("table");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_table(&mut s);
    s.screenshot("associations-table");
    let keys = buttons::all();
    let cells: Vec<&String> = keys.iter().filter(|k| k.starts_with("settings-assoc-") && !k.contains("-all-") && !k.ends_with("default-apps")).collect();
    assert_eq!(cells.len(), 14 * 3, "three check cells for each of the 14 formats: {keys:?}");
    for column in Column::ALL {
        assert!(buttons::bounds(&format!("settings-assoc-all-{}", column.name())).is_some(), "the すべて cell of {column:?}");
    }
    assert!(buttons::bounds("settings-assoc-csv-open").is_some(), "the CSV and TSV row");
    assert_eq!(model::extensions_of("csv"), vec!["csv", "tsv"]);
    assert!(buttons::bounds("settings-assoc-default-apps").is_some());
    // Nothing is set at first: every cell is on (no other maker in the scenario's branch).
    for id in model::ids() {
        for column in Column::ALL {
            assert!(model::value(id, column, &|_, _| false), "{id} {column:?}");
        }
    }
    // Pressing a column's すべて when every row is on turns every row off, and the registry follows.
    click_in_view(&mut s, "settings-assoc-all-thumbnail");
    for id in model::ids() {
        assert!(!model::value(id, Column::Thumbnail, &|_, _| false), "{id} thumbnail is off");
    }
    assert_eq!(model::all_of(Column::Thumbnail, &|_, _| false), model::All::Off);
    assert_eq!(model::all_of(Column::Preview, &|_, _| false), model::All::On, "the other columns are not touched");
    // One row on again: mixed; pressing it makes everything on.
    click_in_view(&mut s, "settings-assoc-pdf-thumbnail");
    assert_eq!(model::all_of(Column::Thumbnail, &|_, _| false), model::All::Some);
    click_in_view(&mut s, "settings-assoc-all-thumbnail");
    assert_eq!(model::all_of(Column::Thumbnail, &|_, _| false), model::All::On, "a mixed column goes all on");
    // The CSV and TSV row is one check for both extensions.
    click_in_view(&mut s, "settings-assoc-csv-open");
    assert!(!crate::shell::settings_associations::opens_with("csv") && !crate::shell::settings_associations::opens_with("tsv"));
    click_in_view(&mut s, "settings-assoc-csv-open");
    assert!(crate::shell::settings_associations::opens_with("csv") && crate::shell::settings_associations::opens_with("tsv"), "both extensions at once");
    s.screenshot("associations-table-after");
}

/// K0114 (the user's request of 11-29): the whole cell is the target of a press, not only the box in it: a click near each corner of the cell toggles it.
#[cfg(windows)]
fn whole_cell_is_the_target() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::scenario::button_probe as buttons;
    let _clean = table_scenario("cell");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_table(&mut s);
    let key = "settings-assoc-odt-preview";
    let b = buttons::bounds(key).expect("the cell");
    let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    assert!(w >= 60. && h >= 28., "the cell is as big as a table cell: {w} x {h}");
    let mut expected = true;
    for (dx, dy) in [(2.0, 2.0), (w - 3.0, 2.0), (2.0, h - 3.0), (w - 3.0, h - 3.0), (w / 2.0, h / 2.0)] {
        s.click((x0 + dx, y0 + dy));
        expected = !expected;
        assert_eq!(model::value("odt", Column::Preview, &|_, _| false), expected, "a click {dx},{dy} in the cell toggles it");
    }
}

/// K0114 D01 / D04 (a new install registers its defaults; a second start writes nothing), E01, C03 (the registry follows the migrated settings), B04-B05.
#[cfg(windows)]
fn defaults_are_registered_and_a_second_start_writes_nothing() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::settings_associations as assoc;
    let _clean = table_scenario("sync");
    // A start of a new install: the settings are made default, then the registry follows.
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    let writes = assoc::sync();
    let extensions: usize = model::ids().iter().map(|id| model::extensions_of(id).len()).sum();
    assert_eq!(writes, extensions * 3, "every extension: open, thumbnail, preview");
    for id in model::ids() {
        for column in Column::ALL {
            assert!(assoc::handler_is_ours(id, column), "{id} {column:?} is registered");
        }
    }
    assert!(assoc::opens_with("tsv") && assoc::opens_with("csv"));
    assert_eq!(assoc::sync(), 0, "the second start has nothing to write");
    // Old hand-made offs are on again after the migration, and the registry follows.
    clear_settings();
    crate::shell::settings::set("app.file-association.extensions", "");
    crate::shell::settings::set("app.explorer.thumbnail", "false");
    crate::shell::settings::set("app.explorer.preview", "false");
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    assert_eq!(assoc::sync(), 0, "everything is on and registered already");
    // A cell the user turned off stays off through a start.
    assoc::set_cell("pdf", Column::Preview, false);
    assert!(!assoc::handler_is_ours("pdf", Column::Preview));
    assert!(!model::migrate(&assoc::handler_is_ours, "0.10.0"), "an update does not migrate again");
    assert_eq!(assoc::sync(), 0);
    assert!(!assoc::handler_is_ours("pdf", Column::Preview));
}

/// K0114 B01 / B03 / B04 / B05 (Office as the other maker): its thumbnail and preview handlers for Word, Excel and PowerPoint are there first; the
/// default is off for those cells and on for the others; turning one on replaces Office's, turning it off gives it back, ten times over;
/// "すべて" replaces Office's too.
#[cfg(windows)]
fn office_as_the_other_maker() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::settings_associations as assoc;
    let _clean = table_scenario("office");
    let office = "{11111111-2222-3333-4444-555555555555}";
    for ext in ["docx", "docm", "dotx", "xlsx", "xlsm", "xltx", "pptx", "pptm", "potx", "ppsx"] {
        assoc::put_other_handler(ext, assoc::Kind::Thumbnail, office);
        assoc::put_other_handler(ext, assoc::Kind::Preview, office);
    }
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    assoc::sync();
    for id in model::ids() {
        for column in Column::ALL {
            let office_cell = model::is_office(id) && column != Column::Open;
            assert_eq!(model::value(id, column, &assoc::other_has), !office_cell, "{id} {column:?}");
            assert_eq!(assoc::handler_is_ours(id, column), !office_cell, "{id} {column:?} in the registry");
        }
    }
    assert!(assoc::other_has("docx", Column::Thumbnail), "Office's handler is left where it is");
    // On, then off, ten times: Office's handler is back each time, and the backup does not grow.
    for _ in 0..10 {
        assoc::set_cell("docx", Column::Thumbnail, true);
        assert!(assoc::handler_is_ours("docx", Column::Thumbnail));
        assoc::set_cell("docx", Column::Thumbnail, false);
        assert!(assoc::other_has("docx", Column::Thumbnail), "Office's handler comes back");
        assert!(assoc::state("docx", assoc::Kind::Thumbnail) == assoc::State::Other(office.to_string()));
    }
    // すべて of the thumbnail column replaces Office's too.
    assoc::set_column(Column::Thumbnail, true);
    assert!(assoc::handler_is_ours("xlsx", Column::Thumbnail) && assoc::handler_is_ours("pptx", Column::Thumbnail));
    assoc::set_column(Column::Thumbnail, false);
    assert!(assoc::other_has("xlsx", Column::Thumbnail), "off gives Office's back");
    // A start with nothing changed writes nothing (Office's handlers stay Office's).
    clear_settings();
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    assoc::sync();
    assert_eq!(assoc::sync(), 0);
}

/// K0114 C04: a handler the user put in place of Office's is kept by the migration.
#[cfg(windows)]
fn a_replaced_office_handler_is_kept_by_the_migration() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::settings_associations as assoc;
    let _clean = table_scenario("replaced");
    let office = "{11111111-2222-3333-4444-555555555555}";
    for ext in ["xlsx", "xlsm", "xltx"] {
        assoc::put_other_handler(ext, assoc::Kind::Thumbnail, office);
    }
    // The old page had put ours in place of Office's thumbnail for Excel.
    assoc::set_cell("xlsx", Column::Thumbnail, true);
    clear_settings();
    assert!(assoc::handler_is_ours("xlsx", Column::Thumbnail));
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    assert!(model::value("xlsx", Column::Thumbnail, &assoc::other_has), "kept on");
    assoc::sync();
    assert_eq!(assoc::sync(), 0);
    assert!(assoc::handler_is_ours("xlsx", Column::Thumbnail));
}

/// 2026-12-01: a distribution-profile build in a worktree (`target/dist/release/ibisOffice.exe`, which the agents start for their checks) is a distributed build by its flag, and it
/// pointed the user's file associations at the worktree's exe. A folder with `build` and `deps` in it is cargo's output: its exe does not register by itself; the folder of an unpacked
/// distribution (the exe, the DLLs) does. (The registry itself is not touched: the gate is looked at.)
#[cfg(windows)]
fn a_cargo_output_registers_nothing() {
    use crate::shell::settings_associations as assoc;
    let root = crate::shell::scenario::repo_root().join("target/scenario-user-data/k0114-cargo-output");
    let _ = std::fs::remove_dir_all(&root);
    let cargo = root.join("worktree/target/dist/release");
    let unpacked = root.join("ibisOffice-win");
    for dir in [cargo.join("build"), cargo.join("deps"), unpacked.clone()] {
        std::fs::create_dir_all(dir).unwrap();
    }
    assert!(assoc::is_cargo_output(&cargo.join("ibisOffice.exe")), "a profile folder of cargo");
    assert!(!assoc::is_cargo_output(&unpacked.join("ibisOffice.exe")), "an unpacked distribution");
    // `build` alone (a folder of that name next to an exe) is not enough: both are cargo's.
    std::fs::create_dir_all(root.join("only-build/build")).unwrap();
    assert!(!assoc::is_cargo_output(&root.join("only-build/ibisOffice.exe")));
    // The gate: a distribution from where cargo made it does not register by itself; an installed one does.
    assert!(!assoc::auto_registration_allowed(true && !assoc::is_cargo_output(&cargo.join("ibisOffice.exe")), true));
    assert!(assoc::auto_registration_allowed(true && !assoc::is_cargo_output(&unpacked.join("ibisOffice.exe")), true));
    // The running scenario binary is cargo's output and a development build: neither registers.
    assert!(!assoc::installed_build());
    let _ = std::fs::remove_dir_all(&root);
}

/// K0114 (the commander's addition): the start registers by itself only in a distributed build and an ordinary start with a window. A development
/// build (this test's own) and the tools' starts (`--export`, `--timing`...) write nothing: the user's thumbnails and "Open with" must not point at a
/// worktree's exe and DLL.
#[cfg(windows)]
fn no_automatic_registration_outside_a_distributed_start() {
    use crate::shell::assoc_model as model;
    use crate::shell::settings_associations as assoc;
    let _clean = table_scenario("auto");
    assert!(assoc::auto_registration_allowed(true, true));
    assert!(!assoc::auto_registration_allowed(false, true), "a development build");
    assert!(!assoc::auto_registration_allowed(true, false), "a tool's start in a distributed build");
    assert!(!assoc::auto_registration_allowed(false, false));
    // This scenario binary is a development build: the automatic sync writes 0, in the branch too, whatever the start.
    assert!(!assoc::is_distributed_build(), "the scenarios run in a development build");
    assert!(model::migrate(&assoc::handler_is_ours, "0.9.0"));
    for ordinary in [true, false] {
        assert_eq!(assoc::auto_sync(ordinary), 0, "ordinary start {ordinary}");
    }
    assoc::start_sync(true);
    std::thread::sleep(std::time::Duration::from_millis(300));
    for id in model::ids() {
        for column in model::Column::ALL {
            assert!(!assoc::handler_is_ours(id, column), "{id} {column:?} was not registered by itself");
        }
    }
    // What a person presses on the page is written in any build, and so is the sync the page's code calls.
    assert!(assoc::sync() > 0);
}

/// K0114 A05: the table by the keyboard: a cell takes the focus (Tab reaches it), Space presses it (Enter is the dialog's own), Tab and Shift-Tab move along the cells, the
/// "すべて" cell is pressed the same way.
#[cfg(windows)]
fn table_by_keyboard() {
    use crate::shell::assoc_model::{self as model, Column};
    use crate::shell::scenario::button_probe as buttons;
    let _clean = table_scenario("keys");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_table(&mut s);
    let none: &dyn Fn(&str, Column) -> bool = &|_, _| false;
    // Where a Tab arriving at the table puts the focus: the first cell of the column header's "すべて" row.
    buttons::focus(&mut s, "settings-assoc-all-open");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-all-open"));
    s.key("space");
    assert_eq!(model::all_of(Column::Open, none), model::All::Off, "Space presses the focused すべて cell");
    s.key("space");
    assert_eq!(model::all_of(Column::Open, none), model::All::On, "and again");
    // Tab goes on along the cells: the next one is the thumbnail's すべて, then the preview's, then the first row's.
    s.key("tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-all-thumbnail"));
    s.key("tab");
    s.key("tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-open"), "the first row's first cell");
    s.key("space");
    assert!(!model::value("docx", Column::Open, none), "Space presses the cell in a row");
    s.key("tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-thumbnail"));
    s.key("space");
    assert!(!model::value("docx", Column::Thumbnail, none));
    s.key("shift-tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-open"), "Shift-Tab goes back");
    // The other cells were not touched.
    assert!(model::value("docx", Column::Preview, none) && model::value("odt", Column::Open, none));
    s.screenshot("associations-table-focus");
}
