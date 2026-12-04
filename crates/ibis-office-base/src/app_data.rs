// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where the app keeps what is the user's (the recent files, AutoRecover, the backup and chart-template settings, ...):
//! the user's application data directory (`~/Library/Application Support` on macOS, `%APPDATA%` on Windows,
//! `$XDG_DATA_HOME` or `~/.local/share` elsewhere), and `ibisOffice` under it.
//!
//! The scenarios (built with the `scenarios` feature) never touch the user's own: they keep it all under
//! `target/scenario-user-data` (todo-fix #83: the user's recent-files list had the scenarios' test files in it).
//! `IBIS_DATA_DIR` puts it anywhere else.

use ibis_doc_model::app_temp::System;
use std::ffi::OsString;
use std::path::PathBuf;

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The AI send log's file name (`ibisOffice/` under the local data folder).
pub const SEND_LOG_FILE: &str = "ai-send-log.tsv";

/// The directory the scenarios keep the user's data in (instead of the user's own), if this is a scenario or test build.
pub(crate) fn scenario_dir() -> Option<PathBuf> {
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    {
        // The repository's root: this crate is crates/ibis-office-base.
        // Worked out once: it is asked hundreds of times a frame (every `touch_mode::now()` reads the settings) and the canonical path is a call to the file system (40 microseconds each,
        // 10 ms of a 14 ms frame of a scenario).
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        return Some(DIR.get_or_init(|| crate::plain_path::canonical(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).expect("the repository").join("target/scenario-user-data")).clone());
    }
    // Unreachable when the scenarios block above is compiled in too (it returns first).
    #[allow(unreachable_code)]
    #[cfg(any(test, feature = "test-user-data"))]
    {
        return Some(std::env::temp_dir().join("ibisOffice-test-user-data")); // temp-ok: the unit tests' own data folder
    }
    #[allow(unreachable_code)]
    None
}

/// The directory under which the app's own folder (`ibisOffice`) lies: where the user's data goes (the settings, the recent files).
pub fn base() -> Option<PathBuf> {
    if let Some(dir) = env("IBIS_DATA_DIR").or_else(scenario_dir) {
        return Some(dir);
    }
    base_for(System::current(), |name| std::env::var_os(name))
}

/// [`base`] for `system` from the environment `var` (a variable's value): the roaming data folder on Windows (`%APPDATA%`), `~/Library/Application Support`, `$XDG_DATA_HOME` or `~/.local/share`.
/// None for the systems that have none (iOS and Android keep the data where the app puts it).
pub fn base_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let get = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    match system {
        System::Macos => get("HOME").map(|home| home.join("Library/Application Support")),
        System::Windows => get("APPDATA"),
        System::Linux => get("XDG_DATA_HOME").or_else(|| get("HOME").map(|home| home.join(".local/share"))),
        System::Sandboxed => get("XDG_DATA_HOME").or_else(|| get("HOME").map(|home| home.join(".local/share"))),
    }
}

/// Where what stays on this machine goes (K0126): `%LOCALAPPDATA%` on Windows (the downloaded fonts, AutoRecover, the AI send log: big or only for this PC, not for the roaming profile),
/// the same as [`base`] elsewhere. The overrides (`IBIS_DATA_DIR`, the scenarios' folder) hold both.
pub fn local_base() -> Option<PathBuf> {
    if let Some(dir) = env("IBIS_DATA_DIR").or_else(scenario_dir) {
        return Some(dir);
    }
    local_base_for(System::current(), |name| std::env::var_os(name))
}

/// [`local_base`] for `system` from `var`. Without `LOCALAPPDATA` (Windows) the roaming folder holds them, as before K0126 (no panic, nothing lost).
pub fn local_base_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if system == System::Windows
        && let Some(local) = var("LOCALAPPDATA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(local));
    }
    base_for(system, var)
}

