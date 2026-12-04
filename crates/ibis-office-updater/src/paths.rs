// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where the update's files go.
//!
//! - macOS: unpacked in `~/Library/Caches/ibisOffice/Update/<version>/` (K0126: it was `jp.ne.ibis.office` before),
//!   log `~/Library/Logs/ibisOffice/updater.log`.
//! - Windows: `%LOCALAPPDATA%\ibisOffice\Update\<version>\`,
//!   log `%LOCALAPPDATA%\ibisOffice\Logs\updater.log`.
//! - Linux: `$XDG_CACHE_HOME/ibisOffice/Update/<version>/` (`~/.cache`),
//!   log `$XDG_STATE_HOME/ibisOffice/updater.log` (`~/.local/state`).
//!
//! `IBIS_UPDATE_DIR` puts both under one folder instead (`Update/`, `Logs/`),
//! for the tests, which must not touch the real ones.

use std::path::PathBuf;

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The folder the versions are unpacked into (one folder per version).
pub fn update_root() -> Option<PathBuf> {
    if let Some(dir) = env("IBIS_UPDATE_DIR") {
        return Some(dir.join("Update"));
    }
    update_root_for(OS, env)
}

/// What the operating system is (the folder is chosen by this).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

const OS: Os = if cfg!(target_os = "windows") {
    Os::Windows
} else if cfg!(target_os = "linux") {
    Os::Linux
} else {
    Os::Macos
};

/// [`update_root`] for `os` from the variables `var` give (K0126: on macOS the folder is under `Caches/ibisOffice`, like the temporary folder, not `jp.ne.ibis.office`).
pub fn update_root_for(os: Os, var: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    match os {
        Os::Windows => Some(var("LOCALAPPDATA")?.join("ibisOffice").join("Update")),
        Os::Linux => Some(var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?.join("ibisOffice").join("Update")),
        Os::Macos => Some(var("HOME")?.join("Library/Caches/ibisOffice/Update")),
    }
}

/// Where version `version` is unpacked.
pub fn update_dir(version: &str) -> Option<PathBuf> {
    Some(update_root()?.join(version))
}

/// `updater.log`.
pub fn log_file() -> Option<PathBuf> {
    if let Some(dir) = env("IBIS_UPDATE_DIR") {
        return Some(dir.join("Logs").join("updater.log"));
    }
    if cfg!(target_os = "windows") {
        Some(env("LOCALAPPDATA")?.join("ibisOffice").join("Logs").join("updater.log"))
    } else if cfg!(target_os = "linux") {
        Some(env("XDG_STATE_HOME").or_else(|| Some(env("HOME")?.join(".local/state")))?.join("ibisOffice").join("updater.log"))
    } else {
        Some(env("HOME")?.join("Library/Logs/ibisOffice/updater.log"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<PathBuf> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| PathBuf::from(v))
    }

    /// K0126 P5 P8: macOS keeps the update under `Caches/ibisOffice` (no `jp.ne.ibis.office`); Linux is as before.
    #[test]
    fn k0126_update_folder_by_system() {
        let join = |parts: &[&str]| parts.iter().fold(PathBuf::new(), |p, part| p.join(part));
        assert_eq!(update_root_for(Os::Macos, vars(&[("HOME", "/Users/a")])), Some(join(&["/Users/a", "Library", "Caches", "ibisOffice", "Update"])));
        assert!(!update_root_for(Os::Macos, vars(&[("HOME", "/Users/a")])).unwrap().to_string_lossy().contains("jp.ne.ibis.office"));
        assert_eq!(update_root_for(Os::Windows, vars(&[("LOCALAPPDATA", "C:/L")])), Some(join(&["C:/L", "ibisOffice", "Update"])));
        assert_eq!(update_root_for(Os::Linux, vars(&[("HOME", "/h")])), Some(join(&["/h", ".cache", "ibisOffice", "Update"])));
        assert_eq!(update_root_for(Os::Linux, vars(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/c")])), Some(join(&["/c", "ibisOffice", "Update"])));
        assert_eq!(update_root_for(Os::Windows, vars(&[])), None);
    }

    /// K0125 T45: the log's place: `IBIS_UPDATE_DIR` wins (`<dir>/Logs/updater.log`); else the system's own place (Windows `%LOCALAPPDATA%\ibisOffice\Logs`, Linux `$XDG_STATE_HOME` or `~/.local/state`,
    /// macOS `~/Library/Logs/ibisOffice`); and with none of their variables there is no place (the menu says so and makes nothing).
    #[test]
    fn k0125_t45_the_logs_place() {
        static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _turn = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let saved: Vec<(&str, Option<std::ffi::OsString>)> = ["IBIS_UPDATE_DIR", "LOCALAPPDATA", "XDG_STATE_HOME", "HOME"].iter().map(|k| (*k, std::env::var_os(k))).collect();
        // SAFETY: this test holds the lock on the variables it changes; the other tests of this crate read none of them.
        unsafe {
            std::env::set_var("IBIS_UPDATE_DIR", "/k0125/dir");
            assert_eq!(log_file(), Some(PathBuf::from("/k0125/dir").join("Logs").join("updater.log")));
            std::env::remove_var("IBIS_UPDATE_DIR");
            for k in ["LOCALAPPDATA", "XDG_STATE_HOME", "HOME"] {
                std::env::remove_var(k);
            }
            assert_eq!(log_file(), None, "no variable, no place");
            if cfg!(target_os = "windows") {
                std::env::set_var("LOCALAPPDATA", "/k0125/local");
                assert_eq!(log_file(), Some(PathBuf::from("/k0125/local").join("ibisOffice").join("Logs").join("updater.log")));
            } else if cfg!(target_os = "linux") {
                std::env::set_var("HOME", "/k0125/home");
                assert_eq!(log_file(), Some(PathBuf::from("/k0125/home/.local/state/ibisOffice/updater.log")));
                std::env::set_var("XDG_STATE_HOME", "/k0125/state");
                assert_eq!(log_file(), Some(PathBuf::from("/k0125/state/ibisOffice/updater.log")));
            } else {
                std::env::set_var("HOME", "/k0125/home");
                assert_eq!(log_file(), Some(PathBuf::from("/k0125/home/Library/Logs/ibisOffice/updater.log")));
            }
            for (k, v) in saved {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}
