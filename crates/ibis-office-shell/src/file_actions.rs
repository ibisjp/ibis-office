// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ファイル > 新規作成 (⌘N for a document) and the file actions every
//! format shares (コピーを作成…, 書き出し, 印刷…).
//!
//! A new file is an empty package written by `ibis_formats::blank_file`,
//! opened as a file is (`ibis_formats::open`), so it saves as an opened file
//! does; it has no path until saved (⌘S asks where).

use gpui_kit::*;
use crate::format::with_format;

use crate::editor::BaseEditor;

/// The new, empty file of `kind`. A drawing's model is its own blank (the page); its source is the blank package that stands behind every file the shell writes itself.
pub fn new_opened(kind: ibis_formats::Kind) -> Result<ibis_formats::Opened, String> {
    if kind == ibis_formats::Kind::Diagram {
        let source = ibis_formats::blank_file(kind).and_then(ibis_formats::open).map_err(|e| e.to_string())?.source;
        return Ok(ibis_formats::Opened { presentation: ibis_formats::blank(kind), source });
    }
    ibis_formats::blank_file_for_locale(kind, crate::i18n::language().code()).and_then(ibis_formats::open).map_err(|e| e.to_string())
}

impl BaseEditor {
    /// A new, empty file of `kind`: in this window when it shows no
    /// document, else in a new window.
    pub fn new_file(&mut self, kind: ibis_formats::Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        let opened = match new_opened(kind) {
            Ok(opened) => opened,
            Err(err) => {
                self.status = Some(crate::i18n::format("file.new-failed", &[("error", &err)]).into());
                return cx.notify();
            }
        };
        // A host that keeps the files: the new file replaces the document of this page (the host's iframe is one editor; another tab
        // would not be connected to the host), after the question about unsaved changes.
        if crate::host::is_connected() && self.has_document {
            self.host_after_unsaved_check(crate::host_editor::HostAfter::New(kind), window, cx);
            return;
        }
        let name: SharedString = next_new_file_name(kind);
        // The Web version has one editor per page: the new file is another tab (K0016).
        #[cfg(target_family = "wasm")]
        if self.has_document {
            crate::web::open_in_new_tab(crate::web::new_query(kind));
            return;
        }
        if self.has_document {
            if crate::settings::open_multiple_files_in_tabs() {
                self.open_new_tab(opened, name, window, cx);
            } else {
                crate::app::open_window_with(cx, move |editor, window, cx| editor.show_new(opened, name, window, cx));
            }
        } else {
            self.show_new(opened, name, window, cx);
        }
    }

    /// A new, empty file of `kind` in this window, in place of the document (with a host; the unsaved changes were asked about). The
    /// document is not the host's: the host is told.
    pub(crate) fn new_file_in_window(&mut self, kind: ibis_formats::Kind, window: &mut Window, cx: &mut Context<Self>) {
        match new_opened(kind) {
            Ok(opened) => {
                self.show_new(opened, next_new_file_name(kind), window, cx);
                self.host_document_changed(crate::host::DocumentSource::New);
            }
            Err(err) => self.set_status(crate::i18n::format("file.new-failed", &[("error", &err)]), cx),
        }
    }

    /// Show `opened`, a new file named `name` that has no path yet.
    pub(crate) fn show_new(&mut self, opened: ibis_formats::Opened, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.load(opened.presentation, name, window, cx);
        self.source = Some(std::sync::Arc::new(opened.source));
        // (A document gets its default design; a new presentation opens without the speaker notes.)
        with_format!(self, new_file_shown(self, cx));
        self.document.reset_history();
    }

