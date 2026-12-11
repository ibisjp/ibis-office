// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Puts ibisOffice in the Explorer's "Open with" list of the files it opens, and gives them, once a user makes it their program for them, the icon of
//! their kind (K0048): the blue document, the green spreadsheet and the orange presentation icon (resources 2, 3 and 4 of the executable,
//! `icons/doc/`), not the app's own icon, through one program ID for each kind (`ibisOffice.Document`, ..., `ibisOffice.Viewer`). The kinds and
//! their extensions are those of `ibis_formats::document_types` (K0185), written by the shell's `settings_associations::add_open_with_all` (the same functions as 設定 > 拡張子の関連付け).
//!
//! The app is delivered as a folder (no installer), so it registers itself, for the user
//! only (`HKCU\Software\Classes`, no administrator needed), each time it starts from a
//! folder it is not yet registered for. It does not take the files over: only the
//! "Open with" list gets the entry, the default program stays as the user set it.

use std::os::windows::process::CommandExt;
use std::process::Command;

const KEY: &str = r"HKCU\Software\Classes\Applications\ibisOffice.exe";
/// The text tables Explorer offers ibisOffice for by the application's own key too (`SupportedTypes`, `OpenWithList`).
const EXTENSIONS: &[&str] = &[".csv", ".tsv"];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn reg(args: &[&str]) -> Option<String> {
    let out = Command::new("reg").args(args).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Registers this executable (in the background; a failure is ignored: the entry is a convenience).
pub fn register(ordinary_start: bool) {
    // Not from a development build, nor from a start that is a tool (`--timing`, `--read-only`...): it would point the user's "Open with" at that build's exe.
    if !crate::shell::settings_associations::auto_registration_allowed(crate::shell::settings_associations::installed_build(), ordinary_start) {
        return;
    }
    // 設定 > 拡張子の関連付け was used: it registers the extensions the user checked (and only those), not every kind at each start.
    if crate::shell::settings_associations::managed() {
        return;
    }
    // A check that drives the program points its registrations at a branch of the registry (`IBIS_SHELLEXT_TEST_BRANCH`): the user's own are left alone.
    #[cfg(windows)]
    if crate::shell::settings_associations::test_branch().is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let command = format!("\"{}\" \"%1\"", exe.display());
    std::thread::spawn(move || {
        // Each kind and extension of the one list (`ibis_formats::document_types`: the program IDs and the extensions, K0185), written where it is not there yet or not
        // what it should be, so a newer version in the same folder adds what an older one did not have (ibisOffice.Viewer, .hwp, .md ...). Other programs' entries stay.
        // Through the shell's `store()`, as 設定 > 拡張子の関連付け writes (the user's registry here: a test branch returned above; tests/registry_branch_rule.rs).
        let mut writes = crate::shell::settings_associations::add_open_with_all(&exe);
        let command_key = format!(r"{KEY}\shell\open\command");
        if !reg(&["query", &command_key, "/ve"]).is_some_and(|out| out.contains(&command)) {
            reg(&["add", &command_key, "/ve", "/d", &command, "/f"]);
            reg(&["add", KEY, "/v", "FriendlyAppName", "/d", "ibisOffice", "/f"]);
            for extension in EXTENSIONS {
                reg(&["add", &format!(r"{KEY}\SupportedTypes"), "/v", extension, "/d", "", "/f"]);
                reg(&["add", &format!(r"HKCU\Software\Classes\{extension}\OpenWithList\ibisOffice.exe"), "/f"]);
            }
            writes += 1;
        }
        if writes > 0 {
            crate::shell::settings_associations::notify();
        }
    });
}
