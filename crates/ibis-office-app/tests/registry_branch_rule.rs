// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114 G02: the registrations are written through `settings_associations::store()` (the user's registry, or the branch
//! `IBIS_SHELLEXT_TEST_BRANCH` / `use_test_branch` names), never straight at the user's. A check that drives the program must never write
//! the user's file associations, so this reads the source, as `clock_rule.rs` does, and looks for the ways round the branch:
//! `Store::user()` outside `store()`, and the `register::register`/`unregister`/`status`/`unregister_classes` wrappers (they take the user's
//! store) called from outside the `ibis-office-shellext` crate.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "forks" && name != ".git" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn code_lines(path: &Path) -> Vec<(usize, String)> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")).map(|(i, l)| (i + 1, l.to_string())).collect()
}

fn files() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut out = Vec::new();
    rust_files(&root, &mut out);
    out
}

#[test]
fn the_users_store_is_taken_only_where_the_branch_is_looked_at_first() {
    let mut found = Vec::new();
    for path in files() {
        let name = path.to_string_lossy().replace('\\', "/");
        if name.ends_with("ibis-office-shellext/src/register.rs") || name.ends_with("tests/registry_branch_rule.rs") {
            continue;
        }
        for (n, line) in code_lines(&path) {
            if line.contains("Store::user()") {
                found.push(format!("{name}:{n}: {}", line.trim()));
            }
        }
    }
    // One place: `store()` in settings_associations.rs, which chooses the branch when a test names one.
    assert_eq!(found.len(), 1, "Store::user() outside register.rs: {found:#?}");
    assert!(found[0].contains("settings_associations.rs"), "{found:#?}");
    let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/settings_associations.rs")).unwrap();
    let at = text.find("None => Store::user()").expect("store()");
    let before = &text[at.saturating_sub(200)..at];
    assert!(before.contains("Some(name) => Store::test(&name)"), "store() looks at the test branch first");
}

#[test]
fn the_wrappers_that_take_the_users_store_are_not_called_from_the_app() {
    let mut found = Vec::new();
    for path in files() {
        let name = path.to_string_lossy().replace('\\', "/");
        if name.contains("ibis-office-shellext/") || name.ends_with("tests/registry_branch_rule.rs") {
            continue;
        }
        for (n, line) in code_lines(&path) {
            for call in ["register::register(", "register::unregister(", "register::status(", "register::unregister_classes(", "register::registered_exe("] {
                if line.contains(call) {
                    found.push(format!("{name}:{n}: {}", line.trim()));
                }
            }
        }
    }
    assert!(found.is_empty(), "calls that write or read the user's registry without the branch: {found:#?}");
}

#[test]
fn the_apps_own_registration_at_start_looks_at_the_branch_first() {
    // `open_with::register` writes with `reg add`: it leaves everything alone when a test names a branch.
    let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/open_with.rs")).unwrap();
    let start = text.find("pub fn register(").expect("register(");
    let body = &text[start..];
    let guard = body.find("test_branch().is_some()").expect("the guard on the test branch");
    let first_write = body.find("Command::new").or_else(|| body.find("reg(&[\"add\"")).expect("a write");
    assert!(guard < first_write, "the test-branch guard comes before the first write");
}

#[test]
fn the_automatic_registration_is_for_a_distributed_ordinary_start_only() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let open_with = std::fs::read_to_string(root.join("src/open_with.rs")).unwrap();
    let start = open_with.find("pub fn register(").expect("register(");
    let body = &open_with[start..];
    let gate = body.find("auto_registration_allowed").expect("the gate of a distributed, ordinary start");
    // The gate is given the installed build (a distribution not run from where cargo made it), not the build's flag alone (2026-12-01).
    assert!(body[gate..gate + 200].contains("installed_build()"), "open_with::register asks installed_build()");
    let first_write = body.find("Command::new").or_else(|| body.find("reg(&[\"add\"")).expect("a write");
    assert!(gate < first_write, "the gate comes before the first write");
    // The calls of the app pass what the start is, not a constant true.
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert!(lib.contains("start_sync(auto_register)") && lib.contains("open_with::register(live_link_wanted)"));
    // The one place that writes at start is `auto_sync`/`start_sync`, behind the same gate.
    let shell = std::fs::read_to_string(root.join("../ibis-office-shell/src/settings_associations.rs")).unwrap();
    let at = shell.find("pub fn auto_sync(").expect("auto_sync");
    assert!(shell[at..].find("auto_registration_allowed").unwrap() < shell[at..].find("windows_part::sync()").unwrap());
    let gate_at = at + shell[at..].find("auto_registration_allowed").unwrap();
    assert!(shell[gate_at..gate_at + 100].contains("installed_build()"), "auto_sync asks installed_build()");
    for caller in ["windows_part::sync()"] {
        let uses: Vec<_> = shell.match_indices(caller).collect();
        assert!(uses.len() <= 2, "sync() is called from auto_sync (and nowhere else in the page's code): {uses:?}");
    }
    // K0114 (2026-12-11): `-h` / `--help` / `-V` / `--version` exit before any association registration and are also excluded from `live_link_wanted`.
    let run_native = &lib[lib.find("pub fn run_native(").expect("run_native")..];
    let help_at = run_native.find("cli_help::answer(").expect("cli_help::answer");
    let open_with_at = run_native.find("open_with::register(").expect("open_with::register");
    let start_sync_at = run_native.find("start_sync(").expect("start_sync");
    assert!(help_at < open_with_at && help_at < start_sync_at, "cli_help::answer must precede association registration");
    assert!(run_native.contains("!cli_help::is_help_or_version("), "live_link_wanted must also exclude --help/--version");
}