    /// Show today's findings that require attention without editing the source.
    #[cfg(not(target_family = "wasm"))]
    pub fn open_sbom_action_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        let review = self.presentation().clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move {
                ibis_formats::sbom_review::open_action_queue(&review)
            }).await;
            this.update_in(cx, |this, _, cx| match result {
                Ok(opened) => crate::app::open_window_with(cx, move |editor, window, cx| {
                    editor.show_new(opened, next_new_file_name(ibis_formats::Kind::Workbook), window, cx)
                }),
                Err(error) => this.set_status(crate::i18n::format("xlsx.show-sbom-actions-failed", &[("error", &error)]), cx),
            }).ok();
        }).detach();
    }

    /// Open a refreshed review as a new workbook, keeping the source and its edits open.
    #[cfg(not(target_family = "wasm"))]
    pub fn refresh_sbom_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        if !ibis_formats::sbom_review::can_refresh(self.presentation()) {
            return;
        }
        let previous = self.presentation().clone();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            filters: crate::open_filters::extensions_filters("file.open-filter.subset.json", &[ibis_formats::document_types::EXT_JSON]),
            multiple: false,
            prompt: Some(crate::i18n::text("xlsx.refresh-sbom-review").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let result = cx.background_executor().spawn(async move {
                use std::io::Read;
                const LIMIT: u64 = 32 * 1024 * 1024;
                let mut data = Vec::new();
                std::fs::File::open(&path).and_then(|file| file.take(LIMIT + 1).read_to_end(&mut data))
                    .map_err(|err| err.to_string())?;
                if data.len() as u64 > LIMIT {
                    return Err("Scan exceeds the 32 MiB input limit".into());
                }
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                let bytes = ibis_formats::sbom_review::refresh_xlsx(&previous, (&name, &data))?;
                ibis_formats::open(bytes).map_err(|err| err.to_string())
            }).await;
            this.update_in(cx, |this, _, cx| match result {
                Ok(opened) => crate::app::open_window_with(cx, move |editor, window, cx| {
                    editor.show_new(opened, next_new_file_name(ibis_formats::Kind::Workbook), window, cx)
                }),
                Err(error) => this.set_status(crate::i18n::format("xlsx.refresh-sbom-review-failed", &[("error", &error)]), cx),
            }).ok();
        }).detach();
    }

    /// ファイル > 新規 > テンプレートから新規作成… (New from Template...)
    pub fn new_from_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false, filters: Vec::new(),
                multiple: false,
                prompt: Some(crate::i18n::text("pptx.new-from-template").into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                this.update_in(cx, |this, window, cx| this.open_template(path, window, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = window;
            self.status = Some(crate::i18n::text("_shell.not-available-in-the-browser-version-yet").into());
            cx.notify();
        }
    }

    /// The template picked: a new file made of it in a window of its own when this window shows a document (as `new_file` does, and as
    /// Office opens a template: the open workbook, with a cell being typed in and edits not saved, is not replaced), else in this one.
    #[cfg(not(target_family = "wasm"))]
    pub fn open_template(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_document {
            crate::app::open_window_with(cx, move |editor, window, cx| editor.new_from_template_path(path, window, cx));
        } else {
            self.new_from_template_path(path, window, cx);
        }
    }

    /// テンプレートファイル `path` を読み込み、未保存の新規プレゼンテーションとして開く。
    #[cfg(not(target_family = "wasm"))]
    pub fn new_from_template_path(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        let read_path = path.clone();
        let tmpl_name: SharedString = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
        self.set_status(crate::i18n::format("file.opening", &[("name", &tmpl_name)]), cx);
        let closed = self.closed;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { crate::read_file::read_file_staged(&read_path) }).await;
            this.update_in(cx, |this, window, cx| match result {
                _ if this.closed != closed => {}
                Ok(loaded) => {
                    if let Some((format, _)) = &loaded.foreign_original {
                        this.fail_loading(format.read_only_message().to_string(), cx);
                        return;
                    }
                    let name: SharedString = next_new_file_name(ibis_formats::Kind::of(&loaded.presentation));
                    this.load(loaded.presentation, name, window, cx);
                    this.set_loaded_source(loaded.source);
                    this.set_book_rest(loaded.rest, window);
                    this.path = None;
                    this.document.set_file(None);
                    this.document.reset_history();
                    // K0170 (recent_files_rule): the template file taken for a new document is remembered as the file the user chose (a new document of its own has no path yet): not a way of opening a document.
                    this.recent_files = crate::recent_files::add(&path);
                    crate::app::set_app_menus(cx);
                    this.set_status(crate::i18n::text("file.new-from-template-done").to_string(), cx);
                    crate::timing::document_loaded(window);
                }
                Err(err) => {
                    this.fail_loading(crate::i18n::format("file.open-failed", &[("name", &tmpl_name), ("error", &crate::read_file::readable(&err))]), cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

/// The name a new file shows until it is saved (the first one: 文書 1.docx, Book1.xlsx, Presentation1.pptx).
pub fn new_file_name(kind: ibis_formats::Kind) -> SharedString {
    (crate::format::info(kind).new_file_name)()
}

ibis_tls::thread_local! {
    /// How many new files of each kind (document, workbook, presentation) this session has made. Closing one does not give its number back (as in Office).
    static NEW_FILES: std::cell::Cell<[u32; 5]> = const { std::cell::Cell::new([0; 5]) };
}

fn kind_slot(kind: ibis_formats::Kind) -> usize {
    match kind {
        ibis_formats::Kind::Document => 0,
        ibis_formats::Kind::Workbook => 1,
        ibis_formats::Kind::Presentation => 2,
        ibis_formats::Kind::Pdf => 3,
        ibis_formats::Kind::Diagram => 4,
    }
}

/// `name` (such as `文書 1.docx`) with the number before the extension replaced by `n`.
pub(crate) fn numbered_name(name: &str, n: u32) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) => (stem, format!(".{ext}")),
        None => (name, String::new()),
    };
    format!("{}{n}{ext}", stem.trim_end_matches(|c: char| c.is_ascii_digit()))
}

/// The name of the next new file of `kind`: the first is 1, then 2, 3… counted per kind over the session. Both the window's title and the
/// default name of the Save dialog come from it (the file's name until it is saved).
pub fn next_new_file_name(kind: ibis_formats::Kind) -> SharedString {
    let n = NEW_FILES.with(|c| {
        let mut counts = c.get();
        counts[kind_slot(kind)] += 1;
        c.set(counts);
        counts[kind_slot(kind)]
    });
    numbered_name(&new_file_name(kind), n).into()
}

/// Start counting from 1 again (the scenarios).
pub fn reset_new_file_numbers() {
    NEW_FILES.with(|c| c.set([0; 5]));
}

impl BaseEditor {
    /// The open file as it would be saved now.
    pub fn current_bytes(&self) -> Result<Vec<u8>, String> {
        if self.is_foreign_read_only() {
            if self.jtd_gallery { return Err(crate::i18n::text("file.jtd-gallery-export-disabled").to_string()); }
            return ibis_jtd::export_docx(self.presentation()).map_err(|e| e.to_string());
        }
        if let Some(why) = crate::format::with_format!(self, save_refused(self)) {
            return Err(why);
        }
        let source = self.source.clone().ok_or(crate::i18n::text("_shell.this-file-cannot-be-saved-yet").to_string())?;
        // save-bytes-ok: the document as it is now for a PDF, a print or a picture (`current_bytes`, no file of a name).
        let bytes = ibis_doc_service::save_bytes::package(&source, &self.presentation_for_save()).map_err(crate::save::save_error_text)?;
        Ok(self.without_signatures(bytes, false).0)
    }

    /// Write the file as it is now to `path`, leaving the file's own path.
    #[cfg(not(target_family = "wasm"))]
    pub fn copy_to(&self, path: &std::path::Path) -> Result<(), String> {
        self.copy_job(path, None)?()
    }

    /// `copy_to` of `model` (this document's, with something put in it) in place of the model as it is now.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn copy_model_to(&self, path: &std::path::Path, model: ibis_doc_model::Presentation) -> Result<(), String> {
        self.copy_job(path, Some(model))?()
    }

    /// `copy_to`, the copy made and written on another thread with the box over the window meanwhile (K0200), then told.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn copy_to_then(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let job = match self.copy_job(&path, None) {
            Ok(job) => job,
            Err(error) => return self.report_written(Err(error), cx),
        };
        let label = crate::save::busy_label("file.saving-progress", &path);
        self.write_in_background(label, job, window, cx, |this, result, _, cx| {
            this.report_written(result.map(|()| crate::i18n::text("_shell.copy-saved").to_string()), cx)
        });
    }

    /// The making and writing of a copy at `path` (`copy_to`), from `given` or else a copy of the model as it is now: nothing of the window in it.
    #[cfg(not(target_family = "wasm"))]
    fn copy_job(&self, path: &std::path::Path, given: Option<ibis_doc_model::Presentation>) -> Result<Box<dyn FnOnce() -> Result<(), String> + Send + 'static>, String> {
        if self.is_foreign_read_only() { return Err(self.foreign_read_only_message().to_string()); }
        if self.foreign_source_path.as_deref().is_some_and(|original| crate::save::same_file(original, path) || path.extension().and_then(|ext| ext.to_str()).is_some_and(ibis_jtd::is_native_extension)) {
            return Err(crate::i18n::text("file.jtd-source-protected").to_string());
        }
        if let Some(why) = crate::format::with_format!(self, save_refused(self)) {
            return Err(why);
        }
        let source = self.source.clone().ok_or(crate::i18n::text("_shell.this-file-cannot-be-saved-yet").to_string())?;
        enum Made {
            Bytes(Vec<u8>),
            Package(ibis_doc_model::Presentation),
        }
        // What is written under the copy's name: the one choice of every save (`ibis_doc_service::save_bytes`), as a save under that name.
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let edited = given.is_some() || self.is_dirty();
        let model = given.map_or_else(|| self.presentation_for_save(), std::borrow::Cow::Owned);
        let planned = {
            let request = ibis_doc_service::save_bytes::SaveRequest { model: &model, source: Some(&source), name: &name, facts: self.save_facts(), sheet: self.save_sheet(), copy: true };
            ibis_doc_service::save_bytes::plan(&request)
        };
        let (made, may_protect) = match planned.map_err(crate::save::save_error_text)? {
            ibis_doc_service::save_bytes::Planned::Bytes(other) => (Made::Bytes(other.bytes), other.protect),
            ibis_doc_service::save_bytes::Planned::Package => (Made::Package(model.into_owned()), true),
        };
        // A signed file that was edited: the copy is written without the signatures (as a save is).
        let other_kind = self.path.as_deref().and_then(|own| own.extension()).map(|e| e.to_ascii_lowercase()) != path.extension().map(|e| e.to_ascii_lowercase());
        let strip = self.signature.present && (other_kind || edited);
        // A copy keeps the protection of the file.
        let password = self.protection_password.clone().filter(|_| may_protect);
        let path = path.to_path_buf();
        Ok(Box::new(move || {
            let bytes = match made {
                Made::Bytes(bytes) => bytes,
                Made::Package(model) => ibis_doc_service::save_bytes::package(&source, &model).map_err(crate::save::save_error_text)?,
            };
            let (bytes, _) = crate::save::without_signatures_if(bytes, strip);
            let bytes = match &password {
                Some(password) => crate::save::protect(&bytes, password)?,
                None => bytes,
            };
            crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))
        }))
    }

    /// Export the recognized JTD content as a separate, editable DOCX.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn export_foreign_docx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_foreign_read_only() || self.jtd_gallery { return; }
        let (stem, _) = self.name_parts();
        self.ask_path(format!("{stem}.docx"), window, cx, |this, path, _, cx| {
            let result = this.export_foreign_docx_to(&path)
                .map(|()| crate::i18n::text("file.docx-done").to_string())
                .map_err(|error| error.to_string());
            this.report_written(result, cx);
        });
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn export_foreign_docx_to(&self, path: &std::path::Path) -> Result<(), String> {
        if !self.is_foreign_read_only() || self.jtd_gallery || !ibis_formats::document_types::path_has_ext(path, ibis_formats::document_types::EXT_DOCX)
            || self.path.as_deref().is_some_and(|original| crate::save::same_file(original, path)) {
            return Err(self.foreign_read_only_message().to_string());
        }
        let bytes = ibis_jtd::export_docx(self.presentation()).map_err(|e| e.to_string())?;
        crate::save::write_replacing(path, &bytes).map_err(|e| crate::save::cannot_write(path, &e))
    }

    /// Export the recognized JTD content as a separate HTML document.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn export_foreign_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_foreign_read_only() { return; }
        let (stem, _) = self.name_parts();
        self.ask_path(format!("{stem}.html"), window, cx, |this, path, _, cx| {
            let result = this.export_foreign_html_to(&path)
                .map(|()| crate::i18n::text("file.html-done").to_string())
                .map_err(|error| error.to_string());
            this.report_written(result, cx);
        });
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn export_foreign_html_to(&self, path: &std::path::Path) -> Result<(), String> {
        if !self.is_foreign_read_only() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("html"))
            || self.path.as_deref().is_some_and(|original| crate::save::same_file(original, path)) {
            return Err(self.foreign_read_only_message().to_string());
        }
        let bytes = ibis_jtd::export_html(self.presentation()).map_err(|e| e.to_string())?;
        crate::save::write_replacing(path, &bytes).map_err(|e| crate::save::cannot_write(path, &e))
    }

    /// ファイル > パスワードで保護…: the window that sets the password (or takes it off).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn protect_with_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had = self.protection_password.is_some();
        self.ask_password_to_set(had, window, cx);
    }

    /// (The Web version does not protect files with a password yet.)
    #[cfg(target_family = "wasm")]
    pub(crate) fn protect_with_password(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_status(crate::i18n::text("_shell.not-available-in-the-browser-version-yet").to_string(), cx);
    }

    /// The password of the file set (`Some`) or taken off (`None`), and the file saved so (the
    /// password is in what is saved).
    #[cfg(not(target_family = "wasm"))]
    pub fn set_protection(&mut self, password: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let on = password.is_some();
        self.protection_password = password;
        // A file that is not written over (the read-only attribute, a password to modify not given) keeps the password for the save under another name (`can_overwrite_own_file`).
        match self.path.clone().filter(|_| self.can_overwrite_own_file()) {
            Some(path) => {
                // save-entry-ok: the file is written again under its own name, with the password set or taken off
                self.save_to_then(path, window, cx, move |this, result, _, cx| match result {
                    Ok(()) => this.set_status(i18n_status(on), cx),
                    Err(err) => this.tell_save_failure(&err, cx),
                });
            }
            None => self.set_status(crate::i18n::text("_shell.the-password-is-applied-when-you-save-the-file").to_string(), cx),
        }
    }

    /// The file's name without its extension, and its extension.
    pub fn name_parts(&self) -> (String, String) {
        let name = self.file_name.clone().unwrap_or_default().to_string();
        match name.rsplit_once('.') {
            Some((stem, ext)) => (stem.to_string(), ext.to_ascii_lowercase()),
            None => (name, String::new()),
        }
    }

    /// Ask for a new path (in the file's folder, named `name`), then run
    /// `then` with it.
    #[cfg(not(target_family = "wasm"))]
    pub fn ask_path(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, std::path::PathBuf, &mut Window, &mut Context<Self>) + 'static) {
        self.ask_path_as(crate::save::RefusedWay::Export, name, window, cx, then);
    }

    /// `ask_path`, a refusal told as `way` says.
    #[cfg(not(target_family = "wasm"))]
    pub fn ask_path_as(&mut self, way: crate::save::RefusedWay, name: String, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, std::path::PathBuf, &mut Window, &mut Context<Self>) + 'static) {
        // The one place every export and copy asks where to write: the format's refusal (a presentation's master view is closed
        // first) is told here, before the dialog, and again once the path is chosen, so no kind of file can be left out.
        if self.refuse_as(way, cx) {
            return;
        }
        // A signed file: an export or a changed copy does not carry valid signatures, so asked first (the one place for them all).
        let then = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
        let later = then.clone();
        let again_name = name.clone();
        let signature_way = match way {
            crate::save::RefusedWay::Export | crate::save::RefusedWay::Print => crate::signature::SignatureWay::Export,
            crate::save::RefusedWay::Save | crate::save::RefusedWay::Copy => crate::signature::SignatureWay::Save,
        };
        if self.confirm_signature_loss(signature_way, window, cx, move |this, window, cx| {
            if let Some(then) = later.borrow_mut().take() {
                this.ask_path_as(way, again_name.clone(), window, cx, then);
            }
        }) {
            return;
        }
        let Some(then) = then.borrow_mut().take() else { return };
        let directory = self
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| self.new_file_save_folder());
        let picked = crate::save::prompt_new_path(cx, &directory, Some(&name), &[]);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            this.update_in(cx, |this, window, cx| {

                if this.refuse_as(way, cx) {
                    return;
                }
                then(this, path, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// `report` for what writes a file (a save, a copy, an export): a failure is told in the message box of every save (`tell_save_failure`), with its reason.
    pub fn report_written(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        match result {
            Ok(done) => self.report(Ok(done), cx),
            Err(detail) => self.tell_save_failure(&detail, cx),
        }
    }

    pub fn report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        self.status = Some(match result {
            Ok(done) => done.into(),
            Err(err) => err.into(),
        });
        cx.notify();
    }

    /// ファイル > コピーを作成…: save the file as it is now to another
    /// path; the window keeps the file's own path.
    pub fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_foreign_read_only() {
            self.set_status(self.foreign_read_only_message().to_string(), cx);
            return;
        }
        self.commit_pending_edit(window, cx);
        // The browser version (with or without a host): the copy is downloaded at once, as the file is now (the changes so far included). It is not a save, so the unsaved-changes
        // mark stays (K0037).
        #[cfg(target_family = "wasm")]
        {
            if !self.refuse_as(crate::save::RefusedWay::Copy, cx) {
                let (stem, ext) = self.name_parts();
                let name = crate::i18n::format("file.copy-name", &[("name", &stem), ("ext", &ext)]);
                match self.host_bytes(window, cx) {
                    Ok(bytes) => {
                        // After the host's `beforeLocalSave` where it has one (K0130; the copy is `save`: the document itself).
                        let after: crate::local_save::AfterLocalSave = Box::new(|this, _, cx| this.set_status(crate::i18n::text("_shell.copy-saved").to_string(), cx));
                        if !self.download_gated(name, "application/octet-stream".into(), bytes, crate::host::LocalSaveKind::Save, Some(after), window, cx) {
                            self.set_status(crate::i18n::text("_shell.copy-saved").to_string(), cx);
                        }
                    }
                    Err(error) => self.tell_save_failure(&error, cx),
                }
            }
            return;
        }
        // A host that keeps the files: its file window, and the copy goes to `saveFileAs` (the document stays the host's own file).
        #[cfg(not(target_family = "wasm"))] // The browser build has returned above.
        if crate::host::capabilities().list_folder && crate::host::capabilities().save_file_as {
            if !self.refuse_as(crate::save::RefusedWay::Copy, cx) {
                // A signed file that was edited: asked first.
                if self.confirm_signature_loss(crate::signature::SignatureWay::Save, window, cx, |this, window, cx| this.save_copy(window, cx)) {
                    return;
                }
                self.open_host_copy_dialog(window, cx);
            }
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, ext) = self.name_parts();
            self.ask_path_as(crate::save::RefusedWay::Copy, crate::i18n::format("file.copy-name", &[("name", &stem), ("ext", &ext)]), window, cx, |this, path, window, cx| {
                // (A copy as .odt loses what a save as .odt does: the same question.)
                this.after_save_loss_confirmed(path.clone(), window, cx, Box::new(move |this, window, cx| {
                    this.copy_to_then(path, window, cx);
                }));
            });
        }
    }

    /// The file as it is now, as a PDF at `pdf`: saved to a temporary file
    /// and drawn by this program's `--export pdf` (on another thread).
    #[cfg(not(target_family = "wasm"))]
    pub fn write_pdf(&self, pdf: std::path::PathBuf) -> Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String> {
        self.write_pdf_with(pdf, false)
    }

    /// As `write_pdf`; `printing` makes a presentation's PDF as 印刷の設定 say
    /// (the slides, handouts, colour, frame).
    #[cfg(not(target_family = "wasm"))]
    pub fn write_pdf_with(&self, pdf: std::path::PathBuf, printing: bool) -> Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String> {
        // A PDF (or an XPS or OFD file) that is looked at is the PDF to write: its file as it is (made again through the export it would have no pages).
        if self.kind() == ibis_formats::Kind::Pdf
            && let Some(original) = self.presentation().pdf_protection.as_ref().map(|p| p.original.clone()).or_else(|| self.presentation().pdf_bytes.clone())
        {
            return Ok(Box::new(move || {
                crate::save::write_replacing(&pdf, &original).map_err(|e| crate::save::cannot_write(&pdf, &e))?;
                Ok(pdf)
            }));
        }

        if self.foreign_source_path.as_deref().is_some_and(|original| crate::save::same_file(original, &pdf)) {
            return Err(crate::i18n::text("file.jtd-source-protected").to_string());
        }
        if self.is_foreign_read_only() && self.path.as_deref().is_some_and(|p| crate::save::same_file(p, &pdf)) {
            return Err(self.foreign_read_only_message().to_string());
        }

        let jtd_original_path = self.foreign_source_path.clone().or_else(|| self.is_foreign_read_only().then(|| self.path.clone()).flatten());
        let job = with_format!(self, pdf_job(self, printing))?;
        let (stem, mut ext) = self.name_parts();
        if self.is_foreign_read_only() { ext = ibis_formats::document_types::EXT_DOCX.into(); }
        let own_args = with_format!(self, export_args(self));
        let mut job = job;
        if !printing && job.format == "pdf" {
            job.format = crate::settings_dialog::export_pdf_standard();
        }
        Ok(Box::new(move || {
            let data = made_pdf(job, &stem, &ext, own_args)?;
            let mut dest = pdf;
            if let Err(e) = crate::save::write_replacing(&dest, &data) {
                if !printing {
                    return Err(crate::save::cannot_write(&dest, &e));
                }
                let parent = dest.parent().map(std::path::Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
                let mut wrote = false;
                for n in 1..=99 {
                    let alt = parent.join(format!("{stem}-{n}.pdf"));
                    if jtd_original_path.as_deref().is_some_and(|original| crate::save::same_file(original, &alt)) {
                        continue;
                    }
                    if crate::save::write_replacing(&alt, &data).is_ok() {
                        dest = alt;
                        wrote = true;
                        break;
                    }
                }
                if !wrote {
                    return Err(crate::save::cannot_write(&dest, &e));
                }
            }
            Ok(dest)
        }))
    }

    /// ファイル > 書き出し > Web ページ: the document as one HTML page at `target`, its charts and SmartArt as pictures (#208). The work is `--export html` of a copy of the document
    /// (the one place that draws them: `ibis_office_app::html_export`), a job to run off the window's thread.
    #[cfg(not(target_family = "wasm"))]
    pub fn write_html_with_pictures(&self, target: std::path::PathBuf, sheet: Option<usize>) -> Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String> {
        let crate::format::PdfJob { bytes, .. } = with_format!(self, pdf_job(self, false))?;
        let (stem, ext) = self.name_parts();
        let own_args = with_format!(self, export_args(self));
        Ok(Box::new(move || {
            let dir = ibis_doc_model::app_temp::app_temp_dir().join(format!("ibisoffice-html-job-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let out = dir.join("out");
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let file = dir.join(format!("{stem}.{ext}"));
            std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
            let mut cmd = std::process::Command::new(export_program()?);
            cmd.args(["--export", "html", "--out-dir"]).arg(&out).args(&own_args);
            if let Some(sheet) = sheet {
                // A workbook's page is one sheet (the 1-based `--range` of it).
                cmd.args(["--range", &sheet.to_string()]);
            }
            cmd.arg(&file);
            let status = crate::save::run_export_program(&mut cmd).map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(crate::i18n::format("file.pdf-exit", &[("status", &status)]));
            }
            let made = std::fs::read(out.join(format!("{stem}.html"))).map_err(|e| e.to_string())?;
            crate::save::write_replacing(&target, &made).map_err(|e| crate::save::cannot_write(&target, &e))?;
            let _ = std::fs::remove_dir_all(&dir);
            Ok(target)
        }))
    }

    /// The file as it is now, as PNG pictures at `png`: saved to a temporary file
    /// and drawn by this program's `--export png` (on another thread).
    #[cfg(not(target_family = "wasm"))]
    pub fn write_png(&self, png: std::path::PathBuf, slide: Option<usize>) -> Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String> {

        if self.foreign_source_path.as_deref().is_some_and(|original| crate::save::same_file(original, &png)) {
            return Err(crate::i18n::text("file.jtd-source-protected").to_string());
        }
        if self.is_foreign_read_only() && self.path.as_deref().is_some_and(|p| crate::save::same_file(p, &png)) {
            return Err(self.foreign_read_only_message().to_string());
        }
        let jtd_original_path = self.foreign_source_path.clone().or_else(|| self.is_foreign_read_only().then(|| self.path.clone()).flatten());

        let bytes = self.current_bytes()?;
        let (stem, mut ext) = self.name_parts();
        if self.is_foreign_read_only() { ext = ibis_formats::document_types::EXT_DOCX.into(); }
        let own_args = with_format!(self, export_args(self));
        let read_only_message = self.foreign_read_only_message().to_string();
        Ok(Box::new(move || {
            let dir = ibis_doc_model::app_temp::app_temp_dir().join(format!("ibisoffice-export-png-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let out = dir.join("out");
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let file = dir.join(format!("{stem}.{ext}"));
            std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
            let program = export_program()?;
            let mut cmd = std::process::Command::new(program);
            cmd.args(["--export", "png", "--out-dir"]).arg(&out);
            if let Some(num) = slide {
                cmd.args(["--range", &num.to_string()]);
            }
            cmd.args(&own_args);
            let status = crate::save::run_export_program(cmd.arg(&file)).map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(crate::i18n::format("file.png-exit", &[("status", &status)]));
            }
            let mut made: Vec<_> = std::fs::read_dir(&out)
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
                .collect();
            made.sort();
            if made.is_empty() {
                return Err(crate::i18n::text("_shell.could-not-create-the-png").to_string());
            }
            if made.len() == 1 {
                let data = std::fs::read(&made[0]).map_err(|e| e.to_string())?;
                crate::save::write_replacing(&png, &data).map_err(|e| crate::save::cannot_write(&png, &e))?;
            } else {
                // The pictures' bytes are the second half as one (K0200 T5).
                let all: u64 = made.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
                ibis_formats::progress::of_this_thread().bytes_begin_all(all);
                let parent = png.parent().unwrap_or_else(|| std::path::Path::new("."));
                let target_stem = png.file_stem().and_then(|s| s.to_str()).unwrap_or(&stem);
                let mut before: Option<std::path::PathBuf> = None;
                for (idx, p) in made.iter().enumerate() {
                    let dest = parent.join(format!("{target_stem}-{:02}.png", idx + 1));

                    if jtd_original_path.as_deref().is_some_and(|original| crate::save::same_file(original, &dest)) {
                        return Err(read_only_message.clone());
                    }
                    let data = std::fs::read(p).map_err(|e| e.to_string())?;
                    crate::save::write_beside(before.as_deref(), &dest, &data)?;
                    before = Some(dest);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
            Ok(png)
        }))
    }

    /// ファイル > 書き出し > アニメーション GIF（.gif）: the presentation as an animated GIF picture.
    #[cfg(not(target_family = "wasm"))]
    pub fn write_gif(&self, gif_path: std::path::PathBuf, seconds_per_slide: Option<f32>) -> Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String> {
        if self.foreign_source_path.as_deref().is_some_and(|original| crate::save::same_file(original, &gif_path))
            || (self.is_foreign_read_only() && self.path.as_deref().is_some_and(|original| crate::save::same_file(original, &gif_path))) {
            return Err(crate::i18n::text("file.jtd-source-protected").to_string());
        }
        let bytes = self.current_bytes()?;
        let (stem, ext) = self.name_parts();
        let own_args = with_format!(self, export_args(self));
        let delay_ms = ((seconds_per_slide.unwrap_or(2.0).max(0.1)) * 1000.0) as u64;
        Ok(Box::new(move || {
            let dir = ibis_doc_model::app_temp::app_temp_dir().join(format!("ibisoffice-export-gif-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let out = dir.join("out");
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let file = dir.join(format!("{stem}.{ext}"));
            std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
            let program = export_program()?;
            let mut cmd = std::process::Command::new(program);
            cmd.args(["--export", "png", "--out-dir"]).arg(&out);
            cmd.args(&own_args);
            let status = crate::save::run_export_program(cmd.arg(&file)).map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(crate::i18n::format("file.png-exit", &[("status", &status)]));
            }
            let mut made: Vec<_> = std::fs::read_dir(&out)
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
                .collect();
            made.sort();
            if made.is_empty() {
                return Err(crate::i18n::text("_shell.could-not-create-the-gif").to_string());
            }

            use image::codecs::gif::{GifEncoder, Repeat};
            use image::{Delay, Frame};

            let mut gif = Vec::new();
            let mut encoder = GifEncoder::new_with_speed(&mut gif, GIF_COLOUR_SPEED);
            encoder.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;

            // The second half: each picture put in the GIF as written (K0200 T5).
            let progress = ibis_formats::progress::of_this_thread();
            progress.bytes_begin(made.len() as u64);
            for p in &made {
                let img = image::open(p).map_err(|e| e.to_string())?.to_rgba8();
                let frame = Frame::from_parts(img, 0, 0, Delay::from_saturating_duration(std::time::Duration::from_millis(delay_ms)));
                encoder.encode_frame(frame).map_err(|e| e.to_string())?;
                progress.bytes_written(1);
            }
            drop(encoder);
            // (The pictures were the second half of the progress: the bytes are not counted again.)
            ibis_formats::progress::Progress::default().run(|| crate::save::write_replacing(&gif_path, &gif)).map_err(|e| crate::save::cannot_write(&gif_path, &e))?;

            let _ = std::fs::remove_dir_all(&dir);
            Ok(gif_path)
        }))
    }

    /// ファイル > 書き出し > PDF: the file as it is now, as a PDF where the
    /// user says.
    pub fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        with_format!(self, prepare_print_or_export(self, cx));
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.pdf"), window, cx, |this, path, window, cx| {
                let label = crate::save::busy_label("file.exporting-progress", &path);
                let job = match this.write_pdf(path) {
                    Ok(job) => job,
                    Err(err) => return this.report_written(Err(err.to_string()), cx),
                };
                this.report(Ok(crate::i18n::text("_shell.exporting-to-pdf").into()), cx);
                this.write_in_background(label, job, window, cx, |this, result, _, cx| {
                    this.report_written(result.map(|p| crate::i18n::format("file.pdf-done", &[("path", &crate::save::shown_path(&p))])), cx)
                });
            });
        }
        #[cfg(target_family = "wasm")]
        {
            // A signed file: the PDF does not carry the signatures, so asked first (a native export asks in `ask_path_as`).
            if self.confirm_signature_loss(crate::signature::SignatureWay::Export, window, cx, |this, window, cx| this.export_pdf(window, cx)) {
                return;
            }
            self.web_export_pdf(window, cx);
        }
    }

    /// ファイル > 書き出し > PNG 画像（.png）: the file as PNG pictures where
    /// the user says.
    pub fn export_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.png"), window, cx, |this, path, window, cx| {
                let label = crate::save::busy_label("file.exporting-progress", &path);
                let job = match this.write_png(path, None) {
                    Ok(job) => job,
                    Err(err) => return this.report_written(Err(err.to_string()), cx),
                };
                this.report(Ok(crate::i18n::text("_shell.exporting-png").into()), cx);
                this.write_in_background(label, job, window, cx, |this, result, _, cx| {
                    this.report_written(result.map(|p| crate::i18n::format("file.png-done", &[("path", &crate::save::shown_path(&p))])), cx)
                });
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 書き出し > OpenDocument プレゼンテーション（.odp）: the presentation as an OpenDocument presentation.
    pub fn export_odp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.odp"), window, cx, |this, path, window, cx| {
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200); a new file beside it, moved over the name when whole.
                let job = this.named_save_job(&path);
                let done = crate::i18n::format("file.odp-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let bytes = job.bytes()?;
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// スライド > 現在のスライドを画像として書き出し…: the current slide as a PNG picture.
    pub fn export_current_slide_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        let slide_index = self.presentation().slide_index(self.current_slide).map_or(0, |i| i + 1);
        #[cfg(target_family = "wasm")]
        let _ = slide_index;
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(crate::i18n::format("_shell.stem-slide-slide-index-png", &[("stem", &stem), ("slide_index", &slide_index)]), window, cx, move |this, path, window, cx| {
                let label = crate::save::busy_label("file.exporting-progress", &path);
                let job = match this.write_png(path, Some(slide_index)) {
                    Ok(job) => job,
                    Err(err) => return this.report_written(Err(err.to_string()), cx),
                };
                this.report(Ok(crate::i18n::text("_shell.exporting-png").into()), cx);
                this.write_in_background(label, job, window, cx, |this, result, _, cx| {
                    this.report_written(result.map(|p| crate::i18n::format("file.png-done", &[("path", &crate::save::shown_path(&p))])), cx)
                });
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// スライド > すべてのスライドを画像として書き出し…: all slides as PNG pictures.
    pub fn export_all_slides_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_png(window, cx);
    }

    /// ファイル > 書き出し > アニメーション GIF（.gif）: save as an animated GIF picture.
    pub fn export_gif(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.gif"), window, cx, |this, path, window, cx| {
                let label = crate::save::busy_label("file.exporting-progress", &path);
                let job = match this.write_gif(path, None) {
                    Ok(job) => job,
                    Err(err) => return this.report_written(Err(err.to_string()), cx),
                };
                this.report(Ok(crate::i18n::text("_shell.exporting-gif").into()), cx);
                this.write_in_background(label, job, window, cx, |this, result, _, cx| {
                    this.report_written(result.map(|p| crate::i18n::format("file.gif-done", &[("path", &crate::save::shown_path(&p))])), cx)
                });
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 書き出し > PowerPoint スライドショー（.ppsx）: save as a .ppsx slide show.
    pub fn export_ppsx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.ppsx"), window, cx, |this, path, window, cx| {
                if this.source.is_none() {
                    return this.report_written(Err(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string()), cx);
                }
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200); what the name says, as every save (`save_bytes`).
                let job = this.named_save_job(&path);
                let strip = this.signature.present;
                let done = crate::i18n::format("file.ppsx-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let bytes = job.bytes()?;
                    let (bytes, _) = crate::save::without_signatures_if(bytes, strip);
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 書き出し > PowerPoint テンプレート（.potx）: save as a .potx template.
    pub fn export_potx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.potx"), window, cx, |this, path, window, cx| {
                if this.source.is_none() {
                    return this.report_written(Err(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string()), cx);
                }
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200); what the name says, as every save (`save_bytes`).
                let job = this.named_save_job(&path);
                let strip = this.signature.present;
                let done = crate::i18n::format("file.potx-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let bytes = job.bytes()?;
                    let (bytes, _) = crate::save::without_signatures_if(bytes, strip);
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 書き出し > Office テーマ（.thmx）: save the current presentation theme as a .thmx file.
    pub fn export_thmx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.thmx"), window, cx, |this, path, window, cx| {
                let source = match this.source.clone() {
                    Some(s) => s,
                    None => return this.report_written(Err(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string()), cx),
                };
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200).
                let model = this.presentation().clone();
                let done = crate::i18n::format("file.thmx-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let theme_name = path.file_stem().and_then(|s| s.to_str());
                    let bytes = source.save_theme(&model, theme_name).map_err(|e| e.to_string())?;
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// テーマファイル（.thmx）を指定パスへ書き出す。
    #[cfg(not(target_family = "wasm"))]
    pub fn export_theme_to(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let source = self.source.clone().ok_or_else(|| crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string())?;
        let theme_name = path.file_stem().and_then(|s| s.to_str());
        let bytes = source.save_theme(self.presentation(), theme_name).map_err(|e| e.to_string())?;
        crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
        Ok(())
    }

    /// ファイル > 書き出し > Excel テンプレート（.xltx）
    pub fn export_xltx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            self.ask_path(format!("{stem}.xltx"), window, cx, |this, path, window, cx| {
                if this.source.is_none() {
                    return this.report_written(Err(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string()), cx);
                }
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200); what the name says, as every save (`save_bytes`).
                let job = this.named_save_job(&path);
                let strip = this.signature.present;
                let done = crate::i18n::format("file.xltx-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let bytes = job.bytes()?;
                    let (bytes, _) = crate::save::without_signatures_if(bytes, strip);
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 書き出し > マクロなしで書き出し: the file without its macros
    /// (`.xlsx` from an `.xlsm`, `.xltx` from an `.xltm`, …), the loss told in the message.
    pub fn export_without_macros(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, extension) = self.name_parts();
            let plain = ibis_formats::document_types::macro_free_extension(&extension)
                .unwrap_or_else(|| if extension.is_empty() { ibis_formats::document_types::EXT_XLSX } else { extension.as_str() })
                .to_string();
            self.ask_path(format!("{stem}.{plain}"), window, cx, |this, path, window, cx| {
                let source = match this.source.clone() {
                    Some(s) => s,
                    None => return this.report_written(Err(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string()), cx),
                };
                // Made and written on another thread from a copy of the model, the box over the window meanwhile (K0200).
                let model = this.presentation().clone();
                let strip = this.signature.present;
                let done = crate::i18n::format("file.without-macros-done", &[("path", &crate::save::shown_path(&path))]);
                let label = crate::save::busy_label("file.exporting-progress", &path);
                this.write_in_background(label, move || {
                    let bytes = source.save_without_macros(&model, ibis_formats::SaveOptions::default()).map_err(|e| e.to_string())?;
                    let (bytes, _) = crate::save::without_signatures_if(bytes, strip);
                    crate::save::write_replacing(&path, &bytes).map_err(|e| crate::save::cannot_write(&path, &e))?;
                    Ok(done)
                }, window, cx, |this, result, _, cx| this.report_written(result, cx));
            });
        }
        #[cfg(target_family = "wasm")]
        self.report(Err(crate::i18n::text("_shell.exporting-is-not-yet-available-in-the-browser-ve").into()), cx);
    }

    /// ファイル > 印刷… (⌘P): the file as it is now, as a PDF given to the
    /// system to print (Preview's print dialog on macOS).
    pub fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A host that gave no printPdf (or switched `features.print` off) has no printing (the menu item is disabled too).
        // Nor has Android's app yet (`chrome::NOT_ON_ANDROID`: ⌃P of a keyboard).
        if !crate::host::print_allowed() || crate::mobile_os::is_android_os() {
            return;
        }
        // A PDF whose password does not allow printing (GitHub issue #352).
        if self.presentation().pdf_protection.as_ref().is_some_and(|p| !p.print) {
            return self.report(Err(crate::i18n::text("pdf.print-not-allowed").to_string()), cx);
        }
        // The print panels show the pages before anything is printed: every page is finished first (a workbook's sheets, #418).
        self.confirm_rows(None);
        // Each format asks what to print in its own way (a presentation: 印刷の設定; a document and a workbook: their print panels).
        if with_format!(self, open_print_panel(self, window, cx)) {
            return;
        }
        self.print_now(window, cx);
    }

    /// The print made, with the settings of a presentation.
    pub fn print_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        with_format!(self, prepare_print_or_export(self, cx));
        #[cfg(target_os = "macos")]
        {
            let (stem, _) = self.name_parts();
            let pdf = ibis_doc_model::app_temp::app_temp_dir().join(format!("{stem}.pdf"));
            let job = match self.write_pdf_with(pdf, true) {
                Ok(job) => job,
                Err(err) => return self.report(Err(crate::i18n::format("file.print-failed", &[("error", &err)])), cx),
            };
            self.report(Ok(crate::i18n::text("_shell.preparing-to-print").into()), cx);
            let task = cx.background_executor().spawn(async move {
                let pdf = job()?;
                // Through the gate: a test run opens no Preview (external.rs).
                if !crate::external::may_launch(|| format!("print {} in Preview", pdf.display())) {
                    return Ok(false);
                }
                let script = format!("tell application \"Preview\"\nactivate\nopen POSIX file \"{}\"\nprint front document with print dialog\nend tell", pdf.display().to_string().replace('"', "\\\""));
                // Preview's print dialog through Apple Events. macOS asks the user once
                // to let ibisOffice control Preview (NSAppleEventsUsageDescription);
                // if that is refused (or fails), the PDF is opened in Preview instead,
                // to print with ⌘P there.
                let status = std::process::Command::new("osascript").args(["-e", &script]).output().map_err(|e| e.to_string())?;
                if status.status.success() {
                    return Ok(false);
                }
                log::warn!("print through Preview failed: {}", String::from_utf8_lossy(&status.stderr));
                let opened = std::process::Command::new("open").args(["-a", "Preview"]).arg(&pdf).status().map_err(|e| e.to_string())?;
                if opened.success() { Ok(true) } else { Err(crate::i18n::format("file.print-exit", &[("status", &status.status)])) }
            });
            cx.spawn_in(window, async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| this.report(result.map(|in_preview| crate::i18n::text(if in_preview { "fix.file-actions.opened-preview-press-p-print" } else { "_shell.opened-the-print-dialog" }).to_string()).map_err(|e| crate::i18n::format("file.print-failed", &[("error", &e)])), cx)).ok();
            })
            .detach();
        }
        #[cfg(all(not(target_os = "macos"), not(target_family = "wasm")))]
        {
            let (stem, _) = self.name_parts();
            // A work folder of its own in the app's temporary folder (K0126 T1, T5): two documents of one name printed together do not write one file, and the cleaning of that folder takes the PDF away later.
            let pdf = ibis_doc_model::app_temp::new_work_dir("print").unwrap_or_else(|_| ibis_doc_model::app_temp::app_temp_dir()).join(format!("{stem}.pdf"));
            let job = match self.write_pdf_with(pdf, true) {
                Ok(job) => job,
                Err(err) => return self.report(Err(crate::i18n::format("file.print-failed", &[("error", &err)])), cx),
            };
            self.report(Ok(crate::i18n::text("_shell.preparing-to-print").into()), cx);
            let task = cx.background_executor().spawn(async move { job() });
            cx.spawn_in(window, async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| {
                    let msg = result.and_then(|pdf| {
                        open_pdf_in_default_app(&pdf, cx)?;
                        Ok(crate::i18n::text("file.print-opened-pdf").to_string())
                    });
                    this.report(msg.map_err(|e| crate::i18n::format("file.print-failed", &[("error", &e)])), cx);
                })
                .ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        self.web_print_pdf(window, cx);
    }
}

