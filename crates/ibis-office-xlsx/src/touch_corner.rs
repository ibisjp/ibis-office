// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The knobs at the bottom right and top left corners of the selected cells (K0165), for a touch screen (GitHub issue #330: one finger scrolls the sheet, so the range of cells is widened by this, as in
//! Excel's phone version): a finger that goes down on it (within a finger's reach) is the sheet's mouse with the shift key held, from the cell at the opposite corner, so that the range
//! follows the finger as the cell under the line it is held below says. One set of functions takes the corner (`Corner`): the place, the drawing and the grab are the same for both.
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use gpui_kit::*;

/// The diameter of the knob, in pixels.
const KNOB: f32 = 14.0;

/// A corner of the selected range that has a knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    BottomRight,
}

/// Both corners, in the order they are looked at.
pub(crate) const CORNERS: [Corner; 2] = [Corner::BottomRight, Corner::TopLeft];

impl Corner {
    /// The cell at this corner of `range`, and the cell at the opposite corner (the start of a drag from this knob).
    fn cells(self, range: &ibis_doc_model::CellRange) -> ((u32, u32), (u32, u32)) {
        let (first, last) = ((range.first_column, range.first_row), (range.last_column, range.last_row));
        match self {
            Self::TopLeft => (first, last),
            Self::BottomRight => (last, first),
        }
    }
}

/// Zoomed grid offsets and defaults for `sheet` at display `scale`, matching `sheet_view` and `render_cell_cursor` (#484, K0259).
fn zoomed_axes(sheet: &ibis_doc_model::Sheet, scale: f32) -> (std::sync::Arc<[i64]>, std::sync::Arc<[i64]>, i64, i64) {
    let zoom = super::sheet_view::screen_zoom_for_scale(scale);
    (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom), sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom))
}

/// Offset along `offsets` at index `i`, extrapolating with `default` past the stored entries.
fn axis_offset(offsets: &[i64], i: u32, default: i64) -> i64 {
    if (i as usize) < offsets.len() {
        offsets[i as usize]
    } else {
        offsets.last().copied().unwrap_or(0) + (i as usize - offsets.len().saturating_sub(1)) as i64 * default.max(1)
    }
}

#[ibis_office_macros::editor_ext(TouchCorner)]
impl BaseEditor {
    /// Whether the knobs are there: a worksheet's cells selected on a touch screen, no cell being edited, no shape selected.
    fn touch_knobs_shown(&self) -> bool {
        self.is_touch_device() && self.editing.is_none() && self.cell_edit().is_none() && self.selected_sheet_shape().is_none()
    }

    /// Where `corner` of the selected range is in the window (the middle of the knob), and the middle of the range's cell at that corner, when the knobs are there.
    pub(crate) fn touch_corner(&self, corner: Corner) -> Option<(Point<Pixels>, Point<Pixels>)> {
        if !self.touch_knobs_shown() {
            return None;
        }
        let range = self.selected_range()?;
        let ((column, row), _) = corner.cells(&range);
        if self.page_layout_shown() {
            let cell = self.cell_center(column, row)?;
            let next = self.cell_center(column + 1, row + 1)?;
            let half = point((next.x - cell.x) / 2.0, (next.y - cell.y) / 2.0);
            let at = match corner {
                Corner::BottomRight => point(cell.x + half.x, cell.y + half.y),
                Corner::TopLeft => point(cell.x - half.x, cell.y - half.y),
            };
            return Some((at, cell));
        }
        let layout = self.slide_layout()?;
        let (shape, sheet) = self.current_sheet()?;
        let (xs, ys, def_col, def_row) = zoomed_axes(sheet, layout.scale);
        let (edge_col, edge_row) = match corner {
            Corner::BottomRight => (range.last_column + 1, range.last_row + 1),
            Corner::TopLeft => (range.first_column, range.first_row),
        };
        let delta = self.workspace_content().map_or_else(|| self.main_pane_lead(), |c| self.cell_pane_delta(c, row, column));
        let corner_x = layout.turned_x(shape.frame.x + axis_offset(&xs, edge_col, def_col));
        let corner_y = shape.frame.y + axis_offset(&ys, edge_row, def_row);
        let cell_x = layout.turned_x(shape.frame.x + (axis_offset(&xs, column, def_col) + axis_offset(&xs, column + 1, def_col)) / 2);
        let cell_y = shape.frame.y + (axis_offset(&ys, row, def_row) + axis_offset(&ys, row + 1, def_row)) / 2;
        let at = point(layout.origin.x + delta.x + layout.to_px(corner_x), layout.origin.y + delta.y + layout.to_px(corner_y));
        let cell = point(layout.origin.x + delta.x + layout.to_px(cell_x), layout.origin.y + delta.y + layout.to_px(cell_y));
        Some((at, cell))
    }

