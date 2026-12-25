// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The hand-over from the editor window (the shell) to each format's editor.
//!
//! The window is one [`BaseEditor`] whatever the file. What differs by
//! format lives in the format's directory:
//!
//! - its state, in [`FormatState`] (`pptx::State`, `xlsx::State`,
//!   `docx::State`): the selected cells of a workbook, the character count
//!   of a document, …;
//! - its behaviour, as an implementation of [`FormatEditor`]
//!   (`pptx::Presentation`, `xlsx::Workbook`, `docx::Document`): the layout
//!   under the toolbar, how the pages scroll and turn, what the status bar
//!   says, …;
//! - its views and editing, as `impl BaseEditor` blocks in its own files
//!   (`xlsx/sheet_ui.rs` and so on), reading its state with
//!   [`BaseEditor::sheet_state`] and the like.
//!
//! A format's editor changes only files in its directory. When it needs a
//! hook the shell does not call yet, the hook is added to [`FormatEditor`]
//! (with a default that keeps the other formats as they are) and called
//! from the shell: a change to the shell, made once, through the core担当.

use std::ops::Range;
use std::time::Duration;

use gpui_kit::*;
use ibis_doc_model::{EmuRect, Presentation, SlideId};
use ibis_formats::Kind;

/// What Escape does in the find field of a screen's find panel (K0229: panels never close on Escape):
/// the document screen clears the field on the first Escape and returns focus to the document on the next;
/// the spreadsheet and presentation screens return focus to the document at once while keeping the panel open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindEscape {
    ClearThenDocument,
    Document,
}

use crate::chrome::{Menus, SidebarPanel, ToolItem};
use crate::editor::{BaseEditor, WorkspaceContent};

/// How long the window's thread works on opening a file before the window has its turn: a long task by the W3C's Long Tasks API, and a quarter of the 200 ms a window may take to answer
/// (#418 D2, K0426).
pub const WINDOW_TURN: Duration = Duration::from_millis(50);

/// How far a format is with preparing a file it opens in turns (`FormatEditor::prepare_model_in_turns`): what the format keeps between them, never looked into by the shell. Dropped with the
/// file when it is closed first.
#[derive(Default)]
pub struct PrepareProgress(Option<Box<dyn std::any::Any>>);

impl PrepareProgress {
    /// The format's own, made on the first turn.
    pub fn of<T: Default + 'static>(&mut self) -> &mut T {
        if !self.0.as_ref().is_some_and(|p| p.is::<T>()) {
            self.0 = Some(Box::new(T::default()));
        }
        self.0.as_mut().and_then(|p| p.downcast_mut()).expect("made above")
    }
}

/// A dialog the format asks the sidebar to show over the window (besides the panel of the open command): `footer_from_sidebar` takes
/// the footer the sidebar's own panel left, `resets_panel_mode` puts the sidebar's panel back to a plain sidebar panel afterwards.
pub struct ExtraDialog {
    pub panel: SidebarPanel,
    pub key: &'static str,
    pub mode: crate::dialog::DialogMode,
    pub footer_from_sidebar: bool,
    pub resets_panel_mode: bool,
    /// The footer and the header the panel set when it was made (`HeldChrome::take`, called right after the panel is made): needed when several extra dialogs are made before they are drawn.
    pub held: Option<crate::chrome::HeldChrome>,
}

/// What the PDF made for printing or export is made from (`FormatEditor::pdf_job`): the file's bytes, the pages asked for (1-based)
/// when it is not all of them, the export's format (`pdf` or `pdf-image`) and the arguments the print settings give it.
/// On the desktop the PDF is made by this program's `--export` run (`BaseEditor::write_pdf_with`); in the browser by the app's own
/// export in the page (`app_hooks::web_pdf`).
pub struct PdfJob {
    pub bytes: Vec<u8>,
    pub slides: Option<Vec<usize>>,
    pub format: &'static str,
    pub args: Option<Vec<String>>,
}

impl PdfJob {
    /// Export CLI arguments for this job (`args` or `--range` from `slides`) plus the format's `extra_args`.
    /// Shared by desktop PDF export/print (`file_actions::write_pdf_with`) and Web PDF (`web_pdf::make_now`) (#436).
    pub fn cli_args(&self, extra_args: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(args) = &self.args {
            out.extend(args.iter().cloned());
        } else if let Some(slides) = &self.slides {
            out.push("--range".into());
            out.push(slides.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(","));
        }
        out.extend(extra_args.iter().cloned());
        out
    }
}

/// A button of the title row's right-hand part that only one format has (`FormatEditor::title_buttons`): the element's id,
/// its icon (drawn filled while `on`), the tooltip's key and what a click does.
pub struct TitleButton {
    pub id: &'static str,
    pub icon: &'static str,
    pub on: bool,
    /// False: grey and not pressable (the view has no such pane, #356).
    pub enabled: bool,
    pub tooltip: &'static str,
    pub handler: crate::chrome::Handler,
}

/// What a worksheet draws over its grid: `over_sheet` each right over the sheet (so the one put in last is lowest), and the page
/// lines and numbers over all of them.
#[derive(Default)]
pub struct SheetOverlays {
    pub over_sheet: Vec<AnyElement>,
    pub page_lines: Option<AnyElement>,
}

