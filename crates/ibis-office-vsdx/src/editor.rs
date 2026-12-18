// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/292)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// (masanork's part: the palette's shape, from the prototype of the diagram creation.)
//! The drawing (`.vsdx`) window: the format's driver for the shell (`FormatEditor`), its state, the page drawn from the diagram, the stencil palette beside it, selecting and deleting
//! shapes, and the writing of the `.vsdx`. The window is the shell's one (`BaseEditor`); what is a drawing's is here (the design `tasks/doc/design/292-vsdx-editor.md`).

use ibis_office_base::{body_picture, picture_cache::PictureCache};
use std::sync::{Arc, Mutex};

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_doc_model::diagram::{Diagram, DiagramConnector, DiagramShape, DiagramShapeId, DiagramShapeKind, DiagramSide, DiagramSnapshot};
use ibis_doc_model::{Command, Presentation};
use ibis_office_shell::chrome::MenuId;
use ibis_office_shell::commands::KindMask;
use ibis_office_shell::editor::{BaseEditor, WorkspaceContent};
use ibis_office_shell::format::{FormatEditor, FormatInfo, OfficeApp, ShapeRules, impl_format_state};
use ibis_office_shell::i18n::text;
use ibis_office_shell::menu_context::{ContextMenu, ContextState, ContextTone};

use crate::stencil::{self, STENCILS, StencilItem};

/// The drawing format's driver.
pub struct DiagramFormat;

/// A window's state of a drawing.
pub struct State {
    /// The selected shape.
    pub selection: Option<DiagramShapeId>,
    /// A shape placed from the palette is joined to the selected one.
    pub auto_connect: bool,
    /// The colour new shapes have in place of the stencil's own.
    pub fill: Option<u32>,
    /// Where the page was drawn last (its top left in the window), for the pointer.
    canvas: Arc<Mutex<(f32, f32)>>,
    /// A shape being moved or sized with the pointer: the picture shows `preview` and the mouse's release makes it one step of the history.
    pub drag: Option<Drag>,
    /// The tool: select (move, size) or one of the three connectors.
    pub tool: Tool,
    /// A connector being drawn with the pointer.
    pub connecting: Option<Connecting>,
    /// The label of a shape being typed: what is there and, from the input method, what it is composing.
    pub label_edit: Option<LabelEdit>,
    /// The page-setup dialog, while it is open (#292 P02).
    pub page_setup: Option<PageSetup>,
    /// Decoded `RenderImage` cache keyed by `Arc<[u8]>` pointer so picture shapes share decoded textures across snapshots within the shared VRAM limit (K0230 RV5, #323).
    picture_cache: Arc<Mutex<PictureCache<usize, Arc<RenderImage>>>>,
}

/// The page-setup dialog's draft: the size of the page as the dialog shows it (millimetres, width x height). The paper and the orientation are read from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSetup {
    pub width_mm: f32,
    pub height_mm: f32,
}

/// The key of the page-setup dialog.
pub const PAGE_SETUP_KEY: &str = "vsdx_page_setup_dialog";

/// The label of a shape being edited (the caret is at the end of the text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelEdit {
    pub id: DiagramShapeId,
    pub text: String,
    pub marked: Option<String>,
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The index in characters of a UTF-16 offset of `text` (the end when past it).
fn char_of_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= offset {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

/// The pointer's tool in the drawing window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    /// A connector with arrowheads (at the start, at the end).
    Connect((bool, bool)),
}

/// A connector from a side of a shape to where the pointer is now (page points).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connecting {
    pub from: (DiagramShapeId, DiagramSide),
    pub at: (f64, f64),
}

/// Which corner of a shape a size handle is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    NorthWest,
    NorthEast,
    SouthWest,
    SouthEast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragMode {
    Move,
    Resize(Corner),
}

/// A drag of a shape: what it began with and the diagram as the pointer has it now.
#[derive(Clone)]
pub struct Drag {
    pub id: DiagramShapeId,
    pub mode: DragMode,
    start: (f64, f64),
    original: DiagramShape,
    before: Arc<Diagram>,
    pub preview: Diagram,
    pub moved: bool,
}

impl ibis_office_shell::format::GestureView for State {
    type Snapshot = ();

    fn gesture_snapshot(&self) {
        let State { selection: _, auto_connect: _, fill: _, canvas: _, drag: _, tool: _, connecting: _, label_edit: _, page_setup: _, picture_cache: _ } = self;
    }

    fn gesture_restore(&mut self, _: ()) {}
}

impl_format_state!(State, ibis_formats::Kind::Diagram);

const PAGE_PAD_PX: f32 = 32.0;
const PALETTE_WIDTH_PX: f32 = 232.0;

/// The diagram of the open document (an empty one if the model has none).
pub fn diagram_of(editor: &BaseEditor) -> Arc<Diagram> {
    editor.presentation().diagram.clone().unwrap_or_else(|| Arc::new(Diagram::new()))
}

/// The diagram as the window shows it: the one being dragged, when a shape is.
fn shown_diagram(editor: &BaseEditor) -> Arc<Diagram> {
    match editor.format_state::<State>().and_then(|s| s.drag.as_ref()) {
        Some(drag) => Arc::new(drag.preview.clone()),
        None => diagram_of(editor),
    }
}

/// The side of a size handle in pixels of the window; a finger's size when the application is used with fingers (K0116).
const HANDLE_PX: f32 = 12.0;

fn handle_half(scale: f32) -> f64 {
    f64::from(ibis_office_shell::touch_mode::control_size(HANDLE_PX) / 2.0 / scale)
}

/// The corners of a shape with the handle at each (page points).
pub fn handles(shape: &DiagramShape) -> [(Corner, f64, f64); 4] {
    [(Corner::NorthWest, shape.x, shape.y), (Corner::NorthEast, shape.right(), shape.y), (Corner::SouthWest, shape.x, shape.bottom()), (Corner::SouthEast, shape.right(), shape.bottom())]
}

fn handle_at(shape: &DiagramShape, x: f64, y: f64, scale: f32) -> Option<Corner> {
    let half = handle_half(scale);
    handles(shape).into_iter().find(|(_, hx, hy)| (x - hx).abs() <= half && (y - hy).abs() <= half).map(|(c, _, _)| c)
}

/// The pointer pressed at a page point: a size handle of the selected shape begins a resize, a shape begins a move (and is selected), the page's empty part clears the selection.
pub fn press(editor: &mut BaseEditor, x: f64, y: f64, cx: &mut Context<BaseEditor>) {
    end_label_edit(editor, true, cx);
    let diagram = diagram_of(editor);
    if editor.format_state::<State>().is_some_and(|s| s.tool != Tool::Select) {
        // A connector tool: a press on a shape starts the connector at its nearest connection point.
        let from = shape_at(&diagram, x, y).and_then(|id| diagram.shape(id).map(|s| (id, nearest_side(s, x, y))));
        if let Some(state) = editor.format_state_mut::<State>() {
            state.connecting = from.map(|from| Connecting { from, at: (x, y) });
        }
        cx.notify();
        return;
    }
    let scale = scale_of(editor);
    let selected = selection_of(editor).and_then(|id| diagram.shape(id).cloned());
    let (target, mode) = match selected.as_ref().and_then(|shape| handle_at(shape, x, y, scale).map(|corner| (shape.id, DragMode::Resize(corner)))) {
        Some((id, mode)) => (Some(id), mode),
        None => (shape_at(&diagram, x, y), DragMode::Move),
    };
    select(editor, target, cx);
    let Some(id) = target else { return };
    let Some(original) = diagram.shape(id).cloned() else { return };
    if let Some(state) = editor.format_state_mut::<State>() {
        state.drag = Some(Drag { id, mode, start: (x, y), original, before: diagram.clone(), preview: (*diagram).clone(), moved: false });
    }
}

