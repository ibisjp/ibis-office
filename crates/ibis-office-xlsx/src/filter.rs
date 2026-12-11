// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! オートフィルター: データ > フィルタを作成 puts ▼ buttons on the table's
//! headings. A button opens Excel's panel for the column: sort ascending,
//! descending or by colour, clear the column's filter, filter by colour, the
//! text / number / date filters (オートフィルター オプション, トップテン, the
//! date periods), and the list of the column's values with a search box,
//! (すべて選択) and (空白セル), then OK or キャンセル.

use std::collections::HashSet;
use std::rc::Rc;

use crate::shell::chrome::{ActionButtonKind, ActionDefinition, Dropdown, DropdownItem, SidebarPanel, checkbox_button, radio_button};
use crate::shell::dialog::SubmitType;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::sheet_command::SortBy;
use ibis_doc_model::{AutoFilter, CellRange, CellValue, ColumnFilter, Command, GestureMark, Rgb, SheetCommand, SlideId};

use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// The keys of the two filter dialogs in the shared dialog host (`shell/dialog.rs` closes and sizes them by key).
pub(crate) const FILTER_CONDITION_DIALOG: &str = "autofilter_condition_dialog";
pub(crate) const FILTER_TOP_DIALOG: &str = "autofilter_top_dialog";

/// The settings key of the ▼ panel's リアルタイム更新 (K0187): `1` on (the default), `0` off; one for every workbook and window.
pub(crate) const LIVE_UPDATE_KEY: &str = "xlsx.filter.live-update";
const LIVE_UPDATE: crate::shell::chrome::LiveUpdate = crate::shell::chrome::LiveUpdate::new(LIVE_UPDATE_KEY);

/// Whether the ▼ panel's リアルタイム更新 is on: anything but `0` is (none yet, or a value it cannot read).
pub(crate) fn live_update_setting() -> bool {
    LIVE_UPDATE.is_on()
}

/// How the ▼ panel closes (`finish_filter_panel`, the one way it does, K0187).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelClose {
    /// OK, Enter: what the panel set becomes the sheet's (one undo step).
    Ok,
    /// キャンセル, Esc: the sheet as it was when the panel opened.
    Cancel,
    /// A click outside the panel: OK with リアルタイム更新 on, キャンセル with it off (K0187).
    Outside,
}

/// What a column holds, for which filters its panel offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnKind {
    Text,
    Number,
    Date,
}

/// Whose filter a ▼ belongs to: the sheet's (`autoFilter`) or a table's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FilterTarget {
    Sheet,
    Table(usize),
}

/// A part of the panel opened under its heading (Excel's submenus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    SortColor,
    Color,
    Conditions,
    /// 期間内の全日付: the quarters and months of any year.
    AllDates,
}

/// A comparison of オートフィルター オプション: what the list says, the
/// operator, and the wildcards around the value typed.
pub(crate) struct Condition {
    pub(crate) label: &'static str,
    pub(crate) op: &'static str,
    pub(crate) before: &'static str,
    pub(crate) after: &'static str,
}

const fn condition(label: &'static str, op: &'static str, before: &'static str, after: &'static str) -> Condition {
    Condition { label, op, before, after }
}

pub(crate) const CONDITIONS: &[Condition] = &[
    condition("_xlsx.equals", "equal", "", ""),
    condition("_xlsx.does-not-equal", "notEqual", "", ""),
    condition("_xlsx.greater-than-2", "greaterThan", "", ""),
    condition("_xlsx.greater-than-or-equal-to-2", "greaterThanOrEqual", "", ""),
    condition("_xlsx.less-than-2", "lessThan", "", ""),
    condition("_xlsx.less-than-or-equal-to-2", "lessThanOrEqual", "", ""),
    condition("_xlsx.begins-with", "equal", "", "*"),
    condition("_xlsx.does-not-begin-with", "notEqual", "", "*"),
    condition("_xlsx.ends-with", "equal", "*", ""),
    condition("_xlsx.does-not-end-with", "notEqual", "*", ""),
    condition("_xlsx.contains", "equal", "*", "*"),
    condition("_xlsx.does-not-contain", "notEqual", "*", "*"),
    condition("_xlsx.after", "greaterThan", "", ""),
    condition("_xlsx.on-or-after", "greaterThanOrEqual", "", ""),
    condition("_xlsx.before", "lessThan", "", ""),
    condition("_xlsx.on-or-before", "lessThanOrEqual", "", ""),
];

/// The comparisons the dialog lists for a kind of column.
fn conditions_for(kind: ColumnKind) -> &'static [usize] {
    match kind {
        ColumnKind::Text | ColumnKind::Number => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        ColumnKind::Date => &[0, 1, 12, 13, 14, 15],
    }
}

/// The date periods of 日付フィルター (`dynamicFilter/@type`).
pub(crate) const PERIODS: &[(&str, &str)] = &[
    ("xlsx.cf-date.tomorrow", "tomorrow"),
    ("xlsx.cf-date.today", "today"),
    ("xlsx.cf-date.yesterday", "yesterday"),
    ("_xlsx.next-week", "nextWeek"),
    ("_xlsx.this-week", "thisWeek"),
    ("_xlsx.last-week", "lastWeek"),
    ("_xlsx.next-month", "nextMonth"),
    ("_xlsx.this-month", "thisMonth"),
    ("_xlsx.last-month", "lastMonth"),
    ("_xlsx.next-quarter", "nextQuarter"),
    ("_xlsx.this-quarter", "thisQuarter"),
    ("_xlsx.last-quarter", "lastQuarter"),
    ("_xlsx.next-year", "nextYear"),
    ("_xlsx.this-year", "thisYear"),
    ("_xlsx.last-year", "lastYear"),
    ("_xlsx.year-to-date", "yearToDate"),
];

/// オートフィルター オプション: two comparisons, both or either.
pub(crate) struct ConditionDialog {
    /// Indexes into [`CONDITIONS`]; the second `None`: unused.
    pub(crate) ops: [Option<usize>; 2],
    pub(crate) values: [Entity<InputState>; 2],
    pub(crate) and: bool,
    pub(crate) error: Option<SharedString>,
}

/// トップテン オートフィルター.
pub(crate) struct TopDialog {
    pub(crate) top: bool,
    pub(crate) percent: bool,
    pub(crate) count: Entity<InputState>,
    pub(crate) error: Option<SharedString>,
}

pub(crate) enum FilterDialog {
    Condition(ConditionDialog),
    Top(TopDialog),
}

/// One of the two filter dialogs, while open. The ▼ panel is closed when it opens (as Excel's popup is); the dialog
/// is a shared dialog (`shell/dialog.rs`) of the column it was opened for.
pub(crate) struct FilterDialogPanel {
    pub(crate) target: FilterTarget,
    pub(crate) column: u32,
    pub(crate) heading: String,
    pub(crate) kind: ColumnKind,
    pub(crate) dialog: FilterDialog,
}

/// A ▼'s panel, while open.
pub struct FilterPanel {
    pub(crate) target: FilterTarget,
    pub(crate) column: u32,
    pub(crate) position: Point<Pixels>,
    pub(crate) heading: String,
    pub(crate) kind: ColumnKind,
    pub search: Entity<InputState>,
    /// The column's values as shown, in Excel's order; `""` for blanks.
    pub(crate) values: Rc<Vec<String>>,
    pub(crate) ticked: HashSet<String>,
    pub(crate) section: Option<Section>,
    /// The fills (`None`: none) and text colours in the column, when more than one.
    pub(crate) fills: Vec<Option<Rgb>>,
    pub(crate) fonts: Vec<Rgb>,
    pub(crate) icons: Vec<(String, u32)>,
    _search: Subscription,
    /// リアルタイム更新 (K0187): what the panel sets shows on the sheet at once. The setting when it opened, or as clicked since.
    pub(crate) live: bool,
    /// The column's filter when the panel opened.
    opened: Option<ColumnFilter>,
    /// The condition an item of the panel set (a colour, a period, the average, a dialog's), used while `by_list` is false.
    condition: Option<ColumnFilter>,
    /// Whether the list (its ticks and the search) sets the column's condition, as OK has always taken it.
    by_list: bool,
    /// The condition the panel would give the column now: the last one it could be OK'ed with (nothing ticked leaves it, K0187 D6).
    pub(crate) valid: Option<ColumnFilter>,
    /// The sorts asked for since it opened, in order (made on OK, or shown at once with リアルタイム更新).
    sorts: Vec<SortBy>,
    /// What is shown on the sheet while it is open (リアルタイム更新): taken back by キャンセル, made one undo step by OK.
    shown: Option<(GestureMark, SlideId, std::sync::Arc<ibis_doc_model::Sheet>)>,
}

