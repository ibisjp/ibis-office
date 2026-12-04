// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The presentation editor window: state, editing operations and layout.
//!
//! Rendering is split by area: `chrome.rs`, `status_bar.rs`, `workspace.rs` and
//! `thumbnails.rs` add `impl BaseEditor` blocks for their part of the window.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderScale, SliderState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::interaction;

use ibis_doc_model::{
    Command, Document, EmuPoint, EmuRect, Presentation, ResizeHandle, Shape, ShapeId, ShapeKind, Sheet,
    Slide, SlideId,
};

use crate::render::shape_view::Resources;
use crate::chrome::SidebarPanel;
use crate::format::{FormatState, state_for_model, with_format};
use crate::actions::{CancelTool, CloseFile, DeleteSelection, NextSlide, Open, PreviousSlide, Redo, Undo};

/// Key context of the editor; see the bindings in `ibis_office_app::init`.
pub const CONTEXT: &str = "BaseEditor";
/// Key context of the workspace with the slide (the editor's focus).
pub const WORKSPACE_CONTEXT: &str = "SlideWorkspace";
/// Key context of the slide list.
pub const LIST_CONTEXT: &str = "SlideList";
/// Key context of the workspace when it shows a worksheet: the arrow keys
/// move the selected cell instead of turning pages.
pub const SHEET_CONTEXT: &str = "SheetWorkspace";
/// Key context of the workspace when it shows a flowing document: the keys
/// scroll through its pages, as in Word.
pub const DOCUMENT_CONTEXT: &str = "DocumentWorkspace";

/// Scrolling of a trackpad that turns one page, in pixels.
const WHEEL_PAGE: f32 = 80.0;
/// In the browser, a pixel scroll that follows this long a pause starts a new
/// scroll and turns a page at once, in milliseconds. See `on_workspace_scroll`.
#[cfg(target_family = "wasm")]
const WHEEL_PAUSE_MS: f64 = 100.0;

/// The lines Windows scrolls for a notch of the wheel (the user's setting,
/// which GPUI multiplies a notch by), at least one.
#[cfg(target_os = "windows")]
fn wheel_scroll_lines() -> f32 {
    const SPI_GETWHEELSCROLLLINES: u32 = 0x0068;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut std::ffi::c_void, win_ini: u32) -> i32;
    }
    let mut lines: u32 = 3;
    // SAFETY: SPI_GETWHEELSCROLLLINES writes one u32 to `value`.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0) } != 0;
    if ok { lines.max(1) as f32 } else { 3.0 }
}

/// How often to look for newly decoded pictures, in milliseconds: a frame.
const PICTURE_POLL_MS: u64 = 16;

/// Space kept around the slide inside the workspace, in pixels.
const WORKSPACE_MARGIN: f32 = 40.0;
/// Space kept around a slide fitted to the workspace, in pixels: room for
/// its shadow and little more, as in PowerPoint.
const FIT_MARGIN: f32 = 8.0;

/// Pixels per inch at 100% zoom: a point is one pixel, as in PowerPoint and Word for Mac (#41; before, a point was 4/3 px on a 96 dpi
/// screen). The slide, a page and a worksheet now share it.
pub const PX_PER_INCH_AT_100: f32 = 72.0;
/// A worksheet's: Excel for Mac draws a point as one pixel at 100%, 0.75 of
/// the size a slide has there (the user's measure: ibisOffice's 70% looked
/// like Excel's 100%).
pub const SHEET_PX_PER_INCH_AT_100: f32 = 72.0;
/// The zoom range of the status bar, 1.0 being 100%.
pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 4.0;
/// Ratio of one − / + step, 2^(1/4): four steps double or halve the zoom.
const ZOOM_STEP: f32 = 1.189_207_1;
/// Ratios between the zooms of the status bar's list: over 100% each is
/// 1.2 times the one under it, under 100% 0.8 times the one over it.
const ZOOM_LIST_UP: f32 = 1.2;
const ZOOM_LIST_DOWN: f32 = 0.8;
/// Zooming with the wheel (the zoom modifier held): a notch of a wheel
/// zooms by this ratio, and a trackpad doubles the zoom every this many pixels.
const WHEEL_ZOOM_STEP: f32 = 1.1;
const WHEEL_ZOOM_DOUBLING: f32 = 150.0;
/// A press that moves less than this is a click, not a drag, in pixels.
pub use crate::shape_gesture::DRAG_THRESHOLD;
/// The smallest side a text box can be resized to, in EMU (0.1 in).
const MIN_SHAPE_SIDE: i64 = 91_440;

/// What a press on the page does (the insert mode): one type and one field (`BaseEditor::tool`) on the three screens (K0142).
pub use crate::shape_state::Tool;

/// A pointer drag in progress. Frames are previewed while dragging (`shape_gesture`, the same on every screen) and
/// committed as one command on release.
#[derive(Clone, Debug)]
pub enum Drag {
    /// Shapes carried, one resized or one turned.
    Shape(crate::shape_gesture::ShapeDrag),
    Create { start: Point<Pixels>, current: Point<Pixels> },
}

/// Text editing in place, with the caret and selection painted over the shape.
pub struct TextEdit {
    pub shape: ShapeId,
    pub edit: crate::text_edit::TextEditing,
    pub positions: crate::render::rich_text::TextPositions,
    pub(crate) goal_x: Option<(usize, f32)>,
    pub(crate) pending_click: Option<Point<Pixels>>,
    pub(crate) drag_anchor: Option<usize>,
}

/// Mapping between slide EMU and window pixels for the current layout.
#[derive(Clone, Copy, Debug)]
pub struct SlideLayout {
    /// Top-left of the slide, in window coordinates.
    pub origin: Point<Pixels>,
    /// Pixels per EMU.
    pub scale: f32,
    /// The span (left, right) of the EMU x that the page is shown turned over in (K0129 T59: a sheet that runs right to left): a pointer is turned back into the page's own x by `to_emu`.
    pub mirror: Option<(i64, i64)>,
}

/// The handle of a frame that is shown turned over (K0129 T59) as it is on the page's own frame: the one on the left is on the right.
pub fn handle_turned_over(handle: ResizeHandle) -> ResizeHandle {
    match handle {
        ResizeHandle::TopLeft => ResizeHandle::TopRight,
        ResizeHandle::TopRight => ResizeHandle::TopLeft,
        ResizeHandle::BottomLeft => ResizeHandle::BottomRight,
        ResizeHandle::BottomRight => ResizeHandle::BottomLeft,
        ResizeHandle::Left => ResizeHandle::Right,
        ResizeHandle::Right => ResizeHandle::Left,
        other => other,
    }
}

impl SlideLayout {
    /// The x of the page, in EMU, that is shown at `x`: the same, or turned back (the turning over is its own inverse).
    pub fn turned_x(&self, x: i64) -> i64 {
        match self.mirror {
            Some((left, right)) => left + ibis_office_base::text_direction::Direction::RightToLeft.x_i64(x - left, right - left),
            None => x,
        }
    }

    /// The zoom this scale shows, 1.0 being 100%.
    pub(crate) fn zoom(&self, px_per_inch_at_100: f32) -> f32 {
        self.scale * ibis_doc_model::EMU_PER_INCH as f32 / px_per_inch_at_100
    }

    pub fn to_px(&self, emu: i64) -> Pixels {
        px(emu as f32 * self.scale)
    }

    pub fn to_emu_len(&self, len: Pixels) -> i64 {
        (f32::from(len) / self.scale).round() as i64
    }

    pub fn to_emu(&self, p: Point<Pixels>) -> EmuPoint {
        EmuPoint::new(self.turned_x(self.to_emu_len(p.x - self.origin.x)), self.to_emu_len(p.y - self.origin.y))
    }
}

/// What the workspace scrolls: the slide with its margin, and at least the
/// workspace itself so a smaller slide stays centred.
#[derive(Clone, Copy, Debug)]
pub struct WorkspaceContent {
    pub size: Size<Pixels>,
    /// Top-left of the slide in the content.
    pub slide_origin: Point<Pixels>,
    /// Pixels per EMU.
    pub scale: f32,
}

/// Word Options > 詳細設定 > 表示: ルーラーの測定単位 (DOCX-VIEW-013).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RulerUnit {
    /// センチメートル (Centimeters, Word 日本語既定値).
    #[default]
    Centimeters,
    /// ミリメートル (Millimeters).
    Millimeters,
    /// インチ (Inches).
    Inches,
    /// ポイント (Points).
    Points,
    /// ピカ (Picas, 1 pica = 12 pt).
    Picas,
}

impl RulerUnit {
    /// 1 単位あたりの EMU 値。
    pub fn emu_per_unit(self) -> f32 {
        match self {
            Self::Centimeters => 360_000.0,
            Self::Millimeters => 36_000.0,
            Self::Inches => 914_400.0,
            Self::Points => 12_700.0,
            Self::Picas => 152_400.0,
        }
    }

    /// 単位の略称（ルーラーのコーナー表示等）。
    pub fn abbreviation(self) -> &'static str {
        match self {
            Self::Centimeters => "cm",
            Self::Millimeters => "mm",
            Self::Inches => "in",
            Self::Points => "pt",
            Self::Picas => "pi",
        }
    }

    /// ルーラーの基本刻み間隔（EMU）。
    pub fn tick_step_emu(self) -> f32 {
        match self {
            Self::Centimeters => 180_000.0, // 0.5 cm
            Self::Millimeters => 36_000.0,  // 1 mm
            Self::Inches => 114_300.0,      // 1/8 in
            Self::Points => 228_600.0,      // 18 pt
            Self::Picas => 76_200.0,        // 0.5 pica
        }
    }

    /// ラベル数値の間隔候補（単位数）。
    pub fn label_candidates(self) -> &'static [i32] {
        match self {
            Self::Centimeters => &[1, 2, 5, 10, 20],
            Self::Millimeters => &[5, 10, 20, 50, 100],
            Self::Inches => &[1, 2, 5, 10],
            Self::Points => &[36, 72, 144, 288, 720],
            Self::Picas => &[1, 2, 5, 10, 20],
        }
    }

    /// 刻みインデックスから、大目盛り（数値表示候補）・中目盛り・表示数値を判定。
    /// 返り値: (is_major, is_medium, unit_label_number)
    pub fn tick_info(self, index: i32) -> (bool, bool, i32) {
        match self {
            Self::Centimeters => {
                let is_major = index % 2 == 0;
                (is_major, false, index.abs() / 2)
            }
            Self::Millimeters => {
                let is_major = index % 10 == 0;
                let is_medium = index % 5 == 0 && !is_major;
                (is_major, is_medium, index.abs())
            }
            Self::Inches => {
                let is_major = index % 8 == 0;
                let is_medium = (index % 4 == 0 || index % 2 == 0) && !is_major;
                (is_major, is_medium, index.abs() / 8)
            }
            Self::Points => {
                let pt = index.abs() * 18;
                let is_major = pt % 72 == 0;
                let is_medium = pt % 36 == 0 && !is_major;
                (is_major, is_medium, pt)
            }
            Self::Picas => {
                let is_major = index % 2 == 0;
                (is_major, false, index.abs() / 2)
            }
        }
    }

    /// 次の測定単位を返す（トグル送り用）。
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Centimeters => Self::Millimeters,
            Self::Millimeters => Self::Inches,
            Self::Inches => Self::Points,
            Self::Points => Self::Picas,
            Self::Picas => Self::Centimeters,
        }
    }
}

// The ruler's unit is one setting for the three screens (each screen's menus call these).
impl BaseEditor {
    /// The colour just picked from a palette: with its theme reference when it was a square of the theme's rows (so a fill or an outline
    /// follows the theme), else `rgb` as it is. The reference is taken: it serves one pick.
    pub fn picked_color(&mut self, rgb: ibis_doc_model::Rgb) -> ibis_doc_model::Color {
        let mut color = ibis_doc_model::Color::opaque(rgb);
        color.theme = self.picked_theme(rgb);
        color
    }

    /// The theme reference of the colour just picked (taken), when it is `rgb`'s.
    pub fn picked_theme(&mut self, rgb: ibis_doc_model::Rgb) -> Option<ibis_doc_model::ThemeRef> {
        self.theme_pick.take().filter(|t| t.resolved_rgb == rgb)
    }

    /// ルーラーの測定単位を取得する (DOCX-VIEW-013).
    pub fn ruler_unit(&self) -> RulerUnit {
        self.ruler_unit
    }

    /// ルーラーの測定単位を設定する (DOCX-VIEW-013).
    pub fn set_ruler_unit(&mut self, unit: RulerUnit, cx: &mut Context<Self>) {
        self.ruler_unit = unit;
        cx.notify();
    }

    /// ルーラーの測定単位を順送りで切り替える (DOCX-VIEW-013).
    pub fn cycle_ruler_unit(&mut self, cx: &mut Context<Self>) {
        self.ruler_unit = self.ruler_unit.next();
        cx.notify();
    }
}