    /// The knobs, over the sheet (`scale` pixels to an EMU of the sheet).
    pub(crate) fn touch_corner_elements(&self, scale: f32) -> Vec<AnyElement> {
        CORNERS.iter().filter_map(|corner| self.touch_corner_element(*corner, scale)).collect()
    }

    /// The knob at `corner`.
    fn touch_corner_element(&self, corner: Corner, scale: f32) -> Option<AnyElement> {
        if !self.touch_knobs_shown() {
            return None;
        }
        let range = self.selected_range()?;
        let (shape, sheet) = self.current_sheet()?;
        let (xs, ys, def_col, def_row) = zoomed_axes(sheet, scale);
        // The line the corner is on: after the last cell for the bottom right, before the first for the top left.
        // On an RTL sheet (K0165 D3), `Direction::x` turns the x-coordinate identically to `render_cell_cursor`.
        let (column, row) = match corner {
            Corner::BottomRight => (range.last_column + 1, range.last_row + 1),
            Corner::TopLeft => (range.first_column, range.first_row),
        };
        let direction = ibis_office_base::text_direction::Direction::from_right_to_left(sheet.right_to_left);
        let (fx, sheet_width) = (shape.frame.x as f32 * scale, super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0);
        let x_raw = shape.frame.x as f32 * scale + (axis_offset(&xs, column, def_col) as f32 * scale).round();
        let x = fx + direction.x(x_raw - fx, sheet_width);
        let y = shape.frame.y as f32 * scale + (axis_offset(&ys, row, def_row) as f32 * scale).round();
        Some(div().absolute().left(px(x - KNOB / 2.0)).top(px(y - KNOB / 2.0)).w(px(KNOB)).h(px(KNOB)).rounded_full().bg(hsla(0.58, 0.9, 0.5, 1.0)).border_2().border_color(hsla(0.0, 0.0, 1.0, 1.0)).into_any_element())
    }

    /// A finger that goes down at `position`: when it is on a corner knob (within `reach` pixels; the nearer one where two are), the cell at the opposite corner becomes the selected cell and the
    /// cell at this corner the other end (the drag moves the range's end from the opposite corner), and the answer is how far the finger's place is from the middle of the cell at this corner
    /// (the drag is sent at the cell's place).
    pub(crate) fn touch_grab_corner(&mut self, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        let distance = |corner: Point<Pixels>| ((f32::from(position.x - corner.x)).powi(2) + (f32::from(position.y - corner.y)).powi(2)).sqrt();
        let (corner, (_, cell)) = CORNERS
            .iter()
            .filter_map(|corner| self.touch_corner(*corner).map(|at| (*corner, at)))
            .map(|found| (distance(found.1 .0), found))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, found)| found)?;
        let range = self.selected_range()?;
        let (end, start) = corner.cells(&range);
        let slide = self.current_slide;
        if let Some(state) = self.sheet_state_mut() {
            state.cells.insert(slide, start);
            state.cell_ends.insert(slide, end);
        }
        Some(point(cell.x - position.x, cell.y - position.y))
    }
}