impl FilterPanel {
    /// The values the search leaves in the list.
    pub(crate) fn shown(&self, query: &str) -> Vec<String> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.values.as_ref().clone();
        }
        self.values.iter().filter(|v| !v.is_empty() && v.to_lowercase().contains(&q)).cloned().collect()
    }
}

/// How the list shows a value.
fn label(value: &str) -> String {
    if value.is_empty() { crate::shell::i18n::text("_xlsx.blanks").to_string() } else { value.into() }
}

/// A colour's name in the lists: its hex code.
fn color_label(color: Option<Rgb>, cell: bool) -> String {
    match color {
        Some(c) => format!("#{:06X}", c.0 & 0xFF_FFFF),
        None if cell => crate::shell::i18n::text("_shell.no-fill").to_string(),
        None => crate::shell::i18n::text("_shell.auto").to_string(),
    }
}

pub(crate) type Action = Rc<dyn Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>)>;

#[ibis_office_macros::editor_ext(Filter)]
impl BaseEditor {
    /// The table around the selected cell (the cells next to each other with something in them).
    pub(crate) fn current_region(&self) -> Option<CellRange> {
        let (column, row) = self.current_cell()?;
        let (_, sheet) = self.current_sheet()?;
        // Index occupied coordinates in both directions. Boundary queries then
        // visit one tree range instead of rescanning every already-grown row.
        let occupied: std::collections::BTreeSet<(u32,u32)> = sheet.cells.iter()
            .filter(|cell|!cell.value.is_empty() || cell.formula.is_some())
            .map(|cell|(cell.row,cell.column)).collect();
        let columns: std::collections::BTreeSet<(u32,u32)> = occupied.iter().map(|&(r,c)|(c,r)).collect();
        let horizontal = |row, first, last| occupied.range((row,first)..=(row,last)).next().is_some();
        let vertical = |column, first, last| columns.range((column,first)..=(column,last)).next().is_some();
        let mut region = CellRange {first_row:row,last_row:row,first_column:column,last_column:column};
        loop {
            let old = region;
            if old.first_row > 0 && horizontal(old.first_row-1,old.first_column,old.last_column) {region.first_row-=1;}
            if old.last_row < ibis_calc::formula::MAX_ROW && horizontal(old.last_row+1,old.first_column,old.last_column) {region.last_row+=1;}
            if old.first_column > 0 && vertical(old.first_column-1,old.first_row,old.last_row) {region.first_column-=1;}
            if old.last_column < ibis_calc::formula::MAX_COLUMN && vertical(old.last_column+1,old.first_row,old.last_row) {region.last_column+=1;}
            if old == region {return Some(region);}
        }
    }

    /// フィルタを作成 (on the selected range, or the table around the
    /// selected cell), or take it off.
    pub(crate) fn toggle_auto_filter(&mut self, cx: &mut Context<Self>) {
        if self.protection_refuses(super::protection::Guarded::AutoFilter, cx) {
            return;
        }
        self.finish_filter_panel(PanelClose::Cancel, cx);
        self.commit_cell_edit(cx);
        let Some((_, sheet)) = self.current_sheet() else { return };
        let slide = self.current_slide;
        // In a table: its ▼ on or off, as Excel's フィルター does there.
        if let Some((column, row)) = self.current_cell()
            && let Some(index) = sheet.tables.iter().position(|t| (t.range.first_row..=t.range.last_row).contains(&row) && (t.range.first_column..=t.range.last_column).contains(&column))
        {
            let t = &sheet.tables[index];
            let filter = match t.filter {
                Some(_) => None,
                None => Some(AutoFilter { range: CellRange { last_row: t.range.last_row - t.totals_rows, ..t.range }, columns: Vec::new() }),
            };
            if let Err(err) = self.document.execute(vec![Command::Sheet(SheetCommand::SetTableFilter { sheet: slide, index, filter })]) {
                log::warn!("filter rejected: {err}");
            }
            return cx.notify();
        }
        let filter = match sheet.auto_filter {
            Some(_) => None,
            None => {
                let range = match self.selected_range() {
                    Some(r) if r.first_row != r.last_row => r,
                    _ => match self.current_region() {
                        Some(r) => r,
                        None => return,
                    },
                };
                Some(AutoFilter { range, columns: Vec::new() })
            }
        };
        if let Err(err) = self.document.execute(vec![Command::Sheet(SheetCommand::SetAutoFilter { sheet: slide, filter })]) {
            log::warn!("filter rejected: {err}");
        }
        cx.notify();
    }

    /// ⌘⌥L / Ctrl+Alt+L (データ / 編集 > 並べ替えとフィルター > 再適用):
    /// Re-evaluates existing auto-filter or table filters on current data.
    pub(crate) fn reapply_auto_filter(&mut self, cx: &mut Context<Self>) {
        if self.protection_refuses(super::protection::Guarded::Cells, cx) {
            return;
        }
        self.finish_filter_panel(PanelClose::Cancel, cx);
        let Some((_, sheet)) = self.current_sheet() else { return };
        let target = if sheet.auto_filter.is_some() {
            Some(FilterTarget::Sheet)
        } else {
            sheet.tables.iter().position(|t| t.filter.is_some()).map(FilterTarget::Table)
        };
        if let Some(target) = target {
            self.reapply_filter(target);
            if let Some(s) = self.sheet_state_mut() {
                s.list_popup = None;
            }
            cx.notify();
        }
    }

    /// Work `target`'s filter out again from the cells as they are now (データ > 再適用, and the ▼ panel's OK: K0187 A1): one edit. The one
    /// place both go through.
    fn reapply_filter(&mut self, target: FilterTarget) {
        if let Some(f) = self.target_filter(target) {
            self.run_filter_command(target, f);
        }
    }

    /// Whether working `target`'s filter out again would show or hide a row (a cell changed since it was worked out).
    fn filter_is_stale(&self, target: FilterTarget) -> bool {
        let Some((_, sheet)) = self.current_sheet() else { return false };
        let which = match target {
            FilterTarget::Sheet => ibis_doc_model::sheet_command::FilterOf::Sheet,
            FilterTarget::Table(i) => ibis_doc_model::sheet_command::FilterOf::Table(i),
        };
        let range = self.target_filter(target).map(|f| f.range);
        ibis_doc_model::sheet_command::refiltered_rows(sheet, self.book_date1904(), which, range) != sheet.filtered_rows
    }

    /// `target`'s filter made `f` (and worked out again), one edit.
    fn run_filter_command(&mut self, target: FilterTarget, f: AutoFilter) {
        let slide = self.current_slide;
        let command = match target {
            FilterTarget::Sheet => SheetCommand::SetAutoFilter { sheet: slide, filter: Some(f) },
            FilterTarget::Table(index) => SheetCommand::SetTableFilter { sheet: slide, index, filter: Some(f) },
        };
        if let Err(err) = self.document.execute(vec![Command::Sheet(command)]) {
            log::warn!("filter rejected: {err}");
        }
    }

    /// フィルターのクリア（データ / 編集 > 並べ替えとフィルター > クリア）:
    /// Clears all column criteria from active auto-filters or table filters without removing the filter arrows.
    pub(crate) fn clear_auto_filter(&mut self, cx: &mut Context<Self>) {
        if self.protection_refuses(super::protection::Guarded::AutoFilter, cx) {
            return;
        }
        self.finish_filter_panel(PanelClose::Cancel, cx);
        self.commit_cell_edit(cx);
        let Some((_, sheet)) = self.current_sheet() else { return };
        let slide = self.current_slide;
        let mut commands = Vec::new();
        if let Some(mut af) = sheet.auto_filter.clone() {
            if !af.columns.is_empty() {
                af.columns.clear();
                commands.push(Command::Sheet(SheetCommand::SetAutoFilter { sheet: slide, filter: Some(af) }));
            }
        }
        for (index, t) in sheet.tables.iter().enumerate() {
            if let Some(mut tf) = t.filter.clone() {
                if !tf.columns.is_empty() {
                    tf.columns.clear();
                    commands.push(Command::Sheet(SheetCommand::SetTableFilter { sheet: slide, index, filter: Some(tf) }));
                }
            }
        }
        if !commands.is_empty() {
            if let Err(err) = self.document.execute(commands) {
                log::warn!("clear filter rejected: {err}");
            }
            if let Some(s) = self.sheet_state_mut() {
                s.list_popup = None;
            }
            cx.notify();
        }
    }