pub struct BaseEditor {
    /// The theme reference of the theme square of a colour palette just picked, for the format that takes the colour to keep (see
    /// `picked_color`). Cleared when another square is picked.
    pub theme_pick: Option<ibis_doc_model::ThemeRef>,
    /// Focus of the workspace; key presses reach the editor through it.
    pub focus_handle: FocusHandle,
    /// Focus of the slide list.
    pub list_focus: FocusHandle,
    pub list_scroll: ScrollHandle,
    /// Trackpad scrolling not yet turned into a page, in pixels.
    wheel: f32,
    /// The menu of the menu bar that is open (shell/menu_bar.rs).
    pub open_menu: Option<crate::menu_bar::OpenMenu>,
    /// Where the pointer was when a menu closed, so that the press that closed it does not open it again.
    pub(crate) menu_dismissed_at: Option<Point<Pixels>>,
    /// A note the menu bar shows for a few seconds (a context menu closed because its target went away).
    pub menu_notice: Option<SharedString>,
    /// The context menus the bar showed at the last frame (so that one that goes away while it is open is noticed).
    pub(crate) bar_contexts: Vec<crate::menu_context::ContextMenu>,
    /// The documents that are open in the app's windows, most recently used first, as of the last frame (the Window
    /// menu's list reads this; the truth is `OpenDocuments`).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) open_documents: Vec<crate::open_documents::OpenDocument>,
    /// Whether this window was the active one at the last frame (a change to active makes it the most recently used).
    #[cfg(not(target_family = "wasm"))]
    window_was_active: bool,
    /// The list of windows (Ctrl+Tab), when it is open.
    #[cfg(not(target_family = "wasm"))]
    pub window_switcher: Option<crate::window_switcher::WindowSwitcher>,
    /// Time of the last pixel scroll, in milliseconds (browser only).
    #[cfg(target_family = "wasm")]
    wheel_at: f64,
    /// Parts of a wheel notch not yet turned into a page (Windows only).
    #[cfg(target_os = "windows")]
    wheel_notches: f32,
    pub document: Document,
    pub document_memory: super::document_memory::DocumentMemoryStore,
    pub current_slide: SlideId,
    pub selection: Option<ShapeId>,
    pub tool: Tool,
    /// The state of editing shapes and their text, the same for every format (`shell/shape_state.rs`).
    pub shape_edit: crate::shape_state::ShapeEditState,
    pub drag: Option<Drag>,
    /// トリミング on the slide (`shell/crop_mode.rs`).
    pub(crate) crop_mode: Option<crate::crop_mode::CropMode>,
    pub editing: Option<TextEdit>,
    /// Bounds of the workspace around the slide, from the last prepaint.
    pub workspace_bounds: Option<Bounds<Pixels>>,
    /// Scrolling of the workspace when the zoomed slide does not fit.
    pub workspace_scroll: ScrollHandle,
    /// Zoom chosen in the status bar, 1.0 being 100%; `None` fits the slide
    /// to the workspace.
    pub zoom: Option<f32>,
    /// The zoom slider of the status bar, in percent.
    pub(crate) zoom_slider: Entity<SliderState>,
    /// Where the status bar was drawn last, in window coordinates: its left
    /// and right edges and the zoom slider's left edge (the sheet tabs'
    /// scrollbar lies between the tabs' left edge and the slider).
    pub status_layout: std::rc::Rc<std::cell::Cell<[f32; 3]>>,
    /// Where the zoom percentage button of the status bar was painted (for the scenarios to press it).
    pub(crate) zoom_controls_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The menu bar's logo (it opens the start window), where it was last drawn.
    pub logo_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Where the title row's Draw button was drawn (the menu hangs from it: `dropdown_list::below_button`).
    /// The keys of the menu bar (Alt, F10): Windows and Linux.
    pub bar_keys: crate::bar_keys::BarKeys,
    pub(crate) draw_button_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub zoom_trigger_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    _zoom_subscription: Subscription,
    /// The status bar's list of zooms is open.
    pub zoom_menu_open: bool,
    /// 「指定」 of the list of zooms: a zoom typed in percent.
    pub(crate) zoom_input: Entity<InputState>,
    _zoom_input_subscription: Subscription,
    /// Whether the zoom dialog is open.
    pub zoom_dialog_open: bool,
    /// The input state inside the zoom dialog.
    pub zoom_dialog_input: Entity<InputState>,
    _zoom_dialog_subscription: Subscription,
    /// EntityId of this BaseEditor, used to identify this window in the Window menu (#111).
    pub entity_id: gpui::EntityId,
    /// Whether the toolbar font size pulldown is open (#120).
    pub font_size_menu_open: bool,
    /// The input state inside the toolbar font size pulldown (#120).
    pub font_size_edit_input:Entity<InputState>,
    pub(crate) font_size_edit_dirty:bool,
    _font_size_edit_subscription:Subscription,
    pub font_size_input: Entity<InputState>,
    _font_size_input_subscription: Subscription,
    /// Scroll handle for the toolbar font size pulldown candidate list (#127, #149).
    pub(crate) font_size_scroll: ScrollHandle,
    /// Currently keyboard-highlighted candidate index in the toolbar font size pulldown (#127).
    pub font_size_selected: Option<usize>,
    /// Whether the user is actively filtering the toolbar font size candidate list (#127, #149).
    pub font_size_filtering: bool,
    /// Search input states for searchable dropdown menus (#98, #103), keyed by button id.
    pub toolbar_search_inputs: std::collections::HashMap<&'static str, Entity<InputState>>,
    /// The hint each search field shows (the text of the language shown when it was set), to set it again when the language changes.
    toolbar_search_hints: std::collections::HashMap<&'static str, String>,
    /// Scroll handles for searchable dropdown menus (#125, #127), keyed by button id.
    pub(crate) toolbar_search_scrolls: std::collections::HashMap<&'static str, ScrollHandle>,
    /// Keyboard-highlighted row index for searchable dropdown menus (#127), keyed by button id.
    pub(crate) toolbar_search_selected: std::collections::HashMap<&'static str, Option<usize>>,
    /// Which searchable dropdown menu is currently open (#98, #103).
    pub toolbar_search_open: Option<&'static str>,
    /// How the searchable list `toolbar_search_open` was asked to be shown by `open_searchable_list` (always a search field, a most rows).
    pub(crate) toolbar_search_spec: Option<(&'static str, crate::chrome::dropdown::ListSpec)>,
    /// Which button (dropdown id, instance index) opened `toolbar_search_open`, when the same dropdown is drawn more than once.
    pub(crate) toolbar_dropdown_instance: Option<(&'static str, usize)>,
    pub toolbar_search_popup_items: Option<(&'static str, Vec<crate::chrome::MenuItem>)>,
    /// Scroll handle for the right-pane sidebar body (#151).
    pub sidebar_scroll: ScrollHandle,
    /// Decoded pictures and fonts for the open presentation.
    pub resources: Resources,
    /// The pictures of charts and SmartArt being drawn for the Web page export (`html_raster.rs`).
    #[cfg(target_family = "wasm")]
    pub(crate) html_rasters: crate::html_raster::HtmlRasters,
    /// Redraws the editor as pictures decode (`watch_pictures`).
    pub(crate) picture_watch: Option<Task<()>>,
    /// Name of the open file; `None` for a new presentation.
    pub file_name: Option<SharedString>,
    /// Progress or error of the last file operation, for the status bar.
    pub status: Option<SharedString>,
    /// What a save left out, to say once the save is done (an old .xls leaves things out).
    pub save_note: Option<SharedString>,
    /// A chart's workbook (データの編集): the ranges its series take their
    /// data from, framed on the sheet.
    pub chart_ranges: Option<Vec<ibis_formats::SeriesRefs>>,
    /// The workbook's grid only (no title row, menus, toolbar, side pane or status bar): a workbook editor
    /// embedded in a panel of another editor (the chart's データの編集 in the presentation's pane).
    pub grid_only: bool,
    /// フォントの置換 (the panel shared by the document, spreadsheet and presentation screens: `shell/replace_fonts.rs`).
    pub replace_fonts: Option<crate::replace_fonts::ReplaceFontsState>,
    /// ファイル名を変更 (the dialog of the menu at the file name in the title row: `shell/rename_file.rs`).
    pub rename_file: Option<crate::rename_file::RenameFileState>,
    /// The AIアシスタント panel while it is open in the right pane (#229).
    pub ai_panel: Option<crate::ai::panel::AiPanelState>,
    /// The AIアシスタント conversation (kept while the app runs, also with the panel closed).
    pub ai_chat: crate::ai::chat_ui::AiChat,
    /// 校閲 > 医療画像（DICOM）の匿名化と挿入… (the dialog that blacks out parts of the image: `shell/dicom_dialog.rs`).
    pub dicom_dialog: Option<crate::dicom_dialog::DicomDialogState>,
    /// The host that embeds the editor and keeps the file (`shell/host_editor.rs`): the file the document is tied to, read-only by the host.
    pub host: crate::host_editor::EditorHost,
    /// パスワード (the dialog that asks for or sets a password: `shell/password_window.rs`).
    #[cfg(not(target_family = "wasm"))]
    pub password_dialog: Option<crate::password_window::PasswordState>,
    /// ツール > 設定 (the modal dialog of the app's settings: `shell/settings_dialog.rs`).
    pub settings: Option<crate::settings_dialog::SettingsDialog>,
    /// Recently opened files, most recent first, for ファイル > 履歴.
    #[cfg(not(target_family = "wasm"))]
    pub recent_files: Vec<std::path::PathBuf>,
    /// The password the open file is protected with (パスワードを使用して暗号化):
    /// what is saved is protected again with it.
    #[cfg(not(target_family = "wasm"))]
    pub protection_password: Option<String>,
    /// The colours picked lately from a palette, the last first (for the palette's row of them).
    pub recent_colors: Vec<ibis_doc_model::Rgb>,
    /// The colour last picked from each toolbar palette button (by its id), for the split button's left half.
    pub(crate) last_colors: std::collections::HashMap<&'static str, ibis_doc_model::Rgb>,
    /// The menu item last chosen from each split button of the toolbar (not a colour), by the button's id: what its
    /// left half does at once (`ToolButton::last_used`).
    pub(crate) last_choices: std::collections::HashMap<&'static str, String>,
    /// Scrolling of the recent files list of the start view.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) recent_scroll: ScrollHandle,
    /// The narrow start view's (K0133 item 1): whether 協力のお願い is open, the animation of its height (started at, from), the height its text has whole and the height it shows now.
    /// The row of 新規作成 that scrolls sideways, and the whole view that scrolls up and down.
    pub start_new_scroll: ScrollHandle,
    /// Where the title row's middle part begins and where its buttons right of it begin, as this window last drew them (K0133 item 18: the room the file name has).
    pub title_name_geometry: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    /// Where the open list of a dropdown was drawn last in this window (K0133 item 8: a touch outside it only closes it).
    pub dropdown_surface: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Whether each file of the recent list exists, checked once on a background thread (a network share
    /// may be slow), not at every paint; a path with no entry yet is drawn as existing. Cleared when the
    /// start view shows again (`close_file`).
    #[cfg(not(target_family = "wasm"))]
    pub recent_exists: std::collections::HashMap<std::path::PathBuf, bool>,
    /// The check of `recent_exists` is running.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) recent_checking: std::cell::Cell<bool>,
    /// A file is open; until one is, the window shows the start view.
    pub has_document: bool,
    /// How many times a file was closed (`close_file`): a file still being
    /// read when the count changes is not opened.
    pub(crate) closed: u32,
    #[cfg(target_family = "wasm")]
    web_open_generation: u64,
    /// An empty document stands in for the file being read (`begin_loading`).
    pub loading: bool,
    /// What only the open document's format has (see `shell/format.rs`).
    pub format: Box<dyn FormatState>,
    /// What each format keeps for this window over the files loaded into it (`FormatEditor::new_prefs`): one of every
    /// format, never looked into here.
    pub(crate) format_prefs: Vec<Box<dyn std::any::Any>>,
    /// The sidebar is asked for (the title row's toggle, a panel opened). Whether it is on screen is `right_pane`.
    pub sidebar_open: bool,
    /// Whether the right pane was on screen at the last draw: when it goes (closed by whatever way), the keys go back to the document if the pane's field had them (#310).
    sidebar_was_open: bool,
    /// The last text typed into the find panel (kept after the panel closes: ⌘G / Shift+⌘G find with it).
    pub last_find_query: String,
    pub(crate) sidebar_layout: std::rc::Rc<std::cell::Cell<super::chrome::panel::PanelMeasurements>>,
    /// The row drag and drop of the scrolling tables on screen (Escape gives it up).
    pub active_row_dnd: Option<super::chrome::row_dnd::RowDnd>,
    pub link_hover: bool,
    pub link_text_positions: std::cell::RefCell<std::collections::HashMap<(ibis_doc_model::ShapeId,Option<(usize,usize)>),crate::render::rich_text::TextPositions>>,
    pub link_popup: Option<super::links::LinkPopup>,
    pub theme_colors_ui: super::theme_colors::ThemeColorsUi,
    pub dialog: super::dialog::DialogState,
    _dialog_keystrokes: Subscription,
    pub ruler_settings_open: bool,
    /// The touch gesture that can still be taken back, from the first finger down (`shell/gesture.rs`, #209).
    pub(crate) gesture: Option<crate::gesture::GestureTransaction>,
    pub ruler_settings_ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
    /// Whether the right pane is on screen and whether its toggle can show it, as `render_sidebar` found them this
    /// frame (it runs before the title row and the menus): the one place their buttons read, so a button never says
    /// "shown" for a pane that is not there.
    pub right_pane: crate::chrome::RightPane,
    /// The right pane's width (every panel's), changed by dragging its left edge.
    pub sidebar_width: f32,
    /// The pointer's x and the pane's width when the drag of its left edge began.
    pub(crate) sidebar_drag: Option<(f32, f32)>,
    /// 記号と特殊文字 (挿入 > 特殊文字…), while open in the sidebar.
    pub symbol: Option<crate::symbols::SymbolState>,
    /// A document's outline (概要) is shown.
    pub outline_open: bool,
    /// A document's ruler measurement unit (ルーラーの測定単位, DOCX-VIEW-013).
    pub ruler_unit: RulerUnit,
    /// A document's gridlines (グリッド線) are shown.
    pub gridlines_open: bool,
    /// The title row and the menu bar are hidden (the toolbar's ^).
    pub chrome_compact: bool,
    /// Where the toolbar's bar was drawn last (for the scenarios: its left edge is clear of the Mac window's buttons).
    pub toolbar_bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    /// The width the slide show's pill was drawn with (0 until drawn), for deciding when it turns round (`narrow_layout::slideshow_is_round`).
    pub slideshow_pill_width: std::rc::Rc<std::cell::Cell<f32>>,
    /// The width of the screen's body (the window less the right pane) as this frame lays it out, for the slide list's fit (`narrow_layout::slide_list_fits`).
    pub body_width: f32,
    /// A finger has touched this window (K0061): with the system's own touch screens (iOS, Android) it is always so. A narrow window
    /// of a touch device scrolls the menu bar and the toolbar sideways instead of folding them (`shell/narrow_layout.rs`).
    pub touch_seen: bool,
    /// A mouse has been used in this window since a finger (K0113): with `touch_seen`, what the use of the window says (`ibis_office_base::touch_mode::Evidence`).
    pub mouse_seen: bool,
    /// When a finger last touched this window (a touch screen's mouse events that follow it are not a mouse's).
    pub last_touch_at: Option<crate::clock::Instant>,
    /// When the arrow key last moved the selected shapes and how long the history was then (`shape_nudge`: presses a moment apart are one step of undo).
    pub arrow_group: Option<(crate::clock::Instant, usize)>,
    /// The colours (0xRRGGBB, above and below) of the bands this window drew last (`apply_edge_colors`): the window's root paints them over its safe-area margins (K0102). The window's own
    /// (it was a `thread_local` shared by every window).
    pub(crate) edge_colors: std::cell::Cell<(u32, u32)>,
    /// A finger is on this window now (from `TouchPhase::Started` to `Ended` or `Cancelled`): the mouse events of that finger (every system's single finger also sends the
    /// mouse's press, moves and release: Windows promotes it, the browser and the phones' layers send them) are not a mouse's.
    pub touch_down: bool,
    /// The sideways scroll of the menu bar and of the toolbar in a narrow window of a touch device (K0061).
    pub menu_bar_scroll: ScrollHandle,
    pub toolbar_scroll: ScrollHandle,
    /// How far the body is stretched past an end of its scroll now, as `ScrollBounce` shows it (x, y; pixels): written as the window is laid out,
    /// read by the scenarios and the status (K0065).
    pub overscroll_x: std::rc::Rc<std::cell::Cell<f32>>,
    pub overscroll_y: std::rc::Rc<std::cell::Cell<f32>>,
    /// What the touch drags are doing now: a finger given to the page as the mouse (K0065, `touch_scroll.rs`).
    pub touch_scroll: crate::touch_scroll::TouchScroll,
    /// The soft keyboard now (K0064, `keyboard_toolbar.rs`): the window is shortened by its height and the toolbar is put over it. A
    /// device's is read from the platform as the window is laid out; the scenarios put one.
    pub soft_keyboard: crate::keyboard_toolbar::SoftKeyboard,
    /// K0091: the ⌄ of the keyboard's toolbar closed the soft keyboard: the window takes no text input (`accepts_text_now`) until the user taps a place on the page
    /// (`on_touch_session`) or another file is loaded. The caret, the selection and what is being edited are kept.
    pub keyboard_closed: bool,
    /// K0140: the text the app took in when it ended the input method's composition itself (the focus went to another place: `end_ime_session`), kept for the input method's own commit of the same text
    /// that may follow (the Windows input method commits a click's composition too): `ime_replace_text` ignores that one commit. Ended by a key press, a new composition or the commit.
    pub(crate) ime_entered: Option<String>,
    /// What the soft keyboard's scrolling last saw (`keyboard_scroll.rs`): the keyboard's height and where what is typed into is on the content, and how many more frames to look.
    pub(crate) kb_scroll: crate::keyboard_scroll::KeyboardScroll,
    /// The places the splitters (the lines a finger can take hold of, K0084) were drawn at: kept again with each render (`splitter_mark`).
    pub(crate) splitter_lines: std::rc::Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    /// The sideways scroll of the keyboard toolbar's buttons (K0064).
    pub keyboard_toolbar_scroll: ScrollHandle,
    /// Where the open file came from, for saving it (`shell/save.rs`);
    /// `None` for a new document or one that cannot be saved.
    pub source: Option<std::sync::Arc<ibis_formats::Source>>,
    /// The file's path, for ⌘S (none in the browser, or for a new document).
    #[cfg(not(target_family = "wasm"))]
    pub path: Option<std::path::PathBuf>,
    /// A unique identifier of the file read into the window, shared by the windows that show the same file
    /// (`FormatInfo::several_windows`). 0: none.
    pub file_id: u64,
    /// Sequence number when multiple windows view the same file (e.g. 1 for Book1:1 / Doc:1, 2 for Book1:2 / Doc:2).
    pub(crate) window_number: Option<usize>,
    /// Whether the save confirmation dialog is open (shown when closing the last window with unsaved edits).
    pub save_confirm_dialog_open: bool,
    /// The open message box's buttons and the one the keyboard is on (shell/message_box.rs).
    pub(crate) msgbox: crate::message_box::MessageBoxKeys,
    pub panel_message: Option<SharedString>,
    /// A message box with OK only (title, message), over the dimmed window: an error the user must see, such as a save
    /// dialog that could not open (shell/dialog.rs `show_alert`).
    pub alert: Option<(SharedString, SharedString)>,
    /// A question with OK and キャンセル (title, message, what OK does), over the window (shell/dialog.rs `ask`).
    pub ask: Option<crate::dialog::PendingAsk>,
    /// The About dialog inside the window, while it is open (shell/about.rs `render_modal`, on every platform).
    pub(crate) about_open: bool,
    /// A comment's delete waiting for the answer (shell/comments.rs).
    pub comment_delete: Option<crate::comments::PendingDelete>,
    /// 表示 > 印刷の色で表示: the screen shows the colours as the press prints them (a file with the CMYK mode on; on by default).
    pub(crate) soft_proof: bool,
    /// The file's CMYK mode as it was when a print panel was opened: Cancel (and the window's close) put it back, 設定を保存 and
    /// 印刷 keep what was set (`shell/print_common.rs`).
    pub(crate) print_cmyk_origin: Option<ibis_doc_model::CmykMode>,
    /// The information bar about the CMYK profile (shell/cmyk_profile.rs), while it is showing.
    pub cmyk_notice: Option<crate::cmyk_profile::CmykNotice>,
    /// The file's digital signatures: whether it has any and whether the user was told saving invalidates them (shell/signature.rs).
    pub signature: crate::signature::SignatureState,
    /// The question of what the file written does not keep (`after_save_loss_confirmed`) was answered with 続ける for this document.
    pub(crate) save_loss_acknowledged: bool,
    /// For the scenarios (K0129 T40): the information bar shown whatever the file is, so that every kind of bar can be looked at. `None` in the app.
    pub infobar_forced: Option<crate::infobar::InfoBarKind>,
    /// Whether the save confirmation was asked by closing the window (its close button, or quitting the app) rather
    /// than by ファイル > 閉じる: once answered, the window goes instead of showing the start view (GitHub issue #27).
    pub close_window_after_confirm: bool,
    /// Whether the confirmation dialog asking to specify the Office executable path is open (#26).
    pub office_path_confirm_dialog_open: bool,
    /// The watching of the file on disk for changes by other apps, and the question it asks (shell/file_watch.rs).
    pub watch: crate::file_watch::ExternalWatch,
    /// Whether side-by-side comparison mode (並べて比較 / XLSX-VIEW-013) is active.
    pub side_by_side: bool,
    /// Whether synchronous scrolling (同期スクロール / XLSX-VIEW-014) is active.
    pub sync_scrolling: bool,
    /// Paired window and editor entity for side-by-side mode.
    pub(crate) side_by_side_peer: Option<(AnyWindowHandle, Entity<BaseEditor>)>,
    /// Guard against recursive scroll syncing between paired windows.
    pub(crate) is_syncing_scroll: std::cell::Cell<bool>,
    /// Last scroll offset synced with peer window.
    pub(crate) last_synced_scroll: std::cell::Cell<Point<Pixels>>,
    /// Whether this document was opened from an AutoRecover snapshot (XLSX-FILE-015).
    pub is_recovered: bool,
    /// Path of the autorecover backup file associated with this open document (if any).
    pub active_autorecover_file: Option<std::path::PathBuf>,
    /// 自動回復's panels (the settings, the recovery list), while one is the one shown.
    pub autorecover_settings: Option<crate::autorecover::AutoRecoverSettingsPanel>,
    pub recover_unsaved: Option<crate::autorecover::RecoverUnsavedPanel>,
    /// 自動回復 is off for this file.
    pub autorecover_off: bool,
    /// When (ms) its last snapshot was written (or the timer started).
    pub last_autorecover_ms: u64,
    pub(crate) autorecover_timer_started: bool,
    /// Whether this document was opened after repairing corruption (XLSX-FILE-020).
    pub is_repaired: bool,
    /// Summary text of repairs applied (XLSX-FILE-020).
    pub repair_summary: Option<String>,
    /// Detailed report of repairs applied (XLSX-FILE-020).
    pub repair_report: Option<ibis_formats::repair::RepairReport>,
    /// The open file was read from an old binary format (.xls, .ppt, .doc) and not yet saved in a current one: the compatibility bar is shown.
    pub opened_from_legacy: bool,
    /// Whether this document is opened in read-only / viewing mode (--read-only or ?view=1).
    pub read_only: bool,
    /// The file the window opened has the read-only attribute (or no write permission): the window can still be edited and saved elsewhere, as Word does; what cannot be edited shows no editing
    /// marks (#331, `is_view_only_window`).
    pub file_read_only: bool,
    /// The window shows the update log (`updater.log`: ヘルプ > 更新のログを表示): a copy of its text, read only, with no file (K0125). The menu again reads it again into this window.
    pub update_log: bool,
    /// The window has been rendered at least once (the セットアップ dialog of the startup check does not open before the first frame).
    pub rendered_once: bool,
    /// Original JTD bytes: presence makes this document permanently read-only.
    pub jtd_original: Option<std::sync::Arc<[u8]>>,
    /// An auxiliary preview, not a reconstruction of the source document.
    pub jtd_gallery: bool,
    /// Body preview retained while its unplaced image list is open.
    pub jtd_gallery_body: Option<Presentation>,
    /// Embedded snapshot and the immediately preceding body or image-list view.
    pub jtd_thumbnail: bool,
    pub jtd_thumbnail_previous: Option<(Presentation, bool, Option<Presentation>)>,
    /// Invalidates image-list work when the document or open request changes.
    jtd_gallery_generation: u64,
    /// Source path to protect after converting a JTD to an editable document.
    #[cfg(not(target_family = "wasm"))]
    pub jtd_source_path: Option<std::path::PathBuf>,
    /// The password to modify the file (書き込みパスワード) was given, or set here; until then a file that has one is read-only.
    pub(crate) modify_unlocked: bool,
    /// Whether the menu bar is shown (false by default when ?view=1 unless ?menuBar=1).
    pub show_menu_bar: bool,
    /// Whether the toolbar is shown (false by default when ?view=1 unless ?toolBar=1).
    pub show_toolbar: bool,
    /// Whether the editor is currently streaming CSV rows in the background.
    pub(crate) is_csv_streaming: bool,
}

static NEXT_FILE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl BaseEditor {
    pub fn new(mut presentation: Presentation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::menu_bar::install_item_row_height();
        crate::app::track_start_window(cx.entity_id(),Some(window.window_handle()),true,cx);
        // When the window's editor is released, the formats let go of what they kept of its document (`document_release`).
        cx.on_release(|this, _| crate::document_release::released(this.presentation())).detach();
        let owner = window.window_handle();
        let editor = cx.weak_entity();
        let dialog_keystrokes = cx.intercept_keystrokes(move |event, window, app| {
            if window.window_handle() == owner {
                editor.update(app, |this, cx| {
                    // K0140: a key press (whichever place has the focus) ends the memory of what `end_ime_session` entered: the input method's late commit comes without one.
                    this.ime_entered = None;
                    // A key pressed with Alt held makes a combination, whoever takes the key (the app's own shortcuts, Ctrl+Alt+letter, take it before the bar's
                    // handler sees it): letting go of Alt is then not "Alt alone", which puts the focus on the bar (K0070, F1 of the Windows check).
                    if event.keystroke.modifiers.alt {
                        this.bar_keys.alt_combo = true;
                    }
                    // Every message box by the keyboard (K0012, shell/message_box.rs): Tab and Shift+Tab move the ring over its
                    // buttons, Enter and Space press the ringed one, Esc presses the cancel.
                    if matches!(this.interaction_layer(), crate::dialog::InteractionLayer::External | crate::dialog::InteractionLayer::Save | crate::dialog::InteractionLayer::FileChanged
                        | crate::dialog::InteractionLayer::CommentDelete | crate::dialog::InteractionLayer::Alert | crate::dialog::InteractionLayer::Ask | crate::dialog::InteractionLayer::Message)
                        && !event.keystroke.modifiers.platform && !event.keystroke.modifiers.control && !event.keystroke.modifiers.alt {
                        use crate::message_box::KeyResult;
                        match this.msgbox.key(event.keystroke.key.as_str(), event.keystroke.modifiers.shift) {
                            KeyResult::Ignored => {}
                            KeyResult::Moved => { cx.notify(); cx.stop_propagation(); return; }
                            KeyResult::Nothing => { cx.stop_propagation(); return; }
                            KeyResult::Press(handler) => {
                                window.defer(cx, move |w, cx| handler(&ClickEvent::default(), w, cx));
                                cx.stop_propagation(); return;
                            }
                        }
                    }
                    if this.interaction_layer().is_confirmation() { return; }
                    // The menu bar has the focus (F10): its arrows, Enter and Esc come before the actions bound to them.
                    if this.bar_keys.focus.is_some() && this.bar_key_down(&event.keystroke, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    // Reorder capture outlives a format's focus/action context. Cancel it before
                    // DOCX's CancelFormatBrush or a focused input can consume Escape.
                    if event.keystroke.key == "escape" && this.cancel_table_reorder(window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if event.keystroke.key=="escape" && this.dismiss_toolbar_dropdown(window,cx) {cx.stop_propagation();return;}
                    if this.crop_mode_key(&event.keystroke, cx) { with_format!(this, crop_fields_synced(this, window, cx)); cx.stop_propagation(); return; }
                    if with_format!(this, format_key(this, &event.keystroke, window, cx)) { cx.stop_propagation(); return; }
                    if with_format!(this, range_pick_key(this, &event.keystroke, window, cx)) { return; }
                    if event.keystroke.key=="escape" && matches!(this.dialog.key,Some("sort_level_editor"|"conditional_rule_editor")) && this.toolbar_search_open.is_none(){this.close_dialog(window,cx);cx.stop_propagation();return;}
                    if let Some(id)=this.toolbar_search_open.filter(|id|this.toolbar_search_inputs.get(id).is_some_and(|input|input.read(cx).focus_handle(cx).is_focused(window))) {
                        if this.toolbar_dropdown_keystroke(id,&event.keystroke,window,cx) {cx.stop_propagation();return;}
                    }
                    this.modal_viewport_keystroke(&event.keystroke, window, cx);
                }).ok();
            }
        });
        // NOW, TODAY and a date typed without its year read the local time.
        ibis_calc::eval::convert::set_clock(crate::clock::calc_clock);
        let resources = Resources::new(&presentation, cx);
        for (_, driver) in crate::format::drivers() {
            driver.prepare_model(&mut presentation, &resources, &window.text_system().clone(), None, false);
        }
        let current_slide = presentation.slides[0].id;
        // Logarithmic, so equal distances on the slider are equal zoom ratios.
        let zoom_slider = cx.new(|_| {
            SliderState::new()
                .min(MIN_ZOOM * 100.0)
                .max(MAX_ZOOM * 100.0)
                .scale(SliderScale::Logarithmic)
                .default_value(100.0)
        });
        let zoom_subscription = cx.subscribe_in(&zoom_slider, window, |this, _, event: &SliderEvent, window, cx| {
            if let SliderEvent::Change(value) = event {
                this.set_zoom(Some(value.end() / 100.0), window, cx);
            }
        });
        let format = state_for_model(&presentation, window, cx);
        let zoom_input = cx.new(|cx| InputState::new(window, cx));
        let zoom_input_subscription = cx.subscribe_in(&zoom_input, window, |this, input, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                // A number that cannot be read leaves the zoom as it is.
                if let Some(percent) = parse_percent(&input.read(cx).value()) {
                    this.set_zoom(Some(percent / 100.0), window, cx);
                }
                this.zoom_menu_open = false;
                this.focus_handle.focus(window, cx);
                cx.notify();
            }
        });
        let zoom_dialog_input = cx.new(|cx| InputState::new(window, cx));
        let zoom_dialog_subscription = cx.subscribe_in(&zoom_dialog_input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.apply_zoom_dialog(window, cx);
            }
        });
        let font_size_edit_input=cx.new(|cx|InputState::new(window,cx));
        let font_size_edit_subscription=cx.subscribe_in(&font_size_edit_input,window,|e,input,event:&InputEvent,w,cx|match event {
            InputEvent::Change if input.read(cx).focus_handle(cx).is_focused(w)=>{e.font_size_edit_dirty=true;},
            InputEvent::PressEnter{..}=>e.commit_toolbar_font_size(w,cx),
            InputEvent::Blur=>{e.font_size_edit_dirty=false;cx.notify();},
            _=>{}
        });
        let font_size_input = cx.new(|cx| InputState::new(window, cx));
        let font_size_input_subscription = cx.subscribe_in(&font_size_input, window, |this, input, event: &InputEvent, window, cx| {
            match event {
                InputEvent::Change => {
                    this.font_size_filtering = !input.read(cx).value().trim().is_empty();
                    this.font_size_selected = None;
                    this.font_size_scroll.set_offset(Point::default());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let query = input.read(cx).value().to_string();
                    let candidates = crate::chrome::filtered_font_size_candidates(&query, this.font_size_filtering);
                    if let Some(idx) = this.font_size_selected
                        && let Some(&pt) = candidates.get(idx)
                    {
                        this.set_toolbar_font_size(pt, window, cx);
                    } else if let Some(pt) = parse_font_size(&query) {
                        this.set_toolbar_font_size(pt, window, cx);
                    } else if this.font_size_filtering
                        && let Some(&pt) = candidates.first()
                    {
                        this.set_toolbar_font_size(pt, window, cx);
                    }
                    this.font_size_menu_open = false;
                    this.font_size_filtering = false;
                    this.font_size_selected = None;
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }
                _ => {}
            }
        });
        let entity_id = cx.entity_id();
        Self {
            theme_pick: None,
            focus_handle: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            wheel: 0.0,
            open_menu: None,
            menu_dismissed_at: None,
            menu_notice: None,
            bar_contexts: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            open_documents: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            window_was_active: false,
            #[cfg(not(target_family = "wasm"))]
            window_switcher: None,
            #[cfg(target_family = "wasm")]
            wheel_at: f64::NEG_INFINITY,
            #[cfg(target_os = "windows")]
            wheel_notches: 0.0,
            document: Document::new(presentation),
            document_memory: Default::default(),
            current_slide,
            selection: None,
            shape_edit: Default::default(),
            tool: Tool::Select,
            drag: None,
            crop_mode: None,
            editing: None,
            workspace_bounds: None,
            workspace_scroll: ScrollHandle::new(),
            zoom: None,
            zoom_slider,
            status_layout: Default::default(),
            zoom_trigger_bounds: Default::default(),
            zoom_controls_bounds: Default::default(),
            logo_bounds: Default::default(),
            draw_button_bounds: Default::default(),
            bar_keys: Default::default(),
            _zoom_subscription: zoom_subscription,
            zoom_menu_open: false,
            zoom_input,
            _zoom_input_subscription: zoom_input_subscription,
            zoom_dialog_open: false,
            zoom_dialog_input,
            _zoom_dialog_subscription: zoom_dialog_subscription,
            entity_id,
            font_size_menu_open: false,
            font_size_edit_input,font_size_edit_dirty:false,_font_size_edit_subscription:font_size_edit_subscription,
            font_size_input,
            _font_size_input_subscription: font_size_input_subscription,
            font_size_scroll: ScrollHandle::new(),
            font_size_selected: None,
            font_size_filtering: false,
            toolbar_search_inputs: Default::default(),
            toolbar_search_hints: Default::default(),
            toolbar_search_scrolls: Default::default(),
            toolbar_search_selected: Default::default(),
            toolbar_search_open: None,
            toolbar_search_spec: None,
            toolbar_dropdown_instance: None,
            toolbar_search_popup_items: None,
            sidebar_scroll: ScrollHandle::new(),
            resources,
            #[cfg(target_family = "wasm")]
            html_rasters: Default::default(),
            picture_watch: None,
            file_name: None,
            status: None,
            save_note: None,
            chart_ranges: None,
            grid_only: false,
            replace_fonts: None,
            rename_file: None,
            ai_panel: None,
            ai_chat: Default::default(),
            dicom_dialog: None,
            host: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            password_dialog: None,
            settings: None,
            #[cfg(not(target_family = "wasm"))]
            recent_files: crate::recent_files::load(),
            #[cfg(not(target_family = "wasm"))]
            protection_password: None,
            recent_colors: Vec::new(),
            last_colors: Default::default(),
            last_choices: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_scroll: ScrollHandle::new(),
            start_new_scroll: ScrollHandle::new(),
            title_name_geometry: Default::default(),
            dropdown_surface: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_exists: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_checking: Default::default(),
            has_document: false,
            closed: 0,
            #[cfg(target_family = "wasm")]
            web_open_generation: 0,
            loading: false,
            format,
            format_prefs: crate::format::drivers().iter().map(|(_, driver)| driver.new_prefs()).collect(),
            sidebar_open: true,
            sidebar_was_open: true,
            last_find_query: String::new(),
            sidebar_layout:Default::default(),
            active_row_dnd:None,
            link_hover: false,
            link_text_positions: Default::default(),
            link_popup: None,
            theme_colors_ui: Default::default(),
            dialog: Default::default(),
            _dialog_keystrokes: dialog_keystrokes,
            ruler_settings_open: false,
            gesture: None,
            ruler_settings_ui: Default::default(),
            right_pane: Default::default(),
            sidebar_width: crate::chrome::SIDEBAR_WIDTH,
            sidebar_drag: None,
            symbol: None,
            outline_open: false,
            ruler_unit: RulerUnit::default(),
            gridlines_open: false,
            chrome_compact: false,
            toolbar_bounds: Default::default(),
            slideshow_pill_width: Default::default(),
            body_width: 0.0,
            touch_seen: false,
            mouse_seen: false,
            last_touch_at: None,
            arrow_group: None,
            edge_colors: std::cell::Cell::new((0, 0)),
            touch_down: false,
            menu_bar_scroll: ScrollHandle::new(),
            toolbar_scroll: ScrollHandle::new(),
            touch_scroll: Default::default(),
            overscroll_x: Default::default(),
            overscroll_y: Default::default(),
            soft_keyboard: crate::keyboard_toolbar::SoftKeyboard::HIDDEN,
            keyboard_closed: crate::mobile_os::is_mobile_os(),
            ime_entered: None,
            kb_scroll: Default::default(),
            splitter_lines: Default::default(),
            keyboard_toolbar_scroll: ScrollHandle::new(),
            source: None,
            opened_from_legacy: false,
            #[cfg(not(target_family = "wasm"))]
            path: None,
            file_id: NEXT_FILE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            window_number: None,
            save_confirm_dialog_open: false,
            msgbox: Default::default(),
            panel_message: None,
            alert: None,
            ask: None,
            about_open: false,
            comment_delete: None,
            cmyk_notice: None,
            signature: Default::default(),
            save_loss_acknowledged: false,
            infobar_forced: None,
            soft_proof: true,
            print_cmyk_origin: None,
            close_window_after_confirm: false,
            office_path_confirm_dialog_open: false,
            watch: Default::default(),
            side_by_side: false,
            sync_scrolling: false,
            side_by_side_peer: None,
            is_syncing_scroll: std::cell::Cell::new(false),
            last_synced_scroll: std::cell::Cell::new(Point::default()),
            is_recovered: false,
            autorecover_settings: None,
            recover_unsaved: None,
            autorecover_off: false,
            last_autorecover_ms: 0,
            autorecover_timer_started: false,
            active_autorecover_file: None,
            is_repaired: false,
            repair_summary: None,
            repair_report: None,
            #[cfg(target_arch = "wasm32")]
            read_only: crate::embed::is_view_only(),
            #[cfg(not(target_arch = "wasm32"))]
            read_only: false,
            update_log: false,
            file_read_only: false,
            rendered_once: false,


            jtd_original: None,
            jtd_gallery: false,
            jtd_gallery_body: None,
            jtd_thumbnail: false,
            jtd_thumbnail_previous: None,
            jtd_gallery_generation: 0,
            #[cfg(not(target_family = "wasm"))]
            jtd_source_path: None,
            modify_unlocked: false,
            #[cfg(target_arch = "wasm32")]
            show_menu_bar: crate::embed::show_menu_bar(),
            #[cfg(not(target_arch = "wasm32"))]
            show_menu_bar: true,
            #[cfg(target_arch = "wasm32")]
            show_toolbar: crate::embed::show_tool_bar(),
            #[cfg(not(target_arch = "wasm32"))]
            show_toolbar: true,
            is_csv_streaming: false,
        }
    }

    /// Make `source` (of the file just given to `load`) the one saving writes from. `load` changes the model as it opens it
    /// (fields, tables of contents, pages, pivots, row heights, dates), which is not an edit: the model as it is now is
    /// the baseline, so saving without an edit writes the original file (`ibis_formats::Source::rebased`).
    ///
    /// The exception is a table of contents the file marks for making again (`w:dirty`, `w:updateFields`): Word makes it as it
    /// opens the file and saves it made (`docx::toc017_unupdated_toc_is_made_on_open`), so that stays a change to save.
    pub fn set_loaded_source(&mut self, source: std::sync::Arc<ibis_formats::Source>) {
        let marked_toc = source.baseline().flow.as_ref().is_some_and(|doc| {
            doc.body.iter().any(|b| {
                matches!(b, ibis_doc_model::Block::Paragraph(p) if (doc.update_fields || p.field_dirty) && p.field_start.as_ref().is_some_and(|f| f.trim_start().to_ascii_uppercase().starts_with("TOC")))
            })
        });
        self.note_loaded_signatures(&source);
        self.source = Some(if marked_toc { source } else { source.rebased(self.presentation()) });
    }

    /// Whether this editor is currently in read-only / viewing mode (either via `--read-only` or during CSV streaming).
    pub fn is_read_only(&self) -> bool {
        self.read_only || self.is_jtd_read_only() || self.host.read_only.is_some() || self.is_xdw() || self.is_csv_streaming || self.is_xlsx_mark_as_final() || self.is_modify_locked()
    }

    /// Whether the open file is a DocuWorks or Visio document (shown, never edited or saved).
    pub(crate) fn is_xdw(&self) -> bool {
        self.presentation().pdf_bytes.as_deref().is_some_and(|bytes| ibis_xdw::is_xdw(bytes) || ibis_vsdx::is_vsdx(bytes))
    }

    pub fn is_jtd_read_only(&self) -> bool {
        self.jtd_original.is_some()
    }

    fn jtd_omission_notice(notice: &mut String, omissions: Option<ibis_jtd::OmittedContent>) {
        if let Some(omissions) = omissions {
            if omissions.additional_sheets > 0 {
                notice.push_str(&crate::i18n::format("view.jtd-omitted-sheets", &[("count", &omissions.additional_sheets)]));
            }
            if omissions.embedded_objects > 0 {
                notice.push_str(&crate::i18n::format("view.jtd-omitted-objects", &[("count", &omissions.embedded_objects)]));
            }
            if omissions.unplaced_frames > 0 {
                notice.push_str(&crate::i18n::format("view.jtd-omitted-frames", &[("count", &omissions.unplaced_frames)]));
            }
        }
    }

    pub fn load_jtd(&mut self, presentation: Presentation, name: SharedString, bytes: impl Into<std::sync::Arc<[u8]>>, gallery: bool, window: &mut Window, cx: &mut Context<Self>) {
        let bytes = bytes.into();
        let omissions = (!gallery).then(|| ibis_jtd::omitted_content(&bytes).ok()).flatten();
        self.load(presentation, name, window, cx);
        self.jtd_original = Some(bytes);
        self.jtd_gallery = gallery;
        self.document.set_read_only(true);
        self.sidebar_open = false;
        let mut notice = crate::i18n::text(if gallery { "view.jtd-gallery-notice" } else { "view.jtd-read-only-notice" }).to_string();
        if !gallery { Self::jtd_omission_notice(&mut notice, omissions); }
        self.set_status(notice, cx);
    }

    /// Inspect unplaced images without treating them as part of the body layout.
    pub fn show_jtd_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.jtd_gallery { return; }
        let Some(original) = self.jtd_original.clone() else { return; };
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        let generation = self.jtd_gallery_generation;
        #[cfg(target_family = "wasm")]
        self.set_status(crate::i18n::text("view.jtd-gallery-loading").to_string(), cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let current = this.update(cx, |this, _| {
                this.jtd_gallery_generation == generation && !this.jtd_gallery
                    && this.jtd_original.as_ref().is_some_and(|value| std::sync::Arc::ptr_eq(value, &original))
            }).unwrap_or(false);
            if !current { return; }
            let source = original.clone();
            #[cfg(not(target_family = "wasm"))]
            let result = cx.background_executor().spawn(async move { crate::jtd_preview::images(&source) }).await;
            #[cfg(target_family = "wasm")]
            let result = crate::jtd_preview::images(&source);
            #[cfg(target_family = "wasm")]
            if !this.update(cx, |this, _| this.jtd_gallery_generation == generation).unwrap_or(false) { return; }

            this.update_in(cx, |this, window, cx| {
                if this.jtd_gallery_generation != generation || this.jtd_gallery || !this.jtd_original.as_ref().is_some_and(|current| std::sync::Arc::ptr_eq(current, &original)) { return; }
                match result {
                    Ok(presentation) => {
                        let body = this.presentation().clone();
                        this.replace_jtd_preview(presentation, original.clone(), true, window, cx);
                        this.jtd_gallery_body = Some(body);
                    }
                    Err(error) => this.set_status(error, cx),
                }
            }).ok();
        }).detach();
    }

