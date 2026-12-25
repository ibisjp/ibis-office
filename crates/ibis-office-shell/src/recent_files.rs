// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Recently opened files, most recent first, for ファイル > 履歴.
//!
//! Kept in a text file with one path per line, under the user's application
//! data directory (`~/Library/Application Support/ibisOffice/recent-files.txt`
//! on macOS). A missing file is an empty list; one that cannot be
//! read just now is shown as one, and is not written over (`kept_file`).

use std::path::{Path, PathBuf};

use crate::kept_file;

/// How many files the list keeps.
pub(crate) const MAX_RECENT: usize = 20;

/// Where the list is stored, if the user's data directory is known.
fn store_path() -> Option<PathBuf> {
    // K0182: decided in one place (`app_data::recent_files_path`).
    crate::app_data::recent_files_path()
}

/// The stored list; empty if there is none or it cannot be read.
pub fn load() -> Vec<PathBuf> {
    load_entries().into_iter().map(|entry| entry.path).collect()
}

/// An item of the list: the path the app shows and opens, and the reference to the original file where the system hands a file over by something other than a path (K0170: an Android
/// content URI whose permission the app keeps, an iOS security-scoped bookmark, base64 of its data). With a reference, the file is edited and saved **in the original place**, never in
/// a copy the app made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub reference: Option<String>,
}

/// The stored items, most recent first (a line is `path`, or `path<TAB>reference`: a list written before references are read as it is).
pub fn load_entries() -> Vec<Entry> {
    let Some(store) = store_path() else { return Vec::new() };
    plain_entries(&kept_file::read_text(&store).ok().flatten().unwrap_or_default())
}

/// The items of the file's text. (A list stored with the extended-length form of Windows paths is read in the plain one.)
fn plain_entries(text: &str) -> Vec<Entry> {
    parse_entries(text).into_iter().map(|e| Entry { path: crate::plain_path::plain(&e.path), reference: e.reference }).collect()
}

/// The reference of the item for `path`, if it has one.
pub fn reference_of(path: &Path) -> Option<String> {
    load_entries().into_iter().find(|entry| entry.path == path).and_then(|entry| entry.reference)
}

/// What opening the item means for saving (K0170 P12): a reference means the original place; otherwise the path itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveTarget {
    Path(PathBuf),
    Reference(String),
}

/// Where the document opened from `entry` is saved: the reference when it has one (the original file), else its path. Never a path of a copy the app made for a reference.
pub fn save_target(entry: &Entry) -> SaveTarget {
    match &entry.reference {
        Some(reference) => SaveTarget::Reference(reference.clone()),
        None => SaveTarget::Path(entry.path.clone()),
    }
}

/// Put `path` first with the `reference` the system gave for the original file (the list keeps one reference per path; a later `add` of the same path keeps it).
pub fn add_with_reference(path: &Path, reference: &str) -> Vec<PathBuf> {
    let path = crate::plain_path::canonical(path).unwrap_or_else(|_| path.to_path_buf());
    let reference = (!reference.is_empty() && !reference.contains(['\n', '\r', '\t'])).then(|| reference.to_string());
    change_stored(move |entries| push_entry(entries, Entry { path: path.clone(), reference: reference.clone() }))
}

/// For the scenarios (the scenarios' own data folder): each starts with no file opened lately (what an earlier scenario opened or saved is a card in the next start window,
/// and a card takes the mouse events of its place: the hover of `start_window_k0131_*` never reached the window's root).
pub fn reset_for_test() {
    if let Some(store) = store_path() {
        let _ = std::fs::remove_file(store);
    }
}

/// Put `path` first in the stored list and return the new list.
pub fn add(path: &Path) -> Vec<PathBuf> {
    // The absolute path, so the same file opened from different working
    // directories is one entry.
    let path = crate::plain_path::canonical(path).unwrap_or_else(|_| path.to_path_buf());
    // The reference an earlier open of this path left stays with it.
    change_stored(move |entries| {
        let reference = entries.iter().find(|e| e.path == path).and_then(|e| e.reference.clone());
        push_entry(entries, Entry { path: path.clone(), reference });
    })
}

