// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 限られたグリッド表示 (#273): making the grid larger. The + after the last column and below the last row (one column or row by a press; a right press asks how many), and a paste that
//! is larger than the grid (it grows to hold it, in the paste's undo step). The grid never grows otherwise (the arrow keys, Tab and Enter stop at its edge: `grid_caps`).
//! The size is the sheet's hidden name `_ibis_grid` (`ibis_doc_model::grid_size`), changed by `SheetCommand::SetGrid`.

use gpui_kit::*;
use ibis_doc_model::grid_size::{MAX_GRID_COLUMNS, MAX_GRID_ROWS};
use ibis_doc_model::{Command, SheetCommand, sheet_command::Axis};

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::{format, text};

#[ibis_office_macros::editor_ext(GridEdit)]
impl BaseEditor {
    /// The grid made `n` columns or rows larger (to at most 100 columns, 1000 rows: a press at the largest says so).
    pub(crate) fn grid_add(&mut self, axis: Axis, n: u32, cx: &mut Context<Self>) {
        if !crate::shell::settings_dialog::limited_grid() {
            return;
        }
        let guard = if axis == Axis::Columns { super::protection::Guarded::InsertColumns } else { super::protection::Guarded::InsertRows };
        if self.protection_refuses(guard, cx) {
            return;
        }
        self.commit_cell_edit(cx);
        let (columns, rows) = self.grid_caps();
        let (new_columns, new_rows) = match axis {
            Axis::Columns => ((columns + n).min(MAX_GRID_COLUMNS), rows),
            Axis::Rows => (columns, (rows + n).min(MAX_GRID_ROWS)),
        };
        if (new_columns, new_rows) == (columns, rows) {
            self.status = Some(text(if axis == Axis::Columns { "xlsx.grid.at-limit-columns" } else { "xlsx.grid.at-limit-rows" }).into());
            return cx.notify();
        }
        let slide = self.current_slide;
        self.run_sheet(vec![Command::Sheet(SheetCommand::SetGrid { sheet: slide, columns: new_columns, rows: new_rows })], cx);
        cx.notify();
    }

    /// The selection brought inside the grid (T21: an undo or a redo that made the grid smaller, a pasted range that was selected and is no more): each range ends at the grid's last column
    /// and row at most. Nothing changes where the setting is off or the selection is inside.
    pub(crate) fn grid_keep_selection_inside(&mut self) {
        if !crate::shell::settings_dialog::limited_grid() {
            return;
        }
        let (columns, rows) = self.grid_caps();
        let ranges = self.selected_ranges();
        let inside: Vec<ibis_doc_model::CellRange> = ranges
            .iter()
            .map(|r| ibis_doc_model::CellRange {
                first_row: r.first_row.min(rows - 1),
                last_row: r.last_row.min(rows - 1),
                first_column: r.first_column.min(columns - 1),
                last_column: r.last_column.min(columns - 1),
            })
            .collect();
        if inside != ranges {
            self.set_selected_ranges(&inside);
        }
    }

    /// The grid made as small as its data lets it be: the last column or row that holds a cell or a merge (never less than 1) is its end. Empty lines past it go.
    pub(crate) fn grid_shrink(&mut self, axis: Axis, cx: &mut Context<Self>) {
        if !crate::shell::settings_dialog::limited_grid() {
            return;
        }
        let guard = if axis == Axis::Columns { super::protection::Guarded::DeleteColumns } else { super::protection::Guarded::DeleteRows };
        if self.protection_refuses(guard, cx) {
            return;
        }
        self.commit_cell_edit(cx);
        let Some((_, sheet)) = self.current_sheet() else { return };
        let (mut used_columns, mut used_rows) = (1u32, 1u32);
        for cell in sheet.cells.iter() {
            used_columns = used_columns.max(cell.column + 1);
            used_rows = used_rows.max(cell.row + 1);
        }
        for m in &sheet.merges {
            used_columns = used_columns.max(m.last_column + 1);
            used_rows = used_rows.max(m.last_row + 1);
        }
        let (columns, rows) = self.grid_caps();
        let (new_columns, new_rows) = if axis == Axis::Columns { (used_columns.min(columns), rows) } else { (columns, used_rows.min(rows)) };
        if (new_columns, new_rows) == (columns, rows) {
            return;
        }
        let slide = self.current_slide;
        self.run_sheet(vec![Command::Sheet(SheetCommand::SetGrid { sheet: slide, columns: new_columns, rows: new_rows })], cx);
        cx.notify();
    }

