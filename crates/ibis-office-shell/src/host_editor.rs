// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The editor's side of a host (`host.rs`): the document the host gave (`load`), saving it back (`saveFile`), saving it somewhere
//! else (`saveFileAs`: 名前を付けて保存, 書き出し, コピーを作成), what a failure of the host leads to (5.7 of the design), the
//! question about unsaved changes before another file replaces the document, and the notices to the host (dirty, saved, close).
//!
//! The editor does not know locks, URLs or accounts: it holds the version the host gave (opaque) and hands it back with a save. A
//! document the host did not give (opened from local storage, a new one) has no `binding`, and saving it asks where (the file
//! window, `host_file_dialog.rs`).
//!
//! Everything here is for every platform, so the scenario tests of the desktop build (with a `MemoryHost`) run it; the browser's
//! `www/main.ts` reaches it through `ibis-office-app`'s `host_*` exports.

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::editor::BaseEditor;
use crate::host::{self, DocumentSource, HostEvent, HostFailure, HostReason, SaveAsRequest, SaveKind, SaveTrigger, SavedAs};
use crate::i18n::{format, text};

/// The host's file the document is tied to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostBinding {
    /// Host file id for secondary documents placed via `saveFileAs({ kind: 'new' })` (K0213); `None` for the primary `load()` document.
    pub file_id: Option<String>,
    /// The folder of the file, when the host says (`HostDocument.folderId`): the file window starts there.
    pub folder_id: Option<String>,
    /// The version of the contents the host gave or last accepted (opaque; handed back with the next save).
    pub version: String,
    /// Initial version returned by `lockFile` after `saveFileAs({ kind: 'new' })` (K0213 D21):
    /// while `version == initial_version`, the file was never saved and may be safely deleted on close.
    pub initial_version: Option<String>,
}

impl HostBinding {
    /// Binding for the primary document opened through `IbisOfficeHandle.load()` (or rebound by `saveAs`).
    pub fn primary(folder_id: Option<String>, version: String) -> Self {
        Self { file_id: None, folder_id, version, initial_version: None }
    }

    /// Binding for a secondary document created via `saveFileAs({ kind: 'new' })` + `lockFile` (K0213 D17/D18/D21).
    pub fn secondary(file_id: String, folder_id: Option<String>, initial_version: String) -> Self {
        Self {
            file_id: Some(file_id),
            folder_id,
            version: initial_version.clone(),
            initial_version: Some(initial_version),
        }
    }

    /// Whether this binding belongs to an AI-placed `kind: 'new'` file that has never been saved (D21).
    pub fn is_never_saved_new_file(&self) -> Option<(&str, &str)> {
        let file_id = self.file_id.as_deref()?;
        let initial = self.initial_version.as_deref()?;
        (self.version == initial).then_some((file_id, initial))
    }
}

/// What goes on after the question about unsaved changes is answered (保存 or 保存しない; キャンセル drops it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostAfter {
    /// The file window (開く) opens.
    Open,
    /// The browser's file picker (the page has one editor: the file replaces the document, K0054).
    OpenLocal,
    /// A new file of this kind replaces the document.
    New(ibis_formats::Kind),
    /// The host is told to close (the close button).
    Close,
}

/// A notice of the host (`notify`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostNotice {
    pub level: HostNoticeLevel,
    pub message: String,
    pub id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostNoticeLevel {
    Info,
    Warn,
    Error,
}

/// The editor's state about the host (one field of `BaseEditor`).
#[derive(Default)]
pub struct EditorHost {
    /// The host's file the document is tied to; `None` for a document opened from local storage or a new one.
    pub binding: Option<HostBinding>,
    /// Read-only because the host said so (`readOnly`, `setReadOnly`), with the words for the information bar (`None`: the editor's own).
    /// The editor's own view mode (`?view=1`) is `BaseEditor::read_only`; this one still lets 名前を付けて保存 and 書き出し through.
    pub read_only: Option<Option<String>>,
    /// A save is going on (a second one waits for it: the host is asked one at a time).
    pub saving: bool,
    /// K0130: the host is being asked `beforeLocalSave` (a second save or export is not started meanwhile: `local_save::download_gated`).
    pub local_save_asking: bool,
    /// What the host was last told about unsaved changes.
    pub last_dirty: bool,
    pub after_confirm: Option<HostAfter>,
    /// The host's notice shown in the information bar (the latest of each level).
    pub notices: Vec<HostNotice>,
    /// The file window (`host_file_dialog.rs`), while it is open.
    pub dialog: Option<crate::host_file_dialog::HostFileDialogState>,
    /// Whether the host auto-save timer loop has already been started for this window.
    pub auto_save_timer_started: bool,
    /// Timestamp (ms) of the last host load or host save, used to measure `HostOptions::auto_save_seconds`.
    pub last_auto_save_ms: u64,
}

