// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #352 (design: `tasks/doc/test-design/issue-352.md`; T07 to T09): a PDF with an open password asks for it in the same window as the other protected files (#347),
//! refuses a wrong one, and opens with the user's or the owner's password as the PDF window (the pages as the clear file has them).
use crate::shell::scenario::{Scenario, button_probe as buttons};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue352_t07_the_start_window_asks_for_the_password_of_a_pdf", t07),
        ("shell::issue352_t07_t08_wrong_asks_again_right_opens_the_pdf_window_cancel_goes_back", t08),
        ("shell::issue352_t10_what_the_password_does_not_allow_is_grey_and_refused", rights),
        ("shell::issue352_t11_a_copy_of_a_protected_pdf_is_the_file_as_it_was", copy_is_encrypted),
        ("shell::issue352_t01_every_method_asks_refuses_a_wrong_password_and_opens", methods),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ibis-pdf/tests/fixtures/password").join(name)
}

fn start_with(name: &'static str) -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    let path = fixture(name);
    s.update(move |e, window, cx| e.open_path_or_raise(path, window, cx));
    s.wait(500);
    s
}

fn give(s: &mut Scenario, password: &str) {
    let password = password.to_string();
    s.update(move |e, window, cx| e.give_password(&password, window, cx));
    s.wait(500);
}

/// T07: the start window opens a PDF with a password: the password window is painted and modal (before, nothing showed and the warning said "PDF requires a password to open").
fn t07() {
    let _probe = buttons::Probe::new();
    let mut s = start_with("aes-256.pdf");
    s.screenshot("pdf-password-start");
    let state = s.with(|e, _| (e.password_dialog_open(), e.dialog_is_modal(), e.has_document, e.loading));
    assert!(state.0, "the password window is asked for: {state:?}");
    assert!(buttons::bounds("password-ok").is_some(), "painted over the start view");
    assert!(state.1, "modal");
}

/// T07, T08: a wrong password says so and asks again; the right one (the user's, and in another window the owner's) opens the PDF with its page; Cancel goes back to the start view.
fn t08() {
    for password in ["user1", "own1"] {
        let mut s = start_with("rc4-128.pdf");
        assert!(s.with(|e, _| e.password_dialog_open()), "asked");
        give(&mut s, "nope");
        assert!(s.with(|e, _| e.password_dialog_open() && e.password_dialog_has_error() && !e.has_document), "a wrong password says so and asks again");
        give(&mut s, password);
        assert!(s.with(|e, _| !e.password_dialog_open() && e.has_document), "{password} opens the PDF");
        let pages = s.with(|e, _| e.presentation().slides.len());
        assert_eq!(pages, 1, "its page is there");
    }
    let mut s = start_with("rc4-128.pdf");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.password_dialog_open() && !e.has_document && !e.loading), "cancelled: the start view, nothing opened");
}

/// T01: every method (RC4 40 and 128 bit, AES 128 and 256 bit, a Japanese password) asks, refuses a wrong password as one, opens with the right one; a file only the owner restricts opens at once.
fn methods() {
    let mut failures = Vec::new();
    for (name, password) in [("rc4-40.pdf", "user1"), ("rc4-128.pdf", "user1"), ("aes-128.pdf", "user1"), ("aes-256.pdf", "user1"), ("aes-256-japanese.pdf", "ぱすわーど１")] {
        let path = fixture(name);
        let asked = crate::shell::read_file::read_file(&path).err();
        if asked.as_deref() != Some(crate::shell::read_file::NEEDS_PASSWORD) {
            failures.push(format!("{name}: no password asked for ({asked:?})"));
        }
        let wrong = crate::shell::read_file::read_file_with(&path, Some("nope")).err();
        if wrong.as_deref() != Some(crate::shell::read_file::WRONG_PASSWORD) {
            failures.push(format!("{name}: a wrong password is not refused as one ({wrong:?})"));
        }
        if let Err(e) = crate::shell::read_file::read_file_with(&path, Some(password)) {
            failures.push(format!("{name}: the password does not open it ({e})"));
        }
    }
    for name in ["rc4-128-owner-only.pdf", "aes-256-owner-only.pdf"] {
        if let Err(e) = crate::shell::read_file::read_file(&fixture(name)) {
            failures.push(format!("{name}: a file only the owner restricts asked or failed ({e})"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn open_with(name: &'static str, password: &str) -> Scenario {
    let mut s = start_with(name);
    give(&mut s, password);
    assert!(s.with(|e, _| e.has_document), "{name} opened with {password}");
    s
}

fn clipboard(s: &mut Scenario) -> Option<String> {
    s.with_app(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
}

/// T10: opened with the user password, a PDF that does not allow printing and copying has Copy and Print grey, says so when they are asked for, and puts nothing on the clipboard;
/// opened with the owner password the same file copies and prints (Print is not grey).
fn rights() {
    for name in ["restricted-aes-256.pdf", "restricted-rc4-128.pdf"] {
        let mut s = open_with(name, "user1");
        s.menu("edit.select-all");
        assert_eq!(s.menu_state("edit.copy").map(|m| m.0), Some(false), "{name}: copy is grey");
        assert_eq!(s.menu_state("file.print").map(|m| m.0), Some(false), "{name}: print is grey");
        // The menu item is grey (a click on it is refused); the key does nothing (the copy itself is refused with a word too, `copy_selection`).
        s.key(if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" });
        s.settle();
        assert_eq!(clipboard(&mut s), None, "{name}: nothing copied");
        s.update(|e, window, cx| e.print(window, cx));
        let status = s.with(|e, _| e.status.clone().map(|t| t.to_string()).unwrap_or_default());
        assert!(status.contains("PDF") && (status.contains("print") || status.contains("印刷")), "{name}: says printing is not allowed: {status:?}");
        drop(s);
        let mut s = open_with(name, "own1");
        s.menu("edit.select-all");
        assert_eq!(s.menu_state("edit.copy").map(|m| m.0), Some(true), "{name}: the owner copies");
        assert_eq!(s.menu_state("file.print").map(|m| m.0), Some(true), "{name}: the owner prints");
        s.menu("edit.copy");
        assert_eq!(clipboard(&mut s).as_deref(), Some("Password text 0352"), "{name}: copied");
    }
}

/// T11: a copy saved, and the PDF written by 書き出し, of a protected PDF are the file as it was read (encrypted: the same password opens them).
fn copy_is_encrypted() {
    let mut s = open_with("aes-256.pdf", "user1");
    let original = std::fs::read(fixture("aes-256.pdf")).unwrap();
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue352-copies");
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("copy.pdf");
    s.with(|e, _| e.copy_to(&copy)).expect("a copy");
    assert_eq!(std::fs::read(&copy).unwrap(), original, "the copy is the file as it was");
    let out = dir.join("export.pdf");
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("a job");
    job().expect("written");
    assert_eq!(std::fs::read(&out).unwrap(), original, "so is the exported PDF");
    assert!(crate::shell::read_file::read_file(&copy).err().as_deref() == Some(crate::shell::read_file::NEEDS_PASSWORD), "it asks for the password again");
    let _ = std::fs::remove_dir_all(&dir);
}
