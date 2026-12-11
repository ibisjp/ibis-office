// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0130 (ibisWorks F-002): the host's `beforeLocalSave` is asked before a file goes to the user's computer (tasks/doc/test-design/k0130.md T-03 to T-08, T-10, T-11, T-17, T-18).
//! The browser's download is `local_save::write_local`; here, on the desktop build, it is recorded (`take_local_downloads`), with a `MemoryHost` that records what it was asked.
use std::rc::Rc;

use crate::shell::host::{self, HostCapabilities, HostFailure, HostOptions, HostReason, LocalSaveKind, MemoryHost};
use crate::shell::local_save::take_local_downloads;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0130_no_method_saves_as_before", no_method),
        ("shell::k0130_ok_writes_after_the_host_with_name_and_kind", ok_exports),
        ("shell::k0130_export_dialog_local_is_export_and_save_dialog_is_save", dialogs),
        ("shell::k0130_failure_writes_nothing_and_shows_message", failure_message),
        ("shell::k0130_failure_without_message_uses_default_text", failure_default),
        ("shell::k0130_one_question_at_a_time_and_the_bytes_of_the_call", one_at_a_time),
        ("shell::k0130_kind_per_path", kind_per_path),
        ("shell::k0130_desktop_paths_untouched", desktop_untouched),
        ("shell::k0130_export_not_allowed_and_local_files_off_skip_the_hook", skips_the_hook),
    ]
}

/// A host with no file window (`listFolder` not given), so that an export goes to the download; `before_local_save` as asked.
fn start(before_local_save: bool) -> (Scenario, MemoryHost) {
    let host = MemoryHost::new();
    host::install(Rc::new(host.clone()), HostCapabilities { list_folder: false, before_local_save, ..HostCapabilities::all() }, HostOptions::default());
    let _ = take_local_downloads();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    (s, host)
}

fn export(s: &mut Scenario, name: &str, bytes: &[u8]) -> bool {
    let (name, bytes) = (name.to_string(), bytes.to_vec());
    s.update(move |e, w, cx| e.browser_export(name, "text/csv", bytes, w, cx))
}

/// T-01 (R1): a host without the method (`saveFile` and the rest only) and no host: the file is written at once and the caller says it was exported.
fn no_method() {
    let (mut s, host) = start(false);
    assert!(!export(&mut s, "a.csv", b"1,2"), "not deferred: the caller says exported");
    assert_eq!(take_local_downloads(), vec![("a.csv".to_string(), "text/csv".to_string(), b"1,2".to_vec())]);
    assert!(host.local_saves().is_empty(), "the host was not asked");
    host::uninstall();
    assert!(!export(&mut s, "b.csv", b"3"), "no host");
    assert_eq!(take_local_downloads().len(), 1);
}

/// T-03 T-04 T-21 (R2 R3): with the method, the host is asked once with the name and kind `export`; after ok the same bytes are written, and the status says it was exported.
fn ok_exports() {
    let (mut s, host) = start(true);
    host.hold_local_saves(true);
    assert!(export(&mut s, "a.csv", "あ,\r\n".as_bytes()), "deferred: the host is asked first");
    s.settle();
    assert_eq!(host.local_saves().len(), 1, "asked");
    assert!(take_local_downloads().is_empty(), "nothing is written before the host has answered");
    host.hold_local_saves(false);
    s.settle();
    assert_eq!(host.local_saves(), vec![("a.csv".to_string(), LocalSaveKind::Export)], "once, with the name and the kind");
    assert_eq!(take_local_downloads(), vec![("a.csv".to_string(), "text/csv".to_string(), "あ,\r\n".as_bytes().to_vec())], "the bytes as they were (BOM and CRLF kept)");
    let said = s.status_texts().join(" / ");
    assert!(said.contains(crate::shell::i18n::text("shell.host.exported").as_ref()) && said.contains("a.csv"), "the status says it: {said}");
    host::uninstall();
}