    /// Filter column `column` by `filter` (`None`: all rows of it again).
    pub(crate) fn filter_column(&mut self, column: u32, filter: Option<ColumnFilter>, cx: &mut Context<Self>) {
        self.filter_column_in(FilterTarget::Sheet, column, filter, cx);
    }

    /// The filter of `target` on the current sheet.
    pub(crate) fn target_filter(&self, target: FilterTarget) -> Option<AutoFilter> {
        let (_, sheet) = self.current_sheet()?;
        match target {
            FilterTarget::Sheet => sheet.auto_filter.clone(),
            FilterTarget::Table(i) => sheet.tables.get(i)?.filter.clone(),
        }
    }

    /// Filter column `column` of `target`'s filter by `filter` (`None`: all
    /// rows of it again).
    pub(crate) fn filter_column_in(&mut self, target: FilterTarget, column: u32, filter: Option<ColumnFilter>, cx: &mut Context<Self>) {
        self.finish_filter_panel(PanelClose::Cancel, cx);
        self.set_column_filter(target, column, filter);
        if let Some(s) = self.sheet_state_mut() {
            s.list_popup = None;
        }
        cx.notify();
    }

    /// Give column `column` of `target`'s filter `filter` (`None`: none), one undo step.
    fn set_column_filter(&mut self, target: FilterTarget, column: u32, filter: Option<ColumnFilter>) {
        let Some(mut f) = self.target_filter(target) else { return };
        f.columns.retain(|(c, _)| *c != column);
        if let Some(x) = filter {
            f.columns.push((column, x));
        }
        self.run_filter_command(target, f);
    }

    fn book_date1904(&self) -> bool {
        self.presentation().workbook.as_ref().is_some_and(|w| w.date1904)
    }

    /// A heading's ▼: its panel.
    #[allow(dead_code)]
    pub fn open_filter_menu(&mut self, column: u32, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_filter_menu_in(FilterTarget::Sheet, column, position, window, cx);
    }

