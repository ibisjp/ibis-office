// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where the app keeps what is the user's (the recent files, AutoRecover, the backup and chart-template settings, ...):
//! the user's application data directory (`~/Library/Application Support` on macOS, `%APPDATA%` on Windows,
//! `$XDG_DATA_HOME` or `~/.local/share` elsewhere), and `ibisOffice` under it.
//!
//! The scenarios (built with the `scenarios` feature) never touch the user's own: they keep it all under
//! `target/scenario-user-data/run-<process id>`, a folder of each process (`scenario_folder`; todo-fix #83: the user's recent-files list had the scenarios' test files in it).
//! `IBIS_DATA_DIR` puts it anywhere else.

use ibis_doc_model::app_temp::System;
use std::ffi::OsString;
use std::path::PathBuf;

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The AI send log's file name (`ibisOffice/` under the local data folder).
pub const SEND_LOG_FILE: &str = "ai-send-log.tsv";

/// This is a scenario or test build (its user data is not the user's own): K0146 Z7 (the app does not read the real vault in a test).
pub fn is_test_build() -> bool {
    scenario_dir().is_some()
}

/// The directory the scenarios keep the user's data in (instead of the user's own), if this is a scenario or test build.
pub(crate) fn scenario_dir() -> Option<PathBuf> {
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    {
        // Worked out once: it is asked hundreds of times a frame (every `touch_mode::now()` reads the settings) and the canonical path is a call to the file system (40 microseconds each,
        // 10 ms of a 14 ms frame of a scenario).
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        return Some(DIR.get_or_init(|| run_folder().lock().unwrap_or_else(|e| e.into_inner()).dir().to_path_buf()).clone());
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

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
fn run_folder() -> &'static std::sync::Mutex<crate::scenario_folder::RunFolder> {
    static FOLDER: std::sync::OnceLock<std::sync::Mutex<crate::scenario_folder::RunFolder>> = std::sync::OnceLock::new();
    FOLDER.get_or_init(|| {
        // The repository's root: this crate is crates/ibis-office-base.
        let root = crate::plain_path::canonical(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).expect("the repository");
        std::sync::Mutex::new(crate::scenario_folder::RunFolder::take(&root.join("target/scenario-user-data"), std::process::id()).expect("a folder for this run's user data"))
    })
}

/// The folder of this run given to the programs a scenario starts (`--export` and the like), as `IBIS_DATA_DIR` and `IBIS_SETTINGS_DIR`: each only where the variable has no value (one given from
/// outside is used as it is). Asked at the start of a run and before each scenario (one that sets the variable takes it away at its end).
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub fn share_scenario_folder() {
    let Some(dir) = scenario_dir() else { return };
    for name in ["IBIS_DATA_DIR", "IBIS_SETTINGS_DIR"] {
        if env(name).is_none() {
            // SAFETY: between the scenarios, on the thread that runs them.
            unsafe { std::env::set_var(name, &dir) };
        }
    }
}

/// The end of a run of the scenarios: its own folder is taken away (never one given by the variables).
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub fn end_scenario_folder() {
    run_folder().lock().unwrap_or_else(|e| e.into_inner()).remove();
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
        System::Ios | System::Android => get("XDG_DATA_HOME").or_else(|| get("HOME").map(|home| home.join(".local/share"))),
    }
}

/// K0182: the folder that holds the settings file and the recent-files list on iOS and Android, **with no `ibisOffice` folder in between** (the app's own area holds nothing else of another
/// program's): Android `<files>/config` (`XDG_CONFIG_HOME`, which `IbisActivity` sets to it; `HOME` is `files`), iOS `<container>/Library/Application Support`. `None` on the other systems.
/// The only place that decides it: `settings.rs` and [`recent_files_path_for`] take it from here. Nothing is moved from the old places (`<files>/config/ibisOffice`,
/// `<files>/data/ibisOffice`, `~/.config/ibisOffice`, `~/.local/share/ibisOffice`): the app does not read, copy or delete them (K0182 R2).
pub fn sandboxed_files_dir_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let get = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    match system {
        System::Android => get("XDG_CONFIG_HOME").or_else(|| get("HOME").map(|home| home.join("config"))),
        System::Ios => get("HOME").map(|home| home.join("Library/Application Support")),
        System::Macos | System::Windows | System::Linux => None,
    }
}