/// T-05 (R2): the file window's 「ローカルに保存」: an export window is `export`, a save window `save`; ok closes the window and writes, a refusal leaves the window open and writes nothing.
fn dialogs() {
    // A host with a file window.
    let host = MemoryHost::new();
    host.add_folder(None, "Sales", true);
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    let _ = take_local_downloads();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    // An export window.
    assert!(s.update(|e, w, cx| e.browser_export("x.html".into(), "text/html", b"<p>".to_vec(), w, cx)), "the file window took it");
    s.settle();
    assert!(s.with(|e, _| e.host.dialog.is_some()));
    s.update(|e, w, cx| e.host_fd_download(w, cx));
    s.settle();
    assert_eq!(host.local_saves(), vec![("x.html".to_string(), LocalSaveKind::Export)]);
    assert_eq!(take_local_downloads().len(), 1);
    assert!(s.with(|e, _| e.host.dialog.is_none()), "ok: the window closes");
    // A save window (名前を付けて保存), refused: the window stays and nothing is written.
    s.update(|e, w, cx| e.save_as(&crate::shell::actions::SaveAs, w, cx));
    s.settle();
    s.update(|e, w, cx| e.host_fd_set_name("mine.docx", w, cx));
    host.fail_next("beforeLocalSave", HostFailure::new(HostReason::NoPermission, "Downloads are off for this folder."));
    s.update(|e, w, cx| e.host_fd_download(w, cx));
    s.settle();
    assert_eq!(host.local_saves().last().cloned(), Some(("mine.docx".to_string(), LocalSaveKind::Save)));
    assert!(take_local_downloads().is_empty(), "refused: nothing is written");
    assert!(s.with(|e, _| e.host.dialog.is_some()), "refused: the window stays");
    assert!(s.status_texts().iter().any(|t| t == "Downloads are off for this folder."));
    host::uninstall();
}

/// T-06 (R4): a refusal with a message: nothing is written, the host's words are in the status bar exactly, and the host's other answers go on.
fn failure_message() {
    let (mut s, host) = start(true);
    host.fail_next("beforeLocalSave", HostFailure::new(HostReason::Locked, "ダウンロードは管理者により禁止されています。 \"quoted\" & <tag>"));
    assert!(export(&mut s, "a.csv", b"1"));
    s.settle();
    assert!(take_local_downloads().is_empty());
    assert!(s.status_texts().iter().any(|t| t == "ダウンロードは管理者により禁止されています。 \"quoted\" & <tag>"), "the message as it was: {:?}", s.status_texts());
    // The next one is asked again and goes.
    assert!(export(&mut s, "b.csv", b"2"));
    s.settle();
    assert_eq!(take_local_downloads().len(), 1);
    host::uninstall();
}

/// T-07 (R4): no message (or an empty one): the standard text, in both languages' tables; every reason the same.
fn failure_default() {
    for table in [include_str!("../../../../ibis-office-base/i18n/ja/shell.tsv"), include_str!("../../../../ibis-office-base/i18n/en/shell.tsv")] {
        let line = table.lines().find(|l| l.split('\t').next() == Some("shell.host.local-save-refused")).expect("the key");
        assert!(line.split('\t').nth(1).is_some_and(|t| !t.trim().is_empty()));
    }
    let reasons = [HostReason::Locked, HostReason::Conflict, HostReason::ReadOnly, HostReason::NoPermission, HostReason::NotFound, HostReason::Exists, HostReason::TooLarge, HostReason::Unauthorized, HostReason::Network, HostReason::Other];
    let standard = crate::shell::i18n::text("shell.host.local-save-refused").to_string();
    for reason in reasons {
        let (mut s, host) = start(true);
        host.fail_next("beforeLocalSave", HostFailure { reason, message: if reason == HostReason::Other { Some("  ".into()) } else { None }, offer_save_as: None });
        assert!(export(&mut s, "a.csv", b"1"));
        s.settle();
        assert!(take_local_downloads().is_empty(), "{reason:?}");
        assert!(s.status_texts().iter().any(|t| *t == standard), "{reason:?}: {:?}", s.status_texts());
        host::uninstall();
    }
}

/// T-10 T-11 (R6 R7): while the host has not answered a second save or export is not started (one question, one file), and the bytes written are those of the moment of the call.
fn one_at_a_time() {
    let (mut s, host) = start(true);
    host.hold_local_saves(true);
    assert!(export(&mut s, "first.csv", b"one"));
    s.settle();
    // Pressed again before the answer: ignored (the host is not asked again, no second file).
    assert!(export(&mut s, "second.csv", b"two"));
    assert!(export(&mut s, "third.csv", b"three"));
    s.settle();
    assert!(take_local_downloads().is_empty(), "nothing is written while the host has not answered");
    host.hold_local_saves(false);
    s.settle();
    assert_eq!(host.local_saves(), vec![("first.csv".to_string(), LocalSaveKind::Export)], "asked once");
    assert_eq!(take_local_downloads().iter().map(|d| (d.0.clone(), d.2.clone())).collect::<Vec<_>>(), vec![("first.csv".to_string(), b"one".to_vec())], "one file, the bytes of the call");
    // After the answer the next operation goes as any.
    assert!(export(&mut s, "fourth.csv", b"four"));
    s.settle();
    assert_eq!(host.local_saves().len(), 2);
    assert_eq!(take_local_downloads().len(), 1);
    host::uninstall();
}