/// Remove only the history entry; never delete the user's file.
pub(crate) fn remove(path: &Path) -> Vec<PathBuf> {
    let path = path.to_path_buf();
    change_stored(move |entries| entries.retain(|entry| entry.path != path))
}

/// Change the stored list and return its paths (a change that cannot be written holds until it can: `kept_file`).
fn change_stored(change: impl Fn(&mut Vec<Entry>) + Send + Sync + 'static) -> Vec<PathBuf> {
    // A failure is not dropped silently (K0170 Q5): where the data folder is not known (a phone with no `HOME`) the log says so.
    let entries = change_entries(store_path().as_deref(), change).unwrap_or_else(|err| {
        log::warn!("recent files not saved: {err}");
        load_entries()
    });
    entries.into_iter().map(|e| e.path).collect()
}

/// Change the items of `store`, from what the file has now (another window or process may have added one), and return them (the reason in words when there is no place to write them or they cannot be written). One line
/// each, `path` or `path<TAB>reference`.
fn change_entries(store: Option<&Path>, change: impl Fn(&mut Vec<Entry>) + Send + Sync + 'static) -> Result<Vec<Entry>, String> {
    let Some(store) = store else { return Err("the data folder of the app is not known".into()) };
    let _ = kept_file::change(store, move |text| {
        let mut entries = plain_entries(text);
        change(&mut entries);
        let mut text = String::new();
        for entry in &entries {
            text.push_str(&kept_file::part(&entry.path.to_string_lossy(), &['\t', '\r']));
            if let Some(reference) = &entry.reference {
                text.push('\t');
                text.push_str(reference);
            }
            text.push('\n');
        }
        Some(text)
    });
    Ok(plain_entries(&kept_file::held(store).unwrap_or_default()))
}

fn parse_entries(text: &str) -> Vec<Entry> {
    let mut list = Vec::new();
    for line in text.lines().rev() {
        if !line.trim().is_empty() {
            let (path, reference) = match line.split_once('\t') {
                Some((path, reference)) => (path, Some(reference.to_string()).filter(|r| !r.is_empty())),
                None => (line, None),
            };
            push_entry(&mut list, Entry { path: PathBuf::from(kept_file::whole(path)), reference });
        }
    }
    list
}

