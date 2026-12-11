// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0170 (design `tasks/doc/test-design/K0170-recent-files-ios.md`; the numbers KS1... KD2 are that document's): a file that has been opened is first in the recent files when the
//! window goes back to the start view, however it was opened (the picker, the recent list, a drop, the launch, a password, another window). Run on the desktop's scenario runner:
//! the phones' own pickers (`UIDocumentPicker`, `ACTION_OPEN_DOCUMENT`) are what the devices are for (`KX1`...`KX6`), and nothing here is proof of them.
use super::{Scenario, button_probe as buttons};
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0170_ks1_open_by_the_picker_puts_the_file_first", ks1),
        ("shell::k0170_ks2_open_from_the_recent_list_moves_it_first", ks2),
        ("shell::k0170_ks3_dropped_file_goes_first", ks3),
        ("shell::k0170_ks4_launch_path_and_url_go_first", ks4),
        ("shell::k0170_ks5_handed_over_path_goes_first", ks5),
        ("shell::k0170_ks6_a_file_opened_in_another_window_is_first_after_back_to_start", ks6),
        ("shell::k0170_ks7_password_file_goes_first", ks7),
        ("shell::k0170_ks8_a_vanished_file_leaves_the_list_and_comes_back", ks8),
        ("shell::k0170_kd1_the_start_view_draws_the_new_first_row", kd1),
        ("shell::k0170_kd2_a_new_file_first_saved_is_first", kd2),
    ]
}

/// A fixture of `test/editing`, copied under a name of this test's own in the scenarios' folder (a file of the repository is not to be listed as the user's).
fn file(name: &str) -> PathBuf {
    let from = ibis_doc_model::test_fixture::require(&format!("editing/{name}"));
    let dir = std::env::temp_dir().join(format!("ibis-k0170-{}", std::process::id())); // temp-ok: the scenario's own copies, removed by the OS
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join(name);
    std::fs::copy(from, &to).unwrap();
    crate::shell::plain_path::canonical(&to).unwrap()
}

fn start() -> Scenario {
    crate::shell::recent_files::reset_for_test();
    let mut s = Scenario::start_view();
    s.size(1100., 800.);
    s.settle();
    s
}

/// The file is opened in the window (the window is still the start window, so the file replaces it), and the window goes back to the start view as a phone's does.
fn back(s: &mut Scenario) -> Vec<PathBuf> {
    s.wait(600);
    assert!(s.with(|e, _| e.has_document && !e.loading), "the file is open");
    s.update(|e, w, cx| e.back_to_start_on(true, w, cx));
    s.wait(300);
    assert!(!s.with(|e, _| e.has_document), "back at the start view");
    s.with(|e, _| e.recent_files.clone())
}

fn first(list: &[PathBuf]) -> Option<&Path> {
    list.first().map(PathBuf::as_path)
}

fn open_with_path(s: &mut Scenario, path: &Path) {
    let path = path.to_path_buf();
    s.update(move |e, w, cx| e.open_path(path, None, w, cx));
}

fn open_from_list(s: &mut Scenario, path: &Path) {
    let path = path.to_path_buf();
    s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx));
}

/// KS1: File > Open (the picker's answer is a path, handed to `open_path_or_raise` as `open_file_local` does) for the three formats: the file is first.
fn ks1() {
    for name in ["docx-report.docx", "pptx-comment-newline-enter.pptx", "enc-excel.xlsm"].iter().filter(|n| !n.starts_with("enc-")) {
        let path = file(name);
        let mut s = start();
        open_from_list(&mut s, &path);
        let list = back(&mut s);
        assert_eq!(first(&list), Some(path.as_path()), "{name}: {list:?}");
        assert_eq!(crate::shell::recent_files::load().first(), Some(&path), "{name}: the stored list too");
    }
    // The spreadsheet: any .xlsx of the editing folder.
    let xlsx = std::fs::read_dir(ibis_doc_model::test_fixture::require("editing"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "xlsx") && std::fs::metadata(p).map(|m| m.len() < 400_000).unwrap_or(false))
        .expect("an .xlsx in test/editing");
    let path = file(xlsx.file_name().unwrap().to_str().unwrap());
    let mut s = start();
    open_from_list(&mut s, &path);
    let list = back(&mut s);
    assert_eq!(first(&list), Some(path.as_path()), "xlsx: {list:?}");
}

