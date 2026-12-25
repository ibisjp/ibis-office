// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Per-document (per-tab) state separated from window-level chrome/AI state in [`crate::editor::BaseEditor`]
//! (K0213 / K0214 Stage 0 shared foundation; see `tasks/doc/test-design/K0213-K0214-shared-foundation-notes.md` §1).
//!
//! Each open document inside a window owns one [`TabDocument`] with an immutable `document_id`
//! (`w<n>`, never reused once closed: D38 / Q17). Moving a tab between windows (D34) moves the
//! entire [`TabDocument`] by value while window-level state (AI conversation D39, window geometry,
//! chrome visibility, menus, modals) stays on [`crate::editor::BaseEditor`].

use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::{ScrollHandle, SharedString, Task};
use ibis_doc_model::{Document, Presentation, ShapeId, SlideId};

use crate::editor::{Drag, PX_PER_INCH_AT_100, SlideHold, TextEdit, Tool};
use crate::format::FormatState;
use crate::render::shape_view::Resources;

static NEXT_FILE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_TAB_DOCUMENT_ID: AtomicU64 = AtomicU64::new(1);

/// Allocate a fresh monotonically increasing, never-reused `TabDocument` identifier (K0214 D38 / Q17).
pub fn allocate_document_id() -> u64 {
    NEXT_TAB_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Format a numeric `document_id` as the MCP / AI tool handle (`w<n>`).
pub fn format_document_id(id: u64) -> String {
    format!("w{id}")
}

/// Parse an MCP / AI window document handle (`w<n>`) into its numeric `document_id`.
pub fn parse_document_id(handle: &str) -> Option<u64> {
    handle.strip_prefix('w')?.parse().ok()
}

/// Allocate a fresh per-file identifier shared by windows viewing the same file.
pub(crate) fn allocate_file_id() -> u64 {
    NEXT_FILE_ID.fetch_add(1, Ordering::Relaxed)
}

/// Document-owned state for a single tab inside a [`crate::editor::BaseEditor`] window.
///
/// Contains all five per-document categories defined in `K0213-K0214-shared-foundation-notes.md` §1-B:
/// 1. Document model, undo/redo history, decoded resources, and format-specific editing/view state.
/// 2. Immutable `document_id` (`w<n>`), file identity, origin/source, read-only & foreign format state.
/// 3. Save/watch/autorecover/signature/repair/copy state.
/// 4. Web host binding and host-managed per-document state (`EditorHost`).
/// 5. Per-document display/notification state (`soft_proof`, `cmyk_notice`, `panel_message`, `comment_delete`, etc.).
pub struct TabDocument {
    /// Immutable per-document identifier formatted as `w<n>` for MCP / AI tools (K0214 D38 / Q17).
    /// Preserved across tab reordering and cross-window tab moves; never reused after close.
    pub document_id: u64,

    // ---- 1. Document model, history, resources & format-specific editor state ----
    pub document: Document,
    pub document_memory: crate::document_memory::DocumentMemoryStore,
    pub current_slide: SlideId,
    pub selection: Option<ShapeId>,
    pub tool: Tool,
    /// The state of editing shapes and their text, the same for every format (`shell/shape_state.rs`).
    pub shape_edit: crate::shape_state::ShapeEditState,
    pub drag: Option<Drag>,
    /// トリミング on the slide (`shell/crop_mode.rs`).
    pub(crate) crop_mode: Option<crate::crop_mode::CropMode>,
    pub editing: Option<TextEdit>,
    /// Scrolling of the workspace when the zoomed slide does not fit.
    pub workspace_scroll: ScrollHandle,
    /// Scrolling of the slide list.
    pub list_scroll: ScrollHandle,
    /// Zoom chosen in the status bar, 1.0 being 100%; `None` fits the slide to the workspace.
    pub zoom: Option<f32>,
    /// Decoded pictures and fonts for the open presentation.
    pub resources: Resources,
    /// What the file now being opened is drawn with, laid out already: `load` takes it (`open_in_turns.rs`, K0426).
    pub(crate) prepared: Option<Resources>,
    /// The pictures of charts and SmartArt being drawn for the Web page export (`html_raster.rs`).
    #[cfg(target_family = "wasm")]
    pub(crate) html_rasters: crate::html_raster::HtmlRasters,
    /// Redraws the editor as pictures decode (`watch_pictures`).
    pub(crate) picture_watch: Option<Task<()>>,
    /// The slide actually drawn on screen in the last frame (kept on screen while a new slide's pictures decode; K0217).
    pub(crate) last_drawn_slide: Option<SlideId>,
    /// Active slide transition hold / 200 ms progressive-step state (K0217).
    pub(crate) slide_hold: Option<SlideHold>,
    /// Monotonic token for cancelling superseded 200 ms slide-hold timers (K0217).
    pub(crate) slide_hold_serial: u64,
    /// Last display scale (px per EMU) used to draw a slide; shared with `prepare_slide_pictures` so SVG/processed-picture probes match rendered pixel size (K0254).
    pub(crate) last_slide_scale: std::cell::Cell<f32>,
    /// Finishes, a page at a time after the first frame, what opening left for later (`confirm_rows`, #418).
    pub(crate) rows_drain: Option<Task<()>>,
    /// The rest of a workbook opened a sheet at a time (GitHub issue #418, `set_book_rest`).
    pub(crate) book_rest: Option<(ibis_formats::BookRest, std::sync::Arc<gpui_kit::WindowTextSystem>)>,
    /// The sheets of the workbook being read that cannot be read (name, why), not told yet (`tell_broken_sheets`).
    pub(crate) broken_sheets: Vec<(String, String)>,
    /// What only the open document's format has (see `shell/format.rs`).
    pub format: Box<dyn FormatState>,
    /// A document's outline (概要) is shown.
    pub outline_open: bool,
    /// A document's gridlines (グリッド線) are shown.
    pub gridlines_open: bool,
    /// Active Markdown side-by-side source & preview split state (`view.show-markdown-source`, K0282).
    pub(crate) markdown_split: Option<crate::markdown_split::MarkdownSplitState>,
    /// `Document::edit_serial()` at which `source.raw_markdown()` was last written (`None` = 0 on open, K0282).
    pub(crate) raw_markdown_serial: Option<u64>,
    /// When the arrow key last moved the selected shapes and how long the history was then.
    pub arrow_group: Option<(crate::clock::Instant, usize)>,
    pub link_text_positions: std::cell::RefCell<std::collections::HashMap<(ibis_doc_model::ShapeId, Option<(usize, usize)>), crate::render::rich_text::TextPositions>>,

    // ---- 2. File identity, source, origin, loading & read-only / foreign state ----
    /// Name of the open file; `None` for a new presentation.
    pub file_name: Option<SharedString>,
    /// A file is open; until one is, the tab shows the start view.
    pub has_document: bool,
    /// `begin_loading` is putting up the placeholder document.
    pub(crate) placeholder: bool,
    /// How many times a file was closed (`close_file`): a file still being read when the count changes is not opened.
    pub(crate) closed: u32,
    #[cfg(target_family = "wasm")]
    pub(crate) web_open_generation: u64,
    /// An empty document stands in for the file being read (`begin_loading`).
    pub loading: bool,
    /// What the box over the window says while this document's file is written (K0200: `begin_busy`), or `None`.
    pub saving: Option<SharedString>,
    /// How far this document's file is read or written: its own (K0200 R12).
    pub progress: ibis_formats::progress::Progress,
    /// Where the open file came from, for saving it (`shell/save.rs`); `None` for a new document or one that cannot be saved.
    pub source: Option<std::sync::Arc<ibis_formats::Source>>,
    /// The file's path, for ⌘S (none in the browser, or for a new document).
    #[cfg(not(target_family = "wasm"))]
    pub path: Option<std::path::PathBuf>,
    /// A unique identifier of the file read into the tab, shared by views of the same file (`FormatInfo::several_windows`). 0: none.
    pub file_id: u64,
    /// Sequence number when multiple views show the same file (e.g. 1 for Book1:1 / Doc:1, 2 for Book1:2 / Doc:2).
    pub(crate) window_number: Option<usize>,
    /// The password the open file is protected with (パスワードを使用して暗号化): what is saved is protected again with it.
    #[cfg(not(target_family = "wasm"))]
    pub protection_password: Option<String>,
    /// Whether this document is opened in read-only / viewing mode (--read-only or ?view=1).
    pub read_only: bool,
    /// The file opened has the read-only attribute (or no write permission).
    pub file_read_only: bool,
    /// The bar of 「常に読み取り専用で開く」 is up for this file (#460): not edited, and read-only as `file_read_only` is, until ［編集］ or
    /// until it is saved under another name.
    pub read_only_bar: bool,
    /// The tab shows the update log (`updater.log`: ヘルプ > 更新のログを表示).
    pub update_log: bool,
    /// The original bytes of a document of another word processor (一太郎, OASYS: `crate::foreign`).
    pub foreign_original: Option<std::sync::Arc<[u8]>>,
    /// Which word processor `foreign_original` is of.
    pub foreign_format: crate::foreign::ForeignFormat,
    /// An auxiliary preview, not a reconstruction of the source document.
    pub jtd_gallery: bool,
    /// Body preview retained while its unplaced image list is open.
    pub jtd_gallery_body: Option<Presentation>,
    /// Embedded snapshot and the immediately preceding body or image-list view.
    pub jtd_thumbnail: bool,
    pub jtd_thumbnail_previous: Option<(Presentation, bool, Option<Presentation>)>,
    /// Invalidates image-list work when the document or open request changes.
    pub(crate) jtd_gallery_generation: u64,
    /// Source path to protect after converting a JTD to an editable document.
    #[cfg(not(target_family = "wasm"))]
    pub foreign_source_path: Option<std::path::PathBuf>,
    /// Original folder remembered for unwritable imported formats (`AskSaveAs`: K0173 R4/R6).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) origin_folder: Option<std::path::PathBuf>,
    /// Opened via an XML view definition (#293, not a statute XML: K0173 D4).
    pub(crate) xml_view: bool,
    /// The password to modify the file (書き込みパスワード) was given, or set here.
    pub(crate) modify_unlocked: bool,
    /// Whether the tab is currently streaming CSV rows in the background.
    pub(crate) is_csv_streaming: bool,
    /// A chart's workbook (データの編集): the ranges its series take their data from, framed on the sheet.
    pub chart_ranges: Option<Vec<ibis_formats::SeriesRefs>>,

    // ---- 3. Save, file watch, autorecover, signature, repair & copy state ----
    /// The watching of the file on disk for changes by other apps (`shell/file_watch.rs`).
    pub watch: crate::file_watch::ExternalWatch,
    /// Whether this document was opened from an AutoRecover snapshot (XLSX-FILE-015).
    pub is_recovered: bool,
    /// Path of the autorecover backup file associated with this open document (if any).
    pub active_autorecover_file: Option<std::path::PathBuf>,
    /// 自動回復 is off for this file.
    pub autorecover_off: bool,
    /// When (ms) its last snapshot was written (or the timer started).
    pub last_autorecover_ms: u64,
    /// The file's digital signatures (`shell/signature.rs`).
    pub signature: crate::signature::SignatureState,
    /// The question of what the file written does not keep (`after_save_loss_confirmed`) was answered with 続ける.
    pub(crate) save_loss_acknowledged: bool,
    /// K0284: what a Marp deck's Markdown does not keep of its edits, when saving it so was chosen anyway (同じ一覧なら 2 度目は聞かない: the user, 12-18).
    pub(crate) marp_loss_acknowledged: Option<Vec<ibis_formats::marp::loss::Loss>>,
    /// K0284: the name the next 名前を付けて保存 suggests instead of the file's own (the deck's `<stem>.pptx`).
    pub(crate) save_as_suggested: Option<SharedString>,
    /// K0284: the host's automatic save of a Marp deck was held back for what its Markdown would lose: the information bar says so (once, until a save).
    pub(crate) marp_auto_save_held: bool,
    /// The open file was read from an old binary format (.xls, .ppt, .doc) and not yet saved in a current one.
    pub opened_from_legacy: bool,
    /// Whether this document was opened after repairing corruption (XLSX-FILE-020).
    pub is_repaired: bool,
    /// Summary text of repairs applied (XLSX-FILE-020).
    pub repair_summary: Option<String>,
    /// Detailed report of repairs applied (XLSX-FILE-020).
    pub repair_report: Option<ibis_formats::repair::RepairReport>,
    /// The shapes of the last copy in this document with the native bytes that went to the clipboard (K0132 T33).
    pub(crate) own_copy: Option<(Vec<u8>, Vec<ibis_doc_model::Shape>)>,

    // ---- 4. Web host binding & per-document host state (K0213) ----
    /// The host that embeds the editor and keeps this document (`shell/host_editor.rs`).
    pub host: crate::host_editor::EditorHost,

    // ---- 5. Document-specific display, notifications & document panels/dialogs ----
    /// Progress or error of the last file operation, for the status bar.
    pub status: Option<SharedString>,
    /// What a save left out, to say once the save is done (an old .xls leaves things out).
    pub save_note: Option<SharedString>,
    pub panel_message: Option<SharedString>,
    /// A comment's delete waiting for the answer (`shell/comments.rs`).
    pub comment_delete: Option<crate::comments::PendingDelete>,
    /// 表示 > 印刷の色で表示 (CMYK soft proof).
    pub(crate) soft_proof: bool,
    /// The file's CMYK mode as it was when a print panel was opened (`shell/print_common.rs`).
    pub(crate) print_cmyk_origin: Option<ibis_doc_model::CmykMode>,
    /// The information bar about the CMYK profile (`shell/cmyk_profile.rs`), while it is showing.
    pub cmyk_notice: Option<crate::cmyk_profile::CmykNotice>,
    /// The bar that enables this workbook's macros, from a refused run on until they are enabled (another bar may stand in its place). For the scenarios (K0129 T40): any
    /// information bar, shown whatever the file is, so that every kind of bar can be looked at.
    pub infobar_forced: Option<crate::infobar::InfoBarKind>,
    /// フォントの置換 (`shell/replace_fonts.rs`).
    pub replace_fonts: Option<crate::replace_fonts::ReplaceFontsState>,
    /// ファイル名を変更 (`shell/rename_file.rs`).
    pub rename_file: Option<crate::rename_file::RenameFileState>,
    /// 校閲 > 医療画像（DICOM）の匿名化と挿入… (`shell/dicom_dialog.rs`).
    pub dicom_dialog: Option<crate::dicom_dialog::DicomDialogState>,
    /// パスワード (`shell/password_window.rs`).
    #[cfg(not(target_family = "wasm"))]
    pub password_dialog: Option<crate::password_window::PasswordState>,
    /// 自動回復 panels while shown for this document.
    pub autorecover_settings: Option<crate::autorecover::AutoRecoverSettingsPanel>,
    pub recover_unsaved: Option<crate::autorecover::RecoverUnsavedPanel>,
    /// Whether the save confirmation dialog is open for this document.
    pub save_confirm_dialog_open: bool,
    /// Whether the save confirmation was asked by closing the window rather than ファイル > 閉じる.
    pub close_window_after_confirm: bool,
}

impl TabDocument {
    /// Construct a new [`TabDocument`] with a freshly allocated immutable `document_id`.
    pub fn new(presentation: Presentation, resources: Resources, format: Box<dyn FormatState>, current_slide: SlideId) -> Self {
        Self::new_with_id(allocate_document_id(), presentation, resources, format, current_slide)
    }

    /// Construct a [`TabDocument`] with an explicit immutable `document_id` (used by `BaseEditor::new`
    /// in Stage 0 so the initial single tab preserves the existing `w<entity_id>` handle compatibility).
    pub fn new_with_id(document_id: u64, presentation: Presentation, resources: Resources, format: Box<dyn FormatState>, current_slide: SlideId) -> Self {
        Self {
            document_id,
            document: Document::new(presentation),
            document_memory: Default::default(),
            current_slide,
            selection: None,
            tool: Tool::Select,
            shape_edit: Default::default(),
            drag: None,
            crop_mode: None,
            editing: None,
            workspace_scroll: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            zoom: None,
            resources,
            prepared: None,
            #[cfg(target_family = "wasm")]
            html_rasters: Default::default(),
            picture_watch: None,
            last_drawn_slide: None,
            slide_hold: None,
            slide_hold_serial: 0,
            last_slide_scale: std::cell::Cell::new(PX_PER_INCH_AT_100 / 914_400.0),
            rows_drain: None,
            book_rest: None,
            broken_sheets: Vec::new(),
            format,
            outline_open: false,
            gridlines_open: false,
            markdown_split: None,
            raw_markdown_serial: None,
            arrow_group: None,
            link_text_positions: Default::default(),
            file_name: None,
            has_document: false,
            placeholder: false,
            closed: 0,
            #[cfg(target_family = "wasm")]
            web_open_generation: 0,
            loading: false,
            saving: None,
            progress: ibis_formats::progress::Progress::new(),
            source: None,
            #[cfg(not(target_family = "wasm"))]
            path: None,
            file_id: allocate_file_id(),
            window_number: None,
            #[cfg(not(target_family = "wasm"))]
            protection_password: None,
            #[cfg(target_arch = "wasm32")]
            read_only: crate::embed::is_view_only(),
            #[cfg(not(target_arch = "wasm32"))]
            read_only: false,
            file_read_only: false,
            read_only_bar: false,
            update_log: false,
            foreign_original: None,
            foreign_format: Default::default(),
            jtd_gallery: false,
            jtd_gallery_body: None,
            jtd_thumbnail: false,
            jtd_thumbnail_previous: None,
            jtd_gallery_generation: 0,
            #[cfg(not(target_family = "wasm"))]
            foreign_source_path: None,
            #[cfg(not(target_family = "wasm"))]
            origin_folder: None,
            xml_view: false,
            modify_unlocked: false,
            is_csv_streaming: false,
            chart_ranges: None,
            watch: Default::default(),
            is_recovered: false,
            active_autorecover_file: None,
            autorecover_off: false,
            last_autorecover_ms: 0,
            signature: Default::default(),
            save_loss_acknowledged: false,
            marp_loss_acknowledged: None,
            save_as_suggested: None,
            marp_auto_save_held: false,
            opened_from_legacy: false,
            is_repaired: false,
            repair_summary: None,
            repair_report: None,
            own_copy: None,
            host: Default::default(),
            status: None,
            save_note: None,
            panel_message: None,
            comment_delete: None,
            soft_proof: true,
            print_cmyk_origin: None,
            cmyk_notice: None,
            infobar_forced: None,
            replace_fonts: None,
            rename_file: None,
            dicom_dialog: None,
            #[cfg(not(target_family = "wasm"))]
            password_dialog: None,
            autorecover_settings: None,
            recover_unsaved: None,
            save_confirm_dialog_open: false,
            close_window_after_confirm: false,
        }
    }

    /// Construct a new blank [`TabDocument`] for `kind` with a freshly allocated immutable `document_id`
    /// (shared constructor for Stage 1 multi-tab creation and Stage 0 tests).
    pub fn new_for_kind(
        kind: ibis_formats::Kind,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<crate::editor::BaseEditor>,
    ) -> Result<Self, String> {
        let opened = crate::file_actions::new_opened(kind)?;
        let pres = opened.presentation;
        let slide = pres.slides[0].id;
        let resources = Resources::new(&pres, cx);
        let format = crate::format::state_for_model(&pres, window, cx);
        let mut tab = Self::new(pres, resources, format, slide);
        tab.has_document = true;
        Ok(tab)
    }

    /// Whether CMYK soft-proof display is active on this tab.
    pub fn soft_proof(&self) -> bool {
        self.soft_proof
    }

    /// Set CMYK soft-proof display on this tab.
    pub fn set_soft_proof(&mut self, enabled: bool) {
        self.soft_proof = enabled;
    }

    /// MCP / AI tool document handle (`w<n>`).
    pub fn document_id_string(&self) -> String {
        format_document_id(self.document_id)
    }

    /// The document's presentation model.
    pub fn presentation(&self) -> &Presentation {
        self.document.presentation()
    }

    /// Whether this tab has unsaved edits.
    pub fn is_dirty(&self) -> bool {
        self.document.is_dirty()
            || self.markdown_split.as_ref().is_some_and(|ms| ms.current_text != ms.clean_text)
    }

    /// Construct a new empty [`TabDocument`] placeholder (used before `load`/`open_path` fills it).
    pub fn new_empty(
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<crate::editor::BaseEditor>,
    ) -> Self {
        let pres = Presentation::new();
        let slide = pres.slides[0].id;
        let resources = Resources::new(&pres, cx);
        let format = crate::format::state_for_model(&pres, window, cx);
        Self::new(pres, resources, format, slide)
    }

    /// Display label for this tab in the tab bar and Window menu.
    pub fn display_label(&self) -> SharedString {
        let base = self
            .file_name
            .clone()
            .unwrap_or_else(|| crate::i18n::text(crate::format::info(self.format.kind()).untitled_key));
        match self.window_number {
            Some(n) => SharedString::from(format!("{base}:{n}")),
            None => base,
        }
    }

    /// The file path on desktop, or `None` on Web / unsaved new documents.
    pub fn file_path(&self) -> Option<std::path::PathBuf> {
        #[cfg(not(target_family = "wasm"))]
        {
            self.path.clone()
        }
        #[cfg(target_family = "wasm")]
        {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k0214_stage0_document_ids_are_monotonic_and_roundtrip() {
        let a = allocate_document_id();
        let b = allocate_document_id();
        let c = allocate_document_id();
        assert!(a >= 1);
        assert!(b > a);
        assert!(c > b);

        let handle = format_document_id(b);
        assert_eq!(handle, format!("w{b}"));
        assert_eq!(parse_document_id(&handle), Some(b));
        assert_eq!(parse_document_id("d1"), None);
        assert_eq!(parse_document_id("w"), None);
        assert_eq!(parse_document_id("wabc"), None);
    }
}
