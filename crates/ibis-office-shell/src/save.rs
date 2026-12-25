// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ファイル > 保存 (⌘S) and 名前を付けて保存… (⌘⇧S).
//!
//! The file is written by `ibis_formats::Source::save`: the original file with
//! the edits made since it was opened written into it (see
//! `ibis-formats/src/save/mod.rs`). An edit the format cannot save yet is
//! reported in the status bar and nothing is written, so no edit is lost
//! silently. The file is written next to its destination and then moved
//! over it, so a failed save never leaves a half-written file.

use std::borrow::Cow;

use gpui_kit::*;
use ibis_doc_model::Presentation;

use crate::editor::BaseEditor;
use crate::actions::{Save, SaveAs};

/// What goes on after a save (`save_then`'s `then`).
pub(crate) type Then = Box<dyn FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>)>;
/// A `Then` that one of two ways takes (K0284: the save asked for, or the .pptx saved instead).
pub(crate) type ThenCell = std::rc::Rc<std::cell::RefCell<Option<Then>>>;

/// What a refused save was asked as (`BaseEditor::refuse_as`): the words of the status differ.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefusedWay {
    Save,
    Export,
    Copy,
    Print,
}

impl BaseEditor {
    /// What is typed and not yet entered (a workbook's cell being edited, `FormatEditor::enter_pending_edit`) is entered, then the
    /// shell's own edit (a shape's text) is finished: what a save, a copy or an export that follows writes or shows is the document
    /// as it is now. Every way out of the window that writes the document starts here (⌘S used only `commit_edit`: the cell stayed
    /// open and was not in the saved file).
    pub fn commit_pending_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_what_is_typed(window, cx);
        // Every page is as it is shown (a workbook's sheets whose rows opening left for later, #418).
        self.confirm_rows(None);
    }

    /// What is being typed (a cell, a box, a composition) is in the document, as an edit.
    pub(crate) fn commit_what_is_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // K0140 / K0168: complete any active IME composition before the file is written.
        self.commit_composition(window, cx);
        crate::text_field_registry::commit_focused_composition(window, cx);
        crate::format::with_format!(self, enter_pending_edit(self, cx));
        self.commit_edit(window, cx);
    }

    /// The model the file is written from: the open one, or the screen's copy of it with what it keeps outside the
    /// model put in (`FormatEditor::model_for_save`).
    pub fn presentation_for_save(&self) -> Cow<'_, Presentation> {
        crate::format::with_format!(self, model_for_save(self))
    }

    /// The format refuses a save for now (a presentation's master view is closed first): told in the status bar, before any
    /// dialog asks where to save (the master view's page is a file of its own with no path, so ⌘S would ask a name first and
    /// refuse only after it). True when refused.
    pub fn refuse_save(&mut self, cx: &mut Context<Self>) -> bool {
        self.refuse_as(RefusedWay::Save, cx)
    }

    /// `refuse_save`, told in the words of what was asked for (saving, exporting, saving a copy, printing).
    pub fn refuse_as(&mut self, way: RefusedWay, cx: &mut Context<Self>) -> bool {
        // The file is being written (K0200): one save at a time; this one goes on, and nothing more is asked.
        if self.saving.is_some() {
            return true;
        }
        match crate::format::with_format!(self, save_refused(self)) {
            Some(why) => {
                let key = match way {
                    RefusedWay::Save => "file.save-failed",
                    RefusedWay::Export => "file.export-failed",
                    RefusedWay::Copy => "file.copy-failed",
                    RefusedWay::Print => "file.print-failed",
                };
                if way == RefusedWay::Print {
                    self.status = Some(crate::i18n::format(key, &[("error", &why)]).into());
                    cx.notify();
                } else {
                    self.tell_save_failure(&why, cx);
                }
                true
            }
            None => false,
        }
    }

    /// What is known of this document for the choice of what is written under a name (`ibis_formats::save_format::choose`, the one choice of every save).
    pub fn save_facts(&self) -> ibis_formats::save_format::SaveFacts {
        ibis_formats::save_format::SaveFacts { kind: ibis_formats::Kind::of(self.presentation()), marp: self.presentation().marp.is_some(), law: self.has_law_source() }
    }

    /// The sheet shown (what a workbook written as .csv or .tsv is).
    pub fn save_sheet(&self) -> usize {
        self.presentation().slide_index(self.current_slide).unwrap_or(0)
    }

    /// A document opened as a statute (法令: .lawtext, .law.txt, the 法令標準 XML, or a body that begins with 法令番号): it can be saved as Lawtext and as 法令標準 XML.
    pub(crate) fn has_law_source(&self) -> bool {
        if self.loading || self.xml_view {
            return false;
        }
        let path = self.file_path();
        // The file's name: its path on the desktop, the name the host gave it in the browser.
        let name = path.as_deref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).or_else(|| self.file_name.as_ref().map(|n| n.to_string()));
        ibis_formats::save_format::is_law_document(self.presentation(), name.as_deref())
    }
}

impl BaseEditor {
    /// Exact UTF-8 Markdown bytes when saving as Markdown/Marp with an active split source pane (K0282 R5).
    fn exact_markdown_save_bytes(&self, name: &str) -> Option<(Vec<u8>, ibis_formats::save_format::SaveFormat)> {
        let format = ibis_formats::save_format::choose(self.save_facts(), name).ok()?;
        if !matches!(format, ibis_formats::save_format::SaveFormat::Markdown | ibis_formats::save_format::SaveFormat::MarpMarkdown) {
            return None;
        }
        self.markdown_split_save_text().map(|s| (s.as_bytes().to_vec(), format))
    }

    /// The bytes of this document under `name`, as every save makes them (`ibis_doc_service::save_bytes`): an export of the window that writes a named file (the sheet as
    /// .csv, the workbook as .ods or .xls) writes what its name says.
    pub fn bytes_named(&self, name: &str) -> Result<ibis_doc_service::save_bytes::SavedBytes, String> {
        if let Some((bytes, format)) = self.exact_markdown_save_bytes(name) {
            return Ok(ibis_doc_service::save_bytes::SavedBytes { bytes, format, protect: false, xls_report: None });
        }
        let source = self.source.clone();
        let model = self.presentation_for_save();
        let request = ibis_doc_service::save_bytes::SaveRequest { model: &model, source: source.as_deref(), name, facts: self.save_facts(), sheet: self.save_sheet(), copy: false };
        ibis_doc_service::save_bytes::bytes(&request).map_err(save_error_text)
    }

    /// What a write on another thread (K0200) makes under the name of `path`: a copy of what the bytes are made from.
    pub(crate) fn named_save_job(&self, path: &std::path::Path) -> NamedSaveJob {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let exact_markdown = self.exact_markdown_save_bytes(&name).map(|(b, _)| b);
        NamedSaveJob {
            model: self.presentation_for_save().into_owned(),
            source: self.source.clone(),
            name,
            facts: self.save_facts(),
            sheet: self.save_sheet(),
            exact_markdown,
        }
    }
}

/// The bytes of a named file made on another thread (`BaseEditor::named_save_job`).
pub(crate) struct NamedSaveJob {
    model: Presentation,
    source: Option<std::sync::Arc<ibis_formats::Source>>,
    name: String,
    facts: ibis_formats::save_format::SaveFacts,
    sheet: usize,
    exact_markdown: Option<Vec<u8>>,
}

impl NamedSaveJob {
    pub(crate) fn bytes(&self) -> Result<Vec<u8>, String> {
        if let Some(bytes) = &self.exact_markdown {
            return Ok(bytes.clone());
        }
        let request = ibis_doc_service::save_bytes::SaveRequest { model: &self.model, source: self.source.as_deref(), name: &self.name, facts: self.facts, sheet: self.sheet, copy: false };
        ibis_doc_service::save_bytes::bytes(&request).map(|saved| saved.bytes).map_err(save_error_text)
    }
}

/// The words of a save that made nothing (`ibis_doc_service::save_bytes::SaveError`): the name says a format this document is not written as, or the writer failed.
pub(crate) fn save_error_text(error: ibis_doc_service::save_bytes::SaveError) -> String {
    use ibis_doc_service::save_bytes::SaveError;
    match error {
        SaveError::Refused(refusal) => match refusal.message_key() {
            (key, Some(ext)) => crate::i18n::format(key, &[("ext", &ext)]),
            (key, None) => crate::i18n::text(key).to_string(),
        },
        // The writer's words are in Japanese: a window in another language says first, in its own, what cannot be done and the way out (K0321). In Japanese they are the message.
        SaveError::Change { why, undo } => {
            crate::i18n::format(change_not_saved_key(undo), &[("error", &why)])
        }
        SaveError::Failed(why) => why,
    }
}

