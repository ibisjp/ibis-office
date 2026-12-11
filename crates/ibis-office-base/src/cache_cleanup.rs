// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0126 (6): the app's temporary folder and its update cache are cleaned when they grow big, the oldest first.
//!
//! What is cleaned: the entries (a file, or a folder with what is in it) directly in the app's temporary folder (`app_temp::app_temp_dir`) and in the update cache (`Update`, one folder a
//! version). Never the user's data (settings, fonts, AutoRecover) and never the logs: they are not under these folders.
//!
//! Decided here (K0126.md, "decided by the one who implements"):
//! - **The limit is 1 GiB and the cleaning stops under 512 MiB** ([`LIMIT_BYTES`], [`TARGET_BYTES`]): a few documents' work folders and an update are tens of MB, so 1 GiB is a leftover
//!   of many days or a crash, and 512 MiB leaves room before the next cleaning.
//! - **What is in use is never removed, by age and by the OS**: an entry that changed in the last 24 hours stays whatever the size ([`MIN_AGE`]: a work folder of a running window, an
//!   update being unpacked or applied is younger than that, or its files are open and the OS refuses the removal, which is not an error here); the work folders this process made stay
//!   (`app_temp::new_work_dir` is told to the cleaning); the version this app is, in `Update`, stays.
//! - A link is removed as a link and never followed (nothing outside the folder is removed).
//! - A removal that fails (open in another process, no right) is counted and the cleaning goes on. Two processes cleaning at once only race to remove the same entry: the second finds it
//!   gone or refused, and goes on.
//! - It runs once, [`START_DELAY`] (30 seconds) after the start, in its own thread (the window does not wait for it), and writes one line to `Logs/cleanup.log` (the counts, no names).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The size from which the cleaning starts.
pub const LIMIT_BYTES: u64 = 1024 * 1024 * 1024;
/// The size the cleaning stops under.
pub const TARGET_BYTES: u64 = 512 * 1024 * 1024;
/// An entry younger than this is never removed.
pub const MIN_AGE: Duration = Duration::from_secs(24 * 3600);
/// How long after the start the cleaning runs.
pub const START_DELAY: Duration = Duration::from_secs(30);

/// What a cleaning did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub removed: usize,
    pub bytes: u64,
    pub failed: usize,
}

struct Entry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
    is_link: bool,
}

// limit-ok: walks a folder tree this program made (its own cache, data or install folder: a few levels)
fn size_of(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if meta.is_dir() {
        std::fs::read_dir(path).map(|entries| entries.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0)
    } else if meta.file_type().is_symlink() {
        0
    } else {
        meta.len()
    }
}

/// The newest change of what is in `path`: of its files (a folder's own time changes when an entry is added or removed, and says less of whether it is in use); of the folder itself when it is empty.
fn newest(path: &Path, own: SystemTime) -> SystemTime {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return own;
    }
    let mut newest: Option<SystemTime> = None;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else { continue };
            let Ok(modified) = meta.modified() else { continue };
            let inner = if meta.is_dir() { newest_of(&entry.path(), modified) } else { modified };
            newest = Some(newest.map_or(inner, |n| n.max(inner)));
        }
    }
    newest.unwrap_or(own)
}

fn newest_of(path: &Path, own: SystemTime) -> SystemTime {
    newest(path, own)
}

