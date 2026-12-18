// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Tables: a grid of cells with text, fills and borders.

use crate::drawing::{Fill, Stroke};
use crate::geometry::Emu;
use crate::text::TextBody;

/// The four edges and diagonal borders of a cell. `None` draws no line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellBorders {
    pub left: Option<Stroke>,
    pub right: Option<Stroke>,
    pub top: Option<Stroke>,
    pub bottom: Option<Stroke>,
    pub tl_to_br: Option<Stroke>,
    pub bl_to_tr: Option<Stroke>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCell {
    /// Text, with the cell's margins as insets.
    pub text: TextBody,
    pub fill: Fill,
    pub borders: CellBorders,
    /// Columns and rows this cell spans (1 for an ordinary cell).
    pub column_span: u32,
    pub row_span: u32,
    /// Covered by a neighbour spanning over it; not drawn.
    pub merged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    /// Height as stated in the file. PowerPoint grows rows to fit their
    /// text; the shape's frame holds the grown size.
    pub height: Emu,
    pub cells: Vec<TableCell>,
    /// The row of the table as read this one is, or a new row is made like (`None` for a new row like none):
    /// for writing rows inserted, removed and moved into the file.
    pub source: Option<usize>,
}

/// Table style options (`a:tblPr/@firstRow`, `@bandRow`, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableStyleOptions {
    pub first_row: bool,
    pub last_row: bool,
    pub first_col: bool,
    pub last_col: bool,
    pub band_row: bool,
    pub band_col: bool,
}