/// Whether this is a test run (it must not open a PDF app, nor a print dialog): the gate's (`external.rs`).
#[cfg(not(target_family = "wasm"))]
pub fn running_under_test() -> bool {
    crate::external::running_under_test()
}

/// Open a PDF in the system's PDF viewer (printing on Windows and Linux; macOS prints through Preview instead).
#[cfg(all(not(target_os = "macos"), not(target_family = "wasm")))]
pub fn open_pdf_in_default_app(pdf: &std::path::Path, cx: &mut App) -> Result<(), String> {
    if !crate::external::may_launch(|| format!("open {} in the PDF app", pdf.display())) {
        let _ = (pdf, cx);
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        cx.open_url(&pdf.to_string_lossy());
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cx;
        std::process::Command::new("xdg-open").arg(pdf).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// The speed of the GIF encoder's colour reduction (1 best, 30 fastest). `GifEncoder::new` uses 1, which took 7.3 s for one 5333x3000 slide picture of the export (measured on a Mac, release build) against
/// 0.87 s at 10, the speed of the `gif` crate's own `Frame::from_rgba` (the crate's documented default), with the picture's bytes within 0.1% (452,776 against 452,462 for four slides): a 78-slide deck
/// took 9 minutes (K0200 T5's run).
#[cfg(not(target_family = "wasm"))]
const GIF_COLOUR_SPEED: i32 = 10;

/// The PDF of `job` (a file called `stem`.`ext`), made by this program's `--export` run.
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
fn made_pdf(job: crate::format::PdfJob, stem: &str, ext: &str, own_args: Vec<String>) -> Result<Vec<u8>, String> {
    let dir = ibis_doc_model::app_temp::app_temp_dir().join(format!("ibisoffice-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = dir.join("out");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{stem}.{ext}"));
    std::fs::write(&file, &job.bytes).map_err(|e| e.to_string())?;
    let program = export_program()?;
    let mut cmd = std::process::Command::new(program);
    let export_format = job.format;
    cmd.args(["--export", export_format, "--out-dir"]).arg(&out);
    cmd.args(job.cli_args(&own_args));
    cmd.arg(&file);
    let (status, stderr) = crate::save::run_export_program_with_stderr(&mut cmd).map_err(|e| e.to_string())?;
    if !status.success() {
        let detail: String = stderr
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("ibisOffice timing:"))
            .collect::<Vec<_>>()
            .join("\n");
        if !detail.is_empty() {
            return Err(detail);
        }
        return Err(crate::i18n::format("file.pdf-exit", &[("status", &status)]));
    }
    let made = std::fs::read_dir(&out)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| ibis_formats::document_types::path_has_ext(p, ibis_formats::document_types::EXT_PDF))
        .ok_or(crate::i18n::text("_shell.could-not-create-the-pdf").to_string())?;
    let data = std::fs::read(&made).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(data)
}

