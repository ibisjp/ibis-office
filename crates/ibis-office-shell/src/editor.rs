// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The presentation editor window: state, editing operations and layout.
//!
//! Rendering is split by area: `chrome.rs`, `status_bar.rs`, `workspace.rs` and
//! `thumbnails.rs` add `impl BaseEditor` blocks for their part of the window.

use crate::chrome::TypedNumber as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::PopupMenu;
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
use crate::format::{state_for_model, with_format};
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
/// How many times the watching of the pictures (`watch_pictures`) woke, in all the windows: none while no picture changes (#384, R11).
static PICTURE_WATCH_WAKES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many times the watching of the pictures woke (the scenarios of #384).
pub fn picture_watch_wakes() -> u64 {
    PICTURE_WATCH_WAKES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Cadence of progressive updates when a slide's pictures take longer than this to decode (K0217: 200 ms per user request).
const SLIDE_PROGRESS_STEP_MS: u64 = 200;

/// State of a slide transition hold (K0217): keeps the previously drawn slide on screen up to 200 ms so a fast slide renders whole in one frame, and for slower slides paces progress to
/// at most one step every 200 ms without ever showing a blank page.
pub(crate) struct SlideHold {
    target: SlideId,
    holding: Option<SlideId>,
    allowed: Option<ibis_office_render::shape_view::AllowedPictures>,
    gate_open: bool,
    change_serial: u64,
    token: u64,
    _timer: Option<Task<()>>,
}

/// Open submenu popup anchored beside a searchable toolbar dropdown row (K0286).
pub(crate) struct ToolbarDropdownSubmenu {
    pub(crate) dropdown_id: &'static str,
    pub(crate) item_id: &'static str,
    pub(crate) popup: Entity<PopupMenu>,
    anchor: Anchor,
    position: Point<Pixels>,
    pending_select_first: bool,
    frames: u8,
    _dismiss: Subscription,
}

/// Maximum nesting depth when wrapping static UI submenu entries (K0286; UI menus never exceed a few levels).
const MAX_SUBMENU_DEPTH: usize = 8;

/// Wrap every item handler in `entries` so activating a submenu command closes both the submenu and its parent dropdown before running (K0286).
fn wrap_toolbar_submenu_entries(entries: &[crate::chrome::MenuEntry], dropdown_id: &'static str, depth: usize) -> Vec<crate::chrome::MenuEntry> {
    if depth >= MAX_SUBMENU_DEPTH {
        return Vec::new();
    }
    entries
        .iter()
        .map(|entry| match entry {
            crate::chrome::MenuEntry::Item(item) => {
                let mut item = item.clone();
                if let Some(orig) = item.handler.take() {
                    item.handler = Some(std::rc::Rc::new(move |this, window, cx| {
                        if let Some(input) = this.toolbar_search_inputs.get(dropdown_id).cloned() {
                            input.update(cx, |state, cx| state.set_value("", window, cx));
                        }
                        this.close_toolbar_search_dropdown(dropdown_id, cx);
                        this.focus_handle.focus(window, cx);
                        orig(this, window, cx);
                    }));
                }
                crate::chrome::MenuEntry::Item(item)
            }
            crate::chrome::MenuEntry::Submenu(sub) => {
                let mut sub = sub.clone();
                sub.items = wrap_toolbar_submenu_entries(&sub.items, dropdown_id, depth + 1);
                crate::chrome::MenuEntry::Submenu(sub)
            }
            other => other.clone(),
        })
        .collect()
}

/// Space kept around the slide inside the workspace, in pixels.
const WORKSPACE_MARGIN: f32 = 40.0;
/// Space kept around a slide fitted to the workspace, in pixels: room for
/// its shadow and little more, as in PowerPoint.
const FIT_MARGIN: f32 = 8.0;

/// Pixels per inch at 100% zoom (#431): 96 on Windows, Linux, and the Web (matching Office on Windows and CSS/browser 96 dpi),
/// and 72 on macOS, iOS, and Android (a point is one pixel, as in Word, PowerPoint, and Excel for Mac, #41).
/// The slide, a page, and a worksheet share this constant.
pub const PX_PER_INCH_AT_100: f32 = if cfg!(any(target_os = "macos", target_os = "ios", target_os = "android")) { 72.0 } else { 96.0 };
/// A worksheet's pixels per inch at 100%, shared with [`PX_PER_INCH_AT_100`].
pub const SHEET_PX_PER_INCH_AT_100: f32 = PX_PER_INCH_AT_100;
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

/// Maximum number of picture files accepted in a single external or Web drop batch (K0230).
const MAX_DROPPED_PICTURES: usize = 64;
/// Maximum byte size of a single dropped picture file read into memory (128 MiB, K0230).
const MAX_DROPPED_PICTURE_BYTES: u64 = 128 * 1024 * 1024;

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
    /// Open document tabs in this window (always non-empty; Stage 0 starts with length 1).
    /// Window-level state (AI conversation D39, geometry, chrome, menus, modals) lives on
    /// `BaseEditor`; document-owned state lives on each [`crate::tab_document::TabDocument`]
    /// and is transparently accessible on the active tab via `Deref`/`DerefMut`.
    pub tabs: Vec<crate::tab_document::TabDocument>,
    /// Index of the active tab inside [`Self::tabs`] (always `< self.tabs.len()`).
    pub active_tab: usize,
    /// The theme reference of the theme square of a colour palette just picked, for the format that takes the colour to keep (see
    /// `picked_color`). Cleared when another square is picked.
    pub theme_pick: Option<ibis_doc_model::ThemeRef>,
    /// Focus of the workspace; key presses reach the editor through it.
    pub focus_handle: FocusHandle,
    /// Root focus anchor on `BaseEditor`'s outer element (not a tab stop): when focus is blurred or left on an unmounted handle,
    /// anchoring here keeps window-level actions (`Print`, `Save`, `⌘P`, macOS `NSMenu`) routed through `BaseEditor` while leaving
    /// every text field blurred (K0247 R11 / K0241).
    pub(crate) window_focus: FocusHandle,
    /// Focus of the slide list.
    pub list_focus: FocusHandle,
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
    /// Bounds of the workspace around the slide, from the last prepaint.
    pub workspace_bounds: Option<Bounds<Pixels>>,
    /// The zoom slider of the status bar, in percent.
    pub(crate) zoom_slider: Entity<SliderState>,
    /// Where the status bar was drawn last, in window coordinates: its left
    /// and right edges and the zoom slider's left edge (the sheet tabs'
    /// scrollbar lies between the tabs' left edge and the slider).
    pub status_layout: std::rc::Rc<std::cell::Cell<[f32; 3]>>,
    /// How much of the status bar's zoom is folded away for want of room (#459), and what the fold is decided from (`status_bar::ZoomFold`).
    pub(crate) status_zoom_fold: std::rc::Rc<std::cell::Cell<crate::status_bar::ZoomFold>>,
    /// Floating non-modal toast notification (`K0264`).
    pub(crate) toast: crate::chrome::toast::ToastState,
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
    pub zoom_input: Entity<InputState>,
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
    /// The toolbar size control's field (`chrome::font_size::TOOLBAR_FONT_SIZE`).
    pub font_size_edit: crate::chrome::font_size::FontSizeEdit,
    /// The size control whose pulldown `font_size_menu_open` is about (the toolbar's, or a dialog's: GitHub issue #380).
    pub font_size_menu_target: crate::chrome::font_size::FontSizeTarget,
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
    /// Open submenu anchored beside a searchable toolbar dropdown row (K0286).
    pub(crate) toolbar_search_submenu: Option<ToolbarDropdownSubmenu>,
    /// Painted bounds of submenu-bearing rows in searchable dropdowns of this window, keyed by `(dropdown_id, item_id)` (K0286).
    pub(crate) toolbar_dropdown_row_bounds: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<(&'static str, &'static str), Bounds<Pixels>>>>,
    /// Scroll handle for the right-pane sidebar body (#151).
    pub sidebar_scroll: ScrollHandle,
    /// The right pane's own focus (K0228): a trap the Tab of its parts goes round in, and what a press on the pane's blank takes; `None` until the pane is first drawn.
    pub pane_focus: Option<FocusHandle>,
    /// The 図形の書式 pane of a selection with a picture shows its 画像 tab, not 図形 (K0180; `shape_format_pane::PictureTab`). It starts on 画像
    /// (what a picture is selected for) and keeps the last choice.
    pub shape_pane_picture_tab: bool,
    /// The workbook's grid only (no title row, menus, toolbar, side pane or status bar): a workbook editor
    /// embedded in a panel of another editor (the chart's データの編集 in the presentation's pane).
    pub grid_only: bool,
    /// The AIアシスタント panel while it is open in the right pane (#229). One per window (K0214 D39).
    pub ai_panel: Option<crate::ai::panel::AiPanelState>,
    /// The AIアシスタント conversation (kept while the app runs, also with the panel closed). One per window (K0214 D39).
    pub ai_chat: crate::ai::chat_ui::AiChat,
    /// ツール > 設定 (the modal dialog of the app's settings: `shell/settings_dialog.rs`).
    pub settings: Option<crate::settings_dialog::SettingsDialog>,
    /// Recently opened files, most recent first, for ファイル > 履歴.
    #[cfg(not(target_family = "wasm"))]
    pub recent_files: Vec<std::path::PathBuf>,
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
    /// Last frame's `narrow_layout::is_narrow(window)` (`< 720px`) for seamless title-bar mode switches (`K0269` D7 / T14).
    pub last_narrow_title: Option<bool>,
    /// Last painted bounds of the narrow `< 720px` `title-file-name` button so the shared `PopupMenu` anchors directly below it (`K0269` R03).
    pub title_file_name_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Where the open list of a dropdown was drawn last in this window (K0133 item 8: a touch outside it only closes it).
    pub dropdown_surface: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Whether each file of the recent list exists, checked once on a background thread (a network share
    /// may be slow), not at every paint; a path with no entry yet is drawn as existing. Cleared when the
    /// start view shows again (`close_file`).
    #[cfg(not(target_family = "wasm"))]
    pub recent_exists: std::collections::HashMap<std::path::PathBuf, bool>,
    /// Where each of them is, as a phone names it (`working_copy::place`), asked with `recent_exists`.
    pub(crate) recent_places: std::collections::HashMap<std::path::PathBuf, gpui_kit::SharedString>,
    /// The check of `recent_exists` is running.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) recent_checking: std::cell::Cell<bool>,
    /// The window was made as a start window (`open_window_at`): it takes the document window's size when a document is first shown in it (K0191), not when the placeholder is put up (a file that cannot be read leaves it).
    pub(crate) resize_when_loaded: bool,
    /// Last non-minimized window presentation state (`Normal` or `Maximized`, K0233 R13b): kept so closing while minimized preserves the pre-minimize state.
    pub(crate) last_visible_window_state: crate::app::WindowState,
    /// Programmatic maximize/zoom was just requested (`open_window` or start-to-document); ignore transient `Normal` bounds events until it takes effect.
    pub(crate) awaiting_maximize: bool,
    /// What each format keeps for this window over the files loaded into it (`FormatEditor::new_prefs`): one of every
    /// format, never looked into here.
    pub(crate) format_prefs: Vec<Box<dyn std::any::Any>>,
    /// The sidebar is asked for (the title row's toggle, a panel opened). Whether it is on screen is `right_pane`.
    pub sidebar_open: bool,
    /// Order of open right-pane panels (oldest first, active front last; K0251).
    pub(crate) right_pane_stack: Vec<&'static str>,
    /// Right-pane candidate keys active on the previous frame (K0251: detects newly opened panels centrally).
    pub(crate) right_pane_prev_active: Vec<&'static str>,
    /// Whether the right pane was on screen at the last draw: when it goes (closed by whatever way), the keys go back to the document if the pane's field had them (#310).
    sidebar_was_open: bool,
    /// The last text typed into the find panel (kept after the panel closes: ⌘G / Shift+⌘G find with it).
    pub last_find_query: String,
    pub(crate) sidebar_layout: std::rc::Rc<std::cell::Cell<super::chrome::panel::PanelMeasurements>>,
    /// The row drag and drop of the scrolling tables on screen (Escape gives it up).
    pub active_row_dnd: Option<super::chrome::row_dnd::RowDnd>,
    pub link_hover: bool,
    /// The cursor a drag in the document area keeps (K0142 T32, `drag_cursor.rs`).
    pub drag_cursor: crate::drag_cursor::DragCursor,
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
    /// A document's ruler measurement unit (ルーラーの測定単位, DOCX-VIEW-013).
    pub ruler_unit: RulerUnit,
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
    /// The height the body has over the soft keyboard and its toolbar, as this frame lays it out (`narrow_layout::typing_room`); `None` with no keyboard over the window.
    pub typing_room: Option<f32>,
    /// The title row, the menu bar, the toolbar and the status bar are away for the body's sake: a phone on its side with the keyboard up.
    pub(crate) bars_away: bool,
    /// Of the bars that are away the toolbar is shown: one of its fields is typed in.
    pub(crate) toolbar_kept: bool,
    /// The body's width and the scale of the fitted page when no keyboard was over the window: over a phone's keyboard the page keeps that scale (`page_content`).
    pub(crate) fit_without_keyboard: Option<(f32, f32)>,
    /// K0091: the ⌄ of the keyboard's toolbar closed the soft keyboard: the window takes no text input (`accepts_text_now`) until the user taps a place on the page
    /// (`on_touch_session`) or another file is loaded. The caret, the selection and what is being edited are kept.
    pub keyboard_closed: bool,
    /// K0140: the text the app took in when it ended the input method's composition itself (the focus went to another place: `end_ime_session`), kept for the input method's own commit of the same text
    /// that may follow (the Windows input method commits a click's composition too): `ime_replace_text` ignores that one commit. Ended by a key press, a new composition or the commit.
    pub(crate) ime_entered: Option<String>,
    /// K0168: true when `ime_entered` was set by window deactivation (`sync_open_documents`); survives the first
    /// non-modifier keystroke after reactivation so macOS IMK's late `insertText:` inside `handleEvent:` is deduplicated.
    pub(crate) ime_entered_from_deactivate: bool,
    /// What the soft keyboard's scrolling last saw (`keyboard_scroll.rs`): the keyboard's height and where what is typed into is on the content, and how many more frames to look.
    pub(crate) kb_scroll: crate::keyboard_scroll::KeyboardScroll,
    /// Per-window state for `reveal_dialog_caret` (`keyboard_scroll.rs`, K0239): kept on each editor so another window never resets it.
    pub(crate) dialog_reveal: crate::keyboard_scroll::DialogReveal,
    /// The places the splitters (the lines a finger can take hold of, K0084) were drawn at: kept again with each render (`splitter_mark`).
    pub(crate) splitter_lines: std::rc::Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    /// The sideways scroll of the keyboard toolbar's buttons (K0064).
    pub keyboard_toolbar_scroll: ScrollHandle,
    /// The open message box's buttons and the one the keyboard is on (shell/message_box.rs).
    pub(crate) msgbox: crate::message_box::MessageBoxKeys,
    /// A message box with OK only (title, message), over the dimmed window: an error the user must see, such as a save
    /// dialog that could not open (shell/dialog.rs `show_alert`).
    pub alert: Option<(SharedString, SharedString)>,
    /// A question with OK and キャンセル (title, message, what OK does), over the window (shell/dialog.rs `ask`).
    pub ask: Option<crate::dialog::PendingAsk>,
    /// A whole number asked for (how many columns or rows to add), over the window (shell/count_question.rs `ask_count`).
    pub count_question: Option<crate::count_question::CountQuestion>,
    /// The About dialog inside the window, while it is open (shell/about.rs `render_modal`, on every platform).
    pub(crate) about_open: bool,
    /// Downloaded fonts and dictionaries with their licence files, refreshed each time About opens (#257).
    pub(crate) about_licenses: Vec<crate::about::DownloadedLicenseItem>,
    /// Where the list of them is scrolled to.
    pub(crate) about_licenses_scroll: ScrollHandle,
    /// Open licence text child dialog over About (#257, uiDesignRule.md §3).
    pub(crate) about_license_view: Option<crate::about::AboutLicenseView>,
    /// Whether the confirmation dialog asking to specify the Office executable path is open (#26).
    pub office_path_confirm_dialog_open: bool,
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
    /// The window has been rendered at least once (the セットアップ dialog of the startup check does not open before the first frame).
    pub rendered_once: bool,
    /// Whether the menu bar is shown (false by default when ?view=1 unless ?menuBar=1).
    pub show_menu_bar: bool,
    /// Whether the toolbar is shown (false by default when ?view=1 unless ?toolBar=1).
    pub show_toolbar: bool,
    /// K0214: pending multi-tab / window close confirmation flow (D33 / Q8 / Q9).
    pub(crate) pending_close: Option<PendingClose>,
    /// K0214 / K0213: horizontal scroll state of the shared document tab bar.
    pub(crate) tab_bar_scroll: ScrollHandle,
    /// K0214 / K0213: in-progress tab drag within the tab bar (T6 / Q10).
    pub(crate) tab_drag: Option<crate::chrome::tab_bar::TabDragState>,
    /// Last-painted bounds of each tab in the tab bar (used for drag target calculation).
    pub(crate) tab_bounds: std::rc::Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    /// Last-painted bounds of the whole document tab bar strip (used for cross-window & detach hit testing, K0214 D34).
    pub(crate) tab_bar_bounds: std::rc::Rc<std::cell::RefCell<Bounds<Pixels>>>,
    /// Deferred cross-window transfer awaiting D45 confirmation (1-tab window with pending AI proposal; Q35).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) pending_tab_transfer: Option<crate::chrome::tab_bar::PendingTabTransfer>,
    /// Window-level flag ensuring at most one autorecover timer runs per window across tab moves (`K0214` Q42).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) window_autorecover_timer_started: bool,
    /// K0213 D10: `document_id` of the primary document opened via `IbisOfficeHandle.load()` (for `snapshot()` and read-only inheritance).
    pub(crate) primary_host_document_id: Option<u64>,
    /// K0213: window-level guard so at most one host auto-save timer loop runs per window across all open tabs.
    pub(crate) window_host_auto_save_timer_started: bool,
    /// Optional test hook overriding external resource fetching (K0260 scenarios). `None` in production.
    pub external_resource_fetcher: Option<std::rc::Rc<dyn Fn(&str) -> Result<ibis_formats::eml_fetch::FetchedImage, String>>>,
    /// Document IDs with an external resource fetch currently in flight (prevents duplicate fetches per tab without blocking other tabs).
    pub(crate) external_resource_loading: std::collections::HashSet<u64>,
    /// #392 H1: per-window shape-text caret blink state (isolated per window; stops blinking when unfocused or inactive).
    pub(crate) caret_blink: crate::text_edit::CaretBlinkState,
}

/// Pending close confirmation sequence for multi-tab windows (K0214 T5 / D33 / Q8 / Q9).
#[derive(Clone, Debug)]
pub(crate) enum PendingClose {
    /// Closing a single tab (`document_id`) while keeping the window and other tabs open.
    SingleTab(u64),
    /// Closing the whole window: remaining unsaved/proposal tab `document_id`s to confirm sequentially.
    /// No tab is removed until every entry is confirmed; cancelling aborts without closing anything.
    WindowTabs { remaining: Vec<u64> },
}

impl std::ops::Deref for BaseEditor {
    type Target = crate::tab_document::TabDocument;

    fn deref(&self) -> &Self::Target {
        &self.tabs[self.active_tab]
    }
}

impl std::ops::DerefMut for BaseEditor {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tabs[self.active_tab]
    }
}

impl BaseEditor {
    /// Whether the start window will resize to document bounds on its next load (K0191 / K0214 Q43).
    #[cfg(any(test, feature = "scenarios"))]
    pub fn resize_when_loaded(&self) -> bool {
        self.resize_when_loaded
    }

    /// Set `resize_when_loaded` in scenarios (K0214 Q43).
    #[cfg(any(test, feature = "scenarios"))]
    pub fn set_resize_when_loaded(&mut self, value: bool) {
        self.resize_when_loaded = value;
    }

    /// The active tab's document state (K0213 / K0214 Stage 0).
    pub fn active_tab(&self) -> &crate::tab_document::TabDocument {
        &self.tabs[self.active_tab]
    }

    /// Mutable access to the active tab's document state (K0213 / K0214 Stage 0).
    pub fn active_tab_mut(&mut self) -> &mut crate::tab_document::TabDocument {
        &mut self.tabs[self.active_tab]
    }

    /// All open tabs in this window in display order.
    pub fn tabs(&self) -> &[crate::tab_document::TabDocument] {
        &self.tabs
    }

    /// Number of open tabs in this window (always `>= 1`).
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Zero-based index of the active tab.
    pub fn active_tab_index(&self) -> usize {
        self.active_tab
    }

    /// Borrow a tab by index.
    pub fn tab(&self, index: usize) -> Option<&crate::tab_document::TabDocument> {
        self.tabs.get(index)
    }

    /// Mutably borrow a tab by index.
    pub fn tab_mut(&mut self, index: usize) -> Option<&mut crate::tab_document::TabDocument> {
        self.tabs.get_mut(index)
    }

    /// Immutable numeric `document_id` of the active tab (`w<n>`, K0214 D38).
    pub fn active_document_id(&self) -> u64 {
        self.tabs[self.active_tab].document_id
    }

    /// Immutable MCP / AI tool handle (`w<n>`) of the active tab.
    pub fn active_document_id_string(&self) -> String {
        self.tabs[self.active_tab].document_id_string()
    }

    /// Locate a tab index by its immutable `document_id`.
    pub fn tab_index_by_document_id(&self, document_id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.document_id == document_id)
    }

    /// Borrow a tab by its immutable `document_id`.
    pub fn tab_by_document_id(&self, document_id: u64) -> Option<&crate::tab_document::TabDocument> {
        self.tabs.iter().find(|t| t.document_id == document_id)
    }

    /// Mutably borrow a tab by its immutable `document_id`.
    pub fn tab_by_document_id_mut(&mut self, document_id: u64) -> Option<&mut crate::tab_document::TabDocument> {
        self.tabs.iter_mut().find(|t| t.document_id == document_id)
    }

    /// Append a new tab to this window and return its index.
    pub fn push_tab(&mut self, tab: crate::tab_document::TabDocument) -> usize {
        let idx = self.tabs.len();
        self.tabs.push(tab);
        idx
    }

    /// Switch the active tab to `index`; returns `false` if `index` is out of bounds.
    pub fn switch_tab(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        self.active_tab = index;
        true
    }

    /// Remove and return the tab at `index` when more than one tab is open, preserving
    /// the D35 active-tab rule (right neighbour first, otherwise left neighbour).
    /// Returns `None` if `index` is out of bounds or it is the last remaining tab.
    pub fn take_tab(&mut self, index: usize) -> Option<crate::tab_document::TabDocument> {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(index);
        if self.active_tab > index || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1).min(self.tabs.len() - 1);
        }
        Some(removed)
    }

    /// Temporarily point `active_tab` to the tab with `document_id` while running `f`, then restore the previously active tab.
    /// Returns `None` if no tab with `document_id` exists in this window.
    pub(crate) fn with_tab_active<R>(&mut self, document_id: u64, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let target_idx = self.tab_index_by_document_id(document_id)?;
        let prev_id = self.active_document_id();
        self.active_tab = target_idx;
        let out = f(self);
        if let Some(prev_idx) = self.tab_index_by_document_id(prev_id) {
            self.active_tab = prev_idx;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        }
        Some(out)
    }

    /// Clean up transient popups and commit pending edits before switching tabs.
    fn prepare_tab_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        self.commit_composition(window, cx);
        crate::text_field_registry::commit_focused_composition(window, cx);
        if self.open_menu.is_some() {
            self.close_menu(cx);
        }
        self.dismiss_toolbar_dropdown(window, cx);
        self.font_size_menu_open = false;
        self.set_zoom_menu_open(false, window, cx);
        self.shape_edit.popup = None;
        // K0214 D39: keep window-level AI panel open on the right-pane stack across tab switches.
        if self.ai_panel.is_some() {
            self.right_pane_stack.retain(|&k| k == crate::chrome::AI_PANE_KEY);
            self.right_pane_prev_active.retain(|&k| k == crate::chrome::AI_PANE_KEY);
        } else {
            self.right_pane_stack.clear();
            self.right_pane_prev_active.clear();
        }
    }

    /// Update window title, sidebar default, menus, and `OpenDocuments` after changing active tab.
    fn after_tab_activated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_panel.is_none() {
            self.sidebar_open = !self.is_read_only() && !with_format!(self, sidebar_on_request());
        }
        if self.has_document {
            self.refresh_window_title(window);
            #[cfg(not(target_family = "wasm"))]
            self.start_autorecover_timer(window, cx);
        } else {
            window.set_window_title(&crate::start_view::start_title());
        }
        crate::app::set_app_menus(cx);
        self.tab_bar_scroll.scroll_to_item(self.active_tab);
        self.sync_open_documents_now(window, cx);
        cx.notify();
    }

    /// Switch the active tab to `index`, committing edits on the previous tab and updating chrome (K0214 T3/T8/Q24).
    pub fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() || index == self.active_tab {
            return;
        }
        let prev_kind = self.kind();
        self.prepare_tab_switch(window, cx);
        self.switch_tab(index);
        if !self.ai_chat.is_busy() && self.kind() != prev_kind {
            self.ai_chat.clear_promoted();
        }
        self.after_tab_activated(window, cx);
    }

    /// Step to the next (`forward = true`) or previous (`forward = false`) tab, wrapping around (K0214 T8/Q12).
    pub fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.tabs.len();
        if len < 2 {
            return;
        }
        let next = if forward { (self.active_tab + 1) % len } else { (self.active_tab + len - 1) % len };
        self.select_tab(next, window, cx);
    }

    /// Jump to tab by 1-based shortcut digit: `1..=8` selects index `digit - 1`, `9` selects the last tab (K0214 T8/D35).
    pub fn select_tab_by_shortcut(&mut self, digit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.tabs.len();
        if len < 2 || digit == 0 {
            return;
        }
        let target = if digit >= 9 { len - 1 } else { digit - 1 };
        if target < len {
            self.select_tab(target, window, cx);
        }
    }

    /// Append a new empty file as a new tab in this window and make it active (K0214 T2/T4/T11).
    pub(crate) fn open_new_tab(
        &mut self,
        opened: ibis_formats::Opened,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.prepare_tab_switch(window, cx);
        let tab = crate::tab_document::TabDocument::new_empty(window, cx);
        let doc_id = tab.document_id;
        let idx = self.push_tab(tab);
        self.switch_tab(idx);
        self.show_new(opened, name, window, cx);
        self.after_tab_activated(window, cx);
        doc_id
    }

    /// Create and open a new blank tab of `kind` in this window (tab bar `+` / `▼`, K0214 D32).
    pub fn new_tab_of_kind(&mut self, kind: ibis_formats::Kind, window: &mut Window, cx: &mut Context<Self>) {
        let opened = match crate::file_actions::new_opened(kind) {
            Ok(opened) => opened,
            Err(err) => {
                self.status = Some(crate::i18n::format("file.new-failed", &[("error", &err)]).into());
                return cx.notify();
            }
        };
        let name = crate::file_actions::next_new_file_name(kind);
        if self.has_document {
            self.open_new_tab(opened, name, window, cx);
        } else {
            self.show_new(opened, name, window, cx);
        }
    }

    /// Open `path` in a freshly appended tab of this window (K0214 T2 / Q3 / Q43).
    #[cfg(not(target_family = "wasm"))]
    pub fn open_path_in_new_tab(
        &mut self,
        path: std::path::PathBuf,
        slide: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let doc_id = self.new_tab_for_open(window, cx);
        self.open_path(path, slide, window, cx);
        doc_id
    }

    /// An empty tab in front, for a document that is about to be put in it; its document id.
    pub(crate) fn new_tab_for_open(&mut self, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        self.prepare_tab_switch(window, cx);
        let tab = crate::tab_document::TabDocument::new_empty(window, cx);
        let doc_id = tab.document_id;
        let idx = self.push_tab(tab);
        self.switch_tab(idx);
        doc_id
    }

    /// `setup` in a tab of its own of this window (in the tab in front while that shows no document): where another window would be opened and there is only this one.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn set_up_in_new_tab(&mut self, setup: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>), window: &mut Window, cx: &mut Context<Self>) {
        if self.has_document {
            self.new_tab_for_open(window, cx);
        }
        setup(self, window, cx);
        self.after_tab_activated(window, cx);
    }

    /// Replace the single placeholder initial tab with an already-populated detached `TabDocument` (K0214 D36 / T20).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn replace_initial_tab_with(
        &mut self,
        tab: crate::tab_document::TabDocument,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.clear();
        self.tabs.push(tab);
        self.active_tab = 0;
        self.resize_when_loaded = false;
        self.after_tab_activated(window, cx);
    }

    /// Single core function for reordering a tab within this window (K0214 T6 / Q10 / Q26 / Q41).
    pub fn move_tab(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let len = self.tabs.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        let active_id = self.active_document_id();
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(new_active) = self.tab_index_by_document_id(active_id) {
            self.active_tab = new_active;
        }
        self.sync_open_documents_now(window, cx);
        cx.notify();
        true
    }

    /// Extract tab `index` from a multi-tab window for transfer or detach (`K0214` Q41 single core primitive).
    pub(crate) fn take_tab_for_transfer(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<crate::tab_document::TabDocument> {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return None;
        }
        if index == self.active_tab {
            self.prepare_tab_switch(window, cx);
        }
        let tab = self.take_tab(index)?;
        self.after_tab_activated(window, cx);
        Some(tab)
    }

    /// Extract the sole remaining tab from a 1-tab window for transfer or merge (`K0214` Q30 / Q31 / Q41).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn take_last_tab_for_transfer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<crate::tab_document::TabDocument> {
        if self.tabs.len() != 1 {
            return None;
        }
        self.prepare_tab_switch(window, cx);
        let placeholder = crate::tab_document::TabDocument::new_empty(window, cx);
        let tab = std::mem::replace(&mut self.tabs[0], placeholder);
        self.active_tab = 0;
        crate::open_documents::OpenDocuments::unregister(cx, self.entity_id);
        Some(tab)
    }

    /// Insert a transferred [`TabDocument`] at `insert_index` (or at the end when `None`), activate it,
    /// and sync menus / `OpenDocuments` / autorecover timer (`K0214` Q27 / Q30 / Q41 / Q42).
    pub(crate) fn receive_transferred_tab(
        &mut self,
        tab: crate::tab_document::TabDocument,
        insert_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_tab_switch(window, cx);
        // Replace an empty start-view placeholder tab instead of leaving an empty tab alongside the transferred file.
        if self.tabs.len() == 1 && !self.tabs[0].has_document {
            self.tabs[0] = tab;
            self.active_tab = 0;
        } else {
            let idx = insert_index.unwrap_or(self.tabs.len()).min(self.tabs.len());
            self.tabs.insert(idx, tab);
            self.active_tab = idx;
        }
        self.resize_when_loaded = false;
        self.after_tab_activated(window, cx);
    }

    /// Detach the tab at `index` into a new window of its own, keeping all state and its immutable `document_id` (K0214 D36 / T28 / Q40 / Q41).
    #[cfg(not(target_family = "wasm"))]
    pub fn detach_tab_to_new_window(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        crate::chrome::tab_bar::detach_document_tab(self, index, None, window, cx)
    }

    /// Merge all tabs from every other document window into this window (K0214 D36 / T10 / Q41).
    #[cfg(not(target_family = "wasm"))]
    pub fn merge_all_windows_into_current(&mut self, window: &mut Window, cx: &mut Context<Self>) -> usize {
        crate::chrome::tab_bar::merge_all_windows_into_tab_bar(self, window, cx)
    }

    /// Transfer tab `index` into another ibisOffice window through the single transfer core (`K0214` D34 / T19 / T28 / Q27 / Q40 / Q41).
    #[cfg(not(target_family = "wasm"))]
    pub fn transfer_tab_to_other_window(
        &mut self,
        index: usize,
        target_window: AnyWindowHandle,
        target_entity: EntityId,
        insert_index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> crate::chrome::tab_bar::TransferOutcome {
        crate::chrome::tab_bar::transfer_tab_to_window(
            self,
            index,
            target_window,
            target_entity,
            insert_index,
            false,
            window,
            cx,
        )
    }

    /// Confirm the pending D45 tab transfer (closes the 1-tab source window after discarding its pending AI proposal; `Q35`).
    #[cfg(not(target_family = "wasm"))]
    pub fn confirm_pending_tab_transfer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pending) = self.pending_tab_transfer.take() else { return false };
        let Some(idx) = self.tab_index_by_document_id(pending.document_id) else {
            cx.notify();
            return false;
        };
        crate::chrome::tab_bar::transfer_tab_to_window(
            self,
            idx,
            pending.target_window,
            pending.target_entity,
            pending.insert_index,
            true,
            window,
            cx,
        ) == crate::chrome::tab_bar::TransferOutcome::Moved
    }

    /// Cancel the pending D45 tab transfer, leaving the source window, tab, and pending AI proposal intact (`Q35`).
    #[cfg(not(target_family = "wasm"))]
    pub fn cancel_pending_tab_transfer(&mut self, cx: &mut Context<Self>) {
        if self.pending_tab_transfer.take().is_some() {
            cx.notify();
        }
    }

    /// Whether the D45 confirmation dialog for transferring a sole tab with a pending AI proposal is open (`Q35`).
    #[cfg(not(target_family = "wasm"))]
    pub fn pending_tab_transfer_open(&self) -> bool {
        self.pending_tab_transfer.is_some()
    }

    /// Start a tab drag at window-local position `local_pos` (same path as mouse-down on a tab; `K0214` T18..T26).
    pub fn begin_tab_drag_at(&mut self, index: usize, local_pos: Point<Pixels>, window: &Window) {
        crate::chrome::tab_bar::begin_tab_drag(self, index, local_pos, window);
    }

    /// Update an active tab drag with window-local and global screen positions (same path as `on_pointer_move`; `K0214` T18..T26).
    pub fn update_tab_drag_at(
        &mut self,
        local_pos: Point<Pixels>,
        screen_pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        crate::chrome::tab_bar::update_tab_drag(self, local_pos, screen_pos, window, cx)
    }

    /// Finish an active tab drag (same path as `on_pointer_up`; `K0214` T18..T26).
    pub fn finish_tab_drag_now(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> crate::chrome::tab_bar::TabDragFinish {
        crate::chrome::tab_bar::finish_tab_drag(self, window, cx)
    }

    /// Cancel an active tab drag (same path as Escape / window deactivation / dragged tab close; `K0214` Q37).
    pub fn cancel_tab_drag_now(&mut self, cx: &mut Context<Self>) -> bool {
        crate::chrome::tab_bar::cancel_tab_drag(self, cx)
    }

    /// Current drag classification while a tab drag is active (after threshold; `K0214` Q36 / Q37).
    pub fn tab_drag_destination(&self) -> Option<crate::chrome::tab_bar::TabDragDestination> {
        self.tab_drag.as_ref().filter(|d| d.dragging).map(|d| d.destination)
    }

    /// Recorded bounds of each tab in the document tab bar (last painted frame).
    pub fn tab_bounds_snapshot(&self) -> Vec<Bounds<Pixels>> {
        self.tab_bounds.borrow().clone()
    }

    /// Recorded bounds of the whole document tab bar strip (last painted frame).
    pub fn tab_bar_bounds_snapshot(&self) -> Bounds<Pixels> {
        *self.tab_bar_bounds.borrow()
    }

    /// Whether the tabs overflow the strip, so that it scrolls (last laid out frame; K0289).
    pub fn tab_strip_overflows(&self) -> bool {
        f32::from(self.tab_bar_scroll.max_offset().x) > 0.5
    }

    /// Whether tab `index` has unsaved changes.
    pub fn tab_is_dirty_at(&self, index: usize) -> bool {
        if index == self.active_tab {
            self.is_dirty()
        } else {
            self.tabs.get(index).is_some_and(|t| t.has_document && t.document.is_dirty())
        }
    }

    /// Whether any tab in this window has unsaved changes.
    pub fn has_any_dirty_tab(&self) -> bool {
        (0..self.tabs.len()).any(|i| self.tab_is_dirty_at(i))
    }

    /// Whether tab `index` needs user confirmation before closing (unsaved changes or pending AI proposal, K0214 Q8/Q18).
    pub fn tab_needs_close_confirm(&self, index: usize) -> bool {
        let Some(tab) = self.tabs.get(index) else { return false };
        if !tab.has_document {
            return false;
        }
        self.tab_is_dirty_at(index) || self.ai_chat.has_proposal_for(&tab.document_id_string())
    }

    /// Whether any tab in this window needs confirmation before closing.
    pub fn has_any_tab_needing_close_confirm(&self) -> bool {
        (0..self.tabs.len()).any(|i| self.tab_needs_close_confirm(i))
    }

    /// Immediately release and remove tab `index` (when `tabs.len() > 1`), activating D35 neighbour (right, else left).
    fn remove_tab_now(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return;
        }
        // K0214 Q37: closing the tab currently being dragged cancels the drag cleanly.
        let closing_id = self.tabs[index].document_id;
        if self.tab_drag.as_ref().is_some_and(|d| d.document_id == closing_id) {
            crate::chrome::tab_bar::cancel_tab_drag(self, cx);
        }
        let was_active = index == self.active_tab;
        if was_active {
            self.prepare_tab_switch(window, cx);
        }
        if let Some(tab) = self.take_tab(index) {
            self.host_on_tab_closed(&tab, cx);
            if let Some(path) = tab.file_path() {
                crate::working_copy::release(&path);
            }
            crate::document_release::released(tab.presentation());
        }
        self.after_tab_activated(window, cx);
    }

    /// Close the tab at `index` (tab `×`, middle click, `Ctrl+W`/`⌘W`, context menu; K0214 T4/T5/Q7/Q8/Q18).
    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() <= 1 {
            self.close_file(&crate::actions::CloseFile, window, cx);
            return;
        }
        if index == self.active_tab {
            self.commit_edit(window, cx);
            self.commit_composition(window, cx);
            crate::text_field_registry::commit_focused_composition(window, cx);
        }
        if self.tab_needs_close_confirm(index) {
            let doc_id = self.tabs[index].document_id;
            self.select_tab(index, window, cx);
            self.pending_close = Some(PendingClose::SingleTab(doc_id));
            self.ask_to_save(false, cx);
            return;
        }
        self.remove_tab_now(index, window, cx);
    }

    /// Close all clean tabs other than `keep_index`; if any other tab is dirty, prompts on the first one.
    pub fn close_other_tabs(&mut self, keep_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(keep_id) = self.tabs.get(keep_index).map(|t| t.document_id) else { return };
        let other_ids: Vec<u64> = self.tabs.iter().filter(|t| t.document_id != keep_id).map(|t| t.document_id).collect();
        for doc_id in other_ids {
            let Some(idx) = self.tab_index_by_document_id(doc_id) else { continue };
            if self.tab_needs_close_confirm(idx) {
                self.close_tab(idx, window, cx);
                return;
            }
            self.remove_tab_now(idx, window, cx);
        }
        if let Some(idx) = self.tab_index_by_document_id(keep_id) {
            self.select_tab(idx, window, cx);
        }
    }

    pub fn new(mut presentation: Presentation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::menu_bar::install_item_row_height();
        crate::app::track_start_window(cx.entity_id(),Some(window.window_handle()),true,cx);
        // When the window's editor is released, the formats let go of what they kept of every tab's document (`document_release`).
        cx.on_release(|this, _| {
            for tab in &this.tabs {
                // K0170: the working copy of a phone's file goes with the window (a window closed by its own button never reaches `force_close_file`).
                if let Some(path) = tab.file_path() {
                    crate::working_copy::release(&path);
                }
                crate::document_release::released(tab.presentation());
            }
        })
        .detach();
        // Whatever changed a document (a command, 元に戻す, a tool of the link, another window on the file) tells the editor of it, and this runs before the draw that follows: the one place where the
        // typefaces the document has others drawn for reach what draws it (K0435). In every tab: a tool can change one that is not in front.
        cx.observe(&cx.entity(), |this, _, _| {
            for tab in &mut this.tabs {
                tab.resources.follow_substitutions(tab.document.presentation());
            }
        })
        .detach();
        let owner = window.window_handle();
        let editor = cx.weak_entity();
        let dialog_keystrokes = cx.intercept_keystrokes(move |event, window, app| {
            if window.window_handle() == owner {
                // K0208: asked before the editor is borrowed below (the field's handler reaches the editor).
                let composing = crate::emacs_keys::composing_now(&event.keystroke, window, app);
                let is_ctrl_tab = event.keystroke.key == "tab"
                    && event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.alt
                    && !event.keystroke.modifiers.platform;
                let ctrl_tab_composing = is_ctrl_tab && window.marked_text_range(app).is_some_and(|r| !r.is_empty());
                editor.update(app, |this, cx| {
                    // K0140 / K0168: a key press ends the memory of what `commit_composition` / `end_ime_session`
                    // entered, except the first non-modifier keystroke after window deactivation (on macOS, IMK
                    // can flush the pre-deactivation composition inside `handleEvent:` right after `KeyDown`).
                    let (clear_entered, next_from_deactivate) = should_clear_ime_entered_on_keystroke(
                        this.ime_entered.as_deref(),
                        this.ime_entered_from_deactivate,
                        event.keystroke.key.as_str(),
                        event.keystroke.key_char.as_deref(),
                    );
                    if clear_entered {
                        this.ime_entered = None;
                    }
                    this.ime_entered_from_deactivate = next_from_deactivate;
                    // A key pressed with Alt held makes a combination, whoever takes the key (the app's own shortcuts, Ctrl+Alt+letter, take it before the bar's
                    // handler sees it): letting go of Alt is then not "Alt alone", which puts the focus on the bar (K0070, F1 of the Windows check).
                    // (A character typed with AltGr comes without its modifiers: `alt_held` says it, #455.)
                    if event.keystroke.modifiers.alt || this.bar_keys.alt_held {
                        this.bar_keys.alt_combo = true;
                    }
                    // K0258 D2 / R04: while the Window List popup is open, Tab / Shift+Tab and
                    // Ctrl+Tab / Ctrl+Shift+Tab step the popup's selection directly before Root's
                    // Tab/TabPrev or format Tab bindings can steal focus from the popup.
                    #[cfg(not(target_family = "wasm"))]
                    if let Some(switcher) = &this.window_switcher
                        && event.keystroke.key == "tab"
                        && !event.keystroke.modifiers.alt
                        && !event.keystroke.modifiers.platform
                    {
                        this.step_window_switcher(event.keystroke.modifiers.shift, switcher.popup_focus_handle(cx), window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    // K0258 D3 / R06: Ctrl+Tab / Ctrl+Shift+Tab must not disturb active IME composition.
                    if is_ctrl_tab
                        && (ctrl_tab_composing
                            || with_format!(this, marked_text_range(this, window, cx)).is_some_and(|r| !r.is_empty()))
                    {
                        cx.stop_propagation();
                        return;
                    }
                    // K0140: a command key (Ctrl, or the platform key on a Mac, with a letter, a digit or a named key, not the modifier alone) moves the focus to a command, whose key binding takes it before the
                    // handlers of the keys: what the input method is composing goes in first (`commit_composition`).
                    let command = event.keystroke.modifiers.platform || (event.keystroke.modifiers.control && !cfg!(target_os = "macos"));
                    if command && !matches!(event.keystroke.key.as_str(), "control" | "shift" | "alt" | "platform" | "cmd" | "meta" | "super" | "function") {
                        this.commit_composition(window, cx);
                        crate::text_field_registry::commit_focused_composition(window, cx);
                    }
                    // Every message box by the keyboard (K0012, shell/message_box.rs): Tab and Shift+Tab move the ring over its
                    // buttons, Enter and Space press the ringed one, Esc presses the cancel.
                    if matches!(this.interaction_layer(), crate::dialog::InteractionLayer::External | crate::dialog::InteractionLayer::Save | crate::dialog::InteractionLayer::FileChanged
                        | crate::dialog::InteractionLayer::CommentDelete | crate::dialog::InteractionLayer::TabTransfer | crate::dialog::InteractionLayer::Alert | crate::dialog::InteractionLayer::Ask | crate::dialog::InteractionLayer::Message)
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
                    // K0214 T26/Q37: Escape cancels an active tab drag (tab-bar PopupMenu handles Escape itself, K0256).
                    if event.keystroke.key == "escape" {
                        if crate::chrome::tab_bar::cancel_tab_drag(this, cx) {
                            cx.stop_propagation();
                            return;
                        }
                    }
                    // K0214 T8 / D35 / Q12 + K0258 D1: direct multi-tab keyboard shortcuts
                    // (macOS `⌘⇧]` / `⌘⇧[`, `Ctrl+1..9` / `⌘1..9`). On desktop, `Ctrl+Tab` /
                    // `Ctrl+Shift+Tab` is always left to `WindowList` / `WindowListBack` (K0258);
                    // only Web (`wasm`, which has no `window_switcher`) keeps direct `Ctrl+Tab` stepping.
                    #[cfg(not(target_family = "wasm"))]
                    let switcher_open = this.window_switcher.is_some();
                    #[cfg(target_family = "wasm")]
                    let switcher_open = false;
                    if this.has_document
                        && this.tabs.len() >= 2
                        && !this.show_running()
                        && !this.dialog_is_modal()
                        && this.open_menu.is_none()
                        && this.toolbar_search_open.is_none()
                        && !switcher_open
                        && !composing
                        && this.editing.is_none()
                        && !with_format!(this, has_pending_edit(this))
                        && crate::text_field_registry::focused_field(window, cx).is_none()
                    {
                        let ks = &event.keystroke;
                        #[cfg(target_family = "wasm")]
                        if ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform && ks.key == "tab" {
                            this.step_tab(!ks.modifiers.shift, window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        if crate::app::is_mac()
                            && ks.modifiers.platform
                            && ks.modifiers.shift
                            && !ks.modifiers.control
                            && !ks.modifiers.alt
                            && (ks.key == "]" || ks.key == "[")
                        {
                            this.step_tab(ks.key == "]", window, cx);
                            cx.stop_propagation();
                            return;
                        }
                        let primary_mod = if crate::app::is_mac() {
                            ks.modifiers.platform && !ks.modifiers.control
                        } else {
                            ks.modifiers.control && !ks.modifiers.platform
                        };
                        if primary_mod && !ks.modifiers.alt && !ks.modifiers.shift && ks.key.len() == 1 {
                            if let Some(digit) = ks.key.chars().next().and_then(|c| c.to_digit(10))
                                && (1..=9).contains(&digit)
                            {
                                this.select_tab_by_shortcut(digit as usize, window, cx);
                                cx.stop_propagation();
                                return;
                            }
                        }
                    }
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
                    if event.keystroke.key == "left" && this.close_toolbar_search_submenu(true, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    // K0208: the Mac's Emacs keys (⌃A ⌃E ⌃F ⌃B ⌃N ⌃P ⌃K) where text is typed: one part (`emacs_keys.rs`) turns them into the plain keys.
                    if this.emacs_key(&event.keystroke, composing, window, cx) { return; }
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
        let current_slide = presentation.slides.first().map(|s| s.id).unwrap_or(ibis_doc_model::SlideId(0));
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
        let font_size_edit=crate::chrome::font_size::FontSizeEdit::new(crate::chrome::font_size::TOOLBAR_FONT_SIZE,window,cx);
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
                    let target = this.font_size_menu_target;
                    let candidates = target.matching(&query, this.font_size_filtering);
                    if let Some(idx) = this.font_size_selected
                        && let Some(&pt) = candidates.get(idx)
                    {
                        (target.set)(this, pt, window, cx);
                    } else if let Some(pt) = parse_font_size(&query) {
                        (target.set)(this, pt, window, cx);
                    } else if this.font_size_filtering
                        && let Some(&pt) = candidates.first()
                    {
                        (target.set)(this, pt, window, cx);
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
        let focus_handle = cx.focus_handle();
        // Returning focus to the document body (Blur from any sidebar input) ends any live typing undo session (K0180 U2(b)).
        cx.on_focus(&focus_handle, window, |this, _, _| this.end_typed()).detach();
        // #466: clear Alt / menu-bar focus on window deactivation and ignore Alt held across Alt+Tab reactivation.
        cx.observe_window_activation(window, |this, window, cx| {
            this.bar_window_activation_changed(window.is_window_active(), window, cx);
        })
        .detach();
        let entity_id = cx.entity_id();
        let initial_tab = crate::tab_document::TabDocument::new_with_id(
            entity_id.as_u64(),
            presentation,
            resources,
            format,
            current_slide,
        );
        Self {
            tabs: vec![initial_tab],
            active_tab: 0,
            theme_pick: None,
            focus_handle,
            window_focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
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
            workspace_bounds: None,
            zoom_slider,
            status_layout: Default::default(),
            status_zoom_fold: Default::default(),
            toast: Default::default(),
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
            font_size_edit,font_size_menu_target:crate::chrome::font_size::TOOLBAR_FONT_SIZE,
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
            toolbar_search_submenu: None,
            toolbar_dropdown_row_bounds: Default::default(),
            sidebar_scroll: ScrollHandle::new(),
            pane_focus: None,
            shape_pane_picture_tab: true,
            grid_only: false,
            ai_panel: None,
            ai_chat: Default::default(),
            settings: None,
            #[cfg(not(target_family = "wasm"))]
            recent_files: crate::recent_files::load(),
            recent_colors: Vec::new(),
            last_colors: Default::default(),
            last_choices: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_scroll: ScrollHandle::new(),
            start_new_scroll: ScrollHandle::new(),
            title_name_geometry: Default::default(),
            last_narrow_title: None,
            title_file_name_bounds: Default::default(),
            dropdown_surface: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_exists: Default::default(),
            recent_places: Default::default(),
            #[cfg(not(target_family = "wasm"))]
            recent_checking: Default::default(),
            resize_when_loaded: false,
            last_visible_window_state: crate::app::WindowState::Normal,
            awaiting_maximize: false,
            format_prefs: crate::format::drivers().iter().map(|(_, driver)| driver.new_prefs()).collect(),
            sidebar_open: true,
            right_pane_stack: Vec::new(),
            right_pane_prev_active: Vec::new(),
            sidebar_was_open: true,
            last_find_query: String::new(),
            sidebar_layout:Default::default(),
            active_row_dnd:None,
            link_hover: false,
            drag_cursor: Default::default(),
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
            ruler_unit: RulerUnit::default(),
            chrome_compact: false,
            toolbar_bounds: Default::default(),
            slideshow_pill_width: Default::default(),
            body_width: 0.0,
            touch_seen: false,
            mouse_seen: false,
            last_touch_at: None,
            edge_colors: std::cell::Cell::new((0, 0)),
            touch_down: false,
            menu_bar_scroll: ScrollHandle::new(),
            toolbar_scroll: ScrollHandle::new(),
            touch_scroll: Default::default(),
            overscroll_x: Default::default(),
            overscroll_y: Default::default(),
            soft_keyboard: crate::keyboard_toolbar::SoftKeyboard::HIDDEN,
            typing_room: None,
            bars_away: false,
            toolbar_kept: false,
            fit_without_keyboard: None,
            keyboard_closed: crate::mobile_os::is_mobile_os(),
            ime_entered: None,
            ime_entered_from_deactivate: false,
            kb_scroll: Default::default(),
            dialog_reveal: Default::default(),
            splitter_lines: Default::default(),
            keyboard_toolbar_scroll: ScrollHandle::new(),
            msgbox: Default::default(),
            alert: None,
            ask: None,
            count_question: None,
            about_open: false,
            about_licenses: Vec::new(),
            about_licenses_scroll: ScrollHandle::new(),
            about_license_view: None,
            office_path_confirm_dialog_open: false,
            side_by_side: false,
            sync_scrolling: false,
            side_by_side_peer: None,
            is_syncing_scroll: std::cell::Cell::new(false),
            last_synced_scroll: std::cell::Cell::new(Point::default()),
            rendered_once: false,
            #[cfg(target_arch = "wasm32")]
            show_menu_bar: crate::embed::show_menu_bar(),
            #[cfg(not(target_arch = "wasm32"))]
            show_menu_bar: true,
            #[cfg(target_arch = "wasm32")]
            show_toolbar: crate::embed::show_tool_bar(),
            #[cfg(not(target_arch = "wasm32"))]
            show_toolbar: true,
            pending_close: None,
            tab_bar_scroll: ScrollHandle::new(),
            tab_drag: None,
            tab_bounds: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
            tab_bar_bounds: std::rc::Rc::new(std::cell::RefCell::new(Bounds::default())),
            #[cfg(not(target_family = "wasm"))]
            pending_tab_transfer: None,
            #[cfg(not(target_family = "wasm"))]
            window_autorecover_timer_started: false,
            primary_host_document_id: None,
            window_host_auto_save_timer_started: false,
            external_resource_fetcher: None,
            external_resource_loading: std::collections::HashSet::new(),
            caret_blink: crate::text_edit::CaretBlinkState::default(),
        }
    }

    /// Single window drop entrypoint (K0230 R1/R5/R7/R10): splits dropped external paths into
    /// picture files (read into `(name, bytes)` and routed through `drop_picture_bytes`) and
    /// non-picture files (opened via `open_dropped_files`). Mixed drops do both.
    pub fn handle_external_drop(&mut self, paths: &[std::path::PathBuf], position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let mut pic_paths = Vec::new();
        let mut other_paths = Vec::new();
        for path in paths {
            if ibis_formats::document_types::is_picture_path(path) {
                if pic_paths.len() < MAX_DROPPED_PICTURES {
                    pic_paths.push(path.clone());
                }
            } else {
                other_paths.push(path.clone());
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = position;
        if !pic_paths.is_empty() && self.has_document && !self.is_read_only() && !self.dialog_is_modal() {
            #[cfg(not(target_family = "wasm"))]
            {
                let mut items = Vec::with_capacity(pic_paths.len().min(MAX_DROPPED_PICTURES));
                for path in &pic_paths {
                    match std::fs::metadata(path) {
                        Ok(meta) if meta.len() == 0 => {
                            log::warn!("{}: empty picture file", path.display());
                            continue;
                        }
                        Ok(meta) if meta.len() > MAX_DROPPED_PICTURE_BYTES => {
                            log::warn!("{}: dropped picture exceeds {MAX_DROPPED_PICTURE_BYTES} bytes", path.display());
                            continue;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            log::warn!("{}: {e}", path.display());
                            continue;
                        }
                    }
                    match std::fs::read(path) {
                        Ok(data) if !data.is_empty() => {
                            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            items.push((name, data));
                        }
                        Ok(_) => log::warn!("{}: empty picture file", path.display()),
                        Err(e) => log::warn!("{}: {e}", path.display()),
                    }
                }
                if !items.is_empty() {
                    self.drop_picture_bytes(items, position, window, cx);
                }
            }
        }
        if !other_paths.is_empty() {
            self.open_dropped_files(&other_paths, window, cx);
        }
    }

    /// Single browser drop entrypoint (K0230 R10 / #404 A9): splits dropped `(name, bytes)` into
    /// picture files (routed through the shared `drop_picture_bytes` for all 4 screens) and
    /// document files (opened via `open_web_bytes` on Web, including Marp `.md`).
    pub fn handle_web_drop(&mut self, items: Vec<(String, Vec<u8>)>, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let mut pictures = Vec::new();
        let mut others = Vec::new();
        for (name, data) in items {
            if ibis_formats::document_types::is_picture_name(&name) {
                if pictures.len() < MAX_DROPPED_PICTURES && (data.len() as u64) <= MAX_DROPPED_PICTURE_BYTES {
                    pictures.push((name, data));
                }
            } else {
                others.push((name, data));
            }
        }
        if !pictures.is_empty() && self.has_document && !self.is_read_only() && !self.dialog_is_modal() {
            self.drop_picture_bytes(pictures, position, window, cx);
        }
        if let Some((name, data)) = others.into_iter().next() {
            #[cfg(target_family = "wasm")]
            self.open_web_bytes(name, data, false, window, cx);
            #[cfg(not(target_family = "wasm"))]
            let _ = (name, data);
        }
    }

    /// Path-independent picture drop entrypoint taking `(name, bytes)` pairs and window drop point (K0230 R10/T12, shared by desktop and Web drop).
    pub fn drop_picture_bytes(&mut self, items: Vec<(String, Vec<u8>)>, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.has_document || self.is_read_only() || self.dialog_is_modal() || items.is_empty() {
            return false;
        }
        with_format!(self, drop_pictures(self, items, position, window, cx))
    }

    /// Documents dropped from the Finder on the window are opened: the window's own file is raised, a window with no document takes the
    /// first, the others open in windows of their own. A slide gives the files it does not take (no picture among them) here too.
    pub fn open_dropped_files(&mut self, paths: &[std::path::PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        for path in paths {
            if ibis_formats::Kind::of_path(path).is_some() || ibis_formats::document_types::is_known_openable_or_aux_path(path) {
                // The file this window has (it cannot be looked up from the app while it is updating) is raised, not opened again.
                if let Some(tab_index) = self.tab_index_for_path(path) {
                    self.select_tab(tab_index, window, cx);
                    window.activate_window();
                    continue;
                }
                if crate::open_guard::raise_if_open(path, Some(cx.entity_id()), cx) {
                    continue;
                }
                // A window that shows no document (or an untouched new one) takes the file that was dropped ON it (K0191 T18), not the first such window of the app.
                if self.replaceable_by_open() {
                    self.open_path(path.clone(), None, window, cx);
                    continue;
                }
                if crate::settings::open_multiple_files_in_tabs() {
                    self.open_path_in_new_tab(path.clone(), None, window, cx);
                    continue;
                }
                crate::app::open_path_in_app(path.clone(), cx);
            } else {
                // K0189 D5-B / T16: unsupported files are refused explicitly with their file name and never silently ignored.
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
                let message = crate::i18n::format(
                    "file.open-failed",
                    &[("name", &name), ("error", &crate::fixed_layout::readable(crate::fixed_layout::UNSUPPORTED_FORMAT_ERROR))],
                );
                self.show_open_failed(message.clone().into(), cx);
                self.set_status(message, cx);
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = (paths, window, cx);
    }

    /// Make `source` (of the file just given to `load`) the one saving writes from. `load` changes the model as it opens it
    /// (fields, tables of contents, pages, pivots, row heights, dates), which is not an edit: the model as it is now is
    /// the baseline, so saving without an edit writes the original file (`ibis_formats::Source::rebased`).
    ///
    /// The exception is a table of contents or an index (K0453) the file marks for making again (`w:dirty`, `w:updateFields`): Word makes it as it
    /// opens the file and saves it made (`docx::toc017_unupdated_toc_is_made_on_open`), so that stays a change to save.
    /// A Marp deck (GitHub #404) is another: its source is the deck built from the .md, and the boxes fitted as it opens
    /// (`marp_fit`) are what a .pptx saved from it holds.
    pub fn set_loaded_source(&mut self, source: std::sync::Arc<ibis_formats::Source>) {
        let marked = source.baseline().flow.as_ref().is_some_and(|doc| {
            doc.body.iter().any(|b| {
                matches!(b, ibis_doc_model::Block::Paragraph(p) if ["TOC", "INDEX"].iter().any(|name| p.field_made_on_open(name, doc.update_fields).is_some()))
            })
        });
        self.note_loaded_signatures(&source);
        self.source = Some(if marked || self.presentation().marp.is_some() { source } else { source.rebased(self.presentation()) });
    }

    /// Whether this editor is currently in read-only / viewing mode (either via `--read-only` or during CSV streaming).
    pub fn is_read_only(&self) -> bool {
        self.read_only || self.is_foreign_read_only() || self.host.read_only.is_some() || self.is_xdw() || self.is_csv_streaming || self.is_xlsx_mark_as_final() || self.is_modify_locked() || self.read_only_bar
    }

    /// Whether the open file is a DocuWorks or Visio document (shown, never edited or saved).
    pub(crate) fn is_xdw(&self) -> bool {
        self.presentation().pdf_bytes.as_deref().is_some_and(|bytes| ibis_xdw::is_xdw(bytes) || ibis_vsdx::is_vsdx(bytes))
    }

    pub fn is_foreign_read_only(&self) -> bool {
        self.foreign_original.is_some()
    }

    /// Whether the read-only original is 一太郎's (its gallery of images, its stored thumbnail and what it leaves out are 一太郎's own).
    pub fn is_jtd(&self) -> bool {
        self.is_foreign_read_only() && self.foreign_format == crate::foreign::ForeignFormat::Jtd
    }

    /// What is said when the read-only original would be written.
    pub fn foreign_read_only_message(&self) -> SharedString {
        self.foreign_format.read_only_message()
    }

    fn jtd_omission_notice(notice: &mut String, omissions: Option<ibis_jtd::OmittedContent>) {
        if let Some(omissions) = omissions {
            if omissions.additional_sheets > 0 {
                notice.push_str(&crate::i18n::plural("view.jtd-omitted-sheets", Some(omissions.additional_sheets as u64), &[("count", &omissions.additional_sheets)]));
            }
            if omissions.embedded_objects > 0 {
                notice.push_str(&crate::i18n::format("view.jtd-omitted-objects", &[("count", &omissions.embedded_objects)]));
            }
            if omissions.unplaced_frames > 0 {
                notice.push_str(&crate::i18n::plural("view.jtd-omitted-frames", Some(omissions.unplaced_frames as u64), &[("count", &omissions.unplaced_frames)]));
            }
        }
    }

    pub fn load_foreign(&mut self, format: crate::foreign::ForeignFormat, presentation: Presentation, name: SharedString, bytes: impl Into<std::sync::Arc<[u8]>>, gallery: bool, window: &mut Window, cx: &mut Context<Self>) {
        let bytes = bytes.into();
        let notice = match format {
            crate::foreign::ForeignFormat::Jtd => {
                let omissions = (!gallery).then(|| ibis_jtd::omitted_content(&bytes).ok()).flatten();
                let mut notice = crate::i18n::text(if gallery { "view.jtd-gallery-notice" } else { "view.jtd-read-only-notice" }).to_string();
                if !gallery { Self::jtd_omission_notice(&mut notice, omissions); }
                notice
            }
            crate::foreign::ForeignFormat::Oasys => crate::foreign::oasys_notice(&bytes),
        };
        self.load(presentation, name, window, cx);
        self.foreign_original = Some(bytes);
        self.foreign_format = format;
        self.jtd_gallery = gallery;
        self.document.set_read_only(true);
        self.sidebar_open = false;
        self.set_status(notice, cx);
    }

    /// Inspect unplaced images without treating them as part of the body layout.
    pub fn show_jtd_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.jtd_gallery || !self.is_jtd() { return; }
        let Some(original) = self.foreign_original.clone() else { return; };
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        let generation = self.jtd_gallery_generation;
        #[cfg(target_family = "wasm")]
        self.set_status(crate::i18n::text("view.jtd-gallery-loading").to_string(), cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let current = this.update(cx, |this, _| {
                this.jtd_gallery_generation == generation && !this.jtd_gallery
                    && this.foreign_original.as_ref().is_some_and(|value| std::sync::Arc::ptr_eq(value, &original))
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
                if this.jtd_gallery_generation != generation || this.jtd_gallery || !this.foreign_original.as_ref().is_some_and(|current| std::sync::Arc::ptr_eq(current, &original)) { return; }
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
        let (Some(body), Some(original)) = (self.jtd_gallery_body.take(), self.foreign_original.clone()) else { return; };
        self.replace_jtd_preview(body, original, false, window, cx);
    }

    /// Open a stored snapshot separately; it may be stale or incomplete.
    pub fn show_jtd_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.jtd_thumbnail || !self.is_jtd() { return; }
        let Some(original) = self.foreign_original.clone() else { return; };
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        let generation = self.jtd_gallery_generation;
        #[cfg(target_family = "wasm")]
        self.set_status(crate::i18n::text("view.jtd-thumbnail-loading").to_string(), cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            let current = this.update(cx, |this, _| this.jtd_gallery_generation == generation && !this.jtd_thumbnail
                && this.foreign_original.as_ref().is_some_and(|value| std::sync::Arc::ptr_eq(value, &original))).unwrap_or(false);
            if !current { return; }
            let source = original.clone();
            #[cfg(not(target_family = "wasm"))]
            let result = cx.background_executor().spawn(async move { crate::jtd_preview::thumbnail(&source) }).await;
            #[cfg(target_family = "wasm")]
            let result = crate::jtd_preview::thumbnail(&source);
            #[cfg(target_family = "wasm")]
            if !this.update(cx, |this, _| this.jtd_gallery_generation == generation).unwrap_or(false) { return; }

            this.update_in(cx, |this, window, cx| {
                if this.jtd_gallery_generation != generation || this.jtd_thumbnail || !this.foreign_original.as_ref().is_some_and(|current| std::sync::Arc::ptr_eq(current, &original)) { return; }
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
        let (Some((previous, gallery, body)), Some(original)) = (self.jtd_thumbnail_previous.take(), self.foreign_original.clone()) else { return; };
        self.replace_jtd_preview(previous, original, gallery, window, cx);
        self.jtd_gallery_body = body;
    }

    fn replace_jtd_preview(&mut self, presentation: Presentation, bytes: std::sync::Arc<[u8]>, gallery: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.file_name.clone().unwrap_or_else(|| "document.jtd".into());
        #[cfg(not(target_family = "wasm"))]
        let (path, stamp) = (self.path.clone(), self.watch.known.clone());
        self.load_foreign(crate::foreign::ForeignFormat::Jtd, presentation, name, bytes, gallery, window, cx);
        #[cfg(not(target_family = "wasm"))]
        { self.set_file_path(path); self.watch.known = stamp; }
    }

    /// Convert the recognized preview into a separate editable Word document.
    pub fn edit_foreign_as_docx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_foreign_read_only() || self.read_only || self.jtd_gallery { return; }
        let omissions = self.foreign_original.as_deref().filter(|_| self.is_jtd()).and_then(|bytes| ibis_jtd::omitted_content(bytes).ok());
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
                { self.foreign_source_path = original_path; self.document.set_file(None); }
                let mut notice = crate::i18n::text("file.edit-as-docx-done").to_string();
                Self::jtd_omission_notice(&mut notice, omissions);
                self.set_status(notice, cx);
            }
            Err(error) => self.set_status(crate::i18n::format("file.save-failed", &[("error", &error.to_string())]), cx),
        }
    }

    /// Replace the open presentation, dropping undo history and selection.
    pub fn load(&mut self, mut presentation: Presentation, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // Laid out already, in turns (`open_in_turns.rs`)?
        let prepared = self.prepared.take();
        // The ⌄ of another file is forgotten (K0091). On a phone or a tablet a file that is made or opened has no keyboard until a place to type in is tapped (K0133 item 5: it came up by itself,
        // over the file's first screen); with a mouse and a keyboard the file takes the typing at once.
        self.keyboard_closed = crate::mobile_os::is_mobile_os();
        self.own_copy = None;
        // The rest of the workbook opened before (#418) is not this file's.
        self.book_rest = None;

        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        with_format!(self, show_end(self, window, cx));
        self.opened_from_legacy = presentation.opened_from_legacy;
        self.signature = Default::default();
        self.save_loss_acknowledged = false;
        self.marp_loss_acknowledged = None;
        self.save_as_suggested = None;
        self.marp_auto_save_held = false;
        self.infobar_forced = None;
        self.foreign_original = None;
        self.jtd_gallery = false;
        self.jtd_gallery_body = None;
        self.jtd_thumbnail = false;
        self.jtd_thumbnail_previous = None;
        #[cfg(not(target_family = "wasm"))]
        { self.foreign_source_path = None; self.origin_folder = None; }
        self.xml_view = false;
        self.markdown_split = None;
        self.raw_markdown_serial = None;
        self.modify_unlocked = false;
        self.zoom_menu_open = false;
        self.editing = None;
        self.drag = None;
        self.selection = None;
        self.tool = Tool::Select;
        self.symbol = None;
        let timing = crate::clock::debug_timing::start();
        let in_one_go = prepared.is_none();
        self.resources = match prepared {
            Some(resources) => resources,
            None => self.resources_for(&presentation, window, cx),
        };
        self.watch_pictures(window, cx);
        crate::clock::debug_timing::report("load: resources", timing);
        let timing = crate::clock::debug_timing::start();
        if in_one_go {
            for (_, driver) in crate::format::drivers() {
                driver.prepare_model(&mut presentation, &self.resources, &window.text_system().clone(), Some(&name), true);
            }
        }
        crate::clock::debug_timing::report("load: prepare_model (update_fields_on_open, expand_pages, pivots, row heights)", timing);
        // A presentation's date fields show today, as PowerPoint's do.
        if presentation.flow.is_none() && presentation.workbook.is_none() {
            presentation.refresh_dates(&crate::clock::local_now(), &ibis_formats::script_pieces);
        }
        self.current_slide = presentation.slides.first().map(|s| s.id).unwrap_or(ibis_doc_model::SlideId(0));
        self.last_drawn_slide = None;
        self.slide_hold = None;
        self.format = state_for_model(&presentation, window, cx);
        // What was selected, copied or being typed in the file before is not the new file's (the format's own state is new too).
        self.shape_edit = Default::default();
        // A workbook's and a presentation's right pane is there when asked
        // for (a workbook's tabs have no panel to show until one is chosen;
        // either would take the room of the sheet or the slide, which is
        // fitted to the width without it): `FormatEditor::sidebar_on_request`.
        // K0214 D39: opening/creating another tab in the same window keeps the window-level AI panel open.
        if self.ai_panel.is_some() {
            self.sidebar_open = true;
            self.right_pane_stack.retain(|&k| k == crate::chrome::AI_PANE_KEY);
            self.right_pane_prev_active.retain(|&k| k == crate::chrome::AI_PANE_KEY);
        } else {
            self.sidebar_open = !self.is_read_only() && !with_format!(self, sidebar_on_request());
            self.right_pane_stack.clear();
            self.right_pane_prev_active.clear();
        }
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
        let resize = self.resize_when_loaded && !self.placeholder;
        self.has_document = true;
        // The start window that becomes a document is the size of a document window (K0191) and maximized when the saved state is maximized (K0233 R12).
        #[cfg(not(target_family = "wasm"))]
        if resize {
            self.resize_when_loaded = false;
            let (state, awaiting) = crate::app::resize_to_document_size(window, cx);
            self.last_visible_window_state = state;
            self.awaiting_maximize = awaiting;
        }
        // (The browser's window is the page's: nothing is resized there.)
        #[cfg(target_family = "wasm")]
        let _ = resize;
        crate::app::track_start_window(cx.entity_id(),None,false,cx);
        self.loading = false;
        self.file_id = crate::tab_document::allocate_file_id();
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
        // them as they are; they never run, but for a workbook's on the desktop, which has its own bar (#252).
        let workbook_macros_run = cfg!(any(windows, target_os = "macos", target_os = "linux"));
        self.status = self
            .file_name
            .as_ref()
            .and_then(|n| n.rsplit_once('.'))
            .filter(|(_, ext)| ibis_formats::Kind::has_macros(ext) && !(workbook_macros_run && ext.to_ascii_lowercase().starts_with("xl")))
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
        // Placeholders (`begin_loading`) and the empty reset of `force_close_file` are not a document the page should be told was rendered (#418).
        // Still cancel any previous document's pending frame/drain notices so nothing stale fires later.
        if self.placeholder {
            self.cancel_load_notices();
        } else {
            self.tell_page_loaded(window, cx);
            if self.presentation().external_resources.iter().any(|r| r.auto_load && !r.loaded) {
                self.load_auto_external_resources(window, cx);
            }
        }
        cx.notify();
    }

    /// Loads an empty placeholder or closed-document reset without emitting page load notices (`rendered`/`load-progress`/`load-completed`).
    fn load_placeholder(&mut self, presentation: Presentation, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.placeholder = true;
        self.load(presentation, name, window, cx);
        self.placeholder = false;
    }

    /// Drops the previous document's drain task and invalidates any pending `on_next_frame` `rendered` callback (#418).
    fn cancel_load_notices(&mut self) -> u64 {
        self.rows_drain = None;
        LOAD_SERIAL.with(|s| {
            let next = s.get() + 1;
            s.set(next);
            next
        })
    }

    /// The embedding page is told that the document just loaded is drawn and read (#418): `rendered` once its first frame is drawn, then the
    /// parts read (a workbook's sheets; all of them are read before `load`), then `completed`.
    fn tell_page_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.file_name.clone().unwrap_or_default().to_string();
        let presentation = self.presentation();
        let doc_kind = ibis_formats::Kind::of(presentation);
        let kind = doc_kind.own_extension();
        let total = if doc_kind == ibis_formats::Kind::Workbook { presentation.slides.len().max(1) } else { 1 };
        let drawn = std::rc::Rc::new(std::cell::Cell::new(false));
        {
            let (drawn, name) = (drawn.clone(), name.clone());
            // Told once for this load, and only while it is the latest (a browser may run a frame callback again, or a document be loaded again before its first frame).
            let serial = self.cancel_load_notices();
            window.on_next_frame(move |_, _| {
                if drawn.replace(true) || LOAD_SERIAL.with(|s| s.get()) != serial {
                    return;
                }
                crate::embed::notify_load(crate::embed::LoadNotice::Rendered, &name, kind);
            });
        }
        // After the first frame, what opening left for later is finished a page at a time (a workbook's sheets, `confirm_rows`), each in a
        // task of its own so that the window draws and takes keys in between (#418 R3); each page done is told, then the end. A document
        // that left nothing is told 1 of 1 and the end at once. Another document opening drops the task: this one's end is not told.
        self.rows_drain = Some(cx.spawn_in(window, async move |this, cx| {
            let mut told = None;
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(1)).await;
                if !drawn.get() {
                    continue;
                }
                // What opening already finished (the page shown) is told first.
                if told.is_none() {
                    let Ok(left) = this.update(cx, |this, _| this.rows_unconfirmed()) else {
                        return;
                    };
                    let done = total.saturating_sub(left);
                    told = Some(done);
                    crate::embed::notify_load(crate::embed::LoadNotice::Progress { done, total }, &name, kind);
                    if left == 0 {
                        #[cfg(not(target_family = "wasm"))]
                        crate::timing::mark("load-completed");
                        crate::embed::notify_load(crate::embed::LoadNotice::Completed, &name, kind);
                        return;
                    }
                    continue;
                }
                // Steps (each a piece of a page) for a turn, then the window's.
                let Ok(left) = this.update(cx, |this, cx| {
                    let start = crate::clock::Instant::now();
                    let left = loop {
                        let finished = this.confirm_next_page();
                        let left = this.rows_unconfirmed();
                        if finished || left == 0 || start.elapsed() >= crate::format::WINDOW_TURN {
                            break left;
                        }
                    };
                    this.tell_broken_sheets(cx);
                    left
                }) else {
                    return;
                };
                let done = total.saturating_sub(left);
                if told != Some(done) {
                    told = Some(done);
                    crate::embed::notify_load(crate::embed::LoadNotice::Progress { done, total }, &name, kind);
                }
                if left == 0 {
                    #[cfg(not(target_family = "wasm"))]
                    crate::timing::mark("load-completed");
                    crate::embed::notify_load(crate::embed::LoadNotice::Completed, &name, kind);
                    return;
                }
            }
        }));
    }

    /// Draw again each time a picture is made, for as long as the document is open (#384): the first pass's pictures, and the ones made later (left out for the pixel budget and
    /// asked for by a slide shown after the first pass, dropped from the cache and made again, made of an SVG, made smaller by the browser). It waits for the preload to say so
    /// (`Preload::changed`), with no timer running meanwhile; it ends with the editor, or when another document's pictures are watched (`picture_watch` replaced).
    fn watch_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let preload = self.resources.preload.clone();
        self.picture_watch = Some(cx.spawn_in(window, async move |this, cx| {
            let mut seen = preload.generation();
            let (mut slide_ready, mut all_marked) = (false, false);
            // What is there already is looked at once before the first wait (a document with no picture to make).
            let mut changed = false;
            loop {
                let finished = preload.finished();
                let alive = this.update(cx, |this, cx| {
                    // The empty document shown while a file loads is not timed.
                    if !slide_ready && !this.loading && this.resources.preload.slide_ready(this.slide()) {
                        slide_ready = true;
                        #[cfg(not(target_family = "wasm"))]
                        crate::timing::mark("slide-pictures");
                    }
                    if changed && this.on_pictures_changed(cx) {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
                if finished && slide_ready && !all_marked {
                    all_marked = true;
                    #[cfg(not(target_family = "wasm"))]
                    crate::timing::mark("all-pictures");
                }
                seen = preload.changed(seen).await;
                PICTURE_WATCH_WAKES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                changed = true;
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
                filters: crate::open_filters::open_document_filters(),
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
            // (A Marp deck is told by its front matter: GitHub #404.)
            let kind = name.rsplit_once('.').and_then(|(_, e)| ibis_formats::Kind::of_file(e, &data));
            this.update_in(cx, |this, window, cx| match kind {
                Some(kind) if !this.has_document => this.begin_loading(kind, name.clone(), window, cx),
                _ => this.set_status(crate::i18n::format("file.opening", &[("name", &name)]), cx),
            })
            .ok();
            // Let the empty document show before reading the file, which
            // holds the page while it runs.
            cx.background_executor().timer(std::time::Duration::from_millis(50)).await;
            if let Some(format) = crate::foreign::ForeignFormat::detect(&name, &data) {
                let result = format.read(&data);
                this.update_in(cx, |this, window, cx| {
                    if this.closed != closed || this.web_open_generation != generation { return; }
                    match result {
                        Ok((presentation, gallery)) => this.load_foreign(format, presentation, name, data, gallery, window, cx),
                        Err(err) => {
                            log::error!("{err}");
                            crate::embed::notify_open_failed(&name, &err.to_string());
                            this.fail_loading(crate::i18n::format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&err))]), cx)
                        }
                    }
                }).ok();
                return;
            }
            let progress = this.update(cx, |this, _| this.progress.clone()).unwrap_or_default();
            // A workbook a sheet at a time (#418): the rest is read after the first frame.
            let result = progress.run(|| crate::fixed_layout::open_any_staged(&name, data));
            this.update_in(cx, |this, window, cx| match result {
                // Closed (ファイル > 閉じる) while it was read.
                _ if this.closed != closed || this.web_open_generation != generation => {}
                Ok((opened, rest)) => {
                    // #460 (design D5): a file set to 「常に読み取り専用で開く」 opens with the bar on the Web too.
                    let bar = crate::read_only_recommended::shows_bar(&opened.presentation, this.read_only);
                    this.apply_opened(name, opened, rest, window, cx);
                    this.set_read_only_bar(bar, window);
                    // A file of local storage is not the host's: the host lets go of the one before.
                    if crate::host::is_connected() {
                        this.host_document_changed(crate::host::DocumentSource::Local);
                    }
                }
                Err(err) => {
                    log::error!("{err}");
                    crate::embed::notify_open_failed(&name, &err.to_string());
                    this.fail_loading(crate::i18n::format("file.open-failed", &[("name", &name), ("error", &crate::fixed_layout::readable(&err))]), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// Show a file read from bytes (the browser's local file, a host's file): as the window's document, under `name`.
    /// `rest`: the rest of a workbook opened a sheet at a time (`set_book_rest`).
    pub fn apply_opened(&mut self, name: SharedString, opened: ibis_formats::Opened, rest: Option<ibis_formats::BookRest>, window: &mut Window, cx: &mut Context<Self>) {
        let is_ppsx = name.rsplit_once('.').is_some_and(|(_, e)| ibis_formats::is_slideshow(e));
        let facts = ibis_formats::save_format::SaveFacts::of(&opened.presentation, Some(&name));
        // K0173 R1/R12: keep the original name for every format except templates, via the single `open_policy`.
        let doc_name = if ibis_formats::save_format::open_policy(facts, &name) == ibis_formats::save_format::OpenPolicy::NewFromTemplate {
            crate::file_actions::next_new_file_name(facts.kind)
        } else {
            name
        };
        let import_notice = opened.presentation.import_notice.clone();
        self.load(opened.presentation, doc_name, window, cx);
        self.refresh_window_title(window);
        self.set_loaded_source(std::sync::Arc::new(opened.source));
        self.set_book_rest(rest, window);
        // (A presentation opens without the speaker notes, as a new one does.)
        with_format!(self, file_opened(self));
        if let Some(msg) = build_import_notice(&import_notice) {
            self.set_status(msg, cx);
        }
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
        self.open_read(path, move || crate::read_file::read_file_staged(&read_path), slide, window, cx);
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
        // The kind its extension and its start say (a Marp deck's front matter makes a .md a presentation: GitHub #404).
        let kind = ibis_formats::Kind::of_path(&path);
        match kind {
            Some(kind) if !self.has_document => self.begin_loading(kind, name.clone(), window, cx),
            _ => self.set_status(crate::i18n::format("file.opening", &[("name", &name)]), cx),
        }
        // What the file is as the read starts: a change by another app after that is found by the watching.
        let stamp_before_read = crate::file_watch::DiskStamp::stat(&path);
        // This path is taken: opening it again (Finder, the Open dialog) raises this window instead.
        self.watch.opening_path = Some(path.clone());
        self.watch.opening += 1;
        let opening = self.watch.opening;
        let closed = self.closed;
        let edits = self.document.edit_serial();
        let target_doc_id = self.active_document_id();
        // The reading reports to this window's progress (K0200 R12: not to another window's box).
        let progress = self.progress.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut read = Some(cx.background_executor().spawn(async move { progress.run(read) }).await);
            let mut preparing = None;
            // The name of a new document made of a template: counted once.
            let new_name = read.as_ref().and_then(|r| r.as_ref().ok()).and_then(|loaded| new_name_of(loaded, &name));
            Self::in_turns(&this, cx, move |this, window, cx| {
            let in_front = this.active_document_id() == target_doc_id;
            let go_on = this.with_tab_active(target_doc_id, |this| {
            // Another file was asked for in this tab since.
            if this.watch.opening != opening {
                return false;
            }
            // The window has a document of its own meanwhile (not the empty one that stands for the file), and it was edited since: it stays.
            let edited = !this.loading && this.document.edit_serial() != edits;
            if this.closed == closed
                && !edited
                && let Some(Ok(loaded)) = &mut read
                && !this.prepare_in_turn(&mut preparing, &mut loaded.presentation, new_name.as_ref().unwrap_or(&name), window, cx)
            {
                return true;
            }
            let replaces = this.closed == closed && !this.loading && read.as_ref().is_some_and(|r| r.is_ok());
            if replaces && in_front {
                // What is being typed is an edit too.
                this.commit_what_is_typed(window, cx);
            }
            let reading_again = this.is_reading_again();
            this.watch.opening_path = None;
            if replaces && this.document.edit_serial() != edits {
                // (What was laid out is of the file that is not shown: the next `load` must not take it.)
                this.prepared = None;
                this.keep_edits_made_while_reading(reading_again, cx);
                return false;
            }
            let Some(result) = read.take() else { return false };
            let (name, new_name) = (name.clone(), new_name.clone());
            let restore = this.watch.restore_view.take().filter(|(p, _)| *p == path).map(|(_, view)| view);
            match result {
                // Closed (ファイル > 閉じる) while it was read.
                _ if this.closed != closed => {}
                Ok(loaded) => {
                    // #460: a file set to 「常に読み取り専用で開く」 opens with the bar (`read_only_recommended`).
                    // (Read again in its window, the file keeps the state it had: design D4.)
                    let reloading = restore.is_some().then_some(this.read_only_bar);
                    let bar = this.bar_of(&loaded, reloading);
                    let opening = OpenRead { path: path.clone(), name, new_name, slide, restore, stamp_before_read: stamp_before_read.clone() };
                    Self::finish_open_read(this, loaded, opening, bar, window, cx);
                    this.prepared = None;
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
                        this.fail_loading(message, cx);
                        return false;
                    }
                    this.show_open_failed(message.clone().into(), cx);
                    this.fail_loading(message, cx)
                }
            }
            false
            }).unwrap_or(false);
            if !go_on {
                this.sync_open_documents_now(window, cx);
            }
            go_on
            })
            .await;
        })
        .detach();
    }

    /// A file that cannot be opened is told in a message box with the title `shell.open-failed.title` and `message` (why): the read failed, or (K0170) the original of a
    /// phone's working copy cannot be read (`open_guard.rs`). One box for every open.
    pub(crate) fn show_open_failed(&mut self, message: SharedString, cx: &mut Context<Self>) {
        self.show_alert(crate::i18n::text("shell.open-failed.title"), message, cx);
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
        self.load_placeholder(ibis_formats::blank(kind), name, window, cx);
        self.loading = true;
        self.progress.reset();
        self.redraw_while_busy(window, cx);
    }

    /// The box's bar moves while the file is read or written: the window is drawn again every 100 ms until it is done.
    fn redraw_while_busy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            while this.update(cx, |this, cx| { cx.notify(); this.loading || this.saving.is_some() }).unwrap_or(false) {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            }
        })
        .detach();
    }

    /// Format a non-fatal foreign-document import notice in the active UI language (#377 R2/R7/R8).
    pub fn format_import_notice(notice: &ibis_doc_model::ImportNotice) -> Option<String> {
        build_import_notice(notice)
    }

    /// The window's file starts being written (K0200): the box of the opening, saying `label`, over the window with the bar of
    /// this window's progress, and no edit taken until `end_busy` (D7).
    pub fn begin_busy(&mut self, label: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.saving.is_none();
        self.saving = Some(label);
        self.document.set_locked(true);
        // A save that began reporting already (what it made on this thread) goes on from there.
        if !self.progress.is_saving() {
            self.progress.begin_save();
        }
        if first {
            self.redraw_while_busy(window, cx);
        }
        cx.notify();
    }

    /// The file is written (or could not be): the box goes.
    pub fn end_busy(&mut self, cx: &mut Context<Self>) {
        self.saving = None;
        self.document.set_locked(false);
        self.progress.end();
        cx.notify();
    }

    /// The file could not be opened: back to the start view if an empty
    /// document stood in for it, with `status` saying why.
    /// The rest of `open_read` once the file is read: the document is shown (with the bar of 「常に読み取り専用で開く」 when `bar`, #460), the
    /// file put first in the recent files.
    #[cfg(not(target_family = "wasm"))]
    // limit-ok: sized by data already in memory (the file read by `open_read`), not by a number read from a file
    pub(crate) fn finish_open_read(this: &mut Self, loaded: crate::read_file::Loaded, opening: OpenRead, bar: bool, window: &mut Window, cx: &mut Context<Self>) {
        let OpenRead { path, name, new_name, slide, restore, stamp_before_read } = opening;
            // The update log (K0125): shown as a copy of its text that cannot be changed, and no file: saving asks where (as `updater-log.docx`), and never writes `updater.log`.
            let is_update_log = ibis_office_updater::paths::log_file().is_some_and(|log| crate::open_guard::same_file(&log, &path));
            let policy = open_policy_of(&loaded, &name);
            let import_notice = loaded.presentation.import_notice.clone();
            if let Some((format, bytes)) = loaded.foreign_original {
                this.load_foreign(format, loaded.presentation, name, bytes, loaded.jtd_gallery, window, cx);
                this.set_file_path(Some(path.clone()));
                this.refresh_window_title(window);
                this.watch.known = stamp_before_read;
            } else if is_update_log {
                this.load(loaded.presentation, name.clone(), window, cx);
                this.set_loaded_source(loaded.source);
                this.path = None;
                this.document.set_file(None);
                this.update_log = true;
                window.set_window_title(&format!("{} - ibisOffice", crate::i18n::format("fix.update.log-title", &[("name", &name)])));
                this.read_only = true;
                this.document.set_read_only(true);
            } else if policy == ibis_formats::save_format::OpenPolicy::NewFromTemplate {
                let tmpl_name = new_name.unwrap_or_else(|| crate::file_actions::next_new_file_name(ibis_formats::Kind::of(&loaded.presentation)));
                this.load(loaded.presentation, tmpl_name, window, cx);
                this.set_loaded_source(loaded.source);
                this.path = None;
                this.document.set_file(None);
            } else if matches!(policy, ibis_formats::save_format::OpenPolicy::AskSaveAs(_)) {
                // K0173 R1/R4/R12: unwritable imported formats keep their original name and folder, with no writable `path` so the original file is never overwritten.
                this.load(loaded.presentation, name.clone(), window, cx);
                this.set_loaded_source(loaded.source);
                this.path = None;
                this.document.set_file(None);
                this.origin_folder = path.parent().map(std::path::Path::to_path_buf);
                this.xml_view = loaded.xml_view;
                this.refresh_window_title(window);
                this.protection_password = loaded.password.clone();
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

            // The rest of a workbook opened a sheet at a time (#418).
            this.set_book_rest(loaded.rest, window);
            // (A presentation opens with its notes pane as the file's normal view left it.)
            with_format!(this, file_opened(this));
            // #377 R2/R7/R8: show non-fatal import notices across every open policy (including AskSaveAs for .wpd/.wp6).
            if let Some(msg) = build_import_notice(&import_notice) {
                this.set_status(msg, cx);
            }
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
                                this.set_status(crate::i18n::plural("editor.csv.loaded", Some(current_rows as u64), &[("rows", &formatted)]), cx);
                            } else {
                                this.set_status(crate::i18n::plural("editor.csv.loading", Some(current_rows as u64), &[("rows", &formatted)]), cx);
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
            // A protected recovery file (its password was asked for): the unsaved work, not a file the user keeps there.
            let recovered = this.protection_password.is_some() && crate::autorecover::is_recovery_file(&path);
            if recovered {
                this.became_recovered(path.clone(), window);
            }
            // The update log is not a file to come back to (K0125).
            if !this.update_log && !recovered {
                // K0170 (recent_files_rule): THE place where opening a file records it: every way in (`open_path`, `open_path_with_password`, the recent list, a drop, the launch, the host) comes to `open_read`.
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
        this.set_read_only_bar(bar, window);
    }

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

    /// ファイル > 閉じる (`Ctrl+W` / `⌘W`): close the active tab when multiple tabs are open (K0214 T4/Q7),
    /// or close the window / return to start view when it is the last tab.
    pub fn close_file(&mut self, _: &CloseFile, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() > 1 {
            self.close_tab(self.active_tab, window, cx);
            return;
        }
        self.jtd_gallery_generation = self.jtd_gallery_generation.wrapping_add(1);
        if !self.has_document {
            // The start window closes too (⌘W / Ctrl+W) on desktop OSes; in single-window environments
            // (iOS, Android, browser: K0128) the one window stays open so the app / tab canvas is not removed.
            if !crate::mobile_os::is_single_window() {
                crate::app::close_editor_window(false, self.last_visible_window_state, window, cx);
            }
            return;
        }
        // In a host (ibisWorks's iframe): the menu's 閉じる goes the way the × of the top right does, the question about unsaved changes and then the host told to close
        // (`embed_close`). Closing the file here would leave the page white, with the host not told (K0037). This takes precedence over standalone single-window return.
        if crate::host::is_connected() {
            self.host_after_unsaved_check(crate::host_editor::HostAfter::Close, window, cx);
            return;
        }
        // Single-window environments (iOS, Android, standalone browser: K0076, K0128): the one window
        // alternates between the open document and the start view rather than removing the window.
        if crate::mobile_os::is_single_window() {
            self.back_to_start_on(true, window, cx);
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
                crate::app::close_editor_window(true, self.last_visible_window_state, window, cx);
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
        crate::app::close_editor_window(true, self.last_visible_window_state, window, cx);
    }

    /// The title row's ＜ and the format's icon (K0067): back to the start window.
    ///
    /// * Where the one window shows the start view and the file in turn (iOS, Android, the browser): the file is closed as ファイル > 閉じる
    ///   does, but the window stays and shows the start view (the recent files list). With edits not saved it asks first (保存 / 保存しない /
    ///   キャンセル) and goes on with the answer. The file is not kept open behind the start view: it is opened again from the list.
    /// * On a computer, where the start window is a window of its own: it is brought to the front (made if there is none) and the file stays
    ///   open and unchanged in its window.
    pub fn back_to_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.back_to_start_on(crate::mobile_os::is_single_window(), window, cx);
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

    /// The window's close button (the red button on a Mac, × elsewhere): whether the window may close now.
    /// With edits not saved (or pending AI proposals) in any tab, asks one tab at a time (K0214 D33 / Q9 / Q18).
    pub fn window_should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // K0168 R6: closing the window completes any active IME composition before checking dirty state.
        self.commit_composition(window, cx);
        crate::text_field_registry::commit_focused_composition(window, cx);
        if self.save_confirm_dialog_open {
            // Already asking: the answer closes it.
            return false;
        }
        let me = cx.entity_id();
        let mut to_confirm: Vec<u64> = Vec::new();
        for idx in 0..self.tabs.len() {
            if !self.tab_needs_close_confirm(idx) {
                continue;
            }
            let tab = &self.tabs[idx];
            let shared = crate::format::info(tab.format.kind()).several_windows.is_some()
                && tab.file_id != 0
                && !Self::find_other_matching_windows(tab.file_id, me, cx).is_empty();
            if !shared {
                to_confirm.push(tab.document_id);
            }
        }
        if to_confirm.is_empty() {
            return true;
        }
        let first = to_confirm.remove(0);
        if let Some(idx) = self.tab_index_by_document_id(first) {
            self.select_tab(idx, window, cx);
        }
        self.pending_close = Some(PendingClose::WindowTabs { remaining: to_confirm });
        // The window may be behind another (its close button works on a window that is not active): bring it to the front, so
        // the question can be seen (GitHub issue #201). The same for every route (button, Alt+F4, 終了, すべて閉じる).
        window.activate_window();
        self.ask_to_save(true, cx);
        false
    }

    /// The question answered with 保存 (once saved) or 保存しない: close the tab, advance to the next unsaved tab (D33),
    /// or close the window once all unsaved tabs have been confirmed.
    pub fn finish_close_after_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_confirm_dialog_open = false;
        // With a host: what the question was asked for goes on (open another file, a new one, the host's close), the window stays.
        if let Some(after) = self.host.after_confirm.take() {
            self.close_window_after_confirm = false;
            self.pending_close = None;
            self.host_run_after(after, window, cx);
            return;
        }
        if let Some(pending) = self.pending_close.take() {
            match pending {
                PendingClose::SingleTab(doc_id) => {
                    self.close_window_after_confirm = false;
                    if let Some(idx) = self.tab_index_by_document_id(doc_id) {
                        if self.tabs.len() > 1 {
                            self.remove_tab_now(idx, window, cx);
                            return;
                        }
                    }
                    self.force_close_file(window, cx);
                    crate::app::close_editor_window(true, self.last_visible_window_state, window, cx);
                    return;
                }
                PendingClose::WindowTabs { mut remaining } => {
                    while let Some(next_id) = (!remaining.is_empty()).then(|| remaining.remove(0)) {
                        if let Some(idx) = self.tab_index_by_document_id(next_id)
                            && self.tab_needs_close_confirm(idx)
                        {
                            self.select_tab(idx, window, cx);
                            self.pending_close = Some(PendingClose::WindowTabs { remaining });
                            self.ask_to_save(true, cx);
                            return;
                        }
                    }
                    self.close_window_after_confirm = false;
                    let had_doc = self.tabs.iter().any(|t| t.has_document);
                    self.force_close_file(window, cx);
                    crate::app::close_editor_window(had_doc, self.last_visible_window_state, window, cx);
                    return;
                }
            }
        }
        if std::mem::take(&mut self.close_window_after_confirm) {
            self.force_close_file(window, cx);
            crate::app::close_editor_window(true, self.last_visible_window_state, window, cx);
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
                || self.is_markdown_split_dirty()
                || with_format!(self, has_pending_edit(self)))
    }

    pub fn force_close_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // K0214 Q37: clear any active tab drag when the sole/last document in this window is force-closed.
        crate::chrome::tab_bar::cancel_tab_drag(self, cx);
        // K0170: the working copy of a file opened on a phone is a temporary file of the open document: it goes when the document is closed.
        if let Some(path) = self.file_path() {
            crate::working_copy::release(&path);
        }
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
        // What the file's screen had open goes with the file (a menu left open stayed on the start window and took the next Back).
        if self.open_menu.is_some() {
            self.close_menu(cx);
        }
        self.dismiss_toolbar_dropdown(window, cx);
        self.font_size_menu_open = false;
        self.set_zoom_menu_open(false, window, cx);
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
        self.load_placeholder(Presentation::new(), SharedString::default(), window, cx);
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

    /// 「読み込み中...」in the middle of the workspace while the file loads, and the same box saying 「{name} を保存しています…」 while it is
    /// written (K0200 R1: one box for both). While a file is written the box takes the clicks on the window (D7).
    pub fn render_loading(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let label: SharedString = match (&self.saving, self.loading) {
            (Some(label), _) => label.clone(),
            (None, true) => crate::i18n::text("_shell.loading"),
            (None, false) => return None,
        };
        let theme = cx.theme();
        // How far this window's file has got (only the reading and writing that report it): a bar along the bottom edge of the box.
        let progress = self.progress.current();
        Some(
            div().id("shell-progress-box").absolute().inset_0().flex().items_center().justify_center().when(self.saving.is_some(), |d| d.occlude()).child(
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
                    .child(label)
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
        static EMPTY_SLIDE: std::sync::LazyLock<Slide> = std::sync::LazyLock::new(|| Slide::new(ibis_doc_model::SlideId(0)));
        self.presentation()
            .slide(self.current_slide)
            .or_else(|| self.presentation().slides.first())
            .unwrap_or(&EMPTY_SLIDE)
    }

    /// The slide currently shown on screen (K0217): stays on the previously drawn slide while the target slide's pictures decode within 200 ms (or until at least one picture is ready),
    /// then switches to `self.slide()`.
    pub fn displayed_slide(&self) -> &Slide {
        if let Some(old_id) = self.slide_hold.as_ref().and_then(|h| h.holding)
            && let Some(old) = self.presentation().slide(old_id)
        {
            return old;
        }
        self.slide()
    }

    /// When a slow slide (> 200 ms) is shown in 200 ms progressive steps (K0217 / K0254), the exact set of raster & SVG pictures allowed in the current step (`None`: unrestricted).
    pub fn allowed_slide_pictures(&self) -> Option<&ibis_office_render::shape_view::AllowedPictures> {
        self.slide_hold.as_ref().and_then(|h| h.allowed.as_ref())
    }

    /// Records the px-per-EMU scale used to draw the current slide (editing, slideshow, notes page) so slide-hold SVG probes match the rendered size (K0254).
    pub fn note_slide_scale(&self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.last_slide_scale.set(scale);
        }
    }

    /// Readiness of every raster and SVG/EMF/processed picture on `slide` (K0217 / K0254).
    fn slide_pictures_status(&self, slide: &Slide) -> ibis_office_render::preload::SlidePictures {
        self.resources.prepare_slide_pictures(slide, self.last_slide_scale.get())
    }

    /// Whether the editor is currently holding the previously drawn slide while the target slide's pictures decode (K0217).
    pub fn is_holding_previous_slide(&self) -> bool {
        self.slide_hold.as_ref().is_some_and(|h| h.holding.is_some())
    }

    fn next_slide_hold_token(&mut self) -> u64 {
        self.slide_hold_serial = self.slide_hold_serial.wrapping_add(1);
        self.slide_hold_serial
    }

    fn spawn_slide_hold_timer(&self, token: u64, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(SLIDE_PROGRESS_STEP_MS)).await;
            this.update(cx, |this, cx| this.on_slide_hold_tick(token, cx)).ok();
        })
    }

    /// Arms a slide hold for `self.current_slide` when its pictures are not yet ready and a previous slide is on screen. Returns `true` if a hold is active (caller should defer `cx.notify()`).
    fn arm_slide_hold(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.has_document || self.loading || !self.pages_are_slides() {
            self.slide_hold = None;
            return false;
        }
        let target = self.current_slide;
        let Some(slide) = self.presentation().slide(target).cloned() else {
            self.slide_hold = None;
            return false;
        };
        let status = self.slide_pictures_status(&slide);
        if status.all_ready() || self.last_drawn_slide.is_none() || self.last_drawn_slide == Some(target) {
            self.slide_hold = None;
            return false;
        }
        let holding = self.last_drawn_slide;
        let token = self.next_slide_hold_token();
        let timer = self.spawn_slide_hold_timer(token, cx);
        self.slide_hold = Some(SlideHold {
            target,
            holding,
            allowed: None,
            gate_open: false,
            change_serial: self.document.change_serial(),
            token,
            _timer: Some(timer),
        });
        true
    }

    /// Finishes any slide navigation (`select_slide`, slideshow next/prev/jump): starts decoding the target slide and notifies immediately if ready, or holds the previous slide for up to 200 ms
    /// so the window switches straight to the whole slide in one draw without blank or partial flicker frames (K0217).
    pub fn finish_slide_move(&mut self, cx: &mut Context<Self>) {
        if !self.arm_slide_hold(cx) {
            cx.notify();
        }
    }

    /// Synchronizes `slide_hold` at the start of `render` (catches direct `current_slide` assignments and releases a hold whose pictures already finished before a forced redraw).
    fn sync_slide_hold(&mut self, cx: &mut Context<Self>) {
        if !self.has_document || self.loading || !self.pages_are_slides() {
            self.slide_hold = None;
            if !self.has_document || self.loading {
                self.last_drawn_slide = None;
            }
            return;
        }
        let target = self.current_slide;
        let serial = self.document.change_serial();
        if let Some(hold) = self.slide_hold.as_ref() {
            if hold.target != target {
                self.arm_slide_hold(cx);
            } else if hold.change_serial != serial {
                self.slide_hold = None;
            } else if let Some(slide) = self.presentation().slide(target) {
                let status = self.slide_pictures_status(slide);
                if status.all_ready() && (hold.allowed.is_none() || hold.gate_open) {
                    self.slide_hold = None;
                }
            } else {
                self.slide_hold = None;
            }
        } else if self.last_drawn_slide.is_some_and(|prev| prev != target) {
            self.arm_slide_hold(cx);
        }
        self.last_drawn_slide = Some(self.displayed_slide().id);
    }

    /// Fired every 200 ms while a slow slide is still decoding (K0217 R3 / F9 / F10): reveals newly decoded pictures at most once per 200 ms, and never shows a blank page before at least one
    /// picture of the target slide is ready.
    fn on_slide_hold_tick(&mut self, token: u64, cx: &mut Context<Self>) {
        let Some(hold) = self.slide_hold.as_ref() else { return };
        if hold.token != token {
            return;
        }
        let target = hold.target;
        let Some(slide) = self.presentation().slide(target).cloned() else {
            self.slide_hold = None;
            cx.notify();
            return;
        };
        let status = self.slide_pictures_status(&slide);
        if status.all_ready() {
            self.slide_hold = None;
            cx.notify();
            return;
        }
        if !status.any_ready() {
            if let Some(hold) = self.slide_hold.as_mut() {
                hold.gate_open = true;
                hold._timer = None;
            }
            return;
        }
        let prev_count = hold.allowed.as_ref().map_or(0, |a| a.len());
        let has_progress = hold.holding.is_some() || status.ready_count() > prev_count;
        if !has_progress {
            if let Some(hold) = self.slide_hold.as_mut() {
                hold.gate_open = true;
                hold._timer = None;
            }
            return;
        }
        let next_token = self.next_slide_hold_token();
        let next_timer = self.spawn_slide_hold_timer(next_token, cx);
        self.slide_hold = Some(SlideHold {
            target,
            holding: None,
            allowed: Some(ibis_office_render::shape_view::AllowedPictures { media: status.ready, svgs: status.ready_svgs }),
            gate_open: false,
            change_serial: self.document.change_serial(),
            token: next_token,
            _timer: Some(next_timer),
        });
        cx.notify();
    }

    /// Called by `watch_pictures` whenever `Preload::generation` advances. Returns `true` if the editor should notify right now.
    fn on_pictures_changed(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(hold) = self.slide_hold.as_ref() else {
            return true;
        };
        let target = hold.target;
        let Some(slide) = self.presentation().slide(target).cloned() else {
            self.slide_hold = None;
            return true;
        };
        let status = self.slide_pictures_status(&slide);
        if status.all_ready() {
            // Fast path (no progressive step shown yet): draw the whole slide immediately.
            // Slow path (a progressive step was already shown): respect the 200 ms step spacing (F9 / S10).
            if hold.allowed.is_none() || hold.gate_open {
                self.slide_hold = None;
                return true;
            }
            return false;
        }
        if !hold.gate_open || !status.any_ready() {
            return false;
        }
        let prev_count = hold.allowed.as_ref().map_or(0, |a| a.len());
        if hold.holding.is_some() || status.ready_count() > prev_count {
            let next_token = self.next_slide_hold_token();
            let next_timer = self.spawn_slide_hold_timer(next_token, cx);
            self.slide_hold = Some(SlideHold {
                target,
                holding: None,
                allowed: Some(ibis_office_render::shape_view::AllowedPictures { media: status.ready, svgs: status.ready_svgs }),
                gate_open: false,
                change_serial: self.document.change_serial(),
                token: next_token,
                _timer: Some(next_timer),
            });
            return true;
        }
        false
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
                let fit_width = avail_w / page.width.max(1) as f32;
                // Over a phone's keyboard the height left is a few lines, and a page fitted into them cannot be read: it keeps the scale it had (the width's when the window was turned since), and is
                // scrolled to what is typed.
                match self.fit_without_keyboard {
                    Some((width, scale)) if self.typing_room_is_low() && (width - view_w).abs() < 0.5 => scale,
                    _ if self.typing_room_is_low() => fit_width,
                    _ => fit_width.min(avail_h / page.height.max(1) as f32),
                }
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
    /// Keeps the format's edit anchor (or the workspace center) in place (`#470`).
    pub fn set_zoom(&mut self, zoom: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom_at(zoom, None, window, cx);
    }

    /// Zoom as `set_zoom` does, keeping the point of the slide at `anchor`
    /// (from the workspace's top-left corner) where it is, or the format's
    /// edit anchor / workspace center with `None` (`#470`).
    pub(crate) fn set_zoom_at(&mut self, zoom: Option<f32>, anchor: Option<Point<Pixels>>, _: &mut Window, cx: &mut Context<Self>) {
        let zoom = zoom.map(|z| z.clamp(MIN_ZOOM, MAX_ZOOM));
        let before = self.workspace_content();
        let pointer_anchor = anchor.is_some();
        let resolved_anchor = anchor.or_else(|| {
            self.workspace_bounds.and_then(|ws| with_format!(self, zoom_anchor(self, ws)))
        });
        self.zoom = zoom;
        let offset = match (zoom, before, self.workspace_content(), self.workspace_bounds) {
            (Some(_), Some(before), Some(after), Some(ws)) => {
                let old = self.workspace_scroll.offset();
                let anchor = resolved_anchor.unwrap_or(point(ws.size.width / 2.0, ws.size.height / 2.0));
                with_format!(self, zoom_scroll_offset(self, &before, &after, old, ws, anchor)).unwrap_or_else(|| {
                    let ratio = if before.scale > 0.0 { after.scale / before.scale } else { 1.0 };
                    let axis = |anchor: Pixels, view: Pixels, old: Pixels, before_origin: Pixels, after_origin: Pixels, content: Pixels| {
                        let f = f32::from;
                        px(zoom_axis_offset(f(anchor), f(view), f(old), f(before_origin), f(after_origin), ratio, f(content)))
                    };
                    let y = axis(anchor.y, ws.size.height, old.y, before.slide_origin.y, after.slide_origin.y, after.size.height);
                    // A sheet that runs right to left keeps its distance from the right end (column A), not the pixels: the content frame just laid out at the new zoom (`after`) has put the window where that is.
                    let x = if self.mirror_span().is_some() {
                        old.x
                    } else {
                        axis(anchor.x, ws.size.width, old.x, before.slide_origin.x, after.slide_origin.x, after.size.width)
                    };
                    point(x, y)
                })
            }
            // Fitting a document keeps its place (anchored on the visible caret when present):
            // sideways scrolling goes away as the pages then fit across.
            (None, Some(before), Some(after), Some(ws)) => {
                let old = self.workspace_scroll.offset();
                let anchor = resolved_anchor.unwrap_or(point(ws.size.width / 2.0, ws.size.height / 2.0));
                with_format!(self, zoom_scroll_offset(self, &before, &after, old, ws, anchor)).unwrap_or_default()
            }
            _ => Point::default(),
        };
        self.workspace_scroll.set_offset(offset);
        if !pointer_anchor {
            with_format!(self, after_zoom_scroll(self));
        }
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
        // A phone has the one window, which shows this file already (a key or a tool may still ask).
        if crate::mobile_os::is_mobile_os() {
            return;
        }
        let document_memory=self.document_memory.clone();


        #[cfg(not(target_family = "wasm"))]
        let protection_password = self.protection_password.clone();
        let foreign_original = self.foreign_original.clone();
        let foreign_format = self.foreign_format;
        let jtd_gallery = self.jtd_gallery;
        let jtd_gallery_body = self.jtd_gallery_body.clone();
        let jtd_thumbnail = self.jtd_thumbnail;
        let jtd_thumbnail_previous = self.jtd_thumbnail_previous.clone();
        #[cfg(not(target_family = "wasm"))]
        let foreign_source_path = self.foreign_source_path.clone();
        #[cfg(not(target_family = "wasm"))]
        let origin_folder = self.origin_folder.clone();
        let xml_view = self.xml_view;
        if self.format_info().several_windows.is_some() {
            // The same file in another window: the two share the document and the file's id.
            let file_id = if self.file_id == 0 {
                let id = crate::tab_document::allocate_file_id();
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
                editor.foreign_original = foreign_original;
                editor.foreign_format = foreign_format;
                editor.jtd_gallery = jtd_gallery;
                editor.jtd_gallery_body = jtd_gallery_body;
                editor.jtd_thumbnail = jtd_thumbnail;
                editor.jtd_thumbnail_previous = jtd_thumbnail_previous;
                #[cfg(not(target_family = "wasm"))]
                { editor.foreign_source_path = foreign_source_path; editor.origin_folder = origin_folder; }
                editor.xml_view = xml_view;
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
                self.origin_folder = None;
            }
            // (The bar of 「常に読み取り専用で開く」 stays for the file it was put up for: #460. Another file, a copy saved under another name, is not.)
            if self.path != path {
                self.read_only_bar = false;
            }
            self.file_read_only = self.read_only_bar || path.as_ref().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.permissions().readonly()));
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

    /// Move keyboard focus back to the editor's main surface (e.g. when entering or leaving header/footer editing).
    pub fn focus_surface(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
    }
    pub fn close_save_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        // キャンセル also gives up the ⌘Q that asked (K0150: a Mac's app ends with its last window only when a quit is waiting for the answers).
        crate::app::cancel_pending_quit();
        self.save_confirm_dialog_open = false;
        self.pending_close = None;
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

    /// External application for the currently open file: e.g. Ichitaro for `.jtd`/`.jtt`/`.jttc`,
    /// otherwise the screen's default Office application (Word / Excel / PowerPoint / etc.; K0293).
    pub(crate) fn active_office_app(&self) -> &'static crate::format::OfficeApp {
        if self.is_foreign_read_only()
            && let Some(app) = self.foreign_format.office_app()
        {
            return app;
        }
        &self.format_info().office
    }

    pub(crate) fn office_app_name(&self) -> SharedString {
        self.active_office_app().display_name()
    }

    pub(crate) fn office_setting_key(&self) -> &'static str {
        self.active_office_app().setting_key
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn detect_office_app_path(&self) -> Option<std::path::PathBuf> {
        let app = self.active_office_app();
        let key = app.setting_key;
        if let Some(saved) = crate::settings::get(key) {
            let p = std::path::PathBuf::from(&saved);
            if p.exists() {
                return Some(p);
            }
        }
        #[cfg(target_os = "macos")]
        {
            let bundle_name = app.bundle;
            if !bundle_name.is_empty() {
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
        }
        #[cfg(target_os = "windows")]
        {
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
            let exe_name = app.exe;
            if !exe_name.is_empty() {
                for root in &roots {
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
            } else if key == crate::foreign::ICHITARO_APP.setting_key
                && let Some(cand) = crate::foreign::detect_ichitaro_in_roots(&roots)
            {
                if let Some(s) = cand.to_str() {
                    crate::settings::set(key, s);
                }
                return Some(cand);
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
            let filters = crate::open_filters::extensions_filters("file.open-filter.subset.application", &["app"]);
            #[cfg(target_os = "windows")]
            let filters = crate::open_filters::extensions_filters("file.open-filter.subset.application", &["exe"]);
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let filters: Vec<gpui_kit::PathFilter> = Vec::new();
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                filters,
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
        let has_proposal = self.ai_chat.has_proposal_for(&self.active_document_id_string());
        let message: SharedString = if has_proposal {
            format!("{}\n{}", crate::i18n::text("fix.editor.do-you-want-save-changes"), crate::i18n::text("tab.unsaved-proposal-note")).into()
        } else {
            crate::i18n::text("fix.editor.do-you-want-save-changes")
        };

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

    /// The frame of `shape` in zoomed screen EMU on a worksheet (before RTL mirroring and drag preview):
    /// `twoCellAnchor` shapes track Windows Excel 365's zoomed integer-pixel grid (`Sheet::zoomed_shape_frame`),
    /// while `oneCellAnchor` pictures keep their fixed size and `absoluteAnchor` shapes stay fixed.
    pub fn zoomed_shape_frame(&self, shape: &Shape) -> EmuRect {
        let slide = self.slide();
        let Some((sheet_shape, sheet)) = sheet_of(slide) else {
            return shape.frame;
        };
        sheet.zoomed_shape_frame(sheet_shape.frame, slide, shape, f64::from(self.current_zoom()))
    }

    /// The frame to draw for `shape`, including an in-progress drag, where it is shown (turned over in a sheet that runs right to left).
    pub fn display_frame(&self, shape: &Shape) -> EmuRect {
        // Carried with the copy key: the shape stays where it is; its outline shows where the copy goes (`display_frame_moved`, #478).
        if self.copying_shapes_now() {
            return self.mirror_frame(self.zoomed_shape_frame(shape));
        }
        self.display_frame_moved(shape)
    }

    /// The frame the drag under way gives `shape` (moved, resized), as `display_frame` without a copy's drag.
    pub fn display_frame_moved(&self, shape: &Shape) -> EmuRect {
        let base = self.zoomed_shape_frame(shape);
        let (Some(Drag::Shape(drag)), Some(layout)) = (&self.drag, self.slide_layout()) else {
            return self.mirror_frame(base);
        };
        let dx = base.x - shape.frame.x;
        let dy = base.y - shape.frame.y;
        let dw = base.width - shape.frame.width;
        let dh = base.height - shape.frame.height;
        let frame = self.gesture_preview(drag, shape, &|d| layout.to_emu_len(d), self.shape_edit.shift).0;
        let frame = EmuRect::new(frame.x + dx, frame.y + dy, (frame.width + dw).max(0), (frame.height + dh).max(0));
        // A sheet's shapes stay in its quadrant.
        self.mirror_frame(EmuRect::new(frame.x.max(0), frame.y.max(0), frame.width, frame.height))
    }

    /// The flips to draw `shape` with: a line whose end is dragged past the other turns over (#478).
    pub fn display_flips(&self, shape: &Shape) -> (bool, bool) {
        let (Some(Drag::Shape(drag)), Some(layout)) = (&self.drag, self.slide_layout()) else { return (shape.flip_h, shape.flip_v) };
        self.gesture_preview_flips(drag, shape, &|d| layout.to_emu_len(d), self.shape_edit.shift).2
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
        // A command may reach any page (a sheet of the group, another sheet by its name): every page is finished first (#418).
        self.confirm_rows(None);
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
        // The page about to be shown is finished first (a workbook's sheet whose rows opening left for later, #418).
        self.confirm_rows(Some(to));
        let from = self.current_slide;
        self.current_slide = to;
        if from != to {
            with_format!(self, page_changed(self, from, to));
        }
    }

    /// THE entrance to what opening left for later (GitHub issue #418: a workbook's sheets other than the one it opens at are fitted to
    /// their rows after the first frame, `FormatEditor::confirm_rows`): `page` (`None`: every page) is finished before it is shown
    /// (`set_current_slide`), edited (`execute`, undo, redo, a group of sheets), written (`commit_pending_edit`: a save, a copy, an export,
    /// a print) or handed to a program (`live_access`: MCP and the AIアシスタント), on the desktop and in the browser alike. Returns whether
    /// anything changed. Opening does not count as an edit: the document stays saved.
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    ///
    /// A workbook opened a sheet at a time (`set_book_rest`) has its sheets read here first: the one of `page` (`None`: every sheet, and the
    /// workbook's last steps, after which the file's `Source` is the one saving writes from).
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn confirm_rows(&mut self, page: Option<SlideId>) -> bool {
        self.confirm_sheets(page.map_or(Confirm::All, Confirm::Page))
    }

    /// The body of `confirm_rows`, and of `Confirm::Read`: what the person does that is not looking at the sheet shown (a command, a
    /// press outside the sheet and its tabs: `read_before_input`) has every sheet read first, as a command may look at any of them (a
    /// search, a panel of the workbook, a formula's reference), while their rows are left to fit as before.
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn confirm_sheets(&mut self, what: Confirm) -> bool {
        match what {
            Confirm::Page(page) => {
                let read = self.read_sheets(Some(page));
                with_format!(self, confirm_rows(self, Some(page))) || read
            }
            Confirm::All => {
                let read = self.read_sheets(None);
                with_format!(self, confirm_rows(self, None)) || read
            }
            Confirm::Read => self.read_sheets(None),
        }
    }

    /// Before an input that is not looking at the sheet shown (`Confirm::Read`): `action` is the name of the action it is (`None`: a press
    /// at `position`). Looking is moving or widening the selection on the sheet, scrolling, zooming, going to another sheet (which reads
    /// that one, `set_current_slide`), copying and Esc; a press on the sheet or on its tabs (`FormatEditor::shows_pages_at`).
    pub(crate) fn read_before_input(&mut self, action: Option<&str>, position: Option<Point<Pixels>>) {
        if self.book_rest.is_none() {
            return;
        }
        let looking = match (action, position) {
            (Some(name), _) => is_looking_action(name),
            (None, Some(at)) => self.workspace_bounds.is_some_and(|b| b.contains(&at)) || with_format!(self, shows_pages_at(self, at)),
            (None, None) => false,
        };
        if !looking {
            self.confirm_sheets(Confirm::Read);
        }
    }

    /// How many pages opening left something on for `confirm_rows` (0: nothing): a sheet not read yet counts, and a workbook whose sheets
    /// are all read but not its last steps counts one.
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn rows_unconfirmed(&self) -> usize {
        let pages = with_format!(self, rows_unconfirmed(self));
        if self.book_rest.is_some() { pages.max(1) } else { pages }
    }

    /// Take the rest of the workbook just loaded, opened a sheet at a time (`ibis_formats::open_staged`, GitHub issue #418): `confirm_rows`
    /// reads it, the sheet asked for first, and the rest a sheet at a step after the first frame (`confirm_next_page`).
    pub fn set_book_rest(&mut self, rest: Option<ibis_formats::BookRest>, window: &Window) {
        self.book_rest = rest.map(|rest| (rest, window.text_system().clone()));
    }

    /// The sheets found unreadable while the rest of the workbook was read (GitHub issue #418, T22) told as a file that cannot be opened is
    /// (`file.open-failed`, the embedding page's `ibisoffice:open-failed`), with the sheet's name in the reason. The others are shown; the sheet
    /// is empty in the model, so the workbook is read only, as one whose rest cannot be read is (`finish_book`).
    fn tell_broken_sheets(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_mut();
        if let Some((rest, _)) = tab.book_rest.as_ref() {
            tab.broken_sheets.extend(rest.take_broken());
        }
        if self.broken_sheets.is_empty() {
            return;
        }
        self.read_only = true;
        let name = self.file_name.clone().unwrap_or_default();
        let reasons: Vec<String> = self.broken_sheets.drain(..).map(|(sheet, why)| format!("{sheet}: {why}")).collect();
        let error = reasons.join("; ");
        crate::embed::notify_open_failed(&name, &error);
        self.show_open_failed(crate::i18n::format("file.open-failed", &[("name", &name), ("error", &error)]).into(), cx);
    }

    /// The sheets of `page` (`None`: all, and the workbook's last steps) read into the model, for `confirm_rows` only. Returns whether the model changed.
    fn read_sheets(&mut self, page: Option<SlideId>) -> bool {
        if self.book_rest.is_none() {
            return false;
        }
        let Some(page) = page else { return self.finish_book() };
        let position = {
            let slides = &self.document.presentation().slides;
            let Some(position) = slides.iter().position(|s| s.id == page).filter(|&at| ibis_formats::is_unread(&slides[at])) else {
                return false;
            };
            position
        };
        let Some((rest, _)) = self.book_rest.as_mut() else { return false };
        let pieces = rest.read_now(position);
        self.put_pieces(pieces)
    }

    /// One step of what opening left for later, after the first frame (`rows_drain`): the next sheet read, or, when all are, the workbook's
    /// last steps, or else a piece of the format's (`FormatEditor::confirm_next_rows`). Returns whether a page was finished.
    fn confirm_next_page(&mut self) -> bool {
        let Some((rest, _)) = self.book_rest.as_mut() else { return with_format!(self, confirm_next_rows(self)) };
        if rest.finished() {
            return self.finish_book();
        }
        let pieces = rest.step();
        self.put_pieces(pieces)
    }

    /// The sheets read put into the model in place of their stand-ins, and prepared by the format.
    fn put_pieces(&mut self, pieces: Vec<ibis_formats::BookPiece>) -> bool {
        let presentation = self.document.presentation_mut();
        let pages: Vec<SlideId> = pieces.into_iter().filter_map(|piece| piece.put_into(presentation)).collect();
        self.resources.preload.add_media(self.document.presentation());
        self.prepare_read(&pages)
    }

    fn prepare_read(&mut self, pages: &[SlideId]) -> bool {
        let Some(text_system) = self.book_rest.as_ref().map(|(_, ts)| ts.clone()) else { return false };
        if pages.is_empty() {
            return false;
        }
        with_format!(self, sheets_read(self, &text_system, pages));
        true
    }

    /// The rest of the workbook read to its end and put into the model (`BookRest::finish`); its `Source` becomes the one saving writes from.
    /// A workbook whose rest cannot be read stays as it is, read only: saving it would write the sheets not read as empty ones.
    fn finish_book(&mut self) -> bool {
        let Some((rest, text_system)) = self.book_rest.take() else { return false };
        match rest.finish(self.document.presentation_mut()) {
            Ok((pages, source, broken)) => {
                self.resources.preload.add_media(self.document.presentation());
                self.broken_sheets.extend(broken);
                if !pages.is_empty() {
                    with_format!(self, sheets_read(self, &text_system, &pages));
                }
                self.set_loaded_source(std::sync::Arc::new(source));
                true
            }
            Err(err) => {
                log::error!("the rest of the workbook could not be read: {err}");
                self.read_only = true;
                false
            }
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
                .unwrap_or_else(|| self.presentation().slides.first().map(|s| s.id).unwrap_or(ibis_doc_model::SlideId(0)));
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

    /// The screen after a step of the history was applied or put back.
    pub(crate) fn after_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        with_format!(self, history_applied_early(self, window, cx));
        with_format!(self, view_from_model(self));
        self.fix_selection();
        with_format!(self, history_applied(self, cx));
        self.sync_peers(cx);
        cx.notify();
    }

    pub fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return;
        }
        // While the medical image dialog is open, its own steps are undone, not the document's (K0216 D3).
        if self.dicom_undo(true, cx) {
            return;
        }
        if self.markdown_source_undo(window, cx) {
            return;
        }
        if with_format!(self, history_held(self)) {
            return;
        }
        if with_format!(self, step_typed_history(self, true, cx)) {
            return;
        }
        self.end_typed();
        self.shape_edit.typed_ended = None;
        self.commit_edit(window, cx);
        self.confirm_rows(None);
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
        self.after_history(window, cx);
    }

    pub fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_running() {
            return;
        }
        if self.dicom_undo(false, cx) {
            return;
        }
        if self.markdown_source_redo(window, cx) {
            return;
        }
        if with_format!(self, history_held(self)) {
            return;
        }
        if with_format!(self, step_typed_history(self, false, cx)) {
            return;
        }
        self.end_typed();
        self.shape_edit.typed_ended = None;
        self.commit_edit(window, cx);
        self.confirm_rows(None);
        self.document.redo();
        self.after_history(window, cx);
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
        // While the medical image dialog is open, Delete takes its chosen rectangles away, not the document's selection (K0216).
        if self.dicom_dialog.is_some() {
            self.dicom_delete_rect(cx);
            return;
        }
        if self.text_editing().is_some() {
            self.delete_text(false, cx);
            return;
        }
        // K0141: every shape drawn selected (the one selection, `selected_ids`), as the Delete key takes them; a worksheet's grid or a document's page is the page itself, not a shape
        // to remove.
        let shapes: Vec<ShapeId> = self.selected_ids().into_iter().filter(|id| !self.slide().shape(*id).is_some_and(|s| matches!(s.kind, ShapeKind::Sheet(_) | ShapeKind::Page { .. }))).collect();
        if !shapes.is_empty() {
            self.set_selection(Vec::new());
            self.execute(vec![Command::DeleteShape { slide: self.current_slide, shapes, with_attached: true }], cx);
        }
    }

    pub fn cancel_tool(&mut self, _: &CancelTool, window: &mut Window, cx: &mut Context<Self>) {
        if crate::format::with_format!(self, range_pick_active(self)){crate::format::with_format!(self, finish_range_pick(self, true, window, cx));return;}
        if self.cancel_table_reorder(window,cx){return;}
        if self.escape_from_pane(window, cx) { return; }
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

    /// K0228: Escape while the keys are in the right pane (on one of its parts, or on a field that has nothing left to undo, which gives the Escape on) gives them back to the document; the pane stays open.
    /// A dialog that is modal has Escape first (`dialog_key`). True when it did.
    fn escape_from_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !(self.has_document && self.sidebar_open && !self.dialog_is_modal() && self.pane_focus.as_ref().is_some_and(|f| f.contains_focused(window, cx))) {
            return false;
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
        true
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
        match self.presentation().slide(slide).and_then(|s| s.layout) {
            Some(layout) => Some(self.presentation().layout_after(layout)),
            None => self.presentation().layouts.first().map(|l| l.id),
        }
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
        if slides.is_empty() {
            return;
        }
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
        if slides.is_empty() {
            return;
        }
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
        if slides.is_empty() {
            return;
        }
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
        if count == 0 {
            return;
        }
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
        self.finish_slide_move(cx);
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
        let additive = super::selection_handles::additive(event.modifiers);
        // A double click's second press, and what a click does if the mouse goes up without moving: the one decision (#366, `shape_click`),
        // asked before the press selects.
        self.shape_edit.click = None;
        if event.click_count >= 2 && self.slide_shape_click(shape, event.position, event.click_count, additive) == crate::shape_click::ClickAnswer::EditText {
            self.begin_edit(shape, false, window, cx);
            if let Some(edit) = self.editing.as_mut() {
                edit.pending_click = Some(event.position);
            }
            return;
        }
        self.commit_edit(window, cx);
        self.focus_handle.focus(window, cx);
        if !additive {
            self.shape_edit.click = Some((shape, self.slide_shape_click(shape, event.position, 1, false)));
        }
        self.shape_edit.unselect_on_click = None;
        if additive {
            let mut ids = self.selected_ids();
            let was = ids.contains(&shape);
            // With the copy key the press may begin a copy's drag (#478): the shape stays selected and the drag begins; let go without moving, a selected one is taken off then.
            if crate::shape_gesture::is_copy_key(&event.modifiers) {
                if was {
                    self.shape_edit.unselect_on_click = Some(shape);
                } else {
                    ids.push(shape);
                    self.set_selection(ids);
                }
            } else {
                if was {
                    ids.retain(|&id| id != shape);
                } else {
                    ids.push(shape);
                }
                self.set_selection(ids);
                return cx.notify();
            }
        } else if !self.selected_ids().contains(&shape) {
            // A shape of a group: the whole group (K0142, as the slide's click does).
            self.set_selection(crate::group_box::selected_by_click(&self.slide().groups, shape));
        }
        // The shape pressed first, then the others selected with it: they all go.
        let mut origins: Vec<(ShapeId, EmuRect)> = self.slide().shape(shape).map(|s| (shape, s.frame)).into_iter().collect();
        origins.extend(self.selected_ids().into_iter().filter(|id| *id != shape).filter_map(|id| self.slide().shape(id).map(|s| (id, s.frame))));
        if !origins.is_empty() {
            self.shape_edit.copy_at_press = self.shape_edit.copy_key || crate::shape_gesture::is_copy_key(&event.modifiers);
            self.drag = Some(Drag::Shape(crate::shape_gesture::ShapeDrag::carry(origins, event.position).at_scroll(self.workspace_scroll.offset())));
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
            let line = self.slide().shape(shape).cloned();
            let rotation = self.slide().shape(shape).map_or(0, |s| s.rotation);
            // The handle pressed is on the side it is shown on: turned over, it is the other side of the page's own frame.
            let handle = if self.mirror_span().is_some() { handle_turned_over(handle) } else { handle };
            let drag = crate::shape_gesture::ShapeDrag::resize(shape, handle, origin, rotation, keep_aspect_on_corners, event.position);
            let drag = match &line { Some(s) => drag.of_shape(s), None => drag };
            self.drag = Some(Drag::Shape(drag.at_scroll(self.workspace_scroll.offset())));
        }
        cx.notify();
    }

    /// Shared tab-drag pointer-move handler used by both window-wide capture (`tab_drag_pointer_capture`)
    /// and `on_pointer_move` so tab-drag dispatch stays in a single place (`K0214` Stage 2B).
    fn handle_tab_drag_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.tab_drag.is_none() {
            return false;
        }
        if event.pressed_button == Some(MouseButton::Left) {
            let screen_pos = window.bounds().origin + event.position;
            crate::chrome::tab_bar::update_tab_drag(self, event.position, screen_pos, window, cx);
        } else {
            crate::chrome::tab_bar::cancel_tab_drag(self, cx);
        }
        true
    }

    /// Shared tab-drag left-button-release handler used by both window-wide capture
    /// (`tab_drag_pointer_capture`) and `on_pointer_up` (`K0214` Stage 2B).
    fn handle_tab_drag_up(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tab_drag.is_none() {
            return false;
        }
        crate::chrome::tab_bar::finish_tab_drag(self, window, cx);
        true
    }

    pub fn on_pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handle_tab_drag_move(event, window, cx) {
            return;
        }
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
        // The copy key as the move has it (a key pressed or let go with no change of keys reported, #478).
        if matches!(self.drag, Some(Drag::Shape(_))) {
            self.shape_edit.copy_key = crate::shape_gesture::is_copy_key(&event.modifiers);
        }
        cx.notify();
    }

    pub fn on_pointer_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.handle_tab_drag_up(window, cx) {
            return;
        }
        with_format!(self, pointer_up_early(self));
        if self.crop_pointer_up(cx) { return; }
        if with_format!(self, range_pick_up(self, window, cx)) { return; }
        if with_format!(self, pointer_up(self, event, window, cx)) { return; }
        let Some(drag) = self.drag.take() else { return };
        let Some(layout) = self.slide_layout() else { return };
        let slide = self.current_slide;
        match drag {
            Drag::Shape(held) => {
                // The press as it stands on the content scrolled since (`gesture_preview` takes `held` and follows the scroll itself).
                let shape_drag = held.following(self.workspace_scroll.offset());
                let (start, current) = (shape_drag.start, shape_drag.current);
                // A group's box resized or turned: every shape of it (K0142, `group_box`).
                if !shape_drag.group_leaves().is_empty() {
                    let commands = self.group_gesture_commands(&held, slide, &|d| layout.to_emu_len(d), self.shape_edit.shift);
                    if !commands.is_empty() {
                        self.execute(commands, cx);
                    }
                    return cx.notify();
                }
                let carried = matches!(shape_drag.gesture, crate::shape_gesture::Gesture::Move { .. });
                let shape = match &shape_drag.gesture {
                    crate::shape_gesture::Gesture::Move { origins } => origins.first().map(|(id, _)| *id),
                    _ => shape_drag.target(),
                };
                let Some(shape) = shape else { return cx.notify() };
                if !moved(start, current) {
                    // A click with the copy key on a selected shape: it is taken off the selection (#478: the press only began a drag).
                    if carried && let Some(id) = self.shape_edit.unselect_on_click.take() {
                        let mut ids = self.selected_ids();
                        ids.retain(|&x| x != id);
                        self.set_selection(ids);
                        return cx.notify();
                    }
                    // A click (the mouse went up where it went down): what the press asked of the one decision (#366, `shape_click`).
                    if carried && let Some((id, answer)) = self.shape_edit.click.take() {
                        use crate::shape_click::ClickAnswer;
                        match answer {
                            ClickAnswer::SelectGroup => self.set_selection(crate::group_box::selected_by_click(&self.slide().groups, id)),
                            ClickAnswer::Select | ClickAnswer::SelectMember => self.set_selection(vec![id]),
                            ClickAnswer::ToggleSelection => {}
                            ClickAnswer::EditText => {
                                self.set_selection(vec![id]);
                                self.begin_edit(id, false, window, cx);
                                if let Some(edit) = self.editing.as_mut() {
                                    edit.pending_click = Some(current);
                                }
                            }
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
                // Carried with the copy key (Excel reads it when the mouse goes up, #478): copies where the drag shows them, the originals stay.
                if let crate::shape_gesture::Gesture::Move { origins } = &shape_drag.gesture
                    && crate::shape_gesture::drags_a_copy(crate::shape_gesture::CopyKeyRead::AtRelease, self.shape_edit.copy_at_press, self.shape_edit.copy_key)
                {
                    let moved: Vec<(ShapeId, EmuRect)> = origins
                        .iter()
                        .filter_map(|(id, _)| self.slide().shape(*id).map(|s| {
                            let f = self.gesture_preview(&held, s, &emu, shift).0;
                            (*id, EmuRect::new(f.x.max(0), f.y.max(0), f.width, f.height))
                        }))
                        .collect();
                    self.drop_copies(&moved, cx);
                    return cx.notify();
                }
                // Every shape carried, or the one resized, to the frame the drag shows (a sheet's shapes stay in its quadrant).
                let frames: Vec<(ShapeId, EmuRect, Option<(bool, bool)>)> = self
                    .slide()
                    .shapes
                    .iter()
                    .filter_map(|s| {
                        let (frame, _, flips) = self.gesture_preview_flips(&held, s, &emu, shift);
                        let frame = EmuRect::new(frame.x.max(0), frame.y.max(0), frame.width, frame.height);
                        (frame != s.frame || flips != (s.flip_h, s.flip_v)).then_some((s.id, frame, (flips != (s.flip_h, s.flip_v)).then_some(flips)))
                    })
                    .collect();
                if !frames.is_empty() {
                    // A line's end gone past the other turns it over (#478): its frame and flips in one step.
                    let cmds: Vec<Command> = frames
                        .into_iter()
                        .map(|(id, frame, flips)| match flips {
                            Some((flip_h, flip_v)) => Command::SetConnectorFrame { slide, shape: id, frame, flip_h, flip_v },
                            None => Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: true },
                        })
                        .collect();
                    self.execute(cmds, cx);
                    if let Some(edit) = self.editing.as_mut() {
                        edit.edit.is_new = false;
                    }
                }
            }
            // A shape or a line armed by a screen that places them itself (the sheet's, `FormatEditor::pointer_up`) is not a text box.
            Drag::Create { .. } if self.tool != Tool::TextBox => self.tool = Tool::Select,
            Drag::Create { start, current } => {
                let id = self.document.ids().new_shape_id();
                let shape = if moved(start, current) {
                    let r = EmuRect::from_corners(layout.to_emu(start), layout.to_emu(current));
                    let frame = EmuRect { width: r.width.max(MIN_SHAPE_SIDE), height: r.height.max(MIN_SHAPE_SIDE), ..r };
                    self.presentation().object_defaults.apply_to_text_box(Shape::text_box(id, frame, ""))
                } else {
                    self.click_text_box(id, layout.to_emu(start))
                };
                let index = self.slide().shapes.len();
                self.execute(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
                self.tool = Tool::Select;
                self.begin_edit(id, true, window, cx);
            }
        }
    }

    /// A press on the rotation handle of a shape.
    /// Press on a handle of a selected group's box (`None`: its rotation handle): the group is resized or turned as one (K0142, `group_box`).
    pub(crate) fn on_group_handle_down(&mut self, leaf: ShapeId, handle: Option<ResizeHandle>, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_edit(window, cx);
        let Some(layout) = self.slide_layout() else { return };
        let Some(group) = crate::group_box::slide_groups(self.slide(), &self.selected_ids()).into_iter().find(|g| g.leaves.contains(&leaf)) else { return };
        let shown = crate::group_box::box_of(group.leaves.iter().filter_map(|id| self.slide().shape(*id)).map(|s| self.display_frame(s))).unwrap_or_else(|| self.mirror_frame(group.frame));
        let c = interaction::P::new(shown.x as f64 + shown.width as f64 / 2.0, shown.y as f64 + shown.height as f64 / 2.0);
        let center = layout.origin + point(px(c.x as f32 * layout.scale), px(c.y as f32 * layout.scale));
        self.drag = Some(Drag::Shape(crate::group_box::gesture(self.slide(), &group, handle, center, event.position).at_scroll(self.workspace_scroll.offset())));
        cx.notify();
    }

    pub(crate) fn on_rotate_down(&mut self, shape: ShapeId, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if !self.editing.as_ref().is_some_and(|e| e.shape == shape) {
            self.commit_edit(window, cx);
        }
        let Some(layout) = self.slide_layout() else { return };
        let Some(s) = self.slide().shape(shape) else { return };
        // (The centre of where it is shown, which the pointer turns it about.)
        let shown = self.display_frame(s);
        let c = interaction::P::new(shown.x as f64 + shown.width as f64 / 2.0, shown.y as f64 + shown.height as f64 / 2.0);
        let center = layout.origin + point(px(c.x as f32 * layout.scale), px(c.y as f32 * layout.scale));
        self.drag = Some(Drag::Shape(crate::shape_gesture::ShapeDrag::turn(shape, s.rotation, center, event.position).at_scroll(self.workspace_scroll.offset())));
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
    text.parse_typed::<f32>().ok().filter(|pt| pt.is_finite() && (1.0..=1638.).contains(pt))
}

/// A zoom typed in percent, such as `150`, `150%` or ` 72.5 `.
pub(crate) fn parse_percent(text: &str) -> Option<f32> {
    let text = crate::chrome::half_width_number(text);
    text.strip_suffix('%').unwrap_or(&text).parse_typed::<f32>().ok().filter(|p| p.is_finite() && *p > 0.0)
}

/// The scrolling on one axis that keeps the content point at `anchor` (from
/// the start of a view `view` long) there when the zoom changes by `ratio`:
/// the page starts at `before_origin` in the content scrolled by `old`, and
/// at `after_origin` in the new content, `content` long. If `anchor` was
/// outside `[0, view]` (e.g. an actively edited caret scrolled off-screen),
/// it is brought to `view * 0.5`. Kept within the content, so a point near
/// its edge moves.
pub fn zoom_axis_offset(anchor: f32, view: f32, old: f32, before_origin: f32, after_origin: f32, ratio: f32, content: f32) -> f32 {
    let at = after_origin + (anchor - old - before_origin) * ratio;
    let target = if anchor >= 0.0 && anchor <= view { anchor } else { view * 0.5 };
    (target - at).clamp((view - content).min(0.0), 0.0)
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
ibis_tls::thread_local! {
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
        crate::frame_stats::count("frame");
        ibis_office_base::touch_mode::begin_frame();
        if crate::native_shape_clipboard::has_cell_picture() {
            let clip_text = cx.read_from_clipboard().and_then(|item| item.text());
            crate::native_shape_clipboard::sync_cell_picture_clipboard(clip_text.as_deref());
        }
        // A window moved to a screen of another scale: the pictures shown are asked for at the new one (`note_shown`).
        ibis_office_base::picture_cache::set_display_scale(window.scale_factor());
        // The pictures a closed document or a cache's making room dropped leave the window's sprite atlas (#323).
        ibis_office_render::shape_view::release_dropped_pictures(window, cx);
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
        self.sync_caret_blink(window, cx);
        self.sync_slide_hold(cx);
        // The browser version: the characters typed or pasted after the file was opened that the chunks taken so far lack are followed (GitHub issue #157).
        #[cfg(target_family = "wasm")]
        self.follow_subset_chunks(cx);
        if self.interaction_layer().is_confirmation() {
            if self.dialog.drag.take().is_some() {window.release_pointer();}
            self.cancel_table_reorder(window,cx);
            with_format!(self, range_pick_suspend_drag(self, window));
        }
        crate::access_key::begin_frame(window);
        crate::text_field_registry::begin_render_frame(window, cx);
        // The pictures the Web page export is drawing (textures only: nothing shows).
        #[cfg(target_family = "wasm")]
        let raster_overlay = self.html_raster_overlay(window, cx);
        #[cfg(not(target_family = "wasm"))]
        let raster_overlay = Vec::<AnyElement>::new();
        // K0247 R11: when focus is empty (after blur / popup dismiss) or points to an unmounted handle outside `BaseEditor`
        // (e.g. a closed right-pane input), anchor focus on `window_focus` after this frame's dispatch tree is built so window-level
        // actions (`Print`, `Save`, `⌘P`, macOS `NSMenu`) always reach `BaseEditor` while leaving text inputs blurred (K0241).
        // Skip for embedded `grid_only` editors (chart data grid inside a panel) so they never steal focus from the host window.
        if !self.grid_only && window.focused(cx).is_none_or(|h| h != self.window_focus && !self.window_focus.contains_focused(window, cx)) {
            let editor = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                editor
                    .update(cx, |this, cx| {
                        if window.focused(cx).is_none_or(|_| !this.window_focus.contains_focused(window, cx)) {
                            this.window_focus.focus(window, cx);
                        }
                    })
                    .ok();
            });
        }
        // Shapes carried: the + while the drag will leave copies (#478).
        if let Some(cursor) = self.shape_move_cursor_now() {
            self.drag_cursor.set(cursor);
        }
        let theme = cx.theme();
        v_flex()
            .id("slide-editor").relative()
            .when(!self.grid_only, |d| d.track_focus(&self.window_focus))
            .children(raster_overlay)
            // K0142 T32: the cursor a drag keeps (a request of the whole window: it wins over the places' hitboxes wherever it is painted).
            .child(self.drag_cursor.element(self.workspace_bounds))
            .children(with_format!(self, root_event_surface(self, cx)))
            .child(gpui_kit::component::popup_guard::begin())
            .child(gpui_kit::component::popup_guard::catcher())
            // Clear this window's keep-focus regions at the start of every paint so only regions painted in the current frame stay active (K0241).
            .child(canvas(|_, _, _| (), |_, _, window, cx| crate::text_field_registry::begin_paint_frame(window, cx)).absolute().size_0())
            // A window with no file open (the start window) has the keys of `start_menu.rs` besides the editor's.
            .key_context(if self.has_document { CONTEXT } else { crate::start_menu::START_WINDOW_CONTEXTS })
            // A press that closes a popup only closes it (`popup_guard`): the root asks first, `popup_guard::catcher` decides.
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                // The press that closed a menu is swallowed now, so a stale mark must not turn the next press on the bar into a close.
                this.menu_dismissed_at=None;
                // A press outside the sheet and its tabs has every sheet of a workbook opened a sheet at a time read first (#418).
                this.read_before_input(None, Some(event.position));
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
            .capture_key_down(cx.listener(|_, _: &KeyDownEvent, _, _| crate::frame_stats::count("key_down")))
            .capture_any_mouse_down(cx.listener(|_, event: &MouseDownEvent, _, _| crate::frame_stats::note(|| format!("mouse_down at {:?}", event.position))))
            .capture_key_down(cx.listener(Self::dialog_key))
            .capture_key_down(cx.listener(|e,event:&KeyDownEvent,w,cx|{if with_format!(e, formula_edit_key(e, event, w, cx)){w.prevent_default();cx.stop_propagation();}}))
            .map(|d| self.guard_panel_actions(d, cx))
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| with_format!(this, modifiers_changed(this, e, cx))))
            // Alt held: the access letters of the bar's menus are underlined (Windows and Linux).
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, window, cx| {
                // Shift as it is now, for a shape being drawn or dragged on any of the three screens (#478: pressed or let go during the drag).
                this.shape_edit.shift = e.modifiers.shift;
                this.shape_edit.copy_key = crate::shape_gesture::is_copy_key(&e.modifiers);
                this.bar_alt_changed(e.modifiers, window, cx)
            }))
            // Files dropped from Explorer/Finder: pictures insert into the active document, other files open as documents (K0230).
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.handle_external_drop(paths.paths(), window.mouse_position(), window, cx)))
            .on_action(cx.listener(|e,_:&crate::actions::AddSlide,w,cx|{if e.pages_are_slides(){e.add_slide(w,cx);}}))
            // The keys are on the slide list after a presentation is opened, which is outside the slide workspace that handles the find keys: the window takes them too (#310).
            .on_action(cx.listener(|e, _: &crate::find::OpenFind, w, cx| { if e.pages_are_slides() { e.open_pptx_find(w, cx); } }))
            // On the same element as the sheet's own handlers: the action goes on to them when the pages are not slides.
            .on_action(cx.listener(|e, _: &crate::find::OpenReplace, w, cx| { if e.pages_are_slides() { e.open_pptx_find_as(true, w, cx); } else { cx.propagate(); } }))
            // Escape in a find field is the screen's (`FormatEditor::FIND_ESCAPE`): the field's own Escape gives it to the window when it has nothing to undo.
            .on_action(cx.listener(|e, _: &gpui_kit::component::input::Escape, w, cx| e.escape_in_find(w, cx)))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::delete_selection))
            .on_action(cx.listener(Self::cancel_tool))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(|_, _: &crate::actions::OpenStartWindow, _, cx| crate::app::show_start_window(cx)))
            .on_action(cx.listener(|this, _: &crate::actions::NewDocument, window, cx| {
                let kind = if this.kind() == ibis_formats::Kind::Pdf { ibis_formats::Kind::Document } else { this.kind() };
                this.new_file(kind, window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewDocument, window, cx| this.new_file(ibis_formats::Kind::Document, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewWorkbook, window, cx| this.new_file(ibis_formats::Kind::Workbook, window, cx)))
            .on_action(cx.listener(|this, _: &crate::actions::StartNewPresentation, window, cx| this.new_file(ibis_formats::Kind::Presentation, window, cx)))
            .when(!self.has_document, |d| {
                d.on_action(cx.listener(|this, _: &crate::actions::StartKeyNewDocument, window, cx| this.new_file(ibis_formats::Kind::Document, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::StartKeyNewWorkbook, window, cx| this.new_file(ibis_formats::Kind::Workbook, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::StartKeyNewPresentation, window, cx| this.new_file(ibis_formats::Kind::Presentation, window, cx)))
            })
            .on_action(cx.listener(|this, _: &crate::actions::StartNewDrawing, window, cx| this.new_file(ibis_formats::Kind::Diagram, window, cx)))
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
                    .on_action(cx.listener(|this, _: &crate::actions::WindowList, window, cx| this.window_list_shortcut(false, window, cx)))
                    .on_action(cx.listener(|this, _: &crate::actions::WindowListBack, window, cx| this.window_list_shortcut(true, window, cx)))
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
                if event.pressed_button.is_none() && ibis_office_base::touch_mode::hover_makes_a_mouse() {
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
                // Here for every screen: the start window, a slide show and the presenter's view too (K0305 A21).
                self.sync_soft_keyboard();
                // The soft keyboard's height is kept off by popups as the safe area is (K0133 item 10).
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let covered = crate::keyboard_toolbar::os_keyboard().covered();
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                let covered = self.soft_keyboard.covered();
                crate::safe_area::set_keyboard_cover(covered);
                self.sync_shortcut_display_context(window);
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
            .map(|d| {
                if with_format!(self, show_in_main(self)) {
                    self.put_edge_colors(0x000000, 0x000000);
                }
                self.safe_area_bands(d)
            })
            // The touch gestures of the whole window (`shell/gesture.rs`): here, once, for every format.
            .child(crate::gesture::touch_session_listener(cx))
            .child(crate::touch_scroll::touch_scroll_listener(cx))
            // K0214 Stage 2B (Q27/Q28/Q30/Q31/Q32): capture pointer moves and left-button releases
            // during an active tab drag even after the cursor leaves the source window's bounds
            // (`div().on_mouse_move` / `on_mouse_up` gate on `hitbox.is_hovered(window)`).
            .child(tab_drag_pointer_capture(cx))
            // The handles at the ends of the text being edited, on a touch screen (K0116).
            .children(self.touch_text_handle_elements())
            .when_some(crate::host::watermark().filter(|_| self.has_document), |d, mark| d.child(crate::host_editor::watermark_overlay(&mark, window)))
            .when_some(self.render_toolbar_search_submenu(), |d, sub| d.child(sub))
            .map(|d| self.render_dialog_stack(d, window, cx))
            .map(|d| {
                #[cfg(not(target_family = "wasm"))]
                let d = d.when_some(self.render_window_switcher(window, cx), |d, list| d.child(list));
                d
            })
            .when_some(crate::chrome::tab_bar::render_tab_drag_preview(self, window, cx), |d, preview| d.child(preview))
            .when_some(self.render_toast(window, cx), |d, toast| d.child(toast))
            .child(crate::frame_bench::end_marker())
    }
}

impl BaseEditor {
    /// Syncs the thread-local shortcut-display context (`hardware_keyboard`, `viewport_width`) used by
    /// `chrome::shown_shortcut` (#435 D4).
    pub(crate) fn sync_shortcut_display_context(&self, window: &Window) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let hw_keyboard = crate::keyboard_toolbar::os_keyboard().kind == crate::keyboard_toolbar::KeyboardKind::Hardware;
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let hw_keyboard = self.soft_keyboard.kind == crate::keyboard_toolbar::KeyboardKind::Hardware;
        crate::chrome::set_shortcut_display_context(hw_keyboard, f32::from(window.viewport_size().width));
    }

    /// The editor window's parts, into `d`: the title bar, and the start view
    /// or the chrome, the document and the status bar.
    fn render_window(&mut self, d: Stateful<Div>, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.sync_open_documents(window, cx);
        // A host that embeds the editor is told when the unsaved-changes mark changes (the browser version too: it has no table of
        // open documents, but it has hosts).
        self.host_sync_dirty();
        self.sync_context_menus(cx);
        // K0269 D7 / T14: crossing the 720 px title-bar mode boundary safely dismisses transient popups and tab drags.
        let is_narrow_title = crate::narrow_layout::is_narrow(window);
        if self.last_narrow_title.replace(is_narrow_title) == Some(!is_narrow_title) {
            if !is_narrow_title {
                self.title_file_name_bounds.set(None);
            }
            if self.shape_edit.popup.is_some() {
                self.shape_edit.popup = None;
            }
            self.toolbar_search_submenu = None;
            if self.tab_drag.is_some() {
                crate::chrome::tab_bar::cancel_tab_drag(self, cx);
            }
        }
        self.advance_toolbar_search_submenu(window, cx);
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
            if self.settings.is_some() || self.font_setup_is_open() || password_open || self.recover_unsaved.is_some() {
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
            let d = d.children(self.render_kept_file_bar(cx));
            return d.child(self.render_start_view(narrow, window, cx)).when(bar && at_bottom, |d| d.child(self.render_menu_bar(window, cx)));
        }
        // A window under 720 px (K0061): the fingers' home is the bottom, so the menu bar and the toolbar are below the document and the
        // status bar, and they are not hidden by the toolbar's ^ (which is not shown there).
        let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
        let compact = self.chrome_compact && !at_bottom;
        // A soft keyboard is up (K0064, `keyboard_toolbar.rs`): its toolbar is at the window's bottom, over the keyboard. The bars that
        // are at the bottom of a narrow window are under it (not shown: two toolbars are not shown at once).
        let keyboard_bar = self.keyboard_toolbar_shown();
        let keyboard_height = if keyboard_bar { self.soft_keyboard.height } else { 0.0 };
        // K0133 item 10: while the menu search is open (its list hangs from the toolbar's button, which is not drawn under the keyboard's own toolbar) the bars stay and the keyboard's toolbar waits.
        let keyboard_toolbar_drawn = keyboard_bar && self.toolbar_search_open != Some("menu-search");
        let bottom_bars = !keyboard_toolbar_drawn;
        let focus = with_format!(self, chrome_hidden(self));
        self.settle_typing_room(at_bottom, compact, focus, window, cx);
        // (With the bars away the window is as it is in the focus mode, but for the panel at the right.)
        let bars = !focus && !self.bars_away;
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
        if self.is_markdown_split_open() {
            self.sync_markdown_split_from_visual(window, cx);
            self.sync_markdown_split_scroll(cx);
        }
        let body = with_format!(self, render_body(self, window, cx));
        let body = if self.is_markdown_split_open() {
            self.render_markdown_split_body(body, window, cx)
        } else {
            body
        };
        let popup = self.render_context_popup();
        self.apply_edge_colors(!self.bars_away || self.toolbar_kept, self.bottom_row_kind(at_bottom, bottom_bars, keyboard_bar, focus), window, cx);
        if self.grid_only {
            return d.child(div().relative().flex().flex_col().flex_1().min_w_0().min_h_0().child(body).child(crate::input::input_region(cx)).children(popup));
        }
        d.when(!compact && bars && show_title_row, |d| d.child(self.render_title_row(window, cx)))
            .when(!at_bottom && !compact && bars && show_menu_bar, |d| d.child(self.render_menu_bar(window, cx)))
            .when(!at_bottom && (bars || self.toolbar_kept) && show_toolbar, |d| d.child(self.render_toolbar(window, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    // Text input goes to the format (shell/input.rs).
                    .child(div().relative().flex().flex_col().flex_1().min_w_0().min_h_0().child(body).child(crate::input::input_region(cx)).children(popup))
                    .children(sidebar),
            )
            .when(bars && (bottom_bars || !at_bottom), |d| d.child(self.render_status_bar(at_bottom && self.is_touch_device(), cx)))
            .when(at_bottom && bottom_bars && !focus && show_menu_bar, |d| d.child(self.render_menu_bar(window, cx)))
            .when(at_bottom && bottom_bars && !focus && show_toolbar, |d| d.child(self.render_toolbar(window, cx)))
            .when(keyboard_bar, |d| d.when(keyboard_toolbar_drawn, |d| d.child(self.render_keyboard_toolbar(window, cx))).child(div().w_full().h(px(keyboard_height)).flex_none()))
    }

    /// The row that is last at the bottom of the window now (what `render_window` lays out in this order: the status bar, the menu bar and the toolbar of a narrow touch window's bottom, the
    /// keyboard's toolbar and the keyboard; the rows at the body's lower edge, the sheet's formula bar and tabs, are in the body).
    pub fn bottom_row_kind(&self, at_bottom: bool, bottom_bars: bool, keyboard_bar: bool, focus: bool) -> crate::safe_area::BottomRow {
        use crate::safe_area::BottomRow;
        if keyboard_bar {
            BottomRow::Keyboard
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
        self.put_edge_colors(top, bottom);
    }

    /// The bands' colours, and the system bars' (their signs are light on a dark colour: a slide show's black, over which a swipe brings them).
    fn put_edge_colors(&self, top: u32, bottom: u32) {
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
        self.toolbar_search_submenu = None;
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
        self.toolbar_search_submenu = None;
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

    /// Close a searchable toolbar dropdown and any submenu opened from it (K0286).
    pub(crate) fn close_toolbar_search_dropdown(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.toolbar_search_submenu = None;
        if self.toolbar_search_open == Some(id) {
            self.toolbar_search_open = None;
            self.toolbar_dropdown_instance = None;
            self.toolbar_search_popup_items = None;
            self.toolbar_search_selected.insert(id, None);
        }
        cx.notify();
    }

    /// Close only the open toolbar dropdown submenu (if any), optionally returning focus to the parent dropdown's input (K0286).
    pub(crate) fn close_toolbar_search_submenu(&mut self, refocus_input: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(sub) = self.toolbar_search_submenu.take() else {
            return false;
        };
        if self.toolbar_search_open != Some(sub.dropdown_id) {
            return false;
        }
        if refocus_input && !ibis_office_base::touch_mode::now() {
            if let Some(input) = self.toolbar_search_inputs.get(sub.dropdown_id).cloned() {
                input.update(cx, |state, cx| state.focus(window, cx));
            }
        }
        cx.notify();
        true
    }

    /// Open a submenu popup beside a row of the open searchable dropdown (K0286).
    pub(crate) fn open_toolbar_search_submenu(
        &mut self,
        dropdown_id: &'static str,
        item: &crate::chrome::MenuItem,
        row_bounds: Bounds<Pixels>,
        select_first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entries) = item.submenu.as_ref() else {
            return;
        };
        let wrapped = wrap_toolbar_submenu_entries(entries, dropdown_id, 0);
        let viewport = window.viewport_size();
        let viewport_w = f32::from(viewport.width);
        let surface = self.dropdown_surface.get().unwrap_or(row_bounds);
        let y = if row_bounds.size.height > px(0.) { row_bounds.top() } else { surface.top() };
        let natural_w = crate::chrome::menu_width_for_entries_in(window, &wrapped);
        let right_edge = f32::from(surface.right());
        let left_edge = f32::from(surface.left());
        let margin = 8.0;
        let right_room = (viewport_w - right_edge - margin).max(0.0);
        let left_room = (left_edge - margin).max(0.0);
        let (anchor, position, max_width) = if right_room >= natural_w {
            (Anchor::TopLeft, point(px(right_edge), y), None)
        } else if left_room >= natural_w {
            (Anchor::TopRight, point(px(left_edge), y), None)
        } else if right_room >= left_room {
            (Anchor::TopLeft, point(px(right_edge), y), Some(right_room.max(120.0)))
        } else {
            (Anchor::TopRight, point(px(left_edge), y), Some(left_room.max(120.0)))
        };
        let editor = cx.entity().downgrade();
        let popup = PopupMenu::build(window, cx, move |menu, window, cx| {
            crate::chrome::fill_menu_with_width(menu, &wrapped, max_width, &editor, window, cx)
        });
        if select_first {
            popup.focus_handle(cx).focus(window, cx);
        }
        let popup_id = popup.entity_id();
        let dismiss = cx.subscribe_in(&popup, window, move |this, menu, _: &DismissEvent, window, cx| {
            if this.toolbar_search_submenu.as_ref().is_none_or(|s| s.popup.entity_id() != popup_id) {
                return;
            }
            let by_cancel = menu.read(cx).dismissed_by_cancel();
            let in_list = this.dropdown_surface.get().is_some_and(|b| b.contains(&window.mouse_position()));
            this.toolbar_search_submenu = None;
            if by_cancel || in_list {
                if !ibis_office_base::touch_mode::now() {
                    if let Some(input) = this.toolbar_search_inputs.get(dropdown_id).cloned() {
                        input.update(cx, |state, cx| state.focus(window, cx));
                    }
                }
                cx.notify();
            } else if this.toolbar_search_open == Some(dropdown_id) {
                this.close_toolbar_search_dropdown(dropdown_id, cx);
            } else {
                cx.notify();
            }
        });
        self.toolbar_search_submenu = Some(ToolbarDropdownSubmenu {
            dropdown_id,
            item_id: item.id,
            popup,
            anchor,
            position,
            pending_select_first: select_first,
            frames: 0,
            _dismiss: dismiss,
        });
        cx.notify();
    }

    /// Open a submenu for `item` using the last painted row bounds (keyboard Right / Enter, K0286).
    fn open_toolbar_search_submenu_by_item(
        &mut self,
        dropdown_id: &'static str,
        item: &crate::chrome::MenuItem,
        select_first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row_bounds = self.toolbar_dropdown_row_bounds.borrow().get(&(dropdown_id, item.id)).copied()
            .or_else(|| self.dropdown_surface.get())
            .unwrap_or_default();
        self.open_toolbar_search_submenu(dropdown_id, item, row_bounds, select_first, window, cx);
    }

    /// Once the submenu popup has rendered a frame, dispatch `SelectDown` so item 0 is highlighted when opened by keyboard (K0286).
    fn advance_toolbar_search_submenu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sub) = self.toolbar_search_submenu.as_mut() else {
            return;
        };
        if !sub.pending_select_first {
            return;
        }
        if sub.frames < 1 {
            sub.frames += 1;
            cx.notify();
            return;
        }
        sub.pending_select_first = false;
        let focus = sub.popup.focus_handle(cx);
        focus.dispatch_action(&gpui_kit::base::actions::SelectDown, window, cx);
    }

    /// Render the open toolbar dropdown submenu above the dropdown list (K0286).
    fn render_toolbar_search_submenu(&self) -> Option<AnyElement> {
        let sub = self.toolbar_search_submenu.as_ref()?;
        if self.toolbar_search_open != Some(sub.dropdown_id) {
            return None;
        }
        Some(crate::chrome::dropdown_list::submenu_overlay(sub.position, sub.anchor, sub.popup.clone()))
    }

    /// Dismiss the top dropdown before any parent-dialog action, independent of input focus.
    pub(crate) fn dismiss_toolbar_dropdown(&mut self,window:&mut Window,cx:&mut Context<Self>)->bool {
        if self.close_toolbar_search_submenu(true, window, cx) {
            return true;
        }
        let Some(id)=self.toolbar_search_open.take() else{return false;};
        self.toolbar_dropdown_instance=None;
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
            "right"=>{
                let query=if search {self.toolbar_search_inputs.get(id).map(|i|i.read(cx).value().to_string()).unwrap_or_default()}else{String::new()};
                let matched=self.search_rows(id,&items,&query);
                if let Some(index)=self.toolbar_search_selected.get(id).copied().flatten()
                    && let Some(item)=matched.get(index)
                    && item.enabled()
                    && item.submenu.is_some()
                {
                    self.open_toolbar_search_submenu_by_item(id,item,true,window,cx);
                    return true;
                }
                false
            }
            "up"|"down"|"pageup"|"pagedown"=>{
                self.toolbar_search_submenu = None;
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
            matched.get(idx).filter(|item| !item.disabled && (item.handler.is_some() || item.submenu.is_some())).cloned()
        } else {
            matched.into_iter().find(|item| !item.disabled && (item.handler.is_some() || item.submenu.is_some()))
        };
        if let Some(item) = chosen {
            if item.submenu.is_some() {
                self.open_toolbar_search_submenu_by_item(id, &item, true, window, cx);
                return;
            }
            if let Some(handler) = item.handler {
                if item.id == crate::chrome::MENU_SEARCH_HISTORY_ITEM {
                    // A lately searched string goes into the field; the list stays open.
                    handler(self, window, cx);
                    return;
                }
                if id == "menu-search" {
                    self.record_menu_search(&query);
                }
                input.update(cx, |state, cx| state.set_value("", window, cx));
                self.toolbar_search_submenu = None;
                self.toolbar_search_open = None;
                self.toolbar_dropdown_instance = None;
                self.toolbar_search_popup_items = None;
                self.toolbar_search_selected.insert(id, None);
                let editor = cx.entity().downgrade();
                window.defer(cx, move |window, cx| {
                    editor.update(cx, |this, cx| handler(this, window, cx)).ok();
                });
                self.focus_handle.focus(window, cx);
                cx.notify();
            }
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

    /// Build the per-tab snapshots of all open documents in this window for `OpenDocuments::sync_window`.
    fn open_document_entries(&self) -> Vec<crate::open_documents::TabEntry> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.has_document)
            .map(|(idx, tab)| {
                let is_active = idx == self.active_tab;
                let name = if is_active { self.window_menu_label() } else { tab.display_label() };
                let dirty = if is_active { self.is_dirty() } else { tab.document.is_dirty() };
                crate::open_documents::TabEntry {
                    document_id: tab.document_id,
                    tab_index: idx,
                    active_in_window: is_active,
                    name,
                    kind: tab.format.kind(),
                    dirty,
                }
            })
            .collect()
    }

    /// Synchronize this window's tabs into `OpenDocuments` immediately (used after tab open/switch/reorder/close).
    pub fn sync_open_documents_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::open_documents::OpenDocuments;
        let entries = self.open_document_entries();
        if !entries.is_empty() {
            let (handle, me, weak) = (window.window_handle(), self.entity_id, cx.entity().downgrade());
            OpenDocuments::sync_window(cx, handle, me, weak, &entries, false);
        } else {
            OpenDocuments::unregister(cx, self.entity_id);
        }
        #[cfg(not(target_family = "wasm"))]
        {
            self.open_documents = OpenDocuments::mru(cx);
        }
    }

    /// The browser has one window and no Window menu: it only tells the table about its tabs (the AIアシスタント's tools find them through the table).
    #[cfg(target_family = "wasm")]
    fn sync_open_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::open_documents::OpenDocuments;
        let entries = self.open_document_entries();
        if !entries.is_empty() {
            let (handle, me, weak) = (window.window_handle(), self.entity_id, cx.entity().downgrade());
            OpenDocuments::sync_window(cx, handle, me, weak, &entries, false);
        } else {
            OpenDocuments::unregister(cx, self.entity_id);
        }
    }

    /// Tell the app's table of open documents about all tabs of this window, and read the table back (once a frame).
    #[cfg(not(target_family = "wasm"))]
    fn sync_open_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::open_documents::OpenDocuments;
        let active = window.is_window_active();
        let activated = active && !self.window_was_active;
        let deactivated = !active && self.window_was_active;
        self.window_was_active = active;
        if activated {
            self.bar_window_activation_changed(true, window, cx);
        }
        // K0140 / K0168: the window going to the background moves the focus away: complete any active IME composition first.
        if deactivated {
            self.bar_window_activation_changed(false, window, cx);
            // K0214 T26 / Q37: switching to another app mid-drag cancels the drag without leaving ghost previews or empty windows.
            crate::chrome::tab_bar::cancel_tab_drag(self, cx);
            // K0256: close any open shared context popup when the window loses focus, restoring editor focus for return.
            if self.shape_edit.popup.take().is_some() {
                self.focus_handle.focus(window, cx);
            }
            self.commit_composition(window, cx);
            if self.ime_entered.is_some() {
                self.ime_entered_from_deactivate = true;
            }
            crate::text_field_registry::commit_focused_composition(window, cx);
        }
        let entries = self.open_document_entries();
        if !entries.is_empty() {
            let (handle, me, weak) = (window.window_handle(), self.entity_id, cx.entity().downgrade());
            OpenDocuments::sync_window(cx, handle, me, weak, &entries, activated);
        } else {
            OpenDocuments::unregister(cx, self.entity_id);
        }
        self.open_documents = OpenDocuments::mru(cx);
    }

    /// Menu entries for the open documents at the bottom of the Window menu (#111 / K0214 T6/T9/Q14):
    /// grouped by window (in opening order) and within each window by tab order; at most five (this
    /// active tab always included), with a ● when dirty and the format icon. More than five end with
    /// 「その他のウィンドウ（N）…」, which opens the switcher.
    #[cfg(not(target_family = "wasm"))]
    pub fn open_window_menu_items(&self) -> Vec<crate::chrome::MenuEntry> {
        use crate::chrome::{MenuEntry, MenuItem};
        use crate::menu_context::format_color;
        use crate::window_switcher::document_label;
        const LIMIT: usize = 5;
        const IDS: [&str; LIMIT] = ["window.open.0", "window.open.1", "window.open.2", "window.open.3", "window.open.4"];
        let mut docs = self.open_documents.clone();
        let mut window_counts: std::collections::HashMap<EntityId, usize> = std::collections::HashMap::new();
        for d in &docs {
            *window_counts.entry(d.id).or_insert(0) += 1;
        }
        crate::open_documents::OpenDocuments::sort_by_window_and_tab(&mut docs);
        let my_doc_id = self.active_document_id();
        let total = docs.len();
        if docs.len() > LIMIT {
            let mine = docs.iter().position(|d| d.id == self.entity_id && d.document_id == my_doc_id);
            docs.truncate(LIMIT);
            if mine.is_some_and(|at| at >= LIMIT) {
                let me = self.open_documents.iter().find(|d| d.id == self.entity_id && d.document_id == my_doc_id).cloned();
                if let Some(me) = me {
                    docs.pop();
                    docs.push(me);
                }
            }
        }
        // Group windows with a separator when multiple windows exist and at least one has multiple tabs (K0214 Q14).
        let show_window_separators = window_counts.len() >= 2 && window_counts.values().any(|&c| c >= 2);
        let mut entries: Vec<MenuEntry> = Vec::new();
        let mut prev_window: Option<EntityId> = None;
        for (ix, doc) in docs.iter().enumerate() {
            if show_window_separators && prev_window.is_some_and(|prev| prev != doc.id) {
                entries.push(MenuEntry::Separator);
            }
            prev_window = Some(doc.id);
            let id = doc.id;
            let doc_id = doc.document_id;
            let is_self = id == self.entity_id && doc_id == my_doc_id;
            entries.push(
                MenuItem::new(IDS[ix], document_label(doc))
                    .checked(is_self)
                    .format_mark(format_color(doc.kind), crate::format::info(doc.kind).icon)
                    .on(move |this, window, cx| this.activate_open_tab(id, doc_id, window, cx))
                    .into(),
            );
        }
        // The start window (no file open) is not a document: it is not listed (#265: "プレゼンテーション1.pptx" was always there).
        if self.has_document && !docs.iter().any(|d| d.id == self.entity_id && d.document_id == my_doc_id) {
            // Not in the table yet (before its first frame): this tab alone.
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

/// Captures `MouseMoveEvent` and `MouseUpEvent` across the whole window (including coordinates outside
/// the window viewport during an OS pointer grab) while a document-tab drag is active (`K0214` Stage 2B).
/// Without this, `div().on_mouse_move` and `div().on_mouse_up` stop firing as soon as the pointer
/// leaves the source window's hitbox, freezing cross-window hit-testing and dropping outside releases.
fn tab_drag_pointer_capture(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor_move = cx.entity().downgrade();
    let editor_up = cx.entity().downgrade();
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let editor_move = editor_move.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    // `Err` only occurs if the editor entity was already dropped as the window closed.
                    let _ = editor_move.update(cx, |this, cx| {
                        if this.handle_tab_drag_move(event, window, cx) {
                            cx.stop_propagation();
                        }
                    });
                }
            });
            let editor_up = editor_up.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    // `Err` only occurs if the editor entity was already dropped as the window closed.
                    let _ = editor_up.update(cx, |this, cx| {
                        if this.handle_tab_drag_up(window, cx) {
                            cx.stop_propagation();
                        }
                    });
                }
            });
        },
    )
    .absolute()
    .size_0()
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
                tabs,
                active_tab,
                rendered_once: _,
                theme_pick: _,
                focus_handle: _,
                window_focus: _,
                list_focus: _,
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
                workspace_bounds: _,
                zoom_slider: _,
                status_layout: _,
                status_zoom_fold: _,
                toast: _,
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
                font_size_edit: _,
                font_size_menu_target: _,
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
                toolbar_search_submenu: _,
                toolbar_dropdown_row_bounds: _,
                sidebar_scroll: _,
                pane_focus: _,
                shape_pane_picture_tab: _,
                grid_only: _,
                settings: _,
                #[cfg(not(target_family = "wasm"))]
                recent_files: _,
                recent_colors: _,
                last_colors: _,
                last_choices: _,
                #[cfg(not(target_family = "wasm"))]
                recent_scroll: _,
                start_new_scroll: _,
                title_name_geometry: _,
                last_narrow_title: _,
                title_file_name_bounds: _,
                dropdown_surface: _,
                #[cfg(not(target_family = "wasm"))]
                recent_exists: _,
                recent_places: _,
                #[cfg(not(target_family = "wasm"))]
                recent_checking: _,
                resize_when_loaded: _,
                last_visible_window_state: _,
                awaiting_maximize: _,
                format_prefs: _,
                sidebar_open: _,
                right_pane_stack: _,
                right_pane_prev_active: _,
                sidebar_was_open: _,
                last_find_query: _,
                sidebar_layout: _,
                active_row_dnd: _,
                link_hover: _,
                drag_cursor: _,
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
                ruler_unit: _,
                chrome_compact: _,
                toolbar_bounds: _,
                slideshow_pill_width: _,
                body_width: _,
                touch_seen: _,
                mouse_seen: _,
                last_touch_at: _,
                edge_colors: _,
                touch_down: _,
                menu_bar_scroll: _,
                toolbar_scroll: _,
                touch_scroll: _,
                overscroll_x: _,
                overscroll_y: _,
                soft_keyboard: _,
                typing_room: _,
                bars_away: _,
                toolbar_kept: _,
                fit_without_keyboard: _,
                keyboard_closed: _,
                ime_entered: _,
                ime_entered_from_deactivate: _,
                kb_scroll: _,
                dialog_reveal: _,
                splitter_lines: _,
                keyboard_toolbar_scroll: _,
                msgbox: _,
                alert: _,
                ask: _,
                count_question: _,
                about_open: _,
                about_licenses: _,
                about_licenses_scroll: _,
                about_license_view: _,
                office_path_confirm_dialog_open: _,
                side_by_side: _,
                sync_scrolling: _,
                side_by_side_peer: _,
                is_syncing_scroll: _,
                last_synced_scroll: _,
                show_menu_bar: _,
                show_toolbar: _,
                pending_close: _,
                tab_bar_scroll: _,
                tab_drag: _,
                tab_bounds: _,
                tab_bar_bounds: _,
                #[cfg(not(target_family = "wasm"))]
                pending_tab_transfer: _,
                #[cfg(not(target_family = "wasm"))]
                window_autorecover_timer_started: _,
                primary_host_document_id: _,
                window_host_auto_save_timer_started: _,
                external_resource_fetcher: _,
                external_resource_loading: _,
                caret_blink: _,
                ai_panel: _,
                ai_chat: _,
        } = editor;
        let crate::tab_document::TabDocument {
                document_id: _,
                document: _,
                document_memory: _,
                current_slide,
                selection,
                tool,
                shape_edit,
                drag,
                crop_mode: _,
                editing: _,
                workspace_scroll,
                list_scroll: _,
                zoom,
                resources: _,
                prepared: _,
                #[cfg(target_family = "wasm")]
                html_rasters: _,
                picture_watch: _,
                last_drawn_slide: _,
                slide_hold: _,
                slide_hold_serial: _,
                last_slide_scale: _,
                rows_drain: _,
                book_rest: _,
                broken_sheets: _,
                format,
                outline_open: _,
                gridlines_open: _,
                markdown_split: _,
                raw_markdown_serial: _,
                arrow_group: _,
                link_text_positions: _,
                file_name: _,
                has_document: _,
                placeholder: _,
                closed: _,
                #[cfg(target_family = "wasm")]
                web_open_generation: _,
                loading: _,
                saving: _,
                progress: _,
                source: _,
                #[cfg(not(target_family = "wasm"))]
                path: _,
                file_id: _,
                window_number: _,
                #[cfg(not(target_family = "wasm"))]
                protection_password: _,
                read_only: _,
                file_read_only: _,
                read_only_bar: _,
                update_log: _,
                foreign_original: _,
                foreign_format: _,
                jtd_gallery: _,
                jtd_gallery_body: _,
                jtd_thumbnail: _,
                jtd_thumbnail_previous: _,
                jtd_gallery_generation: _,
                #[cfg(not(target_family = "wasm"))]
                foreign_source_path: _,
                #[cfg(not(target_family = "wasm"))]
                origin_folder: _,
                xml_view: _,
                modify_unlocked: _,
                is_csv_streaming: _,
                chart_ranges: _,
                watch: _,
                is_recovered: _,
                active_autorecover_file: _,
                autorecover_off: _,
                last_autorecover_ms: _,
                signature: _,
                save_loss_acknowledged: _,
                marp_loss_acknowledged: _,
                save_as_suggested: _,
                marp_auto_save_held: _,
                opened_from_legacy: _,
                is_repaired: _,
                repair_summary: _,
                repair_report: _,
                own_copy: _,
                host: _,
                status: _,
                save_note: _,
                panel_message: _,
                comment_delete: _,
                // The CMYK display and the print panel's undo point are settings, not what a touch changes.
                soft_proof: _,
                print_cmyk_origin: _,
                cmyk_notice: _,
                infobar_forced: _,
                replace_fonts: _,
                rename_file: _,
                dicom_dialog: _,
                #[cfg(not(target_family = "wasm"))]
                password_dialog: _,
                autorecover_settings: _,
                recover_unsaved: _,
                save_confirm_dialog_open: _,
                close_window_after_confirm: _,
        } = &tabs[*active_tab];
        let crate::shape_state::ShapeEditState {
                typed: _,
                typed_ended: _,
                selection: shape_selection,
                drag: shape_drag,
                shift: shape_shift,
                copy_key: _,
                copy_at_press: _,
                unselect_on_click: _,
                clipboard: _,
                clipboard_groups: _,
                edit: shape_edit_text,
                positions: _,
                goal_x: shape_goal_x,
                pending_click: shape_pending_click,
                click: _,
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
        // Off-screen anchor (e.g. actively edited caret scrolled out of view) centers into the view (#470).
        // Content point = -200 - (-1000) - 40 = 760 -> after 2x = 40 + 1520 = 1560; centered at 500 -> offset = -1060.
        assert!((zoom_axis_offset(-200.0, 1000.0, -1000.0, 40.0, 40.0, 2.0, 5000.0) - (-1060.0)).abs() < 1e-3);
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

    #[test]
    fn k0168_keystroke_keeps_deactivate_ime_guard_across_first_key() {
        use super::should_clear_ime_entered_on_keystroke;
        // Modifier-only keys do not consume the deactivation guard.
        assert_eq!(should_clear_ime_entered_on_keystroke(Some("日本語"), true, "platform", None), (false, true));
        // First real key after deactivation keeps `ime_entered` so macOS IMK's late `insertText:`
        // inside `handleEvent:` is deduplicated, while clearing the one-shot deactivate flag.
        assert_eq!(should_clear_ime_entered_on_keystroke(Some("日本語"), true, "a", Some("a")), (false, false));
        // A second keystroke (now `from_deactivate == false`) clears `ime_entered`.
        assert_eq!(should_clear_ime_entered_on_keystroke(Some("日本語"), false, "b", Some("b")), (true, false));
        // Identical plain ASCII character clears immediately so a real ASCII key is never swallowed.
        assert_eq!(should_clear_ime_entered_on_keystroke(Some("a"), true, "a", Some("a")), (true, false));
        // Normal (non-deactivate) key press clears immediately (K0140 L06).
        assert_eq!(should_clear_ime_entered_on_keystroke(Some("あ"), false, "right", None), (true, false));
    }
}

/// K0140 / K0168: decides on `intercept_keystrokes` whether to clear `BaseEditor::ime_entered` and
/// what `ime_entered_from_deactivate` should become.
pub(crate) fn should_clear_ime_entered_on_keystroke(
    ime_entered: Option<&str>,
    from_deactivate: bool,
    key: &str,
    key_char: Option<&str>,
) -> (bool, bool) {
    if matches!(key, "control" | "shift" | "alt" | "platform" | "cmd" | "meta" | "super" | "function") {
        return (false, from_deactivate);
    }
    if from_deactivate && ime_entered.is_some() && ime_entered != key_char {
        (false, false)
    } else {
        (true, false)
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

ibis_tls::thread_local! {
    /// Which load the page was last told of (`BaseEditor::tell_page_loaded`).
    static LOAD_SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What `BaseEditor::confirm_sheets` finishes of what opening left for later (GitHub issue #418).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// The page shown or about to be: its sheet read, its rows fitted.
    Page(SlideId),
    /// Every page: every sheet read (and the workbook's last steps), every row fitted.
    All,
    /// Every sheet read (and the workbook's last steps), the rows left to fit after the first frame.
    Read,
}

/// Whether the action named `name` only looks at the sheet shown (`BaseEditor::read_before_input`): moves or widens the selection on it,
/// scrolls, zooms, goes to another sheet (which reads that one), copies, or is Esc.
pub(crate) fn is_looking_action(name: &str) -> bool {
    let short = name.rsplit("::").next().unwrap_or(name);
    ["SelectCell", "ExtendCells", "ExtendPage", "ExtendRow", "ExtendFirstCell", "ExtendLastCell", "SelectFirstCell", "SelectLastCell", "SelectRow", "SelectRows", "SelectColumns", "Scroll", "NextSheet", "PreviousSheet", "NextSlide", "PreviousSlide", "CellTab", "CellEnter", "Zoom", "CancelTool", "Copy"]
        .iter()
        .any(|prefix| short.starts_with(prefix))
}

/// Format non-fatal import notices (unmapped characters, skipped images, skipped features; #377 R2/R7/R8)
/// in the active UI language.
fn build_import_notice(notice: &ibis_doc_model::ImportNotice) -> Option<String> {
    if notice.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if notice.skipped_images > 0 {
        let count = notice.skipped_images.to_string();
        parts.push(crate::i18n::format("_shell.import-notice-skipped-images", &[("count", &count)]));
    }
    if notice.unmapped_chars > 0 {
        let count = notice.unmapped_chars.to_string();
        parts.push(crate::i18n::format("_shell.import-notice-unmapped-chars", &[("count", &count)]));
    }
    if !notice.skipped_features.is_empty() {
        let items: Vec<String> = notice
            .skipped_features
            .iter()
            .map(|(k, n)| format!("{k} ({n})"))
            .collect();
        let joined = items.join(", ");
        parts.push(crate::i18n::format("_shell.import-notice-skipped-features", &[("items", &joined)]));
    }
    (!parts.is_empty()).then(|| parts.join(" / "))
}

#[cfg(not(target_family = "wasm"))]
fn open_policy_of(loaded: &crate::read_file::Loaded, name: &str) -> ibis_formats::save_format::OpenPolicy {
    let mut facts = ibis_formats::save_format::SaveFacts::of(&loaded.presentation, Some(name));
    if loaded.xml_view {
        facts.law = false;
    }
    ibis_formats::save_format::open_policy(facts, name)
}

/// The name of the new document that opening the template `name` makes.
#[cfg(not(target_family = "wasm"))]
fn new_name_of(loaded: &crate::read_file::Loaded, name: &str) -> Option<SharedString> {
    let template = loaded.foreign_original.is_none() && open_policy_of(loaded, name) == ibis_formats::save_format::OpenPolicy::NewFromTemplate;
    template.then(|| crate::file_actions::next_new_file_name(ibis_formats::Kind::of(&loaded.presentation)).into())
}

/// What `open_read` knows of the file it read, kept while a question is answered (#460: 「常に読み取り専用で開く」).
#[cfg(not(target_family = "wasm"))]
pub(crate) struct OpenRead {
    pub(crate) path: std::path::PathBuf,
    pub(crate) name: SharedString,
    /// The name the window shows it under when it makes a new document of it (a template).
    pub(crate) new_name: Option<SharedString>,
    pub(crate) slide: Option<usize>,
    pub(crate) restore: Option<crate::view_state::ViewState>,
    pub(crate) stamp_before_read: Option<crate::file_watch::DiskStamp>,
}