    /// Tab or Shift+Tab on a +: the + of the columns goes on to the + of the rows (Shift+Tab back to the last cell of the sheet); the + of the rows goes back to the sheet (Shift+Tab to the + of the columns).
    pub(crate) fn grid_plus_tab(&mut self, axis: Axis, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let [columns, rows] = self.wb().grid_plus_focus.clone();
        match (axis, forward) {
            (Axis::Columns, true) => rows.focus(window, cx),
            (Axis::Rows, false) => columns.focus(window, cx),
            _ => self.focus_handle.focus(window, cx),
        }
        cx.notify();
    }

    /// The right press on a +: its menu (insert several…, shrink the empty ones).
    pub(crate) fn grid_plus_menu(&mut self, axis: Axis, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        use crate::shell::chrome::{MenuEntry, MenuItem};
        let (insert, shrink) = if axis == Axis::Columns { ("xlsx.grid.menu-insert-columns", "xlsx.grid.menu-shrink-columns") } else { ("xlsx.grid.menu-insert-rows", "xlsx.grid.menu-shrink-rows") };
        let entries: Vec<MenuEntry> = vec![
            MenuItem::tr(insert).icon("add").on(move |this, window, cx| this.grid_add_ask(axis, window, cx)).into(),
            MenuItem::tr(shrink).on(move |this, _, cx| this.grid_shrink(axis, cx)).into(),
        ];
        self.open_popup_menu(entries, position, window, cx);
    }

    /// How many to add: a question with the number to fill in (1 to what the grid can still take).
    pub(crate) fn grid_add_ask(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        let (columns, rows) = self.grid_caps();
        let room = match axis {
            Axis::Columns => MAX_GRID_COLUMNS.saturating_sub(columns),
            Axis::Rows => MAX_GRID_ROWS.saturating_sub(rows),
        };
        if room == 0 {
            self.status = Some(text(if axis == Axis::Columns { "xlsx.grid.at-limit-columns" } else { "xlsx.grid.at-limit-rows" }).into());
            return cx.notify();
        }
        let (title, message) = if axis == Axis::Columns { ("xlsx.grid.add-columns-title", "xlsx.grid.add-columns-message") } else { ("xlsx.grid.add-rows-title", "xlsx.grid.add-rows-message") };
        let message = format(message, &[("max", &room.to_string())]);
        self.ask_count(text(title), message.into(), 1, 1, room, std::rc::Rc::new(move |this: &mut BaseEditor, n, cx| this.grid_add(axis, n, cx)), window, cx);
    }

    /// The commands of a paste with the grid made as large as the cells they put need (put first, so that one undo takes both back). The cells and merges beyond the largest
    /// size are left out and the status says so (T34: the paste is never dropped without a word).
    pub(crate) fn grid_for_paste(&mut self, commands: &mut Vec<Command>) {
        if !crate::shell::settings_dialog::limited_grid() {
            return;
        }
        let slide = self.current_slide;
        let (columns, rows) = self.grid_caps();
        let (mut need_columns, mut need_rows) = (columns, rows);
        let mut trimmed = false;
        for command in commands.iter_mut() {
            match command {
                Command::Sheet(SheetCommand::SetCells { sheet, edits }) if *sheet == slide => {
                    let before = edits.len();
                    edits.retain(|e| e.column < MAX_GRID_COLUMNS && e.row < MAX_GRID_ROWS);
                    trimmed |= edits.len() != before;
                    for e in edits.iter() {
                        need_columns = need_columns.max(e.column + 1);
                        need_rows = need_rows.max(e.row + 1);
                    }
                }
                Command::Sheet(SheetCommand::PasteMerge { sheet, range }) if *sheet == slide => {
                    need_columns = need_columns.max(range.last_column + 1);
                    need_rows = need_rows.max(range.last_row + 1);
                }
                _ => {}
            }
        }
        let (need_columns, need_rows) = (need_columns.min(MAX_GRID_COLUMNS), need_rows.min(MAX_GRID_ROWS));
        if (need_columns, need_rows) != (columns, rows) {
            commands.insert(0, Command::Sheet(SheetCommand::SetGrid { sheet: slide, columns: need_columns, rows: need_rows }));
        }
        if trimmed {
            self.status = Some(format("xlsx.grid.paste-trimmed", &[("columns", &crate::shell::i18n::plural("count.columns", Some(MAX_GRID_COLUMNS as u64), &[])), ("rows", &crate::shell::i18n::plural("count.rows", Some(MAX_GRID_ROWS as u64), &[]))]).into());
        }
    }
}

