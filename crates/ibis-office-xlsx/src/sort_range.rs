// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a sort command sorts, by what is selected, as Excel does (K0397, measured on Excel for Windows on 2026-12-24): one cell stands for the data round it (its table, the range of the filter, or the
//! current region); a part of one row or column with data beside it is asked about (並べ替える範囲の確認); cells of several rows and columns are sorted as they are. Every sort command goes through `start_sort`.
use crate::ext::*;
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use gpui_kit::*;
use ibis_doc_model::sheet_command::SortBy;
use ibis_doc_model::{CellRange, Command, Sheet, SheetCommand};

/// The sort commands of データ and of the cell's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SortJob {
    /// 昇順 (true) or 降順.
    Values(bool),
    CellColor,
    FontColor,
    Icon,
    /// 並べ替え…: the pane with the conditions.
    Pane,
}

/// The rows to sort, the column of the active cell, and whether the first row is a heading, which stays on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SortTarget {
    pub(crate) range: CellRange,
    pub(crate) column: u32,
    pub(crate) header: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SortPlan {
    Sort(SortTarget),
    /// There is data beside the part of a row or column that is selected: the whole of the data, or only what is selected.
    Ask { data: SortTarget, selected: SortTarget },
    /// Nothing to sort: the key of the words that say why.
    Refused(&'static str),
}

/// 並べ替える範囲の確認, open.
pub(crate) struct SortAsk {
    job: SortJob,
    data: SortTarget,
    selected: SortTarget,
    /// 隣のデータも含めて並べ替える (what the dialog opens with), or 選択した範囲だけを並べ替える.
    pub(crate) expand: bool,
}

fn filled(sheet: &Sheet, row: u32, column: u32) -> bool {
    sheet.cell(row, column).is_some_and(|x| !x.value.is_empty() || x.formula.is_some())
}

fn contains(range: CellRange, row: u32, column: u32) -> bool {
    (range.first_row..=range.last_row).contains(&row) && (range.first_column..=range.last_column).contains(&column)
}

/// The smallest range round what `range` holds; `None`: it holds nothing.
fn filled_part(sheet: &Sheet, range: CellRange) -> Option<CellRange> {
    let columns = range.first_column..=range.last_column;
    let held = sheet.cells_in_rows(range.first_row, range.last_row).iter().filter(|c| columns.contains(&c.column) && (!c.value.is_empty() || c.formula.is_some()));
    held.fold(None, |found: Option<CellRange>, c| {
        let r = found.unwrap_or(CellRange { first_row: c.row, first_column: c.column, last_row: c.row, last_column: c.column });
        Some(CellRange { first_row: r.first_row.min(c.row), first_column: r.first_column.min(c.column), last_row: r.last_row.max(c.row), last_column: r.last_column.max(c.column) })
    })
}

/// `region` with the merged cells that hold something and touch one of its sides (all the cells of a merge but the first are empty in the sheet). `merges`: by their first row; down and then up, so that a
/// column of them is taken in one call.
fn with_merges_beside(merges: &[CellRange], region: CellRange) -> CellRange {
    let grow = |r: CellRange, m: &CellRange| {
        let rows = m.first_row <= r.last_row && m.last_row >= r.first_row;
        let columns = m.first_column <= r.last_column && m.last_column >= r.first_column;
        let next_rows = m.first_row <= r.last_row + 1 && m.last_row + 1 >= r.first_row;
        let next_columns = m.first_column <= r.last_column + 1 && m.last_column + 1 >= r.first_column;
        if !(rows && next_columns || columns && next_rows) {
            return r;
        }
        CellRange { first_row: r.first_row.min(m.first_row), first_column: r.first_column.min(m.first_column), last_row: r.last_row.max(m.last_row), last_column: r.last_column.max(m.last_column) }
    };
    merges.iter().rev().fold(merges.iter().fold(region, grow), grow)
}

/// The current region: `from` grown while the rows and columns next to it hold something. Each cell beside it is looked at once.
pub(crate) fn current_region(sheet: &Sheet, from: CellRange) -> CellRange {
    let mut r = from;
    let mut merges: Vec<CellRange> = sheet.merges.iter().filter(|m| filled(sheet, m.first_row, m.first_column)).copied().collect();
    merges.sort_unstable_by_key(|m| (m.first_row, m.first_column));
    // What is known to be empty beside each side: the span looked at while the side stood where it is.
    let mut seen: [Option<(u32, u32)>; 4] = [None; 4];
    let unseen = |seen: &mut Option<(u32, u32)>, (from, to): (u32, u32), hit: &dyn Fn(u32) -> bool| {
        let found = match *seen {
            Some((a, b)) => (from..a).chain(b + 1..=to).any(hit),
            None => (from..=to).any(hit),
        };
        *seen = (!found).then_some((from, to));
        found
    };
    loop {
        let before = r;
        let across = (r.first_column, r.last_column);
        if r.first_row > 0 && unseen(&mut seen[0], across, &|c| filled(sheet, r.first_row - 1, c)) {
            r.first_row -= 1;
        }
        if unseen(&mut seen[1], across, &|c| filled(sheet, r.last_row + 1, c)) {
            r.last_row += 1;
        }
        let down = (r.first_row, r.last_row);
        if r.first_column > 0 && unseen(&mut seen[2], down, &|x| filled(sheet, x, r.first_column - 1)) {
            r.first_column -= 1;
        }
        if unseen(&mut seen[3], down, &|x| filled(sheet, x, r.last_column + 1)) {
            r.last_column += 1;
        }
        if r == before {
            r = with_merges_beside(&merges, r);
            if r == before {
                break r;
            }
            seen = [None; 4];
        }
    }
}

/// Whether the first row of `range` is a heading, as Excel guesses: bold, or text over a number.
pub(crate) fn has_heading(sheet: &Sheet, range: CellRange) -> bool {
    (range.first_column..=range.last_column).any(|c| {
        let top = sheet.cell(range.first_row, c);
        top.is_some_and(|x| sheet.styles[x.style as usize].bold)
            || (matches!(top.map(|x| &x.value), Some(ibis_doc_model::CellValue::Text(_))) && matches!(sheet.cell(range.first_row + 1, c).map(|x| &x.value), Some(ibis_doc_model::CellValue::Number(_))))
    })
}

/// The table or the filtered range the cell is in, with whether it has a heading (known, not guessed). A table's total rows stay where they are.
fn table_round(sheet: &Sheet, row: u32, column: u32) -> Option<(CellRange, bool)> {
    let table = sheet.tables.iter().find(|t| contains(t.range, row, column)).map(|t| (CellRange { last_row: t.range.last_row.saturating_sub(t.totals_rows).max(t.range.first_row), ..t.range }, t.header_rows > 0));
    table.or_else(|| sheet.auto_filter.as_ref().filter(|f| contains(f.range, row, column)).map(|f| (f.range, true)))
}

#[ibis_office_macros::editor_ext(SortRange)]
impl BaseEditor {
    /// What a sort command does with what is selected now.
    pub(crate) fn sort_plan(&self) -> SortPlan {
        const NO_DATA: SortPlan = SortPlan::Refused("query.no-data");
        let (Some((column, row)), Some((_, sheet)), Some(selected)) = (self.current_cell(), self.current_sheet(), self.selected_range()) else { return NO_DATA };
        if self.selected_ranges().len() > 1 {
            return SortPlan::Refused("_xlsx.cannot-use-on-multiple-selections");
        }
        // (The active cell may be beside the data: an empty cell that touches it, the first cell of a whole row. The nearest column of the data.)
        let target = |range: CellRange, header: bool| SortTarget { range, column: column.clamp(range.first_column, range.last_column), header };
        let cell = sheet.merge_at(row, column).unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
        // The data round `from`: its table, the range of the filter, or what the region holds.
        let data_round = |from: CellRange| {
            if let Some((range, header)) = table_round(sheet, row, column).filter(|(r, _)| contains(*r, from.first_row, from.first_column) && contains(*r, from.last_row, from.last_column)) {
                return Some(target(range, header));
            }
            // (The cells of a merge but its first are empty: the last merge of the data is taken in whole.)
            filled_part(sheet, current_region(sheet, from)).map(|range| crate::whole_merges(sheet, range)).map(|range| target(range, has_heading(sheet, range)))
        };
        if selected == cell {
            return data_round(cell).map_or(NO_DATA, SortPlan::Sort);
        }
        let Some(held) = filled_part(sheet, selected) else { return NO_DATA };
        let Some(data) = data_round(held) else { return NO_DATA };
        // Whole rows and columns: as far as they hold something.
        let (whole_columns, whole_rows) = (self.is_entire_columns_selected(), self.is_entire_rows_selected());
        let mut part = selected;
        if whole_columns {
            (part.first_row, part.last_row) = (held.first_row, held.last_row);
        }
        if whole_rows {
            (part.first_column, part.last_column) = (held.first_column, held.last_column);
        }
        // The heading of the data is the selection's too: it is the selection's first row, or the row above it (Excel finds it there, and the pane names the columns by it). Rows further down have none.
        let chosen = match part.first_row.checked_sub(data.range.first_row) {
            Some(0) => target(part, data.header),
            Some(1) if data.header => target(CellRange { first_row: data.range.first_row, ..part }, true),
            Some(_) => target(part, false),
            None => target(part, has_heading(sheet, part)),
        };
        let one_line = selected.first_row == selected.last_row || selected.first_column == selected.last_column;
        if !one_line || chosen.range == data.range {
            return SortPlan::Sort(chosen);
        }
        // (A whole column sorted alone takes its heading along: measured.)
        SortPlan::Ask { data, selected: if whole_columns { target(part, false) } else { chosen } }
    }

    /// The way of every sort command to what it sorts. `None`: a protected sheet or nothing to sort (told), or the question is open, and its OK goes on. The commands are never grey for this (the user's
    /// decision, K0397).
    pub(crate) fn start_sort(&mut self, job: SortJob, cx: &mut Context<Self>) -> Option<SortTarget> {
        // Told now, not after the question or the conditions of the pane.
        if self.protection_refuses(super::protection::Guarded::Sort, cx) {
            return None;
        }
        self.commit_cell_edit(cx);
        match self.sort_plan() {
            SortPlan::Sort(target) => Some(target),
            SortPlan::Refused(why) => {
                self.show_toast(crate::shell::i18n::text(why), cx);
                None
            }
            SortPlan::Ask { data, selected } => {
                let state = self.wb_mut();
                state.close_settings();
                state.panels.sort_ask = Some(SortAsk { job, data, selected, expand: true });
                self.sidebar_open = true;
                cx.notify();
                None
            }
        }
    }

    /// Why the cells of the range cannot be sorted, if so: a locked cell in it, on a protected sheet (also where sorting is allowed: what is locked must not change; as Excel, 2026-12-24 measured), or
    /// merged cells that would come apart.
    pub(crate) fn cells_refuse_sort(&self, range: CellRange, header: bool) -> Option<&'static str> {
        let (_, sheet) = self.current_sheet()?;
        // (The heading does not move, yet a locked one refuses: as Excel, 2026-12-24 measured.)
        if self.locked_in(&[range]) {
            return Some(super::protection::REFUSED);
        }
        ibis_doc_model::sheet_command::sort_unit(sheet, range, header).is_none().then_some("xlsx.sort-merged")
    }

    /// Sorts at once (the jobs but 並べ替え…).
    fn run_sort(&mut self, job: SortJob, target: SortTarget, cx: &mut Context<Self>) {
        let SortTarget { range, column, header } = target;
        // One row has no order to change (a heading stays on top): nothing happens and nothing is said, as in Excel.
        if range.last_row - range.first_row < 1 + header as u32 {
            return;
        }
        if let Some(why) = self.cells_refuse_sort(range, header) {
            self.show_toast(crate::shell::i18n::text(why), cx);
            return;
        }
        let by = match job {
            SortJob::Pane => return,
            SortJob::Values(ascending) => {
                self.run_sheet(vec![Command::Sheet(SheetCommand::Sort { sheet: self.current_slide, range, keys: vec![(column, ascending)], header })], cx);
                return;
            }
            SortJob::CellColor => SortBy::CellColor { color: self.current_style().fill, top: true },
            SortJob::FontColor => {
                let color = self.current_style().color;
                SortBy::FontColor { color: (color.0 != 0).then_some(color), top: true }
            }
            SortJob::Icon => {
                let icon = self.current_cell().zip(self.current_sheet()).and_then(|((column, row), (_, sheet))| ibis_doc_model::sheet_command::cell_icon(sheet, row, column));
                let Some((icon_set, icon_id)) = icon else { return };
                SortBy::Icon { icon_set, icon_id, top: true }
            }
        };
        self.run_sheet(vec![Command::Sheet(SheetCommand::SortByKeys { sheet: self.current_slide, range, keys: vec![(column, by)], header, match_case: false })], cx);
    }

    fn sort_now(&mut self, job: SortJob, cx: &mut Context<Self>) {
        if let Some(target) = self.start_sort(job, cx) {
            self.run_sort(job, target, cx);
        }
    }

    pub(crate) fn sort_by_selected_column(&mut self, ascending: bool, cx: &mut Context<Self>) {
        self.sort_now(SortJob::Values(ascending), cx);
    }

    pub(crate) fn sort_by_selected_cell_color(&mut self, cx: &mut Context<Self>) {
        self.sort_now(SortJob::CellColor, cx);
    }

    pub(crate) fn sort_by_selected_font_color(&mut self, cx: &mut Context<Self>) {
        self.sort_now(SortJob::FontColor, cx);
    }

    pub(crate) fn sort_by_selected_icon(&mut self, cx: &mut Context<Self>) {
        self.sort_now(SortJob::Icon, cx);
    }

    /// Up or Down in the question: the other choice. Whether the question is open.
    pub(crate) fn sort_ask_step(&mut self, step: i32, cx: &mut Context<Self>) -> bool {
        let Some(ask) = self.sheet_state_mut().and_then(|s| s.panels.sort_ask.as_mut()) else { return false };
        ask.expand = step < 0;
        cx.notify();
        true
    }

    /// OK of the question: the command goes on with the choice.
    fn apply_sort_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.sheet_state_mut().and_then(|s| s.panels.sort_ask.take()) else { return };
        self.close_dialog(window, cx);
        let target = if ask.expand { ask.data } else { ask.selected };
        match ask.job {
            SortJob::Pane => self.open_sort_panel_on(target, window, cx),
            job => self.run_sort(job, target, cx),
        }
    }

    pub fn sort_ask_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        use crate::shell::chrome;
        use crate::shell::i18n::text;
        let expand = self.sheet_state()?.panels.sort_ask.as_ref()?.expand;
        let choice = |id: &'static str, words: &'static str, value: bool, cx: &mut Context<Self>| {
            chrome::radio_button(
                id,
                expand == value,
                false,
                text(words),
                cx.listener(move |this, _, _, cx| {
                    if let Some(ask) = this.sheet_state_mut().and_then(|s| s.panels.sort_ask.as_mut()) {
                        ask.expand = value;
                    }
                    cx.notify();
                }),
            )
        };
        let choices = [choice("sort-ask-expand", "xlsx.sort-ask.expand", true, cx), choice("sort-ask-selection", "xlsx.sort-ask.selection", false, cx)];
        let body = chrome::panel_form().p_0().child(text("xlsx.sort-ask.message")).child(chrome::radio_group_row("", choices));
        let footer = chrome::ActionBar::ok_cancel(
            "sort-ask",
            cx.listener(|this, _, window, cx| this.apply_sort_ask(window, cx)),
            cx.listener(|this, _, window, cx| {
                if let Some(state) = this.sheet_state_mut() {
                    state.panels.sort_ask = None;
                }
                this.close_dialog(window, cx);
            }),
        );
        Some(SidebarPanel::with_footer(text("xlsx.sort-ask.title"), body.into_any_element(), footer))
    }
}