/// The PDF of `job` made in the app: Android starts no second program of the app (K0305 A13).
#[cfg(target_os = "android")]
fn made_pdf(job: crate::format::PdfJob, stem: &str, ext: &str, own_args: Vec<String>) -> Result<Vec<u8>, String> {
    crate::app_hooks::in_app_pdf(job, format!("{stem}.{ext}"), own_args)
}

/// The program that exports, started with `--export`: the app itself, whatever the user named it; for a test program the ibisOffice built beside it.
#[cfg(not(target_family = "wasm"))]
pub fn export_program() -> Result<std::path::PathBuf, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    export_program_from(&current, crate::external::is_test_program())
}

#[cfg(not(target_family = "wasm"))]
fn export_program_from(current: &std::path::Path, test_program: bool) -> Result<std::path::PathBuf, String> {
    if !test_program {
        return Ok(current.to_path_buf());
    }
    // A test program would start itself again with `--export`, each run starting the next and none finishing (merge014, and 40 processes on 2026-12-16): never itself, whatever it is named.
    // Next to this program, or in a folder above it: a scenarios binary built by cargo's build script lives in
    // `target/release/build/<crate>/<hash>/out/` (Windows), the program in `target/release/` five folders up.
    let beside = current.ancestors().skip(1).take(6).map(std::path::Path::to_path_buf);
    // On Windows cargo-shim hard-links every test binary into `<target>/ibis-test-run/ibis-test-run[-2..-4].exe`
    // (`scripts/cargo-shim/fixed-name-runner.py`), so `ibisOffice.exe` sits in the sibling `<target>/<profile>/` folder.
    let folder = current.parent().filter(|p| p.file_name().is_some_and(|n| n == "ibis-test-run"));
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    beside
        .chain(folder.and_then(|p| p.parent()).map(|target| target.join(profile)))
        .flat_map(|dir| ["ibisOffice", "ibisOffice.exe"].map(|name| dir.join(name)))
        .find(|candidate| candidate != current && candidate.is_file())
        .ok_or_else(|| format!("the ibisOffice program is not next to {}", current.display()))
}


