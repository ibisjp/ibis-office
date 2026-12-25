// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app's settings (ツール > 設定…): a few `key=value` lines kept in the
//! user's application data directory (`~/Library/Application
//! Support/ibisOffice/settings.txt` on macOS, `%APPDATA%\ibisOffice` on
//! Windows), beside the recent files; in the browser, its localStorage
//! (`ibisOffice.<key>`). `IBIS_SETTINGS_DIR` puts the file elsewhere (the
//! scenario tests). A missing file is no settings. One that cannot be read or
//! written just now is not: what was read and changed before holds, and is
//! written later (`kept_file`).

#[cfg(not(target_family = "wasm"))]
mod store {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use crate::kept_file;

    /// The file's path, its stamp (modified time and size) when read, and its entries. The stamp is looked at on every call
    /// (a stat, not a read) so that a change made from outside (another window, another process, an editor) is read again.
    type Stamp = Option<(std::time::SystemTime, u64)>;
    /// The path, the stamp, when the stamp was last looked at, and the entries.
    static CACHE: Mutex<Option<(PathBuf, Stamp, crate::clock::Instant, Vec<(String, String)>)>> = Mutex::new(None);
    /// A stat costs about 70 microseconds on Windows (more than the lookup), and the lookups come hundreds of times a frame; so the stamp is
    /// looked at again after this long. A change from outside shows within it; this process's own writes show at once (`refresh_stamp`).
    const RECHECK: std::time::Duration = std::time::Duration::from_millis(200);

    fn stamp(path: &Path) -> Stamp {
        let meta = std::fs::metadata(path).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    /// The settings folder of `system` from the environment `var`: the real place of the user's own settings, and where the seal of the AI keys lies beside them (K0127 E2, K0146 Z1). Pure: the tests
    /// give it any environment and any system. macOS `~/Library/Application Support/ibisOffice`, Windows `%APPDATA%\ibisOffice`, the others `$XDG_CONFIG_HOME` or `~/.config` (iOS and Android: the app's own home).
    pub(super) fn folder_for(system: ibis_doc_model::app_temp::System, var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
        use ibis_doc_model::app_temp::System;
        let get = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        // K0182: iOS and Android keep it in the app's own folder, with no `ibisOffice` folder (`app_data::sandboxed_files_dir_for`).
        if let Some(dir) = crate::app_data::sandboxed_files_dir_for(system, &var) {
            return Some(dir);
        }
        let base = match system {
            System::Macos => get("HOME").map(|home| home.join("Library/Application Support")),
            System::Windows => get("APPDATA"),
            System::Linux | System::Ios | System::Android => get("XDG_CONFIG_HOME").or_else(|| get("HOME").map(|home| home.join(".config"))),
        };
        Some(base?.join("ibisOffice"))
    }

    /// The user's real settings folder, from the real environment.
    pub(super) fn real_folder() -> Option<PathBuf> {
        folder_for(ibis_doc_model::app_temp::System::current(), |name| std::env::var_os(name))
    }

    /// A test run: the unit tests, the builds with `test-user-data` or `scenarios`, and whatever `scripts/guard-user-data.sh` wraps (`IBIS_UNDER_TEST`).
    fn under_test() -> bool {
        cfg!(test) || cfg!(feature = "test-user-data") || cfg!(feature = "scenarios") || std::env::var_os("IBIS_UNDER_TEST").is_some_and(|v| !v.is_empty())
    }

    /// K0146 Z2: a test run that is about to use the user's real settings folder stops (a panic), however it came there (`IBIS_SETTINGS_DIR` set to it, a forgotten variable).
    pub(super) fn checked(path: PathBuf, real: Option<PathBuf>, under_test: bool) -> PathBuf {
        if under_test && let Some(real) = real && path.starts_with(&real) {
            panic!("a test must not use the user's own settings folder ({}): set IBIS_SETTINGS_DIR to a temporary folder", real.display());
        }
        path
    }

    fn path() -> Option<PathBuf> {
        let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let path = if let Some(dir) = env("IBIS_SETTINGS_DIR") {
            dir.join("settings.txt")
        } else if let Some(dir) = crate::app_data::scenario_dir() {
            // The scenarios keep the settings apart from the user's own.
            dir.join("settings.txt")
        } else {
            real_folder()?.join("settings.txt")
        };
        let under_test = under_test();
        Some(checked(path, if under_test { real_folder() } else { None }, under_test))
    }

    /// The folder of the settings file (the other files that are the app's own, such as the seal of the AI keys, are put beside it).
    pub(super) fn directory() -> Option<PathBuf> {
        path()?.parent().map(Path::to_path_buf)
    }

    /// The entries of the file's lines (a value that could not be a line is coded: `kept_file::part`).
    fn parse(text: &str) -> Vec<(String, String)> {
        text.lines().filter_map(|line| line.split_once('=')).map(|(k, v)| (k.trim().to_string(), kept_file::whole(v.trim()))).collect()
    }

    /// The lines with the one of `key` set to `value` (`None`: taken away). The others stay, also those that are no settings (another version's, a person's notes).
    fn with_line(text: &str, key: &str, value: Option<&str>) -> Option<String> {
        let mut out = String::new();
        let mut line = value.map(|v| format!("{key}={}\n", kept_file::part(v, &[])));
        for old in text.lines() {
            if old.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
                out.push_str(&line.take().unwrap_or_default());
            } else {
                out.push_str(old);
                out.push('\n');
            }
        }
        out.push_str(&line.unwrap_or_default());
        (out != text).then_some(out)
    }