    /// The ▼ of `target`'s heading `column`: its panel.
    pub(crate) fn open_filter_menu_in(&mut self, target: FilterTarget, column: u32, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Another ▼'s panel open: it closes as a click outside it does (K0187 T36), before this one lists what is left.
        self.finish_filter_panel(PanelClose::Outside, cx);
        self.commit_cell_edit(cx);
        let d1904 = self.book_date1904();
        let Some(f) = self.target_filter(target) else { return };
        let Some((_, sheet)) = self.current_sheet() else { return };
        // The rows the other columns' filters leave, as Excel lists them.
        let others = AutoFilter { range: f.range, columns: f.columns.iter().filter(|(c, _)| *c != column).cloned().collect() };
        let hidden_by_others = ibis_doc_model::sheet_command::filtered_rows(sheet, &others, d1904);
        let last = f.range.last_row.min(sheet.rows.len().saturating_sub(1) as u32);
        let rows: Vec<u32> = ((f.range.first_row + 1)..=last).filter(|r| !hidden_by_others.contains(r)).collect();
        // Distinct values: numbers (and dates) by value, then text, blanks last.
        let mut seen = HashSet::new();
        let mut keyed: Vec<(u8, f64, String, String)> = Vec::new();
        let (mut numbers, mut dates, mut texts) = (0, 0, 0);
        let mut fills: Vec<Option<Rgb>> = Vec::new();
        let mut fonts: Vec<Rgb> = Vec::new();
        let mut icons: Vec<(String, u32)> = Vec::new();
        let icon_eval = ibis_doc_model::sheet_command::ColumnIconEvaluator::new(sheet, column);
        for &r in &rows {
            let cell = sheet.cell(r, column);
            let text = cell.map_or(String::new(), |c| c.text.clone());
            let style = cell.and_then(|c| sheet.styles.get(c.style as usize));
            let fill = style.and_then(|s| s.fill);
            if !fills.contains(&fill) {
                fills.push(fill);
            }
            let font = style.map_or(Rgb(0), |s| s.color);
            if !fonts.contains(&font) {
                fonts.push(font);
            }
            if let Some(ic) = icon_eval.icon_of(sheet, r, column) {
                if !icons.contains(&ic) {
                    icons.push(ic);
                }
            }
            let (rank, n) = match cell.map(|c| &c.value) {
                Some(CellValue::Number(n)) => {
                    if style.is_some_and(|s| ibis_calc::numfmt::is_date_format(&s.number_format)) {
                        dates += 1;
                    } else {
                        numbers += 1;
                    }
                    (0, *n)
                }
                _ if text.is_empty() => (3, 0.0),
                Some(CellValue::Bool(_)) => (2, 0.0),
                _ => {
                    texts += 1;
                    (1, 0.0)
                }
            };
            if seen.insert(text.clone()) {
                keyed.push((rank, n, ibis_calc::text_order::sort_key(&text, None), text));
            }
        }
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let values: Vec<String> = keyed.into_iter().map(|k| k.3).collect();
        let kind = if dates > 0 && dates >= numbers && dates >= texts {
            ColumnKind::Date
        } else if numbers > 0 && numbers >= texts {
            ColumnKind::Number
        } else {
            ColumnKind::Text
        };
        // Ticked: the values the column's filter keeps (all without one).
        let current = f.columns.iter().find(|(c, _)| *c == column).map(|(_, x)| x.clone());
        let ticked: HashSet<String> = match &current {
            None => values.iter().cloned().collect(),
            Some(ColumnFilter::Values(v)) => {
                let selected: HashSet<_> = v.iter().map(|v|v.to_lowercase()).collect();
                values.iter().filter(|x|selected.contains(&x.to_lowercase())).cloned().collect()
            },
            Some(_) => rows.iter().filter(|r| !sheet.filtered_rows.contains(r)).map(|&r| sheet.cell(r, column).map_or(String::new(), |c| c.text.clone())).collect(),
        };
        let heading = sheet.cell(f.range.first_row, column).map(|c| c.text.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| ibis_doc_model::cell_name(column, 0).trim_end_matches('1').to_string());
        if fills.len() < 2 {
            fills.clear();
        }
        if fonts.len() < 2 {
            fonts.clear();
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(crate::shell::i18n::text("_xlsx.search")));
        search.update(cx, |i, cx| i.focus(window, cx));
        let subscription = Subscription::join(
            cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.filter_panel_searched(cx);
                }
            }),
            crate::shell::dialog::on_field_enter(&search, window, cx, |this, _, window, cx| this.finish_filter_panel_in(PanelClose::Ok, window, cx)),
        );
        let s = self.wb_mut();
        s.list_popup = None;
        let live = live_update_setting();
        s.filter_panel = Some(FilterPanel { target, column, position, heading, kind, search, values: Rc::new(values), ticked, section: None, fills, fonts, icons, _search: subscription, live, opened: current.clone(), condition: current.clone(), by_list: false, valid: current, sorts: Vec::new(), shown: None });
        // リアルタイム更新: the sheet is what OK would make it from the start, the filter worked out again from the cells as they are (K0187 A3, E1).
        if live {
            self.filter_panel_show();
        }
        cx.notify();
    }

    /// キャンセル of the ▼ panel.
    pub(crate) fn close_filter_panel(&mut self, cx: &mut Context<Self>) {
        self.finish_filter_panel(PanelClose::Cancel, cx);
    }

    /// `finish_filter_panel` where the window is known: the keys go back to the sheet, not to a box or button of the panel that went with it
    /// (an Undo after OK went nowhere, K0187 T45).
    pub(crate) fn finish_filter_panel_in(&mut self, how: PanelClose, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.wb().filter_panel.is_some();
        self.finish_filter_panel(how, cx);
        if open {
            self.focus_handle.focus(window, cx);
        }
    }

    /// Close the ▼ panel `how` (K0187): every way it closes comes here. OK makes the panel's sorts and condition the sheet's, worked out
    /// again now (a period, the average, what the cells hold now), as one undo step and none when nothing changed; キャンセル leaves the
    /// sheet as it was when it opened (what リアルタイム更新 showed is taken back, not redoable).
    pub(crate) fn finish_filter_panel(&mut self, how: PanelClose, cx: &mut Context<Self>) {
        let Some(p) = self.sheet_state_mut().and_then(|s| s.filter_panel.take()) else { return };
        if let Some((mark, _, _)) = p.shown {
            self.document.rollback_gesture(mark);
        }
        let ok = match how {
            PanelClose::Ok => true,
            PanelClose::Cancel => false,
            PanelClose::Outside => p.live,
        };
        if ok && let Some(mark) = self.run_filter_panel(p.target, p.column, &p.sorts, &p.valid, &p.opened) {
            self.document.commit_gesture(mark);
        }
        if let Some(s) = self.sheet_state_mut() {
            s.list_popup = None;
        }
        cx.notify();
    }

    /// Make the panel's sorts, then its condition (where it is not the one the column had), as edits of an open gesture; `None` when there
    /// is nothing to make.
    /// The filter is worked out again from the cells as they are now whatever the panel changed (K0187 A1: Excel's OK, as データ > 再適用);
    /// nothing changed and no row would come or go: nothing is made (no undo step, A5).
    fn run_filter_panel(&mut self, target: FilterTarget, column: u32, sorts: &[SortBy], valid: &Option<ColumnFilter>, opened: &Option<ColumnFilter>) -> Option<GestureMark> {
        if sorts.is_empty() && valid == opened {
            if !self.filter_is_stale(target) {
                return None;
            }
            let mark = self.document.begin_gesture();
            self.reapply_filter(target);
            return Some(mark);
        }
        let range = self.target_filter(target)?.range;
        let mark = self.document.begin_gesture();
        let slide = self.current_slide;
        for by in sorts {
            if let Err(err) = self.document.execute(vec![Command::Sheet(SheetCommand::SortByKeys { sheet: slide, range, keys: vec![(column, by.clone())], header: true, match_case: false })]) {
                log::warn!("sort rejected: {err}");
            }
        }
        if valid != opened {
            self.set_column_filter(target, column, valid.clone());
        } else {
            // Sorted only: the rows the sort moved are filtered as they are now (A2).
            self.reapply_filter(target);
        }
        Some(mark)
    }

    /// The panel's condition or sorts changed: what OK would give is worked out (`valid`), the list ticks the values it keeps, and with
    /// リアルタイム更新 the sheet shows it at once (`filter_panel_show`).
    fn filter_panel_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.wb().filter_panel.as_ref().map(|p| p.search.read(cx).value().to_string()).unwrap_or_default();
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        if p.by_list {
            let keep: Vec<String> = p.shown(&query).into_iter().filter(|v| p.ticked.contains(v)).collect();
            // Nothing ticked: OK cannot be pressed, and the condition stays the last one it could (D6).
            if !keep.is_empty() {
                p.valid = if query.trim().is_empty() && keep.len() == p.values.len() { None } else { Some(ColumnFilter::Values(keep)) };
            }
        } else {
            p.valid = p.condition.clone();
            let (target, column, condition) = (p.target, p.column, p.condition.clone());
            let left = self.filter_panel_values_left(target, column, condition.as_ref());
            if let Some(p) = self.wb_mut().filter_panel.as_mut() {
                p.ticked = left;
            }
        }
        if self.wb().filter_panel.as_ref().is_some_and(|p| p.live) {
            self.filter_panel_show();
        }
        cx.notify();
    }

    /// The values of the rows `condition` leaves of those the column's other filters leave (the list ticks them when an item sets the condition).
    fn filter_panel_values_left(&self, target: FilterTarget, column: u32, condition: Option<&ColumnFilter>) -> HashSet<String> {
        let (Some(f), Some((_, sheet))) = (self.target_filter(target), self.current_sheet()) else { return HashSet::new() };
        let mut columns: Vec<(u32, ColumnFilter)> = f.columns.iter().filter(|(c, _)| *c != column).cloned().collect();
        columns.extend(condition.map(|x| (column, x.clone())));
        let hidden = ibis_doc_model::sheet_command::filtered_rows(sheet, &AutoFilter { range: f.range, columns }, self.book_date1904());
        let last = f.range.last_row.min(sheet.rows.len().saturating_sub(1) as u32);
        ((f.range.first_row + 1)..=last).filter(|r| !hidden.contains(r)).map(|r| sheet.cell(r, column).map_or(String::new(), |c| c.text.clone())).collect()
    }

    /// リアルタイム更新: what the sheet showed for the panel is taken back and the panel's sorts and condition shown again, as an open gesture
    /// that `finish_filter_panel` takes back or makes final (K0187 R0: the sheet is always what OK would make it).
    fn filter_panel_show(&mut self) {
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        let shown = p.shown.take();
        let (target, column, sorts, valid, opened) = (p.target, p.column, p.sorts.clone(), p.valid.clone(), p.opened.clone());
        let before = match shown {
            Some((mark, slide, sheet)) => {
                self.document.rollback_gesture(mark);
                Some((slide, sheet))
            }
            None => self.current_sheet().map(|(_, sheet)| (self.current_slide, sheet.clone())),
        };
        let mark = self.run_filter_panel(target, column, &sorts, &valid, &opened);
        if let (Some(mark), Some((slide, sheet)), Some(p)) = (mark, before, self.wb_mut().filter_panel.as_mut()) {
            p.shown = Some((mark, slide, sheet));
        }
    }

    /// The sheet as the ▼ panel found it, while リアルタイム更新 shows what the panel has not made final: a save writes it (K0187 D7).
    pub(crate) fn filter_panel_unshown_sheet(&self) -> Option<(SlideId, std::sync::Arc<ibis_doc_model::Sheet>)> {
        self.sheet_state()?.filter_panel.as_ref()?.shown.as_ref().map(|(_, slide, sheet)| (*slide, sheet.clone()))
    }

    /// The ▼ panel's リアルタイム更新 clicked: kept in the settings at once (a preference, not a condition: キャンセル keeps it, D4). Turned
    /// on, what the panel has set shows at once; turned off, what it showed stays and what follows waits for OK (D3).
    pub(crate) fn filter_panel_set_live(&mut self, on: bool, cx: &mut Context<Self>) {
        LIVE_UPDATE.set(on);
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        p.live = on;
        if on {
            self.filter_panel_show();
        }
        cx.notify();
    }

    /// Esc and Enter while the ▼ panel is open and its dialog is not: キャンセル and OK (K0187 R10, as Excel's popup).
    pub(crate) fn filter_panel_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.sheet_state() else { return false };
        if state.filter_panel.is_none() || state.panels.filter_dialog.is_some() || key.modifiers.modified() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.finish_filter_panel_in(PanelClose::Cancel, window, cx),
            "enter" => self.finish_filter_panel_in(PanelClose::Ok, window, cx),
            _ => return false,
        }
        true
    }

    /// The search box changed: the list (what it shows and ticks) sets the condition, as OK takes it.
    fn filter_panel_searched(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().filter_panel.as_mut() {
            p.by_list = true;
        }
        self.filter_panel_changed(cx);
    }

    /// Tick or untick a value of the list (`None`: (すべて選択), or
    /// (検索結果をすべて選択) while searching).
    pub fn filter_panel_tick(&mut self, value: Option<&str>, on: bool, cx: &mut Context<Self>) {
        let query = self.wb().filter_panel.as_ref().map(|p| p.search.read(cx).value().to_string()).unwrap_or_default();
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        let all = match value {
            Some(v) => vec![v.to_string()],
            None => p.shown(&query),
        };
        for v in all {
            if on {
                p.ticked.insert(v);
            } else {
                p.ticked.remove(&v);
            }
        }
        p.by_list = true;
        self.filter_panel_changed(cx);
    }

    /// OK: the panel's sorts and condition (the ticked values of those the search shows, or what an item set) become the sheet's.
    pub fn filter_panel_ok(&mut self, cx: &mut Context<Self>) {
        self.finish_filter_panel(PanelClose::Ok, cx);
    }

    /// Open or close a part of the panel.
    pub(crate) fn filter_panel_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().filter_panel.as_mut() {
            p.section = if p.section == Some(section) { None } else { Some(section) };
        }
        cx.notify();
    }

    /// 昇順・降順・色で並べ替え: the filter's rows by the column.
    /// The panel stays open (K0187 D1): the sort is made with OK, or at once with リアルタイム更新.
    pub(crate) fn filter_panel_sort(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        p.sorts.push(by);
        self.filter_panel_changed(cx);
    }

    /// The column's condition set from the panel (a period, the average, a colour, a dialog's; `None`: clear). The panel stays open (K0187 D1).
    pub(crate) fn filter_panel_apply(&mut self, filter: Option<ColumnFilter>, cx: &mut Context<Self>) {
        let Some(p) = self.wb_mut().filter_panel.as_mut() else { return };
        p.condition = filter;
        p.by_list = false;
        self.filter_panel_changed(cx);
    }

    /// Open オートフィルター オプション with the comparisons `ops` (both
    /// kept if `and`); ユーザー設定フィルター on a column already filtered so
    /// shows its comparisons.
    pub(crate) fn filter_panel_condition(&mut self, ops: [Option<usize>; 2], and: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((target, column, kind, heading)) = self.wb().filter_panel.as_ref().map(|p| (p.target, p.column, p.kind, p.heading.clone())) else { return };
        let current = self.target_filter(target).and_then(|f| f.columns.iter().find(|(c, _)| *c == column).map(|(_, x)| x.clone()));
        let d1904 = self.book_date1904();
        let mut texts = [String::new(), String::new()];
        let (mut ops, mut and) = (ops, and);
        if let (Some(ColumnFilter::Custom { and: a, conditions }), [Some(0), None]) = (&current, ops) {
            and = *a;
            for (i, (op, value)) in conditions.iter().take(2).enumerate() {
                let (index, text) = decode_condition(op, value, kind, d1904);
                ops[i] = Some(index);
                texts[i] = text;
            }
        }
        let values = [0, 1].map(|i| {
            let input = cx.new(|cx| InputState::new(window, cx));
            let text = texts[i].clone();
            input.update(cx, |s, cx| s.set_value(text, window, cx));
            input
        });
        // The first field has the focus when the dialog opens (the first control of the dialog is a list).
        values[0].update(cx, |s, cx| s.focus(window, cx));
        self.open_filter_dialog(FilterDialogPanel { target, column, heading, kind, dialog: FilterDialog::Condition(ConditionDialog { ops, values, and, error: None }) }, cx);
    }

    /// Open トップテン オートフィルター.
    pub(crate) fn filter_panel_top(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((target, column, kind, heading)) = self.wb().filter_panel.as_ref().map(|p| (p.target, p.column, p.kind, p.heading.clone())) else { return };
        let count = cx.new(|cx| InputState::new(window, cx));
        count.update(cx, |s, cx| {
            s.set_value("10", window, cx);
            s.focus(window, cx);
        });
        self.open_filter_dialog(FilterDialogPanel { target, column, heading, kind, dialog: FilterDialog::Top(TopDialog { top: true, percent: false, count, error: None }) }, cx);
    }

    /// Open `dialog` from the ▼ panel, its child (K0187 D2): the panel waits under it, its OK gives the panel the condition and its キャンセル
    /// goes back to the panel as it was.
    fn open_filter_dialog(&mut self, dialog: FilterDialogPanel, cx: &mut Context<Self>) {
        let state = self.wb_mut();
        state.list_popup = None;
        state.close_settings();
        state.panels.filter_dialog = Some(dialog);
        self.sidebar_open = true;
        cx.notify();
    }

    /// The open dialog's OK.
    pub(crate) fn filter_dialog_ok(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let d1904 = self.book_date1904();
        let Some(p) = self.sheet_state().and_then(|s| s.panels.filter_dialog.as_ref()) else { return };
        let kind = p.kind;
        let result: Result<ColumnFilter, &str> = match &p.dialog {
            FilterDialog::Condition(d) => {
                let mut conditions = Vec::new();
                let mut bad = false;
                for i in 0..2 {
                    let Some(op) = d.ops[i] else { continue };
                    let text = d.values[i].read(cx).value().to_string();
                    if text.is_empty() && i == 1 {
                        continue;
                    }
                    match encode_condition(op, &text, kind, d1904) {
                        Some(c) => conditions.push(c),
                        None => bad = true,
                    }
                }
                if bad || conditions.is_empty() {
                    Err(if kind == ColumnKind::Date { "_xlsx.please-enter-a-date-such-as-2026-10-7" } else { "_xlsx.please-enter-a-value" })
                } else {
                    Ok(ColumnFilter::Custom { and: d.and && conditions.len() == 2, conditions })
                }
            }
            FilterDialog::Top(d) => {
                let text = d.count.read(cx).value().trim().to_string();
                let most = if d.percent { 100.0 } else { 500.0 };
                match text.parse::<f64>() {
                    Ok(n) if (1.0..=most).contains(&n) => Ok(ColumnFilter::Top { top: d.top, percent: d.percent, value: text }),
                    _ => Err(if d.percent { "_xlsx.please-enter-a-number-from-1-to-100" } else { "_xlsx.please-enter-a-number-from-1-to-500" }),
                }
            }
        };
        match result {
            Ok(filter) => {
                let (target, column) = (p.target, p.column);
                self.wb_mut().panels.filter_dialog = None;
                self.close_dialog(window, cx);
                if self.wb().filter_panel.as_ref().is_some_and(|q| q.target == target && q.column == column) {
                    self.filter_panel_apply(Some(filter), cx);
                } else {
                    self.filter_column_in(target, column, Some(filter), cx);
                }
            }
            Err(message) => {
                if let Some(p) = self.wb_mut().panels.filter_dialog.as_mut() {
                    match &mut p.dialog {
                        FilterDialog::Condition(d) => d.error = Some(crate::shell::i18n::text(message)),
                        FilterDialog::Top(d) => d.error = Some(crate::shell::i18n::text(message)),
                    }
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn with_condition(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ConditionDialog)) {
        if let Some(FilterDialog::Condition(d)) = self.wb_mut().panels.filter_dialog.as_mut().map(|p| &mut p.dialog) {
            f(d);
        }
        cx.notify();
    }

    pub(crate) fn with_top(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TopDialog)) {
        if let Some(FilterDialog::Top(d)) = self.wb_mut().panels.filter_dialog.as_mut().map(|p| &mut p.dialog) {
            f(d);
        }
        cx.notify();
    }

    /// The open panel, drawn where its ▼ was clicked.
    pub(crate) fn render_filter_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.sheet_state()?;
        // Its dialog open (ユーザー設定, トップテン): the panel waits under it, not drawn (K0187 D2).
        if state.panels.filter_dialog.is_some() {
            return None;
        }
        let p = state.filter_panel.as_ref()?;
        let theme = cx.theme().clone();
        let body = self.render_filter_menu(p, cx);
        let panel = v_flex()
            .id("filter-panel")
            .w(px(280.))
            .p_2()
            .gap_1()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_lg()
            .text_size(px(12.))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, e: &MouseDownEvent, window, cx| {
                // A press on another ▼ closes this panel and goes on to open that one's; anywhere else it only closes the panel (popup_guard).
                if !this.on_filter_arrow(e.position) {
                    gpui_kit::component::popup_guard::note_outside_dismiss(window);
                }
                this.finish_filter_panel_in(PanelClose::Outside, window, cx)
            }))
            .child(body);
        Some(deferred(anchored().position(p.position).snap_to_window_with_margin(px(8.)).child(panel)).with_priority(2).into_any_element())
    }

    /// One clickable line of the panel.
    pub(crate) fn panel_row(&self, id: impl Into<SharedString>, text: impl Into<SharedString>, enabled: bool, action: Action, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let id: SharedString = id.into();
        // Where it is drawn, for the scenarios that click it (K0187).
        probed(div().id(ElementId::Name(id.clone())), ElementId::Name(id))
            .px_2()
            .py(px(2.))
            .rounded_sm()
            .child(crate::shell::i18n::text(&text.into()))
            .when(!enabled, |d| d.text_color(theme.muted_foreground))
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(theme.accent)).on_click(cx.listener(move |this, _, window, cx| action(this, window, cx))))
    }

    fn render_filter_menu(&self, p: &FilterPanel, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let filtered = self.target_filter(p.target).is_some_and(|f| f.columns.iter().any(|(c, _)| *c == p.column));
        let (asc, desc, conditions) = match p.kind {
            ColumnKind::Text => ("_xlsx.sort-a-to-z", "_xlsx.sort-z-to-a", "_xlsx.text-filters"),
            ColumnKind::Number => ("_xlsx.sort-smallest-to-largest", "_xlsx.sort-largest-to-smallest", "_xlsx.number-filters"),
            ColumnKind::Date => ("_xlsx.sort-oldest-to-newest", "_xlsx.sort-newest-to-oldest", "_xlsx.date-filters"),
        };
        let has_colors = !p.fills.is_empty() || !p.fonts.is_empty() || !p.icons.is_empty();
        let arrow = |open: bool| if open { " ▾" } else { " ▸" };
        let mut menu = v_flex()
            .child(self.panel_row("filter-asc", asc, true, Rc::new(|this, _, cx| this.filter_panel_sort(SortBy::Value(true), cx)), cx))
            .child(self.panel_row("filter-desc", desc, true, Rc::new(|this, _, cx| this.filter_panel_sort(SortBy::Value(false), cx)), cx))
            .child(self.panel_row("filter-sort-color", format!("{}{}", crate::shell::i18n::text("_xlsx.sort-by-color"), arrow(p.section == Some(Section::SortColor))), has_colors, Rc::new(|this, _, cx| this.filter_panel_section(Section::SortColor, cx)), cx));
        if p.section == Some(Section::SortColor) {
            menu = menu.child(self.color_rows(p, true, cx));
        }
        menu = menu
            .child(div().h(px(1.)).my_1().bg(theme.border))
            .child(self.panel_row("filter-clear", crate::shell::i18n::format("_xlsx.clear-filter-from-name", &[("name", &p.heading)]), filtered, Rc::new(|this, _, cx| this.filter_panel_apply(None, cx)), cx))
            .child(self.panel_row("filter-color", format!("{}{}", crate::shell::i18n::text("_xlsx.filter-by-color"), arrow(p.section == Some(Section::Color))), has_colors, Rc::new(|this, _, cx| this.filter_panel_section(Section::Color, cx)), cx));
        if p.section == Some(Section::Color) {
            menu = menu.child(self.color_rows(p, false, cx));
        }
        menu = menu.child(self.panel_row("filter-conditions", format!("{}{}", crate::shell::i18n::text(conditions), arrow(matches!(p.section, Some(Section::Conditions | Section::AllDates)))), true, Rc::new(|this, _, cx| this.filter_panel_section(Section::Conditions, cx)), cx));
        if matches!(p.section, Some(Section::Conditions | Section::AllDates)) {
            menu = menu.child(self.condition_rows(p, cx));
        }
        // The search box and the list (only the lines in view are built).
        let query = p.search.read(cx).value().to_string();
        let searching = !query.trim().is_empty();
        let shown = Rc::new(p.shown(&query));
        let ticked = Rc::new(p.ticked.clone());
        let all_ticked = shown.iter().all(|v| ticked.contains(v));
        let none_ticked = !shown.iter().any(|v| ticked.contains(v));
        let editor = cx.entity().downgrade();
        let count = shown.len() + 1;
        let list = uniform_list("filter-values", count, move |range, _, _| {
            range
                .map(|i| {
                    let editor = editor.clone();
                    let (text, value, checked) = if i == 0 {
                        (crate::shell::i18n::text(if searching { "_xlsx.select-all-search-results" } else { "_xlsx.select-all" }).to_string(), None, all_ticked)
                    } else {
                        let v = shown[i - 1].clone();
                        let on = ticked.contains(&v);
                        (label(&v), Some(v), on)
                    };
                    let next = !checked;
                    let row = div().id(ElementId::Name(format!("filter-value-{i}").into()));
                    probed(row, ElementId::Name(format!("filter-value-{i}").into())).h(px(22.)).px_1().flex().items_center().child(crate::shell::chrome::checkbox_row("", [checkbox_button(("filter-value", i), text, checked, false, move |_, _, cx| {
                        let value = value.clone();
                        editor.update(cx, |this, cx| this.filter_panel_tick(value.as_deref(), next, cx)).ok();
                    })]))
                })
                .collect()
        })
        .h_full();
        menu.child(div().h(px(1.)).my_1().bg(theme.border))
            // ui-row-ok: the search box of the filter menu, over its list of values
            .child(crate::shell::chrome::text_field(&p.search).full_width())
            .child(probed(div().id("filter-values-box"), "filter-values-box".into()).h(px(200.)).border_1().border_color(theme.border).rounded_sm().child(list))
            // リアルタイム更新 (K0187): under the list, over OK.
            .child({
                let editor = cx.entity().downgrade();
                LIVE_UPDATE.row("filter-live-update", p.live, move |on, _, cx| {
                    editor.update(cx, |this, cx| this.filter_panel_set_live(on, cx)).ok();
                })
            })
            .child(
                crate::shell::chrome::action_bar_host(crate::shell::chrome::action_bar()
                    .action(crate::shell::chrome::ActionDefinition::new("filter-ok", "", crate::shell::chrome::ActionButtonKind::Primary).label("OK").disabled(none_ticked).on_click(cx.listener(|this, _, window, cx| this.finish_filter_panel_in(PanelClose::Ok, window, cx))))
                    .action(crate::shell::chrome::ActionDefinition::new("filter-cancel", "", crate::shell::chrome::ActionButtonKind::Normal).label(crate::shell::i18n::text("_shell.cancel")).on_click(cx.listener(|this, _, window, cx| this.finish_filter_panel_in(PanelClose::Cancel, window, cx))))),
            )
            .into_any_element()
    }

    /// The colours of the column, to sort (`sort`) or filter by.
    fn color_rows(&self, p: &FilterPanel, sort: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mut list = v_flex().pl_3();
        let swatch = |c: Option<Rgb>| div().flex_shrink_0().size(px(12.)).border_1().border_color(theme.border).when_some(c, |d, c| d.bg(rgb(c.0 & 0xFF_FFFF)));
        if !p.fills.is_empty() {
            list = list.child(div().text_color(theme.muted_foreground).child(crate::shell::i18n::text(if sort { "_xlsx.sort-by-cell-color" } else { "_xlsx.filter-by-cell-color" })));
            for (i, &c) in p.fills.iter().enumerate() {
                let action: Action = if sort {
                    Rc::new(move |this, _, cx| this.filter_panel_sort(SortBy::CellColor { color: c, top: true }, cx))
                } else {
                    Rc::new(move |this, _, cx| this.filter_panel_apply(Some(ColumnFilter::Color { cell: true, color: c }), cx))
                };
                list = list.child(self.panel_row(format!("filter-fill-{sort}-{i}"), color_label(c, true), true, action, cx).flex().gap_2().items_center().child(swatch(c)));
            }
        }
        if !p.fonts.is_empty() {
            list = list.child(div().text_color(theme.muted_foreground).child(crate::shell::i18n::text(if sort { "_xlsx.sort-by-font-color" } else { "_xlsx.filter-by-font-color" })));
            for (i, &c) in p.fonts.iter().enumerate() {
                let color = if c == Rgb(0) { None } else { Some(c) };
                let action: Action = if sort {
                    Rc::new(move |this, _, cx| this.filter_panel_sort(SortBy::FontColor { color, top: true }, cx))
                } else {
                    Rc::new(move |this, _, cx| this.filter_panel_apply(Some(ColumnFilter::Color { cell: false, color }), cx))
                };
                list = list.child(self.panel_row(format!("filter-font-{sort}-{i}"), color_label(color, false), true, action, cx).flex().gap_2().items_center().child(swatch(Some(c))));
            }
        }
        if !p.icons.is_empty() {
            list = list.child(div().text_color(theme.muted_foreground).child(crate::shell::i18n::text(if sort { "_xlsx.sort-by-conditional-formatting-icon" } else { "_xlsx.filter-by-conditional-formatting-icon" })));
            for (i, (set, id)) in p.icons.iter().enumerate() {
                let (icon_set, icon_id) = (set.clone(), *id);
                let action: Action = if sort {
                    let set_c = icon_set.clone();
                    Rc::new(move |this, _, cx| this.filter_panel_sort(SortBy::Icon { icon_set: set_c.clone(), icon_id, top: true }, cx))
                } else {
                    let set_c = icon_set.clone();
                    Rc::new(move |this, _, cx| this.filter_panel_apply(Some(ColumnFilter::Icon { icon_set: set_c.clone(), icon_id }), cx))
                };
                let icon_info = crate::conditional::icons_of(&icon_set);
                let icon_color = icon_info.get(icon_id as usize).map(|(c, _)| *c);
                list = list.child(self.panel_row(format!("filter-icon-{sort}-{i}"), format!("{icon_set} ({icon_id})"), true, action, cx).flex().gap_2().items_center().child(swatch(icon_color)));
            }
        }
        list.into_any_element()
    }

    /// The items of テキスト / 数値 / 日付フィルター.
    fn condition_rows(&self, p: &FilterPanel, cx: &mut Context<Self>) -> AnyElement {
        let mut list = v_flex().pl_3();
        let dialog = |ops: [Option<usize>; 2], and: bool| -> Action { Rc::new(move |this, window, cx| this.filter_panel_condition(ops, and, window, cx)) };
        let apply = |filter: ColumnFilter| -> Action { Rc::new(move |this, _, cx| this.filter_panel_apply(Some(filter.clone()), cx)) };
        let comparisons: &[(usize, &str)] = match p.kind {
            ColumnKind::Text => &[(0, "_xlsx.equals-2"), (1, "_xlsx.does-not-equal-2"), (6, "_xlsx.begins-with-2"), (8, "_xlsx.ends-with-2"), (10, "_xlsx.contains-2"), (11, "_xlsx.does-not-contain-2")],
            ColumnKind::Number => &[(0, "_xlsx.equals-2"), (1, "_xlsx.does-not-equal-2"), (2, "_xlsx.greater-than-3"), (3, "_xlsx.greater-than-or-equal-to-3"), (4, "_xlsx.less-than-3"), (5, "_xlsx.less-than-or-equal-to-3")],
            ColumnKind::Date => &[(0, "_xlsx.equals-2"), (14, "_xlsx.before-2"), (12, "_xlsx.after-2")],
        };
        for &(op, text) in comparisons {
            list = list.child(self.panel_row(format!("filter-op-{op}"), text, true, dialog([Some(op), None], true), cx));
        }
        match p.kind {
            ColumnKind::Number => {
                list = list
                    .child(self.panel_row("filter-between", "_xlsx.between-2", true, dialog([Some(3), Some(5)], true), cx))
                    .child(self.panel_row("filter-top", "_xlsx.top-10", true, Rc::new(|this, window, cx| this.filter_panel_top(window, cx)), cx))
                    .child(self.panel_row("filter-above", "_xlsx.above-average", true, apply(ColumnFilter::AboveAverage(true)), cx))
                    .child(self.panel_row("filter-below", "_xlsx.below-average", true, apply(ColumnFilter::AboveAverage(false)), cx));
            }
            ColumnKind::Date => {
                list = list.child(self.panel_row("filter-between", "_xlsx.between-2", true, dialog([Some(13), Some(15)], true), cx));
                for &(text, kind) in PERIODS {
                    list = list.child(self.panel_row(format!("filter-period-{kind}"), text, true, apply(ColumnFilter::Period(kind.into())), cx));
                }
                let open = p.section == Some(Section::AllDates);
                list = list.child(self.panel_row(
                    "filter-all-dates",
                    if open { "_xlsx.all-dates-in-the-period" } else { "_xlsx.all-dates-in-the-period-2" },
                    true,
                    Rc::new(|this, _, cx| {
                        if let Some(p) = this.wb_mut().filter_panel.as_mut() {
                            p.section = Some(if p.section == Some(Section::AllDates) { Section::Conditions } else { Section::AllDates });
                        }
                        cx.notify();
                    }),
                    cx,
                ));
                if open {
                    let mut months = v_flex().pl_3();
                    for q in 1..=4 {
                        months = months.child(self.panel_row(format!("filter-q{q}"), crate::shell::i18n::format("_xlsx.quarter-q", &[("q", &q)]), true, apply(ColumnFilter::Period(format!("Q{q}"))), cx));
                    }
                    for m in 1..=12 {
                        months = months.child(self.panel_row(format!("filter-m{m}"), crate::shell::i18n::format("_xlsx.month-m", &[("m", &m)]), true, apply(ColumnFilter::Period(format!("M{m}"))), cx));
                    }
                    list = list.child(months);
                }
            }
            ColumnKind::Text => {}
        }
        list.child(self.panel_row("filter-custom", "_xlsx.custom-filter", true, dialog([Some(0), None], true), cx)).into_any_element()
    }

    /// The dialog opened from the ▼ panel, for the shared dialog host (`edit_panels.rs` lists it).
    pub(crate) fn filter_dialog_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.sheet_state()?.panels.filter_dialog.as_ref()?;
        let (panel, key) = match &p.dialog {
            FilterDialog::Condition(d) => (self.render_condition_dialog(p, d, cx), FILTER_CONDITION_DIALOG),
            FilterDialog::Top(d) => (self.render_top_dialog(d, cx), FILTER_TOP_DIALOG),
        };
        Some(panel.modal_named(key).submit_type(SubmitType::Enter))
    }

    fn render_condition_dialog(&self, p: &FilterDialogPanel, d: &ConditionDialog, cx: &mut Context<Self>) -> SidebarPanel {
        let editor = cx.weak_entity();
        let mut body = v_flex().gap_2().child(crate::shell::i18n::format("_xlsx.show-rows-where-name", &[("name", &p.heading)]));
        for i in 0..2 {
            let current = crate::shell::i18n::text(d.ops[i].map_or("_xlsx.none", |o| CONDITIONS[o].label));
            let mut items = Vec::new();
            if i == 1 {
                items.push(DropdownItem::new(crate::shell::i18n::text("_xlsx.none")).checked(d.ops[1].is_none())
                    .on_select(Rc::new(|this, _, cx| this.with_condition(cx, |d| d.ops[1] = None))));
            }
            for &o in conditions_for(p.kind) {
                items.push(DropdownItem::new(crate::shell::i18n::text(CONDITIONS[o].label)).checked(d.ops[i] == Some(o))
                    .on_select(Rc::new(move |this, _, cx| this.with_condition(cx, |d| d.ops[i] = Some(o)))));
            }
            body = body.child(crate::shell::chrome::dropdown_row("", Dropdown::new("filter-dialog-op", current, items, &editor).instance(i).wide()))
                .child(crate::shell::chrome::text_field_row("", crate::shell::chrome::text_field(&d.values[i]).full_width()));
            if i == 0 {
                body = body.child(
                    crate::shell::chrome::radio_group_row("", vec![(radio_button("filter-dialog-and", d.and, false, "AND", cx.listener(|this, _, _, cx| this.with_condition(cx, |d| d.and = true)))).into_any_element(), (radio_button("filter-dialog-or", !d.and, false, "OR", cx.listener(|this, _, _, cx| this.with_condition(cx, |d| d.and = false)))).into_any_element()]),
                );
            }
        }
        body = body.child(div().text_color(cx.theme().muted_foreground).child(crate::shell::i18n::text("_xlsx.use-to-represent-any-single-character-use-to-rep")));
        if let Some(e) = d.error.as_ref() {
            body = body.children(crate::shell::chrome::panel_message(e));
        }
        SidebarPanel::with_footer(crate::shell::i18n::text("_xlsx.autofilter-options"), body.into_any_element(), self.filter_dialog_actions(cx))
    }

    fn render_top_dialog(&self, d: &TopDialog, cx: &mut Context<Self>) -> SidebarPanel {
        let editor = cx.weak_entity();
        let which = Dropdown::new("filter-top-which", crate::shell::i18n::text(if d.top { "_xlsx.cf-top" } else { "_xlsx.cf-bottom" }),
            [(true, "_xlsx.cf-top"), (false, "_xlsx.cf-bottom")].into_iter().map(|(top, id)| {
                DropdownItem::new(crate::shell::i18n::text(id)).checked(d.top == top).on_select(Rc::new(move |this, _, cx| this.with_top(cx, |d| d.top = top)))
            }).collect(), &editor).button_width(px(90.));
        let unit = Dropdown::new("filter-top-unit", crate::shell::i18n::text(if d.percent { "_xlsx.percent-2" } else { "_xlsx.cf-items" }),
            [(false, "_xlsx.cf-items"), (true, "_xlsx.percent-2")].into_iter().map(|(percent, id)| {
                DropdownItem::new(crate::shell::i18n::text(id)).checked(d.percent == percent).on_select(Rc::new(move |this, _, cx| this.with_top(cx, |d| d.percent = percent)))
            }).collect(), &editor).button_width(px(100.));
        let mut body = v_flex().gap_2().child(
            // "Top" [n] "Items" is one sentence. The box is applied by OK (not on Enter): a step only changes it. Excel: 1–500 items or percent.
            crate::shell::chrome::inline_row("", [
                which.into_any_element(),
                div().w(px(70.)).child(crate::shell::chrome::text_field(&d.count).full_width().spinner("filter-top-count", crate::shell::chrome::SpinnerSpec::new(1.0, 3).range(1.0, 500.0).integer_only(), cx, |_, _, _, _| {})).into_any_element(),
                unit.into_any_element(),
            ]),
        );
        if let Some(e) = d.error.as_ref() {
            body = body.children(crate::shell::chrome::panel_message(e));
        }
        SidebarPanel::with_footer(crate::shell::i18n::text("_xlsx.top-10-autofilter"), body.into_any_element(), self.filter_dialog_actions(cx))
    }

    /// OK and キャンセル of both dialogs (キャンセル closes the shared dialog).
    fn filter_dialog_actions(&self, cx: &mut Context<Self>) -> crate::shell::chrome::ActionBar {
        crate::shell::chrome::action_bar()
            .action(ActionDefinition::new("filter-dialog-ok", crate::shell::i18n::text("shell.action.ok"), ActionButtonKind::Primary).on_click(cx.listener(|this, _, window, cx| this.filter_dialog_ok(window, cx))))
            .action(crate::shell::chrome::dialog_cancel_definition(cx))
    }

    /// Where the ▼ buttons of the filter's headings are, in the window (from where the headers were painted): (its filter, its column, its box, filtered).
    pub(crate) fn filter_arrows(&self) -> Vec<(FilterTarget, u32, Bounds<Pixels>, bool)> {
        let Some((_, sheet)) = self.current_sheet() else { return Vec::new() };
        let Some(g) = self.sheet_state().map(|s| s.header_geometry.borrow().clone()) else { return Vec::new() };
        let mut filters: Vec<(FilterTarget, AutoFilter)> = sheet.auto_filter.clone().map(|f| (FilterTarget::Sheet, f)).into_iter().collect();
        filters.extend(sheet.tables.iter().enumerate().filter_map(|(i, t)| t.filter.clone().filter(|_| t.header_rows > 0).map(|f| (FilterTarget::Table(i), f))));
        let mut out = Vec::new();
        for (target, f) in filters {
            let Some(&(_, top, bottom)) = g.rows.iter().find(|r| r.0 == f.range.first_row) else { continue };
            let side = (bottom - top).clamp(12.0, 18.0);
            for &(column, left, right) in g.columns.iter().filter(|(c, _, _)| (f.range.first_column..=f.range.last_column).contains(c)) {
                // At the end of the cell: the left one in a right to left sheet (Excel 365, measured 2026-12-02).
                let button_left = if g.flipped { left + 2.0 } else { right - side - 2.0 };
                let filtered = f.columns.iter().any(|(c, _)| *c == column);
                out.push((target, column, Bounds::new(point(px(button_left), px(bottom - side - 2.0)), size(px(side), px(side))), filtered));
            }
        }
        out
    }

    /// Whether `position` (in the window) is on a ▼ of the filter's headings: a press there that closes the panel goes on to open that ▼'s (K0187 T35, T36).
    fn on_filter_arrow(&self, position: Point<Pixels>) -> bool {
        self.filter_arrows().iter().any(|(_, _, b, _)| b.contains(&position))
    }

    /// The ▼ buttons of the filter's headings, laid over the headers' area
    /// (window positions from where the headers were painted).
    pub(crate) fn filter_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((ox, oy)) = self.sheet_state().map(|s| s.header_geometry.borrow().origin) else { return Vec::new() };
        let mut out = Vec::new();
        for (target, column, b, filtered) in self.filter_arrows() {
            let key = match target {
                FilterTarget::Sheet => 0,
                FilterTarget::Table(i) => i + 1,
            };
            let side = f32::from(b.size.width);
            out.push(
                div()
                    .id(SharedString::from(format!("filter-button-{key}-{column}")))
                    .absolute()
                    .left(px(f32::from(b.origin.x) - ox))
                    .top(px(f32::from(b.origin.y) - oy))
                    .size(px(side))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(0xFFFFFF))
                    .border_1()
                    .border_color(rgb(0xA6A6A6))
                    .text_size(px(side * 0.55))
                    .text_color(if filtered { rgb(0x217346) } else { rgb(0x404040) })
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_filter_menu_in(target, column, e.position, window, cx);
                    }))
                    .child(if filtered { "▼●" } else { "▼" })
                    .into_any_element(),
            );
        }
        out
    }
}

