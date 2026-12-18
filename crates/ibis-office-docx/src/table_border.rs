// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A table's column and row borders dragged with the mouse, a finger or a pen (#355). The cells' places come from the layout
//! (`Item::Cell`); the grip, the state of the drag and the cursor from `shell::border_drag`, which the spreadsheet's header lines use too.
use std::sync::Arc;

use gpui_kit::*;
use ibis_doc_model::{Block, FlowCommand, FlowDocument, FlowTable, RowHeight, TableEdit};
use ibis_office_base::text_direction::{Direction, Side};

use crate::ext::*;
use crate::flow_layout::Item;
use crate::shell::border_drag::{self, BorderAxis, BorderDrag};
use crate::shell::editor::BaseEditor;

/// One cell of the laid-out pages (see `Item::Cell`).
#[derive(Clone, Copy, Debug)]
pub struct CellGeom {
    pub page: usize,
    pub table: u32,
    pub row: u32,
    pub col: u32,
    pub span: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub down: bool,
}

/// The least a column may be, in points.
const MIN_SIZE_PT: f32 = 2.0;
/// The least a row's border may be dragged to (Word 365: dragging a row border up as far as it goes leaves the row at least 3.5 pt, measured).
const MIN_ROW_PT: f32 = 3.5;

/// A border of a table under the pointer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BorderHit {
    pub page: usize,
    pub table: u32,
    pub axis: BorderAxis,
    /// The grid column (left of the border) or the row (above it).
    pub index: usize,
    /// Where the border is on the page (pt), and how far it may go.
    pub line: f32,
    pub min: f32,
    pub max: f32,
    /// The row's height now (pt), for a row border.
    pub size: f32,
    /// The border is the table's left edge (Word, measured: the first column and the table's indent change, the right edge stays).
    pub left: bool,
}

/// What the columns after the one dragged do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BorderDragMode {
    /// The next column gives way.
    Next,
    /// Only the column dragged (Shift).
    Alone,
    /// Every column after it, equally (Ctrl).
    Rest,
}

impl BorderDragMode {
    pub(crate) fn of(shift: bool, control: bool) -> Self {
        if shift { BorderDragMode::Alone } else if control { BorderDragMode::Rest } else { BorderDragMode::Next }
    }
}

/// The cells cache of a window (`State::flow_cells_cache`): the address of the pagination, the pagination kept alive (so the address is not reused) and its cells.
pub(crate) type CellsCache = (usize, Arc<crate::flow_layout::Pagination>, Arc<Vec<CellGeom>>);

/// A table border being dragged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TableBorderDrag {
    pub hit: BorderHit,
    pub drag: BorderDrag,
    /// What the other columns do (Word, measured by `scripts/corpus/k0355_word_border_drag_win.ps1`): nothing keeps the table as wide as it was and the next column gives way; Shift
    /// changes the column dragged only (the table grows or shrinks); Ctrl shares the change equally among all the columns after it.
    pub mode: BorderDragMode,
}

#[ibis_office_macros::editor_ext(TableBorder)]
impl BaseEditor {
    /// The cells of the laid-out pages, cached with the lines (per pagination instance).
    pub fn flow_cells(&self) -> Arc<Vec<CellGeom>> {
        let Some(doc) = self.flow() else { return Arc::new(Vec::new()) };
        let pagination = crate::flow_layout::pages(doc, &self.resources);
        let key = Arc::as_ptr(&pagination) as usize;
        let Some(state) = self.doc_state() else { return Arc::new(Vec::new()) };
        let mut cache = state.flow_cells_cache.borrow_mut();
        if let Some((k, _, cells)) = cache.as_ref()
            && *k == key
        {
            return cells.clone();
        }
        let mut out = Vec::new();
        for (page, pg) in pagination.pages.iter().enumerate() {
            for item in &pg.items {
                if let Item::Cell { table, row, col, span, x, y, w, h, down, .. } = item {
                    out.push(CellGeom { page, table: *table, row: *row, col: *col, span: *span, x: *x, y: *y, w: *w, h: *h, down: *down });
                }
            }
        }
        let cells = Arc::new(out);
        *cache = Some((key, pagination, cells.clone()));
        cells
    }

