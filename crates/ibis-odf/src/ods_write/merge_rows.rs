// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The merged ranges of a sheet met row by row, from the top: which of them a row is in, and how far down the rows stay alike (#249). The work goes with the rows
//! written and the merges in them, not with the cells the merges cover: a merge of a whole column is a million of those.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use ibis_doc_model::CellRange;

/// Cells of a row side by side that are written alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub column: u32,
    pub count: u32,
    /// `table:covered-table-cell`: in a merge, and not its first cell.
    pub covered: bool,
}

pub(super) struct MergeRows<'a> {
    /// By first row.
    merges: Vec<&'a CellRange>,
    next: usize,
    /// The merges the row is in, by first column (and by place in `merges`, where ranges that overlap share one).
    active: BTreeMap<(u32, usize), &'a CellRange>,
    ends: BinaryHeap<Reverse<(u32, u32, usize)>>,
}

impl<'a> MergeRows<'a> {
    pub fn new(merges: &'a [CellRange]) -> Self {
        let mut merges: Vec<&CellRange> = merges.iter().collect();
        merges.sort_by_key(|m| m.first_row);
        Self { merges, next: 0, active: BTreeMap::new(), ends: BinaryHeap::new() }
    }

    /// Goes to `row` (never back).
    pub fn go_to(&mut self, row: u32) {
        while let Some(&Reverse((last, column, at))) = self.ends.peek()
            && last < row
        {
            self.ends.pop();
            self.active.remove(&(column, at));
        }
        while let Some(m) = self.merges.get(self.next)
            && m.first_row <= row
        {
            if m.last_row >= row {
                self.active.insert((m.first_column, self.next), m);
                self.ends.push(Reverse((m.last_row, m.first_column, self.next)));
            }
            self.next += 1;
        }
    }

    /// Whether a merge is in `row`.
    pub fn covers(&self, row: u32) -> bool {
        debug_assert!(self.active.values().all(|m| m.last_row >= row));
        !self.active.is_empty()
    }

    /// The row up to which (not with it) the rows from `row` on have the same covered cells. The first and the last row of a merge stand alone: its cells and
    /// the borders at its end are in them.
    pub fn alike_until(&self, row: u32) -> u32 {
        if self.active.values().any(|m| m.first_row == row) {
            return row + 1;
        }
        let starts = self.merges.get(self.next).map_or(u32::MAX, |m| m.first_row);
        let ends = self.ends.peek().map_or(u32::MAX, |e| e.0.0);
        starts.min(ends).max(row + 1)
    }

    /// The rows and columns the merge whose first cell is in `column` of `row` spans.
    pub fn span(&self, row: u32, column: u32) -> Option<(u32, u32)> {
        let m = self.active.range((column, 0)..=(column, usize::MAX)).map(|(_, m)| m).find(|m| m.first_row == row)?;
        Some((m.last_row - m.first_row + 1, m.last_column - m.first_column + 1))
    }

    /// What `row` is made of from the left: its covered cells, and one by one the first cells of its merges and the cells of `columns` no merge covers.
    pub fn pieces(&self, row: u32, columns: impl Iterator<Item = u32>) -> Vec<Piece> {
        let single = |column| Piece { column, count: 1, covered: false };
        let mut all: Vec<Piece> = columns.map(single).collect();
        for m in self.active.values() {
            let first = if m.first_row == row {
                all.push(single(m.first_column));
                m.first_column + 1
            } else {
                m.first_column
            };
            if first <= m.last_column {
                all.push(Piece { column: first, count: m.last_column - first + 1, covered: true });
            }
        }
        all.sort_unstable_by_key(|p| (p.column, !p.covered));
        let mut next = 0;
        all.retain_mut(|p| {
            let end = p.column + p.count;
            if end <= next {
                return false;
            }
            p.column = p.column.max(next);
            p.count = end - p.column;
            next = end;
            true
        });
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(first_row: u32, last_row: u32, first_column: u32, last_column: u32) -> CellRange {
        CellRange { first_row, last_row, first_column, last_column }
    }

    /// The rows walked in jumps have the covered cells that looking every cell up gives, with ranges side by side, one in the other's rows, and overlapping ones.
    #[test]
    fn the_rows_have_the_cells_the_merges_cover() {
        let merges = [range(2, 9, 1, 3), range(0, 1_048_575, 6, 6), range(4, 4, 8, 16_383), range(9, 12, 4, 5), range(11, 14, 5, 7), range(20, 20, 0, 1)];
        let mut walk = MergeRows::new(&merges);
        let mut row = 0;
        let mut steps = 0;
        while row < 1_048_576 {
            walk.go_to(row);
            let end = walk.alike_until(row).min(1_048_576);
            let pieces = walk.pieces(row, [0, 2, 9].into_iter());
            for r in [row, end - 1] {
                for column in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 16_383] {
                    let covered = merges.iter().any(|m| (m.first_row..=m.last_row).contains(&r) && (m.first_column..=m.last_column).contains(&column) && (r, column) != (m.first_row, m.first_column));
                    let here = pieces.iter().find(|p| (p.column..p.column + p.count).contains(&column));
                    assert_eq!(here.is_some_and(|p| p.covered), covered, "row {r} column {column}: {pieces:?}");
                }
            }
            row = end;
            steps += 1;
        }
        assert!(steps < 30, "{steps} steps");
        assert!(walk.pieces(1_048_575, std::iter::empty()).iter().any(|p| p.column == 6 && p.covered));
    }
}
