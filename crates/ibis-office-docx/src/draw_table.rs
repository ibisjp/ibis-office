// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 罫線を引いて表を作成 (DOCX-TABLE-002, Word's 挿入 > 表 > 罫線を引く): with the mode on, dragging a box on the page makes
//! a table of one cell as wide and as tall as the box, where the drag began; more cells are made of it by splitting.

use gpui_kit::*;
use ibis_doc_model::{FlowCommand, FlowPos, RowHeight, TableEdit};

use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// A box being drawn: its page, where it began and where the mouse is (points of the page), plus the raw window pixels when driven by pointer events.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawBox {
    pub(crate) page: usize,
    pub(crate) start: (f32, f32),
    pub(crate) now: (f32, f32),
    pub(crate) pixels: Option<(Point<Pixels>, Point<Pixels>)>,
}

impl DrawKind {
    /// The shell's insert mode that stands for this kind.
    pub(crate) fn tool(self) -> crate::shell::editor::Tool {
        use crate::shell::shape_items::{ArrowKind, LineKind};
        let arrow = |on: bool| if on { ArrowKind::Single } else { ArrowKind::None };
        match self {
            DrawKind::Shape(preset) => crate::shell::editor::Tool::Shape(preset),
            DrawKind::TextBox => crate::shell::editor::Tool::TextBox,
            DrawKind::Line { arrow: a } => crate::shell::editor::Tool::Line { kind: LineKind::Straight, arrow: arrow(a) },
            DrawKind::Connector { curved, arrow: a } => crate::shell::editor::Tool::Line { kind: if curved { LineKind::Curved } else { LineKind::Bent }, arrow: arrow(a) },
        }
    }

    /// The kind an insert mode of the shell is, `None` for none or one the document does not draw (a freehand line).
    pub(crate) fn of_tool(tool: crate::shell::editor::Tool) -> Option<DrawKind> {
        use crate::shell::editor::Tool;
        use crate::shell::shape_items::{ArrowKind, LineKind};
        match tool {
            Tool::Select => None,
            Tool::TextBox => Some(DrawKind::TextBox),
            Tool::Shape(preset) => Some(DrawKind::Shape(preset)),
            Tool::Line { kind: LineKind::Freehand, .. } => None,
            Tool::Line { kind: LineKind::Straight, arrow } => Some(DrawKind::Line { arrow: arrow != ArrowKind::None }),
            Tool::Line { kind, arrow } => Some(DrawKind::Connector { curved: kind == LineKind::Curved, arrow: arrow != ArrowKind::None }),
        }
    }
}

/// What the box being drawn becomes besides a table: a shape of a preset geometry, or a line (DOCX-IMAGE-011).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawKind {
    Shape(&'static str),
    /// A text box (挿入 > テキスト ボックス): the same cross, drag and release as a shape (K0142), its text edited once it is placed.
    TextBox,
    Line { arrow: bool },
    /// An elbow (`bentConnector3`) or curved (`curvedConnector3`) connector, with an arrow at its end or not.
    Connector { curved: bool, arrow: bool },
}

/// The smallest box that makes a table (points).
const MIN_SIZE: (f32, f32) = (24.0, 12.0);