    /// The border of a table at (`x`, `y`) on page `page` (pt), gripped within `grip` points.
    pub(crate) fn table_border_at(&self, page: usize, x: f32, y: f32, grip: f32) -> Option<BorderHit> {
        let doc = self.flow()?;
        let cells = self.flow_cells();
        let pagination = crate::flow_layout::pages(doc, &self.resources);
        // The edges of the column a table is in (its last column is dragged up to the trailing edge at most).
        let text_right = |x: f32| pagination.pages.get(page).map_or(f32::MAX, |p| p.column_right(x));
        let text_left = |x: f32| pagination.pages.get(page).map_or(f32::MIN, |p| p.column_left(x));
        // A table's horizontal extent on the page: the column it is in.
        let table_left = |table: u32| cells.iter().filter(|o| o.page == page && o.table == table).map(|o| o.x).fold(f32::MAX, f32::min);
        let table_right = |table: u32| cells.iter().filter(|o| o.page == page && o.table == table).map(|o| o.x + o.w).fold(f32::MIN, f32::max);
        // A column border: the trailing edge of a cell the pointer is level with (right in LTR, left in w:bidiVisual), or column 0's leading outer edge.
        // The nearest wins; of two as near, the innermost table's (the smaller cell).
        let mut best: Option<(f32, f32, BorderHit)> = None;
        let mut offer = |distance: f32, area: f32, hit: BorderHit| {
            if best.is_none_or(|(d, a, _)| distance < d - 1e-3 || (distance < d + 1e-3 && area < a)) {
                best = Some((distance, area, hit));
            }
        };
        for c in cells.iter().filter(|c| c.page == page) {
            let area = c.w * c.h;
            let right = c.x + c.w;
            if y >= c.y && y <= c.y + c.h && border_drag::nearest(&[c.x, right], x, grip).is_some()
                && let Some(table) = find_table(doc, c.table)
            {
                let dir = Direction::from_right_to_left(table.bidi_visual);
                let (lead_edge, trail_edge) = match dir.side(Side::Left) {
                    Side::Left => (c.x, right),
                    Side::Right => (right, c.x),
                };
                // The line at `line`, the trailing edge of the grid column `index`: the column on its near side, down to `start` at most, gives way before it and the next one after it.
                let column_line = |index: usize, line: f32, start: f32| {
                    let last = index + 1 >= table.columns.len();
                    let next = table.columns.get(index + 1).map_or(0.0, |w| crate::flow_layout::pt(*w));
                    let own = table.columns.get(index).map_or(c.w, |w| crate::flow_layout::pt(*w));
                    let (min, max) = match dir.side(Side::Left) {
                        Side::Left => (
                            (line - own).max(start) + MIN_SIZE_PT,
                            if last { text_right(table_left(c.table)).max(line) } else { line + (next - MIN_SIZE_PT).max(0.0) },
                        ),
                        Side::Right => (
                            if last { text_left(table_right(c.table)).min(line) } else { line - (next - MIN_SIZE_PT).max(0.0) },
                            (line + own).min(start) - MIN_SIZE_PT,
                        ),
                    };
                    BorderHit { page, table: c.table, axis: BorderAxis::Column, index, line, min, max, size: own, left: false }
                };
                if border_drag::nearest(&[trail_edge], x, grip).is_some() {
                    offer((x - trail_edge).abs(), area, column_line((c.col + c.span - 1) as usize, trail_edge, lead_edge));
                }
                // The leading edge of a row's first cell with grid columns skipped before it (`w:gridBefore`) has no cell whose trailing edge it is: it is the line of the last column skipped.
                if c.col > 0
                    && border_drag::nearest(&[lead_edge], x, grip).is_some()
                    && !cells.iter().any(|o| (o.page, o.table, o.row) == (c.page, c.table, c.row) && o.col < c.col)
                {
                    let start = match dir.side(Side::Left) {
                        Side::Left => f32::MIN,
                        Side::Right => f32::MAX,
                    };
                    offer((x - lead_edge).abs(), area, column_line(c.col as usize - 1, lead_edge, start));
                }
                if c.col == 0 && border_drag::nearest(&[lead_edge], x, grip).is_some() {
                    let own = table.columns.first().map_or(c.w, |w| crate::flow_layout::pt(*w));
                    let indent = crate::flow_layout::pt(table.indent).max(0.0);
                    let (min, max) = match dir.side(Side::Left) {
                        Side::Left => (lead_edge - indent, lead_edge + (own - MIN_SIZE_PT).max(0.0)),
                        Side::Right => (lead_edge - (own - MIN_SIZE_PT).max(0.0), lead_edge + indent),
                    };
                    offer((x - lead_edge).abs(), area, BorderHit { page, table: c.table, axis: BorderAxis::Column, index: 0, line: lead_edge, min, max, size: own, left: true });
                }
            }
            let bottom = c.y + c.h;
            if !c.down && x >= c.x && x <= c.x + c.w && border_drag::nearest(&[bottom], y, grip).is_some() {
                offer((y - bottom).abs(), area, BorderHit { page, table: c.table, axis: BorderAxis::Row, index: c.row as usize, line: bottom, min: c.y + MIN_ROW_PT, max: bottom + 1584.0, size: c.h, left: false });
            }
        }
        best.map(|(_, _, hit)| hit)
    }