    fn with_entries<R>(path: &Path, force: bool, f: impl FnOnce(&mut Vec<(String, String)>) -> R) -> R {
        let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = !force && guard.as_ref().is_some_and(|(cached_path, _, checked, _)| cached_path == path && checked.elapsed() < RECHECK);
        if !fresh {
            let now = stamp(path);
            if guard.as_ref().is_none_or(|(cached_path, seen, _, _)| cached_path != path || *seen != now) {
                // What was read before stays when the file cannot be read just now; it is tried again after the recheck time. (The first reading has nothing to keep, so it waits.)
                let known = guard.take().filter(|(cached_path, ..)| cached_path == path);
                // (With something known, a drawing does not wait for the file.)
                let read = if known.is_some() { kept_file::read_text_at_once(path) } else { kept_file::read_text(path) };
                *guard = Some(match (read, known) {
                    (Ok(text), _) => (path.to_path_buf(), now, crate::clock::Instant::now(), parse(&text.unwrap_or_default())),
                    (Err(_), known) => {
                        let (seen, entries) = known.map_or((None, Vec::new()), |(_, seen, _, entries)| (seen, entries));
                        (path.to_path_buf(), seen, crate::clock::Instant::now(), entries)
                    }
                });
            } else if let Some((_, _, checked, _)) = guard.as_mut() {
                *checked = crate::clock::Instant::now();
            }
        }
        let (_, _, _, entries) = guard.as_mut().expect("settings cache initialized");
        f(entries)
    }

    pub(super) fn get(key: &str) -> Option<String> {
        let path = path()?;
        with_entries(&path, false, |entries| {
            entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
        })
    }

    /// Change the line of `key` by `f` (from the value the file has just now to the new one, `None`: no line; `kept_file::change`), with the cache's lock held until the cache has it. What could not be written holds
    /// in this process and is written later, when `f` is asked again.
    pub(super) fn update(key: &str, f: impl Fn(Option<String>) -> Option<String> + Send + Sync + 'static) {
        let Some(path) = path() else { return };
        let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let name = key.to_string();
        let _ = kept_file::change(&path, move |text| {
            let old = parse(text).into_iter().find(|(k, _)| *k == name).map(|(_, v)| v);
            let new = f(old.clone());
            if new == old { None } else { with_line(text, &name, new.as_deref()) }
        });
        let entries = parse(&kept_file::held(&path).unwrap_or_default());
        let stamp = stamp(&path);
        *guard = Some((path, stamp, crate::clock::Instant::now(), entries));
    }

    pub(super) fn set(key: &str, value: &str) {
        let value = value.to_string();
        update(key, move |_| Some(value.clone()));
    }

    /// The line of `key` taken out of the file (nothing is written when it is not there).
    pub(super) fn remove(key: &str) {
        update(key, |_| None);
    }
}