    pub fn show_jtd_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.jtd_gallery || self.jtd_thumbnail { return; }
        let (Some(body), Some(original)) = (self.jtd_gallery_body.take(), self.jtd_original.clone()) else { return; };
        self.replace_jtd_preview(body, original, false, window, cx);
    }

    /// Open a stored snapshot separately; it may be stale or incomplete.
    pub fn show_jtd_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.jtd_thumbnail { return; }
        let Some(original) = self.jtd_original.clone() else { return; };
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        let generation = self.jtd_gallery_generation;
        #[cfg(target_family = "wasm")]
        self.set_status(crate::i18n::text("view.jtd-thumbnail-loading").to_string(), cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let current = this.update(cx, |this, _| this.jtd_gallery_generation == generation && !this.jtd_thumbnail
                && this.jtd_original.as_ref().is_some_and(|value| std::sync::Arc::ptr_eq(value, &original))).unwrap_or(false);
            if !current { return; }
            let source = original.clone();
            #[cfg(not(target_family = "wasm"))]
            let result = cx.background_executor().spawn(async move { crate::jtd_preview::thumbnail(&source) }).await;
            #[cfg(target_family = "wasm")]
            let result = crate::jtd_preview::thumbnail(&source);
            #[cfg(target_family = "wasm")]
            if !this.update(cx, |this, _| this.jtd_gallery_generation == generation).unwrap_or(false) { return; }

            this.update_in(cx, |this, window, cx| {
                if this.jtd_gallery_generation != generation || this.jtd_thumbnail || !this.jtd_original.as_ref().is_some_and(|current| std::sync::Arc::ptr_eq(current, &original)) { return; }
                match result {
                    Ok(presentation) => {
                        let previous = (this.presentation().clone(), this.jtd_gallery, this.jtd_gallery_body.take());
                        this.replace_jtd_preview(presentation, original.clone(), true, window, cx);
                        this.jtd_thumbnail = true;
                        this.jtd_thumbnail_previous = Some(previous);
                        this.set_status(crate::i18n::text("view.jtd-thumbnail-notice").to_string(), cx);
                    }
                    Err(error) => this.set_status(error, cx),
                }
            }).ok();
        }).detach();
    }

    pub fn return_from_jtd_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.jtd_thumbnail { return; }
        let (Some((previous, gallery, body)), Some(original)) = (self.jtd_thumbnail_previous.take(), self.jtd_original.clone()) else { return; };
        self.replace_jtd_preview(previous, original, gallery, window, cx);
        self.jtd_gallery_body = body;
    }

    fn replace_jtd_preview(&mut self, presentation: Presentation, bytes: std::sync::Arc<[u8]>, gallery: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.file_name.clone().unwrap_or_else(|| "document.jtd".into());
        #[cfg(not(target_family = "wasm"))]
        let (path, stamp) = (self.path.clone(), self.watch.known.clone());
        self.load_jtd(presentation, name, bytes, gallery, window, cx);
        #[cfg(not(target_family = "wasm"))]
        { self.set_file_path(path); self.watch.known = stamp; }
    }

    /// Convert the recognized preview into a separate editable Word document.
    pub fn edit_jtd_as_docx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_jtd_read_only() || self.read_only || self.jtd_gallery { return; }
        let omissions = self.jtd_original.as_deref().and_then(|bytes| ibis_jtd::omitted_content(bytes).ok());
        let result = ibis_jtd::export_docx(self.presentation()).and_then(ibis_formats::open);
        match result {
            Ok(opened) => {
                let name = self.file_name.as_deref().unwrap_or("document.jtd");
                let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
                let name: SharedString = format!("{stem}.docx").into();
                #[cfg(not(target_family = "wasm"))]
                let original_path = self.path.clone();
                self.load(opened.presentation, name, window, cx);
                self.set_loaded_source(std::sync::Arc::new(opened.source));
                #[cfg(not(target_family = "wasm"))]
                { self.jtd_source_path = original_path; self.document.set_file(None); }
                let mut notice = crate::i18n::text("file.edit-as-docx-done").to_string();
                Self::jtd_omission_notice(&mut notice, omissions);
                self.set_status(notice, cx);
            }
            Err(error) => self.set_status(crate::i18n::format("file.save-failed", &[("error", &error.to_string())]), cx),
        }
    }

    /// Replace the open presentation, dropping undo history and selection.
    pub fn load(&mut self, mut presentation: Presentation, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // The pictures are decoded for this window's scale (a first decode at the size shown times it).
        ibis_office_base::picture_cache::set_display_scale(window.scale_factor());
        // The ⌄ of another file is forgotten (K0091). On a phone or a tablet a file that is made or opened has no keyboard until a place to type in is tapped (K0133 item 5: it came up by itself,
        // over the file's first screen); with a mouse and a keyboard the file takes the typing at once.
        self.keyboard_closed = crate::mobile_os::is_mobile_os();

        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        with_format!(self, show_end(self, window, cx));
        self.opened_from_legacy = presentation.opened_from_legacy;
        self.signature = Default::default();
        self.save_loss_acknowledged = false;
        self.jtd_original = None;
        self.jtd_gallery = false;
        self.jtd_gallery_body = None;
        self.jtd_thumbnail = false;
        self.jtd_thumbnail_previous = None;
        #[cfg(not(target_family = "wasm"))]
        { self.jtd_source_path = None; }
        self.modify_unlocked = false;
        self.zoom_menu_open = false;
        self.editing = None;
        self.drag = None;
        self.selection = None;
        self.tool = Tool::Select;
        self.symbol = None;
        let timing = crate::clock::debug_timing::start();
        self.resources = Resources::new(&presentation, cx);
        // What the formats' settings of the window say goes on with the next file (a document's display of hidden text).
        for (_, driver) in crate::format::drivers() {
            driver.resources_renewed(self);
        }
        self.watch_pictures(window, cx);
        crate::clock::debug_timing::report("load: resources", timing);
        let timing = crate::clock::debug_timing::start();
        for (_, driver) in crate::format::drivers() {
            driver.prepare_model(&mut presentation, &self.resources, &window.text_system().clone(), Some(&name), true);
        }
        crate::clock::debug_timing::report("load: prepare_model (update_fields_on_open, expand_pages, pivots, row heights)", timing);
        // A presentation's date fields show today, as PowerPoint's do.
        if presentation.flow.is_none() && presentation.workbook.is_none() {
            presentation.refresh_dates(&crate::clock::local_now(), &ibis_formats::script_pieces);
        }
        self.current_slide = presentation.slides.first().map(|s| s.id).unwrap_or(ibis_doc_model::SlideId(0));
        self.format = state_for_model(&presentation, window, cx);
        // What was selected, copied or being typed in the file before is not the new file's (the format's own state is new too).
        self.shape_edit = Default::default();
        // A workbook's and a presentation's right pane is there when asked
        // for (a workbook's tabs have no panel to show until one is chosen;
        // either would take the room of the sheet or the slide, which is
        // fitted to the width without it): `FormatEditor::sidebar_on_request`.
        self.sidebar_open = !self.is_read_only() && !with_format!(self, sidebar_on_request());
        self.document = Document::new(presentation);
        self.reflow_chains_on_load();
        self.document_memory = Default::default();
        self.source = None;
        #[cfg(not(target_family = "wasm"))]
        {
            self.path = None;
            self.protection_password = None;
        }
        self.zoom = with_format!(self, initial_zoom(self));
        // A document's and a presentation's zoom is the file's (Word's `w:zoom`, PowerPoint's slide view scale); a file that has none, and a new
        // file, take the zoom the last window was at (GitHub issue #237). A workbook's zoom is its sheets' own.
        if self.document.presentation().workbook.is_none() {
            let presentation = self.document.presentation();
            match presentation.view_zoom {
                // A file that asks to be fitted (`w:zoom/@w:val` = bestFit, ...) is fitted, whatever the last window was at.
                None if presentation.view_fit => self.zoom = None,
                Some(percent) => self.zoom = Some((percent as f32 / 100.0).clamp(MIN_ZOOM, MAX_ZOOM)),
                // A presentation with no zoom of its own (the viewProps has none, or `varScale` is 1: PowerPoint fits it) opens fitted.
                None if presentation.flow.is_none() => {}
                None => {
                    if let Some(last) = last_zoom() {
                        self.zoom = last;
                    }
                }
            }
        }
        // A narrow window (a phone) opens a file with pages fitted to its width, as the mobile Word and Acrobat do: at 141% (a document) or at the zoom the file was saved at, a 595-point page
        // is wider than a 390-point window, and only its left margin is in sight (a vertical document starts its text at the right edge, so the whole of it is out of sight).
        // A wider window keeps the zoom it had; what is zoomed after the opening is the person's.
        if crate::narrow_layout::is_narrow(window) && self.document.presentation().workbook.is_none() {
            let view_width = f32::from(window.viewport_size().width);
            self.zoom = with_format!(self, narrow_open_zoom(self, view_width));
        }
        self.workspace_scroll.set_offset(Point::default());
        self.sidebar_scroll.set_offset(Point::default());
        // The document's split, reading mode, focus mode and the way its pages move are in its own state, which is
        // new (`docx::State`).
        window.set_window_title(&self.window_title_of(&name));
        self.file_name = Some(name);
        self.has_document = true;
        crate::app::track_start_window(cx.entity_id(),None,false,cx);
        self.loading = false;
        self.file_id = NEXT_FILE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.window_number = None;
        self.save_confirm_dialog_open = false;
        self.office_path_confirm_dialog_open = false;
        // The browser version: the blocks of the fonts the document names that the page has (GitHub issue #157, stage 2).
        #[cfg(target_family = "wasm")]
        crate::web::request_subset_blocks_for(self.used_fonts(), self.used_text(), cx);
        // The file read before is no longer this window's (`open_read` records the new one).
        self.watch.dialog = false;
        self.watch.asked = None;
        self.watch.known = None;
        self.autorecover_off = false;
        #[cfg(not(target_family = "wasm"))]
        self.start_autorecover_timer(window, cx);
        // A file with macros (.docm, .xlsm, .pptm) opens and saves with
        // them as they are; they never run.
        self.status = self
            .file_name
            .as_ref()
            .and_then(|n| n.rsplit_once('.'))
            .filter(|(_, ext)| ibis_formats::Kind::has_macros(ext))
            .map(|_| crate::i18n::text("_shell.macros-in-this-file-will-not-run-they-are-preser"));
        // A presentation opens with the keys on the slide list (Home, End,
        // the arrows move between slides without a click first).
        if self.pages_are_slides() {
            self.list_focus.focus(window, cx);
        } else {
            self.focus_handle.focus(window, cx);
        }
        self.check_cmyk_profile_on_open(cx);
        // A workbook's sheets open where the file left them (selection, scroll); a document saved in the outline view opens
        // with its navigation pane.
        with_format!(self, document_loaded(self));
        cx.notify();
    }

    /// Redraw as the pictures decode, until all are.
    fn watch_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preload = self.resources.preload.clone();
        self.picture_watch = Some(cx.spawn_in(window, async move |this, cx| {
            let mut seen = preload.generation();
            let mut slide_ready = false;
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(PICTURE_POLL_MS)).await;
                let finished = preload.finished();
                let generation = preload.generation();
                let changed = generation != seen;
                seen = generation;
                let alive = this.update(cx, |this, cx| {
                    // The empty document shown while a file loads is not timed.
                    if !slide_ready && !this.loading && this.resources.preload.slide_ready(this.slide()) {
                        slide_ready = true;
                        #[cfg(not(target_family = "wasm"))]
                        crate::timing::mark("slide-pictures");
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
                if finished {
                    #[cfg(not(target_family = "wasm"))]
                    if slide_ready {
                        crate::timing::mark("all-pictures");
                    }
                    break;
                }
            }
        }));
    }

    /// Ask for a .pptx, .xlsx or .docx file and open it.
    pub fn open_file(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        // A host that keeps the files: its file window (after the question about unsaved changes), not the OS's picker.
        if crate::host::capabilities().list_folder {
            self.host_after_unsaved_check(crate::host_editor::HostAfter::Open, window, cx);
            return;
        }
        // The browser's page has one editor, so the file replaces the document: not before the question about a document that was changed, or a new one that was typed in
        // (K0054; on the desktop `open_path_or_raise` opens it in a window of its own).
        #[cfg(target_family = "wasm")]
        if self.has_document && !self.replaceable_by_open() && (self.is_dirty() || self.file_path().is_none()) {
            self.commit_pending_edit(window, cx);
            self.host.after_confirm = Some(crate::host_editor::HostAfter::OpenLocal);
            self.ask_to_save(false, cx);
            return;
        }
        self.open_file_local(window, cx);
    }

    /// The OS's (the browser's) file picker, and the file opened as this window's document: the way 開く works without a host, and the
    /// host's file window's ローカルストレージから開く.
    pub(crate) fn open_file_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                extensions: ibis_formats::Kind::OPENABLE_EXTENSIONS.iter().map(|e| e.to_string()).collect(),
                multiple: false,
                prompt: Some(crate::i18n::text("_shell.open").into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                this.update_in(cx, |this, window, cx| this.open_path_or_raise(path, window, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        cx.spawn_in(window, async move |this, cx| {
            let (name, data) = match crate::web::pick_file().await {
                Ok(Some(file)) => file,
                Ok(None) => return,
                Err(err) => {
                    this.update(cx, |this, cx| this.set_status(crate::i18n::format("file.pick-failed", &[("error", &err)]), cx)).ok();
                    return;
                }
            };
            this.update_in(cx, |this, window, cx| this.open_web_bytes(name, data, false, window, cx)).ok();
        })
        .detach();
    }

    /// Show the loading state before parsing and prefetching the complete
    /// document. Initial links and the file picker use the same safe path.
    #[cfg(target_family = "wasm")]
    pub fn open_web_bytes(&mut self, name: String, data: Vec<u8>, _initial: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        self.web_open_generation = self.web_open_generation.wrapping_add(1);
        let generation = self.web_open_generation;
        cx.spawn_in(window, async move |this, cx| {
            let name: SharedString = name.into();
            let closed = this.update(cx, |this, _| this.closed).unwrap_or_default();
            let kind = name.rsplit_once('.').and_then(|(_, e)| ibis_formats::Kind::from_extension(e));
            this.update_in(cx, |this, window, cx| match kind {
                Some(kind) if !this.has_document => this.begin_loading(kind, name.clone(), window, cx),
                _ => this.set_status(crate::i18n::format("file.opening", &[("name", &name)]), cx),
            })
            .ok();
            // Let the empty document show before reading the file, which
            // holds the page while it runs.
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let is_jtd = name.rsplit_once('.').is_some_and(|(_, ext)| ibis_jtd::is_extension(ext)) || ibis_jtd::is_jtd(&data);
            if is_jtd {
                let result = crate::jtd_preview::read(&data);
                this.update_in(cx, |this, window, cx| {
                    if this.closed != closed || this.web_open_generation != generation { return; }
                    match result {
                        Ok((presentation, gallery)) => this.load_jtd(presentation, name, data, gallery, window, cx),
                        Err(err) => {
                            crate::embed::notify_open_failed(&name, &err.to_string());
                            this.fail_loading(crate::i18n::format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&err))]), cx)
                        }
                    }
                }).ok();
                return;
            }
            let result = crate::fixed_layout::open_any(&name, data);
            this.update_in(cx, |this, window, cx| match result {
                // Closed (ファイル > 閉じる) while it was read.
                _ if this.closed != closed || this.web_open_generation != generation => {}
                Ok(opened) => {
                    this.apply_opened(name, opened, window, cx);
                    // A file of local storage is not the host's: the host lets go of the one before.
                    if crate::host::is_connected() {
                        this.host_document_changed(crate::host::DocumentSource::Local);
                    }
                }
                Err(err) => {
                    crate::embed::notify_open_failed(&name, &err.to_string());
                    this.fail_loading(crate::i18n::format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&err))]), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// Show a file read from bytes (the browser's local file, a host's file): as the window's document, under `name`.
    pub(crate) fn apply_opened(&mut self, name: SharedString, opened: ibis_formats::Opened, window: &mut Window, cx: &mut Context<Self>) {
        let is_ppsx = name.rsplit_once('.').is_some_and(|(_, e)| ibis_formats::is_slideshow(e));
        let is_tmpl = name.rsplit_once('.').is_some_and(|(_, e)| ibis_formats::is_template(e));
        let hangul = name.rsplit_once('.').is_some_and(|(_, e)| ibis_formats::hwp::is_extension(e) || ibis_formats::hwpx::is_extension(e));
        // A Hancom document (HWP 5.0, HWPX) is read as a Word document: saving goes to a new .docx beside its name.
        let doc_name = if is_tmpl { crate::file_actions::next_new_file_name(ibis_formats::Kind::of(&opened.presentation)) } else if hangul { format!("{}.docx", name.rsplit_once('.').map_or(name.as_ref(), |(stem, _)| stem)).into() } else { name };
        self.load(opened.presentation, doc_name, window, cx);
        self.set_loaded_source(std::sync::Arc::new(opened.source));
        // (A presentation opens without the speaker notes, as a new one does.)
        with_format!(self, file_opened(self));
        if is_ppsx {
            with_format!(self, show_start(self, window, cx));
        }
    }

    /// Open the .pptx, .xlsx or .docx at `path` and put it first in the
    /// recent files, then show slide `slide` (1-based) if given. A window
    /// with no document shows an empty one of the file's kind while it
    /// loads (`begin_loading`).
    #[cfg(not(target_family = "wasm"))]
    pub fn open_path(&mut self, path: std::path::PathBuf, slide: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let read_path = path.clone();
        self.open_read(path, move || crate::read_file::read_file(&read_path), slide, window, cx);
    }

    /// Open `path` as `open_path` does, with `read` reading it (on a
    /// background thread; it may wait for a read started earlier).
    #[cfg(not(target_family = "wasm"))]
    // limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
    pub fn open_read(
        &mut self,
        path: std::path::PathBuf,
        read: impl FnOnce() -> Result<crate::read_file::Loaded, String> + Send + 'static,
        slide: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        self.commit_edit(window, cx);
        let name: SharedString = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
        let kind = path.extension().and_then(|e| e.to_str()).and_then(ibis_formats::Kind::from_extension);
        match kind {
            Some(kind) if !self.has_document => self.begin_loading(kind, name.clone(), window, cx),
            _ => self.set_status(crate::i18n::format("file.opening", &[("name", &name)]), cx),
        }
        // What the file is as the read starts: a change by another app after that is found by the watching.
        let stamp_before_read = crate::file_watch::DiskStamp::stat(&path);
        // This path is taken: opening it again (Finder, the Open dialog) raises this window instead.
        self.watch.opening_path = Some(path.clone());
        let closed = self.closed;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { read() }).await;
            this.update(cx, |this, _| this.watch.opening_path = None).ok();
            this.update_in(cx, |this, window, cx| {
            let restore = this.watch.restore_view.take().filter(|(p, _)| *p == path).map(|(_, view)| view);
            match result {
                // Closed (ファイル > 閉じる) while it was read.
                _ if this.closed != closed => {}
                Ok(loaded) => {
                    let is_tmpl = path.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::is_template);
                    if let Some(bytes) = loaded.jtd_original {
                        this.load_jtd(loaded.presentation, name, bytes, loaded.jtd_gallery, window, cx);
                        this.set_file_path(Some(path.clone()));
                        this.refresh_window_title(window);
                        this.watch.known = stamp_before_read;
                    } else if is_tmpl {
                        let tmpl_name = crate::file_actions::next_new_file_name(ibis_formats::Kind::of(&loaded.presentation));
                        this.load(loaded.presentation, tmpl_name, window, cx);
                        this.set_loaded_source(loaded.source);
                        this.path = None;
                        this.document.set_file(None);
                    } else if (ibis_formats::Kind::of(&loaded.presentation) == ibis_formats::Kind::Workbook && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
                        || loaded.xml_view
                        || path.extension().is_some_and(|e| ["xls", "ods", "ppt", "pps", "pot", "odp", "otp", "odt", "ott", "hwp", "hwpx", "doc", "dot", "rtf", "txt", "text", "log", "html", "htm", "pdf"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
                        // An old workbook or presentation (or an OpenDocument workbook) is read as a new .xlsx or .pptx: saving asks where, and leaves the old file as it is.
                        let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let extension = crate::format::info(ibis_formats::Kind::of(&loaded.presentation)).extension;
                        // The update log (K0125): shown as a copy of its text that cannot be changed, and no file: saving asks where (as `updater-log.docx`), and never writes `updater.log`.
                        let is_update_log = ibis_office_updater::paths::log_file().is_some_and(|log| crate::open_guard::same_file(&log, &path));
                        this.load(loaded.presentation, if is_update_log { name.clone() } else { format!("{stem}.{extension}").into() }, window, cx);
                        this.set_loaded_source(loaded.source);
                        this.path = None;
                        this.document.set_file(None);
                        this.update_log = is_update_log;
                        if is_update_log {
                            window.set_window_title(&format!("{} - ibisOffice", crate::i18n::format("fix.update.log-title", &[("name", &name)])));
                        }
                        if this.update_log {
                            this.read_only = true;
                            this.document.set_read_only(true);
                        }
                    } else {
                        this.load(loaded.presentation, name, window, cx);
                        // A sheet read in chunks is saved as changes from the empty sheet it starts as.
                        if loaded.csv_stream.is_some() {
                            this.source = Some(loaded.source);
                        } else {
                            this.set_loaded_source(loaded.source);
                        }
                        this.set_file_path(Some(path.clone()));
                        this.refresh_window_title(window);
                        this.watch.known = stamp_before_read;
                        this.protection_password = loaded.password.clone();
                    }

                    // (A presentation opens with its notes pane as the file's normal view left it.)
                    with_format!(this, file_opened(this));
                    if let Some(rx) = loaded.csv_stream {
                        this.is_csv_streaming = true;
                        this.set_status(crate::i18n::text("editor.csv.loading-first").to_string(), cx);
                        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
                        let format_commas = |n: usize| -> String {
                            let s = n.to_string();
                            let mut out = String::with_capacity(s.len() + s.len() / 3);
                            let bytes = s.as_bytes();
                            let len = bytes.len();
                            for (i, &b) in bytes.iter().enumerate() {
                                if i > 0 && (len - i) % 3 == 0 {
                                    out.push(',');
                                }
                                out.push(b as char);
                            }
                            out
                        };
                        cx.spawn_in(window, async move |this, cx| {
                            loop {
                                let rx_clone = rx.clone();
                                let chunk_res = cx.background_executor().spawn(async move {
                                    rx_clone.lock().unwrap().recv()
                                }).await;
                                let Ok(chunk) = chunk_res else { break; };
                                let is_last = chunk.is_last;
                                let current_rows = chunk.current_rows;
                                let updated = this.update_in(cx, |this, window, cx| {
                                    let slide_id = this.current_slide;
                                    if let Some(slide) = this.document.presentation_mut().slide_mut(slide_id) {
                                        if let Some(shape) = slide.shapes.iter_mut().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Sheet(_))) {
                                            let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut shape.kind else { unreachable!() };
                                            let sheet = std::sync::Arc::make_mut(sheet);
                                            if !chunk.cells.is_empty() {
                                                // The rows that came first go in front of the rest, in the rest's own list (it keeps
                                                // room for them): no second list of 2 GB beside it.
                                                let first = std::mem::take(&mut sheet.cells).into_vec();
                                                let mut cells = chunk.cells;
                                                cells.splice(0..0, first);
                                                sheet.cells = cells.into();
                                                sheet.rows.extend(chunk.heights);
                                                let total_h: ibis_doc_model::Emu = sheet.rows.iter().sum();
                                                shape.frame.height = shape.frame.height.max(total_h);
                                                this.sync_peers(cx);
                                            }
                                        }
                                    }
                                    let formatted = format_commas(current_rows);
                                    if is_last {
                                        this.is_csv_streaming = false;
                                        this.set_status(crate::i18n::format("editor.csv.loaded", &[("rows", &formatted)]), cx);
                                    } else {
                                        this.set_status(crate::i18n::format("editor.csv.loading", &[("rows", &formatted)]), cx);
                                    }
                                    this.clamp_workspace_scroll();
                                    cx.notify();
                                    window.refresh();
                                });
                                if updated.is_err() || is_last {
                                    break;
                                }
                            }
                        })
                        .detach();
                    }
                    if let Some(number) = slide {
                        this.show_slide_number(number, window, cx);
                    }
                    if let Some(view) = restore {
                        this.restore_view_state(&view, window, cx);
                    }
                    // The update log is not a file to come back to (K0125).
                    if !this.update_log {
                        this.recent_files = crate::recent_files::add(&path);
                    }
                    crate::app::set_app_menus(cx);
                    crate::timing::document_loaded(window);
                    if path.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::is_slideshow) {
                        with_format!(this, show_start(this, window, cx));
                    }
                    // A file with a password to modify: asked for, or read as it is.
                    if this.is_modify_locked() {
                        this.ask_modify_password_to_unlock(window, cx);
                    }
                }
                // A protected file: its password is asked for.
                Err(err) if err == crate::read_file::NEEDS_PASSWORD || err == crate::read_file::WRONG_PASSWORD => {
                    this.fail_loading(String::new(), cx);
                    this.ask_password_to_open(path.clone(), slide, err == crate::read_file::WRONG_PASSWORD, window, cx);
                }
                Err(err) => {
                    // Shared XML view definitions that conflict (#293): the message box also opens the folder to take the extra one out.
                    let conflict = err.strip_prefix(crate::xml_preview::XML_VIEW_CONFLICT);
                    let message = crate::i18n::format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(conflict.unwrap_or(&err)))]);
                    // A file that cannot be opened (gone, no permission, broken) is told in a message box, not only in the status.
                    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
                    if conflict.is_some() {
                        this.ask_with_buttons(
                            crate::i18n::text("shell.open-failed.title"),
                            message.clone().into(),
                            crate::i18n::text("settings.xml-views.open"),
                            crate::i18n::text("xml-preview.close"),
                            std::rc::Rc::new(|editor, cx| {
                                if let Err(error) = crate::xml_preview::open_shared_directory(cx) {
                                    editor.show_alert(crate::i18n::text("shell.open-failed.title"), crate::i18n::format("settings.xml-views.failure", &[("error", &error)]).into(), cx);
                                }
                            }),
                            cx,
                        );
                        return this.fail_loading(message, cx);
                    }
                    this.show_alert(crate::i18n::text("shell.open-failed.title"), message.clone().into(), cx);
                    this.fail_loading(message, cx)
                }
            }})
            .ok();
        })
        .detach();
    }

    /// Open protected file `path` with `password` (`open_path` for a file that asked for it).
    #[cfg(not(target_family = "wasm"))]
    pub fn open_path_with_password(&mut self, path: std::path::PathBuf, password: String, slide: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let read_path = path.clone();
        self.open_read(path, move || crate::read_file::read_file_with(&read_path, Some(&password)), slide, window, cx);
    }

    /// Show an empty document of `kind`, titled `name`, with 「読み込み中...」
    /// over it until the file is loaded (`load`) or cannot be
    /// (`fail_loading`).
    pub fn begin_loading(&mut self, kind: ibis_formats::Kind, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.load(ibis_formats::blank(kind), name, window, cx);
        self.loading = true;
        // The bar of the loading box moves while the file is read.
        cx.spawn_in(window, async move |this, cx| {
            while this.update(cx, |this, cx| { cx.notify(); this.loading }).unwrap_or(false) {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            }
        })
        .detach();
    }

    /// The file could not be opened: back to the start view if an empty
    /// document stood in for it, with `status` saying why.
    pub(crate) fn fail_loading(&mut self, status: String, cx: &mut Context<Self>) {
        if self.loading {
            self.loading = false;
            self.has_document = false;
        crate::app::track_start_window(cx.entity_id(),None,true,cx);
        self.document_memory = Default::default();
            self.file_name = None;
        }
        self.set_status(status, cx);
    }

    /// ファイル > 閉じる: close the open file and show the start view
    /// (スタート画面) in the window, as Office does.
    pub fn close_file(&mut self, _: &CloseFile, window: &mut Window, cx: &mut Context<Self>) {
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        // iOS and Android (K0076): the one window is the app's, so ⌘W / Ctrl+W (a keyboard) goes back to the start view as ファイル > 戻る does,
        // and does nothing in the start view (closing the window would end the app).
        if crate::mobile_os::is_mobile_os() {
            self.back_to_start_on(true, window, cx);
            return;
        }
        if !self.has_document {
            // The start window closes too (⌘W / Ctrl+W), so the windows can be closed one after
            // another; the app ends with its last window, as with the window's red button. Not in
            // the browser, where the tab is the browser's.
            #[cfg(not(target_family = "wasm"))]
            window.remove_window();
            #[cfg(target_family = "wasm")]
            let _ = window;
            return;
        }
        // In a host (ibisWorks's iframe): the menu's 閉じる goes the way the × of the top right does, the question about unsaved changes and then the host told to close
        // (`embed_close`). Closing the file here would leave the page white, with the host not told (K0037).
        if crate::host::is_connected() {
            self.host_after_unsaved_check(crate::host_editor::HostAfter::Close, window, cx);
            return;
        }
        if self.format_info().several_windows.is_some() && self.file_id != 0 {
            let my_id = self.file_id;
            let my_entity_id = cx.entity_id();
            let other_matching = Self::find_other_matching_windows(my_id, my_entity_id, cx);
            if !other_matching.is_empty() {
                if self.side_by_side {
                    if let Some((_, peer_entity)) = self.side_by_side_peer.take() {
                        let _ = peer_entity.update(cx, |peer, cx| {
                            peer.side_by_side = false;
                            peer.sync_scrolling = false;
                            peer.side_by_side_peer = None;
                            cx.notify();
                        });
                    }
                    self.side_by_side = false;
                    self.sync_scrolling = false;
                }
                self.file_id = 0;
                self.window_number = None;
                window.remove_window();
                Self::renumber_windows(my_id, cx);
                return;
            }
        }
        // The last window on the file, with edits not saved (any format, a new file too): ask first.
        if self.is_dirty() {
            self.ask_to_save(true, cx);
            return;
        }
        // The window closes, in every format (not the start view in it); the app ends with its last window.
        self.force_close_file(window, cx);
        window.remove_window();
    }

    /// The title row's ＜ and the format's icon (K0067): back to the start window.
    ///
    /// * Where the one window shows the start view and the file in turn (iOS, Android, the browser): the file is closed as ファイル > 閉じる
    ///   does, but the window stays and shows the start view (the recent files list). With edits not saved it asks first (保存 / 保存しない /
    ///   キャンセル) and goes on with the answer. The file is not kept open behind the start view: it is opened again from the list.
    /// * On a computer, where the start window is a window of its own: it is brought to the front (made if there is none) and the file stays
    ///   open and unchanged in its window.
    pub fn back_to_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.back_to_start_on(crate::mobile_os::is_mobile_os() || cfg!(target_family = "wasm"), window, cx);
    }

    /// `back_to_start` for a device whose one window shows the start view and the file in turn (`single_window`) or not (the scenarios say).
    pub fn back_to_start_on(&mut self, single_window: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_document || self.dialog_is_modal() {
            return;
        }
        if single_window {
            if self.is_dirty() {
                self.ask_to_save(false, cx);
            } else {
                self.force_close_file(window, cx);
            }
        } else {
            crate::app::open_editor(None, None, cx);
        }
    }

    /// Show 「変更を保存しますか?」; `close_window`: the window goes once it is answered (its close button, quitting),
    /// rather than showing the start view (ファイル > 閉じる).
    pub fn ask_to_save(&mut self, close_window: bool, cx: &mut Context<Self>) {
        self.close_window_after_confirm = close_window;
        self.save_confirm_dialog_open = true;
        self.msgbox.clear();
        cx.notify();
    }

    /// The window's close button (the red button on a Mac, × elsewhere): whether the window may close now. With edits
    /// not saved in the last window on its file, it stays and asks whether to save them (GitHub issue #27).
    pub(crate) fn window_should_close(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.save_confirm_dialog_open {
            // Already asking: the answer closes it.
            return false;
        }
        if !self.is_dirty() {
            return true;
        }
        let me = cx.entity_id();
        let shared = self.format_info().several_windows.is_some() && !Self::find_other_matching_windows(self.file_id, me, cx).is_empty();
        if shared {
            // Another window shows the same file, with the edits: only this view goes.
            return true;
        }
        // The window may be behind another (its close button works on a window that is not active): bring it to the front, so
        // the question can be seen (GitHub issue #201). The same for every route (button, Alt+F4, 終了, すべて閉じる).
        window.activate_window();
        self.ask_to_save(true, cx);
        false
    }

    /// The question answered with 保存 (once saved) or 保存しない: close the file, or the window when the question came
    /// from closing it.
    pub(crate) fn finish_close_after_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_confirm_dialog_open = false;
        // With a host: what the question was asked for goes on (open another file, a new one, the host's close), the window stays.
        if let Some(after) = self.host.after_confirm.take() {
            self.close_window_after_confirm = false;
            self.host_run_after(after, window, cx);
            return;
        }
        if std::mem::take(&mut self.close_window_after_confirm) {
            self.force_close_file(window, cx);
            window.remove_window();
        } else {
            self.force_close_file(window, cx);
        }
    }

    /// Whether a file opened from this window takes its place: a window with no document (the start window), or a new document that was never changed (it has no file, no
    /// edit, nothing to undo). Any other window keeps its document: the file opens in a window of its own (K0054: a new workbook with a typed cell was closed, unasked, by the
    /// file opened over it). The one rule for every way of opening (ファイル > 開く, the recent files, a drop, the Finder).
    pub fn replaceable_by_open(&self) -> bool {
        !self.has_document
            || (!self.loading
                && self.file_path().is_none()
                && !self.is_dirty()
                && !self.document.can_undo()
                && !self.document.can_redo())
    }

    pub fn is_dirty(&self) -> bool {
        self.has_document
            && (self.document.is_dirty()
                || with_format!(self, has_pending_edit(self)))
    }

    pub fn force_close_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.side_by_side {
            if let Some((_, peer_entity)) = self.side_by_side_peer.take() {
                let _ = peer_entity.update(cx, |peer, cx| {
                    peer.side_by_side = false;
                    peer.sync_scrolling = false;
                    peer.side_by_side_peer = None;
                    cx.notify();
                });
            }
            self.side_by_side = false;
            self.sync_scrolling = false;
        }
        self.save_confirm_dialog_open = false;
        self.office_path_confirm_dialog_open = false;
        with_format!(self, show_end(self, window, cx));
        self.editing = None;
        // The file is gone from the window: its AutoRecover snapshot goes, and it is no longer a recovered or a repaired one. For
        // every format (a document kept both until 2026-11-11: the branch here named the workbook and the presentation, and was
        // not widened when the document got AutoRecover).
        self.cleanup_active_autorecover_file();
        self.is_recovered = false;
        self.is_repaired = false;
        self.repair_summary = None;
        self.repair_report = None;
        // An empty presentation, as a new window has, with the state of the
        // file reset (`load`) and then the start view.
        self.load(Presentation::new(), SharedString::default(), window, cx);
        self.list_scroll.set_offset(Point::default());
        self.has_document = false;
        crate::app::track_start_window(cx.entity_id(),None,true,cx);
        self.document_memory = Default::default();
        self.closed += 1;
        self.file_name = None;
        self.file_id = 0;
        self.window_number = None;
        window.set_window_title(&crate::start_view::start_title());
        // The file just closed is first, as other windows may have opened
        // files since this one's list was read.
        #[cfg(not(target_family = "wasm"))]
        {
            self.recent_files = crate::recent_files::load();
            self.recent_scroll.set_offset(Point::default());
            self.recent_exists.clear();
        }
    }

    /// 「読み込み中...」in the middle of the workspace while the file loads.
    pub fn render_loading(&self, cx: &Context<Self>) -> Option<Div> {
        if !self.loading {
            return None;
        }
        let theme = cx.theme();
        // How far a large file has got (only the reading that reports it, such as a big workbook's): a bar along the bottom edge of the box.
        let progress = ibis_formats::progress::current();
        Some(
            div().absolute().inset_0().flex().items_center().justify_center().child(
                div()
                    .relative()
                    .overflow_hidden()
                    .min_w(px(220.))
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_md()
                    .text_color(theme.muted_foreground)
                    .child(crate::i18n::text("_shell.loading"))
                    .when(progress > 0.0, |this| {
                        this.child(div().absolute().left_0().bottom_0().w_full().h(px(3.)).bg(theme.border))
                            .child(div().absolute().left_0().bottom_0().w(relative(progress.min(1.0))).h(px(3.)).bg(theme.primary))
                    }),
            ),
        )
    }

    pub fn set_status(&mut self, status: String, cx: &mut Context<Self>) {
        self.status = Some(status.into());
        cx.notify();
    }

    // ----- Reading state -------------------------------------------------

    pub fn presentation(&self) -> &Presentation {
        self.document.presentation()
    }

    pub fn slide(&self) -> &Slide {
        self.presentation()
            .slide(self.current_slide)
            .unwrap_or(&self.presentation().slides[0])
    }

    /// The colour of the caret in the text being edited in a shape (see `caret::color_over`): over the shape's own fill, else over the slide's background, else
    /// over white.
    pub fn text_caret_color(&self) -> Hsla {
        // The text highlighted at the caret (`a:highlight`) is drawn over the fill.
        let highlight = self.text_editing().and_then(|e| {
            let shape = self.slide().shape(e.shape)?;
            let body = match (&shape.kind, e.cell) {
                (ibis_doc_model::ShapeKind::Table(t), Some((row, column))) => &t.rows.get(row)?.cells.get(column)?.text,
                _ => shape.text_body()?,
            };
            body.highlight_at(e.caret)
        });
        if let Some(color) = highlight {
            return crate::caret::color_over(Some(color), ibis_doc_model::Rgb::WHITE);
        }
        Self::caret_color_in_cell(self.slide(), self.text_editing().map(|e| e.shape), self.text_editing().and_then(|e| e.cell), &self.resources)
    }

    /// `text_caret_color` for the text of `shape` on `slide`: over the shape's own fill (a picture's: its average colour), else over the background the
    /// slide is drawn on (`slide_backdrop_rgb`).
    pub fn caret_color_in(slide: &Slide, shape: Option<ShapeId>, res: &Resources) -> Hsla {
        Self::caret_color_in_cell(slide, shape, None, res)
    }

    /// `caret_color_in` for the text of cell `cell` (row, column) when `shape` is a table: over the cell's own fill.
    pub fn caret_color_in_cell(slide: &Slide, shape: Option<ShapeId>, cell: Option<(usize, usize)>, res: &Resources) -> Hsla {
        let own = shape.and_then(|id| slide.shape(id)).and_then(|s| match &s.kind {
            ibis_doc_model::ShapeKind::Auto(a) => Self::fill_rgb(&a.fill, res),
            ibis_doc_model::ShapeKind::Table(t) => cell.and_then(|(row, column)| t.rows.get(row)?.cells.get(column)).and_then(|c| Self::fill_rgb(&c.fill, res)),
            _ => None,
        });
        crate::caret::color_over(own.or_else(|| Self::slide_backdrop_rgb(slide, res)), ibis_doc_model::Rgb::WHITE)
    }

    /// The colour that stands for a fill: its own (`Fill::backdrop_rgb`) or its picture's average.
    fn fill_rgb(fill: &ibis_doc_model::Fill, res: &Resources) -> Option<ibis_doc_model::Rgb> {
        fill.backdrop_rgb().or_else(|| fill.media().and_then(|m| res.mean_color(m)))
    }

    /// The colour of the background a slide is drawn on, as `slide_backdrop` draws it: the slide's own background (layout and master backgrounds are in it
    /// when the file is read), else the last shape of the layout and the master that covers the slide (a full-slide rectangle or picture), else `None`.
    pub fn slide_backdrop_rgb(slide: &Slide, res: &Resources) -> Option<ibis_doc_model::Rgb> {
        if let Some(c) = Self::fill_rgb(&slide.background, res) {
            return Some(c);
        }
        let size = slide.size.unwrap_or(ibis_doc_model::EmuSize { width: 12_192_000, height: 6_858_000 });
        slide.shown_backdrop().iter().rev().filter(|s| s.frame.width * 10 >= size.width * 9 && s.frame.height * 10 >= size.height * 9).find_map(|s| match &s.kind {
            ibis_doc_model::ShapeKind::Auto(a) => Self::fill_rgb(&a.fill, res),
            ibis_doc_model::ShapeKind::Picture(p) => res.mean_color(p.media),
            _ => None,
        })
    }

    pub fn selected_shape(&self) -> Option<&Shape> {
        self.selection.and_then(|id| self.slide().shape(id))
    }

    /// The worksheet of the current page and the shape that holds it.
    pub fn current_sheet(&self) -> Option<(&Shape, &std::sync::Arc<Sheet>)> {
        sheet_of(self.slide())
    }

    /// The worksheet of the current slide, mutable.
    #[allow(dead_code)]
    pub(crate) fn current_sheet_mut(&mut self) -> Option<&mut Sheet> {
        let slide = self.current_slide;
        ibis_doc_model::sheet_command::sheet_mut(self.document.presentation_mut(), slide).ok()
    }

    /// The scrolled content of the workspace at the current zoom, as the
    /// open document's format lays it out (`FormatEditor::workspace_content`).
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn workspace_content(&self) -> Option<WorkspaceContent> {
        let ws = self.workspace_bounds?;
        Some(with_format!(self, workspace_content(self, ws.size)))
    }

    /// A page `page` big in a workspace `view` big: fitted into it (less the
    /// space `before` and `after` it on each axis, in pixels), or at the
    /// chosen zoom; in the top-left corner after `before` (`top_left`), or
    /// centred while it fits.
    pub fn page_content(&self, view: Size<Pixels>, page: ibis_doc_model::EmuSize, before: Point<f32>, after: Point<f32>, top_left: bool) -> WorkspaceContent {
        let (view_w, view_h) = (f32::from(view.width), f32::from(view.height));
        let scale = match self.zoom {
            Some(zoom) => zoom * self.px_per_inch_at_100() / ibis_doc_model::EMU_PER_INCH as f32,
            None => {
                let avail_w = (view_w - before.x - after.x).max(40.0);
                let avail_h = (view_h - before.y - after.y).max(40.0);
                (avail_w / page.width.max(1) as f32).min(avail_h / page.height.max(1) as f32)
            }
        };
        let slide_w = page.width as f32 * scale;
        let slide_h = page.height as f32 * scale;
        let content_w = view_w.max(slide_w + before.x + after.x);
        let content_h = view_h.max(slide_h + before.y + after.y);
        let slide_origin = if top_left {
            point(px(before.x), px(before.y))
        } else {
            point(px((content_w - slide_w) / 2.0), px((content_h - slide_h) / 2.0))
        };
        WorkspaceContent { size: size(px(content_w), px(content_h)), slide_origin, scale }
    }

    /// The margin kept around a slide: little when it is fitted.
    pub fn slide_margin(&self) -> f32 {
        if self.zoom.is_none() { FIT_MARGIN } else { WORKSPACE_MARGIN }
    }

    /// Where the slide sits in the window, as the workspace is scrolled.
    pub fn slide_layout(&self) -> Option<SlideLayout> {
        let ws = self.workspace_bounds?;
        let content = self.workspace_content()?;
        let origin = ws.origin + self.workspace_scroll.offset() + content.slide_origin;
        Some(SlideLayout { origin, scale: content.scale, mirror: self.mirror_span() })
    }

    /// Pixels per inch at 100%: a slide's, or a worksheet's (the screen's size
    /// only: a PDF and a print keep the real size).
    pub fn px_per_inch_at_100(&self) -> f32 {
        self.format_info().px_per_inch_at_100
    }

    /// The zoom shown, 1.0 being 100%.
    pub fn current_zoom(&self) -> f32 {
        self.zoom.or_else(|| self.slide_layout().map(|l| l.zoom(self.px_per_inch_at_100()))).unwrap_or(1.0)
    }

    /// Zoom to `zoom` (clamped to the range), or fit the slide with `None`.
    /// The point of the slide in the middle of the workspace stays there.
    pub fn set_zoom(&mut self, zoom: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom_at(zoom, None, window, cx);
    }

    /// Zoom as `set_zoom` does, keeping the point of the slide at `anchor`
    /// (from the workspace's top-left corner) where it is, or the one in the
    /// middle of the workspace with `None`.
    pub(crate) fn set_zoom_at(&mut self, zoom: Option<f32>, anchor: Option<Point<Pixels>>, _: &mut Window, cx: &mut Context<Self>) {
        let zoom = zoom.map(|z| z.clamp(MIN_ZOOM, MAX_ZOOM));
        let before = self.workspace_content();
        self.zoom = zoom;
        let offset = match (zoom, before, self.workspace_content(), self.workspace_bounds) {
            (Some(_), Some(before), Some(after), Some(ws)) => {
                let old = self.workspace_scroll.offset();
                let anchor = anchor.unwrap_or(point(ws.size.width / 2.0, ws.size.height / 2.0));
                let ratio = after.scale / before.scale;
                let axis = |anchor: Pixels, view: Pixels, old: Pixels, before_origin: Pixels, after_origin: Pixels, content: Pixels| {
                    let f = f32::from;
                    px(zoom_axis_offset(f(anchor), f(view), f(old), f(before_origin), f(after_origin), ratio, f(content)))
                };
                let y = with_format!(self, zoom_scroll_y(self, &before, &after, old.y, ws.size.height, anchor.y))
                    .unwrap_or_else(|| axis(anchor.y, ws.size.height, old.y, before.slide_origin.y, after.slide_origin.y, after.size.height));
                // A sheet that runs right to left keeps its distance from the right end (column A), not the pixels: the content frame just laid out at the new zoom (`after`) has put the window where that is.
                let x = if self.mirror_span().is_some() { old.x } else { axis(anchor.x, ws.size.width, old.x, before.slide_origin.x, after.slide_origin.x, after.size.width) };
                point(x, y)
            }
            // Fitting a document keeps its place: only the sideways
            // scrolling goes, as the pages then fit across.
            (None, Some(before), Some(after), Some(ws)) => {
                let old = self.workspace_scroll.offset().y;
                match with_format!(self, zoom_scroll_y(self, &before, &after, old, ws.size.height, ws.size.height / 2.0)) {
                    Some(y) => point(px(0.0), y),
                    None => Point::default(),
                }
            }
            _ => Point::default(),
        };
        self.workspace_scroll.set_offset(offset);
        with_format!(self, zoom_set(self, zoom));
        // What the window is zoomed to is kept for the next file and written to this one when it is saved (GitHub issue #237).
        if self.document.presentation().workbook.is_none() {
            remember_zoom(zoom);
            self.document.presentation_mut().view_zoom = zoom.map(|z| (z * 100.0).round() as u16);
        }
        cx.notify();
    }

    /// The wheel over the workspace with the zoom modifier held (see
    /// `wheel_zooms`) zooms about the pointer: in with the wheel turned up
    /// (away from you), a notch by `WHEEL_ZOOM_STEP`, a trackpad smoothly.
    /// Whether the wheel was taken for zooming.
    pub(crate) fn on_wheel_zoom(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.dialog.active && self.dialog.bounds.is_some_and(|b| b.contains(&event.position)) { return false; }
        if !wheel_zooms(&event.modifiers, zoom_modifier_is_mac()) || !self.has_document {
            return false;
        }
        let Some(ws) = self.workspace_bounds else { return false };
        if !ws.contains(&event.position) { return false; }
        let factor = match event.delta {
            // A notch at a time: some systems send several lines for one.
            ScrollDelta::Lines(delta) if delta.y > 0.0 => WHEEL_ZOOM_STEP,
            ScrollDelta::Lines(delta) if delta.y < 0.0 => 1.0 / WHEEL_ZOOM_STEP,
            ScrollDelta::Lines(_) => 1.0,
            ScrollDelta::Pixels(delta) => 2f32.powf(f32::from(delta.y) / WHEEL_ZOOM_DOUBLING),
        };
        if factor != 1.0 {
            let anchor = event.position - ws.origin;
            self.set_zoom_at(Some(self.current_zoom() * factor), Some(anchor), window, cx);
        }
        true
    }

    /// A pinch gesture on a trackpad over the workspace zooms about the pointer:
    /// in (pinch out, fingers moving apart) increases zoom, out (pinch in) decreases zoom.
    /// Returns whether the pinch event was handled.
    pub(crate) fn on_pinch_zoom(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Over a dialog the pinch is the dialog's (the medical image's picture zooms with it).
        if self.dialog.active && self.dialog.bounds.is_some_and(|b| b.contains(&event.position)) { return false; }
        if !self.has_document {
            return false;
        }
        let Some(ws) = self.workspace_bounds else { return false };
        if !ws.contains(&event.position) { return false; }
        let factor = 1.0 + event.delta;
        if factor > 0.0 && factor != 1.0 {
            let anchor = event.position - ws.origin;
            self.set_zoom_at(Some(self.current_zoom() * factor), Some(anchor), window, cx);
        }
        true
    }


    /// Zoom in (`grow`) or out by one step of the status bar's − / + buttons.
    pub(crate) fn step_zoom(&mut self, grow: bool, window: &mut Window, cx: &mut Context<Self>) {
        let zoom = self.current_zoom();
        let zoom = if grow { zoom * ZOOM_STEP } else { zoom / ZOOM_STEP };
        self.set_zoom(Some(zoom), window, cx);
    }

    /// Open the Zoom dialog (the shared modal dialog: `zoom_panel_if_open`).
    pub fn open_zoom_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_text_edit(window, cx);
        if self.dialog.active {
            self.close_dialog(window, cx);
        }
        let percent = (self.current_zoom() * 100.0).round() as u32;
        self.zoom_dialog_input.update(cx, |input, cx| input.set_value(percent.to_string(), window, cx));
        self.zoom_dialog_open = true;
        self.sidebar_open = true;
        self.zoom_dialog_input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Apply the zoom specified in the zoom dialog.
    pub fn apply_zoom_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.zoom_dialog_input.read(cx).value().to_string();
        self.close_dialog(window, cx);
        if let Some(percent) = parse_percent(&text) {
            let clamped = (percent / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
            self.set_zoom(Some(clamped), window, cx);
        }
    }

    /// Set zoom to fit to window from the zoom dialog.
    pub fn fit_zoom_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        self.set_zoom(None, window, cx);
    }

    /// The Zoom dialog's panel: the presets, the fit button and the percent, with OK and Cancel.
    pub(crate) fn zoom_panel_if_open(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        if !self.zoom_dialog_open { return None; }
        let theme = cx.theme();
        let current_val = self.zoom_dialog_input.read(cx).value().to_string();
        let is_fit = self.zoom.is_none();
        let chip = |id: SharedString, label: SharedString, selected: bool| {
            div().id(id).px_3().py_1p5().rounded_sm().border_1()
                .border_color(if selected { theme.primary } else { theme.border })
                .bg(if selected { theme.accent } else { theme.background })
                .cursor_pointer().text_sm()
                .text_color(if selected { theme.primary } else { theme.foreground })
                .child(label)
        };
        let presets = [400, 200, 100, 66, 50, 33].into_iter().map(|pct: u32| {
            chip(format!("zoom-preset-{pct}").into(), format!("{pct}%").into(), !is_fit && current_val.trim() == pct.to_string())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.zoom_dialog_input.update(cx, |inp, cx| inp.set_value(pct.to_string(), window, cx));
                    cx.notify();
                }))
        });
        let fit = chip("zoom-preset-fit".into(), crate::i18n::text("zoom.dialog.fit"), is_fit)
            .on_click(cx.listener(|this, _, window, cx| this.fit_zoom_dialog(window, cx)));
        let body = crate::chrome::panel_form()
            .child(v_flex().gap_2()
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(crate::i18n::text("zoom.dialog.presets")))
                .child(h_flex().flex_wrap().gap_2().children(presets).child(fit)))
            .child(crate::chrome::text_field_row(crate::i18n::text("zoom.dialog.percent"),
                crate::chrome::transient_text_field(&self.zoom_dialog_input).width(px(80.))));
        let actions = crate::chrome::action_bar()
            .action(crate::chrome::ActionDefinition::new("zoom-dialog-ok", crate::i18n::text("shell.action.ok"), crate::chrome::ActionButtonKind::Primary)
                .on_click(cx.listener(|this, _, window, cx| this.apply_zoom_dialog(window, cx))))
            .action(crate::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(crate::i18n::text("zoom.dialog.title"), body.into_any_element(), actions))
    }

    /// Open a new window duplicating current presentation or open path.
    pub fn new_window(&mut self, cx: &mut App) {
        let document_memory=self.document_memory.clone();


        #[cfg(not(target_family = "wasm"))]
        let protection_password = self.protection_password.clone();
        let jtd_original = self.jtd_original.clone();
        let jtd_gallery = self.jtd_gallery;
        let jtd_gallery_body = self.jtd_gallery_body.clone();
        let jtd_thumbnail = self.jtd_thumbnail;
        let jtd_thumbnail_previous = self.jtd_thumbnail_previous.clone();
        #[cfg(not(target_family = "wasm"))]
        let jtd_source_path = self.jtd_source_path.clone();
        if self.format_info().several_windows.is_some() {
            // The same file in another window: the two share the document and the file's id.
            let file_id = if self.file_id == 0 {
                let id = NEXT_FILE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.file_id = id;
                id
            } else {
                self.file_id
            };
            let pres = self.presentation().clone();
            let doc = self.document.clone();
            let name = self.file_name.clone().unwrap_or_else(|| crate::i18n::text(self.format_info().untitled_key).into());
            let path = self.file_path();
            let source = self.source.clone();
            let current = self.current_slide;
            let current_zoom = self.zoom;
            let existing_count = Self::count_matching_windows(file_id, cx) + 1;
            if self.window_number.is_none() {
                self.window_number = Some(1);
            }
            let new_num = existing_count + 1;
            crate::app::open_window_with(cx, move |editor, window, cx| {
                editor.load(pres, name.clone(), window, cx);
                editor.document = doc;
                editor.document_memory=document_memory.clone();
                editor.set_file_path(path);
                editor.source = source;

                #[cfg(not(target_family = "wasm"))]
                { editor.protection_password = protection_password; }
                editor.jtd_original = jtd_original;
                editor.jtd_gallery = jtd_gallery;
                editor.jtd_gallery_body = jtd_gallery_body;
                editor.jtd_thumbnail = jtd_thumbnail;
                editor.jtd_thumbnail_previous = jtd_thumbnail_previous;
                #[cfg(not(target_family = "wasm"))]
                { editor.jtd_source_path = jtd_source_path; }
                editor.file_id = file_id;
                editor.window_number = Some(new_num);
                editor.current_slide = current;
                editor.zoom = current_zoom;
                with_format!(editor, relayout_if_changed(editor));
                let title = format!("{name}:{new_num}");
                window.set_window_title(&editor.window_title_of(&title));
            });
        } else if let Some(path) = self.file_path() {
            let slide = self.presentation().slide_index(self.current_slide).map(|i| i + 1);
            crate::app::open_window_with(cx, move |editor, window, cx| {
                #[cfg(not(target_family = "wasm"))]
                editor.open_path(path, slide, window, cx);
                #[cfg(target_family = "wasm")]
                let _ = (editor, path, slide, window, cx);
            });
        } else {
            let pres = self.presentation().clone();
            let name = self.file_name.clone().unwrap_or_else(|| crate::i18n::text("file.new.presentation").into());
            let current = self.current_slide;
            crate::app::open_window_with(cx, move |editor, window, cx| {
                editor.load(pres, name, window, cx);
                editor.current_slide = current;
            });
        }
    }

    /// The file's path (always `None` in the browser).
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

    /// Remember the file's path (nothing in the browser).
    pub fn set_file_path(&mut self, path: Option<std::path::PathBuf>) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.document.set_file(path.as_ref().map(|p| p.to_string_lossy().into_owned()));
            // Another app changing the file is watched for (shell/file_watch.rs); what it is now is what this window has.
            if let Some(path) = &path {
                self.watch.known = crate::file_watch::DiskStamp::stat(path);
                crate::file_watch::watch(path);
            }
            self.file_read_only = path.as_ref().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.permissions().readonly()));
            self.path = path;
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = path;
        }
    }

    /// The other windows that show the file `file_id`.
    pub(crate) fn find_other_matching_windows(
        file_id: u64,
        my_entity_id: gpui::EntityId,
        cx: &mut App,
    ) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
        if file_id == 0 {
            return Vec::new();
        }
        let mut matching = Vec::new();
        for &w in &cx.windows() {
            if let Some(root) = w.downcast::<gpui_kit::component::Root>() {
                if let Ok(Some(entity)) = root.update(cx, |root, _, app| {
                    if let Ok(entity) = root.view().clone().downcast::<BaseEditor>() {
                        if entity.entity_id() != my_entity_id && entity.read(app).file_id == file_id {
                            return Some(entity);
                        }
                    }
                    None
                }) {
                    matching.push((w, entity));
                }
            }
        }
        matching
    }

    /// Every window that shows the file `file_id`.
    pub fn find_matching_windows(file_id: u64, cx: &mut App) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
        if file_id == 0 {
            return Vec::new();
        }
        let mut matching = Vec::new();
        for &w in &cx.windows() {
            if let Some(root) = w.downcast::<gpui_kit::component::Root>() {
                if let Ok(Some(entity)) = root.update(cx, |root, _, app| {
                    if let Ok(entity) = root.view().clone().downcast::<BaseEditor>() {
                        if entity.read(app).file_id == file_id {
                            return Some(entity);
                        }
                    }
                    None
                }) {
                    matching.push((w, entity));
                }
            }
        }
        matching
    }

    pub(crate) fn count_matching_windows(file_id: u64, cx: &mut App) -> usize {
        Self::find_matching_windows(file_id, cx).len()
    }

    /// The numbers of the windows on one file (`Book1:1`, `Book1:2`; none when one window is left).
    pub(crate) fn renumber_windows(file_id: u64, cx: &mut App) {
        if file_id == 0 {
            return;
        }
        let matching = Self::find_matching_windows(file_id, cx);
        let count = matching.len();
        for (i, (w, editor_entity)) in matching.into_iter().enumerate() {
            let num = if count > 1 { Some(i + 1) } else { None };
            let _ = w.update(cx, |_, window, app| {
                editor_entity.update(app, |editor, cx| {
                    editor.window_number = num;
                    let title = editor.display_title_formatted();
                    window.set_window_title(&editor.window_title_of(&title));
                    cx.notify();
                    window.refresh();
                });
            });
        }
    }

    /// The window's title for the name `shown`: the name, 読み取り専用 when the file has the read-only attribute (Word, Excel and PowerPoint put it after the name, `tasks/doc/test-design/issue-331-view-no-marks.md`),
    /// then ibisOffice. The one place that makes it: every `set_window_title` for a file goes through here.
    pub fn window_title_of(&self, shown: &str) -> String {
        if self.file_read_only {
            format!("{shown} - {} - ibisOffice", crate::i18n::text("shell.infobar.host.readonly.title"))
        } else {
            format!("{shown} - ibisOffice")
        }
    }

    /// The title again, after the file's attribute is known (`set_file_path`).
    pub fn refresh_window_title(&self, window: &mut Window) {
        window.set_window_title(&self.window_title_of(&self.display_title_formatted()));
    }

    pub fn display_title_formatted(&self) -> String {
        let base = self.file_name.as_ref().map(|s| s.to_string()).unwrap_or_else(|| crate::i18n::text(self.format_info().untitled_key).to_string());
        // Only a window that shares its file with another has a number.
        if let Some(num) = self.window_number {
            return format!("{base}:{num}");
        }
        base
    }

    /// The model changed in this window: the other windows on the same file take it (`FormatEditor::model_from_peer`).
    pub fn sync_peers(&self, cx: &mut Context<Self>) {
        if self.format_info().several_windows.is_none() || self.file_id == 0 {
            return;
        }
        let my_id = self.file_id;
        let my_entity_id = cx.entity_id();
        let doc = self.document.clone();
        for &w in &cx.windows() {
            if let Some(root) = w.downcast::<gpui_kit::component::Root>() {
                if let Ok(root_ref) = root.read(cx) {
                    if let Ok(peer_entity) = root_ref.view().clone().downcast::<BaseEditor>() {
                        if peer_entity.entity_id() == my_entity_id {
                            continue;
                        }
                        let _ = w.update(cx, |_, window, app| {
                            peer_entity.update(app, |peer, cx| {
                                if peer.file_id == my_id {
                                    peer.document = doc.clone();
                                    with_format!(peer, model_from_peer(peer));
                                    cx.notify();
                                    window.refresh();
                                }
                            });
                        });
                    }
                }
            }
        }
    }

    /// The other windows of the format `kind`, for 並べて比較: those on the file `file_id` if there are any, else those on other files.
    pub(crate) fn find_other_windows_of(
        my_entity_id: gpui::EntityId,
        kind: ibis_formats::Kind,
        file_id: u64,
        cx: &mut App,
    ) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
        let mut same = Vec::new();
        let mut different = Vec::new();
        for &w in &cx.windows() {
            if let Some(root) = w.downcast::<gpui_kit::component::Root>() {
                if let Ok(Some((entity, is_same))) = root.update(cx, |root, _, app| {
                    if let Ok(entity) = root.view().clone().downcast::<BaseEditor>() {
                        if entity.entity_id() != my_entity_id && entity.read(app).kind() == kind {
                            let is_same = file_id != 0 && entity.read(app).file_id == file_id;
                            return Some((entity, is_same));
                        }
                    }
                    None
                }) {
                    if is_same {
                        same.push((w, entity));
                    } else {
                        different.push((w, entity));
                    }
                }
            }
        }
        if !same.is_empty() {
            same
        } else {
            different
        }
    }

    pub fn toggle_view_side_by_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.side_by_side {
            self.side_by_side = false;
            self.sync_scrolling = false;
            if let Some((_, peer_entity)) = self.side_by_side_peer.take() {
                let _ = peer_entity.update(cx, |peer, cx| {
                    peer.side_by_side = false;
                    peer.sync_scrolling = false;
                    peer.side_by_side_peer = None;
                    cx.notify();
                });
            }
            cx.notify();
            return;
        }

        let my_id = cx.entity_id();
        let other = Self::find_other_windows_of(my_id, self.kind(), self.file_id, cx);
        let Some((peer_window_handle, peer_entity)) = other.first().cloned() else {
            return;
        };

        let my_handle = window.window_handle();
        let my_entity = cx.entity();
        self.side_by_side = true;
        self.sync_scrolling = true;
        self.side_by_side_peer = Some((peer_window_handle, peer_entity.clone()));
        self.last_synced_scroll.set(self.workspace_scroll.offset());

        let _ = peer_entity.update(cx, |peer, cx| {
            peer.side_by_side = true;
            peer.sync_scrolling = true;
            peer.side_by_side_peer = Some((my_handle, my_entity));
            peer.last_synced_scroll.set(peer.workspace_scroll.offset());
            cx.notify();
        });

        Self::arrange_side_by_side_windows(self.compares_left_right(), window, peer_window_handle, cx);
        cx.notify();
    }

    /// 並べて比較 puts the two windows left and right (`FormatInfo::several_windows`), not one over the other.
    fn compares_left_right(&self) -> bool {
        self.format_info().several_windows.as_ref().is_some_and(|w| w.compare_left_right)
    }

    pub(crate) fn arrange_side_by_side_windows(
        left_right: bool,
        window: &mut Window,
        peer_handle: AnyWindowHandle,
        cx: &mut App,
    ) {
        let (screen_w, screen_h) = cx
            .primary_display()
            .map(|d| {
                let b = d.visible_bounds();
                (f32::from(b.size.width), f32::from(b.size.height))
            })
            .unwrap_or((1280.0, 800.0));
        let (tile_w, tile_h) = if left_right {
            ((screen_w / 2.0).max(400.0), screen_h)
        } else {
            (screen_w, (screen_h / 2.0).max(200.0))
        };
        window.resize(size(px(tile_w), px(tile_h)));
        window.bounds_changed(cx);
        let _ = peer_handle.update(cx, |_, w, cx| {
            w.resize(size(px(tile_w), px(tile_h)));
            w.bounds_changed(cx);
        });
    }

    pub fn reset_side_by_side_positions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.side_by_side {
            return;
        }
        let peer_opt = self.side_by_side_peer.clone();
        if let Some((peer_handle, _)) = peer_opt {
            if !cx.windows().contains(&peer_handle) {
                self.side_by_side = false;
                self.sync_scrolling = false;
                self.side_by_side_peer = None;
                return;
            }
            Self::arrange_side_by_side_windows(self.compares_left_right(), window, peer_handle, cx);
            cx.notify();
        }
    }

    pub fn toggle_sync_scrolling(&mut self, cx: &mut Context<Self>) {
        if !self.side_by_side {
            return;
        }
        self.sync_scrolling = !self.sync_scrolling;
        let new_val = self.sync_scrolling;
        self.last_synced_scroll.set(self.workspace_scroll.offset());
        let peer_opt = self.side_by_side_peer.clone();
        if let Some((peer_handle, peer_entity)) = peer_opt {
            if !cx.windows().contains(&peer_handle) {
                self.side_by_side = false;
                self.sync_scrolling = false;
                self.side_by_side_peer = None;
                return;
            }
            let _ = peer_entity.update(cx, |peer, cx| {
                peer.sync_scrolling = new_val;
                peer.last_synced_scroll.set(peer.workspace_scroll.offset());
                cx.notify();
            });
        }
        cx.notify();
    }

    pub(crate) fn sync_scroll_to_peer(&mut self, cx: &mut Context<Self>) {
        if !self.sync_scrolling || self.is_syncing_scroll.get() {
            return;
        }
        let peer_opt = self.side_by_side_peer.clone();
        let Some((peer_handle, peer_entity)) = peer_opt else {
            self.side_by_side = false;
            self.sync_scrolling = false;
            return;
        };
        if !cx.windows().contains(&peer_handle) {
            self.side_by_side = false;
            self.sync_scrolling = false;
            self.side_by_side_peer = None;
            return;
        }
        let cur_offset = self.workspace_scroll.offset();
        let last_offset = self.last_synced_scroll.get();
        let delta = point(cur_offset.x - last_offset.x, cur_offset.y - last_offset.y);
        if delta.x == px(0.0) && delta.y == px(0.0) {
            return;
        }
        self.last_synced_scroll.set(cur_offset);
        let _ = peer_entity.update(cx, |peer, cx| {
            if peer.is_syncing_scroll.get() {
                return;
            }
            peer.is_syncing_scroll.set(true);
            let peer_cur = peer.workspace_scroll.offset();
            let peer_new = point(peer_cur.x + delta.x, peer_cur.y + delta.y);
            peer.workspace_scroll.set_offset(peer_new);
            peer.clamp_workspace_scroll();
            peer.last_synced_scroll.set(peer.workspace_scroll.offset());
            peer.is_syncing_scroll.set(false);
            cx.notify();
        });
    }

    pub fn scroll_workspace_by(&mut self, delta: Point<Pixels>, cx: &mut Context<Self>) {
        let cur = self.workspace_scroll.offset();
        self.workspace_scroll.set_offset(point(cur.x + delta.x, cur.y + delta.y));
        self.clamp_workspace_scroll();
        // Only two windows put side by side scroll together (`toggle_view_side_by_side`).
        if self.sync_scrolling {
            self.sync_scroll_to_peer(cx);
        }
        cx.notify();
    }

    /// The message box button the keyboard is on (0 is the first button).
    pub fn message_box_focus(&self) -> usize { self.msgbox.focus() }
    pub fn close_save_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        // キャンセル also gives up the ⌘Q that asked (K0150: a Mac's app ends with its last window only when a quit is waiting for the answers).
        crate::app::cancel_pending_quit();
        self.save_confirm_dialog_open = false;
        self.host.after_confirm = None;
        self.close_window_after_confirm = false;
        cx.notify();
    }

    /// The file is on the disk (「Office で開く」, which only macOS and Windows have: the title row's button and the Window
    /// menu's line).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn has_file_on_disk(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            self.path.as_ref().is_some_and(|p| p.exists())
        }
        #[cfg(target_family = "wasm")]
        {
            false
        }
    }

    pub(crate) fn office_app_name(&self) -> &'static str {
        self.format_info().office.name
    }

    pub(crate) fn office_setting_key(&self) -> &'static str {
        self.format_info().office.setting_key
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn detect_office_app_path(&self) -> Option<std::path::PathBuf> {
        let key = self.office_setting_key();
        if let Some(saved) = crate::settings::get(key) {
            let p = std::path::PathBuf::from(&saved);
            if p.exists() {
                return Some(p);
            }
        }
        #[cfg(target_os = "macos")]
        {
            let bundle_name = self.format_info().office.bundle;
            let mut candidates = vec![std::path::PathBuf::from("/Applications").join(bundle_name)];
            if let Some(home) = std::env::var_os("HOME") {
                candidates.push(std::path::PathBuf::from(home).join("Applications").join(bundle_name));
            }
            for cand in candidates {
                if cand.exists() {
                    if let Some(s) = cand.to_str() {
                        crate::settings::set(key, s);
                    }
                    return Some(cand);
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            let exe_name = self.format_info().office.exe;
            let mut roots = vec![
                std::path::PathBuf::from(r"C:\Program Files"),
                std::path::PathBuf::from(r"C:\Program Files (x86)"),
            ];
            for env_var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
                if let Some(val) = std::env::var_os(env_var) {
                    let p = std::path::PathBuf::from(val);
                    if !roots.contains(&p) {
                        roots.push(p);
                    }
                }
            }
            for root in roots {
                for sub in [r"Microsoft Office\root\Office16", r"Microsoft Office\Office16", r"Microsoft Office\Office15"] {
                    let cand = root.join(sub).join(exe_name);
                    if cand.exists() {
                        if let Some(s) = cand.to_str() {
                            crate::settings::set(key, s);
                        }
                        return Some(cand);
                    }
                }
            }
        }
        None
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn launch_office_app(&self, app_path: &std::path::Path) {
        // Through the gate: a scenario that presses Word で開く opens no Word (external.rs).
        if !crate::external::may_launch(|| format!("{} {}", app_path.display(), self.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default())) {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let is_bundle = app_path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
            let mut cmd = if is_bundle {
                let mut c = std::process::Command::new("open"); // gesture-ok: the menu command that opens the file in Word, not a press handler
                c.arg("-a").arg(app_path);
                c
            } else {
                std::process::Command::new(app_path) // gesture-ok: same menu command
            };
            if let Some(doc_path) = &self.path {
                cmd.arg(doc_path);
            }
            let _ = cmd.spawn();
        }
        #[cfg(target_os = "windows")]
        {
            let mut cmd = std::process::Command::new(app_path); // gesture-ok: same menu command
            if let Some(doc_path) = &self.path {
                cmd.arg(doc_path);
            }
            let _ = cmd.spawn();
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = app_path;
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn open_in_office_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_file_on_disk() {
            return;
        }
        self.commit_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            if let Some(app_path) = self.detect_office_app_path() {
                self.launch_office_app(&app_path);
            } else {
                self.office_path_confirm_dialog_open = true;
                cx.notify();
            }
        }
    }

    pub(crate) fn close_office_path_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        self.office_path_confirm_dialog_open = false;
        cx.notify();
    }

    pub(crate) fn confirm_office_path_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.office_path_confirm_dialog_open = false;
        cx.notify();
        #[cfg(target_family = "wasm")]
        let _ = window;
        #[cfg(not(target_family = "wasm"))]
        {
            let key = self.office_setting_key();
            #[cfg(target_os = "macos")]
            let extensions = vec!["app".to_string()];
            #[cfg(target_os = "windows")]
            let extensions = vec!["exe".to_string()];
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let extensions: Vec<String> = Vec::new();
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                extensions,
                multiple: false,
                prompt: Some(crate::i18n::text("_shell.open").into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                this.update_in(cx, |this, _, _| {
                    if let Some(s) = path.to_str() {
                        crate::settings::set(key, s);
                    }
                    this.launch_office_app(&path);
                })
                .ok();
            })
            .detach();
        }
    }

    pub(crate) fn render_office_path_confirm_dialog(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = crate::i18n::text("window.open-in-office.confirm-title");
        let message = crate::i18n::format("window.open-in-office.specify-path", &[("app", &self.office_app_name())]);
        use crate::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        // The shared message box and action bar (Alt access keys, the primary button first, Cancel last).
        let actions = action_bar()
            .action(ActionDefinition::new("office-path-confirm-ok", "OK", ActionButtonKind::Primary)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_office_path_dialog(window, cx))))
            .action(ActionDefinition::new("office-path-confirm-cancel", crate::i18n::text("_shell.cancel"), ActionButtonKind::Normal)
                .on_click(cx.listener(|this, _, _, cx| this.close_office_path_confirm_dialog(cx))));
        super::message_box::message_box("office-path-confirm-dialog-backdrop", title.into(), message.into(), actions, &self.msgbox, false, cx)
    }

    pub fn confirm_save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_confirm_dialog_open = false;
        // Closed only once the file is written: a new file asks where first, and a cancelled or failed save keeps it open.
        self.save_then(window, cx, |this, window, cx| this.finish_close_after_confirm(window, cx));
    }

    pub fn confirm_discard_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preserve_or_cleanup_autorecover_on_discard();
        self.finish_close_after_confirm(window, cx);
    }

    pub(crate) fn render_save_confirm_dialog(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.file_name.as_ref().map(|s| s.to_string()).unwrap_or_else(|| crate::i18n::text(self.format_info().untitled_key).to_string());
        let message = crate::i18n::text("fix.editor.do-you-want-save-changes");

        use crate::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        // The shared message box and action bar: the buttons get their Alt access keys there (shell/access_key.rs).
        // The order is 保存, キャンセル, 保存しない (user decision 2026-11-12): 保存 is the primary button (Enter presses it,
        // shell/dialog.rs `dialog_key`), and 保存しない, which loses the changes, is the destructive (red) one.
        let actions = action_bar()
            .action(ActionDefinition::new("save-confirm-save", crate::i18n::text("_shell.save"), ActionButtonKind::Primary)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_save_and_close(window, cx))))
            .action(ActionDefinition::new("save-confirm-cancel", crate::i18n::text("_shell.cancel"), ActionButtonKind::Normal)
                .on_click(cx.listener(|this, _, _, cx| this.close_save_confirm_dialog(cx))))
            .action(ActionDefinition::new("save-confirm-discard", crate::i18n::text("fix.editor.don-t-save"), ActionButtonKind::Destructive)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_discard_and_close(window, cx))));
        super::message_box::message_box("save-confirm-dialog-backdrop", name.into(), message, actions, &self.msgbox, true, cx)
    }

    /// Arrange all open windows across the screen evenly.
    pub fn arrange_all_windows(window: Option<&mut Window>, cx: &mut App) {
        let current = window.map(|w| {
            let h = w.window_handle();
            (w, h)
        });
        Self::arrange_windows_impl(crate::arrange_kind::ArrangeKind::Tiled, current, None, cx);
    }

    /// Cascade all open windows.
    pub(crate) fn cascade_windows(window: Option<&mut Window>, cx: &mut App) {
        let current = window.map(|w| {
            let h = w.window_handle();
            (w, h)
        });
        Self::arrange_windows_impl(crate::arrange_kind::ArrangeKind::Cascade, current, None, cx);
    }

    /// Keep the status bar's slider on the zoom shown, which changes with
    /// the window size while the slide is fitted.
    /// The zoom slider's value now (for the scenarios).
    pub fn zoom_slider_percent(&self, cx: &App) -> f32 {
        self.zoom_slider.read(cx).value().end()
    }

    fn sync_zoom_slider(&self, window: &mut Window, cx: &mut Context<Self>) {
        let percent = (self.current_zoom() * 100.0).clamp(MIN_ZOOM * 100.0, MAX_ZOOM * 100.0);
        // Setting the value notifies; only a real change may, or render would repeat.
        if (self.zoom_slider.read(cx).value().end() - percent).abs() > 0.01 {
            self.zoom_slider.update(cx, |slider, cx| slider.set_value(percent, window, cx));
        }
    }

    /// Whether the slide is taller than the workspace, so it scrolls vertically.
    fn slide_overflows_vertically(&self) -> bool {
        match (self.workspace_content(), self.workspace_bounds) {
            (Some(content), Some(ws)) => content.size.height > ws.size.height + px(0.5),
            _ => false,
        }
    }

    /// Keep the workspace's scrolling within the current content.
    pub fn clamp_workspace_scroll(&self) {
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else { return };
        let offset = self.workspace_scroll.offset();
        let clamp = |v: Pixels, view: Pixels, content: Pixels| {
            px(f32::from(v).clamp(f32::from(view - content).min(0.0), 0.0))
        };
        self.workspace_scroll.set_offset(point(
            clamp(offset.x, ws.size.width, content.size.width),
            clamp(offset.y, ws.size.height, content.size.height),
        ));
    }

    /// The span of x (EMU) a sheet that runs right to left is shown turned over in (the columns in `sheet_view::canvas_size`: column A at the right end), or `None`:
    /// the screens' shapes, charts and pictures, the pointer and the drags go through this one (`mirror_frame`, `SlideLayout::to_emu`, `gesture_preview`). Only such a sheet has one.
    pub fn mirror_span(&self) -> Option<(i64, i64)> {
        let (shape, sheet) = self.current_sheet()?;
        let right = self.resources.sheet_page_width.get();
        (sheet.right_to_left && right > shape.frame.x).then_some((shape.frame.x, right))
    }

    /// `frame` (in the page's own x) where it is shown: turned over in `mirror_span`; the shape itself, its text and its picture, are not.
    pub fn mirror_frame(&self, frame: EmuRect) -> EmuRect {
        let Some((left, right)) = self.mirror_span() else { return frame };
        let dir = ibis_office_base::text_direction::Direction::RightToLeft;
        EmuRect::new(left + dir.span_left_i64(frame.x - left, frame.width, right - left), frame.y, frame.width, frame.height)
    }

    /// The frame to draw for `shape`, including an in-progress drag, where it is shown (turned over in a sheet that runs right to left).
    pub fn display_frame(&self, shape: &Shape) -> EmuRect {
        let (Some(Drag::Shape(drag)), Some(layout)) = (&self.drag, self.slide_layout()) else { return self.mirror_frame(shape.frame) };
        let frame = self.gesture_preview(drag, shape, &|d| layout.to_emu_len(d), self.shape_edit.shift).0;
        // A sheet's shapes stay in its quadrant.
        self.mirror_frame(EmuRect::new(frame.x.max(0), frame.y.max(0), frame.width, frame.height))
    }

    /// The rotation to draw `shape` with, including an in-progress drag.
    pub fn display_rotation(&self, shape: &Shape) -> i32 {
        let (Some(Drag::Shape(drag)), Some(layout)) = (&self.drag, self.slide_layout()) else { return shape.rotation };
        self.gesture_preview(drag, shape, &|d| layout.to_emu_len(d), self.shape_edit.shift).1
    }

    /// The rubber band of a text box being drawn.
    pub fn creation_rect(&self) -> Option<EmuRect> {
        let Some(Drag::Create { start, current }) = self.drag.clone() else { return None };
        let layout = self.slide_layout()?;
        Some(EmuRect::from_corners(layout.to_emu(start), layout.to_emu(current)))
    }

    // ----- Document edits ------------------------------------------------

    pub fn execute(&mut self, commands: Vec<Command>, cx: &mut Context<Self>) {
        let is_admin = commands.iter().all(|c| matches!(c, Command::SetMarkAsFinal { .. } | Command::SetReadOnlyRecommended { .. } | Command::SetModifyVerifier { .. }));
        if !is_admin && self.pages_are_slides() {
            if with_format!(self, edit_blocked_by_file(self)) {
                log::warn!("edit rejected: presentation is marked as final");
                return;
            }
            if self.is_pptx_read_only_blocked() {
                log::warn!("edit rejected: presentation is read-only (recommended, or locked by a password)");
                return;
            }
        }
        if let Err(err) = self.document.execute(commands) {
            log::warn!("edit rejected: {err}");
        }
        self.fix_selection();
        self.sync_peers(cx);
        cx.notify();
    }

    /// THE way to change the page shown (the sheet, the slide). Assigning `current_slide` directly is forbidden outside this and
    /// loading (`crates/ibis-office-xlsx/src/tests/active_sheet_rule.rs` fails otherwise): the format's `page_changed` saves what the page
    /// left keeps (a worksheet's scroll, by its stable `SlideId`) and restores the new page's, whatever caused the change (a tab, the
    /// keys, a deleted or moved or inserted sheet, undo or redo, a jump from a panel, a search).
    pub fn set_current_slide(&mut self, to: SlideId) {
        let from = self.current_slide;
        self.current_slide = to;
        if from != to {
            with_format!(self, page_changed(self, from, to));
        }
    }

    /// Drop references to shapes or slides that an undo or redo removed.
    pub fn fix_selection(&mut self) {
        if self.presentation().slide(self.current_slide).is_none() {
            let preferred = with_format!(self, page_when_current_gone(self))
                .filter(|&id| self.presentation().slide(id).is_some());
            let target = preferred
                .or_else(|| {
                    self.presentation()
                        .workbook
                        .as_ref()
                        .and_then(|w| w.sheets.iter().find_map(|s| s.slide))
                })
                .unwrap_or(self.presentation().slides[0].id);
            self.set_current_slide(target);
        }
        if let Some(id) = self.selection {
            if self.slide().shape(id).is_none() {
                self.selection = None;
            }
        }
    }

    /// 表示 > カラー/白黒 (ColorMode: Color, Grayscale, HighContrast)
    pub fn color_mode(&self) -> crate::render::ColorMode {
        self.resources.color_mode
    }

    pub fn set_color_mode(&mut self, mode: crate::render::ColorMode, cx: &mut Context<Self>) {
        if self.resources.color_mode != mode {
            self.resources.color_mode = mode;
            cx.notify();
        }
    }

    pub fn toggle_high_contrast(&mut self, cx: &mut Context<Self>) {
        let next = if self.resources.color_mode == crate::render::ColorMode::HighContrast {
            crate::render::ColorMode::Color
        } else {
            crate::render::ColorMode::HighContrast
        };
        self.set_color_mode(next, cx);
    }

    pub fn is_high_contrast(&self) -> bool {
        self.resources.color_mode == crate::render::ColorMode::HighContrast
    }

    pub fn is_grayscale(&self) -> bool {
        self.resources.color_mode == crate::render::ColorMode::Grayscale
    }

    pub fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return;
        }
        self.commit_edit(window, cx);
        let (order, was) = (self.presentation().slides.iter().map(|s| s.id).collect::<Vec<_>>(), self.current_slide);
        self.document.undo();
        // Undoing the creation of the sheet being shown leaves the sheet beside it (the one before, else after), as Excel does.
        if self.presentation().slide(was).is_none() {
            if let Some(at) = order.iter().position(|&id| id == was) {
                let near = order[..at].iter().rev().chain(order[at + 1..].iter()).find(|&&id| self.presentation().slide(id).is_some());
                if let Some(&id) = near {
                    self.set_current_slide(id);
                }
            }
        }
        with_format!(self, history_applied_early(self, window, cx));
        with_format!(self, view_from_model(self));
        self.fix_selection();
        with_format!(self, history_applied(self, cx));
        self.sync_peers(cx);
        cx.notify();
    }

    pub fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return;
        }
        self.commit_edit(window, cx);
        self.document.redo();
        with_format!(self, history_applied_early(self, window, cx));
        with_format!(self, view_from_model(self));
        self.fix_selection();
        with_format!(self, history_applied(self, cx));
        self.sync_peers(cx);
        cx.notify();
    }

    pub fn delete_selection(
        &mut self,
        _: &DeleteSelection,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.show_running() {
            return;
        }
        if self.text_editing().is_some() {
            self.delete_text(false, cx);
            return;
        }
        if let Some(shape) = self.selection.take() {
            // A worksheet's grid or a document's page is the page itself,
            // not a shape to remove.
            if self.slide().shape(shape).is_some_and(|s| matches!(s.kind, ShapeKind::Sheet(_) | ShapeKind::Page { .. })) {
                return;
            }
            self.execute(vec![Command::DeleteShape { slide: self.current_slide, shapes: vec![shape], with_attached: true }], cx);
        }
    }

    pub fn cancel_tool(&mut self, _: &CancelTool, window: &mut Window, cx: &mut Context<Self>) {
        if crate::format::with_format!(self, range_pick_active(self)){crate::format::with_format!(self, finish_range_pick(self, true, window, cx));return;}
        if self.cancel_table_reorder(window,cx){return;}
        if with_format!(self, cancel_tool_early(self, window, cx)) { return; }
        if self.zoom_dialog_open {
            self.close_dialog(window, cx);
            return;
        }
        if with_format!(self, cancel_tool_late(self, window, cx)) { return; }
        if self.text_editing().is_some() {
            self.end_text_edit(window, cx);
        } else if self.tool != Tool::Select {
            self.tool = Tool::Select;
        } else if self.selection.is_some() || !self.shape_edit.selection.is_empty() {
            // The second Esc (K0132): the shapes that are only selected are let go, whichever the screen keeps its selection in.
            self.set_selection(Vec::new());
        } else if self.host_escape_closes(window, cx) {
            return;
        }
        cx.notify();
    }

    /// In a host's iframe (ibisWorks) that has a close button, Esc that nothing else took closes the editor when there is nothing unsaved (the host is told with closeRequested, as the ×
    /// does); with unsaved changes it does nothing (K0037). True when the question about closing was started (or the host told).
    pub fn host_escape_closes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.has_document
            && !self.loading
            && !self.show_running()
            && crate::host::is_connected()
            && crate::embed::show_close()
            && self.interaction_layer() == crate::dialog::InteractionLayer::Document
            && self.open_menu.is_none()
            && !self.is_dirty()
        {
            self.host_after_unsaved_check(crate::host_editor::HostAfter::Close, window, cx);
            return true;
        }
        false
    }

    /// Esc while the pointer drags (a shape, or a selection in the edited text): the drag is dropped, and the text's caret goes
    /// back to where the drag began. False when nothing was dragged. Each format's `cancel_tool_late` calls it at its place.
    pub fn cancel_pointer_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag.take().is_some() {
            cx.notify();
            return true;
        }
        if self.editing.as_mut().and_then(|e| e.drag_anchor.take()).is_some() {
            if let Some(edit) = self.editing.as_mut() {
                edit.edit.caret = edit.edit.anchor;
            }
            cx.notify();
            return true;
        }
        false
    }

    pub fn set_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        // A document's pages are laid out from its text; no text box is put on them.
        let tool = if self.allows_shapes() { tool } else { Tool::Select };
        self.tool = tool;
        if tool != Tool::Select {
            self.selection = None;
        }
        cx.notify();
    }

    pub fn add_slide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages_are_slides() {
            return;
        }
        if with_format!(self, add_page_blocked(self)) {
            log::warn!("add_slide rejected: presentation is read-only");
            return;
        }
        self.commit_edit(window, cx);
        self.end_text_edit(window, cx);
        let index = self.presentation().slide_index(self.current_slide).map_or(0, |i| i + 1);
        let id = self.document.ids().new_slide_id();
        let layout = self.layout_for_slide_after(self.current_slide);
        let slide = self.new_slide(index, id, layout);
        self.execute(vec![Command::InsertSlide { index, slide }], cx);
        self.set_current_slide(id);
        self.selection = None;
        self.set_selection(Vec::new());
    }

    /// The layout of a slide added after `slide`: its own, but "Title and Content" after a title slide
    /// ([`ibis_doc_model::Presentation::layout_after`]). Every way of adding a slide goes by this.
    pub fn layout_for_slide_after(&self, slide: ibis_doc_model::SlideId) -> Option<ibis_doc_model::LayoutId> {
        let layout = self.presentation().slide(slide).and_then(|s| s.layout)?;
        Some(self.presentation().layout_after(layout))
    }

    /// A new slide `id` to put at `index`, following `layout` (else the
    /// current slide's): with the layout's placeholders empty, as the file
    /// reads them, when there is a file; else without them.
    pub fn new_slide(&mut self, index: usize, id: ibis_doc_model::SlideId, layout: Option<ibis_doc_model::LayoutId>) -> ibis_doc_model::Slide {
        if let (Some(source), Some(layout)) = (self.source.clone(), layout) {
            let current = self.presentation().clone();
            match source.new_slide(&current, index, id, layout, || self.document.ids().new_shape_id()) {
                Ok(slide) => return slide,
                Err(err) => log::warn!("Cannot make the placeholder of the new slide: {err}"),
            }
        }
        match layout.and_then(|l| self.presentation().layout(l)) {
            Some(layout) => ibis_doc_model::Slide::from_layout(id, layout),
            None => self.presentation().new_slide_like(id, self.current_slide),
        }
    }

    /// The pages selected in the list, in order: those the format's list holds (a presentation's slides chosen with
    /// Shift or ⌘), else the one shown.
    pub fn selected_slide_ids(&self) -> Vec<SlideId> {
        with_format!(self, selected_pages(self))
    }

    pub fn delete_slide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages_are_slides() {
            return;
        }
        self.commit_edit(window, cx);
        let index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        // Several slides selected in the list (not all of them): all taken away, as one edit.
        let chosen = self.selected_slide_ids();
        if chosen.len() > 1 && chosen.len() < self.presentation().slides.len() {
            let first = chosen.iter().filter_map(|id| self.presentation().slide_index(*id)).min().unwrap_or(index);
            self.execute(vec![Command::Batch(chosen.into_iter().map(|slide| Command::DeleteSlide { slide }).collect())], cx);
            let slides = &self.presentation().slides;
            let target = slides[first.min(slides.len() - 1)].id;
            self.set_current_slide(target);
            self.selection = None;
            with_format!(self, clear_page_selection(self));
            return;
        }
        self.execute(vec![Command::DeleteSlide { slide: self.current_slide }], cx);
        let slides = &self.presentation().slides;
        let target = slides[index.min(slides.len() - 1)].id;
        self.set_current_slide(target);
        self.selection = None;
    }

    pub fn step_slide(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        // PowerPoint for Windows (#210): Page Up and Page Down in an edited text leave it and show the previous or the next slide.
        if self.text_editing().is_some() {
            self.end_text_edit(window, cx);
        }
        if self.editing.is_some() {
            return;
        }
        // PageDown / PageUp in a document scroll to the next or previous page,
        // in a worksheet by a screen (Control+PageDown changes sheets).
        if with_format!(self, step_page(self, forward, window, cx)) {
            return;
        }
        let slides = &self.presentation().slides;
        let index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        let next = if forward { (index + 1).min(slides.len() - 1) } else { index.saturating_sub(1) };
        // Past the first or last slide nothing changes, and nothing is drawn
        // again (keys held down there would keep the window busy).
        if next == index {
            return;
        }
        let id = slides[next].id;
        self.select_slide(id, window, cx);
    }

    /// Show the next or previous worksheet.
    pub(crate) fn step_sheet(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let slides = &self.presentation().slides;
        let index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        let next = if forward { (index + 1).min(slides.len() - 1) } else { index.saturating_sub(1) };
        // Past the first or last slide nothing changes, and nothing is drawn
        // again (keys held down there would keep the window busy).
        if next == index {
            return;
        }
        let id = slides[next].id;
        self.select_slide(id, window, cx);
    }

    /// Show slide `number` (1-based), clamped to the presentation.
    pub fn show_slide_number(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let slides = &self.presentation().slides;
        let id = slides[number.clamp(1, slides.len()) - 1].id;
        self.select_slide(id, window, cx);
    }

    pub fn next_slide(&mut self, _: &NextSlide, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return with_format!(self, show_step(self, true, window, cx));
        }
        self.step_slide(true, window, cx);
    }

    pub fn previous_slide(&mut self, _: &PreviousSlide, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return with_format!(self, show_step(self, false, window, cx));
        }
        self.step_slide(false, window, cx);
    }

    /// The last slide (`last`) or the first, in the editor or the slide show.
    fn end_slide(&mut self, last: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return with_format!(self, show_to_end(self, last, cx));
        }
        if self.editing.is_some() || !self.pages_are_slides() {
            return cx.propagate();
        }
        let count = self.presentation().slides.len();
        let index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        let target = if last { count - 1 } else { 0 };
        if target != index {
            self.show_slide_number(target + 1, window, cx);
        }
    }

    pub fn select_slide(&mut self, slide: SlideId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.presentation().slide_index(slide) {
            // Its pictures before those still waiting.
            self.resources.preload.prioritize(&self.presentation().slides[index]);
        }
        with_format!(self, clear_page_selection(self));
        self.shape_edit.popup = None;
        let list_focused = self.list_focus.is_focused(window);
        self.commit_edit(window, cx);
        if list_focused {
            // Committing an edit focuses the workspace; the list keeps the keys.
            self.list_focus.focus(window, cx);
        }
        if with_format!(self, show_page(self, slide, window, cx)) {
            return cx.notify();
        }
        if self.current_slide != slide {
            // Slides may differ in size: the scrolling is kept only as far
            // as it goes.
            let offset = self.workspace_scroll.offset();
            self.current_slide = slide;
            self.workspace_scroll.set_offset(offset);
            self.clamp_workspace_scroll();
        }
        self.selection = None;
        if let Some(index) = self.presentation().slide_index(slide) {
            let row = with_format!(self, page_list_row(self, index));
            self.list_scroll.scroll_to_item(row);
        }
        cx.notify();
    }

    /// The mouse wheel over the workspace turns pages: a notch of a wheel
    /// one page, a trackpad every `WHEEL_PAGE` pixels. When the zoomed slide
    /// is taller than the workspace, the wheel scrolls it instead (the
    /// workspace's own scrolling) and turns no pages.
    ///
    /// Browsers report a notch in pixels, like a trackpad, with no gesture
    /// phase, and some send only a few pixels for it. There the first pixel
    /// scroll after a pause turns a page at once; the rest of a quick scroll
    /// (a spun wheel, a trackpad swipe and its momentum) counts pixels.
    pub fn on_workspace_scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_wheel_zoom(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        // The format's own use of the wheel (a presentation: over the Draw panel's ruler the wheel turns the ruler; a worksheet:
        // each split pane scrolls like Excel's, its pages change with the tabs). A document's pages scroll by, as in Word.
        if with_format!(self, workspace_wheel(self, event, window, cx)) {
            cx.stop_propagation();
            return;
        }
        if !self.pages_are_slides() || self.slide_overflows_vertically() {
            self.wheel = 0.0;
            return;
        }
        let steps = self.wheel_pages(event);
        if steps != 0 {
            for _ in 0..steps.unsigned_abs() {
                self.step_slide(steps > 0, window, cx);
            }
            cx.stop_propagation();
        }
    }

    /// The pages the wheel turns with `event`, forward if positive: scrolling
    /// down (content moving up) shows the next page. See `on_workspace_scroll`.
    pub fn wheel_pages(&mut self, event: &ScrollWheelEvent) -> i32 {
        match event.delta {
            ScrollDelta::Lines(delta) => {
                self.wheel = 0.0;
                self.wheel_line_pages(-delta.y)
            }
            ScrollDelta::Pixels(delta) => {
                let y = f32::from(delta.y);
                #[cfg(target_family = "wasm")]
                {
                    let now = js_sys::Date::now();
                    let paused = now - self.wheel_at > WHEEL_PAUSE_MS;
                    self.wheel_at = now;
                    // Mostly sideways scrolling does not start a page turn.
                    if paused && y.abs() > f32::from(delta.x).abs() {
                        self.wheel = 0.0;
                        return if y < 0.0 { 1 } else { -1 };
                    }
                }
                // A change of direction starts over.
                if y * self.wheel < 0.0 {
                    self.wheel = 0.0;
                }
                self.wheel += y;
                let pages = (self.wheel / WHEEL_PAGE).trunc();
                self.wheel -= pages * WHEEL_PAGE;
                -(pages as i32)
            }
        }
    }

    /// The pages `lines` of a wheel turn (down if positive): a line one page,
    /// with nothing held over.
    #[cfg(not(target_os = "windows"))]
    fn wheel_line_pages(&mut self, lines: f32) -> i32 {
        let pages = lines.round() as i32;
        if pages == 0 && lines != 0.0 { if lines > 0.0 { 1 } else { -1 } } else { pages }
    }

    /// The pages `lines` of a wheel turn (down if positive): a notch one page.
    /// Windows reports a notch as the lines the system scrolls for it (3 by
    /// default), and a high-resolution wheel parts of a notch, which add up.
    #[cfg(target_os = "windows")]
    fn wheel_line_pages(&mut self, lines: f32) -> i32 {
        let notches = lines / wheel_scroll_lines();
        // A change of direction starts over.
        if notches * self.wheel_notches < 0.0 {
            self.wheel_notches = 0.0;
        }
        self.wheel_notches += notches;
        let pages = self.wheel_notches.trunc();
        self.wheel_notches -= pages;
        pages as i32
    }

    // ----- In-place text editing ------------------------------------------

    pub fn begin_edit(
        &mut self,
        shape: ShapeId,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.as_ref().is_some_and(|e| e.shape == shape) {
            return;
        }
        self.commit_edit(window, cx);
        let Ok(added_body) = self.give_text_body(shape) else { return };
        let len = self
            .slide()
            .shape(shape)
            .and_then(|s| s.text_body())
            .map(|b| b.text().chars().count())
            .unwrap_or(0);
        self.selection = Some(shape);
        self.editing = Some(TextEdit {
            shape,
            edit: crate::text_edit::TextEditing {
                shape,
                anchor: len,
                caret: len,
                marked: None,
                marked_clauses: Vec::new(),
                is_new,
                typing: false,
                cell: None,
                cell_anchor: None,
                added_body,
            },
            positions: Default::default(),
            goal_x: None,
            pending_click: None,
            drag_anchor: None,
        });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn place_xlsx_edit_caret_at_pending_click(&mut self, cx: &mut Context<Self>) {
        let Some(click_pos) = self.editing.as_mut().and_then(|e| e.pending_click.take()) else { return };
        if let Some(char_idx) = self.text_index_at(click_pos) {
            self.shape_move_caret(char_idx, false, cx);
        }
    }

    /// Finish in-place editing and write the text back to the document.
    pub fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.as_ref().is_some_and(|e| e.edit.marked.is_some()) {
            self.end_composing(cx);
        }
        let Some(edit) = self.editing.take() else { return };
        let empty = self
            .slide()
            .shape(edit.shape)
            .and_then(|s| s.text_body())
            .is_none_or(|b| b.text().trim().is_empty());

        if edit.edit.is_new && empty {
            // PowerPoint drops a new text box that was left empty.
            self.document.retract_last();
            self.selection = None;
        } else if empty && self.body_added_and_untouched(edit.shape, edit.edit.added_body) {
            // Nothing was typed: the body the edit added goes (no redo step).
            self.document.retract_last();
        }
        self.fix_selection();
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    // ----- Pointer interaction --------------------------------------------

    /// Press on the workspace or empty slide area.
    pub fn on_workspace_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_is_modal() { cx.stop_propagation(); return; }
        self.finish_crop_mode(true, cx);
        self.commit_edit(window, cx);
        self.focus_handle.focus(window, cx);
        match self.tool {
            Tool::TextBox | Tool::Shape(_) | Tool::Line { .. } if self.allows_shapes() => {
                self.drag = Some(Drag::Create { start: event.position, current: event.position });
            }
            _ => self.selection = None,
        }
        cx.notify();
    }

    /// Press on a shape body.
    pub(crate) fn on_shape_down(
        &mut self,
        shape: ShapeId,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_is_modal() { cx.stop_propagation(); return; }
        self.finish_crop_mode(true, cx);
        if self.tool != Tool::Select {
            // Drawing a text box or a shape may start on top of another shape.
            return self.on_workspace_down(event, window, cx);
        }
        if with_format!(self, shape_press_early(self, event, cx)) {
            cx.stop_propagation();
            return;
        }
        cx.stop_propagation();
        if self.editing.as_ref().is_some_and(|e| e.shape == shape) {
            return; // the text field handles its own clicks
        }
        if with_format!(self, shape_press(self, shape, event, window, cx)) { return; }
        if event.click_count >= 2 {
            self.begin_edit(shape, false, window, cx);
            if let Some(edit) = self.editing.as_mut() {
                edit.pending_click = Some(event.position);
            }
            return;
        }
        self.commit_edit(window, cx);
        self.focus_handle.focus(window, cx);
        if super::selection_handles::additive(event.modifiers) {
            let mut ids = self.selected_ids();
            if ids.contains(&shape) {
                ids.retain(|&id| id != shape);
            } else {
                ids.push(shape);
            }
            self.set_selection(ids);
            return cx.notify();
        } else if !self.selected_ids().contains(&shape) {
            self.set_selection(vec![shape]);
        }
        // The shape pressed first, then the others selected with it: they all go.
        let mut origins: Vec<(ShapeId, EmuRect)> = self.slide().shape(shape).map(|s| (shape, s.frame)).into_iter().collect();
        origins.extend(self.selected_ids().into_iter().filter(|id| *id != shape).filter_map(|id| self.slide().shape(id).map(|s| (id, s.frame))));
        if !origins.is_empty() {
            self.drag = Some(Drag::Shape(crate::shape_gesture::ShapeDrag::carry(origins, event.position)));
        }
        cx.notify();
    }

    /// Press on a selection handle.
    pub(crate) fn on_handle_down(
        &mut self,
        shape: ShapeId,
        handle: ResizeHandle,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if !self.editing.as_ref().is_some_and(|e| e.shape == shape) {
            self.commit_edit(window, cx);
        }
        if let Some((origin, keep_aspect_on_corners)) = self
            .slide()
            .shape(shape)
            .map(|s| (s.frame, matches!(s.kind, ShapeKind::Picture(_))))
        {
            let rotation = self.slide().shape(shape).map_or(0, |s| s.rotation);
            // The handle pressed is on the side it is shown on: turned over, it is the other side of the page's own frame.
            let handle = if self.mirror_span().is_some() { handle_turned_over(handle) } else { handle };
            self.drag = Some(Drag::Shape(crate::shape_gesture::ShapeDrag::resize(shape, handle, origin, rotation, keep_aspect_on_corners, event.position)));
        }
        cx.notify();
    }

    pub fn on_pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if with_format!(self, pointer_move_early(self, event, window, cx)) { return; }
        if self.crop_pointer_move(event.position, event.pressed_button == Some(MouseButton::Left), cx) { return; }
        if with_format!(self, range_pick_move(self, event, window, cx)) { return; }
        self.update_link_hover(event,cx);
        if with_format!(self, pointer_move(self, event, window, cx)) { return; }
        let Some(drag) = self.drag.as_mut() else { return };
        match drag {
            Drag::Shape(crate::shape_gesture::ShapeDrag { current, .. }) | Drag::Create { current, .. } => {
                *current = event.position;
            }
        }
        cx.notify();
    }

    pub fn on_pointer_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        with_format!(self, pointer_up_early(self));
        if self.crop_pointer_up(cx) { return; }
        if with_format!(self, range_pick_up(self, window, cx)) { return; }
        if with_format!(self, pointer_up(self, event, window, cx)) { return; }
        let Some(drag) = self.drag.take() else { return };
        let Some(layout) = self.slide_layout() else { return };
        let slide = self.current_slide;
        match drag {
            Drag::Shape(shape_drag) => {
                let (start, current) = (shape_drag.start, shape_drag.current);
                let carried = matches!(shape_drag.gesture, crate::shape_gesture::Gesture::Move { .. });
                let shape = match &shape_drag.gesture {
                    crate::shape_gesture::Gesture::Move { origins } => origins.first().map(|(id, _)| *id),
                    _ => shape_drag.target(),
                };
                let Some(shape) = shape else { return cx.notify() };
                if !moved(start, current) {
                    if carried {
                        self.set_selection(vec![shape]);
                        let at=layout.to_emu(start);
                        let border=self.slide().shape(shape).is_some_and(|s|super::selection_handles::on_border((s.frame.x as f32,s.frame.y as f32,s.frame.width as f32,s.frame.height as f32),s.rotation,(at.x as f32,at.y as f32),super::selection_handles::BORDER_SLOP_PX/layout.scale));
                        if !border && self.slide().shape(shape).is_some_and(|s|matches!(s.kind,ShapeKind::TextBox(_)|ShapeKind::Auto(_))){
                            self.begin_edit(shape,false,window,cx);
                            if let Some(edit)=self.editing.as_mut(){edit.pending_click=Some(current);}
                        }
                    }
                    return cx.notify();
                }
                let shift = self.shape_edit.shift;
                let emu = |d: Pixels| layout.to_emu_len(d);
                if let Some(rotation) = shape_drag.rotation_now(shift) {
                    if let Some(s) = self.slide().shape(shape).cloned()
                        && rotation != s.rotation
                    {
                        self.execute(vec![Command::SetTransform { slide, shape, rotation, flip_h: s.flip_h, flip_v: s.flip_v }], cx);
                    }
                    return cx.notify();
                }
                // Every shape carried, or the one resized, to the frame the drag shows (a sheet's shapes stay in its quadrant).
                let frames: Vec<(ShapeId, EmuRect)> = self
                    .slide()
                    .shapes
                    .iter()
                    .filter_map(|s| {
                        let frame = self.gesture_preview(&shape_drag, s, &emu, shift).0;
                        let frame = EmuRect::new(frame.x.max(0), frame.y.max(0), frame.width, frame.height);
                        (frame != s.frame).then_some((s.id, frame))
                    })
                    .collect();
                if !frames.is_empty() {
                    let cmds: Vec<Command> = frames.into_iter().map(|(id, frame)| Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: true }).collect();
                    self.execute(cmds, cx);
                    if let Some(edit) = self.editing.as_mut() {
                        edit.edit.is_new = false;
                    }
                }
            }
            // A shape or a line armed by a screen that places them itself (the sheet's, `FormatEditor::pointer_up`) is not a text box.
            Drag::Create { .. } if self.tool != Tool::TextBox => self.tool = Tool::Select,
            Drag::Create { start, current } => {
                let frame = if moved(start, current) {
                    let r = EmuRect::from_corners(layout.to_emu(start), layout.to_emu(current));
                    EmuRect { width: r.width.max(MIN_SHAPE_SIDE), height: r.height.max(MIN_SHAPE_SIDE), ..r }
                } else {
                    self.presentation().default_text_box_frame(layout.to_emu(start))
                };
                let id = self.document.ids().new_shape_id();
                let index = self.slide().shapes.len();
                self.execute(
                    vec![Command::InsertShape { slide, shapes: vec![(index, self.presentation().object_defaults.apply_to_text_box(Shape::text_box(id, frame, "")))] }],
                    cx,
                );
                self.tool = Tool::Select;
                self.begin_edit(id, true, window, cx);
            }
        }
    }

    /// A press on the rotation handle of a shape.
    pub(crate) fn on_rotate_down(&mut self, shape: ShapeId, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if !self.editing.as_ref().is_some_and(|e| e.shape == shape) {
            self.commit_edit(window, cx);
        }
        let Some(layout) = self.slide_layout() else { return };
        let Some(s) = self.slide().shape(shape) else { return };
        let c = interaction::P::new(s.frame.x as f64 + s.frame.width as f64 / 2.0, s.frame.y as f64 + s.frame.height as f64 / 2.0);
        // (The centre of where it is shown, which the pointer turns it about.)
        let shown = self.mirror_frame(s.frame);
        let c = interaction::P::new(shown.x as f64 + shown.width as f64 / 2.0, c.y);
        let center = layout.origin + point(px(c.x as f32 * layout.scale), px(c.y as f32 * layout.scale));
        self.drag = Some(Drag::Shape(crate::shape_gesture::ShapeDrag::turn(shape, s.rotation, center, event.position)));
        cx.notify();
    }
}