/// The words of a change the writer refused (`SaveError::Change`).
fn change_not_saved_key(undo: bool) -> &'static str {
    if undo { "file.change-not-saved-yet.undo" } else { "file.change-not-saved-yet" }
}

impl BaseEditor {

/// Goes on to `go` (the save under `path`) at once; or, when the file written under `path` does not keep something the document has (`FormatEditor::save_loss`: a document saved as .odt), asks
    /// first, once for the document, and goes on to `go` after 続ける (キャンセル drops the save), as Office's compatibility check does.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn after_save_loss_confirmed(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>, go: Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>) {
        self.after_save_loss_confirmed_then(path, window, cx, go, None);
    }

    /// `after_save_loss_confirmed`, with what goes on after the save (`after`: the close of the save question's 保存) when a Marp deck's question is
    /// answered .pptx として保存 instead (`go` holds it otherwise: the one of the two that runs takes it from the cell).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn after_save_loss_confirmed_then(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>, go: Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>, after: Option<ThenCell>) {
        use std::rc::Rc;
        // A Marp deck written as its Markdown: what the Markdown cannot say of the edits is asked about first (K0284).
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let marp = self.marp_losses(&name);
        if !marp.is_empty() {
            return self.ask_marp_loss(marp, window, cx, go, after);
        }
        let list = if self.save_loss_acknowledged { None } else { crate::format::with_format!(self, save_loss(self, &path)) };
        let Some(list) = list else { return go(self, window, cx) };
        let handle = window.window_handle();
        let go = Rc::new(std::cell::RefCell::new(Some(go)));
        self.ask_with_buttons(
            crate::i18n::text("shell.save-loss.title"),
            crate::i18n::format("shell.save-loss.message", &[("ext", &path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()), ("list", &list)]).into(),
            crate::i18n::text("shell.save-loss.continue"),
            crate::i18n::text("_shell.cancel"),
            Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.save_loss_acknowledged = true;
                let go = go.clone();
                // The answer has no window; the save goes on in the window it was asked in.
                cx.spawn(async move |this, cx| {
                    cx.update_window(handle, |_, window, cx| {
                        this.update(cx, |this, cx| {
                            if let Some(go) = go.borrow_mut().take() {
                                go(this, window, cx);
                            }
                        })
                        .ok();
                    })
                    .ok();
                })
                .detach();
            }),
            cx,
        );
    }

    /// K0284: what writing the Marp deck under `name` as its Markdown would lose of its edits (`ibis_formats::marp::loss`); empty when the deck is not a Marp
    /// deck, `name` is not its Markdown (a .pptx keeps everything), nothing is lost, or the same losses were accepted before (`marp_loss_acknowledged`).
    pub(crate) fn marp_losses(&self, name: &str) -> Vec<ibis_formats::marp::loss::Loss> {
        if self.presentation().marp.is_none()
            || self.exact_markdown_save_bytes(name).is_some()
            || ibis_formats::save_format::choose(self.save_facts(), name) != Ok(ibis_formats::save_format::SaveFormat::MarpMarkdown)
        {
            return Vec::new();
        }
        // The deck's pictures are read from its own folder, wherever the Markdown is written (its picture lines are those of the file).
        // (A browser has no folder: the pictures are those the deck holds already.)
        #[cfg(not(target_family = "wasm"))]
        let base = self.path.as_deref().and_then(|p| p.parent());
        #[cfg(target_family = "wasm")]
        let base: Option<&std::path::Path> = None;
        let losses = ibis_formats::marp::loss::losses(&self.presentation_for_save(), base);
        if self.marp_loss_acknowledged.as_ref() == Some(&losses) {
            return Vec::new();
        }
        losses
    }

    /// The list of `losses` for the question (a slide a line, its kinds of loss after it; the first `MARP_LOSS_LINES` slides and the count of the rest).
    pub(crate) fn marp_loss_text(losses: &[ibis_formats::marp::loss::Loss]) -> String {
        use ibis_formats::marp::loss::LossKind;
        /// The slides listed before 「ほか N 枚」: the question stays inside the window (K0284 E16).
        const MARP_LOSS_LINES: usize = 8;
        let mut slides: Vec<usize> = losses.iter().map(|l| l.slide).collect();
        slides.dedup();
        let word = |kind: LossKind| {
            crate::i18n::text(match kind {
                LossKind::Shapes => "shell.marp-loss.shapes",
                LossKind::Position => "shell.marp-loss.position",
                LossKind::TextFormat => "shell.marp-loss.text-format",
                LossKind::ShapeFormat => "shell.marp-loss.shape-format",
                LossKind::Slide => "shell.marp-loss.slide-settings",
                LossKind::Slides => "shell.marp-loss.slides",
            })
            .to_string()
        };
        let mut lines: Vec<String> = slides
            .iter()
            .take(MARP_LOSS_LINES)
            .map(|&slide| {
                let what: Vec<String> = losses.iter().filter(|l| l.slide == slide).map(|l| word(l.kind)).collect();
                crate::i18n::format("shell.marp-loss.line", &[("slide", &slide), ("what", &what.join(", "))])
            })
            .collect();
        if slides.len() > MARP_LOSS_LINES {
            let rest = slides.len() - MARP_LOSS_LINES;
            lines.push(crate::i18n::plural("shell.marp-loss.more", Some(rest as u64), &[("count", &rest)]));
        }
        lines.join("\n")
    }

    /// K0284: the question before a Marp deck is written as its Markdown with `losses`: .pptx として保存 (the first, Enter: nothing is lost), Markdown に保存
    /// (`go`, the losses accepted for the next save too), キャンセル (Escape: nothing is written, the edits stay).
    /// `after`: what goes on once the .pptx is saved too (`after_save_loss_confirmed_then`).
    pub(crate) fn ask_marp_loss(&mut self, losses: Vec<ibis_formats::marp::loss::Loss>, window: &mut Window, cx: &mut Context<Self>, go: Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>, after: Option<ThenCell>) {
        use std::rc::Rc;
        let handle = window.window_handle();
        let go = Rc::new(std::cell::RefCell::new(Some(go)));
        let list = Self::marp_loss_text(&losses);
        let accepted = Rc::new(losses);
        let as_pptx: Rc<dyn Fn(&mut Self, &mut Context<Self>)> = Rc::new(move |_this: &mut Self, cx: &mut Context<Self>| {
            let after = after.as_ref().and_then(|cell| cell.borrow_mut().take());
            cx.spawn(async move |this, cx| {
                cx.update_window(handle, |_, window, cx| {
                    this.update(cx, |this, cx| this.save_marp_as_pptx(after, window, cx)).ok();
                })
                .ok();
            })
            .detach();
        });
        let as_markdown: Rc<dyn Fn(&mut Self, &mut Context<Self>)> = Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
            this.marp_loss_acknowledged = Some((*accepted).clone());
            let go = go.clone();
            cx.spawn(async move |this, cx| {
                cx.update_window(handle, |_, window, cx| {
                    this.update(cx, |this, cx| {
                        if let Some(go) = go.borrow_mut().take() {
                            go(this, window, cx);
                        }
                    })
                    .ok();
                })
                .ok();
            })
            .detach();
        });
        self.ask_with_three(
            crate::i18n::text("shell.marp-loss.title"),
            // (The words, the list and the advice on lines of their own: the table holds no line breaks.)
            format!("{}\n{list}\n{}", crate::i18n::text("shell.marp-loss.message"), crate::i18n::text("shell.marp-loss.hint")).into(),
            (crate::i18n::text("shell.marp-loss.save-pptx"), as_pptx),
            (crate::i18n::text("shell.marp-loss.save-markdown"), as_markdown),
            cx,
        );
    }

    /// K0284: 名前を付けて保存 suggesting the deck's `<stem>.pptx`, where its edits are all kept; the document is then that .pptx (the user, 12-18).
    /// `after`: what goes on once it is saved (the close of the save question's 保存).
    pub(crate) fn save_marp_as_pptx(&mut self, after: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let (stem, _) = self.name_parts();
        self.save_as_suggested = Some(format!("{stem}.pptx").into());
        self.save_as_then(window, cx, move |this, window, cx| {
            if let Some(after) = after {
                after(this, window, cx);
            }
        });
    }

    /// K0173 R4: for an unwritable imported format (`OpenPolicy::AskSaveAs`), announce that the original format cannot be written and it will be saved in the kind's own format before running `go`.
    /// Returns `true` when the notice dialog was opened (so the caller returns and waits for OK/Cancel), or `false` when no notice is needed.
    pub(crate) fn ask_save_as_new_format_if_needed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        go: Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>,
    ) -> bool {
        if self.update_log {
            return false;
        }
        let Some(name) = self.file_name.as_ref().map(|n| n.to_string()) else {
            return false;
        };
        let ibis_formats::save_format::OpenPolicy::AskSaveAs(ext) = ibis_formats::save_format::open_policy(self.save_facts(), &name) else {
            return false;
        };
        let from = ibis_formats::save_format::format_label(&name);
        let ext_dot = format!(".{ext}");
        let handle = window.window_handle();
        let go = std::rc::Rc::new(std::cell::RefCell::new(Some(go)));
        self.ask_with_buttons(
            crate::i18n::text("file.save-as-new-format.title"),
            crate::i18n::format("file.save-as-new-format.message", &[("name", &name), ("from", &from), ("ext", &ext_dot)]).into(),
            crate::i18n::text("shell.action.ok"),
            crate::i18n::text("_shell.cancel"),
            std::rc::Rc::new(move |_this: &mut Self, cx: &mut Context<Self>| {
                let go = go.clone();
                cx.spawn(async move |this, cx| {
                    cx.update_window(handle, |_, window, cx| {
                        this.update(cx, |this, cx| {
                            if let Some(go) = go.borrow_mut().take() {
                                go(this, window, cx);
                            }
                        })
                        .ok();
                    })
                    .ok();
                })
                .detach();
            }),
            cx,
        );
        true
    }

    /// K0173 R10/D8: browser save without a host (download via `download_gated`).
    /// When `ask_new_format` is true (`save` / `save_then`), unwritable imported formats show the R4 notice first; `save_as` skips the notice (D6).
    pub fn save_local_download(
        &mut self,
        ask_new_format: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>>,
    ) {
        if self.is_foreign_read_only() {
            self.set_status(self.foreign_read_only_message().to_string(), cx);
            return;
        }
        if ask_new_format {
            let then_cell = std::rc::Rc::new(std::cell::RefCell::new(then));
            let then_later = then_cell.clone();
            if self.ask_save_as_new_format_if_needed(
                window,
                cx,
                Box::new(move |this, window, cx| {
                    let then = then_later.borrow_mut().take();
                    this.download_local_now(window, cx, then);
                }),
            ) {
                return;
            }
            let then = then_cell.borrow_mut().take();
            self.download_local_now(window, cx, then);
        } else {
            self.download_local_now(window, cx, then);
        }
    }

    fn download_local_now(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>>,
    ) {
        // (A Marp deck's edits kept as a .pptx: `<stem>.pptx`, K0284.)
        let target_name = self.save_as_suggested.take().map(|n| n.to_string()).unwrap_or_else(|| self.save_dialog_name().to_string());
        let target_name = if target_name.is_empty() {
            format!("document.{}", ibis_formats::save_format::own_extension(self.save_facts().kind))
        } else {
            target_name
        };
        // A Marp deck downloaded as its Markdown: what the Markdown would lose of the edits is asked about first (K0284), as on the desktop.
        let losses = self.marp_losses(&target_name);
        if !losses.is_empty() {
            let cell: ThenCell = std::rc::Rc::new(std::cell::RefCell::new(then));
            let after = cell.clone();
            return self.ask_marp_loss(losses, window, cx, Box::new(move |this, window, cx| this.download_named(target_name, window, cx, cell.borrow_mut().take())), Some(after));
        }
        self.download_named(target_name, window, cx, then);
    }

    /// The download of `download_local_now` under `target_name`.
    fn download_named(
        &mut self,
        target_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>>,
    ) {
        let saved = match self.bytes_named(&target_name) {
            Ok(saved) => saved,
            Err(error) => {
                self.tell_save_failure(&error, cx);
                return;
            }
        };
        let finish_name = target_name.clone();
        let then_cell = std::rc::Rc::new(std::cell::RefCell::new(then));
        let then_for_after = then_cell.clone();
        let after: crate::local_save::AfterLocalSave = Box::new(move |this, window, cx| {
            this.file_name = Some(finish_name.into());
            this.refresh_window_title(window);
            this.document.mark_clean();
            this.mark_markdown_split_saved();
            let words = this.saved_words();
            this.set_status(words, cx);
            if let Some(then) = then_for_after.borrow_mut().take() {
                then(this, window, cx);
            }
        });
        if !self.download_gated(target_name.clone(), "application/octet-stream".into(), saved.bytes, crate::host::LocalSaveKind::Save, Some(after), window, cx) {
            self.file_name = Some(target_name.into());
            self.refresh_window_title(window);
            self.document.mark_clean();
            self.mark_markdown_split_saved();
            let words = self.saved_words();
            self.set_status(words, cx);
            if let Some(then) = then_cell.borrow_mut().take() {
                then(self, window, cx);
            }
        }
    }

    /// ⌘S: save to the file it was opened from (or ask where, for a file
    /// that has no path yet).
    // limit-ok: not recursion: the match is the word in a comment
    pub fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_foreign_read_only() {
            self.set_status(self.foreign_read_only_message().to_string(), cx);
            return;
        }
        self.commit_pending_edit(window, cx);
        if self.refuse_save(cx) {
            return;
        }
        // A signed file that was edited: asked first (キャンセル stops here; OK comes back).
        if self.confirm_signature_loss(crate::signature::SignatureWay::Save, window, cx, |this, window, cx| this.save(&Save, window, cx)) {
            return;
        }
        // A host that keeps the file takes the save (`saveFile`, or the file window for a document that is not its own).
        if self.host_save(crate::host::SaveTrigger::User, window, cx, &mut None) {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            // A file opened read-only for its password to modify, or with the read-only attribute, or in an unwritable format (`open_policy != Overwrite`), is not written over: 名前を付けて保存.
            let can_overwrite_format = self.file_name.as_deref().is_none_or(|n| ibis_formats::save_format::can_overwrite_name(self.save_facts(), n));
            match self.path.clone().filter(|_| self.can_overwrite_own_file() && can_overwrite_format) {
                Some(path) => self.after_save_loss_confirmed(path.clone(), window, cx, Box::new(move |this, window, cx| {
                    this.save_to_then(path, window, cx, |this, result, _, cx| this.report_save(result, cx));
                })),
                None => {
                    if !self.ask_save_as_new_format_if_needed(window, cx, Box::new(|this, window, cx| this.save_as(&SaveAs, window, cx))) {
                        self.save_as(&SaveAs, window, cx);
                    }
                }
            }
        }
        #[cfg(target_family = "wasm")]
        {
            self.save_local_download(true, window, cx, None);
        }
    }

    /// ⌘⇧S: ask where, and save there.
    pub fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as_then(window, cx, |_, _, _| {});
    }

    /// ⌘⇧S, and then, once the file is written, `then`. A cancelled or failed save does not go on to `then`.
    pub(crate) fn save_as_then(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) {
        if self.is_foreign_read_only() {
            self.set_status(self.foreign_read_only_message().to_string(), cx);
            return;
        }
        self.commit_pending_edit(window, cx);
        if self.refuse_save(cx) {
            return;
        }
        // A signed file that was edited: asked first; `then` goes on after the answer OK and the save.
        let then = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
        let later = then.clone();
        if self.confirm_signature_loss(crate::signature::SignatureWay::Save, window, cx, move |this, window, cx| {
            if let Some(then) = later.borrow_mut().take() {
                this.save_as_then(window, cx, then);
            }
        }) {
            return;
        }
        let Some(then) = then.borrow_mut().take() else { return };
        // A host that keeps the files: the file window asks where (in its storage), and the bytes go to `saveFileAs`.
        if crate::host::capabilities().list_folder && crate::host::capabilities().save_file_as {
            self.open_host_file_dialog(crate::host_file_dialog::Mode::SaveAs, Some(Box::new(then)), window, cx);
            return;
        }
        if self.source.is_none() {
            self.status = Some(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").into());
            return cx.notify();
        }
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        if crate::scenario::button_probe::save_as_caught() {
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let directory = self.save_dialog_folder();
            // (A Marp deck's edits kept as a .pptx suggest `<stem>.pptx`: K0284.)
            let name = self.save_as_suggested.take().unwrap_or_else(|| self.save_dialog_name());
            #[cfg(feature = "scenarios")]
            crate::scenario::button_probe::note_suggested_name(&name);
            let picked = prompt_new_path(cx, &directory, Some(&name), &self.save_formats());
            cx.spawn_in(window, async move |this, cx| {
                // The dialog failing to open is told in a message box (not taken for a cancel).
                let path = match picked.await {
                    Ok(Ok(Some(path))) => path,
                    Ok(Err(error)) => {
                        this.update(cx, |this, cx| this.tell_save_failure(&error.to_string(), cx)).ok();
                        return;
                    }
                    _ => return,
                };
                this.update_in(cx, |this, window, cx| {
                    let remembered = path.clone();
                    this.after_save_loss_confirmed(path.clone(), window, cx, Box::new(move |this, window, cx| {
                        this.save_to_then(path, window, cx, move |this, result, window, cx| {
                            let saved = result.is_ok();
                            if saved {
                                crate::save_location::remember_save_folder(&remembered);
                            }
                            this.report_save(result, cx);
                            if saved {
                                then(this, window, cx);
                            }
                        });
                    }));
                })
                .ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            self.save_local_download(false, window, cx, Some(Box::new(then)));
        }
    }

    /// Save (as ⌘S, asking where for a file that has no path yet) and then, once the file is written, `then` (the
    /// save confirmation's 保存: close afterwards). A cancelled or failed save does not go on to `then`. What is being
    /// typed in a cell is put in first, so it is saved too.
    pub fn save_then(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) {
        if self.is_foreign_read_only() {
            self.set_status(self.foreign_read_only_message().to_string(), cx);
            return;
        }
        self.commit_pending_edit(window, cx);
        if self.refuse_save(cx) {
            return;
        }
        // A signed file that was edited: asked first; `then` goes on after the answer OK and the save.
        let then = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
        let later = then.clone();
        if self.confirm_signature_loss(crate::signature::SignatureWay::Save, window, cx, move |this, window, cx| {
            if let Some(then) = later.borrow_mut().take() {
                this.save_then(window, cx, then);
            }
        }) {
            return;
        }
        let Some(then) = then.borrow_mut().take() else { return };
        // A host that keeps the file: `saveFile` (or the file window), and `then` once it accepted.
        let mut then: Option<Box<dyn FnOnce(&mut Self, &mut Window, &mut Context<Self>)>> = Some(Box::new(then));
        if self.host_save(crate::host::SaveTrigger::User, window, cx, &mut then) {
            return;
        }
        let then = then.take().expect("kept when the host did not take the save");
        #[cfg(not(target_family = "wasm"))]
        {
            let can_overwrite_format = self.file_name.as_deref().is_none_or(|n| ibis_formats::save_format::can_overwrite_name(self.save_facts(), n));
            if let Some(path) = self.path.clone().filter(|_| self.can_overwrite_own_file() && can_overwrite_format) {
                // (Saved as a .pptx instead, from a Marp deck's question, `then` goes on after that save: K0284.)
                let cell: ThenCell = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
                let after = cell.clone();
                self.after_save_loss_confirmed_then(path.clone(), window, cx, Box::new(move |this, window, cx| {
                    this.save_to_then(path, window, cx, move |this, result, window, cx| {
                        let saved = result.is_ok();
                        this.report_save(result, cx);
                        if saved && let Some(then) = cell.borrow_mut().take() {
                            then(this, window, cx);
                        }
                    });
                }), Some(after));
                return;
            }
            if self.source.is_none() {
                self.status = Some(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").into());
                return cx.notify();
            }
            let then_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
            let then_later = then_cell.clone();
            if !self.ask_save_as_new_format_if_needed(
                window,
                cx,
                Box::new(move |this, window, cx| {
                    if let Some(then) = then_later.borrow_mut().take() {
                        this.save_as_then(window, cx, then);
                    }
                }),
            ) {
                if let Some(then) = then_cell.borrow_mut().take() {
                    self.save_as_then(window, cx, then);
                }
            }
        }
        #[cfg(target_family = "wasm")]
        {
            self.save_local_download(true, window, cx, Some(then));
        }
    }

    /// The folder 名前を付けて保存 opens in: the file's own folder, or the remembered source folder for `AskSaveAs` formats (K0173 R4/R6), or `new_file_save_folder`.
    #[cfg(not(target_family = "wasm"))]
    pub fn save_dialog_folder(&self) -> std::path::PathBuf {
        self.path
            .as_deref()
            .and_then(|p| p.parent())
            .or(self.origin_folder.as_deref())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| self.new_file_save_folder())
    }

    /// The folder the save dialog opens in for a file with no folder: the one a workbook's setting names (ツール > 設定,
    /// the user's own choice), else the folder saved to last, else the OS's documents folder (`save_location.rs`).
    #[cfg(not(target_family = "wasm"))]
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn new_file_save_folder(&self) -> std::path::PathBuf {
        if let Some(custom) = crate::format::with_format!(self, new_file_save_folder(self)) {
            return custom;
        }
        crate::save_location::default_save_folder()
    }

    /// The formats the save dialog offers for the kind of the open file (the pop-up of the dialog; a name typed with another
    /// extension is kept). Each is one `save_to` writes by its extension.
    #[cfg(not(target_family = "wasm"))]
    pub fn save_formats(&self) -> Vec<SaveFormat> {
        use crate::i18n::text;
        let mut formats: Vec<SaveFormat> = self.format_info().save_formats.iter().map(|(label, extension)| SaveFormat { label: text(label), extensions: vec![extension.to_string()] }).collect();
        // A document opened as a statute (法令: .lawtext, .law.txt, .xml in the 法令標準 XML, or a body that begins with 法令番号) can also be saved as Lawtext and as
        // 法令標準 XML (`ibis_doc_service::save_bytes` writes both by their extensions).
        if self.has_law_source() {
            formats.push(SaveFormat { label: text("file.save-format.lawtext"), extensions: vec!["lawtext".to_string()] });
            formats.push(SaveFormat { label: text("file.save-format.lawxml"), extensions: vec!["xml".to_string()] });
        }
        // A Marp deck can be saved as its Markdown again (GitHub #404).
        if self.presentation().marp.is_some() {
            formats.push(SaveFormat { label: text("file.save-format.md"), extensions: vec![ibis_formats::document_types::EXT_MD.to_string()] });
        }
        // K0173 R6/T08: for a writable format (`Overwrite`), place the current file's own format first so Save As defaults to it.
        if let Some(name) = self.file_name.as_deref()
            && ibis_formats::save_format::can_overwrite_name(self.save_facts(), name)
            && let Some(ext) = ibis_formats::save_format::extension_of(name)
        {
            let canonical = if ibis_formats::document_types::is_markdown(ext) {
                ibis_formats::document_types::EXT_MD.to_string()
            } else if ibis_formats::document_types::is_tab_delimited(ext) {
                ibis_formats::document_types::EXT_TSV.to_string()
            } else if ibis_formats::document_types::is_ext(ext, ibis_formats::document_types::EXT_TXT)
                && name.to_ascii_lowercase().ends_with(".law.txt")
            {
                ibis_formats::document_types::EXT_LAWTEXT.to_string()
            } else {
                ext.to_ascii_lowercase()
            };
            if let Some(pos) = formats.iter().position(|f| f.extensions.iter().any(|e| e.eq_ignore_ascii_case(&canonical)))
                && pos > 0
            {
                let current = formats.remove(pos);
                formats.insert(0, current);
            }
        }
        formats
    }

    /// Save to `path`, and make it the file's path. All on this thread (the tests, the command line): the windows' saves are
    /// `save_to_then`, which writes on another thread and shows the box meanwhile.
    #[cfg(not(target_family = "wasm"))]
    pub fn save_to(&mut self, path: std::path::PathBuf, window: &mut Window) -> Result<(), String> {
        // Every sheet is fitted before the file is made, and before the step the saved file is marked at (#418).
        self.confirm_rows(None);
        let serial = self.document.change_serial();
        // Reported to this window's progress as a window's save is (nothing shows it: no box).
        self.progress.begin_save();
        let mut recovery = None;
        let written = self.prepare_save(&path).and_then(|job| {
            recovery = job.recovery.clone();
            self.progress.clone().run(|| job.run())
        });
        self.progress.end();
        self.settle_recovery_copy(recovery);
        if written.is_err() {
            self.keep_unsaved(&path);
        }
        self.finish_save(path, written?, serial, window);
        Ok(())
    }

    /// Save to `path` as `save_to` does, the file made and written on another thread while the window shows the box of the
    /// opening with this window's progress (K0200 R1, R10, R12); then `then` with the result, on the window's thread.
    #[cfg(not(target_family = "wasm"))]
    pub fn save_to_then(&mut self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Result<(), String>, &mut Window, &mut Context<Self>) + 'static) {
        self.confirm_rows(None);
        let serial = self.document.change_serial();
        // What is made on this thread (a format's own bytes) is the first half of the save too.
        self.progress.begin_save();
        let job = match self.prepare_save(&path) {
            Ok(job) => job,
            Err(error) => {
                self.progress.end();
                return then(self, Err(error), window, cx);
            }
        };
        let label = busy_label("file.saving-progress", &path);
        let recovery = job.recovery.clone();
        self.write_in_background(label, move || job.run(), window, cx, move |this, result, window, cx| {
            this.settle_recovery_copy(recovery);
            if result.is_err() {
                this.keep_unsaved(&path);
            }
            let result = result.map(|written| this.finish_save(path, written, serial, window));
            then(this, result, window, cx);
        });
    }

    /// Run `work` (the making and writing of a file, with nothing of the window in it) on another thread, the box saying `label`
    /// over the window with this window's progress meanwhile (K0200: every save and export of a window goes this way), then `then`
    /// with what it gave, on the window's thread, the box gone.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn write_in_background<T: Send + 'static>(
        &mut self,
        label: SharedString,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<T, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.begin_busy(label, window, cx);
        let progress = self.progress.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { progress.run(work) }).await;
            this.update_in(cx, |this, window, cx| {
                this.end_busy(cx);
                then(this, result, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Whether the window's own file is being read again (another program changed it), the window showing it as it was before.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn is_reading_again(&self) -> bool {
        self.path.is_some() && self.path == self.watch.opening_path
    }

    /// What the save writes, made on the window's thread (the checks, a format's own bytes for another extension, the backup:
    /// K0200 D5, the first half); the package itself is made by `SaveJob::run` from a copy of the model as it is now.
    #[cfg(not(target_family = "wasm"))]
    fn prepare_save(&mut self, path: &std::path::Path) -> Result<SaveJob, String> {
        if self.is_foreign_read_only() { return Err(self.foreign_read_only_message().to_string()); }
        if self.foreign_source_path.as_deref().is_some_and(|original| same_file(original, path) || path.extension().and_then(|ext| ext.to_str()).is_some_and(ibis_jtd::is_native_extension)) {
            return Err(crate::i18n::text("file.jtd-source-protected").to_string());
        }
        // The format may refuse for now (a presentation's master view is closed first: what is saved is the file, with what was made in it).
        if let Some(why) = crate::format::with_format!(self, save_refused(self)) {
            return Err(why);
        }
        // What the window shows is of before the change that is being read: written now, it would take that change off the file (K0426).
        if self.is_reading_again() && self.path.as_deref().is_some_and(|own| same_file(own, path)) {
            return Err(crate::i18n::text("file.reading-again-no-overwrite").to_string());
        }
        // The password to modify not given: the file itself is not written over (another name is).
        if self.is_modify_locked() && self.path.as_deref().is_some_and(|own| same_file(own, path)) {
            return Err(crate::i18n::text("file.modify-locked-no-overwrite").to_string());
        }
        let source = self.source.clone().ok_or(crate::i18n::text("_shell.saving-new-documents-is-not-yet-supported").to_string())?;
        // What is written under the name: the one choice of every save (`ibis_doc_service::save_bytes`, `ibis_formats::save_format`): the format's own package, or what
        // the name says (a workbook saved as .csv is the sheet shown, as Excel's 「CSV UTF-8」); a name of a format this document is not written as is refused.
        let progress = self.progress.clone();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (made, may_protect) = if let Some((exact, _)) = self.exact_markdown_save_bytes(&name) {
            (Made::Bytes(exact), false)
        } else {
            let planned = {
                let model = self.presentation_for_save();
                let request = ibis_doc_service::save_bytes::SaveRequest { model: &model, source: Some(&source), name: &name, facts: self.save_facts(), sheet: self.save_sheet(), copy: false };
                progress.run(|| ibis_doc_service::save_bytes::plan(&request))
            };
            match planned.map_err(save_error_text)? {
                ibis_doc_service::save_bytes::Planned::Bytes(other) => {
                    if let Some(report) = &other.xls_report {
                        self.save_note = crate::xls_note::note(report);
                    }
                    (Made::Bytes(other.bytes), other.protect)
                }
                ibis_doc_service::save_bytes::Planned::Package => {
                    // A file read by position (#323 (d)) is saved by position too: what was not changed goes from the file to the new file as it is, and the saved file is never held in
                    // memory. Not when a step of the save works on the whole file (signatures to strip, a password to protect it with, a theme that changed): those are saved as before.
                    let streamed = source.is_file_backed() && !self.signature.present && self.protection_password.is_none();
                    (Made::Package { source, model: self.presentation_for_save().into_owned(), streamed }, true)
                }
            }
        };
        // A signed file that was edited (or is written as another kind of file): written without the signatures, as Office does.
        let other_kind = self.path.as_deref().and_then(|own| own.extension()).map(|e| e.to_ascii_lowercase()) != path.extension().map(|e| e.to_ascii_lowercase());
        let strip_signatures = self.signature.present && (other_kind || self.is_dirty());
        // 常にバックアップ コピーを作成する: what the file is now is kept, where the format has the option.
        crate::format::with_format!(self, backup_before_write(self, path));
        // Protected with the password the file has (パスワードを使用して暗号化).
        let password = self.protection_password.clone().filter(|_| may_protect);
        // On a phone the original is emptied as it is opened for writing: what is written is kept as the document's recovery copy first (K0305 A12).
        let recovery = crate::working_copy::is_copy_path(path, crate::mobile_os::is_mobile_os()).then(|| self.claim_recovery_copy(path)).flatten();
        Ok(SaveJob { path: path.to_path_buf(), made, strip_signatures, password, recovery })
    }

    /// The save to `path` failed. Where that is a phone's original it may be empty or cut now, so the document has something to save even when nothing was edited (K0305 A12: the mark, and the question
    /// at the closing, stay).
    #[cfg(not(target_family = "wasm"))]
    fn keep_unsaved(&mut self, path: &std::path::Path) {
        if self.path.as_deref() == Some(path) && crate::working_copy::is_copy_path(path, crate::mobile_os::is_mobile_os()) {
            self.document.mark_dirty();
        }
    }

    /// The file is written: it is the window's file now, clean as far as it was when the save began (`serial`: what was changed
    /// while it was written stays unsaved).
    #[cfg(not(target_family = "wasm"))]
    fn finish_save(&mut self, path: std::path::PathBuf, written: Written, serial: u64, window: &mut Window) {
        let name: SharedString = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
        self.file_name = Some(name);
        // A newly created file becomes recent as soon as its first save succeeds.
        // K0170 (recent_files_rule): the file saved (Save As, the first save) is a file to come back to.
        self.recent_files = crate::recent_files::add(&path);
        self.set_file_path(Some(path.clone()));
        self.refresh_window_title(window);
        // Saved in a current format: still Compatibility Mode, as Word keeps it (measured, `tasks/doc/reports/2026-11-29-k0122-word-saveas.md`: SaveAs2 of a .doc as .docx leaves CompatibilityMode
        // and the title's 互換モード). Only the bar's 最新の形式に変換 ends it (`run_infobar_action`), as Word's 変換 does.
        // The file as written here: the watching for other apps' changes (shell/file_watch.rs) does not take it for one.
        self.watch.known = match &written.stamp {
            Stamp::Hash(hash) => crate::file_watch::DiskStamp::after_write_hash(&path, *hash),
            Stamp::Bytes(bytes) => crate::file_watch::DiskStamp::after_write(&path, bytes),
        };
        self.watch.asked = None;
        if written.signatures_removed {
            self.signatures_removed();
        }
        if self.document.change_serial() == serial {
            self.document.mark_clean();
            self.mark_markdown_split_saved();
        }
        self.cleanup_active_autorecover_file();
        self.is_recovered = false;
        self.is_repaired = false;
    }

    /// What the status line says of a document saved: 保存しました, or the content controls for text only that were written as rich text ones (K0433).
    pub(crate) fn saved_words(&self) -> String {
        let controls = self.source.as_ref().map(|s| s.controls_made_rich()).unwrap_or_default();
        if controls.is_empty() {
            return crate::i18n::text("_shell.saved").to_string();
        }
        crate::i18n::format("docx.controls-made-rich", &[("controls", &controls.join(&*crate::i18n::text("xls.separator")))])
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn report_save(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        // A file saved for the first time is among the recent files: the system's menu lists them (macOS).
        if result.is_ok() {
            crate::app::set_app_menus(cx);
        }
        // A save that failed is told in a message box too (a status line is not noticed: the file is not written, and the window looks as it did).
        match result {
            Ok(()) => {
                self.status = Some(self.save_note.take().unwrap_or_else(|| self.saved_words().into()));
                cx.notify();
            }
            Err(err) => self.tell_save_failure(&err, cx),
        }
    }

    /// A failure to write a file, of any save (save, save as, a copy, an export, an autosave, a host's save): one message box, "ファイルの保存に失敗しました。" and, on the next
    /// line, "詳細: " and the reason (the app's own when it knows one, else the system's error), and the status line.
    pub fn tell_save_failure(&mut self, detail: impl std::fmt::Display, cx: &mut Context<Self>) {
        let detail = detail.to_string();
        let detail = detail.as_str();
        self.show_alert(crate::i18n::text("shell.save-failed.title"), save_failure_message(detail).into(), cx);
        self.status = Some(crate::i18n::format("file.save-failed", &[("error", &detail)]).into());
        cx.notify();
    }
}

/// The dialog that asks where to write a file (with the formats to choose from where the platform has such a dialog, when `formats` is not empty). Every save, copy and export asks
/// here: a scenario answers it with a path of its own (`button_probe::answer_paths_with`).
#[cfg(not(target_family = "wasm"))]
pub fn prompt_new_path(cx: &gpui_kit::App, directory: &std::path::Path, suggested_name: Option<&str>, formats: &[SaveFormat]) -> futures::channel::oneshot::Receiver<anyhow::Result<Option<std::path::PathBuf>>> {
    #[cfg(feature = "scenarios")]
    if let Some(path) = crate::scenario::button_probe::answered_path() {
        let (sender, receiver) = futures::channel::oneshot::channel();
        let _ = sender.send(Ok(Some(path)));
        return receiver;
    }
    ibis_doc_model::effect_trace::record(|| format!("asked where to save: {suggested_name:?} {formats:?}"));
    if formats.is_empty() { cx.prompt_for_new_path(directory, suggested_name) } else { cx.prompt_for_new_path_with_formats(directory, suggested_name, formats) }
}

/// The text of the message box of a failed save: the sentence, a line break and the reason.
pub fn save_failure_message(detail: &str) -> String {
    format!("{}
{}", crate::i18n::text("file.save-failed-dialog"), crate::i18n::format("file.save-failed-detail", &[("error", &detail)]))
}

/// `package` protected with `password`: an OOXML package kept encrypted in a compound file.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn protect(package: &[u8], password: &str) -> Result<Vec<u8>, String> {
    // The OS's random generator (getrandom: BCryptGenRandom on Windows, which has no /dev/urandom; #M146).
    let mut failed = false;
    let encrypted = ibis_formats::encrypt(package, password, &mut |bytes: &mut [u8]| {
        if getrandom::fill(bytes).is_err() {
            failed = true;
        }
    });
    if failed {
        return Err(crate::i18n::text("_shell.passwords-cannot-be-set-in-this-environment").to_string());
    }
    Ok(encrypted)
}

/// The words of the box while the file `path` is written (K0200 D1): `key` is `file.saving-progress` or `file.exporting-progress`.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn busy_label(key: &str, path: &std::path::Path) -> SharedString {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::i18n::format(key, &[("name", &name)]).into()
}

/// `bytes` without the signatures of the package when `strip` (a signed file written as another kind of file, as Office does); as
/// they are when they are not a package or have none.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn without_signatures_if(bytes: Vec<u8>, strip: bool) -> (Vec<u8>, bool) {
    if !strip {
        return (bytes, false);
    }
    match ibis_formats::ibis_ooxml::signature::strip_bytes(&bytes) {
        Ok(Some(stripped)) => (stripped, true),
        // Not a package, or none inside: as it is. A package that cannot be rewritten is written as it is, not lost.
        Ok(None) | Err(_) => (bytes, false),
    }
}

/// What a save makes the file from (`BaseEditor::prepare_save`).
#[cfg(not(target_family = "wasm"))]
enum Made {
    /// The format's own package from `model` (a copy of the model as the save began), by position when `streamed` (#323 (d)).
    Package { source: std::sync::Arc<ibis_formats::Source>, model: Presentation, streamed: bool },
    /// What the format wrote under the file's extension.
    Bytes(Vec<u8>),
}

/// A save, ready to be made and written on any thread (K0200 R10): nothing of the window is in it.
#[cfg(not(target_family = "wasm"))]
pub(crate) struct SaveJob {
    path: std::path::PathBuf,
    made: Made,
    strip_signatures: bool,
    password: Option<String>,
    /// Where what is written is kept before a phone's original is touched (`claim_recovery_copy`).
    recovery: Option<std::path::PathBuf>,
}

/// What a save wrote, for the window to know its file again (`file_watch`).
#[cfg(not(target_family = "wasm"))]
pub(crate) struct Written {
    stamp: Stamp,
    signatures_removed: bool,
}

#[cfg(not(target_family = "wasm"))]
enum Stamp {
    Bytes(Vec<u8>),
    Hash(u64),
}

#[cfg(not(target_family = "wasm"))]
impl SaveJob {
    /// Make the file and write it: the parts made are the first half of the progress of this thread, the bytes written the
    /// second (K0200 R2, R3).
    fn run(self) -> Result<Written, String> {
        let path = &self.path;
        let bytes = match self.made {
            Made::Package { source, model, streamed } => {
                if streamed && let Some(hash) = stream_save(&source, &model, path, self.recovery.as_deref())? {
                    return Ok(Written { stamp: Stamp::Hash(hash), signatures_removed: false });
                }
                ibis_doc_service::save_bytes::package(&source, &model).map_err(save_error_text)?
            }
            Made::Bytes(bytes) => bytes,
        };
        let (bytes, signatures_removed) = without_signatures_if(bytes, self.strip_signatures);
        let bytes = match &self.password { Some(password) => protect(&bytes, password)?, None => bytes };
        write_replacing_kept(path, &bytes, self.recovery.as_deref()).map_err(|e| cannot_write(path, &e))?;
        Ok(Written { stamp: Stamp::Bytes(bytes), signatures_removed })
    }
}

/// A writer that gives what it is written to a file and keeps the content hash of it (`file_watch::content_hash`) in `hash`.
#[cfg(not(target_family = "wasm"))]
struct HashingFile {
    file: std::fs::File,
    hash: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(not(target_family = "wasm"))]
impl std::io::Write for HashingFile {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = self.file.write(bytes)?;
        let hash = crate::file_watch::content_hash_update(self.hash.load(std::sync::atomic::Ordering::Relaxed), &bytes[..n]);
        self.hash.store(hash, std::sync::atomic::Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// `source` saved to `path` as a stream (#323 (d)): written to a new file next to `path` as the file is made, then moved over `path`. The content hash of the file, or `None` when this save is
/// not one to stream (a theme changed) or the move over `path` failed as `write_replacing` falls back from: the caller saves as before.
#[cfg(not(target_family = "wasm"))]
fn stream_save(source: &ibis_formats::Source, current: &ibis_doc_model::Presentation, path: &std::path::Path, recovery: Option<&std::path::Path>) -> Result<Option<u64>, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.ibis-saving"));
    let cannot = |e: &dyn std::fmt::Display| cannot_write(path, e);
    let file = std::fs::File::create(&temporary).map_err(|e| cannot(&e))?;
    let hash = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0xcbf2_9ce4_8422_2325));
    // save-bytes-ok: the package `save_bytes::plan` chose (Planned::Package), written part by part (#323 (d)).
    let written = source.save_streaming(current, ibis_formats::SaveOptions::default(), HashingFile { file, hash: hash.clone() });
    let size = match written {
        Ok(Some(size)) => size,
        Ok(None) => {
            let _ = std::fs::remove_file(&temporary);
            return Ok(None);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temporary);
            return Err(save_error_text(ibis_doc_service::save_bytes::of_writer(&e, source, current)));
        }
    };
    if let Err(error) = put_in_place(&temporary, path, recovery) {
        let _ = std::fs::remove_file(&temporary);
        // As `write_replacing`: only "not found" is met by the other way (writing in place); any other error is the save's.
        return if falls_back_to_writing_in_place(&error) { Ok(None) } else { Err(cannot(&error)) };
    }
    // Streamed, each part is written as it is made: the parts are the first half, and the bytes (all written by now, the size known only now) the second (K0200 T3).
    let progress = ibis_formats::progress::of_this_thread();
    progress.bytes_begin(size);
    progress.bytes_written(size);
    Ok(Some(hash.load(std::sync::atomic::Ordering::Relaxed)))
}

