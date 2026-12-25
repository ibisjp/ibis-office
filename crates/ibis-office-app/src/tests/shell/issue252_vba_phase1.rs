// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GPUI scenarios for GitHub issue #252 Phase 1 (`tasks/doc/test-design/issue-252-vba.md`:
//! T01, T02, T03, T36).

use std::path::{Path, PathBuf};

use crate::shell::scenario::Scenario;
use ibis_office_xlsx::vba_loader::{
    self, VbaLoadError, VbaLoaderSlot, VbaPlatform, resolve_library_path_for,
};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue252_t01_dll_not_loaded_on_startup_or_plain_files",
            t01_dll_not_loaded_on_startup_or_plain_files,
        ),
        (
            "shell::issue252_t02_dll_loads_on_demand_only_on_explicit_vba_trigger",
            t02_dll_loads_on_demand_only_on_explicit_vba_trigger,
        ),
        (
            "shell::issue252_t03_missing_dll_graceful_degradation",
            t03_missing_dll_graceful_degradation,
        ),
        (
            "shell::issue252_t36_wasm_and_mobile_boundary",
            t36_wasm_and_mobile_boundary,
        ),
    ]
}

fn find_built_vba_dll() -> Option<PathBuf> {
    Some(crate::scenario_list::vba_dll::path())
}

/// T01 (R01): Opening DOCX, PPTX, PDF, and plain XLSX (with edit + save) must never load
/// `ibis_vba` into the loader or into the OS process module table.
fn t01_dll_not_loaded_on_startup_or_plain_files() {
    assert!(
        !vba_loader::is_loaded() && !vba_loader::os_module_loaded(),
        "T01: ibis_vba must not be loaded before opening documents"
    );

    let files = [
        "test/editing/docx-report.docx",
        "test/benchmark/earnings-presentation.pptx",
        "test/editing/mac-office-shape.pdf",
        "test/coverage/xlsx.csv",
        "test/editing/xlsx-sales.xlsx",
    ];
    for file in files {
        let mut s = Scenario::open(file);
        s.settle();
        assert!(
            !vba_loader::is_loaded() && !vba_loader::os_module_loaded(),
            "T01: opening {file} must not load ibis_vba"
        );
        if file.ends_with(".xlsx") {
            let out = s.dir().join("t01-plain-saved.xlsx");
            s.update(|e, w, _| {
                e.save_to(out.clone(), w)
                    .expect("save plain xlsx without loading VBA DLL");
            });
            assert!(out.is_file(), "T01: saved plain xlsx exists");
            assert!(
                !vba_loader::is_loaded() && !vba_loader::os_module_loaded(),
                "T01: saving plain xlsx must not load ibis_vba"
            );
        }
    }
}

/// T02 (R02): Opening `.xlsm` (default macros disabled) keeps `ibis_vba` unloaded; an explicit
/// VBA trigger loads it once via `OnceLock` and reuses the cached handle on a second call.
fn t02_dll_loads_on_demand_only_on_explicit_vba_trigger() {
    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();

    let slot = VbaLoaderSlot::new();
    assert!(
        !slot.is_loaded() && !vba_loader::is_loaded() && !vba_loader::os_module_loaded(),
        "T02: opening .xlsm with default disabled macros must NOT load ibis_vba"
    );

    let dll = find_built_vba_dll()
        .expect("T02: built ibis_vba library required (`cargo build --release -p ibis-vba-runtime`)");

    // Explicit trigger loads the DLL on demand.
    let first = slot
        .load_or_get(|| Ok(dll.clone()))
        .expect("T02: explicit VBA trigger loads ibis_vba");
    assert!(slot.is_loaded(), "T02: slot reports loaded after explicit trigger");
    assert!(
        vba_loader::os_module_loaded(),
        "T02: OS module table contains ibis_vba after explicit trigger"
    );

    // Second call reuses the exact same `OnceLock` instance without reloading.
    let second = slot
        .load_or_get(|| panic!("OnceLock must not invoke path resolver a second time"))
        .expect("T02: second load_or_get returns cached runtime");
    assert!(
        std::ptr::eq(first, second),
        "T02: second trigger must reuse the cached VbaRuntime"
    );

    let mut session = first.new_session().expect("create session");
    assert_eq!(session.eval_expr("2 + 3").expect("eval via loaded DLL"), "5");

    // Dropping the isolated slot unloads the DLL cleanly so subsequent scenarios stay clean.
    drop(session);
    drop(slot);
}

/// T03 (R04): When the VBA DLL is missing, plain `.xlsx` and `.xlsm` open and save without crash;
/// an explicit VBA trigger shows the localized 20-language alert instead of panicking.
fn t03_missing_dll_graceful_degradation() {
    // Plain .xlsx opens and saves cleanly.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        let out = s.dir().join("t03-plain.xlsx");
        s.update(|e, w, _| {
            e.save_to(out.clone(), w).expect("save plain xlsx");
        });
        assert!(out.is_file());
    }

    // .xlsm opens, saves preserving macros, and shows a localized alert on missing-DLL trigger.
    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();
    let out = s.dir().join("t03-macro.xlsm");
    s.update(|e, w, _| {
        e.save_to(out.clone(), w).expect("save xlsm without DLL");
    });
    assert!(out.is_file());
    let saved = std::fs::read(&out).expect("read saved xlsm");
    assert!(
        saved.windows(b"vbaProject.bin".len()).any(|w| w == b"vbaProject.bin"),
        "T03: saving .xlsm without VBA DLL must preserve vbaProject.bin"
    );

    let missing = s.dir().join("definitely_missing_ibis_vba.dll");
    let err = s.update(|e, _, cx| {
        vba_loader::load_for_editor_or_alert(e, Some(&missing), cx).err()
    });
    assert!(
        matches!(err, Some(VbaLoadError::Missing { .. })),
        "T03: missing DLL must return VbaLoadError::Missing, got {err:?}"
    );
    s.settle();

    let alert = s.with(|e, _| e.alert.clone());
    let (title, body) = alert.expect("T03: missing DLL trigger must display an alert dialog");
    assert!(
        !title.is_empty() && !title.contains("xlsx.vba."),
        "T03: alert title must be localized, got `{title}`"
    );
    assert!(
        !body.is_empty() && !body.contains("xlsx.vba."),
        "T03: alert body must be localized, got `{body}`"
    );
}

/// T36 (R19): Unsupported platforms (Web/iOS/Android) cleanly report `UnsupportedPlatform`, produce
/// localized non-key alert text, and open/save `.xlsm` without crashing or loading any DLL.
fn t36_wasm_and_mobile_boundary() {
    let err = resolve_library_path_for(
        VbaPlatform::Unsupported,
        Path::new("/app"),
        Some("/override.so"),
        false,
    )
    .expect_err("T36: UnsupportedPlatform must never resolve a DLL path");
    assert_eq!(err, VbaLoadError::UnsupportedPlatform);

    let (title, body) = vba_loader::alert_for_load_error(&err);
    assert!(!title.is_empty() && !title.contains("xlsx.vba."));
    assert!(!body.is_empty() && !body.contains("xlsx.vba."));

    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();
    let out = s.dir().join("t36-preserved.xlsm");
    s.update(|e, w, _| {
        e.save_to(out.clone(), w).expect("preserve xlsm");
    });
    assert!(out.is_file());
    let saved = std::fs::read(&out).expect("read saved xlsm");
    assert!(
        saved.windows(b"vbaProject.bin".len()).any(|w| w == b"vbaProject.bin"),
        "T36: saving .xlsm must preserve vbaProject.bin"
    );
    assert!(!vba_loader::is_loaded());
}
