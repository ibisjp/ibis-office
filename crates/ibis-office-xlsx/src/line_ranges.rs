// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The rows (columns) a command acts on, from everything selected (#430). Every command on whole lines takes them from here, whatever it is given by (a header's
//! menu, a cell's, the menu bar, the keys, the line between two headers), so that none of them acts on the first range only or decides by itself what several
//! ranges mean. `tests/issue430_line_ranges_rule.rs` holds the commands to it.
//!
//! What Excel does with several ranges was measured on Excel for Windows (`scripts/corpus/excel_mixed_lines_430_win.ps1` and section 2 of
//! `tasks/doc/test-design/issue-430-header-right-click-selection.md`): each range gives the lines it covers, be it whole lines or cells.
use gpui_kit::Context;
use ibis_doc_model::CellRange;
use ibis_doc_model::sheet_command::Axis;

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;

/// What a command does with several ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineUse {
    /// Each line once, however many ranges it is in (hiding, sizes).
    Joined,
    /// Each range on its own, with its own count; refused when two of them share a line (inserting, deleting).
    Apart,
    /// One range only; several are refused (grouping).
    Single,
}

/// The lines, first and last, of one range.
pub(crate) type LineSpan = (u32, u32);

pub(crate) fn span(range: &CellRange, axis: Axis) -> LineSpan {
    match axis {
        Axis::Columns => (range.first_column, range.last_column),
        Axis::Rows => (range.first_row, range.last_row),
    }
}

/// `spans` in order, those that share a line or stand side by side made one.
fn join(mut spans: Vec<LineSpan>) -> Vec<LineSpan> {
    spans.sort_unstable();
    let mut out: Vec<LineSpan> = Vec::new();
    for (first, last) in spans {
        match out.last_mut() {
            Some(before) if first <= before.1.saturating_add(1) => before.1 = before.1.max(last),
            _ => out.push((first, last)),
        }
    }
    out
}

/// The lines of `axis` that `ranges` cover, from the first on, or the id of the text that says why the command is refused.
pub(crate) fn line_spans(ranges: &[CellRange], axis: Axis, how: LineUse) -> Result<Vec<LineSpan>, &'static str> {
    let mut spans: Vec<LineSpan> = ranges.iter().map(|r| span(r, axis)).collect();
    match how {
        LineUse::Joined => Ok(join(spans)),
        LineUse::Single if spans.len() > 1 => Err("_xlsx.cannot-use-on-multiple-selections"),
        LineUse::Single => Ok(spans),
        LineUse::Apart => {
            spans.sort_unstable();
            if spans.windows(2).any(|w| w[1].0 <= w[0].1) { Err("xlsx.selection.overlapping") } else { Ok(spans) }
        }
    }
}

/// Whether line `index` is in one of `spans` (in order and apart, as `join` gives them).
pub(crate) fn in_spans(spans: &[LineSpan], index: u32) -> bool {
    let after = spans.partition_point(|&(first, _)| first <= index);
    after > 0 && index <= spans[after - 1].1
}

#[ibis_office_macros::editor_ext(LineRanges)]
impl BaseEditor {
    /// The lines of `axis` a command acts on, in order. `None` when nothing is selected or the command is refused: the status bar then says why.
    pub(crate) fn command_lines(&mut self, axis: Axis, how: LineUse, cx: &mut Context<Self>) -> Option<Vec<LineSpan>> {
        match line_spans(&self.selected_ranges(), axis, how) {
            Ok(spans) => (!spans.is_empty()).then_some(spans),
            Err(why) => {
                self.status = Some(text(why));
                cx.notify();
                None
            }
        }
    }

    /// The lines of `axis` in anything selected, joined: the headers drawn as selected (Excel lights those of every range).
    pub(crate) fn selected_lines(&self, axis: Axis) -> Vec<LineSpan> {
        join(self.selected_ranges().iter().map(|r| span(r, axis)).collect())
    }

    /// The ranges selected that are whole lines of `axis`, as their lines (joined).
    pub(crate) fn whole_lines(&self, axis: Axis) -> Vec<LineSpan> {
        let Some((_, sheet)) = self.current_sheet() else { return Vec::new() };
        let (columns, rows) = self.sheet_extent(sheet);
        let whole = |r: &CellRange| match axis {
            Axis::Columns => r.first_row == 0 && r.last_row + 1 >= rows,
            Axis::Rows => r.first_column == 0 && r.last_column + 1 >= columns,
        };
        join(self.selected_ranges().iter().filter(|r| whole(r)).map(|r| span(r, axis)).collect())
    }

    /// The lines a press on the header of line `index` (or on the line after it) is for: every line selected whole when it is one of them, else that line only.
    pub(crate) fn pressed_lines(&self, axis: Axis, index: u32) -> Vec<LineSpan> {
        let whole = self.whole_lines(axis);
        if whole.iter().any(|&(first, last)| (first..=last).contains(&index)) { whole } else { vec![(index, index)] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(a: u32, b: u32) -> CellRange {
        CellRange { first_row: a, last_row: b, first_column: 0, last_column: 9 }
    }

    /// The headers of every range are lit, and none between them.
    #[test]
    fn the_lines_of_every_range_are_lit() {
        let spans = join(vec![(7, 9), (1, 1), (2, 3)]);
        let lit: Vec<u32> = (0..12).filter(|&i| in_spans(&spans, i)).collect();
        assert_eq!(lit, [1, 2, 3, 7, 8, 9]);
        assert!(!in_spans(&[], 0));
    }

    /// As Excel: B2,B5 are rows 2 and 5, and share their column; a whole row shares every column with a whole column.
    #[test]
    fn what_each_use_makes_of_several_ranges() {
        let apart = [rows(4, 5), rows(1, 1)];
        assert_eq!(line_spans(&apart, Axis::Rows, LineUse::Apart), Ok(vec![(1, 1), (4, 5)]));
        assert_eq!(line_spans(&apart, Axis::Rows, LineUse::Joined), Ok(vec![(1, 1), (4, 5)]));
        assert!(line_spans(&apart, Axis::Rows, LineUse::Single).is_err());
        assert!(line_spans(&apart, Axis::Columns, LineUse::Apart).is_err(), "both cover columns 0 to 9");
        assert_eq!(line_spans(&apart, Axis::Columns, LineUse::Joined), Ok(vec![(0, 9)]));
        // Side by side: two ranges to insert at, one to hide.
        let beside = [rows(1, 2), rows(3, 3)];
        assert_eq!(line_spans(&beside, Axis::Rows, LineUse::Apart), Ok(vec![(1, 2), (3, 3)]));
        assert_eq!(line_spans(&beside, Axis::Rows, LineUse::Joined), Ok(vec![(1, 3)]));
        // The same range twice, and one inside another.
        assert!(line_spans(&[rows(1, 1), rows(1, 1)], Axis::Rows, LineUse::Apart).is_err());
        assert_eq!(line_spans(&[rows(1, 5), rows(2, 3)], Axis::Rows, LineUse::Joined), Ok(vec![(1, 5)]));
        assert_eq!(line_spans(&[rows(2, 3)], Axis::Rows, LineUse::Single), Ok(vec![(2, 3)]));
        assert_eq!(line_spans(&[], Axis::Rows, LineUse::Apart), Ok(vec![]));
    }
}