/// Write `bytes` to a new file next to `path`, then move it over `path`. On a phone the original of a working copy gets them first: when it cannot be written this is an error, and `path` keeps
/// what it had (K0305 A12).
#[cfg(not(target_family = "wasm"))]
pub fn write_replacing(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_replacing_kept(path, bytes, None)
}

/// The page has no files of its own to write: a browser gets what is made as a download.
#[cfg(target_family = "wasm")]
pub fn write_replacing(_: &std::path::Path, _: &[u8]) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// `write_replacing`, the new content also kept as the recovery copy `recovery` before the original is touched (`put_in_place`).
#[cfg(not(target_family = "wasm"))]
fn write_replacing_kept(path: &std::path::Path, bytes: &[u8], recovery: Option<&std::path::Path>) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.ibis-saving"));
    let moved = write_reporting(&temporary, bytes).and_then(|()| put_in_place(&temporary, path, recovery));
    let Err(error) = moved else { return Ok(()) };
    let _ = std::fs::remove_file(&temporary);
    // Only "not found" is met by writing in place: a folder a sync client keeps (OneDrive) can take the new file away
    // before it is moved (os error 2, GitHub issue #144; the cause is a guess, not seen on OneDrive itself). Any other
    // error (a full disk, no permission, a lock) is returned: writing in place would start the file over.
    if !falls_back_to_writing_in_place(&error) {
        return Err(error);
    }
    write_in_place(path, bytes)?;
    if let Some(recovery) = recovery {
        let _ = std::fs::copy(path, recovery);
    }
    hand_over(path, path)
}

