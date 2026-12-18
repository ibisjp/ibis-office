// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! T27 of `tasks/doc/test-design/kept-files.md`: an automatic recovery file never takes the place of another one. The names are `<document>_autorecover_<number>`, and the numbers of a process
//! begin at 1: the file an earlier run left when it crashed, or that of another process with a document of the same name, may have the very name this one would take.

use std::path::{Path, PathBuf};

use ibis_formats::Kind;

use crate::shell::autorecover::{AutoRecoverConfig, load_autorecover_config, save_autorecover_config};
use crate::shell::scenario::Scenario;

use super::scenario_fix::issue27_make_edit;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::autorecover_t27_the_file_an_earlier_run_left_stays", the_file_an_earlier_run_left_stays),
        ("shell::autorecover_t27_another_process_keeps_its_file", another_process_keeps_its_file),
        ("shell::autorecover_t27_discarding_keeps_the_others", discarding_keeps_the_others),
        ("shell::autorecover_t27_only_the_files_own_older_snapshot_goes", only_the_files_own_older_snapshot_goes),
    ]
}

const KINDS: [(Kind, &str); 3] = [(Kind::Document, "test/editing/docx-report.docx"), (Kind::Workbook, "test/editing/xlsx-sales.xlsx"), (Kind::Presentation, "test/editing/pptx-plan.pptx")];

/// The recovery files go to a folder of the scenario's own; the settings are put back at its end.
struct Folder {
    dir: PathBuf,
    before: AutoRecoverConfig,
}

impl Folder {
    fn new(name: &str) -> Self {
        let dir = crate::shell::scenario::repo_root().join("target/scenario-input").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let before = load_autorecover_config();
        save_autorecover_config(&AutoRecoverConfig { enabled: true, interval_minutes: 5, keep_last_unsaved: true, custom_location: Some(dir.clone()) });
        Self { dir, before }
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        save_autorecover_config(&self.before);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A new file with an edit in it.
fn edited(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(kind, window, cx));
    s.settle();
    issue27_make_edit(&mut s, kind);
    if kind == Kind::Workbook {
        // What is typed into a cell is an edit of the book once it is confirmed.
        s.key("enter");
    }
    s.settle();
    s
}

fn snapshot(s: &mut Scenario) -> PathBuf {
    s.update(|e, _, _| e.write_autorecover_snapshot()).expect("the snapshot is written")
}

/// The file of an earlier run (another document's contents) under the name a process takes first for the file open in `s`.
fn left_behind(s: &mut Scenario, contents: &str) -> (PathBuf, Vec<u8>) {
    let first = snapshot(s);
    let number = s.with(|e, _| e.file_id);
    assert!(first.file_stem().unwrap().to_string_lossy().ends_with(&format!("_autorecover_{number}")), "the first number tried is the process's own: {}", first.display());
    s.update(|e, _, _| e.cleanup_active_autorecover_file());
    assert!(!first.exists());
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join(contents)).unwrap();
    std::fs::write(&first, &bytes).unwrap();
    (first, bytes)
}

fn listed(s: &mut Scenario) -> Vec<PathBuf> {
    s.update(|e, _, cx| e.open_recover_unsaved(cx));
    let entries: Vec<PathBuf> = s.with(|e, _| e.recover_unsaved.as_ref().unwrap().entries.iter().map(|e| e.path.clone()).collect());
    s.update(|e, _, cx| {
        e.recover_unsaved = None;
        cx.notify();
    });
    entries
}

fn same(path: &Path, bytes: &[u8]) -> bool {
    std::fs::read(path).is_ok_and(|now| now == bytes)
}

