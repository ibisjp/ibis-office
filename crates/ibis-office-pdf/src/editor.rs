// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! [`FormatEditor`] implementation for `Kind::Pdf`.

mod geometry_drag;
pub use geometry_drag::screen_point as geometry_screen_point;

use std::sync::{Arc, Mutex};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, ClipboardItem, Focusable as _, Context, Entity, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    SharedString, Size, StatefulInteractiveElement as _, Styled, Subscription, Window, canvas,
    div, fill, hsla, point, px, rgb, size,
};
use ibis_doc_model::Presentation;
use ibis_office_shell::chrome::MenuId;
use ibis_office_shell::commands::KindMask;
use ibis_office_shell::editor::{BaseEditor, WorkspaceContent};
use ibis_office_shell::format::{
    FormatEditor, FormatInfo, OfficeApp, ShapeRules, impl_format_state,
};
use ibis_office_shell::menu_context::{ContextMenu, ContextState, ContextTone};

use crate::PdfViewerState;

/// PDF document format driver.
pub struct PdfDocument;

/// Per-window PDF viewer state held in `BaseEditor::format`.
pub struct State {
    pub viewer: Arc<Mutex<PdfViewerState>>,
    /// Where the pages were drawn last (for the pointer), and the drag in progress.
    pub ui: Arc<Mutex<Ui>>,
    /// The search bar's field and the bar of the page number's field, and whether they are shown.
    pub find_input: Entity<InputState>,
    pub page_input: Entity<InputState>,
    pub find_open: bool,
    pub page_open: bool,
    label_edit: Option<LabelEdit>,
    geometry_edit: Option<GeometryEditor>,
    pub(crate) redaction: Option<crate::redaction_dialog::RedactionDialog>,
    /// Whether the PC has no font for a CJK font the file does not embed (`cjk_fallback::missing_font`), as of the fonts' generation it was looked at in (#362).
    cjk_missing: std::cell::Cell<Option<(u64, bool)>>,
    _subscriptions: Vec<Subscription>,
}

/// What the drawing of the pages tells the pointer: the canvas's place in the window (its left, top and width) and the drag.
#[derive(Default)]
pub struct Ui {
    pub canvas: Option<(f32, f32, f32)>,
    pub dragging: bool,
    /// The width in points of the widest page (kept here: the zoom that fits the width is asked for while the viewer's lock is held).
    pub widest: f32,
}

/// A PDF is only looked at: no touch gesture changes anything of the state the viewer keeps (the scroll is the workspace's).
impl ibis_office_shell::format::GestureView for State {
    type Snapshot = ();

    fn gesture_snapshot(&self) {
        let State { viewer: _, ui: _, find_input: _, page_input: _, find_open: _, page_open: _, _subscriptions: _, .. } = self;
    }

    fn gesture_restore(&mut self, _: ()) {}
}

impl_format_state!(State, ibis_formats::Kind::Pdf);

const PAGE_GAP_PX: f32 = 24.0;
const PAGE_PAD_PX: f32 = 32.0;

fn viewer_of(editor: &BaseEditor) -> Option<Arc<Mutex<PdfViewerState>>> {
    editor.format_state::<State>().map(|s| s.viewer.clone())
}

/// Pixels per point at 100%.
const AT_100: f32 = 96.0 / 72.0;

/// Pixels per point of the pages at the screen's zoom: the zoom asked for, or (no zoom: "fit the page width") the one that puts the widest page, with the pad at each side, across the
/// workspace `workspace_width` wide, so that it follows the window's width.
fn scale_for(editor: &BaseEditor, workspace_width: f32) -> f32 {
    match editor.zoom {
        Some(zoom) => zoom.max(0.1) * AT_100,
        None => {
            let widest = widest_page_pt(editor);
            if widest <= 0.0 {
                return AT_100;
            }
            ((workspace_width - 2.0 * PAGE_PAD_PX).max(40.0) / widest).clamp(ibis_office_shell::editor::MIN_ZOOM * AT_100, ibis_office_shell::editor::MAX_ZOOM * AT_100)
        }
    }
}

/// The width in points of the widest page (from the state's own record, not the viewer: the viewer may be locked by the caller).
fn widest_page_pt(editor: &BaseEditor) -> f32 {
    editor.format_state::<State>().map_or(0.0, |s| s.ui.lock().expect("pdf ui lock").widest)
}

/// `scale_for` at the width the workspace has (the one last given it; before the first frame, the window's usual).
fn page_scale(editor: &BaseEditor) -> f32 {
    scale_for(editor, editor.workspace_bounds.map_or(1200.0, |b| f32::from(b.size.width)))
}

/// The top of each page in the content of the workspace (from the top of the content) and its height, in pixels.
fn page_tops(viewer: &PdfViewerState, scale: f32) -> Vec<(f32, f32)> {
    let mut y = PAGE_PAD_PX;
    viewer
        .pages
        .iter()
        .map(|p| {
            let h = p.crop_box.height() * scale;
            let top = y;
            y += h + PAGE_GAP_PX;
            (top, h)
        })
        .collect()
}

/// The page a point of the window is over (the nearest, above the first or below the last), and the point in page points.
fn pdf_point(editor: &BaseEditor, at: Point<Pixels>) -> Option<(usize, f32, f32)> {
    let state = editor.format_state::<State>()?;
    let (left, top, width) = state.ui.lock().expect("pdf ui lock").canvas?;
    let scale = page_scale(editor);
    let guard = state.viewer.lock().expect("pdf viewer lock");
    let tops = page_tops(&guard, scale);
    let (y, x) = (f32::from(at.y), f32::from(at.x));
    let page = tops.iter().position(|(t, h)| y < top + t + h + PAGE_GAP_PX / 2.0).unwrap_or(tops.len().checked_sub(1)?);
    let pw = guard.pages[page].crop_box.width() * scale;
    let page_left = left + ((width - pw) * 0.5).max(PAGE_PAD_PX);
    Some((page, (x - page_left) / scale, (y - top - tops[page].0) / scale))
}

/// The page at the top of what is shown (the one the status bar says).
fn page_at_top(editor: &BaseEditor) -> Option<usize> {
    let viewer = viewer_of(editor)?;
    let guard = viewer.lock().expect("pdf viewer lock");
    let tops = page_tops(&guard, page_scale(editor));
    let seen = -f32::from(editor.workspace_scroll.offset().y) + PAGE_GAP_PX;
    tops.iter().position(|(t, h)| seen < t + h + PAGE_GAP_PX / 2.0).or(tops.len().checked_sub(1))
}

/// Scroll so that `page` (and the point `y_pt` down from its top) is at the top of the view.
fn scroll_to(editor: &mut BaseEditor, page: usize, y_pt: f32) {
    let Some(viewer) = viewer_of(editor) else { return };
    let scale = page_scale(editor);
    let top = {
        let guard = viewer.lock().expect("pdf viewer lock");
        let tops = page_tops(&guard, scale);
        let Some((t, _)) = tops.get(page) else { return };
        t + y_pt * scale
    };
    let offset = editor.workspace_scroll.offset();
    editor.workspace_scroll.set_offset(point(offset.x, px(-(top - PAGE_PAD_PX).max(0.0))));
    editor.clamp_workspace_scroll();
}

/// Show page `page` (0-based) at the top, and make it the page of the screen.
fn go_to_page(editor: &mut BaseEditor, page: usize, cx: &mut Context<BaseEditor>) {
    let last = editor.presentation().slides.len().saturating_sub(1);
    let page = page.min(last);
    scroll_to(editor, page, 0.0);
    editor.current_slide = editor.presentation().slides[page].id;
    cx.notify();
}

/// The next (or previous) place the search found, shown.
fn find_step(editor: &mut BaseEditor, forward: bool, cx: &mut Context<BaseEditor>) {
    let Some(viewer) = viewer_of(editor) else { return };
    let target = {
        let mut guard = viewer.lock().expect("pdf viewer lock");
        let Some(i) = guard.step_find(forward) else { return };
        let m = guard.find_matches[i];
        let y = guard.char_rect(m.page, m.start).map_or(0.0, |r| r.y0.min(r.y1));
        (m.page, y)
    };
    // A little above the place, so that the line before it shows too.
    scroll_to(editor, target.0, (target.1 - 40.0).max(0.0));
    cx.notify();
}