/// 行・列の挿入と削除 (#273, T15, T41 to T44): the grid follows. `commands` is what inserts or deletes `count` lines of `axis` from `at`; the size is made what it must be after it (put
/// after them, so that one undo takes all back). An insertion that would take the grid beyond 100 columns or 1000 rows is refused (false; the status says so); a deletion takes the
/// lines it removes from the grid (never to less than 1 line), and the data the sheet still has keeps the grid large enough (`size`).
#[ibis_office_macros::editor_ext(GridLines)]
impl BaseEditor {
    pub(crate) fn grid_follow_lines(&mut self, axis: Axis, at: u32, count: u32, insert: bool, commands: &mut Vec<Command>) -> bool {
        if !crate::shell::settings_dialog::limited_grid() {
            return true;
        }
        let (columns, rows) = self.grid_caps();
        let (size, max) = if axis == Axis::Columns { (columns, MAX_GRID_COLUMNS) } else { (rows, MAX_GRID_ROWS) };
        let new_size = if insert {
            if at > size {
                return true;
            }
            if size + count > max {
                self.status = Some(text(if axis == Axis::Columns { "xlsx.grid.at-limit-columns" } else { "xlsx.grid.at-limit-rows" }).into());
                return false;
            }
            size + count
        } else {
            let gone = size.saturating_sub(at).min(count);
            size.saturating_sub(gone).max(1)
        };
        if new_size != size {
            let (new_columns, new_rows) = if axis == Axis::Columns { (new_size, rows) } else { (columns, new_size) };
            commands.push(Command::Sheet(SheetCommand::SetGrid { sheet: self.current_slide, columns: new_columns, rows: new_rows }));
        }
        true
    }

    /// 上に・下に（左に・右に）n 行（列）を挿入…: asks how many, then inserts them at the selected line (or after it).
    pub(crate) fn grid_insert_lines_ask(&mut self, axis: Axis, after: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (columns, rows) = self.grid_caps();
        let room = if axis == Axis::Columns { MAX_GRID_COLUMNS.saturating_sub(columns) } else { MAX_GRID_ROWS.saturating_sub(rows) };
        if room == 0 {
            self.status = Some(text(if axis == Axis::Columns { "xlsx.grid.at-limit-columns" } else { "xlsx.grid.at-limit-rows" }).into());
            return cx.notify();
        }
        let (title, message) = if axis == Axis::Columns { ("xlsx.grid.add-columns-title", "xlsx.grid.add-columns-message") } else { ("xlsx.grid.add-rows-title", "xlsx.grid.add-rows-message") };
        let message = format(message, &[("max", &room.to_string())]);
        self.ask_count(text(title), message.into(), 1, 1, room, std::rc::Rc::new(move |this: &mut BaseEditor, n, cx| this.grid_insert_lines(axis, after, n, cx)), window, cx);
    }

    pub(crate) fn grid_insert_lines(&mut self, axis: Axis, after: bool, n: u32, cx: &mut Context<Self>) {
        let guard = if axis == Axis::Rows { super::protection::Guarded::InsertRows } else { super::protection::Guarded::InsertColumns };
        if self.protection_refuses(guard, cx) {
            return;
        }
        self.commit_cell_edit(cx);
        let Some(r) = self.selected_range() else { return };
        let (first, last) = if axis == Axis::Rows { (r.first_row, r.last_row) } else { (r.first_column, r.last_column) };
        let at = if after { last + 1 } else { first };
        let slide = self.current_slide;
        let mut commands = vec![Command::Sheet(SheetCommand::Insert { sheet: slide, axis, at, count: n })];
        if self.grid_follow_lines(axis, at, n, true, &mut commands) {
            self.run_sheet(commands, cx);
        }
        cx.notify();
    }
}