/// The whole new content, the file `temporary`, becomes the file `path`: given to the original first, where `path` is a phone's working copy, and then moved over `path`. The system empties the
/// original as it opens it, so before that the content is kept as `recovery` (the document's recovery copy), whatever ends the app or the writing.
#[cfg(not(target_family = "wasm"))]
fn put_in_place(temporary: &std::path::Path, path: &std::path::Path, recovery: Option<&std::path::Path>) -> std::io::Result<()> {
    let kept = recovery.is_none_or(|recovery| std::fs::copy(temporary, recovery).inspect_err(|_| drop(std::fs::remove_file(recovery))).is_ok());
    let handed = hand_over(path, temporary);
    if handed.is_err() && !kept && let Some(recovery) = recovery {
        // No room for a second copy: the file itself is the copy.
        let _ = std::fs::rename(temporary, recovery);
    }
    handed?;
    std::fs::rename(temporary, path)
}

/// Give the file `from` to the original of `path`. (The error is never "not found": the writing is not tried in place for it.)
#[cfg(not(target_family = "wasm"))]
fn hand_over(path: &std::path::Path, from: &std::path::Path) -> std::io::Result<()> {
    match crate::working_copy::deliver(path, from) {
        crate::working_copy::Delivery::Written | crate::working_copy::Delivery::NoOriginal => Ok(()),
        crate::working_copy::Delivery::Failed(error) => Err(std::io::Error::other(error)),
    }
}

