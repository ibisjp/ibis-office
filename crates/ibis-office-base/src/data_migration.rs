// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0126: the user's files that moved from the roaming data folder to the local one on Windows (the downloaded fonts, AutoRecover, the AI send log) are carried over at the first start of
//! the version that moved them, and at every start after it while an old one is left.
//!
//! The order is the safe one: copy to a name the readers do not read (`<name>.migrating`), check the size, give it its name, only then remove the old file. A start that stops in the middle
//! finds the rest next time (a half-written copy is cleared first). Nothing is overwritten: where both folders have a file of one name, the file that is in the new one stays, and the old
//! one is removed only when its bytes are the same (when they differ it stays where it is, untouched: a file is never lost for a move). What a move cannot do (the new folder not
//! writable, the disk full, the old file open in another process) leaves the old file in its place and is counted, not shown: the fonts stay in use from the old folder
//! (`app_data::downloaded_font_files`).

use std::io;
use std::path::{Path, PathBuf};

/// What a move did, in numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Files copied to the new folder and removed from the old one.
    pub moved: usize,
    /// Files whose bytes were already in the new folder (the old one was removed).
    pub already_there: usize,
    /// Files of the old folder that stay: another content under the same name in the new folder, a file the move does not take, or one that could not be copied or removed.
    pub left: usize,
    /// The ones in `left` that failed for an error (not writable, disk full, in use).
    pub failed: usize,
}

impl Report {
    fn add(&mut self, other: Report) {
        self.moved += other.moved;
        self.already_there += other.already_there;
        self.left += other.left;
        self.failed += other.failed;
    }
}

/// The suffix of a copy that is not finished.
pub const UNFINISHED: &str = ".migrating";

/// What `move_file` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveOutcome {
    /// Copied to the new place and removed from the old one.
    Moved,
    /// The new place had the same bytes already; the old one is removed.
    AlreadyThere,
    /// The new place has other bytes; the old one stays untouched.
    Differs,
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    if std::fs::metadata(a)?.len() != std::fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(std::fs::read(a)? == std::fs::read(b)?)
}