/// The zooms of the status bar's list, in percent, largest first: 100%,
/// and from it up by `ZOOM_LIST_UP` and down by `ZOOM_LIST_DOWN` as far as
/// the zoom range goes, each rounded to a whole percent.
pub(crate) fn zoom_levels() -> Vec<u32> {
    let mut levels = Vec::new();
    let mut zoom = ZOOM_LIST_UP;
    while zoom <= MAX_ZOOM + 1e-4 {
        levels.push((zoom * 100.0).round() as u32);
        zoom *= ZOOM_LIST_UP;
    }
    levels.reverse();
    let mut zoom = 1.0;
    while zoom >= MIN_ZOOM - 1e-4 {
        levels.push((zoom * 100.0).round() as u32);
        zoom *= ZOOM_LIST_DOWN;
    }
    levels
}

/// A font size typed in points (1 to 1638, what Word accepts), such as `10.5` or ` 12 `.
pub fn parse_font_size(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|pt| pt.is_finite() && (1.0..=1638.).contains(pt))
}

/// A zoom typed in percent, such as `150`, `150%` or ` 72.5 `.
pub(crate) fn parse_percent(text: &str) -> Option<f32> {
    let text = text.trim();
    let text = text.strip_suffix('%').or_else(|| text.strip_suffix('％')).unwrap_or(text).trim();
    text.parse::<f32>().ok().filter(|p| p.is_finite() && *p > 0.0)
}