    /// The grip in page points at the zoom of the page being pointed at.
    fn border_grip(&self, index: usize, is_top: bool) -> f32 {
        let k = self.page_origin_pane(index, is_top).map_or(1.0, |(_, k)| k).max(1e-3);
        border_drag::grip_px(ibis_office_base::touch_mode::now()) / k
    }

    /// The mouse went down on page `index` at (`x`, `y`): on a table's border it begins a drag. Whether it did.
    pub(crate) fn begin_table_border_drag(&mut self, index: usize, is_top: bool, x: f32, y: f32, mode: BorderDragMode, cx: &mut Context<Self>) -> bool {
        if self.is_view_only_window() || self.is_foreign_read_only() {
            return false;
        }
        let Some(hit) = self.table_border_at(index, x, y, self.border_grip(index, is_top)) else { return false };
        let pointer = if hit.axis == BorderAxis::Column { x } else { y };
        let drag = BorderDrag::new(hit.axis, hit.index, hit.line, pointer, hit.min, hit.max);
        if let Some(state) = self.doc_state_mut() {
            state.border_drag = Some(TableBorderDrag { hit, drag, mode });
            state.border_hover = Some(hit.axis);
        }
        cx.notify();
        true
    }

    /// The pointer moved at (`x`, `y`) on page `index`: a border being dragged follows it, else the cursor over a border is chosen.
    /// Whether the drag has the move.
    pub(crate) fn table_border_moved(&mut self, index: usize, is_top: bool, x: f32, y: f32, pressed: bool, alt: bool, mode: BorderDragMode, cx: &mut Context<Self>) -> bool {
        if let Some(d) = self.doc_state_mut().and_then(|s| s.border_drag.as_mut()) {
            if pressed {
                let pointer = if d.hit.axis == BorderAxis::Column { x } else { y };
                d.drag.move_to(pointer, alt);
                d.mode = mode;
                let moved = d.drag.moved;
                if moved {
                    let snapped = self.snapped_column_line(alt);
                    let gap = self.layout_rounding_gap();
                    if let Some((line, d)) = snapped.zip(self.doc_state_mut().and_then(|s| s.border_drag.as_mut())) {
                        // The snap's line is a place where the border is drawn; the drag's start is the drawn edge too, which the layout puts up to 0.12 pt from the edge the widths make
                        // (`gap`). The width moves by the line less the model's own edge: the line plus the gap, less the start. What was moved stays one to one (no snap: no gap).
                        d.drag.current = (line + gap).clamp(d.drag.min, d.drag.max);
                    }
                }
                cx.notify();
            } else {
                // The button came up where nothing saw it: the drag ends here (a captured pointer is never left on).
                self.end_table_border_drag(true, cx);
            }
            return true;
        }
        if pressed {
            return false;
        }
        let hover = if self.is_view_only_window() { None } else { self.table_border_at(index, x, y, self.border_grip(index, is_top)).map(|h| h.axis) };
        if self.doc_state().is_some_and(|s| s.border_hover != hover)
            && let Some(state) = self.doc_state_mut()
        {
            state.border_hover = hover;
            cx.notify();
        }
        false
    }

    /// The button came up (`apply`), or Esc took the drag back (`!apply`): one step of undo for the change. Whether there was a drag.
    pub(crate) fn end_table_border_drag(&mut self, apply: bool, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.doc_state_mut().and_then(|s| s.border_drag.take()) else { return false };
        if let Some(state) = self.doc_state_mut() {
            state.border_hover = None;
        }
        if apply && d.drag.moved && d.drag.delta().abs() > 0.0 {
            let commands = self.table_border_commands(&d);
            if !commands.is_empty() {
                self.run_flow(commands, cx);
            }
        }
        cx.notify();
        true
    }