impl Default for TableStyleOptions {
    fn default() -> Self {
        Self {
            first_row: true,
            last_row: false,
            first_col: false,
            last_col: false,
            band_row: true,
            band_col: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Column widths.
    pub columns: Vec<Emu>,
    pub rows: Vec<TableRow>,
    /// For each column, the column of the table as read it is, or a new one is made like (`None` for
    /// a new one like none; empty for a table not read from a file).
    pub column_sources: Vec<Option<usize>>,
    /// Table style options (`firstRow`, `bandRow`, etc.).
    pub style_options: TableStyleOptions,
    /// Style ID (`a:tableStyleId`), if specified.
    pub style_id: Option<String>,
    /// The columns run from the right (`a:tblPr/@rtl`): the first column is at the right end and a cell's `left` border is on the side its text starts (K0129 T70). The columns and the
    /// cells stay in the order of the file; only what is shown is turned over.
    pub right_to_left: bool,
}

/// The least room PowerPoint leaves between the top and the bottom inset of a cell of vertical writing (vert, vert270, eaVert, wordArtVert and
/// wordArtVertRtl alike), 2 pt: a row of such cells alone is `marT + marB + 2 pt` high when its `h` is less (PowerPoint's PDFs, K0145: rows of
/// h 0 to 7.2 pt with insets of 0, 3.6 + 3.6, 7.2 + 7.2 and 4 + 0 pt are 2.0, 9.2, 16.4 and 6.0 pt, the same with text of 7, 14 and 28 pt, empty
/// cells, and borders of 0 to 6 pt). A constant of PowerPoint's, not a size of the text.
const VERTICAL_CELL_LEAST_ROOM: Emu = 2 * crate::geometry::EMU_PER_POINT;

impl Table {
    /// Minimum height (in EMU) needed to fit the wrapped text and vertical
    /// insets of the non-merged, non-row-spanning cells in `row` (a cell of vertical writing: its insets and `VERTICAL_CELL_LEAST_ROOM`).
    pub fn row_text_height(&self, row: &TableRow) -> Emu {
        const EMU_PER_POINT: f64 = crate::geometry::EMU_PER_POINT as f64;
        let mut max_h: Emu = 0;
        for (c, cell) in row.cells.iter().enumerate() {
            if cell.merged || cell.row_span > 1 {
                continue;
            }
            // Vertical writing wraps across its cell in the row's height and does not make the row taller (PowerPoint, K0145 X2); its insets do, with
            // the least room PowerPoint leaves a vertical cell's text between them.
            if cell.text.vertical || cell.text.sideways != 0 {
                max_h = max_h.max(cell.text.insets.top + cell.text.insets.bottom + VERTICAL_CELL_LEAST_ROOM);
                continue;
            }
            let span = cell.column_span.max(1) as usize;
            let col_w: i64 = self.columns[c.min(self.columns.len())..(c + span).min(self.columns.len())].iter().sum();
            let text_w = (col_w - cell.text.insets.left - cell.text.insets.right).max(1) as f64;
            let font_scale = cell.text.font_scale as f64 / 100_000.0;
            let mut text_h = (cell.text.insets.top + cell.text.insets.bottom) as f64;
            let para_count = cell.text.paragraphs.len();
            for (i, para) in cell.text.paragraphs.iter().enumerate() {
                let sz_pt = para
                    .runs
                    .iter()
                    .filter_map(|r| r.style.font_size)
                    .max()
                    .or(para.end_style.font_size)
                    .unwrap_or(cell.text.style.font_size) as f64
                    / 100.0
                    * font_scale;
                let sz_emu = sz_pt * EMU_PER_POINT;
                let line_emu = match para.line_spacing {
                    Some(crate::text::LineSpacing::Percent(p)) => 1.2 * sz_emu * (p as f64 / 100_000.0),
                    Some(crate::text::LineSpacing::Points(p)) => (p as f64 / 100.0) * EMU_PER_POINT,
                    None => 1.2 * sz_emu,
                };
                let avail_w = (text_w - para.margin_left as f64).max(1.0);
                let widths = para.runs.iter().flat_map(|r| r.text.chars()).map(|ch| if (ch as u32) >= 0x2e80 { sz_emu } else { 0.55 * sz_emu });
                // The lines a greedy break makes (a character that does not fit starts the next line), not the total width over the line's:
                // 16 kana of 14 pt in 75.6 pt are 4 lines of 5, not 3.
                let lines = if cell.text.wrap {
                    let (mut lines, mut used) = (1.0f64, 0.0f64);
                    for w in widths {
                        if used > 0.0 && used + w > avail_w {
                            lines += 1.0;
                            used = 0.0;
                        }
                        used += w;
                    }
                    lines
                } else {
                    1.0
                };
                if i > 0 {
                    text_h += (para.space_before as f64 / 100.0) * EMU_PER_POINT;
                }
                text_h += lines * line_emu;
                if i + 1 < para_count {
                    text_h += (para.space_after as f64 / 100.0) * EMU_PER_POINT;
                }
            }
            max_h = max_h.max(text_h.round() as Emu);
        }
        max_h
    }

    /// Row heights scaled so that together they fill `height` (the frame),
    /// which is how tall PowerPoint drew the rows after growing them.
    pub fn row_heights(&self, height: Emu) -> Vec<Emu> {
        let base: Vec<Emu> = self
            .rows
            .iter()
            .map(|r| if r.height > 0 { r.height } else { self.row_text_height(r) })
            .collect();
        let stated: Emu = base.iter().sum();
        if stated <= 0 {
            let n = self.rows.len().max(1) as Emu;
            return self.rows.iter().map(|_| height / n).collect();
        }
        if stated >= height {
            return base;
        }
        let mut out: Vec<Emu> = base.iter().map(|&h| h * height / stated).collect();
        // Give rounding leftovers to the last row so the total is exact.
        let total: Emu = out.iter().sum();
        if let Some(last) = out.last_mut() {
            *last += height - total;
        }
        out
    }
}

impl Table {
    /// Each edge two cells share made one line on both cells, as PowerPoint draws it and as the PPTX reader reads it (ODP-41: the upper cell's
    /// `a:lnB` and the left cell's `a:lnR` are drawn there, not the lower cell's `a:lnT` nor the right cell's `a:lnL`). With `old`, the table
    /// before an edit, of the same rows and columns: where one side of an edge changed from `old` and the other did not, the changed one is the
    /// line (a cell's new left is also its left neighbour's right), and an edge neither side of which changed is left as it was. Otherwise (no
    /// `old`, or both sides changed) the upper or left cell's side is the line. So the model holds what is drawn and what reads back after saving
    /// (pptx_edit's `table_cell_text`: a cell's new red left and right were drawn and read back, its neighbours' old sides were kept in the model).
    pub fn share_edges(&mut self, old: Option<&Table>) {
        let same_shape = |o: &Table| o.rows.len() == self.rows.len() && o.rows.iter().zip(&self.rows).all(|(a, b)| a.cells.len() == b.cells.len());
        let old = old.filter(|o| same_shape(o));
        // Sides: 0 left, 1 right, 2 top, 3 bottom.
        let side = |b: &CellBorders, i: usize| [&b.left, &b.right, &b.top, &b.bottom][i].clone();
        let changed = |r: usize, c: usize, i: usize, now: &Table| old.is_none_or(|o| side(&o.rows[r].cells[c].borders, i) != side(&now.rows[r].cells[c].borders, i));
        for r in 0..self.rows.len() {
            for c in 0..self.rows[r].cells.len() {
                // The upper cell's bottom and this one's top; the left cell's right and this one's left.
                let pairs = [(r.checked_sub(1).filter(|&u| c < self.rows[u].cells.len()).map(|u| (u, c)), 3usize, 2usize), (c.checked_sub(1).map(|l| (r, l)), 1, 0)];
                for (other, other_side, my_side) in pairs {
                    let Some((orow, ocol)) = other else { continue };
                    let (mine, theirs) = (changed(r, c, my_side, self), changed(orow, ocol, other_side, self));
                    let line = match (old.is_some(), mine, theirs) {
                        (true, false, false) => continue,
                        (true, true, false) => side(&self.rows[r].cells[c].borders, my_side),
                        _ => side(&self.rows[orow].cells[ocol].borders, other_side),
                    };
                    let set = |b: &mut CellBorders, i: usize, line: Option<Stroke>| *[&mut b.left, &mut b.right, &mut b.top, &mut b.bottom][i] = line;
                    set(&mut self.rows[orow].cells[ocol].borders, other_side, line.clone());
                    set(&mut self.rows[r].cells[c].borders, my_side, line);
                }
            }
        }
    }

    /// A new table of `rows` × `columns` filling `width` × `height`, as
    /// PowerPoint's 表の挿入 makes one in its default style (中間スタイル 2 -
    /// アクセント 1): a dark header row with white bold text, light banded
    /// rows and white lines between the cells, written as the cells' own
    /// formats.
    pub fn new_grid(rows: usize, columns: usize, width: Emu, height: Emu) -> Table {
        use crate::drawing::Color;
        use crate::{Insets, Rgb};
        use crate::text::{TextStyle, VerticalAnchor};
        let (rows, columns) = (rows.max(1), columns.max(1));
        let line = Some(Stroke::solid(Color::WHITE, 12_700));
        let cell = |row: usize| {
            let header = row == 0;
            let style = TextStyle { color: if header { Rgb::WHITE } else { Rgb(0x000000) }, bold: header, ..TextStyle::default() };
            let mut text = TextBody::plain("", style);
            text.insets = Insets { left: 91_440, right: 91_440, top: 45_720, bottom: 45_720 };
            text.anchor = VerticalAnchor::Top;
            let fill = crate::drawing::Fill::Solid(Color::opaque(Rgb(match row {
                0 => 0x4472c4,
                r if r % 2 == 1 => 0xcfd5ea,
                _ => 0xe9ebf5,
            })));
            TableCell {
                text,
                fill,
                borders: CellBorders { left: line.clone(), right: line.clone(), top: line.clone(), bottom: line.clone(), tl_to_br: None, bl_to_tr: None },
                column_span: 1,
                row_span: 1,
                merged: false,
            }
        };
        let column_width = width / columns as Emu;
        let row_height = height / rows as Emu;
        Table {
            // limit-ok: sized by what is already in memory (a table, a sheet, the commands given), not by a number a file declares
            columns: vec![column_width; columns],
            rows: (0..rows).map(|r| TableRow { height: row_height, cells: (0..columns).map(|_| cell(r)).collect(), source: None }).collect(),
            column_sources: Vec::new(),
            style_options: TableStyleOptions::default(),
            style_id: None,
            right_to_left: false,
        }
    }

    /// The table with the cells from (`r0`, `c0`) to (`r1`, `c1`) merged into
    /// the first (セルの結合): it spans them, the others are covered, and
    /// their text follows its own as more paragraphs (as PowerPoint merges).
    /// `None` if the range is one cell or cuts a merged cell.
    pub fn with_merged(&self, (r0, c0): (usize, usize), (r1, c1): (usize, usize)) -> Option<Table> {
        let (r0, r1, c0, c1) = (r0.min(r1), r0.max(r1), c0.min(c1), c0.max(c1));
        if (r0, c0) == (r1, c1) || r1 >= self.rows.len() || c1 >= self.columns.len() {
            return None;
        }
        // No merged cell may stick out of the range.
        for (r, row) in self.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate() {
                if cell.merged || (cell.row_span <= 1 && cell.column_span <= 1) {
                    continue;
                }
                let (re, ce) = (r + cell.row_span.max(1) as usize - 1, c + cell.column_span.max(1) as usize - 1);
                let inside = r >= r0 && re <= r1 && c >= c0 && ce <= c1;
                let apart = re < r0 || r > r1 || ce < c0 || c > c1;
                if !inside && !apart {
                    return None;
                }
            }
        }
        let mut t = self.clone();
        let mut extra: Vec<crate::text::Paragraph> = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                if (r, c) == (r0, c0) {
                    continue;
                }
                let cell = &mut t.rows[r].cells[c];
                if !cell.text.is_empty() {
                    extra.extend(cell.text.paragraphs.iter().cloned());
                }
                // The covered cell keeps its paragraph's format, emptied.
                let emptied = Self::empty_like(cell);
                cell.text = emptied.text;
                cell.merged = true;
                cell.row_span = 1;
                cell.column_span = 1;
            }
        }
        let first = &mut t.rows[r0].cells[c0];
        first.row_span = (r1 - r0 + 1) as u32;
        first.column_span = (c1 - c0 + 1) as u32;
        first.merged = false;
        if !extra.is_empty() {
            // The text moved in takes the first cell's paragraph format.
            let like = first.text.paragraphs.first().cloned().unwrap_or_default();
            if first.text.is_empty() {
                first.text.paragraphs.clear();
            }
            first.text.paragraphs.extend(extra.into_iter().map(|p| crate::text::Paragraph { runs: p.runs, end_style: p.end_style, line_break: false, ..like.clone() }));
        }
        Some(t)
    }

    /// The table with merged cell (`r`, `c`) split back into the cells it
    /// covers (セルの分割), which come back empty; `None` if it spans none.
    pub fn with_split(&self, (r, c): (usize, usize)) -> Option<Table> {
        let cell = self.rows.get(r)?.cells.get(c)?;
        if cell.merged || (cell.row_span <= 1 && cell.column_span <= 1) {
            return None;
        }
        let (rs, cs) = (cell.row_span.max(1) as usize, cell.column_span.max(1) as usize);
        let mut t = self.clone();
        for rr in r..(r + rs).min(t.rows.len()) {
            for cc in c..(c + cs).min(t.columns.len()) {
                let x = &mut t.rows[rr].cells[cc];
                x.merged = false;
                x.row_span = 1;
                x.column_span = 1;
            }
        }
        Some(t)
    }

    /// Whether a cell spans or is covered (rows and columns are inserted and
    /// removed only in tables without).
    pub fn has_merges(&self) -> bool {
        self.rows.iter().flat_map(|r| &r.cells).any(|c| c.merged || c.column_span > 1 || c.row_span > 1)
    }

    /// A cell like `cell` (its fill, borders and text format) without text.
    fn empty_like(cell: &TableCell) -> TableCell {
        let mut text = cell.text.clone();
        let end = text.paragraphs.first().map(|p| p.runs.first().map(|r| r.style.clone()).unwrap_or_else(|| p.end_style.clone())).unwrap_or_default();
        text.paragraphs.truncate(1);
        if let Some(p) = text.paragraphs.first_mut() {
            p.runs.clear();
            p.end_style = end;
        }
        TableCell { text, ..cell.clone() }
    }

    /// For each cell, the cell whose span covers it (row, column): itself for a cell that is not covered.
    fn owners(&self) -> Vec<Vec<(usize, usize)>> {
        let mut owners: Vec<Vec<(usize, usize)>> = self.rows.iter().enumerate().map(|(r, row)| (0..row.cells.len()).map(|c| (r, c)).collect()).collect();
        for (r, row) in self.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate() {
                if cell.merged {
                    continue;
                }
                for rr in r..r + cell.row_span.max(1) as usize {
                    for cc in c..c + cell.column_span.max(1) as usize {
                        if let Some(owner) = owners.get_mut(rr).and_then(|o| o.get_mut(cc)) {
                            *owner = (r, c);
                        }
                    }
                }
            }
        }
        owners
    }

    /// The table with its rows as columns and its columns as rows (spans, heights and widths, and where each came from, turned with them): so that a column is added and
    /// removed as a row is.
    fn transposed(&self) -> Table {
        let columns = self.columns.len();
        let column_source = |c: usize| if self.column_sources.is_empty() { Some(c) } else { self.column_sources.get(c).copied().flatten() };
        Table {
            columns: self.rows.iter().map(|r| r.height).collect(),
            rows: (0..columns)
                .map(|c| TableRow {
                    height: self.columns[c],
                    cells: self.rows.iter().filter_map(|r| r.cells.get(c)).map(|cell| TableCell { row_span: cell.column_span, column_span: cell.row_span, ..cell.clone() }).collect(),
                    source: column_source(c),
                })
                .collect(),
            column_sources: self.rows.iter().map(|r| r.source).collect(),
            ..self.clone()
        }
    }

    /// The table with a new row next to row `row` (below it, or above), like it (PowerPoint's 上に行を挿入・下に行を挿入 and `Rows.Add`: K0158 O3,
    /// `scripts/corpus/k0158_powerpoint_table_rows_win.ps1`): its cells empty but with its cells' fill, borders and text format, as high, and merged across as it is. A new row
    /// between two rows of a cell spanning down is in that cell, which spans one row more. `None` when there is no row `row`.
    pub fn with_row_added(&self, row: usize, below: bool) -> Option<Table> {
        let rows = self.rows.len();
        let like = self.rows.get(row)?;
        let at = row + usize::from(below);
        let owners = self.owners();
        let mut t = self.clone();
        let mut grown = std::collections::HashSet::new();
        let cells = like
            .cells
            .iter()
            .enumerate()
            .map(|(c, cell)| {
                let mut new = TableCell { row_span: 1, column_span: 1, merged: true, ..Self::empty_like(cell) };
                match owners.get(at).and_then(|o| o.get(c)).filter(|&&(r0, _)| at < rows && r0 < at) {
                    // In a span that goes on over the new row's place.
                    Some(&owner) => {
                        if grown.insert(owner) {
                            t.rows[owner.0].cells[owner.1].row_span += 1;
                        }
                    }
                    None => {
                        let (r0, c0) = owners[row][c];
                        if c0 == c {
                            new.merged = false;
                            new.column_span = self.rows[r0].cells[c0].column_span.max(1);
                        }
                    }
                }
                new
            })
            .collect();
        // Made from the row it is like (the writer copies that row's XML: its own fill and borders, not the one above's).
        t.rows.insert(at, TableRow { height: like.height, cells, source: like.source });
        Some(t)
    }

    /// The table without row `at` (PowerPoint's 行の削除, K0158 O3): a cell spanning down over it spans one row less; one spanning down from it leaves its place to the cell
    /// under it (which keeps its own text, as PowerPoint). `None` for its only row.
    pub fn with_row_removed(&self, at: usize) -> Option<Table> {
        if self.rows.len() <= 1 || at >= self.rows.len() {
            return None;
        }
        let owners = self.owners();
        let mut t = self.clone();
        for c in 0..self.rows[at].cells.len() {
            let (r0, c0) = owners[at][c];
            let owner = &self.rows[r0].cells[c0];
            let span = owner.row_span.max(1);
            if c0 != c || span <= 1 {
                continue;
            }
            if r0 < at {
                t.rows[r0].cells[c0].row_span = span - 1;
            } else if let Some(next) = t.rows.get_mut(at + 1).and_then(|r| r.cells.get_mut(c0)) {
                next.merged = false;
                next.row_span = span - 1;
                next.column_span = owner.column_span;
            }
        }
        t.rows.remove(at);
        Some(t)
    }

    /// The table with a new column next to column `column` (right of it, or left), like it and as wide (the table grows; a caller keeping the width narrows the columns), as
    /// `with_row_added` adds a row.
    pub fn with_column_added(&self, column: usize, right: bool) -> Option<Table> {
        Some(self.transposed().with_row_added(column, right)?.transposed())
    }

    /// The table without column `at`, as `with_row_removed` removes a row (the table narrows). `None` for its only column.
    pub fn with_column_removed(&self, at: usize) -> Option<Table> {
        Some(self.transposed().with_row_removed(at)?.transposed())
    }

    /// The table with `line` (`None`: no line) on `edges` of the cells of rows `rows` and columns `columns` (first and last, inclusive), and on the facing edge of the cell across
    /// each outer side (PowerPoint writes both: a cell's top is the cell above's bottom, K0157 O2, `scripts/corpus/k0157_office_table_borders_win.ps1`). The window's 罫線 and
    /// `pptx_set_table_borders` are this.
    pub fn with_borders(&self, rows: (usize, usize), columns: (usize, usize), edges: crate::range_edges::RangeEdges, line: Option<Stroke>) -> Table {
        let mut t = self.clone();
        let (rows, columns) = ((rows.0, rows.1.min(t.rows.len().saturating_sub(1))), (columns.0, columns.1.min(t.columns.len().saturating_sub(1))));
        let mut set = |r: usize, c: usize, side: usize| {
            if let Some(cell) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                let b = &mut cell.borders;
                *[&mut b.top, &mut b.right, &mut b.bottom, &mut b.left, &mut b.tl_to_br, &mut b.bl_to_tr][side] = line.clone();
            }
        };
        for r in rows.0..=rows.1 {
            for c in columns.0..=columns.1 {
                for (side, on) in edges.sides_of((r, c), rows, columns).into_iter().chain([edges.diagonal_down, edges.diagonal_up]).enumerate() {
                    if on {
                        set(r, c, side);
                    }
                }
            }
        }
        for c in columns.0..=columns.1 {
            if edges.top && rows.0 > 0 {
                set(rows.0 - 1, c, 2);
            }
            if edges.bottom {
                set(rows.1 + 1, c, 0);
            }
        }
        for r in rows.0..=rows.1 {
            if edges.left && columns.0 > 0 {
                set(r, columns.0 - 1, 1);
            }
            if edges.right {
                set(r, columns.1 + 1, 3);
            }
        }
        t
    }

    /// The table with its columns narrowed or widened in proportion so that they make `width` (PowerPoint's `Columns.Add` keeps the table's width, K0158 O3).
    pub fn with_width(&self, width: Emu) -> Table {
        let total: Emu = self.columns.iter().sum();
        let mut t = self.clone();
        if total <= 0 || width <= 0 || self.columns.is_empty() {
            return t;
        }
        let mut given = 0;
        let last = t.columns.len() - 1;
        for (i, w) in t.columns.iter_mut().enumerate() {
            *w = if i == last { width - given } else { (*w as i128 * width as i128 / total as i128) as Emu };
            given += *w;
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(heights: &[Emu]) -> Table {
        Table {
            columns: vec![100],
            rows: heights.iter().map(|&height| TableRow { height, cells: Vec::new(), source: None }).collect(),
            column_sources: Vec::new(),
            style_options: TableStyleOptions::default(),
            style_id: None,
            right_to_left: false,
        }
    }

    #[test]
    fn rows_grow_to_the_frame() {
        assert_eq!(table(&[100, 300]).row_heights(800), vec![200, 600]);
        assert_eq!(table(&[100, 100, 100]).row_heights(1000), vec![333, 333, 334]);
    }

    /// K0145 X2 (PowerPoint's PDF, `scripts/corpus/gen_k0145_pptx_vertical_cells.py`): a cell of vertical writing does not make its row
    /// taller (its insets and 2 pt count), and an across cell's lines are those a greedy break makes: 16 kana of 14 pt in a column of 90 pt
    /// less 14.4 pt of insets are 4 lines of 5 (PowerPoint's row: 4 x 16.8 + 7.2 = 74.4 pt), not 3.
    #[test]
    fn a_vertical_cell_does_not_grow_its_row_and_lines_break_greedily() {
        let pt = crate::geometry::EMU_PER_POINT;
        let cell = |text: &str, vertical: bool| {
            let mut body = TextBody::plain(text, crate::text::TextStyle { font_size: 1400, ..Default::default() });
            body.wrap = true;
            body.insets = crate::text::Insets { left: 91_440, right: 91_440, top: 45_720, bottom: 45_720 };
            body.vertical = vertical;
            TableCell { text: body, fill: Fill::default(), borders: CellBorders::default(), column_span: 1, row_span: 1, merged: false }
        };
        let kana = "縦".repeat(16);
        let mut t = table(&[91_440]);
        t.columns = vec![90 * pt];
        t.rows[0].cells = vec![cell(&kana, true)];
        assert_eq!(t.row_text_height(&t.rows[0]), 91_440 + 2 * pt, "a vertical cell: its insets and the 2 pt PowerPoint leaves between them");
        t.rows[0].cells = vec![cell(&kana, false)];
        let row = t.row_text_height(&t.rows[0]) as f64 / pt as f64;
        assert!((row - 74.4).abs() < 0.01, "16 kana across: {row} pt");
    }

    #[test]
    fn rows_taller_than_the_frame_keep_their_height() {
        assert_eq!(table(&[500, 500]).row_heights(600), vec![500, 500]);
    }
}