/// A comparison of the dialog as the file has it: the operator, and the
/// value typed with the condition's wildcards (a date as its serial, a
/// number compared by size as a number). `None` if a date or number cannot
/// be read, or a size comparison has no value.
pub(crate) fn encode_condition(op: usize, text: &str, kind: ColumnKind, date1904: bool) -> Option<(String, String)> {
    let c = &CONDITIONS[op];
    let plain = c.before.is_empty() && c.after.is_empty();
    let ordered = matches!(c.op, "greaterThan" | "greaterThanOrEqual" | "lessThan" | "lessThanOrEqual");
    if text.is_empty() && ordered {
        return None;
    }
    let value = match kind {
        ColumnKind::Date if plain && !text.is_empty() => ibis_calc::number_to_xml(ibis_calc::eval::convert::parse_number_text(text, date1904)?.floor()),
        ColumnKind::Number if ordered => ibis_calc::number_to_xml(ibis_calc::eval::convert::parse_number_text(text, date1904)?),
        _ => format!("{}{}{}", c.before, text, c.after),
    };
    Some((c.op.to_string(), value))
}

/// The dialog's comparison (index into [`CONDITIONS`]) and text for one
/// read from the file.
pub(crate) fn decode_condition(op: &str, value: &str, kind: ColumnKind, date1904: bool) -> (usize, String) {
    let before = value.len() > 1 && value.starts_with('*');
    let after = value.len() > 1 && value.ends_with('*') && !value.ends_with("~*");
    let core = value.get(usize::from(before)..value.len() - usize::from(after)).unwrap_or(value);
    let index = match (kind, op) {
        (ColumnKind::Date, "greaterThan") => 12,
        (ColumnKind::Date, "greaterThanOrEqual") => 13,
        (ColumnKind::Date, "lessThan") => 14,
        (ColumnKind::Date, "lessThanOrEqual") => 15,
        _ => CONDITIONS.iter().position(|c| c.op == op && (c.before == "*") == before && (c.after == "*") == after).unwrap_or(0),
    };
    let text = match (kind, core.parse::<f64>()) {
        (ColumnKind::Date, Ok(n)) => {
            let (y, m, d) = ibis_calc::eval::convert::date_from_serial(n.floor() as i64, date1904);
            format!("{y}/{m}/{d}")
        }
        _ => core.to_string(),
    };
    (index, text)
}