/// The pointer moved to a page point with the button down: the shape follows (the page grows to hold it); nothing is a step yet.
pub fn drag_to(editor: &mut BaseEditor, x: f64, y: f64, cx: &mut Context<BaseEditor>) {
    let Some(state) = editor.format_state_mut::<State>() else { return };
    if let Some(connecting) = state.connecting.as_mut() {
        connecting.at = (x, y);
        cx.notify();
        return;
    }
    let Some(drag) = state.drag.as_mut() else { return };
    let (dx, dy) = (x - drag.start.0, y - drag.start.1);
    if !drag.moved && dx.abs() < 1.0 && dy.abs() < 1.0 {
        return;
    }
    let mut preview = (*drag.before).clone();
    let o = &drag.original;
    let ok = match drag.mode {
        DragMode::Move => preview.move_to(drag.id, o.x + dx, o.y + dy).is_ok(),
        DragMode::Resize(corner) => {
            if o.is_picture() {
                // K0230 RV5: picture shapes preserve aspect ratio on corner resize by default (matches DOCX/XLSX/PPTX).
                let (left, top, width, height) = crate::picture::resize_keeping_aspect(o, corner, dx, dy);
                preview.resize(drag.id, width, height).is_ok() && preview.move_to(drag.id, left, top).is_ok()
            } else {
                let (west, north) = (matches!(corner, Corner::NorthWest | Corner::SouthWest), matches!(corner, Corner::NorthWest | Corner::NorthEast));
                let width = if west { o.width - dx } else { o.width + dx };
                let height = if north { o.height - dy } else { o.height + dy };
                let sized = preview.resize(drag.id, width, height).is_ok();
                let (w, h) = preview.shape(drag.id).map_or((o.width, o.height), |s| (s.width, s.height));
                // The corner opposite the one pulled stays where it was.
                let left = if west { o.right() - w } else { o.x };
                let top = if north { o.bottom() - h } else { o.y };
                sized && preview.move_to(drag.id, left, top).is_ok()
            }
        }
    };
    if ok {
        drag.preview = preview;
        drag.moved = true;
    }
    cx.notify();
}

/// The button was let go: a drag that moved is one step of the history.
pub fn release(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
    if let Some((connecting, tool)) = editor.format_state_mut::<State>().and_then(|s| s.connecting.take().map(|c| (c, s.tool))) {
        // Let go over another shape: the connector holds the two (at the nearest connection point of that one). Anywhere else: none is made, nothing hangs in the air.
        let diagram = diagram_of(editor);
        if let (Tool::Connect(arrows), Some(to)) = (tool, shape_at(&diagram, connecting.at.0, connecting.at.1)) {
            if to != connecting.from.0 {
                let mut next = (*diagram).clone();
                let side = diagram.shape(to).map_or(DiagramSide::Left, |s| nearest_side(s, connecting.at.0, connecting.at.1));
                if next.connect(connecting.from, (to, side), arrows).is_ok() {
                    commit(editor, next, cx);
                }
            }
        }
        cx.notify();
        return;
    }
    let Some(drag) = editor.format_state_mut::<State>().and_then(|s| s.drag.take()) else { return };
    if drag.moved && drag.preview != *drag.before {
        commit(editor, drag.preview, cx);
    }
    cx.notify();
}