/// Moves the file `old` to `new` (its place in the new folder): see the module's order.
pub fn move_file(old: &Path, new: &Path) -> io::Result<MoveOutcome> {
    if new.exists() {
        return if same_bytes(old, new)? {
            std::fs::remove_file(old)?;
            Ok(MoveOutcome::AlreadyThere)
        } else {
            Ok(MoveOutcome::Differs)
        };
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut unfinished = new.as_os_str().to_owned();
    unfinished.push(UNFINISHED);
    let unfinished = PathBuf::from(unfinished);
    let copied = std::fs::copy(old, &unfinished).and_then(|n| {
        if n == std::fs::metadata(old)?.len() {
            std::fs::rename(&unfinished, new)
        } else {
            Err(io::Error::other("the copy is short"))
        }
    });
    if let Err(error) = copied {
        let _ = std::fs::remove_file(&unfinished);
        return Err(error);
    }
    // When the old file cannot be removed (open in another process) the copy is in place: the old one stays for the next start, which finds the same bytes and removes it.
    std::fs::remove_file(old).map(|()| MoveOutcome::Moved)
}

/// Clears the unfinished copies (`*.migrating`) a stopped move left in `folder`.
// limit-ok: walks a folder tree this program made (its own cache, data or install folder: a few levels)
fn clear_unfinished(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            clear_unfinished(&path);
        } else if path.to_string_lossy().ends_with(UNFINISHED) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Moves what `take` accepts (given a file's path) from the folder `old` to the folder `new`, keeping the tree's shape; the empty folders left in `old` go, and `old` itself when it is empty.
pub fn move_tree(old: &Path, new: &Path, take: &dyn Fn(&Path) -> bool) -> Report {
    let mut report = Report::default();
    if !old.is_dir() {
        return report;
    }
    clear_unfinished(new);
    move_tree_in(old, new, take, &mut report);
    let _ = std::fs::remove_dir(old);
    report
}

// limit-ok: walks a folder tree this program made (its own cache, data or install folder: a few levels)
fn move_tree_in(old: &Path, new: &Path, take: &dyn Fn(&Path) -> bool, report: &mut Report) {
    let Ok(entries) = std::fs::read_dir(old) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        let target = new.join(entry.file_name());
        if kind.is_symlink() {
            report.left += 1;
        } else if kind.is_dir() {
            let mut inner = Report::default();
            move_tree_in(&path, &target, take, &mut inner);
            report.add(inner);
            let _ = std::fs::remove_dir(&path);
        } else if !take(&path) {
            report.left += 1;
        } else {
            match move_file(&path, &target) {
                Ok(MoveOutcome::Moved) => report.moved += 1,
                Ok(MoveOutcome::AlreadyThere) => report.already_there += 1,
                Ok(MoveOutcome::Differs) => report.left += 1,
                Err(_) => {
                    report.left += 1;
                    report.failed += 1;
                }
            }
        }
    }
}

/// The files of a font's folder the move leaves where they are (the system's own litter in a folder, not the user's font or its licence).
fn is_litter(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(name.as_str(), ".ds_store" | "thumbs.db" | "desktop.ini") || name.ends_with(".part") || name.ends_with(UNFINISHED)
}

/// Moves the fonts, AutoRecover and the AI send log from the roaming data folder to the local one (Windows; elsewhere both are one folder and there is nothing to do).
/// `base` and `local` are the two data folders (the folder `ibisOffice` is under).
pub fn migrate_between(base: &Path, local: &Path) -> Report {
    let mut total = Report::default();
    if base == local {
        return total;
    }
    let (old, new) = (base.join("ibisOffice"), local.join("ibisOffice"));
    total.add(move_tree(&old.join("fonts"), &new.join("fonts"), &|p| !is_litter(p)));
    total.add(move_tree(&old.join("AutoRecover"), &new.join("AutoRecover"), &|_| true));
    let log = crate::app_data::SEND_LOG_FILE;
    if old.join(log).is_file() {
        match move_file(&old.join(log), &new.join(log)) {
            Ok(MoveOutcome::Moved) => total.moved += 1,
            Ok(MoveOutcome::AlreadyThere) => total.already_there += 1,
            Ok(MoveOutcome::Differs) => total.left += 1,
            Err(_) => {
                total.left += 1;
                total.failed += 1;
            }
        }
    }
    total
}

/// macOS (K0126 (3)): the cache folder of the versions before, `~/Library/Caches/jp.ne.ibis.office`, goes once. A version of the update in it (`Update/<version>`, being unpacked or applied) is
/// moved to `~/Library/Caches/ibisOffice/Update` first (a rename: the update is whole there or not moved), and when one cannot be moved the old folder stays whole for the next start: an
/// update in progress is never broken. Returns whether the old folder is gone.
pub fn migrate_mac_cache(home: &Path) -> bool {
    let old = home.join("Library/Caches/jp.ne.ibis.office");
    if !old.exists() {
        return true;
    }
    let new_update = home.join("Library/Caches/ibisOffice/Update");
    if let Ok(versions) = std::fs::read_dir(old.join("Update")) {
        for version in versions.flatten() {
            let target = new_update.join(version.file_name());
            if target.exists() {
                continue;
            }
            if std::fs::create_dir_all(&new_update).is_err() || std::fs::rename(version.path(), &target).is_err() {
                return false;
            }
        }
    }
    std::fs::remove_dir_all(&old).is_ok()
}

/// [`migrate_between`] for this machine's folders; a line of the log when something moved or failed.
pub fn migrate_legacy() -> Report {
    #[cfg(target_os = "macos")]
    if std::env::var_os("IBIS_UPDATE_DIR").is_none()
        && let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
        && crate::app_data::scenario_dir().is_none()
    {
        migrate_mac_cache(&PathBuf::from(home));
    }
    let (Some(base), Some(local)) = (crate::app_data::base(), crate::app_data::local_base()) else { return Report::default() };
    let report = migrate_between(&base, &local);
    if report.moved + report.already_there + report.failed > 0 {
        crate::cache_cleanup::log_line(&format!("migrate: moved {} already-there {} left {} failed {}", report.moved, report.already_there, report.left, report.failed));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn folders(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("ibis-k0126-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        (root.join("roaming"), root.join("local"))
    }

    /// K0126 M1 M2 M3 M4: the fonts of the old folder (with their licences) are in the new one with the same bytes and the old folder is gone; a second run, and a run with nothing to do, do nothing.
    #[test]
    fn k0126_fonts_migrate_roaming_to_local() {
        let (base, local) = folders("m1");
        write(&base.join("ibisOffice/fonts/a/a.ttf"), b"AAAA");
        write(&base.join("ibisOffice/fonts/a/LICENSE.txt"), b"licence");
        write(&base.join("ibisOffice/fonts/b/b.ttc"), b"BB");
        let first = migrate_between(&base, &local);
        assert_eq!(first, Report { moved: 3, already_there: 0, left: 0, failed: 0 });
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/a/a.ttf")).unwrap(), b"AAAA");
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/b/b.ttc")).unwrap(), b"BB");
        assert!(!base.join("ibisOffice/fonts").exists(), "the old folder goes");
        assert_eq!(migrate_between(&base, &local), Report::default(), "once");
        let (base2, local2) = folders("m3");
        assert_eq!(migrate_between(&base2, &local2), Report::default());
        assert!(!local2.exists(), "a fresh install makes nothing");
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 M5 M6: the same file in both folders: the new one stays; the old one goes when the bytes are the same and stays untouched when they differ; a font only the old folder has is moved.
    #[test]
    fn k0126_fonts_both_folders_never_lose_a_file() {
        let (base, local) = folders("m5");
        write(&base.join("ibisOffice/fonts/same/s.ttf"), b"S");
        write(&local.join("ibisOffice/fonts/same/s.ttf"), b"S");
        write(&base.join("ibisOffice/fonts/diff/d.ttf"), b"old");
        write(&local.join("ibisOffice/fonts/diff/d.ttf"), b"newer");
        write(&base.join("ibisOffice/fonts/only/o.ttf"), b"O");
        let report = migrate_between(&base, &local);
        assert_eq!(report, Report { moved: 1, already_there: 1, left: 1, failed: 0 });
        assert!(!base.join("ibisOffice/fonts/same").exists());
        assert_eq!(std::fs::read(base.join("ibisOffice/fonts/diff/d.ttf")).unwrap(), b"old", "untouched");
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/diff/d.ttf")).unwrap(), b"newer");
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/only/o.ttf")).unwrap(), b"O");
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 M7: a copy a stopped move left (`.migrating`) is cleared and the move goes on; the font readers do not read it.
    #[test]
    fn k0126_fonts_migration_resumes_after_a_stop() {
        let (base, local) = folders("m7");
        write(&base.join("ibisOffice/fonts/a/a.ttf"), b"AAAA");
        write(&local.join(format!("ibisOffice/fonts/a/a.ttf{UNFINISHED}")), b"AA");
        let report = migrate_between(&base, &local);
        assert_eq!(report.moved, 1);
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/a/a.ttf")).unwrap(), b"AAAA");
        assert!(!local.join(format!("ibisOffice/fonts/a/a.ttf{UNFINISHED}")).exists());
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 M8 M9: the new folder cannot be written (its name is a file): the old files stay, nothing is half made, the move says it failed.
    #[test]
    fn k0126_fonts_migration_keeps_the_old_when_the_new_cannot_be_written() {
        let (base, local) = folders("m8");
        write(&base.join("ibisOffice/fonts/a/a.ttf"), b"AAAA");
        write(&local.join("ibisOffice/fonts"), b"a file where the folder should be");
        let report = migrate_between(&base, &local);
        assert_eq!((report.moved, report.failed), (0, 1));
        assert_eq!(std::fs::read(base.join("ibisOffice/fonts/a/a.ttf")).unwrap(), b"AAAA");
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 M11: what is not a font or its licence stays and keeps the old folder; the litter of the system stays too.
    #[test]
    fn k0126_fonts_migration_leaves_what_it_does_not_take() {
        let (base, local) = folders("m11");
        write(&base.join("ibisOffice/fonts/a/a.ttf"), b"A");
        write(&base.join("ibisOffice/fonts/a/.DS_Store"), b"x");
        let report = migrate_between(&base, &local);
        assert_eq!((report.moved, report.left), (1, 1));
        assert!(base.join("ibisOffice/fonts/a/.DS_Store").exists());
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 A1 A2: AutoRecover files and the AI send log are carried over too.
    #[test]
    fn k0126_autorecover_and_ai_log_are_carried_over() {
        let (base, local) = folders("a1");
        write(&base.join("ibisOffice/AutoRecover/doc-1.docx"), b"unsaved");
        write(&base.join("ibisOffice").join(crate::app_data::SEND_LOG_FILE), b"log");
        let report = migrate_between(&base, &local);
        assert_eq!(report.moved, 2);
        assert_eq!(std::fs::read(local.join("ibisOffice/AutoRecover/doc-1.docx")).unwrap(), b"unsaved");
        assert_eq!(std::fs::read(local.join("ibisOffice").join(crate::app_data::SEND_LOG_FILE)).unwrap(), b"log");
        let _ = std::fs::remove_dir_all(base.parent().unwrap());
    }

    /// K0126 M1 with names the paths of a Japanese user have: Japanese, spaces and a long path.
    #[test]
    fn k0126_fonts_migrate_with_unicode_and_long_paths() {
        let (base, local) = folders("m-unicode");
        let root = base.parent().unwrap().to_path_buf();
        let long = "x".repeat(120);
        let (base, local) = (base.join("ユーザー 名").join(&long), local.join("ユーザー 名").join(&long));
        write(&base.join("ibisOffice/fonts/日本 語/書体.ttf"), b"F");
        assert_eq!(migrate_between(&base, &local).moved, 1);
        assert_eq!(std::fs::read(local.join("ibisOffice/fonts/日本 語/書体.ttf")).unwrap(), b"F");
        let _ = std::fs::remove_dir_all(root);
    }

    /// K0126 C12: the old macOS cache folder goes once; an update in it is moved to the new place first; when it cannot be moved the old folder stays whole.
    #[test]
    fn k0126_macos_old_cache_removed_once_and_keeps_an_update_in_progress() {
        let (home, _) = folders("c12");
        write(&home.join("Library/Caches/jp.ne.ibis.office/Update/0.9.0/ibisOffice.app/Contents/x"), b"unpacking");
        write(&home.join("Library/Caches/jp.ne.ibis.office/other"), b"o");
        assert!(migrate_mac_cache(&home));
        assert!(!home.join("Library/Caches/jp.ne.ibis.office").exists());
        assert_eq!(std::fs::read(home.join("Library/Caches/ibisOffice/Update/0.9.0/ibisOffice.app/Contents/x")).unwrap(), b"unpacking");
        assert!(migrate_mac_cache(&home), "nothing left to do");
        // A version that cannot be moved (the new Update is a file) keeps the old folder.
        let (home2, _) = folders("c12b");
        write(&home2.join("Library/Caches/jp.ne.ibis.office/Update/0.9.1/x"), b"x");
        write(&home2.join("Library/Caches/ibisOffice/Update"), b"a file");
        assert!(!migrate_mac_cache(&home2));
        assert!(home2.join("Library/Caches/jp.ne.ibis.office/Update/0.9.1/x").exists());
        let _ = std::fs::remove_dir_all(home.parent().unwrap());
        let _ = std::fs::remove_dir_all(home2.parent().unwrap());
    }
}
