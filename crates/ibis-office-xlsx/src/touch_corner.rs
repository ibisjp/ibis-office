// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The knob at the bottom right corner of the selected cells, for a touch screen (GitHub issue #330: one finger scrolls the sheet, so the range of cells is widened by this, as in
//! Excel's phone version): a finger that goes down on it (within a finger's reach) is the sheet's mouse with the shift key held, from the range's first cell, so that the range
//! follows the finger as the cell under the line it is held below says.
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use gpui_kit::*;

/// The diameter of the knob, in pixels.
const KNOB: f32 = 14.0;

#[ibis_office_macros::editor_ext(TouchCorner)]
impl BaseEditor {
    /// Where the corner of the selected range is in the window (the middle of the knob), and the middle of the range's last cell, when a worksheet's cells are selected on a touch screen.
    pub(crate) fn touch_corner(&self) -> Option<(Point<Pixels>, Point<Pixels>)> {
        if !self.is_touch_device() || self.editing.is_some() || self.cell_edit().is_some() || self.selected_sheet_shape().is_some() {
            return None;
        }
        let range = self.selected_range()?;
        let last = self.cell_center(range.last_column, range.last_row)?;
        let after = self.cell_center(range.last_column + 1, range.last_row + 1)?;
        Some((point((last.x + after.x) / 2.0, (last.y + after.y) / 2.0), last))
    }

    /// The knob, over the sheet (`scale` pixels to an EMU of the sheet).
    pub(crate) fn touch_corner_element(&self, scale: f32) -> Option<AnyElement> {
        if !self.is_touch_device() || self.editing.is_some() || self.cell_edit().is_some() || self.selected_sheet_shape().is_some() {
            return None;
        }
        let range = self.selected_range()?;
        let (shape, sheet) = self.current_sheet()?;
        let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
        let at = |offsets: &[i64], i: u32, default: i64| {
            if (i as usize) < offsets.len() {
                offsets[i as usize]
            } else {
                offsets.last().copied().unwrap_or(0) + (i as usize - offsets.len().saturating_sub(1)) as i64 * default.max(1)
            }
        };
        let x = (shape.frame.x + at(&xs, range.last_column + 1, sheet.default_column)) as f32 * scale;
        let y = (shape.frame.y + at(&ys, range.last_row + 1, sheet.default_row)) as f32 * scale;
        Some(div().absolute().left(px(x - KNOB / 2.0)).top(px(y - KNOB / 2.0)).w(px(KNOB)).h(px(KNOB)).rounded_full().bg(hsla(0.58, 0.9, 0.5, 1.0)).border_2().border_color(hsla(0.0, 0.0, 1.0, 1.0)).into_any_element())
    }

    /// A finger that goes down at `position`: when it is on the corner knob (within `reach` pixels), the range's first cell becomes the selected cell and its last the other end
    /// (the drag widens the range from the first cell), and the answer is how far the finger's place is from the middle of the last cell (the drag is sent at the cell's place).
    pub(crate) fn touch_grab_corner(&mut self, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        let (corner, last) = self.touch_corner()?;
        let (dx, dy) = (f32::from(position.x - corner.x), f32::from(position.y - corner.y));
        if (dx * dx + dy * dy).sqrt() > reach {
            return None;
        }
        let range = self.selected_range()?;
        let slide = self.current_slide;
        if let Some(state) = self.sheet_state_mut() {
            state.cells.insert(slide, (range.first_column, range.first_row));
            state.cell_ends.insert(slide, (range.last_column, range.last_row));
        }
        Some(point(last.x - position.x, last.y - position.y))
    }
}