/// Esc during a drag puts the shape back.
fn cancel_drag(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> bool {
    let had = editor.format_state_mut::<State>().is_some_and(|s| s.drag.take().is_some() | s.connecting.take().is_some());
    if had {
        cx.notify();
    }
    had
}

/// An arrow key moves the selected shape (1 point, 10 with Shift): one step each; the connectors follow.
pub fn nudge(editor: &mut BaseEditor, dx: f64, dy: f64, cx: &mut Context<BaseEditor>) -> bool {
    let Some(id) = selection_of(editor) else { return false };
    let mut diagram = (*diagram_of(editor)).clone();
    let Some(shape) = diagram.shape(id).cloned() else { return false };
    if diagram.move_to(id, shape.x + dx, shape.y + dy).is_err() || diagram == *diagram_of(editor) {
        return false;
    }
    commit(editor, diagram, cx);
    true
}

/// Where a page point is in the window (for the scenarios that point at it).
pub fn window_point(editor: &BaseEditor, x: f64, y: f64) -> Option<(f32, f32)> {
    let (left, top) = editor.format_state::<State>().map(|s| *s.canvas.lock().expect("canvas lock"))?;
    let scale = scale_of(editor);
    Some((left + x as f32 * scale, top + y as f32 * scale))
}

pub(crate) fn scale_of(editor: &BaseEditor) -> f32 {
    editor.zoom.unwrap_or(1.0).max(0.1) * (96.0 / 72.0)
}

/// Current page top-left origin in window pixels, derived from `workspace_bounds` + `workspace_scroll`
/// (matching `bounds_for_range`, so it reflects zoom/scroll immediately even before the next paint),
/// falling back to the last painted `state.canvas`.
pub(crate) fn page_origin_px(editor: &BaseEditor) -> Option<(f32, f32)> {
    if let Some(workspace) = editor.workspace_bounds {
        let content = DiagramFormat::workspace_content(editor, workspace.size);
        let origin = workspace.origin + editor.workspace_scroll.offset() + content.slide_origin;
        return Some((f32::from(origin.x), f32::from(origin.y)));
    }
    editor.format_state::<State>().map(|s| *s.canvas.lock().expect("canvas lock"))
}

/// Visible portion of the diagram page in page points `(x, y, width, height)`, clamped to `[0, page]`.
/// Falls back to the whole page `(0, 0, page.0, page.1)` if layout bounds are unavailable or the page is off-screen.
pub(crate) fn visible_page_rect_pt(editor: &BaseEditor, page: (f64, f64)) -> (f64, f64, f64, f64) {
    let Some(workspace) = editor.workspace_bounds else {
        return (0.0, 0.0, page.0, page.1);
    };
    let Some((origin_x, origin_y)) = page_origin_px(editor) else {
        return (0.0, 0.0, page.0, page.1);
    };
    let scale = scale_of(editor);
    let ws_l = f32::from(workspace.origin.x);
    let ws_r = ws_l + f32::from(workspace.size.width);
    let ws_t = f32::from(workspace.origin.y);
    let ws_b = ws_t + f32::from(workspace.size.height);
    let x0 = f64::from((ws_l - origin_x) / scale).clamp(0.0, page.0);
    let x1 = f64::from((ws_r - origin_x) / scale).clamp(0.0, page.0);
    let y0 = f64::from((ws_t - origin_y) / scale).clamp(0.0, page.1);
    let y1 = f64::from((ws_b - origin_y) / scale).clamp(0.0, page.1);
    if x1 - x0 >= 1.0 && y1 - y0 >= 1.0 {
        (x0, y0, x1 - x0, y1 - y0)
    } else {
        (0.0, 0.0, page.0, page.1)
    }
}

/// Make `diagram` the drawing's, as one step of the history.
pub fn commit(editor: &mut BaseEditor, diagram: Diagram, cx: &mut Context<BaseEditor>) {
    editor.execute(vec![Command::SetDiagram { diagram: DiagramSnapshot(Some(Arc::new(diagram))) }], cx);
}

pub(crate) fn select(editor: &mut BaseEditor, id: Option<DiagramShapeId>, cx: &mut Context<BaseEditor>) {
    if let Some(state) = editor.format_state_mut::<State>() {
        state.selection = id;
    }
    cx.notify();
}

fn selection_of(editor: &BaseEditor) -> Option<DiagramShapeId> {
    editor.format_state::<State>().and_then(|s| s.selection)
}

/// A shape from the palette placed on the page (joined to the selected one when the auto-connect is on); one step of the history; the new shape is the selection.
pub fn place_stencil(editor: &mut BaseEditor, stencil_id: &str, cx: &mut Context<BaseEditor>) {
    let Some(item) = stencil::item(stencil_id) else { return };
    let (anchor, auto_connect, fill) = match editor.format_state::<State>() {
        Some(s) => (s.selection, s.auto_connect, s.fill),
        None => return,
    };
    let mut diagram = (*diagram_of(editor)).clone();
    let label = text(item.default_text_key).to_string();
    let anchor = anchor.filter(|id| diagram.shape(*id).is_some());
    if let Ok(placed) = stencil::place(&mut diagram, item, anchor, auto_connect, fill, &label) {
        commit(editor, diagram, cx);
        select(editor, Some(placed.shape), cx);
    }
}

/// A starter template placed on the page, as one step.
pub fn place_template(editor: &mut BaseEditor, template: stencil::Template, cx: &mut Context<BaseEditor>) {
    let mut diagram = (*diagram_of(editor)).clone();
    if let Ok(ids) = stencil::insert_template(&mut diagram, template, &|key| text(key).to_string()) {
        commit(editor, diagram, cx);
        select(editor, ids.first().copied(), cx);
    }
}

/// A quick colour: the colour of the selected shape, and what new shapes have.
fn quick_color(editor: &mut BaseEditor, color: u32, cx: &mut Context<BaseEditor>) {
    if let Some(state) = editor.format_state_mut::<State>() {
        state.fill = Some(color);
    }
    if let Some(id) = selection_of(editor) {
        let mut diagram = (*diagram_of(editor)).clone();
        if diagram.shape(id).is_some_and(|s| !s.is_picture()) && diagram.set_fill(id, stencil::rgb(color)).is_ok() {
            commit(editor, diagram, cx);
        }
    }
    cx.notify();
}

/// Take the selected shape away (its connectors go with it): one step.
pub fn delete_selection(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> bool {
    let Some(id) = selection_of(editor) else { return false };
    let mut diagram = (*diagram_of(editor)).clone();
    if diagram.delete(id).is_err() {
        return false;
    }
    commit(editor, diagram, cx);
    select(editor, None, cx);
    true
}

/// The outline of a shape as points of the page (points): the polygon the page draws and the pointer hits.
pub fn outline(shape: &DiagramShape) -> Vec<(f64, f64)> {
    outline_of(shape.kind, shape.x, shape.y, shape.width, shape.height)
}

/// The outline of a shape of `kind` at (`x`, `y`), `w` x `h` points: the one place the form of each kind is made (the page's shapes, their hits and the palette's previews).
pub fn outline_of(kind: DiagramShapeKind, x: f64, y: f64, w: f64, h: f64) -> Vec<(f64, f64)> {
    match kind {
        DiagramShapeKind::Rectangle => vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
        DiagramShapeKind::Diamond => vec![(x + w / 2.0, y), (x + w, y + h / 2.0), (x + w / 2.0, y + h), (x, y + h / 2.0)],
        DiagramShapeKind::Parallelogram => {
            let skew = w * 0.2;
            vec![(x + skew, y), (x + w, y), (x + w - skew, y + h), (x, y + h)]
        }
        DiagramShapeKind::Ellipse => (0..48)
            .map(|i| {
                let a = i as f64 / 48.0 * std::f64::consts::TAU;
                (x + w / 2.0 + a.cos() * w / 2.0, y + h / 2.0 + a.sin() * h / 2.0)
            })
            .collect(),
        DiagramShapeKind::RoundedRectangle => {
            let r = (w.min(h) * 0.2).min(w / 2.0).min(h / 2.0);
            let corners = [(x + w - r, y + r, -90.0f64), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)];
            let mut out = Vec::new();
            for (cx, cy, start) in corners {
                for step in 0..=6 {
                    let a = (start + step as f64 * 15.0).to_radians();
                    out.push((cx + a.cos() * r, cy + a.sin() * r));
                }
            }
            out
        }
    }
}

/// The box a stencil's preview is drawn in, in its tile (window points; D3: the size of the coloured boxes the tiles had before #292 F16).
pub const PREVIEW_BOX: (f32, f32) = (30.0, 24.0);

/// A stencil's preview (#292 F16): the outline of the shape the stencil places (points, the shape at 0, 0), drawn `scale` window points a point with its top left at `offset` in the
/// preview's box; filled and lined as the page draws the shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub points: Vec<(f64, f64)>,
    pub scale: f32,
    pub offset: (f32, f32),
}

/// The one scale of the previews of `items` (D2: one for all, so that the previews have the shapes' sizes to one another as on the page): the widest of them fills the box's width or
/// the highest its height, whichever is the less.
pub fn preview_scale(items: &[StencilItem]) -> f32 {
    let widest = items.iter().map(|s| s.width).fold(0.0, f64::max);
    let highest = items.iter().map(|s| s.height).fold(0.0, f64::max);
    (PREVIEW_BOX.0 / widest.max(1e-6) as f32).min(PREVIEW_BOX.1 / highest.max(1e-6) as f32)
}

/// The preview of `item` at `scale`: the outline of the shape `stencil::place` puts on the page (its kind, width and height), in the middle of the box.
pub fn preview(item: &StencilItem, scale: f32) -> Preview {
    let (w, h) = (item.width as f32 * scale, item.height as f32 * scale);
    Preview { points: outline_of(item.kind, 0.0, 0.0, item.width, item.height), scale, offset: ((PREVIEW_BOX.0 - w) / 2.0, (PREVIEW_BOX.1 - h) / 2.0) }
}