fn open_find(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    // The text picked goes into the field, as in the other screens' ⌘F.
    let picked = viewer_of(editor).map(|v| v.lock().expect("pdf viewer lock").selected_text()).filter(|t| !t.is_empty() && !t.contains('\n'));
    let Some(state) = editor.format_state_mut::<State>() else { return };
    state.find_open = true;
    state.page_open = false;
    let input = state.find_input.clone();
    input.update(cx, |field, cx| {
        if let Some(text) = picked {
            field.set_value(text, window, cx);
        }
        field.focus(window, cx);
        field.select_all(window, cx);
    });
    cx.notify();
}

fn open_go_to(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let page = page_at_top(editor).map_or(1, |p| p + 1);
    let Some(state) = editor.format_state_mut::<State>() else { return };
    state.page_open = true;
    state.find_open = false;
    let input = state.page_input.clone();
    input.update(cx, |field, cx| {
        field.set_value(page.to_string(), window, cx);
        field.focus(window, cx);
        field.select_all(window, cx);
    });
    cx.notify();
}

fn copy_selection(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
    // A PDF whose password does not allow copying (GitHub issue #352) says so, and puts nothing on the clipboard.
    if editor.presentation().pdf_protection.as_ref().is_some_and(|p| !p.copy) {
        return editor.report(Err(ibis_office_shell::i18n::text("pdf.copy-not-allowed").to_string()), cx);
    }
    let Some(viewer) = viewer_of(editor) else { return };
    let text = viewer.lock().expect("pdf viewer lock").selected_text();
    if !text.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

fn select_all(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
    if let Some(viewer) = viewer_of(editor) {
        viewer.lock().expect("pdf viewer lock").select_all();
    }
    cx.notify();
}

/// The place of the character `index` of `page`, in the window (the middle of its box), for the scenarios that press the pointer on text.
pub fn char_position(editor: &BaseEditor, page: usize, index: usize) -> Option<(f32, f32)> {
    let state = editor.format_state::<State>()?;
    let (left, top, width) = state.ui.lock().expect("pdf ui lock").canvas?;
    let scale = page_scale(editor);
    let mut guard = state.viewer.lock().expect("pdf viewer lock");
    let tops = page_tops(&guard, scale);
    let r = guard.char_rect(page, index)?;
    let pw = guard.pages[page].crop_box.width() * scale;
    let page_left = left + ((width - pw) * 0.5).max(PAGE_PAD_PX);
    Some((page_left + (r.x0 + r.x1) * 0.5 * scale, top + tops[page].0 + (r.y0 + r.y1) * 0.5 * scale))
}

/// The width on the screen, in pixels, of the widest page at the zoom now (for the scenarios that look at what "fit the page width" did), and the width of the workspace it is in.
pub fn widest_page_and_workspace_px(editor: &BaseEditor) -> Option<(f32, f32)> {
    let widest = widest_page_pt(editor);
    let workspace = editor.workspace_bounds.map(|b| f32::from(b.size.width))?;
    Some((widest * page_scale(editor), workspace))
}

/// What the image cache holds and has done (the benchmark of the cache's limit, #323, reads it).
pub fn cache_stats(editor: &BaseEditor) -> Option<crate::cache::CacheStats> {
    viewer_of(editor).map(|v| v.lock().expect("pdf viewer lock").cache_stats())
}

/// Lets the cache's limit be exactly `bytes`, under the floor too (`cache::MIN_LIMIT`), and the scenes kept `scenes` pages when given: for the benchmark that decides the
/// limits (#323, `scripts/pdf-cache-bench`), which must be able to try a limit a page does not fit.
pub fn set_cache_limits_for_benchmark(editor: &BaseEditor, bytes: Option<usize>, scenes: Option<usize>) {
    if let Some(v) = viewer_of(editor) {
        let mut guard = v.lock().expect("pdf viewer lock");
        if let Some(bytes) = bytes {
            guard.set_cache_limit_exact(bytes);
        }
        if let Some(scenes) = scenes {
            guard.set_scene_limit(scenes);
        }
    }
}

/// Show page `page` (0-based) at the top, as the page number's field does (the benchmark of the cache's limit scrolls page by page).
pub fn show_page(editor: &mut BaseEditor, page: usize, cx: &mut Context<BaseEditor>) {
    go_to_page(editor, page, cx);
}

/// The text picked (for the scenarios that press the pointer on text).
pub fn selected_text(editor: &BaseEditor) -> String {
    viewer_of(editor).map(|v| v.lock().expect("pdf viewer lock").selected_text()).unwrap_or_default()
}

/// What the search shows: the number of places found and the one shown (0-based), when the bar is open.
pub fn find_status(editor: &BaseEditor) -> Option<(usize, Option<usize>)> {
    let state = editor.format_state::<State>()?;
    if !state.find_open {
        return None;
    }
    let guard = state.viewer.lock().expect("pdf viewer lock");
    Some((guard.find_matches.len(), guard.find_current))
}

fn outer_contexts(_state: &ContextState) -> Vec<ContextMenu> {
    Vec::new()
}

const fn empty_menus() -> &'static [ibis_office_shell::sidebars::SidebarDef] {
    &[]
}

