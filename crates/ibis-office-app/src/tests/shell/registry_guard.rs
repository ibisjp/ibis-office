// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114 G01: the gatekeeper of the user's registry. The scenarios that write file associations point their registrations at a branch of
//! their own (`IBIS_SHELLEXT_TEST_BRANCH`, `settings_associations::use_test_branch`); this reads the keys that belong to the user (the
//! extensions' `ShellEx` and `OpenWithProgids`, ibisOffice's program IDs, `Applications\ibisOffice.exe`, the two class ids, the backup and
//! the app's own key) before the first scenario and after the last, and fails when they differ. It only reads (`reg query`).
//!
//! The snapshot taken first is kept in a file under `target/scenario-user-data`, so that the check also holds when the scenarios run in
//! chunks (one process each): the first chunk writes it, the last compares.
use super::Scenario;

pub(crate) fn first() -> Vec<(&'static str, fn())> {
    #[cfg(windows)]
    return vec![("shell::k0114_registry_guard_before_the_scenarios", before)];
    #[cfg(not(windows))]
    return vec![];
}

pub(crate) fn last() -> Vec<(&'static str, fn())> {
    #[cfg(windows)]
    return vec![("shell::k0114_registry_guard_after_the_scenarios_the_users_keys_are_as_before", after)];
    #[cfg(not(windows))]
    return vec![];
}

#[cfg(windows)]
fn file() -> std::path::PathBuf {
    crate::shell::scenario::repo_root().join("target/scenario-user-data/k0114-registry-before.txt")
}

#[cfg(windows)]
fn before() {
    let snapshot = users_keys();
    let path = file();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &snapshot).expect("the snapshot is written");
    assert!(snapshot.contains("HKCU\\Software\\Classes\\.docx"), "the snapshot names the keys it reads");
}

#[cfg(windows)]
fn after() {
    let Ok(was) = std::fs::read_to_string(file()) else {
        panic!("no snapshot from before the scenarios (the run did not start with the first scenario)");
    };
    let now = users_keys();
    if was != now {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
        let removed: Vec<&&str> = a.iter().filter(|l| !b.contains(l)).take(20).collect();
        let added: Vec<&&str> = b.iter().filter(|l| !a.contains(l)).take(20).collect();
        panic!("the scenarios changed the user's registry.\nonly before: {removed:#?}\nonly now: {added:#?}");
    }
    let _ = std::fs::remove_file(file());
}

/// The text of every key the user's associations live in (read-only; `reg query /s`).
#[cfg(windows)]
pub(crate) fn users_keys() -> String {
    // The class ids of the shell extension (`ibis-office-shellext`'s `THUMBNAIL_CLSID` and `PREVIEW_CLSID`).
    const THUMBNAIL_CLSID: &str = "{5E3E8B8C-6D6F-4C06-9B7A-2A8E1B1D7A01}";
    const PREVIEW_CLSID: &str = "{5E3E8B8C-6D6F-4C06-9B7A-2A8E1B1D7A02}";
    use std::os::windows::process::CommandExt;
    let mut paths: Vec<String> = Vec::new();
    let mut extensions: Vec<String> = crate::shell::settings_associations::FORMATS.iter().flat_map(|(_, e)| e.iter().map(|x| format!(".{x}"))).collect();
    for more in [".dotm", ".doc", ".dot", ".ott", ".xltm", ".xls", ".xlt", ".ots", ".ppsm", ".ppt", ".pps", ".pot", ".potm", ".otp", ".tsv"] {
        extensions.push(more.to_string());
    }
    extensions.sort();
    extensions.dedup();
    for e in &extensions {
        paths.push(format!("HKCU\\Software\\Classes\\{e}"));
    }
    for id in ["ibisOffice.Document", "ibisOffice.Spreadsheet", "ibisOffice.Presentation", "ibisOffice.Viewer"] {
        paths.push(format!("HKCU\\Software\\Classes\\{id}"));
    }
    paths.push("HKCU\\Software\\Classes\\Applications\\ibisOffice.exe".to_string());
    for clsid in [THUMBNAIL_CLSID, PREVIEW_CLSID] {
        paths.push(format!("HKCU\\Software\\Classes\\CLSID\\{clsid}"));
    }
    paths.push("HKCU\\Software\\ibisOffice\\ShellExtBackup".to_string());
    paths.push("HKCU\\Software\\ibisOffice\\ShellExt".to_string());
    paths.push("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\PreviewHandlers".to_string());
    let mut text = String::new();
    for path in paths {
        let out = std::process::Command::new("reg").args(["query", &path, "/s"]).creation_flags(0x0800_0000).output();
        text.push_str(&format!("== {path}\n"));
        match out {
            Ok(o) if o.status.success() => text.push_str(&String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")),
            _ => text.push_str("(none)\n"),
        }
    }
    text
}

#[allow(dead_code)]
fn _unused(_: &mut Scenario) {}