/// The scrolling on one axis that keeps the content point at `anchor` (from
/// the start of a view `view` long) there when the zoom changes by `ratio`:
/// the page starts at `before_origin` in the content scrolled by `old`, and
/// at `after_origin` in the new content, `content` long. Kept within the
/// content, so a point near its edge moves.
fn zoom_axis_offset(anchor: f32, view: f32, old: f32, before_origin: f32, after_origin: f32, ratio: f32, content: f32) -> f32 {
    let at = after_origin + (anchor - old - before_origin) * ratio;
    (anchor - at).clamp((view - content).min(0.0), 0.0)
}

/// Whether the wheel zooms with `modifiers` held: Command or Control on a
/// Mac (`mac`), Control (or Super/Cmd) elsewhere.
fn wheel_zooms(modifiers: &Modifiers, mac: bool) -> bool {
    if mac { modifiers.platform || modifiers.control } else { modifiers.control || modifiers.platform }
}

/// Whether the wheel's zoom modifier is a Mac's. In the browser, the
/// browser's platform says (see `secondary_modifier` in `lib.rs`).
fn zoom_modifier_is_mac() -> bool {
    #[cfg(target_family = "wasm")]
    return crate::web::is_mac();
    #[cfg(not(target_family = "wasm"))]
    cfg!(target_os = "macos")
}