/// The file of the recent files for `system` from `var`: in the sandboxed folder on iOS and Android, else `ibisOffice/recent-files.txt` under [`base_for`] (as before K0182).
pub fn recent_files_path_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(dir) = sandboxed_files_dir_for(system, &var) {
        return Some(dir.join("recent-files.txt"));
    }
    Some(base_for(system, var)?.join("ibisOffice").join("recent-files.txt"))
}

/// [`recent_files_path_for`] where the app runs (the scenarios' folder and `IBIS_DATA_DIR` still decide first, as for all the user's data).
pub fn recent_files_path() -> Option<PathBuf> {
    if let Some(dir) = env("IBIS_DATA_DIR").or_else(scenario_dir) {
        return Some(dir.join("ibisOffice").join("recent-files.txt"));
    }
    recent_files_path_for(System::current(), |name| std::env::var_os(name))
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

/// Where the resources other than fonts that セットアップ downloads are kept (GitHub issue #257: the full edition of the variant dictionary): `ibisOffice/resources`
/// under [`local_base`], beside [`fonts_dir`], one folder for each (`resources/<id>/<file>`, with its licence and notice files beside it). Decided by the user
/// (2026-12-18): this PC's own, as the fonts are (not the roaming folder), removed with the app's data.
#[cfg(not(target_family = "wasm"))]
pub fn resources_dir() -> Option<PathBuf> {
    Some(local_base()?.join("ibisOffice").join("resources"))
}

/// [`resources_dir`] for `system` from `var` (the tests of each system).
pub fn resources_dir_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(local_base_for(system, var)?.join("ibisOffice").join("resources"))
}

/// The name of the variant dictionary's file in its folder of [`resources_dir`] (as the dictionary's site names it).
pub const VARIANT_DICTIONARY_FILE: &str = "variant-clusters.zst";

/// The bytes of the full edition of the variant dictionary that セットアップ downloaded (`resources/<id>/variant-clusters.zst`, the first folder by name that
/// has one), for `ibis_doc_model::variant_clusters::set_installed_source`; `None` when none was downloaded.
#[cfg(not(target_family = "wasm"))]
pub fn installed_variant_dictionary() -> Option<Vec<u8>> {
    let root = resources_dir()?;
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&root).ok()?.flatten().map(|f| f.path()).filter(|p| p.join(VARIANT_DICTIONARY_FILE).is_file()).collect();
    folders.sort();
    let path = folders.first()?.join(VARIANT_DICTIONARY_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => {
            log::info!("variant dictionary: {}", path.display());
            Some(bytes)
        }
        Err(e) => {
            log::warn!("variant dictionary {}: {e}", path.display());
            None
        }
    }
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

/// One downloaded font or resource (dictionary) discovered on disk, with the licence/notice files beside it (#257).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadedItemLicenses {
    pub id: String,
    pub files: Vec<(String, PathBuf)>,
}