/// `path` as it is told to the user: on a phone its name (the folder is the app's own, K0305 A11), elsewhere the whole path.
pub fn shown_path(path: &std::path::Path) -> String {
    match path.file_name().filter(|_| crate::mobile_os::is_mobile_os()) {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

/// The sentence that says `path` could not be written, and why.
pub fn cannot_write(path: &std::path::Path, error: &dyn std::fmt::Display) -> String {
    crate::i18n::format("file.cannot-write", &[("path", &shown_path(path)), ("error", error)])
}

/// `write_replacing` of one file of several that an export makes: `written` is the one before it (none: it is the first). When this one cannot be written, the user is told of both: what is there and
/// what is not (K0305 A15: a phone gives the app the one file the user named, not its folder, so a second file beside it never reaches them).
#[cfg(not(target_family = "wasm"))]
pub fn write_beside(written: Option<&std::path::Path>, path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use crate::working_copy::{DeliveryError, DeliveryReason};
    write_replacing(path, bytes).map_err(|error| {
        let Some(written) = written else { return cannot_write(path, &error) };
        let no_place = error.get_ref().and_then(|e| e.downcast_ref::<DeliveryError>()).is_some_and(|e| e.reason == DeliveryReason::Lost);
        let why = if no_place { crate::i18n::text("file.only-one-file").to_string() } else { error.to_string() };
        crate::i18n::format("file.partly-written", &[("written", &shown_path(written)), ("path", &shown_path(path)), ("error", &why)])
    })
}

/// Write `bytes` as the file `path` a piece at a time, each piece reported as written to the progress of this thread (the second
/// half of a save, K0200 R3; nothing is shown when no save is reported).
#[cfg(not(target_family = "wasm"))]
fn write_reporting(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    // A piece of 1 MiB: a few hundred pieces for the largest files, and one for most.
    const PIECE: usize = 1 << 20;
    let progress = ibis_formats::progress::of_this_thread();
    progress.bytes_begin(bytes.len() as u64);
    let mut file = std::fs::File::create(path)?;
    if bytes.is_empty() {
        progress.bytes_written(1);
    }
    for piece in bytes.chunks(PIECE) {
        file.write_all(piece)?;
        progress.bytes_written(piece.len() as u64);
    }
    file.flush()
}

/// Run `command`, this program's `--export` that makes the file of an export (K0200 T5): while a window's save is reported on this thread, the program writes how far it has got
/// (`ibis_formats::progress::CHILD_VARIABLE`) and that is the first half of the save; its other lines go to this program's error output as they would.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn run_export_program(command: &mut std::process::Command) -> std::io::Result<std::process::ExitStatus> {
    Ok(run_export_program_with_stderr(command)?.0)
}

/// Runs `command` while relaying child progress lines and collecting up to 4 KiB of stderr diagnostics (#417 D12).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn run_export_program_with_stderr(command: &mut std::process::Command) -> std::io::Result<(std::process::ExitStatus, String)> {
    use std::io::BufRead as _;
    const MAX_STDERR_BYTES: usize = 4096;
    let progress = ibis_formats::progress::of_this_thread();
    if progress.is_saving() {
        command.env(ibis_formats::progress::CHILD_VARIABLE, "1");
    }
    let mut child = command.stderr(std::process::Stdio::piped()).spawn()?;
    let mut err_lines = String::new();
    if let Some(output) = child.stderr.take() {
        for line in std::io::BufReader::new(output).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            if progress.is_saving()
                && let Some(thousandths) = ibis_formats::progress::child_line(&line)
            {
                progress.from_child(thousandths);
                continue;
            }
            let trimmed = line.trim_end_matches('\r');
            eprintln!("{trimmed}");
            if !trimmed.is_empty() && err_lines.len() < MAX_STDERR_BYTES {
                if !err_lines.is_empty() {
                    err_lines.push('\n');
                }
                let take = (MAX_STDERR_BYTES - err_lines.len()).min(trimmed.len());
                let mut end = take;
                while end > 0 && !trimmed.is_char_boundary(end) {
                    end -= 1;
                }
                err_lines.push_str(&trimmed[..end]);
            }
        }
    }
    let status = child.wait()?;
    Ok((status, err_lines))
}