    /// The commands a border dragged to its place makes (together one step).
    fn table_border_commands(&self, d: &TableBorderDrag) -> Vec<FlowCommand> {
        let Some(table) = self.flow().and_then(|doc| find_table(doc, d.hit.table)) else { return Vec::new() };
        let emu = |points: f32| ((points * 20.0).round() as i64) * 635;
        let dir = Direction::from_right_to_left(table.bidi_visual);
        let delta = match d.hit.axis {
            BorderAxis::Column => d.drag.delta() * dir.right_arrow_step() as f32,
            BorderAxis::Row => d.drag.delta(),
        };
        let edit = |edit: TableEdit| FlowCommand::EditTable { table: d.hit.table, edit };
        match d.hit.axis {
            BorderAxis::Column if d.hit.left => {
                let Some(own) = table.columns.first().copied() else { return Vec::new() };
                vec![
                    edit(TableEdit::ColumnWidth { column: 0, width: emu((crate::flow_layout::pt(own) - delta).max(MIN_SIZE_PT)) }),
                    edit(TableEdit::Indent(emu((crate::flow_layout::pt(table.indent) + delta).max(0.0)))),
                ]
            }
            BorderAxis::Column => {
                let i = d.hit.index;
                let (Some(own), next) = (table.columns.get(i).copied(), table.columns.get(i + 1).copied()) else { return Vec::new() };
                let mut out = vec![edit(TableEdit::ColumnWidth { column: i, width: emu((crate::flow_layout::pt(own) + delta).max(MIN_SIZE_PT)) })];
                match (d.mode, next) {
                    (BorderDragMode::Next, Some(next)) => out.push(edit(TableEdit::ColumnWidth { column: i + 1, width: emu((crate::flow_layout::pt(next) - delta).max(MIN_SIZE_PT)) })),
                    (BorderDragMode::Rest, Some(_)) => {
                        let rest = &table.columns[i + 1..];
                        let each = (rest.iter().map(|w| crate::flow_layout::pt(*w)).sum::<f32>() - delta) / rest.len() as f32;
                        out.extend((i + 1..table.columns.len()).map(|c| edit(TableEdit::ColumnWidth { column: c, width: emu(each.max(MIN_SIZE_PT)) })));
                    }
                    _ => {}
                }
                out
            }
            BorderAxis::Row => {
                let height = emu((d.hit.size + delta).max(MIN_SIZE_PT));
                let Some(row) = table.rows.get(d.hit.index) else { return Vec::new() };
                let height = match row.height {
                    RowHeight::Exact(_) => RowHeight::Exact(height),
                    _ => RowHeight::AtLeast(height),
                };
                vec![edit(TableEdit::RowHeight { row: d.hit.index, height })]
            }
        }
    }

    /// How far the drawn right edge of the border being dragged is from the edge its column widths make, where that is only the layout's rounding of the edges to Word's
    /// 1/300 inch (`FlowLayout::table`: `round(edge / 3048 EMU) x 0.24 pt`): drawn less exact, in points. 0 where the drawn column is not what the widths make (a table whose columns
    /// the layout fitted again: auto-fit, shrunk to the text, a percent of it), a merged cell, or no cell ending at the line: then the drawn edge is all there is. The cells' own x is not
    /// used (a row with grid cells before it, a right-to-left table, a nested table do not start at column 0's left edge): the cell's drawn width is compared with the rounded width.
    fn layout_rounding_gap(&self) -> f32 {
        let Some(d) = self.doc_state().and_then(|s| s.border_drag) else { return 0.0 };
        if d.hit.axis != BorderAxis::Column || d.hit.left {
            return 0.0;
        }
        let Some(table) = self.flow().and_then(|doc| find_table(doc, d.hit.table)) else { return 0.0 };
        let i = d.hit.index;
        if i >= table.columns.len() {
            return 0.0;
        }
        let dir = Direction::from_right_to_left(table.bidi_visual);
        // The cell of one column that ends at the line, or, under grid columns no row has a cell in (`w:gridBefore`), the one that starts there.
        let at_line = |c: &CellGeom| {
            let (near, far) = match dir.side(Side::Left) {
                Side::Left => (c.x, c.x + c.w),
                Side::Right => (c.x + c.w, c.x),
            };
            let edge = if c.col as usize == i { far } else { near };
            c.page == d.hit.page && c.table == d.hit.table && c.span == 1 && (c.col as usize == i || c.col as usize == i + 1) && (edge - d.hit.line).abs() < 1e-3
        };
        let Some((column, drawn)) = self.flow_cells().iter().filter(|c| at_line(c)).map(|c| (c.col as usize, c.w)).min_by_key(|c| c.0) else { return 0.0 };
        let Some(own) = table.columns.get(column) else { return 0.0 };
        let edge: i64 = table.columns[..=i].iter().sum();
        let before: i64 = table.columns[..column].iter().sum();
        let on_grid = |emu: i64| (emu as f64 / 3048.0).round() as f32 * 0.24;
        if (on_grid(before + own) - on_grid(before) - drawn).abs() > 0.02 {
            return 0.0;
        }
        (on_grid(edge) - (edge as f64 / 12_700.0) as f32) * dir.right_arrow_step() as f32
    }

