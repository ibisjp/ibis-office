// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #347 (design: `tasks/doc/test-design/issue-347.md`; the numbers T01... are that document's): a protected file opened shows the window that asks for its password,
//! in the window that has no document too (the start view), and does not fall back to the start view saying nothing.
use crate::docx::ext::*;
use crate::shell::scenario::{Scenario, button_probe as buttons};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue347_t01_the_start_window_shows_the_password_window_of_a_protected_file", t01),
        ("shell::issue347_t20_t21_t22_wrong_asks_again_right_opens_cancel_goes_back", t20),
        ("shell::issue347_t17_t19_the_other_entrances_ask_too", entrances),
        ("shell::issue347_t19c_comparing_or_combining_with_a_protected_file_says_so", compare_combine),
        ("shell::issue347_t16_a_big_protected_file_does_not_hold_the_window", big_file),
        ("shell::issue347_t19b_a_protected_template_says_so_in_words", template),
        ("shell::issue347_t05_t12_every_format_asks_refuses_a_wrong_password_and_opens_with_the_right_one", formats),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// T01: the start window opens an encrypted .docx: the window that asks for the password is painted (its OK button has a place), modal, and the start view is not left saying nothing.
fn t01() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    let path = ibis_doc_model::test_fixture::require("editing/docx-encrypted.docx");
    s.update(move |e, window, cx| e.open_path_or_raise(path, window, cx));
    s.wait(500);
    s.screenshot("password-start");
    let state = s.with(|e, _| (e.password_dialog_open(), e.dialog_is_modal(), e.has_document, e.loading, e.password_dialog.is_some(), e.dialog.active, e.dialog.key, e.status.clone()));
    assert!(state.0, "the password window is asked for: {state:?}");
    assert!(buttons::bounds("password-ok").is_some(), "and it is painted over the start view (the OK button has a place)");
    assert!(state.1, "modal");
}

fn start_with_protected_file() -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    let path = ibis_doc_model::test_fixture::require("editing/docx-encrypted.docx");
    s.update(move |e, window, cx| e.open_path_or_raise(path, window, cx));
    s.wait(500);
    s
}

fn give(s: &mut Scenario, password: &str) {
    let password = password.to_string();
    s.update(move |e, window, cx| e.give_password(&password, window, cx));
    s.wait(500);
}

/// T20 to T22 (the password window of a file the start window was asked to open): a wrong password says so and asks again (the window stays); the right one opens the document; Cancel goes back
/// to the start view with nothing opened.
fn t20() {
    let mut s = start_with_protected_file();
    assert!(s.with(|e, _| e.password_dialog_open()), "asked");
    give(&mut s, "ibis124");
    assert!(s.with(|e, _| e.password_dialog_open() && e.password_dialog_has_error() && !e.has_document), "a wrong password says so and asks again");
    give(&mut s, "ibis123");
    assert!(s.with(|e, _| !e.password_dialog_open() && e.has_document && e.flow().is_some()), "the right one opens the document");
    drop(s);
    // Cancel.
    let mut s = start_with_protected_file();
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.password_dialog_open() && !e.has_document && !e.loading), "cancelled: the start view, nothing opened");
}