/// Removes entries of `root`, the oldest first, while the folder holds more than `limit` bytes, until it holds `target` or less. An entry that changed less than `min_age` before `now`, or
/// that `protected` names, stays. Returns what was done.
pub fn clean_folder(root: &Path, limit: u64, target: u64, min_age: Duration, now: SystemTime, protected: &dyn Fn(&Path) -> bool) -> Cleaned {
    let mut done = Cleaned::default();
    let Ok(read) = std::fs::read_dir(root) else { return done };
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let meta = std::fs::symlink_metadata(&path).ok()?;
            let own = meta.modified().ok()?;
            Some(Entry { size: size_of(&path), modified: newest(&path, own), is_link: meta.file_type().is_symlink(), path })
        })
        .collect();
    let mut total: u64 = entries.iter().map(|e| e.size).sum();
    if total <= limit {
        return done;
    }
    entries.sort_by_key(|e| e.modified);
    for entry in entries {
        if total <= target {
            break;
        }
        let age = now.duration_since(entry.modified).unwrap_or(Duration::ZERO);
        if age < min_age || protected(&entry.path) {
            continue;
        }
        let result = if entry.is_link || std::fs::symlink_metadata(&entry.path).is_ok_and(|m| !m.is_dir()) { std::fs::remove_file(&entry.path) } else { std::fs::remove_dir_all(&entry.path) };
        match result {
            Ok(()) => {
                done.removed += 1;
                done.bytes += entry.size;
                total = total.saturating_sub(entry.size);
            }
            // Already removed by another window's cleaning: it counts as gone, not as a failure.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => total = total.saturating_sub(entry.size),
            Err(_) => done.failed += 1,
        }
    }
    done
}

/// The update cache's folder, where the update is unpacked (`ibis_office_updater::paths::update_root`; the same places, without the updater crate).
pub fn update_cache_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("IBIS_UPDATE_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("Update"));
    }
    let system = ibis_doc_model::app_temp::System::current();
    let get = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    match system {
        ibis_doc_model::app_temp::System::Windows => Some(get("LOCALAPPDATA")?.join("ibisOffice").join("Update")),
        ibis_doc_model::app_temp::System::Macos => Some(get("HOME")?.join("Library/Caches/ibisOffice/Update")),
        ibis_doc_model::app_temp::System::Linux => Some(get("XDG_CACHE_HOME").or_else(|| Some(get("HOME")?.join(".cache")))?.join("ibisOffice").join("Update")),
        ibis_doc_model::app_temp::System::Ios | ibis_doc_model::app_temp::System::Android => None,
    }
}

/// The work folders this process made (they are in use while it runs).
pub fn clean_now() -> Cleaned {
    clean_now_in(ibis_doc_model::app_temp::existing_app_temp_dir(), update_cache_dir())
}

/// [`clean_now`] for the app's temporary folder `temp` (`None`: it is not made yet, or the app has none of its own: nothing to clean, and none is made for it) and the update cache `update`.
pub fn clean_now_in(temp: Option<PathBuf>, update: Option<PathBuf>) -> Cleaned {
    let now = crate::clock::system_now();
    let mut total = Cleaned::default();
    let own = ibis_doc_model::app_temp::own_work_dirs();
    // The system's shared temporary folder is not cleaned: it is not the app's (and `existing_app_temp_dir` is never it).
    if let Some(temp) = temp.filter(|t| t != &std::env::temp_dir()) { // temp-ok: only compared, to not clean the system's folder
        let c = clean_folder(&temp, LIMIT_BYTES, TARGET_BYTES, MIN_AGE, now, &|p| own.iter().any(|w| w == p));
        total.removed += c.removed;
        total.bytes += c.bytes;
        total.failed += c.failed;
    }
    if let Some(update) = update {
        let version = env!("CARGO_PKG_VERSION");
        let c = clean_folder(&update, LIMIT_BYTES, TARGET_BYTES, MIN_AGE, now, &|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(version)));
        total.removed += c.removed;
        total.bytes += c.bytes;
        total.failed += c.failed;
    }
    if total.removed + total.failed > 0 {
        log_line(&format!("cleanup: removed {} ({} bytes) failed {}", total.removed, total.bytes, total.failed));
    }
    total
}

/// Runs `job` once in a thread of its own after `delay`.
pub fn run_after(delay: Duration, job: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("ibis-cleanup".into()).spawn(move || {
        std::thread::sleep(delay);
        job();
    });
}