    /// Word's snap of a column border dragged without Alt (measured on Word 365 by `scripts/corpus/k0355_word_drag2_win.ps1` and `k0355_word_snap_win.ps1`, results `tasks/scratch/k0355-drag/`; the
    /// ruler in cm): the border's outer edge (its centre and half its line, on the side away from the column it ends) goes to the ruler's grid of 0.25 cm, counted from the ruler's zero, the
    /// text area's left edge, not from the table (a table indented by -5.4, 0, 20 or 36 pt, and a line of 0.5, 1.5 or 3 pt, put the column's width at k x 0.25 cm less 0.22, 0.72, 1.46 pt: the
    /// indent plus the width reaches the grid line every time, less half the line). That is the "about 0.2 pt less" of a 0.5 pt line. With Alt the border follows the pointer to the pixel.
    /// The ruler's unit changes the grid (the same measure with the unit set to each in turn, `snap.tsv`): 0.25 cm for centimetres and for inches (the same widths in both), 6 pt for millimetres
    /// and for points. Picas are not in the Japanese Word's options (the setting is out of range there): not snapped.
    fn snapped_column_line(&self, alt: bool) -> Option<f32> {
        use crate::shell::editor::RulerUnit;
        let d = self.doc_state()?.border_drag?;
        if alt || d.hit.axis != BorderAxis::Column {
            return None;
        }
        let grid = match self.ruler_unit {
            RulerUnit::Centimeters | RulerUnit::Inches => 0.25 * 72.0 / 2.54,
            RulerUnit::Millimeters | RulerUnit::Points => 6.0,
            RulerUnit::Picas => return None,
        };
        let doc = self.flow()?;
        let table = find_table(doc, d.hit.table)?;
        let dir = Direction::from_right_to_left(table.bidi_visual);
        let text_area = crate::flow_layout::pages(doc, &self.resources).pages.get(d.hit.page)?.text_area;
        let margin = match dir.side(Side::Left) {
            Side::Left => text_area[0],
            Side::Right => text_area[2],
        };
        // Half the line of the column's trailing border (the first row's cell that ends at the grid column; the leading border of its first cell where the columns before it are skipped).
        let half = table
            .rows
            .first()
            .and_then(|row| {
                let mut end = row.grid_before as usize;
                if d.hit.left || end == d.hit.index + 1 {
                    return row.cells.first().and_then(|c| c.borders[3].as_ref());
                }
                row.cells
                    .iter()
                    .find(|c| {
                        end += (c.span as usize).max(1);
                        end == d.hit.index + 1
                    })
                    .and_then(|c| c.borders[1].as_ref())
            })
            .map_or(0.0, |b| crate::flow_layout::pt(b.width) / 2.0);
        let sign = dir.right_arrow_step() as f32;
        Some(margin + ((d.drag.current + sign * half - margin) / grid).round() * grid - sign * half)
    }

