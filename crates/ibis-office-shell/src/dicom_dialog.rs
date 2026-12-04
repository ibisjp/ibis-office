// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 挿入 > 画像 > 医療画像（DICOM）… (`insert.medical-image`, moved from 校閲 on 2026-11-27 by the user, GitHub issue #246), on the document and presentation screens.
//!
//! The user picks a DICOM file; the dialog shows its picture on the left. Dragging over the picture adds a rectangle to black out, dragging
//! a rectangle moves it; the list on the right (with the number fields of the chosen one) adds, chooses, deletes. Under the list: the
//! dates to take out, and more tags to take out. When the file says patient information is burned into the pixels (`BurnedInAnnotation`),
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

use crate::chrome::{self, ActionButtonKind, ActionDefinition, Checkbox, MenuEntry, MenuItem, Shown, SidebarPanel};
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

/// What the pointer is doing over the picture.
#[derive(Clone, Copy)]
enum Drag {
    /// A new rectangle from `anchor` (image pixels).
    New { anchor: (f32, f32), index: usize },
    /// The rectangle `index` carried; `grab` is where inside it the pointer took hold.
    Move { grab: (f32, f32), index: usize },
    /// A handle of the chosen rectangle dragged: the rectangle as it was, and which handle.
    Resize { handle: ResizeHandle, orig: RedactionRect, index: usize },
    /// The picture panned (Shift + the left button): the pointer's last place on the screen.
    Pan { last: Point<Pixels> },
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
    pub selected: Option<usize>,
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
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, extensions: Vec::new(), multiple: false, prompt: Some(text("_shell.insert")) });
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
            selected: None,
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
        let (w, h) = state.size;
        state.rects.push(RedactionRect { x: 0, y: 0, width: w, height: (h / 10).max(1) });
        state.selected = Some(state.rects.len() - 1);
        cx.notify();
    }

    /// 選んだ範囲を消す.
    pub fn dicom_delete_rect(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        if let Some(index) = state.selected.take().filter(|i| *i < state.rects.len()) {
            state.rects.remove(index);
        }
                cx.notify();
    }

    pub fn dicom_select_rect(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.dicom_dialog.as_mut() {
            state.focus.focus(window, cx);
            state.selected = (index < state.rects.len()).then_some(index);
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

    /// The pointer went down on the picture: with Shift it pans; on a rectangle it takes hold of it (and chooses it), elsewhere it starts a new one.
    pub fn dicom_press(&mut self, position: Point<Pixels>, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.dicom_dialog.as_mut() {
            state.focus.focus(window, cx);
            if shift {
                state.drag = Some(Drag::Pan { last: position });
                return;
            }
        }
        let Some((x, y)) = self.dicom_image_point(position) else { return };
        self.dicom_press_px(x, y, window, cx);
    }

    /// [`Self::dicom_press`] at a point given in the picture's pixels.
    pub fn dicom_press_px(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        state.focus.focus(window, cx);
        // The last one is on top.
        let hit = state.rects.iter().rposition(|r| x >= r.x as f32 && x < (r.x + r.width) as f32 && y >= r.y as f32 && y < (r.y + r.height) as f32);
        match hit {
            Some(index) => {
                let r = state.rects[index];
                state.selected = Some(index);
                state.drag = Some(Drag::Move { grab: (x - r.x as f32, y - r.y as f32), index });
            }
            None => {
                state.rects.push(RedactionRect { x: x as u32, y: y as u32, width: 0, height: 0 });
                let index = state.rects.len() - 1;
                state.selected = Some(index);
                state.drag = Some(Drag::New { anchor: (x, y), index });
            }
        }
        cx.notify();
    }

    /// A handle of the chosen rectangle was pressed: the drag that follows changes its size.
    pub fn dicom_press_handle(&mut self, handle: ResizeHandle, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let Some(index) = state.selected.filter(|i| *i < state.rects.len()) else { return };
        state.focus.focus(window, cx);
        state.drag = Some(Drag::Resize { handle, orig: state.rects[index], index });
        cx.notify();
    }

    /// The pointer moved with the button down.
    pub fn dicom_drag(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Drag::Pan { last }) = self.dicom_dialog.as_ref().and_then(|s| s.drag) {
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
        match state.drag {
            Some(Drag::New { anchor, index }) => {
                let (x0, x1) = (anchor.0.min(x), anchor.0.max(x));
                let (y0, y1) = (anchor.1.min(y), anchor.1.max(y));
                if let Some(r) = state.rects.get_mut(index) {
                    *r = RedactionRect { x: x0 as u32, y: y0 as u32, width: (x1 - x0).ceil() as u32, height: (y1 - y0).ceil() as u32 };
                }
            }
            Some(Drag::Move { grab, index }) => {
                if let Some(r) = state.rects.get_mut(index) {
                    let nx = (x - grab.0).clamp(0., (iw - r.width as f32).max(0.));
                    let ny = (y - grab.1).clamp(0., (ih - r.height as f32).max(0.));
                    r.x = nx.round() as u32;
                    r.y = ny.round() as u32;
                }
            }
            Some(Drag::Resize { handle, orig, index }) => {
                // The edges the handle moves follow the pointer; the others stay. The rectangle keeps at least one pixel and stays in the picture.
                let (mut left, mut top) = (orig.x as f32, orig.y as f32);
                let (mut right, mut bottom) = ((orig.x + orig.width) as f32, (orig.y + orig.height) as f32);
                if handle.moves_left() {
                    left = x.clamp(0., right - 1.);
                }
                if handle.moves_right() {
                    right = x.clamp(left + 1., iw);
                }
                if handle.moves_top() {
                    top = y.clamp(0., bottom - 1.);
                }
                if handle.moves_bottom() {
                    bottom = y.clamp(top + 1., ih);
                }
                if let Some(r) = state.rects.get_mut(index) {
                    *r = RedactionRect { x: left.round() as u32, y: top.round() as u32, width: (right - left).round().max(1.) as u32, height: (bottom - top).round().max(1.) as u32 };
                }
            }
            Some(Drag::Pan { .. }) | None => return,
        }
        cx.notify();
    }

    /// The button went up: a rectangle that is only a click is dropped.
    pub fn dicom_release(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let Some(drag) = state.drag.take() else { return };
        if let Drag::New { index, .. } = drag
            && state.rects.get(index).is_some_and(|r| (r.width as f32) < MIN_DRAG || (r.height as f32) < MIN_DRAG)
        {
            state.rects.remove(index);
            state.selected = None;
        }
        cx.notify();
    }

    /// Ctrl + the wheel zooms about the pointer; the wheel alone scrolls a zoomed picture.
    pub fn dicom_wheel(&mut self, position: Point<Pixels>, delta: Point<Pixels>, zoom: bool, cx: &mut Context<Self>) {
        let anchor = self.dicom_image_point(position);
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        if zoom {
            let notches = f32::from(delta.y) / 20.;
            let next = (state.zoom * ZOOM_STEP.powf(notches)).clamp(ZOOM_MIN, ZOOM_MAX);
            state.zoom_to(next, anchor, position);
        } else {
            let (px0, py0) = state.pan();
            state.set_pan((px0 - f32::from(delta.x), py0 - f32::from(delta.y)));
        }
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

    /// 削除 of the rectangle's context menu.
    pub fn dicom_context_menu_entries(&self) -> Vec<MenuEntry> {
        vec![MenuItem::tr("dicom.rect.delete").on(|this, window, cx| this.dicom_delete_rect(window, cx)).into()]
    }

    /// A right-click on the picture: on a rectangle it chooses it and offers 削除.
    pub fn dicom_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((x, y)) = self.dicom_image_point(position) else { return };
        let Some(state) = self.dicom_dialog.as_mut() else { return };
        let hit = state.rects.iter().rposition(|r| x >= r.x as f32 && x < (r.x + r.width) as f32 && y >= r.y as f32 && y < (r.y + r.height) as f32);
        let Some(index) = hit else { return };
        state.selected = Some(index);
        state.focus.focus(window, cx);
        let entries = std::rc::Rc::new(self.dicom_context_menu_entries());
        let editor = cx.entity().downgrade();
        let menu = gpui_kit::component::menu::PopupMenu::build(window, cx, move |menu, window, cx| chrome::fill_menu(menu.min_w(px(160.)), &entries, &editor, window, cx));
        let dismiss = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _window, cx| {
            this.shape_edit.popup = None;
            cx.notify();
        });
        menu.read(cx).focus_handle(cx).focus(window, cx);
        self.shape_edit.popup = Some(crate::shape_state::ContextPopup { menu, position, _dismiss: dismiss });
        cx.notify();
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
        let columns = vec![TableColumn::fixed("check", 40.), TableColumn::fixed("tag", 110.), TableColumn::resizable("name", 120., 230., 400.), TableColumn::fixed("vr", 48.), TableColumn::flex("value"), TableColumn::fixed("kind", 120.)];
        let heading = |column: usize, key: &'static str| {
            let arrow = if sort_column == column { if sort_up { " ▲" } else { " ▼" } } else { "" };
            div()
                .id(SharedString::from(format!("dicom-tags-sort-{column}")))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{}{arrow}", text(key)))
                .on_click(cx.listener(move |this, _, _, cx| this.dicom_tag_sort(column, cx)))
                .into_any_element()
        };
        let header = vec![
            crate::chrome::cell_checkbox_row(Checkbox::new("dicom-tags-all").shown(&all_state).accessibility_label(text("dicom.tags.all")).on_click(cx.listener(|this, _: &bool, _, cx| this.dicom_tag_toggle_all(cx))).into_any_element()).into_any_element(),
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
                        let check = crate::chrome::cell_checkbox_row(Checkbox::new(SharedString::from(format!("dicom-tag-{i}")))
                            .checked(checked)
                            .disabled(locked)
                            .accessibility_label(tag_text(t.tag))
                            .on_click(move |next: &bool, _, cx| {
                                let next = *next;
                                let _ = editor.update(cx, |this, cx| this.dicom_tag_toggle(i, next, cx));
                            })
                            .into_any_element()).into_any_element();
                        let kind = format!("{}{}", text(category_key(t.category)), if t.may_identify { " ※" } else { "" });
                        let cell = |s: String| div().text_sm().truncate().child(s).into_any_element();
                        TableRow::new(vec![check, cell(tag_text(t.tag)), cell(t.name.clone()), cell(t.vr.clone()), cell(t.value.clone()), cell(kind)])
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
        let selected = state.selected;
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
            .bg(rgb(0x000000))
            .cursor_crosshair()
            .child(img(state.preview.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Fill)) // body-picture-ok: the preview of the DICOM import dialog, not a picture of a document
            .child(canvas(|_, _, _| {}, move |b, _, _, _| bounds.set(b)).absolute().inset_0());
        for (i, r) in rects.iter().enumerate() {
            let chosen = selected == Some(i);
            picture = picture.child(
                div()
                    .absolute()
                    .left(px(r.x as f32 * scale))
                    .top(px(r.y as f32 * scale))
                    .w(px((r.width as f32 * scale).max(1.)))
                    .h(px((r.height as f32 * scale).max(1.)))
                    .bg(rgb(0x000000))
                    .border_1()
                    .border_color(rgb(if chosen { SELECTED_EDGE } else { 0xffffff })),
            );
        }
        // The eight handles of the chosen rectangle (the shared selection handles).
        if let Some(r) = selected.and_then(|i| rects.get(i)) {
            let (rx, ry, rw, rh) = (r.x as f32 * scale, r.y as f32 * scale, r.width as f32 * scale, r.height as f32 * scale);
            let points = ResizeHandle::ALL.map(|h| {
                let (ax, ay) = h.anchor();
                (h, point(px(rx + rw * ax as f32 / 2.), px(ry + rh * ay as f32 / 2.)))
            });
            let handles = crate::selection_handles::group(SharedString::from("dicom-handle"), points, None, crate::selection_handles::Options::default(), rgb(0x1a73e8).into(), rgb(0xffffff).into());
            for (handle, element) in handles {
                let Some(handle) = handle else { continue };
                picture = picture.child(element.on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.dicom_press_handle(handle, w, cx);
                })));
            }
        }
        let picture = picture
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, w, cx| this.dicom_press(e.position, e.modifiers.shift, w, cx)))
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

        // The room of the picture: it scrolls the zoomed picture (shared scroll bars); Ctrl + the wheel zooms, a pinch of two fingers zooms;
        // the keys act on the chosen rectangle.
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
            .on_action(cx.listener(|this, _: &crate::dialog::DicomDeleteRect, w, cx| this.dicom_delete_rect(w, cx)))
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
                        // Only Ctrl (⌘) + the wheel is ours (it zooms); the wheel alone scrolls the zoomed picture as every scroll area does.
                        if e.modifiers.control || e.modifiers.platform {
                            this.dicom_wheel(e.position, e.delta.pixel_delta(px(20.)), true, cx);
                            cx.stop_propagation();
                        }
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
            .child(chrome::panel_note(format("dicom.insert.size", &[("width", &state.size.0), ("height", &state.size.1)]).to_string()));

        // The list of the rectangles.
        let mut list = v_flex().gap_1().w_full();
        if rects.is_empty() {
            list = list.child(chrome::panel_note(text("dicom.insert.none").to_string()));
        }
        for (i, r) in rects.iter().enumerate() {
            let label = format("dicom.insert.range-label", &[("no", &(i + 1)), ("x", &r.x), ("y", &r.y), ("width", &r.width), ("height", &r.height)]).to_string();
            list = list.child(
                div()
                    .id(SharedString::from(format!("dicom-range-{i}")))
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_sm()
                    .bg(rgb(if selected == Some(i) { chrome::SELECTED_ROW_BG } else { 0xffffff }))
                    .child(label)
                    .on_click(cx.listener(move |this, _, w, cx| this.dicom_select_rect(i, w, cx))),
            );
        }
        let strip_dates = state.strip_dates;
        let chosen_count = state.chosen.len();
        let right = v_flex()
            .gap_2()
            .flex_1()
            .min_w_0()
            .child(chrome::section_heading(text("dicom.insert.ranges")))
            .child(chrome::panel_note(text("dicom.insert.hint").to_string()))
            .child(div().id("dicom-ranges").w_full().max_h(px(120.)).overflow_y_scroll().child(list))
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
        let body = body.child(h_flex().gap_4().items_start().w_full().child(left_pane).child(right));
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

fn dialog_title() -> SharedString {
    text("dicom.insert.title").into()
}

/// For the scenarios: the file the picker would have given.
#[cfg(feature = "scenarios")]
pub mod scenario_file {
    use std::cell::RefCell;
    thread_local! { static FILE: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) }; }
    /// The next 校閲 > 医療画像（DICOM）の匿名化と挿入… takes this file instead of asking for one.
    pub fn set(name: &str, bytes: Vec<u8>) {
        FILE.with(|f| *f.borrow_mut() = Some((name.to_string(), bytes)));
    }
    pub(super) fn take() -> Option<(String, Vec<u8>)> {
        FILE.with(|f| f.borrow_mut().take())
    }
}