/// T-17 (R2): the kind of each way: the document itself is `save` (保存 as a download, コピーを作成, the vsdx copy), another format of it is `export` (the browser exports, the JTD conversions). The call sites
/// are the wasm build's (`#[cfg(target_family = "wasm")]`), so this reads them: each names the kind next to `download_gated`.
fn kind_per_path() {
    let read = |path: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).expect("a source");
    let first_after = |text: &str, from: &str, mark: &str| -> String {
        let at = text.find(from).unwrap_or_else(|| panic!("{from}"));
        let rest = &text[at..];
        let to = rest.find(mark).unwrap_or_else(|| panic!("{mark}"));
        rest[to..to + 400.min(rest.len() - to)].to_string()
    };
    let copy = read("ibis-office-shell/src/file_actions.rs");
    assert!(first_after(&copy, "pub fn save_copy", "download_gated").contains("LocalSaveKind::Save"), "コピーを作成 is save");
    // Since F-002 the vsdx copy and the JTD conversions go through the browser export (the file window or the download, as `features.exportDestination` says); each names its kind there.
    let vsdx = read("ibis-office-pdf/src/editor.rs");
    assert!(first_after(&vsdx, "fn save_vsdx_copy(editor: &mut BaseEditor, window", "browser_export_kind").contains("LocalSaveKind::Save"), "the vsdx copy is save");
    let embed = read("ibis-office-shell/src/embed.rs");
    for name in ["fn export_foreign_docx", "fn export_foreign_html"] {
        let body = first_after(&embed, name, "browser_export_noted");
        assert!(body.contains("browser_export_noted"), "{name} goes through the browser export (kind export)");
        assert!(!first_after(&embed, name, "}").contains("download_gated"), "{name} does not download by itself");
    }
    let exports = read("ibis-office-shell/src/host_editor.rs");
    assert!(first_after(&exports, "pub fn browser_export_noted", "browser_export_kind").contains("LocalSaveKind::Export"), "the browser exports (and so the JTD conversions) are export");
    assert!(first_after(&exports, "pub fn browser_export_kind", "download_gated").contains("kind"), "the kind given is what the host is told");
    let window = read("ibis-office-shell/src/host_file_dialog.rs");
    assert!(first_after(&window, "pub fn host_fd_download", "LocalSaveKind::Export").contains("LocalSaveKind::Save"), "the file window: export for an export window, save for the others");
}

/// T-18 (R9): the desktop's `browser_export` with no host (or a host with no `beforeLocalSave`) is as before: it does what it did (here the recorded write) and says false; nothing else asks anything.
fn desktop_untouched() {
    host::uninstall();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    let _ = take_local_downloads();
    assert!(!s.update(|e, w, cx| e.browser_export("a.csv".into(), "text/csv", b"x".to_vec(), w, cx)));
    assert_eq!(take_local_downloads().len(), 1);
    assert!(!host::capabilities().before_local_save, "no host: no question");
}

/// T-15 (R10): `features.export` that does not allow the format: the file does not leave and the host is not asked (not twice); `features.localFiles: false` keeps its own meaning (the file window's
/// 「ローカルに保存」 is not offered: `HostOptions::local_files`), whatever `beforeLocalSave` there is.
fn skips_the_hook() {
    let host = MemoryHost::new();
    host::install(Rc::new(host.clone()), HostCapabilities { list_folder: false, ..HostCapabilities::all() }, HostOptions { export: Some(vec!["html".into()]), ..HostOptions::default() });
    let _ = take_local_downloads();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    assert!(s.update(|e, w, cx| e.browser_export("a.pdf".into(), "application/pdf", b"x".to_vec(), w, cx)), "swallowed: not allowed");
    s.settle();
    assert!(host.local_saves().is_empty(), "the host is not asked for what is not allowed");
    assert!(take_local_downloads().is_empty());
    assert!(s.status_texts().iter().any(|t| *t == crate::shell::i18n::text("shell.host.export-not-allowed")), "{:?}", s.status_texts());
    // The allowed one is asked.
    assert!(s.update(|e, w, cx| e.browser_export("a.html".into(), "text/html", b"x".to_vec(), w, cx)));
    s.settle();
    assert_eq!(host.local_saves(), vec![("a.html".to_string(), LocalSaveKind::Export)]);
    host::uninstall();
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions { local_files: false, ..HostOptions::default() });
    assert!(!host::options().local_files, "localFiles false is the host's option, whatever beforeLocalSave there is");
    host::uninstall();
}