/// Discover every finished downloaded font (`fonts/<id>/` and unmigrated `legacy_fonts_dir/<id>/`, R17) and variant
/// dictionary (`resources/<id>/`) on disk, along with all licence/notice files beside each one (#257 R1–R10, R17).
/// Folders with only `.part` files or without a completed font / dictionary payload are excluded (R8).
/// A completed item whose licence file was removed is still returned with an empty `files` list (R9).
#[cfg(not(target_family = "wasm"))]
pub fn downloaded_item_licenses() -> Vec<DownloadedItemLicenses> {
    downloaded_item_licenses_in(fonts_dir().as_deref(), legacy_fonts_dir().as_deref(), resources_dir().as_deref())
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn downloaded_item_licenses_in(
    fonts: Option<&std::path::Path>,
    legacy_fonts: Option<&std::path::Path>,
    resources: Option<&std::path::Path>,
) -> Vec<DownloadedItemLicenses> {
    let mut font_items = Vec::new();
    let mut seen_font_ids = std::collections::BTreeSet::new();
    for root in [fonts, legacy_fonts].into_iter().flatten() {
        let Ok(entries) = std::fs::read_dir(root) else { continue };
        let mut folders: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                p.is_dir().then(|| (e.file_name().to_string_lossy().into_owned(), p))
            })
            .collect();
        folders.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, dir) in folders {
            if seen_font_ids.contains(&id) {
                continue;
            }
            let Ok(inside) = std::fs::read_dir(&dir) else { continue };
            let mut has_font = false;
            let mut files = Vec::new();
            for entry in inside.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || name.ends_with(".part") {
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
                if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc")) {
                    has_font = true;
                } else if !matches!(ext.as_deref(), Some("woff" | "woff2")) {
                    files.push((name, path));
                }
            }
            if has_font {
                files.sort_by(|a, b| a.0.cmp(&b.0));
                seen_font_ids.insert(id.clone());
                font_items.push(DownloadedItemLicenses { id, files });
            }
        }
    }
    font_items.sort_by(|a, b| a.id.cmp(&b.id));

    let mut dict_items = Vec::new();
    if let Some(root) = resources
        && let Ok(entries) = std::fs::read_dir(root)
    {
        let mut folders: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                p.is_dir().then(|| (e.file_name().to_string_lossy().into_owned(), p))
            })
            .collect();
        folders.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, dir) in folders {
            if !dir.join(VARIANT_DICTIONARY_FILE).is_file() {
                continue;
            }
            let Ok(inside) = std::fs::read_dir(&dir) else { continue };
            let mut files = Vec::new();
            for entry in inside.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || name.ends_with(".part") || name == VARIANT_DICTIONARY_FILE {
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
                if ext.as_deref() == Some("zst") {
                    continue;
                }
                files.push((name, path));
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));
            dict_items.push(DownloadedItemLicenses { id, files });
        }
    }
    font_items.extend(dict_items);
    font_items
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

    /// GitHub issue #257 T08: the resources セットアップ downloads are beside the fonts, under the local data folder of each system (Windows `%LOCALAPPDATA%`, not the roaming one).
    #[test]
    fn issue257_dictionary_data_dir_follows_os_and_test_isolation_rules() {
        let win = [("APPDATA", "C:/Users/a/AppData/Roaming"), ("LOCALAPPDATA", "C:/Users/a/AppData/Local")];
        assert_eq!(resources_dir_for(System::Windows, env_of(&win)), Some(PathBuf::from("C:/Users/a/AppData/Local/ibisOffice/resources")));
        assert_eq!(resources_dir_for(System::Macos, env_of(&[("HOME", "/Users/a")])), Some(PathBuf::from("/Users/a/Library/Application Support/ibisOffice/resources")));
        assert_eq!(resources_dir_for(System::Linux, env_of(&[("HOME", "/home/a")])), Some(PathBuf::from("/home/a/.local/share/ibisOffice/resources")));
        assert_eq!(resources_dir_for(System::Linux, env_of(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/x")])), Some(PathBuf::from("/x/ibisOffice/resources")));
        assert!(resources_dir_for(System::Ios, env_of(&[("HOME", "/c")])).is_some(), "iOS has a place");
        assert_eq!(resources_dir_for(System::Windows, env_of(&[("LOCALAPPDATA", "")])), None, "no folder: none, no panic");
        // The process's own place is under the same folder as its fonts (the tests' `IBIS_DATA_DIR` and the scenarios' folder hold both).
        assert_eq!(resources_dir().map(|r| r.parent().map(PathBuf::from)), fonts_dir().map(|f| f.parent().map(PathBuf::from)));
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

    /// K0170 KM1 (H1): the phones have a place for the recent-files list. iOS has `HOME` (the app's container); Android has `HOME` (`files`, set by `IbisActivity`) and no `XDG_DATA_HOME`, so
    /// `base_for` has no answer there; K0182 decided where the settings and the list go (`<files>/config`, no `ibisOffice` folder), and the list's place is `Some` with only `HOME` set.
    #[test]
    fn km1_android_has_a_data_folder() {
        assert!(base_for(System::Ios, env_of(&[("HOME", "/var/mobile/Containers/Data/Application/A")])).is_some(), "iOS has HOME");
        let home = [("HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files")];
        assert_eq!(recent_files_path_for(System::Android, env_of(&home)), Some(PathBuf::from("/data/user/0/jp.ne.ibis.ibisOffice/files/config/recent-files.txt")), "Android keeps the list under files/config");
        assert!(recent_files_path_for(System::Ios, env_of(&[("HOME", "/c")])).is_some(), "iOS keeps it in its container");
    }

    /// K0182 P01, P02, P03: the recent-files list of each system (the desktop ones as before, pinned as strings; iOS and Android with no `ibisOffice` folder); nothing of the old places is read.
    #[test]
    fn k0182_p01_p02_the_recent_files_place_of_each_system() {
        let f = |system, pairs: &[(&str, &str)]| recent_files_path_for(system, env_of(pairs));
        assert_eq!(f(System::Macos, &[("HOME", "/Users/a")]), Some(PathBuf::from("/Users/a/Library/Application Support/ibisOffice/recent-files.txt")));
        assert_eq!(f(System::Windows, &[("APPDATA", "C:/R")]), Some(PathBuf::from("C:/R/ibisOffice/recent-files.txt")));
        assert_eq!(f(System::Linux, &[("HOME", "/home/a")]), Some(PathBuf::from("/home/a/.local/share/ibisOffice/recent-files.txt")));
        assert_eq!(f(System::Linux, &[("HOME", "/home/a"), ("XDG_DATA_HOME", "/x")]), Some(PathBuf::from("/x/ibisOffice/recent-files.txt")));
        let android = [("HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files"), ("XDG_CONFIG_HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files/config"), ("XDG_DATA_HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files/data")];
        assert_eq!(f(System::Android, &android), Some(PathBuf::from("/data/user/0/jp.ne.ibis.ibisOffice/files/config/recent-files.txt")));
        assert_eq!(f(System::Android, &[("HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files")]), Some(PathBuf::from("/data/user/0/jp.ne.ibis.ibisOffice/files/config/recent-files.txt")), "without XDG_CONFIG_HOME");
        assert_eq!(f(System::Ios, &[("HOME", "/var/mobile/Containers/Data/Application/X")]), Some(PathBuf::from("/var/mobile/Containers/Data/Application/X/Library/Application Support/recent-files.txt")));
        // P02: no `ibisOffice` folder between on the phones; the desktop keeps it.
        for system in [System::Android, System::Ios] {
            let path = f(system, &android).unwrap();
            assert!(!path.components().any(|c| c.as_os_str() == "ibisOffice"), "{path:?}");
        }
        // The settings file lies in the same folder as the list on the phones (and nowhere else by another rule).
        assert_eq!(sandboxed_files_dir_for(System::Android, env_of(&android)), f(System::Android, &android).map(|p| p.parent().unwrap().to_path_buf()));
        assert_eq!(sandboxed_files_dir_for(System::Linux, env_of(&android)), None);
    }

    /// K0182 P04: the two files' names are put together in one place each (`settings.rs`: the settings; `recent_files_path_for` here: the list): no other source builds their paths. (`shell/scenario.rs` only deletes the scenarios' own copy in their own data folder.)
    #[test]
    fn k0182_p04_the_places_are_decided_in_one_place() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        let mut stack = vec![crates];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = e.path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if p.is_dir() {
                    if name != "target" && name != "tests" {
                        stack.push(p);
                    }
                } else if name.ends_with(".rs") && !p.to_string_lossy().contains("/tests/") {
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    // Code before the file's own tests only; a line that comments or documents does not count.
                    let code: String = text.lines().take_while(|l| !l.starts_with("#[cfg(test)]")).filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
                    for file in ["\"recent-files.txt\"", "\"settings.txt\""] {
                        if code.contains(file) && !matches!((name.as_str(), file), ("app_data.rs", "\"recent-files.txt\"") | ("settings.rs", "\"settings.txt\"") | ("scenario.rs", "\"settings.txt\"")) {
                            found.push(format!("{} {file}", p.display()));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "the path is built elsewhere: {found:?}");
    }

    /// #257 R6, R8, R9, R17: desktop scanner reads `fonts_dir`, unmigrated `legacy_fonts_dir` (deduplicated by id),
    /// and `resources_dir` (dictionary), skips `.part`/empty folders, and keeps items whose licence file is missing.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn issue257_downloaded_item_licenses_local_legacy_and_resources() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-issue257-app-data");
        let _ = std::fs::remove_dir_all(&root);
        let local_fonts = root.join("local/fonts");
        let legacy_fonts = root.join("roaming/fonts");
        let resources = root.join("local/resources");
        // Local font with licence
        std::fs::create_dir_all(local_fonts.join("font-a")).unwrap();
        std::fs::write(local_fonts.join("font-a/font-a.ttf"), b"font").unwrap();
        std::fs::write(local_fonts.join("font-a/OFL.txt"), b"local ofl").unwrap();
        // Legacy font with same id (must be deduplicated in favour of local) and distinct legacy font
        std::fs::create_dir_all(legacy_fonts.join("font-a")).unwrap();
        std::fs::write(legacy_fonts.join("font-a/font-a.ttf"), b"old font").unwrap();
        std::fs::write(legacy_fonts.join("font-a/OLD.txt"), b"old").unwrap();
        std::fs::create_dir_all(legacy_fonts.join("font-legacy")).unwrap();
        std::fs::write(legacy_fonts.join("font-legacy/font-legacy.otf"), b"font").unwrap();
        std::fs::write(legacy_fonts.join("font-legacy/LICENSE"), b"ipa").unwrap();
        // Font without licence (R9: still listed with 0 files)
        std::fs::create_dir_all(local_fonts.join("font-nolic")).unwrap();
        std::fs::write(local_fonts.join("font-nolic/font-nolic.ttc"), b"font").unwrap();
        // Unfinished (.part only) and licence-only folder (R8: skipped)
        std::fs::create_dir_all(local_fonts.join("font-part")).unwrap();
        std::fs::write(local_fonts.join("font-part/font-part.ttf.part"), b"half").unwrap();
        std::fs::write(local_fonts.join("font-part/OFL.txt"), b"ofl").unwrap();
        std::fs::create_dir_all(local_fonts.join("font-empty")).unwrap();
        std::fs::write(local_fonts.join("font-empty/OFL.txt"), b"ofl").unwrap();
        // Dictionary with NOTICE.md + LICENSE-Mozc.txt (R6: .zst excluded)
        std::fs::create_dir_all(resources.join("dict-full")).unwrap();
        std::fs::write(resources.join("dict-full").join(VARIANT_DICTIONARY_FILE), b"zst").unwrap();
        std::fs::write(resources.join("dict-full/NOTICE.md"), b"notice").unwrap();
        std::fs::write(resources.join("dict-full/LICENSE-Mozc.txt"), b"mozc").unwrap();
        // Incomplete dictionary (R8: skipped)
        std::fs::create_dir_all(resources.join("dict-part")).unwrap();
        std::fs::write(resources.join("dict-part/variant-clusters.zst.part"), b"half").unwrap();
        std::fs::write(resources.join("dict-part/NOTICE.md"), b"notice").unwrap();

        let got = downloaded_item_licenses_in(Some(&local_fonts), Some(&legacy_fonts), Some(&resources));
        let summary: Vec<(String, Vec<String>)> = got.iter().map(|i| (i.id.clone(), i.files.iter().map(|(n, _)| n.clone()).collect())).collect();
        assert_eq!(
            summary,
            vec![
                ("font-a".into(), vec!["OFL.txt".into()]),
                ("font-legacy".into(), vec!["LICENSE".into()]),
                ("font-nolic".into(), vec![]),
                ("dict-full".into(), vec!["LICENSE-Mozc.txt".into(), "NOTICE.md".into()]),
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
