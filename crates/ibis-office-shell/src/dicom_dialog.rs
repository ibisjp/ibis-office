// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 挿入 > 画像 > 医療画像（DICOM）… (`insert.medical-image`, moved from 校閲 on 2026-11-27 by the user, GitHub issue #246), on the document and presentation screens.
//!
//! The user picks a DICOM file; the dialog shows its picture on the left. Dragging over the picture adds a rectangle to black out, dragging
//! a rectangle moves it (all the chosen ones together), Ctrl (⌘) + a click adds a rectangle to the choice or takes it out, Delete and the
//! right-click (long press) menu's 削除 take the chosen ones away, the wheel zooms (K0159, K0216); the dialog's own undo and redo take back
//! and redo these steps. On the right: the dates to take out, and more tags to take out. When the file says patient information is burned into the pixels (`BurnedInAnnotation`),
//! a warning stands on top. 挿入 makes the picture again from the file with the rectangles painted into the pixels
//! (`ibis_formats::dicom::anonymize_and_extract`: the PNG holds only the blacked-out pixels, the original ones are in no file) and puts it
//! where the screen puts a picture (`FormatEditor::insert_made_picture`), as one step that one undo takes back.
//! Everything happens on this machine; nothing is sent.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use ibis_formats::dicom::{DicomAnonymizationProfile, RedactionRect};

use crate::chrome::{self, ActionButtonKind, ActionDefinition, MenuEntry, MenuItem, Shown, SidebarPanel};
use crate::chrome::data_table::DataTable;
use crate::chrome::virtual_table::{TableColumn, TableRow, TableState};
use ibis_formats::dicom::{Tag, TagCategory, TagInfo};
use std::collections::BTreeSet;
use ibis_doc_model::ResizeHandle;
use crate::editor::BaseEditor;
use crate::format::with_format;
use crate::i18n::{format, text};
use crate::palette::rgb;

/// The dialog's width (the picture and the list side by side).
pub const DIALOG_WIDTH: f32 = 880.;
/// The room the picture is fitted into.
const PREVIEW_W: f32 = 440.;
const PREVIEW_H: f32 = 380.;
/// The smallest rectangle a drag makes (smaller ones are a click, not a rectangle).
const MIN_DRAG: f32 = 3.;
const SELECTED_EDGE: u32 = 0xffc400;
/// The right side's least width beside the picture; narrower, it goes under the picture.
const RIGHT_MIN_W: f32 = 240.;

/// What the pointer is doing over the picture.
#[derive(Clone)]
enum Drag {
    /// A new rectangle from `anchor` (image pixels).
    New { anchor: (f32, f32), index: usize },
    /// The chosen rectangles carried together: where the pointer took hold (image pixels), the rectangles as they were, and the one
    /// pressed when it alone is to be chosen if the press was only a click (`only`).
    Move { start: (f32, f32), orig: Vec<(usize, RedactionRect)>, only: Option<usize> },
    /// A handle of the rectangle `index` dragged: its edges follow the pointer, the same edges of the other chosen ones move as much (`orig`: the chosen ones as they were).
    Resize { handle: ResizeHandle, index: usize, orig: Vec<(usize, RedactionRect)> },
    /// The picture panned (Shift + the left button): the pointer's last place on the screen.
    Pan { last: Point<Pixels> },
}

/// One step of the dialog's own history (K0216 D3): the rectangles and the choice as they were.
#[derive(Clone)]
struct Step {
    rects: Vec<RedactionRect>,
    selected: Vec<usize>,
}

/// How far the picture may be zoomed (1 = fitted into its room).
const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 8.;
/// One notch of the wheel zooms by this factor.
const ZOOM_STEP: f32 = 1.1;

/// The table of tags to take out (K0103): a search field, the table, and the choice being made (kept when OK is pressed).
pub struct TagsView {
    search: Entity<InputState>,
    /// The column the rows are sorted by (0 check box, 1 tag, 2 name, 3 VR, 4 value, 5 kind) and whether upwards.
    sort: (usize, bool),
    table: TableState,
    /// The tags chosen so far in this view.
    draft: BTreeSet<(u16, u16)>,
    _subscription: Subscription,
}

/// One row of the table as the scenarios read it.
#[derive(Clone, Debug, PartialEq)]
pub struct TagRowView {
    pub tag: String,
    pub name: String,
    pub checked: bool,
    /// An always-removed tag: checked and not to be changed.
    pub locked: bool,
}

fn tag_text(tag: Tag) -> String {
    format!("{:04X},{:04X}", tag.0, tag.1)
}

fn category_key(category: TagCategory) -> &'static str {
    match category {
        TagCategory::Patient => "dicom.tags.category.patient",
        TagCategory::Institution => "dicom.tags.category.institution",
        TagCategory::Date => "dicom.tags.category.date",
        TagCategory::Device => "dicom.tags.category.device",
        TagCategory::Other => "dicom.tags.category.other",
    }
}

/// The dialog's state.
pub struct DicomDialogState {
    /// The file's name, for the name of the picture made.
    pub name: String,
    data: Rc<Vec<u8>>,
    preview: Arc<Image>,
    /// The picture's size in pixels.
    pub size: (u32, u32),
    /// The file says patient information may be written in the pixels.
    pub burned_in: bool,
    /// The rectangles to black out, in image pixels.
    pub rects: Vec<RedactionRect>,
    /// The chosen rectangles (indices into `rects`), the last chosen at the end.
    pub selected: Vec<usize>,
    /// The dialog's own undo and redo (closed with the dialog; 挿入 is one step of the document's).
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The rectangles and the choice when the button went down (a drag that changes them is one step).
    pressed: Option<Step>,
    pub strip_dates: bool,
    /// The elements of the file (what the table of tags lists), and the extra tags chosen to be taken out.
    tags: Rc<Vec<TagInfo>>,
    chosen: BTreeSet<(u16, u16)>,
    /// The table of tags while it is open (it takes the dialog's place); `None` while the dialog itself is shown.
    tags_view: Option<TagsView>,
    drag: Option<Drag>,
    /// Where the picture is on the screen (written by the painting).
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Where the room the picture is shown in is on the screen (written by the painting).
    viewport: Rc<Cell<Bounds<Pixels>>>,
    /// The zoom (1 = the picture fitted into its room) and how far the zoomed picture is scrolled (pixels of the screen).
    pub zoom: f32,
    /// The scroll of the zoomed picture (the shared scroll bars draw and drag it).
    scroll: ScrollHandle,
    /// The picture takes the keys (Del, Backspace delete the chosen rectangle).
    focus: FocusHandle,
}