#[cfg(not(target_family = "wasm"))]
fn i18n_status(on: bool) -> String {
    crate::i18n::text(if on { "_shell.saved-with-password" } else { "_shell.saved-without-password" }).to_string()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod export_program_tests {
    use super::export_program_from;
    use std::path::{Path, PathBuf};

    struct TempTree(PathBuf);
    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn export_program_finds_app_from_ibis_test_run() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-export-program");
        let _ = std::fs::remove_dir_all(&root);
        let _guard = TempTree(root.clone());
        // Nest 6 levels deep so `ancestors().skip(1).take(6)` cannot pick up an unrelated `target/ibisOffice.exe`.
        let base = root.join("s1/s2/s3/s4/s5/s6");
        let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
        let runner = base.join("ibis-test-run").join("ibis-test-run.exe");
        std::fs::create_dir_all(runner.parent().unwrap()).unwrap();
        std::fs::write(&runner, b"").unwrap();
        // Without a built app binary, a test binary must return Err rather than re-exec itself.
        assert!(export_program_from(&runner, true).is_err());
        let app = base.join(profile).join("ibisOffice.exe");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::write(&app, b"").unwrap();
        assert_eq!(export_program_from(&runner, true).unwrap(), app);
    }

    /// The app exports with itself under every name a user may give it; a test program never with itself, under any name.
    #[test]
    fn the_app_exports_with_itself_under_any_name_and_a_test_program_never() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-export-names");
        let _ = std::fs::remove_dir_all(&root);
        let _guard = TempTree(root.clone());
        let dir = root.join("s1/s2/s3/s4/s5/s6");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["ibisOffice.exe", "ibisOffice", "ibisOffice (1).exe", "ibisOffice latest.exe", "ibisOffice-20261216.exe", "office.exe", "scenarios-eaed3d21c63e5346.exe", "scen-new.exe"] {
            let program = dir.join(name);
            std::fs::write(&program, b"").unwrap();
            assert_eq!(export_program_from(&program, false).unwrap(), program, "{name}: the app");
            assert!(export_program_from(&program, true).is_err(), "{name}: a test program");
            std::fs::remove_file(&program).unwrap();
        }
    }
}