#[ibis_office_macros::editor_ext(DrawTable)]
impl BaseEditor {
    /// 挿入 > 罫線を引いて表を作成: the mode on or off.
    pub(crate) fn toggle_draw_table(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.draw_table_mode = !state.draw_table_mode;
            state.draw_box = None;
        }
        cx.notify();
    }

    /// 挿入 > 図形: the next drag on the page draws this shape (a click puts it at its usual size).
    pub(crate) fn arm_draw_shape(&mut self, kind: DrawKind, cx: &mut Context<Self>) {
        // The insert mode is the shell's `BaseEditor::tool`, the one of the three screens (K0142).
        self.tool = kind.tool();
        if let Some(state) = self.doc_state_mut() {
            state.draw_table_mode = false;
            state.draw_box = None;
        }
        cx.notify();
    }

    /// The shape the insert mode is armed with (`BaseEditor::tool`), if it is.
    pub fn armed_kind(&self) -> Option<DrawKind> {
        DrawKind::of_tool(self.tool)
    }

    /// The armed shape, and the mode is over.
    fn take_armed_kind(&mut self) -> Option<DrawKind> {
        let kind = self.armed_kind();
        self.tool = crate::shell::editor::Tool::Select;
        kind
    }

    /// The mouse went down on the page with the mode on. Whether it began a box.
    pub(crate) fn begin_draw_table(&mut self, page: usize, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        self.begin_draw_table_at(page, x, y, None, cx)
    }

    pub(crate) fn begin_draw_table_at(&mut self, page: usize, x: f32, y: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) -> bool {
        if !self.doc_state().is_some_and(|s| s.draw_table_mode) && self.armed_kind().is_none() {
            return false;
        }
        if let Some(state) = self.doc_state_mut() {
            state.draw_box = Some(DrawBox { page, start: (x, y), now: (x, y), pixels: at.map(|p| (p, p)) });
        }
        cx.notify();
        true
    }

    pub(crate) fn drag_draw_table(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.drag_draw_table_at(x, y, None, cx);
    }

    pub(crate) fn drag_draw_table_at(&mut self, x: f32, y: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if let Some(b) = self.doc_state_mut().and_then(|s| s.draw_box.as_mut()) {
            b.now = (x, y);
            if let (Some((_, now_px)), Some(p)) = (b.pixels.as_mut(), at) {
                *now_px = p;
            }
            cx.notify();
        }
    }

    /// The mouse went up: a box big enough becomes a table of one cell (one step of undo), the mode off.
    pub(crate) fn end_draw_table(&mut self, cx: &mut Context<Self>) {
        self.end_draw_table_with(None, cx);
    }

    /// `end_draw_table`, with the window a text box needs to be edited as soon as it is placed.
    pub(crate) fn end_draw_table_with(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(b) = self.doc_state_mut().and_then(|s| s.draw_box.take()) else { return };
        let (w, h) = ((b.now.0 - b.start.0).abs(), (b.now.1 - b.start.1).abs());
        if let Some(kind) = self.take_armed_kind() {
            self.finish_draw_shape(kind, b, window, cx);
            return;
        }
        if w < MIN_SIZE.0 || h < MIN_SIZE.1 {
            cx.notify();
            return;
        }
        let (x, y) = (b.start.0.min(b.now.0), b.start.1.min(b.now.1));
        let Some(at) = self.position_at(b.page, x, y) else { return };
        let Some(doc) = self.flow() else { return };
        let first = doc.new_id();
        let emu = |v: f32| (v * 12_700.0) as i64;
        let mut commands = vec![FlowCommand::InsertTable { at, rows: 1, columns: 1, width: emu(w) }, FlowCommand::EditTable { table: first, edit: TableEdit::RowHeight { row: 0, height: RowHeight::AtLeast(emu(h)) } }];
        commands.extend(self.tracked_new_table(first, 1));
        let ok = self.run_flow(commands, cx);
        if let Some(state) = self.doc_state_mut() {
            state.draw_table_mode = false;
        }
        if ok && self.flow().is_some_and(|d| ibis_doc_model::flow_command::paragraph(d, first + 2).is_some()) {
            self.set_caret(FlowPos::new(first + 2, 0), false, cx);
        }
        cx.notify();
    }

    /// The mouse went up with a shape armed: dragged, the shape takes the box (placed from the top left of the page); a click
    /// puts it at its usual size at the clicked place. One step of undo; the shape is selected.
    /// The shape of `kind` at its usual size at the caret (a click with the mode on, or Enter).
    fn insert_default_at_caret(&mut self, kind: DrawKind, window: Option<&mut Window>, cx: &mut Context<Self>) {
        match kind {
            DrawKind::Shape(preset) => self.doc_insert_shape(preset, cx),
            DrawKind::TextBox => self.insert_text_box_at_caret(None, window, cx),
            DrawKind::Line { arrow } => self.doc_insert_connector(None, arrow, cx),
            DrawKind::Connector { curved, arrow } => self.doc_insert_connector(Some(if curved { "curvedConnector3" } else { "bentConnector3" }), arrow, cx),
        }
    }

    /// Esc with an insert mode on and nothing being dragged (K0142 C4): the mode is over, nothing is placed. Whether the key was taken.
    pub(crate) fn end_insert_mode(&mut self, cx: &mut Context<Self>) -> bool {
        let on = self.doc_state().is_some_and(|s| s.draw_table_mode) || self.armed_kind().is_some();
        self.tool = crate::shell::editor::Tool::Select;
        if on && let Some(state) = self.doc_state_mut() {
            state.draw_table_mode = false;
            state.draw_box = None;
        }
        if on {
            cx.notify();
        }
        on
    }

    fn finish_draw_shape(&mut self, kind: DrawKind, b: DrawBox, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let mut b = b;
        let Some(at) = self.position_at(b.page, b.start.0.min(b.now.0), b.start.1.min(b.now.1)) else { return };
        let emu = |v: f32| (v * 12_700.0).round() as i64;
        // A click or a drag inside the threshold of the three screens (`shape_gesture::moved` on raw window pixels avoids f32 pt round-trip loss at 96 dpi; #431).
        let dragged = match b.pixels {
            Some((start_px, now_px)) => crate::shell::shape_gesture::moved(start_px, now_px),
            None => {
                let k = self.page_origin(b.page).map_or(1.0, |(_, k)| k);
                (b.now.0 - b.start.0).abs() * k >= crate::shell::editor::DRAG_THRESHOLD || (b.now.1 - b.start.1).abs() * k >= crate::shell::editor::DRAG_THRESHOLD
            }
        };
        if !dragged {
            if matches!(kind, DrawKind::Line { .. } | DrawKind::Connector { .. }) {
                // A line by a click: the three screens' line from the clicked point (`shape_items::click_line_end`).
                let end = crate::shell::shape_items::click_line_end(ibis_doc_model::EmuPoint::new(emu(b.start.0), emu(b.start.1)));
                b.now = (end.x as f32 / 12_700.0, end.y as f32 / 12_700.0);
            } else {
                self.set_caret(at, false, cx);
                self.insert_default_at_caret(kind, window, cx);
                return;
            }
        }
        // Shift: a line flat, upright or at 45°, a shape as wide as tall, by the three screens' rules (`interaction::line_frame`, `drawn_frame`; #478).
        if dragged && self.shape_edit.shift {
            b.now = shift_drawn_end(kind, b.start, b.now);
        }
        let Some(at) = self.position_at(b.page, b.start.0.min(b.now.0), b.start.1.min(b.now.1)) else { return };
        let (w, h) = ((b.now.0 - b.start.0).abs(), (b.now.1 - b.start.1).abs());
        // A shape drawn is never smaller than the three screens' smallest side (`shape_items::SMALLEST_DRAWN_SIDE`).
        let side = |v: f32| emu(v).max(crate::shell::shape_items::SMALLEST_DRAWN_SIDE);
        let place = |insert: FlowCommand, size: ibis_doc_model::EmuSize, x: i64, y: i64| vec![insert, FlowCommand::SetShapePagePosition { at, size, x, y }];
        let commands = match kind {
            DrawKind::TextBox => {
                let size = ibis_doc_model::EmuSize::new(side(w), side(h));
                self.insert_text_box_at_caret(Some((size, emu(b.start.0.min(b.now.0)), emu(b.start.1.min(b.now.1)))), window, cx);
                return;
            }
            DrawKind::Shape(preset) => {
                let size = ibis_doc_model::EmuSize::new(side(w), side(h));
                let Some(insert) = Self::shape_command(preset, at, size, &ibis_formats::document_theme_colors(&self.presentation().theme_colors)) else { return };
                place(insert, size, emu(b.start.0.min(b.now.0)), emu(b.start.1.min(b.now.1)))
            }
            DrawKind::Line { arrow } | DrawKind::Connector { arrow, .. } => {
                let geometry = match kind {
                    DrawKind::Connector { curved, .. } => ibis_formats::preset_geometry(if curved { "curvedConnector3" } else { "bentConnector3" }),
                    _ => None,
                };
                // The ends meet the connection sites of shapes near them (8 points), and the connector is glued to those.
                let radius = emu(8.0);
                let (mut start, mut end) = ((emu(b.start.0), emu(b.start.1)), (emu(b.now.0), emu(b.now.1)));
                let mut glue = ibis_doc_model::Glue::default();
                if let Some(doc) = self.flow() {
                    if let Some((id, idx, p)) = ibis_doc_model::connector::nearest_site(doc, start.0, start.1, radius) {
                        glue.start = Some((id, idx));
                        start = p;
                    }
                    if let Some((id, idx, p)) = ibis_doc_model::connector::nearest_site(doc, end.0, end.1, radius) {
                        glue.end = Some((id, idx));
                        end = p;
                    }
                }
                let (frame, flip_h, flip_v) = ibis_doc_model::connector::frame_between(start, end);
                let size = ibis_doc_model::EmuSize::new(frame.width, frame.height);
                let insert = Self::connector_command(geometry, arrow, at, size, flip_h, flip_v, glue);
                place(insert, size, frame.x, frame.y)
            }
        };
        if self.run_flow(commands, cx) {
            self.set_caret(FlowPos::new(at.para, at.offset + 1), false, cx);
            self.select_shape(at, &[]);
        }
        cx.notify();
    }

    /// The box while it is drawn, on page `index` (`k` pixels to the point), in the look of the insert mode of the three screens
    /// (`shell::insert_band`).
    pub(crate) fn draw_table_overlay(&self, index: usize, k: f32, color: Hsla) -> Option<AnyElement> {
        let mut b = self.doc_state()?.draw_box.filter(|b| b.page == index)?;
        // The band is what the release will place: with Shift, as `finish_draw_shape` constrains it (#478).
        if self.shape_edit.shift && let Some(kind) = self.armed_kind() {
            b.now = shift_drawn_end(kind, b.start, b.now);
        }
        let (x, y) = (b.start.0.min(b.now.0), b.start.1.min(b.now.1));
        let (w, h) = ((b.now.0 - b.start.0).abs(), (b.now.1 - b.start.1).abs());
        Some(crate::shell::insert_band::band_element(Bounds::new(point(px(x * k), px(y * k)), size(px(w * k), px(h * k))), color))
    }
}