/// Pixels per EMU at `zoom`, 1.0 being 100%.
/// The key of the zoom the last window was at in the app's settings: `fit` or the percent.
pub(crate) const LAST_ZOOM_KEY: &str = "app.last-zoom";

/// Keep the zoom of the window (`None` fits the page) as the one the next file opens at when it has none of its own.
pub(crate) fn remember_zoom(zoom: Option<f32>) {
    crate::settings::set(LAST_ZOOM_KEY, &zoom.map_or("fit".to_string(), |z| format!("{}", (z * 100.0).round() as i32)));
}

/// The zoom the last window was at: `Some(None)` fits the page; `None` when none was kept.
pub(crate) fn last_zoom() -> Option<Option<f32>> {
    let value = crate::settings::get(LAST_ZOOM_KEY)?;
    let value = value.trim();
    if value == "fit" {
        return Some(None);
    }
    value.parse::<f32>().ok().filter(|p| p.is_finite() && *p > 0.0).map(|p| Some((p / 100.0).clamp(MIN_ZOOM, MAX_ZOOM)))
}

pub fn zoom_scale(zoom: f32) -> f32 {
    zoom * PX_PER_INCH_AT_100 / ibis_doc_model::EMU_PER_INCH as f32
}

/// The worksheet of `slide` and the shape that holds it.
pub fn sheet_of(slide: &Slide) -> Option<(&Shape, &std::sync::Arc<Sheet>)> {
    slide.shapes.iter().find_map(|shape| match &shape.kind {
        ShapeKind::Sheet(sheet) => Some((shape, sheet)),
        _ => None,
    })
}