#[cfg(target_family = "wasm")]
mod store {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wasm_bindgen::JsValue;

    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    }

    fn storage() -> Option<JsValue> {
        js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("localStorage")).ok() // host-lint-allow: not used when a host embeds the editor (`use_memory_only`).filter(|s| !s.is_undefined() && !s.is_null())
    }

    fn call(name: &str, args: &[&str]) -> Option<JsValue> {
        let storage = storage()?;
        let f: js_sys::Function = js_sys::Reflect::get(&storage, &JsValue::from_str(name)).ok()?.into();
        let args: Vec<JsValue> = args.iter().map(|a| JsValue::from_str(a)).collect();
        match args.len() {
            1 => f.call1(&storage, &args[0]).ok(),
            _ => f.call2(&storage, &args[0], &args[1]).ok(),
        }
    }

    pub(super) fn get(key: &str) -> Option<String> {
        if let Some(cached) = CACHE.with(|c| c.borrow().get(key).cloned()) {
            return cached;
        }
        let value = call("getItem", &[&format!("ibisOffice.{key}")]).and_then(|v| v.as_string());
        CACHE.with(|c| {
            c.borrow_mut().insert(key.to_string(), value.clone());
        });
        value
    }

    pub(super) fn set(key: &str, value: &str) {
        // (It throws when the browser's storage is full or refused: the value holds until the page is closed.)
        if call("setItem", &[&format!("ibisOffice.{key}"), value]).is_none() {
            // host-lint-allow: diagnostic label only; not called when a host embeds the editor (`use_memory_only`).
            crate::kept_file::tell_not_saved("localStorage", crate::kept_file::Reason::Other);
        }
        CACHE.with(|c| {
            c.borrow_mut().insert(key.to_string(), Some(value.to_string()));
        });
    }

    pub(super) fn remove(key: &str) {
        call("removeItem", &[&format!("ibisOffice.{key}")]);
        CACHE.with(|c| {
            c.borrow_mut().insert(key.to_string(), None);
        });
    }

    /// One thread in the browser: the read, `f` and the write cannot interleave with another writer here.
    pub(super) fn update(key: &str, f: impl FnOnce(Option<String>) -> Option<String>) {
        match f(get(key)) {
            Some(value) => set(key, &value),
            None => remove(key),
        }
    }
}

/// The folder of the settings file (not in the browser, and `None` while the settings are kept in memory only).
#[cfg(not(target_family = "wasm"))]
pub fn directory() -> Option<std::path::PathBuf> {
    if MEMORY_ONLY.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    store::directory()
}