/// The state of the open document that only its format has (a workbook's selected cells, a document's character count, ...). The
/// shell holds it as an object and never looks inside: the format reaches its own through `BaseEditor::format_state::<T>()`.
pub trait FormatState: std::any::Any {
    /// The kind of document this is the state of.
    fn kind(&self) -> Kind;
    /// What a touch gesture on the page can change in this state, as it is now (`GestureView`; `shell/gesture.rs`).
    fn gesture_view(&self) -> Box<dyn std::any::Any>;
    /// Put back what `gesture_view` returned.
    fn restore_gesture_view(&mut self, view: Box<dyn std::any::Any>);
    fn as_any(&self) -> &dyn std::any::Any;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// What a touch gesture on the page can change in a format's state: the selection, the caret, the drag in progress, the
/// scroll. **Every format's state implements this** (`impl_format_state!` requires it), so a touch that a second finger
/// cancels can put the window back as it was before the finger went down (`shell/gesture.rs`, #209).
///
/// Implement `gesture_snapshot` by destructuring the state struct **without `..`**: a field added later does not compile
/// until its author decides whether a touch can change it (name it and put it in the snapshot) or not (`field: _`).
pub trait GestureView {
    /// What `gesture_snapshot` keeps.
    type Snapshot: 'static;
    /// What a touch gesture can change, as it is now.
    fn gesture_snapshot(&self) -> Self::Snapshot;
    /// Put back what `gesture_snapshot` kept.
    fn gesture_restore(&mut self, snapshot: Self::Snapshot);
}

/// `impl FormatState for $state`, for the document of `$kind`.
// Exported for the formats (ibis-office-app); named from here, `crate::format::impl_format_state`, through the `pub use` below.
#[macro_export]
#[doc(hidden)]
macro_rules! impl_format_state {
    ($state:ty, $kind:expr) => {
        impl $crate::format::FormatState for $state {
            fn kind(&self) -> ibis_formats::Kind {
                $kind
            }
            fn gesture_view(&self) -> Box<dyn std::any::Any> {
                Box::new(<$state as $crate::format::GestureView>::gesture_snapshot(self))
            }
            fn restore_gesture_view(&mut self, view: Box<dyn std::any::Any>) {
                if let Ok(view) = view.downcast::<<$state as $crate::format::GestureView>::Snapshot>() {
                    <$state as $crate::format::GestureView>::gesture_restore(self, *view);
                }
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
        }
    };
}
pub use crate::impl_format_state;

/// The state for `presentation`, just read: its kind is told by its content (worksheets, a flowing document, or slides).
pub(crate) fn state_for_model(presentation: &Presentation, window: &mut Window, cx: &mut Context<BaseEditor>) -> Box<dyn FormatState> {
    let kind = if presentation.diagram.is_some() {
        Kind::Diagram
    } else if presentation.pdf_bytes.is_some() {
        Kind::Pdf
    } else if presentation.flow.is_some() {
        Kind::Document
    } else if presentation.slides.iter().any(|slide| crate::editor::sheet_of(slide).is_some()) {
        Kind::Workbook
    } else {
        Kind::Presentation
    };
    driver(kind).new_state(presentation, window, cx)
}

/// Call `FormatDriver::$f(args)` of the open document's format (the driver is the one of `$editor.format.kind()`).
// Exported for the formats (ibis-office-app); named from here, `crate::format::with_format`, through the `pub use` below.
#[macro_export]
#[doc(hidden)]
macro_rules! with_format {
    ($editor:expr, $f:ident ( $($arg:expr),* )) => {
        $crate::format::driver($editor.format.kind()).$f($($arg),*)
    };
}
pub use crate::with_format;

/// What the shell shows and stores for a format without asking how it edits: its names, its keys in the settings and its colours.
/// One per format (`FormatEditor::INFO`); `info(kind)` reads it where no window is open (the start window, 新規作成).
pub struct FormatInfo {
    /// Where the format comes in a list of the formats (新規作成): the document, the workbook, the presentation.
    pub order: u8,
    /// The extension of the format's own files ("docx"): an old file read as a new one, the AutoRecover snapshot, 新規作成's badge.
    pub extension: &'static str,
    /// The name a new file shows until it is saved.
    pub new_file_name: fn() -> SharedString,
    /// The string of the name a window without a file name shows in its title and when it asks whether to save.
    pub untitled_key: &'static str,
    /// Microsoft's application for the format (「Word で開く」).
    pub office: OfficeApp,
    /// The command of 新規作成's line for the format (`file.new.document`): its picture is `icon`.
    pub new_command: &'static str,
    /// The menus of the commands' table (`chrome_defaults::menus`), in their order.
    pub command_menus: &'static [crate::chrome::MenuId],
    /// The format's mark in the title bar: the icon and its colour (the format's own colour: the badge in the lists of windows too).
    pub icon: &'static str,
    pub color: u32,
    /// The colours of the context menus' labels in the menu bar, in the light chrome and the dark one (the spec's tokens
    /// `menu.context.{doc,sheet,slide}.{fg,bg}`).
    pub context_tones: [crate::menu_context::ContextTone; 2],
    /// The screen's menus of the layout (`shell/menu_layout.rs`).
    pub menus: &'static crate::menu_layout::ScreenMenus,
    /// The static menus used least, in the order they fold when the bar is narrow (the menu redesign's spec, 4.3).
    pub fold_order: &'static [crate::chrome::MenuId],
    /// The screen's sidebars: its rows of the sidebar table (`shell/sidebars.rs`), in the order of the Window menu's 「サイドバー ▸」.
    pub sidebars: &'static [crate::sidebars::SidebarDef],
    /// The format's bit in the sets of screens of the commands.
    pub mask: crate::commands::KindMask,
    /// The same file can be shown in several windows that share its model (ウィンドウ > 新しいウィンドウ, 並べて比較); `None`: a new
    /// window reads the file again.
    pub several_windows: Option<SeveralWindows>,
    /// How the screen uses the shell's shape editor.
    pub shapes: ShapeRules,
    /// The context menus of the screen's modes (a header being edited, the outline view, the master view) and of what the caret
    /// or the cell is in (a table, an equation, a pivot table), in the bar's order: `menu_context::visible_contexts` puts the
    /// selected objects' after them.
    pub outer_contexts: fn(&crate::menu_context::ContextState) -> Vec<crate::menu_context::ContextMenu>,
    /// The file keeps substitute fonts and embeds fonts: フォントの置換's panel lists and edits them. `false`: it only replaces.
    pub font_substitutes: bool,
    /// 描画キャンバス (描画 menu) is this screen's (still to be made); `false`: its line says it is the document's.
    pub drawing_canvas: bool,
    /// The colour of 新規作成's badge in the start window.
    pub new_badge_color: u32,
    /// The setting that keeps what was typed in the menu search.
    pub search_history_key: &'static str,
    /// Pixels per inch at 100%: a slide's, or a worksheet's (the screen's size only: a PDF and a print keep the real size).
    pub px_per_inch_at_100: f32,
    /// The formats the save dialog offers, in its pop-up's order: the string of the label and the extension. Each is one
    /// `BaseEditor::save_to` writes by its extension (`ibis_formats::save_format::choose`, `ibis_doc_service::save_bytes`).
    #[cfg(not(target_family = "wasm"))]
    pub save_formats: &'static [(&'static str, &'static str)],
}

/// How the windows on one file behave (`FormatInfo::several_windows`).
pub struct SeveralWindows {
    /// 並べて比較 puts the two windows left and right (a document's pages), not one over the other (a workbook's sheets).
    pub compare_left_right: bool,
    /// An edit of a shape or of its text through the shell goes to the other windows at once (a workbook's; a document's
    /// windows follow from its own editing).
    pub follow_shape_edits: bool,
    /// The name in the title bar has the window's number when the file is in several (`Book1.xlsx:2`); `false`: the bare file
    /// name there (the window's title in the system has the number either way).
    pub number_in_title_bar: bool,
}

/// How a screen uses the shell's shape editor (`FormatInfo::shapes`; `shell/shape_editing.rs`, `shell/text_edit.rs` and the panels
/// of a shape).
pub struct ShapeRules {
    /// The shell's own state (`BaseEditor::shape_edit`) is the screen's: the text edited in place, the panels of a shape in the
    /// sidebar, the find bar, the grid and the snapping, what was copied. `false`: the screen edits text with its own state (a
    /// workbook's `editing`, a document's text boxes) and these of the shell's stay shut.
    pub in_shell: bool,
    /// Several shapes can be selected at once (`shape_edit.selection`); `false`: only the shell's one selection.
    pub several: bool,
    /// An edit of several commands is tried first: applied to a copy that is then written as a file, and done only when that
    /// succeeds; `false`: it is done as it is.
    pub try_first: bool,
    /// Colours can be chosen as CMYK (the file says whether the mode is on).
    pub cmyk: bool,
    /// Shift+Enter types a line feed into the text being edited (a document's text box makes the break of it); `false`: the
    /// shell splits the paragraph and marks the new one as a line of the same paragraph.
    pub break_is_typed: bool,
}

/// Microsoft's application that opens a format's files.
pub struct OfficeApp {
    /// Its name in messages ("Word").
    pub name: &'static str,
    /// The setting that keeps where it is installed.
    pub setting_key: &'static str,
    /// Its bundle in /Applications.
    #[cfg(target_os = "macos")]
    pub bundle: &'static str,
    /// Its executable under Program Files.
    #[cfg(target_os = "windows")]
    pub exe: &'static str,
    /// The string of the title bar's button's tooltip and of the Window menu's line (「Word で開く」).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub open_key: &'static str,
    /// The picture on that button (an SVG).
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub logo_svg: &'static [u8],
}

impl OfficeApp {
    /// Localized display name for dialogs (e.g. `一太郎` in Japanese / Traditional Chinese for Ichitaro, K0293).
    pub fn display_name(&self) -> SharedString {
        if self.setting_key == crate::foreign::ICHITARO_APP.setting_key {
            crate::i18n::text("window.open-in-ichitaro.name")
        } else {
            SharedString::from(self.name)
        }
    }
}

/// What a format's editor provides to the shell. The defaults are a
/// presentation's behaviour.
pub trait FormatEditor {
    /// The format's names, keys and colours.
    const INFO: &'static FormatInfo;
    /// What a page is called in the status bar (スライド, シート, ページ).
    const PAGE_NOUN: &'static str;
    /// The tooltip of the status bar's button that fits the page to the window.
    const FIT_TOOLTIP: &'static str;
    /// The pages are slides: turned with the wheel and the keys, added and
    /// removed, shown in a slide show.
    const SLIDES: bool = false;
    /// Shapes (text boxes) may be put on the pages.
    const SHAPES: bool = true;
    /// The status bar's list of zooms offers 「画面にフィット」.
    const CAN_FIT: bool = true;

    /// The format's state for a model just read.
    fn new_state(presentation: &Presentation, window: &mut Window, cx: &mut Context<BaseEditor>) -> Box<dyn FormatState>;

    /// What the format keeps for a window over the files loaded into it (a document's rulers, its formatting marks, how
    /// it pastes): made once with the window's editor, for every format whatever the first file is, and never looked
    /// into by the shell. The format reaches its own through `BaseEditor::format_prefs::<T>()`. The state of the open
    /// file is `new_state`'s, which is new with every file.
    fn new_prefs() -> Box<dyn std::any::Any> {
        Box::new(())
    }

    /// The window's resources are new (a file is being loaded, of whatever kind): the format puts into them what its
    /// settings of the window say (a document's display of hidden text). Called for every format, before
    /// `prepare_model` lays the file out with them.
    fn resources_renewed(_editor: &mut BaseEditor) {}

    /// The zoom the file opens at, 1.0 being 100%; `None` fits the page.
    fn initial_zoom(_editor: &BaseEditor) -> Option<f32> {
        None
    }

    /// The zoom a file opens at in a window `view_width` wide when that window is narrow (a phone): the pages are fitted to its width where they would not fit at `editor.zoom` (the zoom the
    /// file asks for), as the mobile Word and Acrobat open them. The default leaves the zoom as it is.
    fn narrow_open_zoom(editor: &BaseEditor, _view_width: f32) -> Option<f32> {
        editor.zoom
    }

    /// What the workspace (`workspace` big) scrolls at the current zoom
    /// (see `BaseEditor::workspace_content`).
    fn workspace_content(editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent;

    /// Format-specific zoom anchor point (relative to the workspace's top-left corner) when
    /// zooming without a pointer position (menu, shortcut, status bar, fit). `None` falls back
    /// to the workspace center (`#470`).
    fn zoom_anchor(_editor: &BaseEditor, _ws: Bounds<Pixels>) -> Option<Point<Pixels>> {
        None
    }

    /// Full 2D scroll offset when the zoom changes, if the format lays out multiple pages
    /// (a document's flow); `None` keeps the point under `anchor` with uniform scaling
    /// (`zoom_axis_offset`), as a slide or worksheet does.
    fn zoom_scroll_offset(
        _editor: &BaseEditor,
        _before: &WorkspaceContent,
        _after: &WorkspaceContent,
        _old: Point<Pixels>,
        _ws: Bounds<Pixels>,
        _anchor: Point<Pixels>,
    ) -> Option<Point<Pixels>> {
        None
    }

    /// Post-zoom scroll adjustment run only for non-pointer zooms (`anchor == None`, `#470`),
    /// e.g. bringing an off-screen or frozen-adjacent active cell cleanly into view on a sheet.
    fn after_zoom_scroll(_editor: &mut BaseEditor) {}

    /// PageDown / PageUp: whether the format handled it (else the slide turns).
    fn step_page(_editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Show page `slide`: whether the format handled it (else it is shown
    /// as a presentation shows a slide).
    fn show_page(_editor: &mut BaseEditor, _slide: SlideId, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The page shown changed from `from` to `to` (`BaseEditor::set_current_slide`, the one place that changes it). The
    /// format saves what is per page for `from` (a worksheet: its scroll) and puts back what `to` kept. `from` may be gone.
    fn page_changed(_editor: &mut BaseEditor, _from: SlideId, _to: SlideId) {}

    /// Finish what opening left for later on `page` (`None`: on every page) before it is shown, printed, saved, edited or read
    /// (`BaseEditor::confirm_rows`, the one caller; a workbook's rows, GitHub issue #418). Returns whether anything changed.
    fn confirm_rows(_editor: &mut BaseEditor, _page: Option<SlideId>) -> bool {
        false
    }

    /// One step of finishing what opening left for later, on the first page not finished (after the first frame): a piece of it, short
    /// enough for the window to draw and take keys between the steps. Returns whether a page was finished.
    fn confirm_next_rows(_editor: &mut BaseEditor) -> bool {
        false
    }

    /// How many pages opening left something on for `confirm_rows` (it is then called a page at a time after the first frame).
    fn rows_unconfirmed(_editor: &BaseEditor) -> usize {
        0
    }

    /// The `pages` of a workbook opened a sheet at a time were just read into the model (`BaseEditor::confirm_rows`, GitHub issue #418):
    /// the format prepares them as opening prepares a page (`prepare_model`: the pivot tables built on opening fitted, the rows left to fit).
    fn sheets_read(_editor: &mut BaseEditor, _text_system: &TextSystem, _pages: &[SlideId]) {}

    /// Whether a press at `position` is on what shows the pages (a workbook's sheet tabs): going to a page reads only it
    /// (`BaseEditor::read_before_input`).
    fn shows_pages_at(_editor: &BaseEditor, _position: Point<Pixels>) -> bool {
        false
    }

    /// Before each render.
    fn before_render(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The window's content between the toolbar and the status bar (the sidebar goes on its right).
    fn render_body(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> AnyElement;

    /// Whether the status bar shows the `"Page 1 / N"` counter (suppressed in DOCX Web Layout, K0261 D5).
    fn show_status_page_count(_editor: &BaseEditor) -> bool {
        true
    }

    /// Items the status bar shows after the page number.
    fn status_items(_editor: &BaseEditor) -> Vec<SharedString> {
        Vec::new()
    }

    /// Whether the status bar puts the format's items at the right, next to the zoom, instead of after the page number
    /// (a sheet: the summary of the selection, as Excel's).
    fn status_items_at_right() -> bool {
        false
    }

    /// The screen's own hint for the status bar, in the UI's language: shown while the shell has none of its own (a
    /// tool's, a text edit's, a status message). A sheet: the mode of the cell being typed into.
    fn status_hint(_editor: &BaseEditor) -> Option<SharedString> {
        None
    }

    /// The scroll of the screen's page tabs, when the status bar is to give it a scrollbar (a workbook's sheet tabs).
    fn status_tab_scroll(_editor: &BaseEditor) -> Option<ScrollHandle> {
        None
    }

    // ----- Text input (see `shell/input.rs`) -------------------------------
    // The system's typing and input method, in UTF-16 code units of the
    // text the format shows it (a paragraph, a cell). The meanings are
    // those of GPUI's `EntityInputHandler` methods of the same names.

    /// Whether text input goes to the format now (a caret in text). While
    /// false, the other input hooks are not called.
    fn wants_text_input(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Whether a finger put at `point` of the window is on a place to type in rather than on the empty space around the content (K0091: the soft
    /// keyboard the ⌄ closed comes back only for a tap on a place to type in). The default: the whole workspace is.
    fn tap_on_text_place(_editor: &BaseEditor, _point: Point<Pixels>) -> bool {
        true
    }

    /// The clause of the composing text being chosen (the thick underline), as UTF-16 code units from the start of the composing text; none when there is none
    /// or the format has none (the soft keyboard's scrolling keeps it in view, `keyboard_scroll.rs`).
    fn ime_thick_clause(_editor: &BaseEditor) -> Option<Range<usize>> {
        None
    }

    /// What is being typed into when the text hooks cannot tell where it is (the worksheet's current cell before its editor opens): its box in the window.
    fn input_place(_editor: &BaseEditor) -> Option<Bounds<Pixels>> {
        None
    }

    /// What is typed into is in a field outside the body (the worksheet's formula bar or name box): the body is not scrolled to bring that field in view; what the field
    /// edits (`input_place`, the current cell) is brought in instead.
    fn typing_outside_the_body(_editor: &BaseEditor, _window: &Window, _cx: &App) -> bool {
        false
    }

    /// The part of `view` (what the keyboard leaves of the body) that what is typed into can be seen in: a worksheet's headers and frozen rows cover its top.
    fn typing_view(_editor: &BaseEditor, view: Bounds<Pixels>) -> Bounds<Pixels> {
        view
    }

    /// The format brings what is typed into in view by its own scrolling (the worksheet's current cell, which it knows how to scroll to with the headers in mind): whether it did
    /// (then the body's scroll is not moved by the generic way).
    fn reveal_input_by_itself(_editor: &mut BaseEditor, _view: Bounds<Pixels>) -> bool {
        false
    }

    /// Whether a finger put at `point` is on a text field of the format that lies outside the workspace (the worksheet's formula bar, which a press on types
    /// into the selected cell): the soft keyboard the ⌄ closed comes back for it as for a place in the workspace. The default: none.
    fn tap_on_text_field(_editor: &BaseEditor, _point: Point<Pixels>) -> bool {
        false
    }

    fn text_for_range(_editor: &mut BaseEditor, _range: Range<usize>, _adjusted: &mut Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<String> {
        None
    }

    fn selected_text_range(_editor: &mut BaseEditor, _ignore_disabled_input: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<UTF16Selection> {
        None
    }

    fn marked_text_range(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The text an input method is composing that the screen shows over its text but has not put in it (a document's; the screens whose composing text is part
    /// of what they edit have none here). The keyboard's hide button commits it (`BaseEditor::commit_composition`).
    fn marked_text(_editor: &BaseEditor) -> Option<String> {
        None
    }

    fn replace_text_in_range(_editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    fn replace_and_mark_text_in_range(_editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _selected: Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// How the input method underlines each clause of the marked text (UTF-16 units from its start; empty: the platform does not say).
    /// Follows `replace_and_mark_text_in_range`. A format that shows composing text draws the clauses as `render::ime_text` does
    /// (the one being converted thick, the part being typed dotted, as Word does; GitHub issue #138).
    fn set_ime_clauses(_editor: &mut BaseEditor, _clauses: Vec<ImeClause>, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// Where the characters `range` are on screen (for the input method's
    /// candidate window); `element` is the document area's bounds.
    fn bounds_for_range(_editor: &mut BaseEditor, _range: Range<usize>, _element: Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Bounds<Pixels>> {
        None
    }

    /// Whether the text at the caret runs top to bottom: the input method
    /// then lays its candidates out vertically, beside the column. Asked
    /// every frame, so it must be cheap.
    fn text_vertical(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    fn character_index_for_point(_editor: &mut BaseEditor, _point: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<usize> {
        None
    }

    /// A character picked in the symbols panel (`shell/symbols.rs`) goes in where the format types: a document's caret, a
    /// workbook's cell, a slide's text.
    fn insert_symbol(_editor: &mut BaseEditor, _c: char, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// A picture made by the screen itself (the anonymised medical image, `shell/dicom_dialog.rs`) goes where the format puts a
    /// picture: a slide's middle, a document's caret. `data` is a PNG; it is one step to undo.
    fn insert_made_picture(editor: &mut BaseEditor, name: &str, data: Vec<u8>, cx: &mut Context<BaseEditor>) {
        editor.insert_picture(name, data, cx);
    }

    // ----- Dialogs (see `shell/dialog.rs`) -----------------------------------

    /// A cell or range is being picked on the page for a dialog's field (a workbook's: the dialog gives way to the page).
    fn range_pick_active(_editor: &BaseEditor) -> bool {
        false
    }

    /// Finish the pick that `range_pick_active` says is going on (`accept` false: cancelled).
    fn finish_range_pick(_editor: &mut BaseEditor, _accept: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The small panel that stands in for the dialog while a range is picked.
    fn range_pick_panel(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// Android's Back, when the format has something of its own over the document that it closes first (a slide show): true if it did.
    fn back(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Closing the dialog (× or Escape) when the format has its own way of doing so for the dialog shown (a dialog that goes back
    /// to another one, or that leaves a pick going on): true if it closed or handled it, so that the shell does no more.
    fn close_dialog(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The panel state of the dialog `key` is thrown away (the command's UI draft; the document's edits stay).
    fn discard_dialog(_editor: &mut BaseEditor, _key: &'static str) {}

    /// The sidebar stays open after the dialog `key` closes (a workbook's chart pane, while a chart is being edited).
    fn keeps_sidebar_after_dialog(_editor: &BaseEditor) -> bool {
        false
    }

    /// Whether the autocorrect options dialog of the format is open on its list (not on an entry).
    fn autocorrect_dialog_parent_open(_editor: &BaseEditor) -> bool {
        false
    }

    /// The open オートコレクト panel, where the screen keeps it (by default with the shell's panels of the shapes; a
    /// document and a workbook keep it with their own panels).
    fn autocorrect_panel_mut(editor: &mut BaseEditor) -> Option<&mut crate::autocorrect::AutoCorrectPanel> {
        editor.shape_edit.autocorrect.as_mut()
    }

    /// Up and Down in a dialog that chooses among options by keys (a workbook's insert or delete cells): true if used.
    fn dialog_arrow_step(_editor: &mut BaseEditor, _step: i32, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A message over a panel is shown: the format forgets what it was waiting on (a rejected cell entry).
    fn panel_message_shown(_editor: &mut BaseEditor) {}

    /// The message is dismissed: the format carries on with what it was waiting on (a rejected cell entry is cancelled).
    fn panel_message_dismissed(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// Where the message is put when it belongs beside something on the page (a rejected cell); `None`: centred as usual.
    fn panel_message_origin(_editor: &BaseEditor) -> Option<Point<Pixels>> {
        None
    }

    /// The message is anchored to something on the page (it is then not pushed to the bottom beside the sidebar).
    fn panel_message_anchored(_editor: &BaseEditor) -> bool {
        false
    }

    /// The size the anchored message was drawn at.
    fn panel_message_measured(_editor: &mut BaseEditor, _bounds: Bounds<Pixels>, _cx: &mut Context<BaseEditor>) {}

    // ----- Information bar (see `shell/infobar.rs`) ---------------------------

    /// The bar of the open file that is the format's own (protection, marked as final, read-only advice, compatibility, ...):
    /// `None` for none. The shell's own bars (a password to modify, the CMYK notices) are decided before.
    fn infobar_kind(_editor: &BaseEditor) -> Option<crate::infobar::InfoBarKind> {
        None
    }

    /// The report of the open file's digital signatures, in words, for a format that is not a package the shell can inspect (a PDF, XPS or OFD viewer): `None` leaves it to
    /// `ibis_ooxml::signature` (`shell/signature.rs`).
    fn signature_report(_editor: &BaseEditor) -> Option<String> {
        None
    }

    /// What the button of one of the format's bars does.
    fn infobar_action(_editor: &mut BaseEditor, _kind: crate::infobar::InfoBarKind, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The ids and the strings of a bar the format words in its own way (`InfoBarKind::spec` has the rest).
    fn infobar_spec(_kind: crate::infobar::InfoBarKind) -> Option<crate::infobar::InfoBarSpec> {
        None
    }

    /// Words added in brackets to the bar's title (a document's compatibility mode's name).
    fn infobar_title_suffix(_editor: &BaseEditor, _kind: crate::infobar::InfoBarKind) -> Option<String> {
        None
    }

    // ----- The workspace's page (see `shell/workspace.rs`) ----------------------

    /// The page is shown as the papers of a page layout (a workbook's 改ページ プレビュー / ページ レイアウト) and not as the grid.
    fn workspace_page_layout_shown(_editor: &BaseEditor) -> bool {
        false
    }

    /// The papers of the page layout view, for the page shown.
    fn workspace_page_layout(_editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        None
    }

    /// Where the main page starts in the scrolled area (a workbook's: after the row and column headers).
    fn workspace_main_pane_lead(_editor: &BaseEditor) -> Point<Pixels> {
        Point::default()
    }

    /// What the headers take of the workspace (left, top, right): the page and what floats on it (pictures, shapes, charts) is drawn only in the rest (a workbook's: the cells' area).
    fn workspace_cell_area_insets(_editor: &BaseEditor) -> (Pixels, Pixels, Pixels) {
        (Pixels::ZERO, Pixels::ZERO, Pixels::ZERO)
    }

    /// The cell being typed into, drawn over the page.
    fn workspace_cell_editor(_editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        None
    }

    /// The panes held in place over the scrolled page (a worksheet's frozen panes).
    fn workspace_frozen_panes(_editor: &BaseEditor, _layout: crate::editor::SlideLayout, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Vec<AnyElement> {
        Vec::new()
    }

    /// The headers along the page's edges (a worksheet's row and column headers).
    fn workspace_headers(_editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        None
    }

    /// The scrollbars of each pane, when the page is split into panes (and not shown as papers): `None` when it is not.
    fn workspace_split_scrollbars(_editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<Vec<AnyElement>> {
        None
    }

    /// The page break preview is on (the workspace's scrollbar track is then half-transparent white).
    fn workspace_page_break_preview_on(_editor: &BaseEditor) -> bool {
        false
    }

    /// The frame of the page's grid when the page is a worksheet (the page is at least as big as the grid).
    fn workspace_sheet_frame(_editor: &BaseEditor) -> Option<EmuRect> {
        None
    }

    /// Ink is hidden on the page (a worksheet's 描画の非表示).
    fn workspace_hide_ink(_editor: &BaseEditor) -> bool {
        false
    }

    /// The positions (EMU) of the guides a dragged shape snaps to: the x of the vertical ones, the y of the horizontal ones (a presentation's).
    fn shape_guide_targets(_editor: &BaseEditor) -> (Vec<i64>, Vec<i64>) {
        (Vec::new(), Vec::new())
    }

    /// What is drawn over the grid of a worksheet and under its charts and pictures.
    fn workspace_sheet_overlays(_editor: &BaseEditor, _scale: f32, _cx: &mut Context<BaseEditor>) -> SheetOverlays {
        SheetOverlays::default()
    }

    /// Form controls are in design mode (a group box then takes the mouse).
    fn workspace_shape_design_mode(_editor: &BaseEditor) -> bool {
        false
    }

    /// A press of the right button on a shape is the format's (a worksheet's shapes have their own context menu).
    fn workspace_shape_has_right_click(_editor: &BaseEditor) -> bool {
        false
    }

    fn workspace_shape_right_down(_editor: &mut BaseEditor, _id: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// A press (the left or the right button, `_event.button`) on the page's grid, the shape that is the page itself
    /// and is never moved (a worksheet's cells: the left one selects, the right one opens the cells' menu).
    fn workspace_grid_down(_editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The key context of the workspace while no text is edited: the keys bound to it are the screen's (a sheet's
    /// arrows move the cell).
    fn workspace_key_context() -> &'static str {
        crate::editor::WORKSPACE_CONTEXT
    }

    /// Whether the page is drawn with a shadow, as a sheet of paper on the workspace (not a worksheet, whose page is
    /// the whole workspace).
    fn workspace_page_shadow() -> bool {
        true
    }

    // ----- Actions (see `shell/editor.rs`) -------------------------------------

    /// Puts on the window's root element the handlers of the actions only this format answers to (a presentation's slide show and
    /// views, a workbook's cell moves, a document's scrolling). The ones every format shares are in the shell.
    fn register_actions(_root: Stateful<Div>, _cx: &mut Context<BaseEditor>) -> Stateful<Div> {
        _root
    }

    // ----- Events (see `shell/editor.rs`) ---------------------------------------
    // Each is asked at the place of the window's handler where the format's part used to be; `true` says the format used the event.

    /// Escape (the cancel command) before the window's own dialogs are looked at (a slide show in progress).
    fn cancel_tool_early(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Escape after the window's own dialogs and before it ends text editing or drops the selection.
    fn cancel_tool_late(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The pointer moved: the first thing the format does with it (before the window's crop).
    fn pointer_move_early(_editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The pointer moved: the format's drags (a workbook's pen stroke, then its cell, split, timeline, control and ruler drags).
    fn pointer_move(_editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The button went up: the first thing the format does (a cell's reference drag ends).
    fn pointer_up_early(_editor: &mut BaseEditor) {}

    /// Whether an insert mode is on (a shape, a line or a text box armed from 挿入; K0142). The presentation keeps it in its own shape state.
    fn insert_mode_on(editor: &BaseEditor) -> bool {
        editor.tool != crate::editor::Tool::Select
    }

    /// The button went up: the format's drags end (a workbook's pen stroke first).
    fn pointer_up(_editor: &mut BaseEditor, _event: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A picked range follows the pointer.
    fn range_pick_move(_editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    fn range_pick_down(_editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    fn range_pick_up(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    fn range_pick_key(_editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A confirmation is shown: a drag of the range pick is let go.
    fn range_pick_suspend_drag(_editor: &mut BaseEditor, _window: &mut Window) {}

    /// An element over the whole window that sees the press before the dialog in front does (the range pick's).
    fn root_event_surface(_editor: &BaseEditor, _cx: &Context<BaseEditor>) -> Option<AnyElement> {
        None
    }

    /// Text is typed into a place of this format that is not a field (a document's body, a cell being edited): the Emacs keys (`emacs_keys.rs`) are the text's there.
    fn text_keys_here(_editor: &BaseEditor, _window: &Window, _cx: &App) -> bool {
        false
    }

    /// A key the format takes before the dialog and menu keys (a presentation's master grid, a workbook's lists).
    fn format_key(_editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The picture crop mode took a key: the format's crop fields are brought up to date.
    fn crop_fields_synced(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The window's zoom was set (`zoom`, 1.0 being 100%, `None` fitting the page), when the file keeps it
    /// (a workbook's sheet has its zoom).
    fn zoom_set(_editor: &mut BaseEditor, _zoom: Option<f32>) {}

    /// The model has changed under the window (an undo, a redo, another window of the same file): what the window
    /// shows that the file keeps follows it (the zoom of a workbook's sheet, a document's view mode).
    fn view_from_model(_editor: &mut BaseEditor) {}

    /// Another window on the same file changed the model and this window has it now (`BaseEditor::sync_peers`).
    fn model_from_peer(editor: &mut BaseEditor) {
        Self::view_from_model(editor);
    }

    /// What only this screen has of the window's view, taken before the file is read again (`shell/view_state.rs`:
    /// 読み込み直す after another app changed it). The value is the screen's own type; the shell only hands it back.
    fn view_kept(_editor: &BaseEditor) -> Option<Box<dyn std::any::Any>> {
        None
    }

    /// Put back what `view_kept` took, on the file that was read again, as far as it is still there. `_kept` is
    /// downcast to the screen's own type; a value of another type (kept by another kind of screen) is left.
    /// Returns whether the screen restored zoom and scroll itself (workbooks restore scroll by visible row/column, K0234);
    /// returning `false` lets `shell/view_state.rs` apply the saved zoom and pixel scroll.
    fn view_put_back(_editor: &mut BaseEditor, _kept: &dyn std::any::Any, _zoom: Option<f32>, _scroll: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The interval of the autorecover snapshots the file itself keeps, in minutes (`shell/autorecover.rs`; a
    /// document's save frequency): `Some(0)` is off for this file, `None` leaves it to the app's setting.
    fn autorecover_minutes(_editor: &BaseEditor) -> Option<u32> {
        None
    }

    /// Keep the interval of the autorecover snapshots in the file (0: off for this file), when the format's files
    /// have a place for it. Nothing by default.
    fn set_autorecover_minutes(_editor: &mut BaseEditor, _minutes: u32, _cx: &mut Context<BaseEditor>) {}

    /// The fonts the open file uses, for フォントの置換 (`shell/replace_fonts.rs`). By default the fonts of the shapes' text;
    /// a screen whose text is elsewhere says its own (a document's text runs, a workbook's cells).
    fn used_fonts(editor: &BaseEditor) -> Vec<String> {
        crate::replace_fonts::presentation_used_fonts(editor.presentation())
    }

    /// The text of the open file (its characters are what matters), for the blocks of the browser version's fonts that have them
    /// (GitHub issue #157, stage 2). By default the shapes' text.
    fn used_text(editor: &BaseEditor) -> Option<String> {
        Some(crate::replace_fonts::presentation_used_text(editor.presentation()))
    }

    /// Replace the font `target` by `replacement` in the whole file, as one step of the undo history; how many places
    /// changed. By default the shapes' text (`BaseEditor::replace_fonts_in_shapes`).
    fn replace_fonts(editor: &mut BaseEditor, target: &str, replacement: &str, cx: &mut Context<BaseEditor>) -> usize {
        editor.replace_fonts_in_shapes(target, replacement, cx)
    }

    /// The page shown has gone from the model (an edit, an undo or a redo removed it): the page the format would
    /// show instead, when it has one to prefer (the sheet a workbook's analysis panel works on). `None`, or a page
    /// that is not in the model, leaves it to the window (a workbook's first sheet, else the first page).
    fn page_when_current_gone(_editor: &BaseEditor) -> Option<SlideId> {
        None
    }

    /// Whether Undo and Redo do nothing for now: a popup of the format shows changes it has not made final (a workbook's ▼ panel with
    /// リアルタイム更新, K0187 D7), which its own キャンセル takes back. `false` by default.
    fn history_held(_editor: &BaseEditor) -> bool {
        false
    }

    /// Text the format keeps out of the document until it is finished (a workbook's cell being typed into) has its own steps: whether Undo and Redo have one there.
    /// `None`: nothing is being typed, the document's history is the one.
    fn typed_history(_editor: &BaseEditor) -> Option<(bool, bool)> {
        None
    }

    /// Undo (`back`) or Redo in that text. True when it was taken there: the document is then left as it is.
    fn step_typed_history(_editor: &mut BaseEditor, _back: bool, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Undo or redo has changed the document: before the window brings its zoom and selection up to date.
    fn history_applied_early(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// Undo or redo has changed the document: after the window brought its own parts up to date.
    fn history_applied(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// A modifier key went down or up, when a drag of the format's follows it (a workbook's cell move and fill copy while ⌥ is held).
    fn modifiers_changed(_editor: &mut BaseEditor, _event: &ModifiersChangedEvent, _cx: &mut Context<BaseEditor>) {}

    /// The wheel over the workspace, when the format uses it (a presentation's Draw panel ruler, a workbook's split panes).
    fn workspace_wheel(_editor: &mut BaseEditor, _event: &ScrollWheelEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A press on a shape that the format takes before the window does anything with it (a workbook's pen draws over
    /// the shape, and its eraser rubs a stroke out).
    fn shape_press_early(_editor: &mut BaseEditor, _event: &MouseDownEvent, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A press on a shape that is the format's (a workbook's form controls, timelines and slicers act on their own).
    fn shape_press(_editor: &mut BaseEditor, _shape: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    // ----- The window's life (see `shell/editor.rs`) ----------------------------

    /// A slide show is started (a presentation's; the others have none).
    fn show_start(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// A slide show in progress is ended (a new file is loaded, the file is closed).
    fn show_end(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// A slide show is on (the window's keys and commands for editing wait until it ends; the show itself is the format's state).
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn show_running(_editor: &BaseEditor) -> bool {
        false
    }

    /// The next or previous page is asked for while a slide show is on: it steps the show.
    fn show_step(_editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The first or last page is asked for while a slide show is on.
    fn show_to_end(_editor: &mut BaseEditor, _last: bool, _cx: &mut Context<BaseEditor>) {}

    /// The slide show, drawn over the whole window.
    fn show_element(_editor: &BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        None
    }

    /// The slide show fills this window (and the rest of the window is not drawn).
    fn show_in_main(_editor: &BaseEditor) -> bool {
        false
    }

    /// Whether a finger that goes down at `position` is on the shape that is selected in this format's own page (a document's floating shape: not the shell's shapes), or within
    /// `reach` pixels of it (its handles): then it is the page's mouse, which moves or resizes the shape, and not a scroll (GitHub issue #330).
    fn touch_hits_selection(_editor: &BaseEditor, _position: Point<Pixels>, _reach: f32) -> bool {
        false
    }

    /// Picture bytes `(name, data)` dropped on the window at `position` (K0230 R1-R10).
    /// Returns whether the format accepted picture drops for this screen.
    fn drop_pictures(_editor: &mut BaseEditor, _items: Vec<(String, Vec<u8>)>, _position: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// A finger that goes down at `position` takes hold of a handle of the text selection (a document's knobs at the selection's ends), within `reach` pixels: the answer is how far the
    /// finger's place is from the line the handle belongs to (the drag widens the selection, sent at the line's place), `None` when there is none there.
    fn touch_grab_selection_handle(_editor: &mut BaseEditor, _position: Point<Pixels>, _reach: f32) -> Option<Point<Pixels>> {
        None
    }

    /// The two ends of the selected text of a text a format edits by itself (a worksheet's cell): (is the start, x, top, bottom) in window pixels, the start's first; empty when there is
    /// no range (K0116: the shell draws the handles of the text it edits itself).
    fn touch_text_ends(_editor: &BaseEditor) -> Vec<(bool, f32, f32, f32)> {
        Vec::new()
    }

    /// 挿入 > リンク on a page (a presentation's slide), unless a slide show is on.
    fn open_link_panel_for_page(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// A panel of the shell opens (its state is in `ShapeEditState`): the format closes the panels of its own that give way to it.
    fn panel_opening(_editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel) {}

    /// A panel of the shell closed: the format closes the panels of its own that go with it.
    fn panel_closed(_editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel) {}

    /// The file is marked as final, so edits are refused (a presentation's).
    fn edit_blocked_by_file(_editor: &BaseEditor) -> bool {
        false
    }

    /// A page cannot be added because of the file (marked as final, or read-only by its password).
    fn add_page_blocked(_editor: &BaseEditor) -> bool {
        false
    }

    /// A model has been loaded: the format puts the view where the file left it (a workbook's sheets: selection and scroll).
    fn document_loaded(_editor: &mut BaseEditor) {}

    /// A file the user opened is shown (a presentation opens without its speaker notes). Only the browser's way of opening
    /// (the file picked there and read in the page, `open_file` under wasm) calls it, so the other targets do not use it.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn file_opened(_editor: &mut BaseEditor) {}

    /// Why the file cannot be saved for now, in the user's words (`BaseEditor::save_to` gives it as its error): a view
    /// that edits the model in a form that is not the file's is open (a presentation's master view, its notes formatting).
    fn save_refused(_editor: &BaseEditor) -> Option<String> {
        None
    }

    /// The model the file is written from (`BaseEditor::presentation_for_save`): the open model, or a copy of it with
    /// what the screen keeps outside the model put in (where each worksheet is scrolled to and what is selected in it).
    /// The open model by default.
    fn model_for_save(editor: &BaseEditor) -> std::borrow::Cow<'_, Presentation> {
        std::borrow::Cow::Borrowed(editor.presentation())
    }

    /// The model a save would write (`model_for_save`) with what is typed and not yet entered in it (a workbook's cell or note being edited), for the recovery copy a phone needs when it puts the app
    /// in the background: the editing itself goes on as it is. `None` when nothing is typed that the document does not have.
    fn model_with_unentered(_editor: &BaseEditor) -> Option<Presentation> {
        None
    }

    /// The file at `_path` is about to be written over (`BaseEditor::save_to`): the format keeps a backup copy of what
    /// the file is now, when its option says so (a workbook's and a document's バックアップ コピーを作成する). Nothing by default.
    #[cfg(not(target_family = "wasm"))]
    fn backup_before_write(_editor: &BaseEditor, _path: &std::path::Path) {}

    /// The pages selected in the list of pages, in order: the one shown, unless the format's list holds several (a
    /// presentation's slides chosen with Shift or ⌘).
    fn selected_pages(editor: &BaseEditor) -> Vec<SlideId> {
        vec![editor.current_slide]
    }

    /// The list of pages keeps only the page shown (another page is shown, or the chosen ones were removed).
    fn clear_page_selection(_editor: &mut BaseEditor) {}

    /// The row of the list of pages that shows the page at `index` (the list scrolls to it when the page is shown): the
    /// page's own index, unless the list has rows that are not pages (a presentation's section headings, with the folded
    /// sections' slides hidden).
    fn page_list_row(_editor: &BaseEditor, index: usize) -> usize {
        index
    }

    /// The text of a shape is about to be edited in place (a presentation's outline gives up the keys).
    fn text_edit_starting(_editor: &mut BaseEditor) {}

    /// A key that the shape text's keys would take (`BaseEditor::on_text_key`), before them: true when the keys are the
    /// format's for now (a presentation's path being drawn, its outline's line being edited), and nothing more is done.
    fn text_key_early(_editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// ⌘B ⌘I ⌘U while a shape's text is edited: true when the format changed the characters by its own means (a
    /// document's text box holds the document's runs); false and the shell toggles the shape's characters.
    fn toggle_text_characters(_editor: &mut BaseEditor, _toggle: crate::text_keys::CharacterToggle, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// ⌘C ⌘X while the format edits a text of its own, not a shape's (a presentation's outline): the selected text on the
    /// clipboard (`cut`: and taken away), and whether there was a text. `None`: no such edit, the shell copies the shape's.
    fn own_text_copy(_editor: &mut BaseEditor, _cut: bool, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        None
    }

    /// ⌘V while the format edits a text of its own (see `own_text_copy`).
    fn own_text_paste(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        None
    }

    /// Whether a link is under the pointer (the pointer becomes a hand).
    fn link_under_pointer(_editor: &BaseEditor, _position: Point<Pixels>) -> bool {
        false
    }

    /// A press seen at the window's root before the page's layers get it: true if the format used it on a link under the
    /// pointer (a document follows the link or opens its menu, so that no layer over the text swallows the press).
    fn link_pressed(_editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// What is selected on the screen, as data for the menu bar's context menus and the sidebars (`shell/menu_context.rs`):
    /// the format fills in the fields of its own screen (`state` comes with nothing selected).
    fn selection_context(_editor: &BaseEditor, _state: &mut crate::menu_context::ContextState) {}

    /// Where the user is typing, for the toolbar over the soft keyboard (K0064: a table's cell, a list, a sheet's formula, the notes), or
    /// `None` for plain text.
    fn soft_keyboard_target(_editor: &BaseEditor) -> Option<crate::keyboard_toolbar::Target> {
        None
    }

    /// The picture トリミング (`shell/crop_mode.rs`) would work on now, the place the whole picture has (EMU of the slide,
    /// the sheet or the page it is on) and its crop; `None` when the selection is not one picture that can be cropped
    /// there. The default is the picture shape selected on a slide or a sheet.
    fn crop_target(editor: &BaseEditor) -> Option<(crate::crop_mode::CropTarget, EmuRect, ibis_doc_model::Crop)> {
        editor.slide_crop_target()
    }

    /// Crop mode ends keeping the crop: `target` (the one `crop_target` gave) takes `crop`, and its frame the kept part of
    /// `full`, as one change to undo.
    fn crop_keep(editor: &mut BaseEditor, target: &crate::crop_mode::CropTarget, full: EmuRect, crop: ibis_doc_model::Crop, cx: &mut Context<BaseEditor>) {
        editor.keep_slide_crop(target, full, crop, cx);
    }

    /// Where the pointer is while `target` is being cropped, in the EMU `crop_target` gave its place in.
    fn crop_pointer(editor: &BaseEditor, _target: &crate::crop_mode::CropTarget, position: Point<Pixels>) -> Option<(f64, f64)> {
        editor.slide_crop_pointer(position)
    }

    /// Open the pane `id` of the sidebar table (`shell/sidebars.rs`, `sidebar.*`) that this screen has no command for
    /// (a document's spelling, thesaurus, screen reader, read aloud, ink and toolbar panes). A pane the screen does
    /// not have is left alone.
    fn open_sidebar(_editor: &mut BaseEditor, _id: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// What a command of the Draw menu (`shell/draw_menu.rs`) does on this screen: choosing a pen, converting the ink
    /// selected to a shape. `None`: the screen does not do it from the menu yet, and the row is grey with that reason.
    fn draw_command(_editor: &BaseEditor, _command: crate::draw_menu::DrawCommand) -> Option<crate::chrome::Handler> {
        None
    }

    /// Note that `shapes` were just copied from this screen (`BaseEditor::copy_office_shapes`, `shell/shape_clipboard.rs`),
    /// with the same `stamp` that `place_pasted_shapes` will receive if those bytes are pasted back (K0232: a sheet remembers
    /// the copied shapes' cell and bounding box). Nothing by default.
    fn note_copied_shapes(_editor: &mut BaseEditor, _shapes: &[ibis_doc_model::Shape], _stamp: u64) {}

    /// Move the shapes a paste is about to insert (`BaseEditor::paste_office_shapes`, `shell/shape_clipboard.rs`) to where the screen puts a
    /// paste. `stamp` stands for the clipboard's data (`shell::paste_placement::stamp`), so a screen can step a
    /// repeated paste of the same data. Nothing by default: the shapes keep the place the common paste gave them
    /// (a sheet: the selected cell, `xlsx/paste_placement.rs`).
    fn place_pasted_shapes(_editor: &mut BaseEditor, _shapes: &mut [ibis_doc_model::Shape], _stamp: u64) {}

    /// Put the shapes of a paste (`BaseEditor::paste_office_shapes`) into the text of a flowing document, at the
    /// caret, `groups` among them staying groups (#367: Word keeps a pasted group a group); whether they went in. Asked only when the open document has such a text; a
    /// screen without one keeps the default.
    fn paste_shapes_in_text(_editor: &mut BaseEditor, _shapes: Vec<ibis_doc_model::Shape>, _groups: Vec<ibis_doc_model::ShapeGroup>, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The lines the screen puts after the first group of the right-click menu of its text
    /// (`BaseEditor::doc_body_popup_entries`): commands that are only buttons elsewhere and so have no line in the
    /// layout (a document's フォント… and 段落…).
    fn body_popup_lines(_editor: &BaseEditor) -> Vec<crate::chrome::MenuEntry> {
        Vec::new()
    }

    /// The lines the format adds to the context menu of a panel of the shell (a presentation: アクセシビリティ チェック in
    /// the alt text panel's, ノートのヘッダーとフッター in the header and footer panel's).
    fn panel_menu_extras(_editor: &BaseEditor, _panel: crate::shape_state::ShapePanel) -> Vec<crate::chrome::MenuEntry> {
        Vec::new()
    }

    /// The screen's own editor of text is open (a workbook's cell being typed in, in any mode): Esc gives that up first
    /// (the data grid of a chart's pane, `shell/chart_data.rs`).
    fn own_edit_open(_editor: &BaseEditor) -> bool {
        false
    }

    /// Something typed and not yet entered counts as a change that is not saved (a workbook's cell being edited).
    fn has_pending_edit(_editor: &BaseEditor) -> bool {
        false
    }

    /// What is typed and not yet entered is entered, so that a save that follows writes it too (`BaseEditor::save_then`;
    /// a workbook's cell being edited). Nothing by default: a shape's text being edited is the shell's own to put in.
    fn enter_pending_edit(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// The document's layout is made again if the model it was laid out from has changed (a document's pages).
    fn relayout_if_changed(_editor: &mut BaseEditor) {}

    /// A key for the formula bar and cell editor (a workbook's); `true` if it took it.
    fn formula_edit_key(_editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// The font size (points) chosen in the toolbar, applied to what is selected.
    fn set_font_size(_editor: &mut BaseEditor, _pt: f32, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The items of a searchable dropdown of the toolbar that is the format's (a document's font lists); `None`: not its.
    fn searchable_menu_entries(_editor: &BaseEditor, _id: &str) -> Option<Vec<crate::chrome::MenuEntry>> {
        None
    }

    // ----- The sidebar (see `shell/chrome.rs`) ----------------------------------

    /// Before the sidebar is drawn (a workbook's fields pane follows the current cell into a pivot table and back out).
    fn sidebar_sync(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The panel of the ruler settings (a document's), while it is open: it is shown before the format's sidebar.
    fn ruler_panel(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// The pane that stays behind a dialog opened over it (a workbook's chart, sort, names or pivot pane; a presentation's
    /// animation pane): the dialog's key says which.
    fn dialog_background_panel(_editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// The dialog a dialog was opened from, kept in view behind it (the conditional formatting manager under its rule editor).
    fn dialog_parent_panel(_editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// Dialogs of the format that are shown whatever the open command (a document's merge and tab stop editors, a workbook's
    /// series editor and range picker).
    fn extra_dialogs(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Vec<ExtraDialog> {
        Vec::new()
    }

    /// The dialog in front blocks the pane behind it (it is drawn over, not usable).
    fn sidebar_blocked_by_dialog(_editor: &BaseEditor) -> bool {
        false
    }

    // ----- The title row (see `shell/chrome.rs`) -------------------------------

    /// The title row's button of the format's own mode (a presentation's: the one that closes the master view or the notes
    /// formatting, else the slide show's with its start menu); `icon_only` leaves its label out.
    fn title_mode_button(_editor: &BaseEditor, _weak: &WeakEntity<BaseEditor>, _icon_only: bool) -> Option<AnyElement> {
        None
    }

    // ----- The theme's colours (see `shell/theme_colors.rs`) ---------------------
    // The dialog of the palettes and the editor of a custom palette are shell's, one for every format. The theme itself is
    // the format's (a workbook's is in its workbook part, a document applies it to its flow), and so is the draft's place.
    // The defaults are the ones of a file whose theme is the model's own (a presentation).

    /// The draft that the theme's panel edits (`None` while the panel is closed).
    fn theme_panel(editor: &BaseEditor) -> Option<&crate::theme_panel::ThemePanel> {
        editor.shape_edit.theme_panel.as_ref()
    }

    /// The theme's panel opens with a fresh draft read from the file's theme (an open one is replaced).
    fn theme_panel_open(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.open_theme_panel(window, cx)
    }

    /// The draft is applied to the file's theme. The panel closes; it stays open with its error if a value is not valid.
    fn theme_panel_apply(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_theme_panel(window, cx)
    }

    /// The data grid of the chart being edited (`shell/chart_data.rs`), where the screen keeps it: with the shapes'
    /// panels by default; a document keeps it with its own chart panel.
    fn chart_data_window(editor: &BaseEditor) -> Option<&crate::chart_data::DataWindow> {
        editor.shape_edit.chart_data.as_ref()
    }

    /// The place the data grid of the chart being edited is kept in, to put one in or take it out. None: the screen
    /// keeps none (a worksheet's chart takes its data from the sheet's own cells).
    fn chart_data_slot(editor: &mut BaseEditor) -> Option<&mut Option<crate::chart_data::DataWindow>> {
        Some(&mut editor.shape_edit.chart_data)
    }

    /// The data of chart `shape` as the file has it (its workbook, or one made from its cached values), for the data
    /// grid. By default the chart is a shape of page `slide`; a document's is in its text.
    fn read_chart_data(editor: &BaseEditor, source: &ibis_formats::Source, slide: SlideId, shape: ibis_doc_model::ShapeId) -> Result<ibis_formats::ChartData, ibis_formats::Error> {
        source.chart_data(editor.presentation(), slide, shape)
    }

    /// Whether データの編集… can open chart `shape` (K0235): not chartEx, at least one series, and its workbook opens cleanly.
    fn can_open_chart_data(editor: &BaseEditor, source: &ibis_formats::Source, slide: SlideId, shape: ibis_doc_model::ShapeId) -> bool {
        source.chart_data_editable(editor.presentation(), slide, shape)
    }

    /// The data grid of chart `shape` changed: the chart is made anew from `data` (`book`: the grid's workbook model).
    /// By default the chart is a shape of page `slide` (`BaseEditor::apply_shape_chart_data`).
    fn apply_chart_data(editor: &mut BaseEditor, slide: SlideId, shape: ibis_doc_model::ShapeId, book: &Presentation, data: ibis_formats::ChartData, cx: &mut Context<BaseEditor>) {
        editor.apply_shape_chart_data(slide, shape, book, data, cx)
    }

    /// A field of the chart panel was typed in: what the panel holds is put in the chart. By default the chart is a
    /// shape (`BaseEditor::apply_chart_panel`).
    fn chart_panel_apply(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_chart_panel(window, cx)
    }

    /// The theme's ten colours the colour palettes show in their theme rows (`shell/chrome.rs`), in SpreadsheetML's order
    /// (lt1, dk1, lt2, dk2, accent1–6). Office's own by default, as it was before the hook: only a workbook's theme
    /// reaches the palettes (the file was asked for a workbook's theme part, which a presentation and a document lack).
    fn palette_theme_colors(editor: &BaseEditor) -> [ibis_doc_model::Rgb; 10] {
        // The file's own theme (a colour scheme chosen on the design tab shows in the palettes), Office's where it has none (#290).
        ibis_formats::workbook_theme_colors_from_slice(&editor.presentation().theme_colors)
    }

    /// The palettes the format offers: the id, the i18n key of the name, the colours by their scheme names (`dk1`, `accent1`, …).
    fn theme_palettes() -> Vec<(&'static str, &'static str, Vec<(&'static str, ibis_doc_model::Rgb)>)> {
        crate::theme_panel::THEME_PALETTES.iter().map(|p| (p.id, p.label_key, p.colors.to_vec())).collect()
    }

    /// The palette of that id (one of `theme_palettes`) becomes the file's theme colours.
    fn theme_palette_apply(editor: &mut BaseEditor, id: &str, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_theme_palette(id, window, cx)
    }

    // ----- Files (see `shell/file_actions.rs`) -----------------------------------

    /// A new file is shown (a document gets its default design).
    fn new_file_shown(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// What Escape does in the find field of the screen's find panel (GitHub issue #310: the real Word, Excel and PowerPoint, measured on Windows, `tasks/doc/test-design/issue-310.md`).
    const FIND_ESCAPE: FindEscape = FindEscape::Document;

    /// The find field of this screen's find panel when the panel has been opened.
    fn find_query_input(_editor: &BaseEditor) -> Option<Entity<gpui_kit::component::input::InputState>> {
        None
    }

    /// ファイル > 印刷…: the format asks what to print (a presentation's 印刷の設定, a document's and a workbook's print panels);
    /// `true` if it opened its panel, else the file is printed as it is.
    fn open_print_panel(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }

    /// Before the file is printed or exported (a document updates its fields and links if its settings say so).
    fn prepare_print_or_export(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// What the PDF of the file, for printing (`printing`) or for export, is made from.
    fn pdf_job(editor: &BaseEditor, _printing: bool) -> Result<PdfJob, String> {
        Ok(PdfJob { bytes: editor.current_bytes()?, slides: None, format: "pdf", args: None })
    }

    /// What the file written under `path` does not keep of this document, in words (a list), when the format writes less than the document has (a document saved as .odt): asked before the save, once,
    /// with 続ける and キャンセル (Office's compatibility check). `None`: nothing is lost.
    #[cfg(not(target_family = "wasm"))]
    fn save_loss(_editor: &BaseEditor, _path: &std::path::Path) -> Option<String> {
        None
    }

    /// The folder the save dialog opens in for a new file, when the format has a setting of its own for it (a workbook's
    /// 既定のローカル ファイルの保存場所).
    #[cfg(not(target_family = "wasm"))]
    fn new_file_save_folder(_editor: &BaseEditor) -> Option<std::path::PathBuf> {
        None
    }

    /// More arguments for this program's `--export` run of the open file (`BaseEditor::write_pdf_with`, `write_png`,
    /// `write_gif`): what the format's settings of the window say of the output (a document's print options and markup view).
    fn export_args(_editor: &BaseEditor) -> Vec<String> {
        Vec::new()
    }

    /// The window shows only the pages: the title row, the menu bar, the toolbar, the status bar and the right pane are
    /// not drawn (a document's フォーカス, DOCX-VIEW-006). The window's `render` asks.
    fn chrome_hidden(_editor: &BaseEditor) -> bool {
        false
    }

    // ----- Text edited in a box of the page's own kind (a document's floating text box; see `shell/text_edit.rs`) -------

    /// A text box of the document is being edited (the shell's own text editing session is not).
    fn box_edit_active(_editor: &BaseEditor) -> bool {
        false
    }

    /// The editing state of that box: the caret, the selection, the composing text.
    fn box_text_edit(_editor: &BaseEditor) -> Option<&crate::text_edit::TextEditing> {
        None
    }

    fn box_text_edit_mut(_editor: &mut BaseEditor) -> Option<&mut crate::text_edit::TextEditing> {
        None
    }

    /// The text body of that box.
    fn box_edit_body(_editor: &BaseEditor) -> Option<&ibis_doc_model::TextBody> {
        None
    }

    /// Editing the box is finished.
    fn box_edit_commit(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The text of the box changes at `start` (`remove` characters out, `insert` in): `Some(done)` if a box is being edited.
    fn box_edit_splice(_editor: &mut BaseEditor, _start: usize, _remove: usize, _insert: &str, _typing: bool, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        None
    }

    /// The edited box or its composing text changed: what is drawn from it is brought up to date.
    fn box_edit_changed(_editor: &mut BaseEditor) {}

    /// Where the box's characters are (for the caret and the selection).
    fn box_edit_positions(_editor: &BaseEditor) -> Option<crate::render::rich_text::TextPositions> {
        None
    }

    /// The frame of the box being edited in the window, and the pixels one EMU is there (for the place of the text before it is painted: `BaseEditor::text_geometry`).
    fn box_edit_window_frame(_editor: &BaseEditor) -> Option<(Bounds<Pixels>, f32)> {
        None
    }

    /// The x the caret keeps moving a line up or down.
    fn box_edit_goal_x(_editor: &BaseEditor) -> Option<(usize, f32)> {
        None
    }

    fn box_edit_set_goal_x(_editor: &mut BaseEditor, _goal: (usize, f32)) {}

    // ----- Opening a file (see `shell/read_file.rs`) -----------------------

    /// The file at `path` could not be parsed. Every format hears it, whatever the file's kind (a format that offers to
    /// repair what it failed to open keeps its own record).
    fn note_open_failed(_path: &std::path::Path) {}

    /// The file at `path` was opened. Every format hears it, whatever the file's kind.
    fn note_opened(_path: &std::path::Path) {}

    // ----- Scenario tests (see `shell/scenario.rs`) ------------------------

    /// The format's scenario tests: (name, function), run by
    /// `tests/scenarios.rs` on the main thread. Put them in
    /// `src/<format>/scenarios.rs` (under `#[cfg(feature = "scenarios")]`).
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn scenarios() -> Vec<(&'static str, fn())> {
        Vec::new()
    }

    /// The format's scenarios of bugs not fixed yet (its corpus reports and the like): a plain `cargo test` skips them,
    /// `--ignored` or `--include-ignored` runs them.
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn ignored_scenarios() -> Vec<(&'static str, fn())> {
        Vec::new()
    }

    // ----- The chrome (see `shell/chrome.rs`) -----------------------------

    /// Add to or connect the menus: the shell has put in the items every
    /// format shares and placeholders (disabled until connected, ids in
    /// `shell/chrome_defaults.rs`); connect them with `menus.connect(id, …)`
    /// or register commands with `menus.register(…)` (where they show is a line of `menu-layout/<screen>.tsv`, K0283).
    fn menus(_editor: &BaseEditor, _menus: &mut Menus) {}

    /// The menus the bar shows for this document (`ScreenMenus::bar` of the format's screen by default). A format that opens another kind of file in
    /// its screen names that file's own (a Visio drawing in the PDF screen: the drawing's four).
    fn bar_slots(_editor: &BaseEditor) -> Option<&'static [crate::menu_layout::BarSlot]> {
        Self::INFO.menus.bar
    }

    /// The common left part's 書式のコピー/貼り付け button: whether it is
    /// on (a format picked up, waiting to be put on), and what a click does.
    /// `None` leaves the button disabled.
    fn format_paint(_editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)> {
        None
    }

    /// コメントを追加: what ⌥⌘M does (the title row has no button for it: コメントを表示 is the one). `None`: the key does nothing.
    fn add_comment(_editor: &BaseEditor) -> Option<crate::chrome::Handler> {
        None
    }

    /// The title bar's コメントを表示 button: whether the comments are shown
    /// (the button is drawn filled), and what a click does. `None` leaves
    /// it disabled.
    fn show_comments(_editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)> {
        None
    }

    /// The format's own buttons of the title row, after コメントを表示 (a document's navigation pane, a presentation's notes
    /// pane). The row counts them for its room (`title_buttons_hidden`).
    fn title_buttons(_editor: &BaseEditor) -> Vec<TitleButton> {
        Vec::new()
    }

    /// Words after the file name in the title row (a workbook with several sheets selected: `[グループ]`).
    fn title_suffix(_editor: &BaseEditor) -> Option<String> {
        None
    }

    /// The screen's own lines of the commands' table at `part` (`chrome_defaults::menus`): what only this screen has in a
    /// shared menu, and the whole of a menu only it has. They are placeholders as the shared ones are (`menus` connects them).
    fn menu_items(_editor: &BaseEditor, _part: crate::chrome::MenuPart) -> Vec<crate::chrome::MenuEntry> {
        Vec::new()
    }

    /// The screen's own buttons of the toolbar's left part, between メニューを検索 and 書式のコピー/貼り付け (新しいスライド,
    /// スペル チェックと文章校正).
    fn toolbar_left(_editor: &BaseEditor) -> Vec<ToolItem> {
        Vec::new()
    }

    /// The toolbar's right half, for what is selected. Empty: the toolbar ends with its left part.
    fn toolbar_right(_editor: &BaseEditor) -> Vec<ToolItem> {
        Vec::new()
    }

    /// The scene the toolbar is in (what is selected makes the right half of the toolbar differ): one of the ids
    /// `toolbar_layout::scenes` lists for the format. Empty: the toolbar of this state cannot be customized.
    fn toolbar_scene(_editor: &BaseEditor) -> &'static str {
        ""
    }

    /// After a model is read (a file opened or loaded again): the format lays out or fills in what its pages need before they are
    /// shown (a document's pages and fields, a workbook's pivot tables and row heights). Every format is asked, each does its own;
    /// `reloaded` is false for the first window of a file. `file_name` is the file's name, if it has one.
    fn prepare_model(_presentation: &mut Presentation, _resources: &crate::render::shape_view::Resources, _text_system: &TextSystem, _file_name: Option<&str>, _reloaded: bool) {}

    /// `prepare_model` (`reloaded`) of a file being opened, for up to a turn of the window's thread (`WINDOW_TURN`), so that the window draws and takes keys in between (K0426). Called with the
    /// same `progress` until it returns true: until then the presentation is not shown and nothing else reads it. A format whose files are quickly prepared does it in one go.
    fn prepare_model_in_turns(
        presentation: &mut Presentation,
        resources: &crate::render::shape_view::Resources,
        text_system: &TextSystem,
        file_name: Option<&str>,
        _progress: &mut PrepareProgress,
    ) -> bool {
        Self::prepare_model(presentation, resources, text_system, file_name, true);
        true
    }

    /// The Home tab's command list gets these buttons after the toolbar's own (a presentation: its title-bar menus).
    fn menu_buttons(_editor: &BaseEditor) -> Vec<ToolItem> {
        Vec::new()
    }

    /// Modal or modeless dialog of the format (`modal_named` / `modeless_named`): evaluated ahead of the right pane so open resident panels (including AI assistant) never shadow dialogs (K0247).
    fn dialog(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// The sidebar's content. `None`: nothing to show (no sidebar).
    fn sidebar(_editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// Active resident right-pane panel keys of this format (K0251: centralized stack ordering in shell).
    fn right_pane_candidates(_editor: &BaseEditor) -> Vec<&'static str> {
        Vec::new()
    }

    /// Render the chosen resident right-pane panel `key` for this format (K0251).
    fn render_right_pane_panel(_editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        None
    }

    /// Close only the resident right-pane panel `key` when the shared right-pane × button is clicked (K0251).
    fn close_right_pane_panel(_editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {}

    /// The tabs across the sidebar's top, for the panels that stand side by
    /// side (a workbook's 書式設定・グラフ エディター・データの入力規則).
    fn sidebar_tabs() -> Vec<crate::chrome::SidebarTab> {
        Vec::new()
    }

    /// Whether the right pane has something to show when it is opened with no panel chosen (a workbook: what is
    /// selected; a presentation: the slide's or the shape's size and position). A document's shows only a panel opened
    /// for it (書式・コメント・検索…), so its title-row button cannot open the pane by itself. A pane with something to show
    /// starts shut when a file opens (it would take the room of the sheet or the slide) and the Window menu has its toggle; a
    /// document's is open from the start in a file that can be edited, and its menu has no toggle.
    fn sidebar_on_request() -> bool {
        false
    }

    /// The right pane was shown or hidden by its button (`BaseEditor::toggle_sidebar`; `sidebar_open` says which): the
    /// format chooses what the pane is for (a presentation's アニメーション ウィンドウ, a workbook's selection).
    fn sidebar_toggled(_editor: &mut BaseEditor) {}

    /// The screen's Ink panel is open in the sidebar (the title row's Draw button is drawn filled, and a press closes it).
    fn ink_panel_open(_editor: &BaseEditor) -> bool {
        false
    }

    /// Closes the screen's Ink panel (a press on the title row's Draw button while it is open).
    fn close_ink_panel(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {}

    /// Commands ran as an undo step (`BaseEditor::run`); `structural` when the sections or the slides' order changed. The
    /// format brings what it keeps beside the document in step (a presentation's summary zooms, its notes field's typing).
    fn commands_ran(_editor: &mut BaseEditor, _structural: bool, _cx: &mut Context<BaseEditor>) {}

    /// Delete, when the format has a selection of its own inside the selected shape (a vertex while a shape's points are
    /// edited): true when the format took it, and the shapes are left.
    fn delete_own_selection(_editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> bool {
        false
    }
}


/// What the shell asks of the open document's format, as an object: `with_format!` and the driver table (`driver`) call it. A format
/// writes only a [`FormatEditor`]; [`Driver<F>`] turns it into this (so that the shell never names a format's type) and the app
/// lists the three in `DRIVERS` (`format_drivers.rs`). A new format is a crate with a `FormatEditor` and a line there.
pub trait FormatDriver: Sync {
    fn info(&self) -> &'static FormatInfo;
    fn page_noun(&self) -> &'static str;
    fn fit_tooltip(&self) -> &'static str;
    fn slides(&self) -> bool;
    fn shapes(&self) -> bool;
    fn can_fit(&self) -> bool;
    fn new_state(&self, presentation: &Presentation, window: &mut Window, cx: &mut Context<BaseEditor>) -> Box<dyn FormatState>;
    fn new_prefs(&self) -> Box<dyn std::any::Any>;
    fn resources_renewed(&self, _editor: &mut BaseEditor);
    fn initial_zoom(&self, _editor: &BaseEditor) -> Option<f32>;
    fn narrow_open_zoom(&self, _editor: &BaseEditor, _view_width: f32) -> Option<f32>;
    fn workspace_content(&self, editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent;
    fn zoom_anchor(&self, _editor: &BaseEditor, _ws: Bounds<Pixels>) -> Option<Point<Pixels>>;
    fn zoom_scroll_offset(
        &self,
        _editor: &BaseEditor,
        _before: &WorkspaceContent,
        _after: &WorkspaceContent,
        _old: Point<Pixels>,
        _ws: Bounds<Pixels>,
        _anchor: Point<Pixels>,
    ) -> Option<Point<Pixels>>;
    fn after_zoom_scroll(&self, _editor: &mut BaseEditor);
    fn step_page(&self, _editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn show_page(&self, _editor: &mut BaseEditor, _slide: SlideId, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn page_changed(&self, _editor: &mut BaseEditor, _from: SlideId, _to: SlideId);
    fn confirm_rows(&self, _editor: &mut BaseEditor, _page: Option<SlideId>) -> bool;
    fn confirm_next_rows(&self, _editor: &mut BaseEditor) -> bool;
    fn rows_unconfirmed(&self, _editor: &BaseEditor) -> usize;
    fn sheets_read(&self, _editor: &mut BaseEditor, _text_system: &TextSystem, _pages: &[SlideId]);
    fn shows_pages_at(&self, _editor: &BaseEditor, _position: Point<Pixels>) -> bool;
    fn before_render(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn render_body(&self, editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> AnyElement;
    fn show_status_page_count(&self, _editor: &BaseEditor) -> bool;
    fn status_items(&self, _editor: &BaseEditor) -> Vec<SharedString>;
    fn status_items_at_right(&self) -> bool;
    fn status_hint(&self, _editor: &BaseEditor) -> Option<SharedString>;
    fn status_tab_scroll(&self, _editor: &BaseEditor) -> Option<ScrollHandle>;
    fn wants_text_input(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn tap_on_text_place(&self, _editor: &BaseEditor, _point: Point<Pixels>) -> bool;
    fn ime_thick_clause(&self, _editor: &BaseEditor) -> Option<Range<usize>>;
    fn input_place(&self, _editor: &BaseEditor) -> Option<Bounds<Pixels>>;
    fn typing_outside_the_body(&self, _editor: &BaseEditor, _window: &Window, _cx: &App) -> bool;
    fn typing_view(&self, _editor: &BaseEditor, _view: Bounds<Pixels>) -> Bounds<Pixels>;
    fn reveal_input_by_itself(&self, _editor: &mut BaseEditor, _view: Bounds<Pixels>) -> bool;
    fn tap_on_text_field(&self, _editor: &BaseEditor, _point: Point<Pixels>) -> bool;
    fn text_for_range(&self, _editor: &mut BaseEditor, _range: Range<usize>, _adjusted: &mut Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<String>;
    fn selected_text_range(&self, _editor: &mut BaseEditor, _ignore_disabled_input: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<UTF16Selection>;
    fn marked_text_range(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Range<usize>>;
    fn unmark_text(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn marked_text(&self, _editor: &BaseEditor) -> Option<String>;
    fn replace_text_in_range(&self, _editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn replace_and_mark_text_in_range(&self, _editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _selected: Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn set_ime_clauses(&self, _editor: &mut BaseEditor, _clauses: Vec<ImeClause>, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn bounds_for_range(&self, _editor: &mut BaseEditor, _range: Range<usize>, _element: Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Bounds<Pixels>>;
    fn text_vertical(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn character_index_for_point(&self, _editor: &mut BaseEditor, _point: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<usize>;
    fn insert_symbol(&self, _editor: &mut BaseEditor, _c: char, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn insert_made_picture(&self, _editor: &mut BaseEditor, _name: &str, _data: Vec<u8>, _cx: &mut Context<BaseEditor>);
    fn range_pick_active(&self, _editor: &BaseEditor) -> bool;
    fn finish_range_pick(&self, _editor: &mut BaseEditor, _accept: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn range_pick_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn back(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn close_dialog(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn discard_dialog(&self, _editor: &mut BaseEditor, _key: &'static str);
    fn keeps_sidebar_after_dialog(&self, _editor: &BaseEditor) -> bool;
    fn autocorrect_dialog_parent_open(&self, _editor: &BaseEditor) -> bool;
    fn autocorrect_panel_mut<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut crate::autocorrect::AutoCorrectPanel>;
    fn dialog_arrow_step(&self, _editor: &mut BaseEditor, _step: i32, _cx: &mut Context<BaseEditor>) -> bool;
    fn panel_message_shown(&self, _editor: &mut BaseEditor);
    fn panel_message_dismissed(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn panel_message_origin(&self, _editor: &BaseEditor) -> Option<Point<Pixels>>;
    fn panel_message_anchored(&self, _editor: &BaseEditor) -> bool;
    fn panel_message_measured(&self, _editor: &mut BaseEditor, _bounds: Bounds<Pixels>, _cx: &mut Context<BaseEditor>);
    fn infobar_kind(&self, _editor: &BaseEditor) -> Option<crate::infobar::InfoBarKind>;
    fn signature_report(&self, _editor: &BaseEditor) -> Option<String>;
    fn infobar_action(&self, _editor: &mut BaseEditor, _kind: crate::infobar::InfoBarKind, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn infobar_spec(&self, _kind: crate::infobar::InfoBarKind) -> Option<crate::infobar::InfoBarSpec>;
    fn infobar_title_suffix(&self, _editor: &BaseEditor, _kind: crate::infobar::InfoBarKind) -> Option<String>;
    fn workspace_page_layout_shown(&self, _editor: &BaseEditor) -> bool;
    fn workspace_page_layout(&self, _editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement>;
    fn workspace_main_pane_lead(&self, _editor: &BaseEditor) -> Point<Pixels>;
    fn workspace_cell_area_insets(&self, _editor: &BaseEditor) -> (Pixels, Pixels, Pixels);
    fn workspace_cell_editor(&self, _editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement>;
    fn workspace_frozen_panes(&self, _editor: &BaseEditor, _layout: crate::editor::SlideLayout, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Vec<AnyElement>;
    fn workspace_headers(&self, _editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement>;
    fn workspace_split_scrollbars(&self, _editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<Vec<AnyElement>>;
    fn workspace_page_break_preview_on(&self, _editor: &BaseEditor) -> bool;
    fn workspace_sheet_frame(&self, _editor: &BaseEditor) -> Option<EmuRect>;
    fn workspace_hide_ink(&self, _editor: &BaseEditor) -> bool;
    fn shape_guide_targets(&self, _editor: &BaseEditor) -> (Vec<i64>, Vec<i64>);
    fn workspace_sheet_overlays(&self, _editor: &BaseEditor, _scale: f32, _cx: &mut Context<BaseEditor>) -> SheetOverlays;
    fn workspace_shape_design_mode(&self, _editor: &BaseEditor) -> bool;
    fn workspace_shape_has_right_click(&self, _editor: &BaseEditor) -> bool;
    fn workspace_shape_right_down(&self, _editor: &mut BaseEditor, _id: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn workspace_grid_down(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn workspace_key_context(&self) -> &'static str;
    fn workspace_page_shadow(&self) -> bool;
    fn register_actions(&self, _root: Stateful<Div>, _cx: &mut Context<BaseEditor>) -> Stateful<Div>;
    fn cancel_tool_early(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn cancel_tool_late(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn pointer_move_early(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn pointer_move(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn pointer_up_early(&self, _editor: &mut BaseEditor);
    fn pointer_up(&self, _editor: &mut BaseEditor, _event: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn insert_mode_on(&self, _editor: &BaseEditor) -> bool;
    fn range_pick_move(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn range_pick_down(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn range_pick_up(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn range_pick_key(&self, _editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn range_pick_suspend_drag(&self, _editor: &mut BaseEditor, _window: &mut Window);
    fn root_event_surface(&self, _editor: &BaseEditor, _cx: &Context<BaseEditor>) -> Option<AnyElement>;
    fn text_keys_here(&self, _editor: &BaseEditor, _window: &Window, _cx: &App) -> bool;
    fn format_key(&self, _editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn crop_fields_synced(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn zoom_set(&self, _editor: &mut BaseEditor, _zoom: Option<f32>);
    fn view_from_model(&self, _editor: &mut BaseEditor);
    fn model_from_peer(&self, _editor: &mut BaseEditor);
    fn view_kept(&self, _editor: &BaseEditor) -> Option<Box<dyn std::any::Any>>;
    fn view_put_back(&self, _editor: &mut BaseEditor, _kept: &dyn std::any::Any, _zoom: Option<f32>, _scroll: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn autorecover_minutes(&self, _editor: &BaseEditor) -> Option<u32>;
    fn set_autorecover_minutes(&self, _editor: &mut BaseEditor, _minutes: u32, _cx: &mut Context<BaseEditor>);
    fn used_fonts(&self, _editor: &BaseEditor) -> Vec<String>;
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn used_text(&self, _editor: &BaseEditor) -> Option<String>;
    fn replace_fonts(&self, _editor: &mut BaseEditor, _target: &str, _replacement: &str, _cx: &mut Context<BaseEditor>) -> usize;
    fn page_when_current_gone(&self, _editor: &BaseEditor) -> Option<SlideId>;
    fn history_held(&self, _editor: &BaseEditor) -> bool;
    fn typed_history(&self, _editor: &BaseEditor) -> Option<(bool, bool)>;
    fn step_typed_history(&self, _editor: &mut BaseEditor, _back: bool, _cx: &mut Context<BaseEditor>) -> bool;
    fn history_applied_early(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn history_applied(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn modifiers_changed(&self, _editor: &mut BaseEditor, _event: &ModifiersChangedEvent, _cx: &mut Context<BaseEditor>);
    fn workspace_wheel(&self, _editor: &mut BaseEditor, _event: &ScrollWheelEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn shape_press_early(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _cx: &mut Context<BaseEditor>) -> bool;
    fn shape_press(&self, _editor: &mut BaseEditor, _shape: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn show_start(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn show_end(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn show_running(&self, _editor: &BaseEditor) -> bool;
    fn show_step(&self, _editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn show_to_end(&self, _editor: &mut BaseEditor, _last: bool, _cx: &mut Context<BaseEditor>);
    fn show_element(&self, _editor: &BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<AnyElement>;
    fn show_in_main(&self, _editor: &BaseEditor) -> bool;
    fn touch_hits_selection(&self, _editor: &BaseEditor, _position: Point<Pixels>, _reach: f32) -> bool;
    fn drop_pictures(&self, _editor: &mut BaseEditor, _items: Vec<(String, Vec<u8>)>, _position: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn touch_grab_selection_handle(&self, _editor: &mut BaseEditor, _position: Point<Pixels>, _reach: f32) -> Option<Point<Pixels>>;
    fn touch_text_ends(&self, _editor: &BaseEditor) -> Vec<(bool, f32, f32, f32)>;
    fn open_link_panel_for_page(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn panel_opening(&self, _editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel);
    fn panel_closed(&self, _editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel);
    fn edit_blocked_by_file(&self, _editor: &BaseEditor) -> bool;
    fn add_page_blocked(&self, _editor: &BaseEditor) -> bool;
    fn document_loaded(&self, _editor: &mut BaseEditor);
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    fn file_opened(&self, _editor: &mut BaseEditor);
    fn save_refused(&self, _editor: &BaseEditor) -> Option<String>;
    fn model_for_save<'a>(&self, _editor: &'a BaseEditor) -> std::borrow::Cow<'a, Presentation>;
    fn model_with_unentered(&self, _editor: &BaseEditor) -> Option<Presentation>;
    #[cfg(not(target_family = "wasm"))]
    fn backup_before_write(&self, _editor: &BaseEditor, _path: &std::path::Path);
    fn selected_pages(&self, _editor: &BaseEditor) -> Vec<SlideId>;
    fn clear_page_selection(&self, _editor: &mut BaseEditor);
    fn page_list_row(&self, _editor: &BaseEditor, _index: usize) -> usize;
    fn text_edit_starting(&self, _editor: &mut BaseEditor);
    fn text_key_early(&self, _editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn toggle_text_characters(&self, _editor: &mut BaseEditor, _toggle: crate::text_keys::CharacterToggle, _cx: &mut Context<BaseEditor>) -> bool;
    fn own_text_copy(&self, _editor: &mut BaseEditor, _cut: bool, _cx: &mut Context<BaseEditor>) -> Option<bool>;
    fn own_text_paste(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<bool>;
    fn link_under_pointer(&self, _editor: &BaseEditor, _position: Point<Pixels>) -> bool;
    fn link_pressed(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn selection_context(&self, _editor: &BaseEditor, _state: &mut crate::menu_context::ContextState);
    fn soft_keyboard_target(&self, _editor: &BaseEditor) -> Option<crate::keyboard_toolbar::Target>;
    fn crop_target(&self, _editor: &BaseEditor) -> Option<(crate::crop_mode::CropTarget, EmuRect, ibis_doc_model::Crop)>;
    fn crop_keep(&self, _editor: &mut BaseEditor, _target: &crate::crop_mode::CropTarget, _full: EmuRect, _crop: ibis_doc_model::Crop, _cx: &mut Context<BaseEditor>);
    fn crop_pointer(&self, _editor: &BaseEditor, _target: &crate::crop_mode::CropTarget, _position: Point<Pixels>) -> Option<(f64, f64)>;
    fn open_sidebar(&self, _editor: &mut BaseEditor, _id: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn draw_command(&self, _editor: &BaseEditor, _command: crate::draw_menu::DrawCommand) -> Option<crate::chrome::Handler>;
    fn note_copied_shapes(&self, _editor: &mut BaseEditor, _shapes: &[ibis_doc_model::Shape], _stamp: u64);
    fn place_pasted_shapes(&self, _editor: &mut BaseEditor, _shapes: &mut [ibis_doc_model::Shape], _stamp: u64);
    fn paste_shapes_in_text(&self, _editor: &mut BaseEditor, _shapes: Vec<ibis_doc_model::Shape>, _groups: Vec<ibis_doc_model::ShapeGroup>, _cx: &mut Context<BaseEditor>) -> bool;
    fn body_popup_lines(&self, _editor: &BaseEditor) -> Vec<crate::chrome::MenuEntry>;
    fn panel_menu_extras(&self, _editor: &BaseEditor, _panel: crate::shape_state::ShapePanel) -> Vec<crate::chrome::MenuEntry>;
    fn own_edit_open(&self, _editor: &BaseEditor) -> bool;
    fn has_pending_edit(&self, _editor: &BaseEditor) -> bool;
    fn enter_pending_edit(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn relayout_if_changed(&self, _editor: &mut BaseEditor);
    fn formula_edit_key(&self, _editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn set_font_size(&self, _editor: &mut BaseEditor, _pt: f32, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn searchable_menu_entries(&self, _editor: &BaseEditor, _id: &str) -> Option<Vec<crate::chrome::MenuEntry>>;
    fn sidebar_sync(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn ruler_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn dialog_background_panel(&self, _editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn dialog_parent_panel(&self, _editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn extra_dialogs(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Vec<ExtraDialog>;
    fn sidebar_blocked_by_dialog(&self, _editor: &BaseEditor) -> bool;
    fn title_mode_button(&self, _editor: &BaseEditor, _weak: &WeakEntity<BaseEditor>, _icon_only: bool) -> Option<AnyElement>;
    fn theme_panel<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::theme_panel::ThemePanel>;
    fn theme_panel_open(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn theme_panel_apply(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn chart_data_window<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::chart_data::DataWindow>;
    fn chart_data_slot<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut Option<crate::chart_data::DataWindow>>;
    fn read_chart_data(&self, _editor: &BaseEditor, _source: &ibis_formats::Source, _slide: SlideId, _shape: ibis_doc_model::ShapeId) -> Result<ibis_formats::ChartData, ibis_formats::Error>;
    fn can_open_chart_data(&self, _editor: &BaseEditor, _source: &ibis_formats::Source, _slide: SlideId, _shape: ibis_doc_model::ShapeId) -> bool;
    fn apply_chart_data(&self, _editor: &mut BaseEditor, _slide: SlideId, _shape: ibis_doc_model::ShapeId, _book: &Presentation, _data: ibis_formats::ChartData, _cx: &mut Context<BaseEditor>);
    fn chart_panel_apply(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn palette_theme_colors(&self, _editor: &BaseEditor) -> [ibis_doc_model::Rgb; 10];
    fn theme_palettes(&self) -> Vec<(&'static str, &'static str, Vec<(&'static str, ibis_doc_model::Rgb)>)>;
    fn theme_palette_apply(&self, _editor: &mut BaseEditor, _id: &str, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn new_file_shown(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn open_print_panel(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool;
    fn find_escape(&self) -> FindEscape;
    fn find_query_input(&self, _editor: &BaseEditor) -> Option<Entity<gpui_kit::component::input::InputState>>;
    fn prepare_print_or_export(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn pdf_job(&self, editor: &BaseEditor, _printing: bool) -> Result<PdfJob, String>;
    #[cfg(not(target_family = "wasm"))]
    fn save_loss(&self, _editor: &BaseEditor, _path: &std::path::Path) -> Option<String>;
    #[cfg(not(target_family = "wasm"))]
    fn new_file_save_folder(&self, _editor: &BaseEditor) -> Option<std::path::PathBuf>;
    fn export_args(&self, _editor: &BaseEditor) -> Vec<String>;
    fn chrome_hidden(&self, _editor: &BaseEditor) -> bool;
    fn box_edit_active(&self, _editor: &BaseEditor) -> bool;
    fn box_text_edit<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::text_edit::TextEditing>;
    fn box_text_edit_mut<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut crate::text_edit::TextEditing>;
    fn box_edit_body<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a ibis_doc_model::TextBody>;
    fn box_edit_commit(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn box_edit_splice(&self, _editor: &mut BaseEditor, _start: usize, _remove: usize, _insert: &str, _typing: bool, _cx: &mut Context<BaseEditor>) -> Option<bool>;
    fn box_edit_changed(&self, _editor: &mut BaseEditor);
    fn box_edit_positions(&self, _editor: &BaseEditor) -> Option<crate::render::rich_text::TextPositions>;
    fn box_edit_window_frame(&self, _editor: &BaseEditor) -> Option<(Bounds<Pixels>, f32)>;
    fn box_edit_goal_x(&self, _editor: &BaseEditor) -> Option<(usize, f32)>;
    fn box_edit_set_goal_x(&self, _editor: &mut BaseEditor, _goal: (usize, f32));
    fn note_open_failed(&self, _path: &std::path::Path);
    fn note_opened(&self, _path: &std::path::Path);
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn scenarios(&self) -> Vec<(&'static str, fn())>;
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn ignored_scenarios(&self) -> Vec<(&'static str, fn())>;
    fn menus(&self, _editor: &BaseEditor, _menus: &mut Menus);
    fn bar_slots(&self, _editor: &BaseEditor) -> Option<&'static [crate::menu_layout::BarSlot]>;
    fn format_paint(&self, _editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)>;
    fn add_comment(&self, _editor: &BaseEditor) -> Option<crate::chrome::Handler>;
    fn show_comments(&self, _editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)>;
    fn title_buttons(&self, _editor: &BaseEditor) -> Vec<TitleButton>;
    fn title_suffix(&self, _editor: &BaseEditor) -> Option<String>;
    fn toolbar_left(&self, _editor: &BaseEditor) -> Vec<ToolItem>;
    fn toolbar_right(&self, _editor: &BaseEditor) -> Vec<ToolItem>;
    fn toolbar_scene(&self, _editor: &BaseEditor) -> &'static str;
    fn menu_items(&self, _editor: &BaseEditor, _part: crate::chrome::MenuPart) -> Vec<crate::chrome::MenuEntry>;
    fn prepare_model(&self, _presentation: &mut Presentation, _resources: &crate::render::shape_view::Resources, _text_system: &TextSystem, _file_name: Option<&str>, _reloaded: bool);
    fn prepare_model_in_turns(
        &self,
        presentation: &mut Presentation,
        resources: &crate::render::shape_view::Resources,
        text_system: &TextSystem,
        file_name: Option<&str>,
        progress: &mut PrepareProgress,
    ) -> bool;
    fn menu_buttons(&self, _editor: &BaseEditor) -> Vec<ToolItem>;
    fn dialog(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn sidebar(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn right_pane_candidates(&self, _editor: &BaseEditor) -> Vec<&'static str>;
    fn render_right_pane_panel(&self, _editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel>;
    fn close_right_pane_panel(&self, _editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>);
    fn sidebar_tabs(&self) -> Vec<crate::chrome::SidebarTab>;
    fn sidebar_on_request(&self) -> bool;
    fn sidebar_toggled(&self, _editor: &mut BaseEditor);
    fn ink_panel_open(&self, _editor: &BaseEditor) -> bool;
    fn close_ink_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>);
    fn commands_ran(&self, _editor: &mut BaseEditor, _structural: bool, _cx: &mut Context<BaseEditor>);
    fn delete_own_selection(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> bool;
}

/// A format's [`FormatEditor`] as a [`FormatDriver`]: each method calls the format's own.
pub struct Driver<F>(std::marker::PhantomData<fn() -> F>);

impl<F> Driver<F> {
    pub const fn new() -> Self {
        Driver(std::marker::PhantomData)
    }
}

impl<F: FormatEditor> FormatDriver for Driver<F> {
    fn info(&self) -> &'static FormatInfo {
        F::INFO
    }
    fn page_noun(&self) -> &'static str {
        F::PAGE_NOUN
    }
    fn fit_tooltip(&self) -> &'static str {
        F::FIT_TOOLTIP
    }
    fn slides(&self) -> bool {
        F::SLIDES
    }
    fn shapes(&self) -> bool {
        F::SHAPES
    }
    fn can_fit(&self) -> bool {
        F::CAN_FIT
    }
    fn new_state(&self, presentation: &Presentation, window: &mut Window, cx: &mut Context<BaseEditor>) -> Box<dyn FormatState> {
        F::new_state(presentation, window, cx)
    }
    fn new_prefs(&self) -> Box<dyn std::any::Any> {
        F::new_prefs()
    }
    fn resources_renewed(&self, _editor: &mut BaseEditor) {
        F::resources_renewed(_editor)
    }
    fn initial_zoom(&self, _editor: &BaseEditor) -> Option<f32> {
        F::initial_zoom(_editor)
    }
    fn narrow_open_zoom(&self, _editor: &BaseEditor, _view_width: f32) -> Option<f32> {
        F::narrow_open_zoom(_editor, _view_width)
    }
    fn workspace_content(&self, editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent {
        F::workspace_content(editor, workspace)
    }
    fn zoom_anchor(&self, _editor: &BaseEditor, _ws: Bounds<Pixels>) -> Option<Point<Pixels>> {
        F::zoom_anchor(_editor, _ws)
    }
    fn zoom_scroll_offset(
        &self,
        _editor: &BaseEditor,
        _before: &WorkspaceContent,
        _after: &WorkspaceContent,
        _old: Point<Pixels>,
        _ws: Bounds<Pixels>,
        _anchor: Point<Pixels>,
    ) -> Option<Point<Pixels>> {
        F::zoom_scroll_offset(_editor, _before, _after, _old, _ws, _anchor)
    }
    fn after_zoom_scroll(&self, _editor: &mut BaseEditor) {
        F::after_zoom_scroll(_editor)
    }
    fn step_page(&self, _editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::step_page(_editor, _forward, _window, _cx)
    }
    fn show_page(&self, _editor: &mut BaseEditor, _slide: SlideId, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::show_page(_editor, _slide, _window, _cx)
    }
    fn page_changed(&self, _editor: &mut BaseEditor, _from: SlideId, _to: SlideId) {
        F::page_changed(_editor, _from, _to)
    }
    fn confirm_rows(&self, _editor: &mut BaseEditor, _page: Option<SlideId>) -> bool {
        F::confirm_rows(_editor, _page)
    }
    fn confirm_next_rows(&self, _editor: &mut BaseEditor) -> bool {
        F::confirm_next_rows(_editor)
    }
    fn rows_unconfirmed(&self, _editor: &BaseEditor) -> usize {
        F::rows_unconfirmed(_editor)
    }
    fn sheets_read(&self, _editor: &mut BaseEditor, _text_system: &TextSystem, _pages: &[SlideId]) {
        F::sheets_read(_editor, _text_system, _pages)
    }
    fn shows_pages_at(&self, _editor: &BaseEditor, _position: Point<Pixels>) -> bool {
        F::shows_pages_at(_editor, _position)
    }
    fn before_render(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::before_render(_editor, _window, _cx)
    }
    fn render_body(&self, editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> AnyElement {
        F::render_body(editor, window, cx)
    }
    fn show_status_page_count(&self, _editor: &BaseEditor) -> bool {
        F::show_status_page_count(_editor)
    }
    fn status_items(&self, _editor: &BaseEditor) -> Vec<SharedString> {
        F::status_items(_editor)
    }
    fn status_items_at_right(&self) -> bool {
        F::status_items_at_right()
    }
    fn status_hint(&self, _editor: &BaseEditor) -> Option<SharedString> {
        F::status_hint(_editor)
    }
    fn status_tab_scroll(&self, _editor: &BaseEditor) -> Option<ScrollHandle> {
        F::status_tab_scroll(_editor)
    }
    fn wants_text_input(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::wants_text_input(_editor, _window, _cx)
    }
    fn tap_on_text_place(&self, _editor: &BaseEditor, _point: Point<Pixels>) -> bool {
        F::tap_on_text_place(_editor, _point)
    }
    fn ime_thick_clause(&self, _editor: &BaseEditor) -> Option<Range<usize>> {
        F::ime_thick_clause(_editor)
    }
    fn input_place(&self, _editor: &BaseEditor) -> Option<Bounds<Pixels>> {
        F::input_place(_editor)
    }
    fn typing_outside_the_body(&self, _editor: &BaseEditor, _window: &Window, _cx: &App) -> bool {
        F::typing_outside_the_body(_editor, _window, _cx)
    }
    fn typing_view(&self, _editor: &BaseEditor, _view: Bounds<Pixels>) -> Bounds<Pixels> {
        F::typing_view(_editor, _view)
    }
    fn reveal_input_by_itself(&self, _editor: &mut BaseEditor, _view: Bounds<Pixels>) -> bool {
        F::reveal_input_by_itself(_editor, _view)
    }
    fn tap_on_text_field(&self, _editor: &BaseEditor, _point: Point<Pixels>) -> bool {
        F::tap_on_text_field(_editor, _point)
    }
    fn text_for_range(&self, _editor: &mut BaseEditor, _range: Range<usize>, _adjusted: &mut Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<String> {
        F::text_for_range(_editor, _range, _adjusted, _window, _cx)
    }
    fn selected_text_range(&self, _editor: &mut BaseEditor, _ignore_disabled_input: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<UTF16Selection> {
        F::selected_text_range(_editor, _ignore_disabled_input, _window, _cx)
    }
    fn marked_text_range(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Range<usize>> {
        F::marked_text_range(_editor, _window, _cx)
    }
    fn marked_text(&self, _editor: &BaseEditor) -> Option<String> {
        F::marked_text(_editor)
    }
    fn unmark_text(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::unmark_text(_editor, _window, _cx)
    }
    fn replace_text_in_range(&self, _editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::replace_text_in_range(_editor, _range, _text, _window, _cx)
    }
    fn replace_and_mark_text_in_range(&self, _editor: &mut BaseEditor, _range: Option<Range<usize>>, _text: &str, _selected: Option<Range<usize>>, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::replace_and_mark_text_in_range(_editor, _range, _text, _selected, _window, _cx)
    }
    fn set_ime_clauses(&self, _editor: &mut BaseEditor, _clauses: Vec<ImeClause>, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::set_ime_clauses(_editor, _clauses, _window, _cx)
    }
    fn bounds_for_range(&self, _editor: &mut BaseEditor, _range: Range<usize>, _element: Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Bounds<Pixels>> {
        F::bounds_for_range(_editor, _range, _element, _window, _cx)
    }
    fn text_vertical(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::text_vertical(_editor, _window, _cx)
    }
    fn character_index_for_point(&self, _editor: &mut BaseEditor, _point: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<usize> {
        F::character_index_for_point(_editor, _point, _window, _cx)
    }
    fn insert_symbol(&self, _editor: &mut BaseEditor, _c: char, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::insert_symbol(_editor, _c, _window, _cx)
    }
    fn insert_made_picture(&self, _editor: &mut BaseEditor, _name: &str, _data: Vec<u8>, _cx: &mut Context<BaseEditor>) {
        F::insert_made_picture(_editor, _name, _data, _cx)
    }
    fn range_pick_active(&self, _editor: &BaseEditor) -> bool {
        F::range_pick_active(_editor)
    }
    fn finish_range_pick(&self, _editor: &mut BaseEditor, _accept: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::finish_range_pick(_editor, _accept, _window, _cx)
    }
    fn range_pick_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::range_pick_panel(_editor, _cx)
    }
    fn back(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::back(_editor, _window, _cx)
    }
    fn close_dialog(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::close_dialog(_editor, _window, _cx)
    }
    fn discard_dialog(&self, _editor: &mut BaseEditor, _key: &'static str) {
        F::discard_dialog(_editor, _key)
    }
    fn keeps_sidebar_after_dialog(&self, _editor: &BaseEditor) -> bool {
        F::keeps_sidebar_after_dialog(_editor)
    }
    fn autocorrect_dialog_parent_open(&self, _editor: &BaseEditor) -> bool {
        F::autocorrect_dialog_parent_open(_editor)
    }
    fn autocorrect_panel_mut<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut crate::autocorrect::AutoCorrectPanel> {
        F::autocorrect_panel_mut(_editor)
    }
    fn dialog_arrow_step(&self, _editor: &mut BaseEditor, _step: i32, _cx: &mut Context<BaseEditor>) -> bool {
        F::dialog_arrow_step(_editor, _step, _cx)
    }
    fn panel_message_shown(&self, _editor: &mut BaseEditor) {
        F::panel_message_shown(_editor)
    }
    fn panel_message_dismissed(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::panel_message_dismissed(_editor, _cx)
    }
    fn panel_message_origin(&self, _editor: &BaseEditor) -> Option<Point<Pixels>> {
        F::panel_message_origin(_editor)
    }
    fn panel_message_anchored(&self, _editor: &BaseEditor) -> bool {
        F::panel_message_anchored(_editor)
    }
    fn panel_message_measured(&self, _editor: &mut BaseEditor, _bounds: Bounds<Pixels>, _cx: &mut Context<BaseEditor>) {
        F::panel_message_measured(_editor, _bounds, _cx)
    }
    fn infobar_kind(&self, _editor: &BaseEditor) -> Option<crate::infobar::InfoBarKind> {
        F::infobar_kind(_editor)
    }
    fn signature_report(&self, _editor: &BaseEditor) -> Option<String> {
        F::signature_report(_editor)
    }
    fn infobar_action(&self, _editor: &mut BaseEditor, _kind: crate::infobar::InfoBarKind, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::infobar_action(_editor, _kind, _window, _cx)
    }
    fn infobar_spec(&self, _kind: crate::infobar::InfoBarKind) -> Option<crate::infobar::InfoBarSpec> {
        F::infobar_spec(_kind)
    }
    fn infobar_title_suffix(&self, _editor: &BaseEditor, _kind: crate::infobar::InfoBarKind) -> Option<String> {
        F::infobar_title_suffix(_editor, _kind)
    }
    fn workspace_page_layout_shown(&self, _editor: &BaseEditor) -> bool {
        F::workspace_page_layout_shown(_editor)
    }
    fn workspace_page_layout(&self, _editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        F::workspace_page_layout(_editor, _content, _cx)
    }
    fn workspace_main_pane_lead(&self, _editor: &BaseEditor) -> Point<Pixels> {
        F::workspace_main_pane_lead(_editor)
    }
    fn workspace_cell_area_insets(&self, _editor: &BaseEditor) -> (Pixels, Pixels, Pixels) {
        F::workspace_cell_area_insets(_editor)
    }
    fn workspace_cell_editor(&self, _editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        F::workspace_cell_editor(_editor, _content, _cx)
    }
    fn workspace_frozen_panes(&self, _editor: &BaseEditor, _layout: crate::editor::SlideLayout, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Vec<AnyElement> {
        F::workspace_frozen_panes(_editor, _layout, _content, _cx)
    }
    fn workspace_headers(&self, _editor: &mut BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        F::workspace_headers(_editor, _content, _cx)
    }
    fn workspace_split_scrollbars(&self, _editor: &BaseEditor, _content: WorkspaceContent, _cx: &mut Context<BaseEditor>) -> Option<Vec<AnyElement>> {
        F::workspace_split_scrollbars(_editor, _content, _cx)
    }
    fn workspace_page_break_preview_on(&self, _editor: &BaseEditor) -> bool {
        F::workspace_page_break_preview_on(_editor)
    }
    fn workspace_sheet_frame(&self, _editor: &BaseEditor) -> Option<EmuRect> {
        F::workspace_sheet_frame(_editor)
    }
    fn workspace_hide_ink(&self, _editor: &BaseEditor) -> bool {
        F::workspace_hide_ink(_editor)
    }
    fn shape_guide_targets(&self, _editor: &BaseEditor) -> (Vec<i64>, Vec<i64>) {
        F::shape_guide_targets(_editor)
    }
    fn workspace_sheet_overlays(&self, _editor: &BaseEditor, _scale: f32, _cx: &mut Context<BaseEditor>) -> SheetOverlays {
        F::workspace_sheet_overlays(_editor, _scale, _cx)
    }
    fn workspace_shape_design_mode(&self, _editor: &BaseEditor) -> bool {
        F::workspace_shape_design_mode(_editor)
    }
    fn workspace_shape_has_right_click(&self, _editor: &BaseEditor) -> bool {
        F::workspace_shape_has_right_click(_editor)
    }
    fn workspace_shape_right_down(&self, _editor: &mut BaseEditor, _id: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::workspace_shape_right_down(_editor, _id, _event, _window, _cx)
    }
    fn workspace_grid_down(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::workspace_grid_down(_editor, _event, _window, _cx)
    }
    fn workspace_key_context(&self) -> &'static str {
        F::workspace_key_context()
    }
    fn workspace_page_shadow(&self) -> bool {
        F::workspace_page_shadow()
    }
    fn register_actions(&self, _root: Stateful<Div>, _cx: &mut Context<BaseEditor>) -> Stateful<Div> {
        F::register_actions(_root, _cx)
    }
    fn cancel_tool_early(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::cancel_tool_early(_editor, _window, _cx)
    }
    fn cancel_tool_late(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::cancel_tool_late(_editor, _window, _cx)
    }
    fn pointer_move_early(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::pointer_move_early(_editor, _event, _window, _cx)
    }
    fn pointer_move(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::pointer_move(_editor, _event, _window, _cx)
    }
    fn pointer_up_early(&self, _editor: &mut BaseEditor) {
        F::pointer_up_early(_editor)
    }
    fn pointer_up(&self, _editor: &mut BaseEditor, _event: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::pointer_up(_editor, _event, _window, _cx)
    }
    fn insert_mode_on(&self, _editor: &BaseEditor) -> bool {
        F::insert_mode_on(_editor)
    }
    fn range_pick_move(&self, _editor: &mut BaseEditor, _event: &MouseMoveEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::range_pick_move(_editor, _event, _window, _cx)
    }
    fn range_pick_down(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::range_pick_down(_editor, _event, _window, _cx)
    }
    fn range_pick_up(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::range_pick_up(_editor, _window, _cx)
    }
    fn range_pick_key(&self, _editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::range_pick_key(_editor, _keystroke, _window, _cx)
    }
    fn range_pick_suspend_drag(&self, _editor: &mut BaseEditor, _window: &mut Window) {
        F::range_pick_suspend_drag(_editor, _window)
    }
    fn root_event_surface(&self, _editor: &BaseEditor, _cx: &Context<BaseEditor>) -> Option<AnyElement> {
        F::root_event_surface(_editor, _cx)
    }
    fn text_keys_here(&self, _editor: &BaseEditor, _window: &Window, _cx: &App) -> bool {
        F::text_keys_here(_editor, _window, _cx)
    }
    fn format_key(&self, _editor: &mut BaseEditor, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::format_key(_editor, _keystroke, _window, _cx)
    }
    fn crop_fields_synced(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::crop_fields_synced(_editor, _window, _cx)
    }
    fn zoom_set(&self, _editor: &mut BaseEditor, _zoom: Option<f32>) {
        F::zoom_set(_editor, _zoom)
    }
    fn view_from_model(&self, _editor: &mut BaseEditor) {
        F::view_from_model(_editor)
    }
    fn model_from_peer(&self, _editor: &mut BaseEditor) {
        F::model_from_peer(_editor)
    }
    fn view_kept(&self, _editor: &BaseEditor) -> Option<Box<dyn std::any::Any>> {
        F::view_kept(_editor)
    }
    fn view_put_back(&self, _editor: &mut BaseEditor, _kept: &dyn std::any::Any, _zoom: Option<f32>, _scroll: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::view_put_back(_editor, _kept, _zoom, _scroll, _window, _cx)
    }
    fn autorecover_minutes(&self, _editor: &BaseEditor) -> Option<u32> {
        F::autorecover_minutes(_editor)
    }
    fn set_autorecover_minutes(&self, _editor: &mut BaseEditor, _minutes: u32, _cx: &mut Context<BaseEditor>) {
        F::set_autorecover_minutes(_editor, _minutes, _cx)
    }
    fn used_fonts(&self, _editor: &BaseEditor) -> Vec<String> {
        F::used_fonts(_editor)
    }
    fn used_text(&self, _editor: &BaseEditor) -> Option<String> {
        F::used_text(_editor)
    }
    fn replace_fonts(&self, _editor: &mut BaseEditor, _target: &str, _replacement: &str, _cx: &mut Context<BaseEditor>) -> usize {
        F::replace_fonts(_editor, _target, _replacement, _cx)
    }
    fn page_when_current_gone(&self, _editor: &BaseEditor) -> Option<SlideId> {
        F::page_when_current_gone(_editor)
    }
    fn history_held(&self, _editor: &BaseEditor) -> bool {
        F::history_held(_editor)
    }
    fn typed_history(&self, _editor: &BaseEditor) -> Option<(bool, bool)> {
        F::typed_history(_editor)
    }
    fn step_typed_history(&self, _editor: &mut BaseEditor, _back: bool, _cx: &mut Context<BaseEditor>) -> bool {
        F::step_typed_history(_editor, _back, _cx)
    }
    fn history_applied_early(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::history_applied_early(_editor, _window, _cx)
    }
    fn history_applied(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::history_applied(_editor, _cx)
    }
    fn modifiers_changed(&self, _editor: &mut BaseEditor, _event: &ModifiersChangedEvent, _cx: &mut Context<BaseEditor>) {
        F::modifiers_changed(_editor, _event, _cx)
    }
    fn workspace_wheel(&self, _editor: &mut BaseEditor, _event: &ScrollWheelEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::workspace_wheel(_editor, _event, _window, _cx)
    }
    fn shape_press_early(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _cx: &mut Context<BaseEditor>) -> bool {
        F::shape_press_early(_editor, _event, _cx)
    }
    fn shape_press(&self, _editor: &mut BaseEditor, _shape: ibis_doc_model::ShapeId, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::shape_press(_editor, _shape, _event, _window, _cx)
    }
    fn show_start(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::show_start(_editor, _window, _cx)
    }
    fn show_end(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::show_end(_editor, _window, _cx)
    }
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn show_running(&self, _editor: &BaseEditor) -> bool {
        F::show_running(_editor)
    }
    fn show_step(&self, _editor: &mut BaseEditor, _forward: bool, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::show_step(_editor, _forward, _window, _cx)
    }
    fn show_to_end(&self, _editor: &mut BaseEditor, _last: bool, _cx: &mut Context<BaseEditor>) {
        F::show_to_end(_editor, _last, _cx)
    }
    fn show_element(&self, _editor: &BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<AnyElement> {
        F::show_element(_editor, _window, _cx)
    }
    fn show_in_main(&self, _editor: &BaseEditor) -> bool {
        F::show_in_main(_editor)
    }
    fn touch_hits_selection(&self, _editor: &BaseEditor, _position: Point<Pixels>, _reach: f32) -> bool {
        F::touch_hits_selection(_editor, _position, _reach)
    }
    fn drop_pictures(&self, _editor: &mut BaseEditor, _items: Vec<(String, Vec<u8>)>, _position: Point<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::drop_pictures(_editor, _items, _position, _window, _cx)
    }
    fn touch_grab_selection_handle(&self, _editor: &mut BaseEditor, _position: Point<Pixels>, _reach: f32) -> Option<Point<Pixels>> {
        F::touch_grab_selection_handle(_editor, _position, _reach)
    }
    fn touch_text_ends(&self, _editor: &BaseEditor) -> Vec<(bool, f32, f32, f32)> {
        F::touch_text_ends(_editor)
    }
    fn open_link_panel_for_page(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::open_link_panel_for_page(_editor, _window, _cx)
    }
    fn panel_opening(&self, _editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel) {
        F::panel_opening(_editor, _panel)
    }
    fn panel_closed(&self, _editor: &mut BaseEditor, _panel: crate::shape_state::ShapePanel) {
        F::panel_closed(_editor, _panel)
    }
    fn edit_blocked_by_file(&self, _editor: &BaseEditor) -> bool {
        F::edit_blocked_by_file(_editor)
    }
    fn add_page_blocked(&self, _editor: &BaseEditor) -> bool {
        F::add_page_blocked(_editor)
    }
    fn document_loaded(&self, _editor: &mut BaseEditor) {
        F::document_loaded(_editor)
    }
    fn file_opened(&self, _editor: &mut BaseEditor) {
        F::file_opened(_editor)
    }
    fn save_refused(&self, _editor: &BaseEditor) -> Option<String> {
        F::save_refused(_editor)
    }
    fn model_for_save<'a>(&self, _editor: &'a BaseEditor) -> std::borrow::Cow<'a, Presentation> {
        F::model_for_save(_editor)
    }
    fn model_with_unentered(&self, _editor: &BaseEditor) -> Option<Presentation> {
        F::model_with_unentered(_editor)
    }
    #[cfg(not(target_family = "wasm"))]
    fn backup_before_write(&self, _editor: &BaseEditor, _path: &std::path::Path) {
        F::backup_before_write(_editor, _path)
    }
    fn selected_pages(&self, _editor: &BaseEditor) -> Vec<SlideId> {
        F::selected_pages(_editor)
    }
    fn clear_page_selection(&self, _editor: &mut BaseEditor) {
        F::clear_page_selection(_editor)
    }
    fn page_list_row(&self, _editor: &BaseEditor, _index: usize) -> usize {
        F::page_list_row(_editor, _index)
    }
    fn text_edit_starting(&self, _editor: &mut BaseEditor) {
        F::text_edit_starting(_editor)
    }
    fn text_key_early(&self, _editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::text_key_early(_editor, _event, _window, _cx)
    }
    fn toggle_text_characters(&self, _editor: &mut BaseEditor, _toggle: crate::text_keys::CharacterToggle, _cx: &mut Context<BaseEditor>) -> bool {
        F::toggle_text_characters(_editor, _toggle, _cx)
    }
    fn own_text_copy(&self, _editor: &mut BaseEditor, _cut: bool, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        F::own_text_copy(_editor, _cut, _cx)
    }
    fn own_text_paste(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        F::own_text_paste(_editor, _cx)
    }
    fn link_under_pointer(&self, _editor: &BaseEditor, _position: Point<Pixels>) -> bool {
        F::link_under_pointer(_editor, _position)
    }
    fn link_pressed(&self, _editor: &mut BaseEditor, _event: &MouseDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::link_pressed(_editor, _event, _window, _cx)
    }
    fn soft_keyboard_target(&self, _editor: &BaseEditor) -> Option<crate::keyboard_toolbar::Target> {
        F::soft_keyboard_target(_editor)
    }
    fn selection_context(&self, _editor: &BaseEditor, _state: &mut crate::menu_context::ContextState) {
        F::selection_context(_editor, _state)
    }
    fn crop_target(&self, _editor: &BaseEditor) -> Option<(crate::crop_mode::CropTarget, EmuRect, ibis_doc_model::Crop)> {
        F::crop_target(_editor)
    }
    fn crop_keep(&self, _editor: &mut BaseEditor, _target: &crate::crop_mode::CropTarget, _full: EmuRect, _crop: ibis_doc_model::Crop, _cx: &mut Context<BaseEditor>) {
        F::crop_keep(_editor, _target, _full, _crop, _cx)
    }
    fn crop_pointer(&self, _editor: &BaseEditor, _target: &crate::crop_mode::CropTarget, _position: Point<Pixels>) -> Option<(f64, f64)> {
        F::crop_pointer(_editor, _target, _position)
    }
    fn open_sidebar(&self, _editor: &mut BaseEditor, _id: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::open_sidebar(_editor, _id, _window, _cx)
    }
    fn draw_command(&self, _editor: &BaseEditor, _command: crate::draw_menu::DrawCommand) -> Option<crate::chrome::Handler> {
        F::draw_command(_editor, _command)
    }
    fn note_copied_shapes(&self, _editor: &mut BaseEditor, _shapes: &[ibis_doc_model::Shape], _stamp: u64) {
        F::note_copied_shapes(_editor, _shapes, _stamp)
    }
    fn place_pasted_shapes(&self, _editor: &mut BaseEditor, _shapes: &mut [ibis_doc_model::Shape], _stamp: u64) {
        F::place_pasted_shapes(_editor, _shapes, _stamp)
    }
    fn paste_shapes_in_text(&self, _editor: &mut BaseEditor, _shapes: Vec<ibis_doc_model::Shape>, _groups: Vec<ibis_doc_model::ShapeGroup>, _cx: &mut Context<BaseEditor>) -> bool {
        F::paste_shapes_in_text(_editor, _shapes, _groups, _cx)
    }
    fn body_popup_lines(&self, _editor: &BaseEditor) -> Vec<crate::chrome::MenuEntry> {
        F::body_popup_lines(_editor)
    }
    fn panel_menu_extras(&self, _editor: &BaseEditor, _panel: crate::shape_state::ShapePanel) -> Vec<crate::chrome::MenuEntry> {
        F::panel_menu_extras(_editor, _panel)
    }
    fn own_edit_open(&self, _editor: &BaseEditor) -> bool {
        F::own_edit_open(_editor)
    }
    fn has_pending_edit(&self, _editor: &BaseEditor) -> bool {
        F::has_pending_edit(_editor)
    }
    fn enter_pending_edit(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::enter_pending_edit(_editor, _cx)
    }
    fn relayout_if_changed(&self, _editor: &mut BaseEditor) {
        F::relayout_if_changed(_editor)
    }
    fn formula_edit_key(&self, _editor: &mut BaseEditor, _event: &KeyDownEvent, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::formula_edit_key(_editor, _event, _window, _cx)
    }
    fn set_font_size(&self, _editor: &mut BaseEditor, _pt: f32, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::set_font_size(_editor, _pt, _window, _cx)
    }
    fn searchable_menu_entries(&self, _editor: &BaseEditor, _id: &str) -> Option<Vec<crate::chrome::MenuEntry>> {
        F::searchable_menu_entries(_editor, _id)
    }
    fn sidebar_sync(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::sidebar_sync(_editor, _window, _cx)
    }
    fn ruler_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::ruler_panel(_editor, _cx)
    }
    fn dialog_background_panel(&self, _editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::dialog_background_panel(_editor, _key, _cx)
    }
    fn dialog_parent_panel(&self, _editor: &mut BaseEditor, _key: Option<&'static str>, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::dialog_parent_panel(_editor, _key, _cx)
    }
    fn extra_dialogs(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> Vec<ExtraDialog> {
        F::extra_dialogs(_editor, _cx)
    }
    fn sidebar_blocked_by_dialog(&self, _editor: &BaseEditor) -> bool {
        F::sidebar_blocked_by_dialog(_editor)
    }
    fn title_mode_button(&self, _editor: &BaseEditor, _weak: &WeakEntity<BaseEditor>, _icon_only: bool) -> Option<AnyElement> {
        F::title_mode_button(_editor, _weak, _icon_only)
    }
    fn theme_panel<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::theme_panel::ThemePanel> {
        F::theme_panel(_editor)
    }
    fn theme_panel_open(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::theme_panel_open(_editor, _window, _cx)
    }
    fn theme_panel_apply(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::theme_panel_apply(_editor, _window, _cx)
    }
    fn chart_data_window<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::chart_data::DataWindow> {
        F::chart_data_window(_editor)
    }
    fn chart_data_slot<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut Option<crate::chart_data::DataWindow>> {
        F::chart_data_slot(_editor)
    }
    fn read_chart_data(&self, _editor: &BaseEditor, _source: &ibis_formats::Source, _slide: SlideId, _shape: ibis_doc_model::ShapeId) -> Result<ibis_formats::ChartData, ibis_formats::Error> {
        F::read_chart_data(_editor, _source, _slide, _shape)
    }
    fn can_open_chart_data(&self, _editor: &BaseEditor, _source: &ibis_formats::Source, _slide: SlideId, _shape: ibis_doc_model::ShapeId) -> bool {
        F::can_open_chart_data(_editor, _source, _slide, _shape)
    }
    fn apply_chart_data(&self, _editor: &mut BaseEditor, _slide: SlideId, _shape: ibis_doc_model::ShapeId, _book: &Presentation, _data: ibis_formats::ChartData, _cx: &mut Context<BaseEditor>) {
        F::apply_chart_data(_editor, _slide, _shape, _book, _data, _cx)
    }
    fn chart_panel_apply(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::chart_panel_apply(_editor, _window, _cx)
    }
    fn palette_theme_colors(&self, _editor: &BaseEditor) -> [ibis_doc_model::Rgb; 10] {
        F::palette_theme_colors(_editor)
    }
    fn theme_palettes(&self) -> Vec<(&'static str, &'static str, Vec<(&'static str, ibis_doc_model::Rgb)>)> {
        F::theme_palettes()
    }
    fn theme_palette_apply(&self, _editor: &mut BaseEditor, _id: &str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::theme_palette_apply(_editor, _id, _window, _cx)
    }
    fn new_file_shown(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::new_file_shown(_editor, _cx)
    }
    fn open_print_panel(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        F::open_print_panel(_editor, _window, _cx)
    }
    fn find_escape(&self) -> FindEscape {
        F::FIND_ESCAPE
    }
    fn find_query_input(&self, _editor: &BaseEditor) -> Option<Entity<gpui_kit::component::input::InputState>> {
        F::find_query_input(_editor)
    }
    fn prepare_print_or_export(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::prepare_print_or_export(_editor, _cx)
    }
    fn pdf_job(&self, editor: &BaseEditor, _printing: bool) -> Result<PdfJob, String> {
        F::pdf_job(editor, _printing)
    }
    #[cfg(not(target_family = "wasm"))]
    fn save_loss(&self, _editor: &BaseEditor, _path: &std::path::Path) -> Option<String> {
        F::save_loss(_editor, _path)
    }
    #[cfg(not(target_family = "wasm"))]
    fn new_file_save_folder(&self, _editor: &BaseEditor) -> Option<std::path::PathBuf> {
        F::new_file_save_folder(_editor)
    }
    fn export_args(&self, _editor: &BaseEditor) -> Vec<String> {
        F::export_args(_editor)
    }
    fn chrome_hidden(&self, _editor: &BaseEditor) -> bool {
        F::chrome_hidden(_editor)
    }
    fn box_edit_active(&self, _editor: &BaseEditor) -> bool {
        F::box_edit_active(_editor)
    }
    fn box_text_edit<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a crate::text_edit::TextEditing> {
        F::box_text_edit(_editor)
    }
    fn box_text_edit_mut<'a>(&self, _editor: &'a mut BaseEditor) -> Option<&'a mut crate::text_edit::TextEditing> {
        F::box_text_edit_mut(_editor)
    }
    fn box_edit_body<'a>(&self, _editor: &'a BaseEditor) -> Option<&'a ibis_doc_model::TextBody> {
        F::box_edit_body(_editor)
    }
    fn box_edit_commit(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::box_edit_commit(_editor, _window, _cx)
    }
    fn box_edit_splice(&self, _editor: &mut BaseEditor, _start: usize, _remove: usize, _insert: &str, _typing: bool, _cx: &mut Context<BaseEditor>) -> Option<bool> {
        F::box_edit_splice(_editor, _start, _remove, _insert, _typing, _cx)
    }
    fn box_edit_changed(&self, _editor: &mut BaseEditor) {
        F::box_edit_changed(_editor)
    }
    fn box_edit_positions(&self, _editor: &BaseEditor) -> Option<crate::render::rich_text::TextPositions> {
        F::box_edit_positions(_editor)
    }
    fn box_edit_window_frame(&self, _editor: &BaseEditor) -> Option<(Bounds<Pixels>, f32)> {
        F::box_edit_window_frame(_editor)
    }
    fn box_edit_goal_x(&self, _editor: &BaseEditor) -> Option<(usize, f32)> {
        F::box_edit_goal_x(_editor)
    }
    fn box_edit_set_goal_x(&self, _editor: &mut BaseEditor, _goal: (usize, f32)) {
        F::box_edit_set_goal_x(_editor, _goal)
    }
    fn note_open_failed(&self, _path: &std::path::Path) {
        F::note_open_failed(_path)
    }
    fn note_opened(&self, _path: &std::path::Path) {
        F::note_opened(_path)
    }
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn scenarios(&self) -> Vec<(&'static str, fn())> {
        F::scenarios()
    }
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn ignored_scenarios(&self) -> Vec<(&'static str, fn())> {
        F::ignored_scenarios()
    }
    fn menus(&self, _editor: &BaseEditor, _menus: &mut Menus) {
        F::menus(_editor, _menus)
    }
    fn bar_slots(&self, _editor: &BaseEditor) -> Option<&'static [crate::menu_layout::BarSlot]> {
        F::bar_slots(_editor)
    }
    fn format_paint(&self, _editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)> {
        F::format_paint(_editor)
    }
    fn add_comment(&self, _editor: &BaseEditor) -> Option<crate::chrome::Handler> {
        F::add_comment(_editor)
    }
    fn show_comments(&self, _editor: &BaseEditor) -> Option<(bool, crate::chrome::Handler)> {
        F::show_comments(_editor)
    }
    fn title_buttons(&self, _editor: &BaseEditor) -> Vec<TitleButton> {
        F::title_buttons(_editor)
    }
    fn title_suffix(&self, _editor: &BaseEditor) -> Option<String> {
        F::title_suffix(_editor)
    }
    fn toolbar_left(&self, _editor: &BaseEditor) -> Vec<ToolItem> {
        F::toolbar_left(_editor)
    }
    fn toolbar_right(&self, _editor: &BaseEditor) -> Vec<ToolItem> {
        F::toolbar_right(_editor)
    }
    fn toolbar_scene(&self, _editor: &BaseEditor) -> &'static str {
        F::toolbar_scene(_editor)
    }
    fn menu_items(&self, _editor: &BaseEditor, _part: crate::chrome::MenuPart) -> Vec<crate::chrome::MenuEntry> {
        F::menu_items(_editor, _part)
    }
    fn prepare_model(&self, _presentation: &mut Presentation, _resources: &crate::render::shape_view::Resources, _text_system: &TextSystem, _file_name: Option<&str>, _reloaded: bool) {
        F::prepare_model(_presentation, _resources, _text_system, _file_name, _reloaded)
    }
    fn prepare_model_in_turns(
        &self,
        presentation: &mut Presentation,
        resources: &crate::render::shape_view::Resources,
        text_system: &TextSystem,
        file_name: Option<&str>,
        progress: &mut PrepareProgress,
    ) -> bool {
        F::prepare_model_in_turns(presentation, resources, text_system, file_name, progress)
    }
    fn menu_buttons(&self, _editor: &BaseEditor) -> Vec<ToolItem> {
        F::menu_buttons(_editor)
    }
    fn dialog(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::dialog(_editor, _window, _cx)
    }
    fn sidebar(&self, _editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::sidebar(_editor, _window, _cx)
    }
    fn right_pane_candidates(&self, _editor: &BaseEditor) -> Vec<&'static str> {
        F::right_pane_candidates(_editor)
    }
    fn render_right_pane_panel(&self, _editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        F::render_right_pane_panel(_editor, _key, _window, _cx)
    }
    fn close_right_pane_panel(&self, _editor: &mut BaseEditor, _key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        F::close_right_pane_panel(_editor, _key, _window, _cx)
    }
    fn sidebar_tabs(&self) -> Vec<crate::chrome::SidebarTab> {
        F::sidebar_tabs()
    }
    fn sidebar_on_request(&self) -> bool {
        F::sidebar_on_request()
    }
    fn sidebar_toggled(&self, _editor: &mut BaseEditor) {
        F::sidebar_toggled(_editor)
    }
    fn ink_panel_open(&self, _editor: &BaseEditor) -> bool {
        F::ink_panel_open(_editor)
    }
    fn close_ink_panel(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) {
        F::close_ink_panel(_editor, _cx)
    }
    fn commands_ran(&self, _editor: &mut BaseEditor, _structural: bool, _cx: &mut Context<BaseEditor>) {
        F::commands_ran(_editor, _structural, _cx)
    }
    fn delete_own_selection(&self, _editor: &mut BaseEditor, _cx: &mut Context<BaseEditor>) -> bool {
        F::delete_own_selection(_editor, _cx)
    }
}

/// The drivers of every format.
pub fn drivers() -> &'static [(Kind, &'static dyn FormatDriver)] {
    crate::app_hooks::drivers()
}

/// The driver of the format of `kind`.
pub fn driver(kind: Kind) -> &'static dyn FormatDriver {
    drivers().iter().find(|(k, _)| *k == kind).map(|(_, d)| *d).unwrap_or_else(|| panic!("no driver for {kind:?}"))
}

/// The names, keys and colours of the format of `kind`.
pub(crate) fn info(kind: Kind) -> &'static FormatInfo {
    driver(kind).info()
}

/// Every format with its names, keys and colours, in the order lists of the formats show them (`FormatInfo::order`).
pub(crate) fn infos() -> Vec<(Kind, &'static FormatInfo)> {
    let mut all: Vec<(Kind, &'static FormatInfo)> = drivers().iter().map(|(kind, driver)| (*kind, driver.info())).collect();
    all.sort_by_key(|(_, info)| info.order);
    all
}

/// Formats offered for creating a new blank document (excluding read-oriented formats like PDF).
pub(crate) fn creatable_infos() -> Vec<(Kind, &'static FormatInfo)> {
    infos().into_iter().filter(|(kind, _)| *kind != Kind::Pdf).collect()
}

/// The kinds the start window and the file menu create, in their order (for the scenarios: K0133 item 4).
pub fn creatable_kinds() -> Vec<Kind> {
    creatable_infos().into_iter().map(|(kind, _)| kind).collect()
}

impl BaseEditor {
    /// The kind of the open document.
    pub fn kind(&self) -> Kind {
        self.format.kind()
    }

    /// The names, keys and colours of the open document's format.
    pub(crate) fn format_info(&self) -> &'static FormatInfo {
        with_format!(self, info())
    }

    /// The shell's shape state is this screen's own (`ShapeRules::in_shell`).
    pub(crate) fn uses_shape_edit(&self) -> bool {
        self.format_info().shapes.in_shell
    }

    /// Several shapes can be selected at once (`ShapeRules::several`).
    pub(crate) fn selects_several_shapes(&self) -> bool {
        self.format_info().shapes.several
    }

    /// The screen's format has the CMYK mode (`ShapeRules::cmyk`).
    pub(crate) fn has_cmyk(&self) -> bool {
        self.format_info().shapes.cmyk
    }

    pub fn is_workbook(&self) -> bool {
        self.kind() == Kind::Workbook
    }

    pub fn is_presentation(&self) -> bool {
        self.kind() == Kind::Presentation
    }

    pub fn is_document(&self) -> bool {
        self.kind() == Kind::Document
    }

    /// The open document's pages are slides (see `FormatEditor::SLIDES`).
    pub fn pages_are_slides(&self) -> bool {
        with_format!(self, slides())
    }

    /// A slide show is on (see `FormatEditor::show_running`).
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    pub fn show_running(&self) -> bool {
        with_format!(self, show_running(self))
    }

    /// Shapes may be put on the pages (see `FormatEditor::SHAPES`).
    pub(crate) fn allows_shapes(&self) -> bool {
        with_format!(self, shapes())
    }

    /// The open document's format state as the format's own type, when it is that format's document.
    pub fn format_state<T: FormatState>(&self) -> Option<&T> {
        self.format.as_any().downcast_ref::<T>()
    }

    pub fn format_state_mut<T: FormatState>(&mut self) -> Option<&mut T> {
        self.format.as_any_mut().downcast_mut::<T>()
    }

    /// What a format keeps for this window over the files loaded into it (`FormatEditor::new_prefs`); `T` is the
    /// format's own type. It is there whatever kind of file is open.
    pub fn format_prefs<T: 'static>(&self) -> &T {
        self.format_prefs.iter().find_map(|prefs| prefs.downcast_ref::<T>()).expect("every format's settings of the window are made with its editor")
    }

    pub fn format_prefs_mut<T: 'static>(&mut self) -> &mut T {
        self.format_prefs.iter_mut().find_map(|prefs| prefs.downcast_mut::<T>()).expect("every format's settings of the window are made with its editor")
    }
}

/// The ten colours of the file's theme in the pickers' order (lt1, dk1, lt2, dk2, accent 1 to 6), as the screen's palettes show them: what the colour tables, the 図形の書式 pane's
/// fields and a new shape's colours are made of (GitHub issues #290 and #389).
pub fn theme_ten(editor: &crate::editor::BaseEditor) -> [ibis_doc_model::Rgb; 10] {
    with_format!(editor, palette_theme_colors(editor))
}
