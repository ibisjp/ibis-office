// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The borders and the fill of a document's table's cells, set as Word's 線種とページ罫線と網かけの設定 sets them (K0151; K0157 O1,
//! `scripts/corpus/k0157_office_table_borders_win.ps1`): on the whole table, the table's own borders (`w:tblBorders`); on some of its cells, the cells' (`w:tcBorders`), an
//! outer edge on the cell across it too. The window's panel and `docx_set_table_borders` are this one change.

use crate::Rgb;
use crate::flow::{FlowBorder, FlowTable};
use crate::range_edges::RangeEdges;

/// One edge to set: left as it is (the cells disagree), no line, or a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderEdit {
    Mixed,
    Off,
    On(FlowBorder),
}

/// The edges, in this order.
pub const TOP: usize = 0;
pub const RIGHT: usize = 1;
pub const BOTTOM: usize = 2;
pub const LEFT: usize = 3;
pub const INSIDE_H: usize = 4;
pub const INSIDE_V: usize = 5;
pub const DIAGONAL_DOWN: usize = 6;
pub const DIAGONAL_UP: usize = 7;

/// The edits that put `line` (`None`: no line) on `edges` and leave the others.
pub fn edits_of(edges: RangeEdges, line: Option<FlowBorder>) -> [BorderEdit; 8] {
    let to = |on: bool| if !on { BorderEdit::Mixed } else { line.map_or(BorderEdit::Off, BorderEdit::On) };
    let mut e = [BorderEdit::Mixed; 8];
    e[TOP] = to(edges.top);
    e[RIGHT] = to(edges.right);
    e[BOTTOM] = to(edges.bottom);
    e[LEFT] = to(edges.left);
    e[INSIDE_H] = to(edges.inside_horizontal);
    e[INSIDE_V] = to(edges.inside_vertical);
    e[DIAGONAL_DOWN] = to(edges.diagonal_down);
    e[DIAGONAL_UP] = to(edges.diagonal_up);
    e
}

/// The grid columns a row's cell covers.
pub fn grid(t: &FlowTable, r: usize, c: usize) -> Option<(usize, usize)> {
    let cells = &t.rows.get(r)?.cells;
    let start: usize = cells.get(..c)?.iter().map(|x| x.span.max(1) as usize).sum();
    Some((start, start + cells.get(c)?.span.max(1) as usize))
}

/// The cells of row `r` that cover any of the grid columns `range` (start, end exclusive).
pub fn cells_over(t: &FlowTable, r: usize, range: (usize, usize)) -> Vec<usize> {
    let Some(row) = t.rows.get(r) else { return vec![] };
    (0..row.cells.len()).filter(|&c| grid(t, r, c).is_some_and(|(s, e)| s < range.1 && e > range.0)).collect()
}

/// The number of cells of the table.
pub fn cell_count(t: &FlowTable) -> usize {
    t.rows.iter().map(|r| r.cells.len()).sum()
}

/// The table with `edges` set on `cells` (row, index in the row) and their fill (`Some(None)`: no fill; `None`: left), or on the table itself when `table_scope` or the cells
/// are all of it; `None` when a cell is not in the table.
pub fn with_borders(t: &FlowTable, cells: &[(usize, usize)], table_scope: bool, edges: &[BorderEdit; 8], shading: Option<Option<Rgb>>) -> Option<FlowTable> {
    let mut table = t.clone();
    let whole = cells.len() == cell_count(t);
    let set = |slot: &mut Option<Option<FlowBorder>>, e: BorderEdit| match e {
        BorderEdit::Mixed => {}
        BorderEdit::Off => *slot = Some(None),
        BorderEdit::On(b) => *slot = Some(Some(b)),
    };
    if table_scope || whole {
        for i in 0..6 {
            set(&mut table.borders[i], edges[i]);
        }
        if let Some(fill) = shading {
            let cells: Vec<(usize, usize)> = if table_scope { (0..t.rows.len()).flat_map(|r| (0..t.rows[r].cells.len()).map(move |c| (r, c))).collect() } else { cells.to_vec() };
            for (r, c) in cells {
                if let Some(cell) = table.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                    cell.shading = fill;
                }
            }
        }
        if !table_scope {
            for &(r, c) in cells {
                if let Some(cell) = table.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                    for (k, e) in [DIAGONAL_DOWN, DIAGONAL_UP].into_iter().enumerate() {
                        match edges[e] {
                            BorderEdit::Mixed => {}
                            BorderEdit::Off => cell.diagonals[k] = None,
                            BorderEdit::On(b) => cell.diagonals[k] = Some(b),
                        }
                    }
                }
            }
        }
    } else {
        let selected = |r: usize, c: usize| cells.contains(&(r, c));
        for &(r, c) in cells {
            let range = grid(t, r, c)?;
            let above: Vec<usize> = if r > 0 { cells_over(t, r - 1, range) } else { vec![] };
            let below = cells_over(t, r + 1, range);
            let inner_above = above.iter().any(|&a| selected(r - 1, a));
            let inner_below = below.iter().any(|&b| selected(r + 1, b));
            let inner_left = c > 0 && selected(r, c - 1);
            let inner_right = selected(r, c + 1);
            let top = if inner_above { edges[INSIDE_H] } else { edges[TOP] };
            let bottom = if inner_below { edges[INSIDE_H] } else { edges[BOTTOM] };
            let left = if inner_left { edges[INSIDE_V] } else { edges[LEFT] };
            let right = if inner_right { edges[INSIDE_V] } else { edges[RIGHT] };
            {
                let cell = table.rows.get_mut(r)?.cells.get_mut(c)?;
                set(&mut cell.own_borders[0], top);
                set(&mut cell.own_borders[1], right);
                set(&mut cell.own_borders[2], bottom);
                set(&mut cell.own_borders[3], left);
                for (k, e) in [DIAGONAL_DOWN, DIAGONAL_UP].into_iter().enumerate() {
                    match edges[e] {
                        BorderEdit::Mixed => {}
                        BorderEdit::Off => cell.diagonals[k] = None,
                        BorderEdit::On(b) => cell.diagonals[k] = Some(b),
                    }
                }
                if let Some(fill) = shading {
                    cell.shading = fill;
                }
            }
            // The cell across an outer edge gets the same line on its facing edge (Word writes both sides).
            if !inner_above {
                for a in above {
                    set(&mut table.rows[r - 1].cells[a].own_borders[2], top);
                }
            }
            if !inner_below {
                for b in below {
                    set(&mut table.rows[r + 1].cells[b].own_borders[0], bottom);
                }
            }
            if !inner_left && c > 0 {
                set(&mut table.rows[r].cells[c - 1].own_borders[1], left);
            }
            if !inner_right && c + 1 < table.rows[r].cells.len() {
                set(&mut table.rows[r].cells[c + 1].own_borders[3], right);
            }
        }
    }
    table.resolve_borders();
    Some(table)
}