/// Where a shape drawn from `start` to `now` (points) ends with Shift: a line flat, upright or at 45°, a shape as wide as tall, by the three screens'
/// rules (`interaction::shift_line_end`, `drawn_frame`; #478). A connector keeps the pointer.
fn shift_drawn_end(kind: DrawKind, start: (f32, f32), now: (f32, f32)) -> (f32, f32) {
    let emu = |v: f32| (v * 12_700.0).round() as i64;
    let (a, z) = (ibis_doc_model::EmuPoint::new(emu(start.0), emu(start.1)), ibis_doc_model::EmuPoint::new(emu(now.0), emu(now.1)));
    let end = match kind {
        DrawKind::Line { .. } => {
            let (dx, dy) = crate::shell::interaction::shift_line_end(z.x - a.x, z.y - a.y);
            (a.x + dx, a.y + dy)
        }
        DrawKind::Shape(_) | DrawKind::TextBox => {
            let f = crate::shell::interaction::drawn_frame(a, z, true);
            (if z.x < a.x { a.x - f.width } else { a.x + f.width }, if z.y < a.y { a.y - f.height } else { a.y + f.height })
        }
        DrawKind::Connector { .. } => (z.x, z.y),
    };
    (end.0 as f32 / 12_700.0, end.1 as f32 / 12_700.0)
}