/// Move or insert the item at the front, keeping at most [`MAX_RECENT`].
fn push_entry(list: &mut Vec<Entry>, entry: Entry) {
    list.retain(|e| e.path != entry.path);
    list.insert(0, entry);
    list.truncate(MAX_RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> Entry {
        Entry { path: path.into(), reference: None }
    }

    fn paths(list: &[Entry]) -> Vec<PathBuf> {
        list.iter().map(|e| e.path.clone()).collect()
    }

    /// K0170 KR3 (Q5): no data folder is an error that `save` logs, not a silent return; a folder that can be made is written.
    #[test]
    fn kr3_a_missing_store_is_an_error_that_is_logged_not_dropped() {
        assert!(change_entries(None, |list| list.push(entry("/a.docx"))).is_err());
        let dir = std::env::temp_dir().join(format!("ibis-k0170-kr3-{}", std::process::id())); // temp-ok: the unit test's own folder
        let store = dir.join("deep").join("recent-files.txt");
        change_entries(Some(&store), |list| list.extend([entry("/a.docx"), entry("/b.docx")])).unwrap();
        assert_eq!(paths(&parse_entries(&std::fs::read_to_string(&store).unwrap())), [PathBuf::from("/a.docx"), PathBuf::from("/b.docx")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// K0170 KM2 (the part that does not move the storage): a path that does not exist, or cannot be made absolute, is kept as it is (the list shows it greyed and the click says why).
    #[test]
    fn km2_a_path_that_cannot_be_made_absolute_is_kept_as_given() {
        let mut list = Vec::new();
        push_entry(&mut list, entry("/does/not/exist-k0170.docx"));
        assert_eq!(paths(&list), [PathBuf::from("/does/not/exist-k0170.docx")]);
        assert!(crate::plain_path::canonical(Path::new("/does/not/exist-k0170.docx")).is_err());
    }

    #[test]
    fn push_moves_to_front_without_duplicates() {
        let mut list = Vec::new();
        push_entry(&mut list, entry("/a.pptx"));
        push_entry(&mut list, entry("/b.pptx"));
        push_entry(&mut list, entry("/a.pptx"));
        assert_eq!(paths(&list), [PathBuf::from("/a.pptx"), PathBuf::from("/b.pptx")]);
    }

    #[test]
    fn push_keeps_the_most_recent() {
        let mut list = Vec::new();
        for i in 0..MAX_RECENT + 5 {
            push_entry(&mut list, entry(&format!("/{i}.pptx")));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0].path, PathBuf::from(format!("/{}.pptx", MAX_RECENT + 4)));
        assert_eq!(list[MAX_RECENT - 1].path, PathBuf::from("/5.pptx"));
    }

    #[test]
    fn parse_keeps_order_and_skips_blank_and_repeated_lines() {
        let list = parse_entries("/a.pptx\n\n/b.pptx\n/a.pptx\n");
        assert_eq!(paths(&list), [PathBuf::from("/a.pptx"), PathBuf::from("/b.pptx")]);
    }

    /// K0170 P08: an item keeps its reference in the line (`path<TAB>reference`); a line with a path only is read as before; a reference is not lost when the path is added again.
    #[test]
    fn p08_the_line_holds_the_reference_and_old_lines_are_read() {
        let text = "/c.pptx\tYm9va21hcms=\n/b.xlsx\tcontent://docs/doc%3A2\n/old.docx\n";
        let entries = parse_entries(text);
        assert_eq!(entries[0], Entry { path: "/c.pptx".into(), reference: Some("Ym9va21hcms=".into()) });
        assert_eq!(entries[1], Entry { path: "/b.xlsx".into(), reference: Some("content://docs/doc%3A2".into()) });
        assert_eq!(entries[2], Entry { path: "/old.docx".into(), reference: None });
        let dir = std::env::temp_dir().join(format!("ibis-k0170-p08-{}", std::process::id())); // temp-ok: the unit test's own folder
        let store = dir.join("recent-files.txt");
        let stored = entries.clone();
        change_entries(Some(&store), move |list| *list = entries.clone()).unwrap();
        assert_eq!(parse_entries(&std::fs::read_to_string(&store).unwrap()), stored);
        // A path with a tab is not read as a path and a reference.
        let store = dir.join("tab.txt");
        let odd = Entry { path: "/a\tb\nc.docx".into(), reference: Some("r".into()) };
        let kept = odd.clone();
        assert_eq!(change_entries(Some(&store), move |list| push_entry(list, kept.clone())).unwrap(), [odd.clone()]);
        assert_eq!(parse_entries(&std::fs::read_to_string(&store).unwrap()), [odd]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// K0170 P12: opening an item saves to its original reference, never to the path of a copy the app holds; an item with no reference saves to its path.
    #[test]
    fn p12_an_item_with_a_reference_saves_to_the_original() {
        let with = Entry { path: "/data/user/0/app/files/opened/1/a.docx".into(), reference: Some("content://docs/doc%3A9".into()) };
        assert_eq!(save_target(&with), SaveTarget::Reference("content://docs/doc%3A9".into()));
        let without = Entry { path: "/Users/a/a.docx".into(), reference: None };
        assert_eq!(save_target(&without), SaveTarget::Path("/Users/a/a.docx".into()));
    }

    fn app_source(file: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// K0170 P08/P09 (the part the source shows): each phone app keeps the original of a file it opened across restarts: Android its content URI with a lasting permission, iOS a bookmark.
    /// The save goes to the original resolved from that record when the in-memory map is empty (a restarted app).
    #[test]
    fn p08_p09_the_originals_are_kept_across_restarts() {
        // The phone apps' code is in apps/, which the public tree leaves out: skipped there.
        let Some(java) = ibis_doc_model::test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java") else { return };
        assert!(java.contains("takePersistableUriPermission") && java.contains("getSharedPreferences(ORIGINALS_PREFS") && java.contains("Uri uri = originalOf(localPath);"));
        let ios = ibis_doc_model::test_fixture::app_text("apps/ios/main.m").expect("apps/ is here");
        assert!(ios.contains("bookmarkDataWithOptions") && ios.contains("URLByResolvingBookmarkData") && ios.contains("NSURL *url = IbisOriginalOf(localPath);"));
    }

    /// K0170 P07 (the user's decision: the original file is edited directly): the working copy is a temporary file while the document is open, not a substitute for the original. Each open makes
    /// it again from the original (the recent list too: the old copy is never opened), a copy that cannot be made says why, and the copy is deleted when the document is closed.
    #[test]
    fn p07_the_copy_is_temporary_and_made_from_the_original_at_each_open() {
        // The phone apps' side (apps/, which the public tree leaves out: skipped there; the shell's side below is checked everywhere): each makes the copy
        // again from the original and releases it; the copy path is named by the original (a hash); at the start the copies of an earlier run are deleted
        // (once per process, so a re-created screen with a document open keeps its copy), the originals stay.
        if let Some(java) = ibis_doc_model::test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java") {
            let ios = ibis_doc_model::test_fixture::app_text("apps/ios/main.m").expect("apps/ is here");
            assert!(java.contains("public String refreshFromOriginal") && java.contains("public void releaseWorkingCopy") && java.contains("getContentResolver().openInputStream(uri)"));
            assert!(ios.contains("int ibis_ios_refresh_from_original") && ios.contains("void ibis_ios_release_working_copy") && ios.contains("dataWithContentsOfURL:url"));
            assert!(java.contains("originalHash(uri)") && ios.contains("CC_SHA1") && ios.contains("static NSString *IbisKey"));
            assert!(java.contains("private static String key(String path)") && java.contains("getCanonicalPath()") && java.contains("sweepWorkingCopies();") && java.contains("workingCopiesSwept") && java.contains("deleteTree(new File(getFilesDir(), \"opened\"))"));
            assert!(ios.contains("removeItemAtPath:[docs stringByAppendingPathComponent:@\"opened\"]"));
            assert!(ios.find("removeItemAtPath:[docs stringByAppendingPathComponent:@\"opened\"]").unwrap() < ios.find("[[IbisViewController alloc] init]").unwrap());
        }
        // Every open from the user's side (the recent list included) goes through the refresh, before the document is opened and not at all when it cannot be read.
        let guard = app_source("crates/ibis-office-shell/src/open_guard.rs");
        let refresh = guard.find("working_copy::refresh_from_original(&path)").expect("open_path_or_raise refreshes the copy");
        assert!(refresh < guard.find("self.open_path(path, None, window, cx)").unwrap());
        assert!(guard.contains("shell.open-original-unreadable"));
        // The copy goes when the document is closed.
        assert!(app_source("crates/ibis-office-shell/src/editor.rs").contains("crate::working_copy::release(&path)"));
        // A window closed by its own button releases the copy too.
        assert!(app_source("crates/ibis-office-shell/src/editor.rs").contains("goes with the window"));
        // The reason is a sentence of the user's language, in every language.
        for lang in ibis_office_base::i18n::Language::ALL.iter().map(|l| l.code()) {
            let tsv = app_source(&format!("crates/ibis-office-base/i18n/{lang}/shell.tsv"));
            assert!(tsv.lines().any(|l| l.starts_with("shell.open-original-unreadable\t")), "{lang}");
        }
    }
}
