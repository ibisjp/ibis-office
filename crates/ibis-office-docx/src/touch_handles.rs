// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The handles at the two ends of a text selection, for a touch screen (GitHub issue #330, K0116: one finger scrolls the page, so the range of a selection is widened by these),
//! as an iOS text area has them: a bar along the line at the left edge of the selection's start with a knob **above** it, a bar at the right edge of its end with a knob **below** it.
//! A finger that goes down on a knob (within `reach` pixels: 22, 44 across, as Apple's guide asks of a touch target) is the page's mouse with the shift key held: the selection's other end stays
//! where it is (it is made the anchor) and the dragged end follows the finger, as the line the bar is on, not the finger's own place, says (the knob is held off the line it belongs to).
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::touch_handle_art::Bar;
use gpui_kit::*;
use ibis_doc_model::FlowPos;

/// One handle: whether it is at the selection's start, where its knob's middle is, and where the line it belongs to has its middle, in window pixels.
pub(crate) struct Handle {
    pub is_start: bool,
    pub knob: Point<Pixels>,
    pub line: Point<Pixels>,
    pub pos: FlowPos,
}

#[ibis_office_macros::editor_ext(TouchHandles)]
impl BaseEditor {
    /// The bar of the handle at `pos` on its page, in the page's pixels (`k` pixels to a point): level along a horizontal line, with the knob above the start's bar and below the end's; across the
    /// column of a vertical line (the line is a column: the bar crosses it, the start's knob off its right end, the end's off its left, as the lines of vertical writing go from the right).
    fn handle_bar(&self, lines: &[crate::editing::LineGeom], is_start: bool, pos: FlowPos, k: f32) -> Option<(usize, Bar)> {
        let line = Self::line_of(lines, pos)?;
        let (page, x, y, h) = self.caret_box(lines, pos)?;
        let bar = if line.vertical {
            let (right, left) = ((x + h) * k, x * k);
            // The lines of vertical writing go from the right, a `btLr` cell's from the left (its text's top is the left).
            let (top, bottom) = if line.up() { (left, right) } else { (right, left) };
            if is_start { Bar { a: (top, y * k), b: (bottom, y * k) } } else { Bar { a: (bottom, y * k), b: (top, y * k) } }
        } else {
            Bar::level(is_start, x * k, y * k, (y + h) * k)
        };
        Some((page, bar))
    }

    /// The two handles of the text selection, when there is one (a range of at least a character, not a selected shape or a box being edited), in horizontal lines and in vertical ones.
    pub(crate) fn touch_selection_handles(&self) -> Vec<Handle> {
        if !self.is_touch_device() || (self.doc_state().is_none() || self.shape_is_selected() || self.doc_state().is_some_and(|s| s.box_edit.is_some())) {
            return Vec::new();
        }
        let Some((start, end)) = self.ordered_selection().filter(|(a, b)| a != b) else { return Vec::new() };
        let lines = self.flow_lines_arc();
        let mut out = Vec::new();
        for (is_start, pos) in [(true, start), (false, end)] {
            let Some((page, _, _, _)) = self.caret_box(&lines, pos) else { return Vec::new() };
            let Some((origin, k)) = self.page_origin_pane(page, false) else { return Vec::new() };
            let Some((_, bar)) = self.handle_bar(&lines, is_start, pos, k) else { return Vec::new() };
            let (knob, line) = (bar.knob(), bar.middle());
            out.push(Handle { is_start, knob: point(origin.x + px(knob.0), origin.y + px(knob.1)), line: point(origin.x + px(line.0), origin.y + px(line.1)), pos });
        }
        out
    }

    /// The knobs, drawn on page `index` (`k` pixels to a point), as elements of the page.
    pub(crate) fn touch_handle_elements(&self, index: usize, k: f32) -> Vec<AnyElement> {
        let Some((start, end)) = self.ordered_selection().filter(|(a, b)| a != b) else { return Vec::new() };
        if !self.is_touch_device() || (self.doc_state().is_none() || self.shape_is_selected() || self.doc_state().is_some_and(|s| s.box_edit.is_some())) {
            return Vec::new();
        }
        let lines = self.flow_lines_arc();
        let mut out = Vec::new();
        for (is_start, pos) in [(true, start), (false, end)] {
            let Some((page, bar)) = self.handle_bar(&lines, is_start, pos, k) else { continue };
            if page != index {
                continue;
            }
            out.push(crate::shell::touch_handle_art::element(bar, hsla(0.58, 0.9, 0.5, 1.0)));
        }
        out
    }

    /// A finger that goes down at `position`: when it is on a handle (within `reach` pixels of its knob), the handle is taken: the selection's other end becomes the anchor and
    /// this one the caret, and the answer is how far the finger's place is from the line the knob belongs to (the drag is sent at the line's place).
    pub(crate) fn touch_grab_selection_handle(&mut self, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        let handles = self.touch_selection_handles();
        let near = |h: &Handle| {
            let (dx, dy) = (f32::from(position.x - h.knob.x), f32::from(position.y - h.knob.y));
            (dx * dx + dy * dy).sqrt() <= reach
        };
        let grabbed = handles.iter().filter(|h| near(h)).min_by(|a, b| {
            let d = |h: &Handle| (f32::from(position.x - h.knob.x)).powi(2) + (f32::from(position.y - h.knob.y)).powi(2);
            d(a).total_cmp(&d(b))
        })?;
        let other = handles.iter().find(|h| h.is_start != grabbed.is_start)?;
        let (anchor, caret) = (other.pos, grabbed.pos);
        if let Some(state) = self.doc_state_mut() {
            state.anchor = Some(anchor);
            state.caret = Some(caret);
        }
        Some(point(grabbed.line.x - position.x, grabbed.line.y - position.y))
    }
}
