// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0130 (ibisWorks F-002): the question before a file leaves for the user's own computer.
//!
//! In the browser version a save or an export that is not for the host's storage is a download (`web::download_bytes`, the page's `ibisOfficeSaveFile`).
//! A host that gave `beforeLocalSave` (`HostCapabilities::before_local_save`) is asked first, with the name the file will have and its kind (`LocalSaveKind`): `{ ok: true }` lets the
//! file be written; anything else (the host's refusal, a rejection, a throw, a time-out, an answer that is not `{ ok: true }`) writes nothing and the status bar says why (the host's
//! `message`, else `shell.host.local-save-refused`). With no host, or a host that did not give it, the file is downloaded at once as before.
//!
//! Every way a file goes to the user's computer goes through `BaseEditor::download_gated`: the file window's 「ローカルに保存」 (`host_fd_download`), the browser exports
//! (`browser_export_noted`), コピーを作成 (`save_copy`), the browser local save (`save_local_download`, K0173 R10/D8), the vsdx copy (`save_vsdx_copy`) and the JTD conversions (`export_foreign_docx / html`). Not through it: the download button
//! (`embed_download`, the `download` event the host already has), printing (the file is not saved) and what goes to the host's storage (`saveFile`, `saveFileAs`).
//! `scripts/tests/k0130-no-ungated-download.test.mjs` finds a new way that does not.
//!
//! One question at a time: while the host has not answered, another save or export is not started (the press is ignored).

use crate::editor::BaseEditor;
use crate::host::{self, HostFailure, LocalSaveKind};
use crate::i18n::text;
use gpui_kit::gpui::{Context, Window};

/// What is said when the host refused: its own words when it gave them, else the standard text.
pub fn refusal_text(failure: &HostFailure) -> String {
    failure.message.as_ref().filter(|m| !m.trim().is_empty()).cloned().unwrap_or_else(|| text("shell.host.local-save-refused").to_string())
}

/// The file leaves for the user's computer (the browser's download; on the desktop only tests see it, in `take_local_downloads`).
pub fn write_local(name: &str, mime: &str, bytes: &[u8]) {
    #[cfg(target_family = "wasm")]
    crate::web::download_bytes(name, mime, bytes);
    #[cfg(all(not(target_family = "wasm"), feature = "scenarios"))]
    LOCAL_DOWNLOADS.with(|v| v.borrow_mut().push((name.to_string(), mime.to_string(), bytes.to_vec())));
    #[cfg(all(not(target_family = "wasm"), not(feature = "scenarios")))]
    let _ = (name, mime, bytes);
}

#[cfg(all(not(target_family = "wasm"), feature = "scenarios"))]
ibis_tls::thread_local! {
    static LOCAL_DOWNLOADS: std::cell::RefCell<Vec<(String, String, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The files `write_local` was given, and forgets them (the scenario tests', where no browser downloads).
#[cfg(all(not(target_family = "wasm"), feature = "scenarios"))]
pub fn take_local_downloads() -> Vec<(String, String, Vec<u8>)> {
    LOCAL_DOWNLOADS.with(|v| std::mem::take(&mut *v.borrow_mut()))
}

/// What is done after the file was written, when the host was asked (the status, closing a window).
pub type AfterLocalSave = Box<dyn FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>)>;

impl BaseEditor {
    /// The file `name` (`bytes`, of `mime`) goes to the user's computer, after the host's `beforeLocalSave` when it has one.
    ///
    /// With no such host the file is written here and now and the answer is `false` (the caller goes on as it did: its own status, closing its window). With one, the answer is `true`:
    /// the caller does nothing more; the host is asked, and once it has said `ok` the file is written and `after` runs; if it has not (or an earlier question is still open) nothing is written
    /// and the status bar says why. The bytes are those of the moment of the call.
    pub fn download_gated(&mut self, name: String, mime: String, bytes: Vec<u8>, kind: LocalSaveKind, after: Option<AfterLocalSave>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(bridge) = host::bridge_with(|c| c.before_local_save) else {
            write_local(&name, &mime, &bytes);
            return false;
        };
        if self.host.local_save_asking {
            return true;
        }
        self.host.local_save_asking = true;
        cx.spawn_in(window, async move |this, cx| {
            let answer = bridge.before_local_save(name.clone(), kind).await;
            this.update_in(cx, |this, window, cx| {
                this.host.local_save_asking = false;
                match answer {
                    Ok(()) => {
                        write_local(&name, &mime, &bytes);
                        if let Some(after) = after {
                            after(this, window, cx);
                        }
                    }
                    Err(failure) => this.set_status(refusal_text(&failure), cx),
                }
            })
            .ok();
        })
        .detach();
        true
    }
}