/// The settings are kept in memory only (nothing is read from or written to the browser's `localStorage` or the settings file). The
/// browser version does this when a host page embeds it: the storage of the page is shared with the host, which the editor does not touch.
static MEMORY_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MEMORY: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Keep the settings in memory from now on (until the page is closed); those already set are forgotten.
pub fn use_memory_only() {
    MEMORY_ONLY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The settings that are kept in the browser's `localStorage` even when a host embeds the editor (K0037): the size of the host's file window and the place of its splitter. They
/// are the editor's own (`ibisOffice.` before the name, so they do not touch the host's), and a host that opens the editor again in a new iframe each time (ibisWorks) would
/// otherwise lose them each time.
const KEPT_WITH_A_HOST: &[&str] = &["dialog.host-file.width", "dialog.host-file.height", "dialog.host-file.split"];

fn kept_with_a_host(key: &str) -> bool {
    KEPT_WITH_A_HOST.contains(&key)
}

fn memory() -> Option<std::sync::MutexGuard<'static, Vec<(String, String)>>> {
    MEMORY_ONLY.load(std::sync::atomic::Ordering::Relaxed).then(|| MEMORY.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The keys of the settings that were renamed to follow the naming rule (`{scope}.{area}.{name}`, each part in kebab-case; K0038):
/// `(new key, old key)`. The old key is still read: the first read of the new key moves a value stored under the old one to the new
/// key, so that nobody loses a setting by updating (`migrate_legacy_keys` does the same for all of them at startup).
pub const LEGACY_KEYS: &[(&str, &str)] = &[
    ("docx.default.paragraph-spacing", "docx.default.paragraph_spacing"),
    ("docx.default.style-set", "docx.default.style_set"),
    ("docx.default.theme-colors", "docx.default.theme_colors"),
    ("docx.default.theme-effects", "docx.default.theme_effects"),
    ("docx.default.theme-fonts", "docx.default.theme_fonts"),
    ("docx.building-blocks.library", "docx.building_blocks.library"),
    ("xlsx.formula-bar.font", "sheet.formula-bar-font"),
    ("app.check-updates", "check-updates"),
    ("app.update-attempt", "update-attempt"),
    ("app.language", "language"),
    ("app.quick-access-toolbar", "qat"),
    ("app.linux-desktop", "linux-desktop"),
];

/// The old name of the setting `key`, if it was renamed.
pub fn legacy_name(key: &str) -> Option<&'static str> {
    LEGACY_KEYS.iter().find(|(new, _)| *new == key).map(|(_, old)| *old)
}

/// Move the values stored under the old names of the renamed settings to the new names (a value already under the new name stays).
pub fn migrate_legacy_keys() {
    if memory().is_some() {
        return;
    }
    for (new, old) in LEGACY_KEYS {
        if let Some(value) = store::get(old) {
            if store::get(new).is_none() {
                store::set(new, &value);
            }
            store::remove(old);
        }
    }
}

/// The setting `key`, if it is set.
pub fn get(key: &str) -> Option<String> {
    if let Some(memory) = memory() {
        if let Some(value) = memory.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()) {
            return Some(value);
        }
        return if kept_with_a_host(key) { store::get(key) } else { None };
    }
    if let Some(value) = store::get(key) {
        return Some(value);
    }
    let old = legacy_name(key)?;
    let value = store::get(old)?;
    store::set(key, &value);
    store::remove(old);
    Some(value)
}