/// The editor of the (one) window, if there is one: what the browser's exports act on.
pub fn with_editor<R>(cx: &mut App, f: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> R) -> Option<R> {
    for window in cx.windows() {
        let Some(root) = window.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        if let Some(editor) = editor {
            return window.update(cx, |_, window, cx| editor.update(cx, |e, cx| f(e, window, cx))).ok();
        }
    }
    None
}

impl BaseEditor {
    /// Whether the host keeps this document (it gave it, and the host is still there).
    pub fn is_host_bound(&self) -> bool {
        self.host.binding.is_some() && host::is_connected()
    }

    /// The document the host gave: shown as a file is (`apply_opened`), tied to the host's file when `bound`, read-only when the host
    /// said so. A file that cannot be read is an error for the host's `load`.
    #[allow(clippy::too_many_arguments)]
    pub fn host_load(&mut self, name: String, bytes: Vec<u8>, version: String, folder_id: Option<String>, read_only: bool, message: Option<String>, bound: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.commit_edit(window, cx);
        // An old binary file (.xls, .doc, .ppt) is read by its content, as the desktop's opening does: saving it goes by 名前を付けて保存 (a current format).
        // A document of another word processor (一太郎, OASYS #375) is shown read only, as every other way in shows it (`crate::foreign`).
        if let Some(foreign) = crate::foreign::ForeignFormat::detect(&name, &bytes) {
            let (presentation, gallery) = foreign.read(&bytes).map_err(|e| format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&e))]))?;
            self.load_foreign(foreign, presentation, name.clone().into(), bytes, gallery, window, cx);
        } else {
            let is_legacy_binary = ibis_formats::is_legacy_binary(&bytes);
            let mut opened = crate::fixed_layout::open_any(&name, bytes).map_err(|e| format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&e))]))?;
            opened.presentation.opened_from_legacy = is_legacy_binary;
            self.apply_opened(name.clone().into(), opened, None, window, cx);
        }
        self.host.binding = bound.then_some(HostBinding::primary(folder_id, version));
        self.host.read_only = read_only.then_some(message);
        self.host.last_dirty = false;
        self.host.saving = false;
        self.host.after_confirm = None;
        self.host.last_auto_save_ms = crate::clock::unix_millis();
        self.primary_host_document_id = Some(self.active_document_id());
        self.start_host_auto_save_timer(window, cx);
        let kind = ibis_formats::Kind::of(self.presentation()).own_extension();
        host::emit(HostEvent::Loaded { name, kind });
        self.host_remember_recent(cx);
        self.host_refresh_ai(cx);
        cx.notify();
        Ok(())
    }

    /// The open file is put first in the host's recent files (its address from `getFileLocation`), and the list is read back for the menu (ファイル > 最近使ったファイル). A host that
    /// gave neither `addRecentFile` nor `listRecentFiles` is not asked.
    pub(crate) fn host_remember_recent(&mut self, cx: &mut Context<Self>) {
        let caps = host::capabilities();
        if !host::is_connected() || !(caps.add_recent_file || caps.list_recent_files) {
            return;
        }
        let Some(name) = self.file_name.as_ref().map(|n| n.to_string()) else { return };
        let file_id = self.host.binding.as_ref().and_then(|b| b.file_id.clone());
        cx.spawn(async move |this, cx| {
            if caps.add_recent_file
                && let (Some(locate), Some(add)) = (host::bridge_with(|c| c.get_file_location), host::bridge_with(|c| c.add_recent_file))
                && let Ok(url) = locate.get_file_location(file_id).await
            {
                let _ = add.add_recent_file(host::RecentFile { name, url }).await;
            }
            if let Some(list) = host::bridge_with(|c| c.list_recent_files)
                && let Ok(files) = list.list_recent_files().await
            {
                host::set_recent_files(files);
            }
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Whether the window shows what it cannot edit: **the one answer** the editing marks (¶ and the others), the ¶ button and the menu go by (GitHub issue #331; the user decided on 2026-12-01
    /// that every state that cannot be edited shows no marks, the desktop too). It is every reason the window is read-only (`is_read_only`: `--read-only`, the browser's `?view=1`, the host's
    /// `readOnly`, a viewer's document, a final workbook, ...), and what a format adds (`edit_blocked_by_file`: a document marked as final, recommended
    /// read-only before 編集を有効にする, 閲覧モード, a read-only protection). A document that only takes comments or forms can be edited, so it is not here.
    pub fn is_view_only_window(&self) -> bool {
        self.is_uneditable()
    }

    /// What refuses edits: every reason the window is read-only and what the format's file says (a document marked as final, ...). A file with the read-only attribute is not here: Word, Excel and PowerPoint all open it editable (the
    /// title says 読み取り専用, Save asks for another name: `can_overwrite_own_file`), so it shows what an editable window shows (#331, measured by `scripts/corpus/k0331_office_readonly_attr_win.ps1`).
    pub fn is_uneditable(&self) -> bool {
        crate::embed::is_view_only() || self.is_read_only() || crate::format::with_format!(self, edit_blocked_by_file(self))
    }

    /// The host switches read-only on or off (the lock was lost or got back). The words are for the information bar.
    pub fn host_set_read_only(&mut self, read_only: bool, message: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if read_only {
            // What is being typed is entered first, then the editing stops.
            self.commit_pending_edit(window, cx);
        }
        self.host.read_only = read_only.then_some(message.clone());
        if let Some(primary_id) = self.primary_host_document_id
            && primary_id != self.active_document_id()
            && let Some(tab) = self.tab_by_document_id_mut(primary_id)
        {
            tab.host.read_only = read_only.then_some(message);
        }
        cx.notify();
    }

    /// K0213 D10: `handle.snapshot()` returns the primary `load()` document even when a secondary AI tab is active.
    pub fn host_primary_bytes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<Vec<u8>, String> {
        if let Some(primary_id) = self.primary_host_document_id
            && self.tab_index_by_document_id(primary_id).is_some()
        {
            return self
                .with_tab_active(primary_id, |this| this.host_bytes(window, cx))
                .unwrap_or_else(|| self.host_bytes(window, cx));
        }
        self.host_bytes(window, cx)
    }

    /// K0213 D10: file name corresponding to `host_primary_bytes()`.
    pub fn host_primary_name(&self) -> String {
        if let Some(primary_id) = self.primary_host_document_id
            && let Some(tab) = self.tab_by_document_id(primary_id)
        {
            return tab.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
        }
        self.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default()
    }

    /// The host's notice in the information bar (`None`: clear them). A notice of a level replaces the one before of that level.
    pub fn host_notify(&mut self, notice: Option<HostNotice>, cx: &mut Context<Self>) {
        match notice {
            Some(notice) => {
                self.host.notices.retain(|n| n.level != notice.level);
                self.host.notices.push(notice);
            }
            None => self.host.notices.clear(),
        }
        cx.notify();
    }

    /// An export made in the browser (HTML and the like): to the host's storage through its file window when the host takes saves (and
    /// `features.export` allows the format), else downloaded as before. True when the file window took it (the caller does not say it
    /// was exported: it is not yet).
    pub fn browser_export(&mut self, name: String, mime: &str, bytes: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.browser_export_noted(name, mime, bytes, None, window, cx)
    }

    /// `browser_export` with a `note` about what the export lacks (characters left out of a PDF): when the host's file window writes it,
    /// the note, not 書き出しました alone, is what the status bar says at the end (B-7).
    pub fn browser_export_noted(&mut self, name: String, mime: &str, bytes: Vec<u8>, note: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.browser_export_kind(name, mime, bytes, note, crate::host::LocalSaveKind::Export, window, cx)
    }

    /// `browser_export_noted` with the kind the host's `beforeLocalSave` is told when the file is downloaded: `Export` for another format of the document, `Save` for the document itself
    /// as a copy (the vsdx copy with its labels mended, K0130 T-17). The file window and `features.exportDestination` are the same for both.
    pub fn browser_export_kind(&mut self, name: String, mime: &str, bytes: Vec<u8>, note: Option<String>, kind: crate::host::LocalSaveKind, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let caps = host::capabilities();
        let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        // `features.export` does not allow it: neither the host's storage nor a download (the file does not leave).
        if !host::export_allowed(&extension) {
            self.set_status(text("shell.host.export-not-allowed").to_string(), cx);
            return true;
        }
        // `features.exportDestination`: `local` goes to the user's computer with no file window, whatever the host can store (the default is the file window as before).
        if host::is_connected() && host::export_destination() != host::ExportDestination::Local && caps.list_folder && caps.save_file_as {
            self.open_host_export_dialog(crate::host_file_dialog::ExportJob { name, extension, bytes, note }, window, cx);
            return true;
        }
        // The download, after the host's `beforeLocalSave` where it has one (K0130): then the caller does not say it was exported (it is not yet), the status says it when the file is written.
        let done = format!("{}: {name}", text("shell.host.exported"));
        let after: crate::local_save::AfterLocalSave = Box::new(move |this, _, cx| this.set_status(note.unwrap_or(done), cx));
        self.download_gated(name, mime.to_string(), bytes, kind, Some(after), window, cx)
    }

    /// The notice the bar shows: the one of the highest level (error, then warn, then info).
    pub(crate) fn host_notice_shown(&self) -> Option<HostNotice> {
        self.host.notices.iter().max_by_key(|n| match n.level {
            HostNoticeLevel::Error => 2,
            HostNoticeLevel::Warn => 1,
            HostNoticeLevel::Info => 0,
        }).cloned()
    }

    /// The document as the host would store it: the file's own format, with what is typed in a cell entered first.
    pub fn host_bytes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<Vec<u8>, String> {
        let name = self.file_name.as_ref().map(|n| n.to_string());
        self.host_bytes_named(name.as_deref(), window, cx)
    }

    /// The text format (`csv` or `tsv`) a workbook is stored in under `name`: .csv, and .tsv or .tab (tab-separated). `None` for any other
    /// name or for a document that is not a workbook (its own package is stored).
    pub(crate) fn host_text_format(&self, name: Option<&str>) -> Option<&'static str> {
        if ibis_formats::Kind::of(self.presentation()) != ibis_formats::Kind::Workbook {
            return None;
        }
        let extension = name?.rsplit_once('.')?.1;
        if ibis_formats::document_types::is_csv(extension) {
            Some(ibis_formats::document_types::EXT_CSV)
        } else if ibis_formats::document_types::is_tab_delimited(extension) {
            Some(ibis_formats::document_types::EXT_TSV)
        } else {
            None
        }
    }

    /// The document as the host would store it under `name`: what the name says, as every save chooses it (`ibis_doc_service::save_bytes`: a document's .md is
    /// Markdown, a Marp deck's .md its Markdown, a workbook's .csv the sheet shown, a name of a format this document is not written as refused), else the file's own format.
    pub fn host_bytes_named(&mut self, name: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> Result<Vec<u8>, String> {
        self.commit_pending_edit(window, cx);
        if let Some(why) = crate::format::with_format!(self, save_refused(self)) {
            return Err(why);
        }
        let source = self.source.clone().ok_or_else(|| text("_shell.this-file-cannot-be-saved-yet").to_string())?;
        let saved = {
            let model = self.presentation_for_save();
            let request = ibis_doc_service::save_bytes::SaveRequest { model: &model, source: Some(&source), name: name.unwrap_or_default(), facts: self.save_facts(), sheet: self.save_sheet(), copy: false };
            ibis_doc_service::save_bytes::bytes(&request).map_err(crate::save::save_error_text)?
        };
        if !saved.protect {
            return Ok(saved.bytes);
        }
        // A signed file that was edited is stored without the signatures; the bar goes with them.
        let (bytes, removed) = self.without_signatures(saved.bytes, false);
        if removed {
            self.signatures_removed();
        }
        Ok(bytes)
    }

    /// After a save as text (.csv, .tsv): when the file holds more than the values of the sheet shown (other sheets, merged cells, formats),
    /// the status bar says that only those values were saved (the warning Excel gives when it saves a workbook as CSV).
    pub(crate) fn host_text_save_note(&mut self, name: Option<&str>, cx: &mut Context<Self>) {
        if self.host_text_format(name).is_none() {
            return;
        }
        let lossy = self.presentation().slides.len() > 1
            || self.presentation().slides.iter().any(|slide| {
                slide.shapes.iter().any(|shape| matches!(&shape.kind, ibis_doc_model::ShapeKind::Sheet(sheet) if !sheet.merges.is_empty() || sheet.styles.iter().any(|style| text_file_only_style(style) != ibis_doc_model::CellStyle::default())))
            });
        if lossy {
            self.set_status(text("shell.host.text-save-values-only").to_string(), cx);
        }
    }

    /// Start the periodic host auto-save timer when `HostOptions::auto_save_seconds` is enabled (idempotent per window).
    pub(crate) fn start_host_auto_save_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(secs) = host::options().auto_save_seconds.filter(|&s| s > 0) else { return };
        if !host::is_connected() || self.window_host_auto_save_timer_started {
            return;
        }
        self.window_host_auto_save_timer_started = true;
        let tick_ms = (secs * 1000).min(1_000);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(tick_ms)).await;
                let keep_going = this.update_in(cx, |this, window, cx| {
                    this.host_auto_save_tick(crate::clock::unix_millis(), window, cx);
                    host::is_connected() && host::options().auto_save_seconds.is_some()
                });
                if !matches!(keep_going, Ok(true)) {
                    let _ = this.update(cx, |this, _| {
                        this.window_host_auto_save_timer_started = false;
                    });
                    break;
                }
            }
        })
        .detach();
    }

    /// Whether the currently active host-bound document can be overwritten in place via `saveFile` (K0173 single `open_policy`).
    pub(crate) fn can_host_overwrite(&self) -> bool {
        let can_overwrite_format = self.file_name.as_deref().is_none_or(|n| ibis_formats::save_format::can_overwrite_name(self.save_facts(), n));
        self.host.binding.is_some() && self.host.read_only.is_none() && !self.read_only && can_overwrite_format
    }

    /// Evaluate one host auto-save tick at `now_ms` across ALL open tabs (K0213 R09 / K-U23);
    /// triggers `host_save_file_for_document(doc_id, SaveTrigger::Auto)` for every dirty, writable tab whose interval elapsed.
    pub fn host_auto_save_tick(&mut self, now_ms: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(secs) = host::options().auto_save_seconds.filter(|&s| s > 0) else { return false };
        if !host::is_connected() || !host::capabilities().save_file {
            return false;
        }
        let interval_ms = secs.saturating_mul(1_000);
        let doc_ids: Vec<u64> = self.tabs.iter().map(|t| t.document_id).collect();
        let mut triggered = false;
        for doc_id in doc_ids {
            let should_save = self
                .with_tab_active(doc_id, |this| {
                    if !this.has_document
                        || !this.is_dirty()
                        || this.host.saving
                        || !this.can_host_overwrite()
                        || now_ms.saturating_sub(this.host.last_auto_save_ms) < interval_ms
                    {
                        return false;
                    }
                    this.host.last_auto_save_ms = now_ms;
                    // A Marp deck whose Markdown would lose edits is not written by itself (K0284, the user's Q2): the information bar says so.
                    let name = this.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
                    if !this.marp_losses(&name).is_empty() {
                        if !this.marp_auto_save_held {
                            this.marp_auto_save_held = true;
                            cx.notify();
                        }
                        return false;
                    }
                    true
                })
                .unwrap_or(false);
            if should_save {
                self.host_save_file_for_document(doc_id, SaveTrigger::Auto, window, cx, None);
                triggered = true;
            }
        }
        triggered
    }

    /// Tell the host when any tab's unsaved-changes mark changed (called each time the window is drawn; K0213 D10).
    pub(crate) fn host_sync_dirty(&mut self) {
        if !host::is_connected() {
            return;
        }
        let doc_ids: Vec<u64> = self.tabs.iter().map(|t| t.document_id).collect();
        for doc_id in doc_ids {
            self.with_tab_active(doc_id, |this| {
                if !this.has_document {
                    return;
                }
                let dirty = this.is_dirty();
                if dirty != this.host.last_dirty {
                    this.host.last_dirty = dirty;
                    let file_id = this.host.binding.as_ref().and_then(|b| b.file_id.clone());
                    host::emit(HostEvent::dirty_for(file_id, dirty));
                }
            });
        }
    }

    /// ⌘S with a host: `saveFile` for a document the host gave (and may be written), else 名前を付けて保存 (the file window). `false`
    /// when there is no host to ask (the editor's own way goes on). `then` runs once the host accepted the save.
    pub fn host_save(&mut self, trigger: SaveTrigger, window: &mut Window, cx: &mut Context<Self>, then: &mut Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>>) -> bool {
        if !host::is_connected() {
            return false;
        }
        let caps = host::capabilities();
        let writable = self.can_host_overwrite();
        if writable && caps.save_file {
            let doc_id = self.active_document_id();
            // A Marp deck kept as its Markdown: what the Markdown would lose of the edits is asked about first (K0284).
            let name = self.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
            let losses = if trigger == SaveTrigger::Auto { Vec::new() } else { self.marp_losses(&name) };
            if !losses.is_empty() {
                let cell: crate::save::ThenCell = std::rc::Rc::new(std::cell::RefCell::new(then.take()));
                let after = cell.clone();
                self.ask_marp_loss(losses, window, cx, Box::new(move |this, window, cx| this.host_save_file_for_document(doc_id, trigger, window, cx, cell.borrow_mut().take())), Some(after));
                return true;
            }
            self.host_save_file_for_document(doc_id, trigger, window, cx, then.take());
            return true;
        }
        if caps.list_folder && caps.save_file_as {
            if trigger == SaveTrigger::Auto {
                return true;
            }
            let then_cell = std::rc::Rc::new(std::cell::RefCell::new(then.take()));
            let then_later = then_cell.clone();
            if !self.ask_save_as_new_format_if_needed(
                window,
                cx,
                Box::new(move |this, window, cx| {
                    let then = then_later.borrow_mut().take();
                    this.open_host_file_dialog(crate::host_file_dialog::Mode::SaveAs, then, window, cx);
                }),
            ) {
                let then = then_cell.borrow_mut().take();
                self.open_host_file_dialog(crate::host_file_dialog::Mode::SaveAs, then, window, cx);
            }
            return true;
        }
        false
    }

    /// Shared post-`saveFile` success state transition for both UI/auto-save (`host_save_file_for_document`)
    /// and AI `app_save_document` (`ai::host_document`), scoped strictly to `doc_id` (K0213 R09 / 01-一元化).
    pub(crate) fn apply_host_save_ok(
        &mut self,
        doc_id: u64,
        file_id: Option<String>,
        new_version: String,
        trigger: SaveTrigger,
        name_saved: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let still_active = self.active_document_id() == doc_id;
        let updated = self.with_tab_active(doc_id, |this| {
            this.host.saving = false;
            if let Some(binding) = &mut this.host.binding {
                binding.version = new_version;
            }
            this.document.mark_clean();
            this.marp_auto_save_held = false;
            this.host.last_auto_save_ms = crate::clock::unix_millis();
            this.cleanup_active_autorecover_file();
            if still_active {
                let words = this.saved_words();
                this.set_status(words, cx);
                this.host_text_save_note(name_saved, cx);
            }
            host::emit(HostEvent::saved_for(file_id.clone(), trigger));
            if this.host.last_dirty {
                this.host.last_dirty = false;
                host::emit(HostEvent::dirty_for(file_id, false));
            }
        });
        if updated.is_some() {
            self.sync_open_documents_now(window, cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    /// Save the host-bound document `doc_id` asynchronously via `saveFile`, applying completion strictly to `doc_id`
    /// even if the user switched to another tab while the save was in flight (K0213 R09 / K-B31 / K-U23).
    pub(crate) fn host_save_file_for_document(
        &mut self,
        doc_id: u64,
        trigger: SaveTrigger,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>>,
    ) {
        let Some(bridge) = host::bridge_with(|c| c.save_file) else { return };
        let is_active = self.active_document_id() == doc_id;
        let shown = trigger != SaveTrigger::Auto && is_active;
        let prepared = self.with_tab_active(doc_id, |this| {
            if this.host.saving {
                return None;
            }
            let binding = this.host.binding.as_ref()?;
            let file_id = binding.file_id.clone();
            let version = binding.version.clone();
            let name = this.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
            if shown {
                this.begin_busy(crate::i18n::format("file.saving-progress", &[("name", &name)]).into(), window, cx);
            }
            let progress = this.progress.clone();
            let bytes = match progress.run(|| this.host_bytes(window, cx)) {
                Ok(bytes) => bytes,
                Err(error) => {
                    if shown {
                        this.end_busy(cx);
                    }
                    this.tell_save_failure(&error, cx);
                    return None;
                }
            };
            progress.made();
            if this.is_dirty() && !this.host.last_dirty {
                this.host.last_dirty = true;
                host::emit(HostEvent::dirty_for(file_id.clone(), true));
            }
            this.host.saving = true;
            if is_active {
                this.set_status(text("shell.host.saving").to_string(), cx);
            }
            Some((file_id, version, name, bytes))
        });
        let Some(Some((file_id, version, name_saved, bytes))) = prepared else { return };
        let size = bytes.len() as u64;
        cx.spawn_in(window, async move |this, cx| {
            let result = bridge.save_file(file_id.clone(), bytes, version, trigger).await;
            this.update_in(cx, |this, window, cx| {
                if shown {
                    let _ = this.with_tab_active(doc_id, |this| {
                        if result.is_ok() {
                            this.progress.bytes_begin(size);
                            this.progress.bytes_written(size);
                        }
                        this.end_busy(cx);
                    });
                }
                match result {
                    Ok(new_version) => {
                        if this.apply_host_save_ok(doc_id, file_id, new_version, trigger, Some(name_saved.as_str()), window, cx)
                            && let Some(then) = then
                        {
                            then(this, window, cx);
                        }
                    }
                    Err(failure) => {
                        let existed = this.with_tab_active(doc_id, |this| {
                            this.host.saving = false;
                        });
                        if existed.is_some() {
                            this.host_failed(failure, window, cx);
                        }
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// A host's refusal, as the design's table (5.7) has it: a message box with the host's words (or the editor's own); for the
    /// reasons that leave the document unsaved where it is, 名前を付けて保存 is offered next; a lost connection is in the status bar
    /// too. The changes are kept (the document stays dirty).
    pub(crate) fn host_failed(&mut self, failure: HostFailure, window: &mut Window, cx: &mut Context<Self>) {
        let own = match failure.reason {
            HostReason::Network => text("shell.host.error-network"),
            HostReason::Unauthorized => text("shell.host.error-unauthorized"),
            HostReason::Exists => text("shell.host.error-exists"),
            HostReason::TooLarge => text("shell.host.error-too-large"),
            HostReason::Other => text("shell.host.error-other"),
            _ => text("shell.host.error-save-as"),
        };
        let message = failure.message.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| own.to_string());
        if failure.reason == HostReason::Network {
            self.set_status(text("shell.host.error-network-status").to_string(), cx);
        }
        self.show_alert(text("shell.host.error-title"), message.into(), cx);
        let offer = matches!(failure.reason, HostReason::Locked | HostReason::Conflict | HostReason::NotFound | HostReason::NoPermission | HostReason::ReadOnly) && failure.offers_save_as();
        if offer && host::capabilities().list_folder && host::capabilities().save_file_as {
            self.open_host_file_dialog(crate::host_file_dialog::Mode::SaveAs, None, window, cx);
        }
    }

    /// 名前を付けて保存 / 書き出し / コピーを作成 once the file window decided: the bytes go to `saveFileAs` (to `overwrite` when the user
    /// agreed to replace a file). Saving as ties the document to the new file. `done` gets the host's answer (the window closes on `Ok`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn host_save_as(
        &mut self,
        kind: SaveKind,
        folder_id: String,
        name: String,
        bytes: Vec<u8>,
        overwrite: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: Box<dyn FnOnce(&mut Self, Result<SavedAs, HostFailure>, &mut Window, &mut Context<Self>)>,
    ) {
        let Some(bridge) = host::bridge_with(|c| c.save_file_as) else { return };
        let folder_hint = folder_id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = bridge.save_file_as(SaveAsRequest { kind, folder_id, name, bytes, overwrite_file_id: overwrite }).await;
            this.update_in(cx, |this, window, cx| {
                if let Ok(saved) = &result {
                    match kind {
                        SaveKind::SaveAs => {
                            let existing_file_id = this.host.binding.as_ref().and_then(|b| b.file_id.clone());
                            let new_file_id = existing_file_id.map(|_| saved.file_id.clone());
                            this.host.binding = Some(HostBinding {
                                file_id: new_file_id.clone(),
                                folder_id: Some(folder_hint),
                                version: saved.version.clone(),
                                initial_version: None,
                            });
                            // The document is the new file now (and writable: the host gave the lock with the file).
                            this.host.read_only = None;
                            this.file_name = Some(saved.file_name.clone().into());
                            window.set_window_title(&format!("{} - ibisOffice", saved.file_name));
                            this.document.mark_clean();
                            this.cleanup_active_autorecover_file();
                            this.opened_from_legacy = false;
                            let words = this.saved_words();
                            this.set_status(words, cx);
                            this.host_text_save_note(Some(&saved.file_name), cx);
                            host::emit(HostEvent::saved_for(new_file_id, SaveTrigger::User));
                            this.host_sync_dirty();
                            this.host_remember_recent(cx);
                        }
                        SaveKind::Export => this.set_status(text("shell.host.exported").to_string(), cx),
                        SaveKind::Copy => this.set_status(text("_shell.copy-saved").to_string(), cx),
                        SaveKind::New => {}
                    }
                }
                done(this, result, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The question about unsaved changes, if there are any, before `after` (another file replaces the document); without any, `after` goes
    /// on at once.
    pub(crate) fn host_after_unsaved_check(&mut self, after: HostAfter, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        if self.is_dirty() {
            self.host.after_confirm = Some(after);
            self.ask_to_save(false, cx);
        } else {
            self.host_run_after(after, window, cx);
        }
    }

    pub(crate) fn host_run_after(&mut self, after: HostAfter, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            HostAfter::Open => self.open_host_file_dialog(crate::host_file_dialog::Mode::Open, None, window, cx),
            HostAfter::OpenLocal => self.open_file_local(window, cx),
            HostAfter::New(kind) => self.new_file_in_window(kind, window, cx),
            HostAfter::Close => host::emit(HostEvent::CloseRequested),
        }
    }

    /// A document that is not the host's replaced this one (opened from local storage, a new one): the host is told, so it lets go of the
    /// lock of the file before.
    pub(crate) fn host_document_changed(&mut self, source: DocumentSource) {
        self.host.binding = None;
        self.host.read_only = None;
        self.host.last_dirty = false;
        self.host.saving = false;
        host::emit(HostEvent::DocumentChanged(source));
    }

    /// K0213 D10/D18/D21: when a secondary host-bound tab closes (after any unsaved confirmation),
    /// emit `documentClosed`, release only that tab's lock (`releaseFile`), and delete the file via
    /// `deleteFile({ fileId, ifVersion })` ONLY if it was created via `kind: 'new'` and never saved.
    pub(crate) fn host_on_tab_closed(&mut self, tab: &crate::tab_document::TabDocument, cx: &mut Context<Self>) {
        if !host::is_connected() {
            return;
        }
        let Some(binding) = tab.host.binding.as_ref() else { return };
        let Some(file_id) = binding.file_id.clone() else { return };
        host::emit(HostEvent::DocumentClosed { file_id: file_id.clone() });
        let never_saved = binding.is_never_saved_new_file().map(|(_, v)| v.to_string());
        let closed_name = tab.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
        let release_bridge = host::bridge_with(|c| c.release_file);
        let delete_bridge = host::bridge_with(|c| c.delete_file);
        cx.spawn(async move |this, cx| {
            if let Some(bridge) = release_bridge {
                let _ = bridge.release_file(file_id.clone()).await;
            }
            if let Some(if_version) = never_saved {
                if let Some(bridge) = delete_bridge {
                    let _ = bridge.delete_file(file_id, if_version).await;
                } else {
                    // K0213 D21 / K-B21a(c): host does not implement deleteFile -> inform the user in a single line.
                    let note = format("shell.ai.note.unused-file-kept", &[("name", &closed_name)]);
                    let _ = this.update(cx, |this, cx| {
                        this.ai_chat.host_notice = Some(note.clone());
                        this.set_status(note, cx);
                    });
                }
            }
        })
        .detach();
    }
}

/// The host's watermark over the window: the text repeated in rows, in a faint grey, the pointer going through it (it takes no clicks).
/// Not part of the file; drawn above the document and below the dialogs.
pub(crate) fn watermark_overlay(watermark: &host::Watermark, window: &Window) -> impl IntoElement {
    let size = window.viewport_size();
    let (font, gap) = (px(28.), px(90.));
    // Rows and columns enough to fill the window (about 0.6 em a character; the text and the gap decide the cell).
    let cell_w = font * (0.6 * watermark.text.chars().count() as f32 + 3.0);
    let columns = ((size.width / cell_w).ceil() as usize).max(1) + 1;
    let rows = ((size.height / (font + gap)).ceil() as usize).max(1) + 1;
    div()
        .id("host-watermark")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(gap)
        .pt(gap)
        .children((0..rows).map(|row| {
            div().flex().flex_none().gap(font * 3.0).ml(if row % 2 == 0 { px(0.) } else { -cell_w / 2.0 }).children((0..columns).map(|_| {
                div().flex_none().text_size(font).text_color(hsla(0., 0., 0.45, watermark.opacity)).child(watermark.text.clone())
            }))
        }))
}

/// A cell style as a text file (csv/tsv) opened gives it: the file's own font (#243), the cells at the top (#17), the number format that keeps
/// a value as typed (a leading zero, a date-like text), the theme's text colour and the format's index are what reading the text file puts there, not formatting
/// the file lost, so the "only the values are saved" note leaves them out.
fn text_file_only_style(style: &ibis_doc_model::CellStyle) -> ibis_doc_model::CellStyle {
    let default = ibis_doc_model::CellStyle::default();
    let mut style = style.clone();
    style.font = default.font;
    style.font_size = default.font_size;
    style.vertical = default.vertical;
    style.vertical_set = default.vertical_set;
    style.number_format = default.number_format;
    // The font colour of the workbook's theme (the text colour).
    style.color = default.color;
    style.color_theme = default.color_theme;
    style.xf = None;
    style
}