use crate::shape_gesture::moved;

impl Focusable for BaseEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(target_family = "wasm")]
thread_local! {
    /// When (`clock::unix_millis`) the open file's characters were last looked at for the chunks of the fonts the page has (`follow_subset_chunks`).
    static SUBSET_FOLLOWED_AT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// A look is waiting for the quiet time to be over.
    static SUBSET_FOLLOW_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(target_family = "wasm")]
impl BaseEditor {
    /// GitHub issue #157, stage 2: the chunks that have the characters of the open file are taken when it is opened (`request_subset_blocks_for`); a character typed or pasted
    /// afterwards may be in a chunk not taken yet (it is drawn with the viewer's own font until it comes). Looked at no oftener than every 300 ms while the screen is drawn
    /// (the file's text is read each time), and only when a font the page has chunks of has a chunk that is not taken. A chunk that is wanted comes, and the windows draw again
    /// (`fonts_late::fonts_arrived`).
    fn follow_subset_chunks(&mut self, cx: &mut Context<Self>) {
        if !self.has_document || !crate::render::subset_fonts::any_chunk_missing() {
            return;
        }
        let now = crate::clock::unix_millis();
        if now.saturating_sub(SUBSET_FOLLOWED_AT.with(|t| t.get())) < 300 {
            // Drawn again soon after the last look: look once more when the quiet time is over (the typing may be the last thing before the screen rests).
            if !SUBSET_FOLLOW_PENDING.with(|p| p.replace(true)) {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(350)).await;
                    let _ = this.update(cx, |editor, cx| {
                        SUBSET_FOLLOW_PENDING.with(|p| p.set(false));
                        editor.follow_subset_chunks(cx);
                    });
                })
                .detach();
            }
            return;
        }
        SUBSET_FOLLOWED_AT.with(|t| t.set(now));
        crate::web::request_subset_blocks_for(self.used_fonts(), self.used_text(), cx);
    }
}