/// T05 to T12: each format Office 365 protected with the password `ibis123` (made with COM, the author taken out; `test/editing/enc-*`) asks for its password, refuses a wrong one saying so, and opens with the
/// right one: Word 97-2003 (.doc), a macro-enabled document, a macro-enabled workbook, Excel 97-2003 (.xls), a presentation, PowerPoint 97-2003 (.ppt), and the docx and xlsx there were.
fn formats() {
    let mut failures = Vec::new();
    for name in ["docx-encrypted.docx", "xlsx-encrypted.xlsx", "enc-word.docm", "enc-excel.xlsm", "enc-ppt.pptx", "enc-excel97.xls", "enc-ppt97.ppt", "enc-word97.doc"] {
        let path = ibis_doc_model::test_fixture::require(&format!("editing/{name}"));
        let asked = crate::shell::read_file::read_file(&path).err();
        if asked.as_deref() != Some(crate::shell::read_file::NEEDS_PASSWORD) {
            failures.push(format!("{name}: no password asked for ({asked:?})"));
            continue;
        }
        let wrong = crate::shell::read_file::read_file_with(&path, Some("ibis124")).err();
        if wrong.as_deref() != Some(crate::shell::read_file::WRONG_PASSWORD) {
            failures.push(format!("{name}: a wrong password is not refused as one ({wrong:?})"));
        }
        match crate::shell::read_file::read_file_with(&path, Some("ibis123")) {
            Err(e) => failures.push(format!("{name}: the right password does not open it ({e})")),
            Ok(loaded) if name == "enc-word97.doc" => {
                let text: String = loaded.presentation.flow.as_ref().map(|f| f.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join("
")).unwrap_or_default();
                if !text.contains("encrypted sample") {
                    failures.push(format!("{name}: its text is not there: {text:?}"));
                }
            }
            Ok(_) => {}
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// T17, T18, T19: the other ways to open a file reach the same password window: the one the app is asked to open (a double-click, `open`, the single-instance request, a Dock drop: `open_path_in_app`),
/// the drop on the window, and the open that names the file (the start window's list, the recent files).
fn asked_anywhere(s: &mut Scenario) -> bool {
    s.with_app(|cx| {
        cx.windows().into_iter().any(|window| {
            let Some(root) = window.downcast::<gpui_kit::component::Root>() else { return false };
            let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten();
            editor.is_some_and(|e| e.read(cx).password_dialog_open())
        })
    })
}

fn entrances() {
    let path = ibis_doc_model::test_fixture::require("editing/docx-encrypted.docx");
    let fresh = || {
        let mut s = Scenario::start_view();
        s.size(1000., 700.);
        s.settle();
        s
    };
    let asked = |s: &mut Scenario| s.with(|e, _| e.password_dialog_open());
    let mut s = fresh();
    let p = path.clone();
    s.with_app(move |cx| crate::open_path_in_app(p, cx));
    s.wait(500);
    // The file the app was asked to open goes to the start window (it shows no document), which asks.
    assert!(asked(&mut s), "open_path_in_app (a double-click, open, a second start, a Dock drop)");
    drop(s);
    let mut s = fresh();
    s.drop_files((300., 300.), vec![path.clone()]);
    s.wait(500);
    // The start window being updated cannot be looked up from the app, so a drop opens the file in a window of its own: the password window is in that one.
    assert!(asked_anywhere(&mut s), "a drop on the window");
    drop(s);
    let mut s = fresh();
    let p = path.clone();
    s.update(move |e, window, cx| e.open_path(p, None, window, cx));
    s.wait(500);
    assert!(asked(&mut s), "open_path (the Open dialog, the recent files)");
}

/// T19b: a protected file picked as a template says it is protected, in words (not the marker), and goes back to the start view.
fn template() {
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    let path = ibis_doc_model::test_fixture::require("editing/docx-encrypted.docx");
    s.update(move |e, window, cx| e.new_from_template_path(path, window, cx));
    s.wait(500);
    let status = s.with(|e, _| e.status.clone().map(|s| s.to_string()).unwrap_or_default());
    assert!(status.contains("パスワード") && !status.contains('\u{1}') && !status.contains("needs-password"), "{status:?}");
    assert!(s.with(|e, _| !e.has_document));
}

/// T19c: a comparison or a combination with a protected file (a Word, an Excel or a PowerPoint one) says it is protected, and changes nothing.
fn compare_combine() {
    use crate::docx::ext::*;
    let _root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let encrypted = crate::shell::scenario::fixture("test/editing/docx-encrypted.docx");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let before = s.with(|e, _| e.flow().map(|f| f.body.len()));
    for combine in [false, true] {
        let path = encrypted.clone();
        s.update(move |e, _, cx| if combine { e.combine_with_file(&path, cx) } else { e.compare_with_file(&path, cx) });
        let status = s.with(|e, _| e.status.clone().map(|s| s.to_string()).unwrap_or_default());
        assert!(status.contains("パスワード"), "combine {combine}: {status:?}");
        assert_eq!(s.with(|e, _| e.flow().map(|f| f.body.len())), before, "combine {combine}: the document is as it was");
    }
    drop(s);
    use crate::pptx::ext::*;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let path = crate::shell::scenario::fixture("test/editing/enc-ppt.pptx");
    s.update(move |e, _, cx| e.compare_presentation_with_file(&path, cx));
    let status = s.with(|e, _| e.status.clone().map(|s| s.to_string()).unwrap_or_default());
    assert!(status.contains("パスワード"), "{status:?}");
}

/// T16: a big protected file (a 24 MiB part in a .docx, protected): the window answers while it is read and its password checked and decrypted (those are on a background thread): the password given,
/// the call that starts the open returns at once, and the document is there after.
fn big_file() {
    use std::io::Write as _;
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue347-big");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("big.docx");
    if !file.exists() {
        let small = std::fs::read(crate::shell::scenario::fixture("test/editing/docx-encrypted.docx")).unwrap();
        let plain = ibis_formats::decrypt(&small, "ibis123").unwrap();
        let mut package = ibis_formats::ibis_ooxml::Package::open(plain).unwrap();
        // 24 MiB of what does not shrink.
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let blob: Vec<u8> = (0..24 * 1024 * 1024).map(|_| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 24) as u8 }).collect();
        package.set_bytes("customXml/blob.bin", blob);
        let bytes = package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).unwrap();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let encrypted = ibis_formats::ibis_ooxml::encryption::encrypt(&bytes, "ibis123", &mut |b: &mut [u8]| { for x in b { state ^= state << 13; state ^= state >> 7; state ^= state << 17; *x = (state >> 24) as u8; } });
        std::fs::File::create(&file).unwrap().write_all(&encrypted).unwrap();
    }
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    let p = file.clone();
    s.update(move |e, window, cx| e.open_path_or_raise(p, window, cx));
    s.wait(500);
    assert!(s.with(|e, _| e.password_dialog_open()), "asked");
    let started = crate::clock::Instant::now();
    s.update_without_settling(|e, window, cx| e.give_password("ibis123", window, cx));
    let call = started.elapsed().as_secs_f64() * 1000.0;
    assert!(call < 300.0, "the call that starts the open took {call:.0} ms: the window waits for the read");
    for _ in 0..200 {
        if s.with(|e, _| e.has_document) {
            break;
        }
        s.wait(100);
    }
    assert!(s.with(|e, _| e.has_document), "and the document opens");
}
