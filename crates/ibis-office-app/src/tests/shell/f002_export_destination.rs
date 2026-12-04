// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ibisWorks F-002 (the second request of 2026-12-01): where an export goes is the host's option `features.exportDestination` (`both` | `host` | `local`); when it is not given, `features.localFiles`
//! decides what it always did (on: the file window with 「ローカルに保存」, off: the window without it). Each export path goes through `browser_export_noted`, which follows it; the JTD conversions and the
//! vsdx copy (the browser's own code, run by the browser tests of `scripts/test-web-browser.mjs`) go through it too.
use std::rc::Rc;

use crate::shell::host::{self, ExportDestination, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::host_file_dialog::host_dialog_has_local_button;
use crate::shell::local_save::take_local_downloads;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::f002_the_default_is_what_local_files_always_did", default_follows_local_files),
        ("shell::f002_each_destination_decides_the_window_and_the_download", each_destination),
        ("shell::f002_a_host_that_cannot_store_downloads_whatever_the_destination", host_without_a_file_window),
        ("shell::f002_the_words_of_the_option", words),
    ]
}

/// A document window with a host that has the file window (`listFolder`, `saveFileAs`), given `options`.
fn start(options: HostOptions, caps: HostCapabilities) -> Scenario {
    let host = MemoryHost::new();
    host.add_folder(None, "Sales", true);
    host::install(Rc::new(host), caps, options);
    let _ = take_local_downloads();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s
}

/// An export: whether the host's file window opened, the files downloaded, and whether the window has 「ローカルに保存」. (`browser_export` says it handled the export in both ways, so its answer is not looked at.)
fn export(s: &mut Scenario) -> (bool, usize, Option<bool>) {
    let _handled = s.update(|e, w, cx| e.browser_export("a.html".into(), "text/html", b"<p>".to_vec(), w, cx));
    s.settle();
    let window = s.with(|e, _| e.host.dialog.is_some());
    let downloads = take_local_downloads().len();
    let button = window.then(host_dialog_has_local_button_for_export);
    (window, downloads, button)
}

fn host_dialog_has_local_button_for_export() -> bool {
    host_dialog_has_local_button(true)
}

/// Not given: `localFiles` on (the default) is the window with the button; off, the window without it, and nothing is downloaded: exactly what a host that turned `localFiles` off has had.
fn default_follows_local_files() {
    let mut s = start(HostOptions::default(), HostCapabilities::all());
    assert_eq!(host::export_destination(), ExportDestination::Both);
    assert_eq!(export(&mut s), (true, 0, Some(true)), "localFiles on: the file window, with 「ローカルに保存」");
    host::uninstall();
    drop(s);
    let mut s = start(HostOptions { local_files: false, ..HostOptions::default() }, HostCapabilities::all());
    assert_eq!(host::export_destination(), ExportDestination::Host);
    assert_eq!(export(&mut s), (true, 0, Some(false)), "localFiles off: the file window without it, and no download");
    host::uninstall();
}

/// The three words, whatever `localFiles` says.
fn each_destination() {
    for local_files in [true, false] {
        for (destination, want) in [
            (ExportDestination::Both, (true, 0, Some(true))),
            (ExportDestination::Host, (true, 0, Some(false))),
            (ExportDestination::Local, (false, 1, None)),
        ] {
            let mut s = start(HostOptions { local_files, export_destination: Some(destination), ..HostOptions::default() }, HostCapabilities::all());
            assert_eq!(export(&mut s), want, "exportDestination {destination:?}, localFiles {local_files}");
            host::uninstall();
        }
    }
}

/// A host that did not give `saveFileAs` (or `listFolder`) cannot store an export: it is downloaded, as before, whatever the destination (host included); no host at all, the same.
fn host_without_a_file_window() {
    for destination in [ExportDestination::Both, ExportDestination::Host, ExportDestination::Local] {
        let caps = HostCapabilities { save_file_as: false, ..HostCapabilities::all() };
        let mut s = start(HostOptions { export_destination: Some(destination), ..HostOptions::default() }, caps);
        assert_eq!(export(&mut s), (false, 1, None), "no saveFileAs, {destination:?}");
        host::uninstall();
    }
    let mut s = start(HostOptions::default(), HostCapabilities::all());
    host::uninstall();
    assert_eq!(export(&mut s), (false, 1, None), "no host");
}

fn words() {
    for destination in [ExportDestination::Both, ExportDestination::Host, ExportDestination::Local] {
        assert_eq!(ExportDestination::parse(destination.as_str()), Some(destination));
    }
    assert_eq!(ExportDestination::parse("Local"), None, "the words are lower case");
    assert_eq!(ExportDestination::parse(""), None);
    assert_eq!(HostOptions::default().export_destination(), ExportDestination::Both, "the default does not change what a host has");
}
