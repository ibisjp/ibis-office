// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The handles at the ends of the selected text of a cell being edited, for a touch screen (K0116): the shell draws them (`touch_text_handles.rs`, as for a slide's text) from
//! the ends this says, and a finger on a knob widens the selection from the other end as the sheet's mouse with the shift key held does (`press_in_cell_text`).
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use gpui_kit::*;

#[ibis_office_macros::editor_ext(TouchCellHandles)]
impl BaseEditor {
    /// The two ends of the selected text of the cell being edited: (is the start, x, top, bottom) in window pixels. None while an input method composes, with no range, or when the text
    /// has not been painted yet (the formula bar's text is not given handles: its line is the bar's).
    pub(crate) fn touch_cell_text_ends(&self) -> Vec<(bool, f32, f32, f32)> {
        if !self.is_touch_device() {
            return Vec::new();
        }
        let Some(edit) = self.cell_edit().filter(|e| e.marked.is_none() && e.note.is_none()) else { return Vec::new() };
        let Some(range) = edit.selection() else { return Vec::new() };
        let (Some(rect), Some(layout)) = (edit.rect.get(), edit.layout.borrow().clone()) else { return Vec::new() };
        let scroll = edit.scroll_y.get();
        [(true, range.start), (false, range.end)]
            .into_iter()
            .filter_map(|(is_start, at)| {
                let b = crate::cell_edit::byte_at(&edit.text, at);
                let line = layout.lines.get(layout.line_of(b))?;
                let x = f32::from(rect.origin.x) + line.x_at(b);
                let top = f32::from(rect.origin.y) + line.baseline - line.ascent - scroll;
                let bottom = f32::from(rect.origin.y) + line.baseline + line.descent - scroll;
                Some((is_start, x, top, bottom))
            })
            .collect()
    }

    /// A finger that goes down at `position`: when it is within `reach` pixels of a knob of the cell's text, that end is taken (the other becomes the anchor), and the answer is how far the
    /// finger's place is from the middle of its line (the drag is sent at the line's place, the shift key held).
    pub(crate) fn touch_grab_cell_text_handle(&mut self, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        let ends = self.touch_cell_text_ends();
        let knob = |(is_start, x, top, bottom): (bool, f32, f32, f32)| (x, if is_start { top - 6.0 } else { bottom + 6.0 }, (top + bottom) / 2.0);
        let d = |e: &(bool, f32, f32, f32)| {
            let (x, y, _) = knob(*e);
            (f32::from(position.x) - x).powi(2) + (f32::from(position.y) - y).powi(2)
        };
        let grabbed = *ends.iter().filter(|e| d(e).sqrt() <= reach).min_by(|a, b| d(a).total_cmp(&d(b)))?;
        let range = self.cell_edit()?.selection()?;
        let (anchor, caret) = if grabbed.0 { (range.end, range.start) } else { (range.start, range.end) };
        let edit = self.cell_edit_mut()?;
        edit.anchor = Some(anchor);
        edit.caret = caret;
        let (x, _, middle) = knob(grabbed);
        Some(point(px(x) - position.x, px(middle) - position.y))
    }
}