impl DicomDialogState {
    /// The index of `tag` among the file's elements (for the scenarios).
    pub fn tag_index(&self, tag: Tag) -> Option<usize> {
        self.tags.iter().position(|t| t.tag == tag)
    }

    /// The table of tags is open (for the scenarios).
    pub fn tags_view_open(&self) -> bool {
        self.tags_view.is_some()
    }

    /// The rectangles and the choice now (a step of the history to come back to).
    fn step(&self) -> Step {
        Step { rects: self.rects.clone(), selected: self.selected.clone() }
    }

    /// A change was made from `before`: it is one step to undo, and what was undone cannot be redone any more.
    fn record(&mut self, before: Step) {
        self.undo.push(before);
        self.redo.clear();
    }

    /// The rectangle at the picture's pixel (`x`, `y`): the last one is on top.
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.rects.iter().rposition(|r| x >= r.x as f32 && x < (r.x + r.width) as f32 && y >= r.y as f32 && y < (r.y + r.height) as f32)
    }

    /// The picture's size on the screen at the zoom.
    fn shown_size(&self) -> (f32, f32) {
        let (w, h, _) = fit(self.size);
        (w * self.zoom, h * self.zoom)
    }

    /// How far the zoomed picture is scrolled (pixels of the screen, from its top left).
    pub fn pan(&self) -> (f32, f32) {
        let o = self.scroll.offset();
        (-f32::from(o.x), -f32::from(o.y))
    }

    /// Scroll to `pan`, kept inside the zoomed picture (a picture smaller than its room is centred: no scroll).
    fn set_pan(&mut self, pan: (f32, f32)) {
        let (w, h) = self.shown_size();
        let pan = (pan.0.clamp(0., (w - PREVIEW_W).max(0.)), pan.1.clamp(0., (h - PREVIEW_H).max(0.)));
        self.scroll.set_offset(point(px(-pan.0), px(-pan.1)));
    }

    /// The zoom becomes `next`, with the picture's point `anchor` (image pixels) staying under the pointer at `position`.
    fn zoom_to(&mut self, next: f32, anchor: Option<(f32, f32)>, position: Point<Pixels>) {
        let keep = self.pan();
        self.zoom = next;
        let mut pan = keep;
        if let Some((ix, iy)) = anchor {
            let (_, _, base) = fit(self.size);
            let room = self.viewport.get();
            let (cx, cy) = (f32::from(position.x - room.origin.x), f32::from(position.y - room.origin.y));
            let (w, h) = self.shown_size();
            // The picture's left edge in its room (centred when it is smaller): the point under the pointer keeps its image pixel.
            let left = if w <= PREVIEW_W { (PREVIEW_W - w) / 2. } else { 0. };
            let top = if h <= PREVIEW_H { (PREVIEW_H - h) / 2. } else { 0. };
            pan = (ix * base * next + left - cx, iy * base * next + top - cy);
        }
        self.set_pan(pan);
    }
}

fn fit(size: (u32, u32)) -> (f32, f32, f32) {
    let scale = (PREVIEW_W / size.0.max(1) as f32).min(PREVIEW_H / size.1.max(1) as f32);
    (size.0 as f32 * scale, size.1 as f32 * scale, scale)
}