impl Render for BaseEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::frame_bench::mark();
        ibis_office_base::touch_mode::begin_frame();
        // A window moved to a screen of another scale: the pictures shown are asked for at the new one (`note_shown`).
        ibis_office_base::picture_cache::set_display_scale(window.scale_factor());
        // The pictures a closed document or a cache's making room dropped leave the window's sprite atlas (#323).
        ibis_office_render::shape_view::release_dropped_pictures(window);
        // One frame of the picture cache for this draw, whatever it builds (a sheet and its backdrop, the pages in view, the thumbnails).
        let _picture_frame = ibis_office_render::picture_cache::begin_draw();
        // #310: the pane closes and the field in it, which had the keys, is not drawn any more: the focus is on an element that is not there, and ⌘F and every key of the document find nobody until a click. It goes back to the
        // document (unless the keys are in something else that is there: a menu, a dialog).
        let pane_closed = std::mem::replace(&mut self.sidebar_was_open, self.sidebar_open) && !self.sidebar_open;
        if pane_closed {
            let editor = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                editor
                    .update(cx, |this, cx| {
                        if this.open_menu.is_none() && !this.focus_handle.contains_focused(window, cx) && !this.dialog.active {
                            this.focus_handle.focus(window, cx);
                        }
                    })
                    .ok();
            });
        }
        if !self.rendered_once {
            crate::font_setup_dialog::note("frame");
        }
        self.rendered_once = true;
        self.splitter_lines.borrow_mut().clear();
        crate::cmyk::set_display_gamut(self.has_document && self.cmyk_on() && self.soft_proof);
        self.sync_zoom_slider(window, cx);
        if self.zoom_menu_open && !self.has_document {
            self.zoom_menu_open = false;
        }
        with_format!(self, before_render(self, window, cx));
        // The browser version: the characters typed or pasted after the file was opened that the chunks taken so far lack are followed (GitHub issue #157).
        #[cfg(target_family = "wasm")]
        self.follow_subset_chunks(cx);
        if self.interaction_layer().is_confirmation() {
            if self.dialog.drag.take().is_some() {window.release_pointer();}
            self.cancel_table_reorder(window,cx);
            with_format!(self, range_pick_suspend_drag(self, window));
        }
        crate::access_key::begin_frame(window);
        // The pictures the Web page export is drawing (textures only: nothing shows).
        #[cfg(target_family = "wasm")]
        let raster_overlay = self.html_raster_overlay(window, cx);
        #[cfg(not(target_family = "wasm"))]
        let raster_overlay = Vec::<AnyElement>::new();
        let theme = cx.theme();
        v_flex()
            .id("slide-editor").relative()
            .children(raster_overlay)
            .children(with_format!(self, root_event_surface(self, cx)))
            .child(gpui_kit::component::popup_guard::begin())
            .child(gpui_kit::component::popup_guard::catcher())
            // A window with no file open (the start window) has the keys of `start_menu.rs` besides the editor's.
            .key_context(if self.has_document { CONTEXT } else { crate::start_menu::START_WINDOW_CONTEXTS })
            // A press that closes a popup only closes it (`popup_guard`): the root asks first, `popup_guard::catcher` decides.
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                // The press that closed a menu is swallowed now, so a stale mark must not turn the next press on the bar into a close.
                this.menu_dismissed_at=None;
                // K0140: a press anywhere moves the focus: what the input method is composing goes in first (the one place for the pointer, `commit_composition`).
                this.commit_composition(window, cx);
                if with_format!(this, range_pick_down(this, event, window, cx)) {cx.stop_propagation();return;}
                if !this.dialog_allows_pointer(event.position, window) { cx.stop_propagation();return; }
                if this.interaction_layer().is_confirmation() {return;}
                if with_format!(this, link_pressed(this, event, window, cx)) {cx.stop_propagation();}
            }))
            .capture_any_mouse_up(cx.listener(|this, event: &MouseUpEvent, window, cx| {
                if with_format!(this, range_pick_up(this, window, cx)) {cx.stop_propagation();return;}
                if let Some(drag)=this.dialog.drag.take() { this.finish_dialog_drag(drag); cx.notify(); }
                if !this.dialog_allows_pointer(event.position, window) { cx.stop_propagation(); }
            }))
            .capture_key_down(cx.listener(Self::dialog_key))
            .capture_key_down(cx.listener(|e,event:&KeyDownEvent,w,cx|{if with_format!(e, formula_edit_key(e, event, w, cx)){w.prevent_default();cx.stop_propagation();}}))
            .map(|d| self.guard_panel_actions(d, cx))
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| with_format!(this, modifiers_changed(this, e, cx))))
            // Alt held: the access letters of the bar's menus are underlined (Windows and Linux).
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, window, cx| this.bar_alt_changed(e.modifiers.alt, window, cx)))
            // Documents dropped from the Finder on the window are opened (pictures dropped on a slide are put on it).
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                #[cfg(not(target_family = "wasm"))]
                for path in paths.paths() {
                    if path.extension().and_then(|e| e.to_str()).and_then(ibis_formats::Kind::from_extension).is_some() {
                        // The file this window has (it cannot be looked up from the app while it is updating) is raised, not opened again.
                        if this.shows_path(path) {
                            window.activate_window();
                            continue;
                        }
                        crate::app::open_path_in_app(path.clone(), cx);
                    }
                }
                #[cfg(target_family = "wasm")]
                let _ = (this, paths, window, cx);
            }))
            .on_action(cx.listener(|e,_:&crate::actions::AddSlide,w,cx|{if e.pages_are_slides(){e.add_slide(w,cx);}}))
            // The keys are on the slide list after a presentation is opened, which is outside the slide workspace that handles the find keys: the window takes them too (#310).
            .on_action(cx.listener(|e, _: &crate::find::OpenFind, w, cx| { if e.pages_are_slides() { e.open_pptx_find(w, cx); } }))
            // Escape in a find field is the screen's (`FormatEditor::FIND_ESCAPE`): the field's own Escape gives it to the window when it has nothing to undo.
            .on_action(cx.listener(|e, _: &gpui_kit::component::input::Escape, w, cx| e.escape_in_find(w, cx)))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::delete_selection))
            .on_action(cx.listener(Self::cancel_tool))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(|_, _: &crate::actions::OpenStartWindow, _, cx| crate::app::open_editor(None, None, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::NewDocument, window, cx| {
                let kind = if this.kind() == ibis_formats::Kind::Pdf { ibis_formats::Kind::Document } else { this.kind() };
                this.new_file(kind, window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewDocument, window, cx| this.new_file(ibis_formats::Kind::Document, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewWorkbook, window, cx| this.new_file(ibis_formats::Kind::Workbook, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewPresentation, window, cx| this.new_file(ibis_formats::Kind::Presentation, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewDrawing, window, cx| this.new_file(ibis_formats::Kind::Diagram, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::AndroidBack, window, cx| {
                if this.handle_back(window, cx) == crate::back_button::BackOutcome::LeaveApp {
                    #[cfg(target_os = "android")]
                    gpui_android::move_task_to_back();
                }
            }))
            .on_action(cx.listener(|this, action: &crate::actions::OpenRecent, window, cx| {
                #[cfg(not(target_family = "wasm"))]
                this.open_path_or_raise(action.path.clone(), window, cx);
                #[cfg(target_family = "wasm")]
                let _ = (this, action, window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::actions::NewFromTemplate, window, cx| this.new_from_template(window, cx)))
            // Also on the start view (⌘W closes its window; the menu's ファイル > 閉じる was greyed there, #75).
            .on_action(cx.listener(Self::close_file))
            .when(self.has_document, |d| d.on_action(cx.listener(Self::save)).on_action(cx.listener(Self::save_as)).on_action(cx.listener(|this, _: &crate::actions::Print, window, cx| this.print(window, cx))))
            .when(self.has_document, |d| {
                d.on_action(cx.listener(|this, _: &crate::actions::ToggleMenus, _, cx| {
                    if !this.show_menu_bar {
                        this.show_menu_bar = true;
                        this.chrome_compact = false;
                    } else {
                        this.chrome_compact = !this.chrome_compact;
                    }
                    cx.notify();
                }))
            })
            .on_action(cx.listener(|this, _: &crate::actions::ViewZoomIn, window, cx| this.step_zoom(true, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::ViewZoomOut, window, cx| this.step_zoom(false, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::ViewZoomActual, window, cx| this.set_zoom(Some(1.0), window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::ViewZoomFit, window, cx| this.set_zoom(None, window, cx)))
            .on_action(cx.listener(Self::next_slide))
            .on_action(cx.listener(Self::previous_slide))
            .on_action(cx.listener(|this, _: &crate::actions::FirstSlide, window, cx| this.end_slide(false, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::LastSlide, window, cx| this.end_slide(true, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::InsertHyperlink, window, cx| {
                with_format!(this, open_link_panel_for_page(this, window, cx));
            }))
            .on_action(cx.listener(|this, _: &crate::actions::InsertComment, window, cx| {
                if let Some(add) = crate::format::with_format!(this, add_comment(this)) {
                    add(this, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::actions::StartSlideshowFromBeginning, window, cx| {
                if !this.show_running() && this.pages_are_slides() && this.has_document && !this.loading {
                    this.show_slide_number(1, window, cx);
                    with_format!(this, show_start(this, window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::actions::OpenZoomDialog, window, cx| this.open_zoom_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::NewEditorWindow, _, cx| this.new_window(cx)))
            .map(|d| {
                #[cfg(not(target_family = "wasm"))]
                let d = d
                    .on_action(cx.listener(|this, _: &crate::actions::WindowList, window, cx| this.open_window_switcher(false, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::WindowListBack, window, cx| this.open_window_switcher(true, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::NextWindow, window, cx| this.step_window(true, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::PreviousWindow, window, cx| this.step_window(false, window, cx)));
                d
            })
            .on_action(cx.listener(|_, _: &crate::actions::ArrangeAllWindows, window, cx| BaseEditor::arrange_all_windows(Some(window), cx)))
            .on_action(cx.listener(|_, _: &crate::actions::CascadeWindows, window, cx| BaseEditor::cascade_windows(Some(window), cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let ks = &event.keystroke;
                // The AIアシスタント's key (#229; the row of the Window menu's サイドバー shows it).
                if crate::ai::available()
                    && this.has_document
                    && !this.show_running()
                    && crate::text_keys::shortcut_of(ks).is_some_and(|k| crate::text_keys::parse_shortcut(crate::ai::panel::shortcut()) == Some(k))
                {
                    this.toggle_ai_panel(window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.has_document
                    && !this.show_running()
                    && ks.modifiers.alt
                    && !ks.modifiers.platform
                    && !ks.modifiers.control
                    && (ks.key == "/" || ks.key == "?" || ks.key_char.as_deref() == Some("/") || ks.key_char.as_deref() == Some("÷"))
                {
                    this.open_toolbar_menu_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            // Drags are tracked on the whole window so they continue past the slide.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                // The hover (no button pressed) says a mouse (K0131); a drag with a button down is a press's move.
                if event.pressed_button.is_none() {
                    this.note_mouse_used(cx);
                }
                if !this.move_dialog(event, window, cx) { Self::on_pointer_move(this, event, window, cx); }
            }))
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, _| {
                // A scroll made by fingers on a touch screen (`touch_fingers` is not 0) is the fingers' own: they are the use of the window with fingers, however long they scroll or coast.
                // (The wheel is no evidence of a mouse any more: K0131, the hover and the right click are.)
                if event.touch_fingers > 0 {
                    this.last_touch_at = Some(crate::clock::Instant::now());
                }
            }))
            // A right click says a mouse (K0131); the one a long press of a finger sends is the finger's (`touch_down`).
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _: &MouseDownEvent, _, cx| this.note_mouse_used(cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up))
            .size_full()
            // The window's safe area (Android's window is the whole screen: the content stays off the system bars, the cutout and the gesture grip).
            .pl(px({
                let area = crate::safe_area::current();
                // The soft keyboard's height is kept off by popups as the safe area is (K0133 item 10).
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let covered = crate::keyboard_toolbar::os_keyboard().covered();
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                let covered = self.soft_keyboard.covered();
                crate::safe_area::set_keyboard_cover(covered);
                gpui_kit::set_safe_insets([area[0], area[1], area[2], crate::safe_area::bottom_with_keyboard(area[3], covered)]);
                area[0]
            }))
            .pt(px(crate::safe_area::current()[1]))
            .pr(px(crate::safe_area::current()[2]))
            .pb(px(crate::safe_area::current()[3]))
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &crate::actions::NextSheet, window, cx| this.step_sheet(true, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::PreviousSheet, window, cx| this.step_sheet(false, window, cx)))
            // What only a format answers to (a presentation's slide show, a workbook's cells, a document's scrolling).
            .map(|d| crate::format::with_format!(self, register_actions(d, cx)))
            // The slide show takes the whole window, in place of the rest.
            .when_some(with_format!(self, show_element(self, window, cx)), |d, show| d.child(show))
            .when(!with_format!(self, show_in_main(self)), |d| self.render_window(d, window, cx))
            .map(|d| self.safe_area_bands(d))
            // The touch gestures of the whole window (`shell/gesture.rs`): here, once, for every format.
            .child(crate::gesture::touch_session_listener(cx))
            .child(crate::touch_scroll::touch_scroll_listener(cx))
            // The handles at the ends of the text being edited, on a touch screen (K0116).
            .children(self.touch_text_handle_elements())
            .when_some(crate::host::watermark().filter(|_| self.has_document), |d, mark| d.child(crate::host_editor::watermark_overlay(&mark, window)))
            .map(|d| self.render_dialog_stack(d, window, cx))
            .map(|d| {
                #[cfg(not(target_family = "wasm"))]
                let d = d.when_some(self.render_window_switcher(window, cx), |d, list| d.child(list));
                d
            })
            .child(crate::frame_bench::end_marker())
    }
}

impl BaseEditor {
    /// The editor window's parts, into `d`: the title bar, and the start view
    /// or the chrome, the document and the status bar.
    fn render_window(&mut self, d: Stateful<Div>, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.sync_open_documents(window, cx);
        // A host that embeds the editor is told when the unsaved-changes mark changes (the browser version too: it has no table of
        // open documents, but it has hosts).
        self.host_sync_dirty();
        self.sync_context_menus(cx);
        #[cfg(not(target_family = "wasm"))]
        self.advance_window_switcher(window, cx);
        // The mock's layout (shell/chrome.rs): the title row, the menu bar
        // and the toolbar (the first two hidden by the toolbar's ^), the
        // document with the sidebar on its right, and the status bar.
        if !self.has_document {
            // A host that has no start window (`ui.startWindow` off: ibisWorks) gets a blank window until its document comes (no flash of the start view; K0037).
            if crate::host::is_connected() && !crate::host::options().start_window {
                return d;
            }
            window.set_window_title(&crate::start_view::start_title());
            // The settings dialog (modal) over the start view: its panel is built, and drawn, by the sidebar's code as in a document.
            // The セットアップ dialog (K0001) is shown the same way: the first window at launch is often this one.
            // The window that asks for the password of a file the start window was asked to open too (GitHub issue #347: it was never drawn, and the start view stayed saying nothing).
            // (The password's dialog is the desktop's: the web build has none.)
            #[cfg(not(target_family = "wasm"))]
            let password_open = self.password_dialog.is_some();
            #[cfg(target_family = "wasm")]
            let password_open = false;
            if self.settings.is_some() || self.font_setup_is_open() || password_open {
                let _ = self.render_sidebar(window, cx);
            }
            // Windows and Linux: the start window's menus below the title row (macOS has them in the system's menu bar).
            let d = d.child(self.render_title_row(window, cx));
            // A window under 720 px has the menus at its bottom, below the start view (K0061, `narrow_layout.rs`).
            let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
            // (Batch 2 item 1: a narrow start window has no menu bar at all: its room is the logo's, the recent files', 選択's and 新規作成's.)
            let bar = crate::start_menu::shows_bar() && !crate::narrow_layout::is_narrow(window);
            let d = d.when(bar && !at_bottom, |d| d.child(self.render_menu_bar(window, cx)));
            self.apply_edge_colors(true, if bar && at_bottom { crate::safe_area::BottomRow::Bars } else { crate::safe_area::BottomRow::Plain }, window, cx);
            let narrow = f32::from(window.viewport_size().width) < crate::start_view::NARROW_WIDTH;
            return d.child(self.render_start_view(narrow, window, cx)).when(bar && at_bottom, |d| d.child(self.render_menu_bar(window, cx)));
        }
        // A window under 720 px (K0061): the fingers' home is the bottom, so the menu bar and the toolbar are below the document and the
        // status bar, and they are not hidden by the toolbar's ^ (which is not shown there).
        let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
        let compact = self.chrome_compact && !at_bottom;
        // A soft keyboard is up (K0064, `keyboard_toolbar.rs`): its toolbar is at the window's bottom, over the keyboard. The bars that
        // are at the bottom of a narrow window are under it (not shown: two toolbars are not shown at once).
        self.sync_soft_keyboard();
        let keyboard_bar = self.keyboard_toolbar_shown();
        let keyboard_height = if keyboard_bar { self.soft_keyboard.height } else { 0.0 };
        // K0133 item 10: while the menu search is open (its list hangs from the toolbar's button, which is not drawn under the keyboard's own toolbar) the bars stay and the keyboard's toolbar waits.
        let keyboard_toolbar_drawn = keyboard_bar && self.toolbar_search_open != Some("menu-search");
        let bottom_bars = !keyboard_toolbar_drawn;
        let focus = with_format!(self, chrome_hidden(self));
        let show_menu_bar = self.show_menu_bar;
        let show_toolbar = self.show_toolbar;
        let show_title_row = !self.is_read_only() || show_menu_bar || {
            #[cfg(target_arch = "wasm32")]
            {
                crate::embed::show_close() || crate::embed::show_download()
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                true
            }
        };
        let sidebar = if focus || self.grid_only {
            self.right_pane = Default::default();
            None
        } else {
            self.render_sidebar(window, cx)
        };
        self.body_width = f32::from(window.viewport_size().width) - paddings_total_of(window) - crate::safe_area::current()[0] - crate::safe_area::current()[2] - if sidebar.is_some() { self.sidebar_width.max(crate::chrome::SIDEBAR_WIDTH) } else { 0.0 };
        let body = with_format!(self, render_body(self, window, cx));
        // K0089: a row of the body that goes under the toolbar in a narrow touch window (the worksheet's formula bar); it is drawn after the body, which leaves it out.
        let bottom_row = if at_bottom && !focus { with_format!(self, render_bottom_row(self, window, cx)) } else { None };
        self.apply_edge_colors(true, self.bottom_row_kind(at_bottom, bottom_bars, keyboard_bar, focus, bottom_row.is_some()), window, cx);
        if self.grid_only {
            return d.child(div().relative().flex().flex_col().flex_1().min_w_0().min_h_0().child(body).child(crate::input::input_region(cx)));
        }
        d.when(!compact && !focus && show_title_row, |d| d.child(self.render_title_row(window, cx)))
            .when(!at_bottom && !compact && !focus && show_menu_bar, |d| d.child(self.render_menu_bar(window, cx)))
            .when(!at_bottom && !focus && show_toolbar, |d| d.child(self.render_toolbar(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    // Text input goes to the format (shell/input.rs).
                    .child(div().relative().flex().flex_col().flex_1().min_w_0().min_h_0().child(body).child(crate::input::input_region(cx)))
                    .children(sidebar),
            )
            .when(!focus && (bottom_bars || !at_bottom), |d| d.child(self.render_status_bar(at_bottom && self.is_touch_device(), cx)))
            .when(at_bottom && bottom_bars && !focus && show_menu_bar, |d| d.child(self.render_menu_bar(window, cx)))
            .when(at_bottom && bottom_bars && !focus && show_toolbar, |d| d.child(self.render_toolbar(window, cx)))
            // The row stays with the soft keyboard up: just above the keyboard's toolbar (K0064 hides the menu bar and the toolbar; the typing is seen).
            .children(bottom_row)
            .when(keyboard_bar, |d| d.when(keyboard_toolbar_drawn, |d| d.child(self.render_keyboard_toolbar(window, cx))).child(div().w_full().h(px(keyboard_height)).flex_none()))
    }

    /// The row that is last at the bottom of the window now (what `render_window` lays out in this order: the status bar, the menu bar and the toolbar of a narrow touch window's bottom, the
    /// format's own row, the keyboard's toolbar and the keyboard).
    pub fn bottom_row_kind(&self, at_bottom: bool, bottom_bars: bool, keyboard_bar: bool, focus: bool, has_bottom_row: bool) -> crate::safe_area::BottomRow {
        use crate::safe_area::BottomRow;
        if keyboard_bar {
            BottomRow::Keyboard
        } else if has_bottom_row {
            BottomRow::Plain
        } else if at_bottom && bottom_bars && !focus && (self.show_toolbar || self.show_menu_bar) {
            BottomRow::Bars
        } else if !focus {
            BottomRow::Status
        } else {
            BottomRow::Plain
        }
    }

    /// The bands of the screen above and below the safe area are the colours of the rows next to them (K0058 iOS, K0102 Android; `safe_area::edge_colors`). iOS hands them to the
    /// view behind the window; the other systems have the window's root paint them over its safe-area margins (`safe_area_bands`), which are nothing where there is no safe area.
    fn apply_edge_colors(&self, title_row: bool, bottom: crate::safe_area::BottomRow, _window: &Window, cx: &App) {
        let rgb = |c: Hsla| -> u32 {
            let c: Rgba = c.into();
            ((c.r * 255.0).round() as u32) << 16 | ((c.g * 255.0).round() as u32) << 8 | (c.b * 255.0).round() as u32
        };
        let theme = cx.theme();
        // (Batch 2 item 6: the title row's colour as the chrome shows it now, in the dark appearance too: `APP_BG` is the light one.)
        let app_bg = rgb(crate::palette::rgb(crate::chrome::APP_BG).into());
        let (top, bottom) = crate::safe_area::edge_colors(title_row, bottom, app_bg, rgb(theme.background), rgb(theme.title_bar));
        self.edge_colors.set((top, bottom));
        #[cfg(target_os = "ios")]
        gpui_ios::set_edge_colors(top, bottom);
        // K0133 item 11: Android's status bar and navigation bar are the title row's colour and the last row's (the notch's sides are not left black).
        #[cfg(target_os = "android")]
        gpui_android::set_edge_colors(top, bottom);
    }

    /// The root's safe-area margins painted: above, the title row's colour; below, the last row's (K0102). Over the margins only (the root's padding keeps the content off them).
    fn safe_area_bands(&self, d: Stateful<Div>) -> Stateful<Div> {
        use crate::safe_area::Side;
        let area = crate::safe_area::current();
        let (top_color, bottom_color) = self.edge_colors.get();
        // (Batch 2 item 6: the bands are what `safe_area::bands` says; the sides' bands lie between the top and the bottom ones.)
        crate::safe_area::bands(area, top_color, bottom_color).into_iter().fold(d, |d, (side, thickness, color)| {
            let band = div().absolute().bg(rgb(color));
            d.child(match side {
                Side::Top => band.top_0().left_0().right_0().h(px(thickness)),
                Side::Bottom => band.bottom_0().left_0().right_0().h(px(thickness)),
                Side::Left => band.top(px(area[1])).bottom(px(area[3])).left_0().w(px(thickness)),
                Side::Right => band.top(px(area[1])).bottom(px(area[3])).right_0().w(px(thickness)),
            })
        })
    }

    /// Apply a font size (in points) chosen or typed in the toolbar font size pulldown (#120).
    pub(crate) fn commit_toolbar_font_size(&mut self,window:&mut Window,cx:&mut Context<Self>){
        if self.font_size_edit_dirty && let Some(value)=parse_font_size(self.font_size_edit_input.read(cx).value().as_str()) {self.font_size_edit_dirty=false;self.set_toolbar_font_size(value,window,cx);}
        self.focus_handle.focus(window,cx);cx.notify();
    }
    pub fn set_toolbar_font_size(&mut self, pt: f32, window: &mut Window, cx: &mut Context<Self>) {
        with_format!(self, set_font_size(self, pt, window, cx));
    }

    /// Open the toolbar's "メニューを検索" (`menu-search`) popup and focus its search input (#147).
    pub fn open_toolbar_menu_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        crate::menu_search_history::invalidate();
        let input = self.ensure_toolbar_search_input("menu-search", window, cx);
        let scroll = self.ensure_toolbar_search_scroll("menu-search");
        scroll.set_offset(Point::default());
        self.toolbar_search_open = Some("menu-search");
        self.toolbar_search_selected.insert("menu-search", None);
        input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Open the searchable list `id` over `items` without a button of its own to click (the settings dialog's add menu): the search
    /// field is shown whatever the number of items and has the focus, nothing is highlighted until a key is typed. The list is drawn by
    /// the dropdown whose popup has the id `id` (`Dropdown::with_button`), and Enter, the arrows, Escape and the pointer work as in every
    /// searchable list.
    #[allow(dead_code)] // The settings dialog's add menu used it; kept as the way to open a searchable list without a button.
    pub(crate) fn open_searchable_list(&mut self, id: &'static str, items: Vec<crate::chrome::MenuItem>, spec: crate::chrome::dropdown::ListSpec, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        let input = self.ensure_toolbar_search_input(id, window, cx);
        let scroll = self.ensure_toolbar_search_scroll(id);
        scroll.set_offset(Point::default());
        self.font_size_menu_open = false;
        self.toolbar_search_spec = Some((id, spec));
        self.toolbar_search_open = Some(id);
        self.toolbar_search_popup_items = Some((id, items));
        self.toolbar_search_selected.insert(id, None);
        input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// How the searchable list `id` was asked to be shown (the default for a list opened by its own button).
    pub(crate) fn searchable_list_spec(&self, id: &str) -> crate::chrome::dropdown::ListSpec {
        self.toolbar_search_spec.filter(|(spec_id, _)| *spec_id == id).map(|(_, spec)| spec).unwrap_or_default()
    }

    /// The scroll handle of the menu search's list (the one `open_toolbar_menu_search` opens), if it has been made. For the scenarios of
    /// `tasks/doc/test-design/K0078.md`.
    pub fn menu_search_scroll(&self) -> Option<ScrollHandle> {
        self.toolbar_search_scrolls.get("menu-search").cloned()
    }

    /// Get or create a `ScrollHandle` for a searchable dropdown menu (#125, #127).
    pub(crate) fn ensure_toolbar_search_scroll(&mut self, id: &'static str) -> ScrollHandle {
        self.toolbar_search_scrolls
            .entry(id)
            .or_insert_with(ScrollHandle::new)
            .clone()
    }

    /// Get or create a cleanable search `InputState` for a searchable dropdown menu (#98, #103, #127).
    pub fn ensure_toolbar_search_input(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let placeholder = crate::i18n::text("fix.menu.search-placeholder");
        if let Some(existing) = self.toolbar_search_inputs.get(id) {
            // The field is kept between openings: its hint follows the language shown now (it was the language of the first opening).
            let existing = existing.clone();
            if self.toolbar_search_hints.get(id).is_none_or(|shown| shown.as_str() != &*placeholder) {
                self.toolbar_search_hints.insert(id, placeholder.to_string());
                existing.update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
            }
            return existing;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()));
        cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, window, cx| {
            match event {
                InputEvent::Change => {
                    this.toolbar_search_selected.insert(id, None);
                    if let Some(scroll) = this.toolbar_search_scrolls.get(id) {
                        scroll.set_offset(Point::default());
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.activate_top_toolbar_search_match(id, window, cx);
                }
                _ => {}
            }
        })
        .detach();
        self.toolbar_search_hints.insert(id, placeholder.to_string());
        self.toolbar_search_inputs.insert(id, input.clone());
        input
    }

    /// Dismiss the top dropdown before any parent-dialog action, independent of input focus.
    pub(crate) fn dismiss_toolbar_dropdown(&mut self,window:&mut Window,cx:&mut Context<Self>)->bool {
        let Some(id)=self.toolbar_search_open.take() else{return false;};
        self.toolbar_search_popup_items=None;
        self.toolbar_search_selected.insert(id,None);
        if self.dialog.active {if let Some(focus)=self.dialog.focus.as_ref(){focus.focus(window,cx);}}
        else {self.focus_handle.focus(window,cx);}
        cx.notify();true
    }

    /// Own list navigation before input bindings, including lists without a search field.
    fn toolbar_dropdown_keystroke(&mut self,id:&'static str,key:&Keystroke,window:&mut Window,cx:&mut Context<Self>)->bool {
        let items=self.toolbar_search_popup_items.as_ref().filter(|(popup,_)|*popup==id).map(|(_,items)|items.clone()).unwrap_or_else(||self.searchable_menu_items_for(id));
        let spec=self.searchable_list_spec(id);
        let search=crate::settings_dialog::list_has_search(id,items.len())||spec.always_search;
        match key.key.as_str() {
            "enter"=>{self.activate_top_toolbar_search_match(id,window,cx);true}
            "escape"=>self.dismiss_toolbar_dropdown(window,cx),
            "up"|"down"|"pageup"|"pagedown"=>{
                let query=if search {self.toolbar_search_inputs.get(id).map(|i|i.read(cx).value().to_string()).unwrap_or_default()}else{String::new()};
                let matched=self.search_rows(id,&items,&query);
                if id=="menu-search" && key.key=="down" && matched.iter().any(|item|item.id!=crate::chrome::MENU_SEARCH_HISTORY_ITEM && item.enabled()) {self.record_menu_search(&query);}
                let row_h=crate::chrome::dropdown_row_height(id);let max_rows=spec.rows.unwrap_or_else(||(((f32::from(window.viewport_size().height)-214.).max(224.)/row_h).floor() as usize).max(8));
                let visible=items.len().clamp(1,max_rows);let page=visible.saturating_sub(1).max(1) as isize;
                let delta=match key.key.as_str(){"up"=>-1,"down"=>1,"pageup"=>-page,_=>page};
                if let Some(index)=crate::chrome::step_enabled_menu_index(&matched,self.toolbar_search_selected.get(id).copied().flatten(),delta){
                    self.toolbar_search_selected.insert(id,Some(index));
                    if let Some(scroll)=self.toolbar_search_scrolls.get(id){crate::chrome::scroll_row_into_view(scroll,index,row_h,visible as f32*row_h);}
                    cx.notify();
                }true
            }
            _=>!search && key.key_char.is_some(),
        }
    }

    /// When Enter is pressed in a searchable dropdown menu, execute the keyboard-selected item or (if a query is typed) the top matched item (#98, #103, #127).
    pub fn activate_top_toolbar_search_match(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.toolbar_search_inputs.get(id).cloned() else {
            return;
        };
        let query = input.read(cx).value().to_string();
        let selected_idx = self.toolbar_search_selected.get(id).copied().flatten();
        if query.trim().is_empty() && selected_idx.is_none() {
            return;
        }
        let items = self.toolbar_search_popup_items.as_ref()
            .filter(|(popup, _)| *popup == id).map(|(_, items)| items.clone())
            .unwrap_or_else(|| self.searchable_menu_items_for(id));
        let matched = self.search_rows(id, &items, &query);
        let chosen = if let Some(idx) = selected_idx {
            matched.get(idx).filter(|item| !item.disabled && item.handler.is_some()).cloned()
        } else {
            matched.into_iter().find(|item| !item.disabled && item.handler.is_some())
        };
        if let Some(item) = chosen
            && let Some(handler) = item.handler
        {
            if item.id == crate::chrome::MENU_SEARCH_HISTORY_ITEM {
                // A lately searched string goes into the field; the list stays open.
                handler(self, window, cx);
                return;
            }
            if id == "menu-search" {
                self.record_menu_search(&query);
            }
            input.update(cx, |state, cx| state.set_value("", window, cx));
            self.toolbar_search_open = None;
            self.toolbar_search_selected.insert(id, None);
            let editor = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                editor.update(cx, |this, cx| handler(this, window, cx)).ok();
            });
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    /// The rows the searchable list `id` shows for `query`: the menu search also lists its history and headings
    /// while nothing is typed (`chrome::menu_search_rows`); the other lists filter their items.
    fn search_rows(&self, id: &str, items: &[crate::chrome::MenuItem], query: &str) -> Vec<crate::chrome::MenuItem> {
        if id == "menu-search" {
            crate::chrome::menu_search_rows(items, query, &crate::menu_search_history::load(self.kind()))
        } else {
            crate::chrome::filter_menu_items(items, query)
        }
    }

    /// Note `text` as searched in the menu search of this kind of screen (written to the settings at once).
    pub(crate) fn record_menu_search(&mut self, text: &str) {
        crate::menu_search_history::record(self.kind(), text);
    }

    /// Put a lately searched string into the menu search field (a "履歴" row was chosen).
    pub(crate) fn set_menu_search_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.ensure_toolbar_search_input("menu-search", window, cx);
        let text = text.to_string();
        input.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
        self.toolbar_search_selected.insert("menu-search", None);
        cx.notify();
    }

    /// Return the menu items for a searchable dropdown button `id` (#98, #103, #127).
    pub fn searchable_menu_items_for(&self, id: &str) -> Vec<crate::chrome::MenuItem> {
        if let Some(entries) = with_format!(self, searchable_menu_entries(self, id)) {
            return crate::chrome::flatten_menu_entries(&entries);
        }
        if id == "menu-search" {
            return self.command_search_items();
        }
        for tool in self.toolbar_items() {
            match tool {
                crate::chrome::ToolItem::Button(btn) if btn.id == id => {
                    if let Some(entries) = btn.menu {
                        return crate::chrome::flatten_menu_entries(&entries);
                    }
                }
                crate::chrome::ToolItem::Select { id: item_id, menu, .. } if item_id == id => {
                    return crate::chrome::flatten_menu_entries(&menu);
                }
                _ => {}
            }
        }
        Vec::new()
    }

    /// Display title for this editor window in the Window menu (#111).
    pub fn window_menu_label(&self) -> SharedString {
        let base = self
            .file_name
            .clone()
            .unwrap_or_else(|| crate::file_actions::next_new_file_name(self.format.kind()));
        match self.window_number {
            Some(n) => SharedString::from(format!("{base}:{n}")),
            None => base,
        }
    }

    /// The browser has one window and no Window menu: it only tells the table about it (the AIアシスタント's tools find the document through the table).
    #[cfg(target_family = "wasm")]
    fn sync_open_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::open_documents::OpenDocuments;
        if self.has_document {
            let (handle, me, weak) = (window.window_handle(), self.entity_id, cx.entity().downgrade());
            OpenDocuments::sync(cx, handle, me, weak, self.window_menu_label(), self.kind(), self.is_dirty(), false);
        } else {
            OpenDocuments::unregister(cx, self.entity_id);
        }
    }

    /// Tell the app's table of open documents about this window, and read the table back (once a frame).
    #[cfg(not(target_family = "wasm"))]
    fn sync_open_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::open_documents::OpenDocuments;
        let active = window.is_window_active();
        let activated = active && !self.window_was_active;
        self.window_was_active = active;
        if self.has_document {
            let (handle, me, weak) = (window.window_handle(), self.entity_id, cx.entity().downgrade());
            OpenDocuments::sync(cx, handle, me, weak, self.window_menu_label(), self.kind(), self.is_dirty(), activated);
        } else {
            OpenDocuments::unregister(cx, self.entity_id);
        }
        self.open_documents = OpenDocuments::mru(cx);
    }

    /// Menu entries for the open document windows at the bottom of the Window menu (#111; the redesign's list): in the
    /// order they were opened, at most five (this window always one of them), the current one checked, each with the
    /// screen's icon and a ● when it has unsaved changes. More than five end with 「その他のウィンドウ（N）…」, which
    /// opens the list of windows.
    #[cfg(not(target_family = "wasm"))]
    pub fn open_window_menu_items(&self) -> Vec<crate::chrome::MenuEntry> {
        use crate::chrome::{MenuEntry, MenuItem};
        use crate::menu_context::format_color;
        use crate::window_switcher::document_label;
        const LIMIT: usize = 5;
        const IDS: [&str; LIMIT] = ["window.open.0", "window.open.1", "window.open.2", "window.open.3", "window.open.4"];
        let mut docs = self.open_documents.clone();
        docs.sort_by_key(|d| d.opened_seq);
        let total = docs.len();
        if docs.len() > LIMIT {
            let mine = docs.iter().position(|d| d.id == self.entity_id);
            docs.truncate(LIMIT);
            if let Some(at) = mine.filter(|at| *at >= LIMIT) {
                let _ = at;
                // This window is not among the first five: it takes the last place (the others keep their order).
                let me = self.open_documents.iter().find(|d| d.id == self.entity_id).cloned();
                if let Some(me) = me {
                    docs.pop();
                    docs.push(me);
                }
            }
        }
        let mut entries: Vec<MenuEntry> = Vec::new();
        for (ix, doc) in docs.iter().enumerate() {
            let id = doc.id;
            let is_self = id == self.entity_id;
            entries.push(
                MenuItem::new(IDS[ix], document_label(doc))
                    .checked(is_self)
                    .format_mark(format_color(doc.kind), crate::format::info(doc.kind).icon)
                    .on(move |this, window, cx| this.activate_open_document(id, window, cx))
                    .into(),
            );
        }
        // The start window (no file open) is not a document: it is not listed (#265: "プレゼンテーション1.pptx" was always there).
        if self.has_document && !docs.iter().any(|d| d.id == self.entity_id) {
            // Not in the table yet (before its first frame): this window alone.
            entries.insert(
                0,
                MenuItem::new("window.open.0", self.window_menu_label())
                    .checked(true)
                    .format_mark(format_color(self.kind()), crate::format::info(self.kind()).icon)
                    .on(|_, window, _| window.activate_window())
                    .into(),
            );
        }
        if total > LIMIT {
            let more = crate::i18n::format("window.more", &[("n", &(total - LIMIT))]);
            entries.push(MenuItem::new("window.open.more", more).on(|this, window, cx| this.open_window_switcher(false, window, cx)).into());
        }
        entries
    }

    #[cfg(target_family = "wasm")]
    pub(crate) fn open_window_menu_items(&self) -> Vec<crate::chrome::MenuEntry> {
        Vec::new()
    }
}

/// An element filling its (positioned) parent that calls `f` with the
/// parent's bounds in window coordinates at every prepaint. (gpui-kit's
/// `on_prepaint` adds an absolute child without an inset, which lands after
/// the parent's other children rather than at its origin.)
pub fn bounds_observer(f: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static) -> impl IntoElement {
    canvas(move |bounds, window, cx| f(bounds, window, cx), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

/// An element filling the (positioned) workspace that hands wheel and pinch
/// gestures over it to `BaseEditor::on_wheel_zoom` and `on_pinch_zoom`
/// before anything in the workspace scrolls, and stops the event there when
/// it zooms.
pub fn wheel_zoom_listener(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor_wheel = cx.entity().downgrade();
    let editor_pinch = cx.entity().downgrade();
    let f_wheel = move |event: &ScrollWheelEvent, window: &mut Window, cx: &mut App| {
        editor_wheel.update(cx, |this, cx| this.on_wheel_zoom(event, window, cx)).unwrap_or(false)
    };
    let f_pinch = move |event: &PinchEvent, window: &mut Window, cx: &mut App| {
        editor_pinch.update(cx, |this, cx| this.on_pinch_zoom(event, window, cx)).unwrap_or(false)
    };
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let hitbox_pinch = hitbox.clone();
            let hitbox_wheel = hitbox.clone();
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && (hitbox_wheel.is_hovered(window) || hitbox_wheel.bounds.contains(&event.position))
                    && f_wheel(event, window, cx)
                {
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |event: &PinchEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && (hitbox_pinch.is_hovered(window) || hitbox_pinch.bounds.contains(&event.position))
                    && f_pinch(event, window, cx)
                {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl BaseEditor {
    /// What a touch on the page can change in the window now, for `GestureTransaction` (`shell/gesture.rs`). Here, not there,
    /// because it names every private field of the editor.
    pub(crate) fn take_view_snapshot(&self) -> crate::gesture::ViewSnapshot {
        let editor = self;
        // Every field of both structs is named, so that one added later does not compile until it is decided here.
        // A field is in the snapshot when a touch on the page (a press, a drag, a tap) can change it. The others are
        // panels, dialogs, menus, caches and settings that a touch on the page does not change, or that the document
        // history already carries (`document`).
        let BaseEditor {
                rendered_once: _,
                theme_pick: _,
                focus_handle: _,
                list_focus: _,
                list_scroll: _,
                wheel: _,
                open_menu: _,
                menu_dismissed_at: _,
                menu_notice: _,
                bar_contexts: _,
                #[cfg(not(target_family = "wasm"))]
                open_documents: _,
                #[cfg(not(target_family = "wasm"))]
                window_was_active: _,
                #[cfg(not(target_family = "wasm"))]
                window_switcher: _,
                #[cfg(target_family = "wasm")]
                wheel_at: _,
                #[cfg(target_os = "windows")]
                wheel_notches: _,
                document: _,
                document_memory: _,
                current_slide,
                selection,
                tool,
                shape_edit,
                drag,
                crop_mode: _,
                editing: _,
                workspace_bounds: _,
                workspace_scroll,
                zoom,
                zoom_slider: _,
                status_layout: _,
                zoom_controls_bounds: _,
                logo_bounds: _,
                bar_keys: _,
                draw_button_bounds: _,
                zoom_trigger_bounds: _,
                _zoom_subscription: _,
                zoom_menu_open: _,
                zoom_input: _,
                _zoom_input_subscription: _,
                zoom_dialog_open: _,
                zoom_dialog_input: _,
                _zoom_dialog_subscription: _,
                entity_id: _,
                font_size_menu_open: _,
                font_size_edit_input: _,
                font_size_edit_dirty: _,
                _font_size_edit_subscription: _,
                font_size_input: _,
                _font_size_input_subscription: _,
                font_size_scroll: _,
                font_size_selected: _,
                font_size_filtering: _,
                toolbar_search_inputs: _,
                toolbar_search_hints: _,
                toolbar_search_scrolls: _,
                toolbar_search_selected: _,
                toolbar_search_open: _,
                toolbar_search_spec: _,
                toolbar_dropdown_instance: _,
                toolbar_search_popup_items: _,
                sidebar_scroll: _,
                resources: _,
                picture_watch: _,
                file_name: _,
                status: _,
                save_note: _,
                chart_ranges: _,
                grid_only: _,
                replace_fonts: _,
                rename_file: _,
                dicom_dialog: _,
                host: _,
                #[cfg(not(target_family = "wasm"))]
                password_dialog: _,
                settings: _,
                #[cfg(not(target_family = "wasm"))]
                recent_files: _,
                #[cfg(not(target_family = "wasm"))]
                protection_password: _,
                recent_colors: _,
                last_colors: _,
                last_choices: _,
                #[cfg(not(target_family = "wasm"))]
                recent_scroll: _,
                start_new_scroll: _,
                title_name_geometry: _,
                dropdown_surface: _,
                #[cfg(not(target_family = "wasm"))]
                recent_exists: _,
                #[cfg(not(target_family = "wasm"))]
                recent_checking: _,
                has_document: _,
                closed: _,
                #[cfg(target_family = "wasm")]
                web_open_generation: _,
                loading: _,
                format,
                format_prefs: _,
                sidebar_open: _,
                sidebar_was_open: _,
                last_find_query: _,
                sidebar_layout: _,
                active_row_dnd: _,
                link_hover: _,
                link_text_positions: _,
                link_popup: _,
                theme_colors_ui: _,
                dialog: _,
                _dialog_keystrokes: _,
                ruler_settings_open: _,
                gesture: _,
                ruler_settings_ui: _,
                right_pane: _,
                sidebar_width: _,
                sidebar_drag: _,
                symbol: _,
                outline_open: _,
                ruler_unit: _,
                gridlines_open: _,
                chrome_compact: _,
                toolbar_bounds: _,
                slideshow_pill_width: _,
                body_width: _,
                touch_seen: _,
                mouse_seen: _,
                last_touch_at: _,
                arrow_group: _,
                edge_colors: _,
                touch_down: _,
                menu_bar_scroll: _,
                toolbar_scroll: _,
                touch_scroll: _,
                overscroll_x: _,
                overscroll_y: _,
                soft_keyboard: _,
                keyboard_closed: _,
                ime_entered: _,
                kb_scroll: _,
                splitter_lines: _,
                keyboard_toolbar_scroll: _,
                source: _,
                #[cfg(not(target_family = "wasm"))]
                path: _,
                file_id: _,
                window_number: _,
                save_confirm_dialog_open: _,
                msgbox: _,
                panel_message: _,
                alert: _,
                ask: _,
                about_open: _,
                comment_delete: _,
                // The CMYK display and the print panel's undo point are settings, not what a touch changes.
                soft_proof: _,
                print_cmyk_origin: _,
                cmyk_notice: _,
                signature: _,
                save_loss_acknowledged: _,
                infobar_forced: _,
                close_window_after_confirm: _,
                office_path_confirm_dialog_open: _,
                watch: _,
                side_by_side: _,
                sync_scrolling: _,
                side_by_side_peer: _,
                is_syncing_scroll: _,
                last_synced_scroll: _,
                is_recovered: _,
                active_autorecover_file: _,
                autorecover_settings: _,
                recover_unsaved: _,
                autorecover_off: _,
                last_autorecover_ms: _,
                autorecover_timer_started: _,
                is_repaired: _,
                repair_summary: _,
                repair_report: _,
                opened_from_legacy: _,
                read_only: _,
                file_read_only: _,
                update_log: _,
                modify_unlocked: _,
                show_menu_bar: _,
                show_toolbar: _,
                is_csv_streaming: _,
                jtd_original: _,
                jtd_gallery: _,
                jtd_gallery_body: _,
                jtd_thumbnail: _,
                jtd_thumbnail_previous: _,
                jtd_gallery_generation: _,
                #[cfg(not(target_family = "wasm"))]
                jtd_source_path: _,
                #[cfg(target_family = "wasm")]
                html_rasters: _,
                ai_panel: _,
                ai_chat: _,
        } = editor;
        let crate::shape_state::ShapeEditState {
                selection: shape_selection,
                drag: shape_drag,
                shift: shape_shift,
                clipboard: _,
                clipboard_groups: _,
                edit: shape_edit_text,
                positions: _,
                goal_x: shape_goal_x,
                pending_click: shape_pending_click,
                spell_cache: _,
                guides: _,
                gridlines: _,
                snap_to_grid: _,
                snap_to_shape: _,
                hide_smart_guides: _,
                align_to_slide: _,
                chart_panel: _,
                chart_data: _,
                compress_panel: _,
                theme_panel: _,
                autocorrect: _,
                symbols: _,
                character_format_copy: _,
                shape_format_copy: _,
                paragraph_format_copy: _,
                clipboard_stamp: _,
                read_only_dismissed: _,
                defaults: _,
                link_mode: _,
                pending_chain_copies: _,
                chain_display_cache: _,
                chain_select_all: _,
                pastes: _,
                clipboard_slide: _,
                crop_panel: _,
                frame_panel: _,
                find: _,
                spelling: _,
                header_footer: _,
                selection_pane: _,
                thesaurus: _,
                size_panel: _,
                insets_panel: _,
                glow_panel: _,
                shadow_panel: _,
                gradient_panel: _,
                paragraph_panel: _,
                alt_text_panel: _,
                popup: _,
        } = shape_edit;
        crate::gesture::ViewSnapshot {
            selection: *selection,
            current_slide: *current_slide,
            tool: *tool,
            drag: drag.clone(),
            shape_selection: shape_selection.clone(),
            shape_drag: shape_drag.clone(),
            shape_shift: *shape_shift,
            shape_edit: shape_edit_text.clone(),
            shape_goal_x: *shape_goal_x,
            shape_pending_click: *shape_pending_click,
            zoom: *zoom,
            scroll: workspace_scroll.offset(),
            format: format.gesture_view(),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::{MAX_ZOOM, MIN_ZOOM, parse_percent, wheel_zooms, zoom_axis_offset, zoom_levels};
    use gpui_kit::Modifiers;

    #[test]
    fn zoom_levels_step_from_100() {
        let levels = zoom_levels();
        assert_eq!(levels, [358, 299, 249, 207, 173, 144, 120, 100, 80, 64, 51, 41, 33, 26, 21, 17, 13, 11]);
        assert!(levels.iter().all(|&p| p as f32 <= MAX_ZOOM * 100.0 && p as f32 >= MIN_ZOOM * 100.0));
    }

    #[test]
    fn percent_is_read_with_or_without_the_sign() {
        assert_eq!(parse_percent("150"), Some(150.0));
        assert_eq!(parse_percent(" 72.5 % "), Some(72.5));
        assert_eq!(parse_percent("80％"), Some(80.0));
        assert_eq!(parse_percent("abc"), None);
        assert_eq!(parse_percent("0"), None);
        assert_eq!(parse_percent(""), None);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        // The page at 40 in the content, scrolled by -300: the pointer at 250
        // in the view is 510 into the page, and 1020 once the zoom doubles,
        // which the new scrolling brings under the pointer.
        let offset = zoom_axis_offset(250.0, 1000.0, -300.0, 40.0, 40.0, 2.0, 5000.0);
        assert_eq!(250.0 - offset - 40.0, 1020.0);
        // The scrolling stays within the content: at its start, and at its end.
        assert_eq!(zoom_axis_offset(500.0, 1000.0, 0.0, 40.0, 40.0, 0.5, 3000.0), 0.0);
        assert_eq!(zoom_axis_offset(990.0, 1000.0, -2000.0, 40.0, 40.0, 1.0, 2500.0), -1500.0);
    }

    #[test]
    fn the_zoom_modifier_follows_the_platform() {
        let ctrl = Modifiers { control: true, ..Default::default() };
        let cmd_ctrl = Modifiers { control: true, platform: true, ..Default::default() };
        let cmd = Modifiers { platform: true, ..Default::default() };
        assert!(wheel_zooms(&cmd_ctrl, true));
        assert!(wheel_zooms(&ctrl, true));
        assert!(wheel_zooms(&cmd, true));
        assert!(wheel_zooms(&ctrl, false));
        assert!(wheel_zooms(&cmd, false));
        assert!(!wheel_zooms(&Modifiers::default(), false));
        assert!(!wheel_zooms(&Modifiers::default(), true));
    }
}

impl BaseEditor {
    /// The name a window shows for its file: the file's own, else the name a new file is given (Book1: it is kept for a new
    /// file of any format; it was in `xlsx/window_hide.rs`).
    pub fn workbook_display_name(&self) -> String {
        self.file_name
            .as_ref()
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::i18n::text("Book1").to_string())
    }
}

/// The window's side paddings (Linux's shadow drawn inside the viewport).
fn paddings_total_of(window: &Window) -> f32 {
    let paddings = gpui_kit::component::window_paddings(window);
    f32::from(paddings.left + paddings.right)
}