#[cfg(test)]
mod tests {
    use super::{ColumnKind, decode_condition, encode_condition};

    #[test]
    fn conditions_are_written_as_excel_writes_them() {
        let text = |op, s: &str| encode_condition(op, s, ColumnKind::Text, false).unwrap();
        assert_eq!(text(10, "店"), ("equal".into(), "*店*".into()));
        assert_eq!(text(7, "駅"), ("notEqual".into(), "駅*".into()));
        assert_eq!(text(8, "店"), ("equal".into(), "*店".into()));
        let date = encode_condition(13, "2026/10/1", ColumnKind::Date, false).unwrap();
        assert_eq!(date, ("greaterThanOrEqual".into(), "46296".into()));
        assert_eq!(encode_condition(2, "1,000", ColumnKind::Number, false).unwrap(), ("greaterThan".into(), "1000".into()));
        assert_eq!(decode_condition("greaterThanOrEqual", "46296", ColumnKind::Date, false), (13, "2026/10/1".into()));
        assert_eq!(decode_condition("notEqual", "*店*", ColumnKind::Text, false), (11, "店".into()));
        assert_eq!(decode_condition("equal", "駅*", ColumnKind::Text, false), (6, "駅".into()));
        assert!(encode_condition(13, "あした", ColumnKind::Date, false).is_none());
        assert!(encode_condition(2, "", ColumnKind::Number, false).is_none());
    }
}

/// The scenarios' probe sees `control` as `id`; nothing in a build without the probe (the app, the browser's).
fn probed(control: Stateful<Div>, id: ElementId) -> Stateful<Div> {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    return crate::shell::scenario::button_probe::observe_control(control, id);
    #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
    {
        let _ = id;
        control
    }
}