/// KS2: A, then B, then A again from the recent list: A first, B second, once each.
fn ks2() {
    let (a, b) = (file("docx-report.docx"), file("pptx-comment-newline-enter.pptx"));
    let mut s = start();
    open_with_path(&mut s, &a);
    assert_eq!(first(&back(&mut s)), Some(a.as_path()));
    open_from_list(&mut s, &b);
    let list = back(&mut s);
    assert_eq!(list, [b.clone(), a.clone()], "B first, A second");
    open_from_list(&mut s, &a);
    let list = back(&mut s);
    assert_eq!(list, [a.clone(), b.clone()], "A moves first, nothing twice");
}

/// KS3: a file dropped on the window: first. (A drop opens the file in a window of its own where this one has a document, in this window where it has none.)
fn ks3() {
    let path = file("docx-report.docx");
    let mut s = start();
    s.drop_files((500., 400.), vec![path.clone()]);
    s.wait(800);
    // Where the drop opened it (this window, or a window of its own) does not matter: the stored list has it first.
    let list = crate::shell::recent_files::load();
    assert_eq!(first(&list), Some(path.as_path()), "{list:?}");
}

/// KS4: the path the app is launched with, and an `file://` URL with `%20` and Japanese in the name (`on_open_urls` goes through `url_path`): first.
fn ks4() {
    let path = file("docx-report.docx");
    let mut s = start();
    open_with_path(&mut s, &path);
    let list = back(&mut s);
    assert_eq!(first(&list), Some(path.as_path()), "the launch's path: {list:?}");
    // A name with a space and Japanese letters, given as the OS gives it (percent-escaped).
    let dir = path.parent().unwrap().join("日本語 の 名前");
    std::fs::create_dir_all(&dir).unwrap();
    let named = dir.join("報告 書.docx");
    std::fs::copy(&path, &named).unwrap();
    let named = crate::shell::plain_path::canonical(&named).unwrap();
    let escaped: String = named.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'/' || b == b'.' || b == b'-' || b == b'_' { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let decoded = crate::url_path(&format!("file://{escaped}")).expect("a file URL");
    assert_eq!(decoded, named, "the URL is read back to the path");
    drop(s);
    let mut s = start();
    open_with_path(&mut s, &decoded);
    let list = back(&mut s);
    assert_eq!(first(&list), Some(named.as_path()), "the URL's path: {list:?}");
}

/// KS6 (H4): a file another window opened is in the stored list, and the window that goes back to the start view reads the stored list again, so it is first there (the list this window
/// had in memory was made before).
fn ks6() {
    let (a, b) = (file("docx-report.docx"), file("pptx-comment-newline-enter.pptx"));
    let mut s = start();
    open_with_path(&mut s, &a);
    s.wait(600);
    // The other window records B (its `open_read`'s `add`) while this window shows A.
    crate::shell::recent_files::add(&b);
    s.update(|e, w, cx| e.back_to_start_on(true, w, cx));
    s.wait(300);
    let list = s.with(|e, _| e.recent_files.clone());
    assert_eq!(list, [b, a], "the start view has what the other window recorded");
}

/// KS7: a password file (`enc-ppt.pptx`, password `ibis123`) once its password is given: first.
fn ks7() {
    let path = file("enc-ppt.pptx");
    let mut s = start();
    open_from_list(&mut s, &path);
    s.wait(500);
    s.update(|e, w, cx| e.give_password("ibis123", w, cx));
    let list = back(&mut s);
    assert_eq!(first(&list), Some(path.as_path()), "{list:?}");
}

/// KS8: a file opened and then gone is not a row that stays unexplained: the row is greyed (`recent_exists` false) and a click tells why; opened again it is first.
fn ks8() {
    let (a, b) = (file("docx-report.docx"), file("pptx-comment-newline-enter.pptx"));
    let mut s = start();
    open_with_path(&mut s, &a);
    let _ = back(&mut s);
    std::fs::remove_file(&a).unwrap();
    open_from_list(&mut s, &b);
    let _ = back(&mut s);
    s.update(|e, _, cx| {
        e.recent_exists.clear();
        cx.notify();
    });
    s.wait(300);
    assert_eq!(s.with(|e, _| e.recent_exists.get(&a).copied()), Some(false), "the vanished file is found to be gone");
    std::fs::copy(ibis_doc_model::test_fixture::require("editing/docx-report.docx"), &a).unwrap();
    open_from_list(&mut s, &a);
    let list = back(&mut s);
    assert_eq!(first(&list), Some(a.as_path()), "opened again, it is first: {list:?}");
}

/// KD1: the start view's drawn rows (not only the editor's list): after A and then B, the rows are B and A (the row's actions button is drawn for each).
fn kd1() {
    let _probe = buttons::Probe::new();
    let (a, b) = (file("docx-report.docx"), file("pptx-comment-newline-enter.pptx"));
    let mut s = start();
    open_with_path(&mut s, &a);
    let _ = back(&mut s);
    s.update(|_, _, cx| cx.notify());
    s.screenshot("kd1-one");
    assert!(buttons::bounds("row-actions-0").is_some(), "one row is drawn");
    assert!(buttons::bounds("row-actions-1").is_none());
    open_from_list(&mut s, &b);
    let list = back(&mut s);
    s.update(|_, _, cx| cx.notify());
    s.screenshot("kd1-two");
    assert_eq!(list, [b, a]);
    assert!(buttons::bounds("row-actions-1").is_some(), "two rows are drawn");
    assert!(buttons::bounds("row-actions-2").is_none());
}

/// KD2: a new file saved for the first time: first. (The save is `save.rs`'s `add`.)
fn kd2() {
    let mut s = start();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s.wait(300);
    let path = std::env::temp_dir().join(format!("ibis-k0170-save-{}.docx", std::process::id())); // temp-ok: the scenario's own file
    let target = path.clone();
    s.update(move |e, w, _| e.save_to(target, w).expect("saved"));
    s.wait(600);
    let saved = crate::shell::plain_path::canonical(&path).unwrap();
    assert_eq!(crate::shell::recent_files::load().first(), Some(&saved));
    let _ = std::fs::remove_file(&path);
}

/// KS5: a path handed over by a second start (`single_instance::Request::Open`) is opened by `open_path_from_launch`, and that goes to the same `open_path` KS1 to KS4 run (a window that is
/// replaceable, or a new window's `open_path`; a file already open only raises its window, which was added when it was opened). The hand-over's own wire is tested in `single_instance`
/// (the received requests equal the sent). Source reading: the receiving loop of `lib.rs` and `open_path_with` of `app.rs`.
fn ks5() {
    let lib = include_str!("../../lib.rs");
    assert!(lib.contains("single_instance::Request::Open(path) => open_path_from_launch(path, cx)"), "a handed-over path goes to open_path_from_launch");
    let app = include_str!("../../../../ibis-office-shell/src/app.rs");
    let at = app.find("fn open_path_with(path").expect("open_path_with");
    let body = &app[at..app.len().min(at + 2000)];
    let end = body.find("\n}\n").unwrap_or(body.len());
    let body = &body[..end];
    assert!(body.contains("raise_if_open("), "a file that is open already raises its window");
    assert!(body.matches(".open_path(").count() >= 2, "a replaceable window and a new window both open by open_path (where the recent list is updated)");
    assert!(app.contains("pub fn open_path_from_launch(path: std::path::PathBuf, cx: &mut App) {\n    open_path_with(path, true, cx);"), "the launch goes through open_path_with");
}