/// Whether a failed save by a new file beside the target is tried again by writing the target itself.
#[cfg(not(target_family = "wasm"))]
fn falls_back_to_writing_in_place(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
}

/// Write `bytes` over `path` itself, after a copy of the file as it is (put back when the writing fails midway). When the
/// copy cannot be made nothing is written.
#[cfg(not(target_family = "wasm"))]
fn write_in_place(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let copy = path.with_file_name(format!(".{name}.ibis-previous"));
    let existed = path.exists();
    if existed {
        std::fs::copy(path, &copy)?;
    }
    match std::fs::write(path, bytes) {
        Ok(()) => {
            let _ = std::fs::remove_file(&copy);
            Ok(())
        }
        Err(error) => {
            // The copy stays when it cannot be put back.
            if existed && std::fs::copy(&copy, path).is_ok() {
                let _ = std::fs::remove_file(&copy);
            }
            Err(error)
        }
    }
}

/// Whether `a` and `b` are one file (the same path, or one that links to the other).
#[cfg(not(target_family = "wasm"))]
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || same_file::is_same_file(a, b).unwrap_or(false) || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod write_tests {
    use super::write_replacing;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/save-tests")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_is_replaced_in_a_folder_of_a_japanese_name() {
        let dir = folder("\u{66f8}\u{304d}\u{8fbc}\u{307f}/\u{30c9}\u{30ad}\u{30e5}\u{30e1}\u{30f3}\u{30c8}");
        let path = dir.join("\u{30d5}\u{30a1}\u{30a4}\u{30eb}.xlsx");
        write_replacing(&path, b"old").unwrap();
        write_replacing(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(!dir.join(".\u{30d5}\u{30a1}\u{30a4}\u{30eb}.xlsx.ibis-saving").exists());
    }

    #[test]
    fn only_not_found_is_written_in_place() {
        use std::io::{Error, ErrorKind};
        assert!(super::falls_back_to_writing_in_place(&Error::from(ErrorKind::NotFound)));
        for kind in [ErrorKind::PermissionDenied, ErrorKind::StorageFull, ErrorKind::ReadOnlyFilesystem, ErrorKind::AlreadyExists, ErrorKind::Other] {
            assert!(!super::falls_back_to_writing_in_place(&Error::from(kind)), "{kind:?}");
        }
    }

    #[test]
    fn a_file_is_written_in_place_and_its_copy_removed() {
        let dir = folder("write-in-place");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old").unwrap();
        super::write_in_place(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(!dir.join(".book.xlsx.ibis-previous").exists());
        // A file that is not there yet is written too.
        let fresh = dir.join("fresh.xlsx");
        super::write_in_place(&fresh, b"new").unwrap();
        assert_eq!(std::fs::read(&fresh).unwrap(), b"new");
    }

    #[test]
    fn nothing_is_written_in_place_when_the_copy_cannot_be_made() {
        // The place of the copy is taken (by a folder): the file is left as it was and the error is returned.
        let dir = folder("write-in-place-no-copy");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old").unwrap();
        std::fs::create_dir(dir.join(".book.xlsx.ibis-previous")).unwrap();
        assert!(super::write_in_place(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
    }

    #[test]
    fn another_error_leaves_the_file_as_it_was() {
        // The new file's place is taken (by a folder): the error is not "not found", so it is returned, the file stays.
        let dir = folder("write-other-error");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old").unwrap();
        std::fs::create_dir(dir.join(".book.xlsx.ibis-saving")).unwrap();
        assert!(write_replacing(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
    }
}

/// GitHub issue #432 (`tasks/doc/test-design/issue-432-win-save-icon-pos.md`): a file that is there is written over itself, not replaced by a new file of its name. They fail
/// until the shared overwrite is made (the design's decision of 2026-12-16), so they are ignored; the one who makes it takes the `#[ignore]` away.
#[cfg(all(test, not(target_family = "wasm")))]
mod issue432_tests {
    use super::write_replacing;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/save-tests/issue432")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The names in `dir`, sorted (what a save leaves beside the file).
    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        out.sort();
        out
    }

    /// T01 (R1, R2): the file after the save is the file before it (the same file of the file system: inode, or volume and index), with the new bytes, and nothing is left beside it.
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t01_the_file_is_written_over_itself() {
        let dir = folder("t01");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old bytes").unwrap();
        let before = same_file::Handle::from_path(&path).unwrap();
        write_replacing(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(same_file::Handle::from_path(&path).unwrap() == before, "the save put another file in the place of the one that was there");
        assert_eq!(names(&dir), ["book.xlsx"], "nothing is left beside the file");
    }

    /// T02 (R9): shorter, longer, empty and three times over: the bytes are exactly the new ones (no tail of the old), and the file stays the same file.
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t02_shorter_longer_empty_and_three_times() {
        let dir = folder("t02");
        let path = dir.join("\u{58f2}\u{4e0a} \u{5831}\u{544a}\u{66f8}.xlsx");
        std::fs::write(&path, vec![7u8; 100 * 1024]).unwrap();
        let before = same_file::Handle::from_path(&path).unwrap();
        let big = vec![9u8; 100 * 1024];
        for bytes in [&b"ten bytes!"[..], &big[..], &[][..], &b"one"[..], &b"two"[..], &b"three"[..]] {
            write_replacing(&path, bytes).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes, "after writing {} bytes", bytes.len());
            assert!(same_file::Handle::from_path(&path).unwrap() == before, "after writing {} bytes: another file", bytes.len());
        }
        assert_eq!(names(&dir).len(), 1);
    }

    /// T03 (decision, links): a file with a second name (a hard link) shows the new bytes under both names after the save.
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t03_a_hard_link_sees_the_new_bytes() {
        let dir = folder("t03");
        let path = dir.join("book.xlsx");
        let other = dir.join("same book.xlsx");
        std::fs::write(&path, b"old").unwrap();
        std::fs::hard_link(&path, &other).unwrap();
        write_replacing(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"new", "the other name of the file still has the old bytes");
    }

    /// T04 (decision, links): saving through a symbolic link writes the file it points to; the link stays a link.
    #[cfg(unix)]
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t04_a_symbolic_link_stays_a_link() {
        let dir = folder("t04");
        let real = dir.join("real.xlsx");
        let link = dir.join("link.xlsx");
        std::fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_replacing(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link was replaced by a file");
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
    }

    /// T05 (R5): a read-only file is not written: the save fails and the file keeps every byte (today the new file is moved over it).
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t05_a_read_only_file_is_left_as_it_was() {
        let dir = folder("t05");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old").unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions.clone()).unwrap();
        let result = write_replacing(&path, b"new");
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        let _ = std::fs::set_permissions(&path, permissions);
        assert!(result.is_err(), "a read-only file was written");
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(names(&dir), ["book.xlsx"]);
    }

    /// T06 (R3, decision 5): a streamed save (#323 (d)) over the file it reads from keeps the file the same file, with the saved bytes.
    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t06_a_streamed_save_keeps_the_file() {
        let sample = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/editing/pptx-plan.pptx"));
        if !sample.exists() {
            return;
        }
        let dir = folder("t06");
        let path = dir.join("plan.pptx");
        std::fs::copy(sample, &path).unwrap();
        let before = same_file::Handle::from_path(&path).unwrap();
        let opened = ibis_formats::open_package_file(&path).unwrap();
        let expected = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
        let hash = super::stream_save(&opened.source, &opened.presentation, &path, None).unwrap();
        assert!(hash.is_some(), "the save was not streamed");
        assert!(std::fs::read(&path).unwrap() == expected, "the streamed file is not the saved one");
        assert!(same_file::Handle::from_path(&path).unwrap() == before, "the streamed save put another file in the place of the one that was there");
        assert_eq!(names(&dir), ["plan.pptx"]);
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod protect_tests {
    /// A password-protected save gets its random bytes from the OS on every OS (Windows has no /dev/urandom: #M146), and
    /// the result opens again with the password.
    #[test]
    fn a_protected_package_opens_with_its_password() {
        let package = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/editing/docx-report.docx")).expect("the sample");
        let locked = super::protect(&package, "ibis123").expect("random bytes from the OS");
        assert_ne!(locked, package);
        let opened = ibis_formats::decrypt(&locked, "ibis123").expect("opens with the password");
        assert_eq!(opened, package);
        assert!(ibis_formats::decrypt(&locked, "wrong").is_err());
    }
}

impl BaseEditor {
    /// The name the save dialogs suggest (K0173 R4/R6/R12): for `AskSaveAs` formats replaces the extension with the kind's own (e.g. `hancom-sample.hwpx` -> `hancom-sample.docx`),
    /// for writable formats keeps the original name (e.g. `report.odt` -> `report.odt`), and for the update log (K0125) suggests `updater-log.docx`.
    pub fn save_dialog_name(&self) -> SharedString {
        if self.update_log {
            "updater-log.docx".into()
        } else {
            let name = self.file_name.as_deref().unwrap_or("");
            ibis_formats::save_format::proposed_save_name(self.save_facts(), name).into()
        }
    }
}

#[cfg(test)]
mod refusal_tests {
    use ibis_doc_service::save_bytes::SaveError;
    use ibis_office_base::i18n::{self, Language};

    /// K0321: a window in another language says in its own words that the change is not saved, and the way out only where undoing is one; the writer's words follow as they are.
    /// In Japanese the writer's words are the message, as before. A failure is said as it was. (The tables are read, not the language shown changed: the other tests share it.)
    #[test]
    fn a_refused_change_is_said_in_the_windows_language() {
        const WHY: &str = "この表の変更はまだ保存できません";
        for language in Language::ALL {
            let words = |undo| i18n::lookup_in(language, super::change_not_saved_key(undo)).unwrap_or_else(|| panic!("{language:?}: no words"));
            let (with, without) = (words(true), words(false));
            if language == Language::Japanese {
                assert_eq!((with, without), ("{error}", "{error}"));
            } else {
                assert!(with != without && [with, without].iter().all(|w| w.contains("{error}") && !w.starts_with("{error}")), "{language:?}: {with} / {without}");
            }
        }
        assert!(super::save_error_text(SaveError::Change { why: WHY.into(), undo: true }).contains(WHY));
        assert_eq!(super::save_error_text(SaveError::Failed("disk".into())), "disk");
    }
}