fn the_file_an_earlier_run_left_stays() {
    let folder = Folder::new("autorecover-left");
    for (kind, contents) in KINDS {
        let mut s = edited(kind);
        let (left, bytes) = left_behind(&mut s, contents);
        let mine = snapshot(&mut s);
        assert!(same(&left, &bytes), "{kind:?}: the earlier run's file was written over");
        assert_ne!(mine, left, "{kind:?}");
        // The same file each time, not one more at each interval.
        issue27_make_edit(&mut s, kind);
        assert_eq!(snapshot(&mut s), mine, "{kind:?}");
        assert_eq!(folder.names().len(), 2, "{kind:?}: {:?}", folder.names());
        // Both are in the recovery panel, but not a name taken for a snapshot that is being written.
        let empty = folder.dir.join(format!("x_autorecover_1.{}", mine.extension().unwrap().to_string_lossy()));
        std::fs::write(&empty, b"").unwrap();
        let mut shown = listed(&mut s);
        shown.sort();
        let mut both = vec![left.clone(), mine.clone()];
        both.sort();
        assert_eq!(shown, both, "{kind:?}");
        std::fs::remove_file(&empty).unwrap();
        // Closing the file takes its own one away and leaves the other, which opens.
        s.update(|e, window, cx| e.force_close_file(window, cx));
        s.settle();
        assert!(!mine.exists() && same(&left, &bytes), "{kind:?}: {:?}", folder.names());
        s.update(|e, window, cx| {
            e.open_recover_unsaved(cx);
            e.open_recovered_entry(0, window, cx);
        });
        s.settle();
        assert!(s.with(|e, _| e.is_recovered && e.has_document), "{kind:?}: the earlier run's file opens");
        s.update(|e, window, cx| e.force_close_file(window, cx));
        assert_eq!(folder.names(), Vec::<String>::new(), "{kind:?}: let go, the recovered file goes too");
    }
}

fn another_process_keeps_its_file() {
    let folder = Folder::new("autorecover-other");
    for (kind, contents) in KINDS {
        let mut s = edited(kind);
        let first = snapshot(&mut s);
        // Another process has the name by now (this one's file was deleted from its recovery panel, then the name was free).
        let bytes = std::fs::read(crate::shell::scenario::repo_root().join(contents)).unwrap();
        std::fs::write(&first, &bytes).unwrap();
        issue27_make_edit(&mut s, kind);
        let mine = snapshot(&mut s);
        assert!(mine != first && same(&first, &bytes), "{kind:?}: the other process's file was written over");
        s.update(|e, window, cx| e.force_close_file(window, cx));
        assert!(!mine.exists() && same(&first, &bytes), "{kind:?}: {:?}", folder.names());
        std::fs::remove_file(&first).unwrap();
        drop(s);

        // The same when the file is closed with no snapshot in between.
        let mut s = edited(kind);
        let mine = snapshot(&mut s);
        std::fs::write(&mine, &bytes).unwrap();
        s.update(|e, window, cx| e.force_close_file(window, cx));
        assert!(same(&mine, &bytes), "{kind:?}: the other process's file was taken away");
        std::fs::remove_file(&mine).unwrap();
    }
}

fn discarding_keeps_the_others() {
    let folder = Folder::new("autorecover-discard");
    for (kind, contents) in KINDS {
        let mut s = edited(kind);
        let (left, bytes) = left_behind(&mut s, contents);
        let mine = snapshot(&mut s);
        s.update(|e, window, cx| e.confirm_discard_and_close(window, cx));
        let names = folder.names();
        assert!(!mine.exists() && same(&left, &bytes), "{kind:?}: {names:?}");
        assert_eq!(names.iter().filter(|n| n.starts_with("Unsaved_")).count(), 1, "{kind:?}: {names:?}");
        for name in names {
            std::fs::remove_file(folder.dir.join(name)).unwrap();
        }
    }
}

/// A changed folder leaves no second snapshot of the same file behind; the snapshot of another file the window showed before is not this file's to take away.
fn only_the_files_own_older_snapshot_goes() {
    let folder = Folder::new("autorecover-moved");
    let other = folder.dir.join("other");
    for (kind, _) in KINDS {
        let mut s = edited(kind);
        let first = snapshot(&mut s);
        save_autorecover_config(&AutoRecoverConfig { enabled: true, interval_minutes: 5, keep_last_unsaved: true, custom_location: Some(other.clone()) });
        let moved = snapshot(&mut s);
        assert!(!first.exists() && moved.exists() && moved.parent() == Some(other.as_path()), "{kind:?}");
        save_autorecover_config(&AutoRecoverConfig { enabled: true, interval_minutes: 5, keep_last_unsaved: true, custom_location: Some(folder.dir.clone()) });
        // The window shows another file by now.
        s.update(|e, _, _| e.file_id += 1_000_000);
        let next = snapshot(&mut s);
        assert!(moved.exists() && next.exists(), "{kind:?}: the snapshot of the file shown before was taken away");
        s.update(|e, _, _| e.cleanup_active_autorecover_file());
        assert!(moved.exists() && !next.exists(), "{kind:?}");
        std::fs::remove_file(&moved).unwrap();
    }
}