/// Whether the point (page points) is inside the outline (the crossing-number rule).
fn inside(polygon: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    let mut j = polygon.len().saturating_sub(1);
    for i in 0..polygon.len() {
        let ((xi, yi), (xj, yj)) = (polygon[i], polygon[j]);
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Begin typing the label of a shape (a double click on it); what it says is the start.
/// Picture shapes have no label (K0230 RV1).
pub fn begin_label_edit(editor: &mut BaseEditor, id: DiagramShapeId, cx: &mut Context<BaseEditor>) {
    let Some(shape) = diagram_of(editor).shape(id).cloned() else { return };
    if shape.is_picture() {
        return;
    }
    if let Some(state) = editor.format_state_mut::<State>() {
        state.label_edit = Some(LabelEdit { id, text: shape.label, marked: None });
        state.selection = Some(id);
    }
    cx.notify();
}

/// Leave the label: `keep` makes what was typed the label (one step of the history); otherwise it is dropped.
pub fn end_label_edit(editor: &mut BaseEditor, keep: bool, cx: &mut Context<BaseEditor>) -> bool {
    let Some(edit) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.take()) else { return false };
    if keep {
        let text = format!("{}{}", edit.text, edit.marked.unwrap_or_default());
        let mut diagram = (*diagram_of(editor)).clone();
        if diagram.shape(edit.id).is_some_and(|s| s.label != text) && diagram.set_label(edit.id, &text).is_ok() {
            commit(editor, diagram, cx);
        }
    }
    cx.notify();
    true
}

/// The side of a shape whose connection point is nearest to a page point.
pub fn nearest_side(shape: &DiagramShape, x: f64, y: f64) -> DiagramSide {
    [DiagramSide::Left, DiagramSide::Right, DiagramSide::Top, DiagramSide::Bottom]
        .into_iter()
        .min_by(|a, b| {
            let d = |side: &DiagramSide| {
                let (px, py) = shape.connection_point(*side);
                (px - x).powi(2) + (py - y).powi(2)
            };
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(DiagramSide::Left)
}

/// The papers of the page-size list: the key of the name, the size in millimetres (width x height, portrait). A4, A3, A5 are ISO 216; B4 and B5 are the JIS ones (257 x 364, 182 x 257)
/// that Japanese offices use; Letter and Legal are the US ones (8.5 x 11 and 8.5 x 14 inches, in millimetres).
pub const PAPERS: [(&str, &str, f64, f64); 7] = [
    ("vsdx-paper-a3", "vsdx.page.paper.a3", 297.0, 420.0),
    ("vsdx-paper-a4", "vsdx.page.paper.a4", 210.0, 297.0),
    ("vsdx-paper-a5", "vsdx.page.paper.a5", 148.0, 210.0),
    ("vsdx-paper-b4", "vsdx.page.paper.b4", 257.0, 364.0),
    ("vsdx-paper-b5", "vsdx.page.paper.b5", 182.0, 257.0),
    ("vsdx-paper-letter", "vsdx.page.paper.letter", 215.9, 279.4),
    ("vsdx-paper-legal", "vsdx.page.paper.legal", 215.9, 355.6),
];

const POINTS_PER_MM: f64 = 72.0 / 25.4;
const MIN_SHAPE_PT: f64 = ibis_doc_model::diagram::MIN_SHAPE;

/// A paper's size in points, upright or lying.
pub fn paper_points(paper: usize, landscape: bool) -> (f64, f64) {
    let (_, _, w, h) = PAPERS[paper];
    let (w, h) = (w * POINTS_PER_MM, h * POINTS_PER_MM);
    if landscape { (h, w) } else { (w, h) }
}

/// Which paper the page is (within half a point), and whether it lies; none for a page of another size (one that grew).
pub fn paper_of(page: (f64, f64)) -> Option<(usize, bool)> {
    (0..PAPERS.len()).find_map(|i| {
        [true, false].into_iter().find(|&landscape| {
            let (w, h) = paper_points(i, landscape);
            (w - page.0).abs() < 0.5 && (h - page.1).abs() < 0.5
        }).map(|landscape| (i, landscape))
    })
}

/// Set the page to a paper (lying or upright): one step of the history; the shapes stay where they are, and a page too small for them grows again.
pub fn set_paper(editor: &mut BaseEditor, paper: usize, landscape: bool, cx: &mut Context<BaseEditor>) {
    let (w, h) = paper_points(paper, landscape);
    let mut diagram = (*diagram_of(editor)).clone();
    if diagram.set_page(w, h).is_ok() && diagram != *diagram_of(editor) {
        commit(editor, diagram, cx);
    }
}

/// Set the page to a size in millimetres (the page-setup dialog's OK): one step of the history; the shapes stay where they are, and a page too small for them grows again.
pub fn set_page_mm(editor: &mut BaseEditor, width_mm: f64, height_mm: f64, cx: &mut Context<BaseEditor>) -> bool {
    let mut diagram = (*diagram_of(editor)).clone();
    if diagram.set_page(width_mm * POINTS_PER_MM, height_mm * POINTS_PER_MM).is_err() {
        return false;
    }
    if diagram != *diagram_of(editor) {
        commit(editor, diagram, cx);
    }
    true
}

/// Which paper a size in millimetres is (within a tenth), and whether it lies; none for another size.
pub fn paper_of_mm(width_mm: f32, height_mm: f32) -> Option<(usize, bool)> {
    (0..PAPERS.len()).find_map(|i| {
        let (_, _, w, h) = PAPERS[i];
        [true, false].into_iter().find(|&landscape| {
            let (pw, ph) = if landscape { (h, w) } else { (w, h) };
            (pw - f64::from(width_mm)).abs() < 0.1 && (ph - f64::from(height_mm)).abs() < 0.1
        }).map(|landscape| (i, landscape))
    })
}

/// Open the page-setup dialog on the page's size now.
pub fn open_page_setup(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
    let page = diagram_of(editor).page;
    let round = |pt: f64| ((pt / POINTS_PER_MM) * 100.0).round() as f32 / 100.0;
    let draft = PageSetup { width_mm: round(page.0), height_mm: round(page.1) };
    if let Some(state) = editor.format_state_mut::<State>() {
        state.page_setup = Some(draft);
    }
    cx.notify();
}

fn edit_page_setup(editor: &mut BaseEditor, change: impl FnOnce(&mut PageSetup), cx: &mut Context<BaseEditor>) {
    if let Some(draft) = editor.format_state_mut::<State>().and_then(|s| s.page_setup.as_mut()) {
        change(draft);
    }
    cx.notify();
}

fn apply_page_setup(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(draft) = editor.format_state::<State>().and_then(|s| s.page_setup) else { return };
    set_page_mm(editor, f64::from(draft.width_mm), f64::from(draft.height_mm), cx);
    editor.close_dialog(window, cx);
}

/// The page-setup dialog: the paper (the list and a size of one's own), the orientation, the width and height in millimetres. OK sets the page as one step of the history.
fn page_setup_panel(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> Option<ibis_office_shell::chrome::SidebarPanel> {
    use ibis_office_shell::chrome::{action_bar, control_row, dialog_cancel_definition, number_field, radio_button, radio_group_row, ActionButtonKind, ActionDefinition, SpinnerSpec};
    let draft = editor.format_state::<State>()?.page_setup?;
    let paper = paper_of_mm(draft.width_mm, draft.height_mm);
    let landscape = draft.width_mm >= draft.height_mm;
    let mut papers: Vec<AnyElement> = PAPERS.iter().enumerate().map(|(i, (id, key, w, h))| {
        radio_button(*id, paper.is_some_and(|(c, _)| c == i), false, text(key), cx.listener(move |editor, _, _, cx| {
            let (w, h) = (*w as f32, *h as f32);
            edit_page_setup(editor, |d| (d.width_mm, d.height_mm) = if landscape { (h, w) } else { (w, h) }, cx);
        })).into_any_element()
    }).collect();
    papers.push(radio_button("vsdx-paper-custom", paper.is_none(), false, text("vsdx.page.paper.custom"), cx.listener(|_, _, _, _| {})).into_any_element());
    let orientation = [(true, "vsdx-page-landscape", "vsdx.page.landscape"), (false, "vsdx-page-portrait", "vsdx.page.portrait")].map(|(lying, id, key)| {
        radio_button(id, landscape == lying, false, text(key), cx.listener(move |editor, _, _, cx| {
            edit_page_setup(editor, |d| if (d.width_mm >= d.height_mm) != lying { std::mem::swap(&mut d.width_mm, &mut d.height_mm) }, cx);
        })).into_any_element()
    });
    let least = (MIN_SHAPE_PT / POINTS_PER_MM) as f32;
    let most = (ibis_doc_model::diagram::MAX_PAGE / POINTS_PER_MM) as f32;
    let spec = SpinnerSpec::new(1.0, 7).range(least, most);
    let spec = SpinnerSpec { decimals: Some(1), ..spec };
    let unit = text("vsdx.page-setup.unit");
    let body = v_flex()
        .gap_3()
        .child(radio_group_row(text("vsdx.page-setup.paper"), papers))
        .child(radio_group_row(text("vsdx.page-setup.orientation"), orientation))
        .child(control_row(text("vsdx.page-setup.width"), number_field("vsdx-page-width", draft.width_mm, spec, cx, |editor, v, _, cx| edit_page_setup(editor, |d| d.width_mm = v, cx)).unit(unit.clone())))
        .child(control_row(text("vsdx.page-setup.height"), number_field("vsdx-page-height", draft.height_mm, spec, cx, |editor, v, _, cx| edit_page_setup(editor, |d| d.height_mm = v, cx)).unit(unit)));
    let actions = action_bar()
        .action(ActionDefinition::new("vsdx-page-setup-ok", text("shell.action.ok"), ActionButtonKind::Primary).on_click(cx.listener(|editor, _, window, cx| apply_page_setup(editor, window, cx))))
        .action(dialog_cancel_definition(cx));
    Some(ibis_office_shell::chrome::SidebarPanel::with_footer(text("vsdx.page-setup.title"), body.into_any_element(), actions).modal_named(PAGE_SETUP_KEY))
}

/// Choose the pointer's tool.
pub fn set_tool(editor: &mut BaseEditor, tool: Tool, cx: &mut Context<BaseEditor>) {
    if let Some(state) = editor.format_state_mut::<State>() {
        state.tool = tool;
        state.connecting = None;
    }
    cx.notify();
}

/// The shape on top at a page point (the last placed is drawn last, so it is on top).
pub fn shape_at(diagram: &Diagram, x: f64, y: f64) -> Option<DiagramShapeId> {
    diagram.shapes.iter().rev().find(|s| inside(&outline(s), x, y)).map(|s| s.id)
}

fn hsla_of(color: [u8; 3]) -> Hsla {
    rgb(((color[0] as u32) << 16) | ((color[1] as u32) << 8) | color[2] as u32).into()
}

/// The colour of the line of a shape of `color` (the page's shapes and the stencils' previews).
pub fn line_color(color: [u8; 3]) -> [u8; 3] {
    [(color[0] as f32 * 0.72) as u8, (color[1] as f32 * 0.72) as u8, (color[2] as f32 * 0.72) as u8]
}

fn paint_polygon(window: &mut Window, origin: Point<Pixels>, scale: f32, points: &[(f64, f64)], fill_color: Option<Hsla>, stroke: Option<(Hsla, f32)>) {
    if points.len() < 3 {
        return;
    }
    let at = |p: &(f64, f64)| point(origin.x + px(p.0 as f32 * scale), origin.y + px(p.1 as f32 * scale));
    if let Some(color) = fill_color {
        let mut path = PathBuilder::fill();
        path.move_to(at(&points[0]));
        for p in &points[1..] {
            path.line_to(at(p));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
    if let Some((color, width)) = stroke {
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(at(&points[0]));
        for p in &points[1..] {
            path.line_to(at(p));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_connector(window: &mut Window, origin: Point<Pixels>, scale: f32, diagram: &Diagram, c: &DiagramConnector, color: Hsla) {
    let (Some(a), Some(b)) = (diagram.shape(c.start.0), diagram.shape(c.end.0)) else { return };
    let (p, q) = (a.connection_point(c.start.1), b.connection_point(c.end.1));
    let at = |t: (f64, f64)| point(origin.x + px(t.0 as f32 * scale), origin.y + px(t.1 as f32 * scale));
    let mut line = PathBuilder::stroke(px(1.5));
    line.move_to(at(p));
    line.line_to(at(q));
    if let Ok(line) = line.build() {
        window.paint_path(line, color);
    }
    // An arrowhead (a triangle 9 pt long) at an end that has one, pointing along the line away from the other end.
    let mut head = |from: (f64, f64), to: (f64, f64)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (bx, by) = (to.0 - ux * 9.0, to.1 - uy * 9.0);
        let tri = [(to.0, to.1), (bx - uy * 4.0, by + ux * 4.0), (bx + uy * 4.0, by - ux * 4.0)];
        paint_polygon(window, origin, scale, &tri, Some(color), None);
    };
    if c.arrows.1 {
        head(p, q);
    }
    if c.arrows.0 {
        head(q, p);
    }
}

impl FormatEditor for DiagramFormat {
    const INFO: &'static FormatInfo = &FormatInfo {
        order: 4,
        extension: ibis_formats::document_types::EXT_VSDX,
        new_file_name: || text("_shell.drawing-1-vsdx"),
        untitled_key: "vsdx.drawing-1",
        // The format has no Microsoft application button here.
        office: OfficeApp {
            name: "vsdx",
            setting_key: "office_path.vsdx",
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
        new_command: "file.new.diagram",
        command_menus: &[MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::View, MenuId::Window, MenuId::Help],
        icon: "draw",
        color: 0x2563a8,
        context_tones: [
            ContextTone { fg: 0x1d4f87, bg: 0x2563a8, bg_alpha: 0.12 },
            ContextTone { fg: 0x8ab8ea, bg: 0x8ab8ea, bg_alpha: 0.16 },
        ],
        menus: &ibis_office_shell::menu_layout::DRAWING_MENUS,
        fold_order: &[],
        sidebars: &[],
        mask: KindMask::VSDX,
        several_windows: None,
        shapes: ShapeRules { in_shell: false, several: false, try_first: false, cmyk: false, break_is_typed: false },
        outer_contexts,
        font_substitutes: false,
        drawing_canvas: false,
        new_badge_color: 0x2563a8,
        search_history_key: "menu-search.history.vsdx",
        px_per_inch_at_100: 96.0,
        #[cfg(not(target_family = "wasm"))]
        save_formats: ibis_formats::document_types::SAVE_FORMATS_VSDX,
    };

    const PAGE_NOUN: &'static str = "vsdx.page";
    const FIT_TOOLTIP: &'static str = "docx.mod.zoom-page-width";
    const SHAPES: bool = false;

    fn new_state(_presentation: &Presentation, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Box<dyn ibis_office_shell::format::FormatState> {
        Box::new(State { selection: None, auto_connect: true, fill: None, canvas: Arc::new(Mutex::new((0.0, 0.0))), drag: None, tool: Tool::Select, connecting: None, label_edit: None, page_setup: None, picture_cache: Arc::new(Mutex::new(PictureCache::default())) })
    }

    /// The PDF is made from the drawing as it is now, written as a .vsdx for the program's `--export pdf` (the page's size is the drawing's).
    #[cfg(not(target_family = "wasm"))]
    fn pdf_job(editor: &BaseEditor, _printing: bool) -> Result<ibis_office_shell::format::PdfJob, String> {
        // save-bytes-ok: the drawing given to the PDF (no file of a name).
        let bytes = ibis_vsdx::diagram::to_vsdx(&diagram_of(editor)).map_err(|e| e.to_string())?;
        Ok(ibis_office_shell::format::PdfJob { bytes, slides: None, format: "pdf", args: None })
    }

    fn workspace_content(editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent {
        let scale = scale_of(editor);
        let diagram = diagram_of(editor);
        let (page_w, page_h) = (diagram.page.0 as f32 * scale, diagram.page.1 as f32 * scale);
        let content_w = (page_w + PAGE_PAD_PX * 2.0).max(f32::from(workspace.width));
        let content_h = (page_h + PAGE_PAD_PX * 2.0).max(f32::from(workspace.height));
        // The shell's scale is pixels to an EMU (it shows the zoom as `scale * EMU_PER_INCH / px_per_inch_at_100`): a drawing's is in points, so it is given per EMU here (K0205: the points' scale showed 1270000%).
        let px_per_emu = scale / (ibis_doc_model::EMU_PER_INCH as f32 / 72.0);
        WorkspaceContent { size: size(px(content_w), px(content_h)), slide_origin: point(px(((content_w - page_w) * 0.5).max(PAGE_PAD_PX)), px(PAGE_PAD_PX)), scale: px_per_emu }
    }

    /// Delete and Backspace take the selected shape away.
    fn format_key(editor: &mut BaseEditor, keystroke: &Keystroke, _window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        let m = &keystroke.modifiers;
        if m.platform || m.control || m.alt {
            return false;
        }
        if editor.format_state::<State>().is_some_and(|s| s.label_edit.is_some()) {
            // Typing a label: Enter keeps it, Esc drops it, Backspace takes the last character (the input method does the rest).
            return match keystroke.key.as_str() {
                "enter" => end_label_edit(editor, true, cx),
                "escape" => end_label_edit(editor, false, cx),
                "backspace" => {
                    if let Some(edit) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.as_mut()) {
                        if edit.marked.is_none() {
                            edit.text.pop();
                        }
                    }
                    cx.notify();
                    true
                }
                _ => false,
            };
        }
        match keystroke.key.as_str() {
            "delete" | "backspace" => delete_selection(editor, cx),
            "left" | "right" | "up" | "down" => {
                let step = if m.shift { 10.0 } else { 1.0 };
                let (dx, dy) = match keystroke.key.as_str() {
                    "left" => (-step, 0.0),
                    "right" => (step, 0.0),
                    "up" => (0.0, -step),
                    _ => (0.0, step),
                };
                nudge(editor, dx, dy, cx)
            }
            "escape" => {
                if cancel_drag(editor, cx) {
                    true
                } else if editor.format_state::<State>().is_some_and(|s| s.tool != Tool::Select) {
                    set_tool(editor, Tool::Select, cx);
                    true
                } else if selection_of(editor).is_some() {
                    select(editor, None, cx);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn menus(_editor: &BaseEditor, menus: &mut ibis_office_shell::chrome::Menus) {
        use ibis_office_shell::chrome::{MenuEntry, MenuItem};
        menus.connect("file.page-setup", |this, _, cx| open_page_setup(this, cx));
        // K0230 RV2: 挿入 > 画像 > ファイルから… (same position & label as DOCX/XLSX/PPTX).
        for entry in menus.items_mut(MenuId::Insert) {
            if let MenuEntry::Submenu(sub) = entry
                && sub.id == "insert.image"
            {
                sub.items.push(
                    MenuItem::tr("vsdx.picture.file")
                        .icon("upload_file")
                        .on(|this, window, cx| crate::picture::pick_diagram_picture(this, window, cx))
                        .into(),
                );
            }
        }
    }

    fn drop_pictures(editor: &mut BaseEditor, items: Vec<(String, Vec<u8>)>, position: Point<Pixels>, _window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        crate::picture::drop_diagram_pictures(editor, items, position, cx)
    }

    fn dialog(editor: &mut BaseEditor, _window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<ibis_office_shell::chrome::SidebarPanel> {
        page_setup_panel(editor, cx)
    }

    fn discard_dialog(editor: &mut BaseEditor, key: &'static str) {
        if key == PAGE_SETUP_KEY {
            if let Some(state) = editor.format_state_mut::<State>() {
                state.page_setup = None;
            }
        }
    }

    fn wants_text_input(editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        editor.format_state::<State>().is_some_and(|s| s.label_edit.is_some())
    }

    /// Where the input method opens its candidates: at the middle of the shape whose label is typed, a line tall (K0140: a format that takes text input must say where; with none the platform put the
    /// candidates at a corner of the screen). The page's place is the workspace's, not what the last paint recorded, so it is there for the first letter too.
    fn bounds_for_range(editor: &mut BaseEditor, _range: std::ops::Range<usize>, _element: Bounds<Pixels>, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> Option<Bounds<Pixels>> {
        let id = editor.format_state::<State>()?.label_edit.as_ref()?.id;
        let shape = diagram_of(editor).shape(id).cloned()?;
        let workspace = editor.workspace_bounds?;
        let content = Self::workspace_content(editor, workspace.size);
        let origin = workspace.origin + editor.workspace_scroll.offset() + content.slide_origin;
        let scale = scale_of(editor);
        let line = 12.0 * scale * 0.75;
        Some(Bounds::new(
            point(origin.x + px((shape.x + shape.width / 2.0) as f32 * scale), origin.y + px((shape.y + shape.height / 2.0) as f32 * scale) - px(line / 2.0)),
            size(px(2.0), px(line)),
        ))
    }

    fn text_for_range(editor: &mut BaseEditor, range: std::ops::Range<usize>, adjusted: &mut Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<BaseEditor>) -> Option<String> {
        let edit = editor.format_state::<State>()?.label_edit.as_ref()?;
        let all = format!("{}{}", edit.text, edit.marked.clone().unwrap_or_default());
        let (start, end) = (char_of_utf16(&all, range.start), char_of_utf16(&all, range.end));
        let head: String = all.chars().take(start).collect();
        let part: String = all.chars().skip(start).take(end.saturating_sub(start)).collect();
        *adjusted = Some(utf16_len(&head)..utf16_len(&head) + utf16_len(&part));
        Some(part)
    }

    fn selected_text_range(editor: &mut BaseEditor, _: bool, _: &mut Window, _: &mut Context<BaseEditor>) -> Option<UTF16Selection> {
        let edit = editor.format_state::<State>()?.label_edit.as_ref()?;
        let at = utf16_len(&edit.text) + edit.marked.as_deref().map_or(0, utf16_len);
        Some(UTF16Selection { range: at..at, reversed: false })
    }

    fn marked_text_range(editor: &mut BaseEditor, _: &mut Window, _: &mut Context<BaseEditor>) -> Option<std::ops::Range<usize>> {
        let edit = editor.format_state::<State>()?.label_edit.as_ref()?;
        let marked = edit.marked.as_deref()?;
        let start = utf16_len(&edit.text);
        Some(start..start + utf16_len(marked))
    }

    fn unmark_text(editor: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) {
        if let Some(edit) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.as_mut()) {
            if let Some(marked) = edit.marked.take() {
                edit.text.push_str(&marked);
            }
        }
        cx.notify();
    }

    fn marked_text(editor: &BaseEditor) -> Option<String> {
        editor.format_state::<State>()?.label_edit.as_ref()?.marked.clone()
    }

    fn replace_text_in_range(editor: &mut BaseEditor, range: Option<std::ops::Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<BaseEditor>) {
        if let Some(edit) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.as_mut()) {
            edit.marked = None;
            match range {
                Some(range) => {
                    let (start, end) = (char_of_utf16(&edit.text, range.start), char_of_utf16(&edit.text, range.end));
                    let head: String = edit.text.chars().take(start).collect();
                    let tail: String = edit.text.chars().skip(end.max(start)).collect();
                    edit.text = format!("{head}{text}{tail}");
                }
                None => edit.text.push_str(text),
            }
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(editor: &mut BaseEditor, _range: Option<std::ops::Range<usize>>, text: &str, _selected: Option<std::ops::Range<usize>>, _: &mut Window, cx: &mut Context<BaseEditor>) {
        if let Some(edit) = editor.format_state_mut::<State>().and_then(|s| s.label_edit.as_mut()) {
            edit.marked = (!text.is_empty()).then(|| text.to_string());
        }
        cx.notify();
    }

    fn render_body(editor: &mut BaseEditor, _window: &mut Window, cx: &mut Context<BaseEditor>) -> AnyElement {
        let Some(state) = editor.format_state::<State>() else { return div().size_full().into_any_element() };
        let (selection, auto_connect, new_fill, canvas_cell, picture_cache) = (state.selection, state.auto_connect, state.fill, state.canvas.clone(), state.picture_cache.clone());
        let (tool, connecting) = (state.tool, state.connecting);
        let mut shown = (*shown_diagram(editor)).clone();
        // A label being typed shows as typed (with the composing text and a caret).
        if let Some(edit) = editor.format_state::<State>().and_then(|s| s.label_edit.clone()) {
            let text = format!("{}{}|", edit.text, edit.marked.unwrap_or_default());
            if let Some(shape) = shown.shapes.iter_mut().find(|s| s.id == edit.id) {
                shape.label = text;
            }
        }
        let diagram = Arc::new(shown);
        let scale = scale_of(editor);
        let workspace = editor.workspace_bounds.map(|b| b.size).unwrap_or(size(px(1200.0), px(800.0)));
        let content = Self::workspace_content(editor, workspace);
        let theme = cx.theme().clone();
        let page_origin = content.slide_origin;
        let (page_w, page_h) = (diagram.page.0 as f32 * scale, diagram.page.1 as f32 * scale);
        let paint_diagram = diagram.clone();
        let accent = theme.primary;
        let guide = diagram.shapes.is_empty();

        // The labels, over the page.
        let labels: Vec<AnyElement> = diagram
            .shapes
            .iter()
            .filter(|s| !s.label.is_empty())
            .map(|s| {
                // The colour is the shape's (its Character Color: black unless it was given another; the stencils give their shapes white).
                let [r, g, b] = s.text_color;
                div()
                    .absolute()
                    .left(page_origin.x + px(s.x as f32 * scale))
                    .top(page_origin.y + px(s.y as f32 * scale))
                    .w(px(s.width as f32 * scale))
                    .h(px(s.height as f32 * scale))
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .text_color(rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)))
                    .text_size(px(12.0 * scale * 0.75))
                    .child(s.label.clone())
                    .into_any_element()
            })
            .collect();

        let page = div()
            .relative()
            .flex_none()
            .w(content.size.width)
            .h(content.size.height)
            .id("vsdx-page")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                    // The press takes the keyboard (as the shell's workspace does), so that the keys of the app's table (⌘Z, ⌘+) reach the window.
                    editor.focus_handle.focus(window, cx);
                    let Some((left, top)) = editor.format_state::<State>().map(|s| *s.canvas.lock().expect("canvas lock")) else { return };
                    let scale = scale_of(editor);
                    let (x, y) = (f64::from((f32::from(event.position.x) - left) / scale), f64::from((f32::from(event.position.y) - top) / scale));
                    press(editor, x, y, cx);
                    // A double click on a shape: type its label.
                    if event.click_count == 2 && editor.format_state::<State>().is_some_and(|s| s.tool == Tool::Select) {
                        if let Some(id) = shape_at(&diagram_of(editor), x, y) {
                            if let Some(state) = editor.format_state_mut::<State>() {
                                state.drag = None;
                            }
                            begin_label_edit(editor, id, cx);
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(|editor, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) || editor.format_state::<State>().is_none_or(|s| s.drag.is_none() && s.connecting.is_none()) {
                    return;
                }
                let Some((left, top)) = editor.format_state::<State>().map(|s| *s.canvas.lock().expect("canvas lock")) else { return };
                let scale = scale_of(editor);
                drag_to(editor, f64::from((f32::from(event.position.x) - left) / scale), f64::from((f32::from(event.position.y) - top) / scale), cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|editor, _: &MouseUpEvent, _, cx| release(editor, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|editor, _: &MouseUpEvent, _, cx| release(editor, cx)))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
                        let origin = point(bounds.origin.x + page_origin.x, bounds.origin.y + page_origin.y);
                        *canvas_cell.lock().expect("canvas lock") = (f32::from(origin.x), f32::from(origin.y));
                        window.paint_quad(fill(Bounds { origin, size: size(px(page_w), px(page_h)) }, rgb(0xffffff)).border_widths(px(1.0)).border_color(hsla(0.0, 0.0, 0.0, 0.14)));
                        for c in &paint_diagram.connectors {
                            paint_connector(window, origin, scale, &paint_diagram, c, rgb(0x444444).into());
                        }
                        for shape in &paint_diagram.shapes {
                            let selected = selection == Some(shape.id);
                            if let Some(pic) = &shape.picture {
                                let key = Arc::as_ptr(&pic.bytes) as *const u8 as usize;
                                let decoded = {
                                    let mut cache = picture_cache.lock().expect("picture cache lock");
                                    cache.get(&key).cloned().or_else(|| {
                                        let img = ibis_office_shell::shape_items::decode_diagram_render_image(pic.format, &pic.bytes)?;
                                        cache.insert(key, img.clone());
                                        Some(img)
                                    })
                                };
                                let dest = Bounds {
                                    origin: point(origin.x + px(shape.x as f32 * scale), origin.y + px(shape.y as f32 * scale)),
                                    size: size(px(shape.width as f32 * scale), px(shape.height as f32 * scale)),
                                };
                                if let Some(img) = decoded {
                                    let _ = body_picture::paint(window, dest, dest, Corners::default(), img, 0, false);
                                }
                                if selected {
                                    let points = outline(shape);
                                    paint_polygon(window, origin, scale, &points, None, Some((accent, 2.5)));
                                }
                            } else {
                                let points = outline(shape);
                                paint_polygon(window, origin, scale, &points, Some(hsla_of(shape.fill)), Some((if selected { accent } else { hsla_of(line_color(shape.fill)) }, if selected { 2.5 } else { 1.0 })));
                            }
                        }
                        // The connector being drawn: from its side of the shape to the pointer.
                        if let Some(c) = connecting {
                            if let Some(shape) = paint_diagram.shape(c.from.0) {
                                let p = shape.connection_point(c.from.1);
                                let at = |t: (f64, f64)| point(origin.x + px(t.0 as f32 * scale), origin.y + px(t.1 as f32 * scale));
                                let mut line = PathBuilder::stroke(px(1.5));
                                line.move_to(at(p));
                                line.line_to(at(c.at));
                                if let Ok(line) = line.build() {
                                    window.paint_path(line, accent);
                                }
                            }
                        }
                        // The size handles of the selected shape.
                        if let Some(shape) = selection.and_then(|id| paint_diagram.shape(id)) {
                            let half = px(ibis_office_shell::touch_mode::control_size(HANDLE_PX) / 2.0 * 0.6);
                            for (_, hx, hy) in handles(shape) {
                                let centre = point(origin.x + px(hx as f32 * scale), origin.y + px(hy as f32 * scale));
                                window.paint_quad(fill(Bounds { origin: point(centre.x - half, centre.y - half), size: size(half * 2.0, half * 2.0) }, rgb(0xffffff)).border_widths(px(1.5)).border_color(accent));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(labels)
            .when(guide, |d| {
                d.child(
                    v_flex()
                        .absolute()
                        .left(page_origin.x + px(page_w * 0.5 - 190.0))
                        .top(page_origin.y + px(page_h * 0.5 - 60.0))
                        .w(px(380.0))
                        .gap_2()
                        .p_4()
                        .rounded_lg()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(text("vsdx.guide.title")))
                        .child(div().text_sm().child(text("vsdx.guide.step1")))
                        .child(div().text_sm().child(text("vsdx.guide.step2")))
                        .child(div().text_sm().child(text("vsdx.guide.step3"))),
                )
            });

        let entity = cx.entity();
        // The body is a child of the shell's column: it takes what is left (`size_full` would be a height of nothing there, and the page, overflowing, would take no pointer).
        h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_stretch()
            .child(palette(auto_connect, new_fill, tool, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .bg(rgb(0xf2f3f5))
                    .child(div().id("vsdx-workspace-scroll").track_focus(&editor.focus_handle).size_full().overflow_scroll().track_scroll(&editor.workspace_scroll).child(page))
                    // What the shell asks of the workspace (where the page is, the zoom) is measured from where this area is.
                    .child(ibis_office_shell::editor::bounds_observer(move |bounds, window, cx| {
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
                    })),
            )
            .into_any_element()
    }
}

fn outer_contexts(_state: &ContextState) -> Vec<ContextMenu> {
    Vec::new()
}

/// The stencil palette: the six shapes, the auto-connect switch, the quick colours, the starter templates.
fn palette(auto_connect: bool, fill: Option<u32>, tool: Tool, cx: &mut Context<BaseEditor>) -> AnyElement {
    use ibis_office_shell::chrome::{action_button, checkbox_button, radio_button, section_heading};
    let theme = cx.theme().clone();
    let mut shapes = v_flex().gap_1p5();
    for pair in STENCILS.chunks(2) {
        let mut row = h_flex().gap_1p5().w_full();
        for item in pair {
            row = row.child(stencil_tile(item, fill, cx));
        }
        shapes = shapes.child(row);
    }
    let colors = h_flex().gap_1p5().children(stencil::QUICK_COLORS.iter().map(|(id, color)| {
        let color = *color;
        let selected = fill == Some(color);
        div()
            .id(*id)
            .size(px(22.0))
            .rounded_full()
            .bg(rgb(color))
            .border_2()
            .border_color(if selected { theme.primary } else { hsla(0.0, 0.0, 0.0, 0.12) })
            .cursor_pointer()
            .on_click(cx.listener(move |editor, _, _, cx| quick_color(editor, color, cx)))
            .relative()
            .child(probe(*id))
    }));
    v_flex()
        .id("vsdx-palette")
        .relative()
        .child(probe("vsdx-palette"))
        .overflow_y_scroll()
        .w(px(PALETTE_WIDTH_PX))
        .flex_none()
        .h_full()
        .gap_3()
        .p_3()
        .border_r_1()
        .border_color(theme.sidebar_border)
        .bg(theme.sidebar)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(text("vsdx.stencil.title")))
        .child(div().text_xs().text_color(theme.muted_foreground).child(text("vsdx.stencil.subtitle")))
        .child(section_heading(text("vsdx.stencil.section.shapes")))
        .child(shapes)
        .child(ibis_office_shell::chrome::checkbox_row("", vec![(checkbox_button("vsdx-auto-connect-toggle", text("vsdx.stencil.auto-connect"), auto_connect, false, cx.listener(|editor, _, _, cx| {
            if let Some(state) = editor.format_state_mut::<State>() {
                state.auto_connect = !state.auto_connect;
            }
            cx.notify();
        }))).into_any_element()]))
        .child(section_heading(text("vsdx.stencil.section.connectors")))
        .child(ibis_office_shell::chrome::radio_group_row("", [
            ("vsdx-tool-select", "vsdx.stencil.tool.select", Tool::Select),
            ("vsdx-tool-arrow", "vsdx.stencil.tool.arrow", Tool::Connect((false, true))),
            ("vsdx-tool-double-arrow", "vsdx.stencil.tool.double-arrow", Tool::Connect((true, true))),
            ("vsdx-tool-line", "vsdx.stencil.tool.line", Tool::Connect((false, false))),
        ].map(|(id, key, this)| radio_button(id, tool == this, false, text(key), cx.listener(move |editor, _, _, cx| set_tool(editor, this, cx))))))
        .child(section_heading(text("vsdx.stencil.section.page")))
        .child(action_button("vsdx-page-setup").label(text("vsdx.page-setup.open")).on_click(cx.listener(|editor, _, _, cx| open_page_setup(editor, cx))))
        .child(section_heading(text("vsdx.stencil.section.colors")))
        .child(colors)
        .child(section_heading(text("vsdx.stencil.section.templates")))
        .child(action_button("vsdx-template-basic").label(text("vsdx.template.basic-flow")).on_click(cx.listener(|editor, _, _, cx| place_template(editor, stencil::Template::BasicFlow, cx))))
        .child(action_button("vsdx-template-decision").label(text("vsdx.template.decision-flow")).on_click(cx.listener(|editor, _, _, cx| place_template(editor, stencil::Template::DecisionFlow, cx))))
        .into_any_element()
}

fn stencil_tile(item: &'static StencilItem, fill: Option<u32>, cx: &mut Context<BaseEditor>) -> AnyElement {
    let theme = cx.theme().clone();
    let id = item.id;
    let shape = preview(item, preview_scale(&STENCILS));
    let colour = stencil::rgb(fill.unwrap_or(item.color));
    v_flex()
        .id(id)
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_center()
        .gap_1()
        .px_1p5()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(theme.sidebar_border)
        .bg(theme.background)
        .hover(|s| s.bg(theme.accent).border_color(theme.primary))
        .cursor_pointer()
        .on_click(cx.listener(move |editor, _, _, cx| place_stencil(editor, id, cx)))
        .relative()
        .child(probe(id))
        .child(
            // The shape the stencil places, as the page draws it (its outline, fill and line), at the palette's one scale.
            div()
                .relative()
                .flex_none()
                .w(px(PREVIEW_BOX.0))
                .h(px(PREVIEW_BOX.1))
                .child(
                    canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window: &mut Window, _| {
                        let origin = point(bounds.origin.x + px(shape.offset.0), bounds.origin.y + px(shape.offset.1));
                        paint_polygon(window, origin, shape.scale, &shape.points, Some(hsla_of(colour)), Some((hsla_of(line_color(colour)), 1.0)));
                    })
                    .absolute()
                    .inset_0(),
                )
                .child(probe(format!("{id}#preview"))),
        )
        .child(div().relative().text_xs().text_color(theme.foreground).truncate().child(text(item.label_key)).child(probe(format!("{id}#label"))))
        .into_any_element()
}

/// For the scenario tests (#292 F16): a child that records the bounds of its (relative) parent under `key` (a tile `<id>`, its preview box `<id>#preview`, its name `<id>#label`,
/// a quick colour, the palette), and for the browser test build (`web-test`, F16-30). Nothing in the other builds.
fn probe(key: impl Into<String>) -> AnyElement {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    {
        let key = key.into();
        canvas(|_, _, _| (), move |b, _, _, _| ibis_office_shell::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0().into_any_element()
    }
    #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
    {
        let _ = key.into();
        div().into_any_element()
    }
}