    /// The figures Word shows on its ruler while a column border is dragged with Alt (measured on Word 365, `tasks/scratch/k0355-drag/alt-drag-ruler.png`): the width of every stretch
    /// between the page's edges across the ruler (the margin to the table, each column as the drag leaves it, the table to the other edge), each as `(from, to, width)` in points.
    pub(crate) fn alt_drag_ruler_figures(&self) -> Option<Vec<(f32, f32, f32)>> {
        let d = self.doc_state()?.border_drag.filter(|d| d.hit.axis == BorderAxis::Column && d.drag.fine && d.drag.moved)?;
        let table = self.flow().and_then(|doc| find_table(doc, d.hit.table))?;
        let mut widths: Vec<f32> = table.columns.iter().map(|w| crate::flow_layout::pt(*w)).collect();
        for command in self.table_border_commands(&d) {
            if let FlowCommand::EditTable { edit: TableEdit::ColumnWidth { column, width }, .. } = command
                && let Some(w) = widths.get_mut(column)
            {
                *w = crate::flow_layout::pt(width);
            }
        }
        let cells = self.flow_cells();
        let mut left = cells.iter().filter(|c| c.page == d.hit.page && c.table == d.hit.table).map(|c| c.x).fold(f32::MAX, f32::min);
        let mut right = cells.iter().filter(|c| c.page == d.hit.page && c.table == d.hit.table).map(|c| c.x + c.w).fold(f32::MIN, f32::max);
        if left == f32::MAX {
            return None;
        }
        let page = crate::flow_layout::pt(self.presentation().flow.as_ref()?.page.size.width);
        let dir = Direction::from_right_to_left(table.bidi_visual);
        // The columns every row skips (`w:gridBefore`) are in the widths and have no cell: the first one starts before the first cell.
        let first = cells.iter().filter(|c| c.page == d.hit.page && c.table == d.hit.table).map(|c| c.col as usize).min().unwrap_or(0);
        let skipped: f32 = table.columns.iter().take(first).map(|w| crate::flow_layout::pt(*w)).sum();
        match dir.side(Side::Left) {
            Side::Left => left -= skipped,
            Side::Right => right += skipped,
        }
        let (vis_left, vis_widths): (f32, Vec<f32>) = match dir.side(Side::Left) {
            Side::Left => (if d.hit.left { left + d.drag.delta() } else { left }, widths),
            Side::Right => {
                let sum: f32 = widths.iter().sum();
                let vis_left = if d.hit.left { left } else { right - sum };
                (vis_left, widths.into_iter().rev().collect())
            }
        };
        let mut out = vec![(0.0, vis_left, vis_left)];
        let mut at = vis_left;
        for w in vis_widths {
            out.push((at, at + w, w));
            at += w;
        }
        out.push((at, page.max(at), (page - at).max(0.0)));
        Some(out)
    }

    /// The cursor for the table border under the pointer or being dragged.
    pub(crate) fn table_border_cursor(&self) -> Option<CursorStyle> {
        let state = self.doc_state()?;
        state.border_drag.map(|d| d.hit.axis).or(state.border_hover).map(BorderAxis::cursor)
    }

    /// The line a border being dragged is at now, on page `index` (`k` pixels to the point): across the table's part on the page.
    pub(crate) fn table_border_guide(&self, index: usize, k: f32, color: Hsla) -> Option<AnyElement> {
        let d = self.doc_state()?.border_drag.filter(|d| d.hit.page == index && d.drag.moved)?;
        let cells = self.flow_cells();
        let mine: Vec<&CellGeom> = cells.iter().filter(|c| c.page == index && c.table == d.hit.table).collect();
        if mine.is_empty() {
            return None;
        }
        let (top, bottom) = mine.iter().fold((f32::MAX, f32::MIN), |(a, b), c| (a.min(c.y), b.max(c.y + c.h)));
        let (left, right) = mine.iter().fold((f32::MAX, f32::MIN), |(a, b), c| (a.min(c.x), b.max(c.x + c.w)));
        let at = d.drag.current;
        Some(match d.hit.axis {
            BorderAxis::Column => div().absolute().left(px(at * k - 0.5)).top(px(top * k)).w(px(1.0)).h(px((bottom - top) * k)).bg(color).into_any_element(),
            BorderAxis::Row => div().absolute().left(px(left * k)).top(px(at * k - 0.5)).w(px((right - left) * k)).h(px(1.0)).bg(color).into_any_element(),
        })
    }
}

/// Table `id` anywhere in the document.
fn find_table(doc: &FlowDocument, id: u32) -> Option<&FlowTable> {
    // The nesting depth of tables is the depth of the document's own tree (a file's tables inside tables); the walk is capped at MAX_TABLE_DEPTH like the readers.
    const MAX_TABLE_DEPTH: usize = 64;
    let mut stack: Vec<(&Block, usize)> = doc.body.iter().chain(doc.header.iter()).chain(doc.footer.iter()).map(|b| (b, 0)).collect();
    while let Some((block, depth)) = stack.pop() {
        let Block::Table(t) = block else { continue };
        if t.id == id {
            return Some(t);
        }
        if depth < MAX_TABLE_DEPTH {
            stack.extend(t.rows.iter().flat_map(|r| &r.cells).flat_map(|c| &c.blocks).map(|b| (b, depth + 1)));
        }
    }
    None
}
