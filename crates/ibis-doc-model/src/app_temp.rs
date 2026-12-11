// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The folder the app keeps its temporary files in (GitHub issue #335): a folder of the app's own, not the system's shared temporary folder, where another user of the
//! machine can make a folder of the same name beforehand or put a link in its place.
//!
//! - Windows: `%LOCALAPPDATA%\ibisOffice\temp`
//! - macOS: `~/Library/Caches/ibisOffice/temp`
//! - Linux: `$XDG_CACHE_HOME/ibisOffice/temp` (`~/.cache/ibisOffice/temp` without it)
//! - iOS and Android: the system's temporary folder, which is inside the app's own sandbox there (no other app can reach it).
//!
//! A work folder is made in it with a name nobody can guess (`new_work_dir`), made new (it fails if the name is taken) and, on unix, for the owner alone.

use std::ffi::OsString;
use std::path::PathBuf;

/// The systems the folder is chosen for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    Windows,
    Macos,
    Linux,
    /// iOS: the app's sandbox (its own temporary folder, its container as HOME).
    Ios,
    /// Android: the app's sandbox (its own temporary folder; `HOME` is its `files` folder).
    Android,
}

impl System {
    /// The system this is built for.
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else if cfg!(target_os = "android") {
            Self::Android
        } else {
            Self::Linux
        }
    }
}

/// The folder for `system`, from the environment (`var`: a variable's value) and the system's temporary folder (`fallback`: where no folder of the app can be named: the variable
/// the system gives is not set).
pub fn folder_for(system: System, var: impl Fn(&str) -> Option<OsString>, fallback: PathBuf) -> PathBuf {
    let home_based = |relative: &[&str]| var("HOME").filter(|h| !h.is_empty()).map(|h| relative.iter().fold(PathBuf::from(h), |p, part| p.join(part)));
    let chosen = match system {
        System::Windows => var("LOCALAPPDATA").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("ibisOffice")),
        System::Macos => home_based(&["Library", "Caches", "ibisOffice"]),
        System::Linux => var("XDG_CACHE_HOME").filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("ibisOffice")).or_else(|| home_based(&[".cache", "ibisOffice"])),
        System::Ios | System::Android => None,
    };
    chosen.map_or(fallback, |base| base.join("temp"))
}

/// The folder of the app's temporary files where it is now, **not made**: `None` where it is not there (nothing has needed it yet) or where there is none of the app's own (the system's
/// temporary folder is not the app's). What only looks at the folder (the cleaning of it at the start) uses this, so that a start makes no empty folder; what needs a folder to put
/// files in (`app_temp_dir`, `new_work_dir`) makes it.
#[cfg(not(target_family = "wasm"))]
pub fn existing_app_temp_dir() -> Option<PathBuf> {
    existing_for(System::current(), |name| std::env::var_os(name), std::env::temp_dir()) // temp-ok: only compared, to tell the system's folder from the app's
}

/// [`existing_app_temp_dir`] for `system` from `var`.
pub fn existing_for(system: System, var: impl Fn(&str) -> Option<OsString>, fallback: PathBuf) -> Option<PathBuf> {
    let folder = folder_for(system, var, fallback.clone());
    (folder != fallback && folder.is_dir()).then_some(folder)
}