/// Where the fonts downloaded by セットアップ (`ibis_office_shell::font_setup`) are kept: `ibisOffice/fonts` under [`base`], one
/// folder for each font (`fonts/<id>/<font file>`, with its licence file beside it). Not the operating system's font folder: the
/// fonts are the app's own (they are removed with the app's data, need no administrator and are not offered to other apps).
#[cfg(not(target_family = "wasm"))]
pub fn fonts_dir() -> Option<PathBuf> {
    Some(local_base()?.join("ibisOffice").join("fonts"))
}

/// Where the fonts were before K0126 (the roaming data folder) when that is another folder than [`fonts_dir`]: the versions before kept them there. `migrate_legacy` moves them.
#[cfg(not(target_family = "wasm"))]
pub fn legacy_fonts_dir() -> Option<PathBuf> {
    let old = base()?.join("ibisOffice").join("fonts");
    (Some(&old) != fonts_dir().as_ref()).then_some(old)
}

/// The font files in [`fonts_dir`] (`.ttf`, `.otf`, `.ttc` in the folder of each font), sorted, and those of [`legacy_fonts_dir`] that are not in it yet (the migration is not done or could not
/// finish: the fonts stay in use). The app gives them to its text system at start, so they are fonts of the app (a document that names one draws with it).
#[cfg(not(target_family = "wasm"))]
pub fn downloaded_font_files() -> Vec<PathBuf> {
    let mut files = font_files_in(fonts_dir().as_deref());
    if let (Some(old), Some(new)) = (legacy_fonts_dir(), fonts_dir()) {
        for file in font_files_in(Some(&old)) {
            if file.strip_prefix(&old).is_ok_and(|relative| !new.join(relative).exists()) {
                files.push(file);
            }
        }
    }
    files.sort();
    files
}

#[cfg(not(target_family = "wasm"))]
fn font_files_in(root: Option<&std::path::Path>) -> Vec<PathBuf> {
    let Some(root) = root else { return Vec::new() };
    let Ok(folders) = std::fs::read_dir(root) else { return Vec::new() };
    let mut files = Vec::new();
    for folder in folders.flatten() {
        let Ok(inside) = std::fs::read_dir(folder.path()) else { continue };
        for file in inside.flatten() {
            let path = file.path();
            let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc")) {
                files.push(path);
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(*v))
    }

    /// K0126 P1 P2 P3 P4: on Windows the fonts, AutoRecover and the AI log are under `%LOCALAPPDATA%`, the settings and the recent files stay under `%APPDATA%`; without `LOCALAPPDATA` everything
    /// is where it was (no panic).
    #[test]
    fn k0126_windows_local_and_roaming() {
        let vars = [("APPDATA", "C:/Users/a/AppData/Roaming"), ("LOCALAPPDATA", "C:/Users/a/AppData/Local")];
        assert_eq!(base_for(System::Windows, env_of(&vars)), Some(PathBuf::from("C:/Users/a/AppData/Roaming")));
        assert_eq!(local_base_for(System::Windows, env_of(&vars)), Some(PathBuf::from("C:/Users/a/AppData/Local")));
        assert_eq!(local_base_for(System::Windows, env_of(&[("APPDATA", "C:/R")])), Some(PathBuf::from("C:/R")), "without LOCALAPPDATA");
        assert_eq!(local_base_for(System::Windows, env_of(&[("LOCALAPPDATA", "")])), None);
    }

    /// K0126 P8 R12: macOS and Linux keep the one data folder (the local one is the same), as before.
    #[test]
    fn k0126_macos_and_linux_data_folders_are_unchanged() {
        let mac = [("HOME", "/Users/a")];
        assert_eq!(base_for(System::Macos, env_of(&mac)), Some(PathBuf::from("/Users/a/Library/Application Support")));
        assert_eq!(local_base_for(System::Macos, env_of(&mac)), base_for(System::Macos, env_of(&mac)));
        let linux = [("HOME", "/home/a")];
        assert_eq!(base_for(System::Linux, env_of(&linux)), Some(PathBuf::from("/home/a/.local/share")));
        assert_eq!(base_for(System::Linux, env_of(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/x")])), Some(PathBuf::from("/x")));
        assert_eq!(local_base_for(System::Linux, env_of(&linux)), base_for(System::Linux, env_of(&linux)));
    }
}