impl FormatEditor for PdfDocument {
    const INFO: &'static FormatInfo = &FormatInfo {
        order: 3,
        extension: ibis_formats::document_types::EXT_PDF,
        new_file_name: || "Document.pdf".into(),
        untitled_key: "_shell.document-1-docx",
        office: OfficeApp {
            name: "PDF",
            setting_key: "office_path.pdf",
            #[cfg(target_os = "macos")]
            bundle: "Preview.app",
            #[cfg(target_os = "windows")]
            exe: "msedge.exe",
            #[cfg(target_os = "macos")]
            open_key: "window.open-pdf-in-preview",
            #[cfg(target_os = "windows")]
            open_key: "window.open-pdf-in-edge",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            logo_svg: b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'/>",
        },
        new_command: "file.new.document",
        // The screen of a document (Word's), whole: what a PDF cannot do is grey (`menu_items` and the buttons below), not left out.
        command_menus: &[MenuId::File, MenuId::Edit, MenuId::View, MenuId::Insert, MenuId::Format, MenuId::Tools, MenuId::Window, MenuId::Help],
        icon: "picture_as_pdf",
        color: 0xc93b32,
        context_tones: [
            ContextTone {
                fg: 0x9c2821,
                bg: 0xc93b32,
                bg_alpha: 0.12,
            },
            ContextTone {
                fg: 0xf48b84,
                bg: 0xf48b84,
                bg_alpha: 0.16,
            },
        ],
        menus: &ibis_office_shell::menu_layout::PDF_MENUS,
        fold_order: &[],
        sidebars: empty_menus(),
        mask: KindMask::PDF,
        several_windows: None,
        shapes: ShapeRules {
            in_shell: false,
            several: false,
            try_first: false,
            cmyk: false,
            break_is_typed: false,
        },
        outer_contexts,
        font_substitutes: false,
        drawing_canvas: false,
        new_badge_color: 0xc93b32,
        search_history_key: "menu-search.history.pdf",
        px_per_inch_at_100: 96.0,
        #[cfg(not(target_family = "wasm"))]
        // A file that is looked at is not saved as another kind (a copy of it is the file as it is: `ibis_formats::save_format::SaveFormat::PdfOriginal`).
        save_formats: &[],
    };

    const PAGE_NOUN: &'static str = "docx.mod.page";
    const FIT_TOOLTIP: &'static str = "docx.mod.zoom-page-width";
    const SHAPES: bool = false;

    fn new_state(
        presentation: &Presentation,
        window: &mut Window,
        cx: &mut Context<BaseEditor>,
    ) -> Box<dyn ibis_office_shell::format::FormatState> {
        let viewer = presentation
            .pdf_bytes
            .as_ref()
            .filter(|bytes| !bytes.is_empty())
            .and_then(|bytes| PdfViewerState::open(bytes.clone()).ok())
            .unwrap_or_else(PdfViewerState::empty);
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder(ibis_office_shell::i18n::text("_shell.find-what")));
        let page_input = cx.new(|cx| InputState::new(window, cx).placeholder(ibis_office_shell::i18n::text("shell.pdf.page-number")));
        let subscriptions = vec![
            cx.subscribe_in(&find_input, window, |editor: &mut BaseEditor, input, event: &InputEvent, window, cx| match event {
                // The text typed is looked for at once, on all the pages.
                InputEvent::Change => {
                    let query = input.read(cx).value().to_string();
                    if let Some(viewer) = viewer_of(editor) {
                        let mut guard = viewer.lock().expect("pdf viewer lock");
                        if guard.find_query != query {
                            guard.find_query = query.clone();
                            guard.run_find(&query);
                        }
                    }
                    cx.notify();
                }
                // Enter is the next place, Shift+Enter the previous one; the field keeps the keys.
                InputEvent::PressEnter { shift, .. } => {
                    find_step(editor, !*shift, cx);
                    input.update(cx, |field, cx| field.focus(window, cx));
                }
                _ => {}
            }),
            cx.subscribe_in(&page_input, window, |editor: &mut BaseEditor, input, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let typed = input.read(cx).value().to_string();
                    if let Ok(number) = typed.trim().parse::<usize>() {
                        go_to_page(editor, number.saturating_sub(1), cx);
                        if let Some(state) = editor.format_state_mut::<State>() {
                            state.page_open = false;
                        }
                        window.focus(&editor.focus_handle, cx);
                    }
                    cx.notify();
                }
            }),
        ];
        // The browser version has no font files: a PDF that draws a Japanese font it does not embed gets BIZ UD (kept in the browser or downloaded), and
        // the pages are drawn again when it is there (#362).
        #[cfg(target_family = "wasm")]
        if !crate::cjk_fallback::web_fonts_ready() && presentation.pdf_bytes.as_ref().is_some_and(|bytes| crate::cjk_fallback::needs_japanese_font(bytes)) {
            cx.spawn_in(window, async move |this, cx| {
                let mincho = ibis_office_shell::web::pdf_fallback_font(&["mincho".to_string()]).await;
                let gothic = ibis_office_shell::web::pdf_fallback_font(&[]).await;
                let (Some((_, mincho)), Some((_, gothic))) = (mincho, gothic) else { return };
                crate::cjk_fallback::set_web_fonts(Arc::new(mincho), Arc::new(gothic));
                this.update_in(cx, |editor, window, cx| {
                    if let Some(viewer) = viewer_of(editor) {
                        viewer.lock().expect("pdf viewer lock").release_pictures(window);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let widest = viewer.pages.iter().map(|p| p.crop_box.width()).fold(0.0f32, f32::max);
        Box::new(State {
            viewer: Arc::new(Mutex::new(viewer)),
            ui: Arc::new(Mutex::new(Ui { widest, ..Ui::default() })),
            find_input,
            page_input,
            find_open: false,
            page_open: false,
            label_edit: None,
            geometry_edit: None,
            redaction: None,
            cjk_missing: std::cell::Cell::new(None),
            _subscriptions: subscriptions,
        })
    }

    /// A Visio drawing opened from its file is looked at in this screen: its bar is the drawing's four menus (K0202 V9); a PDF keeps the screen's menus.
    fn bar_slots(editor: &BaseEditor) -> Option<&'static [ibis_office_shell::menu_layout::BarSlot]> {
        viewer_of(editor).is_some_and(|v| v.lock().expect("pdf viewer lock").is_vsdx()).then_some(ibis_office_shell::menu_layout::DRAWING_BAR)
    }

    /// What a PDF that is looked at cannot do is grey: the document's own commands (which have no handler here), and the shared ones that write the
    /// document or draw its pages again (save, protect, the pictures of the pages: a PDF has the pages of its file only).
    fn menus(_editor: &BaseEditor, menus: &mut ibis_office_shell::chrome::Menus) {
        // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
        fn grey(entries: &mut [ibis_office_shell::chrome::MenuEntry]) {
            use ibis_office_shell::chrome::MenuEntry;
            for entry in entries {
                match entry {
                    MenuEntry::Item(item) if item.id.starts_with("docx.") || matches!(item.id, "file.save" | "file.save-as" | "file.protect" | "file.export.png" | "file.export.gif" | "file.export.svg") => item.disabled = true,
                    MenuEntry::Submenu(sub) => grey(&mut sub.items),
                    _ => {}
                }
            }
        }
        for (_, entries) in &mut menus.menus {
            grey(entries);
        }
        // What a PDF that is looked at can do with its text: pick it (all of it), copy it, search it, go to a page.
        let has_text = _editor.format_state::<State>().is_some_and(|s| s.viewer.lock().expect("pdf viewer lock").has_text());
        let selected = _editor.format_state::<State>().is_some_and(|s| s.viewer.lock().expect("pdf viewer lock").selection.is_some());
        menus.connect("edit.copy", |this, _, cx| copy_selection(this, cx));
        menus.connect("edit.select-all", |this, _, cx| select_all(this, cx));
        menus.connect("edit.find-replace", |this, window, cx| open_find(this, window, cx));
        // ジャンプ… (the number of a page) is not in the document's Edit menu: it is put after 検索.
        {
            use ibis_office_shell::chrome::{MenuEntry, MenuId, MenuItem};
            let entries = menus.items_mut(MenuId::Edit);
            if !entries.iter().any(|e| matches!(e, MenuEntry::Item(i) if i.id == "edit.go-to")) {
                let at = entries.iter().position(|e| matches!(e, MenuEntry::Item(i) if i.id == "edit.find-replace")).map_or(entries.len(), |i| i + 1);
                entries.insert(at, MenuItem::tr("edit.go-to").icon("arrow_forward").on(|this, window, cx| open_go_to(this, window, cx)).into());
            }
        }
        if viewer_of(_editor).is_some_and(|v| v.lock().expect("pdf viewer lock").is_vsdx()) && ibis_office_shell::host::export_allowed("vsdx") {
            use ibis_office_shell::chrome::{MenuId, MenuItem};
            menus.items_mut(MenuId::Edit).push(
                MenuItem::tr("edit.set-shape-label").icon("edit")
                    .on(|editor, window, cx| open_label_edit(editor, window, cx)).into()
            );
            menus.items_mut(MenuId::Edit).push(
                MenuItem::tr("arrange.move-diagram-shapes").icon("edit")
                    .on(|editor, window, cx| open_geometry_edit(editor, window, cx)).into()
            );
        }
        // What the password the PDF was opened with does not allow is grey (GitHub issue #352).
        let rights = _editor.presentation().pdf_protection.as_ref().map(|p| (p.print, p.copy));
        if let Some(item) = menus.find_mut("edit.copy") {
            item.disabled = !selected || rights.is_some_and(|(_, copy)| !copy);
        }
        if let Some(item) = menus.find_mut("file.print") {
            item.disabled = item.disabled || rights.is_some_and(|(print, _)| !print);
        }
        // Select all and Find need text somewhere in the file (a scanned document of pictures has none); Go to a page needs only pages.
        let has_pages = _editor.format_state::<State>().is_some_and(|s| !s.viewer.lock().expect("pdf viewer lock").pages.is_empty());
        for (id, enabled) in [("edit.select-all", has_text), ("edit.find-replace", has_text), ("edit.go-to", has_pages)] {
            if let Some(item) = menus.find_mut(id) {
                item.disabled = !enabled;
            }
        }
        // #405 D1 Option B: `ツール > 墨塗り…` ONLY on real PDFs (never on File menu, never on VSDX/XDW preview, never on DOCX/XLSX/PPTX).
        let is_real_pdf = viewer_of(_editor).is_some_and(|v| {
            let guard = v.lock().expect("pdf viewer lock");
            !guard.is_vsdx() && !guard.is_xdw()
        });
        if is_real_pdf {
            use ibis_office_shell::chrome::{MenuId, MenuItem};
            menus.items_mut(MenuId::Tools).push(
                MenuItem::tr("tools.redact-pdf")
                    .icon("visibility_off")
                    .disabled(!has_pages)
                    .on(|editor, window, cx| crate::redaction_dialog::open(editor, window, cx))
                    .into(),
            );
        }
    }

    fn dialog(
        editor: &mut BaseEditor,
        window: &mut Window,
        cx: &mut Context<BaseEditor>,
    ) -> Option<ibis_office_shell::chrome::SidebarPanel> {
        crate::redaction_dialog::render(editor, window, cx)
    }

    fn close_dialog(
        editor: &mut BaseEditor,
        window: &mut Window,
        cx: &mut Context<BaseEditor>,
    ) -> bool {
        crate::redaction_dialog::close(editor, window, cx)
    }

    fn menu_items(editor: &BaseEditor, part: ibis_office_shell::chrome::MenuPart) -> Vec<ibis_office_shell::chrome::MenuEntry> {
        ibis_office_docx::viewer_menu_items(editor, part)
    }

    fn toolbar_left(_: &BaseEditor) -> Vec<ibis_office_shell::chrome::ToolItem> {
        grey_buttons(ibis_office_docx::viewer_toolbar_left())
    }

    fn toolbar_right(editor: &BaseEditor) -> Vec<ibis_office_shell::chrome::ToolItem> {
        grey_buttons(ibis_office_docx::viewer_toolbar_right(editor))
    }

    /// The keys the menus name as their shortcuts do what the menu item does (⌘C, ⌘A, ⌘F...): the screen has no text of its own to type in
    /// but the two small fields; with the cursor in one of them the keys are its own.
    fn format_key(editor: &mut BaseEditor, keystroke: &gpui_kit::Keystroke, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        let in_field = editor.format_state::<State>().is_some_and(|s| s.find_input.read(cx).focus_handle(cx).is_focused(window) || s.page_input.read(cx).focus_handle(cx).is_focused(window));
        if editor.format_state::<State>().is_some_and(|s| {
            s.label_edit.as_ref().is_some_and(|e| e.input.read(cx).focus_handle(cx).is_focused(window))
                || s.geometry_edit.as_ref().is_some_and(|mode| mode.input.read(cx).focus_handle(cx).is_focused(window))
        })
        {
            return false;
        }
        // (⌘F on a Mac, Ctrl+F elsewhere; the Super key too, as in the text keys.)
        if in_field && !((keystroke.modifiers.platform || (keystroke.modifiers.control && !cfg!(target_os = "macos"))) && keystroke.key == "f") {
            return false;
        }
        // PageDown and PageUp: the next and the previous page.
        let m = &keystroke.modifiers;
        if !in_field && !(m.platform || m.control || m.alt || m.shift) && matches!(keystroke.key.as_str(), "pagedown" | "pageup") {
            return Self::step_page(editor, keystroke.key == "pagedown", window, cx);
        }
        editor.run_menu_shortcut(keystroke, window, cx)
    }

    /// The page of the screen follows what is shown (the status bar says it).
    fn before_render(editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        if let Some(page) = page_at_top(editor)
            && let Some(slide) = editor.presentation().slides.get(page)
            && slide.id != editor.current_slide
        {
            editor.current_slide = slide.id;
        }
    }

    /// A page chosen elsewhere (the page's number, the next page) is shown at the top.
    fn show_page(editor: &mut BaseEditor, slide: ibis_doc_model::SlideId, _window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        match editor.presentation().slide_index(slide) {
            Some(index) => {
                go_to_page(editor, index, cx);
                true
            }
            None => false,
        }
    }

    /// PageDown / PageUp: the next / the previous page.
    fn step_page(editor: &mut BaseEditor, forward: bool, _window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        let Some(page) = page_at_top(editor) else { return false };
        go_to_page(editor, if forward { page + 1 } else { page.saturating_sub(1) }, cx);
        true
    }

    /// A file opens at 100% (a desktop window); where the widest page would not fit a narrow window it opens fitted to the width (no zoom: it follows the window, see `scale_for`),
    /// see `FormatEditor::narrow_open_zoom`.
    fn narrow_open_zoom(editor: &BaseEditor, view_width: f32) -> Option<f32> {
        let zoom = editor.zoom?;
        let widest = widest_page_pt(editor);
        if widest <= 0.0 || widest * zoom.max(0.1) * AT_100 + 2.0 * PAGE_PAD_PX <= view_width { Some(zoom) } else { None }
    }

    /// The viewer opens at 100%; "fit the page width" (no zoom) is what the person asks for, or a narrow window gives.
    fn initial_zoom(_editor: &BaseEditor) -> Option<f32> {
        Some(1.0)
    }

    fn workspace_content(editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent {
        let scale = scale_for(editor, f32::from(workspace.width));
        let Some(state) = editor.format_state::<State>() else {
            return WorkspaceContent {
                size: workspace,
                slide_origin: point(px(0.0), px(0.0)),
                scale: 1.0,
            };
        };
        let guard = state.viewer.lock().expect("pdf viewer lock");
        let mut max_w = 0.0f32;
        let mut total_h = PAGE_PAD_PX;
        for page in &guard.pages {
            max_w = max_w.max(page.crop_box.width() * scale);
            total_h += page.crop_box.height() * scale + PAGE_GAP_PX;
        }
        total_h += PAGE_PAD_PX;
        let content_w = (max_w + PAGE_PAD_PX * 2.0).max(f32::from(workspace.width));
        let content_h = total_h.max(f32::from(workspace.height));
        let origin_x = ((content_w - max_w) * 0.5).max(PAGE_PAD_PX);
        WorkspaceContent {
            size: size(px(content_w), px(content_h)),
            slide_origin: point(px(origin_x), px(PAGE_PAD_PX)),
            // Pixels per EMU, as the shell's: its zoom shown (the status bar's) is worked out from it where there is no zoom of its own (fitted).
            scale: scale / ibis_doc_model::EMU_PER_POINT as f32,
        }
    }

    /// The bar that says the file is signed (a viewer changes nothing, so its words differ from the document's: no "editing removes them").
    fn infobar_kind(editor: &BaseEditor) -> Option<ibis_office_shell::infobar::InfoBarKind> {
        let state = editor.format_state::<State>()?;
        let guard = state.viewer.lock().expect("pdf viewer lock");
        guard
            .signature_status_text()
            .map(|_| ibis_office_shell::infobar::InfoBarKind::DigitalSignature)
            .or_else(|| state.cjk_missing.get().is_some_and(|(_, missing)| missing).then_some(ibis_office_shell::infobar::InfoBarKind::MissingCjkFont))
    }

    fn infobar_spec(kind: ibis_office_shell::infobar::InfoBarKind) -> Option<ibis_office_shell::infobar::InfoBarSpec> {
        match kind {
            ibis_office_shell::infobar::InfoBarKind::DigitalSignature => Some(("infobar-signature", "infobar-btn-signature-inspect", "shell.infobar.signature.title", "shell.infobar.signature.message-viewer", "shell.infobar.signature.inspect")),
            _ => None,
        }
    }

    fn signature_report(editor: &BaseEditor) -> Option<String> {
        let state = editor.format_state::<State>()?;
        let guard = state.viewer.lock().expect("pdf viewer lock");
        guard.signature_report_text()
    }

    fn status_items(editor: &BaseEditor) -> Vec<SharedString> {
        let Some(state) = editor.format_state::<State>() else {
            return Vec::new();
        };
        let guard = state.viewer.lock().expect("pdf viewer lock");
        if guard.is_xdw() {
            return vec![ibis_office_shell::i18n::text("xdw.preview")];
        }
        if guard.is_vsdx() {
            return vec![ibis_office_shell::i18n::text("vsdx.preview")];
        }
        guard
            .signature_status_text()
            .map(SharedString::from)
            .into_iter()
            .collect()
    }

    /// DocuWorks files are shown only: they are not written back (the page scenes are read from the original bytes).
    #[cfg(not(target_family = "wasm"))]
    fn save_refused(editor: &BaseEditor) -> Option<String> {
        let bytes = editor.presentation().pdf_bytes.as_deref()?;
        let key = if ibis_xdw::is_xdw(bytes) {
            "xdw.read-only"
        } else if ibis_vsdx::is_vsdx(bytes) {
            "vsdx.read-only"
        } else {
            return None;
        };
        Some(ibis_office_shell::i18n::text(key).to_string())
    }

    fn render_body(
        editor: &mut BaseEditor,
        window: &mut Window,
        cx: &mut Context<BaseEditor>,
    ) -> AnyElement {
        let Some(state) = editor.format_state::<State>() else {
            return div().size_full().into_any_element();
        };
        // The CJK fonts the file does not embed: looked for once, and again when the app has downloaded fonts (the bar's button); found then, the pages are drawn
        // again with them (#362).
        let generation = ibis_office_render::shape_view::fonts_generation();
        if state.cjk_missing.get().is_none_or(|(seen, _)| seen != generation) {
            let was = state.cjk_missing.get().is_some_and(|(_, missing)| missing);
            let missing = editor.presentation().pdf_bytes.as_ref().is_some_and(|bytes| crate::cjk_fallback::missing_font(bytes));
            state.cjk_missing.set(Some((generation, missing)));
            if was && !missing {
                state.viewer.lock().expect("pdf viewer lock").release_pictures(window);
            }
        }
        let viewer = state.viewer.clone();
        let ui = state.ui.clone();
        let (find_open, page_open) = (state.find_open, state.page_open);
        let (find_input, page_input) = (state.find_input.clone(), state.page_input.clone());
        let scale = page_scale(editor);
        let workspace = editor
            .workspace_bounds
            .map(|b| b.size)
            .unwrap_or(size(px(1200.0), px(800.0)));
        let content = Self::workspace_content(editor, workspace);
        let find_bar = find_open.then(|| find_bar(editor, &find_input, cx));
        let page_bar = page_open.then(|| page_bar(editor, &page_input, cx));
        let label_bar = editor.format_state::<State>().and_then(|s| {
            if let Some(input) = s.geometry_edit.as_ref() {
                Some(geometry_edit_bar(input, cx))
            } else {
                s.label_edit.as_ref().map(|mode| label_edit_bar(mode, cx))
            }
        });
        let geometry_handles = editor.format_state::<State>().and_then(|s| s.geometry_edit.as_ref())
            .map(|mode| (mode.targets_page, mode.targets.clone(), mode.drag.as_ref().map(|drag| geometry_drag::ghost(drag, &mode.targets)), mode.hover));
        let redaction_overlays = crate::redaction_dialog::canvas_overlays(editor);
        // The information bar (a signed file, the CJK fonts missing #362) over the pages, as the other screens have it.
        let infobar = editor.render_infobar(cx);

        let body = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(rgb(0xf2f3f5))
            .child(
                div()
                    .id("pdf-workspace-scroll")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&editor.workspace_scroll)
                    .on_scroll_wheel(cx.listener(BaseEditor::on_workspace_scroll))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(content.size.width)
                            .h(content.size.height)
                            // The text is picked by pressing on it and dragging; a press without a drag picks nothing.
                            .on_mouse_down(MouseButton::Left, cx.listener(|editor, event: &MouseDownEvent, window, cx| press(editor, event, window, cx)))
                            .id("pdf-page-content")
                            .on_hover(cx.listener(|editor, over: &bool, _, cx| {
                                if !*over { geometry_drag::hover(editor, None, cx); }
                            }))
                            .on_mouse_move(cx.listener(|editor, event: &MouseMoveEvent, _, cx| drag(editor, event, cx)))
                            .on_mouse_up(MouseButton::Left, cx.listener(|editor, event: &MouseUpEvent, window, cx| {
                                if geometry_drag::release(editor, event.position, window, cx) { return; }
                                release(editor, cx);
                            }))
                            .child(
                                canvas(
                                    |_bounds, _window, _cx| {},
                                    move |bounds: Bounds<Pixels>, _, window: &mut Window, cx| {
                                        ui.lock().expect("pdf ui lock").canvas = Some((f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width)));
                                        let mut guard = viewer.lock().expect("pdf viewer lock");
                                        let page_count = guard.pages.len();
                                        let mut y = f32::from(bounds.origin.y) + PAGE_PAD_PX;
                                        let view_h = f32::from(window.viewport_size().height);
                                        // One frame: the pages shown ask the cache for their scenes and pictures, and what the frame used is kept.
                                        guard.begin_frame();

                                        for idx in 0..page_count {
                                            let (pw, ph) = {
                                                let p = &guard.pages[idx];
                                                (
                                                    p.crop_box.width() * scale,
                                                    p.crop_box.height() * scale,
                                                )
                                            };
                                            let page_bottom = y + ph;
                                            if page_bottom >= -100.0 && y <= view_h + 100.0 {
                                                let x = f32::from(bounds.origin.x)
                                                    + ((f32::from(bounds.size.width) - pw) * 0.5)
                                                        .max(PAGE_PAD_PX);
                                                let page_bounds = Bounds {
                                                    origin: point(px(x), px(y)),
                                                    size: size(px(pw), px(ph)),
                                                };
                                                window.paint_quad(
                                                    fill(page_bounds, rgb(0xffffff))
                                                        .border_widths(px(1.0))
                                                        .border_color(hsla(0.0, 0.0, 0.0, 0.14)),
                                                );
                                                let _ = guard.paint_page(
                                                    idx,
                                                    point(px(x), px(y)),
                                                    scale,
                                                    window,
                                                    cx,
                                                );
                                                paint_marks(&mut guard, idx, x, y, scale, window);
                                                if let Some(overlays) = &redaction_overlays {
                                                    for (c_page, rect, enabled) in &overlays.candidate_boxes {
                                                        if *c_page == idx {
                                                            let bg = if *enabled {
                                                                hsla(0.0, 0.85, 0.25, 0.45)
                                                            } else {
                                                                hsla(0.0, 0.0, 0.5, 0.15)
                                                            };
                                                            let border = if *enabled {
                                                                rgb(0xb91c1c)
                                                            } else {
                                                                rgb(0x9ca3af)
                                                            };
                                                            window.paint_quad(
                                                                fill(
                                                                    Bounds {
                                                                        origin: point(px(x + rect.x0 * scale), px(y + rect.y0 * scale)),
                                                                        size: size(px(rect.width() * scale), px(rect.height() * scale)),
                                                                    },
                                                                    bg,
                                                                )
                                                                .border_widths(px(1.5))
                                                                .border_color(border),
                                                            );
                                                        }
                                                    }
                                                    if let Some((d_page, rect)) = overlays.active_drag
                                                        && d_page == idx
                                                    {
                                                        window.paint_quad(
                                                            fill(
                                                                Bounds {
                                                                    origin: point(px(x + rect.x0 * scale), px(y + rect.y0 * scale)),
                                                                    size: size(px(rect.width() * scale), px(rect.height() * scale)),
                                                                },
                                                                hsla(0.0, 0.9, 0.45, 0.25),
                                                            )
                                                            .border_widths(px(2.0))
                                                            .border_color(rgb(0xdc2626)),
                                                        );
                                                    }
                                                }
                                                if let Some((page, targets, ghost, hover)) = &geometry_handles
                                                    && *page == idx
                                                {
                                                    if let Some(rect) = ghost.or_else(|| hover.map(|h| h.bounds)) {
                                                        let color = if ghost.is_none() && hover.is_some_and(|h| h.blocked()) {
                                                            rgb(0xb45309)
                                                        } else {
                                                            rgb(0x2563eb)
                                                        };
                                                        window.paint_quad(fill(Bounds {
                                                            origin: point(px(x + rect.x0 * scale), px(y + rect.y0 * scale)),
                                                            size: size(px(rect.width() * scale), px(rect.height() * scale)),
                                                        }, gpui_kit::transparent_black())
                                                            .border_widths(px(if ghost.is_some() { 1.0 } else { 2.0 })).border_color(color));
                                                    }
                                                    for (_, _, (handle_x, handle_y)) in &targets.endpoints {
                                                        window.paint_quad(fill(
                                                            Bounds { origin: point(px(x + handle_x * scale - 4.0), px(y + handle_y * scale - 4.0)), size: size(px(8.0), px(8.0)) },
                                                            rgb(0x2563eb),
                                                        ).border_widths(px(1.0)).border_color(rgb(0xffffff)));
                                                    }
                                                }
                                            }
                                            y += ph + PAGE_GAP_PX;
                                        }
                                        guard.end_frame(window);
                                    },
                                )
                                .size_full(),
                            ),
                    ),
            )
            // Where the workspace is, as it is (not the 1200 pixels it was taken for before it was laid out): a page is placed in the middle of it, and a phone's is a third of that, so
            // the page was shown to the right of the screen (the morning run of 2026-12-01 saw the pages of the PDFs off to the right on the phones). The same as the Visio viewer's.
            .child(ibis_office_shell::editor::bounds_observer({
                let entity = cx.entity();
                move |bounds, window, cx| {
                    let changed = entity.update(cx, |this, cx| {
                        if this.workspace_bounds != Some(bounds) {
                            this.workspace_bounds = Some(bounds);
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        window.on_next_frame(move |window, _| window.refresh());
                    }
                }
            }))
            .scrollbar(&editor.workspace_scroll, ScrollbarAxis::Both)
            .children(find_bar)
            .children(page_bar)
            .children(label_bar);
        div().flex().flex_col().flex_1().min_w_0().min_h_0().children(infobar).child(body).into_any_element()
    }
}

/// The marks over a page: the text picked, the places the search found (the one shown stronger).
fn paint_marks(viewer: &mut PdfViewerState, page: usize, left: f32, top: f32, scale: f32, window: &mut Window) {
    let mark = |viewer: &mut PdfViewerState, from: usize, to: usize, color: gpui_kit::Hsla, window: &mut Window| {
        for i in from..=to {
            if let Some(r) = viewer.char_rect(page, i) {
                let bounds = Bounds { origin: point(px(left + r.x0.min(r.x1) * scale), px(top + r.y0.min(r.y1) * scale)), size: size(px(r.width() * scale), px(r.height() * scale)) };
                window.paint_quad(fill(bounds, color));
            }
        }
    };
    let found: Vec<(usize, crate::FindMatch)> = viewer.find_matches.iter().copied().enumerate().filter(|(_, m)| m.page == page).collect();
    for (k, m) in found {
        let color = if viewer.find_current == Some(k) { hsla(0.07, 1.0, 0.5, 0.55) } else { hsla(0.15, 1.0, 0.5, 0.4) };
        mark(viewer, m.start, m.end.saturating_sub(1), color, window);
    }
    if let Some((first, last)) = viewer.selected_range(page) {
        mark(viewer, first, last, hsla(0.6, 0.9, 0.5, 0.35), window);
    }
}

/// The press: the character under the pointer is where a selection starts (with Shift, where the one there is stretched to).
fn press(editor: &mut BaseEditor, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<BaseEditor>) {
    window.focus(&editor.focus_handle, cx);
    let Some((page, x, y)) = pdf_point(editor, event.position) else { return };
    if crate::redaction_dialog::on_canvas_press(editor, page, x, y, cx) { return; }
    if geometry_drag::press(editor, page, x, y, cx) { return; }
    let Some(state) = editor.format_state::<State>() else { return };
    {
        let mut guard = state.viewer.lock().expect("pdf viewer lock");
        let pos = guard.hit(page, x, y);
        guard.selection = match (pos, event.modifiers.shift, guard.selection) {
            (Some(p), true, Some(sel)) => Some(crate::Selection { anchor: sel.anchor, focus: p }),
            (Some(p), _, _) => Some(crate::Selection { anchor: p, focus: p }),
            (None, ..) => None,
        };
    }
    state.ui.lock().expect("pdf ui lock").dragging = true;
    cx.notify();
}

/// The drag: the selection reaches to the character under the pointer.
fn drag(editor: &mut BaseEditor, event: &MouseMoveEvent, cx: &mut Context<BaseEditor>) {
    if event.pressed_button == Some(MouseButton::Left)
        && let Some((page, x, y)) = pdf_point(editor, event.position)
        && crate::redaction_dialog::on_canvas_drag(editor, page, x, y, cx)
    {
        return;
    }
    if event.pressed_button == Some(MouseButton::Left)
        && editor.format_state::<State>().is_some_and(|s| s.geometry_edit.is_some())
    {
        geometry_drag::update(editor, event.position, cx);
        return;
    }
    geometry_drag::hover(editor, Some(event.position), cx);
    let Some(state) = editor.format_state::<State>() else { return };
    if !state.ui.lock().expect("pdf ui lock").dragging || event.pressed_button != Some(MouseButton::Left) {
        return;
    }
    let Some((page, x, y)) = pdf_point(editor, event.position) else { return };
    let Some(state) = editor.format_state::<State>() else { return };
    let mut guard = state.viewer.lock().expect("pdf viewer lock");
    if let (Some(pos), Some(sel)) = (guard.hit(page, x, y), guard.selection)
        && sel.focus != pos
    {
        guard.selection = Some(crate::Selection { anchor: sel.anchor, focus: pos });
        drop(guard);
        cx.notify();
    }
}

/// The release ends the drag; a press that picked a single character and did not move picks nothing.
fn release(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
    if crate::redaction_dialog::on_canvas_release(editor, cx) {
        return;
    }
    let Some(state) = editor.format_state::<State>() else { return };
    state.ui.lock().expect("pdf ui lock").dragging = false;
    let mut guard = state.viewer.lock().expect("pdf viewer lock");
    if guard.selection.is_some_and(|s| s.anchor == s.focus) {
        guard.selection = None;
    }
    drop(guard);
    cx.notify();
}

fn bar_style() -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(hsla(0.0, 0.0, 0.0, 0.18))
        .shadow_md()
}

/// The search bar over the top right of the pages: the field, the previous and the next place, how many were found, close.
fn find_bar(editor: &BaseEditor, input: &Entity<InputState>, cx: &mut Context<BaseEditor>) -> AnyElement {
    use ibis_office_shell::chrome::{FindNav, action_button, find_nav_button, keep_field_focus, text_field};
    use ibis_office_shell::i18n::{format, text};
    let (n, current) = find_status(editor).unwrap_or((0, None));
    let status: SharedString = match current {
        Some(i) => format("_pptx.n-of-total", &[("n", &(i + 1)), ("total", &n)]).into(),
        None => ibis_office_shell::i18n::plural("docx.find.n-results", Some(n as u64), &[]).into(),
    };
    bar_style()
        .id("pdf-find-bar")
        .absolute()
        .top(px(12.0))
        .right(px(24.0))
        .child(text_field(input).width(px(220.0)).select_on_focus())
        .child(keep_field_focus(find_nav_button("pdf-find-previous", FindNav::Previous).on_click(cx.listener(|e, _, _, cx| find_step(e, false, cx)))))
        .child(keep_field_focus(find_nav_button("pdf-find-next", FindNav::Next).on_click(cx.listener(|e, _, _, cx| find_step(e, true, cx)))))
        .child(div().text_size(px(12.0)).child(status))
        .child(action_button("pdf-find-close").small().label(text("_shell.close")).on_click(cx.listener(|e, _, window, cx| {
            if let Some(state) = e.format_state_mut::<State>() {
                state.find_open = false;
                let mut guard = state.viewer.lock().expect("pdf viewer lock");
                guard.find_matches.clear();
                guard.find_current = None;
                guard.find_query.clear();
            }
            window.focus(&e.focus_handle, cx);
            cx.notify();
        })))
        .into_any_element()
}

struct LabelEdit {
    document: Arc<ibis_vsdx::VsdxContainer>,
    page: usize,
    labels: Vec<ibis_vsdx::edit::EditableLabel>,
    changed_labels: std::collections::BTreeMap<(usize, u32), String>,
    selected: usize,
    input: Entity<InputState>,
}

impl LabelEdit {
    fn remember_label(&mut self, value: String) {
        let label = &self.labels[self.selected];
        let key = (self.page, label.shape_id);
        if value == label.text {
            self.changed_labels.remove(&key);
        } else {
            self.changed_labels.insert(key, value);
        }
    }
}

fn open_label_edit(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    use ibis_office_shell::i18n::text;
    if editor.format_state::<State>().is_some_and(|state| state.geometry_edit.is_some()) {
        return editor.report(Err(text("vsdx.close-geometry-first").to_string()), cx);
    }
    let Some(viewer) = viewer_of(editor) else { return };
    let page = page_at_top(editor).unwrap_or(0);
    let document = {
        let viewer = viewer.lock().expect("pdf viewer lock");
        let crate::ViewerSource::Vsdx(document) = &viewer.source else { return };
        document.clone()
    };
    if let Some(mode) = editor.format_state::<State>().and_then(|state| state.label_edit.as_ref())
        && mode.page == page
    {
        window.focus(&mode.input.read(cx).focus_handle(cx), cx);
        return;
    }
    let labels = match document.editable_labels(page) {
        Ok(labels) if !labels.is_empty() => labels,
        Ok(_) => return editor.report(Err(text("vsdx.no-editable-labels").to_string()), cx),
        Err(error) => return editor.report(Err(error.to_string()), cx),
    };
    let previous = editor.format_state::<State>().and_then(|state| state.label_edit.as_ref())
        .map(|mode| mode.input.read(cx).value().to_string());
    let mut changed_labels = editor.format_state_mut::<State>()
        .and_then(|state| state.label_edit.take())
        .map(|mut mode| {
            mode.remember_label(previous.unwrap_or_default());
            mode.changed_labels
        })
        .unwrap_or_default();
    let initial = changed_labels.remove(&(page, labels[0].shape_id))
        .unwrap_or_else(|| labels[0].text.clone());
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    if let Some(state) = editor.format_state_mut::<State>() {
        state.find_open = false;
        state.label_edit = Some(LabelEdit { document, page, labels, changed_labels, selected: 0, input: input.clone() });
    }
    window.focus(&input.read(cx).focus_handle(cx), cx);
    cx.notify();
}

fn select_label(editor: &mut BaseEditor, forward: bool, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(mode) = editor.format_state::<State>().and_then(|s| s.label_edit.as_ref()) else { return };
    let input = mode.input.clone();
    let old = input.read(cx).value().to_string();
    let Some(mode) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.as_mut()) else { return };
    mode.remember_label(old);
    let count = mode.labels.len();
    mode.selected = if forward { (mode.selected + 1) % count } else { (mode.selected + count - 1) % count };
    let label = &mode.labels[mode.selected];
    let value = mode.changed_labels.get(&(mode.page, label.shape_id)).unwrap_or(&label.text).clone();
    input.update(cx, |input, cx| input.set_value(value, window, cx));
    cx.notify();
}

/// The current label edit applied to a copy of the original drawing.
pub fn label_copy_bytes(editor: &BaseEditor, cx: &gpui_kit::App) -> Result<Vec<u8>, String> {
    let mode = editor.format_state::<State>().and_then(|s| s.label_edit.as_ref())
        .ok_or_else(|| ibis_office_shell::i18n::text("vsdx.no-editable-labels").to_string())?;
    let replacement = mode.input.read(cx).value();
    let label = &mode.labels[mode.selected];
    let current = (mode.page, label.shape_id);
    let edits = mode.changed_labels.iter().filter_map(|(&(page, shape), text)| {
        ((page, shape) != current).then_some((page, shape, text.as_str()))
    }).chain((label.text.as_str() != replacement.as_ref())
        .then_some((mode.page, label.shape_id, replacement.as_ref())));
    mode.document.replace_document_labels(edits)
        .map_err(|error| error.to_string())
}

fn save_label_copy(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    if !ibis_office_shell::host::export_allowed("vsdx") { return; }
    let bytes = match label_copy_bytes(editor, cx) {
        Ok(bytes) => bytes,
        Err(error) => return editor.report_written(Err(error), cx),
    };
    save_vsdx_copy(editor, window, cx, bytes);
}

#[cfg(target_family = "wasm")]
fn save_vsdx_copy(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>, bytes: Vec<u8>) {
    use ibis_office_shell::i18n::text;
    let (stem, _) = editor.name_parts();
    let suggested = format!("{stem}-edited.vsdx");
    // Like every export: the host's file window (`saveFileAs`) or the download, as `features.exportDestination` says (K0130, ibisWorks F-002); the status says it when the file is written.
    let done = text("vsdx.label-copy-saved").to_string();
    if !editor.browser_export_kind(suggested, "application/vnd.ms-visio.drawing.main+xml", bytes, Some(done.clone()), ibis_office_shell::host::LocalSaveKind::Save, window, cx) {
        editor.report(Ok(done), cx);
    }
}

#[cfg(not(target_family = "wasm"))]
fn save_vsdx_copy(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>, bytes: Vec<u8>) {
    use ibis_office_shell::i18n::text;
    let original = editor.file_path();
    let (stem, _) = editor.name_parts();
    let suggested = format!("{stem}-edited.vsdx");
    let picked = ibis_office_shell::save::prompt_new_path(cx, &editor.save_dialog_folder(), Some(&suggested), &[]);
    cx.spawn_in(window, async move |this, cx| {
        let Ok(Ok(Some(path))) = picked.await else { return };
        this.update_in(cx, |editor, _, cx| {
            let result = write_vsdx_copy(original.as_deref(), &path, &bytes)
                .map(|()| text("vsdx.label-copy-saved").to_string());
            editor.report_written(result, cx);
        }).ok();
    }).detach();
}

#[cfg(not(target_family = "wasm"))]
pub fn write_vsdx_copy(original: Option<&std::path::Path>, path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use ibis_office_shell::{i18n::text, save};
    if !ibis_office_shell::host::export_allowed("vsdx") {
        return Err(text("vsdx.draft-unsupported").to_string());
    }
    if original.is_some_and(|original| save::same_file(original, path)) {
        return Err(text("vsdx.keep-original").to_string());
    }
    if !ibis_formats::document_types::path_has_ext(path, ibis_formats::document_types::EXT_VSDX) {
        return Err(text("vsdx.export-extension").to_string());
    }
    save::write_replacing(path, bytes).map_err(|error| error.to_string())
}

struct GeometryEditor {
    page: usize,
    input: Entity<InputState>,
    staged: Option<Arc<[u8]>>,
    targets: Arc<ibis_vsdx::geometry_edit::GeometryTargets>,
    targets_page: usize,
    drag: Option<geometry_drag::GeometryDrag>,
    hover: Option<geometry_drag::Hover>,
}

fn open_geometry_edit(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(page) = page_at_top(editor) else { return };
    if editor.read_only || !ibis_office_shell::host::export_allowed("vsdx") { return; }
    if editor.format_state::<State>().is_some_and(|s| s.label_edit.is_some()) {
        return editor.report(Err(ibis_office_shell::i18n::text("vsdx.close-label-first").to_string()), cx);
    }
    let targets = geometry_drag::targets(editor, page);
    let input = if let Some(state) = editor.format_state_mut::<State>() {
        let mode = state.geometry_edit.get_or_insert_with(|| GeometryEditor {
            page,
            input: cx.new(|cx| InputState::new(window, cx).placeholder("move 2 0.25 0 / connect 12 end 4")),
            staged: None,
            targets: targets.clone(),
            targets_page: page,
            drag: None,
            hover: None,
        });
        mode.page = page;
        mode.targets = targets;
        mode.targets_page = page;
        mode.hover = None;
        state.find_open = false;
        state.page_open = false;
        mode.input.clone()
    } else { return };
    window.focus(&input.read(cx).focus_handle(cx), cx);
    cx.notify();
}

pub fn geometry_copy_bytes(editor: &BaseEditor, cx: &gpui_kit::App) -> Result<Vec<u8>, String> {
    use ibis_office_shell::i18n::text;
    use ibis_vsdx::geometry_edit::{Endpoint, GeometryEdit};
    let invalid = || text("vsdx.geometry-command-error").to_string();
    let mode = editor.format_state::<State>().and_then(|s| s.geometry_edit.as_ref()).ok_or_else(invalid)?;
    let value = mode.input.read(cx).value();
    let fields: Vec<_> = value.split_whitespace().take(5).collect();
    let edit = match fields.as_slice() {
        ["move", shape, dx, dy] => GeometryEdit::Move {
            shape: shape.parse().map_err(|_| invalid())?,
            dx: dx.parse().map_err(|_| invalid())?,
            dy: dy.parse().map_err(|_| invalid())?,
        },
        ["connect", connector, direction, target] => GeometryEdit::Reconnect {
            connector: connector.parse().map_err(|_| invalid())?,
            endpoint: match *direction {
                "begin" => Endpoint::Begin,
                "end" => Endpoint::End,
                _ => return Err(invalid()),
            },
            target: target.parse().map_err(|_| invalid())?,
        },
        _ => return Err(invalid()),
    };
    geometry_edit_bytes(editor, mode.page, edit)
}

fn geometry_edit_bytes(editor: &BaseEditor, page: usize, edit: ibis_vsdx::geometry_edit::GeometryEdit) -> Result<Vec<u8>, String> {
    let invalid = || ibis_office_shell::i18n::text("vsdx.geometry-command-error").to_string();
    let viewer = viewer_of(editor).ok_or_else(invalid)?;
    let document = {
        let viewer = viewer.lock().expect("pdf viewer lock");
        let crate::ViewerSource::Vsdx(document) = &viewer.source else { return Err(invalid()); };
        document.clone()
    };
    document.edit_geometry(page, edit).map_err(|error| error.to_string())
}

/// Apply a command to the live preview without writing to the original file.
fn apply_geometry_edit(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> Result<(), String> {
    let bytes = geometry_copy_bytes(editor, cx)?;
    stage_geometry_edit(editor, bytes, window, cx, true)
}

fn stage_geometry_edit(editor: &mut BaseEditor, bytes: Vec<u8>, window: &mut Window, cx: &mut Context<BaseEditor>, focus_input: bool) -> Result<(), String> {
    let bytes: Arc<[u8]> = bytes.into();
    let preview = PdfViewerState::open(bytes.clone()).map_err(|error| error.to_string())?;
    let state = editor.format_state_mut::<State>().expect("Visio editing state");
    replace_geometry_preview(&state.viewer, preview);
    let page = state.geometry_edit.as_ref().expect("Visio geometry editor").page;
    let targets = geometry_drag::targets(editor, page);
    let mode = editor.format_state_mut::<State>().unwrap().geometry_edit.as_mut().unwrap();
    mode.staged = Some(bytes);
    mode.targets = targets;
    mode.targets_page = page;
    mode.hover = None;
    if focus_input {
        mode.input.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
    }
    cx.notify();
    Ok(())
}

fn cx_report_geometry(editor: &mut BaseEditor, result: Result<(), String>, cx: &mut Context<BaseEditor>) {
    editor.report(result.map(|()| ibis_office_shell::i18n::text("vsdx.geometry-applied").to_string()), cx);
}

pub fn staged_geometry_bytes(editor: &BaseEditor) -> Option<Arc<[u8]>> {
    editor.format_state::<State>()?.geometry_edit.as_ref()?.staged.clone()
}

fn close_geometry_edit(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let original = editor.presentation().pdf_bytes.clone();
    if let Some(state) = editor.format_state_mut::<State>() {
        if state.geometry_edit.take().is_some_and(|mode| mode.staged.is_some())
            && let Some(original) = original
            && let Ok(viewer) = PdfViewerState::open(original)
        {
            replace_geometry_preview(&state.viewer, viewer);
        }
    }
    window.focus(&editor.focus_handle, cx);
    cx.notify();
}

fn replace_geometry_preview(state: &Mutex<PdfViewerState>, mut preview: PdfViewerState) {
    let mut viewer = state.lock().expect("pdf viewer lock");
    preview.zoom = viewer.zoom;
    preview.current_page = viewer.current_page;
    *viewer = preview;
}

/// Current pointer guidance in the VSDX geometry editor.
pub fn geometry_hover_hint(editor: &BaseEditor) -> Option<&'static str> {
    editor.format_state::<State>()?.geometry_edit.as_ref()?.hover.map(|hover| hover.message())
}

fn geometry_edit_bar(mode: &GeometryEditor, cx: &mut Context<BaseEditor>) -> AnyElement {
    use ibis_office_shell::chrome::{action_button, text_field};
    use ibis_office_shell::i18n::{format, text};
    bar_style()
        .id("vsdx-geometry-edit")
        .absolute().top(px(12.0)).right(px(24.0))
        .child(div().child(text("vsdx.geometry-mode")))
        .child(div().child(text(mode.hover.map_or("vsdx.geometry-drag-help", |hover| hover.message()))))
        .child(div().child(format("vsdx.geometry-command-help", &[("page", &(mode.page + 1))])))
        .child(text_field(&mode.input).width(px(265.0)).select_on_focus())
        .child(action_button("vsdx-geometry-apply").small().label(text("vsdx.geometry-apply"))
            .on_click(cx.listener(|editor, _, window, cx| {
                let result = apply_geometry_edit(editor, window, cx);
                cx_report_geometry(editor, result, cx);
            })))
        .child(action_button("vsdx-geometry-save").small().label(text("vsdx.save-label-copy"))
            .on_click(cx.listener(|editor, _, window, cx| {
                if !ibis_office_shell::host::export_allowed("vsdx") { return; }
                let has_command = editor.format_state::<State>().and_then(|s| s.geometry_edit.as_ref())
                    .is_some_and(|mode| !mode.input.read(cx).value().trim().is_empty());
                if has_command && let Err(error) = apply_geometry_edit(editor, window, cx) {
                    return editor.report(Err(error), cx);
                }
                if let Some(bytes) = staged_geometry_bytes(editor) {
                    save_vsdx_copy(editor, window, cx, bytes.to_vec());
                }
            })))
        .child(action_button("vsdx-geometry-close").small().label(text(if mode.staged.is_some() {
            "vsdx.geometry-discard"
        } else {
            "_shell.close"
        }))
            .on_click(cx.listener(|editor, _, window, cx| close_geometry_edit(editor, window, cx))))
        .into_any_element()
}

fn label_edit_bar(mode: &LabelEdit, cx: &mut Context<BaseEditor>) -> AnyElement {
    use gpui_kit::prelude::FluentBuilder;
    use ibis_office_shell::chrome::{FindNav, action_button, find_nav_button, keep_field_focus, text_field};
    use ibis_office_shell::i18n::{format, text};
    let status = format("vsdx.label-number", &[("page", &(mode.page + 1)), ("n", &(mode.selected + 1)), ("total", &mode.labels.len())]);
    bar_style()
        .id("vsdx-label-edit")
        .absolute().top(px(12.0)).right(px(24.0))
        .child(div().child(status))
        .when(mode.labels[mode.selected].has_multiple_runs, |bar| {
            bar.child(div().child(text("vsdx.edit-formatted-run")))
        })
        .child(keep_field_focus(find_nav_button("vsdx-label-previous", FindNav::Previous)
            .on_click(cx.listener(|e, _, window, cx| select_label(e, false, window, cx)))))
        .child(keep_field_focus(find_nav_button("vsdx-label-next", FindNav::Next)
            .on_click(cx.listener(|e, _, window, cx| select_label(e, true, window, cx)))))
        .child(text_field(&mode.input).width(px(220.0)).select_on_focus())
        .child(action_button("vsdx-label-save").small().label(text("vsdx.save-label-copy"))
            .on_click(cx.listener(|e, _, window, cx| save_label_copy(e, window, cx))))
        .child(action_button("vsdx-label-close").small().label(text("_shell.close"))
            .on_click(cx.listener(|e, _, window, cx| {
                if let Some(state) = e.format_state_mut::<State>() {
                    state.label_edit = None;
                }
                window.focus(&e.focus_handle, cx);
                cx.notify();
            })))
        .into_any_element()
}

/// The bar at the bottom of the pages where the number of a page is typed: the field, the number of pages, and the button.
fn page_bar(editor: &BaseEditor, input: &Entity<InputState>, cx: &mut Context<BaseEditor>) -> AnyElement {
    use ibis_office_shell::chrome::{action_button, text_field};
    use ibis_office_shell::i18n::{format, text};
    let total = editor.presentation().slides.len();
    bar_style()
        .id("pdf-page-bar")
        .absolute()
        .bottom(px(16.0))
        .left(px(24.0))
        .child(text_field(input).width(px(72.0)).select_on_focus())
        .child(div().text_size(px(12.0)).child(SharedString::from(format("shell.pdf.page-of", &[("total", &total)]))))
        .child(action_button("pdf-page-go").small().label(text("shell.pdf.go")).on_click(cx.listener(|e, _, window, cx| {
            let typed = e.format_state::<State>().map(|s| s.page_input.read(cx).value().to_string()).unwrap_or_default();
            if let Ok(number) = typed.trim().parse::<usize>() {
                go_to_page(e, number.saturating_sub(1), cx);
                if let Some(state) = e.format_state_mut::<State>() {
                    state.page_open = false;
                }
                window.focus(&e.focus_handle, cx);
            }
            cx.notify();
        })))
        .into_any_element()
}

/// The document's buttons of the toolbar, grey (and what is in their menus): none of them does anything to a PDF.
fn grey_buttons(items: Vec<ibis_office_shell::chrome::ToolItem>) -> Vec<ibis_office_shell::chrome::ToolItem> {
    use ibis_office_shell::chrome::{MenuEntry, ToolItem};
    // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
    fn grey(entries: &mut [MenuEntry]) {
        for entry in entries {
            match entry {
                MenuEntry::Item(item) => item.disabled = true,
                MenuEntry::Submenu(sub) => grey(&mut sub.items),
                _ => {}
            }
        }
    }
    items
        .into_iter()
        .map(|item| match item {
            ToolItem::Button(mut b) => {
                b.disabled = true;
                if let Some(menu) = b.menu.as_mut() {
                    grey(menu);
                }
                ToolItem::Button(b)
            }
            other => other,
        })
        .collect()
}
