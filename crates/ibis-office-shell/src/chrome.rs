// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The window's chrome, as the UI mock has it (`tasks/doc/design/toolbar.html`):
//! the title row (36 px), the menu bar (28 px), the one-row toolbar (44 px)
//! and the sidebar on the right; the status bar is in `status_bar.rs`.
//!
//! What the menus, the toolbar and the sidebar hold is registered, not
//! written here. The shell builds each menu with the items every format
//! shares (and placeholders for the rest), then hands the menus to the
//! format (`FormatEditor::menus`), which adds items or connects them. The
//! toolbar's right half and the sidebar are the format's
//! (`FormatEditor::toolbar_right`, `FormatEditor::sidebar`); until a format
//! gives its own, `chrome_defaults.rs` has one per format made of what the
//! editor can already do.
//!
//! Registration, from a format's `FormatEditor` implementation:
//!
//! ```ignore
//! fn menus(editor: &BaseEditor, menus: &mut Menus) {
//!     // Connect a placeholder the shell put in (see `chrome_defaults.rs` for the ids)…
//!     menus.connect("xlsx.insert-row-above", |editor, window, cx| editor.insert_rows(true, window, cx));
//!     // …or register a command. Where it is shown is the layout's (`menu-layout/<screen>.tsv`, K0283), not the code's.
//!     menus.register(MenuItem::tr("xlsx.sort").icon("sort").on(…));
//! }
//! fn toolbar_right(editor: &BaseEditor) -> Option<Vec<ToolItem>> {
//!     Some(vec![ToolItem::Separator, ToolButton::new("bold", "format_bold", "_shell.bold-b").on(bold).click(…).into()])
//! }
//! ```
//!
//! An item with no handler is shown disabled, so a placeholder is visible
//! before it works.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::palette::rgb;

mod form;
pub mod font_size;
pub(crate) mod number_stepper;
pub use number_stepper::{bound_number_stepper, number_stepper, StepperPopup};
pub use font_size::{font_size_control, FontSizeControl, FontSizeEdit, FontSizeTarget};
pub mod length_field;
pub use length_field::{length_field, length_text};
pub mod number_field;
/// What a number field shows and how what is typed in it is read: with the region's decimal separator (GitHub issue #454).
pub use ibis_calc::ui_number::{half_width as half_width_number, shown as number_text, TypedNumber};
pub use number_field::{number_field, same_numeric_text, sync_numeric_input, NumberField};
pub(crate) const TOOLBAR_CARET_WIDTH:f32=16.;
pub use form::FORM_PADDING;
pub mod dropdown_list;
pub mod dropdown;
pub use dropdown::{Dropdown,DropdownItem,FontDropdown,ColorPaletteDropdown};
pub use crate::text_field_registry::keep_field_focus;
pub(crate) mod scrollbar;
pub mod scroll_reveal;
pub mod action_bar;
pub use action_bar::{ActionBar, ActionDefinition, DialogActionKind, PanelActionKind};
pub mod icon_button;
pub use icon_button::{floating_icon_button, icon_button, IconButton, IconButtonShape, IconButtonVariant};
pub mod toast;
pub use toast::{DEFAULT_TOAST_DURATION, TOAST_PROBE_ID};
pub mod preview_dropdown;
pub mod synced_field;
pub mod binding;
pub(crate) mod shown;
pub(crate) mod shown_number;
pub use shown::{Shown, Typed};
pub use shown_number::{Field, ShownNumber, ShownText};
pub mod gradient_slider;
pub mod slider;
pub use slider::{slider, ValueSlider};
pub mod collapsible_section;
pub use collapsible_section::collapsible_section;
pub mod control_row;
pub mod live_update;
pub use live_update::LiveUpdate;
pub mod lead_marks;
pub use control_row::{slider_row, SegmentControlRow, control_row, text_field_row, color_row, color_field_row, color_text_field_row, dropdown_row, fit_dropdown_row, dropdown_row_scaled, font_dropdown_row, font_width_dropdown_row, font_size_row, document_font_dropdown_row, segment_control_row, radio_group_row, checkbox_row, toolbar_row, ToolbarItem, inline_row, control_action_row, cell_checkbox_row};
pub mod label_form;
pub use label_form::label_form;
mod tab_control;
mod button_group;
pub use button_group::{ButtonGroupItem, button_group};
pub mod segment_control;
pub mod motion;
pub(crate) use tab_control::{tab_control, tab_control_scrolling};
// The other modes of the tab strip: the scenario tests and the document's navigation pane (K0105).
#[allow(unused_imports)]
pub use tab_control::{tab_control_with_mode, TabMode};
pub(crate) mod panel;
pub(crate) mod keyboard;
pub use keyboard::{navigable_panel_list, step_list_index};
pub use panel::{panel_close_button, PanelPlace, PANEL_CLOSE_ID};
pub mod data_table;
pub mod tab_strip_drag;
pub(crate) mod tab_bar;
pub use tab_bar::{TAB_CORNER_RADIUS, TabDragDestination, TabDragFinish, TabDragSnapshot, tab_drag_snapshot};
#[cfg(not(target_family = "wasm"))]
pub use tab_bar::TransferOutcome;
pub mod virtual_table;
pub mod row_dnd;
mod sheet_preview;
pub use sheet_preview::sheet_preview;
pub use form::{section_heading, panel_note, panel_form, panel_message};

use crate::editor::BaseEditor;
use crate::format::with_format;
use crate::icons::Material;

// ----- Colours and sizes of the mock ---------------------------------------

pub const APP_BG: u32 = 0xf8fafd;
/// The background of the primary button (the main action of a panel or dialog: 適用, OK, 挿入, 保存…), one colour for the
/// whole app. The text on it is white. A button is made primary with `.primary()`; this sets what that looks like.
pub const PRIMARY_BUTTON_BG: u32 = 0x2d599f;
/// The primary button's background under the pointer and while pressed.
const PRIMARY_BUTTON_HOVER_BG: u32 = 0x3a6bb8;
const PRIMARY_BUTTON_ACTIVE_BG: u32 = 0x234a85;
/// The icon in a menu row is drawn this many times larger than the menu's own icon size (12 px).
pub(crate) const MENU_ICON_SCALE: f32 = 1.4;
pub(crate) const TOOLBAR_BG: u32 = 0xedf2f7;
pub const ICON: u32 = 0x444746;
pub const TEXT: u32 = 0x1f1f1f;
pub const TEXT_SECONDARY: u32 = 0x5f6368;
const DIVIDER: u32 = 0xc7c7c7;
pub const BORDER: u32 = 0xdadce0;
pub const SIDEBAR_WIDTH: f32 = 300.0;

/// Standard padding at the left of the title row when no native traffic lights occupy it.
pub(crate) const TITLE_ROW_PADDING_LEFT_STANDARD: f32 = 14.0;

/// Padding at the left of the title row. On macOS, leaves space for the native
/// traffic light buttons (close, minimize, fullscreen). On other platforms, standard padding.
#[cfg(target_os = "macos")]
pub(crate) const TITLE_ROW_PADDING_LEFT: f32 = 78.0;
#[cfg(not(target_os = "macos"))]
pub(crate) const TITLE_ROW_PADDING_LEFT: f32 = 14.0;

/// Effective left padding of the title row (points, #490): on macOS, leaves `TITLE_ROW_PADDING_LEFT`
/// (78 pt) while the native traffic lights are visible (windowed mode, or top-edge hover in fullscreen),
/// and collapses to `TITLE_ROW_PADDING_LEFT_STANDARD` (14 pt) when fullscreen hides the traffic lights.
/// On other platforms, always `TITLE_ROW_PADDING_LEFT` (14 pt).
pub(crate) fn title_row_padding_left(fullscreen: bool, traffic_lights_visible: bool) -> f32 {
    if cfg!(target_os = "macos") && fullscreen && !traffic_lights_visible {
        TITLE_ROW_PADDING_LEFT_STANDARD
    } else {
        TITLE_ROW_PADDING_LEFT
    }
}

/// How far from the window's left edge the toolbar starts (points). 8 everywhere, except on a Mac with the title row and the menus hidden
/// (`compact`): then the toolbar is at the window's top, under the traffic lights (gpui puts them at 9 pt from the left and the top, three
/// buttons of 12 pt with 8 pt between: they end at 61 pt), so it starts where the title row's content does (`TITLE_ROW_PADDING_LEFT`,
/// 78 pt) whenever the traffic lights are visible (windowed mode or top-edge hover in fullscreen).
pub(crate) fn toolbar_left_inset(compact: bool, fullscreen: bool, traffic_lights_visible: bool) -> f32 {
    if cfg!(target_os = "macos") && compact && (!fullscreen || traffic_lights_visible) {
        TITLE_ROW_PADDING_LEFT
    } else {
        8.0
    }
}

fn disabled_color() -> Hsla {
    crate::palette::shade(0.12, 0.38)
}

// ----- What is registered --------------------------------------------------

/// What a menu item or toolbar button does.
pub type Handler = Rc<dyn Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>)>;

/// A place of the commands' table (`chrome_defaults::menus`) where the screen puts its own lines (`FormatEditor::menu_items`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPart {
    /// ファイル ▸ 書き出し: after the kinds of file every screen writes.
    FileExport,
    /// 編集: after the shared lines.
    EditEnd,
    /// 表示: before the shared lines (the sidebar, the zoom, the full screen).
    ViewStart,
    /// ウィンドウ: after the shared lines, before the list of the open windows.
    WindowEnd,
    /// 挿入: before the shared lines.
    InsertStart,
    /// 挿入: after the shared lines.
    InsertEnd,
    /// 書式: after the shared lines.
    FormatEnd,
    /// A whole menu only the screen has (データ, スライド, 配置).
    Own(MenuId),
}

/// The menus of the menu bar, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuId {
    File,
    Edit,
    View,
    Insert,
    Format,
    Data,
    Slide,
    Arrange,
    Tools,
    Window,
    Help,
    // The tabs of the redesigned menu bar (`menu_layout.rs`). `Format`, `Slide`, `Arrange` and `Tools` are the
    // sections of the old menus, which the screens' builders still fill (`BaseEditor::menus`): the bar does not show them.
    Design,
    Layout,
    References,
    Mailings,
    Review,
    PageLayout,
    Formulas,
    Transitions,
    Animations,
    SlideShow,
    /// Not a menu: the list of the commands the formats register (`Menus::register`, K0283). The layout places them; the bar never shows this.
    Commands,
}

impl MenuId {
    /// Its key in the tables of the UI's words.
    pub fn key(self) -> &'static str {
        match self {
            MenuId::File => "menu.file",
            MenuId::Edit => "menu.edit",
            MenuId::View => "menu.view",
            MenuId::Insert => "menu.insert",
            MenuId::Format => "menu.format",
            MenuId::Data => "menu.data",
            MenuId::Slide => "menu.slide",
            MenuId::Arrange => "menu.arrange",
            MenuId::Tools => "menu.tools",
            MenuId::Window => "menu.window",
            MenuId::Help => "menu.help",
            MenuId::Design => "menu.design",
            MenuId::Layout => "menu.layout",
            MenuId::References => "menu.references",
            MenuId::Mailings => "menu.mailings",
            MenuId::Review => "menu.review",
            MenuId::PageLayout => "menu.page-layout",
            MenuId::Formulas => "menu.formulas",
            MenuId::Transitions => "menu.transitions",
            MenuId::Animations => "menu.animations",
            MenuId::SlideShow => "menu.slide-show",
            // Never a tab of the bar (its commands are on the layout's lines); the words of the old bar's Tools, if anything asks.
            MenuId::Commands => "menu.tools",
        }
    }

    /// Its name in the UI's language.
    pub fn label(self) -> SharedString {
        crate::i18n::text(self.key())
    }
}

/// A line of a menu.
#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
    Submenu(Submenu),
    /// The squares of a colour palette (`color_palette.rs`).
    Palette(crate::color_palette::Palette),
    /// One row of a grid of pictures (`menu_tiles.rs`): items that have a [`MenuItem::thumb`], each drawn as its
    /// picture over its name. Made by `menu_tiles::group_tiles` just before a menu is filled; the menus the rest of
    /// the code reads and looks items up in hold the plain items.
    Tiles(Vec<MenuItem>),
}

/// The menu items whose command has no browser version yet (it says 「ブラウザー版ではまだ使えません」, or does nothing): they are shown disabled in the browser (ibisWorks F-002). What the browser does write
/// (PDF, the document's other formats, HTML) is not here. A command that gets a browser version leaves this list, and its function leaves the `exporting-is-not-yet-available-in-the-browser-ve` text.
pub const NOT_IN_THE_BROWSER: &[&str] = &[
    "file.export.png",
    "file.export.gif",
    "file.export.svg",
    "file.export.odp",
    "pptx.export-slide-png",
    "pptx.export-all-slides-png",
    "pptx.export-ppsx",
    "pptx.export-potx",
    "pptx.export-thmx",
    "xlsx.export-csv",
    "xlsx.export-csv-sjis",
    "xlsx.export-tsv",
    "xlsx.export-xls",
    "xlsx.export-ods",
    "xlsx.export-xltx",
    "xlsx.export-without-macros",
];

/// Whether the item `id` is not usable in this build: in the browser build, one of [`NOT_IN_THE_BROWSER`].
pub fn not_in_the_browser(id: &str) -> bool {
    cfg!(target_family = "wasm") && is_listed_not_in_the_browser(id)
}

/// Whether `id` is in [`NOT_IN_THE_BROWSER`] (whatever the build: the tests ask it).
pub fn is_listed_not_in_the_browser(id: &str) -> bool {
    NOT_IN_THE_BROWSER.contains(&id)
}

/// The commands Android's app does not show yet (K0305 A13): each needs pictures drawn without a window, which the app makes on a computer by starting itself with `--export`; Android starts no second
/// program. (The PDF is made in the app there: `app_hooks`' `in_app_pdf`. The Web page would lose its charts and SmartArt without a word.)
pub const NOT_ON_ANDROID: &[&str] = &[
    "file.export.png",
    "file.export.gif",
    "file.print",
    "pptx.export-html",
    "xlsx.export-html",
    "docx.file.export.html",
    "pptx.export-slide-png",
    "pptx.export-all-slides-png",
    // (Their cards would be blank.)
    "pptx.insert.summary-zoom",
    "pptx.insert.slide-zoom",
    "pptx.insert.section-zoom",
    "pptx.zoom.reset-image",
    "docx.print-settings",
    "docx.merge.print",
    "docx.merge.export-pdf",
];

/// The commands of several windows, which a phone or tablet does not show (K0327): the app has the one window that fills the screen there, and its documents are its tabs. (A second window ended in a
/// panic on Android.) The lines of the open documents and the split of one document stay.
pub const NOT_IN_ONE_WINDOW: &[&str] = &[
    "window.list",
    "window.next",
    "window.previous",
    "window.new-window",
    "window.arrange-all",
    "window.cascade",
    "window.tile-side-by-side",
    "window.tile-stacked",
    "window.merge-all-windows",
    "window.move-tab-to-new-window",
    "window.bring-all-front",
    "window.close-all",
    "view.side-by-side",
    "docx.new-window",
    "docx.arrange-all",
    "docx.sync-scrolling",
    "docx.reset-window-position",
    "xlsx.new-window",
    "xlsx.arrange-all",
    "xlsx.sync-scrolling",
    "xlsx.reset-window-position",
    "xlsx.hide-window",
    "xlsx.unhide-window",
];

/// Whether the device the app runs on has no command `id`: [`NOT_IN_ONE_WINDOW`] on a phone or tablet, [`NOT_ON_ANDROID`] on Android.
fn not_on_this_phone(id: &str) -> bool {
    crate::mobile_os::is_mobile_os() && NOT_IN_ONE_WINDOW.contains(&id) || crate::mobile_os::is_android_os() && NOT_ON_ANDROID.contains(&id)
}

/// `entries` without the commands the phone does not have ([`not_on_this_phone`]), submenus too.
// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
pub(crate) fn drop_not_on_this_phone(entries: &mut Vec<MenuEntry>) {
    if !crate::mobile_os::is_mobile_os() {
        return;
    }
    entries.retain_mut(|entry| match entry {
        MenuEntry::Item(item) => !not_on_this_phone(item.id),
        MenuEntry::Submenu(sub) => {
            drop_not_on_this_phone(&mut sub.items);
            !not_on_this_phone(sub.id)
        }
        _ => true,
    });
}

/// A menu item. It is enabled when it has a handler and is not disabled.
#[derive(Clone)]
#[allow(dead_code)]
pub struct MenuItem {
    /// For finding it (`Menus::connect`), such as `"xlsx.insert-row-above"`.
    pub id: &'static str,
    pub icon: Option<&'static str>,
    /// Optional colour swatch drawn at the left of the row (e.g. sheet tab colour in #98).
    pub swatch: Option<ibis_doc_model::Rgb>,
    /// Small previews between the icon column and the words (a theme's six colours, an effect scheme's three samples): `lead_marks.rs`.
    pub lead: Vec<lead_marks::LeadMark>,
    pub label: SharedString,
    /// The shortcut shown, such as `"⌘S"`.
    pub shortcut: Option<&'static str>,
    pub checked: bool,
    pub disabled: bool,
    pub handler: Option<Handler>,
    pub dropdown_content: Option<dropdown::ItemContent>,
    /// A picture of the item for a grid of pictures (`menu_tiles.rs`): given the editor and the picture's width in
    /// pixels, it makes the 4:3 picture. Items that have one are laid out in a grid when a menu is filled.
    pub thumb: Option<Thumb>,
    /// How many tiles a row of the grid has when this item is one of them (`menu_tiles.rs`); 0 is the default, `menu_tiles::COLUMNS`.
    pub tile_columns: usize,
    /// The width of a tile of the grid in pixels; 0 is the default (the chart's size). The shapes use `menu_tiles::SMALL_TILE_WIDTH`.
    pub tile_width: f32,
    /// Computed tile caption and grid geometry attached by `menu_tiles::layout_tile_rows` before sizing/painting (#452).
    pub(crate) tile_layout: Option<crate::menu_tiles::TileCaptionLayout>,
    /// The format's own icon, filled and in the format's colour, at the left of the row (the window list's mark of the
    /// screen: the same icon as the title row's left end): the colour `0xRRGGBB` and the icon's name.
    pub format_mark: Option<(u32, &'static str)>,
    /// A note at the right of the row in the shortcut's place and colour (the window list's 「今のウィンドウ」).
    pub note: Option<SharedString>,
    /// Why the row is grey, or what it needs, at the right of the row in small grey italics (the sidebar list's
    /// 「図を選ぶと使えます」, a drawing menu's 「インクを選ぶと使えます」).
    pub hint: Option<SharedString>,
    /// The line with its access key resolved (`assign_access_keys`, Windows and Linux only): the text to show (a Japanese name gets
    /// `(S)` after it, a window or recent file gets its number) and the letter to underline.
    pub access: Option<crate::access_key::Resolved>,
    /// Another text the menu search finds the row by (the command's own words, when the row shows the menu's wording).
    pub search_alt: Option<SharedString>,
    /// Submenu entries opened from a searchable dropdown row (K0286: 「スタイルメニュー」at top of style list).
    pub submenu: Option<Vec<MenuEntry>>,
}

/// Makes the picture of a [`MenuItem::thumb`] (the editor to read the document from, the width in pixels).
pub(crate) type Thumb = Rc<dyn Fn(&BaseEditor, f32) -> AnyElement>;

impl MenuItem {
    pub fn new(id: &'static str, label: impl Into<SharedString>) -> Self {
        Self { id, icon: None, swatch: None, lead: Vec::new(), label: label.into(), shortcut: None, checked: false, disabled: not_in_the_browser(id), handler: None, dropdown_content: None, thumb: None, tile_columns: 0, tile_width: 0.0, tile_layout: None, format_mark: None, note: None, hint: None, access: None, search_alt: None, submenu: None }
    }

    /// An item labelled in the UI's language by its id (`i18n/*.tsv`).
    pub fn tr(id: &'static str) -> Self {
        Self::new(id, crate::i18n::text(id))
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn format_mark(mut self, color: u32, icon: &'static str) -> Self {
        self.format_mark = Some((color, icon));
        self
    }

    pub(crate) fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub(crate) fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The previews at the left of the words (`lead_marks::accent_chips`, `lead_marks::effect_samples`).
    pub fn lead(mut self, marks: Vec<lead_marks::LeadMark>) -> Self {
        self.lead = marks;
        self
    }

    pub fn swatch_opt(mut self, swatch: Option<ibis_doc_model::Rgb>) -> Self {
        self.swatch = swatch;
        self
    }

    pub fn shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on(mut self, f: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        self.handler = Some(traced(self.id, f));
        self
    }

    /// Draw the item as a picture in a grid (`menu_tiles.rs`).
    pub fn thumb(mut self, f: impl Fn(&BaseEditor, f32) -> AnyElement + 'static) -> Self {
        self.thumb = Some(Rc::new(f));
        self
    }

    /// The picture's row has `columns` tiles instead of the default two (挿入 > 図形 has three).
    pub fn tile_columns(mut self, columns: usize) -> Self {
        self.tile_columns = columns;
        self
    }

    /// The tile's width in pixels (the picture inside is 4:3 and 8 px narrower).
    pub fn tile_width(mut self, width: f32) -> Self {
        self.tile_width = width;
        self
    }

    /// Attach a submenu opened from this row inside a searchable dropdown (K0286).
    pub fn submenu(mut self, items: Vec<MenuEntry>) -> Self {
        self.submenu = Some(items);
        self
    }

    pub fn enabled(&self) -> bool {
        (self.handler.is_some() || self.submenu.is_some()) && !self.disabled
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        MenuEntry::Item(item)
    }
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct Submenu {
    pub id: &'static str,
    pub icon: Option<&'static str>,
    pub label: SharedString,
    pub items: Vec<MenuEntry>,
    /// The label with its access key resolved (see `MenuItem::access`).
    pub access: Option<crate::access_key::Resolved>,
}

impl Submenu {
    pub fn new(id: &'static str, icon: &'static str, label: impl Into<SharedString>, items: Vec<MenuEntry>) -> Self {
        Self { id, icon: Some(icon), label: label.into(), items, access: None }
    }

    /// A submenu labelled in the UI's language by its id.
    pub fn tr(id: &'static str, icon: &'static str, items: Vec<MenuEntry>) -> Self {
        Self::new(id, icon, crate::i18n::text(id), items)
    }
}

impl From<Submenu> for MenuEntry {
    fn from(submenu: Submenu) -> Self {
        MenuEntry::Submenu(submenu)
    }
}

#[allow(dead_code)] // The registration API: used by the formats' code.
fn canonical_menu_id(id: &str) -> &str {
    match id {
        "xlsx.insert-textbox" => "insert.text-box",
        "xlsx.insert-shape" => "insert.shape",
        "xlsx.insert-picture-menu" => "insert.image",
        "xlsx.insert-link" => "insert.link",
        "xlsx.insert-symbol" => "insert.symbol",
        "xlsx.recommended-pivot-tables" => "xlsx.recommended-pivots",
        _ => id,
    }
}

/// The menu bar's menus, as built for the open document.
#[derive(Clone, Default)]
pub struct Menus {
    pub menus: Vec<(MenuId, Vec<MenuEntry>)>,
}

#[allow(dead_code)] // The registration API: used by the formats' code.
impl Menus {
    /// Register a command: an item, or a submenu with its items (K0283). The code does not say where it is shown: a line of the layout
    /// (`crates/ibis-office-shell/menu-layout/<screen>.tsv`) does, and `scripts/lint-menu-layout.py` fails on a command on no line
    /// unless `menu-layout/not-shown.tsv` says why. Commands registered here are kept in one list ([`MenuId::Commands`]), after the shell's.
    pub fn register(&mut self, entry: impl Into<MenuEntry>) {
        self.items_mut(MenuId::Commands).push(entry.into());
    }

    /// Register several commands ([`Menus::register`]).
    pub fn register_all(&mut self, entries: impl IntoIterator<Item = MenuEntry>) {
        self.items_mut(MenuId::Commands).extend(entries);
    }

    /// The submenu with id `id`, wherever it is (a format puts its lines in a submenu the shell made).
    pub fn submenu_mut(&mut self, id: &str) -> Option<&mut Submenu> {
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find<'a>(entries: &'a mut [MenuEntry], id: &str) -> Option<&'a mut Submenu> {
            for entry in entries {
                if let MenuEntry::Submenu(sub) = entry {
                    if sub.id == id {
                        return Some(sub);
                    }
                    if let Some(found) = find(&mut sub.items, id) {
                        return Some(found);
                    }
                }
            }
            None
        }
        self.menus.iter_mut().find_map(|(_, entries)| find(entries, id))
    }

    /// Put `entry` in place of the first entry (an item or a submenu, at any depth) with id `id`. Whether there was one.
    pub fn replace(&mut self, id: &str, entry: impl Into<MenuEntry>) -> bool {
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find<'a>(entries: &'a mut [MenuEntry], id: &str) -> Option<&'a mut MenuEntry> {
            for entry in entries {
                let hit = match entry {
                    MenuEntry::Item(item) => item.id == id,
                    MenuEntry::Submenu(sub) => sub.id == id,
                    _ => false,
                };
                if hit {
                    return Some(entry);
                }
                if let MenuEntry::Submenu(sub) = entry {
                    if let Some(found) = find(&mut sub.items, id) {
                        return Some(found);
                    }
                }
            }
            None
        }
        match self.menus.iter_mut().find_map(|(_, entries)| find(entries, id)) {
            Some(slot) => {
                *slot = entry.into();
                true
            }
            None => false,
        }
    }

    /// Take out the items with id `id` at the top of the lists (the shell's line that a format's own command stands for).
    pub fn remove_items(&mut self, id: &str) {
        for (_, entries) in &mut self.menus {
            entries.retain(|e| !matches!(e, MenuEntry::Item(item) if item.id == id));
        }
    }

    /// Take out the items whose id is one of `ids` at the top of the lists, in the order of the lists (a format gathers them in a submenu).
    pub fn take_items(&mut self, ids: &[&str]) -> Vec<MenuEntry> {
        let mut taken = Vec::new();
        for (_, entries) in &mut self.menus {
            let mut i = 0;
            while i < entries.len() {
                if matches!(&entries[i], MenuEntry::Item(item) if ids.contains(&item.id)) {
                    taken.push(entries.remove(i));
                } else {
                    i += 1;
                }
            }
        }
        taken
    }

    /// Whether there is an entry (an item or a submenu) with id `id`, in any list or submenu.
    pub fn has(&self, id: &str) -> bool {
        self.find_entry(id).is_some()
    }

    /// The lines of the shell's menu `id` (`chrome_defaults.rs` builds the shell's commands by the menus of the old bar). Not public: the
    /// formats register with [`Menus::register`] and do not say a menu (K0283), so that a place in the code cannot differ from the layout's.
    pub(crate) fn items_mut(&mut self, id: MenuId) -> &mut Vec<MenuEntry> {
        if let Some(i) = self.menus.iter().position(|(m, _)| *m == id) {
            return &mut self.menus[i].1;
        }
        self.menus.push((id, Vec::new()));
        &mut self.menus.last_mut().expect("just pushed").1
    }

    /// A copy of the entry (an item or a submenu) with id `id`, in any menu or submenu.
    pub fn find_entry(&self, id: &str) -> Option<MenuEntry> {
        let id = canonical_menu_id(id);
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find(entries: &[MenuEntry], id: &str) -> Option<MenuEntry> {
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if item.id == id => return Some(entry.clone()),
                    MenuEntry::Palette(p) if p.find(id).is_some() => return p.find(id).cloned().map(MenuEntry::Item),
                    MenuEntry::Submenu(sub) => {
                        if sub.id == id {
                            return Some(entry.clone());
                        }
                        if let Some(found) = find(&sub.items, id) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        self.menus.iter().find_map(|(_, entries)| find(entries, id))
    }

    /// The icon of the submenu the entry `id` is in, the nearest one that has an icon: a choice of a submenu (a kind of border, a date's form) has no icon of its own in the menus, and stands in the quick
    /// access toolbar and its list with its submenu's (#205: the lines of the submenus are in the list since the menus' layout has them, K0283).
    pub(crate) fn icon_of_the_submenu_with(&self, id: &str) -> Option<&'static str> {
        let id = canonical_menu_id(id);
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find(entries: &[MenuEntry], id: &str, over: Option<&'static str>) -> Option<Option<&'static str>> {
            entries.iter().find_map(|entry| match entry {
                MenuEntry::Item(item) if item.id == id => Some(over),
                MenuEntry::Palette(p) if p.find(id).is_some() => Some(over),
                MenuEntry::Submenu(sub) if sub.id == id => Some(over),
                MenuEntry::Submenu(sub) => find(&sub.items, id, sub.icon.filter(|i| !i.is_empty()).or_else(|| crate::qat_icons::fallback(&sub.id)).or(over)),
                _ => None,
            })
        }
        self.menus.iter().find_map(|(_, entries)| find(entries, id, None)).flatten()
    }

    /// The item with id `id`, in any menu or submenu.
    pub fn find_mut(&mut self, id: &str) -> Option<&mut MenuItem> {
        let id = canonical_menu_id(id);
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn find<'a>(entries: &'a mut [MenuEntry], id: &str) -> Option<&'a mut MenuItem> {
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if item.id == id => return Some(item),
                    MenuEntry::Palette(p) => {
                        if let Some(found) = p.find_mut(id) {
                            return Some(found);
                        }
                    }
                    MenuEntry::Submenu(sub) => {
                        if let Some(found) = find(&mut sub.items, id) {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        self.menus.iter_mut().find_map(|(_, entries)| find(entries, id))
    }

    /// Put `items` in the submenu with id `id`, wherever it is (nothing if there is none).
    pub fn fill_submenu(&mut self, id: &str, items: Vec<MenuEntry>) {
        if let Some(sub) = self.submenu_mut(id) {
            sub.items = items;
        }
    }

    /// Give the item with id `id` its handler (it becomes enabled).
    /// Whether the item was found.
    pub fn connect(&mut self, id: &str, f: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> bool {
        match self.find_mut(id) {
            Some(item) => {
                item.handler = Some(traced(item.id, f));
                true
            }
            None => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SegmentRounding {
    #[default]
    All,
    Left,
    Middle,
    Right,
}

/// A button of the toolbar.
#[derive(Clone)]
pub struct ToolButton {
    pub id: &'static str,
    pub icon: Option<&'static str>,
    /// A text button (`背景`, `¥`) instead of, or after, the icon.
    pub text: Option<SharedString>,
    pub tooltip: SharedString,
    /// Pressed (a toggle that is on, or the tool in use).
    pub on: bool,
    pub disabled: bool,
    /// A colour bar under the icon (text colour, fill colour).
    pub color: Option<Hsla>,
    /// A menu opened by the button (a ▼ is drawn after the icon).
    pub menu: Option<Vec<MenuEntry>>,
    /// #392 H4: lazy menu builder evaluated only when the dropdown/popover opens (or when materialized by `toolbar_items()`).
    pub(crate) menu_lazy: Option<Rc<dyn Fn(&BaseEditor) -> Vec<MenuEntry>>>,
    /// True when this button's lazy menu renders a `ColorPaletteDropdown` grid.
    pub(crate) is_palette: bool,
    /// True when this lazy menu button uses `#241` split-button remembered-choice behavior.
    pub(crate) remember_choice: bool,
    pub handler: Option<Handler>,
    /// A split button (as Office's): what the left half does at once (the last used choice), the ▼ on the
    /// right having the menu.
    pub quick: Option<Handler>,
    /// Not drawn in the toolbar (its menu is for the Format menu, `commands.rs`, only).
    pub hidden: bool,
    pub segment: SegmentRounding,
    /// When true, the dropdown menu has a search TextField at the top that filters items by name (#98, #103).
    pub searchable: bool,
    /// When true, this searchable dropdown represents a single-selection list (one checked item highlighted in light blue).
    pub single_select: bool,
}

impl ToolButton {
    pub fn new(id: &'static str, icon: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self { id, icon: Some(icon), text: None, tooltip: tooltip.into(), on: false, disabled: false, color: None, menu: None, menu_lazy: None, is_palette: false, remember_choice: false, handler: None, quick: None, hidden: false, segment: SegmentRounding::All, searchable: false, single_select: false }
    }

    /// A text button.
    pub fn text(id: &'static str, text: impl Into<SharedString>, tooltip: impl Into<SharedString>) -> Self {
        Self { id, icon: None, text: Some(text.into()), tooltip: tooltip.into(), on: false, disabled: false, color: None, menu: None, menu_lazy: None, is_palette: false, remember_choice: false, handler: None, quick: None, hidden: false, segment: SegmentRounding::All, searchable: false, single_select: false }
    }

    /// A drop-down button that has only a ▼ arrow (no separate icon).
    pub(crate) fn dropdown(id: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self { id, icon: None, text: None, tooltip: tooltip.into(), on: false, disabled: false, color: None, menu: None, menu_lazy: None, is_palette: false, remember_choice: false, handler: None, quick: None, hidden: false, segment: SegmentRounding::All, searchable: false, single_select: false }
    }

    /// Add a search box at the top of this button's dropdown menu (#98, #103).
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// Mark this searchable dropdown as a single-selection list (selected item gets checkmark + light blue background).
    pub fn single_select(mut self) -> Self {
        self.single_select = true;
        self
    }

    pub(crate) fn segment(mut self, segment: SegmentRounding) -> Self {
        self.segment = segment;
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Wrap palette swatches so picking a color updates `editor.last_colors[id]`.
    fn wrap_palette_entries(id: &'static str, items: &mut [MenuEntry]) -> Option<Rc<dyn Fn(&mut BaseEditor, Option<ibis_doc_model::Rgb>, &mut Window, &mut Context<BaseEditor>)>> {
        let mut pick = None;
        for entry in items {
            if let MenuEntry::Palette(p) = entry {
                p.button = Some(id);
                pick = p.pick.clone();
                // Picking a square (here or by the scenarios) is the button's last colour from then on.
                for swatch in p.theme.iter_mut().flatten().chain(p.standard.iter_mut()) {
                    let (rgb, inner) = (swatch.rgb, swatch.item.handler.clone());
                    swatch.item.handler = inner.map(|inner| -> Handler {
                        Rc::new(move |e, w, cx| {
                            e.last_colors.insert(id, rgb);
                            inner(e, w, cx)
                        })
                    });
                }
            }
        }
        pick
    }

    /// A button of a palette (`color_palette.rs`): its left half sets the colour last picked from it in this window
    /// (else `default`) and shows it as the bar under the icon; the ▼ opens the palette. `id` names the button's
    /// last colour.
    pub fn palette(mut self, editor: &BaseEditor, id: &'static str, default: u32, mut items: Vec<MenuEntry>) -> Self {
        let last = editor.last_colors.get(id).copied().unwrap_or(ibis_doc_model::Rgb(default));
        let pick = Self::wrap_palette_entries(id, &mut items);
        self.color = Some(crate::palette::doc(last.0).into());
        self.quick = pick.map(|pick| -> Handler { Rc::new(move |e, w, cx| pick(e, Some(last), w, cx)) });
        self.menu = Some(items);
        self.is_palette = true;
        self
    }

    /// #392 H4: lazy counterpart of [`Self::palette`]: sets the color bar and left-half quick action from
    /// `editor.last_colors` without constructing the palette `MenuEntry` tree until the ▼ popover opens.
    pub fn palette_lazy(
        mut self,
        editor: &BaseEditor,
        id: &'static str,
        default: u32,
        pick: impl Fn(&mut BaseEditor, Option<ibis_doc_model::Rgb>, &mut Window, &mut Context<BaseEditor>) + 'static,
        items: impl Fn(&BaseEditor) -> Vec<MenuEntry> + 'static,
    ) -> Self {
        let last = editor.last_colors.get(id).copied().unwrap_or(ibis_doc_model::Rgb(default));
        self.color = Some(crate::palette::doc(last.0).into());
        self.quick = Some(Rc::new(move |e, w, cx| pick(e, Some(last), w, cx)));
        self.menu_lazy = Some(Rc::new(move |e| {
            let mut entries = items(e);
            Self::wrap_palette_entries(id, &mut entries);
            entries
        }));
        self.is_palette = true;
        self
    }

    /// #392 H4: attach a lazy menu builder evaluated only when the dropdown opens (or when `toolbar_items()` materializes it).
    pub fn lazy_menu(mut self, f: impl Fn(&BaseEditor) -> Vec<MenuEntry> + 'static) -> Self {
        self.menu_lazy = Some(Rc::new(f));
        self
    }

    /// Opt a lazy menu button into `#241` split-button remembered-choice behavior without eagerly building its menu.
    pub fn remember_choice(mut self) -> Self {
        self.remember_choice = true;
        self
    }

    /// Whether this button opens a dropdown menu (eager or lazy).
    pub(crate) fn has_menu(&self) -> bool {
        self.menu.is_some() || self.menu_lazy.is_some()
    }

    /// A split button of the kind that remembers the choice (Office's borders, bullets, numbering, underline, shading):
    /// the left half does at once what was last chosen from the menu in this window (else the first item `default`
    /// accepts), the ▼ opens the menu. Only the items `record` accepts are remembered; with `follow_icon` the button
    /// shows the icon of that item. Call it after `menu`.
    pub fn last_used(mut self, editor: &BaseEditor, id: &'static str, record: fn(&MenuItem) -> bool, default: fn(&MenuItem) -> bool, follow_icon: bool) -> Self {
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn leaves(entries: &[MenuEntry], record: fn(&MenuItem) -> bool, out: &mut Vec<MenuItem>) {
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if record(item) && item.enabled() => out.push(item.clone()),
                    MenuEntry::Submenu(sub) => leaves(&sub.items, record, out),
                    _ => {}
                }
            }
        }
        let Some(menu) = self.menu.as_mut() else { return self };
        wrap_remembered_choice_entries(menu, id, record);
        let mut all = Vec::new();
        leaves(menu, record, &mut all);
        let last = editor.last_choices.get(id);
        let chosen = last.and_then(|k| all.iter().find(|i| &remembered_choice_key(i) == k)).or_else(|| all.iter().find(|i| default(i))).cloned();
        if let Some(item) = chosen {
            if follow_icon {
                self.icon = item.icon.or(self.icon);
            }
            self.quick = item.handler;
        }
        self
    }

    /// The left half of a split button with its own action.
    pub fn quick(mut self, f: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        self.quick = Some(Rc::new(f));
        self
    }

    /// The left half of a split button that is also a switch: while it is `on`, it does `off`; else the last choice
    /// (or `off` itself, when nothing was chosen yet, the switch being what the button did before the menu).
    pub fn quick_off(mut self, on: bool, off: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        let inner = self.quick.take();
        self.quick = Some(Rc::new(move |e, w, cx| match &inner {
            Some(inner) if !on => inner(e, w, cx),
            _ => off(e, w, cx),
        }));
        self
    }

    /// Not drawn in the toolbar.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// A button whose ▼ menu is a plain list of commands, not a value to choose, a search, a palette or the fonts (those keep their own lists): it is a split button with the
    /// left half doing the last choice.
    pub(crate) fn wants_remembered_choice(&self) -> bool {
        let Some(menu) = &self.menu else { return false };
        !self.hidden
            && self.quick.is_none()
            && !self.searchable
            && !self.single_select
            // The ▼ that ends a set of aligned buttons (left, centre, right, ▼) is that set's menu, not a button of its own.
            && self.segment == SegmentRounding::All
            && !menu.is_empty()
            && self.id != "menu-search"
            && self.id != "toggle-menus"
            && !menu.iter().any(|e| matches!(e, MenuEntry::Palette(_)))
            && !flatten_menu_entries(menu).iter().any(|i| dropdown::is_font_item_id(i.id) || i.checked)
    }

    /// What the left half does: the last choice of a split button.
    pub fn left_action(&self) -> Option<&Handler> {
        self.has_menu().then_some(self.quick.as_ref()).flatten()
    }

    pub fn menu(mut self, items: Vec<MenuEntry>) -> Self {
        self.menu = Some(items);
        self
    }

    pub fn click(mut self, f: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        self.handler = Some(Rc::new(f));
        self
    }

    pub(crate) fn enabled(&self) -> bool {
        !self.disabled && (self.searchable || self.handler.is_some() || self.menu.as_ref().is_some_and(|m| !m.is_empty()) || self.menu_lazy.is_some())
    }

    /// The width it takes in the toolbar, in pixels (for folding into ︙).
    fn width(&self) -> f32 {
        let text = self.text.as_ref().map_or(0.0, |t| text_width(t, 14.0) + 12.0);
        // (the button grows with the finger's target: K0113 D)
        let icon = if self.icon.is_some() { 26.0 + (button_height() - BUTTON_HEIGHT) } else { 0.0 };
        let caret = if self.has_menu() && self.id != "menu-search" { 14.0 + (toolbar_caret_width() - TOOLBAR_CARET_WIDTH) } else { 0.0 };
        // A split button is the icon's button and the ▼'s side by side.
        let split = if self.left_action().is_some() || (self.menu_lazy.is_some() && self.remember_choice && !self.hidden) { 4.0 } else { 0.0 };
        (icon + text + caret + split).max(button_height())
    }
}

impl From<ToolButton> for ToolItem {
    fn from(button: ToolButton) -> Self {
        ToolItem::Button(button)
    }
}

/// A part of the toolbar.
#[derive(Clone)]
pub enum ToolItem {
    Button(ToolButton),
    Separator,
    /// A drop-down box with its value shown (フォント, スタイル).
    Select { id: &'static str, value: SharedString, width: f32, tooltip: SharedString, menu: Vec<MenuEntry>, disabled: bool },
    /// #392 H4: lazy drop-down box whose entries are built only when opened (or materialized by `toolbar_items()`).
    LazySelect { id: &'static str, value: SharedString, width: f32, tooltip: SharedString, menu: Rc<dyn Fn(&BaseEditor) -> Vec<MenuEntry>>, disabled: bool },
    /// − [size] + : the font size (`disabled`: shown greyed with its value, as Word's in a 原稿用紙, #326).
    FontSize { value: Option<SharedString>, smaller: Option<Handler>, larger: Option<Handler>, disabled: bool },
}

impl ToolItem {
    pub(crate) fn width(&self) -> f32 {
        match self {
            ToolItem::Button(b) => b.width(),
            ToolItem::Separator => 9.0,
            ToolItem::Select { width, .. } | ToolItem::LazySelect { width, .. } => *width,
            // The stepper's parts as `number_stepper.rs` draws them: −, the 48 px box, ▾ and ＋, and 4 px of their gaps (120 with a mouse; the
            // buttons grow with a finger's target, #459: they ran past a narrow desktop window with the setting touch).
            ToolItem::FontSize { .. } => 2.0 * ibis_office_base::touch_mode::control_size(26.) + 48.0 + toolbar_caret_width() + 4.0,
        }
    }
}

/// A tab of the sidebar's top (a format's panels that stand side by side):
/// its label, the title of the panel it shows (to tell which is selected)
/// and what pressing it does.
pub struct SidebarTab {
    pub label: &'static str,
    pub panel_title: &'static str,
    pub open: Handler,
}

/// The right pane's state for its buttons (the title row's, 表示 > サイドバー), found by `render_sidebar`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RightPane {
    /// The toggle can show something: the format has a pane on request, or a panel is open.
    pub available: bool,
    /// The pane is on screen.
    pub shown: bool,
}

/// The sidebar's content.
pub struct SidebarPanel {
    pub title: SharedString,
    pub body: AnyElement,
}

// The opt-in gallery renders each real panel independently, without stale panel precedence.
#[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
pub type CapturedPanel = (fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> Option<SidebarPanel>, &'static str, super::dialog::DialogMode);
#[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
ibis_tls::thread_local! {
    pub static FORCED_SIDEBAR: std::cell::Cell<Option<CapturedPanel>> = const { std::cell::Cell::new(None) };
    pub static LAST_SIDEBAR_TITLE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The keys of the dialogs drawn in the last frame that had a dialog over another, the deepest parent first, the child last (K0134: a chain of three is drawn whole).
    pub static DRAWN_DIALOG_CHAIN: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

ibis_tls::thread_local! {
    static PANEL_MODE: std::cell::Cell<super::dialog::DialogMode> = const { std::cell::Cell::new(super::dialog::DialogMode::Sidebar) };
    static PANEL_KEY: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The dialog attribute `backdrop` (see `SidebarPanel::backdrop`); read once by `render_dialog`.
    static PANEL_BACKDROP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The dialog attribute `esc_closes` (see `SidebarPanel::esc_closes`; default ON); read once by `render_dialog`.
    static PANEL_ESC_CLOSES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// The pane attribute `fill` (see `SidebarPanel::fill`); read once when the right pane is built.
    static PANEL_FILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SIDEBAR_FOOTER: std::cell::RefCell<Option<ActionBar>> = const { std::cell::RefCell::new(None) };
    /// The panel header area (see `SidebarPanel::header`); taken once by the host that shows the panel.
    static PANEL_HEADER: std::cell::RefCell<Option<AnyElement>> = const { std::cell::RefCell::new(None) };
    /// The pinned part (see `SidebarPanel::pinned`); taken once by the host that shows the panel.
    static PANEL_PINNED: std::cell::RefCell<Option<AnyElement>> = const { std::cell::RefCell::new(None) };
    /// The title row's own buttons (see `SidebarPanel::title_actions`); taken once by the host that shows the panel.
    static PANEL_TITLE_ACTIONS: std::cell::RefCell<Vec<AnyElement>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The title row buttons set by the panel being built (`SidebarPanel::title_actions`); reading them empties the slot.
pub(crate) fn take_panel_title_actions() -> Vec<AnyElement> { PANEL_TITLE_ACTIONS.with(|h| std::mem::take(&mut *h.borrow_mut())) }

/// The pinned part set by the panel being built (`SidebarPanel::pinned`), if any; reading it empties it.
pub(crate) fn take_panel_pinned() -> Option<AnyElement> { PANEL_PINNED.with(|h| h.borrow_mut().take()) }

/// The panel header area set by the panel being built (`SidebarPanel::header`), if any; reading it empties it.
pub(crate) fn take_panel_header() -> Option<AnyElement> { PANEL_HEADER.with(|h| h.borrow_mut().take()) }
/// The footer, header, and title-bar actions a panel set while it was made (they are taken from the thread's slots when the dialog is drawn, so a panel made before another one holds them).
pub struct HeldChrome {
    footer: Option<ActionBar>,
    header: Option<AnyElement>,
    title_actions: Vec<AnyElement>,
}

impl HeldChrome {
    /// Takes the footer, header, and title-bar actions of the panel made last.
    pub fn take() -> Self {
        Self { footer: take_sidebar_footer(), header: take_panel_header(), title_actions: take_panel_title_actions() }
    }
}

/// Puts a header back for the host that shows the panel it belongs to.
pub(crate) fn set_panel_header(header: Option<AnyElement>) { PANEL_HEADER.with(|h| *h.borrow_mut() = header); }

/// Puts title-bar action buttons back for the host that shows the panel they belong to (K0247/K0251 R12).
pub(crate) fn set_panel_title_actions(parts: Vec<AnyElement>) { PANEL_TITLE_ACTIONS.with(|h| *h.borrow_mut() = parts); }

/// Whether the panel being turned into a dialog asked for the backdrop; reading it resets it.
pub(crate) fn take_panel_backdrop() -> bool { PANEL_BACKDROP.with(|b| b.replace(false)) }

/// The dialog a scenario forces (`FORCED_SIDEBAR`) is closed: it goes, as the state of a real dialog does (`discard_current_dialog`). Whether `key` was it.
#[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
pub(crate) fn discard_forced_dialog(key: &str) -> bool {
    FORCED_SIDEBAR.with(|slot| {
        let forced = slot.get().is_some_and(|(_, name, mode)| name == key && mode != super::dialog::DialogMode::Sidebar);
        if forced {
            slot.set(None);
        }
        forced
    })
}

/// Whether the panel being turned into a dialog lets Escape close it (default ON); reading it resets it.
pub(crate) fn take_panel_esc_closes() -> bool { PANEL_ESC_CLOSES.with(|b| b.replace(true)) }

/// The key of the dialog panel the sidebar chain made this frame (`modal_named` / `modeless_named`); None for a panel without one.
pub fn current_panel_key() -> Option<&'static str> {
    PANEL_KEY.with(|key| key.get())
}

impl SidebarPanel {
    /// The dialog attribute `esc_closes` (default ON): whether Escape closes this modal dialog, as Cancel does. Turn it OFF
    /// only for a dialog that must not be left by Escape (say, one that cannot be cancelled, a process in progress), and
    /// say why where it is turned off. Escape is not offered to the dialog while an input method is composing, a drag is
    /// being cancelled, or a menu / dropdown list is open (they take it). Has no effect on modeless / sidebar.
    #[allow(dead_code)]
    pub(crate) fn esc_closes(self, on: bool) -> Self {
        PANEL_ESC_CLOSES.with(|b| b.set(on)); self
    }
    /// A pane whose content is one table (`DataTable::virtualized`): the pane does not scroll as a whole, the body
    /// takes the pane's height and the table scrolls its value rows under a fixed heading row.
    pub fn fill(self) -> Self {
        PANEL_FILL.with(|f| f.set(true)); self
    }
    /// The panel header area: a fixed strip ([`panel::PANEL_HEADER_HEIGHT`] high) at the top of the panel, under the
    /// title and OUTSIDE the scrolling body, in a right pane and in a dialog alike. Its content is made by the common
    /// part ([`SidebarPanel::header_tabs`]); a panel does not draw its own header.
    /// Buttons in the panel's title row (right end, left of the close button, in the given order), in a right pane and in a
    /// dialog alike. A panel does not draw its own title row: it gives the parts here (K0207, the AI panel's new session).
    pub fn title_actions(self, parts: Vec<AnyElement>) -> Self {
        PANEL_TITLE_ACTIONS.with(|h| *h.borrow_mut() = parts); self
    }
    pub(crate) fn header(self, header: AnyElement) -> Self {
        PANEL_HEADER.with(|h| *h.borrow_mut() = Some(header)); self
    }
    /// A part pinned to the bottom of the right pane, outside the scrolling body (above the footer): what must stay in
    /// sight while the body scrolls (the comments' field for an answer). Right panes only; a dialog does not show it.
    pub(crate) fn pinned(self, part: AnyElement) -> Self {
        PANEL_PINNED.with(|h| *h.borrow_mut() = Some(part)); self
    }
    /// A tab control in the panel header area (書式 / 罫線 / 保護…). `selected` and the body to show belong to the
    /// panel's own state: `change` stores the new index, and the next build of the panel shows that tab's body.
    pub fn header_tabs(
        self,
        id: &'static str,
        labels: impl IntoIterator<Item = SharedString>,
        selected: usize,
        change: impl Fn(&mut BaseEditor, usize, &mut Context<BaseEditor>) + 'static,
        cx: &Context<BaseEditor>,
    ) -> Self {
        let tabs = tab_control(labels, selected, id, change, cx);
        self.header(tabs.into_any_element())
    }
    pub fn submit_type(self,submit:super::dialog::SubmitType)->Self {super::dialog::form::OPTIONS.with(|o|o.set(super::dialog::form::Options{submit,..o.get()}));self}
    pub fn auto_focus(self,auto_focus:bool)->Self {super::dialog::form::OPTIONS.with(|o|o.set(super::dialog::form::Options{auto_focus,..o.get()}));self}

    pub fn modal_named(self, key: &'static str) -> Self {
        PANEL_KEY.with(|current| current.set(Some(key)));
        self.modal()
    }
    pub fn modeless_named(self, key: &'static str) -> Self {
        PANEL_KEY.with(|current| current.set(Some(key)));
        self.modeless()
    }
    /// Dim the window behind a modal dialog. Default OFF; ON only for a very important question such as the
    /// save confirmation (docs/rule/implimentationRule.md, the dialog section). Has no effect on modeless / sidebar.
    #[allow(dead_code)] // The documented attribute of a dialog (the rule says when to turn it on); no dialog asks for it yet.
    pub(crate) fn backdrop(self, on: bool) -> Self {
        PANEL_BACKDROP.with(|b| b.set(on)); self
    }
    pub(crate) fn modal(self) -> Self {
        PANEL_MODE.with(|mode| mode.set(super::dialog::DialogMode::Modal)); self
    }
    pub(crate) fn modeless(self) -> Self {
        PANEL_MODE.with(|mode| mode.set(super::dialog::DialogMode::Modeless)); self
    }

    /// Construct a `SidebarPanel` with a sticky bottom footer rendered below the scrollable body (#151).
    pub fn with_footer(title: impl Into<SharedString>, body: AnyElement, footer: ActionBar) -> Self {
        SIDEBAR_FOOTER.with(|cell| *cell.borrow_mut() = Some(footer));
        Self {
            title: title.into(),
            body,
        }
    }
}

/// East Asian wide / full-width / emoji characters counted as 1.0 em when no `Window` text system is available.
fn is_wide_char(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFF
    )
}

/// Approximate width of `text` at `size` px when no `Window` text system is available (#448):
/// East Asian wide characters are 1.0 em; proportional scripts (ASCII, extended Latin, Cyrillic, Greek,
/// Arabic, Hebrew, Thai, Devanagari, etc.) are 0.62 em so Cyrillic/Polish labels are not inflated 2x.
pub(crate) fn text_width(text: &str, size: f32) -> f32 {
    text.chars().map(|c| if is_wide_char(c) { size } else { size * 0.62 }).sum()
}

/// Measure `text` at `size` px using the window's active UI font (`dropdown_list::label_width`),
/// falling back to [`text_width`] when no `Window` is available (unit tests).
pub(crate) fn measure_menu_text(window: Option<&Window>, text: &str, size: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    match window {
        Some(w) => dropdown_list::label_width(w, text, size),
        None => text_width(text, size),
    }
}

// ----- Drawing -------------------------------------------------------------

/// Make the theme's primary button the app's one colour ([`PRIMARY_BUTTON_BG`]).
pub(crate) fn apply_primary_button_colors(theme: &mut gpui_kit::component::Theme) {
    let (normal, hover, active, text): (Hsla, Hsla, Hsla, Hsla) = (rgb(PRIMARY_BUTTON_BG).into(), rgb(PRIMARY_BUTTON_HOVER_BG).into(), rgb(PRIMARY_BUTTON_ACTIVE_BG).into(), rgb(0xffffff).into());
    // The colours, and the tokens the buttons read (made from the colours when the theme was chosen).
    theme.primary = normal;
    theme.primary_hover = hover;
    theme.primary_active = active;
    theme.primary_foreground = text;
    theme.button_primary = normal;
    theme.button_primary_hover = hover;
    theme.button_primary_active = active;
    theme.button_primary_foreground = text;
    theme.tokens.primary = normal.into();
    theme.tokens.primary_hover = hover.into();
    theme.tokens.primary_active = active.into();
    theme.tokens.primary_foreground = text.into();
    theme.tokens.button_primary = normal.into();
    theme.tokens.button_primary_hover = hover.into();
    theme.tokens.button_primary_active = active.into();
    theme.tokens.button_primary_foreground = text.into();
}

/// The icon of a menu row: the menu draws it at its own small size, so it is scaled up about its centre.
fn menu_icon(name: &'static str) -> Icon {
    Icon::new(Material(name)).transform(gpui::Transformation::scale(gpui::size(MENU_ICON_SCALE, MENU_ICON_SCALE)))
}

/// The title row's pill that closes the mode the screen is in (「マスター表示を閉じる」「書式編集を閉じる」 of a presentation,
/// 「デザイン モードを閉じる」 of a workbook): a red frame, a red ✕ at the left and the label in black. One part for the three
/// screens' modes; `id` is the element's id and `label` the string's id.
pub fn close_mode_button(id: &'static str, label: &'static str, editor: &WeakEntity<BaseEditor>, close: &Handler) -> AnyElement {
    const CLOSE_RED: u32 = 0xd93025;
    let button = h_flex()
        .id(id)
        .h(px(ibis_office_base::touch_mode::control_height(30.)))
        .px(px(12.))
        .gap(px(6.))
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(rgb(CLOSE_RED))
        .bg(crate::palette::white())
        .text_size(px(13.))
        .text_color(rgb(TEXT))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|s| s.bg(crate::palette::shade(0.0, 0.04)))
        .child(icon("close", 18.0, rgb(CLOSE_RED).into()))
        .child(crate::i18n::text(label))
        .on_click(listener(editor, close));
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let button = super::scenario::button_probe::observe_control(button, id.into());
    button.into_any_element()
}

/// A handler as a click listener: it reaches the editor through a weak
/// handle, so it works in popups too.
/// The one place a command of the toolbar or of a menu is run by a press (a button, a menu row, a list row, a tile, a colour): the
/// scenarios count the presses that arrive here (and can leave the command undone, for the buttons whose commands open a dialog or
/// the system's), so a button that is drawn where a press cannot reach it, or reaches another way, is found.
/// A handler of `f`, registered under `id` (K0283: in the scenarios, while `button_probe::trace_only` is on, it says what it is, the id and the
/// type of `f`, which names the crate, the module and the function where the closure was written, and does not run).
// (Both names are `&'static str`: the menus are built every frame, and nothing is allocated for the trace until a press.)
pub fn traced<F: Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static>(id: &'static str, f: F) -> Handler {
    #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
    {
        let closure = std::any::type_name::<F>();
        Rc::new(move |this, window, cx| {
            if super::scenario::button_probe::tracing() {
                super::scenario::button_probe::trace(&format!("{id} {closure}"));
                return;
            }
            f(this, window, cx)
        })
    }
    #[cfg(not(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows))))]
    {
        let _ = id;
        Rc::new(f)
    }
}

pub(crate) fn dispatch(handler: &Handler, this: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
    if super::scenario::button_probe::dispatched() {
        return;
    }
    // K0283: a handler that was not made by `traced` runs as it is; that it was reached is still written down.
    #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
    if super::scenario::button_probe::tracing() {
        let before = super::scenario::button_probe::traced_len();
        handler(this, window, cx);
        if super::scenario::button_probe::traced_len() == before {
            super::scenario::button_probe::trace("untraced (it ran)");
        }
        return;
    }
    handler(this, window, cx)
}

pub fn listener(editor: &WeakEntity<BaseEditor>, handler: &Handler) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (editor, handler) = (editor.clone(), handler.clone());
    move |event, window, cx| {
        editor.update(cx, |this, cx| {
            // PopupMenu invokes commands with a default event, including keyboard confirmation.
            // Only actual pointer positions outside the modal dialog itself can be checked against the title row.
            if this.dialog_is_modal()
                && event.position() != point(px(0.), px(0.))
                && event.position().y < px(36.)
                && !this.dialog.lifted.or(this.dialog.bounds).is_some_and(|b| b.contains(&event.position()))
            {
                return;
            }
            this.ruler_settings_open = false;
            dispatch(&handler, this, window, cx)
        }).ok();
    }
}

/// Resolve the display label for `item`: UI keys go through `i18n::text`, installed font names
/// go through `i18n::font_label`, and document-specific / user-defined names are returned as-is.
/// Whether the line's label is a document's own name (a sheet, a layout, a style, a file, a font) and not the UI's words.
fn is_document_name_item(item: &MenuItem) -> bool {
    NAMES_AS_THEY_ARE.contains(&item.id) || item.id.starts_with("font.section.") || item.id.starts_with("menu-search.") || item.id.starts_with("window.open.")
        || item.id.starts_with("tab.narrow.switch")
        || item.id.starts_with("docx.style.doc.") || item.id.starts_with("docx.style.char.") || item.id.starts_with("docx.track.reviewers.author:")
        || (item.id.starts_with("docx.cross-reference.") && item.id != "docx.cross-reference.dialog" && item.id != "docx.cross-reference.none")
        || (item.id.starts_with("docx.date.") && item.id != "docx.date.update")
        || dropdown::is_font_item_id(item.id)
}

const NAMES_AS_THEY_ARE: [&str; 12] = [
    "file.recent.item",
    "xlsx.unhide-sheet",
    "merge.import.sheet",
    "xlsx.validation-item",
    "xlsx.sheet-list.item",
    "pptx.new-slide.layout",
    "pptx.layout.apply",
    "pptx.clip.bookmark-jump",
    "pptx.clip.caption-item",
    "docx.style.update",
    "xlsx.function",
    "tab.move-to-window",
];

/// Give the lines of one menu level their access keys (Windows and Linux; nothing where `supported()` is false), for what `fill_menu`
/// is about to show. A level that holds a colour palette, pictures or a font list is left alone. The words of the UI take the letter
/// the tables name (`access.<id>`) or an automatic one; the recent files and the open windows are numbered 1 to 9; other document
/// names (sheets, styles, results of a search) have none. Separators and the like are skipped.
pub fn assign_access_keys(entries: &mut [MenuEntry]) {
    use crate::access_key::{resolve_level, Line, LineKind};
    if !crate::access_key::supported() { return; }
    let lines: Vec<(usize, String, &'static str, LineKind)> = entries
        .iter()
        .enumerate()
        .filter_map(|(ix, e)| match e {
            MenuEntry::Item(item) => {
                let kind = if item.id == "file.recent.item" || item.id.starts_with("window.open.") {
                    LineKind::Numbered
                } else if is_document_name_item(item) || item.dropdown_content.is_some() {
                    LineKind::None
                } else {
                    LineKind::Named
                };
                Some((ix, menu_item_base_label(item).to_string(), item.id, kind))
            }
            MenuEntry::Submenu(sub) => match sub.access.as_ref().and_then(|a| a.key) {
                Some(key) => Some((ix, String::new(), sub.id, LineKind::Fixed(key))),
                None => Some((ix, crate::i18n::text(&sub.label).to_string(), sub.id, LineKind::Named)),
            },
            _ => None,
        })
        .collect();
    if entries.iter().any(|e| matches!(e, MenuEntry::Palette(_) | MenuEntry::Tiles(_))) { return; }
    let level: Vec<Line> = lines.iter().map(|(_, label, id, kind)| Line { id, label, kind: *kind }).collect();
    let resolved = resolve_level(&level, true);
    for ((ix, _, _, kind), r) in lines.iter().zip(resolved) {
        if matches!(kind, LineKind::Fixed(_)) { continue; }
        match &mut entries[*ix] {
            MenuEntry::Item(item) => item.access = r,
            MenuEntry::Submenu(sub) => sub.access = r,
            _ => {}
        }
    }
}

/// A label with the access letter underlined (`underline` is its byte range in `label`; it is dropped when the label was cut short).
fn access_label(label: &SharedString, underline: Option<std::ops::Range<usize>>) -> AnyElement {
    match underline.filter(|r| r.end <= label.len() && label.is_char_boundary(r.start) && label.is_char_boundary(r.end)) {
        Some(range) => crate::access_key::label_element(&crate::access_key::Resolved { text: label.to_string(), underline: Some(range), key: None }),
        None => label.clone().into_any_element(),
    }
}

/// The label of a line as the menu shows it (the access key's form of it where the line has one).
pub fn menu_item_display_label(item: &MenuItem) -> SharedString {
    match &item.access {
        Some(access) => access.text.clone().into(),
        None => menu_item_base_label(item),
    }
}

/// The label of a line without an access key's addition: the UI's words, or a document's own name as it is.
pub(crate) fn menu_item_base_label(item: &MenuItem) -> SharedString {
    if dropdown::is_font_item_id(item.id) {
        crate::i18n::font_label(&item.label)
    } else if is_document_name_item(item) {
        item.label.clone()
    } else if crate::i18n::is_font_name(&item.label) {
        crate::i18n::font_label(&item.label)
    } else {
        crate::i18n::text(&item.label)
    }
}

/// Format a shortcut string for `is_macos` (`true`: keep macOS symbols `⌘⇧⌥⌃`; `false`: convert to `Ctrl+`, `Alt+`, `Shift+`, `Backspace`, `Enter`, etc.).
pub(crate) fn format_shortcut_for_target(shortcut: &str, is_macos: bool) -> String {
    if is_macos {
        return shortcut.to_string();
    }
    // A shortcut is keys only, so a key's mark with no modifier before it (⌫ of 削除, ↩ of 次へ) is a word too; `localize_keys` leaves
    // such a mark alone, since in a sentence of the tables it may be a picture (↩️反転).
    let mut out = String::new();
    for ch in crate::i18n::localize_keys(shortcut, false).chars() {
        match ch {
            '⌫' => out.push_str("Backspace"),
            '⌦' => out.push_str("Del"),
            '↩' => out.push_str("Enter"),
            '⎋' => out.push_str("Esc"),
            '⇥' => out.push_str("Tab"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn format_shortcut_for_platform(shortcut: &str) -> String {
    format_shortcut_for_target(shortcut, cfg!(target_os = "macos"))
}

ibis_tls::thread_local! {
    static SHORTCUT_DISPLAY_CTX: std::cell::Cell<(bool, f32)> = const { std::cell::Cell::new((false, 0.0)) };
}

/// Update the thread-local hardware-keyboard and viewport-width state read by [`shown_shortcut`] (#435 D4).
pub(crate) fn set_shortcut_display_context(hardware_keyboard: bool, viewport_width: f32) {
    SHORTCUT_DISPLAY_CTX.with(|c| c.set((hardware_keyboard, viewport_width)));
}

/// Replace the thread-local shortcut-display context and return the previous `(hardware_keyboard, viewport_width)`.
pub(crate) fn swap_shortcut_display_context(hardware_keyboard: bool, viewport_width: f32) -> (bool, f32) {
    SHORTCUT_DISPLAY_CTX.with(|c| c.replace((hardware_keyboard, viewport_width)))
}

/// Pure decision for whether and how a menu line's shortcut is shown (K0076, #435 D4):
/// - Desktop and Web (`!is_mobile_os`): always shown (`⌘C` on macOS, `Ctrl+C` elsewhere).
/// - Android (`is_android`): shown in non-macOS notation (`Ctrl+C`, etc.) only when a physical keyboard is
///   connected and the viewport is wide (`>= NARROW_LAYOUT_WIDTH`, i.e., `>= 720.0`).
/// - iOS (`is_mobile_os && !is_android`): never shown (`None`, K0076).
pub(crate) fn shown_shortcut_for(
    shortcut: &str,
    is_mobile_os: bool,
    is_android: bool,
    hardware_keyboard: bool,
    viewport_width: f32,
    is_macos: bool,
) -> Option<String> {
    if is_mobile_os {
        if is_android
            && hardware_keyboard
            && viewport_width.is_finite()
            && viewport_width >= crate::narrow_layout::NARROW_LAYOUT_WIDTH
        {
            Some(format_shortcut_for_target(shortcut, false))
        } else {
            None
        }
    } else {
        Some(format_shortcut_for_target(shortcut, is_macos))
    }
}

/// The shortcut of a menu line as the line shows it: `None` where no shortcut is shown (K0076: iOS and phone/soft-keyboard Android show
/// none; #435 D4: Android with a physical keyboard connected and wide viewport `>= 720px` shows `Ctrl+C` etc.; the key itself still works,
/// since the keys are found in the menus' `shortcut`s, `BaseEditor::run_menu_shortcut`). Every place that draws or measures a menu line's
/// shortcut goes through this (`tests/shell/k0076_mobile_menu.rs` checks the source).
pub fn shown_shortcut(shortcut: &str) -> Option<String> {
    let (synced_hw, viewport_width) = SHORTCUT_DISPLAY_CTX.with(std::cell::Cell::get);
    #[cfg(target_os = "android")]
    let hardware_keyboard = crate::keyboard_toolbar::os_keyboard().kind == crate::keyboard_toolbar::KeyboardKind::Hardware;
    #[cfg(not(target_os = "android"))]
    let hardware_keyboard = synced_hw;
    #[cfg(target_os = "android")]
    let _ = synced_hw;
    shown_shortcut_for(
        shortcut,
        crate::mobile_os::is_mobile_os(),
        crate::mobile_os::is_android_os(),
        hardware_keyboard,
        viewport_width,
        cfg!(target_os = "macos"),
    )
}

/// The navigation buttons of the find panel (the document, spreadsheet and presentation screens share them): 前へ, 次へ and (spreadsheet) 全て.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindNav {
    Previous,
    Next,
    All,
}

impl FindNav {
    /// The button's words.
    pub(crate) fn label(self) -> SharedString {
        crate::i18n::text(match self {
            FindNav::Previous => "_shell.previous",
            FindNav::Next => "_shell.next",
            FindNav::All => "_xlsx.all",
        })
    }

    /// The key that does the same as the button on every screen: ⌘G / ⇧⌘G on a Mac (also with the panel closed), Enter / Shift+Enter in the
    /// panel's field elsewhere. 全て has no key.
    fn shortcut(self) -> Option<String> {
        let mac = cfg!(target_os = "macos");
        let key = match (self, mac) {
            (FindNav::Next, true) => "⌘G",
            (FindNav::Previous, true) => "⇧⌘G",
            (FindNav::Next, false) => "↩",
            (FindNav::Previous, false) => "⇧↩",
            (FindNav::All, _) => return None,
        };
        Some(format_shortcut_for_platform(key))
    }

    /// The tooltip, in the toolbar's form 「名前（キー）」 (a button with no key has its name only).
    pub fn tooltip(self) -> SharedString {
        let name = crate::i18n::text(match self {
            FindNav::Previous => "shell.find.previous-tip",
            FindNav::Next => "shell.find.next-tip",
            FindNav::All => "shell.find.all-tip",
        });
        match self.shortcut() {
            Some(key) => crate::i18n::format("shell.find.with-key", &[("name", &name), ("key", &key)]).into(),
            None => name,
        }
    }
}

/// A find panel's 前へ / 次へ / 全て button with its words and its tooltip (the shortcut). The click is the panel's.
pub fn find_nav_button(id: impl Into<ElementId>, nav: FindNav) -> Button {
    action_button(id).small().label(nav.label()).tooltip(nav.tooltip())
}

pub(crate) fn menu_item_row(item: &MenuItem, editor: &WeakEntity<BaseEditor>) -> PopupMenuItem {menu_item_row_for_width(item,editor,MENU_ITEM_MAX_WIDTH,None)}
fn menu_item_row_for_width(item:&MenuItem,editor:&WeakEntity<BaseEditor>,width:f32,window:Option<&Window>)->PopupMenuItem {
                // Icon (or ✓) in the menu's icon column, the label, the shortcut.
                // The code's words in the UI's language; a document's names (sheets,
                // layouts, styles, fonts, files) as they are.
                let is_font_item = dropdown::is_font_item_id(item.id);
                let is_font_section = item.id.starts_with("font.section.");

                if is_font_section {
                    let label = item.label.clone();
                    return PopupMenuItem::element(move |_, cx| {
                        div()
                            .w_full()
                            .px(px(6.))
                            .py(px(3.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(cx.theme().muted_foreground)
                            .child(label.clone())
                    })
                    .disabled(true);
                }

                let full_label=menu_item_display_label(item);
                let shortcut_width=item.shortcut.and_then(shown_shortcut).map_or(0.,|key|measure_menu_text(window,&key,14.)+24.);
                let note_width=item.note.as_ref().map_or(0.,|n|measure_menu_text(window,n,14.)+24.)+item.hint.as_ref().map_or(0.,|n|measure_menu_text(window,n,12.)+24.);
                let label=fit_menu_label_in(window,&full_label,(width-72.-shortcut_width-note_width-if item.swatch.is_some()||item.format_mark.is_some(){24.}else{0.}-if item.lead.is_empty(){0.}else{lead_marks::width(&item.lead)+6.}).max(0.));
                let label_underline = item.access.as_ref().and_then(|a| a.underline.clone()).filter(|_| label == full_label);
                let (shortcut, enabled, swatch) = (item.shortcut, item.enabled(), item.swatch);
                let (format_mark, note, hint) = (item.format_mark, item.note.clone(), item.hint.clone());
                let lead = item.lead.clone();
                let valid_icon = item.icon.filter(|i| !i.is_empty() && !item.checked && crate::icons::icon_svg_bytes(i).is_some());
                let raw_font_name = item.label.to_string();
                let display_label = label.clone();
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let (probe_id, probe_checked) = (item.id, item.checked);

                let preview=item.dropdown_content.clone();
                let tooltip_label=item.label.clone();
                let mut row = PopupMenuItem::element(move |_, cx| {
                    let fg: Hsla = if enabled { rgb(TEXT).into() } else { disabled_color() };
                    let content = if let Some(dropdown::ItemContent::Palette(colors))=&preview {
                        div().id("menu-palette-preview").child(dropdown::color_palette_item(colors)).tooltip({let label=tooltip_label.clone();move|w,cx|gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(w,cx)}).into_any_element()
                    } else if is_font_item {
                        div().pl(px(14.)).child(dropdown::font_item(&raw_font_name,display_label.clone(),fg)).into_any_element()
                    } else {
                        h_flex()
                            .items_center()
                            .gap(px(6.))
                            .when_some(swatch, |d, c| {
                                d.child(div().w(px(10.)).h(px(10.)).rounded(px(2.)).bg(crate::palette::doc(crate::cmyk::shown(c).0)).border_1().border_color(crate::palette::shade(0.0, 0.2)))
                            })
                            .when(!lead.is_empty(), |d| d.child(lead_marks::element(&lead)))
                            .when_some(format_mark, |d, (color, name)| {
                                d.child(div().w(px(18.)).h(px(18.)).flex_none().flex().items_center().justify_center().child(Icon::new(Material::fill(name)).size(px(18.)).text_color(rgb(color))))
                            })
                            .child(div().flex_1().min_w_0().truncate().text_color(fg).child(access_label(&display_label, label_underline.clone()))).into_any_element()
                    };

                    // A line of the menu is as tall as the fork's `PopupMenu` makes it (`item_row`: 36 with fingers), so that the part that is pressed (and measured) is the whole line.
                    let row = h_flex()
                        .w_full()
                        .h(px(super::menu_bar::item_row()))
                        .gap(px(16.))
                        .items_center()
                        .child(div().flex_1().min_w_0().overflow_hidden().child(content))
                        .when_some(shortcut.and_then(shown_shortcut), |d, key| d.child(div().text_color(if enabled { cx.theme().muted_foreground } else { disabled_color() }).child(key)))
                        .when_some(note.clone(), |d, note| d.child(div().text_color(if enabled { cx.theme().muted_foreground } else { disabled_color() }).child(note)))
                        .when_some(hint.clone(), |d, hint| d.child(div().text_size(px(12.)).italic().text_color(cx.theme().muted_foreground).child(hint)));
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    let row = {
                        let id = SharedString::from(format!("menu-item-{probe_id}"));
                        if !enabled {
                            super::scenario::button_probe::record_disabled(&id.clone().into());
                        }
                        if probe_checked {
                            super::scenario::button_probe::record_checked(&id.clone().into());
                        }
                        super::scenario::button_probe::observe_control(row.id(id.clone()), id.into())
                    };
                    row
                })
                .checked(item.checked)
                .disabled(!enabled);
                if let Some(name) = valid_icon {
                    row = row.icon(menu_icon(name));
                }
                if enabled && let Some(handler) = &item.handler {
                    row = row.on_click(listener(editor, handler));
                }
    row
}

/// `entries` without the submenus that have nothing to show (no items, or
/// only separators), and without the separators that would be left at the
/// start, at the end or twice in a row. Applied to every submenu too.
// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
pub(crate) fn prune_entries(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match entry {
            MenuEntry::Submenu(mut sub) => {
                sub.items = prune_entries(std::mem::take(&mut sub.items));
                if !sub.items.is_empty() {
                    out.push(MenuEntry::Submenu(sub));
                }
            }
            MenuEntry::Separator => {
                if !matches!(out.last(), None | Some(MenuEntry::Separator)) {
                    out.push(MenuEntry::Separator);
                }
            }
            other => out.push(other),
        }
    }
    while matches!(out.last(), Some(MenuEntry::Separator)) {
        out.pop();
    }
    out
}

/// Floating-point tolerance in [`fit_menu_label_with`] so a label that determined the menu width is never truncated by 1-ulp rounding (#448).
const FIT_LABEL_EPSILON: f32 = 0.05;
/// Small horizontal headroom reserved in [`menu_width_for_entries_with`] for glyph overhang / subpixel rounding (#448).
const MENU_LABEL_HEADROOM: f32 = 4.0;

/// Truncate `label` with `…` only when its measured width exceeds `width + FIT_LABEL_EPSILON`.
pub(crate) fn fit_menu_label_with(label: &str, width: f32, measure: &impl Fn(&str, f32) -> f32) -> SharedString {
    if measure(label, 14.) <= width + FIT_LABEL_EPSILON {
        return label.to_owned().into();
    }
    let ellipsis = "…";
    if measure(ellipsis, 14.) > width + FIT_LABEL_EPSILON {
        return "".into();
    }
    let boundaries = label.char_indices().map(|(i, _)| i).chain(std::iter::once(label.len())).collect::<Vec<_>>();
    let (mut low, mut high) = (0, boundaries.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        let candidate = format!("{}{}", &label[..boundaries[mid]], ellipsis);
        if measure(&candidate, 14.) <= width + FIT_LABEL_EPSILON {
            low = mid;
        } else {
            high = mid;
        }
    }
    format!("{}{}", &label[..boundaries[low]], ellipsis).into()
}

fn fit_menu_label_in(window: Option<&Window>, label: &str, width: f32) -> SharedString {
    fit_menu_label_with(label, width, &|s, sz| measure_menu_text(window, s, sz))
}

pub(crate) const MENU_ITEM_MAX_WIDTH: f32 = 600.;

/// Compute the fixed width required to display all `entries` without changing width while scrolling (#108, #448),
/// measuring text with `measure`.
pub(crate) fn menu_width_for_entries_with(entries: &[MenuEntry], measure: &impl Fn(&str, f32) -> f32) -> f32 {
    let palette_only = !entries.is_empty() && entries.iter().all(|e| matches!(e, MenuEntry::Item(item) if matches!(item.dropdown_content, Some(dropdown::ItemContent::Palette(_)))));
    let mut max_w: f32 = if palette_only { 0. } else { 280. };
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                if let Some(dropdown::ItemContent::Palette(colors)) = &item.dropdown_content {
                    max_w = max_w.max(colors.len() as f32 * 16. + colors.len().saturating_sub(1) as f32 * 3. + 48.);
                    continue;
                }
                let label = menu_item_display_label(item);
                let shortcut_w = item.shortcut.and_then(shown_shortcut).map_or(0.0, |s| measure(&s, 14.0) + 24.0);
                let swatch_w = if item.swatch.is_some() || item.format_mark.is_some() { 24.0 } else { 0.0 };
                let note_w = item.note.as_ref().map_or(0.0, |n| measure(n, 14.0) + 24.0) + item.hint.as_ref().map_or(0.0, |n| measure(n, 12.0) + 24.0);
                let lead_w = if item.lead.is_empty() { 0.0 } else { lead_marks::width(&item.lead) + 6.0 };
                let w = (48.0 + swatch_w + lead_w + measure(&label, 14.0) + MENU_LABEL_HEADROOM + shortcut_w + note_w + 24.0).ceil();
                max_w = max_w.max(w);
            }
            MenuEntry::Submenu(sub) => {
                let label = sub.access.as_ref().map_or_else(|| crate::i18n::text(&sub.label), |a| a.text.clone().into());
                let w = (48.0 + measure(&label, 14.0) + MENU_LABEL_HEADROOM + 36.0).ceil();
                max_w = max_w.max(w);
            }
            MenuEntry::Tiles(items) => max_w = max_w.max(crate::menu_tiles::row_width_of(items)),
            _ => {}
        }
    }
    max_w.min(MENU_ITEM_MAX_WIDTH)
}

/// Compute menu width using the window's active UI font (`dropdown_list::label_width`, #448).
pub fn menu_width_for_entries_in(window: &Window, entries: &[MenuEntry]) -> f32 {
    menu_width_for_entries_with(entries, &|s, sz| measure_menu_text(Some(window), s, sz))
}

/// Compute the fixed width required to display all `entries` without a `Window` (uses proportional script estimate).
pub fn menu_width_for_entries(entries: &[MenuEntry]) -> f32 {
    menu_width_for_entries_with(entries, &|s, sz| measure_menu_text(None, s, sz))
}

/// Add `entries` directly into `menu` without re-pruning or applying `PopupMenu`'s internal scroll cap (#105).
pub(crate) fn fill_menu_entries(mut menu: PopupMenu, entries: &[MenuEntry], width: f32, editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    for entry in entries {
        menu = match entry {
            MenuEntry::Separator => menu.separator(),
            MenuEntry::Submenu(sub) => {
                let (items, editor) = (sub.items.clone(), editor.clone());
                let icon = sub.icon.filter(|i| !i.is_empty() && crate::icons::icon_svg_bytes(i).is_some()).map(menu_icon);
                let full = sub.access.as_ref().map_or_else(|| crate::i18n::text(&sub.label), |a| a.text.clone().into());
                let caption = fit_menu_label_in(Some(window), &full, (width - 84.).max(0.));
                let access = sub.access.as_ref().and_then(|a| a.key.map(|k| (k, a.underline.clone().filter(|_| caption == full))));
                let menu = menu.submenu_with_icon(icon, caption, window, cx, move |m, window, cx| fill_menu(m, &items, &editor, window, cx));
                match access { Some((key, underline)) => menu.access_key(key, underline), None => menu }
            }
            MenuEntry::Palette(palette) => crate::color_palette::fill_palette(menu, palette, editor, cx),
            MenuEntry::Tiles(items) => menu.item(crate::menu_tiles::tile_row(items, editor)),
            MenuEntry::Item(item) => {
                let menu = menu.item(menu_item_row_for_width(item, editor, width, Some(window)));
                match item.access.as_ref().and_then(|a| a.key) { Some(key) => menu.access_key(key, None), None => menu }
            }
        };
    }
    menu
}

/// `entries` into `menu`.
pub fn fill_menu(menu: PopupMenu, entries: &[MenuEntry], editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    fill_menu_with_width(menu, entries, None, editor, window, cx)
}

/// `entries` into `menu`, optionally capping the menu width to `max_width` (for submenus beside a dropdown in narrow windows, K0286).
pub(crate) fn fill_menu_with_width(menu: PopupMenu, entries: &[MenuEntry], max_width: Option<f32>, editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let mut entries = entries.to_vec();
    drop_not_on_this_phone(&mut entries);
    let mut entries = crate::menu_tiles::group_tiles(prune_entries(entries));
    let max_popup_width = crate::menu_bar::fitted_menu_width(MENU_ITEM_MAX_WIDTH, f32::from(window.viewport_size().width));
    crate::menu_tiles::layout_tile_rows(&mut entries, Some(window), max_popup_width);
    assign_access_keys(&mut entries);
    let mut width = menu_width_for_entries_in(window, &entries);
    if let Some(cap) = max_width {
        width = width.min(cap);
    }
    crate::menu_bar::fill_scrollable_popup_menu(menu, entries, width, editor, window, cx)
}


/// Row overflow actions: hover visibility and compact borderless styling live here.
/// The start history explicitly uses this light-grey overflow affordance.
pub(crate) fn hover_row_actions(index: usize, entries: Vec<MenuEntry>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    let id=ElementId::Name(format!("row-actions-{index}").into());
    let button=Button::new(id.clone()).ghost().small()
        .icon(Icon::new(Material("more_vert")).transform(Transformation::rotate(Radians(std::f32::consts::FRAC_PI_2)))).w(px(30.)).h(px(ibis_office_base::touch_mode::control_height(26.))).rounded(px(5.))
        .bg(rgb(0xf0f0f0)).tooltip(crate::i18n::text("shell.row.actions"));
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let button=super::scenario::button_probe::observe(button,id);
    div().id(("row-actions-wrap",index))
        .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
        .on_click(|_,_,cx|cx.stop_propagation())
        .child(Dropdown::with_button("row-actions",button,entries,false,index,editor).reveal_on_hover("row-actions")).into_any_element()
}

/// One logo renderer for the start panel and all editing menu bars.
pub(crate) fn brand_logo(id:&'static str,height:f32,full_width:bool)->Stateful<Div>{
    let root=div().id(id).relative().flex_none();
    let root=if full_width{root.w_full().aspect_ratio(LOGO_ASPECT)}else{root.w(px(height*LOGO_ASPECT)).h(px(height))};
    let root=root.child(img(app_logo_for_height(height)).absolute().inset_0().size_full().object_fit(ObjectFit::Contain)); // body-picture-ok: the application logo of the title bar, not a picture of a document
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let root=super::scenario::button_probe::observe_control(root,id.into());
    root
}

/// The ibisOffice logo (the mark and the name, logo/ibisOffice_logo.svg) as
/// the start view's title row shows it: its height in pixels, and its width
/// over its height. The SVG's own size is this size (99.25×22): GPUI draws
/// an SVG picture at twice its own size and scales that to the element, and
/// scaled down from its 600×133 it came out jagged.
pub(crate) const LOGO_HEIGHT: f32 = 22.0;
pub const LOGO_ASPECT: f32 = 600.0 / 133.0;

pub(crate) fn app_logo() -> std::sync::Arc<Image> { app_logo_for_height(LOGO_HEIGHT) }
/// Size the SVG raster source to its use, so a large start logo stays sharp.
pub(crate) fn app_logo_for_height(height:f32)->std::sync::Arc<Image>{
    // image-cache-ok: the logo of the application at a few sizes, not a picture of a document.
    static CACHE:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<(u32,bool),std::sync::Arc<Image>>>>=std::sync::OnceLock::new();
    let height=height.ceil().max(1.)as u32;let dark=crate::palette::is_dark();
    let mut cache=CACHE.get_or_init(Default::default).lock().unwrap();
    cache.entry((height,dark)).or_insert_with(||{
        let mut svg=include_str!("../logo/ibisOffice_logo.svg").replacen("width=\"99.25\" height=\"22\"",&format!("width=\"{}\" height=\"{height}\"",height as f32*LOGO_ASPECT),1);
        if dark {svg=svg.replace("rgb(0,40,76)","rgb(232,238,246)").replace("rgb(0,40,77)","rgb(232,238,246)");}
        std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg,svg.into_bytes()))
    }).clone()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) fn office_app_logo(app: &'static crate::format::OfficeApp) -> std::sync::Arc<Image> {
    // One image per external application (`setting_key`) for the life of the application, made when first shown (K0293).
    static LOGOS: std::sync::Mutex<Vec<(&'static str, std::sync::Arc<Image>)>> = std::sync::Mutex::new(Vec::new());
    let mut logos = LOGOS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, logo)) = logos.iter().find(|(k, _)| *k == app.setting_key) {
        return logo.clone();
    }
    let logo = std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, app.logo_svg.to_vec()));
    logos.push((app.setting_key, logo.clone()));
    logo
}

pub fn icon(name: &'static str, size: f32, color: Hsla) -> Icon {
    Icon::new(Material(name)).size(px(size)).text_color(color)
}

/// Returns true if this platform requires client-drawn window control buttons
/// (Minimize, Maximize/Restore, Close).
pub(crate) fn should_render_window_controls(window: &Window) -> bool {
    #[cfg(feature = "scenarios")]
    if SCENARIO_CLIENT_WINDOW_CONTROLS.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    if crate::mobile_os::is_mobile_os() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        false
    }
    #[cfg(target_os = "windows")]
    {
        let _ = window;
        true
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        matches!(window.window_decorations(), Decorations::Client { .. })
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux", target_os = "freebsd")))]
    {
        let _ = window;
        false
    }
}

// Scenarios exercise the actual client-drawn controls on platforms whose
// native title bar would otherwise hide them. Restore even if a scenario panics.
#[cfg(feature = "scenarios")]
static SCENARIO_CLIENT_WINDOW_CONTROLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "scenarios")]
pub struct ScenarioClientWindowControls(bool);

#[cfg(feature = "scenarios")]
impl Drop for ScenarioClientWindowControls {
    fn drop(&mut self) {
        SCENARIO_CLIENT_WINDOW_CONTROLS.store(self.0, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(feature = "scenarios")]
pub fn scenario_client_window_controls() -> ScenarioClientWindowControls {
    ScenarioClientWindowControls(SCENARIO_CLIENT_WINDOW_CONTROLS.swap(true, std::sync::atomic::Ordering::Relaxed))
}

/// Pointer travel threshold (logical pixels) before an empty titlebar press escalates into
/// `window.start_window_move()` (K0214 Q20). Delaying the move past a tiny threshold keeps
/// double-clicks (`click_count == 2`) from being swallowed by X11 WM `_NET_WM_MOVERESIZE` grabs
/// on Linux CSD and prevents accidental drags during macOS double-clicks.
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos", test))]
const TITLE_DRAG_THRESHOLD_PX: f32 = 4.0;

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleDragOutcome {
    None,
    DoubleClick,
    StartMove,
}

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos", test))]
struct TitleDragTracker<K> {
    anchors: std::collections::HashMap<K, Point<Pixels>>,
}

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos", test))]
impl<K> Default for TitleDragTracker<K> {
    fn default() -> Self {
        Self { anchors: std::collections::HashMap::new() }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos", test))]
impl<K: Eq + std::hash::Hash> TitleDragTracker<K> {
    fn on_down(&mut self, window_id: K, position: Point<Pixels>, click_count: usize) -> TitleDragOutcome {
        if click_count == 2 {
            self.anchors.remove(&window_id);
            TitleDragOutcome::DoubleClick
        } else {
            self.anchors.insert(window_id, position);
            TitleDragOutcome::None
        }
    }

    fn on_move(&mut self, window_id: K, position: Point<Pixels>, left_pressed: bool) -> TitleDragOutcome {
        if !left_pressed {
            self.anchors.remove(&window_id);
            return TitleDragOutcome::None;
        }
        let Some(&origin) = self.anchors.get(&window_id) else {
            return TitleDragOutcome::None;
        };
        let dx = f32::from(position.x) - f32::from(origin.x);
        let dy = f32::from(position.y) - f32::from(origin.y);
        if dx * dx + dy * dy >= TITLE_DRAG_THRESHOLD_PX * TITLE_DRAG_THRESHOLD_PX {
            self.anchors.remove(&window_id);
            TitleDragOutcome::StartMove
        } else {
            TitleDragOutcome::None
        }
    }

    fn clear(&mut self, window_id: K) {
        self.anchors.remove(&window_id);
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
ibis_tls::thread_local! {
    static TITLE_DRAG_TRACKER: std::cell::RefCell<TitleDragTracker<gpui_kit::WindowId>> = std::cell::RefCell::new(TitleDragTracker::default());
}

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
fn attach_deferred_title_drag(div: Div, on_double_click: fn(&mut Window)) -> Div {
    div.on_mouse_down(MouseButton::Left, move |e, window, _| {
        let wid = window.window_handle().window_id();
        let outcome = TITLE_DRAG_TRACKER.with(|t| t.borrow_mut().on_down(wid, e.position, e.click_count));
        if outcome == TitleDragOutcome::DoubleClick {
            on_double_click(window);
        }
    })
    .on_mouse_move(|e, window, _| {
        let wid = window.window_handle().window_id();
        let outcome = TITLE_DRAG_TRACKER.with(|t| {
            t.borrow_mut()
                .on_move(wid, e.position, e.pressed_button == Some(MouseButton::Left))
        });
        if outcome == TitleDragOutcome::StartMove {
            window.start_window_move();
        }
    })
    .on_mouse_up(MouseButton::Left, |_, window, _| {
        let wid = window.window_handle().window_id();
        TITLE_DRAG_TRACKER.with(|t| t.borrow_mut().clear(wid));
    })
    .on_mouse_up_out(MouseButton::Left, |_, window, _| {
        let wid = window.window_handle().window_id();
        TITLE_DRAG_TRACKER.with(|t| t.borrow_mut().clear(wid));
    })
    .on_mouse_down_out(|_, window, _| {
        let wid = window.window_handle().window_id();
        TITLE_DRAG_TRACKER.with(|t| t.borrow_mut().clear(wid));
    })
}

/// Configures a div as a window titlebar drag area.
/// On Windows, registers it as a native caption drag area.
/// On Linux (CSD) and macOS (with `app_owns_titlebar_drag: true`), delays `start_window_move()`
/// until the pointer moves past `TITLE_DRAG_THRESHOLD_PX` so double-clicking empty titlebar space
/// toggles zoom/maximize reliably while tab dragging stays isolated from window dragging.
pub(crate) fn apply_title_drag(div: Div, window: &Window) -> Div {
    #[cfg(target_os = "windows")]
    {
        let _ = window;
        div.window_control_area(WindowControlArea::Drag)
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        if matches!(window.window_decorations(), Decorations::Client { .. }) {
            attach_deferred_title_drag(div, |w| w.zoom_window()).on_mouse_down(MouseButton::Right, |e, window, _| {
                window.show_window_menu(e.position);
            })
        } else {
            div
        }
    }
    #[cfg(target_os = "macos")]
    {
        // The title row is drawn by the app (`app_owns_titlebar_drag: true`): double-clicking empty
        // space performs the system titlebar action (zoom by default), and dragging past the threshold
        // starts a native window move without interfering with in-titlebar tab drag reordering.
        let _ = window;
        attach_deferred_title_drag(div, |w| w.titlebar_double_click())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "freebsd", target_os = "macos")))]
    {
        let _ = window;
        div
    }
}

/// The app's icon at the left end of the title row (Windows): a click shows
/// the window's system menu below it, as the icon of a native title bar does.
#[cfg(target_os = "windows")]
fn system_menu_icon() -> AnyElement {
    static ICON: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    let image = ICON.get_or_init(|| std::sync::Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../logo/png/ico/ibisOffice_icon_win_48px_transparent.png").to_vec()))).clone();
    div()
        .id("system-menu")
        .w(px(28.))
        .h(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .hover(|s| s.bg(crate::palette::shade(0.0, 0.08)))
        .child(img(image).w(px(20.)).h(px(20.))) // body-picture-ok: an icon of the window chrome, not a picture of a document
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            // Below the icon, in the window's client pixels.
            let scale = window.scale_factor();
            let (x, y) = ((TITLE_ROW_PADDING_LEFT * scale) as i32, (36.0 * scale) as i32);
            // Out of this handler: TrackPopupMenu runs a message loop until the
            // menu closes, and the tasks it runs would find the app still
            // borrowed by this event ("RefCell already borrowed", GitHub issue #74).
            cx.spawn(async move |_| show_system_menu(x, y)).detach();
            cx.stop_propagation();
        })
        .into_any_element()
}

/// Shows the active window's system menu (元のサイズに戻す・移動・サイズ変更・
/// 最小化・最大化・閉じる) at `x`, `y` of its client area, and carries out
/// the command chosen. GPUI's Windows platform has no `show_window_menu`.
#[cfg(target_os = "windows")]
fn show_system_menu(x: i32, y: i32) {
    use std::ffi::c_void;
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    const MF_BYCOMMAND: u32 = 0x0000;
    const MF_ENABLED: u32 = 0x0000;
    const MF_GRAYED: u32 = 0x0001;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_SIZE: u32 = 0xF000;
    const SC_MOVE: u32 = 0xF010;
    const SC_MAXIMIZE: u32 = 0xF030;
    const SC_RESTORE: u32 = 0xF120;
    const SC_CLOSE: u32 = 0xF060;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut c_void;
        fn GetSystemMenu(hwnd: *mut c_void, revert: i32) -> *mut c_void;
        fn IsZoomed(hwnd: *mut c_void) -> i32;
        fn EnableMenuItem(menu: *mut c_void, id: u32, enable: u32) -> i32;
        fn SetMenuDefaultItem(menu: *mut c_void, item: u32, by_position: u32) -> i32;
        fn ClientToScreen(hwnd: *mut c_void, point: *mut Point) -> i32;
        fn TrackPopupMenu(menu: *mut c_void, flags: u32, x: i32, y: i32, reserved: i32, hwnd: *mut c_void, rect: *const c_void) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    }
    // SAFETY: the calls take the window and menu handles Windows gave here,
    // and `point` is a POINT that ClientToScreen writes.
    unsafe {
        let hwnd = GetActiveWindow();
        if hwnd.is_null() {
            return;
        }
        let menu = GetSystemMenu(hwnd, 0);
        if menu.is_null() {
            return;
        }
        // DefWindowProc sets these when it shows the menu itself; here, by hand.
        let zoomed = IsZoomed(hwnd) != 0;
        let state = |enabled: bool| MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };
        EnableMenuItem(menu, SC_RESTORE, state(zoomed));
        EnableMenuItem(menu, SC_MOVE, state(!zoomed));
        EnableMenuItem(menu, SC_SIZE, state(!zoomed));
        EnableMenuItem(menu, SC_MAXIMIZE, state(!zoomed));
        SetMenuDefaultItem(menu, SC_CLOSE, 0);
        let mut point = Point { x, y };
        ClientToScreen(hwnd, &mut point);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, 0, hwnd, std::ptr::null());
        if command != 0 {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
        }
    }
}

/// Renders the Minimize, Maximize/Restore, and Close buttons on platforms requiring CSD.
pub(crate) fn render_window_controls(window: &Window, editor: &WeakEntity<BaseEditor>) -> Option<AnyElement> {
    if !should_render_window_controls(window) {
        return None;
    }

    let is_maximized = window.is_maximized();

    // Minimize button (―)
    let min_btn = div()
        .id("window-control-minimize")
        .role(gpui_kit::Role::Button)
        .aria_label(crate::i18n::text("_shell.minimize"))
        .accessibility_id("window-control-minimize")
        .w(px(46.))
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(crate::palette::shade(0.0, 0.08)))
        .active(|s| s.bg(crate::palette::button_active_color()))
        .child(Icon::new(Material("remove")).size(px(18.)))
        .on_click(|_, window, _| {
            window.minimize_window();
        })
        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text("_shell.minimize")).build(window, cx));

    #[cfg(target_os = "windows")]
    let min_btn = min_btn.window_control_area(WindowControlArea::Min);
    // The scenarios read where it is (#459: inside a narrow window).
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let min_btn = super::scenario::button_probe::observe_control(min_btn, "window-control-minimize".into());

    // Maximize / Restore button (□ / ❐)
    let max_icon = if is_maximized { "filter_none" } else { "crop_square" };
    let max_tip = if is_maximized { "_shell.restore" } else { "_shell.maximize" };
    let max_btn = div()
        .id("window-control-maximize")
        .role(gpui_kit::Role::Button)
        .aria_label(crate::i18n::text(max_tip))
        .accessibility_id("window-control-maximize")
        .w(px(46.))
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(crate::palette::shade(0.0, 0.08)))
        .active(|s| s.bg(crate::palette::button_active_color()))
        .child(Icon::new(Material(max_icon)).size(px(16.)))
        .on_click(|_, window, _| {
            window.zoom_window();
        })
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text(max_tip)).build(window, cx));

    #[cfg(target_os = "windows")]
    let max_btn = max_btn.window_control_area(WindowControlArea::Max);
    // The scenarios read where it is (#459: inside a narrow window).
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let max_btn = super::scenario::button_probe::observe_control(max_btn, "window-control-maximize".into());

    // Close button (✕, red on hover)
    let editor = editor.clone();
    let close_btn = div()
        .id("window-control-close")
        .role(gpui_kit::Role::Button)
        .aria_label(crate::i18n::text("_shell.close"))
        .accessibility_id("window-control-close")
        .w(px(46.))
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(rgb(ICON))
        .hover(|s| s.bg(crate::palette::close_button_hover()).text_color(crate::palette::white()))
        // Pressed: the pressed layer of every button, over the red.
        .active(|s| s.bg(crate::palette::over(crate::palette::close_button_hover(), crate::palette::button_active_color())).text_color(crate::palette::white()))
        .child(Icon::new(Material("close")).size(px(18.)))
        .on_click(move |_, window, cx| {
            // Removing a window directly bypasses the platform close callback.
            // Use the same save guard as its native close button and Alt+F4.
            let _ = editor.update(cx, |editor, cx| {
                if editor.window_should_close(window, cx) {
                    crate::app::close_editor_window(editor.has_document, editor.last_visible_window_state, window, cx);
                }
            });
        })
        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text("_shell.close")).build(window, cx));

    #[cfg(target_os = "windows")]
    let close_btn = close_btn.window_control_area(WindowControlArea::Close);
    // The scenarios read where it is (#459: inside a narrow window).
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let close_btn = super::scenario::button_probe::observe_control(close_btn, "window-control-close".into());

    Some(
        h_flex()
            .flex_none()
            .items_center()
            .gap(px(0.))
            .child(min_btn)
            .child(max_btn)
            .child(close_btn)
            .into_any_element(),
    )
}

impl BaseEditor {
    /// The menus for the open document: the shell's, then the format's additions.
    pub fn menus(&self) -> Menus {
        let mut menus = self.menus_unpruned();
        for (_, entries) in &mut menus.menus {
            *entries = prune_entries(std::mem::take(entries));
        }
        menus
    }

    /// The menus as the shell and the format built them, before the empty
    /// submenus are left out (for the scenario that lists them).
    pub fn menus_unpruned(&self) -> Menus {
        let mut menus = crate::chrome_defaults::menus(self);
        with_format!(self, menus(self, &mut menus));
        crate::commands::fill_home_commands(&mut menus, || {
            // The buttons as the formats make them (not as the user's order of them): the commands are the same either way.
            let mut tools = self.toolbar_items_default();
            tools.extend(self.materialize_lazy_toolbar_items(crate::format::with_format!(self, menu_buttons(self))));
            tools
        });
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn wrap(entries: &mut [MenuEntry]) {
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) => {
                        if let Some(handler) = item.handler.take() {
                            let ruler = item.id == "docx.ruler";
                            item.handler = Some(Rc::new(move |this, window, cx| {
                                if !ruler { this.ruler_settings_open = false; }
                                handler(this, window, cx);
                            }));
                        }
                    }
                    MenuEntry::Submenu(submenu) => wrap(&mut submenu.items),
                    _ => {}
                }
            }
        }
        for (_, entries) in &mut menus.menus {
            wrap(entries);
            drop_not_on_this_phone(entries);
        }
        if self.dialog_is_modal() {
            // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
            fn disable(entries: &mut [MenuEntry]) {
                for entry in entries {
                    match entry {
                        MenuEntry::Item(item) => item.disabled = true,
                        MenuEntry::Submenu(submenu) => disable(&mut submenu.items),
                        _ => {}
                    }
                }
            }
            for (_, entries) in &mut menus.menus { disable(entries); }
        }
        menus
    }

    /// Materialize any `#392 H4` lazy menus on `items` for callers that inspect `menu` directly (`commands.rs`, scenarios, keyboard toolbar).
    fn materialize_lazy_toolbar_items(&self, items: Vec<ToolItem>) -> Vec<ToolItem> {
        items
            .into_iter()
            .map(|item| match item {
                ToolItem::Button(mut b) => {
                    if let Some(lazy) = b.menu_lazy.take() {
                        b.menu = Some(lazy(self));
                        if b.remember_choice && b.wants_remembered_choice() {
                            let id = b.id;
                            b = b.last_used(self, id, |i| i.handler.is_some(), |_| false, false);
                        }
                    }
                    ToolItem::Button(b)
                }
                ToolItem::LazySelect { id, value, width, tooltip, menu, disabled } => {
                    ToolItem::Select { id, value, width, tooltip, menu: menu(self), disabled }
                }
                other => other,
            })
            .collect()
    }

    /// Toolbar items for `render_toolbar` without forcing lazy menus until a button/dropdown is clicked (#392 H4).
    fn toolbar_items_for_render(&self) -> Vec<ToolItem> {
        let items = self.toolbar_items_default_raw();
        let scene = with_format!(self, toolbar_scene(self));
        crate::toolbar_layout::record(self.format_info().extension, scene, &items);
        if scene.is_empty() {
            return items;
        }
        let Some(layout) = crate::toolbar_layout::saved(self.format_info().extension, scene) else { return items };
        // A submenu put in the toolbar opens as the menu bar shows it (K0283); only then is the bar made too (this is drawn every frame).
        let menus = layout.iter().any(|k| k.contains(':')).then(|| {
            self.menus_for_buttons_if(|m| {
                layout.iter().any(|key| {
                    let id = key.strip_prefix(crate::toolbar_layout::SUBMENU).or_else(|| key.strip_prefix(crate::toolbar_layout::COMMAND));
                    id.is_some_and(|id| matches!(m.find_entry(id), Some(MenuEntry::Submenu(_))))
                })
            })
        });
        crate::toolbar_layout::apply(items, &layout, menus.as_ref())
    }

    /// The toolbar's parts, in order: the left part (the shared buttons with the format's own among them), and the
    /// format's right half for what is selected.
    pub fn toolbar_items(&self) -> Vec<ToolItem> {
        let items = self.toolbar_items_for_render();
        self.materialize_lazy_toolbar_items(items)
    }

    fn toolbar_items_default_raw(&self) -> Vec<ToolItem> {
        let mut items = crate::chrome_defaults::toolbar_left(self);
        let right = with_format!(self, toolbar_right(self));
        if !right.is_empty() {
            items.push(ToolItem::Separator);
            items.extend(right);
        }
        // #241 (the user, 2026-11-16, d-241-menubutton): every button with a ▼ is a split button on the three screens: the left half does what was last chosen from
        // the menu (the menu itself until something has been), the ▼ opens the menu. The buttons that give their own left half (`quick`) keep it.
        items
            .into_iter()
            .map(|item| match item {
                ToolItem::Button(b) if b.wants_remembered_choice() => {
                    let id = b.id;
                    ToolItem::Button(b.last_used(self, id, |i| i.handler.is_some(), |_| false, false))
                }
                ToolItem::Button(mut b) if b.menu_lazy.is_some() && b.remember_choice && !b.hidden && b.quick.is_none() => {
                    let id = b.id;
                    let lazy = b.menu_lazy.clone().unwrap();
                    let remembered = self.last_choices.get(id).cloned();
                    b.menu_lazy = Some(Rc::new(move |e| {
                        let mut entries = lazy(e);
                        wrap_remembered_choice_entries(&mut entries, id, |item| item.handler.is_some());
                        entries
                    }));
                    if let Some(last_key) = remembered {
                        let lazy_click = b.menu_lazy.clone().unwrap();
                        b.quick = Some(Rc::new(move |e, w, cx| {
                            let entries = lazy_click(e);
                            let chosen = flatten_menu_entries(&entries)
                                .into_iter()
                                .find(|i| i.enabled() && format!("{}\t{}", i.id, i.label) == last_key)
                                .and_then(|i| i.handler);
                            if let Some(handler) = chosen {
                                handler(e, w, cx);
                            }
                        }));
                    }
                    ToolItem::Button(b)
                }
                other => other,
            })
            .collect()
    }

    /// The toolbar's buttons as the shell and the format make them for what is selected, whatever order the user saved
    /// (`toolbar_items` is these in that order).
    pub fn toolbar_items_default(&self) -> Vec<ToolItem> {
        let items = self.toolbar_items_default_raw();
        self.materialize_lazy_toolbar_items(items)
    }

    /// The title row: the app's icon for the system menu (Windows), the
    /// start window's button, undo and redo, the slide show (a
    /// presentation), the file name in the middle, comments, the outline
    /// (a document) and the sidebar; on Linux (CSD) and Windows, also includes
    /// the window drag region and control buttons (minimize, maximize/restore, close).
    pub(crate) fn render_title_row(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.entity().downgrade();
        let controls = render_window_controls(window, &editor);
        let pr = if controls.is_some() { px(0.) } else { px(12.) };
        let pl = title_row_padding_left(window.is_fullscreen(), window.traffic_lights_visible());
        let outer = h_flex().h(px(title_row_height())).flex_shrink_0().pl(px(pl)).pr(pr).gap(px(8.)).items_center().bg(rgb(APP_BG)).text_color(rgb(TEXT));
        // The window's own buttons (minimize, maximize, close) stay inside the window whatever its width: what is before them is in a box that
        // takes the rest and clips what does not fit (the optional buttons are left out first, `title_buttons_hidden`), so a narrow window with
        // the large buttons of the setting `touch` cuts those, never the close button (#459, 2026-12-23: at 400 px it ran past the right edge).
        let row = h_flex().flex_1().min_w_0().h_full().overflow_hidden().gap(px(8.)).items_center();
        if !self.has_document {
            // The start view: the app's logo (開く and 新規作成 are in the view). (No ? until there is a help to open: it did nothing, K0305 A6.)
            return outer
                .child(row
                    .child(apply_title_drag(div().flex_1().h_full(), window))
                    .children(self.embed_buttons(&editor)))
                .children(controls)
                .into_any_element();
        }
        let fill_icon = |name: &'static str, size: f32, color: Hsla| Icon::new(Material::fill(name)).size(px(size)).text_color(color);
        let can_undo = self.can_undo_now() && !self.loading;
        let can_redo = self.can_redo_now() && !self.loading;
        let name = if self.format_info().several_windows.as_ref().is_some_and(|w| w.number_in_title_bar) {
            self.display_title_formatted().into()
        } else {
            self.file_name.clone().unwrap_or_default()
        };
        // A workbook with several sheets selected says so after its name (`[グループ]`, as Excel's title bar does).
        let name: SharedString = match crate::format::with_format!(self, title_suffix(self)) {
            Some(suffix) => format!("{name} {suffix}").into(),
            None => name,
        };
        let show_comments = crate::format::with_format!(self, show_comments(self));
        let mut format_buttons = crate::format::with_format!(self, title_buttons(self));
        let mut buttons = |d: Div| {
            // The formats connect it (`FormatEditor::show_comments`).
            // The Draw button is the leftmost (3 screens alike); in a narrow window it goes first, then コメントを表示 (`title_buttons_hidden`).
            let (hide_draw, hide_comments) = self.title_buttons_hidden(f32::from(window.viewport_size().width));
            let format_buttons_hidden = self.title_format_buttons_hidden(f32::from(window.viewport_size().width));
            let ai_handler: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.toggle_ai_panel(window, cx));
            let d = d
                .children(crate::ai::available().then(|| title_button_face("ai-assistant", crate::ai::panel::title_face(self.ai_panel.is_some() && self.sidebar_open), "shell.ai.title-button", Some(ai_handler), &editor)))
                .when(!hide_draw, |d| d.child(self.render_draw_button(cx)))
                .when(!hide_comments, |d| d.child(match &show_comments {
                    Some((true, h)) => title_button_icon("show-comments", fill_icon("comment", 20.0, rgb(ICON).into()), "_shell.hide-comments", Some(h.clone()), &editor),
                    Some((false, h)) => title_button("show-comments", "comment", "_shell.show-comments", Some(h.clone()), &editor),
                    None => title_button("show-comments", "comment", "_shell.show-comments", None, &editor),
                }))
                // The format's own buttons (`FormatEditor::title_buttons`: a document's navigation pane, a presentation's notes
                // pane), left of the sidebar's.
                // The ones left out in a narrow window are the last ones: a presentation's slide list's button stays the longest (it brings back a list the narrow
                // window took, #356).
                .children({
                    let keep = format_buttons.len().saturating_sub(format_buttons_hidden);
                    format_buttons.drain(..).take(keep).map(|b| {
                        let color: Hsla = if b.enabled { rgb(ICON).into() } else { disabled_color() };
                        let button_icon = if b.on { fill_icon(b.icon, 20.0, color) } else { icon(b.icon, 20.0, color) };
                        title_button_icon(b.id, button_icon, b.tooltip, b.enabled.then_some(b.handler), &editor)
                    }).collect::<Vec<_>>()
                })
                .child({
                    // On and enabled as the pane is (`right_pane`, from `render_sidebar` this frame).
                    let pane = self.right_pane;
                    let color: Hsla = if pane.available { rgb(ICON).into() } else { disabled_color() };
                    title_button_icon(
                        "sidebar",
                        if pane.shown { fill_icon("dock_to_left", 20.0, color) } else { icon("dock_to_left", 20.0, color) },
                        if pane.shown { "_shell.hide-sidebar" } else { "view.sidebar" },
                        pane.available.then(|| -> Handler { Rc::new(|this: &mut BaseEditor, window, cx| this.toggle_sidebar(window, cx)) }),
                        &editor,
                    )
                });
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            let d = if crate::mobile_os::is_mobile_os() {
                d
            } else {
                let office = self.active_office_app();
                let tip = office.open_key;
                let can_open_in_office = self.has_file_on_disk();
                let pressed = cx.theme().tokens.button_active;
                let handler: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.open_in_office_action(window, cx));
                d.child(
                    div()
                        .id("open-in-office")
                        .role(gpui_kit::Role::Button)
                        .aria_label(crate::i18n::text(tip))
                        .accessibility_id("open-in-office")
                        .size(px(title_button_width()))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .when(can_open_in_office, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(crate::palette::shade(0.27, 0.08)))
                                .active(move |s| s.bg(pressed))
                                .on_click(listener(&editor, &handler))
                        })
                        .when(!can_open_in_office, |d| d.opacity(0.4))
                        .child(img(office_app_logo(office)).size(px(20.))) // body-picture-ok: the application logo of a tab, not a picture of a document
                        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text(tip)).build(window, cx)),
                )
            };
            d
        };
        let right_buttons = buttons(h_flex());
        // In the slide master view the slide show's button gives its place to the one that closes the view.
        let slideshow = with_format!(self, title_mode_button(self, &editor, self.slideshow_round(window)));
        #[cfg(target_os = "windows")]
        let row = row.when(!crate::mobile_os::is_mobile_os(), |r| r.child(system_menu_icon()));
        // Where the file can be left for the start window (K0067): a ＜ and the format's icon, both of them the button; else the icon is a mark.
        let with_icon = !self.no_format_icon_beside_back(f32::from(window.viewport_size().width));
        #[cfg(not(target_arch = "wasm32"))]
        let row = if self.shows_back_to_start() { row.children(self.back_to_start_buttons(&editor, with_icon)) } else { row.child(self.start_window_button(&editor)) };
        #[cfg(target_arch = "wasm32")]
        let row = if self.shows_back_to_start() {
            row.children(self.back_to_start_buttons(&editor, with_icon))
        } else {
            let (app_icon, app_color) = (self.format_info().icon, self.format_info().color);
            row.child(div().w(px(28.)).h(px(28.)).flex().items_center().justify_center().child(fill_icon(app_icon, 24.0, rgb(app_color).into())))
        };
        // iOS and Android (K0088): the file name is the button of the file's menu, when the file has one (a file with a path, or a host's).
        // K0133 item 18: the name is a button here (its own box does not shrink with the row), so it is given the room the row has for it: what is left of the row after the buttons, the slide show's
        // button and the dirty mark; it is clipped there, as the name that is not a button is (`truncate`).
        let name_room = {
            let viewport = f32::from(window.viewport_size().width);
            let slide = if self.pages_are_slides() {
                let pill = self.slideshow_pill();
                crate::narrow_layout::SLIDESHOW_GAP + if crate::narrow_layout::slideshow_is_round(self.title_row_room(viewport), pill, None, TITLE_NAME_MIN_WIDTH) { crate::narrow_layout::slideshow_round_width() } else { pill }
            } else {
                0.0
            };
            let mark = if self.is_dirty() { 14.0 } else { 0.0 };
            let estimate = (self.title_row_room(viewport) - 8.0 * self.title_row_item_count(viewport) as f32 - slide - mark - 14.0).max(0.0);
            // What the last frame measured (between the name's left and the buttons' left, less the row's gap) is exact, and the same on the three screens; before there is one, the estimate.
            match self.title_name_geometry.get() {
                (name_left, buttons_left) if buttons_left > name_left => (buttons_left - name_left - 8.0 - mark).max(0.0),
                _ => estimate,
            }
        };
        // K0269 D1: title-bar mode switches strictly on logical width (`NARROW_LAYOUT_WIDTH` = 720 px), not OS.
        // `< 720 px`: centered file-name tap button opening unified PopupMenu (tabs + file-name actions).
        // `>= 720 px`: shared document tab bar across desktop, iPad/Android tablets, and wide Web.
        let narrow_title = crate::narrow_layout::is_narrow(window);
        let row = row.child(
            h_flex()
                .child(title_button("undo", "undo", "_shell.undo-z", can_undo.then(|| -> Handler { Rc::new(|this: &mut BaseEditor, window, cx| this.undo(&crate::actions::Undo, window, cx)) }), &editor))
                .child(title_button("redo", "redo", "_shell.redo-z", can_redo.then(|| -> Handler { Rc::new(|this: &mut BaseEditor, window, cx| this.redo(&crate::actions::Redo, window, cx)) }), &editor))
                .children(self.quick_access_buttons(&editor)),
        )
            .children(slideshow)
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .child({ let geometry = self.title_name_geometry.clone(); canvas(|_, _, _| (), move |bounds, _, _, _| geometry.set((f32::from(bounds.left()), geometry.get().1))).absolute().inset_0() })
                    .child(if narrow_title {
                        let button = self.narrow_title_file_name_button(&editor, name.clone(), Some(name_room), cx);
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .items_center()
                            .child(apply_title_drag(div().flex_1().h_full(), window))
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .h_full()
                                    .items_center()
                                    .child(button)
                                    .when(self.is_dirty(), |d| d.child(div().id("title-dirty-mark").text_size(px(12.)).ml(px(-2.)).text_color(rgb(ICON)).child("●"))),
                            )
                            .child(apply_title_drag(div().flex_1().h_full(), window))
                            .into_any_element()
                    } else {
                        crate::chrome::tab_bar::render_document_tab_bar(
                            self,
                            true,
                            window,
                            cx,
                        )
                    }),
            )
            .child(h_flex().relative().flex_none().child({ let geometry = self.title_name_geometry.clone(); canvas(|_, _, _| (), move |bounds, _, _, _| geometry.set((geometry.get().0, f32::from(bounds.left())))).absolute().inset_0() }).child(right_buttons))
            .children(self.embed_buttons(&editor));
        outer.child(row).children(controls).into_any_element()
    }

    /// Which of the title row's right-hand buttons do not fit and are left out: `(Draw, コメントを表示)`. The file name gives way first
    /// (it truncates with …, down to `TITLE_NAME_MIN_WIDTH`); when that is not enough the Draw button goes, and then the comments
    /// button (both are reachable from 「サイドバー ▸」, the command search and the Draw menu's commands). The room is the sum of the
    /// buttons the row has on this screen, each `TITLE_BUTTON_WIDTH`, so it follows what the row shows.
    pub(crate) fn title_buttons_hidden(&self, viewport: f32) -> (bool, bool) {
        let needed = self.title_row_needs(viewport);
        let hide_draw = viewport < needed(2);
        let hide_comments = viewport < needed(1);
        (hide_draw, hide_comments && hide_draw)
    }

    /// How many of the format's own buttons (`FormatEditor::title_buttons`: a document's navigation pane, a presentation's notes pane) are left out: the last step of the order of
    /// `title_buttons_hidden` (the Draw button, the comments button, then these), taken when the buttons do not fit even without the file name (a presentation's row has the slide show's button
    /// besides). What they do is in the sidebar's menu and the command search still, as the Draw and comments buttons' are.
    pub(crate) fn title_format_buttons_hidden(&self, viewport: f32) -> usize {
        let own = with_format!(self, title_buttons(self)).len();
        let needed = self.title_row_needs(viewport);
        let (hide_draw, hide_comments) = self.title_buttons_hidden(viewport);
        if own == 0 || !(hide_draw && hide_comments) {
            return 0;
        }
        // (Every one of them is counted in `needed`: a button left out takes its place away, and the name keeps what it is given.)
        let step = title_button_width() + TITLE_ROW_GAP;
        (0..=own).find(|dropped| viewport >= needed(0) - TITLE_NAME_MIN_WIDTH - *dropped as f32 * step).unwrap_or(own)
    }

    /// Whether the file name has its least room (`TITLE_NAME_MIN_WIDTH`) once the optional buttons that are left out are left out: when it has not, the row shows no name (a name of two letters
    /// cut in the middle of a letter says nothing; the window's title and the file's menu have it).
    pub fn title_name_fits(&self, viewport: f32) -> bool {
        let needed = self.title_row_needs(viewport);
        let (hide_draw, hide_comments) = self.title_buttons_hidden(viewport);
        let shown = 2 - usize::from(hide_draw) - usize::from(hide_comments);
        viewport >= needed(shown) - self.title_format_buttons_hidden(viewport) as f32 * (title_button_width() + TITLE_ROW_GAP)
    }

    /// What the title row needs for `buttons` of the two optional ones (the Draw and the comments buttons) and the name's least room, in pixels.
    fn title_row_needs(&self, viewport: f32) -> Box<dyn Fn(usize) -> f32> {
        let left = usize::from(!self.no_format_icon_beside_back(viewport)) /* the format's icon */ + usize::from(self.shows_back_to_start()) /* the ＜ */ + 2 /* undo and redo */ + self.quick_access_count();
        let optional_right = with_format!(self, title_buttons(self)).len() /* the format's own */ + usize::from(cfg!(any(target_os = "macos", target_os = "windows")));
        let fixed_right = 1 /* the sidebar's toggle */ + optional_right + usize::from(crate::ai::available()) /* the AI assistant's */;
        let controls = if cfg!(any(target_os = "windows", target_os = "linux")) { 3. * WINDOW_CONTROL_WIDTH } else { 0. };
        // The slide show's button (a presentation): the pill, or the round one when the row is short (K0082).
        let slideshow = if self.pages_are_slides() {
            let pill = self.slideshow_pill();
            let room = self.title_row_room(viewport);
            crate::narrow_layout::SLIDESHOW_GAP + if crate::narrow_layout::slideshow_is_round(room, pill, None, TITLE_NAME_MIN_WIDTH) { crate::narrow_layout::slideshow_round_width() } else { pill }
        } else {
            0.0
        };
        // (The row puts `TITLE_ROW_GAP` between its children: each button, the slide show's button and the name.)
        let needed = move |buttons: usize| TITLE_ROW_PADDING_LEFT + (left + fixed_right + buttons) as f32 * (title_button_width() + TITLE_ROW_GAP) + slideshow + controls + TITLE_NAME_MIN_WIDTH + 2.0 * TITLE_ROW_GAP;
        Box::new(needed)
    }

    /// K0081: in a narrow window on a touch device (`narrow_layout::bars_at_bottom`) the title row has the ＜ but not the format's icon beside it.
    /// Where the ＜ is not shown the icon is a mark of the row as ever.
    fn no_format_icon_beside_back(&self, viewport: f32) -> bool {
        self.shows_back_to_start() && viewport < crate::narrow_layout::NARROW_LAYOUT_WIDTH && self.is_touch_device()
    }

    /// What the title row has for the slide show's button and the file name: the width less the row's other buttons (the start window, ＜, undo and
    /// redo, the quick access ones, the sidebar's toggle, the format's own and the window's).
    fn title_row_room(&self, viewport: f32) -> f32 {
        let left = usize::from(!self.no_format_icon_beside_back(viewport)) + usize::from(self.shows_back_to_start()) + 2 + self.quick_access_count();
        // The Draw and コメントを表示 buttons count too: the pill gives way before either of them is left out (`title_buttons_hidden`), so the buttons
        // never come back as the window narrows.
        let right = 1 + with_format!(self, title_buttons(self)).len() + usize::from(cfg!(any(target_os = "macos", target_os = "windows"))) + usize::from(crate::ai::available()) + 2;
        let controls = if cfg!(any(target_os = "windows", target_os = "linux")) { 3. * WINDOW_CONTROL_WIDTH } else { 0. };
        viewport - (TITLE_ROW_PADDING_LEFT + (left + right) as f32 * (title_button_width() + TITLE_ROW_GAP) + controls + 2.0 * TITLE_ROW_GAP)
    }

    /// How many children the title row has (the row puts 8 between each: `title_row_room` leaves them out): the buttons of `title_row_room`, the name and the slide show's button.
    fn title_row_item_count(&self, viewport: f32) -> usize {
        let left = usize::from(!self.no_format_icon_beside_back(viewport)) + usize::from(self.shows_back_to_start()) + 2 + self.quick_access_count();
        let right = 1 + with_format!(self, title_buttons(self)).len() + usize::from(cfg!(any(target_os = "macos", target_os = "windows"))) + usize::from(crate::ai::available()) + 2;
        left + right + 1 + usize::from(self.pages_are_slides())
    }

    /// The width the slide show's pill has (the one it was drawn with; a first guess before that).
    fn slideshow_pill(&self) -> f32 {
        match self.slideshow_pill_width.get() {
            w if w > 0.0 => w,
            _ => crate::narrow_layout::SLIDESHOW_PILL_FIRST_WIDTH,
        }
    }

    /// Whether the slide show's button is the round one (K0082, `narrow_layout::slideshow_is_round`): decided every frame from the width.
    pub fn slideshow_round(&self, window: &Window) -> bool {
        if !self.pages_are_slides() {
            return false;
        }
        let paddings = gpui_kit::component::window_paddings(window);
        let viewport = f32::from(window.viewport_size().width - paddings.left - paddings.right);
        let pill = self.slideshow_pill();
        let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
        let in_title_row = self.chrome_compact && !at_bottom && should_render_window_controls(window);
        if in_title_row {
            // The toolbar is in this row: the pill goes while the toolbar's buttons do not all fit with it.
            let mut items = self.toolbar_items();
            items.retain(|item| !matches!(item, ToolItem::Button(b) if b.hidden));
            let natural: f32 = items.iter().map(|item| item.width() + 1.0).sum();
            let room = self.toolbar_room(window, true, 0.0);
            return crate::narrow_layout::slideshow_is_round(room, pill, Some(natural), TITLE_NAME_MIN_WIDTH);
        }
        crate::narrow_layout::slideshow_is_round(self.title_row_room(viewport), pill, None, TITLE_NAME_MIN_WIDTH)
    }

    /// What the toolbar's buttons have of the row's width: the window less 8 px each side, 6 px padding each side, ︙ and ^ on the right, and (in
    /// the title row) the icons, the slide show's button (`slideshow_width`, with its gap) and the three window buttons; less the traffic lights' room on a Mac.
    pub(crate) fn toolbar_room(&self, window: &Window, in_title_row: bool, slideshow_width: f32) -> f32 {
        let system_menu_icon_width = if cfg!(target_os = "windows") { 28.0 + 8.0 } else { 0.0 };
        let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
        let mac_inset = if at_bottom { 8.0 } else { toolbar_left_inset(self.chrome_compact, window.is_fullscreen(), window.traffic_lights_visible()) };
        let title_parts = if in_title_row { TITLE_ROW_PADDING_LEFT + system_menu_icon_width + 28.0 + slideshow_width + 3.0 * 46.0 } else { 0.0 };
        // Linux (CSD) draws the window's shadow inside the viewport, at its sides.
        let paddings = gpui_kit::component::window_paddings(window);
        f32::from(window.viewport_size().width - paddings.left - paddings.right) - 16.0 - 12.0 - 2.0 * 29.0 - title_parts - (mac_inset - 8.0).max(0.0)
    }

    /// How many buttons the row draws: the commands chosen that the open menus have.
    fn quick_access_count(&self) -> usize {
        let ids = crate::qat::commands();
        if ids.is_empty() {
            return 0;
        }
        let menus = self.menus_for_buttons_if(|m| ids.iter().any(|id| matches!(m.find_entry(id), Some(MenuEntry::Submenu(_)))));
        ids.iter().filter(|id| quick_access_entry(&menus, id).is_some()).count()
    }

    /// The number of buttons the row makes room for (what the scenarios compare with the buttons drawn: #205 T18).
    pub fn quick_access_row_count(&self) -> usize {
        self.quick_access_count()
    }

    /// The browser version has no password dialog (`shell/password_window.rs`).
    #[cfg(target_family = "wasm")]
    fn password_panel_if_open(&mut self, _: &mut Context<Self>) -> Option<SidebarPanel> {
        None
    }

    /// The buttons the embedding page asked for at the top right of the browser version: download, then close.
    fn embed_buttons(&self, editor: &WeakEntity<BaseEditor>) -> Vec<AnyElement> {
        #[cfg(target_arch = "wasm32")]
        {
            let mut buttons = Vec::new();
            if crate::embed::show_download() && !self.is_xdw() {
                let handler: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.embed_download(window, cx));
                buttons.push(title_button("embed-download", "download", "shell.embed.download", Some(handler), editor));
            }
            if crate::embed::show_close() {
                let handler: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.embed_close(window, cx));
                buttons.push(title_button("embed-close", "close", "shell.embed.close", Some(handler), editor));
            }
            buttons
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = editor;
            Vec::new()
        }
    }

    /// The title row has the ＜ that goes back to the start window (K0067, K0128): on iOS, iPadOS and Android only. Not on a computer, whatever the touch mode says (a touch screen
    /// has the menu bar's ファイル > スタートウィンドウ and the format's icon as a mark), not in a host (ibisWorks), which closes its own way, and not in the browser unless
    /// [`WEB_SHOWS_BACK_ARROW`] says so. This is the one decision: the buttons, the row's room and the icon beside the ＜ all ask it.
    pub(crate) fn shows_back_to_start(&self) -> bool {
        back_arrow_shown(crate::host::is_connected(), crate::mobile_os::is_mobile_os(), cfg!(target_family = "wasm"))
    }

    /// The ＜ and the format's icon, one button each, with the same effect (`BaseEditor::back_to_start`).
    fn back_to_start_buttons(&self, editor: &WeakEntity<BaseEditor>, with_icon: bool) -> Vec<AnyElement> {
        let handler: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.back_to_start(window, cx));
        let (app_icon, app_color) = (self.format_info().icon, self.format_info().color);
        let arrow = title_button_face("back-to-start", icon("chevron_left", 24.0, rgb(ICON).into()).into_any_element(), "shell.back-to-start.label", Some(handler.clone()), editor);
        if !with_icon {
            return vec![arrow];
        }
        vec![
            arrow,
            title_button_face(
                "back-to-start-icon",
                Icon::new(Material::fill(app_icon)).size(px(24.)).text_color(rgb(app_color)).into_any_element(),
                "shell.back-to-start.label",
                Some(handler),
                editor,
            ),
        ]
    }

    /// The format's icon in the title bar (blue document, green workbook, orange presentation). Only a mark, not a button:
    /// the start window opens from the menu bar's logo and ファイル > スタートウィンドウ. On the Web too: the toolbar customize
    /// dialog's クイック アクセス ツール バー preview draws it (#241).
    pub(crate) fn start_window_button(&self, _editor: &WeakEntity<BaseEditor>) -> AnyElement {
        let (app_icon, app_color) = (self.format_info().icon, self.format_info().color);
        div().w(px(32.)).h(px(32.)).flex_none().flex().items_center().justify_center()
            .child(Icon::new(Material::fill(app_icon)).size(px(24.)).text_color(rgb(app_color)))
            .into_any_element()
    }

    /// The commands of the クイック アクセス ツール バー the open document has, as buttons beside undo and redo.
    pub fn quick_access_buttons(&self, editor: &WeakEntity<BaseEditor>) -> Vec<AnyElement> {
        let ids = crate::qat::commands();
        if ids.is_empty() {
            return Vec::new();
        }
        // A submenu on the row opens as the menu bar shows it (K0283).
        let menus = self.menus_for_buttons_if(|m| ids.iter().any(|id| matches!(m.find_entry(id), Some(MenuEntry::Submenu(_)))));
        ids.iter()
            .filter_map(|id| quick_access_entry(&menus, id))
            .map(|entry| match entry {
                QuickAccess::Item(item) => {
                    let handler = if item.disabled { None } else { item.handler.clone() };
                    let color: Hsla = if handler.is_some() { rgb(ICON).into() } else { disabled_color() };
                    // A command without an icon shows a ring (as Office's ○), so the button can be seen.
                    match item.icon.filter(|n| !n.is_empty()) {
                        Some(icon_name) => title_button_face_text(item.id, icon(icon_name, 20.0, color).into_any_element(), item.label.clone(), handler, editor),
                        None => title_button_mark(item.id, color, item.label.clone(), handler, editor),
                    }
                }
                // A submenu in the menus (日付と時刻, 相互参照, …) is a button that opens it, with the submenu's icon or the ring.
                QuickAccess::Menu(sub) => {
                    let color: Hsla = rgb(ICON).into();
                    let face = match sub.icon.filter(|n| !n.is_empty()) {
                        Some(icon_name) => icon(icon_name, 20.0, color).into_any_element(),
                        None => div().size(px(NO_ICON_RING)).rounded_full().border_2().border_color(color).into_any_element(),
                    };
                    title_button_menu(sub.id, face, sub.label.clone(), sub.items, editor)
                }
            })
            .collect()
    }

    /// The toolbar: the common left part, the format's right part, the
    /// buttons that do not fit folded into ︙, and ^ to hide the menus.
    pub(crate) fn render_toolbar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.entity().downgrade();
        let mut items = self.toolbar_items_for_render();
        items.retain(|item| !matches!(item, ToolItem::Button(b) if b.hidden));
        // On Windows, and on Linux where the window's buttons are drawn here
        // (CSD), with the menus hidden, the toolbar is the title row: between
        // the system menu's icon (Windows) and the start window's button and
        // the window's buttons.
        // A narrow window (under 720 px) of a touch device has the toolbar at its bottom (K0061, K0077, `narrow_layout.rs`): it is not in the title row, has no ^, and on a
        // touch device scrolls sideways (the pill and its rounded ends with its buttons) in place of folding into the ︙.
        let at_bottom = crate::narrow_layout::bars_at_bottom(self, window);
        let scrolls = self.bars_scroll(window);
        let in_title_row = self.chrome_compact && !at_bottom && should_render_window_controls(window);
        // The slide show's button, its icon and ▾ (a presentation).
        let slideshow_width = if self.pages_are_slides() {
            crate::narrow_layout::SLIDESHOW_GAP + if self.slideshow_round(window) { crate::narrow_layout::slideshow_round_width() } else { self.slideshow_pill() }
        } else {
            0.0
        };
        // On a Mac, with the title row and the menus hidden the toolbar is at the window's top, where the window's three buttons are
        // (the traffic lights): the bar starts right of them (not with the window full screen, which hides them).
        let mac_inset = if at_bottom { 8.0 } else { toolbar_left_inset(self.chrome_compact, window.is_fullscreen(), window.traffic_lights_visible()) };
        // What fits: see `toolbar_room`.
        let available = if scrolls { f32::INFINITY } else { self.toolbar_room(window, in_title_row, slideshow_width) };
        let mut used = 0.0;
        let mut shown = Vec::new();
        let mut folded = Vec::new();
        for item in items {
            let w = item.width() + 1.0;
            if folded.is_empty() && used + w <= available {
                used += w;
                shown.push(item);
            } else {
                folded.push(item);
            }
        }
        while matches!(shown.last(), Some(ToolItem::Separator)) {
            shown.pop();
        }
        while matches!(folded.first(), Some(ToolItem::Separator)) {
            folded.remove(0);
        }
        let compact = self.chrome_compact || !self.show_menu_bar;
        let more = (!folded.is_empty()).then(|| {
            // The window's width less the bar's own margin and the ︙ and ^ buttons at its right, and a margin at the left.
            let overflow_limit = (f32::from(window.viewport_size().width) - paddings_total(window) - 72.).max(120.);
            let folded = Rc::new(folded);
            let editor = editor.clone();
            Popover::new("toolbar-more")
                .overlay_closable(self.toolbar_search_open.is_none())
                .anchor(if at_bottom { Anchor::BottomRight } else { Anchor::TopRight })
                .trigger(probed(Button::new("toolbar-more-button"), "toolbar-more-button".into()).ghost().xsmall().icon(Icon::new(Material("more_vert"))).tooltip(crate::i18n::text("_shell.more")).h(px(button_height())).w(px(button_height())).rounded(px(4.)))
                .content(move |_, _, _| {
                    // The rest of the toolbar in one row, as the mock's ︙, as wide as its buttons need and no wider than the window leaves
                    // (the row's right end is at the trigger): what does not fit goes on to another line, so no button is out of the window.
                    h_flex()
                        .min_h(px(36.))
                        .max_w(px(overflow_limit))
                        .px(px(6.))
                        .gap(px(TOOLBAR_BUTTON_GAP))
                        .flex_wrap()
                        .items_center()
                        .children(folded.iter().enumerate().map(|(i, item)| tool_item(item, i + 1000, &editor)))
                })
        });
        // In the title row, the bar's empty middle moves the window.
        let gap = if in_title_row { apply_title_drag(div().flex_1().h_full(), window) } else { div().flex_1() };
        let toolbar_bounds = self.toolbar_bounds.clone();
        // K0133 item 6: with fingers the row is the buttons' and fields' height and a margin of 2 above and below (it was 36 for buttons and fields of 40: they were cut off); in the title row it is the row's.
        let bar_height = if in_title_row { title_row_height() } else { toolbar_row_height() };
        let bar = h_flex()
            .relative()
            .h(px(bar_height))
            .px(px(6.))
            .gap(px(TOOLBAR_BUTTON_GAP))
            .items_center()
            .rounded(px(bar_height / 2.))
            .bg(rgb(TOOLBAR_BG))
            .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                toolbar_bounds.set(bounds);
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                super::scenario::button_probe::record_bounds("toolbar", bounds);
            }).absolute().top_0().left_0().size_full())
            .children(shown.iter().enumerate().map(|(i, item)| tool_item(item, i, &editor)))
            .child(gap)
            .children(more)
            // (Not under 720 px: the bars are at the bottom and stay.)
            .when(!at_bottom, |bar| bar.child(tool_item(
                &ToolButton::new("toggle-menus", if compact { "keyboard_arrow_down" } else { "keyboard_arrow_up" }, if compact { "_shell.show-menus-f" } else { "_shell.hide-menus-f" })
                    .click(|this, _, cx| {
                        if !this.show_menu_bar {
                            this.show_menu_bar = true;
                            this.chrome_compact = false;
                        } else {
                            this.chrome_compact = !this.chrome_compact;
                        }
                        cx.notify();
                    })
                    .into(),
                9999,
                &editor,
            )));
        if scrolls {
            let scroll = self.toolbar_scroll.clone();
            let shadows = div().absolute().top(px(2.)).bottom(px(6.)).left_0().right_0().child(crate::narrow_layout::edge_shadows(&scroll));
            return div()
                .relative()
                .w_full()
                .flex_shrink_0()
                .overflow_hidden()
                .pt(px(2.))
                .pb(px(6.))
                .bg(rgb(APP_BG))
                // The swipe stretches past an end and springs back, as `UIScrollView` does (K0065, `gpui-base`'s `ScrollBounce`).
                .child(gpui_kit::base::ScrollBounce::new("toolbar-bounce", &scroll, div().id("toolbar-scroll").flex().w_full().overflow_x_scroll().no_bounce().track_scroll(&scroll).child(div().flex().flex_none().min_w_full().px(px(8.)).child(bar.flex_none()))).axis(Axis::Horizontal).enabled(true).touch_only())
                .child(shadows)
                .into_any_element();
        }
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "freebsd", feature = "scenarios"))]
        if in_title_row {
            let icons = h_flex().flex_none().gap(px(8.)).pl(px(TITLE_ROW_PADDING_LEFT)).pt(px(8.));
            #[cfg(target_os = "windows")]
            let icons = icons.child(system_menu_icon());
            // The icons centred in the row's 44 px; the window's buttons at its top, as Windows' own.
            return h_flex()
                .flex_shrink_0()
                .items_start()
                .bg(rgb(APP_BG))
                .child(icons.child(self.start_window_button(&editor)).children(with_format!(self, title_mode_button(self, &editor, self.slideshow_round(window)))))
                .child(div().flex_1().min_w_0().overflow_hidden().px(px(8.)).py(px(4.)).child(bar))
                // (The window's buttons stay inside the window: the bar before them is clipped, not they, as in `render_title_row`.)
                .children(render_window_controls(window, &editor))
                .into_any_element();
        }
        div().pl(px(mac_inset)).pr(px(8.)).pt(px(2.)).pb(px(6.)).flex_shrink_0().bg(rgb(APP_BG)).child(bar).into_any_element()
    }

    /// The sidebar, right of the document: the panel, under the tabs the
    /// format has for it. Also records `right_pane` (shown, and whether the toggle can show it), which the title row's
    /// button and 表示 > サイドバー read.
    pub(crate) fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.dialog.active {
            let restore_focus = self.dialog.focus.as_ref().is_some_and(|focus| focus.contains_focused(window, cx));
            let editor = cx.weak_entity();
            // A dialog can disappear by replacing its panel state, including after Apply.
            // Restore document keys centrally instead of leaving focus in a removed input.
            window.defer(cx, move |window, cx| {
                let _ = editor.update(cx, |e, cx| {
                    if !e.dialog.active {
                        e.dialog.form_controls.clear();
                        e.dialog.submit_handler = None;
                        e.dialog.has_submit_action = false;
                        if restore_focus { e.focus_handle.focus(window, cx); }
                    }
                });
            });
        }
        if !self.dialog.active { self.dialog.bounds = None; }
        // Whether the right pane was on screen in the last frame: a modal dialog leaves it as it was (`panel_kept_behind_dialog`).
        let pane_was_shown = self.right_pane.shown;
        // A modal/modeless dialog was open on its own (no right pane behind it): if it closes without calling `close_dialog`,
        // close `sidebar_open` rather than falling back to the format's default right pane (#211).
        let was_standalone_dialog = self.dialog.active && !pane_was_shown;
        self.dialog.overlay = None;
        self.dialog.extra_child = false;
        self.dialog.active = false;
        self.dialog.key = None;
        PANEL_KEY.with(|key| key.set(None));
        PANEL_BACKDROP.with(|b| b.set(false));
        PANEL_ESC_CLOSES.with(|b| b.set(true));
        PANEL_FILL.with(|f| f.set(false));
        PANEL_HEADER.with(|h| *h.borrow_mut() = None);
        PANEL_TITLE_ACTIONS.with(|h| h.borrow_mut().clear());
        super::dialog::form::OPTIONS.with(|o|o.set(Default::default()));
        PANEL_MODE.with(|mode| mode.set(super::dialog::DialogMode::Sidebar));
        let editor = cx.entity().downgrade();
        let tabs_of = with_format!(self, sidebar_tabs());
        let on_request = with_format!(self, sidebar_on_request()) || !tabs_of.is_empty();
        // Closed, a format with nothing to show on request is asked whether a panel is open (the toggle can show
        // only that); one that always has something is not asked (its panel would be made for nothing).
        #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
        super::scenario::button_probe::input_scope(true);
        // A workbook's fields pane follows the current cell into a pivot table and back out, closed or not (xlsx/pivot_pane.rs).
        with_format!(self, sidebar_sync(self, window, cx));
        // When the right pane is closed, keep the right-pane stack empty while still allowing modal/modeless dialogs to open (K0247/K0251).
        if !self.sidebar_open {
            if self.ai_panel.is_some() {
                self.ai_panel = None;
            }
            self.clear_right_pane_stack();
        }
        let panel = self.choose_dialog_panel(was_standalone_dialog, window, cx);
        #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
        super::scenario::button_probe::input_scope(false);
        // No dialog is open any more: a parent that was kept behind a child has nothing to come back to.
        if panel.is_none() && !self.dialog.stacked {
            self.dialog.parent = None;
        }
        let mode = PANEL_MODE.with(|mode| mode.get());
        let is_dialog_mode = panel.is_some() && mode != super::dialog::DialogMode::Sidebar;
        let has_content = panel.is_some() || !tabs_of.is_empty();
        // Hidden, the pane still has what was open in it: the button shows it again (a docx has nothing else to show).
        let kept = !self.sidebar_open && !self.collect_right_pane_active().is_empty();
        self.right_pane = RightPane { available: on_request || kept || panel.is_some(), shown: self.sidebar_open && has_content };
        if !is_dialog_mode && !self.right_pane.shown {
            self.dialog.form_controls.clear();self.dialog.submit_handler=None;self.dialog.has_submit_action=false;
            return None;
        }
        let mut panel = match panel {
            Some(panel) => panel,
            // Nothing open: the tabs alone, for a format that has them.
            None => SidebarPanel { title: "".into(), body: div().into_any_element() },
        };
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        LAST_SIDEBAR_TITLE.with(|title| *title.borrow_mut() = panel::panel_title(&panel.title).to_string());
        let mut footer = SIDEBAR_FOOTER.with(|cell| cell.borrow_mut().take());
        let mut header = take_panel_header();
        let mut pinned = take_panel_pinned();
        let mut title_actions = take_panel_title_actions();
        let mut panel_fill = PANEL_FILL.with(|f| f.replace(false));
        self.dialog.key = PANEL_KEY.with(|key| key.get());
        // The chain gives the parent's own dialog again: the child is gone (its state ended: OK, Cancel, Escape), so the parent is the open dialog, as it was (K0134).
        if !self.dialog.stacked && self.dialog.key.is_some() && self.dialog.parent.as_ref().is_some_and(|p| p.key == self.dialog.key) {
            let key = self.dialog.key;
            self.close_child_dialog();
            self.dialog.key = key;
        }
        if mode != super::dialog::DialogMode::Sidebar {
            let child_key = self.dialog.key;
            // The pane behind a modal dialog: the format's own (a chart's pane under its dialog), else, for a dialog of the shell, the panel that was open (K0138: the AIアシスタント stayed hidden under the settings).
            let background = with_format!(self, dialog_background_panel(self, child_key, cx)).or_else(|| self.panel_kept_behind_dialog(child_key, pane_was_shown, window, cx));
            let background_footer = SIDEBAR_FOOTER.with(|cell| cell.borrow_mut().take());
            let background_header = take_panel_header();
            let background_pinned = take_panel_pinned();
            let background_title_actions = take_panel_title_actions();
            let background_fill = PANEL_FILL.with(|f| f.replace(false));
            self.dialog.key = child_key;
            // A dialog opened from another dialog (the rule editor over the conditional formatting manager): the parent stays. A parent can be a child itself (the paragraph dialog under the tabs
            // under the tab stop editor): the chain is kept whole, the parent is drawn (K0134).
            let mut chain: Vec<super::dialog::DialogState> = Vec::new();
            let mut next = self.dialog.parent.take();
            while let Some(mut state) = next {
                next = state.parent.take();
                chain.push(*state);
            }
            let mut parent_views = Vec::new();
            let mut below: Vec<&'static str> = Vec::new();
            let mut key_below = child_key;
            // Only the parent is drawn behind the child, as Word does (its third dialog shows the second and hides the first): the grandparent stays kept in the chain and is the parent again when
            // the parent is closed.
            for state in chain.iter().take(1) {
                let Some(key) = key_below else { break };
                below.push(key);
                // The dialogs the settings dialog opens (K0134) have the settings dialog behind them; the format's own children are asked of the format.
                let shell_parent = if key == crate::ai::settings_page::DIALOG_KEY || key == crate::toolbar_customize::DIALOG_KEY || key == "color_picker_dialog" || key == "cmyk_profile_dialog" || key == "host_file_dialog" { self.parent_panel_without(&below, window, cx) } else { None };
                let view = shell_parent.or_else(|| with_format!(self, dialog_parent_panel(self, Some(key), cx))).map(|p| {
                    let f = SIDEBAR_FOOTER.with(|cell| cell.borrow_mut().take());
                    let h = take_panel_header();
                    let ta = take_panel_title_actions();
                    let _ = take_panel_pinned();
                    let _ = PANEL_FILL.with(|fl| fl.replace(false));
                    (p, f, h, ta)
                });
                parent_views.push(view);
                key_below = state.key;
            }
            self.dialog.key = child_key;
            set_panel_header(header.take());
            set_panel_title_actions(std::mem::take(&mut title_actions));
            let child_overlay = self.render_dialog(panel, footer, mode, window, cx);
            let mut overlays = Vec::new();
            #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
            DRAWN_DIALOG_CHAIN.with(|drawn| {
                let mut keys: Vec<&'static str> = chain.iter().zip(parent_views.iter()).filter(|(_, v)| v.is_some()).filter_map(|(state, _)| state.key).collect();
                keys.reverse();
                keys.extend(child_key);
                *drawn.borrow_mut() = keys;
            });
            for (state, view) in chain.iter_mut().zip(parent_views).rev() {
                let Some((parent_panel, parent_footer, parent_header, parent_title_actions)) = view else { continue };
                let mut parent_state = std::mem::take(state);
                parent_state.inert = true;
                std::mem::swap(&mut self.dialog, &mut parent_state);
                set_panel_header(parent_header);
                set_panel_title_actions(parent_title_actions);
                let parent_overlay = self.render_dialog(parent_panel, parent_footer, super::dialog::DialogMode::Modal, window, cx);
                std::mem::swap(&mut self.dialog, &mut parent_state);
                parent_state.inert = false;
                *state = parent_state;
                overlays.push(parent_overlay);
            }
            let mut rebuilt: Option<Box<super::dialog::DialogState>> = None;
            for state in chain.into_iter().rev() {
                let mut state = state;
                state.parent = rebuilt;
                rebuilt = Some(Box::new(state));
            }
            self.dialog.parent = rebuilt;
            self.dialog.overlay = Some(if overlays.is_empty() {
                child_overlay
            } else {
                let mut stack = div().absolute().inset_0();
                for overlay in overlays {
                    stack = stack.child(overlay).child(super::dialog::viewport_shield());
                }
                stack.child(child_overlay).into_any_element()
            });
            if let Some(background) = background {
                panel = background;
                footer = background_footer;
                header = background_header;
                pinned = background_pinned;
                title_actions = background_title_actions;
                panel_fill = background_fill;
                self.right_pane.shown = true;
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                LAST_SIDEBAR_TITLE.with(|title| *title.borrow_mut() = panel::panel_title(&panel.title).to_string());
                PANEL_MODE.with(|mode| mode.set(super::dialog::DialogMode::Sidebar));
                PANEL_KEY.with(|key| key.set(None));
            } else {
                self.right_pane.shown = false;
                return None;
            }
        }
        let extras = with_format!(self, extra_dialogs(self, cx));
        let extra_count = extras.len();
        // The format's dialogs are a stack, the first at the bottom (the merge's recipients under the row editor). The ones under the last are drawn from a state of their own, kept as
        // `dialog.parent` (`dialog.stacked`), inert; when the last is gone the state of the one under it is the open dialog again, as it was (K0134).
        if self.dialog.stacked && extra_count <= 1 {
            if let Some(parent) = self.dialog.parent.take() {
                self.dialog = *parent;
            }
            self.dialog.stacked = false;
        }
        let mut underneath: Vec<AnyElement> = Vec::new();
        for (n, extra) in extras.into_iter().enumerate() {
            let footer = match extra.held {
                Some(held) => {
                    set_panel_header(held.header);
                    set_panel_title_actions(held.title_actions);
                    held.footer
                }
                None if extra.footer_from_sidebar => take_sidebar_footer(),
                None => SIDEBAR_FOOTER.with(|cell| cell.borrow_mut().take()),
            };
            if n + 1 < extra_count && extra.mode == super::dialog::DialogMode::Modal {
                let mut state = if self.dialog.stacked { *self.dialog.parent.take().unwrap_or_default() } else { Default::default() };
                state.inert = true;
                std::mem::swap(&mut self.dialog, &mut state);
                self.dialog.key = Some(extra.key);
                let overlay = self.render_dialog(extra.panel, footer, extra.mode, window, cx);
                std::mem::swap(&mut self.dialog, &mut state);
                state.inert = false;
                self.dialog.parent = Some(Box::new(state));
                self.dialog.stacked = true;
                underneath.push(overlay);
                continue;
            }
            // A dialog of the format that is opened from the dialog that is open (the tab stop editor over the tabs, a merge step over the merge...) is its child (K0134): the dialog
            // under it stays drawn behind, out of reach, and is the dialog again when the extra one is gone.
            let parent_overlay = self.dialog.overlay.take().filter(|_| extra.mode == super::dialog::DialogMode::Modal && self.dialog.active);
            let sidebar_parent = !panel.title.is_empty();
            self.dialog.key = Some(extra.key);
            let child_overlay = self.render_dialog(extra.panel, footer, extra.mode, window, cx);
            self.dialog.extra_child = extra.mode == super::dialog::DialogMode::Modal && (parent_overlay.is_some() || sidebar_parent || !underneath.is_empty());
            let mut stack = div().absolute().inset_0();
            for lower in underneath.drain(..) {
                stack = stack.child(lower).child(super::dialog::viewport_shield());
            }
            self.dialog.overlay = Some(match parent_overlay {
                Some(parent) => stack.child(parent).child(super::dialog::viewport_shield()).child(child_overlay).into_any_element(),
                None if self.dialog.stacked => stack.child(child_overlay).into_any_element(),
                None => child_overlay,
            });
            if extra.resets_panel_mode {
                PANEL_MODE.with(|mode| mode.set(super::dialog::DialogMode::Sidebar));
                PANEL_KEY.with(|key| key.set(None));
            }
        }
        let pane_blocked = with_format!(self, sidebar_blocked_by_dialog(self));
        // The tabs show with their panels, or with none open; another
        // panel (the name manager, ...) has its own title only.
        let selected = tabs_of.iter().position(|t| crate::i18n::text(t.panel_title) == crate::i18n::text(&panel.title));
        let tabs = (selected.is_some() || panel.title.is_empty()).then(|| {
            h_flex().h(px(40.)).px(px(6.)).gap(px(1.)).flex_shrink_0().border_b_1().border_color(rgb(BORDER)).children(tabs_of.iter().enumerate().map(|(i, tab)| {
                let on = selected == Some(i);
                let handler = tab.open.clone();
                div()
                    .id(("sidebar-tab", i))
                    .h_full()
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .text_color(if on { rgb(0x0b57d0) } else { rgb(TEXT_SECONDARY) })
                    .when(on, |d| d.font_weight(FontWeight::MEDIUM).border_b_2().border_color(rgb(0x0b57d0)))
                    .hover(|s| s.bg(crate::palette::shade(0.27, 0.06)))
                    .child(crate::i18n::text(tab.label))
                    .on_click(listener(&editor, &handler))
            }))
        });
        let close: Handler = Rc::new(|this: &mut BaseEditor, window, cx| this.close_right_pane(window, cx));
        let sidebar_scroll = self.sidebar_scroll.clone();
        // K0228: the pane is one place for the keyboard: Tab goes round its parts (`FocusTrapElement`), a press on its blank has the keys, Escape gives them back to the document (`pane_escape`).
        let pane_focus = self.pane_focus.get_or_insert_with(|| cx.focus_handle()).clone();
        let sidebar_width = self.sidebar_width.max(SIDEBAR_WIDTH);
        let drag_editor = editor.clone();
        Some(
            v_flex()
                .relative()
                .w(px(sidebar_width))
                .max_w_full()
                .h_full()
                .flex_shrink_0()
                .bg(crate::palette::white())
                .border_l_1()
                .border_color(rgb(BORDER))
                .rounded_tl(px(16.))
                .child(
                    h_flex()
                        .h(px(52.))
                        .pl(px(18.))
                        .pr(px(10.))
                        .gap(px(4.))
                        .items_center()
                        .justify_between()
                        .child(div().flex_1().min_w_0().truncate().text_size(px(16.)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).child(panel::panel_title(&panel.title)))
                        .child(h_flex().flex_none().items_center().gap(px(2.)).children(title_actions).child(panel_close_button(&editor, PanelPlace::RightPane, Some(close)))),
                )
                .children(tabs)
                .children(header.map(panel::panel_header_host))
                .child(panel::panel_contents(panel.body, pinned, footer, sidebar_scroll, self.sidebar_layout.clone(), editor.clone(), panel_fill))
                .child(sidebar_width_handle(drag_editor, self.splitter_mark(), cx))
                .when(pane_blocked, |d| d.child(div().absolute().inset_0().occlude()
                    .on_mouse_down(MouseButton::Left, |_,_,cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_,_,cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_,_,cx| cx.stop_propagation())
                    .on_scroll_wheel(|_,_,cx| cx.stop_propagation())))
                .focus_trap("sidebar-pane", &pane_focus)
                .into_any_element(),
        )
    }
    /// Close the active right-pane panel from its shared top-right × button (K0229 / K0251):
    /// pops the front panel from the right-pane stack so any panel pushed behind it (such as AI assistant or Mail Merge) returns; closes the right pane when the stack becomes empty.
    pub fn close_right_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dialog_is_modal() {
            if let Some(top) = self.right_pane_stack.pop() {
                self.right_pane_prev_active.retain(|&k| k != top);
                if top == AI_PANE_KEY {
                    self.ai_panel = None;
                } else if top == RULER_PANE_KEY {
                    self.ruler_settings_open = false;
                } else {
                    with_format!(self, close_right_pane_panel(self, top, window, cx));
                }
                if self.right_pane_stack.is_empty() {
                    self.sidebar_open = false;
                } else {
                    self.sidebar_open = true;
                }
            } else {
                self.sidebar_open = false;
            }
            cx.notify();
            window.refresh();
        }
    }
}

/// The widest the right pane can be dragged to.
pub(crate) const SIDEBAR_MAX_WIDTH: f32 = 720.0;

/// The right pane's left edge, which the pointer drags to change the pane's width (every panel's, in every format).
/// The pane stays at least [`SIDEBAR_WIDTH`] and at most [`SIDEBAR_MAX_WIDTH`] (and a part of the window).
fn sidebar_width_handle(editor: WeakEntity<BaseEditor>, mark: impl IntoElement, cx: &mut Context<BaseEditor>) -> impl IntoElement {
    let tracker = editor.clone();
    let handle = div()
        .id("sidebar-width-handle")
        .absolute()
        .left(px(-3.))
        .top_0()
        .bottom_0()
        .w(px(6.))
        .cursor_col_resize()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
            this.sidebar_drag = Some((f32::from(event.position.x), this.sidebar_width.max(SIDEBAR_WIDTH)));
            cx.stop_propagation();
        }))
        // (A finger within reach of it takes hold of it too: K0084.)
        .child(mark)
        .child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let moving = tracker.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture {
                            let viewport = f32::from(window.viewport_size().width);
                            let _ = moving.update(cx, |this, cx| {
                                if let Some((x0, w0)) = this.sidebar_drag {
                                    let widest = SIDEBAR_MAX_WIDTH.min((viewport * 0.6).max(SIDEBAR_WIDTH));
                                    this.sidebar_width = (w0 + x0 - f32::from(event.position.x)).clamp(SIDEBAR_WIDTH, widest);
                                    cx.notify();
                                }
                            });
                        }
                    });
                    let released = tracker.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = released.update(cx, |this, cx| {
                                if this.sidebar_drag.take().is_some() {
                                    cx.notify();
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        );
    // The scenario tests (K0084) read where the handle is drawn.
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let handle = handle.child(canvas(|_, _, _| (), |bounds, _, _, _| super::scenario::button_probe::record_bounds("sidebar-width-handle", bounds)).absolute().inset_0());
    handle
}

/// Shared height for labeled command buttons across all document formats.
pub const BUTTON_HEIGHT: f32 = 28.;
/// The space between two buttons of the toolbar (and of the buttons that stand like them: the status bar's ＜ ＞, batch 2 item 7).
pub const TOOLBAR_BUTTON_GAP: f32 = 1.;
/// The size of an icon in a toolbar button (the button is [`BUTTON_HEIGHT`] square).
pub const TOOLBAR_ICON_SIZE: f32 = 20.;
/// The height of a labeled command button now: [`BUTTON_HEIGHT`] with a mouse, at least the size of a finger's target when the application is used with fingers (K0113 D).
pub fn button_height() -> f32 {
    ibis_office_base::touch_mode::control_height(BUTTON_HEIGHT)
}
/// The height of the title row: 36 with a mouse; scaled by `touch_mode::control_size` with fingers (`K0267` / `b3_01_10_11` single source).
pub(crate) fn title_row_height() -> f32 {
    ibis_office_base::touch_mode::control_size(36.)
}
/// The height of the toolbar's row (the pill) now (K0133 item 6): 36 with a mouse; with fingers a finger's button and a margin of 2 above and 2 below it.
pub fn toolbar_row_height() -> f32 {
    ibis_office_base::touch_mode::toolbar_height(36.0)
}
/// The width of the ▼ half of a toolbar's split button now (K0113 D: a finger's target when the application is used with fingers).
pub(crate) fn toolbar_caret_width() -> f32 {
    ibis_office_base::touch_mode::control_size(TOOLBAR_CARET_WIDTH)
}
/// The icon of a toolbar button now: a little larger in the larger button of a finger.
pub fn toolbar_icon_size() -> f32 {
    if ibis_office_base::touch_mode::now() { 24. } else { TOOLBAR_ICON_SIZE }
}
/// The width of a title row's button now (K0113 D).
pub(crate) fn title_button_width() -> f32 {
    ibis_office_base::touch_mode::control_size(TITLE_BUTTON_WIDTH)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ActionButtonKind { Primary, #[default] Normal, Destructive }
#[derive(Clone, Copy, Default)]
pub(crate) struct ActionButtonStyle { pub kind: ActionButtonKind }
impl ActionButtonStyle {
    fn apply(self, button: Button, cx: Option<&App>) -> Button {
        match self.kind {
            ActionButtonKind::Primary => button.primary(),
            ActionButtonKind::Normal => button,
            ActionButtonKind::Destructive => button.custom(gpui_kit::component::button::ButtonCustomVariant::new(cx.expect("destructive style requires application context"))
                .color(rgb(0xd93025).into()).foreground(rgb(0xd93025).into()).hover(cx.unwrap().theme().button_hover).active(cx.unwrap().theme().tokens.button_active.color))
                .border_1().bg(rgb(0xffffff)).text_color(rgb(0xd93025)).border_color(rgb(0xd93025)),
        }
    }
}
pub const SELECTED_ROW_BG: u32 = 0xe8f0fe;
pub(crate) fn styled_action_button(id: impl Into<ElementId>, style: ActionButtonStyle, cx: Option<&App>) -> Button {
    let id=id.into();
    let button=style.apply(Button::new(id.clone()).h(px(button_height())).min_h(px(button_height())).max_h(px(button_height())).flex_none(),cx);
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let button=super::scenario::button_probe::observe(button,id);
    button
}
pub fn action_button(id: impl Into<ElementId>) -> Button { styled_action_button(id, ActionButtonStyle::default(),None) }
/// An action button whose label wraps onto multiple lines when its column is narrower than one line (K0238 RN10).
/// Keeps the standard button height as a minimum so one-line labels render identically to [`action_button`].
pub fn wrapping_action_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    let h = button_height();
    styled_action_button(id, ActionButtonStyle::default(), None)
        .h_auto()
        .min_h(px(h))
        .max_h(px(h * 4.))
        .py(px(4.))
        .max_w_full()
        .flex_shrink(1.)
        .accessibility_label(label.clone())
        .child(div().min_w_0().max_w_full().whitespace_normal().text_center().child(label))
}
pub fn primary_button(id: impl Into<ElementId>) -> Button { styled_action_button(id, ActionButtonStyle {kind:ActionButtonKind::Primary},None) }
pub fn destructive_button(id: impl Into<ElementId>, cx: &App) -> Button { styled_action_button(id, ActionButtonStyle {kind:ActionButtonKind::Destructive},Some(cx)) }

/// Transparent overlay laid over a disabled control (K0228 T28/T30): occludes the underlying widget so
/// GPUI's `track_focus` never fires on it, and prevents default + stops propagation on Bubble mouse-down
/// so the parent pane/dialog focus trap also leaves the prior focus intact.
pub(crate) fn disabled_pointer_shield() -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

/// For any button that may be disabled (K0228 T28/T30): excludes disabled buttons from Tab focus (`tab_stop(false)`)
/// and lays a [`disabled_pointer_shield`] over it so clicking a disabled button neither focuses it nor drops the prior focus.
pub fn guard_disabled_button(button: Button, disabled: bool) -> AnyElement {
    let button = button.disabled(disabled).tab_stop(!disabled);
    if disabled {
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(disabled_pointer_shield())
            .into_any_element()
    } else {
        button.into_any_element()
    }
}


pub fn dialog_cancel_definition(cx: &Context<BaseEditor>) -> ActionDefinition {
    ActionDefinition::new("dialog-cancel", crate::i18n::text("_shell.cancel"), ActionButtonKind::Normal)
        .mark_cancel()
        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
}
pub fn dialog_close_definition(cx: &Context<BaseEditor>) -> ActionDefinition {
    ActionDefinition::new("dialog-close", crate::i18n::text("_shell.close"), ActionButtonKind::Normal)
        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
}

/// The shared terminal action area, in a pane or a dialog. No controls follow this area.
pub fn action_bar() -> ActionBar { ActionBar::new() }

/// The outer content inset is owned by the pane/dialog host, never a screen-specific form.
pub(crate) fn panel_body(body:AnyElement)->Div {
 div().w_full().min_w_0().min_h_0().p(px(form::FORM_PADDING)).child(body)
}

pub const ACTION_BAR_PADDING_Y: f32 = 12.;

/// Every registered footer receives its insets here, including legacy custom button rows.
pub fn action_bar_host(footer:ActionBar)->Div {
 h_flex().relative().w_full().flex_none().justify_center().items_center().py(px(ACTION_BAR_PADDING_Y)).border_t_1().border_color(rgb(BORDER)).bg(rgb(0xffffff)).child(footer)
}


/// A round icon button of the title row (32 px).
/// What a command of the quick access toolbar (and of a toolbar's customization) is in the open menus: a command that does its work (`Item`), or a submenu that opens its items (`Menu`; the
/// menus have several commands of the list as submenus: 日付と時刻, 相互参照, …).
pub(crate) enum QuickAccess {
    Item(MenuItem),
    Menu(Submenu),
}

/// The command `id` as the open menus have it, named in the UI's words (a menu line may carry the key of its words, which only the menu looks up when it draws the line; the row's tooltip, the
/// list of the commands and a button of the toolbar take the name from here): none when the document's menus do not have it.
pub(crate) fn quick_access_entry(menus: &Menus, id: &str) -> Option<QuickAccess> {
    // A command the menus show as text only has the icon of the table (`qat_icons`).
    Some(match quick_access_entry_in(menus, id)? {
        QuickAccess::Item(mut item) => {
            if item.icon.is_none_or(str::is_empty) {
                item.icon = crate::qat_icons::fallback(id).or_else(|| menus.icon_of_the_submenu_with(id));
            }
            item.label = menu_item_base_label(&item);
            QuickAccess::Item(item)
        }
        QuickAccess::Menu(mut sub) => {
            if sub.icon.is_none_or(str::is_empty) {
                sub.icon = crate::qat_icons::fallback(id).or_else(|| menus.icon_of_the_submenu_with(id));
            }
            sub.label = crate::i18n::text(&sub.label);
            QuickAccess::Menu(sub)
        }
    })
}

fn quick_access_entry_in(menus: &Menus, id: &str) -> Option<QuickAccess> {
    match menus.find_entry(id)? {
        MenuEntry::Submenu(sub) => {
            // A submenu with an item of its own id (the item is the command, with the submenu's icon when it has none) or else the submenu itself.
            match sub.items.iter().find_map(|e| match e {
                MenuEntry::Item(i) if i.id == id => Some(i.clone()),
                _ => None,
            }) {
                Some(mut inner) => {
                    if inner.icon.is_none_or(str::is_empty) {
                        inner.icon = sub.icon;
                    }
                    Some(QuickAccess::Item(inner))
                }
                None => Some(QuickAccess::Menu(sub)),
            }
        }
        MenuEntry::Item(item) => Some(QuickAccess::Item(item)),
        _ => None,
    }
}

pub(crate) fn title_button(id: &'static str, name: &'static str, tooltip: &'static str, handler: Option<Handler>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    let color: Hsla = if handler.is_some() { rgb(ICON).into() } else { disabled_color() };
    title_button_icon(id, icon(name, 20.0, color), tooltip, handler, editor)
}

/// The mark of a command that has no icon: a ring, 14 px, drawn (Office shows ○ for such a command).
const NO_ICON_RING: f32 = 14.0;

/// A round title-row button whose face is the ring (a command without an icon).
fn title_button_mark(id: &'static str, color: Hsla, tooltip: SharedString, handler: Option<Handler>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    let ring = div().size(px(NO_ICON_RING)).rounded_full().border_2().border_color(color);
    title_button_face_text(id, ring.into_any_element(), tooltip, handler, editor)
}

/// A round title-row button that opens a menu (a command that is a submenu in the menus); its tooltip is the submenu's own name.
fn title_button_menu(id: &'static str, face: AnyElement, tooltip: SharedString, items: Vec<MenuEntry>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    let (menu, editor) = (Rc::new(items), editor.clone());
    let button = Button::new(ElementId::NamedChild(std::sync::Arc::new(id.into()), id.into()))
        .ghost()
        .w(px(title_button_width()))
        .h(px(title_button_width()))
        .rounded_full()
        .tooltip(tooltip)
        .child(face);
    let button = button.dropdown_menu(move |m, w, cx| fill_menu(m.min_w(px(220.)), &menu, &editor, w, cx));
    // The scenarios press it through its place (`button_probe`), as they press the other buttons of the row.
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let button = super::scenario::button_probe::observe_control(div().id(ElementId::Name(id.into())).child(button), id.into());
    button.into_any_element()
}

fn title_button_icon(id: &'static str, icon: Icon, tooltip: &'static str, handler: Option<Handler>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    title_button_face(id, icon.into_any_element(), tooltip, handler, editor)
}

fn title_button_face(id: &'static str, face: AnyElement, tooltip: &'static str, handler: Option<Handler>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    title_button_face_text(id, face, crate::i18n::text(tooltip), handler, editor)
}

#[derive(IntoElement)]
struct TitleButton {
    id: &'static str,
    face: AnyElement,
    tooltip: SharedString,
    handler: Option<Handler>,
    editor: WeakEntity<BaseEditor>,
}

impl RenderOnce for TitleButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = self.handler.is_some();
        let pressed = cx.theme().tokens.button_active;
        let tooltip = self.tooltip;
        let id = self.id;
        // The tooltip's words are part of the element's id: a tooltip already showing under the pointer keeps the words it was built with
        // (the pointer stays on the button when it is pressed), so a toggle (ノートを表示 / 非表示) would show the opposite of what it
        // does now. Another word is another element: the old tooltip goes, the new one is built on the next move.
        let button = div()
            .id(ElementId::NamedChild(std::sync::Arc::new(id.into()), tooltip.clone()))
            .role(gpui_kit::Role::Button)
            .aria_label(tooltip.clone())
            .accessibility_id(id)
            .size(px(title_button_width()))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(crate::palette::shade(0.27, 0.08))).active(move |s| s.bg(pressed)))
            .child(self.face)
            .when_some(self.handler, |d, h| {
                let guarded: Handler = Rc::new(move |this, window, cx| {
                    if !this.dialog_is_modal() { h(this, window, cx); }
                });
                d.on_click(listener(&self.editor, &guarded))
            })
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let button = super::scenario::button_probe::observe_control(button, id.into());
        button
    }
}

/// A round title-row button whose tooltip is words already said (the quick access toolbar's: the name the list of the command shows, the menu item's own label).
fn title_button_face_text(id: &'static str, face: AnyElement, tooltip: SharedString, handler: Option<Handler>, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    TitleButton { id, face, tooltip, handler, editor: editor.clone() }.into_any_element()
}

/// A round icon button of the title row is this wide (`title_button`), a window control (minimize, maximize, close) this wide.
const TITLE_BUTTON_WIDTH: f32 = 32.0;
const WINDOW_CONTROL_WIDTH: f32 = 46.0;
/// The file name keeps at least this much room before a button of the title row is left out.
const TITLE_NAME_MIN_WIDTH: f32 = 96.0;
/// The gap the title row leaves between its children (`render_title_row`'s `.gap(px(8.))`).
const TITLE_ROW_GAP: f32 = 8.0;

pub const FONT_SIZE_CANDIDATES: &[f32] = &[
    6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0,
];

pub(crate) fn font_size_candidate_label(pt: f32) -> String {
    if (pt - pt.round()).abs() < 1e-4 {
        format!("{}", pt.round() as i32)
    } else {
        number_text(format!("{pt:.1}"))
    }
}

/// Return the font size candidates matching `query` when `filtering` is active, or all candidates otherwise (#127, #149).
pub fn filtered_font_size_candidates(query: &str, filtering: bool) -> Vec<f32> {
    font_size::font_size_candidates_matching(FONT_SIZE_CANDIDATES, query, filtering)
}

/// Step to the next/previous enabled `MenuItem` index by `delta` (skipping section headers and disabled items) (#127).
pub fn step_enabled_menu_index(items: &[MenuItem], current: Option<usize>, delta: isize) -> Option<usize> {
    let enabled_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| it.enabled().then_some(i))
        .collect();
    if enabled_indices.is_empty() {
        return None;
    }
    let cur_pos = current.and_then(|c| {
        enabled_indices
            .iter()
            .position(|&i| i >= c)
            .or_else(|| Some(enabled_indices.len() - 1))
    });
    let next_pos = match cur_pos {
        Some(pos) => (pos as isize + delta).clamp(0, enabled_indices.len() as isize - 1) as usize,
        None => {
            if delta >= 0 {
                0
            } else {
                enabled_indices.len() - 1
            }
        }
    };
    Some(enabled_indices[next_pos])
}

pub(crate) fn scroll_row_into_view(handle: &ScrollHandle, row_idx: usize, row_h: f32, viewport_h: f32) {
    let top = row_idx as f32 * row_h;
    let bottom = top + row_h;
    let current_scroll = (-f32::from(handle.offset().y)).max(0.0);
    let new_scroll = if top < current_scroll {
        top
    } else if bottom > current_scroll + viewport_h {
        (bottom - viewport_h).max(0.0)
    } else {
        current_scroll
    };
    handle.set_offset(point(px(0.), px(-new_scroll)));
}

/// Renders an always-visible vertical scrollbar thumb overlay for `handle` whenever content overflows (#125, #149, #151).
pub fn always_visible_scrollbar_overlay(
    id: impl Into<ElementId>, handle: ScrollHandle, known_heights: Option<(f32,f32)>,
) -> scrollbar::ScrollbarOverlay {
    scrollbar::ScrollbarOverlay { id:id.into(), handle, known_heights, horizontal:false }
}

/// Persistent horizontal thumb, painted only when content exceeds its viewport width.
pub fn horizontal_scrollbar_overlay(id: impl Into<ElementId>, handle: ScrollHandle) -> scrollbar::ScrollbarOverlay {
    scrollbar::ScrollbarOverlay { id:id.into(), handle, known_heights:None, horizontal:true }
}

/// One part of the toolbar.
pub(crate) fn tool_item(item: &ToolItem, index: usize, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    match item {
        ToolItem::Separator => div().w(px(1.)).h(px(20.)).mx(px(4.)).bg(rgb(DIVIDER)).flex_none().into_any_element(),
        ToolItem::Button(b) => tool_button(b, index, editor),
        ToolItem::Select { id, value, width, tooltip, menu, disabled } => {
            let enabled = !disabled && !menu.is_empty();
            let is_font = *id == "font";
            let label=if is_font {crate::i18n::font_label(value)}else{value.clone()};
            let button=probed(dropdown_button(SharedString::from(format!("{id}-{index}")),label),SharedString::from(format!("{id}-{index}")))
                .h(px(button_height())).w(px(*width)).tooltip(crate::i18n::text(tooltip)).disabled(!enabled);
            if enabled {
                if is_font { FontDropdown::new(id,value,menu.clone(),index,editor).button(button).into_any_element() }
                else { Dropdown::with_button(id,button,menu.clone(),false,index,editor).into_any_element() }
            } else {
                button.into_any_element()
            }
        }
        ToolItem::LazySelect { id, value, width, tooltip, menu, disabled } => {
            let enabled = !disabled;
            let is_font = *id == "font";
            let label = if is_font { crate::i18n::font_label(value) } else { value.clone() };
            let button = probed(dropdown_button(SharedString::from(format!("{id}-{index}")), label), SharedString::from(format!("{id}-{index}")))
                .h(px(button_height())).w(px(*width)).tooltip(crate::i18n::text(tooltip)).disabled(!enabled);
            if enabled {
                if is_font { FontDropdown::new_lazy(id, value, menu.clone(), index, editor).button(button).into_any_element() }
                else { Dropdown::with_button_lazy(id, button, menu.clone(), false, index, editor).into_any_element() }
            } else {
                button.into_any_element()
            }
        }
        ToolItem::FontSize { value, smaller, larger, disabled } => font_size::FontSizeControl {search:false,value:value.clone(),smaller:smaller.clone(),larger:larger.clone(),index,editor:editor.clone(),target:font_size::TOOLBAR_FONT_SIZE,disabled:*disabled}.into_any_element(),
    }
}

/// A toolbar button the scenarios can find by its id (measured where it is drawn, never reached by its handler).
#[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
fn probed(button: Button, id: SharedString) -> Button {
    super::scenario::button_probe::observe(button, ElementId::Name(id))
}
#[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
fn probed(button: Button, _id: SharedString) -> Button {
    button
}

/// The width of the window's shadow at its sides (Linux CSD draws it inside the viewport).
fn paddings_total(window: &Window) -> f32 {
    let paddings = gpui_kit::component::window_paddings(window);
    f32::from(paddings.left + paddings.right)
}

fn tool_button(b: &ToolButton, index: usize, editor: &WeakEntity<BaseEditor>) -> AnyElement {
    let enabled = b.enabled();
    let color: Hsla = if !enabled {
        disabled_color()
    } else if b.on {
        rgb(0x041e49).into()
    } else {
        rgb(ICON).into()
    };
    let content = h_flex()
        .items_center()
        .justify_center()
        .when_some(b.icon, |d, name| {
            match b.color {
                // The icon over a colour bar.
                Some(bar) => d.child(v_flex().items_center().pt(px(2.)).child(icon(name, 18.0, color)).child(div().w(px(18.)).h(px(3.)).mt(px(-1.)).rounded(px(1.)).bg(bar))),
                None => d.child(icon(name, toolbar_icon_size(), color)),
            }
        })
        .when_some(b.text.clone(), |d, text| d.child(div().px(px(3.)).text_size(px(14.)).text_color(if enabled { rgb(TEXT).into() } else { disabled_color() }).child(crate::i18n::text(&text))))
        .when(b.has_menu() && b.id != "menu-search", |d| d.child(div().ml(px(-2.)).child(icon("arrow_drop_down", 16.0, color))));
    let tool_tip = crate::i18n::text(&b.tooltip);
    let tool_a11y = if !tool_tip.is_empty() {
        Some(tool_tip.clone())
    } else {
        b.text.as_deref().map(crate::i18n::text).filter(|s| !s.is_empty())
    };
    // A split button: the icon (what was last used is done at once) and the ▼ (the menu) are two buttons side by side,
    // each with its own hover and click.
    if enabled && b.has_menu() && (b.left_action().is_some() || b.wants_remembered_choice() || (b.menu_lazy.is_some() && b.remember_choice && !b.hidden)) {
        let quick = b.left_action().cloned();
        let left = probed(Button::new(SharedString::from(format!("{}-{index}", b.id))), SharedString::from(format!("{}-{index}", b.id)))
            .ghost()
            .xsmall()
            .h(px(button_height()))
            .min_w(px(button_height()))
            .px(px(3.))
            .rounded_l(px(4.))
            .rounded_r(px(0.))
            .tooltip(tool_tip.clone())
            .accessibility_id(b.id)
            .when_some(tool_a11y.clone(), |btn, label| btn.accessibility_label(label))
            .selected(b.on)
            .child(
                h_flex()
                    .items_center()
                    .justify_center()
                    .when_some(b.icon, |d, name| match b.color {
                        Some(bar) => d.child(v_flex().items_center().pt(px(2.)).child(icon(name, 18.0, color)).child(div().w(px(18.)).h(px(3.)).mt(px(-1.)).rounded(px(1.)).bg(bar))),
                        None => d.child(icon(name, toolbar_icon_size(), color)),
                    })
                    .when_some(b.text.clone(), |d, text| d.child(div().px(px(3.)).text_size(px(14.)).text_color(rgb(TEXT)).child(crate::i18n::text(&text)))),
            );
        // The left half does the last choice; before one has been made it opens the same menu as the ▼.
        let left = match (&quick, &b.menu, &b.menu_lazy) {
            (Some(quick), _, _) => left.on_click(listener(editor, quick)).into_any_element(),
            (None, Some(menu), _) => {
                let (menu, editor) = (Rc::new(menu.clone()), editor.clone());
                left.dropdown_menu(move |m, w, cx| fill_menu(m.min_w(px(220.)), &menu, &editor, w, cx)).into_any_element()
            }
            (None, None, Some(lazy)) => {
                let (lazy, editor) = (lazy.clone(), editor.clone());
                left.dropdown_menu(move |m, w, cx| {
                    let entries = editor.upgrade().map(|e| lazy(e.read(cx))).unwrap_or_default();
                    fill_menu(m.min_w(px(220.)), &entries, &editor, w, cx)
                })
                .into_any_element()
            }
            _ => left.into_any_element(),
        };
        let right = probed(action_button(SharedString::from(format!("{}-{index}-menu", b.id))), SharedString::from(format!("{}-{index}-menu", b.id)))
            .ghost()
            .xsmall()
            .h(px(button_height()))
            .w(px(toolbar_caret_width()))
            .px(px(0.))
            .rounded_r(px(4.))
            .rounded_l(px(0.))
            .tooltip(tool_tip.clone())
            .accessibility_id(SharedString::from(format!("{}-menu", b.id)))
            .when_some(tool_a11y.clone(), |btn, label| btn.accessibility_label(label))
            .child(icon("arrow_drop_down", 16.0, color));
        let right = match (&b.menu, &b.menu_lazy) {
            (Some(menu), _) => {
                let (menu, editor) = (Rc::new(menu.clone()), editor.clone());
                if menu.iter().any(|e| matches!(e, MenuEntry::Palette(_))) {
                    ColorPaletteDropdown::from_palette(b.id, right, (*menu).clone(), &editor).into_any_element()
                } else {
                    right.dropdown_menu(move |m, w, cx| fill_menu(m, &menu, &editor, w, cx)).into_any_element()
                }
            }
            (None, Some(lazy)) => {
                let (lazy, editor) = (lazy.clone(), editor.clone());
                if b.is_palette {
                    ColorPaletteDropdown::from_palette_lazy(b.id, right, lazy, &editor).into_any_element()
                } else {
                    right
                        .dropdown_menu(move |m, w, cx| {
                            let entries = editor.upgrade().map(|e| lazy(e.read(cx))).unwrap_or_default();
                            fill_menu(m, &entries, &editor, w, cx)
                        })
                        .into_any_element()
                }
            }
            _ => right.into_any_element(),
        };
        return h_flex().items_center().child(left).child(right).into_any_element();
    }
    let button = probed(Button::new(SharedString::from(format!("{}-{index}", b.id))), SharedString::from(format!("{}-{index}", b.id)))
        .ghost()
        .xsmall()
        .h(px(button_height()))
        .min_w(px(button_height()))
        .px(px(3.))
        .tooltip(tool_tip)
        .accessibility_id(b.id)
        .when_some(tool_a11y, |btn, label| btn.accessibility_label(label))
        .selected(b.on)
        .disabled(!enabled)
        .child(content);
    let button = match b.segment {
        SegmentRounding::All => button.rounded(px(4.)),
        SegmentRounding::Left => button.rounded_l(px(4.)).rounded_r(px(0.)),
        SegmentRounding::Middle => button.rounded(px(0.)),
        SegmentRounding::Right => button.rounded_r(px(4.)).rounded_l(px(0.)),
    };
    if enabled && b.searchable {
        return if let Some(lazy) = b.menu_lazy.clone() {
            Dropdown::with_button_lazy(b.id, button, lazy, b.single_select, index, editor).into_any_element()
        } else {
            Dropdown::with_button(b.id, button, b.menu.clone().unwrap_or_default(), b.single_select, index, editor).into_any_element()
        };
    }
    match (&b.menu, &b.menu_lazy, &b.handler) {
        (Some(menu), _, _) if enabled => {
            let items=flatten_menu_entries(menu);
            if items.iter().any(|i|dropdown::is_font_item_id(i.id)) {
                FontDropdown::new(b.id,"",menu.clone(),index,editor).button(button).into_any_element()
            } else if b.single_select || (menu.iter().all(|entry|matches!(entry,MenuEntry::Item(_))) && items.iter().any(|i|i.checked)) {
                Dropdown::with_button(b.id,button,menu.clone(),b.single_select,index,editor).into_any_element()
            } else {
                let (menu,editor)=(Rc::new(menu.clone()),editor.clone());
                button.dropdown_menu(move|m,w,cx|fill_menu(m.min_w(px(220.)),&menu,&editor,w,cx)).into_any_element()
            }
        }
        (None, Some(lazy), _) if enabled => {
            let (lazy, editor) = (lazy.clone(), editor.clone());
            button
                .dropdown_menu(move |m, w, cx| {
                    let entries = editor.upgrade().map(|e| lazy(e.read(cx))).unwrap_or_default();
                    fill_menu(m.min_w(px(220.)), &entries, &editor, w, cx)
                })
                .into_any_element()
        }
        (_, _, Some(handler)) if enabled => button.on_click(listener(editor, handler)).into_any_element(),
        _ => button.into_any_element(),
    }
}

fn remembered_choice_key(item: &MenuItem) -> String {
    format!("{}\t{}", item.id, item.label)
}

// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
fn wrap_remembered_choice_entries(entries: &mut [MenuEntry], id: &'static str, record: fn(&MenuItem) -> bool) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) if record(item) => {
                let k = remembered_choice_key(item);
                let inner = item.handler.clone();
                item.handler = inner.map(|inner| -> Handler {
                    Rc::new(move |e, w, cx| {
                        e.last_choices.insert(id, k.clone());
                        inner(e, w, cx)
                    })
                });
            }
            MenuEntry::Submenu(sub) => wrap_remembered_choice_entries(&mut sub.items, id, record),
            _ => {}
        }
    }
}

trait MouseDownStopExt: InteractiveElement {
    fn on_mouse_down_stop(self) -> Self
    where
        Self: Sized,
    {
        self.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}
impl<E: InteractiveElement> MouseDownStopExt for E {}

/// Flatten `MenuEntry` tree into leaf `MenuItem`s (#98, #103).
// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
pub fn flatten_menu_entries(entries: &[MenuEntry]) -> Vec<MenuItem> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => out.push(item.clone()),
            MenuEntry::Submenu(sub) => out.extend(flatten_menu_entries(&sub.items)),
            _ => {}
        }
    }
    out
}

/// Collect all executable leaf `MenuItem`s from `menus`, sorted in ascending order of their display label (#103).
pub fn collect_searchable_menu_items(menus: &Menus) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for (_, entries) in &menus.menus {
        for item in flatten_menu_entries(entries) {
            if item.id == "help.search" || item.id.starts_with("font.section.") {
                continue;
            }
            if item.handler.is_some() && !item.disabled {
                let mut resolved = item;
                resolved.label = menu_item_display_label(&resolved);
                if !resolved.label.is_empty() {
                    items.push(resolved);
                }
            }
        }
    }
    items.sort_by(|a, b| a.label.as_ref().cmp(b.label.as_ref()));
    items.dedup_by(|a, b| a.label == b.label && a.id == b.id);
    items
}

/// `s` as a search compares it: full-width ASCII (U+FF01 to U+FF5E) and the ideographic space as the half-width ones, and lower case.
pub fn fold_width_and_case(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Filter `items` by `query` (substring match, full-width and half-width letters and digits and upper and lower case alike on the display label) (#98, #103, #127).
pub fn filter_menu_items(items: &[MenuItem], query: &str) -> Vec<MenuItem> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return items.to_vec();
    }
    // The width of letters and digits and their case do not tell lists apart (a full-width "Ｓｈｅｅｔ１" finds "Sheet1": GitHub issue #262; Excel's
    // Find leaves both unchecked too).
    let q = fold_width_and_case(trimmed);
    items
        .iter()
        .filter(|item| {
            if item.id.starts_with("font.section.") {
                return false;
            }
            let label = menu_item_display_label(item);
            fold_width_and_case(&label).contains(&q) || fold_width_and_case(&item.label).contains(&q) || item.search_alt.as_ref().is_some_and(|alt| fold_width_and_case(alt).contains(&q))
        })
        .cloned()
        .collect()
}

/// Ids of the rows the menu search adds to the commands: the two section headings and a lately searched string.
pub const MENU_SEARCH_HISTORY_HEADING: &str = "menu-search.section.history";
pub const MENU_SEARCH_COMMANDS_HEADING: &str = "menu-search.section.commands";
pub const MENU_SEARCH_HISTORY_ITEM: &str = "menu-search.history";

/// A heading row of a list (a font list's, the menu search's): drawn as a small bold caption, never chosen.
pub(crate) fn is_section_heading(item: &MenuItem) -> bool {
    item.id.starts_with("font.section.") || item.id.starts_with("menu-search.section.")
}

/// The rows the menu search lists: while a string is typed, the commands whose names hold it; with nothing typed,
/// the "履歴" section (the lately searched strings, if there are any) and then the "コマンド" section (all the
/// commands, which has its heading also when there is no history). A history row puts its string into the search field when it is chosen.
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
pub fn menu_search_rows(items: &[MenuItem], query: &str, history: &[String]) -> Vec<MenuItem> {
    if !query.trim().is_empty() {
        return filter_menu_items(items, query);
    }
    let mut rows = Vec::with_capacity(items.len() + history.len() + 2);
    if !history.is_empty() {
        rows.push(MenuItem::new(MENU_SEARCH_HISTORY_HEADING, crate::i18n::text("shell.menu-search.history")));
        for text in history {
            let chosen = text.clone();
            rows.push(
                MenuItem::new(MENU_SEARCH_HISTORY_ITEM, text.clone())
                    .icon("history")
                    .on(move |editor, window, cx| editor.set_menu_search_text(&chosen, window, cx)),
            );
        }
    }
    rows.push(MenuItem::new(MENU_SEARCH_COMMANDS_HEADING, crate::i18n::text("shell.menu-search.commands")));
    rows.extend(items.iter().cloned());
    rows
}

/// The width of a field in the right pane (a number with its ▲▼, a colour code, a dropdown of line styles…): the
/// boxes of a row line up when they all use it. [`text_field`]'s default width.
pub const FIELD_WIDTH: Pixels = px(124.);
/// What a number field's box takes besides its text: the small input's side paddings (8 + 8) and border (1 + 1), and a caret's room.
const SPINNER_BOX_PADDING: f32 = 8. + 8. + 2. + 2.;
/// The gap between the text and the unit inside the box (the small input's `gap_x`).
const SPINNER_BOX_GAP: f32 = 4.;
/// The ▲▼ column (18) and its gap (4) beside the box.
const SPINNER_STEP_COLUMN: f32 = 18. + 4.;
/// The font size of the small input (`text_sm`).
const SPINNER_TEXT_SIZE: f32 = 14.;
/// Standard font selector width in dialogs and side panes (1.5 × the input width).
pub const FONT_DROPDOWN_WIDTH: Pixels = px(186.);

/// The one text field of the app (the right-pane panels and the popups): small, with a ✕ button to clear it, and
/// [`FIELD_WIDTH`] wide. Set what differs with the builder (#98, #127, #149, #150):
///
/// - `.no_clear()`: no ✕. Colour codes (6-digit hex): in the narrow colour fields the ✕ hid the end of the code
///   (2026-10-23 ユーザー).
/// - `.width(px)` / `.full_width()`: another width, or fill the parent (a name, a range, a search box…).
/// - `.spinner(id, spec, cx, on_step)`: ▲▼ buttons for a number. A click steps the value by `spec`, writes it into the
///   field and calls `on_step`, which applies it as typing it and pressing Enter does. A field with ▲▼ has no ✕ (2026-11-03
///   ユーザー決定) and selects all of its text when it gets the focus, in every screen.
/// - `.disabled(bool)`.
///
/// It is an element: `.child(text_field(&input))`, or `.into_any_element()`.
pub fn text_field(input: &Entity<gpui_kit::component::input::InputState>) -> TextField {
    synced_field::require_registered(input);
    transient_text_field(input)
}

/// [`text_field`] for an input that a shared part owns and that is not a value of the document (the number typed over a slider's
/// value: it is a draft until Enter): it need not be declared with `SyncedFields::add`.
pub(crate) fn transient_text_field(input: &Entity<gpui_kit::component::input::InputState>) -> TextField {
    #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
    super::scenario::button_probe::record_input(input);
    TextField { input: input.clone(), clear: true, width: Some(FIELD_WIDTH), disabled: false, spinner: None, compact_spinner: false, width_like: None, unit: None, picker: None, trailing: None, select_on_focus: true, grouped: false, probe: None }
}

type StepHandler = Rc<dyn Fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>)>;

struct FieldSpinner {
    id: SharedString,
    spec: SpinnerSpec,
    editor: WeakEntity<BaseEditor>,
    on_step: StepHandler,
}

/// See [`text_field`].
#[derive(IntoElement)]
pub struct TextField {
    input: Entity<gpui_kit::component::input::InputState>,
    clear: bool,
    /// `None`: fill the parent.
    width: Option<Pixels>,
    disabled: bool,
    spinner: Option<FieldSpinner>,
    compact_spinner: bool,
    /// A number field is at least as wide as a field of this spec and unit room (rows of a screen that share one width).
    width_like: Option<(SpinnerSpec, f32)>,
    unit: Option<(SharedString, Pixels)>,
    picker: Option<FieldPathPicker>,
    trailing: Option<FieldTrailingIcon>,
    select_on_focus: bool,
    /// The number of the field may have groups of three digits ([`Self::grouped_number`]).
    grouped: bool,
    /// The name the scenarios read the field's box under (`button_probe::bounds`), for a field pressed or dragged by the mouse in a test.
    #[cfg_attr(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))), allow(dead_code))]
    probe: Option<&'static str>,
}

struct FieldTrailingIcon {
    id: SharedString,
    icon: &'static str,
    tooltip: SharedString,
    editor: WeakEntity<BaseEditor>,
    clicked: Handler,
}

#[derive(Clone, Copy)]
pub enum PathMode { File, Folder }
struct FieldPathPicker {
    id: SharedString,
    mode: PathMode,
    filters: Vec<gpui_kit::PathFilter>,
    editor: WeakEntity<BaseEditor>,
    selected: Rc<dyn Fn(&mut BaseEditor, std::path::PathBuf, &mut Window, &mut Context<BaseEditor>)>,
}

impl TextField {
    /// An action icon inside the input's trailing edge (for example a sheet range picker).
    pub fn trailing_icon(mut self, id: impl Into<SharedString>, name: &'static str, tooltip: impl Into<SharedString>, cx: &Context<BaseEditor>, clicked: impl Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        self.trailing = Some(FieldTrailingIcon { id: id.into(), icon: name, tooltip: tooltip.into(), editor: cx.weak_entity(), clicked: Rc::new(clicked) });
        self
    }

    /// A path input with a standard Browse button; selection changes the draft only.
    pub fn path_picker(mut self, id: impl Into<SharedString>, mode: PathMode, filters: Vec<gpui_kit::PathFilter>, cx: &Context<BaseEditor>, selected: impl Fn(&mut BaseEditor, std::path::PathBuf, &mut Window, &mut Context<BaseEditor>) + 'static) -> Self {
        self.picker = Some(FieldPathPicker { id: id.into(), mode, filters, editor: cx.weak_entity(), selected: Rc::new(selected) }); self
    }
    /// All the text is selected when the field gets the focus by the keyboard or by `focus()` (default, K0169 R2). A click that
    /// gives the focus puts the caret where it was pressed.
    pub fn select_on_focus(mut self) -> Self { self.select_on_focus = true; self }
    /// Keep the caller's caret/selection when this field receives focus instead of selecting all text (e.g. K0211 R3 ruby text field).
    pub fn no_select_on_focus(mut self) -> Self { self.select_on_focus = false; self }
    /// The scenarios read this field's box as `id` (`button_probe::bounds`); nothing in the application.
    pub fn probe(mut self, id: &'static str) -> Self { self.probe = Some(id); self }
    /// [`Self::unit`] when `on`.
    pub fn when_unit(self, on: bool, label: impl Into<SharedString>, width: Pixels) -> Self { if on { self.unit(label, width) } else { self } }
    pub fn unit(mut self, label: impl Into<SharedString>, width: Pixels) -> Self { self.unit=Some((label.into(),width)); self }
    /// A number field (with `.spinner`) is at least as wide as a field of `spec` with `unit_room` for its unit: the rows of a screen that
    /// share one width, one of which shows no unit (see [`spinner_field_width`]).
    pub fn width_like(mut self, spec: SpinnerSpec, unit_room: f32) -> Self { self.width_like = Some((spec, unit_room)); self }
    /// The field is a number that is read with `ui_number::parse_grouped` (the scale of a chart's axis: `1,234` is 1234 in en-US), with ▲▼ or without: at Enter and when the field
    /// is left the number is written as that reading takes it.
    pub fn grouped_number(mut self) -> Self { self.grouped = true; self }
    /// Compact three-digit color channel input; other numeric fields retain the standard width.
    pub fn compact_spinner(mut self) -> Self { self.compact_spinner = true; self }

    /// No ✕ to clear the field.
    /// The objects the field edits have different values (`Shown::Mixed`): the field is empty (made by `ShownNumber::input` /
    /// `ShownText::input`, which give no text for it) and shows no clear button for the empty text. Typing a value makes it
    /// an ordinary field. The one entry of every shared control for several objects is `.shown(&Shown<V>)`.
    #[allow(dead_code)] // The shared control's entry for several objects (see above); the panels that use it are being moved onto it.
    pub(crate) fn shown<V>(self, shown: &Shown<V>) -> Self {
        if shown.is_mixed() { self.no_clear() } else { self }
    }
    pub fn no_clear(mut self) -> Self {
        self.clear = false;
        self
    }

    /// The field's width (with its ▲▼ when it has them) instead of [`FIELD_WIDTH`].
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// The field fills its parent's width.
    pub fn full_width(mut self) -> Self {
        self.width = None;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// ▲▼ buttons that step the number in the field by `spec` and then call `on_step` with the new value.
    pub fn spinner(
        mut self,
        id: impl Into<SharedString>,
        spec: SpinnerSpec,
        cx: &Context<BaseEditor>,
        on_step: impl Fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>) + 'static,
    ) -> Self {
        self.spinner = Some(FieldSpinner { id: id.into(), spec, editor: cx.weak_entity(), on_step: Rc::new(on_step) });
        self
    }

}

/// Whether a text field shows its ✕: asked for (the default), and not a number with ▲▼ (those have none).
pub(crate) fn clear_button_shown(clear: bool, numeric: bool) -> bool {
    clear && !numeric
}

/// What the select-all of a field knows between renders.
struct SelectAllState {
    /// The input had the focus at the render before.
    had_focus: bool,
    /// The mouse was pressed on the field since the render before: the focus came with a click.
    pressed: bool,
}

fn select_all_on_focus_by<F>(
    entity_id: EntityId,
    focused: bool,
    select_all: F,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SelectAllState>
where
    F: FnOnce(&mut Window, &mut App) + 'static,
{
    let key = ElementId::from(SharedString::from(format!("text-field-select-all-{}", entity_id.as_u64())));
    let state = window.use_keyed_state(key, cx, |_, _| SelectAllState { had_focus: false, pressed: false });
    let (had, pressed) = { let s = state.read(cx); (s.had_focus, s.pressed) };
    if had != focused || pressed {
        state.update(cx, |s, _| { s.had_focus = focused; s.pressed = false; });
        if focused && !had && !pressed {
            window.defer(cx, select_all);
        }
    }
    state
}

/// Selects all of `input`'s text when it gets the focus by the keyboard (Tab) or by `focus()` (K0169 R2).
/// A click that gives the focus puts the caret where it was pressed instead (as Office's fields do), and a click on a field that has the focus already does too.
fn select_all_on_focus(input: &Entity<gpui_kit::component::input::InputState>, window: &mut Window, cx: &mut App) -> Entity<SelectAllState> {
    let focused = input.read(cx).focus_handle(cx).is_focused(window);
    let target = input.clone();
    select_all_on_focus_by(input.entity_id(), focused, move |window, cx| target.update(cx, |i, cx| i.select_all(window, cx)), window, cx)
}

/// Multi-line counterpart of [`select_all_on_focus`] for [`TextAreaField`] (K0169 R2).
fn select_all_on_focus_textarea(input: &Entity<gpui_kit::component::input::TextareaState>, window: &mut Window, cx: &mut App) -> Entity<SelectAllState> {
    let focused = input.read(cx).focus_handle(cx).is_focused(window);
    let target = input.clone();
    select_all_on_focus_by(input.entity_id(), focused, move |window, cx| target.update(cx, |i, cx| i.select_all(window, cx)), window, cx)
}

fn is_input_composing(input: &Entity<gpui_kit::component::input::InputState>, window: &mut Window, cx: &mut App) -> bool {
    input.update(cx, |state, cx| gpui_kit::EntityInputHandler::marked_text_range(state, window, cx).is_some_and(|r| !r.is_empty()))
}

fn is_textarea_composing(input: &Entity<gpui_kit::component::input::TextareaState>, window: &mut Window, cx: &mut App) -> bool {
    input.update(cx, |state, cx| gpui_kit::EntityInputHandler::marked_text_range(state, window, cx).is_some_and(|r| !r.is_empty()))
}

/// Move focus to the next (`prev == false`) or previous (`prev == true`) tab stop, cycling inside the active `focus_trap`
/// (sidebar pane or dialog) so focus never escapes into the document behind (K0169 R1, R3, R7 / D3), and synchronously
/// committing any registered text field that lost focus before the next render pass runs (`#406` Layer 1).
pub fn advance_tab_focus(prev: bool, window: &mut Window, cx: &mut App) {
    const MAX_TAB_STEPS: usize = 1024;
    let before_field = crate::text_field_registry::focused_field(window, cx);
    let step = |window: &mut Window, cx: &mut App| {
        if prev { window.focus_prev(cx); } else { window.focus_next(cx); }
    };
    if let Some(container) = gpui_kit::base::active_focus_trap(window, cx) {
        let before = window.focused(cx);
        step(window, cx);
        if !container.contains_focused(window, cx) {
            for _ in 0..MAX_TAB_STEPS {
                step(window, cx);
                if container.contains_focused(window, cx) || window.focused(cx) == before {
                    break;
                }
            }
            if !container.contains_focused(window, cx)
                && let Some(prev_focus) = before
            {
                prev_focus.focus(window, cx);
            }
        }
    } else {
        step(window, cx);
    }
    crate::text_field_registry::commit_if_focus_left(before_field, window, cx);
}

/// Shared IME guard + Tab focus advancement for single-line [`TextField`] and [`NumberStepper`] (K0169 R5, #380 T42, #406 R1):
/// - Enter while composing commits the composition only;
/// - Tab / Shift+Tab while composing stays in the field so the IME keeps the key instead of moving focus;
/// - Tab / Shift+Tab when not composing moves focus via [`advance_tab_focus`] so the leaving field commits synchronously.
pub(crate) fn attach_single_line_ime_guards<E: InteractiveElement>(element: E, input: &Entity<gpui_kit::component::input::InputState>) -> E {
    let enter_in = input.clone();
    let tab_in = input.clone();
    let shift_tab_in = input.clone();
    let key_in = input.clone();
    element
        .capture_action(move |_: &gpui_kit::component::input::Enter, window, cx| {
            if is_input_composing(&enter_in, window, cx) {
                enter_in.update(cx, |state, cx| state.enter_composition(window, cx));
                cx.stop_propagation();
            }
        })
        .capture_action(move |_: &gpui_kit::component::input::IndentInline, window, cx| {
            if is_input_composing(&tab_in, window, cx) {
                cx.stop_propagation();
                return;
            }
            cx.stop_propagation();
            advance_tab_focus(false, window, cx);
        })
        .capture_action(move |_: &gpui_kit::component::input::OutdentInline, window, cx| {
            if is_input_composing(&shift_tab_in, window, cx) {
                cx.stop_propagation();
                return;
            }
            cx.stop_propagation();
            advance_tab_focus(true, window, cx);
        })
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "tab"
                && !event.keystroke.modifiers.control
                && !event.keystroke.modifiers.alt
                && !event.keystroke.modifiers.platform
            {
                if is_input_composing(&key_in, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                advance_tab_focus(event.keystroke.modifiers.shift, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
        })
}

/// Notes a left press on the box of a field made by [`select_all_on_focus`].
fn note_press(state: &Entity<SelectAllState>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let state = state.clone();
    move |_, _, cx| { state.update(cx, |s, _| s.pressed = true); }
}

/// The width of a number field with ▲▼: at least as wide as its widest value needs (the box's edges and padding, the digits in the
/// field's font, the unit's room, and the ▲▼ column), and not narrower than the default. `unit_room` is the unit's width (0: none).
pub fn spinner_field_width(window: &Window, spec: &SpinnerSpec, unit_room: f32, compact: bool) -> Pixels {
    let base = if compact { px(80.) } else { FIELD_WIDTH };
    let gap = if unit_room > 0. { SPINNER_BOX_GAP } else { 0. };
    let text = spec.text_width(|c| dropdown_list::label_width(window, c, SPINNER_TEXT_SIZE));
    base.max(px((SPINNER_BOX_PADDING + text + gap + unit_room + SPINNER_STEP_COLUMN).ceil()))
}

/// Non-focusable visual counterpart of a disabled `gpui_kit` `Input`: keeps the same box geometry,
/// border, dim background, value text and optional unit, while registering NO `track_focus`
/// and NO `tab_stop`, and swallowing left clicks so clicking it does not drop or move focus (K0228 T28).
pub(crate) fn disabled_input_box(
    input: &Entity<gpui_kit::component::input::InputState>,
    unit: Option<(SharedString, Pixels)>,
    bordered: bool,
    height: Pixels,
    cx: &App,
) -> Stateful<Div> {
    let value = input.read(cx).value().to_string();
    let id = ElementId::from(SharedString::from(format!("disabled-input-{}", input.entity_id().as_u64())));
    gpui_kit::component::form_controls::record(gpui_kit::component::form_controls::FormControl {
        kind: gpui_kit::component::form_controls::ControlKind::Text,
        focus: None,
        disabled: true,
        open: false,
        composing: None,
    });
    let mut box_el = h_flex()
        .id(id.clone())
        .w_full()
        .h(height)
        .items_center()
        .justify_between()
        .gap_1()
        .px(px(6.))
        .rounded(cx.theme().radius)
        .when(bordered, |d| d.bg(crate::palette::shade(0.0, 0.04)).border_1().border_color(cx.theme().input))
        .opacity(0.5)
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_sm()
                .text_color(rgb(TEXT))
                .child(value),
        );
    if let Some((label, width)) = unit {
        box_el = box_el.child(
            div()
                .flex_none()
                .min_w(width)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_sm()
                .text_color(rgb(TEXT_SECONDARY))
                .child(label),
        );
    }
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    {
        super::scenario::button_probe::record_disabled(&id);
        super::scenario::button_probe::record_disabled_input(input);
        box_el = super::scenario::button_probe::observe_control(box_el, id);
    }
    box_el
}

/// Forward Undo / Redo from a focused sidebar numeric spinner field to the document's history (K0180).
/// Without this, `gpui_component::input::Undo` takes Ctrl+Z / ⌘Z first, stepping the input's own text
/// history one character at a time ("50" -> "5") and re-applying "5" to the document via `InputEvent::Change`.
/// Skipped while composing with an IME, inside a modal or open dialog, during a slide show, or on a confirmation layer.
fn forward_sidebar_numeric_history(
    input: &Entity<gpui_kit::component::input::InputState>,
    editor: &WeakEntity<BaseEditor>,
    undo: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let composing = input.update(cx, |state, cx| {
        gpui_kit::EntityInputHandler::marked_text_range(state, window, cx).is_some_and(|r| !r.is_empty())
    });
    if composing {
        return false;
    }
    editor
        .update(cx, |this, cx| {
            if !this.has_document
                || this.show_running()
                || this.dialog_is_modal()
                || this.interaction_layer().is_confirmation()
                || (this.dialog.active && this.dialog.focus.as_ref().is_some_and(|f| f.contains_focused(window, cx)))
            {
                return false;
            }
            this.end_typed();
            if undo {
                this.undo(&crate::actions::Undo, window, cx);
            } else {
                this.redo(&crate::actions::Redo, window, cx);
            }
            true
        })
        .unwrap_or(false)
}

impl RenderOnce for TextField {
    fn render(mut self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let spinner_width = match (&self.spinner, &*_window) {
            (Some(sp), window) => {
                let unit_room = self.unit.as_ref().map_or(0., |(label, w)| f32::from(*w).max(dropdown_list::label_width(window, label, SPINNER_TEXT_SIZE)));
                let own = spinner_field_width(window, &sp.spec, unit_room, self.compact_spinner);
                self.width_like.as_ref().map_or(own, |(spec, room)| own.max(spinner_field_width(window, spec, *room, self.compact_spinner)))
            }
            _ => if self.compact_spinner { px(80.) } else { FIELD_WIDTH },
        };
        // A field with ▲▼ (a number) has no ✕, and takes all its text when it gets the focus: the number is typed over or stepped.
        let numeric = self.spinner.is_some();
        if (numeric || self.grouped) && !self.disabled {
            number_field::keep_in_region(&self.input, self.grouped, self.spinner.as_ref().map(|sp| sp.editor.clone()), _window, _cx);
        }
        let field_height = if ibis_office_base::touch_mode::now() { px(ibis_office_base::touch_mode::TOUCH_CONTROL_HEIGHT) } else { px(24.) };
        // (K0148 item 13: a tap outside the field that has the focus takes the focus off it and the soft keyboard goes.)
        if !self.disabled {
            crate::text_field_registry::note(&self.input, self.spinner.as_ref().map_or(crate::keyboard_kind::InputKind::Text, |sp| crate::keyboard_kind::for_spec(&sp.spec)), _window, _cx);
        }
        let press_state = (!self.disabled && self.select_on_focus).then(|| select_all_on_focus(&self.input, _window, _cx));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let probe_id = self.probe.map(str::to_string).or_else(|| self.trailing.as_ref().map(|t| format!("{}-field", t.id)));
        let trailing_button = self.trailing.take().map(|trailing| {
            guard_disabled_button(
                action_button(trailing.id).ghost().xsmall().w(px(24.)).h(px(24.)).px(px(0.))
                    .tooltip(trailing.tooltip)
                    .child(icon(trailing.icon, 18., if self.disabled { disabled_color() } else { rgb(ICON).into() }))
                    .on_click(move |_, window, cx| {
                        let clicked = trailing.clicked.clone();
                        let _ = trailing.editor.update(cx, |this, cx| clicked(this, window, cx));
                    }),
                self.disabled,
            )
        });
        let field: AnyElement = if self.disabled {
            let mut box_el = disabled_input_box(&self.input, self.unit.take(), true, field_height, _cx);
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            if let Some(sp) = self.spinner.as_ref() {
                let sp_id = ElementId::from(SharedString::from(format!("{}-box", sp.id)));
                super::scenario::button_probe::record_disabled(&sp_id);
                box_el = super::scenario::button_probe::observe_control(box_el, sp_id);
            }
            if let Some(button) = trailing_button {
                box_el = box_el.child(button);
            }
            box_el.into_any_element()
        } else {
            let mut input_el = gpui_kit::component::input::Input::new(&self.input).small().cleanable(clear_button_shown(self.clear, numeric)).disabled(false);
            // (K0148 item 1: with fingers a single-line field is `TOUCH_CONTROL_HEIGHT` high; the size's own is 24.)
            if ibis_office_base::touch_mode::now() { input_el = input_el.single_line_height(field_height); }
            // The unit ("pt", "%", "°") is drawn inside the field's box, after the text, so the field keeps its width
            // and the unit never wraps away from it. Its width is the room reserved for it (the same across a screen).
            let unit = self.unit.take().map(|(label, width)| {
                div().flex_none().min_w(width).overflow_hidden().whitespace_nowrap().text_sm().text_color(rgb(TEXT_SECONDARY)).child(label)
            });
            match (unit, trailing_button) {
                (Some(unit), Some(button)) => input_el = input_el.suffix(h_flex().items_center().gap_1().child(unit).child(button)),
                (Some(unit), None) => input_el = input_el.suffix(unit),
                (None, Some(button)) => input_el = input_el.suffix(button),
                (None, None) => {}
            }
            input_el.into_any_element()
        };
        let owner = Some(self.input.entity_id());
        if let Some(picker) = self.picker {
            let input = self.input.clone();
            let browse_disabled = self.disabled || cfg!(target_family = "wasm");
            let picker_id = picker.id.clone();
            let browse = guard_disabled_button(
                action_button(picker.id).label(crate::i18n::text("field.browse"))
                    .on_click(move |_, window, cx| {
                        let input = input.clone(); let filters = picker.filters.clone(); let selected = picker.selected.clone();
                        let _ = picker.editor.update(cx, |_, cx| {
                            let picked = cx.prompt_for_paths(PathPromptOptions { files: matches!(picker.mode, PathMode::File), directories: matches!(picker.mode, PathMode::Folder), filters, multiple: false, prompt: None });
                            cx.spawn_in(window, async move |this, cx| {
                                let Ok(Ok(Some(paths))) = picked.await else { return };
                                let Some(path) = paths.into_iter().next() else { return };
                                let _ = this.update_in(cx, |this, window, cx| {
                                    input.update(cx, |i, cx| i.set_value(path.to_string_lossy().into_owned(), window, cx));
                                    selected(this, path, window, cx); cx.notify();
                                });
                            }).detach();
                        });
                    }),
                browse_disabled,
            );
            #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
            let browse = div()
                .relative()
                .child(browse)
                .child(canvas(|_, _, _| (), move |b, _, _, _| super::scenario::button_probe::record_bounds(&picker_id, b)).absolute().inset_0())
                .into_any_element();
            #[cfg(not(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows))))]
            let _ = picker_id;
            let input_box = attach_single_line_ime_guards(
                div().flex_1().min_w_0().when_some(press_state.as_ref(), |d, st| d.on_mouse_down(MouseButton::Left, note_press(st))),
                &self.input,
            )
            .child(crate::text_field_registry::keep_field_focus_for(owner, field));
            return h_flex().gap_2().items_center().w_full().child(input_box).child(browse).into_any_element();
        }
        let Some(spinner) = self.spinner else {
            let element = match self.width {
                Some(w) => div().w(w).child(field).into_any_element(),
                None => field,
            };
            // Enter/Tab while the input method composes stay with the IME (K0169 R5, #380 T42).
            let element = attach_single_line_ime_guards(
                div().when(self.width.is_none(), |d| d.w_full()).when_some(self.width, |d, w| d.w(w)),
                &self.input,
            )
            .when_some(press_state.as_ref(), |d, st| d.on_mouse_down(MouseButton::Left, note_press(st)))
            .child(element)
            .into_any_element();
            // Scenario measurement of the box's outer edge (compare with a dropdown's right edge).
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            if let Some(key) = probe_id {
                let wrapper = div().relative().when_some(self.width, |d, w| d.w(w)).when(self.width.is_none(), |d| d.w_full());
                return crate::text_field_registry::keep_field_focus_for(owner, wrapper.child(element).child(canvas(|_, _, _| (), move |b, _, _, _| super::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0())).into_any_element();
            }
            return crate::text_field_registry::keep_field_focus_for(owner, element).into_any_element();
        };
        let FieldSpinner { id, spec, editor, on_step } = spinner;
        let disabled = self.disabled;
        let step_btn = |up: bool| {
            let input = self.input.clone();
            let editor = editor.clone();
            let on_step = on_step.clone();
            let (suffix, icon_name) = if up { ("up", "keyboard_arrow_up") } else { ("down", "keyboard_arrow_down") };
            let btn_id = format!("{id}-{suffix}");
            // K0169: spinner ▲▼ buttons are controlled via ↑/↓ inside the input and are excluded from Tab order
            // so a single Tab moves directly to the next input field (as in Office / standard spinboxes).
            let raw_btn = Button::new(SharedString::from(btn_id.clone()))
                .ghost()
                .xsmall()
                .w(px(18.))
                .h(px(12.))
                .px(px(0.))
                .tab_stop(false)
                .child(icon(icon_name, 12.0, if disabled { disabled_color() } else { rgb(ICON).into() }))
                .on_click(move |_, window, cx| {
                    let raw = input.read(cx).value().to_string();
                    let (current, unit) = split_number(&raw).unwrap_or((spec.empty_value(), String::new()));
                    let next = spec.step_value(current, up);
                    let formatted = format!("{}{unit}", spec.format_value(next));
                    // Each spinner click is an independent undo step, never merged with prior typing or adjacent clicks (K0180 U3, #365 T12).
                    editor.update(cx, |this, _| this.end_typed()).ok();
                    input.update(cx, |s, cx| s.set_value(formatted, window, cx));
                    let on_step = on_step.clone();
                    editor.update(cx, |this, cx| {
                        on_step(this, next, window, cx);
                        this.end_typed();
                    }).ok();
                    let ed = editor.clone();
                    cx.defer(move |cx| {
                        ed.update(cx, |this, _| this.end_typed()).ok();
                    });
                });
            let btn = if disabled { guard_disabled_button(raw_btn, true) } else { raw_btn.into_any_element() };
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            {
                return div()
                    .relative()
                    .child(btn)
                    .child(canvas(|_, _, _| (), move |b, _, _, _| super::scenario::button_probe::record_bounds(&btn_id, b)).absolute().inset_0())
                    .into_any_element();
            }
            #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
            btn
        };
        let (up_btn, down_btn) = (step_btn(true), step_btn(false));
        // ↑ and ↓ in the field are ▲ and ▼ (as the spin boxes of Office's dialogs: K0171 T16), within the range.
        let step_key = {
            let input = self.input.clone();
            let editor = editor.clone();
            let on_step = on_step.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let up = match event.keystroke.key.as_str() {
                    "up" => true,
                    "down" => false,
                    _ => return,
                };
                let m = &event.keystroke.modifiers;
                if disabled || m.shift || m.control || m.alt || m.platform {
                    return;
                }
                let raw = input.read(cx).value().to_string();
                let (current, unit) = split_number(&raw).unwrap_or((spec.empty_value(), String::new()));
                let next = spec.step_value(current, up);
                let formatted = format!("{}{unit}", spec.format_value(next));
                // Each ↑/↓ step is an independent undo step, never merged with prior typing or adjacent steps (K0180 U3, #365 T12).
                editor.update(cx, |this, _| this.end_typed()).ok();
                input.update(cx, |s, cx| s.set_value(formatted, window, cx));
                let on_step = on_step.clone();
                editor.update(cx, |this, cx| {
                    on_step(this, next, window, cx);
                    this.end_typed();
                }).ok();
                let ed = editor.clone();
                cx.defer(move |cx| {
                    ed.update(cx, |this, _| this.end_typed()).ok();
                });
                cx.stop_propagation();
            }
        };
        let undo_input = self.input.clone();
        let undo_editor = editor.clone();
        let redo_input = self.input.clone();
        let redo_editor = editor.clone();
        let numeric = attach_single_line_ime_guards(h_flex(), &self.input)
            .capture_action(move |_: &gpui_kit::component::input::Undo, window, cx| {
                if forward_sidebar_numeric_history(&undo_input, &undo_editor, true, window, cx) {
                    cx.stop_propagation();
                }
            })
            .capture_action(move |_: &gpui_kit::component::input::Redo, window, cx| {
                if forward_sidebar_numeric_history(&redo_input, &redo_editor, false, window, cx) {
                    cx.stop_propagation();
                }
            })
            .on_key_down(step_key)
            .gap_1()
            .items_center()
            .w(spinner_width).min_w(spinner_width).max_w(spinner_width).flex_none()
            .child(div().relative().flex_1().min_w(px(48.)).when_some(press_state.as_ref(), |d, st| d.on_mouse_down(MouseButton::Left, note_press(st))).child(field).map(|d| {
                // The scenarios read the box of a number field (K0148 item 1: 36 high with fingers).
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let d = { let key = format!("{id}-box"); d.child(canvas(|_, _, _| (), move |b, _, _, _| super::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0()) };
                d
            }))
            .child(v_flex().items_center().justify_center().child(up_btn).child(down_btn))
            .into_any_element();
        crate::text_field_registry::keep_field_focus_for(owner, numeric).into_any_element()
    }
}

gpui_kit::actions!(ibis_chrome, [InsertLiteralTab]);

/// Key context applied only to non-code multi-line [`TextAreaField`] wrappers so `Ctrl+Tab` inserts `\t` there
/// while keeping `Ctrl+Tab` as `WindowList` everywhere else (single-line fields, code editors, document canvas).
pub(crate) const MULTI_LINE_TAB_CONTEXT: &str = "MultiLineTabInput";

/// Shared multi-line text field (`text_area_field` / `text_area_field_fill`, K0169):
/// - By default, `Tab` / `Shift+Tab` move focus to the next / previous tab stop inside the active panel or dialog focus trap
///   (and `Ctrl+Tab` inserts a literal `\t`), while `IME` composition keeps `Tab` untouched.
/// - Code-editor fields (SQL / M query code) opt into indentation via `.tab_indents()`.
#[derive(IntoElement)]
pub struct TextAreaField {
    state: Entity<gpui_kit::component::input::TextareaState>,
    fill: bool,
    tab_indents: bool,
}

impl TextAreaField {
    /// Keep `Tab` / `Shift+Tab` as code indentation instead of focus navigation (used only by SQL / M code editors).
    pub fn tab_indents(mut self) -> Self {
        self.tab_indents = true;
        self
    }
}

impl RenderOnce for TextAreaField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut textarea = gpui_kit::component::input::Textarea::new(&self.state).small().cleanable(true);
        if self.fill {
            textarea = textarea.h(relative(1.));
        }
        let press_state = (!self.tab_indents).then(|| select_all_on_focus_textarea(&self.state, window, cx));
        let tab_state = self.state.clone();
        let shift_tab_state = self.state.clone();
        let ctrl_tab_state = self.state.clone();
        let key_state = self.state.clone();
        let tab_indents = self.tab_indents;
        let wrapper = div()
            .w_full()
            .when(self.fill, |d| d.h(relative(1.)))
            .when(!self.tab_indents, |d| d.key_context(MULTI_LINE_TAB_CONTEXT))
            .when_some(press_state.as_ref(), |d, st| d.on_mouse_down(MouseButton::Left, note_press(st)))
            .capture_action(move |_: &gpui_kit::component::input::IndentInline, window, cx| {
                if is_textarea_composing(&tab_state, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if !tab_indents {
                    cx.stop_propagation();
                    advance_tab_focus(false, window, cx);
                }
            })
            .capture_action(move |_: &gpui_kit::component::input::OutdentInline, window, cx| {
                if is_textarea_composing(&shift_tab_state, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if !tab_indents {
                    cx.stop_propagation();
                    advance_tab_focus(true, window, cx);
                }
            })
            .capture_action(move |_: &InsertLiteralTab, window, cx| {
                if is_textarea_composing(&ctrl_tab_state, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if !tab_indents {
                    ctrl_tab_state.update(cx, |s, cx| s.insert("\t", window, cx));
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            })
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" && is_textarea_composing(&key_state, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child(textarea);
        crate::text_field_registry::registered_textarea(self.state, wrapper)
    }
}

/// The multi-line form of [`text_field`] (the comments' field, form multi-line fields, AI panel: it grows with its text, Ctrl+Enter ends it):
/// the same small field filling its parent, with the ✕ inside that clears it. `Tab` / `Shift+Tab` move focus and `Ctrl+Tab` inserts `\t` (K0169).
pub fn text_area_field(state: &Entity<gpui_kit::component::input::TextareaState>) -> TextAreaField {
    TextAreaField { state: state.clone(), fill: false, tab_indents: false }
}

/// [`text_area_field`] that fills the height of its parent (the parent's height is definite): long text scrolls inside the field.
pub fn text_area_field_fill(state: &Entity<gpui_kit::component::input::TextareaState>) -> TextAreaField {
    TextAreaField { state: state.clone(), fill: true, tab_indents: false }
}


/// Content attribute for the single dropdown button: a standard text label or custom preview.
pub enum DropdownButtonContent {
    Label(SharedString),
    Custom(AnyElement),
}
impl From<SharedString> for DropdownButtonContent {
    fn from(value: SharedString) -> Self { Self::Label(value) }
}
impl From<String> for DropdownButtonContent {
    fn from(value: String) -> Self { Self::Label(value.into()) }
}
impl From<&str> for DropdownButtonContent {
    fn from(value: &str) -> Self { Self::Label(value.to_owned().into()) }
}
impl From<AnyElement> for DropdownButtonContent {
    fn from(value: AnyElement) -> Self { Self::Custom(value) }
}
/// The closed button shared by text, font and owner-drawn preview dropdowns.
pub fn dropdown_button(id: impl Into<ElementId>, content: impl Into<DropdownButtonContent>) -> Button {
    dropdown_button_state(id, content, false)
}
/// [`dropdown_button`] with the disabled state: the label and the arrow are drawn in the disabled colour.
pub(crate) fn dropdown_button_state(id: impl Into<ElementId>, content: impl Into<DropdownButtonContent>, disabled: bool) -> Button {
    let (a11y_label, content) = match content.into() {
        DropdownButtonContent::Label(label) => {
            let a11y = (!label.is_empty()).then(|| label.clone());
            (a11y, div().truncate().text_sm().when(disabled, |d| d.text_color(disabled_color())).child(label).into_any_element())
        }
        DropdownButtonContent::Custom(preview) => (None, preview),
    };
    let arrow: Hsla = if disabled { disabled_color() } else { rgb(ICON).into() };
    action_button(id).small().h(px(button_height())).w_full().bg(rgb(0xffffff))
        .when_some(a11y_label, |b, label| b.accessibility_label(label))
        .child(h_flex().w_full().min_w_0().items_center().justify_between().gap_2()
            .child(div().flex_1().min_w_0().overflow_hidden().child(content))
            .child(icon("arrow_drop_down",18.,arrow)))
}

pub fn font_dropdown(
    id: &'static str, current: &str, entries: Vec<MenuEntry>, index: usize,
    editor: &WeakEntity<BaseEditor>,
) -> AnyElement {
    FontDropdown::new(id,current,entries,index,editor).into_any_element()
}

#[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
ibis_tls::thread_local! {pub static DROPDOWN_LAYOUT: std::cell::RefCell<std::collections::HashMap<&'static str,(f32,bool)>> = Default::default();}
ibis_tls::thread_local! {
    /// The row height of each dropdown list last drawn ([`dropdown::Options::row_height`]), for the keyboard's scroll-to-row.
    static DROPDOWN_ROW_HEIGHTS: std::cell::RefCell<std::collections::HashMap<&'static str,f32>> = Default::default();
}
pub(crate) fn dropdown_row_height(id: &str) -> f32 {
    DROPDOWN_ROW_HEIGHTS.with(|h| h.borrow().get(id).copied()).unwrap_or(dropdown_list::row_height())
}
ibis_tls::thread_local! {
    static DROPDOWN_BUTTON_WIDTHS: std::cell::RefCell<std::collections::HashMap<&'static str,f32>> = Default::default();
    /// The bottom edge of each dropdown button last drawn: the list hangs below it and is cut to what is left of the window (K0086).
    static DROPDOWN_BUTTON_BOTTOMS: std::cell::RefCell<std::collections::HashMap<(gpui::WindowId,&'static str),f32>> = Default::default();
}
/// Render a dropdown button whose popup menu has a `✕`-clearable search TextField at the top,
/// keeps a fixed width and height (`x, y, w, h` unchanged when filtering), shows `"みつかりません"`
/// when 0 items match, and supports keyboard navigation (`↑`, `↓`, `PageUp`, `PageDown`, `Enter`)
/// plus an always-visible scrollbar when scrollable (#98, #103, #125, #126, #127).

#[derive(IntoElement)]
struct HoverDropdownTrigger{button:Button,group:&'static str,selected:bool}
impl gpui_kit::component::Selectable for HoverDropdownTrigger{fn selected(mut self,value:bool)->Self{self.selected=value;self.button=self.button.selected(value);self}fn is_selected(&self)->bool{self.selected}}
impl RenderOnce for HoverDropdownTrigger{fn render(self,_:&mut Window,_:&mut App)->impl IntoElement{div().opacity(if self.selected{1.}else{0.}).group_hover(self.group,|d|d.opacity(1.)).child(self.button)}}
fn render_dropdown(
    id: &'static str,
    button: Button,
    entries: Vec<MenuEntry>,
    entries_lazy: Option<Rc<dyn Fn(&BaseEditor) -> Vec<MenuEntry>>>,
    is_font_lazy: bool,
    single_select: bool,
    index: usize,
    editor: &WeakEntity<BaseEditor>,
    options: dropdown::Options,
    cx: &App,
) -> AnyElement {
    let static_items = Rc::new(flatten_menu_entries(&entries));
    let editor_open = editor.clone();
    let items_open = static_items.clone();
    let lazy_open = entries_lazy;
    let editor_content = editor.clone();
    // Which dropdown is open is read from the editor that owns this button (its own window), never from a state shared by windows.
    let is_open = editor.upgrade().is_some_and(|e|{let e=e.read(cx);e.toolbar_search_open==Some(id)&&e.toolbar_dropdown_instance.is_none_or(|(open_id,open_index)|open_id!=id||open_index==index)});
    let submenu_open = editor.upgrade().is_some_and(|e| e.read(cx).toolbar_search_submenu.as_ref().is_some_and(|s| s.dropdown_id == id));
    // Toolbar buttons (like `menu-search`) open downward (`Anchor::TopLeft` places the popup's top-left at the button's bottom-left);
    // bottom-bar buttons (like `sheet-list`) open upward (`Anchor::BottomLeft` places the popup's bottom-left at the button's top-left).
    let anchor = if id == "sheet-list" { Anchor::BottomLeft } else { Anchor::TopLeft };

    let popup = Popover::new(SharedString::from(format!("searchable-menu-{id}-{index}")))
        .appearance(false).p_0()
        .overlay_closable(!submenu_open)
        .anchor(anchor)
        .open(is_open);
    let popup=if let Some(group)=options.hover_reveal{popup.trigger(HoverDropdownTrigger{button,group,selected:is_open})}else{popup.trigger(button)};
    let popup=popup.on_open_change(move |open, window, cx| {
            editor_open
                .update(cx, |this, cx| {
                    this.toolbar_search_submenu = None;
                    if *open {this.toolbar_dropdown_instance=Some((id,index));}
                    else if this.toolbar_dropdown_instance==Some((id,index)) {this.toolbar_dropdown_instance=None;}
                    let input = this.ensure_toolbar_search_input(id, window, cx);
                    let scroll = this.ensure_toolbar_search_scroll(id);
                    if *open {
                        this.font_size_menu_open = false;
                        this.font_size_filtering = false;
                        this.font_size_selected = None;
                        this.toolbar_search_open = Some(id);
                        let items = if let Some(lazy) = &lazy_open {
                            let built = lazy(this);
                            let mut flat = flatten_menu_entries(&built);
                            if is_font_lazy {
                                dropdown::tag_font_items(&mut flat);
                            }
                            flat
                        } else if items_open.is_empty() {
                            this.searchable_menu_items_for(id)
                        } else {
                            (*items_open).clone()
                        };
                        // The menu search lists its history and a heading first: nothing is chosen until a key or the pointer does.
                        if id=="menu-search" {crate::menu_search_history::invalidate();}
                        // A mixed value (`Shown::Mixed`) selects nothing, so no row is highlighted either.
                        let initial=if id=="menu-search" || options.mixed {None} else {items.iter().position(|item|item.checked && item.enabled())
                            .or_else(||items.iter().position(|item|item.enabled()))};
                        this.toolbar_search_popup_items = Some((id, items));
                        this.toolbar_search_selected.insert(id, initial);
                        scroll.set_offset(Point::default());
                        // K0133 item 9: opened by a finger, a list with a search field does not take the focus into it (the soft keyboard would come up and move the window under the finger:
                        // the tap on a row then lands elsewhere); the toolbar's own search (`menu-search`) is the one list that is for typing.
                        let typing = id == "menu-search" || !ibis_office_base::touch_mode::now();
                        input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                            if typing {
                                state.focus(window, cx);
                            }
                        });
                    } else if this.toolbar_search_open == Some(id) {
                        this.toolbar_search_open = None;
                        this.toolbar_search_popup_items = None;
                        this.toolbar_search_selected.insert(id, None);
                    }
                    cx.notify();
                })
                .ok();
        })
        .content(move |_, window, cx| {
            let Some(ed) = editor_content.upgrade() else {
                return div().into_any_element();
            };
            let (input, scroll_handle, selected_idx) = ed.update(cx, |this, cx| {
                let input = this.ensure_toolbar_search_input(id, window, cx);
                let scroll = this.ensure_toolbar_search_scroll(id);
                let sel = this.toolbar_search_selected.get(id).copied().flatten();
                (input, scroll, sel)
            });
            let all_items: Vec<MenuItem> = if static_items.is_empty() {
                ed.read(cx).searchable_menu_items_for(id)
            } else {
                (*static_items).clone()
            };
            let button_width = DROPDOWN_BUTTON_WIDTHS.with(|widths| widths.borrow().get(id).copied()).unwrap_or(240.);
            let fixed_width = match options.width {
                dropdown::ListWidth::Button=>button_width.min(dropdown_list::MAX_WIDTH),
                dropdown::ListWidth::Fixed(w)=>f32::from(w).min(dropdown_list::MAX_WIDTH),
                dropdown::ListWidth::Content=>dropdown_list::content_width(&all_items,|item|menu_item_display_label(item).to_string(),|item| {
                    let label=menu_item_display_label(item);
                    let text_width=match &item.dropdown_content {
                        Some(dropdown::ItemContent::Font(family))=>crate::font_preview::get_or_render_preview(family,&label).map(|p|p.width).unwrap_or_else(||dropdown_list::label_width(window,&label,13.)),
                        _=>dropdown_list::label_width(window,&label,13.),
                    };
                    let submenu_extra = if item.submenu.is_some() { 20. } else { 0. };
                    text_width+68.+submenu_extra+item.shortcut.and_then(shown_shortcut).map_or(0.,|sc|dropdown_list::label_width(window,&sc,12.)+20.)
                },button_width),
            };
            // A window narrower than the list (a phone's): the list is as wide as the window lets a menu be.
            let fixed_width = crate::menu_bar::fitted_menu_width(fixed_width, f32::from(window.viewport_size().width));
            let row_h = options.row_height;
            DROPDOWN_ROW_HEIGHTS.with(|h| {h.borrow_mut().insert(id,row_h);});
            let mut avail_list_h = (f32::from(window.viewport_size().height) - crate::safe_area::keyboard_cover() - 214.0).max(224.0);
            // A button low in the window (a panel's field): the list is cut to the room below the button, so that the window does not push it up over the button.
            let below_button = DROPDOWN_BUTTON_BOTTOMS.with(|b| b.borrow().get(&(window.window_handle().window_id(),id)).copied()).map(|bottom| f32::from(window.viewport_size().height) - bottom - 66.0);
            if let Some(below) = below_button && id != "sheet-list" { avail_list_h = avail_list_h.min(below.max(4.0 * options.row_height)); }
            let spec = ed.read(cx).searchable_list_spec(id);
            let max_rows = spec.rows.unwrap_or_else(|| ((avail_list_h / row_h).floor() as usize).max(8));
            let visible_rows = all_items.len().clamp(1, max_rows);
            let fixed_list_height = (visible_rows as f32) * row_h;
            let show_search = options.search && (crate::settings_dialog::list_has_search(id, all_items.len()) || spec.always_search);
            #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
            DROPDOWN_LAYOUT.with(|m|{m.borrow_mut().insert(id,(fixed_width,show_search));});
            let query = if show_search {input.read(cx).value().to_string()} else {String::new()};
            let has_query = !query.trim().is_empty();
            let matched = if id == "menu-search" {
                menu_search_rows(&all_items, &query, &crate::menu_search_history::load(ed.read(cx).kind()))
            } else {
                filter_menu_items(&all_items, &query)
            };
            let reserve_left=options.checkmarks || all_items.iter().any(|i|i.icon.is_some()||i.swatch.is_some());
            let matched_len = matched.len();
            let first_enabled_idx = if has_query {
                matched.iter().position(|it| it.enabled())
            } else {
                matched.iter().position(|it| it.checked && it.enabled())
            };
            let active_highlight_idx = selected_idx.map(|i| i.min(matched_len.saturating_sub(1))).or(first_enabled_idx);
            let editor_for_rows = editor_content.clone();
            let input_for_rows = input.clone();

            let menu_focus=input.read(cx).focus_handle(cx);
            let outside_press = ed.clone();
            let surface_cell = ed.read(cx).dropdown_surface.clone();
            let row_bounds_map = ed.read(cx).toolbar_dropdown_row_bounds.clone();
            dropdown_list::surface().relative().left(options.offset_x).border_1().border_color(rgb(BORDER)).rounded(px(6.)).shadow_md()
                .child({let cell=surface_cell.clone();canvas(|_,_,_|(),move|bounds,_,_,_|cell.set(Some(bounds))).absolute().inset_0()})
                .map(|d| {
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    let d=d.child(super::scenario::button_probe::probe_child("dropdown-surface"));
                    d
                })
                // K0133 item 8: a finger's press outside the list only closes it (it does not reach what is under it: the page would take it for a tap and the soft keyboard would come up).
                // A mouse's click outside closes it as it did, and goes on to what is under it.
                .on_mouse_down_out(move |event, _, cx| {
                    let swallowed = outside_press.update(cx, |this, cx| {
                        if !this.finger_press() {
                            return false;
                        }
                        if this.toolbar_search_submenu.as_ref().is_some_and(|s| s.popup.read(cx).painted_bounds().contains(&event.position)) {
                            return false;
                        }
                        this.toolbar_search_submenu = None;
                        this.toolbar_search_open = None;
                        this.toolbar_dropdown_instance = None;
                        this.toolbar_search_popup_items = None;
                        this.toolbar_search_selected.insert(id, None);
                        cx.notify();
                        true
                    });
                    if swallowed {
                        cx.stop_propagation();
                    }
                })
                .when(!show_search, |d|d.track_focus(&menu_focus))
                .w(px(fixed_width))
                .on_mouse_down_stop()
                .when(show_search, |d| d.child(text_field(&input).full_width()))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(fixed_list_height))
                        .child(
                            dropdown_list::list(SharedString::from(format!("searchable-menu-list-{id}")), &scroll_handle)
                                .children(if matched.is_empty() {
                                    vec![
                                        div()
                                            .w_full()
                                            .h(px(28.))
                                            .px(px(8.))
                                            .flex()
                                            .items_center()
                                            .text_size(px(13.))
                                            .text_color(rgb(TEXT_SECONDARY))
                                            .child(crate::i18n::text("fix.menu.not-found"))
                                            .into_any_element(),
                                    ]
                                } else {
                                    matched
                                        .into_iter()
                                        .enumerate()
                                        .map(|(row_idx, item)| {
                                            if is_section_heading(&item) {
                                                return div()
                                                    .id((SharedString::from(format!("searchable-item-{id}")), row_idx))
                                                    .w_full()
                                                    .h(px(28.))
                                                    .px(px(6.))
                                                    .flex()
                                                    .flex_none()
                                                    .items_center()
                                                    .text_size(px(12.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(rgb(TEXT_SECONDARY))
                                                    .child(item.label.clone())
                                                    .on_mouse_down_stop()
                                                    .into_any_element();
                                            }
                                            let is_highlighted = active_highlight_idx == Some(row_idx);
                                            let enabled = item.enabled();
                                            let fg: Hsla = if enabled { rgb(TEXT).into() } else { disabled_color() };
                                            let label = menu_item_display_label(&item);
                                            let handler = item.handler.clone();
                                            let ed_click = editor_for_rows.clone();
                                            let input_click = input_for_rows.clone();

                                            let check_fg: Hsla = if let Some(c) = item.swatch {
                                                let r = ((c.0 >> 16) & 0xff) as f32 / 255.0;
                                                let g = ((c.0 >> 8) & 0xff) as f32 / 255.0;
                                                let b = (c.0 & 0xff) as f32 / 255.0;
                                                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                                                if luma < 0.45 { crate::palette::doc(0xffffff).into() } else { crate::palette::doc(0x1f1f1f).into() }
                                            } else {
                                                fg
                                            };
                                            let left_slot = div()
                                                .w(px(20.))
                                                .h(px(row_h))
                                                .flex_none()
                                                .rounded(px(0.))
                                                .when_some(item.swatch, |d, c| d.bg(crate::palette::doc(c.0)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .children(dropdown_list::checkmark(item.checked,options.checkmarks,check_fg))
                                                .when(!options.checkmarks || !item.checked, |d| {
                                                    if let Some(ic) = item.icon.filter(|i| !i.is_empty()) {
                                                        d.child(icon(ic, 16.0, check_fg))
                                                    } else {
                                                        d
                                                    }
                                                });

                                            let selected_row_bg = (single_select || options.checkmarks) && item.checked;
                                            let is_preview=matches!(&item.dropdown_content,Some(dropdown::ItemContent::Palette(_)|dropdown::ItemContent::Custom(_)));
                                            let label_el=match &item.dropdown_content {
                                                Some(dropdown::ItemContent::Font(family))=>dropdown::font_item(family,label.clone(),fg),
                                                Some(dropdown::ItemContent::Palette(colors))=>dropdown::color_palette_item(colors),
                                                Some(dropdown::ItemContent::Custom(render))=>render(),
                                                None=>div().flex_1().truncate().text_size(px(13.)).text_color(fg).child(label.clone()).into_any_element(),
                                            };
                                            // K0133 item 9: a row that cannot be chosen (a style the document does not have) is dim whatever it draws (a sample of the style, a font): it looked as the others
                                            // and a tap on it did nothing.
                                            let label_el=if enabled {label_el} else {div().flex_1().min_w_0().opacity(0.4).child(label_el).into_any_element()};

                                            let row_id=ElementId::from((SharedString::from(format!("searchable-item-{id}")),row_idx));
                                            let keeps_open=item.id==MENU_SEARCH_HISTORY_ITEM;
                                            let has_submenu = item.submenu.is_some();
                                            let activate=move |_: &ClickEvent,window:&mut Window,cx:&mut App| {
                                                if let Some(h)=handler.as_ref().filter(|_|enabled) {
                                                    if keeps_open {
                                                        // A lately searched string goes into the field; the list stays open.
                                                        let owner=ed_click.clone();let h=h.clone();window.defer(cx,move|w,cx|{owner.update(cx,|e,cx|h(e,w,cx)).ok();});
                                                        return;
                                                    }
                                                    if id=="menu-search" {
                                                        let typed=input_click.read(cx).value().to_string();
                                                        ed_click.update(cx,|this,_|this.record_menu_search(&typed)).ok();
                                                    }
                                                    input_click.update(cx,|s,cx|s.set_value("",window,cx));
                                                    ed_click.update(cx,|this,cx| {
                                                        this.toolbar_search_submenu=None;
                                                        this.toolbar_search_open=None;this.toolbar_dropdown_instance=None;this.toolbar_search_popup_items=None;
                                                        this.toolbar_search_selected.insert(id,None);cx.notify();
                                                    }).ok();
                                                    let owner=ed_click.clone();let h=h.clone();window.defer(cx,move|w,cx|{owner.update(cx,|e,cx|dispatch(&h,e,w,cx)).ok();});
                                                }
                                            };
                                            let has_left=reserve_left;
                                            if has_submenu {
                                                let item_id = item.id;
                                                let row_bounds: Rc<std::cell::Cell<Bounds<Pixels>>> = Default::default();
                                                let written = row_bounds.clone();
                                                let written_map = row_bounds_map.clone();
                                                let ed_hover = editor_for_rows.clone();
                                                let item_hover = item.clone();
                                                let bounds_hover = row_bounds.clone();
                                                let ed_sub_click = editor_for_rows.clone();
                                                let item_sub_click = item.clone();
                                                let bounds_sub_click = row_bounds.clone();
                                                let row = dropdown_list::option(row_id.clone(), selected_row_bg, is_highlighted, enabled)
                                                    .relative()
                                                    .child(canvas(|_, _, _| (), move |b, _, _, _| {
                                                        written.set(b);
                                                        written_map.borrow_mut().insert((id, item_id), b);
                                                    }).absolute().inset_0())
                                                    .when(has_left, |d| d.child(left_slot))
                                                    .child(label_el)
                                                    .child(icon("chevron_right", 14.0, fg))
                                                    .on_hover(move |hovered, window, cx| {
                                                        if *hovered && enabled && !ibis_office_base::touch_mode::now() {
                                                            let bounds = bounds_hover.get();
                                                            let item_c = item_hover.clone();
                                                            let _ = ed_hover.update(cx, |this, cx| {
                                                                this.toolbar_search_selected.insert(id, Some(row_idx));
                                                                let already = this.toolbar_search_submenu.as_ref().is_some_and(|s| s.dropdown_id == id && s.item_id == item_c.id);
                                                                if !already {
                                                                    this.open_toolbar_search_submenu(id, &item_c, bounds, false, window, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .on_mouse_down_stop()
                                                    .on_click(move |_, window, cx| {
                                                        if !enabled {
                                                            return;
                                                        }
                                                        let bounds = bounds_sub_click.get();
                                                        let item_c = item_sub_click.clone();
                                                        let _ = ed_sub_click.update(cx, |this, cx| {
                                                            this.toolbar_search_selected.insert(id, Some(row_idx));
                                                            this.open_toolbar_search_submenu(id, &item_c, bounds, false, window, cx);
                                                        });
                                                    });
                                                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                                let row = super::scenario::button_probe::observe_control(row, row_id);
                                                row.into_any_element()
                                            } else if is_preview {
                                                let tooltip=item.label.clone();
                                                let row_bounds:Rc<std::cell::Cell<Bounds<Pixels>>>=Default::default();
                                                let written=row_bounds.clone();
                                                let ed_hover_close = editor_for_rows.clone();
                                                let row=dropdown_list::option(row_id.clone(),selected_row_bg,is_highlighted,enabled).h(px(row_h));
                                                // A picture of the item (Custom): its name is at the left of the row; a palette's is by the pointer.
                                                let row=if matches!(&item.dropdown_content,Some(dropdown::ItemContent::Custom(_))) {
                                                    row.tooltip(move|w,cx|dropdown::left_tooltip(tooltip.clone(),row_bounds.clone())(w,cx))
                                                } else {
                                                    row.tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w,cx))
                                                };
                                                let row=row
                                                    .child(canvas(|_,_,_|(),move|b,_,_,_|written.set(b)).absolute().inset_0())
                                                    .child(h_flex().w_full().min_w_0().items_center().gap(px(6.)).when(has_left,|d|d.child(left_slot)).child(label_el))
                                                    .on_hover(move |hovered, window, cx| {
                                                        if *hovered && !ibis_office_base::touch_mode::now() {
                                                            let _ = ed_hover_close.update(cx, |this, cx| {
                                                                if this.toolbar_search_submenu.as_ref().is_some_and(|s| s.dropdown_id == id) {
                                                                    this.close_toolbar_search_submenu(false, window, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .on_mouse_down_stop().on_click(activate);
                                                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                                let row=super::scenario::button_probe::observe_control(row,row_id);
                                                row.into_any_element()
                                            } else {
                                                let ed_hover_close = editor_for_rows.clone();
                                                let shortcut=item.shortcut.and_then(shown_shortcut);
                                                // The place of a command that was searched for (`note`) is cut when the row is too short for both, not the command's name.
                                                let shortcut_width=shortcut.as_ref().map_or(0.,|sc|dropdown_list::label_width(window,sc,12.)+6.);
                                                let name_width=(item.note.is_some() && item.dropdown_content.is_none()).then(||(dropdown_list::label_width(window,&label,13.)+1.).min((fixed_width-68.-shortcut_width).max(0.)));
                                                let label_el=match name_width {
                                                    Some(w)=>div().relative().flex_none().w(px(w)).flex().child(label_el).child(canvas(|_,_,_|(),move|b,_,_,_| {
                                                        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                                        super::scenario::button_probe::record_bounds(&format!("searchable-name-{row_idx}"), b);
                                                        #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
                                                        let _ = (b,row_idx);
                                                    }).absolute().inset_0()).into_any_element(),
                                                    None=>label_el,
                                                };
                                                let row=dropdown_list::option(row_id.clone(),selected_row_bg,is_highlighted,enabled)
                                                    .when(has_left,|d|d.child(left_slot)).child(label_el)
                                                    .when_some(shortcut,|d,sc|d.child(div().text_size(px(12.)).text_color(rgb(TEXT_SECONDARY)).child(sc)))
                                                    .when_some(item.note.clone(),|d,note|d.child(div().map(|d|if name_width.is_some() {d.flex_1().min_w_0().truncate().text_right()} else {d.flex_none()}).ml(px(8.)).text_size(px(12.)).text_color(rgb(TEXT_SECONDARY)).child(note)))
                                                    .on_hover(move |hovered, window, cx| {
                                                        if *hovered && !ibis_office_base::touch_mode::now() {
                                                            let _ = ed_hover_close.update(cx, |this, cx| {
                                                                if this.toolbar_search_submenu.as_ref().is_some_and(|s| s.dropdown_id == id) {
                                                                    this.close_toolbar_search_submenu(false, window, cx);
                                                                }
                                                            });
                                                        }
                                                    })
                                                    .on_mouse_down_stop().on_click(activate);
                                                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                                let row=super::scenario::button_probe::observe_control(row,row_id);
                                                row.into_any_element()
                                            }
                                        })
                                        .collect()
                                }),
                        )
                        .child(always_visible_scrollbar_overlay(
                            SharedString::from(format!("searchable-menu-scrollbar-{id}")),
                            scroll_handle,
                            Some((fixed_list_height, (matched_len as f32) * row_h)),
                        )),
                )
                .into_any_element()
        })
        .into_any_element();
    div().relative().child(popup).child(canvas(|_,_,_|(),move |bounds,_,window,_| {
        DROPDOWN_BUTTON_WIDTHS.with(|widths| {widths.borrow_mut().insert(id,f32::from(bounds.size.width));});
        DROPDOWN_BUTTON_BOTTOMS.with(|b| {b.borrow_mut().insert((window.window_handle().window_id(),id),f32::from(bounds.bottom()));});
    }).absolute().inset_0()).into_any_element()
}

/// The shared radio indicator, matching the Go To Special panel.
pub(crate) fn radio_dot(selected: bool) -> Div {
    radio_dot_state(if selected { RadioState::On } else { RadioState::Off })
}

/// The state of a radio button: chosen, not chosen, or (the objects differ, `Shown::Mixed`) none of the group is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RadioState { On, Off, Mixed }
impl RadioState {
    /// The state of the radio for `value` of a group whose objects have `shown`: chosen only when all objects have `value`;
    /// `Mixed` for every radio of the group when they differ.
    pub(crate) fn of<V: PartialEq>(shown: &Shown<V>, value: &V) -> Self {
        match shown { Shown::One(v) if v == value => Self::On, Shown::Mixed => Self::Mixed, _ => Self::Off }
    }
}

/// The radio indicator for a state: `Mixed` is a grey filled circle with a middle dot in it.
fn radio_dot_state(state: RadioState) -> Div {
    if state == RadioState::Mixed {
        return div().size(px(14.)).rounded(px(7.)).border_1().border_color(rgb(0x888888)).bg(rgb(0xdadce0))
            .flex().flex_none().items_center().justify_center()
            .child(div().size(px(4.)).rounded(px(2.)).bg(rgb(0x5f6368)));
    }
    let selected = state == RadioState::On;
    div().size(px(14.)).rounded(px(7.)).border_1()
        .border_color(if selected { rgb(PRIMARY_BUTTON_BG) } else { rgb(0x888888) })
        .flex().flex_none().items_center().justify_center()
        .when(selected, |d| d.child(div().size(px(8.)).rounded(px(4.)).bg(rgb(PRIMARY_BUTTON_BG))))
}

#[derive(IntoElement)]
struct FormControlMarker(bool);
impl RenderOnce for FormControlMarker {fn render(self,_:&mut Window,_:&mut App)->impl IntoElement {gpui_kit::component::form_controls::other(self.0,false);div().absolute().size_0()}}

/// A radio indicator and its label are one indivisible item, including in a flow group.
/// The group owns placement; the button owns appearance and the caller owns selection.
pub fn radio_button(
    id: impl Into<ElementId>,
    selected: bool,
    disabled: bool,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    radio_button_state(id, if selected { RadioState::On } else { RadioState::Off }, disabled, label, on_click)
}

/// A radio button of a group that edits several objects: chosen when all have `value`; none of the group is chosen (the grey
/// filled circle with a middle dot) when they differ. The state comes from the one `Shown`.
pub fn radio_button_shown<V: PartialEq>(
    id: impl Into<ElementId>,
    shown: &Shown<V>,
    value: &V,
    disabled: bool,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    radio_button_state(id, RadioState::of(shown, value), disabled, label, on_click)
}

fn radio_button_state(
    id: impl Into<ElementId>,
    state: RadioState,
    disabled: bool,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    let selected = state == RadioState::On;
    let label = label.into();
    let id: ElementId = id.into();
    let part_id = id.clone();
    let control = h_flex().id(id.clone()).role(gpui_kit::Role::RadioButton).aria_label(label.clone())
        .aria_toggled(if selected { gpui_kit::Toggled::True } else { gpui_kit::Toggled::False }).flex_none().items_center().gap_2()
        .py(px(3.)).px_1().min_h(hit_height()).rounded(px(3.)).whitespace_nowrap()
        .when(disabled, |d| d.opacity(0.45))
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(rgb(0xedf2f7))).on_click(keyboard::pressed_by_space(on_click)))
        .child(FormControlMarker(disabled))
        .child(radio_dot_state(state))
        .child(div().text_sm().child(label));
    // The scenario tests press it by its rendered bounds.
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let control = {
        super::scenario::button_probe::record_toggle(&id, selected, disabled, true);
        super::scenario::button_probe::observe_control(control, id)
    };
    keyboard::keyboard_part(control, part_id, disabled)
}

/// Layout of a shared radio group. Flow wraps between buttons, never inside a label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadioGroupLayout {
    Flow,
    #[default]
    Column,
}

/// One choice inside a roving [`RadioGroup`] (K0228 T04/T26: arrow keys move selection and focus; only one item is a Tab stop).
struct RadioChoice {
    id: ElementId,
    selected: bool,
    disabled: bool,
    label: SharedString,
    on_click: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

/// Radio group container. Use `.layout(RadioGroupLayout::Flow)` for wrapping rows;
/// the default is one button per row. Children may include panel bounds markers.
/// Adding items via `.choice(...)` enables WAI-ARIA roving tabindex and arrow-key navigation.
#[derive(IntoElement)]
pub struct RadioGroup {
    base: Div,
    layout: RadioGroupLayout,
    choices: Vec<RadioChoice>,
}

pub fn radio_group() -> RadioGroup {
    RadioGroup { base: div(), layout: RadioGroupLayout::Column, choices: Vec::new() }
}

impl RadioGroup {
    pub fn layout(mut self, layout: RadioGroupLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Add a radio choice participating in roving tabindex and arrow-key navigation (Up/Down/Left/Right/Home/End).
    pub fn choice(
        mut self,
        id: impl Into<ElementId>,
        selected: bool,
        disabled: bool,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.choices.push(RadioChoice {
            id: id.into(),
            selected,
            disabled,
            label: label.into(),
            on_click: Rc::new(on_click),
        });
        self
    }
}

impl ParentElement for RadioGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl RenderOnce for RadioGroup {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut container = self.base.flex().gap_0p5().map(|d| match self.layout {
            RadioGroupLayout::Flow => d.flex_row().flex_wrap().items_center(),
            RadioGroupLayout::Column => d.flex_col().items_stretch(),
        });
        if !self.choices.is_empty() {
            let roving = self.choices.iter().position(|c| c.selected && !c.disabled)
                .or_else(|| self.choices.iter().position(|c| !c.disabled));
            let handles: Vec<FocusHandle> = self.choices.iter().map(|c| keyboard::handle_of(&c.id, window, cx)).collect();
            let enabled: Vec<bool> = self.choices.iter().map(|c| !c.disabled).collect();
            let clicks: Vec<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> = self.choices.iter().map(|c| c.on_click.clone()).collect();
            for (i, c) in self.choices.drain(..).enumerate() {
                let click = c.on_click.clone();
                let btn = radio_button(c.id, c.selected, c.disabled, c.label, move |e, w, cx| click(e, w, cx))
                    .tab_stop(Some(i) == roving);
                container = container.child(btn);
            }
            container = container.on_key_down(move |e: &KeyDownEvent, window, cx| {
                let m = &e.keystroke.modifiers;
                if m.control || m.alt || m.platform {
                    return;
                }
                let Some(current) = handles.iter().position(|h| h.is_focused(window)) else {
                    return;
                };
                let target = match e.keystroke.key.as_str() {
                    "left" | "up" => (0..current).rev().find(|&i| enabled[i])
                        .or_else(|| (current + 1..enabled.len()).rev().find(|&i| enabled[i])),
                    "right" | "down" => (current + 1..enabled.len()).find(|&i| enabled[i])
                        .or_else(|| (0..current).find(|&i| enabled[i])),
                    "home" => enabled.iter().position(|&on| on),
                    "end" => enabled.iter().rposition(|&on| on),
                    _ => return,
                };
                cx.stop_propagation();
                let Some(target) = target else { return };
                if target == current {
                    return;
                }
                handles[target].focus(window, cx);
                let synthetic = ClickEvent::Keyboard(gpui_kit::KeyboardClickEvent { button: KeyboardButton::Space, bounds: Bounds::default() });
                (clicks[target])(&synthetic, window, cx);
            });
        }
        container
    }
}

/// The least height of a row that takes a press (a check box, a radio button): with fingers a finger's size (K0113 D, "当たりだけ": what is drawn is as it was, the row around it is
/// the place that takes the press and does not overlap its neighbours), with a mouse none.
pub fn hit_height() -> Pixels {
    px(ibis_office_base::touch_mode::control_size(0.))
}

/// Shared checkbox indicator square with primary button blue (`PRIMARY_BUTTON_BG`) border and fill when checked (#106, #150).
#[allow(dead_code)]
pub fn checkbox_box(checked: bool) -> Div {
    div()
        .w(px(14.))
        .h(px(14.))
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(PRIMARY_BUTTON_BG))
        .bg(if checked { rgb(PRIMARY_BUTTON_BG) } else { rgb(0xffffff) })
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .when(checked, |d| d.child(icon("check", 12.0, rgb(0xffffff).into())))
}

/// Shared left-aligned borderless checkbox row (#106, K0228).
/// All checkboxes across the app go through `checkbox_button_state` so keyboard focus, Space-only toggle (Enter ignored),
/// disabled focus/tab-stop exclusion, and scenario probes stay unified in ONE place.
#[allow(dead_code)]
pub fn checkbox_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    checkbox_button_state(id, label.into(), None, checked, false, disabled, on_click)
}

/// Shared checkbox bound to [`Shown<bool>`] (supports `Shown::Mixed` indeterminate dash, K0228).
pub fn checkbox_button_shown(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shown: &Shown<bool>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    let (checked, indeterminate) = match shown {
        Shown::One(on) => (*on, false),
        Shown::Mixed => (false, true),
        Shown::None => (false, false),
    };
    checkbox_button_state(id, label.into(), None, checked, indeterminate, disabled, on_click)
}

/// Shared compact checkbox with an accessibility label and no visible text (for table cells / select-all headers, K0228).
pub fn checkbox_button_a11y(
    id: impl Into<ElementId>,
    accessibility_label: impl Into<SharedString>,
    shown: &Shown<bool>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    let (checked, indeterminate) = match shown {
        Shown::One(on) => (*on, false),
        Shown::Mixed => (false, true),
        Shown::None => (false, false),
    };
    checkbox_button_state(id, SharedString::default(), Some(accessibility_label.into()), checked, indeterminate, disabled, on_click)
}

fn checkbox_button_state(
    id: impl Into<ElementId>,
    label: SharedString,
    accessibility_label: Option<SharedString>,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> keyboard::KeyboardPart {
    let id: ElementId = id.into();
    let part_id = id.clone();
    #[cfg_attr(not(all(feature="scenarios",any(target_os="macos",target_os="linux",windows))),allow(unused_variables))]
    let probe_id = id.clone();
    let aria = accessibility_label.unwrap_or_else(|| label.clone());
    let has_label = !label.is_empty();
    let indicator = if indeterminate {
        checkbox_box(false).child(div().w(px(8.)).h(px(2.)).bg(rgb(PRIMARY_BUTTON_BG)))
    } else {
        checkbox_box(checked)
    };
    let control = h_flex()
        .id(id).role(gpui_kit::Role::CheckBox).aria_label(aria)
        .aria_toggled(if indeterminate { gpui_kit::Toggled::Mixed } else if checked { gpui_kit::Toggled::True } else { gpui_kit::Toggled::False })
        .when(has_label, |d| d.gap(px(8.)))
        .py(px(3.))
        .px(px(4.))
        .min_h(hit_height())
        .rounded(px(4.))
        .items_center()
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(crate::palette::shade(0.0, 0.05)))
                .on_click(keyboard::pressed_by_space(on_click))
        })
        .when(disabled, |d| d.opacity(0.5))
        .child(FormControlMarker(disabled))
        .child(div().flex_none().child(indicator))
        // The words wrap in the room there is (a long language, a narrow window) rather than run past the box: they take the width the control has and no more.
        .when(has_label, |d| d.child(div().flex_shrink_1().min_w_0().text_sm().text_color(rgb(TEXT)).child(label)));
    let control = control.max_w_full().min_w_0();
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let control = {
        super::scenario::button_probe::record_toggle(&probe_id, checked, disabled, false);
        super::scenario::button_probe::observe_control(control, probe_id)
    };
    keyboard::keyboard_part(control, part_id, disabled)
}

/// The colour of the chrome's text, for panels.
pub fn text_secondary() -> Hsla {
    rgb(TEXT_SECONDARY).into()
}
/// The colour of the text and the icons of a control.
pub fn text_primary() -> Hsla {
    rgb(TEXT).into()
}

/// A pressed-state background, for panels.
#[allow(dead_code)]
pub(crate) fn pressed() -> Hsla {
    rgb(0xd3e3fd).into()
}

/// Shared 4-button horizontal alignment group for toolbars (`[Left | Center | Right | ▼]`).
pub fn align_h_toolbar_items(
    current: Option<ibis_doc_model::TextAlign>,
    enabled: bool,
    on_left: Handler,
    on_center: Handler,
    on_right: Handler,
    menu: Vec<MenuEntry>,
) -> [ToolItem; 4] {
    align_h_toolbar_items_with_id("align", current, enabled, on_left, on_center, on_right, menu)
}

/// Shared 4-button horizontal alignment group for toolbars (`[Left | Center | Right | ▼]`) with custom dropdown id.
pub fn align_h_toolbar_items_with_id(
    dropdown_id: &'static str,
    current: Option<ibis_doc_model::TextAlign>,
    enabled: bool,
    on_left: Handler,
    on_center: Handler,
    on_right: Handler,
    menu: Vec<MenuEntry>,
) -> [ToolItem; 4] {
    let mut left = ToolButton::new("align-left", "format_align_left", "_shell.align-left")
        .segment(SegmentRounding::Left)
        .on(current == Some(ibis_doc_model::TextAlign::Left))
        .disabled(!enabled);
    left.handler = enabled.then_some(on_left);
    let mut center = ToolButton::new("align-center", "format_align_center", "_shell.align-center")
        .segment(SegmentRounding::Middle)
        .on(current == Some(ibis_doc_model::TextAlign::Center))
        .disabled(!enabled);
    center.handler = enabled.then_some(on_center);
    let mut right = ToolButton::new("align-right", "format_align_right", "_shell.align-right")
        .segment(SegmentRounding::Middle)
        .on(current == Some(ibis_doc_model::TextAlign::Right))
        .disabled(!enabled);
    right.handler = enabled.then_some(on_right);
    [
        left.into(),
        center.into(),
        right.into(),
        ToolButton::dropdown(dropdown_id, "_shell.horizontal-alignment")
            .segment(SegmentRounding::Right)
            .disabled(!enabled)
            .menu(menu)
            .into(),
    ]
}

/// The ids of the reading-order buttons (Word's `ParagraphFormat.ReadingOrder`, PowerPoint's `ParagraphFormat.TextDirection`), the same on the document and slide screens.
pub const READING_ORDER_LEFT_TO_RIGHT: &str = "set-reading-order-left-to-right";
pub const READING_ORDER_RIGHT_TO_LEFT: &str = "set-reading-order-right-to-left";

/// Shared 2-button reading order group for toolbars (`[Left-to-Right | Right-to-Left]`): the paragraph's direction. `right_to_left` is the paragraph's now (`None` when none is selected).
pub fn reading_order_toolbar_items(right_to_left: Option<bool>, enabled: bool, on_left_to_right: Handler, on_right_to_left: Handler) -> [ToolItem; 2] {
    let mut ltr = ToolButton::new(READING_ORDER_LEFT_TO_RIGHT, "format_textdirection_l_to_r", "_shell.left-to-right-text-direction")
        .segment(SegmentRounding::Left)
        .on(right_to_left == Some(false))
        .disabled(!enabled);
    ltr.handler = enabled.then_some(on_left_to_right);
    let mut rtl = ToolButton::new(READING_ORDER_RIGHT_TO_LEFT, "format_textdirection_r_to_l", "_shell.right-to-left-text-direction")
        .segment(SegmentRounding::Right)
        .on(right_to_left == Some(true))
        .disabled(!enabled);
    rtl.handler = enabled.then_some(on_right_to_left);
    [ltr.into(), rtl.into()]
}

/// The ids of the reading-order lines of the menus (the same two commands as the toolbar buttons above; K0129 T71), the same on the document and slide screens.
pub const READING_ORDER_MENU_LEFT_TO_RIGHT: &str = "paragraph.reading-order-left-to-right";
pub const READING_ORDER_MENU_RIGHT_TO_LEFT: &str = "paragraph.reading-order-right-to-left";

/// The two menu lines for the paragraph's direction (`Left-to-Right`, `Right-to-Left`), shared by the screens' Format menus. `right_to_left` is the paragraph's now.
pub fn reading_order_menu_items(right_to_left: Option<bool>, enabled: bool, on_left_to_right: Handler, on_right_to_left: Handler) -> [MenuEntry; 2] {
    [
        MenuItem::new(READING_ORDER_MENU_LEFT_TO_RIGHT, crate::i18n::text("_shell.left-to-right-text-direction"))
            .icon("format_textdirection_l_to_r")
            .checked(right_to_left == Some(false))
            .disabled(!enabled)
            .on(move |e, w, cx| on_left_to_right(e, w, cx))
            .into(),
        MenuItem::new(READING_ORDER_MENU_RIGHT_TO_LEFT, crate::i18n::text("_shell.right-to-left-text-direction"))
            .icon("format_textdirection_r_to_l")
            .checked(right_to_left == Some(true))
            .disabled(!enabled)
            .on(move |e, w, cx| on_right_to_left(e, w, cx))
            .into(),
    ]
}

/// Shared 4-button vertical alignment group for toolbars (`[Top | Middle | Bottom | ▼]`).
pub fn align_v_toolbar_items(
    current: Option<ibis_doc_model::VerticalAnchor>,
    enabled: bool,
    on_top: Handler,
    on_middle: Handler,
    on_bottom: Handler,
    menu: Vec<MenuEntry>,
) -> [ToolItem; 4] {
    align_v_toolbar_items_with_ids(["valign-top", "valign-center", "valign-bottom", "vertical-align"], current, enabled, on_top, on_middle, on_bottom, menu)
}

/// Shared 4-button vertical alignment group for toolbars (`[Top | Middle | Bottom | ▼]`) with custom dropdown id.
pub fn align_v_toolbar_items_with_id(
    dropdown_id: &'static str,
    current: Option<ibis_doc_model::VerticalAnchor>,
    enabled: bool,
    on_top: Handler,
    on_middle: Handler,
    on_bottom: Handler,
    menu: Vec<MenuEntry>,
) -> [ToolItem; 4] {
    align_v_toolbar_items_with_ids(["valign-top", "valign-center", "valign-bottom", dropdown_id], current, enabled, on_top, on_middle, on_bottom, menu)
}

fn align_v_toolbar_items_with_ids(
    ids: [&'static str; 4],
    current: Option<ibis_doc_model::VerticalAnchor>,
    enabled: bool,
    on_top: Handler,
    on_middle: Handler,
    on_bottom: Handler,
    menu: Vec<MenuEntry>,
) -> [ToolItem; 4] {
    let mut top = ToolButton::new(ids[0], "vertical_align_top", "docx.cell.valign-top")
        .segment(SegmentRounding::Left)
        .on(current == Some(ibis_doc_model::VerticalAnchor::Top))
        .disabled(!enabled);
    top.handler = enabled.then_some(on_top);
    let mut middle = ToolButton::new(ids[1], "vertical_align_center", "docx.cell.valign-center")
        .segment(SegmentRounding::Middle)
        .on(current == Some(ibis_doc_model::VerticalAnchor::Middle))
        .disabled(!enabled);
    middle.handler = enabled.then_some(on_middle);
    let mut bottom = ToolButton::new(ids[2], "vertical_align_bottom", "docx.cell.valign-bottom")
        .segment(SegmentRounding::Middle)
        .on(current == Some(ibis_doc_model::VerticalAnchor::Bottom))
        .disabled(!enabled);
    bottom.handler = enabled.then_some(on_bottom);
    [
        top.into(),
        middle.into(),
        bottom.into(),
        ToolButton::dropdown(ids[3], "_shell.vertical-alignment")
            .segment(SegmentRounding::Right)
            .disabled(!enabled)
            .menu(menu)
            .into(),
    ]
}


pub fn panel_font_dropdown(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, cx: &Context<BaseEditor>) -> AnyElement {
    panel_font_dropdown_applying(id, input, cx, |_, _, _, _| {})
}
/// [`panel_font_dropdown`] that also calls `picked` with the font chosen, for a pane that applies it at once (no 設定 button).
pub(crate) fn panel_font_dropdown_applying(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, cx: &Context<BaseEditor>,
    picked: impl Fn(&mut BaseEditor, &str, &mut Window, &mut Context<BaseEditor>) + Clone + 'static) -> AnyElement {
    font_dropdown_in_pane(id, input, cx, picked, false)
}
/// A pane font dropdown whose list is grouped "used in this file" / "all" (`include_all`; false lists only the used fonts).
pub(crate) fn panel_document_font_dropdown(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, used: &[String], include_all: bool,
    cx: &Context<BaseEditor>, picked: impl Fn(&mut BaseEditor, &str, &mut Window, &mut Context<BaseEditor>) + Clone + 'static) -> AnyElement {
    synced_field::require_registered(input);
    #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
    super::scenario::button_probe::record_input(input);
    let current=input.read(cx).value().to_string(); let field=input.clone();
    let entries=crate::font_list::build_grouped_font_menu_entries(id,used,include_all,Some(&current),move |name,e,w,cx| {
        field.update(cx,|i,cx|i.set_value(name.to_string(),w,cx));picked(e,name,w,cx);cx.notify();
    });
    FontDropdown::new(id,&current,entries,0,&cx.weak_entity()).fill_width().into_any_element()
}
/// The font dropdown of [`font_dropdown_row`]: the button fills the row's control cell (up to [`FONT_DROPDOWN_WIDTH`]).
fn font_dropdown_in_pane(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, cx: &Context<BaseEditor>,
    picked: impl Fn(&mut BaseEditor, &str, &mut Window, &mut Context<BaseEditor>) + Clone + 'static, fill: bool) -> AnyElement {
    synced_field::require_registered(input);
    #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
    super::scenario::button_probe::record_input(input);
    let current=input.read(cx).value().to_string(); let field=input.clone();
    let entries=crate::font_list::build_font_menu_entries(id,Vec::new(),Some(&current),move |name,e,w,cx| {
        field.update(cx,|i,cx|i.set_value(name.to_string(),w,cx));picked(e,name,w,cx);cx.notify();
    });
    if fill {
        return FontDropdown::new(id,&current,entries,0,&cx.weak_entity()).fill_width().into_any_element();
    }
    div().w(FONT_DROPDOWN_WIDTH).flex_none().child(font_dropdown(id,&current,entries,0,&cx.weak_entity())).into_any_element()
}
pub fn panel_color_field(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, cx: &Context<BaseEditor>) -> AnyElement {
    synced_field::require_registered(input);
    #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
    super::scenario::button_probe::record_input(input);
    let current=u32::from_str_radix(input.read(cx).value().trim_start_matches('#'),16).ok().map(ibis_doc_model::Rgb);
    let field=input.clone();
    let pick: crate::color_palette::PickColor=Rc::new(move |e,color,w,cx| {
        if let Some(c)=color {field.update(cx,|i,cx|{i.set_value(format!("{:06X}",c.0),w,cx);cx.emit(gpui_kit::component::input::InputEvent::Change);});e.note_recent_color(c);}cx.notify();
    });
    let colors:Vec<_>=crate::color_editor::palette_colors().into_iter().map(|c|(SharedString::from(format!("#{:06X}",c.0)),c,"color.swatch")).collect();
    let entries=crate::color_palette::simple_palette(None,None,&colors,current,pick);
    div().w(FIELD_WIDTH).flex_none().child(color_text_field(id,input,current,entries,&cx.weak_entity())).into_any_element()
}
pub fn panel_color_field_enabled(id:&'static str,input:&Entity<gpui_kit::component::input::InputState>,enabled:bool,cx:&Context<BaseEditor>)->AnyElement {
 if enabled{return panel_color_field(id,input,cx);}
 let current=u32::from_str_radix(input.read(cx).value().trim_start_matches('#'),16).unwrap_or(0);
 h_flex().gap_1().w(FIELD_WIDTH).items_center().child(guard_disabled_button(action_button(id).w(px(32.)).px_1().child(div().size(px(14.)).bg(crate::palette::doc(current))), true))
 .child(div().flex_1().min_w_0().child(text_field(input).no_clear().disabled(true).full_width())).into_any_element()
}
pub(crate) fn color_name_label(color:u32,label:impl Into<SharedString>) -> Div {
    h_flex().items_center().gap_2().child(div().size(px(14.)).rounded(px(2.)).border_1().border_color(rgb(BORDER)).bg(crate::palette::doc(color)))
        .child(div().text_sm().child(label.into()))
}
pub fn color_radio_button(id:impl Into<ElementId>, selected:bool,color:u32,label:impl Into<SharedString>, on_click:impl Fn(&ClickEvent,&mut Window,&mut App)+'static)->Stateful<Div> {
    let label=label.into();
    h_flex().id(id).role(gpui_kit::Role::RadioButton).aria_label(label.clone()).aria_toggled(if selected {Toggled::True} else {Toggled::False})
        .gap_2().items_center().px_1().py(px(3.)).cursor_pointer().child(radio_dot(selected)).child(color_name_label(color,label)).on_click(on_click)
}
pub(crate) fn take_sidebar_footer()->Option<ActionBar>{SIDEBAR_FOOTER.with(|c|c.borrow_mut().take())}
pub fn input_dropdown(id: &'static str, input: &Entity<gpui_kit::component::input::InputState>, choices:Vec<String>, cx:&Context<BaseEditor>) -> AnyElement {
    synced_field::require_registered(input);
    #[cfg(all(feature="scenarios",any(target_os="macos",target_os="linux",windows)))]
    super::scenario::button_probe::record_input(input);
    let current=input.read(cx).value().to_string();
    let entries=choices.into_iter().map(|name| {let field=input.clone();let value=name.clone(); MenuItem::new("docx.style.doc.choice",name).on(move |_,w,cx|{field.update(cx,|i,cx|i.set_value(value.clone(),w,cx));cx.notify();}).into()}).collect();
    div().w(FIELD_WIDTH).flex_none().child(Dropdown::with_button(id,dropdown_button(id,current),entries,false,0,&cx.weak_entity()).into_any_element()).into_any_element()
}

/// A color text input paired with a color swatch button that opens a color palette popup.
pub fn color_text_field(id:&'static str,input:&Entity<gpui_kit::component::input::InputState>,current_rgb:Option<ibis_doc_model::Rgb>,palette_entries:Vec<MenuEntry>,editor:&WeakEntity<BaseEditor>)->ColorTextField {
    ColorTextField{id,input:input.clone(),current_rgb,palette_entries,editor:editor.clone(),allow_none:None}
}
#[derive(IntoElement)]
pub struct ColorTextField {id:&'static str,input:Entity<gpui_kit::component::input::InputState>,current_rgb:Option<ibis_doc_model::Rgb>,palette_entries:Vec<MenuEntry>,editor:WeakEntity<BaseEditor>,allow_none:Option<bool>}
impl ColorTextField {pub fn allow_none(mut self,value:bool)->Self{self.allow_none=Some(value);self}}
impl RenderOnce for ColorTextField {
 fn render(self,_:&mut Window,cx:&mut App)->impl IntoElement {
    let id=self.id;let input=&self.input;let current_rgb=self.current_rgb;let editor=&self.editor;
    let swatch = match current_rgb {
        Some(c) => div()
            .w(px(14.))
            .h(px(14.))
            .rounded(px(2.))
            .bg(crate::palette::doc(c.0))
            .border_1()
            .border_color(rgb(BORDER)),
        None => div()
            .w(px(14.))
            .h(px(14.))
            .rounded(px(2.))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(BORDER))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .text_color(rgb(0xd93025))
            .child("×"),
    };
    let mut palette_entries=self.palette_entries;
    for entry in &mut palette_entries {
        if let MenuEntry::Palette(p)=entry {
            p.current=current_rgb;
            if let Some(pick)=&p.pick {p.theme=crate::color_palette::theme_rows(&editor.upgrade().map(|e|crate::shape_format_pane::field_theme_colors(e.read(cx))).unwrap_or([ibis_doc_model::Rgb(0);10]),pick,current_rgb);}
            if self.allow_none==Some(false) {p.none=None;}
            else if self.allow_none == Some(true) && p.none.is_none() {
                if let Some(pick) = p.pick.clone() {
                    p.none = Some(MenuItem::tr("_shell.no-fill").on(move |e, w, cx| pick(e, None, w, cx)));
                }
            }
        }
    }
    let entries = Rc::new(palette_entries);
    let ed = editor.clone();
    // The chip keeps its look (the swatch inside); the part that is pressed is a finger's 36 high with fingers (K0148 item 1).
    let touch_height = ibis_office_base::touch_mode::control_height(24.);
    let picker_btn = action_button(SharedString::from(format!("{id}-swatch")))
        .ghost()
        .xsmall()
        .h(px(touch_height)).min_h(px(touch_height)).max_h(px(touch_height))
        .px(px(4.))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(4.))
        .child(
            h_flex()
                .items_center()
                .gap(px(2.))
                .child(swatch)
                .child(icon("arrow_drop_down", 14.0, rgb(ICON).into())),
        )
        ;
    let picker_btn=ColorPaletteDropdown::from_palette(id,picker_btn,(*entries).clone(),&ed);

    h_flex()
        .gap_1()
        .items_center()
        .w_full()
        .child(picker_btn)
        .child(div().flex_1().min_w(px(64.)).child(text_field(input).no_clear().full_width()))
        .into_any_element()
 }
}

/// The number at the start of a field's text and what follows it (a unit such as " cm", "pt", "%", "°", kept when a
/// spinner writes the stepped value back). `None` when the text does not start with a number.
pub(crate) fn split_number(raw: &str) -> Option<(f32, String)> {
    let text = half_width_number(raw);
    let end = ibis_calc::ui_number::number_end(&text);
    let value = text[..end].parse_typed::<f32>().ok()?;
    let unit = text[end..].trim_end_matches('+').to_string();
    Some((value, unit))
}

/// How a [`SpinnerSpec`] steps when no explicit `steps` table is provided or outside its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpinnerMode {
    Add,
    #[allow(dead_code)] // A mode of the spinner's spec (handled where it steps); no field uses it yet.
    Multiply,
}

/// Specification for a numeric input with `▲` / `▼` step buttons.
#[derive(Clone, Copy, Debug)]
pub struct SpinnerSpec {
    pub step: f32,
    pub mode: SpinnerMode,
    pub steps: Option<&'static [f32]>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub integer_only: bool,
    /// The most digits shown after the decimal point (`None`: up to 2, as before). Typed and stepped values are rounded to it;
    /// trailing zeros are not shown.
    pub decimals: Option<u8>,
    /// How many digits (the whole part and the decimals) the widest value of the field has, in half-width characters. The field's text
    /// area is at least that wide, so a value is never drawn cut. The decimal point and the sign (when `min` allows negatives) are added.
    pub digits: u8,
}

impl SpinnerSpec {
    /// `digits` is required: the digits of the widest value the field takes (`1584.25` is 6, `-360` is 3), so that the field is as wide
    /// as those need (see [`Self::text_width`]).
    pub const fn new(step: f32, digits: u8) -> Self {
        Self {
            digits,
            step,
            mode: SpinnerMode::Add,
            steps: None,
            min: None,
            max: None,
            integer_only: false,
            decimals: None,
        }
    }

    /// The most digits shown after the decimal point (`.decimals(1)`: 5.25 is shown 5.3, 5.0 is shown 5).
    pub const fn decimals(mut self, decimals: u8) -> Self {
        self.decimals = Some(decimals);
        self
    }

    pub const fn steps(mut self, steps: &'static [f32]) -> Self {
        self.steps = Some(steps);
        self
    }

    #[allow(dead_code)]
    pub const fn mode(mut self, mode: SpinnerMode) -> Self {
        self.mode = mode;
        self
    }

    pub const fn integer_only(mut self) -> Self {
        self.integer_only = true;
        self
    }

    pub const fn min(mut self, min: f32) -> Self {
        self.min = Some(min);
        self
    }

    #[allow(dead_code)]
    pub const fn max(mut self, max: f32) -> Self {
        self.max = Some(max);
        self
    }

    pub const fn range(mut self, min: f32, max: f32) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    /// The width of the widest value in the font of the field (`advance` gives a character's width): its digits, the decimal point (always: a
    /// screen's number fields keep one width whether they take decimals or not), and the minus sign when it takes negative numbers.
    pub fn text_width(&self, advance: impl Fn(&str) -> f32) -> f32 {
        let point = advance(".");
        let sign = if self.min.is_some_and(|m| m >= 0.0) { 0.0 } else { advance("-") };
        f32::from(self.digits) * advance("0") + point + sign
    }

    /// The value an empty (or not numeric) field steps from: 0, or the nearest end of the range when 0 is outside it.
    pub(crate) fn empty_value(&self) -> f32 {
        let lo = self.min.unwrap_or(f32::MIN);
        let hi = self.max.unwrap_or(f32::MAX).max(lo);
        0.0_f32.clamp(lo, hi)
    }

    pub(crate) fn step_value(&self, current: f32, up: bool) -> f32 {
        let eps = 1e-4_f32;
        let next = if let Some(table) = self.steps {
            if up {
                table.iter().copied().find(|&v| v > current + eps).unwrap_or_else(|| {
                    let base = table.last().copied().unwrap_or(current).max(current);
                    match self.mode {
                        SpinnerMode::Add => base + self.step,
                        SpinnerMode::Multiply => base * self.step,
                    }
                })
            } else {
                table.iter().rev().copied().find(|&v| v < current - eps).unwrap_or_else(|| {
                    let base = table.first().copied().unwrap_or(current).min(current);
                    match self.mode {
                        SpinnerMode::Add => base - self.step,
                        SpinnerMode::Multiply => {
                            if self.step.abs() > eps {
                                base / self.step
                            } else {
                                base
                            }
                        }
                    }
                })
            }
        } else {
            match self.mode {
                SpinnerMode::Add => {
                    if up {
                        current + self.step
                    } else {
                        current - self.step
                    }
                }
                SpinnerMode::Multiply => {
                    if up {
                        current * self.step
                    } else if self.step.abs() > eps {
                        current / self.step
                    } else {
                        current
                    }
                }
            }
        };
        let clamped = match (self.min, self.max) {
            (Some(lo), Some(hi)) => next.clamp(lo, hi),
            (Some(lo), None) => next.max(lo),
            (None, Some(hi)) => next.min(hi),
            (None, None) => next,
        };
        if self.integer_only {
            clamped.round()
        } else {
            let scale = 10f32.powi(self.decimals.unwrap_or(2) as i32);
            (clamped * scale).round() / scale
        }
    }

    /// The text the field shows for `val`: the digits of the spec, the region's decimal separator.
    pub fn format_value(&self, val: f32) -> String {
        number_text(self.plain_value(val))
    }

    fn plain_value(&self, val: f32) -> String {
        if let Some(d) = self.decimals.filter(|_| !self.integer_only) {
            // At most `d` digits, trailing zeros dropped (5.0 -> "5", 5.25 with d = 1 -> "5.3").
            let text = format!("{val:.*}", d as usize);
            return if d == 0 { text } else { text.trim_end_matches('0').trim_end_matches('.').to_string() };
        }
        if self.integer_only || (val - val.round()).abs() < 1e-4 {
            format!("{}", val.round() as i64)
        } else if ((val * 10.0) - (val * 10.0).round()).abs() < 1e-3 {
            format!("{val:.1}")
        } else {
            format!("{val:.2}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::number_stepper::{parse_stepper_text, stepper_text};
    use super::{half_width_number, number_text, split_number, SpinnerSpec, TypedNumber as _};
    use crate::editor::{parse_font_size, parse_percent};
    use ibis_calc::input::DateOrder;
    use ibis_calc::region::{with_region, Region};

    /// Regions with the decimal comma (pl-PL is not in the table: what the system's own settings make) and with the point (de-CH: German, with a point).
    fn regions() -> Vec<(Region, char)> {
        let named = |name: &str| Region::named(name).unwrap();
        let polish = Region::from_settings("pl-PL", ',', '\u{a0}', "3;0", ';', DateOrder::Dmy, '.', "zl");
        vec![(named("de-DE"), ','), (named("fr-FR"), ','), (named("ru-RU"), ','), (polish, ','), (named("en-US"), '.'), (named("ja-JP"), '.'), (named("de-CH"), '.')]
    }

    /// T01 (#454): a number of the UI has the region's decimal separator.
    #[test]
    fn issue454_ui_number_format_follows_region_decimal() {
        for (region, d) in regions() {
            let name = region.name.clone();
            with_region(region, || {
                let spec = SpinnerSpec::new(0.5, 6);
                for (value, shown) in [(10.5, format!("10{d}5")), (0.01, format!("0{d}01")), (10.0, "10".into()), (-2.5, format!("-2{d}5"))] {
                    assert_eq!(spec.format_value(value), shown, "{name}: {value}");
                    assert_eq!(number_text(value.to_string()), shown, "{name}: {value}");
                }
            });
        }
    }

    /// T02 (#454): what a person types is read with either separator, with full-width characters and with a unit, and nothing else is a number.
    #[test]
    fn issue454_ui_number_parse_accepts_comma_dot_fullwidth_and_rejects_invalid() {
        for (region, d) in regions() {
            let name = region.name.clone();
            with_region(region, || {
                // With the point the comma is the separator of groups (decided 2026-12-16): `1,000` is a number and `10,5` is none, in no reader its first part.
                if d == '.' {
                    for text in ["10,5", "\u{ff11}\u{ff10}\u{ff0c}\u{ff15}", " 10,5 ", "10,5 pt", "125,5%", "-2,5"] {
                        assert!(text.parse_typed::<f32>().is_err(), "{name}: {text}");
                        assert_eq!((parse_font_size(text), parse_percent(text), parse_stepper_text(text, -1000., 1000.)), (None, None, None), "{name}: {text}");
                        assert_eq!(split_number(text), None, "{name}: {text}");
                    }
                    for text in ["1,000", "\u{ff11}\u{ff0c}\u{ff10}\u{ff10}\u{ff10}"] {
                        assert_eq!((parse_font_size(text), parse_percent(text), parse_stepper_text(text, 0., 5000.)), (Some(1000.), Some(1000.), Some(1000.)), "{name}: {text}");
                    }
                    for text in ["10.5", "\u{ff11}\u{ff10}\u{ff0e}\u{ff15}"] {
                        assert_eq!((parse_font_size(text), parse_percent(text), parse_stepper_text(text, 0., 1000.)), (Some(10.5), Some(10.5), Some(10.5)), "{name}: {text}");
                    }
                    return;
                }
                for text in ["10,5", "10.5", "\u{ff11}\u{ff10}\u{ff0c}\u{ff15}", "\u{ff11}\u{ff10}\u{ff0e}\u{ff15}", " 10,5 "] {
                    assert_eq!(text.parse_typed::<f32>(), Ok(10.5), "{name}: {text}");
                    assert_eq!(half_width_number(text), "10.5", "{name}: {text}");
                    assert_eq!(parse_font_size(text), Some(10.5), "{name}: {text}");
                    assert_eq!(parse_percent(text), Some(10.5), "{name}: {text}");
                    assert_eq!(parse_stepper_text(text, 0., 1000.), Some(10.5), "{name}: {text}");
                }
                assert_eq!(parse_percent("125,5%"), Some(125.5), "{name}");
                assert_eq!(parse_percent("87.5\u{ff05}"), Some(87.5), "{name}");
                for (text, value) in [("10,5 pt", 10.5), ("2,5 cm", 2.5), ("1,25 s", 1.25), ("125,5%", 125.5), ("-2,5", -2.5), ("\u{ff0d}\u{ff12}\u{ff0c}\u{ff15}", -2.5)] {
                    assert_eq!(parse_stepper_text(text, -1000., 1000.), Some(value), "{name}: {text}");
                }
                assert_eq!("-2,5".parse_typed::<f64>(), Ok(-2.5), "{name}");
                for text in ["10,,5", "10.5.2", "10,5.2", "abc", "NaN", "inf", "", ",", "."] {
                    assert!(text.parse_typed::<f32>().is_err(), "{name}: {text:?}");
                    assert_eq!(parse_font_size(text), None, "{name}: {text:?}");
                    assert_eq!(parse_percent(text), None, "{name}: {text:?}");
                    assert_eq!(parse_stepper_text(text, 0., 1000.), None, "{name}: {text:?}");
                }
                for (text, size) in [("1", Some(1.)), ("1638", Some(1638.)), ("0", None), ("1639", None), ("-10,5", None), ("0,01", None)] {
                    assert_eq!(parse_font_size(text), size, "{name}: {text}");
                }
            });
        }
    }

    /// T06 (#454): whole numbers, fixed digits and the digits a number needs, in a field and in a stepper.
    #[test]
    fn issue454_spinner_and_stepper_format_follow_region() {
        for (region, d) in regions() {
            let name = region.name.clone();
            with_region(region, || {
                assert_eq!(SpinnerSpec::new(1., 4).integer_only().format_value(12.), "12", "{name}");
                assert_eq!(SpinnerSpec::new(0.1, 6).decimals(1).format_value(5.26), format!("5{d}3"), "{name}");
                assert_eq!(SpinnerSpec::new(0.1, 6).decimals(2).format_value(5.0), "5", "{name}");
                assert_eq!(SpinnerSpec::new(0.1, 6).format_value(1.25), format!("1{d}25"), "{name}");
                assert_eq!(stepper_text(1.5, 2), format!("1{d}50"), "{name}");
                assert_eq!(stepper_text(-0.5, 1), format!("-0{d}5"), "{name}");
                assert_eq!(stepper_text(3., 0), "3", "{name}");
                // What ▲ and ▼ write is read back as it is.
                let shown = SpinnerSpec::new(0.1, 6).decimals(2).format_value(2.6);
                assert_eq!(shown.parse_typed::<f32>(), Ok(2.6), "{name}");
            });
        }
    }

    use super::{MenuEntry, MenuId, MenuItem, Menus, BaseEditor, Submenu, ToolButton, ToolItem};
    use gpui_kit::{Context, Window};

    fn sample() -> Menus {
        Menus {
            menus: vec![(
                MenuId::Insert,
                vec![
                    MenuItem::new("a", "A").into(),
                    MenuEntry::Separator,
                    Submenu::new("sub", "add", "Sub", vec![MenuItem::new("b", "B").into()]).into(),
                ],
            )],
        }
    }

    #[test]
    fn placeholders_are_disabled_until_connected() {
        let mut menus = sample();
        assert!(!menus.find_mut("b").unwrap().enabled());
        assert!(menus.connect("b", |_: &mut BaseEditor, _: &mut Window, _: &mut Context<BaseEditor>| {}));
        assert!(menus.find_mut("b").unwrap().enabled());
        assert!(!menus.connect("missing", |_: &mut BaseEditor, _: &mut Window, _: &mut Context<BaseEditor>| {}));
    }

    #[test]
    fn empty_submenus_and_stray_separators_are_pruned() {
        let empty = |id| Submenu::new(id, "add", "E", vec![MenuEntry::Separator]);
        let entries = vec![
            MenuEntry::Separator,
            MenuItem::new("a", "A").into(),
            MenuEntry::Separator,
            empty("e1").into(),
            MenuEntry::Separator,
            Submenu::new("outer", "add", "O", vec![empty("e2").into(), MenuItem::new("b", "B").into(), empty("e3").into()]).into(),
            MenuEntry::Separator,
            empty("e4").into(),
        ];
        let out = super::prune_entries(entries);
        assert_eq!(out.len(), 3);
        assert!(matches!(out[0], MenuEntry::Item(_)) && matches!(out[1], MenuEntry::Separator));
        let MenuEntry::Submenu(outer) = &out[2] else { panic!("outer") };
        assert_eq!(outer.items.len(), 1);
    }

    #[test]
    fn a_format_can_add_a_menu() {
        let mut menus = sample();
        menus.items_mut(MenuId::Data).push(MenuItem::new("c", "C").into());
        assert_eq!(menus.menus.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [MenuId::Insert, MenuId::Data]);
    }

    #[test]
    fn toolbar_widths_follow_the_mock() {
        assert_eq!(ToolItem::Separator.width(), 9.0);
        assert_eq!(ToolItem::from(ToolButton::new("b", "format_bold", "太字")).width(), 28.0);
        assert!(ToolItem::from(ToolButton::new("b", "shapes", "図形").menu(Vec::new())).width() > 28.0);
    }

    #[test]
    fn every_icon_used_by_the_chrome_is_bundled() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/");
        let source = ["chrome.rs", "chrome_defaults.rs"].iter().map(|f| std::fs::read_to_string(format!("{dir}{f}")).unwrap()).collect::<String>();
        let mut missing = Vec::new();
        for pattern in ["icon(\"", "Material(\"", "Material::fill(\"", "ToolButton::new(\""] {
            let mut at = 0;
            while let Some(i) = source[at..].find(pattern) {
                let start = at + i;
                at = start + pattern.len();
                // `title_button_icon("id", …)` names an element, not an icon.
                if source[..start].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let part = &source[at..];
                let rest = if pattern.starts_with("ToolButton") { part.split_once(", \"").map(|(_, r)| r).unwrap_or("") } else { part };
                let name: String = rest.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').collect();
                if !name.is_empty() && !crate::icons::has(&name) {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn window_control_labels_and_icons_are_present() {
        for key in ["_shell.minimize", "_shell.maximize", "_shell.restore", "_shell.close"] {
            let label = crate::i18n::text(key);
            assert!(!label.is_empty() && label != key, "Missing i18n label for {key}");
        }
        for icon in ["remove", "crop_square", "filter_none", "close"] {
            assert!(crate::icons::has(icon), "Missing window control icon {icon}");
        }
    }

    #[test]
    fn title_row_left_padding_leaves_space_for_traffic_lights_on_macos() {
        #[cfg(target_os = "macos")]
        assert!(super::TITLE_ROW_PADDING_LEFT >= 78.0);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(super::TITLE_ROW_PADDING_LEFT, 14.0);
    }

    #[test]
    fn fullscreen_title_and_toolbar_insets_follow_traffic_light_visibility() {
        #[cfg(target_os = "macos")]
        {
            // Windowed: traffic lights visible -> 78 pt
            assert_eq!(super::title_row_padding_left(false, true), super::TITLE_ROW_PADDING_LEFT);
            assert_eq!(super::toolbar_left_inset(true, false, true), super::TITLE_ROW_PADDING_LEFT);
            // Fullscreen with traffic lights hidden -> collapsed left inset
            assert_eq!(super::title_row_padding_left(true, false), super::TITLE_ROW_PADDING_LEFT_STANDARD);
            assert_eq!(super::toolbar_left_inset(true, true, false), 8.0);
            // Fullscreen with top-edge hover revealing traffic lights -> restored 78 pt
            assert_eq!(super::title_row_padding_left(true, true), super::TITLE_ROW_PADDING_LEFT);
            assert_eq!(super::toolbar_left_inset(true, true, true), super::TITLE_ROW_PADDING_LEFT);
            // Non-compact toolbar always 8 pt
            assert_eq!(super::toolbar_left_inset(false, false, true), 8.0);
            assert_eq!(super::toolbar_left_inset(false, true, true), 8.0);
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(super::title_row_padding_left(false, true), 14.0);
            assert_eq!(super::title_row_padding_left(true, false), 14.0);
            assert_eq!(super::title_row_padding_left(true, true), 14.0);
            assert_eq!(super::toolbar_left_inset(true, false, true), 8.0);
            assert_eq!(super::toolbar_left_inset(true, true, true), 8.0);
        }
    }

    #[test]
    fn split_number_keeps_the_unit() {
        assert_eq!(super::split_number(" 2.5 cm"), Some((2.5, " cm".into())));
        assert_eq!(super::split_number("-3"), Some((-3.0, String::new())));
        assert_eq!(super::split_number("12+"), Some((12.0, String::new())));
        assert_eq!(super::split_number("100%"), Some((100.0, "%".into())));
        assert_eq!(super::split_number("abc"), None);
    }

    #[test]
    fn spinner_fields_have_no_clear_button() {
        assert!(super::clear_button_shown(true, false), "a text field has its ✕");
        assert!(!super::clear_button_shown(true, true), "a field with ▲▼ has none");
        assert!(!super::clear_button_shown(false, false), "no_clear stays off");
    }

    #[test]
    fn spinner_spec_steps_and_clamps() {
        let spec = super::SpinnerSpec::new(1.0, 2).range(0.0, 10.0).integer_only();
        assert_eq!(spec.step_value(5.0, true), 6.0);
        assert_eq!(spec.step_value(10.0, true), 10.0);
        assert_eq!(spec.step_value(0.0, false), 0.0);
        assert_eq!(spec.empty_value(), 0.0);
        assert_eq!(super::SpinnerSpec::new(1.0, 3).range(1.0, 9.0).empty_value(), 1.0);
        assert_eq!(super::SpinnerSpec::new(1.0, 4).range(-90.0, 90.0).empty_value(), 0.0);

        const TABLE: &[f32] = &[0.25, 0.5, 0.75, 1.0, 1.5, 2.25, 3.0];
        let table_spec = super::SpinnerSpec::new(0.5, 6).steps(TABLE).min(0.0);
        assert_eq!(table_spec.step_value(0.6, true), 0.75);
        assert_eq!(table_spec.step_value(0.75, true), 1.0);
        assert_eq!(table_spec.step_value(0.75, false), 0.5);
        let one = super::SpinnerSpec::new(0.1, 5).decimals(1);
        assert_eq!(one.format_value(5.26), "5.3");
        assert_eq!(one.format_value(5.0), "5");
        assert_eq!(one.format_value(12.34567), "12.3");
        assert_eq!(super::SpinnerSpec::new(0.01, 6).decimals(2).format_value(0.2), "0.2");
    }

    #[test]
    fn searchable_menu_sorting_filtering_and_window_menu_width() {
        assert_eq!(MenuId::Window.key(), "menu.window");
        let mut menus = Menus::default();
        menus.items_mut(MenuId::File).push(
            MenuItem::new("b", "コピー")
                .on(|_, _, _| {})
                .into(),
        );
        menus.items_mut(MenuId::Edit).push(
            MenuItem::new("a", "切り取り")
                .on(|_, _, _| {})
                .into(),
        );
        let collected = super::collect_searchable_menu_items(&menus);
        assert_eq!(collected.len(), 2);
        assert!(collected[0].label.as_ref() <= collected[1].label.as_ref());

        let filtered = super::filter_menu_items(&collected, "切り");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "a");
        assert!(super::filter_menu_items(&collected, "存在しない").is_empty());

        let w = super::menu_width_for_entries(&[
            MenuItem::new("short", "短い").into(),
            MenuItem::new("long", "とても長いメニュー項目のラベル表示テスト").shortcut("⌥⇧⌘W").into(),
        ]);
        assert!(w > 280.0);
    }

    /// T05 (#448 R07/R08): menu width sizing and `fit_menu_label_with` never truncate the longest label by f32 rounding,
    /// do not prematurely cap proportional Cyrillic labels at 600 px, preserve intentional `…`, and truncate genuinely over-cap labels.
    #[test]
    fn issue448_menu_width_and_fit_no_false_ellipsis() {
        // 1. Exact 1-ulp f32 round-off reproducer from #448 (submenu and normal item)
        let exact_probe = |s: &str, size: f32| -> f32 {
            s.chars().map(|c| if c.is_ascii() { size * 0.58 } else { size }).sum()
        };
        for sub_label in ["Odstępy między akapitami"] {
            let sub = Submenu { id: "sub", icon: None, label: sub_label.into(), items: vec![MenuItem::new("a", "A").into()], access: None };
            let w = super::menu_width_for_entries_with(&[MenuEntry::Submenu(sub)], &exact_probe);
            let shown = super::fit_menu_label_with(sub_label, (w - 84.0).max(0.0), &exact_probe);
            assert_eq!(shown.as_ref(), sub_label, "submenu {sub_label:?} was falsely cut at width {w}");
        }
        for (label, shortcut) in [
            ("Bez odstępów między akapitami", None),
            ("Équation (en développement)", None),
            ("Saut de page(B)", Some("⌘↩")),
            ("Скрыть рукописный ввод", None),
        ] {
            let mut item = MenuItem::new("item", label);
            if let Some(sc) = shortcut {
                item = item.shortcut(sc);
            }
            let w = super::menu_width_for_entries_with(&[MenuEntry::Item(item.clone())], &exact_probe);
            let sc_w = item.shortcut.and_then(super::shown_shortcut).map_or(0.0, |k| exact_probe(&k, 14.0) + 24.0);
            let shown = super::fit_menu_label_with(label, (w - 72.0 - sc_w).max(0.0), &exact_probe);
            assert_eq!(shown.as_ref(), label, "item {label:?} was falsely cut at width {w}");
        }

        // 2. All 8 Russian Cyrillic labels from #448 must stay below 600 px and not be truncated
        for ru in [
            "Параметры бланка рукописи… (в разработке)",
            "Пользовательские словари… (в разработке)",
            "Разрешить пользователям изменять диапазоны",
            "Цифровое агентство: проверить машиночитаемость…",
            "Восстановить несохраненные презентации…",
            "Повторно использовать слайды… (в разработке)",
            "Перенос анимации (копирование и вставка анимаций)",
            "Показывать элементы управления мультимедиа",
        ] {
            let item = MenuItem::new("ru", ru);
            let w = super::menu_width_for_entries(&[MenuEntry::Item(item)]);
            assert!(w < super::MENU_ITEM_MAX_WIDTH, "ru {ru:?} unexpectedly hit 600 px cap: {w}");
            let shown = super::fit_menu_label_with(ru, (w - 72.0).max(0.0), &super::text_width);
            assert_eq!(shown.as_ref(), ru, "ru {ru:?} must not be falsely truncated");
        }

        // 3. Intentional trailing ellipsis is preserved verbatim
        for designed in ["Save As…", "名前を付けて保存…"] {
            let w = super::menu_width_for_entries(&[MenuItem::new("d", designed).into()]);
            let shown = super::fit_menu_label_with(designed, (w - 72.0).max(0.0), &super::text_width);
            assert_eq!(shown.as_ref(), designed);
        }

        // 4. Truly over-600-px label IS truncated with an ellipsis
        let huge = "Very long menu label ".repeat(12);
        let w = super::menu_width_for_entries(&[MenuItem::new("huge", huge.clone()).into()]);
        assert_eq!(w, super::MENU_ITEM_MAX_WIDTH);
        let shown = super::fit_menu_label_with(&huge, (w - 72.0).max(0.0), &super::text_width);
        assert!(shown.ends_with('…') && shown.len() < huge.len(), "over-cap label should be ellipsized: {shown:?}");
    }

    #[test]
    fn shortcuts_dirty_state_and_single_select_work() {
        assert_eq!(super::format_shortcut_for_target("⌘O", true), "⌘O");
        assert_eq!(super::format_shortcut_for_target("⌘O", false), "Ctrl+O");
        assert_eq!(super::format_shortcut_for_target("⌘⇧S", false), "Ctrl+Shift+S");
        assert_eq!(super::format_shortcut_for_target("⌥⌘S", false), "Ctrl+Alt+S");
        assert_eq!(super::format_shortcut_for_target("⌘⌫", false), "Ctrl+Backspace");
        assert_eq!(super::format_shortcut_for_target("⌘↩", false), "Ctrl+Enter");
        // A key with no modifier (削除's ⌫, 次へ's ↩) is a word off the Mac too.
        assert_eq!(super::format_shortcut_for_target("⌫", false), "Backspace");
        assert_eq!(super::format_shortcut_for_target("↩", false), "Enter");
        assert_eq!(super::format_shortcut_for_target("⇧↩", false), "Shift+Enter");
        assert_eq!(super::format_shortcut_for_target("⌫", true), "⌫");

        // #435 D4 / T07 / T08: `shown_shortcut_for` truth table over Desktop / iOS / Android x keyboard x width.
        // Desktop (macOS & non-macOS) always shows shortcuts regardless of viewport width or keyboard state.
        assert_eq!(super::shown_shortcut_for("⌘C", false, false, false, 320.0, true).as_deref(), Some("⌘C"));
        assert_eq!(super::shown_shortcut_for("⌘C", false, false, false, 320.0, false).as_deref(), Some("Ctrl+C"));
        assert_eq!(super::shown_shortcut_for("⌘C", false, false, true, 1200.0, false).as_deref(), Some("Ctrl+C"));
        // iOS (mobile, non-Android) never shows menu shortcuts (K0076), even with a hardware keyboard and wide viewport.
        assert_eq!(super::shown_shortcut_for("⌘C", true, false, false, 390.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, false, true, 1024.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, false, true, 1024.0, true), None);
        // Android with soft keyboard hides shortcuts at both narrow and wide viewports.
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, false, 390.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, false, 720.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, false, 1280.0, false), None);
        // Android with hardware keyboard: strictly gated on >= NARROW_LAYOUT_WIDTH (720.0) and formatted as non-macOS (Ctrl+...).
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 0.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, -10.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, f32::NAN, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, f32::INFINITY, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 320.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 719.0, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 719.99, false), None);
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 720.0, true).as_deref(), Some("Ctrl+C"));
        assert_eq!(super::shown_shortcut_for("⌘C", true, true, true, 720.0, false).as_deref(), Some("Ctrl+C"));
        assert_eq!(super::shown_shortcut_for("⌘⇧S", true, true, true, 1280.0, true).as_deref(), Some("Ctrl+Shift+S"));
        assert_eq!(super::shown_shortcut_for("⌥⌘S", true, true, true, 1024.0, true).as_deref(), Some("Ctrl+Alt+S"));
        assert_eq!(super::shown_shortcut_for("↩", true, true, true, 1024.0, true).as_deref(), Some("Enter"));

        // #435 D4: runtime `shown_shortcut` respects `ForcedAndroidOs` + synced context and restores cleanly on Drop.
        {
            let _android = crate::mobile_os::ForcedAndroidOs::new();
            assert_eq!(super::shown_shortcut("⌘C"), None);
            super::set_shortcut_display_context(true, 719.0);
            assert_eq!(super::shown_shortcut("⌘C"), None);
            super::set_shortcut_display_context(true, 720.0);
            assert_eq!(super::shown_shortcut("⌘C").as_deref(), Some("Ctrl+C"));
            super::set_shortcut_display_context(false, 1280.0);
            assert_eq!(super::shown_shortcut("⌘C"), None);
        }
        assert_eq!(
            super::shown_shortcut("⌘C").as_deref(),
            Some(if cfg!(target_os = "macos") { "⌘C" } else { "Ctrl+C" })
        );

        let btn = ToolButton::new("sheet-list", "menu", "").searchable().single_select();
        assert!(btn.searchable && btn.single_select);

        let mut doc = ibis_doc_model::Document::new(ibis_doc_model::Presentation::new());
        assert!(!doc.is_dirty());
        let slide = doc.presentation().slides[0].id;
        let shape = doc.ids().new_shape_id();
        doc.execute(vec![ibis_doc_model::Command::InsertShape { slide, shapes: vec![(0, ibis_doc_model::Shape::text_box(shape, ibis_doc_model::EmuRect::new(0, 0, 100, 50), "a"))] }])
        .unwrap();
        assert!(doc.is_dirty());
        doc.mark_clean();
        assert!(!doc.is_dirty());
        assert!(doc.undo());
        assert!(doc.is_dirty());
        assert!(doc.redo());
        assert!(!doc.is_dirty());
    }

    #[test]
    fn font_and_font_size_filtering_and_keyboard_stepping_work() {
        let all_sizes = super::filtered_font_size_candidates("11", false);
        assert_eq!(all_sizes.len(), super::FONT_SIZE_CANDIDATES.len());

        let cleared_sizes = super::filtered_font_size_candidates("", true);
        assert_eq!(cleared_sizes.len(), super::FONT_SIZE_CANDIDATES.len());

        let filtered_10 = super::filtered_font_size_candidates("10", true);
        assert_eq!(filtered_10, vec![10.0, 10.5]);

        let items = vec![
            MenuItem::new("font.section.recent", "履歴").disabled(true),
            MenuItem::new("font.recent.item", "Arial").on(|_, _, _| {}),
            MenuItem::new("font.section.system", "システムフォント").disabled(true),
            MenuItem::new("xlsx.font", "Calibri").on(|_, _, _| {}),
            MenuItem::new("xlsx.font", "Times New Roman").on(|_, _, _| {}),
        ];
        let unfiltered = super::filter_menu_items(&items, "");
        assert_eq!(unfiltered.len(), 5);

        let filtered_font = super::filter_menu_items(&items, "cal");
        assert_eq!(filtered_font.len(), 1);
        assert_eq!(filtered_font[0].label.as_ref(), "Calibri");

        assert_eq!(super::step_enabled_menu_index(&items, None, 1), Some(1));
        assert_eq!(super::step_enabled_menu_index(&items, Some(1), 1), Some(3));
        assert_eq!(super::step_enabled_menu_index(&items, Some(3), 1), Some(4));
        assert_eq!(super::step_enabled_menu_index(&items, Some(4), -1), Some(3));
        assert_eq!(super::step_enabled_menu_index(&items, Some(3), -1), Some(1));
    }
}

/// Whether the browser's title row has the ＜ (K0128: not for now; the way back there is ファイル > 閉じる). One switch for the Web: change it here.
pub(crate) const WEB_SHOWS_BACK_ARROW: bool = false;

/// The decision of the ＜ (K0128), from where the window is: in a host (ibisWorks), on iOS/iPadOS/Android (`mobile_os`), in the browser (`web`).
pub(crate) fn back_arrow_shown(host: bool, mobile_os: bool, web: bool) -> bool {
    !host && (mobile_os || (web && WEB_SHOWS_BACK_ARROW))
}

#[cfg(test)]
mod k0128_tests {
    use super::{back_arrow_shown, WEB_SHOWS_BACK_ARROW};

    /// K0128 R1 R2 R3 R10: only the mobile systems have the ＜ (a computer never, the browser as the one switch says, a host never).
    #[test]
    fn the_back_arrow_is_for_the_mobile_systems_only() {
        assert!(back_arrow_shown(false, true, false), "iOS, iPadOS, Android");
        assert!(!back_arrow_shown(false, false, false), "a computer, with or without a finger");
        assert_eq!(back_arrow_shown(false, false, true), WEB_SHOWS_BACK_ARROW, "the browser follows its switch");
        assert!(!back_arrow_shown(true, true, false) && !back_arrow_shown(true, false, true), "a host never");
    }

    /// K0128 T13 (the scenarios have no host connection, so the decision's own table): in a host (ibisWorks) it is hidden whatever the system, mobile or not, browser or not.
    #[test]
    fn k0128_t13_a_host_keeps_it_hidden() {
        for mobile_os in [true, false] {
            for web in [true, false] {
                assert!(!back_arrow_shown(true, mobile_os, web), "a host: mobile {mobile_os}, web {web}");
            }
        }
    }
}

pub(crate) const AI_PANE_KEY: &str = "sidebar.ai-assistant";
pub(crate) const RULER_PANE_KEY: &str = "ruler_panel";

impl BaseEditor {
    /// The panel the right pane or the dialog shows now: the first of the chain (a child dialog, a dialog, the format's panel...). Chosen again with `child` left out
    /// (`parent_panel_without`), it is the panel the child was opened from.
    pub(crate) fn choose_dialog_panel(&mut self, was_standalone_dialog: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.choose_dialog_panel_without(&[], was_standalone_dialog, window, cx)
    }

    /// `choose_dialog_panel` with the child dialogs `left_out` not in the chain (K0134): a parameter, not a state of the process or of the window.
    fn choose_dialog_panel_without(&mut self, left_out: &[&'static str], was_standalone_dialog: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let child_suppressed = |key: &'static str| left_out.contains(&key);
        SIDEBAR_FOOTER.with(|cell| *cell.borrow_mut() = None);
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        let forced = FORCED_SIDEBAR.with(|slot| slot.get());
        #[cfg(not(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows))))]
        let forced: Option<(fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> Option<SidebarPanel>, &'static str, super::dialog::DialogMode)> = None;
        if let Some((render, key, mode)) = forced {
            render(self, window, cx).map(|p| match mode {
                super::dialog::DialogMode::Modal => p.modal_named(key),
                super::dialog::DialogMode::Modeless => p.modeless_named(key),
                super::dialog::DialogMode::Sidebar => p,
            })
        } else if let Some(panel) = (!child_suppressed("host_file_dialog")).then(|| self.host_file_dialog_panel(window, cx)).flatten() {
            // The file window is over every other dialog (K0134 P-21).
            Some(panel.modal_named("host_file_dialog"))
        } else if let Some(panel) = (!child_suppressed(crate::toolbar_customize::DIALOG_KEY)).then(|| self.toolbar_customize_panel(cx)).flatten() {
            // The customization of the toolbar hides the settings dialog it was opened from.
            Some(panel.modal_named(crate::toolbar_customize::DIALOG_KEY))
        } else if let Some(panel) = (!child_suppressed(crate::ai::settings_page::DIALOG_KEY)).then(|| self.ai_connection_panel(cx)).flatten() {
            // AI接続情報編集 hides the settings dialog it was opened from.
            Some(panel.modal_named(crate::ai::settings_page::DIALOG_KEY))
        } else if let Some(panel) = self.settings_panel(cx) {
            Some(panel.modal_named("settings_dialog"))
        } else if let Some(panel) = (!child_suppressed("color_picker_dialog")).then(|| self.color_picker_dialog(window, cx)).flatten() {
            Some(panel.modal_named("color_picker_dialog"))
        } else if let Some(panel) = (!child_suppressed("cmyk_profile_dialog")).then(|| self.cmyk_profile_dialog(cx)).flatten() {
            Some(panel.modal_named("cmyk_profile_dialog"))
        } else if let Some(panel) = self.font_setup_dialog(cx) {
            Some(panel.modal_named("font_setup_dialog"))
        } else if let Some(panel) = self.replace_fonts_panel(cx) {
            Some(panel.modal_named("replace_fonts_panel"))
        } else if let Some(panel) = self.rename_file_panel_if_open(cx) {
            Some(panel.modal_named("rename_file_panel"))
        } else if let Some(panel) = self.dicom_dialog_panel(cx) {
            Some(panel.modal_named("dicom_dialog"))
        } else if let Some(panel) = self.zoom_panel_if_open(cx) {
            Some(panel.modal_named("zoom_dialog"))
        } else if let Some(panel) = self.password_panel_if_open(cx) {
            Some(panel.modal_named("password_dialog"))
        } else if let Some(panel) = with_format!(self, dialog(self, window, cx)) {
            Some(panel)
        } else if self.sidebar_open {
            if was_standalone_dialog && self.collect_right_pane_active().is_empty() {
                self.sidebar_open = false;
                return None;
            }
            self.choose_right_pane_panel(window, cx)
        } else {
            None
        }
    }

    /// Bring a right-pane panel key to the front of the right-pane stack without closing panels behind it (K0251).
    pub fn promote_right_pane(&mut self, key: &'static str) {
        self.right_pane_stack.retain(|&k| k != key);
        self.right_pane_stack.push(key);
        self.sidebar_open = true;
    }

    /// Snapshot shell-owned right-pane panels (AI assistant, ruler) before an internal `load()` that switches view mode on the same file (K0251).
    pub fn save_shell_right_pane(&self) -> Vec<&'static str> {
        self.right_pane_stack
            .iter()
            .copied()
            .filter(|&k| (k == AI_PANE_KEY && self.ai_panel.is_some()) || (k == RULER_PANE_KEY && self.ruler_settings_open))
            .collect()
    }

    /// Restore shell-owned right-pane panels saved by `save_shell_right_pane` after an internal `load()` (K0251).
    pub fn restore_shell_right_pane(&mut self, saved: Vec<&'static str>) {
        if saved.is_empty() {
            return;
        }
        self.right_pane_stack = saved.clone();
        self.right_pane_prev_active = saved;
        self.sidebar_open = true;
    }

    /// Collect all active right-pane panel keys across shell (AI assistant, ruler) and the current format.
    fn collect_right_pane_active(&self) -> Vec<&'static str> {
        let mut active = Vec::new();
        if self.ai_panel.is_some() {
            active.push(AI_PANE_KEY);
        }
        if self.ruler_settings_open {
            active.push(RULER_PANE_KEY);
        }
        active.extend(with_format!(self, right_pane_candidates(self)));
        active
    }

    /// Reset the right-pane stack when the right pane is closed, syncing `right_pane_prev_active` so dormant format states are not mistaken for newly opened panels.
    fn clear_right_pane_stack(&mut self) {
        self.right_pane_stack.clear();
        self.right_pane_prev_active = self.collect_right_pane_active();
    }

    /// Render only the front panel currently on `right_pane_stack` without triggering any format fallback (K0251).
    /// Used both by `choose_right_pane_panel` and by `panel_kept_behind_dialog` so modal dialogs never invoke a format's fallback `sidebar()` (which may mutate state such as xlsx's `sync_right_pane`).
    fn render_stacked_right_pane_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let active = self.collect_right_pane_active();
        self.right_pane_stack.retain(|k| active.contains(k));
        for &key in &active {
            if !self.right_pane_prev_active.contains(&key) {
                self.right_pane_stack.retain(|&k| k != key);
                self.right_pane_stack.push(key);
            }
        }
        for &key in &active {
            if !self.right_pane_stack.contains(&key) {
                self.right_pane_stack.insert(0, key);
            }
        }
        self.right_pane_prev_active = active;
        while let Some(&top) = self.right_pane_stack.last() {
            let rendered = if top == AI_PANE_KEY {
                self.ai_assistant_panel(cx)
            } else if top == RULER_PANE_KEY {
                with_format!(self, ruler_panel(self, cx))
            } else {
                with_format!(self, render_right_pane_panel(self, top, window, cx))
            };
            if rendered.is_some() {
                return rendered;
            }
            self.right_pane_stack.pop();
        }
        None
    }

    /// Single central rule for choosing which resident panel occupies the right pane (K0251):
    /// later-opened panels move to the top of `right_pane_stack` without duplicates; earlier panels stay behind and return when the front panel closes.
    fn choose_right_pane_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.render_stacked_right_pane_panel(window, cx).or_else(|| with_format!(self, sidebar(self, window, cx)))
    }

    /// The shell's modal dialogs: the keys `choose_dialog_panel_without` gives its dialogs (the one list: a dialog of the shell leaves the open panel in view, `panel_kept_behind_dialog`; a test keeps this list whole).
    pub(crate) const SHELL_DIALOG_KEYS: [&'static str; 12] = [
        "host_file_dialog",
        crate::toolbar_customize::DIALOG_KEY,
        crate::ai::settings_page::DIALOG_KEY,
        "settings_dialog",
        "color_picker_dialog",
        "cmyk_profile_dialog",
        "font_setup_dialog",
        "replace_fonts_panel",
        "rename_file_panel",
        "dicom_dialog",
        "zoom_dialog",
        "password_dialog",
    ];

    /// The panel that stays in view behind any modal dialog (shell or format; K0138 / K0247 / K0251):
    /// keeps the currently visible right-pane panel intact while the dialog is open, so closing the dialog by Esc restores it.
    fn panel_kept_behind_dialog(&mut self, key: Option<&'static str>, pane_was_shown: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let key = key?;
        if !pane_was_shown && !Self::SHELL_DIALOG_KEYS.contains(&key) {
            return None;
        }
        if !pane_was_shown && self.ai_panel.is_none() {
            return None;
        }
        self.render_stacked_right_pane_panel(window, cx)
    }

    /// The panel behind the child dialog `child`: the chain's choice with the child left out.
    pub(crate) fn parent_panel_without(&mut self, children: &[&'static str], window: &mut Window, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.choose_dialog_panel_without(children, false, window, cx)
    }
}

#[cfg(test)]
mod k0138_dialog_tests {
    /// K0138 G3: a modal dialog of the shell leaves the open panel in view in ONE place (`panel_kept_behind_dialog`, from `render_sidebar`), for every dialog in `SHELL_DIALOG_KEYS`; every `modal_named("...")` of
    /// `choose_dialog_panel_without` is in that list (a new dialog without a key there would hide the panel), and no dialog has a place of its own for it.
    #[test]
    fn every_modal_dialog_of_the_shell_leaves_the_panel_in_view_in_one_place() {
        let source = include_str!("chrome.rs").split("mod k0138_dialog_tests").next().expect("the file");
        let body = source.split("fn choose_dialog_panel_without").nth(1).and_then(|rest| rest.split("pub(crate) fn parent_panel_without").next()).expect("the chooser");
        for literal in body.split("modal_named(\"").skip(1).filter_map(|rest| rest.split('"').next()) {
            assert!(super::BaseEditor::SHELL_DIALOG_KEYS.contains(&literal), "{literal} is a modal dialog of the shell: it belongs in SHELL_DIALOG_KEYS");
        }
        assert_eq!(source.matches("self.panel_kept_behind_dialog(").count(), 1, "one place");
        let settings = include_str!("settings_dialog.rs");
        assert!(!settings.contains("panel_kept_behind_dialog") && !settings.contains("ai_panel = None"), "the settings dialog has no exception of its own");
    }

    #[test]
    fn k0214_q20_title_drag_delays_move_until_threshold_and_preserves_double_click() {
        use super::{TitleDragOutcome, TitleDragTracker};
        use gpui_kit::{point, px};

        let mut tracker = TitleDragTracker::<u64>::default();
        let win1 = 1u64;
        let win2 = 2u64;

        // 1st click down must NOT immediately start a window move (prevents X11 WM grab swallowing 2nd click).
        assert_eq!(tracker.on_down(win1, point(px(100.), px(18.)), 1), TitleDragOutcome::None);
        // Sub-threshold jitter stays quiet.
        assert_eq!(tracker.on_move(win1, point(px(102.), px(19.)), true), TitleDragOutcome::None);
        // 2nd click down triggers DoubleClick and clears the anchor so subsequent moves never start a drag.
        assert_eq!(tracker.on_down(win1, point(px(102.), px(19.)), 2), TitleDragOutcome::DoubleClick);
        assert_eq!(tracker.on_move(win1, point(px(130.), px(19.)), true), TitleDragOutcome::None);

        // Fresh press + drag past threshold triggers StartMove exactly once.
        assert_eq!(tracker.on_down(win1, point(px(200.), px(18.)), 1), TitleDragOutcome::None);
        assert_eq!(tracker.on_move(win1, point(px(205.), px(18.)), true), TitleDragOutcome::StartMove);
        // Repeated move events (or sibling spacers on the same window) must not double-fire StartMove.
        assert_eq!(tracker.on_move(win1, point(px(220.), px(18.)), true), TitleDragOutcome::None);

        // Releasing button or moving without left button pressed cancels pending drag.
        assert_eq!(tracker.on_down(win1, point(px(300.), px(18.)), 1), TitleDragOutcome::None);
        assert_eq!(tracker.on_move(win1, point(px(320.), px(18.)), false), TitleDragOutcome::None);
        assert_eq!(tracker.on_move(win1, point(px(330.), px(18.)), true), TitleDragOutcome::None);

        // Distinct windows maintain independent anchors.
        assert_eq!(tracker.on_down(win1, point(px(10.), px(10.)), 1), TitleDragOutcome::None);
        assert_eq!(tracker.on_down(win2, point(px(50.), px(10.)), 1), TitleDragOutcome::None);
        tracker.clear(win1);
        assert_eq!(tracker.on_move(win1, point(px(30.), px(10.)), true), TitleDragOutcome::None);
        assert_eq!(tracker.on_move(win2, point(px(60.), px(10.)), true), TitleDragOutcome::StartMove);
    }

    #[test]
    fn k0214_q20_window_options_owns_titlebar_drag_and_apply_title_drag_defers_move() {
        let app_src = include_str!("app.rs");
        assert!(
            app_src.contains("app_owns_titlebar_drag: true"),
            "K0214 Q20: app.rs WindowOptions must set app_owns_titlebar_drag: true so macOS AppKit does not hijack tab drags"
        );
        let chrome_src = include_str!("chrome.rs").split("mod k0138_dialog_tests").next().expect("chrome source");
        let apply_body = chrome_src
            .split("pub(crate) fn apply_title_drag")
            .nth(1)
            .and_then(|rest| rest.split("fn system_menu_icon").next())
            .expect("apply_title_drag body");
        assert!(
            apply_body.contains("attach_deferred_title_drag"),
            "K0214 Q20: apply_title_drag must defer start_window_move past drag threshold for Linux CSD and macOS"
        );
        assert!(
            !apply_body.contains("window.start_window_move()"),
            "K0214 Q20: apply_title_drag must not call start_window_move() synchronously on click_count == 1 mouse_down"
        );
    }
}