/// Counts the changes this process makes to the settings (`set`, `remove`): what is worked out from a setting and kept for a frame (`touch_mode::now`) is worked out again when it moves.
static CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many changes this process has made to the settings.
pub fn changes() -> u64 {
    CHANGES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Set `key` to `value` (kept).
pub fn set(key: &str, value: &str) {
    CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(mut memory) = memory() {
        memory.retain(|(k, _)| k != key);
        memory.push((key.to_string(), value.to_string()));
        if kept_with_a_host(key) {
            store::set(key, value);
        }
        return;
    }
    if let Some(old) = legacy_name(key) {
        store::remove(old);
    }
    store::set(key, value)
}

/// Change the setting `key` from what it is now: `f` gets the value (`None` when it is not set) and gives the new one (`None`: taken away). One change that two writers cannot interleave: a list that each of two
/// threads or processes adds an item to keeps both items (`get` then `set` would lose one of them). `f` is asked again later when the file cannot be written now.
pub fn update(key: &str, f: impl Fn(Option<String>) -> Option<String> + Send + Sync + 'static) {
    CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(mut memory) = memory() {
        let old = memory.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let new = f(old);
        memory.retain(|(k, _)| k != key);
        if let Some(value) = new {
            memory.push((key.to_string(), value));
        }
        return;
    }
    store::update(key, f)
}

/// Change the list kept in the setting `key` (its items apart by `separator`) from `old`, as it was when this window read it, to `new`: what another writer has added or taken away since stays so.
pub fn update_list(key: &str, separator: char, old: &[String], new: &[String]) {
    let (old, new) = (old.to_vec(), new.to_vec());
    update(key, move |now| {
        // (Never set: the list this window had was the default one.)
        let now: Vec<String> = now.map_or_else(|| old.clone(), |v| v.split(separator).filter(|i| !i.trim().is_empty()).map(str::to_string).collect());
        Some(crate::kept_file::merged(&old, &new, &now).join(&separator.to_string()))
    });
}

/// Take the setting `key` away (it is as if it had never been set; modified by ibis inc.: added for the formula bar font's default).
pub fn remove(key: &str) {
    CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(mut memory) = memory() {
        memory.retain(|(k, _)| k != key);
        return;
    }
    if let Some(old) = legacy_name(key) {
        store::remove(old);
    }
    store::remove(key)
}

/// The tests that point `IBIS_SETTINGS_DIR` somewhere take this, one at a time.
#[cfg(all(test, not(target_family = "wasm")))]
pub(crate) fn tests_env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod user_data_guard_tests {
    use super::store::{checked, folder_for, real_folder};
    use ibis_doc_model::app_temp::System;
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| OsString::from(*v))
    }

    /// K0127 E2: the settings folder of each system, from the environment (pure: no real folder is looked at).
    #[test]
    fn e2_the_settings_folder_of_each_system() {
        let f = |system, pairs: &[(&str, &str)]| folder_for(system, env(pairs));
        assert_eq!(f(System::Macos, &[("HOME", "/Users/a")]), Some(PathBuf::from("/Users/a/Library/Application Support/ibisOffice")));
        assert_eq!(f(System::Windows, &[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")]), Some(PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join("ibisOffice")));
        assert_eq!(f(System::Linux, &[("HOME", "/home/a")]), Some(PathBuf::from("/home/a/.config/ibisOffice")));
        assert_eq!(f(System::Linux, &[("HOME", "/home/a"), ("XDG_CONFIG_HOME", "/x")]), Some(PathBuf::from("/x/ibisOffice")));
        // K0182 P01/P02: iOS and Android keep it in the app's own folder, with no `ibisOffice` folder.
        assert_eq!(f(System::Android, &[("HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files"), ("XDG_CONFIG_HOME", "/data/user/0/jp.ne.ibis.ibisOffice/files/config")]), Some(PathBuf::from("/data/user/0/jp.ne.ibis.ibisOffice/files/config")));
        assert_eq!(f(System::Ios, &[("HOME", "/var/mobile/Containers/Data/Application/X")]), Some(PathBuf::from("/var/mobile/Containers/Data/Application/X/Library/Application Support")));
        // An empty or missing variable gives no folder (and never the current directory).
        assert_eq!(f(System::Macos, &[("HOME", "")]), None);
        assert_eq!(f(System::Windows, &[]), None);
    }

    /// K0146 Z2: under test, the real folder is refused; elsewhere it is not.
    #[test]
    fn z2_a_test_run_is_stopped_at_the_real_folder() {
        let real = PathBuf::from("/Users/a/Library/Application Support/ibisOffice");
        let inside = real.join("settings.txt");
        let stopped = std::panic::catch_unwind(|| checked(inside.clone(), Some(real.clone()), true));
        assert!(stopped.is_err(), "the real folder is refused under test");
        assert_eq!(checked(inside.clone(), Some(real.clone()), false), inside, "the app itself uses it");
        let temp = std::env::temp_dir().join("ibis-z2/settings.txt"); // temp-ok: a path only, nothing is made
        assert_eq!(checked(temp.clone(), Some(real), true), temp);
    }

    /// K0146 Z1: whatever the settings variable is (not set, empty, set), a test run's settings path is not the real folder.
    #[test]
    fn z1_the_settings_path_of_a_test_run_is_not_the_real_folder() {
        let _env = super::tests_env_lock();
        let real = real_folder();
        let saved = std::env::var_os("IBIS_SETTINGS_DIR");
        let temp = std::env::temp_dir().join(format!("ibis-z1-{}", std::process::id())); // temp-ok: a path only
        for value in [None, Some(OsString::new()), Some(temp.clone().into_os_string())] {
            match &value {
                Some(v) => unsafe { std::env::set_var("IBIS_SETTINGS_DIR", v) },
                None => unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") },
            }
            let dir = super::directory().expect("a folder");
            if let Some(real) = &real {
                assert!(!dir.starts_with(real), "{value:?}: {} is the user's own folder", dir.display());
            }
        }
        match saved {
            Some(v) => unsafe { std::env::set_var("IBIS_SETTINGS_DIR", v) },
            None => unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") },
        }
    }
}

#[cfg(test)]
mod legacy_key_tests {
    use super::{legacy_name, LEGACY_KEYS};

    /// K0038: every renamed setting follows the rule (kebab-case parts, a scope in front), the old name is a different one, and no name is
    /// listed twice.
    #[test]
    fn the_new_names_follow_the_naming_rule_and_the_old_ones_are_found() {
        for (new, old) in LEGACY_KEYS {
            assert_ne!(new, old);
            assert!(new.contains('.'), "{new} has a scope");
            assert!(!new.contains('_') && new.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'), "{new}");
            assert_eq!(legacy_name(new), Some(*old));
            assert_eq!(LEGACY_KEYS.iter().filter(|(n, o)| n == new || o == old).count(), 1);
        }
        assert_eq!(legacy_name("docx.unknown"), None);
    }

    /// K0138 (Linux, 2026-12-01): two writers that change the settings at the same time keep both changes: separate keys (each a read, a change and a whole write) and one list that both add to (`update`).
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn two_writers_at_once_keep_both_changes() {
        let _env = super::tests_env_lock();
        let dir = std::env::temp_dir().join(format!("ibis-settings-race-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        let threads: Vec<_> = (0..2)
            .map(|n| {
                std::thread::spawn(move || {
                    for i in 0..30 {
                        super::set(&format!("test.race.k{n}-{i}"), "v");
                        super::update("test.race.list", move |old| Some(match old { Some(l) => format!("{l},{n}-{i}"), None => format!("{n}-{i}") }));
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let kept = (0..2).flat_map(|n| (0..30).map(move |i| (n, i))).filter(|(n, i)| super::get(&format!("test.race.k{n}-{i}")).is_some()).count();
        assert_eq!(kept, 60, "every key of both writers is kept");
        assert_eq!(super::get("test.race.list").unwrap().split(',').count(), 60, "both writers' items are in the list");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// K0138 T09 (another process writing at the same time): two processes (this test's binary run twice as a writer) each set 30 keys and add 30 items to one list in the same settings folder; every key and every item is
    /// there afterwards, and the file is whole (the lock file and the rename).
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn two_processes_at_once_keep_both_changes() {
        if let Ok(role) = std::env::var("IBIS_SETTINGS_RACE_ROLE") {
            // The child: write, then end.
            for i in 0..30 {
                super::set(&format!("test.proc.k{role}-{i}"), "v");
                let role = role.clone();
                super::update("test.proc.list", move |old| Some(match old { Some(l) => format!("{l},{role}-{i}"), None => format!("{role}-{i}") }));
            }
            // (What the app does when it quits: a change that met the holder each time waits.)
            crate::kept_file::finish();
            return;
        }
        let _env = super::tests_env_lock();
        let dir = std::env::temp_dir().join(format!("ibis-settings-proc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        let exe = std::env::current_exe().unwrap();
        let children: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|role| {
                std::process::Command::new(&exe)
                    .args(["--exact", "settings::legacy_key_tests::two_processes_at_once_keep_both_changes", "--test-threads=1"])
                    .env("IBIS_SETTINGS_DIR", &dir)
                    .env("IBIS_SETTINGS_RACE_ROLE", role)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut child in children {
            // Another program holds the file for a moment again and again meanwhile (a virus checker does).
            #[cfg(windows)]
            while child.try_wait().unwrap().is_none() {
                use std::os::windows::fs::OpenOptionsExt as _;
                let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("settings.txt"));
                std::thread::sleep(std::time::Duration::from_millis(15));
                drop(held);
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            assert!(child.wait().unwrap().success(), "a writer process ended well");
        }
        let text = std::fs::read_to_string(dir.join("settings.txt")).unwrap();
        let keys = text.lines().filter(|l| l.starts_with("test.proc.k")).count();
        assert_eq!(keys, 60, "every key of both processes is in the file");
        let list = text.lines().find_map(|l| l.strip_prefix("test.proc.list=")).unwrap();
        assert_eq!(list.split(',').count(), 60, "both processes' items are in the list: {list}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder of its own for the settings while `act` runs with the settings file's path.
    #[cfg(not(target_family = "wasm"))]
    fn with_settings_folder(name: &str, act: impl FnOnce(&std::path::Path)) {
        let _env = super::tests_env_lock();
        let dir = std::env::temp_dir().join(format!("ibis-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        act(&dir.join("settings.txt"));
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Another program (a virus checker, a backup) holds the file for a moment, with nobody else let in: the change that comes meanwhile is kept, and so is what was in the file.
    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_loses_no_change() {
        use std::os::windows::fs::OpenOptionsExt as _;
        with_settings_folder("held", |file| {
            super::set("test.before", "1");
            for i in 0..5 {
                let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
                let letting_go = std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    drop(held);
                });
                super::set(&format!("test.held{i}"), "2");
                letting_go.join().unwrap();
            }
            let text = std::fs::read_to_string(file).unwrap();
            assert!(text.contains("test.before=1"), "{text}");
            assert_eq!(text.lines().filter(|l| l.starts_with("test.held")).count(), 5, "{text}");
        });
    }

    /// A file that cannot be read at all is not "no settings": nothing is written over it, and what was read before is still answered.
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_written_over() {
        use std::os::windows::fs::OpenOptionsExt as _;
        with_settings_folder("unreadable", |file| {
            super::set("test.before", "1");
            let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
            super::set("test.after", "2");
            std::thread::sleep(std::time::Duration::from_millis(250));
            assert_eq!(super::get("test.before").as_deref(), Some("1"));
            assert_eq!(super::get("test.after").as_deref(), Some("2"), "it holds before it is written");
            drop(held);
            super::set("test.last", "3");
            let text = std::fs::read_to_string(file).unwrap();
            assert!(["test.before=1", "test.after=2", "test.last=3"].iter().all(|l| text.lines().any(|t| t == *l)), "{text}");
        });
    }

    /// A byte that is not UTF-8 (an editor that saved in another encoding) spoils its own line only: the other settings are read, and stay when one is changed.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_byte_that_is_not_utf8_does_not_take_the_settings_away() {
        with_settings_folder("bytes", |file| {
            std::fs::write(file, b"test.a=1\ntest.name=\x83\x65\ntest.b=2\n").unwrap();
            assert_eq!(super::get("test.a").as_deref(), Some("1"));
            super::set("test.c", "3");
            let text = std::fs::read_to_string(file).unwrap();
            assert!(["test.a=1", "test.b=2", "test.c=3"].iter().all(|l| text.lines().any(|t| t == *l)), "{text}");
        });
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn settings_cache_tracks_set_remove_and_dir_switch() {
        let _env = super::tests_env_lock();
        let base = std::env::temp_dir().join(format!("ibis-settings-cache-test-{}", std::process::id()));
        let dir_a = base.join("a");
        let dir_b = base.join("b");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();

        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir_a) };
        assert_eq!(super::get("test.cache-key"), None);
        super::set("test.cache-key", "alpha");
        assert_eq!(super::get("test.cache-key").as_deref(), Some("alpha"));

        // Switching IBIS_SETTINGS_DIR must invalidate the cached path immediately.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir_b) };
        assert_eq!(super::get("test.cache-key"), None);
        super::set("test.cache-key", "beta");
        assert_eq!(super::get("test.cache-key").as_deref(), Some("beta"));
        super::remove("test.cache-key");
        assert_eq!(super::get("test.cache-key"), None);

        // Switching back to dir_a sees the persisted value.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir_a) };
        assert_eq!(super::get("test.cache-key").as_deref(), Some("alpha"));

        // A change made from outside (another window or process, a text editor) is read again, with and without a size change.
        let file = dir_a.join("settings.txt");
        let outside = |text: &str| {
            std::fs::write(&file, text).unwrap();
            // `get` looks at the file again after the recheck time.
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        outside("test.cache-key=gamma\ntest.other=1\n");
        assert_eq!(super::get("test.cache-key").as_deref(), Some("gamma"));
        assert_eq!(super::get("test.other").as_deref(), Some("1"));
        outside("test.cache-key=delta\ntest.other=1\n");
        assert_eq!(super::get("test.cache-key").as_deref(), Some("delta"));
        // Deleted from outside.
        std::fs::remove_file(&file).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert_eq!(super::get("test.cache-key"), None);
        // Written from outside and at once by this process (`set` looks at the file first): both are kept.
        std::fs::write(&file, "test.outside=1\n").unwrap();
        super::set("test.inside", "2");
        assert_eq!(super::get("test.outside").as_deref(), Some("1"));
        assert_eq!(super::get("test.inside").as_deref(), Some("2"));
        assert!(std::fs::read_to_string(&file).unwrap().contains("test.inside=2"));
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        let _ = std::fs::remove_dir_all(&base);
    }
}