/// The folder of the app's temporary files, made if it is not there (the system's temporary folder when none can be made).
#[cfg(not(target_family = "wasm"))]
pub fn app_temp_dir() -> PathBuf {
    let fallback = std::env::temp_dir();
    let folder = folder_for(System::current(), |name| std::env::var_os(name), fallback.clone());
    if folder == fallback {
        return folder;
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(&folder) {
        Ok(()) => folder,
        Err(_) => fallback,
    }
}

#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
fn own_work_dirs_lock() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    static MADE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    MADE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The work folders this process made with `new_work_dir`: they are in use while it runs (the cleaning of the temporary folder leaves them).
#[cfg(not(target_family = "wasm"))]
pub fn own_work_dirs() -> Vec<PathBuf> {
    own_work_dirs_lock().clone()
}

/// A folder of its own for one piece of work, in `app_temp_dir`: `<prefix>-<64 random bits>`, made new (another name is tried if it is taken) and, on unix, for the owner alone.
#[cfg(not(target_family = "wasm"))]
pub fn new_work_dir(prefix: &str) -> std::io::Result<PathBuf> {
    use std::hash::{BuildHasher, Hasher};
    let base = app_temp_dir();
    let mut last = None;
    for _ in 0..32 {
        // `RandomState` is seeded by the system's random generator: 64 bits nobody else knows.
        let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
        let work = base.join(format!("{prefix}-{random:016x}"));
        #[cfg(unix)]
        let builder = {
            let mut builder = std::fs::DirBuilder::new();
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        #[cfg(not(unix))]
        let builder = std::fs::DirBuilder::new();
        match builder.create(&work) {
            Ok(()) => {
                own_work_dirs_lock().push(work.clone());
                return Ok(work);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no work folder could be made")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(*v))
    }

    #[test]
    fn each_system_has_its_own_folder_under_the_apps_name() {
        let fallback = PathBuf::from("/system-temp");
        let join = |parts: &[&str]| parts.iter().fold(PathBuf::new(), |p, part| p.join(part));
        assert_eq!(folder_for(System::Windows, env(&[("LOCALAPPDATA", "C:/Users/a/AppData/Local")]), fallback.clone()), join(&["C:/Users/a/AppData/Local", "ibisOffice", "temp"]));
        assert_eq!(folder_for(System::Macos, env(&[("HOME", "/Users/a")]), fallback.clone()), join(&["/Users/a", "Library", "Caches", "ibisOffice", "temp"]));
        assert_eq!(folder_for(System::Linux, env(&[("HOME", "/home/a")]), fallback.clone()), join(&["/home/a", ".cache", "ibisOffice", "temp"]));
        assert_eq!(folder_for(System::Linux, env(&[("HOME", "/home/a"), ("XDG_CACHE_HOME", "/cache")]), fallback.clone()), join(&["/cache", "ibisOffice", "temp"]), "XDG_CACHE_HOME first");
        assert_eq!(folder_for(System::Ios, env(&[("HOME", "/home/a")]), fallback.clone()), fallback, "the sandbox's own temporary folder");
        assert_eq!(folder_for(System::Windows, env(&[]), fallback.clone()), fallback, "no variable: the system's");
    }

    /// K0126: looking at the folder makes none: a start of the app (the cleaning of the folder 30 seconds after it) leaves no empty `ibisOffice/temp`; the folder is there once something needs it.
    #[test]
    fn looking_at_the_temporary_folder_makes_none() {
        let base = std::env::temp_dir().join(format!("ibisoffice-existing-test-{}", std::process::id())); // temp-ok: the test's own folder
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let home = base.to_string_lossy().to_string();
        let vars = [("HOME", home.as_str())];
        let fallback = PathBuf::from("/system-temp");
        let folder = folder_for(System::Linux, env(&vars), fallback.clone());
        assert_eq!(existing_for(System::Linux, env(&vars), fallback.clone()), None, "not made yet");
        assert!(!folder.exists() && !base.join(".cache").exists(), "looking made nothing");
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(existing_for(System::Linux, env(&vars), fallback.clone()), Some(folder), "there once made");
        assert_eq!(existing_for(System::Ios, env(&vars), fallback.clone()), None, "the system's folder is not the app's");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_work_folder_is_new_each_time_and_not_in_the_shared_temporary_folder() {
        let a = new_work_dir("ibisoffice-test").expect("made");
        let b = new_work_dir("ibisoffice-test").expect("made");
        assert_ne!(a, b, "the name is not the same twice");
        assert!(a.is_dir() && b.is_dir());
        if System::current() != System::Ios {
            assert_ne!(a.parent(), Some(std::env::temp_dir().as_path()), "under the app's own folder: {a:?}");
        }
        let _ = std::fs::remove_dir(&a);
        let _ = std::fs::remove_dir(&b);
    }
}