/// The cleaning the app starts at its start: [`clean_now`] [`START_DELAY`] later.
pub fn start() {
    run_after(START_DELAY, || {
        clean_now();
    });
}

/// The folder of the app's logs: `Logs` under the local data folder (`%LOCALAPPDATA%\ibisOffice\Logs` is where the updater's log is on Windows).
pub fn logs_dir() -> Option<PathBuf> {
    Some(crate::app_data::local_base()?.join("ibisOffice").join("Logs"))
}

/// One line to `Logs/cleanup.log` (no file names, no paths), the file kept short.
pub fn log_line(text: &str) {
    let Some(dir) = logs_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let file = dir.join("cleanup.log");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 64 * 1024) {
        let _ = std::fs::remove_file(&file);
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "{} {text}", crate::clock::unix_millis() / 1000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(root: &Path, name: &str, bytes: usize, age_hours: u64) -> PathBuf {
        let path = root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        let file = path.join("data");
        std::fs::write(&file, vec![0u8; bytes]).unwrap();
        let when = crate::clock::system_now() - Duration::from_secs(age_hours * 3600);
        let f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
        f.set_modified(when).unwrap();
        drop(f);
        std::fs::File::open(&path).ok();
        path
    }

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ibis-k0126-clean-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn run(root: &Path, limit: u64, target: u64) -> Cleaned {
        clean_folder(root, limit, target, MIN_AGE, crate::clock::system_now(), &|_| false)
    }

    /// K0126 C2 C3: under the limit nothing is removed; over it the oldest go until the size is at the target, the newest stay.
    #[test]
    fn k0126_cleanup_removes_oldest_first_until_under() {
        let r = root("c3");
        for (i, age) in [100u64, 80, 60, 40].iter().enumerate() {
            make(&r, &format!("w{i}"), 100, *age);
        }
        assert_eq!(run(&r, 400, 100), Cleaned::default(), "400 is not over a limit of 400");
        let done = run(&r, 399, 200);
        assert_eq!(done.removed, 2, "{done:?}");
        assert!(!r.join("w0").exists() && !r.join("w1").exists());
        assert!(r.join("w2").exists() && r.join("w3").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C4: the boundaries: an empty folder, one entry over the limit, entries of one time, an entry younger than a day that is not removed for its size.
    #[test]
    fn k0126_cleanup_boundaries() {
        let r = root("c4");
        assert_eq!(run(&r, 0, 0), Cleaned::default(), "an empty folder");
        make(&r, "only", 1000, 48);
        assert_eq!(run(&r, 10, 0).removed, 1, "one old entry over the limit");
        make(&r, "fresh", 1000, 1);
        assert_eq!(run(&r, 10, 0), Cleaned::default(), "an entry of the last day stays whatever its size");
        make(&r, "same-a", 10, 48);
        make(&r, "same-b", 10, 48);
        assert!(run(&r, 1010, 1000).removed >= 1);
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C7 C11: what the caller names as in use stays, old or not (a work folder of this process, the version this app is).
    #[test]
    fn k0126_cleanup_skips_what_is_protected() {
        let r = root("c7");
        let keep = make(&r, "mine", 1000, 100);
        make(&r, "old", 1000, 100);
        let done = clean_folder(&r, 10, 0, MIN_AGE, crate::clock::system_now(), &|p| p == keep);
        assert_eq!(done.removed, 1);
        assert!(keep.exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C10: a link in the folder is removed as a link: what it points at, outside, stays.
    #[cfg(unix)]
    #[test]
    fn k0126_cleanup_does_not_follow_links() {
        let r = root("c10");
        let outside = root("c10-outside");
        std::fs::write(outside.join("precious"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, r.join("link")).unwrap();
        make(&r, "big", 1000, 100);
        let _ = run(&r, 10, 0);
        assert!(outside.join("precious").exists());
        let _ = std::fs::remove_dir_all(&r);
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// K0126 C9: a removal that fails does not stop the cleaning (a protected-by-the-OS entry is skipped, the next goes).
    #[test]
    fn k0126_cleanup_continues_when_a_removal_fails() {
        let r = root("c9");
        let held = make(&r, "held", 1000, 100);
        make(&r, "free", 1000, 90);
        // A file open for writing without sharing (Windows) cannot be removed; elsewhere the removal works and the test still holds (both go).
        let _open = std::fs::OpenOptions::new().write(true).open(held.join("data")).unwrap();
        let done = run(&r, 10, 0);
        assert_eq!(done.removed + done.failed, 2, "{done:?}");
        assert!(!r.join("free").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C5: the cleaning is 30 seconds after the start and runs its job once, in a thread of its own.
    #[test]
    fn k0126_cleanup_runs_once_after_the_delay() {
        assert_eq!(START_DELAY, Duration::from_secs(30));
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c = count.clone();
        let started = crate::clock::Instant::now();
        run_after(Duration::from_millis(80), move || {
            c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(started.elapsed() < Duration::from_millis(60), "the caller does not wait");
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 0, "not yet");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    /// K0126: the cleaning at the start looks at the app's temporary folder and makes none: with no folder (nothing has needed one) it does nothing and the folder is still not there; with a
    /// folder it cleans it as before (so a folder made when a print or a SQL needs one is cleaned later).
    #[test]
    fn k0126_cleanup_at_the_start_makes_no_empty_folder() {
        let base = root("nomake");
        let not_made = base.join("ibisOffice").join("temp");
        assert_eq!(clean_now_in(Some(not_made.clone()), None), Cleaned::default());
        assert_eq!(clean_now_in(None, None), Cleaned::default());
        assert!(!not_made.exists() && !base.join("ibisOffice").exists(), "the cleaning made no folder");
        let made = base.join("made");
        std::fs::create_dir_all(&made).unwrap();
        make(&made, "old", 100, 48);
        assert_eq!(clean_folder(&made, 10, 0, MIN_AGE, crate::clock::system_now(), &|_| false).removed, 1, "a folder that is there is cleaned");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The body of the second and third process of the two tests below (a test of this binary that does nothing unless the parent names a folder): it cleans the folder over and over.
    #[test]
    fn k0126_cleanup_child_process() {
        let Some(root) = std::env::var_os("K0126_CHILD_ROOT") else { return };
        let rounds: usize = std::env::var("K0126_CHILD_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        for _ in 0..rounds {
            clean_folder(Path::new(&root), 10, 0, MIN_AGE, crate::clock::system_now(), &|_| false);
        }
    }

    fn child(root: &Path, rounds: usize) -> std::process::Child {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "cache_cleanup::tests::k0126_cleanup_child_process", "--nocapture", "--test-threads=1"])
            .env("K0126_CHILD_ROOT", root)
            .env("K0126_CHILD_ROUNDS", rounds.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    fn fill(r: &Path, old: usize) {
        for i in 0..old {
            make(r, &format!("old-{i:04}"), 500, 72);
        }
        for i in 0..5 {
            make(r, &format!("fresh-{i}"), 500, 1);
        }
    }

    /// K0126 C8: two processes clean the same folder at once (two windows started together): both finish without failing, what is old is gone, and what is new, the other window's work folder, is still
    /// there. (A removal that the other process did first is a gone entry, not a failure.)
    #[test]
    fn k0126_cleanup_two_processes_at_once() {
        let r = root("c8");
        fill(&r, 300);
        let (mut a, mut b) = (child(&r, 3), child(&r, 3));
        let (sa, sb) = (a.wait().unwrap(), b.wait().unwrap());
        assert!(sa.success() && sb.success(), "both processes end well: {sa:?} {sb:?}");
        let left: Vec<String> = std::fs::read_dir(&r).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| n.starts_with("fresh-")), "the old are all gone: {left:?}");
        assert_eq!(left.len(), 5, "the new are all there: {left:?}");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C6 (the layer that needs no window): what the cleaning does for a window that is closed. While the window is open its work folder is its own (named to the cleaning: it stays, old as it
    /// may be); closing it does not wait for any cleaning (the cleaning is a job in a thread of its own, `run_after`: the caller is back at once); and once the window is gone the folder is not
    /// protected any more, so the next cleaning removes it (what it leaves of a closed window is not left for ever). A cleaning that runs while another window is open leaves that window's folder.
    /// (The cleaning runs [`START_DELAY`] after the start, as decided in K0126.md 9; "after the last window is closed" is not a trigger of its own: the folder of a window closed since
    /// is cleaned by the next start's.)
    #[test]
    fn k0126_cleanup_after_last_window_closed() {
        let r = root("c6-window");
        let first = make(&r, "window-1", 1000, 100);
        let second = make(&r, "window-2", 1000, 100);
        make(&r, "left-from-a-crash", 1000, 100);
        // Both windows open: their folders are in the set the cleaning is told is in use.
        let open: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>> = std::sync::Arc::new(std::sync::Mutex::new(vec![first.clone(), second.clone()]));
        let protected = {
            let open = open.clone();
            move |p: &Path| open.lock().unwrap().iter().any(|w| w == p)
        };
        let now = crate::clock::system_now();
        let done = clean_folder(&r, 10, 0, MIN_AGE, now, &protected);
        assert_eq!(done.removed, 1, "{done:?}: only what no window owns goes");
        assert!(first.exists() && second.exists(), "an open window's folder stays, old as it is");
        // The first window is closed: closing it is quick, the cleaning job (a thread of its own) runs after, and the closed window's folder goes with it; the other window's folder stays.
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let closing = crate::clock::Instant::now();
        open.lock().unwrap().retain(|w| w != &first);
        let (job_root, job_ran, job_protected) = (r.clone(), ran.clone(), protected.clone());
        run_after(Duration::from_millis(60), move || {
            clean_folder(&job_root, 10, 0, MIN_AGE, crate::clock::system_now(), &job_protected);
            job_ran.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(closing.elapsed() < Duration::from_millis(50), "closing the window does not wait for the cleaning");
        for _ in 0..100 {
            if ran.load(std::sync::atomic::Ordering::SeqCst) == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1, "the cleaning ran, once");
        assert!(!first.exists(), "the closed window's folder is cleaned");
        assert!(second.exists(), "the window that is still open keeps its folder");
        // The last window is closed: the next cleaning leaves nothing of it.
        open.lock().unwrap().clear();
        let _ = clean_folder(&r, 10, 0, MIN_AGE, crate::clock::system_now(), &protected);
        assert!(!second.exists(), "with no window open nothing is kept");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// K0126 C6: a process that is stopped in the middle of cleaning (the OS ends it) leaves nothing broken: the rest is cleaned by the next cleaning, and what is new stays.
    #[test]
    fn k0126_cleanup_stopped_in_the_middle() {
        let r = root("c6");
        fill(&r, 1500);
        let mut c = child(&r, 50);
        std::thread::sleep(Duration::from_millis(120));
        let _ = c.kill();
        let _ = c.wait();
        let fresh_after_kill = (0..5).filter(|i| r.join(format!("fresh-{i}")).exists()).count();
        assert_eq!(fresh_after_kill, 5, "what is new stays whenever it is stopped");
        let done = run(&r, 10, 0);
        eprintln!("K0126-C6: the next cleaning removed {} of the rest", done.removed);
        assert_eq!(done.failed, 0, "{done:?}");
        let left: Vec<String> = std::fs::read_dir(&r).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| n.starts_with("fresh-")) && left.len() == 5, "the rest is gone, the new are there: {left:?}");
        let _ = std::fs::remove_dir_all(&r);
    }
}
