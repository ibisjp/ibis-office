// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The folder of the user's data of one process of the scenarios: `<parent>/run-<process id>`. Two runs at the same time shared one settings file, and what one of them set or took away failed the
//! other's scenarios (2026-12-16: `issue273_t10_t92`, `issue273_t59`).
//!
//! Beside the folder lies `run-<process id>.lock`, locked as long as the process lives: the system lets it go however the process ends, so a lock that can be had means that nobody uses the folder
//! (a process id alone does not say so: the system gives it again).

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

const PREFIX: &str = "run-";

pub(crate) struct RunFolder {
    dir: PathBuf,
    lock_path: PathBuf,
    lock: Option<File>,
}

impl RunFolder {
    /// The folder `run-<id>` under `parent`, empty and held for this process; what ended runs left is taken away first.
    pub(crate) fn take(parent: &Path, id: u32) -> std::io::Result<Self> {
        std::fs::create_dir_all(parent)?;
        remove_ended(parent);
        let name = format!("{PREFIX}{id}");
        let (dir, lock_path) = (parent.join(&name), parent.join(format!("{name}.lock")));
        let lock = loop {
            let file = OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path)?;
            file.lock()?;
            // Another run may have taken the file away between the opening and the lock: then the lock is on a file that is gone.
            if lock_path.exists() {
                break file;
            }
        };
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, lock_path, lock: Some(lock) })
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The end of the run: this folder only. One that cannot be removed now (a file still open) stays with its lock file, for the next run.
    pub(crate) fn remove(&mut self) {
        if std::fs::remove_dir_all(&self.dir).is_ok() {
            let _ = std::fs::remove_file(&self.lock_path);
        }
        self.lock = None;
    }
}

/// Takes away the folders of the runs that have ended: those whose lock can be had.
fn remove_ended(parent: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let lock_path = entry.path();
        let is_lock = entry.file_name().to_str().is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".lock"));
        if !is_lock {
            continue;
        }
        let Ok(file) = OpenOptions::new().write(true).open(&lock_path) else { continue };
        if file.try_lock().is_err() {
            continue;
        }
        let dir = lock_path.with_extension("");
        // The lock file last: a folder without one would never be taken away.
        if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
            let _ = std::fs::remove_file(&lock_path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parent(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-out").join(format!("scenario-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn two_runs_have_two_folders_and_each_takes_away_its_own() {
        let parent = parent("two");
        let mut a = RunFolder::take(&parent, 1).unwrap();
        std::fs::write(a.dir().join("settings.txt"), "a").unwrap();
        let mut b = RunFolder::take(&parent, 2).unwrap();
        assert_ne!(a.dir(), b.dir());
        assert!(a.dir().join("settings.txt").exists(), "the folder of a run that goes on is kept");
        assert_eq!(std::fs::read_dir(b.dir()).unwrap().count(), 0);
        b.remove();
        assert!(a.dir().exists() && !b.dir().exists() && !b.lock_path.exists());
        a.remove();
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(), 0, "nothing is left");
        std::fs::remove_dir(&parent).unwrap();
    }

    #[test]
    fn what_an_ended_run_left_is_taken_away_and_nothing_else() {
        let parent = parent("ended");
        let ended = RunFolder::take(&parent, 1).unwrap();
        std::fs::write(ended.dir().join("settings.txt"), "old").unwrap();
        drop(ended); // As a run that was stopped: no `remove`, the system lets the lock go.
        std::fs::write(parent.join("k0114-registry-before.txt"), "kept").unwrap();
        std::fs::create_dir(parent.join("run-by-hand")).unwrap();
        let mut next = RunFolder::take(&parent, 2).unwrap();
        assert!(!parent.join("run-1").exists() && !parent.join("run-1.lock").exists());
        assert!(parent.join("k0114-registry-before.txt").exists() && parent.join("run-by-hand").exists(), "what is not a run's is kept");
        next.remove();
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn a_folder_of_the_same_number_starts_empty() {
        let parent = parent("same");
        std::fs::create_dir_all(parent.join("run-1")).unwrap();
        std::fs::write(parent.join("run-1/settings.txt"), "old").unwrap();
        let mut run = RunFolder::take(&parent, 1).unwrap();
        assert_eq!(std::fs::read_dir(run.dir()).unwrap().count(), 0);
        run.remove();
        std::fs::remove_dir_all(&parent).unwrap();
    }
}