impl BaseEditor {
    /// 校閲 > 医療画像（DICOM）の匿名化と挿入…: choose a DICOM file, then the dialog.
    pub fn insert_medical_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "scenarios")]
        if let Some((name, bytes)) = scenario_file::take() {
            self.open_dicom_dialog(&name, bytes, window, cx);
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters: Vec::new(), multiple: false, prompt: Some(text("_shell.insert")) });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = std::fs::read(&path);
                this.update_in(cx, |this, window, cx| match bytes {
                    Ok(bytes) => this.open_dicom_dialog(&name, bytes, window, cx),
                    Err(error) => this.show_alert(dialog_title(), format("dicom.insert.read-failed", &[("error", &error)]).into(), cx),
                })
                .ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        cx.spawn_in(window, async move |this, cx| {
            let picked = crate::web::pick_file().await;
            this.update_in(cx, |this, window, cx| match picked {
                Ok(Some((name, bytes))) => this.open_dicom_dialog(&name, bytes, window, cx),
                Ok(None) => {}
                Err(error) => this.show_alert(dialog_title(), format("dicom.insert.read-failed", &[("error", &error)]).into(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// The dialog for the DICOM file `bytes` called `name`; a message box says so when it cannot give a picture.
    pub fn open_dicom_dialog(&mut self, name: &str, bytes: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        if !ibis_formats::dicom::is_dicom(&bytes) {
            self.show_alert(dialog_title(), text("dicom.insert.not-dicom").to_string().into(), cx);
            return;
        }
        // The picture as it is (no rectangles): what the left side shows. It is not kept as a file.
        let asset = match ibis_formats::dicom::anonymize_and_extract(&bytes, &DicomAnonymizationProfile::default()) {
            Ok(asset) => asset,
            Err(error) => {
                self.show_alert(dialog_title(), format("dicom.insert.read-failed", &[("error", &error.to_string())]).into(), cx);
                return;
            }
        };
        let Some(png) = asset.png_bytes.clone() else {
            let reason = asset.warnings.join("\n");
            self.show_alert(dialog_title(), format("dicom.insert.no-image", &[("reason", &reason)]).into(), cx);
            return;
        };
        let size = ibis_formats::dicom::png_size(&png).unwrap_or((1, 1));
        let preview = Arc::new(Image::from_bytes(ImageFormat::Png, png));
        self.end_text_edit(window, cx);
        if self.dialog.active {
            self.close_dialog(window, cx);
        }
        let tags = Rc::new(ibis_formats::dicom::list_tags(&bytes).unwrap_or_default());
        self.dicom_dialog = Some(DicomDialogState {
            name: name.to_string(),
            data: Rc::new(bytes),
            preview,
            size,
            burned_in: asset.burned_in,
            rects: Vec::new(),
            selected: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            pressed: None,
            strip_dates: true,
            tags,
            chosen: BTreeSet::new(),
            tags_view: None,
            drag: None,
            bounds: Rc::new(Cell::new(Bounds::default())),
            viewport: Rc::new(Cell::new(Bounds::default())),
            zoom: 1.,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        });
        self.sidebar_open = true;
        cx.notify();
    }

    /// A rectangle across the picture's top, chosen (for the scenarios: the dialog itself has no button for it; a rectangle is placed by dragging).
    #[cfg(feature = "scenarios")]
    pub fn dicom_add_rect(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let before = state.step();
        let (w, h) = state.size;
        state.rects.push(RedactionRect { x: 0, y: 0, width: w, height: (h / 10).max(1) });
        state.selected = vec![state.rects.len() - 1];
        state.record(before);
        cx.notify();
    }

    /// 削除 (the Delete key, the right-click menu, 編集 > 削除): the chosen rectangles go, as one step.
    pub fn dicom_delete_rect(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let mut gone: Vec<usize> = state.selected.iter().copied().filter(|i| *i < state.rects.len()).collect();
        if gone.is_empty() {
            return;
        }
        let before = state.step();
        gone.sort_unstable();
        gone.dedup();
        for index in gone.into_iter().rev() {
            state.rects.remove(index);
        }
        state.selected.clear();
        state.record(before);
        cx.notify();
    }

    /// The number of chosen rectangles while the dialog is open (`None`: no dialog), for 編集 > 削除.
    pub fn dicom_selection_len(&self) -> Option<usize> {
        self.dicom_dialog.as_ref().filter(|s| s.tags_view.is_none()).map(|s| s.selected.len())
    }

    /// The dialog's own undo (`undo`) or redo: `true` while the dialog is open (the document's history is not touched then).
    pub fn dicom_undo(&mut self, undo: bool, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.dicom_dialog.as_mut() else { return false };
        let (from, to) = if undo { (&mut state.undo, &mut state.redo) } else { (&mut state.redo, &mut state.undo) };
        if let Some(step) = from.pop() {
            to.push(Step { rects: state.rects.clone(), selected: state.selected.clone() });
            state.rects = step.rects;
            state.selected = step.selected;
            state.drag = None;
            cx.notify();
        }
        true
    }

    /// Whether 元に戻す can do something now: the dialog's own history while it is open, else the document's.
    pub fn can_undo_now(&self) -> bool {
        self.dicom_dialog.as_ref().map_or_else(
            || with_format!(self, typed_history(self)).map_or_else(|| self.document.can_undo() || self.is_markdown_split_dirty(), |(undo, _)| undo),
            |s| !s.undo.is_empty(),
        )
    }

    /// Whether やり直し can do something now (as [`Self::can_undo_now`]).
    pub fn can_redo_now(&self) -> bool {
        self.dicom_dialog.as_ref().map_or_else(
            || with_format!(self, typed_history(self)).map_or_else(|| self.document.can_redo() || self.is_markdown_split_open(), |(_, redo)| redo),
            |s| !s.redo.is_empty(),
        )
    }

    /// Choose only the rectangle `index` (for the scenarios and the keys).
    pub fn dicom_select_rect(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.dicom_dialog.as_mut() {
            state.focus.focus(window, cx);
            state.selected = if index < state.rects.len() { vec![index] } else { Vec::new() };
        }
        cx.notify();
    }

    /// The pointer position in the picture's pixels (kept inside it); `None` while the dialog's picture is not painted yet.
    fn dicom_image_point(&self, position: Point<Pixels>) -> Option<(f32, f32)> {
        let state = self.dicom_dialog.as_ref()?;
        let b = state.bounds.get();
        // The scale is read from where the picture really is (its painted size over its pixels), not from the size it was asked to be, so
        // that a window or UI scale that changes the laid-out size cannot shift the point.
        let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
        if bw < 1. || bh < 1. || state.size.0 == 0 || state.size.1 == 0 {
            return None;
        }
        let (sx, sy) = (bw / state.size.0 as f32, bh / state.size.1 as f32);
        let x = ((f32::from(position.x) - f32::from(b.origin.x)) / sx).clamp(0., state.size.0 as f32);
        let y = ((f32::from(position.y) - f32::from(b.origin.y)) / sy).clamp(0., state.size.1 as f32);
        Some((x, y))
    }

    /// Where the picture is on the screen, and the numbers in the four fields (x, y, width, height); for the scenarios.
    #[cfg(feature = "scenarios")]
    pub fn dicom_image_point_for_scenario(&self, position: Point<Pixels>) -> Option<(f32, f32)> {
        self.dicom_image_point(position)
    }

    #[cfg(feature = "scenarios")]
    pub fn dicom_picture_bounds(&self) -> Option<Bounds<Pixels>> {
        self.dicom_dialog.as_ref().map(|s| s.bounds.get())
    }

    /// The pointer went down on the picture: with Shift it pans; with Ctrl (⌘) it adds the rectangle under it to the choice or takes it
    /// out; on a rectangle it takes hold of the chosen ones, elsewhere it starts a new one.
    pub fn dicom_press(&mut self, position: Point<Pixels>, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.dicom_dialog.as_mut() {
            state.focus.focus(window, cx);
            if modifiers.shift && !crate::selection_handles::toggles_selection(modifiers) {
                state.drag = Some(Drag::Pan { last: position });
                return;
            }
        }
        let Some((x, y)) = self.dicom_image_point(position) else { return };
        self.dicom_press_px(x, y, crate::selection_handles::toggles_selection(modifiers), window, cx);
    }

    /// [`Self::dicom_press`] at a point given in the picture's pixels (`toggle`: Ctrl or ⌘ is held).
    pub fn dicom_press_px(&mut self, x: f32, y: f32, toggle: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        state.focus.focus(window, cx);
        let hit = state.hit(x, y);
        match (hit, toggle) {
            (Some(index), true) => {
                // Ctrl (⌘) + a click: in or out of the choice; nothing is carried.
                if let Some(at) = state.selected.iter().position(|&i| i == index) {
                    state.selected.remove(at);
                } else {
                    state.selected.push(index);
                }
            }
            // Ctrl (⌘) on the empty picture makes no rectangle and keeps the choice (K0216 D7).
            (None, true) => {}
            (Some(index), false) => {
                // On a chosen one the choice stays (to carry them all); a click that does not move then chooses that one alone.
                let only = if state.selected.contains(&index) {
                    (state.selected.len() > 1).then_some(index)
                } else {
                    state.selected = vec![index];
                    None
                };
                state.pressed = Some(state.step());
                state.selected.retain(|&i| i != index);
                state.selected.push(index);
                let orig = state.selected.iter().filter_map(|&i| state.rects.get(i).map(|r| (i, *r))).collect();
                state.drag = Some(Drag::Move { start: (x, y), orig, only });
            }
            (None, false) => {
                state.pressed = Some(state.step());
                state.rects.push(RedactionRect { x: x as u32, y: y as u32, width: 0, height: 0 });
                let index = state.rects.len() - 1;
                state.selected = vec![index];
                state.drag = Some(Drag::New { anchor: (x, y), index });
            }
        }
        cx.notify();
    }

    /// A handle of the chosen rectangle `index` was pressed: the drag that follows changes the size of the chosen ones.
    pub fn dicom_press_handle(&mut self, handle: ResizeHandle, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        if !state.selected.contains(&index) || index >= state.rects.len() {
            return;
        }
        state.focus.focus(window, cx);
        state.pressed = Some(state.step());
        let orig = state.selected.iter().filter_map(|&i| state.rects.get(i).map(|r| (i, *r))).collect();
        state.drag = Some(Drag::Resize { handle, index, orig });
        cx.notify();
    }

    /// The pointer moved with the button down.
    pub fn dicom_drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Drag::Pan { last }) = self.dicom_dialog.as_ref().and_then(|s| s.drag.clone()) {
            let (dx, dy) = (f32::from(position.x - last.x), f32::from(position.y - last.y));
            if let Some(state) = self.dicom_dialog.as_mut() {
                state.drag = Some(Drag::Pan { last: position });
                let (px0, py0) = state.pan();
                state.set_pan((px0 - dx, py0 - dy));
            }
            cx.notify();
            return;
        }
        let Some((x, y)) = self.dicom_image_point(position) else { return };
        self.dicom_drag_px(x, y, window, cx);
    }

    /// [`Self::dicom_drag`] at a point given in the picture's pixels.
    pub fn dicom_drag_px(&mut self, x: f32, y: f32, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let (iw, ih) = (state.size.0 as f32, state.size.1 as f32);
        match state.drag.clone() {
            Some(Drag::New { anchor, index }) => {
                let (x0, x1) = (anchor.0.min(x), anchor.0.max(x));
                let (y0, y1) = (anchor.1.min(y), anchor.1.max(y));
                if let Some(r) = state.rects.get_mut(index) {
                    *r = RedactionRect { x: x0 as u32, y: y0 as u32, width: (x1 - x0).ceil() as u32, height: (y1 - y0).ceil() as u32 };
                }
            }
            Some(Drag::Move { start, orig, .. }) => {
                // All the chosen ones move by the same amount; the one nearest an edge stops them all there (they keep their places to each other).
                let (mut dx, mut dy) = (x - start.0, y - start.1);
                for (_, r) in &orig {
                    dx = dx.clamp(-(r.x as f32), (iw - (r.x + r.width) as f32).max(-(r.x as f32)));
                    dy = dy.clamp(-(r.y as f32), (ih - (r.y + r.height) as f32).max(-(r.y as f32)));
                }
                let (dx, dy) = (dx.round(), dy.round());
                for (i, o) in orig {
                    if let Some(r) = state.rects.get_mut(i) {
                        r.x = (o.x as f32 + dx).max(0.) as u32;
                        r.y = (o.y as f32 + dy).max(0.) as u32;
                    }
                }
            }
            Some(Drag::Resize { handle, index, orig }) => {
                // The pressed one's edges that the handle moves follow the pointer; the same edges of the other chosen ones move as much.
                // Each keeps at least one pixel and stays in the picture.
                let Some(&(_, g)) = orig.iter().find(|(i, _)| *i == index) else { return };
                let (dl, dr) = (x - g.x as f32, x - (g.x + g.width) as f32);
                let (dt, db) = (y - g.y as f32, y - (g.y + g.height) as f32);
                for (i, o) in orig {
                    let (mut left, mut top) = (o.x as f32, o.y as f32);
                    let (mut right, mut bottom) = ((o.x + o.width) as f32, (o.y + o.height) as f32);
                    if handle.moves_left() {
                        left = (left + dl).clamp(0., right - 1.);
                    }
                    if handle.moves_right() {
                        right = (right + dr).clamp(left + 1., iw);
                    }
                    if handle.moves_top() {
                        top = (top + dt).clamp(0., bottom - 1.);
                    }
                    if handle.moves_bottom() {
                        bottom = (bottom + db).clamp(top + 1., ih);
                    }
                    if let Some(r) = state.rects.get_mut(i) {
                        *r = RedactionRect { x: left.round() as u32, y: top.round() as u32, width: (right - left).round().max(1.) as u32, height: (bottom - top).round().max(1.) as u32 };
                    }
                }
            }
            Some(Drag::Pan { .. }) | None => return,
        }
        cx.notify();
    }

    /// The button went up: a rectangle that is only a click is dropped; a drag that changed the rectangles is one step of the history.
    pub fn dicom_release(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let Some(drag) = state.drag.take() else { return };
        let pressed = state.pressed.take();
        match drag {
            Drag::New { index, .. } if state.rects.get(index).is_some_and(|r| (r.width as f32) < MIN_DRAG || (r.height as f32) < MIN_DRAG) => {
                state.rects.remove(index);
                state.selected.clear();
            }
            Drag::Move { only: Some(index), .. } if pressed.as_ref().is_some_and(|p| p.rects == state.rects) => state.selected = vec![index],
            _ => {}
        }
        if let Some(before) = pressed.filter(|p| p.rects != state.rects) {
            state.record(before);
        }
        cx.notify();
    }

    /// The wheel over the picture zooms about the pointer (K0159: with or without Ctrl (⌘), a mouse's notches or a trackpad's pixels).
    pub fn dicom_wheel(&mut self, position: Point<Pixels>, delta: Point<Pixels>, cx: &mut Context<Self>) {
        let anchor = self.dicom_image_point(position);
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let notches = f32::from(delta.y) / 20.;
        let next = (state.zoom * ZOOM_STEP.powf(notches)).clamp(ZOOM_MIN, ZOOM_MAX);
        state.zoom_to(next, anchor, position);
        cx.notify();
    }

    /// Two fingers: the zoom is multiplied by `scale` about `position`, and the picture moves with the fingers by `shift`.
    pub fn dicom_pinch(&mut self, position: Point<Pixels>, scale: f32, shift: (f32, f32), cx: &mut Context<Self>) {
        let anchor = self.dicom_image_point(position);
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let next = (state.zoom * scale).clamp(ZOOM_MIN, ZOOM_MAX);
        state.zoom_to(next, anchor, position);
        let (px0, py0) = state.pan();
        state.set_pan((px0 - shift.0, py0 - shift.1));
        cx.notify();
    }

    /// The rectangles' context menu: 削除 (the shared `edit.delete`, as on the slides), for all the chosen ones.
    pub fn dicom_context_menu_entries(&self) -> Vec<MenuEntry> {
        vec![MenuItem::tr("edit.delete").icon("delete").shortcut("⌫").on(|this, _, cx| this.dicom_delete_rect(cx)).into()]
    }

    /// A right-click (or a finger's long press) on the picture: on a rectangle outside the choice it chooses that one alone, on a chosen one
    /// the choice stays; then the shared context menu offers 削除. On the empty picture nothing happens (K0216 D9).
    pub fn dicom_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((x, y)) = self.dicom_image_point(position) else { return };
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        // A press the long press began (a finger that went down and stayed) is no drag.
        if let Some(pressed) = state.pressed.take() {
            state.rects = pressed.rects;
            state.selected = pressed.selected;
        }
        state.drag = None;
        let Some(index) = state.hit(x, y) else {
            cx.notify();
            return;
        };
        if !state.selected.contains(&index) {
            state.selected = vec![index];
        }
        // When the menu closes, the keys go back to the picture (its Delete, undo and redo).
        let back = Some(state.focus.clone());
        self.open_popup_entries_returning(self.dicom_context_menu_entries(), position, back, window, cx);
    }

    /// The extra tags chosen so far (what the table of tags was closed with by OK).
    pub fn dicom_chosen_tags(&self) -> Vec<Tag> {
        self.dicom_tags()
    }

    /// The extra tags chosen in the table, to be taken out besides the always-removed ones.
    fn dicom_tags(&self) -> Vec<Tag> {
        let Some(state) = self.dicom_dialog.as_ref() else { return Vec::new() };
        state.chosen.iter().map(|&(g, e)| Tag(g, e)).collect()
    }

    /// The rows the table shows now (indices into the file's elements): those the search field matches, in the order of the sort.
    fn dicom_tag_visible(&self, cx: &App) -> Vec<usize> {
        let Some(state) = self.dicom_dialog.as_ref() else { return Vec::new() };
        let Some(view) = state.tags_view.as_ref() else { return Vec::new() };
        let needle = view.search.read(cx).value().trim().to_lowercase();
        let mut rows: Vec<usize> = (0..state.tags.len())
            .filter(|&i| {
                needle.is_empty() || {
                    let t = &state.tags[i];
                    [tag_text(t.tag), t.name.clone(), t.vr.clone(), t.value.clone(), text(category_key(t.category)).to_string()].iter().any(|f| f.to_lowercase().contains(&needle))
                }
            })
            .collect();
        let (column, up) = view.sort;
        let chosen = |t: &TagInfo| t.always_stripped || view.draft.contains(&(t.tag.0, t.tag.1));
        rows.sort_by(|&a, &b| {
            let (x, y) = (&state.tags[a], &state.tags[b]);
            let order = match column {
                0 => chosen(y).cmp(&chosen(x)),
                2 => x.name.to_lowercase().cmp(&y.name.to_lowercase()),
                3 => x.vr.cmp(&y.vr),
                4 => x.value.cmp(&y.value),
                5 => (x.category as u8).cmp(&(y.category as u8)),
                _ => (x.tag.0, x.tag.1).cmp(&(y.tag.0, y.tag.1)),
            };
            let order = order.then((x.tag.0, x.tag.1).cmp(&(y.tag.0, y.tag.1)));
            if up { order } else { order.reverse() }
        });
        rows
    }

    /// 追加で取り除くタグ…: the table of tags takes the dialog's place.
    pub fn dicom_open_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_ref() else { return };
        let draft = state.chosen.clone();
        let search = chrome::ShownText::name_input("", window, cx);
        search.update(cx, |state, cx| state.set_placeholder(text("dicom.tags.search"), window, cx));
        let subscription = cx.subscribe_in(&search, window, |_, _, event: &gpui_kit::component::input::InputEvent, _, cx| {
            if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                cx.notify();
            }
        });
        if let Some(state) = self.dicom_dialog.as_mut() {
            state.tags_view = Some(TagsView { search, sort: (1, true), table: TableState::default(), draft, _subscription: subscription });
        }
        cx.notify();
    }

    /// Leave the table of tags (OK keeps the choice, Cancel and the × drop it). Whether the table was open.
    pub fn dicom_close_tags(&mut self, apply: bool, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.dicom_dialog.as_mut() else { return false };
        let Some(view) = state.tags_view.take() else { return false };
        if apply {
            state.chosen = view.draft;
        }
        cx.notify();
        true
    }

    /// A row's check box (`next`: the new state). An always-removed row does not change.
    pub fn dicom_tag_toggle(&mut self, index: usize, next: bool, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let Some(t) = state.tags.get(index) else { return };
        if t.always_stripped {
            return;
        }
        let key = (t.tag.0, t.tag.1);
        if let Some(view) = state.tags_view.as_mut() {
            if next {
                view.draft.insert(key);
            } else {
                view.draft.remove(&key);
            }
        }
        cx.notify();
    }

    /// The check box of the heading row: every row shown (those the search leaves) is chosen, or, when all of them are, none.
    pub fn dicom_tag_toggle_all(&mut self, cx: &mut Context<Self>) {
        let visible = self.dicom_tag_visible(cx);
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let keys: Vec<(u16, u16)> = visible.iter().map(|&i| &state.tags[i]).filter(|t| !t.always_stripped).map(|t| (t.tag.0, t.tag.1)).collect();
        let Some(view) = state.tags_view.as_mut() else { return };
        if keys.iter().all(|k| view.draft.contains(k)) {
            for k in &keys {
                view.draft.remove(k);
            }
        } else {
            view.draft.extend(keys);
        }
        cx.notify();
    }

    /// The state of the heading row's check box over the rows shown.
    pub fn dicom_tag_all_state(&self, cx: &App) -> Shown<bool> {
        let Some(state) = self.dicom_dialog.as_ref() else { return Shown::None };
        let Some(view) = state.tags_view.as_ref() else { return Shown::None };
        let keys: Vec<(u16, u16)> = self.dicom_tag_visible(cx).iter().map(|&i| &state.tags[i]).filter(|t| !t.always_stripped).map(|t| (t.tag.0, t.tag.1)).collect();
        let chosen = keys.iter().filter(|k| view.draft.contains(*k)).count();
        if keys.is_empty() || chosen == 0 {
            Shown::One(false)
        } else if chosen == keys.len() {
            Shown::One(true)
        } else {
            Shown::Mixed
        }
    }

    /// A heading of the table was pressed: sort by that column (again: the other way round).
    pub fn dicom_tag_sort(&mut self, column: usize, cx: &mut Context<Self>) {
        if let Some(view) = self.dicom_dialog.as_mut().and_then(|s| s.tags_view.as_mut()) {
            view.sort = if view.sort.0 == column { (column, !view.sort.1) } else { (column, true) };
        }
        cx.notify();
    }

    /// The rows as the table shows them (for the scenarios).
    pub fn dicom_tag_rows(&self, cx: &App) -> Vec<TagRowView> {
        let Some(state) = self.dicom_dialog.as_ref() else { return Vec::new() };
        let Some(view) = state.tags_view.as_ref() else { return Vec::new() };
        self.dicom_tag_visible(cx)
            .into_iter()
            .map(|i| {
                let t = &state.tags[i];
                TagRowView { tag: tag_text(t.tag), name: t.name.clone(), checked: t.always_stripped || view.draft.contains(&(t.tag.0, t.tag.1)), locked: t.always_stripped }
            })
            .collect()
    }

    /// Type `value` in the table's search field (for the scenarios).
    pub fn dicom_tag_search(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.dicom_dialog.as_ref().and_then(|s| s.tags_view.as_ref()).map(|v| v.search.clone()) else { return };
        let value = value.to_string();
        search.update(cx, |i, cx| i.set_value(value, window, cx));
        cx.notify();
    }

    /// The table of tags as a dialog.
    fn dicom_tags_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let visible = self.dicom_tag_visible(cx);
        let all_state = self.dicom_tag_all_state(cx);
        let state = self.dicom_dialog.as_ref()?;
        let view = state.tags_view.as_ref()?;
        let editor = cx.weak_entity();
        let (sort_column, sort_up) = view.sort;
        use crate::chrome::virtual_table::TableCell;
        let columns = vec![TableColumn::fixed("check", 40.), TableColumn::fixed("tag", 110.), TableColumn::resizable("name", 120., 230., 400.), TableColumn::fixed("vr", 48.), TableColumn::flex("value"), TableColumn::fixed("kind", 120.)];
        let heading = |column: usize, key: &'static str| {
            let arrow = if sort_column == column { if sort_up { " ▲" } else { " ▼" } } else { "" };
            TableCell::text(format!("{}{arrow}", text(key)))
                .id(SharedString::from(format!("dicom-tags-sort-{column}")))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(cx.listener(move |this, _, _, cx| this.dicom_tag_sort(column, cx)))
        };
        let header = vec![
            TableCell::element(crate::chrome::cell_checkbox_row(crate::chrome::checkbox_button_a11y("dicom-tags-all", text("dicom.tags.all"), &all_state, false, cx.listener(|this, _, _, cx| this.dicom_tag_toggle_all(cx))).into_any_element())),
            heading(1, "dicom.tags.col.tag"),
            heading(2, "dicom.tags.col.name"),
            heading(3, "dicom.tags.col.vr"),
            heading(4, "dicom.tags.col.value"),
            heading(5, "dicom.tags.col.kind"),
        ];
        let tags = state.tags.clone();
        let draft = view.draft.clone();
        let count = visible.len();
        let build = {
            let editor = editor.clone();
            move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> {
                range
                    .filter_map(|row| visible.get(row).copied())
                    .map(|i| {
                        let t = &tags[i];
                        let locked = t.always_stripped;
                        let checked = locked || draft.contains(&(t.tag.0, t.tag.1));
                        let editor = editor.clone();
                        let next = !checked;
                        let check = crate::chrome::cell_checkbox_row(crate::chrome::checkbox_button_a11y(
                            SharedString::from(format!("dicom-tag-{i}")),
                            tag_text(t.tag),
                            &Shown::One(checked),
                            locked,
                            move |_, _, cx| {
                                let _ = editor.update(cx, |this, cx| this.dicom_tag_toggle(i, next, cx));
                            },
                        ).into_any_element()).into_any_element();
                        let kind = format!("{}{}", text(category_key(t.category)), if t.may_identify { " ※" } else { "" });
                        let cell = |s: String| TableCell::text(s).text_sm();
                        TableRow::new(vec![TableCell::element(check), cell(tag_text(t.tag)), cell(t.name.clone()), cell(t.vr.clone()), cell(t.value.clone()), cell(kind)])
                    })
                    .collect()
            }
        };
        let table = DataTable::virtualized("dicom-tags-table", columns, header, view.table.clone(), count, build, cx).row_height(30.);
        let body = chrome::panel_form()
            .child(chrome::panel_note(text("dicom.tags.hint").to_string()))
            .child(chrome::transient_text_field(&view.search).full_width())
            .child(div().w_full().h(px(380.)).child(table));
        let actions = chrome::action_bar()
            .action(ActionDefinition::new("dicom-tags-ok", text("OK"), ActionButtonKind::Primary).on_click(cx.listener(|e, _, _, cx| {
                e.dicom_close_tags(true, cx);
            })))
            .action(ActionDefinition::new("dicom-tags-cancel", text("_shell.cancel"), ActionButtonKind::Normal).on_click(cx.listener(|e, _, _, cx| {
                e.dicom_close_tags(false, cx);
            })));
        Some(SidebarPanel::with_footer(text("dicom.tags.title"), body.into_any_element(), actions))
    }

    /// プロファイルを読み込む…: a JSON file is chosen (the open dialog shows JSON files), then read as the dialog's settings (`dicom_apply_profile`).
    /// Cancelling the choice changes nothing and says nothing.
    pub fn dicom_load_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters: crate::open_filters::extensions_filters("file.open-filter.subset.json", &["json"]), multiple: false, prompt: None });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = std::fs::read(&path);
                this.update_in(cx, |this, _, cx| match bytes {
                    Ok(bytes) => this.dicom_apply_profile(&name, &bytes, cx),
                    Err(error) => this.show_alert(dialog_title(), format("dicom.insert.read-failed", &[("error", &error)]).into(), cx),
                })
                .ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        cx.spawn_in(window, async move |this, cx| {
            let picked = crate::web::pick_files(".json").await;
            this.update_in(cx, |this, _, cx| match picked {
                Ok(files) => {
                    if let Some((name, bytes)) = files.into_iter().next() {
                        this.dicom_apply_profile(&name, &bytes, cx);
                    }
                }
                Err(error) => this.show_alert(dialog_title(), format("dicom.insert.read-failed", &[("error", &error)]).into(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// The profile file `bytes` (called `name`) read with `ibis_formats`' reader as the dialog's settings: the dates when it names them, its tags
    /// added to the chosen ones, its areas (cut to the picture) added after those drawn, as one step of the dialog's own undo. A file that is no
    /// profile is told and changes nothing; tags that cannot be read and areas wholly outside the picture are told, the rest is taken.
    pub fn dicom_apply_profile(&mut self, name: &str, bytes: &[u8], cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let read = match DicomAnonymizationProfile::from_json_bytes(bytes) {
            Ok(read) => read,
            Err(error) => {
                log::info!("DICOM profile {name}: {error}");
                self.show_alert(dialog_title(), text("dicom.profile.bad").to_string().into(), cx);
                return;
            }
        };
        if read.names_dates {
            state.strip_dates = read.profile.strip_dates;
        }
        state.chosen.extend(read.profile.extra_strip_tags.iter().map(|t| (t.0, t.1)));
        let areas: Vec<RedactionRect> = read.profile.roi_masks.iter().filter_map(|r| r.clipped_to(state.size)).collect();
        let outside = read.profile.roi_masks.len() - areas.len();
        if !areas.is_empty() {
            let before = state.step();
            state.rects.extend(areas);
            state.record(before);
        }
        let mut told = Vec::new();
        if !read.unreadable_tags.is_empty() {
            told.push(format("dicom.profile.unreadable-tags", &[("tags", &read.unreadable_tags.join(", "))]).to_string());
        }
        if outside > 0 {
            told.push(format("dicom.profile.outside", &[("count", &outside)]).to_string());
        }
        if told.is_empty() {
            self.set_status(format("dicom.profile.loaded", &[("name", &name)]).to_string(), cx);
        } else {
            self.show_alert(dialog_title(), told.join("\n\n").into(), cx);
        }
        cx.notify();
    }

    /// The picture the dialog would insert: the file anonymised with the dialog's choices, the rectangles painted into the pixels. The
    /// PNG is the only pixels there are (the original ones are in no file).
    pub fn dicom_made_picture(&self, _cx: &App) -> Result<Vec<u8>, String> {
        let state = self.dicom_dialog.as_ref().ok_or_else(String::new)?;
        let tags = self.dicom_tags();
        let profile = DicomAnonymizationProfile { extra_strip_tags: tags, strip_dates: state.strip_dates, roi_masks: state.rects.clone() };
        let asset = ibis_formats::dicom::anonymize_and_extract(&state.data, &profile).map_err(|e| e.to_string())?;
        asset.png_bytes.ok_or_else(|| asset.warnings.join("\n"))
    }

    /// 挿入: the picture with the rectangles blacked out goes into the document; one step to undo.
    pub fn apply_dicom_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.dicom_made_picture(cx);
        let Some(state) = self.dicom_dialog.as_ref() else { return };
        let (count, stem) = (state.rects.len(), state.name.rsplit_once('.').map_or(state.name.clone(), |(stem, _)| stem.to_string()));
        match made {
            Ok(png) => {
                self.close_dialog(window, cx);
                let name = format!("{}.png", if stem.is_empty() { "dicom" } else { &stem });
                with_format!(self, insert_made_picture(self, &name, png, cx));
                self.set_status(format("dicom.insert.inserted", &[("count", &count)]).to_string(), cx);
            }
            Err(error) => self.show_alert(dialog_title(), format("dicom.insert.no-image", &[("reason", &error)]).into(), cx),
        }
    }

    /// The dialog's panel.
    pub(crate) fn dicom_dialog_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        if self.dicom_dialog.as_ref().is_some_and(|s| s.tags_view.is_some()) {
            return self.dicom_tags_panel(cx);
        }
        let state = self.dicom_dialog.as_ref()?;
        let (dw, dh, base) = fit(state.size);
        let (pw, ph) = state.shown_size();
        // The scale of the picture on the screen (its pixels to the screen's) at the zoom.
        let scale = base * state.zoom;
        let bounds = state.bounds.clone();
        let viewport = state.viewport.clone();
        let rects = state.rects.clone();
        let selected = state.selected.clone();
        let (content_w, content_h) = (pw.max(PREVIEW_W), ph.max(PREVIEW_H));
        let (left, top) = ((content_w - pw) / 2., (content_h - ph) / 2.);
        let scroll = state.scroll.clone();
        let _ = (dw, dh);

        // The picture, with the rectangles over it.
        let mut picture = div()
            .id("dicom-picture")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(pw))
            .h(px(ph))
            // The picture's own black (what the made picture's pixels are), also in the dark appearance (K0216 R19).
            .bg(crate::palette::doc(0x000000))
            .cursor_crosshair()
            .child(img(state.preview.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Fill)) // body-picture-ok: the preview of the DICOM import dialog, not a picture of a document
            .child(canvas(|_, _, _| {}, move |b, _, _, _| bounds.set(b)).absolute().inset_0());
        for (i, r) in rects.iter().enumerate() {
            let chosen = selected.contains(&i);
            picture = picture.child(
                div()
                    .absolute()
                    .left(px(r.x as f32 * scale))
                    .top(px(r.y as f32 * scale))
                    .w(px((r.width as f32 * scale).max(1.)))
                    .h(px((r.height as f32 * scale).max(1.)))
                    .bg(crate::palette::doc(0x000000))
                    .border_1()
                    .border_color(crate::palette::doc(if chosen { SELECTED_EDGE } else { 0xffffff })),
            );
        }
        // The eight handles of every chosen rectangle (the shared selection handles), as on the slides (K0216 D5).
        for &i in &selected {
            let Some(r) = rects.get(i) else { continue };
            let (rx, ry, rw, rh) = (r.x as f32 * scale, r.y as f32 * scale, r.width as f32 * scale, r.height as f32 * scale);
            let points = ResizeHandle::ALL.map(|h| {
                let (ax, ay) = h.anchor();
                (h, point(px(rx + rw * ax as f32 / 2.), px(ry + rh * ay as f32 / 2.)))
            });
            let handles = crate::selection_handles::group(SharedString::from(format!("dicom-handle-{i}")), points, None, crate::selection_handles::Options::default(), rgb(0x1a73e8).into(), rgb(0xffffff).into());
            for (handle, element) in handles {
                let Some(handle) = handle else { continue };
                picture = picture.child(element.on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.dicom_press_handle(handle, i, w, cx);
                })));
            }
        }
        let picture = picture
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, w, cx| this.dicom_press(e.position, e.modifiers, w, cx)))
            // The right click, and a finger's long press, which the window sends as the right button (K0073; K0216 R13): the same menu.
            .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                this.dicom_context_menu(e.position, w, cx);
            }))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if e.dragging() {
                    this.dicom_drag(e.position, w, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, w, cx| this.dicom_release(w, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, w, cx| this.dicom_release(w, cx)));

        // The room of the picture: the wheel zooms (K0159), the shared scroll bars, Shift + a drag and two fingers move the zoomed picture,
        // a pinch zooms. The keys (Delete, undo, redo) are the app's own, routed to the dialog while it is open (`BaseEditor::delete_selection`, `undo`, `redo`).
        let content = div().relative().flex_none().w(px(content_w)).h(px(content_h)).child(picture);
        let room = div()
            .id("dicom-room")
            .relative()
            .flex_none()
            .overflow_hidden()
            .w(px(PREVIEW_W))
            .h(px(PREVIEW_H))
            .track_focus(&state.focus)
            .key_context("DicomPicture")
            // The app's own Delete, undo and redo (the keys the user set): they reach the dialog here, where the picture has the focus.
            .on_action(cx.listener(|this, a: &crate::actions::DeleteSelection, w, cx| this.delete_selection(a, w, cx)))
            .on_action(cx.listener(|this, a: &crate::actions::Undo, w, cx| this.undo(a, w, cx)))
            .on_action(cx.listener(|this, a: &crate::actions::Redo, w, cx| this.redo(a, w, cx)))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                this.dicom_pinch(e.position, 1. + e.delta, (0., 0.), cx);
                cx.stop_propagation();
            }))
            .child(canvas(|_, _, _| {}, move |b, _, _, _| viewport.set(b)).absolute().inset_0())
            .child(
                div()
                    .id("dicom-scroll")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&scroll)
                    .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| {
                        // The wheel over the picture zooms, with or without Ctrl (⌘), notches or a trackpad's pixels (K0159, D4).
                        this.dicom_wheel(e.position, e.delta.pixel_delta(px(20.)), cx);
                        cx.stop_propagation();
                    }))
                    .child(content),
            )
            .child(chrome::always_visible_scrollbar_overlay("dicom-scroll-y", scroll.clone(), None))
            .child(chrome::horizontal_scrollbar_overlay("dicom-scroll-x", scroll));

        let left_pane = v_flex()
            .gap_2()
            .flex_none()
            .w(px(PREVIEW_W))
            .child(room)
            .child(chrome::panel_note(crate::i18n::plural("dicom.insert.size", Some(state.size.1 as u64), &[("width", &state.size.0), ("height", &state.size.1)]).to_string()));

        let strip_dates = state.strip_dates;
        let chosen_count = state.chosen.len();
        let right = v_flex()
            .gap_2()
            .flex_1()
            .min_w(px(RIGHT_MIN_W))
            .child(chrome::panel_note(text("dicom.insert.hint").to_string()))
            .child(chrome::panel_note(format("dicom.insert.hint-select", &[("key", &secondary_key_name())]).to_string()))
            // A declarative profile (JSON: the dates, more tags, the areas) sets the dialog's own settings (GitHub issue #246).
            .child(chrome::action_button("dicom-load-profile").label(text("dicom.profile.load")).on_click(cx.listener(|this, _, w, cx| this.dicom_load_profile(w, cx))))
            .child(chrome::checkbox_row("", [chrome::checkbox_button("dicom-strip-dates", text("dicom.insert.strip-dates"), strip_dates, false, cx.listener(|this, _, _, cx| {
                if let Some(state) = this.dicom_dialog.as_mut() {
                    state.strip_dates = !state.strip_dates;
                }
                cx.notify();
            }))]))
            .child(chrome::section_heading(text("dicom.insert.extra-tags")))
            .child(chrome::action_button("dicom-extra-tags").label(text("dicom.tags.open")).on_click(cx.listener(|this, _, w, cx| this.dicom_open_tags(w, cx))))
            .child(chrome::panel_note(format("dicom.tags.chosen", &[("count", &chosen_count)]).to_string()))
            .child(chrome::panel_note(text("dicom.insert.note").to_string()));

        let mut body = chrome::panel_form();
        if state.burned_in {
            body = body.child(
                div()
                    .id("dicom-burned-in")
                    .w_full()
                    .p_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(SELECTED_EDGE))
                    .bg(rgb(0xfff4d6))
                    .text_sm()
                    .text_color(rgb(0x5c4300))
                    .child(text("dicom.insert.burned-in").to_string()),
            );
        }
        // On a narrow screen (a phone) the right side goes under the picture (K0216 D6).
        let body = body.child(h_flex().flex_wrap().gap_4().items_start().w_full().child(left_pane).child(right));
        let actions = chrome::action_bar()
            .action(ActionDefinition::new("dicom-insert", text("dicom.insert.apply"), ActionButtonKind::Primary).on_click(cx.listener(|e, _, w, cx| e.apply_dicom_dialog(w, cx))))
            .action(chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(dialog_title(), body.into_any_element(), actions))
    }
}

/// The menu line, the same on the document and presentation screens.
pub fn insert_medical_image_item() -> chrome::MenuItem {
    chrome::MenuItem::tr("insert.medical-image").icon("image").on(|this, window, cx| this.insert_medical_image(window, cx))
}

/// The key that adds a click to the choice, as the hint names it: ⌘ on macOS, Ctrl elsewhere.
fn secondary_key_name() -> &'static str {
    if crate::app::is_mac() { "⌘" } else { "Ctrl" } // i18n-ok（キーの名前）
}

fn dialog_title() -> SharedString {
    text("dicom.insert.title").into()
}

/// For the scenarios: the file the picker would have given.
#[cfg(feature = "scenarios")]
pub mod scenario_file {
    use std::cell::RefCell;
    ibis_tls::thread_local! { static FILE: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) }; }
    /// The next 校閲 > 医療画像（DICOM）の匿名化と挿入… takes this file instead of asking for one.
    pub fn set(name: &str, bytes: Vec<u8>) {
        FILE.with(|f| *f.borrow_mut() = Some((name.to_string(), bytes)));
    }
    pub(super) fn take() -> Option<(String, Vec<u8>)> {
        FILE.with(|f| f.borrow_mut().take())
    }
}
