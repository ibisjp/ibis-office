// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Excel-like parts of the window for a workbook: the formula bar with
//! the name box, the ジャンプ dialog, the row and column headers, the
//! selected cell and the sheet tabs, and moving about the cells.
//!
//! They are drawn in the editor only; the worksheet itself (and what is
//! exported) is drawn by `sheet_view.rs`.

/// The formula bar is one line tall: the input method's underline sits 2 px above the text's baseline position so its lower edge is not cut by the bar (K0044, the user's request).
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_doc_model::{CellRange, SlideId, cell_name, sheet_command::Axis};

use crate::shell::icons::Material;
use super::sheet_tab_scroll::{TAB_BUTTON_WIDTH, reveal_offset};

/// The sheet tabs' exception to K0073 (a finger held on the spot is a right click at 500 ms, within 8 px): a finger held on a tab lifts it at 500 ms, the menu comes
/// 500 ms later (1000 ms in all) if the tab has not been moved, and a move beyond the slop in between carries the tab (K0079).
const FINGER_MENU_AFTER_LIFT: std::time::Duration = std::time::Duration::from_millis(500);
/// How far the finger may move after the lift and still be "not moved" (gpui's `touch_slop`, the one K0073 uses).
const FINGER_SLOP: f32 = 8.;
use super::sheet_tab_drag;
use crate::shell::editor::{BaseEditor, SlideLayout, Tool, WorkspaceContent, sheet_of};

// The headers' measures and the selection colours are shared with the window: shell/sheet_metrics.rs.
pub use crate::shell::sheet_metrics::{COLUMN_HEADER_HEIGHT, ROW_HEADER_WIDTH, SELECTION_COLOR, row_header_width};
use crate::ext::*;

/// Dragging with ⌘ held to deselect (unselect) a rectangle of cells.
#[derive(Clone, Debug)]
pub(crate) struct DeselectDrag {
    pub(crate) anchor: (u32, u32),
    pub(crate) base_ranges: Vec<CellRange>,
}

actions!(
    ibis_office,
    [
        /// Open the ジャンプ dialog (Excel's Go To).
        GoTo,
        /// Open テーブルの作成 (Excel's ⌘T).
        InsertTable,
        /// グループ化 of the selected rows or columns (Excel's Alt+Shift+→; ⌘+Shift+K on a Mac).
        GroupLines,
        /// グループ解除 of the selected rows or columns (Excel's Alt+Shift+←; ⌘+Shift+J on a Mac).
        UngroupLines,
        /// Select the cell at the edge of the data region above (Excel's Ctrl+↑).
        JumpCellUp,
        /// Select the cell at the edge of the data region below.
        JumpCellDown,
        /// Select the cell at the edge of the data region to the left.
        JumpCellLeft,
        /// Select the cell at the edge of the data region to the right.
        JumpCellRight,
        /// Stretch the selected range to the edge of the data region above.
        ExtendJumpUp,
        /// Stretch the selected range to the edge of the data region below.
        ExtendJumpDown,
        /// Stretch the selected range to the edge of the data region to the left.
        ExtendJumpLeft,
        /// Stretch the selected range to the edge of the data region to the right.
        ExtendJumpRight,
        /// Select the cell in column A of the selected row (Excel's Home).
        SelectRowStart,
        SelectRowEnd,
        ExtendRowEnd,
        /// Stretch the selected range to column A.
        ExtendRowStart,
        /// Select A1, or the top-left cell past frozen panes (Excel's Ctrl+Home).
        SelectFirstCell,
        /// Stretch the selected range to that cell.
        ExtendFirstCell,
        /// Select the last cell in use (Excel's Ctrl+End).
        SelectLastCell,
        /// Stretch the selected range to the last cell in use.
        ExtendLastCell,
        /// Stretch the selected range a screen down (Excel's Shift+PageDown).
        ExtendPageDown,
        /// Stretch the selected range a screen up (Excel's Shift+PageUp).
        ExtendPageUp,
        /// Edit the selected cell's content (Excel's F2).
        EditCell,
        /// Backspace: a character while typing, else the selected cells' values.
        CellBackspace,
        /// Delete: a character while typing, else the selected cells' values.
        CellDelete,
        /// Bold on or off for the selected cells (⌘B).
        CellBold,
        /// Italic on or off (⌘I).
        CellItalic,
        /// Underline on or off (⌘U).
        CellUnderline,
        /// Copy the selected cells (⌘C).
        CellCopy,
        /// Cut the selected cells (⌘X).
        CellCut,
        /// Paste at the selected cell (⌘V).
        CellPaste,
        /// Paste values only (⇧⌘V).
        CellPastePlain,
        /// Open the Paste Special dialog (⌘⌥V / ⌃⌥V).
        CellPasteSpecialDialog,
        /// Take the formats off the selected cells (⌘\\).
        ClearCellFormats,
        /// Tab: finish the entry and go right (remembering where the Tabs began).
        CellTab,
        /// Select the whole sheet (⌘A).
        SelectAllCells,
        /// Open the link panel (⌘K).
        InsertLink,
        /// 検索と置換 (⌘F, Ctrl+F).
        OpenSheetFind,
        /// 次を検索・前を検索 (macOS の ⌘G・⇧⌘G).
        SheetFindNext,
        SheetFindPrevious,
        /// A line break in the find or replace field (Ctrl+J, as in Excel: #458).
        SheetFindLineBreak,
        /// F4: cycle the reference while typing a formula.
        CycleReference,
        /// Enter: finish the entry and go down (to where the Tabs began, after Tabs).
        CellEnter,
        /// ⌘1 (⌃1): the cell format settings (セルの書式設定).
        OpenCellFormat,
        /// ⌃⇧L (⌘⇧F on a Mac): the filter ▼ on or off.
        ToggleFilter,
        /// ⌘D (⌃D): copy the selection's first row down over it.
        FillDown,
        /// ⌘R (⌃R): copy the selection's first column right over it.
        FillRight,
        /// Copy the selection's last row up over it.
        FillUp,
        /// Copy the selection's last column left over it.
        FillLeft,
        /// ⌃; today's date into the cell (Excel's current date).
        InsertDate,
        /// ⌘; (⌃⇧; on Windows) the time now into the cell.
        InsertTime,
        /// ⌃Space: the columns of the selection, whole.
        SelectColumns,
        /// ⇧Space: the rows of the selection, whole.
        SelectRows,
        /// ⌃Enter: put the entry into every selected cell (and the ranges
        /// 条件を選択してジャンプ selected with them), staying put.
        CellFillSelection,
        /// ⌥Enter (Excel's Alt+Enter): a line break in what is being typed.
        CellLineBreak,
        /// ⌥↓ (Excel's Alt+↓): Pick from Drop-down List (or validation list).
        PickFromList,
        /// ⌃E: フラッシュ フィル.
        FlashFill,
        /// Hide the selected rows (⌃9), as Excel.
        HideRows,
        /// Hide the selected columns (⌃0).
        HideColumns,
        /// Show the hidden rows in the selection (⌃⇧9).
        UnhideRows,
        /// Show the hidden columns in the selection (⌃⇧0).
        UnhideColumns,
        /// F9: calculate all formula cells and data tables in the workbook.
        CalculateNow,
        /// Shift+F9: calculate active worksheet.
        CalculateSheet,
        /// ⌃` (⌘`): toggle show formulas in sheet cells.
        ToggleShowFormulas,
        /// ⌥⌘L (⌃⌥L): reapply active autofilter or table filter.
        ReapplyFilter,
        /// ⇧F2: insert or edit note (新しいメモ / メモの編集).
        EditNote,
        /// ⇧F3: insert function (関数の挿入).
        InsertFunction,
        /// Go to previous comment or note on active sheet.
        PreviousComment,
        /// Go to next comment or note on active sheet.
        NextComment,
        /// Toggle show all notes.
        ToggleShowAllNotes,
        /// ⌘+ (⌃+): insert cells/rows/columns according to selection.
        SheetInsert,
        /// ⌘- (⌃-): delete cells/rows/columns according to selection.
        SheetDelete,
    ]
);

/// Excel's maximum row count per worksheet (1-indexed: 1..=1,048,576; 0-indexed: 0..1,048,576).
pub(crate) const MAX_SHEET_ROWS: u32 = 1_048_576;
/// Excel's maximum column count per worksheet (1-indexed: 1..=16,384; 0-indexed: 0..16,384).
pub(crate) const MAX_SHEET_COLUMNS: u32 = 16_384;

/// Room kept for the workspace's scrollbars when a cell is scrolled into view.
pub const SCROLLBAR_ROOM: f32 = 14.0;

/// The tint over the selected range (Excel's translucent grey).
const RANGE_TINT: u32 = 0x2020201a;
/// Page break preview: the grey over the cells outside the print area (a
/// translucent grey, so their contents still show, as in Excel) and the
/// blue line around the print area.
const OUTSIDE_PRINT_AREA: u32 = 0x5f5f5f99;
const PRINT_AREA_LINE: u32 = 0x2f5ce0;
/// Blue border around a dynamic array spill range (solid when active, dashed on `#SPILL!`).
pub(crate) const SPILL_BORDER_COLOR: u32 = 0x2f5ce0;
/// Width of the line around the print area, in pixels.
const PRINT_AREA_LINE_WIDTH: f32 = 2.0;

/// If `(row, column)` is a non-anchor destination cell inside an active (unblocked) dynamic array
/// spill range on `sheet`, returns the anchor cell's formula string (with leading `=`) to display
/// as a gray ghost formula in the formula bar (#122 / issue #24).
pub fn spilled_ghost_formula_on(sheet: &ibis_doc_model::Sheet, row: u32, column: u32) -> Option<String> {
    if sheet.cell(row, column).is_some_and(|c| c.formula.is_some()) {
        return None;
    }
    for (&anchor, &range) in &sheet.spills {
        if anchor == (row, column) {
            continue;
        }
        if (range.first_row..=range.last_row).contains(&row) && (range.first_column..=range.last_column).contains(&column) {
            let anchor_cell = sheet.cell(anchor.0, anchor.1)?;
            if anchor_cell.value == ibis_doc_model::CellValue::Error(ibis_doc_model::CellError::Spill) {
                continue;
            }
            return sheet.shown_formula(anchor_cell);
        }
    }
    None
}

/// Returns the active dynamic array spill outlines `(range, is_blocked)` to draw for the current selection (#122 / issue #24):
/// - `(range, false)` when the selection enters/intersects an unblocked multi-cell spill range (drawn with a thin solid blue border + outer drop shadow).
/// - `(range, true)` when a `#SPILL!` cell is selected (drawn with a thin dashed blue border + outer drop shadow around the intended spill range).
pub fn active_spill_outlines_on(
    presentation: &ibis_doc_model::Presentation,
    slide_id: SlideId,
    sheet: &ibis_doc_model::Sheet,
    current_cell: Option<(u32, u32)>,
    selected_ranges: &[CellRange],
) -> Vec<(CellRange, bool)> {
    let mut out = Vec::new();
    let range_intersects = |r: CellRange| {
        current_cell.is_some_and(|(col, row)| (r.first_row..=r.last_row).contains(&row) && (r.first_column..=r.last_column).contains(&col))
            || selected_ranges.iter().any(|sel| {
                sel.first_row <= r.last_row
                    && sel.last_row >= r.first_row
                    && sel.first_column <= r.last_column
                    && sel.last_column >= r.first_column
            })
    };
    let cell_selected = |row: u32, col: u32| {
        current_cell == Some((col, row))
            || selected_ranges.iter().any(|sel| (sel.first_row..=sel.last_row).contains(&row) && (sel.first_column..=sel.last_column).contains(&col))
    };

    // 1. Unblocked multi-cell spill ranges whose area intersects the current selection.
    for (&anchor, &range) in &sheet.spills {
        let is_blocked = sheet
            .cell(anchor.0, anchor.1)
            .is_some_and(|c| c.value == ibis_doc_model::CellValue::Error(ibis_doc_model::CellError::Spill));
        if !is_blocked && (range.last_row > range.first_row || range.last_column > range.first_column) && range_intersects(range) {
            out.push((range, false));
        }
    }

    // 2. Blocked (#SPILL!) formula cells currently selected: show their intended spill range with a dashed border.
    let mut seen = std::collections::HashSet::new();
    for cell in cells_of_selection(sheet, current_cell, selected_ranges) {
        if cell.value != ibis_doc_model::CellValue::Error(ibis_doc_model::CellError::Spill) {
            continue;
        }
        if !cell_selected(cell.row, cell.column) || !seen.insert((cell.row, cell.column)) {
            continue;
        }
        let stored = sheet.spills.get(&(cell.row, cell.column)).copied();
        let intended = match stored {
            Some(r) if r.last_row > r.first_row || r.last_column > r.first_column => Some(r),
            _ if cell.formula.is_some() => {
                let view = ibis_doc_model::sheet_calc::BookView::new(presentation);
                view.index_of_slide(slide_id)
                    .and_then(|sheet_idx| view.calculate_only(&[(sheet_idx, cell.row, cell.column)]).into_iter().next())
                    .and_then(|res| res.spill)
                    .map(|(rows, cols, _)| CellRange {
                        first_row: cell.row,
                        first_column: cell.column,
                        last_row: (cell.row + (rows as u32).saturating_sub(1)).min(MAX_SHEET_ROWS - 1),
                        last_column: (cell.column + (cols as u32).saturating_sub(1)).min(MAX_SHEET_COLUMNS - 1),
                    })
                    .or(stored)
            }
            other => other,
        };
        if let Some(r) = intended {
            out.push((r, true));
        }
    }
    out
}
/// The cells of the rows the selection covers (the current cell and the ranges). Found by bisection, so what is visited follows
/// the selection and not the number of cells in the sheet: a million-row spill is five million cells, and this is asked on every
/// frame (issue #137). A cell in two of the ranges is given twice.
pub(crate) fn cells_of_selection<'a>(
    sheet: &'a ibis_doc_model::Sheet,
    current_cell: Option<(u32, u32)>,
    selected_ranges: &'a [CellRange],
) -> impl Iterator<Item = &'a ibis_doc_model::SheetCell> + 'a {
    current_cell
        .map(|(column, row)| CellRange { first_row: row, last_row: row, first_column: column, last_column: column })
        .into_iter()
        .chain(selected_ranges.iter().copied())
        .flat_map(move |r| sheet.cells_in_rows(r.first_row, r.last_row))
}

/// The headers' background, lines and labels.
pub(crate) const HEADER_BACKGROUND: u32 = 0xf3f3f3;
pub(crate) const HEADER_LINE: u32 = 0xd4d4d4;
pub(crate) const HEADER_TEXT: u32 = 0x444444;
/// The headers of the selected rows and columns.
pub(crate) const HEADER_SELECTED: u32 = 0xd3e7d9;
/// Size of the labels in the headers, in pixels.
const HEADER_FONT_SIZE: f32 = 11.0;

/// The letters of a column, such as `AB`.
pub(crate) fn column_letters(column: u32) -> String {
    cell_name(column, 0).trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

use super::cell_edit::BAR_LINE_HEIGHT;
use super::line_ranges::in_spans;

/// The height of the formula bar's text field when widened: four lines.
pub(crate) const BAR_EXPANDED_HEIGHT: f32 = BAR_LINE_HEIGHT * 4.0 + 4.0;

/// The lines of the formula bar's text: widened, in a column that scrolls; closed, the one line.
fn bar_text(rows: Vec<impl IntoElement>, expanded: bool, scroll: Option<&ScrollHandle>) -> AnyElement {
    if !expanded {
        return h_flex().truncate().children(rows).into_any_element();
    }
    let mut column = div().id("formula-bar-text").flex().flex_col().flex_1().min_w_0().h_full().overflow_y_scroll().children(rows);
    if let Some(handle) = scroll {
        column = column.track_scroll(handle);
    }
    column.into_any_element()
}

/// Build the searchable menu entries for the bottom-left sheet list button (#98).
pub fn sheet_list_menu_entries(editor: &BaseEditor) -> Vec<crate::shell::chrome::MenuEntry> {
    let wb_sheets = editor.presentation().workbook.as_ref().map(|w| &w.sheets);
    editor
        .presentation()
        .slides
        .iter()
        .enumerate()
        .filter(|(_, slide)| {
            wb_sheets.is_none_or(|ws| ws.iter().find(|s| s.slide == Some(slide.id)).is_none_or(|s| s.hidden.is_none()))
        })
        .map(|(index, slide)| {
            let id = slide.id;
            let current = id == editor.current_slide;
            let name = slide.name.clone().unwrap_or_else(|| format!("Sheet{}", index + 1));
            let tab_color = sheet_of(slide).and_then(|(_, sheet)| sheet.tab_color);
            crate::shell::chrome::MenuItem::new("xlsx.sheet-list.item", name)
                .checked(current)
                .swatch_opt(tab_color)
                .on(move |this, window, cx| {
                    this.select_slide(id, window, cx);
                    this.focus_handle.focus(window, cx);
                    this.request_sheet_tab_reveal(id, cx);
                })
                .into()
        })
        .collect()
}

#[ibis_office_macros::editor_ext(SheetUi)]
impl BaseEditor {
    /// The ▼ of the formula bar: widen it to several lines, or close it again.
    pub fn toggle_formula_bar_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.sheet_state_mut() {
            state.bar_expanded = !state.bar_expanded;
            state.bar_scroll.set_offset(point(px(0.), px(0.)));
        }
        cx.notify();
    }

    /// 関数の挿入 (fx / ⇧F3 / xlsx.insert-function): the panel to choose a function and fill in its arguments
    /// (`function_dialog.rs`).
    pub(crate) fn insert_function_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_function_panel(window, cx);
    }

    /// Insert a function call (e.g. `SUM(`) into the active cell:
    /// - If not currently editing, starts editing with `={name}(`
    /// - If editing, appends or inserts `{name}(` at caret
    pub(crate) fn insert_function_named(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.cell_edit().is_none() && self.selection.is_none() && self.current_cell().is_some() {
            self.begin_cell_edit(super::cell_edit::EditMode::Edit, true, cx);
        }
        if let Some(edit) = self.cell_edit_mut() {
            let func_call = format!("{name}(");
            edit.before_change(super::cell_edit_history::Change::Other);
            if edit.text.is_empty() {
                edit.text = format!("={func_call}");
            } else if !edit.text.starts_with('=') {
                edit.text.insert(0, '=');
                edit.text.push_str(&func_call);
            } else {
                let caret = edit.caret.min(edit.text.encode_utf16().count());
                let b = super::cell_edit::byte_at(&edit.text, caret);
                edit.text.insert_str(b, &func_call);
            }
            edit.caret = edit.text.encode_utf16().count();
            edit.anchor = None;
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// The name box and the content of the selected cell: its formula
    /// (with `=`) if it has one, otherwise its value as displayed. The
    /// content is read-only; a reference typed in the name box is selected.
    pub(crate) fn render_formula_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.grid_keep_selection_inside();
        self.sync_name_box(window, cx);
        self.apply_pending_view_scroll();
        self.start_right_to_left_sheet();
        if self.wb().jump.pending_scroll && self.workspace_bounds.is_some() {
            // Jumped before the workspace was laid out.
            self.wb_mut().jump.pending_scroll = false;
            self.scroll_range_into_view(true);
        }
        let theme = cx.theme();
        let editing_text = self.cell_edit().filter(|e| e.slide == self.current_slide && e.note.is_none()).map(|e| e.text.clone());
        // While typed into, the bar shows the caret and the selection as the cell does.
        let bar_rect = self.sheet_state().map(|s| s.bar_bounds.clone());
        let bar_marked = self.sheet_state().map(|s| s.bar_marked_rect.clone());
        if let Some(m) = &bar_marked { m.set(None); }
        let expanded = self.sheet_state().is_some_and(|s| s.bar_expanded);
        let bar_scroll = self.sheet_state().map(|s| s.bar_scroll.clone());
        let bar_height=self.formula_bar_height(window);
        let width=self.wb().bar_bounds.get().map_or((f32::from(window.viewport_size().width)-210.).max(1.),|b|(f32::from(b.size.width)-20.).max(1.));
        let editing_lines: Option<Vec<(usize,String)>>=editing_text.as_ref().map(|text|super::formula_layout::visual_lines(text,width,window));
        if let Some(lines)=&editing_lines {self.wb_mut().bar_visual_lines=lines.clone();self.wb_mut().bar_shapes=lines.iter().map(|(_,l)|std::rc::Rc::new(super::formula_layout::shape_bar_line(l,window))).collect();}
        let editing_bar_lines=self.cell_edit().zip(editing_lines.as_ref()).map(|(edit,lines)|{
            let row=self.wb().bar_caret_row.filter(|&i|lines.get(i).is_some_and(|(a,l)|(*a..=*a+l.encode_utf16().count()).contains(&edit.caret))).unwrap_or_else(||lines.iter().rposition(|(start,_)|*start<=edit.caret).unwrap_or(0));
            if expanded {if let Some(handle)=&bar_scroll {let top=row as f32*BAR_LINE_HEIGHT;let seen=-f32::from(handle.offset().y);let shown=bar_height-4.;if top<seen{handle.set_offset(point(px(0.),px(-top)));}else if top+BAR_LINE_HEIGHT>seen+shown{handle.set_offset(point(px(0.),px(-(top+BAR_LINE_HEIGHT-shown))));}}}
            lines.iter().enumerate().filter(|(i,_)|expanded||*i==row).map(|(i, (a,l))|{let mut line=edit.bar_line(*a,l);if i!=row{line.caret_byte=None;}line}).collect::<Vec<_>>()
        });
        let ghost_formula = (self.selection.is_none() && editing_text.is_none() && !self.formula_hidden_here())
            .then(|| self.current_sheet().zip(self.current_cell()).and_then(|((_, sheet), (column, row))| spilled_ghost_formula_on(sheet, row, column)))
            .flatten();
        let is_ghost_formula = ghost_formula.is_some();
        let content = match (self.selection, self.current_sheet(), self.current_cell()) {
            _ if editing_text.is_some() => editing_text.clone().unwrap_or_default(),
            // 数式を表示しない on a protected sheet: nothing.
            (None, Some(_), Some(_)) if self.formula_hidden_here() => String::new(),
            _ if ghost_formula.is_some() => ghost_formula.unwrap().replace("\r\n", "\n").replace('\r', "\n"),
            // A cell of a data table shows its TABLE formula, as Excel's bar does.
            (None, Some((_, sheet)), Some((column, row))) if sheet.data_tables.iter().any(|t| (t.range.first_row..=t.range.last_row).contains(&row) && (t.range.first_column..=t.range.last_column).contains(&column)) => {
                let t = sheet.data_tables.iter().find(|t| (t.range.first_row..=t.range.last_row).contains(&row) && (t.range.first_column..=t.range.last_column).contains(&column)).unwrap();
                let name = |c: Option<(u32, u32)>| c.map(|(r, c)| ibis_doc_model::cell_name(c, r)).unwrap_or_default();
                format!("{{=TABLE({},{})}}", name(t.row_input), name(t.column_input))
            }
            (None, Some((_, sheet)), Some((column, row))) => {
                let content = sheet.cell(row, column).map(|cell| match sheet.shown_formula(cell) {
                    Some(formula) => formula,
                    // A number as Excel's bar shows it (a date or time as a date or time, a percentage with %; #199).
                    None => match &cell.value {
                        ibis_doc_model::CellValue::Number(n) => ibis_calc::input::number_edit_text(*n, &sheet.styles[cell.style as usize].number_format, self.presentation().workbook.as_ref().is_some_and(|w| w.date1904)),
                        _ => cell.text.clone(),
                    },
                });
                // Line breaks stay: closed, the bar shows the first line; widened, all of them.
                content.unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n")
            }
            (Some(shape_id), _, _) => {
                let formula = self.slide().shape_formulas.get(&shape_id);
                match formula {
                    Some(f) => if f.starts_with('=') { f.clone() } else { format!("={f}") },
                    None => String::new(),
                }
            }
            _ if !self.selected_shapes().is_empty() => {
                let shapes = self.selected_shapes();
                let formula = shapes.first().and_then(|s| self.slide().shape_formulas.get(&s.id));
                match formula {
                    Some(f) => if f.starts_with('=') { f.clone() } else { format!("={f}") },
                    None => String::new(),
                }
            }
            _ => String::new(),
        };
        if editing_text.is_none(){let lines=super::formula_layout::visual_lines(&content,width,window);self.wb_mut().bar_shapes=lines.iter().map(|(_,l)|std::rc::Rc::new(super::formula_layout::shape_bar_line(l,window))).collect();self.wb_mut().bar_visual_lines=lines;}
        let field = || {
            div().cursor(crate::shell::cursor_place::CursorPlace::Text.cursor())
                .h(px(if expanded { bar_height } else { ibis_office_base::touch_mode::control_height(30. - 8.) }))
                .px_2()
                .flex()
                .when(!expanded, |d| d.items_center())
                .border_1()
                .border_color(theme.border)
                .rounded_sm()
                .bg(theme.background)
        };
        // The space above and below the formula's field in the bar: 4 with a mouse (30 high, the field 22), 2 with fingers (40 and 36); the widened bar keeps it.
        let field_margin = (ibis_office_base::touch_mode::toolbar_height(30.) - ibis_office_base::touch_mode::control_height(30. - 8.)) / 2.;
        let bar=h_flex()
            .relative()
            .h(px(if expanded { bar_height + 2. * field_margin } else { ibis_office_base::touch_mode::toolbar_height(30.) }))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .when(!expanded, |d| d.items_center())
            .when(expanded, |d| d.items_start().py(px(field_margin)))
            .text_sm()
            // 設定 > スプレッドシート > 数式バーの英数フォント (#149).
            .when_some(crate::shell::settings_dialog::formula_bar_font(), |d, family| d.font_family(family))
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .when(!(expanded && crate::shell::narrow_layout::is_narrow(window)), |d| d.child({
                let arrow_color = theme.muted_foreground;
                // (K0148 item 8: a narrow window that has the formula widened has no name box: its room is the formula's.)
                div()
                    .relative()
                    .w(px(110.))
                    .flex_shrink_0()
                    // With fingers (K0113) the name box is a finger's height (the Input stays its size in the middle).
                    .h(px(ibis_office_base::touch_mode::control_height(24.)))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                                // The cell being typed into takes what was typed (the input method's composing text too) before the name box takes the focus (#202).
                                if this.cell_edit().is_some() {
                                    this.commit_cell_edit(cx);
                                }
                                this.wb_mut().jump.select_on_release = !this.wb().jump.name_box.read(cx).focus_handle(cx).is_focused(window);
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    if std::mem::take(&mut this.wb_mut().jump.select_on_release) {
                                        this.wb().jump.name_box.update(cx, |input, cx| input.select_all(window, cx));
                                    }
                                }),
                            )
                            .child({
                                // (K0148 item 7: 36 high with fingers.)
                                let mut input = Input::new(&self.wb().jump.name_box).small();
                                if ibis_office_base::touch_mode::now() { input = input.single_line_height(px(ibis_office_base::touch_mode::TOUCH_CONTROL_HEIGHT)); }
                                input
                            }),
                    )
                    .child({
                        let cell = self.wb().jump.name_box_bounds.clone();
                        canvas(|_, _, _| {}, move |bounds, _, _, _| {
                            cell.set(Some(bounds));
                            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                            crate::shell::scenario::button_probe::record_bounds("formula-bar-name-box", bounds);
                        }).absolute().size_full()
                    })
                    .child(
                        div()
                            .absolute()
                            .right(px(2.))
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .child(
                                {
                                    let current=self.name_box_text();
                                    let entries=self.name_box_defined_names().into_iter().map(|name| {
                                        let value=name.clone();
                                        crate::shell::chrome::MenuItem::new("xlsx.name-box-item",name.clone()).checked(name.eq_ignore_ascii_case(&current))
                                            .on(move|e,w,cx| {
                                                if e.go_to_reference(&value,w,cx) {
                                                    e.wb().jump.name_box.update(cx,|input,cx|input.set_value(value.clone(),w,cx));
                                                    e.wb_mut().jump.name_box_shown=value.clone();e.focus_handle.focus(w,cx);
                                                } else {e.status=Some(crate::shell::i18n::format("_xlsx.invalid-reference-text",&[("text",&value)]).into());}
                                                cx.notify();
                                            }).into()
                                    }).collect();
                                    // With fingers the button is a finger wide (K0113 D01; 18 with a mouse).
                                    let drop_width=ibis_office_base::touch_mode::control_size(18.);
                                    let drop_button=Button::new("name-box-dropdown-btn").ghost().xsmall().w(px(drop_width)).h(px(ibis_office_base::touch_mode::control_height(20.))).px(px(0.)).rounded(px(3.))
                                            .child(crate::shell::chrome::icon("arrow_drop_down",16.,arrow_color));
                                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                    let drop_button=crate::shell::scenario::button_probe::observe(drop_button,"name-box-dropdown".into());
                                    crate::shell::chrome::Dropdown::with_button("name-box-dropdown",drop_button,entries,true,0,&cx.weak_entity()).offset_x(px(drop_width+2.-110.)).into_any_element()
                                },
                            ),
                    )
            }))
            .child(
                div()
                    .id("fx-button")
                    .px_1()
                    .italic()
                    .text_color(theme.muted_foreground)
                    .hover(|d| d.text_color(theme.foreground).bg(theme.accent))
                    .rounded_sm()
                    .cursor_pointer()
                    .child("fx")
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        this.insert_function_action(window, cx);
                    })),
            )
            .child(
                field()
                    .border_color(if editing_text.is_some()&&self.focus_handle.is_focused(window){crate::shell::palette::rgb(crate::shell::chrome::PRIMARY_BUTTON_BG).into()}else{theme.border})
                    .flex_1()
                    .min_w_0()
                    // A press on the bar types into the selected cell, as in Excel (the keys go to the cell).
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            if this.cell_edit().is_none() && this.selection.is_none() && this.current_cell().is_some() {
                                this.begin_cell_edit(super::cell_edit::EditMode::Edit, true, cx);
                                if let Some(edit)=this.cell_edit_mut(){edit.caret=0;}
                                this.wb_mut().bar_caret_row=None;
                            }
                            // The caret goes where the bar was pressed.
                            if this.cell_edit().is_some() {
                                this.press_in_bar_text(e.position, e.click_count, e.modifiers.shift, window, cx);
                            }
                            this.focus_handle.focus(window, cx);
                            // Prevent bubble-up to `slide-editor`'s `.track_focus(&self.window_focus)`, which would
                            // overwrite `self.focus_handle` and drop `SHEET_CONTEXT` shortcuts (e.g. Shift+Left / Ctrl+B).
                            cx.stop_propagation();
                        }),
                    )
                    .when_some(bar_rect, |d, rect| d.child(canvas(|_, _, _| {}, move |bounds, _, w, _| {
                        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                        crate::shell::scenario::button_probe::record_bounds("formula-bar-field", bounds);
                        if rect.replace(Some(bounds))!=Some(bounds){crate::shell::frame_stats::count("formula_bar_bounds_refresh");w.refresh();}}).absolute().size_full()))
                    .relative()
                    .overflow_hidden()
                    .child(match editing_bar_lines {
                        Some(lines) => {
                            let fg = theme.foreground;
                            let bar_caret = crate::shell::caret::color_over_theme(theme.background);
                            let bar_focus=self.focus_handle.clone();
                            let rows = lines.into_iter().map(|bar_line| {
                                let text = bar_line.text;
                                let bar_focus=bar_focus.clone();
                                let sel = bar_line.selection_bytes;
                                let caret = bar_line.caret_byte;
                                let marked_underlines = bar_line.marked_underlines;
                                let overlay_text = text.clone();
                                let bar_marked = bar_marked.clone();
                                h_flex()
                                    .relative()
                                    .h(px(BAR_LINE_HEIGHT))
                                    .w_full().min_w_0()
                                    .flex_shrink_0()
                                    .items_center()
                                    .whitespace_nowrap()
                                    // The caret at the end of the text sits on the row's right edge, where it would be clipped.
                                    .child(div().pr(px(2.)).child(SharedString::from(text)))
                                    .when(sel.is_some() || caret.is_some() || !marked_underlines.is_empty(), |d| {
                                        d.child(
                                            canvas(
                                                |_, _, _| {},
                                                move |bounds, _, window, _cx| {
                                                    let style = window.text_style();
                                                    let size = window.rem_size() * 0.875;
                                                    let shaped = if overlay_text.is_empty() {
                                                        None
                                                    } else {
                                                        let run = TextRun {
                                                            len: overlay_text.len(),
                                                            font: style.font(),
                                                            color: style.color,
                                                            background_color: None,
                                                            underline: None,
                                                            strikethrough: None,
                                                        };
                                                        Some(window.text_system().shape_line(SharedString::from(overlay_text.clone()), size, &[run], None))
                                                    };
                                                    let x_at = |b: usize| -> Pixels {
                                                        shaped.as_ref().map_or(px(0.), |s| s.caret_x_for_index(b.min(overlay_text.len())))
                                                    };
                                                    // Where a range of the text is seen (several stretches in text of both directions).
                                                    let spans = |r: std::ops::Range<usize>| shaped.as_ref().map_or_else(Vec::new, |s| s.visual_spans(r.start.min(overlay_text.len())..r.end.min(overlay_text.len())));
                                                    let top = bounds.origin.y + (bounds.size.height - px(14.)) * 0.5;
                                                    if let Some(r) = &sel {
                                                        for (x0, x1) in spans(r.clone()) {
                                                            window.paint_quad(fill(
                                                                Bounds::new(point(bounds.origin.x + x0, top), gpui_kit::size(x1 - x0, px(14.))),
                                                                rgba(0x3390ff55),
                                                            ));
                                                        }
                                                    }
                                                    // The last character of the composing text: the input method's candidate window opens under it (K0020).
                                                    if let (Some(m), Some(end)) = (&bar_marked, marked_underlines.iter().map(|(_, r)| r.end).max()) {
                                                        let end = end.min(overlay_text.len());
                                                        let last = overlay_text[..end].char_indices().last().map_or(0, |(i, _)| i);
                                                        let (x0, x1) = spans(last..end).first().copied().unwrap_or_else(|| (x_at(last), x_at(end)));
                                                        m.set(Some(Bounds::new(point(bounds.origin.x + x0, top), gpui_kit::size((x1 - x0).max(px(1.)), px(14.)))));
                                                    }
                                                    for (style, r) in &marked_underlines {
                                                        for (x0, x1) in spans(r.clone()) {
                                                            // The bar's text is 0.875 rem; a point is 4/3 pixels at the bar's scale.
                                                            let k = 4.0 / 3.0;
                                                            {
                                                                // The typeface's own baseline in the row: its line (ascent + descent) is centred in the row, as the text of the row is; the
                                                                // lines are brought up where they would pass the row's clip (the bar is `overflow_hidden`), whatever the typeface (K0044).
                                                                let (ascent, descent) = shaped.as_ref().map_or((0.0, 0.0), |s| (f32::from(s.ascent), f32::from(s.descent)));
                                                                let height = f32::from(bounds.size.height);
                                                                let baseline = crate::render::ime_text::underline_baseline_within((height + ascent - descent) / 2.0, height, f32::from(size) / k, k, *style);
                                                                crate::render::ime_text::paint_span(window, point(bounds.origin.x + x0, bounds.origin.y), k, *style, f32::from(size) / k, f32::from(x1 - x0), baseline, fg);
                                                            }
                                                        }
                                                    }
                                                    if let Some(c) = caret.filter(|_| bar_focus.is_focused(window) && crate::shell::caret::visible(format!("bar:{caret:?}:{}",overlay_text.len()),window,_cx)) {
                                                        // Align the thin quad to device pixels: glyph advances are fractional,
                                                        // and a subpixel quad may disappear during rasterization.
                                                        let caret_x = window.pixel_snap(bounds.origin.x + x_at(c));
                                                        let caret_top = window.pixel_snap(top);
                                                        window.paint_quad(fill(
                                                            Bounds::new(point(caret_x, caret_top), gpui_kit::size(px(1.), px(14.))),
                                                            bar_caret,
                                                        ));
                                                    }
                                                },
                                            )
                                            .absolute()
                                            .size_full(),
                                        )
                                    })
                            });
                            bar_text(rows.collect::<Vec<_>>(), expanded, bar_scroll.as_ref())
                        }
                        None => {
                            // Closed: the first line; widened: all of them.
                            // Spilled ghost formulas (#122 / issue #24) are rendered in gray (`theme.muted_foreground`).
                            let rows: Vec<Div> = if expanded {
                                super::formula_layout::visual_lines(&content,width,window).into_iter()
                                    .map(|(_,l)| {
                                        div()
                                            .h(px(BAR_LINE_HEIGHT))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .when(is_ghost_formula, |d| d.text_color(theme.muted_foreground))
                                            .child(SharedString::from(l.to_string()))
                                    })
                                    .collect()
                            } else {
                                vec![
                                    div()
                                        .truncate()
                                        .when(is_ghost_formula, |d| d.text_color(theme.muted_foreground))
                                        .child(SharedString::from(content.split('\n').next().unwrap_or("").to_string())),
                                ]
                            };
                            bar_text(rows, expanded, bar_scroll.as_ref())
                        }
                    }),
            )
            // The ▼ at the right end: the bar widened to several lines and back (as Excel's 数式バーの展開).
            .child({
                let expand = Button::new("formula-bar-expand")
                    .ghost()
                    .small()
                    // (K0148 item 8: the bar grows upward when it is at the bottom of the screen, so the arrow to widen it is ▲ and the one to fold it ▼; at the top it is the other way.)
                    .icon(Icon::new(Material(if expanded != crate::shell::narrow_layout::bars_at_bottom(self, window) { "keyboard_arrow_up" } else { "keyboard_arrow_down" })).size(px(16.)))
                    .tooltip(crate::shell::i18n::text(if expanded { "fix.formula-bar.collapse" } else { "fix.formula-bar.expand" }))
                    .px_0()
                    .w(px(ibis_office_base::touch_mode::control_size(24.)))
                    .h(px(ibis_office_base::touch_mode::control_height(22.)))
                    .flex_shrink_0()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_formula_bar_expanded(cx);
                        this.focus_handle.focus(window, cx);
                    }));
                // (The scenarios read which way the arrow points by the name the button is probed under.)
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let expand = crate::shell::scenario::button_probe::observe(expand, (if expanded != crate::shell::narrow_layout::bars_at_bottom(self, window) { "formula-bar-expand-up" } else { "formula-bar-expand-down" }).into());
                expand
            })
;
        // (Under the toolbar at the window's bottom, K0089, the bar grows upward and has no splitter below it.)
        let splitter = expanded && !crate::shell::narrow_layout::bars_at_bottom(self, window);
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let bar=bar.child(crate::shell::scenario::button_probe::probe_child("formula-bar"));
        div().flex().flex_col().flex_shrink_0().child(bar).when(splitter,|d|d.child(self.formula_bar_splitter(cx)))
    }

    fn request_sheet_tab_reveal(&mut self, id: SlideId, cx: &mut Context<Self>) {
        self.wb_mut().tab_reveal = Some(id);
        cx.notify();
    }

    /// The button went down on a sheet tab: note it. It becomes a drag when the pointer moves (`tab_drag_moved`).
    fn begin_tab_press(&mut self, id: SlideId, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.click_count > 1 || self.wb().jump.renaming.is_some() {
            return;
        }
        let slides: Vec<SlideId> = self.presentation().slides.iter().map(|s| s.id).collect();
        if slides.len() < 2 {
            return;
        }
        let scroll = self.wb().tab_scroll.clone();
        let (view, offset) = (scroll.bounds(), f32::from(scroll.offset().x));
        let tabs: Vec<(SlideId, f32)> = slides.iter().enumerate().filter_map(|(i, id)| scroll.bounds_for_item(i).map(|b| (*id, f32::from(b.size.width)))).collect();
        let Some(tab) = slides.iter().position(|s| *s == id).and_then(|i| scroll.bounds_for_item(i)) else { return };
        if tabs.len() != slides.len() {
            return;
        }
        let locked = self.workbook_structure_locked();
        let press = (f32::from(event.position.x), f32::from(event.position.y));
        let drag = sheet_tab_drag::TabDrag::press(id, press, &tabs, f32::from(tab.left()) + offset, (f32::from(view.left()), f32::from(view.right())), locked);
        self.wb_mut().tab_drag = Some(drag);
        self.focus_handle.focus(window, cx);
    }

    /// A finger has been held on the sheet tabs for 500 ms (K0079; the window's long press, `LongPressEvent`): on a tab it lifts the tab (the drop shadow: the
    /// drag is `active`), and 500 ms more without moving opens the tab's menu; moved before that, it carries the tab along the strip. This is the tabs'
    /// exception to K0073's rule (a long press is a right click at 500 ms): returns whether a tab took it, so that the window does not make it a right click.
    pub(crate) fn finger_holds_tab(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_workbook() || self.wb().jump.renaming.is_some() {
            return false;
        }
        let scroll = self.wb().tab_scroll.clone();
        let (view, offset) = (scroll.bounds(), f32::from(scroll.offset().x));
        if !view.contains(&position) {
            return false;
        }
        let slides: Vec<SlideId> = self.presentation().slides.iter().map(|s| s.id).collect();
        let Some((index, id)) = slides.iter().copied().enumerate().find(|(i, _)| {
            scroll.bounds_for_item(*i).is_some_and(|b| {
                let (left, right) = (f32::from(b.left()) + offset, f32::from(b.right()) + offset);
                (left..right).contains(&f32::from(position.x)) && position.y >= b.top() && position.y <= b.bottom()
            })
        }) else {
            return false;
        };
        let tabs: Vec<(SlideId, f32)> = slides.iter().enumerate().filter_map(|(i, id)| scroll.bounds_for_item(i).map(|b| (*id, f32::from(b.size.width)))).collect();
        if tabs.len() != slides.len() {
            return false;
        }
        let Some(tab) = scroll.bounds_for_item(index) else { return false };
        let locked = self.workbook_structure_locked();
        let press = (f32::from(position.x), f32::from(position.y));
        let mut drag = sheet_tab_drag::TabDrag::press(id, press, &tabs, f32::from(tab.left()) + offset, (f32::from(view.left()), f32::from(view.right())), locked);
        drag.active = true;
        drag.finger = true;
        // 500 ms more (the finger holds 1000 ms in all): if the tab has not been moved the menu comes.
        drag.hold = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(FINGER_MENU_AFTER_LIFT).await;
            this.update_in(cx, |this, window, cx| this.finger_tab_menu(id, position, window, cx)).ok();
        }));
        self.wb_mut().tab_drag = Some(drag);
        self.focus_handle.focus(window, cx);
        cx.notify();
        true
    }

    /// 1000 ms and the finger has not moved the lifted tab: its menu, as a right click on it opens it.
    fn finger_tab_menu(&mut self, id: SlideId, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let holding = self.wb().tab_drag.as_ref().is_some_and(|d| d.finger && !d.carrying && d.id == id);
        if !holding {
            return;
        }
        self.wb_mut().tab_drag = None;
        let event = MouseDownEvent { button: MouseButton::Right, position, modifiers: Modifiers::default(), click_count: 1, first_mouse: false };
        self.on_tab_right_down(id, &event, window, cx);
        cx.notify();
    }

    /// The finger that holds a tab moved to `position`: within the touch slop nothing changes; beyond it the tab is carried (a locked workbook refuses, as the mouse's
    /// drag does).
    pub(crate) fn finger_tab_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((press, carrying, locked)) = self.wb().tab_drag.as_ref().filter(|d| d.finger).map(|d| (d.press, d.carrying, d.locked)) else { return };
        if !carrying {
            let (dx, dy) = (f32::from(position.x) - press.0, f32::from(position.y) - press.1);
            if (dx * dx + dy * dy).sqrt() <= FINGER_SLOP {
                return;
            }
            if locked {
                self.wb_mut().tab_drag = None;
                self.workbook_protection_refuses(cx);
                cx.notify();
                return;
            }
            if let Some(drag) = self.wb_mut().tab_drag.as_mut() {
                drag.carrying = true;
                drag.hold = None;
            }
        }
        // The tab keeps its height (the mouse's drag does the same): only the finger's x counts.
        self.tab_drag_moved(&MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default() }, cx);
    }

    /// The finger that held a tab lifted: the tab is dropped where it is (one step), or, lifted and not moved, it is just chosen as a tap chooses it.
    pub(crate) fn finger_tab_lifted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.wb().tab_drag.as_ref().is_some_and(|d| d.finger) {
            self.tab_drag_released(window, cx);
        }
    }

    /// The hold was taken back (a second finger, K0065): the tab is put down where it was.
    pub(crate) fn finger_tab_cancelled(&mut self, cx: &mut Context<Self>) {
        if self.wb().tab_drag.as_ref().is_some_and(|d| d.finger) {
            self.wb_mut().tab_drag = None;
            cx.notify();
        }
    }

    /// The pointer moved while the button is down on a tab. Whether the drag took the event.
    fn tab_drag_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.is_workbook() || self.wb().tab_drag.is_none() {
            return false;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            // The button went up where this window did not see it.
            self.wb_mut().tab_drag = None;
            cx.notify();
            return false;
        }
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let scroll = self.wb().tab_scroll.clone();
        let drag = self.wb_mut().tab_drag.as_mut().expect("a tab drag");
        if !drag.active {
            let (dx, dy) = (x - drag.press.0, y - drag.press.1);
            if (dx * dx + dy * dy).sqrt() < sheet_tab_drag::START_DISTANCE {
                return false;
            }
            if drag.locked {
                self.wb_mut().tab_drag = None;
                self.workbook_protection_refuses(cx);
                return false;
            }
            drag.active = true;
        }
        // Near an end of the strip the strip scrolls, so tabs beyond can be reached.
        let (offset, max) = (f32::from(scroll.offset().x), f32::from(scroll.max_offset().x));
        let offset = if let Some(moved) = sheet_tab_drag::edge_scroll(x, drag.view, offset, max.max(0.)) {
            scroll.set_offset(point(px(moved), scroll.offset().y));
            moved
        } else {
            offset
        };
        drag.moved(x, offset);
        cx.notify();
        true
    }

    /// The button went up: the tabs stay in the order they were shown in (one step to undo). Whether the drag took the event.
    fn tab_drag_released(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_workbook() {
            return false;
        }
        let Some(drag) = self.wb_mut().tab_drag.take() else { return false };
        if !drag.active {
            return false;
        }
        cx.notify();
        let Some(wb) = self.presentation().workbook.clone() else { return true };
        let position = |id: SlideId| wb.sheets.iter().position(|s| s.slide == Some(id));
        let Some(from) = position(drag.id) else { return true };
        // `MoveSheet` takes the place among all the sheets, the hidden ones too, once the sheet is taken out.
        let after_removal = |p: usize| if from < p { p - 1 } else { p };
        let (previous, next) = drag.neighbours();
        let to = match (previous.and_then(position), next.and_then(position)) {
            (Some(p), _) => Some(after_removal(p) + 1),
            (None, Some(n)) => Some(after_removal(n)),
            (None, None) => None,
        };
        if self.current_slide != drag.id {
            self.select_slide(drag.id, window, cx);
        }
        if let Some(to) = to.filter(|_| drag.changed()) {
            self.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::MoveSheet { sheet: drag.id, to })], cx);
        }
        self.request_sheet_tab_reveal(drag.id, cx);
        true
    }

    /// The tab the strip should bring into view now: one asked for, or the current sheet's when the sheet or its name changed since its tab
    /// was last shown (#440: one place for every way the current sheet changes).
    fn sheet_tab_to_reveal(&self) -> Option<SlideId> {
        let wb = self.wb();
        wb.tab_reveal.or_else(|| {
            let id = self.current_slide;
            let name = self.presentation().slide(id)?.name.as_deref().unwrap_or("");
            (wb.tab_shown.as_ref().map(|(shown, n)| (*shown, n.as_str())) != Some((id, name))).then_some(id)
        })
    }

    fn reveal_sheet_tab_after_layout(&mut self, id: SlideId, cx: &mut Context<Self>) {
        if self.sheet_tab_to_reveal() != Some(id) { return; }
        self.wb_mut().tab_reveal = None;
        let Some(index) = self.presentation().slide_index(id) else { return; };
        let scroll = &self.wb().tab_scroll;
        let Some(tab) = scroll.bounds_for_item(index) else { return; };
        if id == self.current_slide {
            let name = self.presentation().slides[index].name.clone().unwrap_or_default();
            self.wb_mut().tab_shown = Some((id, name));
        }
        let scroll = &self.wb().tab_scroll;
        let view = scroll.bounds();
        let offset = scroll.offset();
        let x = reveal_offset(f32::from(view.left()), f32::from(view.size.width), f32::from(tab.left()), f32::from(tab.size.width), f32::from(offset.x), f32::from(scroll.max_offset().x));
        if px(x) != offset.x {
            scroll.set_offset(point(px(x), offset.y));
            cx.notify();
        }
    }

    /// The tabs of the worksheets along the bottom, as in Excel.
    pub(crate) fn render_sheet_tabs(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let green = rgb(SELECTION_COLOR);
        let (background, border, muted, hover) = (theme.background, theme.border, theme.muted_foreground, theme.muted);
        let pressed = theme.tokens.button_active;
        let drag = self.wb().tab_drag.as_ref().filter(|d| d.active);
        let positions = drag.map(|d| d.positions()).unwrap_or_default();
        let make_tab = |index: usize, slide: &ibis_doc_model::Slide, overlay: bool| {
            let id = slide.id;
            let current = id == self.current_slide;
            // A sheet selected with the others: white as the present one, without its green.
            let grouped = !current && self.in_sheet_group(id);
            let name = slide.name.clone().unwrap_or_else(|| format!("Sheet{}", index + 1));
            // The sheet's tab colour: a bar of it under the sheet name both
            // when active and when inactive.
            let tab_color = sheet_of(slide).and_then(|(_, sheet)| sheet.tab_color);
            let tab_fill = tab_color.map(|c| rgb(c.0));
            let tab = div()
                .id(if overlay { ("sheet-tab-drag", id.0) } else { ("sheet-tab", id.0) })
                .relative()
                .flex()
                .flex_shrink_0()
                .items_center()
                .h_full()
                .px_4()
                .border_r_1()
                .border_color(border)
                .map(|d| {
                    if grouped && !overlay {
                        let d = d.bg(background).text_color(theme.foreground);
                        match tab_fill {
                            Some(fill) => d.child(div().absolute().left_0().right_0().bottom_0().h(px(4.)).bg(fill)),
                            None => d,
                        }
                    } else if current || overlay {
                        let bar = tab_fill.unwrap_or(green);
                        let d = d.bg(background).text_color(if current { green.into() } else { muted });
                        let d = if current { d.font_weight(FontWeight::SEMIBOLD) } else { d };
                        d.child(div().absolute().left_0().right_0().bottom_0().h(px(if tab_fill.is_some() { 4. } else if current { 2. } else { 0. })).bg(bar))
                    } else if let Some(fill) = tab_fill {
                        d.text_color(muted).hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed)).child(
                            div().absolute().left_0().right_0().bottom_0().h(px(4.)).bg(fill),
                        )
                    } else {
                        d.text_color(muted).hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed))
                    }
                });
            if overlay {
                // The tab that is dragged: lifted, with a drop shadow.
                return tab.shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.35), offset: point(px(0.), px(2.)), blur_radius: px(10.), spread_radius: px(0.), inset: false }]).child(SharedString::from(name));
            }
            tab
                .cursor_pointer()
                // A tab dragged along the strip moves there (as in Excel): the press only notes where it was;
                // the drag begins when the pointer has moved (see `sheet_tab_drag.rs`).
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| this.begin_tab_press(id, e, window, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| this.on_tab_right_down(id, e, window, cx)))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    let clicks = event.click_count();
                    let previous = this.wb_mut().tab_last_click.replace((id, clicks));
                    // OS click counts follow the pointer, even when scrolling puts
                    // a different tab there. Renaming requires consecutive clicks
                    // on the same sheet within that OS click sequence.
                    if clicks >= 2 && previous == Some((id, clicks - 1)) {
                        return this.begin_sheet_rename(id, window, cx);
                    }
                    // Ctrl (⌘ on a Mac) and Shift select several sheets together (`sheet_group.rs`).
                    let modifiers = event.modifiers();
                    this.sheet_tab_click(id, modifiers.control || modifiers.platform, modifiers.shift, window, cx);
                    this.request_sheet_tab_reveal(id, cx);
                    this.focus_handle.focus(window, cx);
                }))
                .map(|d| match self.wb().jump.renaming == Some(id) {
                    true => d.child(div().w(px(140.)).child(Input::new(&self.wb().jump.tab_rename).small())),
                    false => d.child(SharedString::from(name)),
                })
        };
        // While a tab is dragged the others are in the order of the drop, with the room of the dragged tab left
        // open; the ones that changed places slide from where they were.
        let slides = &self.presentation().slides;
        let shown: Vec<(usize, &ibis_doc_model::Slide)> = match drag {
            Some(d) => d.order.iter().filter_map(|id| slides.iter().enumerate().find(|(_, s)| s.id == *id)).collect(),
            None => slides.iter().enumerate().collect(),
        };
        let tabs = shown.into_iter().map(|(index, slide)| {
            let id = slide.id;
            let Some(d) = drag else { return make_tab(index, slide, false).into_any_element() };
            if id == d.id {
                return div().id(("sheet-tab-gap", id.0)).flex_shrink_0().h_full().w(px(d.width(id))).into_any_element();
            }
            let tab = make_tab(index, slide, false);
            match (d.starts.get(&id), positions.get(&id)) {
                (Some(&from), Some(&to)) if (from - to).abs() > 0.5 => tab
                    .with_animation(
                        SharedString::from(format!("sheet-tab-slide-{}-{}", d.generation, id.0)),
                        Animation::new(std::time::Duration::from_millis(ibis_office_shell::chrome::tab_strip_drag::TAB_SLIDE_ANIMATION_MS)).with_easing(|t| 1. - (1. - t).powi(3)),
                        move |tab, t| tab.left(px((from - to) * (1. - t))),
                    )
                    .into_any_element(),
                _ => tab.into_any_element(),
            }
        });
        // With fingers (K0113) the buttons and the bar are a finger's size (the width and the height the mouse has, at least `min_target`).
        let tab_button = ibis_office_base::touch_mode::control_size(TAB_BUTTON_WIDTH);
        let bar_height = ibis_office_base::touch_mode::bar_height(30.);
        // At the left, as Excel: ◀ ▶ scroll the tabs, ≡ lists the sheets.
        let scroll = self.wb().tab_scroll.clone();
        let button = |id: &'static str, icon: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(tab_button))
                .h_full()
                .cursor_pointer()
                .text_color(muted)
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .child(Icon::new(Material(icon)).size(px(18.)))
        };
        let step = {
            let scroll = scroll.clone();
            move |direction: f32, cx: &mut Context<Self>| {
                let (offset, max) = (scroll.offset(), scroll.max_offset().x);
                let x = (f32::from(offset.x) - direction * 120.0).clamp(-f32::from(max), 0.0);
                scroll.set_offset(point(px(x), offset.y));
                cx.notify();
            }
        };
        let (left_step, right_step) = (step.clone(), step);
        let left = button("sheet-tabs-left", "arrow_left").on_click(cx.listener(move |_, _, _, cx| left_step(-1.0, cx)));
        let right = button("sheet-tabs-right", "arrow_right").on_click(cx.listener(move |_, _, _, cx| right_step(1.0, cx)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let (left, right) = (crate::shell::scenario::button_probe::observe_control(left, "sheet-tabs-left".into()), crate::shell::scenario::button_probe::observe_control(right, "sheet-tabs-right".into()));
        let make_add = |id: &'static str| {
            let add = button(id, "add").on_click(cx.listener(|this, _, window, cx| {
                this.insert_sheet(window, cx);
                // The new tab shows.
                this.request_sheet_tab_reveal(this.current_slide, cx);
                this.focus_handle.focus(window, cx);
            }));
            // The scenario tests (K0085) read where the + is drawn, frame by frame.
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            let add = crate::shell::scenario::button_probe::observe_control(add, id.into());
            add
        };
        let editor = cx.entity().downgrade();
        let trigger = Button::new("sheet-list")
            .ghost()
            .small()
            .icon(Icon::new(Material("menu")).size(px(18.)))
            .w(px(tab_button))
            .h_full()
            .flex_shrink_0();
        let list = crate::shell::chrome::Dropdown::with_button(
            "sheet-list",
            trigger,
            sheet_list_menu_entries(self),
            true,
            0,
            &editor,
        ).into_any_element();

        // Determine whether the + button is placed inline (right of the last sheet tab)
        // or fixed on the right edge of the scroll view.
        let slide_count = self.presentation().slides.len();
        let last_tab_bounds = if slide_count > 0 {
            scroll.bounds_for_item(slide_count - 1)
        } else {
            None
        };
        let scroll_bounds = scroll.bounds();

        // The + is inline when the tabs and the + together fit the strip as it is *with the + inline*, and fixed otherwise. The strip's bounds are the
        // last frame's, and the + being fixed takes `FIXED_PLUS_WIDTH` from them: so the width the strip has with the + inline is got back by adding that
        // when the last frame drew it fixed. The decision then depends on the tabs and the window only, not on its own last answer: it cannot swing from
        // one frame to the next (K0085: at an iPhone's width with the right pane open the strip is left with no width). Before there is a layout, the
        // last answer stands (or, with none, the count of tabs).
        let fixed_plus_width = tab_button + 1.0;
        // The bar's room (the workspace's width) at which the 2 arrows, the list, the + and a strip of 40 pt do not fit.
        let narrow_bar = self.workspace_bounds.is_some_and(|b| f32::from(b.size.width) < 4.0 * tab_button + 2.0 + 40.0);
        let was_fixed = self.wb().tab_plus_fixed.get();
        let is_plus_fixed = if let (Some(last_tab), Some(was_fixed)) = (last_tab_bounds, was_fixed) {
            // Right edge of the last tab from the content origin.
            let tabs_right = last_tab.right() - scroll_bounds.left() - scroll.offset().x;
            let inline_width = scroll_bounds.size.width + if was_fixed { px(fixed_plus_width) } else { px(0.) };
            (tabs_right + px(tab_button)) > inline_width
        } else {
            was_fixed.unwrap_or(slide_count > 14)
        };
        self.wb().tab_plus_fixed.set(Some(is_plus_fixed));

        let mut tab_elements: Vec<AnyElement> = tabs.map(|t| t.into_any_element()).collect();
        if !is_plus_fixed {
            tab_elements.push(make_add("sheet-add").into_any_element());
        }

        // Soft shadows at the ends the tabs scroll towards.
        let (offset, max) = (f32::from(scroll.offset().x), f32::from(scroll.max_offset().x));
        let (more_left, more_right) = (offset < -0.5, offset > -max + 0.5 && max > 0.5);
        let shadow = |from_left: bool| {
            let (dark, clear) = (hsla(0.0, 0.0, 0.0, 0.22), hsla(0.0, 0.0, 0.0, 0.0));
            let (a, b) = if from_left { (dark, clear) } else { (clear, dark) };
            div().absolute().top_0().bottom_0().w(px(18.)).map(|d| if from_left { d.left_0() } else { d.right_0() }).bg(linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(b, 1.)))
        };
        let strip = self.wb().tab_strip_bounds.clone();
        h_flex()
            .id("sheet-tabs")
            .relative()
            .h(px(bar_height))
            .flex_shrink_0()
            .child(canvas(|_, _, _| {}, move |bounds, _, _, _| strip.set(Some(bounds))).absolute().size_full())
            .map(|d| {
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let d = d.child(crate::shell::scenario::button_probe::probe_child("sheet-tabs"));
                d
            })
            .text_sm()
            .bg(theme.title_bar)
            .border_t_1()
            .border_color(border)
            // Where the window leaves the tab bar too little room (an iPhone's width with the right pane open: about 100 pt), the arrows are left out so that the
            // strip keeps some width and the + is not pushed under the pane (K0085). The room is the window's, not the strip's: it does not depend on this layout.
            // K0133 item 13: and where the bars are at the bottom (`bars_at_bottom`: a narrow window) the arrows are not shown: the strip scrolls by a finger.
            .when(!narrow_bar && !crate::shell::narrow_layout::bars_at_bottom(self, window), |d| d.child(left).child(right))
            .child(list)
            .child(div().w(px(1.)).h_full().flex_shrink_0().bg(border))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .id("sheet-tab-scroll")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&scroll)
                            .children(tab_elements),
                    )
                    .child({
                        let editor = cx.entity().downgrade();
                        // The mouse events of a tab drag go to the window, not to a tab: the pointer leaves the tabs.
                        canvas(|_, _, _| (), move |_, _, window, _| {
                            let moved = editor.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase != DispatchPhase::Capture { return; }
                                let mut took = false;
                                let _ = moved.update(cx, |this, cx| took = this.tab_drag_moved(event, cx));
                                if took { cx.stop_propagation(); }
                            });
                            // The window's long press (a finger held 500 ms): on a tab it is the tabs' own (K0079), not K0073's right click.
                            let long = editor.clone();
                            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture { return; }
                                let _ = long.update(cx, |this, cx| match event.phase {
                                    TouchPhase::Started => {
                                        if this.finger_holds_tab(event.start_position, window, cx) {
                                            window.prevent_default();
                                        }
                                    }
                                    TouchPhase::Moved => this.finger_tab_moved(event.position, cx),
                                    TouchPhase::Ended => this.finger_tab_lifted(window, cx),
                                    TouchPhase::Cancelled => this.finger_tab_cancelled(cx),
                                });
                            });
                            let released = editor.clone();
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture || event.button != MouseButton::Left { return; }
                                let mut took = false;
                                let _ = released.update(cx, |this, cx| took = this.tab_drag_released(window, cx));
                                if took { cx.stop_propagation(); }
                            });
                        }).absolute().inset_0()
                    })
                    .when_some(drag, |d, drag| {
                        // The dragged tab: the picture of the tab itself under the pointer, only sideways.
                        match slides.iter().enumerate().find(|(_, s)| s.id == drag.id) {
                            Some((index, slide)) => d.child(
                                deferred(
                                    anchored()
                                        .position(point(px(drag.dragged_left()), scroll.bounds().top()))
                                        .child(h_flex().h(px(bar_height)).child(make_tab(index, slide, true))),
                                )
                                .with_priority(3),
                            ),
                            None => d,
                        }
                    })
                    .when_some(self.sheet_tab_to_reveal(), |d, id| {
                        let editor = cx.entity().downgrade();
                        d.child(canvas(|_, _, _| (), move |_, _, _, cx| {
                            let editor = editor.clone();
                            // Run after the scroll container has recorded the newly selected
                            // tab's layout, including its selected font weight and new tabs.
                            cx.defer(move |cx| { let _ = editor.update(cx, |this, cx| this.reveal_sheet_tab_after_layout(id, cx)); });
                        }).absolute().inset_0())
                    })
                    .when(more_left, |d| d.child(shadow(true)))
                    .when(more_right, |d| d.child(shadow(false))),
            )
            .when(is_plus_fixed, |d| {
                d.child(div().w(px(1.)).h_full().flex_shrink_0().bg(border))
                    .child(make_add("sheet-add"))
            })
    }

    /// The row and column headers, laid over the top and left edges of the
    /// workspace. They follow the sheet as it scrolls sideways (the columns)
    /// or up and down (the rows), and highlight the selected cell's.
    pub(crate) fn render_sheet_headers(&self, content: WorkspaceContent, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (shape, sheet) = self.current_sheet()?;
        let show_headings = sheet.headings;
        let scale = content.scale;
        // 限られたグリッド表示 (#273): the headers stop where the grid does.
        let (col_cap, row_cap) = if crate::shell::settings_dialog::limited_grid() {
            let (c, r) = super::limited_grid::size(self.presentation(), self.current_slide, sheet, crate::shell::settings_dialog::grid_default());
            (c as usize, r as usize)
        } else {
            (16_384, 1_048_576)
        };
        let (xs, ys, hidden_columns, hidden_rows) = cached_sheet_headers(
            sheet,
            scale,
            f32::from(content.slide_origin.x),
            f32::from(content.slide_origin.y),
            shape.frame.x,
            shape.frame.y,
            f32::from(content.size.width),
            f32::from(content.size.height),
            (col_cap, row_cap),
        );
        let range = self.selected_range().filter(|_| self.selection.is_none() || self.sheet_range_pick_active());
        // The headers of every range selected are lit (#430).
        let lit = |axis| if range.is_some() { self.selected_lines(axis) } else { Vec::new() };
        let (lit_columns, lit_rows) = (lit(Axis::Columns), lit(Axis::Rows));
        let all_selected = range.is_some_and(|r| {
            r.first_column == 0
                && r.first_row == 0
                && r.last_column + 1 >= self.sheet_extent(sheet).0
                && r.last_row + 1 >= self.sheet_extent(sheet).1
        });
        let scroll = self.workspace_scroll.clone();
        let font = font(cx.theme().font_family.clone());
        let (head_w, head_h) = (px(row_header_width(sheet)), px(crate::shell::sheet_metrics::column_header_height(sheet)));
        // Frozen columns and rows stay put; the others scroll past them.
        let (frozen_columns, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let split = self.frozen_split(content).unwrap_or((None, None));
        // Split panes (表示 > 分割) scroll on their own, all the lines in each.
        let (pane_shift, main_lead, all_lines) = (self.pane_shift(), self.main_pane_lead(), self.split_panes().is_some());
        let frozen_left = self.frozen_columns_left(content);
        let (split_x, split_y) = (split.0.map_or(px(if sheet.right_to_left { self.workspace_bounds.map_or(f32::from(content.size.width), |b| f32::from(b.size.width)) - crate::shell::sheet_metrics::row_header_room(sheet).1 } else { crate::shell::sheet_metrics::row_header_room(sheet).0 }), px), split.1.map_or(head_h, px));
        // The outline of grouped rows and columns (GitHub issue #291): its strips lie at the left of the row headers and above the column headers.
        let (outline_w, outline_h) = (crate::shell::sheet_metrics::outline_width(sheet), crate::shell::sheet_metrics::outline_height(sheet));
        let (gw, gh) = (px(outline_w), px(outline_h));
        let outline_sheet = (outline_w > 0.0 || outline_h > 0.0).then(|| sheet.clone());
        let geometry = self.wb().header_geometry.clone();
        if !show_headings {
            *geometry.borrow_mut() = Default::default();
        }
        let paint_geometry = geometry.clone();
        let drag = self.wb().header_drag;
        let (primary, bg_color) = (cx.theme().primary, cx.theme().background);
        let extra_shape_frames: Vec<AnyElement> = self
            .selected_shapes()
            .into_iter()
            .filter(|s| Some(s.id) != self.selection)
            .map(|s| {
                let id = s.id;
                let frame = self.display_frame(s);
                let base_x = f32::from(content.slide_origin.x + scroll.offset().x) + frame.x as f32 * scale;
                let base_y = f32::from(content.slide_origin.y + scroll.offset().y) + frame.y as f32 * scale;
                let w = frame.width as f32 * scale;
                let h = frame.height as f32 * scale;
                let outline = div()
                    .absolute()
                    .left(px(base_x))
                    .top(px(base_y))
                    .w(px(w))
                    .h(px(h))
                    .border_1()
                    .border_color(primary);
                let handles = ibis_doc_model::ResizeHandle::ALL.map(|handle| {
                    let (ax, ay) = handle.anchor();
                    let hx = base_x + w * ax as f32 / 2.0 - 3.0;
                    let hy = base_y + h * ay as f32 / 2.0 - 3.0;
                    div()
                        .id(("multi-resize-handle", (id.0 << 4) | handle as u64))
                        .absolute()
                        .left(px(hx))
                        .top(px(hy))
                        .size(px(6.0))
                        .border_1()
                        .border_color(primary)
                        .bg(bg_color)
                });
                div().absolute().top_0().left_0().size_full().child(outline).children(handles).into_any_element()
            })
            .collect();

        // (The ends of the grid, for the + buttons and limited-grid header bands: the painter takes the offsets.)
        let is_limited = crate::shell::settings_dialog::limited_grid();
        let sheet_ground: Hsla = BaseEditor::slide_backdrop_rgb(self.slide(), &self.resources)
            .map(|c| rgb(c.0).into())
            .unwrap_or_else(white);
        let (grid_end_x, grid_end_y) = (xs.last().copied().unwrap_or(0.0), ys.last().copied().unwrap_or(0.0));
        let direction = ibis_office_base::text_direction::Direction::from_right_to_left(sheet.right_to_left);
        let (sheet_left, sheet_width) = (xs.first().copied().unwrap_or(0.0), super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0);
        let mirror = move |v: f32| sheet_left + direction.x(v - sheet_left, sheet_width);
        let mirror_end_x = mirror(grid_end_x);
        let mirror_start_x = mirror(sheet_left);
        let painter = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let offset = scroll.offset();
            let o = bounds.origin;
            let geometry = paint_geometry.clone();
            let head_x = px(direction.span_left(0.0, f32::from(head_w), f32::from(bounds.size.width)));
            let cells_left = if direction.is_right_to_left() { o.x } else { o.x + head_w };
            *geometry.borrow_mut() = super::headers::HeaderGeometry {
                scale, origin: (f32::from(o.x), f32::from(o.y)), row_header_width: f32::from(head_w), outline: (outline_w, outline_h),
                flipped: direction.is_right_to_left(), row_numbers: if direction.is_right_to_left() { (f32::from(o.x + head_x), f32::from(o.x + head_x + head_w - gw)) } else { (f32::from(o.x + head_x + gw), f32::from(o.x + head_x + head_w)) }, cells_left: f32::from(cells_left),
                ..Default::default()
            };
            // The column headers start below the outline's strip, the row headers right of it.
            // The row headers are at the left, and at the right of a sheet that runs right to left; the cells are between the room of each side.
            let (room_left, room_right) = if direction.is_right_to_left() { (px(0.), head_w) } else { (head_w, px(0.)) };
            let head_x = o.x + px(direction.span_left(0.0, f32::from(head_w), f32::from(bounds.size.width)));
            // (The outline's strip of the rows is outside the row numbers: at the left, and at the right of a sheet that runs right to left.)
            let (col_top, col_h, row_left, row_w) = (o.y + gh, head_h - gh, if direction.is_right_to_left() { head_x } else { head_x + gw }, head_w - gw);
            let (background, line, text, selected, green) =
                (rgb(HEADER_BACKGROUND), rgb(HEADER_LINE), rgb(HEADER_TEXT), rgb(HEADER_SELECTED), rgb(SELECTION_COLOR));
            let ts_gen = (std::sync::Arc::as_ptr(window.text_system()) as usize as u64)
                ^ crate::render::shape_view::fonts_generation().wrapping_mul(0xA24B_AED4_963E_E407);
            let label = |window: &mut Window, cx: &mut App, s: String, color: Rgba, x: Pixels, y: Pixels, w: Pixels, h: Pixels| {
                if w < px(1.) || h < px(1.) {
                    return;
                }
                let run = TextRun {
                    len: s.len(),
                    font: font.clone(),
                    color: color.into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    ts_gen.hash(&mut hasher);
                    s.hash(&mut hasher);
                    font.hash(&mut hasher);
                    let key = hasher.finish();
                    if let Some(cached) = HEADER_SHAPES.with(|c| {
                        c.borrow()
                            .get(&key)
                            .filter(|l| l.text.as_ref() == s)
                            .cloned()
                    }) {
                        cached.restyled(std::slice::from_ref(&run))
                    } else {
                        let line = window.text_system().shape_line(s.into(), px(HEADER_FONT_SIZE), std::slice::from_ref(&run), None);
                        let rc = std::rc::Rc::new(line);
                        HEADER_SHAPES.with(|c| {
                            let mut map = c.borrow_mut();
                            if map.len() >= 4096 {
                                map.clear();
                            }
                            map.insert(key, rc.clone());
                        });
                        rc.restyled(std::slice::from_ref(&run))
                    }
                };
                // A label that fits is centred; one that does not starts at
                // the header's left and is cut off at its edges.
                let fits = shaped.width <= w - px(2.);
                let origin = point(if fits { x + (w - shaped.width) / 2.0 } else { x + px(1.) }, y);
                let cell = Bounds::new(point(x, y), size(w, h));
                window.with_content_mask(Some(ContentMask { bounds: cell }), |window| {
                    shaped.paint(origin, h, TextAlign::Left, None, window, cx).ok();
                });
            };

            #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
            crate::shell::scenario::ui_text_probe::record_column_headings(Bounds::from_corners(point(o.x + room_left, col_top), point(o.x + bounds.size.width - room_right, col_top + col_h)));
            // Column headers: the frozen ones unscrolled, then the others
            // scrolled and clipped to the right of them.
            // K0172: when limited grid is on, header bands and divider lines stop at the grid's last column/row;
            // outside the grid is painted with the sheet's ground colour (D1=A).
            let limited_spans = is_limited.then(|| {
                super::limited_grid::band_spans(super::limited_grid::BandSpansInput {
                    win_size: (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                    head_size: (f32::from(head_w), f32::from(head_h)),
                    grid_end: (grid_end_x, grid_end_y),
                    scroll_shift: (f32::from(offset.x + main_lead.x), f32::from(offset.y + main_lead.y)),
                    pane_shift: (f32::from(pane_shift.x), f32::from(pane_shift.y)),
                    frozen_left_rtl: f32::from(frozen_left),
                    split: (f32::from(split_x), f32::from(split_y)),
                    frozen_counts: (frozen_columns, frozen_rows),
                    grid_caps: (col_cap, row_cap),
                    right_to_left: direction.is_right_to_left(),
                    mirror_span_x: (mirror_end_x, mirror_start_x),
                })
            });
            let (col_band_x0, col_band_x1) = limited_spans.map_or((0.0, f32::from(bounds.size.width)), |s| s.col);
            let (row_band_y0, row_band_y1) = limited_spans.map_or((0.0, f32::from(bounds.size.height)), |s| s.row);
            if limited_spans.is_some() {
                window.paint_quad(fill(Bounds::new(o, size(bounds.size.width, head_h)), sheet_ground));
                window.paint_quad(fill(Bounds::new(point(head_x, o.y + head_h), size(head_w, (bounds.size.height - head_h).max(px(0.)))), sheet_ground));
            }
            window.paint_quad(fill(Bounds::new(point(o.x + px(col_band_x0), o.y), size(px((col_band_x1 - col_band_x0).max(0.0)), head_h)), background));
            let columns = |window: &mut Window, cx: &mut App, strip: Bounds<Pixels>, shift: Pixels, frozen: bool| {
                window.with_content_mask(Some(ContentMask { bounds: strip }), |window| {
                    let mut hidden_marks: Vec<Bounds<Pixels>> = Vec::new();
                    for (column, pair) in xs.windows(2).enumerate() {
                        if !all_lines && (column < frozen_columns as usize) != frozen {
                            continue;
                        }
                        // A right to left sheet's columns are turned over in the sheet's width, A at the right end (the same as the cells: `sheet_view::canvas_size`).
                        let (from, to) = if direction.is_right_to_left() { (mirror(pair[1]), mirror(pair[0])) } else { (pair[0], pair[1]) };
                        let (left, right) = (o.x + shift + px(from), o.x + shift + px(to));
                        if hidden_columns.get(column) == Some(&true) && (column == 0 || hidden_columns.get(column - 1) != Some(&true)) {
                            hidden_marks.push(Bounds::new(point(left - px(1.), col_top), size(px(2.), col_h)));
                        }
                        if right >= strip.left() && left <= strip.right() {
                            geometry.borrow_mut().columns.push((column as u32, f32::from(left), f32::from(right)));
                        }
                        if right <= strip.left() || right - left < px(0.5) {
                            continue;
                        }
                        if left >= strip.right() {
                            if direction.is_right_to_left() { continue } else { break }
                        }
                        let is_selected = in_spans(&lit_columns, column as u32);
                        let cell = Bounds::new(point(left, col_top), size(right - left, col_h));
                        if is_selected {
                            window.paint_quad(fill(cell, selected));
                            window.paint_quad(fill(Bounds::new(point(left, o.y + head_h - px(2.)), size(right - left, px(2.))), green));
                        }
                        window.paint_quad(fill(Bounds::new(point(right - px(1.), col_top), size(px(1.), col_h)), line));
                        let color = if is_selected { green } else { text };
                        label(window, cx, column_letters(column as u32), color, left, col_top, right - left, col_h);
                    }
                    for mark in hidden_marks {
                        window.paint_quad(fill(mark, green));
                    }
                });
            };
            if direction.is_right_to_left() {
                // The frozen columns are at the right, beside the row headers: their page is put where its right end is at the cells' right edge; the others scroll left of them.
                let frozen_strip = Bounds::new(point(o.x + split_x, col_top), size((bounds.size.width - room_right - split_x).max(px(0.)), col_h));
                columns(window, cx, frozen_strip, frozen_left, true);
                let strip = Bounds::new(point(o.x + room_left, col_top), size((split_x - room_left).max(px(0.)), col_h));
                columns(window, cx, strip, offset.x + main_lead.x, false);
            } else {
                let frozen_strip = Bounds::new(point(o.x + room_left, col_top), size((split_x - room_left).max(px(0.)), col_h));
                columns(window, cx, frozen_strip, pane_shift.x, true);
                let strip = Bounds::new(point(o.x + split_x, col_top), size((bounds.size.width - split_x - room_right).max(px(0.)), col_h));
                columns(window, cx, strip, offset.x + main_lead.x, false);
            }
            window.paint_quad(fill(Bounds::new(point(o.x + px(col_band_x0), o.y + head_h - px(1.)), size(px((col_band_x1 - col_band_x0).max(0.0)), px(1.))), line));
            if limited_spans.is_some() && direction.is_right_to_left() {
                // Keep the Select All corner's bottom divider in RTL when column headers do not span up to the corner.
                window.paint_quad(fill(Bounds::new(point(head_x, o.y + head_h - px(1.)), size(head_w, px(1.))), line));
            }

            // Row headers, likewise.
            window.paint_quad(fill(Bounds::new(point(head_x, o.y + head_h), size(head_w, (px(row_band_y1) - head_h).max(px(0.)))), background));
            let rows = |window: &mut Window, cx: &mut App, strip: Bounds<Pixels>, shift: Pixels, frozen: bool| {
                window.with_content_mask(Some(ContentMask { bounds: strip }), |window| {
                    let mut hidden_marks: Vec<Bounds<Pixels>> = Vec::new();
                    for (row, pair) in ys.windows(2).enumerate() {
                        if !all_lines && (row < frozen_rows as usize) != frozen {
                            continue;
                        }
                        let (top, bottom) = (o.y + shift + px(pair[0]), o.y + shift + px(pair[1]));
                        if hidden_rows.get(row) == Some(&true) && (row == 0 || hidden_rows.get(row - 1) != Some(&true)) {
                            hidden_marks.push(Bounds::new(point(row_left, top - px(1.)), size(row_w, px(2.))));
                        }
                        if bottom >= strip.top() && top <= strip.bottom() {
                            geometry.borrow_mut().rows.push((row as u32, f32::from(top), f32::from(bottom)));
                        }
                        if bottom <= strip.top() || bottom - top < px(0.5) {
                            continue;
                        }
                        if top >= strip.bottom() {
                            break;
                        }
                        let is_selected = in_spans(&lit_rows, row as u32);
                        let cell = Bounds::new(point(row_left, top), size(row_w, bottom - top));
                        if is_selected {
                            window.paint_quad(fill(cell, selected));
                            window.paint_quad(fill(Bounds::new(point(if direction.is_right_to_left() { head_x } else { head_x + head_w - px(2.) }, top), size(px(2.), bottom - top)), green));
                        }
                        window.paint_quad(fill(Bounds::new(point(row_left, bottom - px(1.)), size(row_w, px(1.))), line));
                        let color = if is_selected { green } else { text };
                        label(window, cx, (row + 1).to_string(), color, row_left, top, row_w, bottom - top);
                    }
                    for mark in hidden_marks {
                        window.paint_quad(fill(mark, green));
                    }
                });
            };
            let frozen_strip = Bounds::new(point(row_left, o.y + head_h), size(row_w, split_y - head_h));
            rows(window, cx, frozen_strip, pane_shift.y, true);
            let strip = Bounds::new(point(row_left, o.y + split_y), size(row_w, bounds.size.height - split_y));
            rows(window, cx, strip, offset.y + main_lead.y, false);
            window.paint_quad(fill(Bounds::new(point(if direction.is_right_to_left() { head_x } else { head_x + head_w - px(1.) }, o.y + px(row_band_y0)), size(px(1.), px((row_band_y1 - row_band_y0).max(0.0)))), line));

            // The corner where they meet (the Select All button: a right-angled triangle in its bottom-right corner).
            window.paint_quad(fill(
                Bounds::new(point(row_left, col_top), size(row_w - px(1.), col_h - px(1.))),
                if all_selected { selected } else { background },
            ));
            let (tx1, ty1) = (if direction.is_right_to_left() { head_x + px(4.) } else { o.x + head_w - px(4.) }, o.y + head_h - px(4.));
            let tri_size = px(10.);
            // (At the bottom left of the corner, in a right to left sheet.)
            let tri_points = if direction.is_right_to_left() {
                [point(tx1 + tri_size, ty1), point(tx1, ty1 - tri_size), point(tx1, ty1)]
            } else {
                [point(tx1 - tri_size, ty1), point(tx1, ty1 - tri_size), point(tx1, ty1)]
            };
            if let Some(tri) = crate::render::shape_view::polygon(
                &tri_points,
                None,
                true,
            ) {
                window.paint_path(tri, if all_selected { green } else { rgb(0xb8b8b8) });
            }

            // The outline of the grouped rows and columns: lines, − / + buttons and the level buttons.
            if let Some(sheet) = &outline_sheet {
                let (rows, columns) = {
                    let g = geometry.borrow();
                    (g.rows.clone(), g.columns.clone())
                };
                // The strips of the outline are white in Excel (not the headers' grey); its buttons are grey on them (measured in Excel 16.0, 100% and 200%).
                window.paint_quad(fill(Bounds::new(o, size(bounds.size.width, gh)), white()));
                let strip_x = o.x + px(direction.span_left(0.0, f32::from(gw), f32::from(bounds.size.width)));
                window.paint_quad(fill(Bounds::new(point(strip_x, o.y + gh), size(gw, (bounds.size.height - gh).max(px(0.)))), white()));
                let flipped = direction.is_right_to_left().then(|| f32::from(bounds.size.width));
                let painted = super::outline_gutter::paint(window, cx, sheet, o, (outline_w, outline_h), (f32::from(head_w), f32::from(head_h)), &rows, &columns, &label, flipped);
                let mut g = geometry.borrow_mut();
                g.outline_buttons = painted.buttons;
                g.outline_line_hits = painted.line_hits;
                g.outline_lines = painted.lines;
            }

            // A line being dragged: where the column or row will end, across the sheet.
            if let Some(d) = drag {
                // (Where the pointer is, kept within the largest size: `BorderDrag`.)
                let at = px(geometry.borrow().along(d.axis, d.line.current));
                let guide = match d.axis {
                    Axis::Columns => Bounds::new(point(at, o.y), size(px(1.), bounds.size.height)),
                    Axis::Rows => Bounds::new(point(o.x, at), size(bounds.size.width, px(1.))),
                };
                window.paint_quad(fill(guide, green));
            }
        };
        // The header's menu, open at the pointer.
        let popup = self.wb().header_popup.as_ref().map(|p| deferred(anchored().position(p.position).snap_to_window_with_margin(ibis_office_shell::menu_bar::popup_margins()).child(p.menu.clone())).with_priority(2));
        // The resize pointer while a line is dragged or the pointer is on one.
        let on_line = |axis: Axis| self.wb().header_drag.is_some_and(|d| d.axis == axis) || self.wb().header_hover == Some(axis);
        let (drag_columns, drag_rows) = (on_line(Axis::Columns), on_line(Axis::Rows));
        let active_drag_cursor = if let Some(m) = self.cell_move() {
            Some(if m.copy { crate::shell::cursor_place::CursorPlace::CellsCopying.cursor() } else { crate::shell::cursor_place::CursorPlace::CellsMoving.cursor() })
        } else if self.sheet_state().is_some_and(|s| s.fill_source.is_some()) {
            Some(if self.sheet_state().is_some_and(|s| s.fill_copy) { crate::shell::cursor_place::CursorPlace::FillCopy.cursor() } else { crate::shell::cursor_place::CursorPlace::FillHandle.cursor() })
        } else if self.ink_pen().is_some() || self.tool != Tool::Select {
            // The pen of the Draw panel and the insert mode are modes: the pointer shows it (the insert mode's is the one of the three
            // screens).
            Some(crate::shell::insert_band::insert_cursor())
        } else {
            None
        };
        // A drag with a cursor of its own: the one the drag keeps (K0142 T32).
        if let Some(cursor) = active_drag_cursor {
            self.drag_cursor.set(cursor);
        }

        // 限られたグリッド表示 (#273): the + after the last column and below the last row, outside the grid (a press adds one; a right press asks how many).
        let plus_buttons: Vec<AnyElement> = if show_headings && crate::shell::settings_dialog::limited_grid() {
            let offset = self.workspace_scroll.offset();
            let lead = self.main_pane_lead();
            let (col_x, row_y) = (offset.x + lead.x + px(grid_end_x), offset.y + lead.y + px(grid_end_y));
            let strip = head_h - gh;
            let side = px(ibis_office_base::touch_mode::control_size(f32::from(strip)));
            // In a sheet that runs right to left the + after the last column is at the left end of the grid, and the row headers are at the right.
            let col_x = if direction.is_right_to_left() { offset.x + lead.x + px(mirror(grid_end_x)) - side } else { col_x };
            let row_header_x = if direction.is_right_to_left() { px(direction.span_left(0.0, f32::from(head_w), f32::from(self.workspace_bounds.map_or(px(0.), |b| b.size.width)))) } else { gw };
            let editor = cx.entity();
            let focus = self.wb().grid_plus_focus.clone();
            let plus = |id: &'static str, tip: &'static str, axis: Axis| super::limited_grid_plus::GridPlus::new(id, tip, axis, editor.clone(), focus[if axis == Axis::Columns { 0 } else { 1 }].clone());
            let mut out = Vec::new();
            if col_x >= px(crate::shell::sheet_metrics::row_header_room(sheet).0) {
                out.push(plus("grid-add-column", "xlsx.grid.plus-column", Axis::Columns).at(col_x, gh, side, strip).into_any_element());
            }
            if row_y >= head_h {
                out.push(plus("grid-add-row", "xlsx.grid.plus-row", Axis::Rows).at(row_header_x, row_y, head_w - gw, side).into_any_element());
            }
            out
        } else {
            Vec::new()
        };

        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(self.link_hover,|d|d.cursor_pointer()).when_some(active_drag_cursor, |d, cursor| d.cursor(cursor))
                .when(show_headings, |d| {
                    d.child(canvas(|_, _, _| {}, move |bounds, _, window, cx| painter(bounds, window, cx)).absolute().size_full())
                        // The headers take the pointer from the sheet under them,
                        // but let the wheel through to scroll it.
                        .child(
                            div()
                                .id("column-headers")
                                .absolute()
                                .top(gh)
                                .left(px(crate::shell::sheet_metrics::row_header_room(sheet).0))
                                .right(px(crate::shell::sheet_metrics::row_header_room(sheet).1))
                                .h(head_h - gh)
                                .block_mouse_except_scroll()
                                .when(drag_columns, |d| d.cursor(crate::shell::border_drag::BorderAxis::Column.cursor()))
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_down(Axis::Columns, e, window, cx)))
                                // The strip hides the workspace under it from the pointer: moves over it too.
                                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                                    this.on_header_move(e, window, cx);
                                    this.on_pointer_move(e, window, cx);
                                }))
                                .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, window, cx| {
                                    this.on_header_up(cx);
                                    this.on_pointer_up(e, window, cx);
                                }))
                                .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_right_down(Axis::Columns, e, window, cx))),
                        )
                        .child(
                            div()
                                .id("row-headers")
                                .absolute()
                                .top(head_h)
                                .when(direction.is_right_to_left(), |d| d.right(gw))
                                .when(!direction.is_right_to_left(), |d| d.left(gw))
                                .bottom_0()
                                .w(head_w - gw)
                                .block_mouse_except_scroll()
                                .when(drag_rows, |d| d.cursor(crate::shell::border_drag::BorderAxis::Row.cursor()))
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_down(Axis::Rows, e, window, cx)))
                                // The strip hides the workspace under it from the pointer: moves over it too.
                                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                                    this.on_header_move(e, window, cx);
                                    this.on_pointer_move(e, window, cx);
                                }))
                                .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, window, cx| {
                                    this.on_header_up(cx);
                                    this.on_pointer_up(e, window, cx);
                                }))
                                .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_right_down(Axis::Rows, e, window, cx))),
                        )
                        // The outline's strips (GitHub issue #291): the buttons there group and ungroup; the rest of the strips takes the pointer from the sheet.
                        .when(outline_w > 0.0 || outline_h > 0.0, |d| {
                            let strip = |id: &'static str| {
                                div()
                                    .id(id)
                                    .absolute()
                                    .block_mouse_except_scroll()
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.on_outline_down(e, cx);
                                    }))
                                    .on_mouse_move(cx.listener(Self::on_pointer_move))
                                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up))
                            };
                            d.child(strip("outline-top").top_0().left_0().w_full().h(gh))
                                .child(strip("outline-left").top(gh).when(direction.is_right_to_left(), |d| d.right_0()).when(!direction.is_right_to_left(), |d| d.left_0()).bottom_0().w(gw))
                        })
                        // The corner (Select All button) selects every cell of the sheet on click.
                        .child(
                            div()
                                .id("header-corner")
                                .absolute()
                                .top(gh)
                                .when(direction.is_right_to_left(), |d| d.right(gw))
                                .when(!direction.is_right_to_left(), |d| d.left(gw))
                                .w(head_w - gw)
                                .h(head_h - gh)
                                .block_mouse_except_scroll()
                                .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_corner_down(e, window, cx)))
                                .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, window, cx| this.on_header_corner_right_down(e, window, cx)))
                                .on_mouse_move(cx.listener(Self::on_pointer_move))
                                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up)),
                        )
                })
                // A drag held outside the window (no element is under the pointer there): the scrolling goes on (#186).
                .child({
                    let editor = cx.entity().downgrade();
                    canvas(|_, _, _| (), move |_, _, window, _| {
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture { return; }
                            let _ = editor.update(cx, |this, cx| this.drag_moved_outside_window(event, window, cx));
                        });
                    }).absolute().size_full()
                })
                // Dragging a header's line or along the headers goes on over the sheet.
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| this.on_header_move(e, window, cx)))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    this.on_header_up(cx);
                    this.on_split_up(e.position, cx);
                    this.finish_cell_move(cx);
                    this.finish_fill(e.modifiers.alt, cx);
                    this.finish_format_paint(cx);
                    if let Some((column, row)) = this.cell_under(e.position) {
                        this.finish_pointing(column, row, cx);
                    }
                }))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    this.on_header_up(cx);
                    this.on_split_up(e.position, cx);
                    this.finish_cell_move(cx);
                    this.finish_fill(e.modifiers.alt, cx);
                }))
                .children(extra_shape_frames)
                .children(plus_buttons)
                .children(self.filter_buttons(cx))
                .children(self.pivot_buttons(cx))
                .children(self.pivot_drill_buttons(cx))
                .children(popup)
                .children(self.wb().list_popup.as_ref().map(|p| deferred(anchored().anchor(p.anchor).position(p.position).snap_to_window_with_margin(ibis_office_shell::menu_bar::popup_margins()).child(p.menu.clone())).with_priority(2)))
                .children(self.render_validation_choices(cx))
                .children(self.render_filter_panel(cx))
                .children(self.render_pivot_popup(cx))
                .children(self.render_formula_references(cx))
                .children(self.render_completion(cx))
                .children(self.render_comment_card(cx))
                .children(self.render_notes(cx))
                .into_any_element(),
        )
    }

    /// The cell being typed into, in the workspace: its text over the cell, laid out as the cell is when not edited
    /// (`sheet_view::edit_layout`), with the caret. It is one element in one place (not part of the sheet, which the
    /// frozen panes draw again clipped): in the pane its cell is in, scrolled as that pane is.
    pub(crate) fn render_cell_editor(&self, content: WorkspaceContent, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page_layout_shown() {
            return None;
        }
        let scale = content.scale;
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let (shape, sheet) = self.current_sheet()?;
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (default_col, default_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let at_x = |i: u32| if (i as usize) < xs.len() { xs[i as usize] } else { xs.last().copied().unwrap_or(0) + (i as usize - (xs.len().max(1) - 1)) as i64 * default_col };
        let at_y = |i: u32| if (i as usize) < ys.len() { ys[i as usize] } else { ys.last().copied().unwrap_or(0) + (i as usize - (ys.len().max(1) - 1)) as i64 * default_row };
        let x = |c: u32| shape.frame.x as f32 * scale + (at_x(c) as f32 * scale).round();
        let y = |r: u32| shape.frame.y as f32 * scale + (at_y(r) as f32 * scale).round();
        // The cell being typed into: its text over the cell, laid out as the cell is when not edited (`sheet_view::edit_layout`), with the caret.
        self.cell_edit().filter(|e| e.slide == self.current_slide && e.note.is_none()).map(|e| {
            let caret_focus=self.focus_handle.clone();
            let (ex0, ex1, ey0, ey1) = if let Some(m) = sheet.merge_at(e.row, e.column) {
                (x(m.first_column), x(m.last_column + 1), y(m.first_row), y(m.last_row + 1))
            } else {
                (x(e.column), x(e.column + 1), y(e.row), y(e.row + 1))
            };
            // A sheet that runs right to left is drawn turned over in its window's width (`sheet_view::canvas_size`): the box is over the cell where it is drawn.
            let (ex0, ex1) = if sheet.right_to_left {
                let direction = ibis_office_base::text_direction::Direction::RightToLeft;
                let (fx, width) = (shape.frame.x as f32 * scale, super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0);
                (fx + direction.x(ex1 - fx, width), fx + direction.x(ex0 - fx, width))
            } else {
                (ex0, ex1)
            };
            let delta = self.cell_pane_delta(content, e.row, e.column);
            let default_style = self.presentation().workbook.as_ref().and_then(|w| w.default_style.as_ref());
            let style = super::sheet_view::cell_or_default_style(sheet, default_style, e.row, e.column);
            let px_per_point = ibis_doc_model::EMU_PER_POINT as f32 * scale;
            e.pixels_per_point.set(px_per_point);
            let cell_size = (style.font_size as f32 / 100.0 * px_per_point).max(6.0);
            // The sheet's own coordinates, which the cell's text is placed in when not edited.
            let origin = (ex0 - shape.frame.x as f32 * scale, ey0 - shape.frame.y as f32 * scale);
            let runs = e.runs.clone().map(std::sync::Arc::new);
            let ts = WindowTextSystem::new(cx.text_system().clone());
            let layout = std::rc::Rc::new(super::sheet_view::edit_layout(&ts, sheet, default_style, &self.resources, e.row, e.column, &e.text, runs, origin, (ex1 - ex0, ey1 - ey0), px_per_point, self.cell_editor_width(ex0, delta.x)));
            *e.layout.borrow_mut() = Some(layout.clone());
            let default_font_name = default_style
                .and_then(|s| s.font.as_deref())
                .or_else(|| sheet.styles.first().and_then(|s| s.font.as_deref()))
                .unwrap_or_else(|| ibis_formats::LocaleDefaults::for_locale(crate::shell::i18n::language().code()).xlsx_font);
            let effective_font = style.font.as_deref().unwrap_or(default_font_name);
            let ghost = self
                .flash_fill_preview()
                .first()
                .filter(|(r, _)| *r == e.row)
                .and_then(|(_, pred)| pred.strip_prefix(&e.text).filter(|s| !s.is_empty()).map(|s| s.to_string()))
                .map(|suffix| (suffix, self.resources.font(&ibis_doc_model::TextStyle { font: Some(effective_font.to_string()), ..Default::default() })));
            let selection = e.selection().map(|r| (super::cell_edit::byte_at(&e.text, r.start), super::cell_edit::byte_at(&e.text, r.end)));
            let caret = e.caret_byte();
            let drawn_fill = super::sheet_view::drawn_fill(sheet, default_style, e.row, e.column);
            let cell_caret = crate::shell::caret::color_over(drawn_fill, ibis_doc_model::Rgb::WHITE);
            let marked_underlines = e.marked_underlines();
            let marked_size_pt = style.font_size as f32 / 100.0;
            // The displayed line the caret is on (where two lines meet, the one it was put on).
            let shown_line = e.displayed_line(&layout);
            let rect = e.rect.clone();
            let painted = layout.clone();
            let (box_w, box_h) = (layout.width, layout.height);
            // Lines more than fit down to the bottom of the sheet view (above the sheet tab bar): the box stops there
            // and scrolls with a scroll bar always shown, following the caret when it moves (issue #17).
            const SCROLLBAR_W: f32 = 10.0;
            let max_box_h = self.max_edit_box_height_px(e.row, e.column, ey0, ey1, px_per_point);
            let visible_h = box_h.min(max_box_h);
            let max_scroll = (box_h - visible_h).max(0.0);
            let overflows = max_scroll > 0.5;
            let mut scroll_y = e.scroll_y.get().clamp(0.0, max_scroll);
            if overflows && e.followed_caret.get() != Some(e.caret) {
                if let Some(l) = layout.lines.get(shown_line) {
                    let (line_top, line_bottom) = (l.baseline - l.ascent - 2.0, l.baseline + l.descent + 2.0);
                    if line_top < scroll_y {
                        scroll_y = line_top.max(0.0);
                    } else if line_bottom > scroll_y + visible_h {
                        scroll_y = (line_bottom - visible_h).clamp(0.0, max_scroll);
                    }
                }
            }
            e.followed_caret.set(Some(e.caret));
            e.scroll_y.set(if overflows { scroll_y } else { 0.0 });
            let scroll_cell = e.scroll_y.clone();
            let paint_scroll = e.scroll_y.clone();
            // The room of the scroll bar is always at the right, whether or not it is shown, so that the lines do not move when
            // the text grows past the bottom and the bar comes.
            let bar_w = SCROLLBAR_W;
            // Where the box is in the workspace: the cell's place in the content, under the scroll of the pane it is in
            // (a frozen row or column does not scroll on its axis), held in at the headers (and the frozen panes it scrolls under).
            let mut offset = self.workspace_scroll.offset();
            if self.fit_cell_editor_scroll(e, f32::from(content.slide_origin.y + offset.y + delta.y) + ey0, visible_h + 1.0) {
                offset = self.workspace_scroll.offset();
                cx.notify();
            }
            let (box_left, box_top) = (f32::from(content.slide_origin.x + offset.x + delta.x) + ex0, f32::from(content.slide_origin.y + offset.y + delta.y) + ey0);
            let (clip_left, clip_top) = self.cell_editor_clip(content, e.row, e.column);
            let box_div = div()
                .absolute()
                .left(px(box_left - clip_left))
                .top(px(box_top - clip_top))
                .cursor(crate::shell::cursor_place::CursorPlace::Text.cursor())
                .w(px(box_w + 1.0 + bar_w))
                .h(px(visible_h + 1.0))
                .bg(style.fill.map_or_else(|| white(), |c| rgb(c.0).into()))
                .when(self.panel_message.is_some() && self.sheet_state().and_then(|s|s.validation_rejected)==Some((e.column,e.row)), |d|d.bg(rgb(0xfff1f5)))
                .max_h(px(max_box_h + 1.0))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(SELECTION_COLOR))
                // The wheel over a box of more lines than it shows scrolls them (not the sheet).
                .on_scroll_wheel(cx.listener(move |_this, ev: &ScrollWheelEvent, _window, cx| {
                    if !overflows {
                        return;
                    }
                    cx.stop_propagation();
                    let dy = f32::from(ev.delta.pixel_delta(px(20.)).y);
                    scroll_cell.set((scroll_cell.get() - dy).clamp(0.0, max_scroll));
                    cx.notify();
                }))
                // A press anywhere in the box (over the cells beside and below it too) places the caret and starts a selection by dragging: it never reaches the cells under it.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.focus_handle.focus(window, cx);
                        // The list's own cell pressed while the list was only opened: it closes, and the cell stays selected (#284 D8).
                        if this.dismiss_validation_list(cx) {
                            return;
                        }
                        this.set_selection(Vec::new());
                        this.press_in_cell_text(e.position, e.click_count, e.modifiers.shift, cx);
                    }),
                )
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, cx| {
                            // The box's border is a pixel wide and the box starts a pixel before the cell: the text is placed from the cell's corner.
                            let o = bounds.origin - point(px(1.0), px(1.0));
                            rect.set(Some(Bounds::new(o, bounds.size)));
                            // The scroll bar at the right, always shown while the text goes below the box.
                            if overflows {
                                let track = Bounds::new(point(bounds.origin.x + bounds.size.width - px(SCROLLBAR_W), bounds.origin.y), gpui_kit::size(px(SCROLLBAR_W), bounds.size.height));
                                window.paint_quad(fill(track, rgb(0xF0F0F0)));
                                let track_h = f32::from(bounds.size.height);
                                let thumb_h = (track_h * visible_h / box_h).clamp(16.0_f32.min(track_h), track_h);
                                let thumb_y = (track_h - thumb_h) * (paint_scroll.get() / max_scroll).clamp(0.0, 1.0);
                                let thumb = Bounds::new(point(track.origin.x + px(2.0), track.origin.y + px(thumb_y)), gpui_kit::size(px(SCROLLBAR_W - 4.0), px(thumb_h)));
                                window.paint_quad(fill(thumb, rgb(0xA0A0A0)).corner_radii(px((SCROLLBAR_W - 4.0) / 2.0)));
                            }
                            // Scrolled, the text moves up by as much.
                            let o = o - point(px(0.0), px(paint_scroll.get()));
                            if let Some((b0, b1)) = selection {
                                for l in painted.lines.iter() {
                                    let (a, b) = (b0.max(l.start), b1.min(l.end));
                                    if a < b {
                                        for (xa, xb) in l.spans(a, b) {
                                            window.paint_quad(fill(
                                                Bounds::new(point(o.x + px(xa), o.y + px(l.baseline - l.ascent)), gpui_kit::size(px(xb - xa), px(l.ascent + l.descent))),
                                                rgba(0x3390ff55),
                                            ));
                                        }
                                    }
                                }
                            }
                            for l in painted.lines.iter() {
                                for p in &l.pieces {
                                    if let Some(s) = &p.shaped {
                                        s.paint(point(o.x + px(p.x), o.y + px(l.baseline) - s.ascent), s.ascent + s.descent, TextAlign::Left, None, window, cx).ok();
                                    }
                                }
                            }
                            // The composing text's clauses, each underlined as the input method does.
                            for l in painted.lines.iter() {
                                for (style, r) in &marked_underlines {
                                    let (a, b) = (r.start.max(l.start), r.end.min(l.end));
                                    if a < b {
                                        for (xa, xb) in l.spans(a, b) {
                                            crate::render::ime_text::paint_span(window, point(o.x + px(xa), o.y), px_per_point, *style, marked_size_pt, xb - xa, l.baseline, rgb(0x000000).into());
                                        }
                                    }
                                }
                            }
                            if let Some(l) = painted.lines.last() {
                                if let Some((suffix, font)) = &ghost {
                                    let run = TextRun { len: suffix.len(), font: font.clone(), color: rgb(0x888888).into(), background_color: None, underline: None, strikethrough: None };
                                    let shaped = window.text_system().shape_line(SharedString::from(suffix.clone()), px(cell_size), &[run], None);
                                    shaped.paint(point(o.x + px(l.x_at(l.end)), o.y + px(l.baseline) - shaped.ascent), shaped.ascent + shaped.descent, TextAlign::Left, None, window, cx).ok();
                                }
                            }
                            if let Some(l) = painted.lines.get(shown_line).filter(|_| caret_focus.is_focused(window) && crate::shell::caret::visible(format!("cell:{caret}:{}",painted.lines.len()),window,cx)) {
                                let cx0 = l.x_at(caret);
                                window.paint_quad(fill(Bounds::new(point(o.x + px(cx0), o.y + px(l.baseline - l.ascent)), gpui_kit::size(px(1.0), px(l.ascent + l.descent))), cell_caret));
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
            ;
            div().absolute().left(px(clip_left)).top(px(clip_top)).right_0().bottom_0().overflow_hidden().child(box_div).into_any_element()
        })
    }

    /// How far a cell's place in the workspace is from where the scrolled sheet puts it (`slide_layout`): on an axis
    /// with frozen (or split) panes, a cell in the first pane does not scroll with the sheet.
    pub(crate) fn cell_pane_delta(&self, content: WorkspaceContent, row: u32, column: u32) -> Point<Pixels> {
        let Some((_, sheet)) = self.current_sheet() else { return Point::default() };
        let (columns, rows) = sheet.frozen.or_else(|| self.split_panes().map(|p| p.at)).unwrap_or((0, 0));
        let (split_x, split_y) = self.frozen_split(content).unwrap_or((None, None));
        let (offset, lead, shift) = (self.workspace_scroll.offset(), self.main_pane_lead(), self.pane_shift());
        let range = sheet.merge_at(row, column);
        let (first_row, first_column) = range.map_or((row, column), |m| (m.first_row, m.first_column));
        point(
            if split_x.is_some() && first_column < columns { self.frozen_columns_left(content) - offset.x } else { lead.x },
            if split_y.is_some() && first_row < rows { shift.y - offset.y } else { lead.y },
        )
    }

    /// エラー チェック button: at the left of the selected cell as in Excel; when that is under the row header (or the frozen
    /// columns, or off the left edge: the cell is in the first visible column) Excel puts it at the right of the cell.
    pub(crate) fn error_button_on_right(&self) -> bool {
        let Some((content, (column, row), (shape, sheet))) = self.workspace_content().zip(self.current_cell()).zip(self.current_sheet()).map(|((a, b), c)| (a, b, c)) else { return false };
        let scale = content.scale;
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let left = shape.frame.x as f32 * scale + (sheet.zoomed_column_offsets(zoom).get(column as usize).copied().unwrap_or(0) as f32 * scale).round();
        let delta = self.cell_pane_delta(content, row, column);
        let cell_left = f32::from(content.slide_origin.x + self.workspace_scroll.offset().x + delta.x) + left;
        cell_left - self.cell_editor_clip(content, row, column).0 < 20.0
    }

    /// The left and top, in the workspace, of what the box of a cell is cut to: the headers, and the frozen panes
    /// when its cell scrolls under them (a cell in a frozen pane is not cut at its edge).
    pub(crate) fn cell_editor_clip(&self, content: WorkspaceContent, row: u32, column: u32) -> (f32, f32) {
        let Some((_, sheet)) = self.current_sheet() else { return (0.0, 0.0) };
        let (columns, rows) = sheet.frozen.or_else(|| self.split_panes().map(|p| p.at)).unwrap_or((0, 0));
        let (split_x, split_y) = self.frozen_split(content).unwrap_or((None, None));
        let (head_w, head_h) = if sheet.headings { (crate::shell::sheet_metrics::row_header_room(sheet).0, crate::shell::sheet_metrics::column_header_height(sheet)) } else { (0.0, 0.0) };
        let (first_row, first_column) = sheet.merge_at(row, column).map_or((row, column), |m| (m.first_row, m.first_column));
        (
            if split_x.is_some() && first_column >= columns { split_x.unwrap_or(head_w) } else { head_w },
            if split_y.is_some() && first_row >= rows { split_y.unwrap_or(head_h) } else { head_h },
        )
    }

    /// The frame around the selected range, in the slide's coordinates:
    /// the range tinted except its selected cell, as in Excel, and the fill
    /// handle at its corner, which drags out a range.
    pub(crate) fn render_cell_cursor(&self, scale: f32, cx: &mut Context<Self>) -> Option<Div> {
        if self.selection.is_some() && !self.sheet_range_pick_active() {
            return None;
        }
        let (shape, sheet) = self.current_sheet()?;
        let range = self.selected_range()?;
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (default_col, default_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let at_x = |offsets: &[i64], i: u32| {
            let len = offsets.len();
            if (i as usize) < len {
                offsets[i as usize]
            } else {
                let last = offsets.last().copied().unwrap_or(0);
                last + (i as usize - (len - 1)) as i64 * default_col
            }
        };
        let at_y = |offsets: &[i64], i: u32| {
            let len = offsets.len();
            if (i as usize) < len {
                offsets[i as usize]
            } else {
                let last = offsets.last().copied().unwrap_or(0);
                last + (i as usize - (len - 1)) as i64 * default_row
            }
        };
        let x = |c: u32| shape.frame.x as f32 * scale + (at_x(&xs, c) as f32 * scale).round();
        let y = |r: u32| shape.frame.y as f32 * scale + (at_y(&ys, r) as f32 * scale).round();
        // The columns' left and right edges: a right to left sheet is drawn turned over in its window's width (`sheet_view::canvas_size`), column A at the right.
        let direction = ibis_office_base::text_direction::Direction::from_right_to_left(sheet.right_to_left);
        let (fx, sheet_width) = (shape.frame.x as f32 * scale, super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0);
        let turned = |v: f32| fx + direction.x(v - fx, sheet_width);
        let (xl, xr) = (
            |c: u32| if direction.is_right_to_left() { turned(x(c + 1)) } else { x(c) },
            |c: u32| if direction.is_right_to_left() { turned(x(c)) } else { x(c + 1) },
        );
        // A range of columns, its left and right edges.
        let span = |first: u32, last: u32| if direction.is_right_to_left() { (xl(last), xr(first)) } else { (xl(first), xr(last)) };
        let ((x0, x1), y0, y1) = (span(range.first_column, range.last_column), y(range.first_row), y(range.last_row + 1));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let green = rgb(SELECTION_COLOR);
        let editing_here = self.cell_edit().is_some_and(|e| e.slide == self.current_slide);
        // The cells cut, or copied (until Esc or typing: K0011), have a dashed outline.
        let outlined=self.sheet_state().is_some_and(|st|st.copy_outline);
        let cut_source=self.wb().clip.as_ref().filter(|c|(c.cut||outlined)&&c.slide==self.current_slide).map(|c|c.range);
        let cut_active=cut_source==Some(range);
        let cut_frame=cut_source.filter(|r|*r!=range).map(|r|div().absolute().left(px(span(r.first_column,r.last_column).0-x0-1.)).top(px(y(r.first_row)-y0-1.)).w(px(span(r.first_column,r.last_column).1-span(r.first_column,r.last_column).0)).h(px(y(r.last_row+1)-y(r.first_row))).border_2().border_dashed().border_color(green));
        let window_alt = self.sheet_state().is_some_and(|s| s.fill_copy || s.cell_move.is_some_and(|m| m.copy));
        // Option held while hovering or dragging the fill handle: a copy, not a series (#11).
        let fill_copy = self.sheet_state().is_some_and(|s| s.fill_copy);
        // The tint: the range less the selected cell (or its merged range).
        let mut tint = Vec::new();
        if let Some((column, row)) = self.current_cell() {
            let single = CellRange { first_row: row, first_column: column, last_row: row, last_column: column };
            let cell = sheet.merge_at(row, column).unwrap_or(single);
            if cell != range {
                let ((cx0, cx1), cy0, cy1) = (span(cell.first_column, cell.last_column), y(cell.first_row), y(cell.last_row + 1));
                for (l, t, r, b) in [(x0, y0, x1, cy0), (x0, cy1, x1, y1), (x0, cy0, cx0, cy1), (cx1, cy0, x1, cy1)] {
                    if r > l && b > t {
                        tint.push(div().absolute().left(px(l - x0 - 1.0)).top(px(t - y0 - 1.0)).w(px(r - l)).h(px(b - t)).bg(rgba(RANGE_TINT)));
                    }
                }
            }
        }
        // The ranges 条件を選択してジャンプ selected with it: tinted.
        for r in self.selected_ranges().into_iter().skip(1) {
            let ((l, rr), t, b) = (span(r.first_column, r.last_column), y(r.first_row), y(r.last_row + 1));
            if rr > l && b > t {
                tint.push(div().absolute().left(px(l - x0 - 1.0)).top(px(t - y0 - 1.0)).w(px(rr - l)).h(px(b - t)).bg(rgba(RANGE_TINT)));
            }
        }
        let flash_ghosts: Vec<AnyElement> = self
            .flash_fill_preview()
            .into_iter()
            .filter(|(r, _)| Some(*r) != self.cell_edit().map(|e| e.row))
            .map(|(r, pred)| {
                let col = self.cell_edit().map_or(0, |e| e.column);
                let (gx0, gx1, gy0, gy1) = (xl(col), xr(col), y(r), y(r + 1));
                let style = sheet.cell(r, col).map(|c| sheet.styles[c.style as usize].clone()).unwrap_or_default();
                let size = (style.font_size as f32 / 100.0 * ibis_doc_model::EMU_PER_POINT as f32 * scale).max(6.0);
                let wb_default_font = self.presentation().workbook.as_ref().and_then(|w| w.default_style.as_ref()).and_then(|s| s.font.as_deref());
                let default_font_name = wb_default_font
                    .or_else(|| sheet.styles.first().and_then(|s| s.font.as_deref()))
                    .unwrap_or_else(|| ibis_formats::LocaleDefaults::for_locale(crate::shell::i18n::language().code()).xlsx_font);
                let effective_font = style.font.as_deref().unwrap_or(default_font_name).to_string();
                div()
                    .absolute()
                    .left(px(gx0 - x0))
                    .top(px(gy0 - y0))
                    .w(px(gx1 - gx0))
                    .h(px(gy1 - gy0))
                    .pl(px(2.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(size))
                    .text_color(rgb(0x888888))
                    .font_family(effective_font)
                    .child(SharedString::from(pred))
                    .into_any_element()
            })
            .collect();
        // データの入力規則 of the selected cell: a list's drop-down button at
        // its right, and the message under it.
        let validation = self.current_rule().filter(|_| self.cell_edit().is_none()).map(|rule| {
            let (cx0, cx1, cy0, cy1) = self.current_cell().map_or((x0, x1, y0, y1), |(c, r)| (xl(c), xr(c), y(r), y(r + 1)));
            let mut parts = div().absolute().left(px(cx0 - x0)).top(px(cy0 - y0)).w(px(cx1 - cx0)).h(px(cy1 - cy0));
            if rule.kind == "list" && rule.dropdown {
                let side = (cy1 - cy0).clamp(12.0, 20.0);
                parts = parts.child(
                    div()
                        .id("validation-dropdown")
                        .absolute()
                        // (Excel 365 puts it outside the cell's end: at the left of a right to left sheet's cell, measured 2026-12-02.)
                        .left(px(if direction.is_right_to_left() { -1.0 - side } else { cx1 - cx0 + 1.0 }))
                        .bottom(px(0.))
                        .size(px(side))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(HEADER_BACKGROUND))
                        .rounded(px(4.))
                        .hover(|d| d.bg(rgb(0xd6d6d6)))
                        .border_1()
                        .border_color(rgb(0xA6A6A6))
                        .text_size(px(side * 0.6))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_validation_list(e.position, window, cx);
                        }))
                        // iconbtn-ok: in-cell data-validation dropdown trigger positioned at cell edge
                        .child(crate::shell::chrome::icon("arrow_drop_down", 18., rgb(0x333333).into())),
                );
            }
            if let Some((title, text)) = rule.prompt.clone() {
                parts = parts.child(
                    v_flex()
                        .absolute()
                        .left(px(12.))
                        .top(px(cy1 - cy0 + 6.0))
                        .max_w(px(220.))
                        .p(px(6.))
                        .bg(rgb(0xFFFFE1))
                        .border_1()
                        .border_color(rgb(0x767676))
                        .text_size(px(12.))
                        .text_color(rgb(0x000000))
                        .when(!title.is_empty(), |d| d.child(div().font_weight(FontWeight::BOLD).child(SharedString::from(title))))
                        .child(SharedString::from(text)),
                );
            }
            parts
        });
        let validation_warning = self
            .sheet_state()
            .and_then(|s| s.validation_warning.clone())
            .filter(|w| w.edit.slide == self.current_slide)
            .map(|warn| {
                let (wx0, wy1) = (xl(warn.edit.column), y(warn.edit.row + 1));
                let btn = |id: &'static str, label: SharedString, primary: bool, on_click: fn(&mut Self, &mut Context<Self>)| {
                    div()
                        .id(id)
                        .px(px(8.))
                        .py(px(2.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgb(if primary { 0x107C41 } else { 0xA6A6A6 }))
                        .bg(rgb(if primary { 0x107C41 } else { 0xF2F2F2 }))
                        .text_color(rgb(if primary { 0xFFFFFF } else { 0x000000 }))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                on_click(this, cx);
                            }),
                        )
                        .child(label)
                };
                v_flex()
                    .id("validation-warning-card")
                    .absolute()
                    .left(px(wx0 - x0))
                    .top(px(wy1 - y0 + 4.0))
                    .w(px(260.))
                    .p(px(8.))
                    .gap(px(6.))
                    .bg(rgb(0xFFFDF0))
                    .border_1()
                    .border_color(rgb(0xD9A300))
                    .rounded(px(4.))
                    .shadow_md()
                    .text_size(px(12.))
                    .text_color(rgb(0x000000))
                    .child(SharedString::from(warn.message))
                    .child(div().font_weight(FontWeight::BOLD).child(crate::shell::i18n::text("fix.validation.continue")))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(btn("validation-warning-yes", crate::shell::i18n::text("fix.update.yes"), true, Self::validation_warning_yes))
                            .child(btn("validation-warning-no", crate::shell::i18n::text("fix.update.no"), false, Self::validation_warning_no))
                            .child(btn("validation-warning-cancel", crate::shell::i18n::text("fix.validation.cancel"), false, Self::validation_warning_cancel)),
                    )
            });
        let table_total = self.current_cell_table_total().filter(|_| self.cell_edit().is_none()).map(|(table_idx, col_idx)| {
            let (_cx0, cx1, cy0, cy1) = self.current_cell().map_or((x0, x1, y0, y1), |(c, r)| (xl(c), xr(c), y(r), y(r + 1)));
            let side = (cy1 - cy0 - 2.0).clamp(12.0, 18.0);
            div()
                .id("table-total-dropdown")
                .absolute()
                .left(px(cx1 - x0 - side - 1.0))
                .top(px(cy0 - y0 + 1.0))
                .size(px(side))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0xF2F2F2))
                .border_1()
                .border_color(rgb(0xA6A6A6))
                .text_size(px(side * 0.6))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_table_total_menu(table_idx, col_idx, e.position, window, cx);
                }))
                .child("▼")
        });
        // Dynamic array spill range outline + outer drop shadow (#122 / issue #24):
        // - Unblocked spill range: thin solid blue border + outer drop shadow
        // - Blocked (#SPILL!) spill range: thin dashed blue border + outer drop shadow
        let mut spill_frames: Vec<Div> = Vec::new();
        for (sr, is_blocked) in active_spill_outlines_on(
            self.presentation(),
            self.current_slide,
            sheet,
            self.current_cell(),
            &self.selected_ranges(),
        ) {
            let ((sx0, sx1), sy0, sy1) = (span(sr.first_column, sr.last_column), y(sr.first_row), y(sr.last_row + 1));
            let (sw, sh) = (sx1 - sx0, sy1 - sy0);
            if sw > 0.0 && sh > 0.0 {
                // Outer drop shadow rings strictly outside the 1px blue border (keeping the interior 100% clear).
                for (ring_offset, alpha) in [(1.0_f32, 0.20_f32), (2.0, 0.12), (3.0, 0.06), (4.0, 0.02)] {
                    spill_frames.push(
                        div()
                            .absolute()
                            .left(px(sx0 - x0 - 2.0 - ring_offset))
                            .top(px(sy0 - y0 - 2.0 - ring_offset))
                            .w(px(sw + 2.0 + 2.0 * ring_offset))
                            .h(px(sh + 2.0 + 2.0 * ring_offset))
                            .rounded(px(ring_offset * 0.5))
                            .border_1()
                            .border_color(hsla(222.0 / 360.0, 0.45, 0.15, alpha)),
                    );
                }
                let border_div = div()
                    .absolute()
                    .left(px(sx0 - x0 - 2.0))
                    .top(px(sy0 - y0 - 2.0))
                    .w(px(sw + 2.0))
                    .h(px(sh + 2.0))
                    .border_1()
                    .when(is_blocked, |d| d.border_dashed())
                    .border_color(rgb(SPILL_BORDER_COLOR));
                spill_frames.push(border_div);
            }
        }
        Some(
            div()
                .absolute()
                .left(px(x0 - 1.0))
                .top(px(y0 - 1.0))
                .w(px(x1 - x0 + 2.0))
                .h(px(y1 - y0 + 2.0))
                .border_2()
                // While typing the box has its own frame: the selection's is not drawn.
                .border_color(if editing_here { gpui::transparent_black() } else { green.into() })
                .when(cut_active,|d|d.border_dashed())
                .children(spill_frames)
                .children(cut_frame)
                .when(!editing_here, |d| {
                    // Paint the active selection's 2px green frame over any overlapping spill border edge.
                    d.child(
                        div()
                            .absolute()
                            .left(px(-2.0))
                            .top(px(-2.0))
                            .w(px(x1 - x0 + 2.0))
                            .h(px(y1 - y0 + 2.0))
                            .border_2()
                            .border_color(green)
                            .when(cut_active,|d|d.border_dashed()),
                    )
                })
                .children(tint)
                .children(flash_ghosts)
                .children(validation)
                .children(validation_warning)
                .children(table_total)
                // エラー チェック: the button at the left of the selected cell that has an error.
                .children(self.current_error().filter(|_| self.cell_edit().is_none()).map(|_| {
                    let (cx0, cy0) = self.current_cell().map_or((x0, y0), |(c, r)| (xl(c), y(r)));
                    let on_right = self.error_button_on_right();
                    let button_left = if on_right { self.current_cell().map_or(cx0, |(c, _)| xr(c)) - x0 + 2.0 } else { cx0 - x0 - 20.0 };
                    div()
                        .id("error-check")
                        .absolute()
                        .left(px(button_left))
                        .top(px(cy0 - y0))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(0xFFD966))
                        .border_1()
                        .border_color(rgb(0xA6A6A6))
                        .rounded(px(3.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0x7F6000))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_error_menu(e.position, window, cx);
                        }))
                        .child("!")
                }))
                // オートフィル オプション, just past the filled range's corner.
                .children(self.fill_options_range().map(|_| {
                    div()
                        .id("fill-options")
                        .absolute()
                        .right(px(-26.))
                        .bottom(px(-24.))
                        .size(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0xA6A6A6))
                        .rounded(px(3.))
                        .text_size(px(11.))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_fill_options(e.position, window, cx);
                        }))
                        .child("▼")
                }))
                // 貼り付けのオプション, just past the pasted range's corner.
                .children(self.paste_options_range().map(|_| {
                    div()
                        .id("paste-options")
                        .absolute()
                        .right(px(-26.))
                        .bottom(px(-24.))
                        .h(px(20.))
                        .px(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(1.))
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0xA6A6A6))
                        .rounded(px(3.))
                        .text_size(px(11.))
                        .cursor_pointer()
                        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::shell::i18n::text("xlsx.paste-options-button")).build(window, cx))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_paste_options(e.position, window, cx);
                        }))
                        .child(Icon::new(Material("content_paste")).size(px(14.)))
                        .child("▼")
                }))
                // The border: dragged, it moves the range (Option: copies it), #11.
                // (Not while a pen of the Draw panel is on: its press draws, over the border too.)
                .when(!editing_here && self.ink_pen().is_none() && self.cell_move().is_none_or(|m| m.source == range), |d| {
                    let (w, h) = (x1 - x0, y1 - y0);
                    let hover = |id: &'static str, l: f32, t: f32, sw: f32, sh: f32, cx: &mut Context<Self>| {
                        div()
                            .id(id)
                            .absolute()
                            .left(px(l))
                            .top(px(t))
                            .w(px(sw))
                            .h(px(sh))
                            .cursor(self.cell_move_cursor(window_alt))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                this.begin_cell_move(e.position, window, cx);
                            }))
                    };
                    d.child(hover("border-top", -4.0, -4.0, w + 8.0, 6.0, cx))
                        .child(hover("border-bottom", -4.0, h - 4.0, w + 8.0, 6.0, cx))
                        .child(hover("border-left", -4.0, -4.0, 6.0, h + 8.0, cx))
                        .child(hover("border-right", w - 4.0, -4.0, 6.0, h + 8.0, cx))
                })
                // Excel's question when the range was let go over cells with data.
                .children(self.sheet_state().and_then(|s| s.move_overwrite).map(|m| {
                    let t = m.target;
                    let (l, b) = (xl(t.first_column), y(t.last_row + 1));
                    let btn = |id: &'static str, label: SharedString, primary: bool, ok: bool, cx: &mut Context<Self>| {
                        div()
                            .id(id)
                            .px(px(12.))
                            .py(px(2.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(rgb(0xA6A6A6))
                            .when(primary, |d| d.bg(rgb(SELECTION_COLOR)).text_color(rgb(0xFFFFFF)))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.answer_move_overwrite(ok, cx);
                            }))
                            .child(label)
                    };
                    v_flex()
                        .id("move-overwrite-card")
                        .absolute()
                        .left(px(l - x0 - 1.0))
                        .top(px(b - y0 + 4.0))
                        .w(px(280.))
                        .p(px(8.))
                        .gap(px(6.))
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0x767676))
                        .rounded(px(4.))
                        .shadow_md()
                        .text_size(px(12.))
                        .text_color(rgb(0x000000))
                        .child(crate::shell::i18n::text("fix.move.overwrite"))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .child(btn("move-overwrite-ok", crate::shell::i18n::text("fix.move.ok"), true, true, cx))
                                .child(btn("move-overwrite-cancel", crate::shell::i18n::text("fix.validation.cancel"), false, false, cx)),
                        )
                }))
                // Where the range dragged by its border would land.
                .children(self.cell_move().filter(|m| m.moved).map(|m| {
                    let t = m.target;
                    let ((l, r), tp, b) = (span(t.first_column, t.last_column), y(t.first_row), y(t.last_row + 1));
                    div().absolute().left(px(l - x0 - 2.0)).top(px(tp - y0 - 2.0)).w(px(r - l + 2.0)).h(px(b - tp + 2.0)).border_2().border_color(green)
                }))
                // The range a table's handle dragged would give it (#303).
                .children(self.sheet_state().and_then(|s| s.table_resize).map(|(_, t)| {
                    let ((l, r), tp, b) = (span(t.first_column, t.last_column), y(t.first_row), y(t.last_row + 1));
                    div().absolute().left(px(l - x0 - 1.0)).top(px(tp - y0 - 1.0)).w(px(r - l + 1.0)).h(px(b - tp + 1.0)).border_2().border_color(green)
                }))
                // The handle at the bottom-right corner of the table the cell is in (#303): drag it to give the table more rows or columns.
                .children(self.table_at_selection().and_then(|i| self.current_sheet().and_then(|(_, s)| s.tables.get(i).map(|t| t.range))).filter(|_| !editing_here && !self.sheet_range_pick_active()).map(|t| {
                    let (rx, by) = (xr(t.last_column), y(t.last_row + 1));
                    div()
                        .id("table-resize-handle")
                        .absolute()
                        .left(px(rx - x0 - 7.))
                        .top(px(by - y0 - 7.))
                        .size(px(9.))
                        .cursor(crate::shell::cursor_place::CursorPlace::TableSize.cursor())
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::on_table_handle_down))
                        .child(div().absolute().right(px(0.)).bottom(px(0.)).size(px(7.)).bg(rgb(0x595959)).border_1().border_color(white()))
                }))
                .children(self.sheet_range_pick_handles(x1-x0,y1-y0))
                .when(!editing_here && !self.sheet_range_pick_active(), |d| {
                    d.child(
                        // A little larger than it looks, to be easy to catch.
                        div()
                            .id("fill-handle")
                            .absolute()
                            .right(px(-6.))
                            .bottom(px(-6.))
                            .size(px(11.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(if fill_copy { crate::shell::cursor_place::CursorPlace::FillCopy.cursor() } else { crate::shell::cursor_place::CursorPlace::FillHandle.cursor() })
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_fill_handle_down))
                            .child(div().size(px(7.)).bg(green).border_1().border_color(white())),
                    )
                }),
        )
    }

    /// Press on a worksheet: select the cell under the pointer.
    pub(crate) fn on_sheet_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool != Tool::Select {
            // The insert mode (a shape, a line or a text box) draws over the sheet.
            return self.on_workspace_down(event, window, cx);
        }
        // The pen of the Draw panel draws (or erases) over the cells.
        if self.ink_press(event.position, cx) {
            cx.stop_propagation();
            return;
        }
        cx.stop_propagation();
        // A press anywhere on the cells, the list's own cell too, closes a validation list that was only opened (#284 D8).
        self.dismiss_validation_list(cx);
        self.commit_edit(window, cx);
        self.focus_handle.focus(window, cx);
        self.set_selection(Vec::new());
        // A press in the box of the text being typed (which may reach over other cells) stays in it.
        if self.cell_edit().is_some_and(|e| e.slide == self.current_slide && e.rect.get().is_some_and(|r| r.contains(&event.position)))
            && self.press_in_cell_text(event.position, event.click_count, event.modifiers.shift, cx)
        {
            return;
        }
        let Some((column, row)) = self.cell_under(event.position) else { return cx.notify() };
        self.press_note_card((column, row), cx);
        if let (Some(ws), Some(content)) = (self.workspace_bounds, self.workspace_content())
            && let Some((split_x, split_y)) = self.frozen_split(content)
        {
            let local = event.position - ws.origin;
            let slide = self.current_slide;
            let in_main_x = !self.in_frozen_columns(f32::from(local.x), split_x);
            if let Some(p) = self.wb_mut().panels.splits.get_mut(&slide) {
                p.active_pane = (
                    in_main_x,
                    split_y.is_none_or(|sy| f32::from(local.y) >= sy),
                );
            }
        }
        // A press on the text being typed puts the caret there (and selects by dragging).
        if self.cell_edit().is_some_and(|e| (e.column, e.row) == (column, row) && e.slide == self.current_slide)
            && self.press_in_cell_text(event.position, event.click_count, event.modifiers.shift, cx)
        {
            return;
        }
        // Typing a formula where a reference may go (after `=`, `(`, `,` or
        // an operator): the cell pressed goes into it (dragging makes it a range).
        if self.point_reference(column, row, cx) {
            if let Some(edit)=self.cell_edit_mut(){edit.reference_drag=true;}
            return;
        }
        // A double-click on the cell being typed into leaves it be; on
        // another cell, it edits that cell's content.
        if self.cell_edit().is_some_and(|e| (e.column, e.row) == (column, row) && e.slide == self.current_slide) {
            return;
        }
        self.commit_cell_edit(cx);
        if self.panel_message.is_some() { return; }
        // A press on a check box in a cell turns it.
        if !event.modifiers.shift && !event.modifiers.platform && !event.modifiers.alt && !event.modifiers.control
            && let Some((c, r)) = self.checkbox_under(event.position)
        {
            self.press_checkbox(c, r, cx);
            return;
        }
        if event.click_count >= 2 && !event.modifiers.shift {
            self.set_cell(column, row);
            if self.show_pivot_details(column, row, cx) {
                return;
            }
            let old_offset = self.workspace_scroll.offset();
            self.begin_cell_edit(super::cell_edit::EditMode::Edit, true, cx);
            let new_offset = self.workspace_scroll.offset();
            self.seed_edit_geometry(cx);
            let adjusted = point(event.position.x + (new_offset.x - old_offset.x), event.position.y + (new_offset.y - old_offset.y));
            self.press_in_cell_text(adjusted, 1, false, cx);
            return;
        }
        let adding = crate::shell::selection_handles::toggles_selection(event.modifiers);
        if event.click_count==1&&!event.modifiers.shift&&!adding{
            if let Some((c,r))=self.link_cell_under(event.position){self.set_cell(c,r);if self.follow_cell_link(window,cx){return;}}
        }
        // Ctrl+click (⌘ on a Mac) on a linked cell follows the link; elsewhere it adds a
        // range to those selected (Excel's Ctrl+クリック), or deselects if already selected.
        if adding && !event.modifiers.shift {
            let current = self.selected_ranges();
            let is_in_selection = current.iter().any(|r| {
                (r.first_row..=r.last_row).contains(&row) && (r.first_column..=r.last_column).contains(&column)
            });
            let total_cells: u32 = current.iter().map(|r| (r.last_row - r.first_row + 1) * (r.last_column - r.first_column + 1)).sum();

            if is_in_selection {
                if total_cells > 1 {
                    let base_ranges = current.clone();
                    let deselect_rect = CellRange { first_row: row, last_row: row, first_column: column, last_column: column };
                    let remaining = super::goto_special::subtract_ranges(&base_ranges, deselect_rect);
                    if !remaining.is_empty() {
                        self.set_selected_ranges(&remaining);
                        let state = self.wb_mut();
                        state.deselect_drag = Some(DeselectDrag { anchor: (column, row), base_ranges });
                        state.cell_drag = true;
                    }
                }
                return cx.notify();
            }

            let kept = self.selected_ranges();
            self.set_cell(column, row);
            if self.follow_cell_link(window, cx) {
                return;
            }
            self.keep_with_selection(kept);
            self.drag_pressed_at(event.position);
            let state = self.wb_mut();
            state.deselect_drag = None;
            state.cell_drag = true;
            return cx.notify();
        }
        if event.modifiers.shift {
            // Shift extends the selection to the cell pressed.
            let was_kept = self.selected_ranges().len() > 1;
            let slide = self.current_slide;
            self.wb_mut().cell_ends.insert(slide, (column, row));
            self.extra_ranges_follow(was_kept);
        } else {
            self.set_cell(column, row);
        }
        // Dragging on from here selects a range.
        self.drag_pressed_at(event.position);
        self.wb_mut().cell_drag = true;
        cx.notify();
    }

    pub fn cell_move(&self) -> Option<super::fill::CellMove> {
        self.sheet_state().and_then(|s| s.cell_move)
    }

    /// The pointer over the selection's border: the hand, a closed hand
    /// while it is dragged, the copy pointer with Option (#11).
    pub fn cell_move_cursor(&self, copy: bool) -> CursorStyle {
        match self.cell_move() {
            Some(m) if m.copy || copy => crate::shell::cursor_place::CursorPlace::CellsCopying.cursor(),
            Some(_) => crate::shell::cursor_place::CursorPlace::CellsMoving.cursor(),
            None if copy => crate::shell::cursor_place::CursorPlace::CellsFrameCopy.cursor(),
            None => crate::shell::cursor_place::CursorPlace::CellsFrame.cursor(),
        }
    }

    /// Press on a table's resize handle (#303): the drag shows the range the table would have, and the button let go gives it.
    pub(crate) fn on_table_handle_down(&mut self, _event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_edit(window, cx);
        self.commit_cell_edit(cx);
        self.focus_handle.focus(window, cx);
        let Some(index) = self.table_at_selection() else { return };
        let Some(range) = self.current_sheet().and_then(|(_, s)| s.tables.get(index).map(|t| t.range)) else { return };
        self.wb_mut().table_resize = Some((index, range));
        cx.notify();
    }

    /// Press on the fill handle at the selection's corner: dragging it
    /// selects a range from the selected cell, or double-clicking fills down
    /// to the end of adjacent data.
    pub(crate) fn on_fill_handle_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_edit(window, cx);
        self.commit_cell_edit(cx);
        self.focus_handle.focus(window, cx);
        if event.click_count >= 2 {
            if self.double_click_fill_handle(cx) {
                self.wb_mut().cell_drag = false;
                if let Some(state) = self.sheet_state_mut() {
                    state.fill_source = None;
                }
                cx.notify();
                return;
            }
        }
        self.begin_fill();
        let state = self.wb_mut();
        state.fill_copy = event.modifiers.alt;
        state.cell_drag = true;
        cx.notify();
    }

    /// Where the frozen panes of the current worksheet end, in the
    /// workspace (which is also where they are in the unscrolled content):
    /// the x after the frozen columns and the y below the frozen rows, in
    /// pixels, each `None` if that axis has none frozen.
    /// (A sheet that runs right to left has its frozen columns at the window's right, beside the row headers: the x is where they begin, their left edge,
    /// and what is right of it is frozen. `frozen_columns_left`, `in_frozen_columns` say the rest.)
    pub fn frozen_split(&self, content: WorkspaceContent) -> Option<(Option<f32>, Option<f32>)> {
        let (shape, sheet) = self.current_sheet()?;
        let (columns, rows) = sheet.frozen.or_else(|| self.split_panes().map(|p| p.at))?;
        let zoom = super::sheet_view::screen_zoom_for_scale(content.scale);
        let at = |offsets: std::sync::Arc<[i64]>, i: u32| offsets[(i as usize).min(offsets.len() - 1)];
        let (head_w, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
        let head_h = if sheet.headings { crate::shell::sheet_metrics::column_header_height(sheet) } else { 0.0 };
        let x = (columns > 0).then(|| {
            if sheet.right_to_left {
                let window = self.workspace_bounds.map_or(f32::from(content.size.width), |b| f32::from(b.size.width));
                let frozen = (at(sheet.zoomed_column_offsets(zoom), columns) as f32 * content.scale).round();
                (window - room_right - frozen).max(head_w)
            } else {
                (f32::from(content.slide_origin.x) + (shape.frame.x + at(sheet.zoomed_column_offsets(zoom), columns)) as f32 * content.scale).max(head_w)
            }
        });
        let y = (rows > 0).then(|| {
            (f32::from(content.slide_origin.y) + (shape.frame.y + at(sheet.zoomed_row_offsets(zoom), rows)) as f32 * content.scale)
                .max(head_h)
        });
        (x.is_some() || y.is_some()).then_some((x, y))
    }

    /// Where the left edge of the page is in the workspace for the frozen columns (they do not scroll): the page's start, or in a sheet that runs right to left,
    /// where the page's right end, the end of column A, is at the window's right (the room of the row headers left out).
    pub(crate) fn frozen_columns_left(&self, content: WorkspaceContent) -> Pixels {
        match (self.workspace_bounds, self.current_sheet()) {
            // (A split's first pane scrolls on its own: the shift, which is how far into the later columns it is, moves its page right. The room the left pane has at the page's right end for going back to them is not the pane's.)
            (Some(ws), Some((_, sheet))) if sheet.right_to_left => {
                let page_right = px(ibis_office_base::text_direction::Direction::RightToLeft.span_left(0.0, f32::from(content.size.width), f32::from(ws.size.width)));
                page_right + px(self.resources.sheet_split_room.get()) - self.pane_shift().x
            }
            _ => self.pane_shift().x,
        }
    }

    /// Whether the workspace's `x` (from its left) is over the frozen columns, which `split_x` (`frozen_split`) ends (at the right in a sheet that runs right to left).
    pub(crate) fn in_frozen_columns(&self, x: f32, split_x: Option<f32>) -> bool {
        let right_to_left = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        split_x.is_some_and(|sx| if right_to_left { x >= sx } else { x < sx })
    }

    /// The slide's layout for a window position: over the frozen panes the
    /// sheet does not scroll on their axis.
    pub(crate) fn sheet_layout_at(&self, position: Point<Pixels>) -> Option<SlideLayout> {
        // The page layout view: the page under the pointer (none over a margin or a gap).
        if self.page_layout_shown() {
            return self.page_layout_at(position);
        }
        let local = self.workspace_bounds.map_or(position, |ws| position - ws.origin);
        let content = self.workspace_content();
        let split = content.and_then(|c| self.frozen_split(c));
        let (in_x, in_y) = match split {
            Some((sx, sy)) => (self.in_frozen_columns(f32::from(local.x), sx), sy.is_some_and(|y| f32::from(local.y) < y)),
            None => (false, false),
        };
        self.sheet_layout_pane(in_x, in_y)
    }

    /// The layout of a pane: `frozen_x` / `frozen_y` for the frozen columns / rows (not scrolled on that axis), else the scrolled part.
    fn sheet_layout_pane(&self, frozen_x: bool, frozen_y: bool) -> Option<SlideLayout> {
        let mut layout = self.slide_layout()?;
        let (Some(ws), Some(content)) = (self.workspace_bounds, self.workspace_content()) else { return Some(layout) };
        if self.frozen_split(content).is_none() {
            return Some(layout);
        }
        let shift = self.pane_shift();
        let main_lead = self.main_pane_lead();
        if frozen_x {
            layout.origin.x = ws.origin.x + content.slide_origin.x + self.frozen_columns_left(content);
        } else {
            layout.origin.x += main_lead.x;
        }
        if frozen_y {
            layout.origin.y = ws.origin.y + content.slide_origin.y + shift.y;
        } else {
            layout.origin.y += main_lead.y;
        }
        Some(layout)
    }

    /// The columns and rows the cells of the current sheet can be selected in: Excel's own, or the limited grid's size when the setting is on (#273: the selection stops at the grid's edge;
    /// Tab, Enter and the arrow keys do not make it larger).
    pub(crate) fn grid_caps(&self) -> (u32, u32) {
        if !crate::shell::settings_dialog::limited_grid() {
            return (MAX_SHEET_COLUMNS, MAX_SHEET_ROWS);
        }
        match self.current_sheet() {
            Some((_, sheet)) => super::limited_grid::size(self.presentation(), self.current_slide, sheet, crate::shell::settings_dialog::grid_default()),
            None => (MAX_SHEET_COLUMNS, MAX_SHEET_ROWS),
        }
    }

    /// How many columns and rows a whole-sheet, whole-column or whole-row selection covers: the sheet's own, and with the limited grid on (#273, T19) no more than the grid.
    pub(crate) fn sheet_extent(&self, sheet: &ibis_doc_model::Sheet) -> (u32, u32) {
        let (columns, rows) = (sheet.columns.len().max(1) as u32, sheet.rows.len().max(1) as u32);
        if crate::shell::settings_dialog::limited_grid() {
            let (grid_columns, grid_rows) = self.grid_caps();
            (columns.min(grid_columns), rows.min(grid_rows))
        } else {
            (columns, rows)
        }
    }

    /// The window position of a cell's centre, for scripted clicks (a frozen one where the frozen panes show it).
    #[allow(dead_code)] // For the scenario tests.
    pub fn cell_center(&self, column: u32, row: u32) -> Option<Point<Pixels>> {
        if column >= MAX_SHEET_COLUMNS || row >= MAX_SHEET_ROWS {
            return None;
        }
        if self.page_layout_shown() {
            return self.page_layout_cell_center(column, row);
        }
        let layout = self.slide_layout()?;
        let main_lead = self.main_pane_lead();
        let (shape, sheet) = self.current_sheet()?;
        let zoom = super::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (z_def_col, z_def_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let at_x = |i: u32| {
            if (i as usize) < xs.len() {
                xs[i as usize]
            } else {
                let last = xs.last().copied().unwrap_or(0);
                let def = z_def_col.max(1);
                last + (i as usize - (xs.len().saturating_sub(1))) as i64 * def
            }
        };
        let at_y = |i: u32| {
            if (i as usize) < ys.len() {
                ys[i as usize]
            } else {
                let last = ys.last().copied().unwrap_or(0);
                let def = z_def_row.max(1);
                last + (i as usize - (ys.len().saturating_sub(1))) as i64 * def
            }
        };
        // (Where the cell is shown: a sheet that runs right to left is turned over, `SlideLayout::turned_x`.)
        let x = layout.turned_x(shape.frame.x + (at_x(column) + at_x(column + 1)) / 2);
        let y = shape.frame.y + (at_y(row) + at_y(row + 1)) / 2;
        // The frozen rows and columns do not scroll: their cells are where they are in the unscrolled sheet.
        let back = self.frozen_cell_scroll(column, row);
        Some(point(layout.origin.x - back.x + main_lead.x + layout.to_px(x), layout.origin.y - back.y + main_lead.y + layout.to_px(y)))
    }

    /// The box of the cell being typed into (window position) and its text's layout, as the next paint
    /// makes them, so a press that starts the edit (a double-click) can find the character under it
    /// before anything has been painted.
    pub(crate) fn seed_edit_geometry(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.cell_edit().cloned() else { return };
        let Some(layout) = self.slide_layout() else { return };
        let Some((shape, sheet)) = self.current_sheet() else { return };
        let zoom = super::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (z_def_col, z_def_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let at = |offsets: &[i64], i: u32, default: i64| {
            if (i as usize) < offsets.len() {
                offsets[i as usize]
            } else {
                offsets.last().copied().unwrap_or(0) + (i as usize - offsets.len().saturating_sub(1)) as i64 * default.max(1)
            }
        };
        let range = sheet.merge_at(e.row, e.column).unwrap_or(CellRange { first_row: e.row, first_column: e.column, last_row: e.row, last_column: e.column });
        let (l, r) = (at(&xs, range.first_column, z_def_col), at(&xs, range.last_column + 1, z_def_col));
        let (t, b) = (at(&ys, range.first_row, z_def_row), at(&ys, range.last_row + 1, z_def_row));
        let scale = f32::from(layout.to_px(1_000_000)) / 1_000_000.0;
        let px_per_point = ibis_doc_model::EMU_PER_POINT as f32 * scale;
        let delta = self.workspace_content().map_or(Point::default(), |c| self.cell_pane_delta(c, e.row, e.column));
        let origin = point(layout.origin.x + delta.x + layout.to_px(shape.frame.x + l), layout.origin.y + delta.y + layout.to_px(shape.frame.y + t));
        let (w, h) = (r - l, b - t);
        let ts = WindowTextSystem::new(cx.text_system().clone());
        let runs = e.runs.clone().map(std::sync::Arc::new);
        let sheet_origin = (l as f32 * scale, t as f32 * scale);
        let default_style = self.presentation().workbook.as_ref().and_then(|w| w.default_style.as_ref());
        let laid = super::sheet_view::edit_layout(&ts, sheet, default_style, &self.resources, e.row, e.column, &e.text, runs, sheet_origin, (w as f32 * scale, h as f32 * scale), px_per_point, e.layout.borrow().as_ref().map_or(f32::MAX,|l|l.width));
        e.pixels_per_point.set(px_per_point);
        e.rect.set(Some(Bounds::new(origin, size(px(laid.width), px(laid.height)))));
        *e.layout.borrow_mut() = Some(std::rc::Rc::new(laid));
    }

    /// The window position of a cell's bottom-right corner (where the fill
    /// handle is when it ends the selection), for scripted drags.
    #[allow(dead_code)] // For the scenario tests.
    pub fn cell_corner(&self, column: u32, row: u32) -> Option<Point<Pixels>> {
        if column >= MAX_SHEET_COLUMNS || row >= MAX_SHEET_ROWS {
            return None;
        }
        let layout = self.slide_layout()?;
        let (shape, sheet) = self.current_sheet()?;
        let zoom = super::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (z_def_col, z_def_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let at_x = |i: u32| {
            if (i as usize) < xs.len() {
                xs[i as usize]
            } else {
                let last = xs.last().copied().unwrap_or(0);
                let def = z_def_col.max(1);
                last + (i as usize - (xs.len().saturating_sub(1))) as i64 * def
            }
        };
        let at_y = |i: u32| {
            if (i as usize) < ys.len() {
                ys[i as usize]
            } else {
                let last = ys.last().copied().unwrap_or(0);
                let def = z_def_row.max(1);
                last + (i as usize - (ys.len().saturating_sub(1))) as i64 * def
            }
        };
        let x = shape.frame.x + at_x(column + 1);
        let y = shape.frame.y + at_y(row + 1);
        // A frozen cell's corner is where the frozen panes show it, as its centre (`cell_center`).
        let back = self.frozen_cell_scroll(column, row);
        Some(point(layout.origin.x - back.x + layout.to_px(x), layout.origin.y - back.y + layout.to_px(y)))
    }

    /// How far the scrolling moved the content that a cell in `column`, `row` would follow if it were not frozen: the frozen rows and columns do not
    /// scroll, so their cells are where they are in the unscrolled sheet (`cell_center`, `cell_corner`; #441).
    fn frozen_cell_scroll(&self, column: u32, row: u32) -> Point<Pixels> {
        let (frozen_columns, frozen_rows) = self.current_sheet().and_then(|(_, s)| s.frozen).unwrap_or((0, 0));
        let scroll = self.workspace_scroll.offset();
        point(if column < frozen_columns { scroll.x } else { px(0.) }, if row < frozen_rows { scroll.y } else { px(0.) })
    }

    /// The cell under a window position, if it is on the worksheet.
    /// The cell with a hyperlink whose drawn text is under the pointer: the click opens its link, the pointer is the hand. Only the
    /// text as the paint laid it out counts (not the rest of the cell), so a click elsewhere in the cell selects it.
    pub(crate) fn link_cell_under(&self, position: Point<Pixels>) -> Option<(u32, u32)> {
        let (layout, (shape, sheet)) = self.sheet_layout_at(position).zip(self.current_sheet())?;
        let p = layout.to_emu(position);
        super::sheet_view::link_text_at(sheet, (p.x - shape.frame.x) as f64, (p.y - shape.frame.y) as f64)
    }

    /// For the scenarios: the window box (left, top, right, bottom) of the hyperlink text drawn in the cell.
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    pub fn link_text_window_box(&self, column: u32, row: u32) -> Option<(f32, f32, f32, f32)> {
        let (shape, sheet) = self.current_sheet()?;
        let (frozen_columns, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let layout = self.sheet_layout_pane(column < frozen_columns, row < frozen_rows)?;
        let (l, t, r, b) = super::sheet_view::link_text_box(sheet, row, column)?;
        let at = |x: f64, y: f64| (f32::from(layout.origin.x) + (shape.frame.x as f64 + x) as f32 * layout.scale, f32::from(layout.origin.y) + (shape.frame.y as f64 + y) as f32 * layout.scale);
        let (x0, y0) = at(l, t);
        let (x1, y1) = at(r, b);
        Some((x0, y0, x1, y1))
    }

    /// For the scenarios: the window position of the middle of the check box drawn in the cell.
    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    pub(crate) fn checkbox_window_center(&self, column: u32, row: u32) -> Option<(f32, f32)> {
        let (shape, sheet) = self.current_sheet()?;
        let (frozen_columns, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let layout = self.sheet_layout_pane(column < frozen_columns, row < frozen_rows)?;
        let (l, t, r, b) = super::sheet_view::checkbox_box(sheet, row, column)?;
        let at = |x: f64, y: f64| (f32::from(layout.origin.x) + (shape.frame.x as f64 + x) as f32 * layout.scale, f32::from(layout.origin.y) + (shape.frame.y as f64 + y) as f32 * layout.scale);
        let (x0, y0) = at(l, t);
        let (x1, y1) = at(r, b);
        Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
    }

    /// The cell whose comment mark (the corner triangle) the pointer is on: only the square that holds the triangle counts, not
    /// the rest of the cell. A thread's mark is 6 pt, a note's 4.5 pt (what `sheet_view` draws).
    pub(crate) fn comment_mark_under(&self, position: Point<Pixels>) -> Option<(u32, u32)> {
        let (layout, (shape, sheet)) = self.sheet_layout_at(position).zip(self.current_sheet())?;
        let p = layout.to_emu(position);
        let (x, y) = (p.x - shape.frame.x, p.y - shape.frame.y);
        let zoom = super::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let threads = sheet.threads.iter().map(|t| (t.column, t.row, 6.0_f64));
        let notes = sheet.comments.iter().filter(|c| !sheet.threads.iter().any(|t| (t.column, t.row) == (c.column, c.row))).map(|c| (c.column, c.row, 4.5_f64));
        threads.chain(notes).find_map(|(column, row, points)| {
            let last_column = sheet.merges.iter().find(|m| (m.first_column, m.first_row) == (column, row)).map_or(column, |m| m.last_column);
            let (right, top) = (*xs.get(last_column as usize + 1)?, *ys.get(row as usize)?);
            let size = (points * ibis_doc_model::EMU_PER_POINT as f64) as i64;
            ((right - size..=right).contains(&x) && (top..=top + size).contains(&y)).then_some((column, row))
        })
    }

    pub fn cell_under(&self, position: Point<Pixels>) -> Option<(u32, u32)> {
        let (layout, (shape, sheet)) = self.sheet_layout_at(position).zip(self.current_sheet())?;
        let p = layout.to_emu(position);
        // (`SlideLayout::to_emu` turns a right to left sheet's x back: `mirror_span`.)
        sheet.cell_at_zoom(p.x - shape.frame.x, p.y - shape.frame.y, super::sheet_view::screen_zoom_for_scale(layout.scale))
    }

    /// Page break preview (Excel's 改ページ プレビュー): the cells outside
    /// the print area greyed and a blue line around it, in the slide's
    /// coordinates. Without a print area, the page the sheet prints is used.
    pub(crate) fn render_page_break_preview(&self, scale: f32, lines_layer: bool) -> Option<Div> {
        let (shape, sheet) = self.current_sheet()?;
        if !sheet.page_break_preview && !sheet.page_layout {
            return None;
        }
        // (The page layout view draws the pages themselves, where it can: page_layout.rs.)
        if self.page_layout_shown() {
            return None;
        }
        let layout_view = sheet.page_layout;
        let frame = shape.frame;
        let (x0, y0, x1, y1) = match sheet.print_area {
            Some(area) => {
                let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
                // Whole columns or rows (an open end) reach the grid's end.
                let at = |offsets: &[i64], i: u32| offsets[(i as usize).min(offsets.len() - 1)];
                (
                    frame.x + at(&xs, area.first_column),
                    frame.y + at(&ys, area.first_row),
                    frame.x + at(&xs, area.last_column.saturating_add(1)),
                    frame.y + at(&ys, area.last_row.saturating_add(1)),
                )
            }
            None => {
                // The page reaches what the sheet uses, which can be past its frame (a spill past the grid it was
                // read with): not cut at the frame.
                let page = self.presentation().size_of(self.slide());
                (frame.x, frame.y, page.width.max(frame.x), page.height.max(frame.y))
            }
        };
        let to_px = |emu: i64| emu as f32 * scale;
        let (fl, ft) = (to_px(frame.x), to_px(frame.y));
        let (pl, pt, pr, pb) = (to_px(x0), to_px(y0), to_px(x1), to_px(y1));
        let grey = rgba(OUTSIDE_PRINT_AREA);
        // Everything outside the page range is grey, to the end of the cells drawn (Excel greys the whole grid
        // past it): the bands to the right and below reach the slide's drawn edge (`render_slide`), which goes
        // past the sheet's frame and the page to fill the window.
        let band = |l: f32, t: f32| div().absolute().left(px(l)).top(px(t)).bg(grey);
        let shades = if layout_view || lines_layer { [None, None, None, None] } else { [
            (pt > ft).then(|| band(fl, ft).right_0().h(px(pt - ft))),
            Some(band(fl, pb.max(ft)).right_0().bottom_0()),
            (pl > fl && pb > pt).then(|| band(fl, pt.max(ft)).w(px(pl - fl)).h(px(pb - pt.max(ft)))),
            (pb > pt).then(|| band(pr, pt.max(ft)).right_0().h(px(pb - pt.max(ft)))),
        ] };
        let w = PRINT_AREA_LINE_WIDTH;
        // Where the pages break: a dashed blue line at an automatic break, a
        // solid one at a manual break, and the page's number in grey.
        // (The pages come from the exporter, which is not in every build: without it, no page lines.)
        #[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
        let (print_scale, pages): (f64, Vec<ibis_doc_model::EmuRect>) = {
            let worked = crate::export_hooks::preview_pages(self.presentation(), self.slide(), &self.resources);
            (worked.0, worked.1.clone())
        };
        #[cfg(not(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export")))]
        let (print_scale, pages): (f64, Vec<ibis_doc_model::EmuRect>) = (1.0, Vec::new());
        let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
        let manual_x: Vec<i64> = sheet.print.column_breaks.iter().filter_map(|b| xs.get(*b as usize)).map(|x| frame.x + x).collect();
        let manual_y: Vec<i64> = sheet.print.row_breaks.iter().filter_map(|b| ys.get(*b as usize)).map(|y| frame.y + y).collect();
        let blue = rgb(PRINT_AREA_LINE);
        // What is in the window, in the page's pixels (the slide's origin at the left top): only the pages that are seen are built (a sheet of 600 000 cells has about a thousand pages; the
        // window shows a few). With no layout yet (the window's size is not known), all are built.
        let visible = self.workspace_bounds.map(|ws| {
            let origin = self.workspace_content().map(|c| c.slide_origin).unwrap_or_default();
            let offset = self.workspace_scroll.offset();
            let (left, top) = (-(f32::from(offset.x) + f32::from(origin.x)), -(f32::from(offset.y) + f32::from(origin.y)));
            (left, top, left + f32::from(ws.size.width), top + f32::from(ws.size.height))
        });
        // A page's marks stay built a little past the window's edge (a mark that begins at the edge is not cut when it is scrolled in).
        const KEEP_PX: f32 = 100.0;
        let seen = |l: f32, t: f32, r: f32, b: f32| visible.is_none_or(|(vl, vt, vr, vb)| r >= vl - KEEP_PX && l <= vr + KEEP_PX && b >= vt - KEEP_PX && t <= vb + KEEP_PX);
        let mut lines: Vec<Div> = Vec::new();
        for page in pages.iter().filter(|_| lines_layer) {
            let (l, t, r, b) = (to_px(page.x), to_px(page.y), to_px(page.x + page.width), to_px(page.y + page.height));
            if !seen(l, t, r, b) {
                continue;
            }
            // The left and top edges (the previous page's right and bottom) that are not the area's start.
            if page.x > x0 {
                let line = div().absolute().left(px(l - 0.5)).top(px(t)).w(px(1.0)).h(px(b - t));
                lines.push(if manual_x.contains(&page.x) { line.w(px(2.0)).left(px(l - 1.0)).bg(blue) } else { line.border_l_1().border_dashed().border_color(blue) });
            }
            if page.y > y0 {
                let line = div().absolute().left(px(l)).top(px(t - 0.5)).w(px(r - l)).h(px(1.0));
                lines.push(if manual_y.contains(&page.y) { line.h(px(2.0)).top(px(t - 1.0)).bg(blue) } else { line.border_t_1().border_dashed().border_color(blue) });
            }
        }
        let mut built = super::export_hooks::PreviewBuilt { numbers: Vec::new(), lines: lines.len() };
        // The number's size follows the width of its own page (the page as drawn: a page cut by the sheet's edge or a manual break has a smaller number). Measured on this PC's Excel
        // (Microsoft 365, page break preview, 2026-12-02, #104): the label "1 ページ" is as wide as 0.279 to 0.288 of the page's width for A3, A4, A5, Letter, Legal, margins of 0.7 and
        // 1.5 inch and zoom 50, 70 and 100 %, and for the narrow second page of a sheet cut at the right edge (122 px of 432). Legal and Letter, equal in width, have the same number.
        // The label's font is not the cell's (Arial, Times New Roman, Normal 20 pt: the same number) and is MS Gothic-like: its ink is 4.0 em wide, so the em is NUMBER_EM_OF_PAGE_WIDTH.
        // Why Excel sizes it so is not known: a measured value the user allowed as an exception (2026-12-07, board d-104 answer A; docs/rule/measuredConstantsRule.md
        // "測った係数を使ってよい例外"). Only here; replace it when the rule is found.
        const NUMBER_EM_OF_PAGE_WIDTH: f32 = 0.0702;
        let numbers: Vec<Div> = pages.iter().enumerate().filter(|_| lines_layer).filter_map(|(i, page)| {
            let (l, t, r, b) = (to_px(page.x), to_px(page.y), to_px(page.x + page.width), to_px(page.y + page.height));
            if !seen(l, t, r, b) {
                return None;
            }
            let number_size = ((r - l) * NUMBER_EM_OF_PAGE_WIDTH).max(2.0);
            built.numbers.push(((r - l).round() as i32, (b - t).round() as i32, number_size));
            Some(div()
                .absolute()
                .left(px(l))
                .top(px(t))
                .w(px(r - l))
                .h(px(b - t))
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap().overflow_hidden().text_size(px(number_size))
                .text_color(rgba(0x80808060))
                .child(SharedString::from(crate::shell::i18n::format("xlsx.page-break-preview-page", &[("page", &(i + 1))])))
            )
        }).collect();
        if lines_layer {
            super::export_hooks::note_built(built);
        }
        // Page layout view: each page's printed area outlined, and the paper's
        // edge (the margins, which print at the print scale) around all of them.
        let mut frames: Vec<Div> = Vec::new();
        if layout_view && lines_layer && !pages.is_empty() {
            let grey = rgb(0x9a9a9a);
            for page in pages.iter() {
                let (l, t, r, b) = (to_px(page.x), to_px(page.y), to_px(page.x + page.width), to_px(page.y + page.height));
                frames.push(div().absolute().left(px(l)).top(px(t)).w(px(r - l)).h(px(b - t)).border_1().border_color(grey));
            }
            let [ml, mr, mt, mb] = sheet.print.margins;
            let k = 1.0 / print_scale.max(0.1);
            let l = pages.iter().map(|p| p.x).min().unwrap_or(0) as f64 - ml as f64 * k;
            let t = pages.iter().map(|p| p.y).min().unwrap_or(0) as f64 - mt as f64 * k;
            let r = pages.iter().map(|p| p.x + p.width).max().unwrap_or(0) as f64 + mr as f64 * k;
            let b = pages.iter().map(|p| p.y + p.height).max().unwrap_or(0) as f64 + mb as f64 * k;
            let (l, t, r, b) = (to_px(l as i64), to_px(t as i64), to_px(r as i64), to_px(b as i64));
            frames.push(div().absolute().left(px(l)).top(px(t)).w(px(r - l)).h(px(b - t)).border_1().border_dashed().border_color(grey));
        }
        let limited_box = crate::shell::settings_dialog::limited_grid()
            .then(|| super::limited_grid::limit_px(sheet, scale, Some(self.grid_caps())))
            .flatten();
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .map(|d| match limited_box {
                    Some((lw, lh)) => d.w(px(fl + lw)).h(px(ft + lh)).overflow_hidden(),
                    None => d.size_full(),
                })
                .children(shades.into_iter().flatten())
                .children(numbers)
                .children(lines)
                .children(frames)
                .when(pr > pl && pb > pt && !layout_view && !lines_layer, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(pl - w / 2.0))
                            .top(px(pt - w / 2.0))
                            .w(px(pr - pl + w))
                            .h(px(pb - pt + w))
                            .border(px(w))
                            .border_color(rgb(PRINT_AREA_LINE)),
                    )
                }),
        )
    }

    /// Stretch the selected range to the cell under `position` (the nearest
    /// cell at the sheet's edges).
    pub(crate) fn extend_cells_to(&mut self, position: Point<Pixels>) {
        let Some((layout, (shape, sheet))) = self.sheet_layout_at(position).zip(self.current_sheet()) else { return };
        let p = layout.to_emu(position);
        // Past the allocated grid the lines are the sheet's default size, as the view draws them, up to Excel's last.
        let clamp = |offsets: std::sync::Arc<[i64]>, v: i64, default: i64, max: u32| -> u32 {
            let allocated = offsets.len().saturating_sub(1);
            let last = *offsets.last().unwrap_or(&0);
            if v >= last && allocated > 0 {
                ((allocated as i64 + (v - last) / default.max(1)).min(max as i64 - 1)) as u32
            } else {
                (offsets.partition_point(|o| *o <= v).saturating_sub(1)).min(allocated.saturating_sub(1)) as u32
            }
        };
        let zoom = super::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (px_, py_) = (p.x - shape.frame.x, p.y - shape.frame.y);
        let (default_column, default_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let (cap_columns, cap_rows) = self.grid_caps();
        let mut column = clamp(xs.clone(), px_, default_column, cap_columns);
        let mut row = clamp(ys.clone(), py_, default_row, cap_rows);
        // Dragging the fill handle goes one way (`fill_direction`).
        if let Some(source) = self.sheet_state().and_then(|s| s.fill_source) {
            (column, row) = super::fill::fill_target(source, (column, row), (px_, py_), &xs, &ys, (default_column, default_row));
        }
        if let Some(drag) = self.sheet_state().and_then(|s| s.deselect_drag.clone()) {
            let deselect_rect = CellRange {
                first_row: drag.anchor.1.min(row),
                last_row: drag.anchor.1.max(row),
                first_column: drag.anchor.0.min(column),
                last_column: drag.anchor.0.max(column),
            };
            self.deselect_range(&drag.base_ranges, deselect_rect);
            return;
        }
        let anchor = self.current_cell();
        let was_kept = self.selected_ranges().len() > 1;
        if anchor == Some((column, row)) {
            let slide = self.current_slide;
            self.wb_mut().cell_ends.remove(&slide);
        } else {
            let slide = self.current_slide;
            self.wb_mut().cell_ends.insert(slide, (column, row));
        }
        self.extra_ranges_follow(was_kept);
    }

    /// Move the selection one cell (or past the merged range it is on),
    /// skipping hidden rows and columns and stopping at the sheet's edge.
    /// How many columns an arrow key (-1 left, 1 right) moves in this sheet: in a sheet that runs right to left the left arrow goes to the column of the greater number
    /// (`text_direction`).
    pub(crate) fn arrow_columns(&self, arrow: i32) -> i32 {
        let direction = ibis_office_base::text_direction::Direction::from_right_to_left(self.current_sheet().is_some_and(|(_, s)| s.right_to_left));
        direction.arrow_step(arrow)
    }

    pub(crate) fn move_cell(&mut self, dx: i32, dy: i32, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = self.sheet_state_mut().and_then(|s| s.panels.cells_dialog.as_mut()) {
            if dy > 0 {
                d.choice = (d.choice + 1).min(3);
                cx.notify();
                return;
            } else if dy < 0 {
                d.choice = d.choice.saturating_sub(1);
                cx.notify();
                return;
            }
        }
        if self.editing.is_none() && !self.selected_ids().is_empty(){let grid=self.current_sheet().map(|(shape,sheet)|(crate::shell::shape_nudge::GridLines::Listed(sheet.column_offsets().iter().map(|o|o+shape.frame.x).collect()),crate::shell::shape_nudge::GridLines::Listed(sheet.row_offsets().iter().map(|o|o+shape.frame.y).collect())));self.nudge_selected(crate::shell::shape_nudge::Screen::Workbook,dx as i64,dy as i64,crate::shell::shape_nudge::ArrowKeys::default(),grid,cx);return;}
        if self.editing.is_some() {
            return;
        }
        if dx==0 && self.cell_edit().is_some_and(|e|e.dragging_in_bar) && self.formula_edit_command(if dy<0{"up"}else{"down"},Modifiers::default(),cx){return;}
        // While typing: ← → move the caret in Edit mode; otherwise the entry is finished first.
        if self.cell_edit().is_some() {
            if dx==0 && self.completion_move(dy,cx){return;}
            if self.formula_reference_key(dx,dy,false,false,cx){return;}
            if dy == 0 && self.cell_caret(dx, cx) {
                return;
            }
            if dx == 0 && self.cell_caret_line(dy, false, cx) {
                return;
            }
            if dx == 0 && self.completion_move(dy, cx) {
                return;
            }
            // The arrows stop at the ends of a note's text.
            if self.note_edit().is_some() {
                return;
            }
            self.commit_cell_edit(cx);
            if self.cell_edit().is_some() { return; }
        }
        let (Some((_, sheet)), Some((column, row))) = (self.current_sheet(), self.current_cell()) else {
            return;
        };
        // From the selected cell (or its merged range), not the whole range.
        let range = sheet.merge_at(row, column).unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
        let (columns, rows) = (sheet.columns.clone(), sheet.rows.clone());
        let step = |at: u32, first: u32, last: u32, d: i32, sizes: &[i64], limit: u32| -> Option<u32> {
            if d == 0 {
                return Some(at);
            }
            let mut i = if d > 0 { last as i64 + 1 } else { first as i64 - 1 };
            while (0..limit as i64).contains(&i) {
                let is_hidden = (0..sizes.len() as i64).contains(&i) && sizes[i as usize] == 0;
                if !is_hidden {
                    break;
                }
                i += d.signum() as i64;
            }
            (0..limit as i64).contains(&i).then_some(i as u32)
        };
        let (cap_columns, cap_rows) = self.grid_caps();
        let next = step(column, range.first_column, range.last_column, dx, &columns, cap_columns)
            .zip(step(row, range.first_row, range.last_row, dy, &rows, cap_rows));
        let Some((column, row)) = next else { return };
        self.set_selection(Vec::new());
        self.set_cell(column, row);
        self.scroll_cell_into_view();
        cx.notify();
    }

    /// Tab: as → (after finishing the entry), remembering the column the
    /// Tabs began at for Enter.
    pub(crate) fn cell_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // K0228 T27: while a sheet popup (filter panel, pivot popup) is open, Tab moves focus among its controls instead of stepping cells behind it.
        if self.cell_edit().is_none()
            && self.sheet_state().is_some_and(|s| s.filter_panel.is_some() || s.panels.pivot_popup.is_some())
        {
            crate::shell::chrome::advance_tab_focus(false, window, cx);
            return;
        }
        // A note's box keeps its text (Esc or a click elsewhere leaves it).
        if self.note_edit().is_some() {
            return;
        }
        // The formula's list open: Tab puts in the item chosen.
        if self.completion_accept(cx) {
            return;
        }
        let Some((column, row)) = self.current_cell() else { return };
        let start = self.wb().tab_start.filter(|t| Some(t.1) == self.current_cell()).map_or(column, |t| t.0);
        // The bottom-right cell of a table (above its 集計行): Tab adds a row to the table and goes to its first cell (#303).
        let last_cell_of = self.current_sheet().and_then(|(_, sheet)| {
            let single = self.selected_ranges().len() <= 1 && self.selected_range().is_none_or(|r| r.first_row == r.last_row && r.first_column == r.last_column);
            sheet.tables.iter().position(|t| single && column == t.range.last_column && row == t.range.last_row - t.totals_rows && row >= t.range.first_row + t.header_rows)
        });
        self.commit_cell_edit(cx);
        if self.cell_edit().is_some() { return; }
        if let Some(index) = last_cell_of && !self.is_read_only() {
            let first = self.current_sheet().and_then(|(_, s)| s.tables.get(index).map(|t| t.range.first_column));
            if let Some(first) = first && self.append_table_rows(index, 1, false, cx) {
                self.set_selection(Vec::new());
                self.set_cell(first, row + 1);
                self.scroll_cell_into_view();
                let here = self.current_cell();
                self.wb_mut().tab_start = here.map(|h| (first, h));
                cx.notify();
                return;
            }
        }
        // The limited grid (#273, T94): Tab at its last cell goes on to the + after the last column (the keyboard's way to it; Enter or Space there adds a column).
        if crate::shell::settings_dialog::limited_grid() && self.grid_caps() == (column + 1, row + 1) {
            let focus = self.wb().grid_plus_focus[0].clone();
            focus.focus(window, cx);
            return cx.notify();
        }
        self.move_cell(1, 0, window, cx);
        let here = self.current_cell();
        self.wb_mut().tab_start = here.map(|h| (start, h));
    }

    /// Enter: down a row; after Tabs, back to the column they began at (Excel).
    pub(crate) fn cell_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // In a note's box Enter breaks the line.
        if self.note_edit().is_some() {
            self.cell_line_break(cx);
            return;
        }
        if self.sheet_state().is_some_and(|s| s.panels.cells_dialog.is_some()) {
            self.apply_cells_dialog(window, cx);
            return;
        }
        // A shape selected alone (white): Enter edits its text, all of it selected, as on the slide (GitHub issue #366 R7, T9).
        if self.editing.is_none()
            && let [shape] = self.selected_ids()[..]
            && self.slide().shape(shape).is_some_and(|s| matches!(crate::shell::shape_click::click_kind(s, false), crate::shell::shape_click::ClickKind::TextBox | crate::shell::shape_click::ClickKind::Shape))
        {
            self.begin_edit(shape, false, window, cx);
            if let Some(edit) = self.editing.as_mut() {
                edit.edit.anchor = 0;
            }
            cx.notify();
            return;
        }
        let tab = self.wb_mut().tab_start.take().filter(|t| Some(t.1) == self.current_cell());
        match tab {
            Some((start, (_, row))) => {
                self.commit_cell_edit(cx);
                if self.cell_edit().is_some() { return; }
                if row + 1 < self.grid_caps().1 {
                    self.set_selection(Vec::new());
                    self.set_cell(start, row + 1);
                    self.scroll_cell_into_view();
                }
                cx.notify();
            }
            None => {
                // Enter finishes typing and goes to the next cell (↓ in a cell of many lines would move the caret instead).
                if self.cell_edit().is_some() {
                    if self.accept_flash_fill_preview(cx) {
                        self.move_cell(0, 1, window, cx);
                        return;
                    }
                    self.commit_cell_edit(cx);
                    if self.cell_edit().is_some() {
                        return;
                    }
                }
                self.move_cell(0, 1, window, cx)
            }
        }
    }

    /// Shift+arrow: move the range's far corner (the one away from the
    /// selected cell) a cell, past hidden rows and columns, as Excel does.
    pub(crate) fn extend_cells(&mut self, dx: i32, dy: i32, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            return;
        }
        // A selected shape (not being edited) is resized by Shift and an arrow, as Excel does, not the range of cells (`shell::shape_nudge`).
        if !self.selected_ids().is_empty() {
            self.nudge_selected(crate::shell::shape_nudge::Screen::Workbook, dx as i64, dy as i64, crate::shell::shape_nudge::ArrowKeys { shift: true, ..Default::default() }, None, cx);
            return;
        }
        if dx==0 && self.cell_edit().is_some_and(|e|e.dragging_in_bar) && self.formula_edit_command(if dy<0{"up"}else{"down"},Modifiers{shift:true,..Default::default()},cx){return;}
        if self.formula_reference_key(dx,dy,true,false,cx){return;}
        // Typing in Edit mode: Shift+← → select text.
        if dy == 0 && self.cell_extend_selection(dx, cx) {
            return;
        }
        if dx == 0 && self.cell_caret_line(dy, true, cx) {
            return;
        }
        let (Some((_, sheet)), Some(range), Some((column, row))) = (self.current_sheet(), self.selected_range(), self.current_cell()) else {
            return;
        };
        // The far edge in each direction: the side of the range the selected cell is not on.
        // Use the stored `cell_ends` direction so a single-column/row selection that intersects a
        // merged cell extending left/up is not misclassified as extending backwards (K0266 T16).
        let stored_end = self.sheet_state().and_then(|s| s.cell_ends.get(&self.current_slide).copied()).unwrap_or((column, row));
        let far_column = match stored_end.0.cmp(&column) {
            std::cmp::Ordering::Less => range.first_column,
            std::cmp::Ordering::Greater => range.last_column,
            std::cmp::Ordering::Equal => {
                if dx < 0 {
                    range.first_column
                } else if dx > 0 {
                    range.last_column
                } else {
                    stored_end.0
                }
            }
        };
        let far_row = match stored_end.1.cmp(&row) {
            std::cmp::Ordering::Less => range.first_row,
            std::cmp::Ordering::Greater => range.last_row,
            std::cmp::Ordering::Equal => {
                if dy < 0 {
                    range.first_row
                } else if dy > 0 {
                    range.last_row
                } else {
                    stored_end.1
                }
            }
        };
        let prev_end = (far_column, far_row);
        let (whole_rows, whole_cols) = self.selection_whole_axes(sheet, range);
        let step = |at: u32, d: i32, sizes: &[i64], limit: u32| -> u32 {
            if d == 0 {
                return at;
            }
            let mut i = at as i64 + d as i64;
            while (0..limit as i64).contains(&i) {
                let is_hidden = (0..sizes.len() as i64).contains(&i) && sizes[i as usize] == 0;
                if !is_hidden {
                    break;
                }
                i += d.signum() as i64;
            }
            if (0..limit as i64).contains(&i) { i as u32 } else { at }
        };
        let (cap_columns, cap_rows) = self.grid_caps();
        // Whole-row selection already covers every column (sheet_extent), and whole-column selection
        // already covers every row: extending further past that axis is a no-op (K0266 R6).
        let next_col = if whole_rows && dx > 0 { far_column } else { step(far_column, dx, &sheet.columns, cap_columns) };
        let next_row = if whole_cols && dy > 0 { far_row } else { step(far_row, dy, &sheet.rows, cap_rows) };
        let end = (next_col, next_row);
        let was_kept = self.selected_ranges().len() > 1;
        if end == (column, row) {
            let slide = self.current_slide;
            self.wb_mut().cell_ends.remove(&slide);
        } else {
            let slide = self.current_slide;
            self.wb_mut().cell_ends.insert(slide, end);
        }
        self.extra_ranges_follow(was_kept);
        self.scroll_selection_end_into_view_for_extension(prev_end, end);
        cx.notify();
    }

    /// Select a cell of the current worksheet (its merged range's top-left
    /// cell if it is merged).
    pub fn set_cell(&mut self, column: u32, row: u32) {
        let Some((_, sheet)) = self.current_sheet() else { return };
        let cell = sheet.merge_at(row, column).map_or((column, row), |m| (m.first_column, m.first_row));
        let slide = self.current_slide;
        self.wb_mut().cells.insert(slide, cell);
        let slide = self.current_slide;
        self.wb_mut().cell_ends.remove(&slide);
    }

    /// Scroll the workspace so the selected cell is in view, clear of the headers.
    pub(crate) fn scroll_cell_into_view(&mut self) {
        self.scroll_range_into_view(false);
    }

    /// Workspace-relative anchor for non-pointer zoom on a worksheet (`#470`, Excel 365 C1-C4/F1-F2):
    /// anchors each unfrozen axis on the active cell when it is currently inside the visible
    /// unfrozen cell area, and leaves frozen axes at the workspace center so zooming with a
    /// frozen active cell does not disturb the unfrozen scroll position.
    pub(crate) fn sheet_zoom_anchor(&self, ws: Bounds<Pixels>) -> Option<Point<Pixels>> {
        let (col, row) = self.current_cell()?;
        let (_, sheet) = self.current_sheet()?;
        let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let cell_pt = self.cell_center(col, row)?;
        let (ws_l, ws_t) = (f32::from(ws.origin.x), f32::from(ws.origin.y));
        let (ws_w, ws_h) = (f32::from(ws.size.width), f32::from(ws.size.height));
        let (head_w, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
        let head_h = if sheet.headings { crate::shell::sheet_metrics::column_header_height(sheet) } else { 0.0 };
        let (split_x, split_y) = self.workspace_content().and_then(|c| self.frozen_split(c)).unwrap_or((None, None));
        let (vis_l, vis_r) = if sheet.right_to_left {
            (head_w, split_x.unwrap_or(ws_w - room_right))
        } else {
            (split_x.unwrap_or(head_w), ws_w - room_right)
        };
        let vis_t = split_y.unwrap_or(head_h);
        let vis_b = ws_h;

        let cx = f32::from(cell_pt.x) - ws_l;
        let cy = f32::from(cell_pt.y) - ws_t;
        let use_x = col >= frozen_cols && !sheet.right_to_left && cx >= vis_l && cx <= vis_r;
        let use_y = row >= frozen_rows && cy >= vis_t && cy <= vis_b;
        if !use_x && !use_y {
            return None;
        }
        Some(point(
            px(if use_x { cx } else { ws_w * 0.5 }),
            px(if use_y { cy } else { ws_h * 0.5 }),
        ))
    }

    /// After a non-pointer zoom on a worksheet (`#470`), guarantee the active cell (or its
    /// merged range) is inside the visible cell area on every unfrozen axis, without moving
    /// unfrozen scroll when the active cell sits in a frozen pane (Excel 365 C2/C3/F1/F2).
    pub(crate) fn ensure_active_cell_visible_after_zoom(&mut self) {
        let Some((col, row)) = self.current_cell() else { return };
        let Some((_, sheet)) = self.current_sheet() else { return };
        let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let scroll_x = col >= frozen_cols;
        let scroll_y = row >= frozen_rows;
        if !scroll_x && !scroll_y {
            return;
        }
        let range = sheet.merge_at(row, col).unwrap_or(CellRange {
            first_row: row,
            last_row: row,
            first_column: col,
            last_column: col,
        });
        self.scroll_given_range_into_view_axes(range, false, scroll_x, scroll_y);
    }

    /// The window's zoom was set: the sheet shown keeps it (the file's `sheetView/@zoomScale`; 100% is not written).
    pub(crate) fn keep_sheet_zoom(&mut self, zoom: Option<f32>) {
        if self.sheet_state().is_some() {
            if let Some((_, sheet)) = self.current_sheet() {
                let percent = zoom.map(|z| (z * 100.0).round() as u16).filter(|&z| z != 100);
                if sheet.zoom != percent {
                    let slide = self.current_slide;
                    // A zoom is not a change of the workbook for Excel (its Saved stays true, measured on Windows, #291 W1): `Command::is_view_only` (the document stays clean, no undo step).
                    let _ = self.document.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetZoom { sheet: slide, zoom: percent })]);
                }
            }
        }
    }

    /// The model has changed under the window (an undo, a redo, another window of the same workbook): the window's
    /// zoom is the zoom of the sheet shown.
    pub(crate) fn sync_sheet_zoom(&mut self) {
        if self.sheet_state().is_some() {
            if let Some((_, sheet)) = self.current_sheet() {
                let sheet_zoom_val = sheet.zoom.map(|z| z as f32 / 100.0).unwrap_or(1.0);
                self.zoom = Some(sheet_zoom_val);
            }
        }
    }

    /// Excel: Zoom to selection (表示 > 選択範囲に合わせて拡大/縮小).
    /// Fits the currently selected cell range into the workspace, and scrolls it into view.
    pub fn zoom_to_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((_, sheet)), Some(range)) = (self.current_sheet(), self.selected_range()) else { return };
        let xs = sheet.column_offsets();
        let ys = sheet.row_offsets();
        let first_col = range.first_column as usize;
        let last_col = (range.last_column + 1) as usize;
        let first_row = range.first_row as usize;
        let last_row = (range.last_row + 1) as usize;
        let width_emu = if last_col < xs.len() && first_col < xs.len() {
            xs[last_col] - xs[first_col]
        } else if first_col < xs.len() {
            *xs.last().unwrap_or(&0) - xs[first_col]
        } else {
            0
        };
        let height_emu = if last_row < ys.len() && first_row < ys.len() {
            ys[last_row] - ys[first_row]
        } else if first_row < ys.len() {
            *ys.last().unwrap_or(&0) - ys[first_row]
        } else {
            0
        };
        if width_emu <= 0 || height_emu <= 0 {
            return;
        }

        // Available area inside workspace (excluding row/column headers and margins)
        let avail_w = self.workspace_bounds.map_or(800.0, |ws| f32::from(ws.size.width) - 60.0).max(100.0);
        let avail_h = self.workspace_bounds.map_or(600.0, |ws| f32::from(ws.size.height) - 50.0).max(100.0);
        let scale_100 = self.px_per_inch_at_100() / ibis_doc_model::EMU_PER_INCH as f32;
        let px_at_100_w = width_emu as f32 * scale_100;
        let px_at_100_h = height_emu as f32 * scale_100;
        let zoom_w = avail_w / px_at_100_w;
        let zoom_h = avail_h / px_at_100_h;
        let zoom = zoom_w.min(zoom_h).clamp(crate::shell::editor::MIN_ZOOM, crate::shell::editor::MAX_ZOOM);

        self.set_zoom(Some(zoom), window, cx);
        self.scroll_range_into_view(true);
        cx.notify();
    }

    /// Scroll the workspace so the selected range is in view, clear of the
    /// headers: as little as it takes, or (`top_left`, as Excel's ジャンプ
    /// and name box do) on each axis it is not in view, with the range at
    /// the view's top or left, past frozen panes.
    pub fn scroll_range_into_view(&mut self, top_left: bool) {
        let Some(range) = self.selected_range() else { return };
        self.scroll_given_range_into_view(range, top_left);
    }

    /// Whether `range` covers whole rows (all columns of `sheet_extent`) and/or whole columns (all rows of `sheet_extent`) (K0266).
    pub(crate) fn selection_whole_axes(&self, sheet: &ibis_doc_model::Sheet, range: CellRange) -> (bool, bool) {
        let (extent_columns, extent_rows) = self.sheet_extent(sheet);
        let whole_rows = range.first_column == 0 && range.last_column.saturating_add(1) >= extent_columns;
        let whole_cols = range.first_row == 0 && range.last_row.saturating_add(1) >= extent_rows;
        (whole_rows, whole_cols)
    }

    /// Scroll the workspace so the end of the selection that moves (the cell opposite the selected cell, which
    /// Shift+arrows, Shift+Ctrl+arrows, Shift+PageUp/Down, Shift+Home/End and a drag move) is in view, as Excel does.
    /// Following the whole selected range instead stops following when the range is wider than the view: the
    /// range's far edge is never reached by the scrolling, which keeps the range's start in view. Without an
    /// extended selection this is the selected cell.
    pub(crate) fn scroll_selection_end_into_view(&mut self) {
        self.scroll_selection_end_into_view_axes(true, true);
    }

    /// Single entry point for scrolling after keyboard selection extensions (`Shift+arrow`, `Shift+PageUp/Down`,
    /// `Ctrl+Shift+arrow`, K0266): skips scrolling when the moving end did not change, locks horizontal scroll
    /// while whole rows are selected, and locks vertical scroll while whole columns are selected.
    pub(crate) fn scroll_selection_end_into_view_for_extension(&mut self, prev_end: (u32, u32), new_end: (u32, u32)) {
        if new_end == prev_end {
            return;
        }
        let (whole_rows, whole_cols) = self
            .current_sheet()
            .zip(self.selected_range())
            .map(|((_, sheet), range)| self.selection_whole_axes(sheet, range))
            .unwrap_or((false, false));
        self.scroll_selection_end_into_view_axes(!whole_rows, !whole_cols);
    }

    pub(crate) fn scroll_selection_end_into_view_axes(&mut self, scroll_x: bool, scroll_y: bool) {
        if !scroll_x && !scroll_y {
            return;
        }
        let Some((column, row)) = self.sheet_state().and_then(|s| s.cell_ends.get(&self.current_slide).copied()).or_else(|| self.current_cell()) else { return };
        let Some((_, sheet)) = self.current_sheet() else { return };
        // The end cell may be in a merged range: all of it comes into view.
        let range = sheet.merge_at(row, column).unwrap_or(CellRange { first_row: row, last_row: row, first_column: column, last_column: column });
        self.scroll_given_range_into_view_axes(range, false, scroll_x, scroll_y);
    }

    pub(crate) fn scroll_given_range_into_view(&mut self, range: CellRange, top_left: bool) {
        self.scroll_given_range_into_view_axes(range, top_left, true, true);
    }

    pub(crate) fn scroll_given_range_into_view_axes(&mut self, range: CellRange, top_left: bool, scroll_x: bool, scroll_y: bool) {
        if !scroll_x && !scroll_y {
            return;
        }
        if self.page_layout_shown() {
            self.page_layout_scroll_into_view();
            return;
        }
        let (Some(content), Some(ws), Some((shape, sheet))) =
            (self.workspace_content(), self.workspace_bounds, self.current_sheet())
        else {
            return;
        };
        let scale = content.scale;
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (frozen_columns, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let (split_x, split_y) = self.frozen_split(content).unwrap_or((None, None));
        let split_panes = self.split_panes();
        // The room the row headers take at the left, and at the right (a right to left sheet's): the cells scroll between them.
        let (head_w, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
        let head_h = if sheet.headings { crate::shell::sheet_metrics::column_header_height(sheet) } else { 0.0 };
        let default_column = sheet.zoomed_default_column(zoom);
        let default_row = sheet.zoomed_default_row(zoom);
        let frame_x = shape.frame.x;
        let frame_y = shape.frame.y;
        let at_x = |offsets: &[i64], i: u32| {
            let len = offsets.len();
            if (i as usize) < len {
                offsets[i as usize]
            } else {
                let last = offsets.last().copied().unwrap_or(0);
                last + (i as usize - (len - 1)) as i64 * default_column
            }
        };
        let at_y = |offsets: &[i64], i: u32| {
            let len = offsets.len();
            if (i as usize) < len {
                offsets[i as usize]
            } else {
                let last = offsets.last().copied().unwrap_or(0);
                last + (i as usize - (len - 1)) as i64 * default_row
            }
        };
        let span = |origin: Pixels, frame: i64, offsets: &[i64], first: u32, last: u32, is_y: bool| {
            let (f, l) = if is_y { (at_y(offsets, first), at_y(offsets, last + 1)) } else { (at_x(offsets, first), at_x(offsets, last + 1)) };
            let start = f32::from(origin) + (frame + f) as f32 * scale;
            let end = f32::from(origin) + (frame + l) as f32 * scale;
            (start, end)
        };
        // `visible` is the scrolled-away amount; the view shows content from
        // `visible + head` to `visible + view`.
        let axis = |visible: f32, (start, end): (f32, f32), head: f32, view: f32, content: f32| {
            let visible = if start - head < visible {
                start - head
            } else if end > visible + view - SCROLLBAR_ROOM && top_left {
                start - head
            } else if end > visible + view - SCROLLBAR_ROOM {
                (end - view + SCROLLBAR_ROOM).min(start - head)
            } else {
                visible
            };
            -visible.clamp(0.0, (content - view).max(0.0))
        };
        let offset = self.workspace_scroll.offset();
        let (start_x, end_x) = span(content.slide_origin.x, frame_x, &xs, range.first_column, range.last_column, false);
        // A right to left sheet's columns are turned over in its width (`sheet_view::canvas_size`): the range is as far from the right end as it is from the left in the layout.
        let direction = ibis_office_base::text_direction::Direction::from_right_to_left(sheet.right_to_left);
        let (start_x, end_x) = if direction.is_right_to_left() {
            let left = f32::from(content.slide_origin.x) + frame_x as f32 * scale;
            let width = super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0;
            let turned = |v: f32| left + direction.x(v - left, width);
            (turned(end_x), turned(start_x))
        } else {
            (start_x, end_x)
        };
        let (start_y, end_y) = span(content.slide_origin.y, frame_y, &ys, range.first_row, range.last_row, true);

        if let Some(mut panes) = split_panes {
            let mut ws_x = f32::from(offset.x);
            let mut ws_y = f32::from(offset.y);
            let ws_w = f32::from(ws.size.width) - room_right;
            let ws_h = f32::from(ws.size.height);
            let content_w = f32::from(content.size.width) - room_right;
            let content_h = f32::from(content.size.height);
            let main_axis = |cur_shift: f32, (start, end): (f32, f32), split: f32, head: f32, view: f32, content_sz: f32| -> (f32, f32) {
                let max_lead = (split - head).max(0.0);
                let min_shift = -(content_sz - view).max(0.0);
                let next_shift = if start + cur_shift < split {
                    split - start
                } else if end + cur_shift > view - SCROLLBAR_ROOM && top_left {
                    split - start
                } else if end + cur_shift > view - SCROLLBAR_ROOM {
                    (view - SCROLLBAR_ROOM - end).max(split - start)
                } else {
                    cur_shift
                }
                .clamp(min_shift, max_lead);
                (next_shift.min(0.0), next_shift.max(0.0))
            };
            if top_left {
                if scroll_x {
                    panes.main_lead.x = px(0.0);
                    if let Some(sx) = split_x {
                        panes.shift.x = px(axis(-f32::from(panes.shift.x), (start_x, end_x), head_w, sx, content_w));
                    }
                    let head_x = if range.last_column < panes.at.0 { head_w } else { split_x.unwrap_or(head_w) };
                    ws_x = axis(-ws_x, (start_x, end_x), head_x, ws_w, content_w);
                }
                if scroll_y {
                    panes.main_lead.y = px(0.0);
                    if let Some(sy) = split_y {
                        panes.shift.y = px(axis(-f32::from(panes.shift.y), (start_y, end_y), head_h, sy, content_h));
                    }
                    let head_y = if range.last_row < panes.at.1 { head_h } else { split_y.unwrap_or(head_h) };
                    ws_y = axis(-ws_y, (start_y, end_y), head_y, ws_h, content_h);
                }
            } else {
                if scroll_x {
                    if let Some(sx) = split_x {
                        if !panes.active_pane.0 {
                            panes.shift.x = px(axis(-f32::from(panes.shift.x), (start_x, end_x), head_w, sx, content_w));
                        } else {
                            let (wx, lx) = main_axis(ws_x + f32::from(panes.main_lead.x), (start_x, end_x), sx, head_w, ws_w, content_w);
                            ws_x = wx;
                            panes.main_lead.x = px(lx);
                        }
                    } else {
                        ws_x = axis(-ws_x, (start_x, end_x), head_w, ws_w, content_w);
                    }
                }

                if scroll_y {
                    if let Some(sy) = split_y {
                        if !panes.active_pane.1 {
                            panes.shift.y = px(axis(-f32::from(panes.shift.y), (start_y, end_y), head_h, sy, content_h));
                        } else {
                            let (wy, ly) = main_axis(ws_y + f32::from(panes.main_lead.y), (start_y, end_y), sy, head_h, ws_h, content_h);
                            ws_y = wy;
                            panes.main_lead.y = px(ly);
                        }
                    } else {
                        ws_y = axis(-ws_y, (start_y, end_y), head_h, ws_h, content_h);
                    }
                }
            }
            let slide = self.current_slide;
            self.wb_mut().panels.splits.insert(slide, panes);
            self.workspace_scroll.set_offset(point(px(ws_x), px(ws_y)));
            return;
        }

        let x = if !scroll_x || range.last_column < frozen_columns {
            f32::from(offset.x)
        } else {
            // The cells scroll between the row headers and the frozen columns (at the left of the headers' side, and the right of a sheet that runs right to left).
            let (head, view) = if sheet.right_to_left { (head_w, split_x.unwrap_or(f32::from(ws.size.width) - room_right)) } else { (split_x.unwrap_or(head_w), f32::from(ws.size.width) - room_right) };
            axis(-f32::from(offset.x), (start_x, end_x), head, view, f32::from(content.size.width) - room_right)
        };
        let y = if !scroll_y || range.last_row < frozen_rows {
            f32::from(offset.y)
        } else {
            let head = split_y.unwrap_or(head_h);
            axis(-f32::from(offset.y), (start_y, end_y), head, f32::from(ws.size.height), f32::from(content.size.height))
        };
        self.workspace_scroll.set_offset(point(px(x), px(y)));
    }

    /// Maximum height (in pixels) the cell-edit box of a cell may grow to (GitHub issue #105): the main view, the area of the
    /// cells, from under the column headers (and the frozen rows when the cell scrolls under them) down to the bottom of the
    /// sheet view (the top of the sheet tab bar). A box that would hang below it is brought up by scrolling the sheet
    /// (`fit_cell_editor_scroll`); the cell of a frozen row does not scroll, so its box has only what is below the cell. At least
    /// the cell's own height (`ey1 - ey0`).
    pub(crate) fn max_edit_box_height_px(&self, row: u32, column: u32, ey0: f32, ey1: f32, px_per_point: f32) -> f32 {
        let cell_h = (ey1 - ey0).max(1.0);
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else {
            return (409.5 * px_per_point).max(cell_h);
        };
        let view_h = f32::from(ws.size.height) - SCROLLBAR_ROOM - 2.0;
        if self.cell_editor_scrolls(row, column) {
            return (view_h - self.cell_editor_clip(content, row, column).1).max(cell_h);
        }
        let cell_top_in_ws = f32::from(content.slide_origin.y) + ey0 + f32::from(self.pane_shift().y);
        (view_h - cell_top_in_ws).max(cell_h)
    }

    /// Whether the cell's row scrolls with the sheet (it is not in the frozen or split rows at the top).
    fn cell_editor_scrolls(&self, row: u32, column: u32) -> bool {
        let Some((_, sheet)) = self.current_sheet() else { return true };
        let (_, rows) = sheet.frozen.or_else(|| self.split_panes().map(|p| p.at)).unwrap_or((0, 0));
        let first_row = sheet.merge_at(row, column).map_or(row, |m| m.first_row);
        first_row >= rows
    }

    /// Scroll the sheet up so that the box of the cell being edited, `box_h` high with its top at `box_top` in the
    /// workspace, does not go below the bottom of the sheet view (GitHub issue #105). It does so once for each height of the
    /// box (not on every paint), so the wheel can still move the sheet while a box is open.
    fn fit_cell_editor_scroll(&self, e: &super::cell_edit::CellEdit, box_top: f32, box_h: f32) -> bool {
        let Some(ws) = self.workspace_bounds else { return false };
        if !self.cell_editor_scrolls(e.row, e.column) {
            return false;
        }
        let key = (box_h * 2.0) as i64;
        if e.fitted_height.get() == Some(key) {
            return false;
        }
        e.fitted_height.set(Some(key));
        let over = box_top + box_h - (f32::from(ws.size.height) - SCROLLBAR_ROOM - 2.0);
        if over <= 0.0 {
            return false;
        }
        let offset = self.workspace_scroll.offset();
        self.workspace_scroll.set_offset(point(offset.x, offset.y - px(over)));
        true
    }

    /// Scroll horizontally so a span of `width_px` starting at `first_column`'s left edge is in view: if it fits
    /// within the viewport width (past the row header / frozen columns), scroll right minimally so its right edge is
    /// visible; if it is wider than the viewport width, align `first_column`'s left edge with the row header's right edge.
    pub(crate) fn scroll_span_horizontally_into_view(&self, first_column: u32, width_px: f32) {
        if self.page_layout_shown() {
            return;
        }
        let (Some(content), Some(ws), Some((shape, sheet))) =
            (self.workspace_content(), self.workspace_bounds, self.current_sheet())
        else {
            return;
        };
        let (frozen_columns, _) = sheet.frozen.unwrap_or((0, 0));
        if first_column < frozen_columns {
            return;
        }
        let scale = content.scale;
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let xs = sheet.zoomed_column_offsets(zoom);
        let z_def_col = sheet.zoomed_default_column(zoom);
        let col_x = if (first_column as usize) < xs.len() {
            xs[first_column as usize]
        } else {
            let last = xs.last().copied().unwrap_or(0);
            last + (first_column as usize - xs.len().saturating_sub(1)) as i64 * z_def_col
        };
        let start = f32::from(content.slide_origin.x) + (shape.frame.x + col_x) as f32 * scale;
        let end = start + width_px;
        // A right to left sheet's columns are turned over in its width (`sheet_view::canvas_size`): the span is as far from the right end as it is from the left in the layout.
        let (start, end) = if sheet.right_to_left {
            let left = f32::from(content.slide_origin.x) + shape.frame.x as f32 * scale;
            let width = super::sheet_view::canvas_size(sheet, shape.frame, scale, &self.resources).0;
            let direction = ibis_office_base::text_direction::Direction::RightToLeft;
            let turned = |v: f32| left + direction.x(v - left, width);
            (turned(end), turned(start))
        } else {
            (start, end)
        };
        let (split_x, _) = self.frozen_split(content).unwrap_or((None, None));
        let (room_left, room_right) = crate::shell::sheet_metrics::row_header_room(sheet);
        let (head, view) = if sheet.right_to_left { (room_left, split_x.unwrap_or(f32::from(ws.size.width) - room_right)) } else { (split_x.unwrap_or(room_left), f32::from(ws.size.width) - room_right) };
        let right_limit = (view - SCROLLBAR_ROOM).max(head);
        let avail_w = (right_limit - head).max(0.0);
        let offset = self.workspace_scroll.offset();
        let mut visible = -f32::from(offset.x);
        if width_px > avail_w {
            // Wider than the view: the first column's edge (the right one in a right to left sheet) is put at the header's side.
            visible = if sheet.right_to_left { end - right_limit } else { start - head };
        } else if start - head < visible {
            visible = start - head;
        } else if end > visible + right_limit {
            visible = end - right_limit;
        }
        self.workspace_scroll.set_offset(point(px(-visible.max(0.0)), offset.y));
    }

    /// After auto-fitting columns `first..=last`, scroll horizontally so the fitted span is in view (or aligned at
    /// the row header's right edge when wider than the viewport).
    pub(crate) fn scroll_columns_horizontally_into_view(&self, first: u32, last: u32) {
        let (Some(content), Some((_, sheet))) = (self.workspace_content(), self.current_sheet()) else { return };
        let zoom = super::sheet_view::screen_zoom_for_scale(content.scale);
        let xs = sheet.zoomed_column_offsets(zoom);
        let z_def_col = sheet.zoomed_default_column(zoom);
        let at_x = |i: u32| {
            if (i as usize) < xs.len() {
                xs[i as usize]
            } else {
                let end = xs.last().copied().unwrap_or(0);
                end + (i as usize - xs.len().saturating_sub(1)) as i64 * z_def_col
            }
        };
        let width_px = (at_x(last + 1) - at_x(first)).max(0) as f32 * content.scale;
        self.scroll_span_horizontally_into_view(first, width_px);
    }
}

/// The name box and the ジャンプ dialog, where a cell reference is typed to
/// select it, as in Excel.
pub struct CellJump {
    /// The name box, at the left of the formula bar.
    pub name_box: Entity<InputState>,
    /// What the name box was last set to show (the selection), so it is set
    /// again only when that changes.
    name_box_shown: String,
    /// Where the name box was drawn last (a finger on it is going to type: the soft keyboard the ⌄ closed comes back, `tap_on_text_field`).
    pub(crate) name_box_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The press under way put the keys in the name box: its release
    /// selects the reference, to be typed over, as in Excel (after the
    /// press has put the caret where it was).
    select_on_release: bool,
    /// The name box dropdown menu is open.
    /// The 参照先 field of the ジャンプ dialog.
    goto_input: Entity<InputState>,
    /// The ジャンプ dialog is open.
    pub(crate) goto_open: bool,
    /// Why the dialog's reference was not taken, shown in it.
    goto_error: Option<SharedString>,
    /// A jump was made before the workspace was laid out: its range is to
    /// be scrolled into view once it is.
    pub(crate) pending_scroll: bool,
    /// History of jump references (cells, ranges, names).
    pub(crate) goto_history: Vec<String>,
    /// The name field over a sheet tab being renamed (a double-click on
    /// the tab, or シートの名前を変更).
    pub(crate) tab_rename: Entity<InputState>,
    /// The sheet being renamed.
    pub(crate) renaming: Option<SlideId>,
    _subscriptions: [Subscription; 3],
}

impl CellJump {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<BaseEditor>) -> Self {
        let name_box = cx.new(|cx| InputState::new(window, cx));
        let goto_input = cx.new(|cx| InputState::new(window, cx));
        let name_box_subscription = cx.subscribe_in(&name_box, window, |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let text = input.read(cx).value().to_string();
                if this.go_to_reference(&text, window, cx) {
                    this.focus_handle.focus(window, cx);
                } else if super::names::valid_name(text.trim()) && this.name_selection(text.trim(), cx) {
                    // A new name for the selected range, as in Excel.
                    this.focus_handle.focus(window, cx);
                } else {
                    // As after Excel's error: the reference, selected, to be put right.
                    this.status = Some(crate::shell::i18n::format("_xlsx.invalid-reference-text", &[("text", &text.trim())]).into());
                    input.update(cx, |input, cx| input.select_all(window, cx));
                    cx.notify();
                }
            }
            _ => {}
        });
        let goto_subscription = cx.subscribe_in(&goto_input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.confirm_goto(window, cx);
            }
        });
        let tab_rename = cx.new(|cx| InputState::new(window, cx));
        let rename_subscription = cx.subscribe_in(&tab_rename, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.confirm_sheet_rename(window, cx),
            _ => {}
        });
        Self {
            name_box,
            name_box_shown: String::new(),
            name_box_bounds: Default::default(),
            select_on_release: false,
            goto_input,
            goto_open: false,
            goto_error: None,
            pending_scroll: false,
            goto_history: Vec::new(),
            tab_rename,
            renaming: None,
            _subscriptions: [name_box_subscription, goto_subscription, rename_subscription],
        }
    }
}

/// A place typed in the name box or the ジャンプ dialog: cells or a name, on
/// the sheet named or (`None`) the current one.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub(crate) sheet: Option<String>,
    pub(crate) target: Target,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    /// A cell or a range, 0-based; whole columns or rows reach [`OPEN_END`].
    Cells(CellRange),
    /// A defined name, such as `Print_Area`.
    Name(String),
}

/// The far end of whole columns or rows (`A:C`, `3:5`), before it is cut
/// to the sheet's grid.
pub(crate) const OPEN_END: u32 = u32::MAX;
/// Excel's limits: columns A to XFD, rows 1 to 1,048,576.
pub(crate) const MAX_COLUMNS: u32 = 16_384;
pub(crate) const MAX_ROWS: u32 = 1_048_576;

/// Read a reference as Excel's name box does: `B12`, `$B$12`, `b12`,
/// `A1:C5`, `A:C`, `3:5`, `Sheet2!A1`, `'Sheet name'!A1` (a `'` in the
/// name doubled) or a name. `None` if it is none of these.
pub(crate) fn parse_reference(text: &str) -> Option<Reference> {
    let text = text.trim();
    let (sheet, rest) = if let Some(quoted) = text.strip_prefix('\'') {
        // Up to the closing quote; `''` stands for one.
        let mut name = String::new();
        let mut chars = quoted.char_indices().peekable();
        let rest = loop {
            match chars.next()? {
                (_, '\'') if chars.peek().is_some_and(|(_, c)| *c == '\'') => {
                    chars.next();
                    name.push('\'');
                }
                (i, '\'') => break &quoted[i + 1..],
                (_, c) => name.push(c),
            }
        };
        (Some(name), rest.strip_prefix('!')?)
    } else if let Some((name, rest)) = text.rsplit_once('!') {
        (Some(name.to_string()), rest)
    } else {
        (None, text)
    };
    if sheet.as_deref().is_some_and(str::is_empty) {
        return None;
    }
    let target = match parse_cells(rest) {
        Some(range) => Target::Cells(range),
        None if is_name(rest) => Target::Name(rest.to_string()),
        None => return None,
    };
    Some(Reference { sheet, target })
}

/// One end of a range: a cell (`B12`), a whole column (`B`) or a whole row
/// (`12`), 0-based.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RangeEnd {
    Cell(u32, u32),
    Column(u32),
    Row(u32),
}

/// `B12`, `$B$12`, `b12`, `B` or `12`, within Excel's limits.
fn parse_range_end(text: &str) -> Option<RangeEnd> {
    let text = text.strip_prefix('$').unwrap_or(text);
    let split = text.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(text.len());
    let (letters, digits) = text.split_at(split);
    let digits = if letters.is_empty() { digits } else { digits.strip_prefix('$').unwrap_or(digits) };
    if !digits.bytes().all(|b| b.is_ascii_digit()) || letters.len() > 3 {
        return None;
    }
    let column = letters.bytes().fold(0, |n, b| n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1));
    if column > MAX_COLUMNS {
        return None;
    }
    let row = match digits {
        "" => 0,
        _ => digits.parse::<u32>().ok().filter(|r| (1..=MAX_ROWS).contains(r))?,
    };
    match (column, row) {
        (0, 0) => None,
        (0, row) => Some(RangeEnd::Row(row - 1)),
        (column, 0) => Some(RangeEnd::Column(column - 1)),
        (column, row) => Some(RangeEnd::Cell(column - 1, row - 1)),
    }
}

/// A cell or a range of cells, columns or rows.
fn parse_cells(text: &str) -> Option<CellRange> {
    let mut ends = text.split(':');
    let first = parse_range_end(ends.next()?)?;
    let second = ends.next().map(parse_range_end);
    if ends.next().is_some() {
        return None;
    }
    let range = |c0: u32, r0: u32, c1: u32, r1: u32| CellRange {
        first_row: r0.min(r1),
        first_column: c0.min(c1),
        last_row: r0.max(r1),
        last_column: c0.max(c1),
    };
    match (first, second) {
        (RangeEnd::Cell(c, r), None) => Some(range(c, r, c, r)),
        (RangeEnd::Cell(c0, r0), Some(Some(RangeEnd::Cell(c1, r1)))) => Some(range(c0, r0, c1, r1)),
        (RangeEnd::Column(c0), Some(Some(RangeEnd::Column(c1)))) => Some(range(c0, 0, c1, OPEN_END)),
        (RangeEnd::Row(r0), Some(Some(RangeEnd::Row(r1)))) => Some(range(0, r0, OPEN_END, r1)),
        _ => None,
    }
}

/// Whether `text` can be a defined name: a letter, `_` or `\` and then
/// letters, digits, `_` and `.`.
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '\\')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}

/// The print area's name, as the name box takes it (Excel keeps it as
/// `_xlnm.Print_Area`).
fn is_print_area(name: &str) -> bool {
    name.eq_ignore_ascii_case("Print_Area") || name.eq_ignore_ascii_case("_xlnm.Print_Area")
}

/// A range as the name box shows it: `B12`, or `A1:C5`.
fn range_name(range: CellRange) -> String {
    let first = cell_name(range.first_column, range.first_row);
    if range.first_column == range.last_column && range.first_row == range.last_row {
        first
    } else {
        format!("{first}:{}", cell_name(range.last_column, range.last_row))
    }
}

/// Where Ctrl+arrow goes along a row or column, from `at` a step `d` (±1)
/// at a time over `sizes` (0 for a hidden row or column), as Excel does:
/// from a filled cell with a filled one next to it, to the last filled one
/// before an empty one; otherwise to the next filled one, or the edge.
pub(crate) fn data_edge(at: u32, d: i32, sizes: &[i64], filled: impl Fn(u32) -> bool) -> u32 {
    let next = |i: u32| {
        let mut i = i as i64 + d as i64;
        while (0..sizes.len() as i64).contains(&i) && sizes[i as usize] == 0 {
            i += d as i64;
        }
        (0..sizes.len() as i64).contains(&i).then_some(i as u32)
    };
    let Some(mut n) = next(at) else { return at };
    if filled(at) && filled(n) {
        while let Some(m) = next(n).filter(|m| filled(*m)) {
            n = m;
        }
    } else {
        while !filled(n) {
            match next(n) {
                Some(m) => n = m,
                None => break,
            }
        }
    }
    n
}

/// A move of Excel's keys: to the edge of the data region (Ctrl+arrow),
/// column A (Home), the first cell (Ctrl+Home) or the last in use (Ctrl+End).
#[derive(Clone, Copy)]
enum Jump {
    Edge(i32, i32),
    RowStart,
    First,
    Last,
}

#[ibis_office_macros::editor_ext(SheetUi2)]
impl BaseEditor {
    /// The bindings of the keys that move about the cells and open ジャンプ.
    pub(crate) fn cell_jump_actions(d: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        d.on_action(cx.listener(|this, _: &GoTo, window, cx| this.open_goto(window, cx)))
            .on_action(cx.listener(|this, _: &InsertTable, window, cx| this.open_table_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &GroupLines, _, cx| this.group_lines(true, cx)))
            .on_action(cx.listener(|this, _: &UngroupLines, _, cx| this.group_lines(false, cx)))
            .on_action(cx.listener(|this, _: &JumpCellUp, _, cx| this.jump(Jump::Edge(0, -1), false, cx)))
            .on_action(cx.listener(|this, _: &JumpCellDown, _, cx| this.jump(Jump::Edge(0, 1), false, cx)))
            .on_action(cx.listener(|this, _: &JumpCellLeft, _, cx| this.jump(Jump::Edge(this.arrow_columns(-1), 0), false, cx)))
            .on_action(cx.listener(|this, _: &JumpCellRight, _, cx| this.jump(Jump::Edge(this.arrow_columns(1), 0), false, cx)))
            .on_action(cx.listener(|this, _: &ExtendJumpUp, _, cx| this.jump(Jump::Edge(0, -1), true, cx)))
            .on_action(cx.listener(|this, _: &ExtendJumpDown, _, cx| this.jump(Jump::Edge(0, 1), true, cx)))
            .on_action(cx.listener(|this, _: &ExtendJumpLeft, _, cx| this.jump(Jump::Edge(this.arrow_columns(-1), 0), true, cx)))
            .on_action(cx.listener(|this, _: &ExtendJumpRight, _, cx| this.jump(Jump::Edge(this.arrow_columns(1), 0), true, cx)))
            .on_action(cx.listener(|this, _: &SelectRowStart, _, cx| this.jump(Jump::RowStart, false, cx)))
            .on_action(cx.listener(|this, _: &SelectRowEnd, _, cx|{if !this.formula_edit_command("end",Modifiers::default(),cx){this.jump(Jump::Edge(1,0),false,cx)}}))
            .on_action(cx.listener(|this, _: &ExtendRowEnd, _, cx|{if !this.formula_edit_command("end",Modifiers{shift:true,..Default::default()},cx){this.jump(Jump::Edge(1,0),true,cx)}}))
            .on_action(cx.listener(|this, _: &ExtendRowStart, _, cx| this.jump(Jump::RowStart, true, cx)))
            .on_action(cx.listener(|this, _: &SelectFirstCell, _, cx| this.jump(Jump::First, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendFirstCell, _, cx| this.jump(Jump::First, true, cx)))
            .on_action(cx.listener(|this, _: &SelectLastCell, _, cx| this.jump(Jump::Last, false, cx)))
            .on_action(cx.listener(|this, _: &ExtendLastCell, _, cx| this.jump(Jump::Last, true, cx)))
            .on_action(cx.listener(|this, _: &ExtendPageDown, _, cx| this.extend_sheet_page(true, cx)))
            .on_action(cx.listener(|this, _: &ExtendPageUp, _, cx| this.extend_sheet_page(false, cx)))
            .on_action(cx.listener(|this, _: &EditCell, window, cx| {
                if this.cells_take_typing(window, cx) {
                    if this.cell_edit().is_none() {
                        this.begin_cell_edit(super::cell_edit::EditMode::Edit, true, cx);
                    } else {
                        this.toggle_edit_mode(cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &CellBackspace, window, cx| {
                if this.cells_take_typing(window, cx) {
                    this.cell_delete(false, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &CellBold, _, cx| {
                let on = !this.current_style_bold();
                this.format_cells(ibis_doc_model::StyleChange::Bold(on), cx)
            }))
            .on_action(cx.listener(|this, _: &CellItalic, _, cx| {
                let on = !this.current_style_italic();
                this.format_cells(ibis_doc_model::StyleChange::Italic(on), cx)
            }))
            .on_action(cx.listener(|this, _: &CellUnderline, _, cx| {
                let on = !this.current_style_underline();
                this.format_cells(ibis_doc_model::StyleChange::Underline(on), cx)
            }))
            // While typing into a cell, copy, cut and paste work on the text being typed.
            .on_action(cx.listener(|this, _: &CellCopy, _, cx| if this.cell_edit().is_some() { this.edit_copy(false, cx) } else { this.copy_cells(false, cx) }))
            .on_action(cx.listener(|this, _: &CellCut, _, cx| if this.cell_edit().is_some() { this.edit_copy(true, cx) } else { this.copy_cells(true, cx) }))
            .on_action(cx.listener(|this, _: &CellPaste, _, cx| if this.cell_edit().is_some() { this.edit_paste(cx) } else { this.paste_cells(false, cx) }))
            .on_action(cx.listener(|this, _: &CellPastePlain, _, cx| if this.cell_edit().is_some() { this.edit_paste(cx) } else { this.paste_cells(true, cx) }))
            .on_action(cx.listener(|this, _: &CellPasteSpecialDialog, _, cx| this.open_paste_special_dialog(cx)))
            .on_action(cx.listener(|this, _: &ClearCellFormats, _, cx| this.clear_cell_formats(cx)))
            .on_action(cx.listener(|this, _: &CellTab, window, cx| this.cell_tab(window, cx)))
            .on_action(cx.listener(|this, _: &SelectAllCells, _, cx| this.select_all_cells(cx)))
            .on_action(cx.listener(|this, _: &InsertLink, window, cx| this.open_link_panel(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSheetFind, window, cx| this.open_sheet_find(window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::find::OpenReplace, window, cx| this.open_sheet_find_as(true, window, cx)))
            .on_action(cx.listener(|this, _: &SheetFindNext, window, cx| this.sheet_find_shortcut(true, window, cx)))
            .on_action(cx.listener(|this, _: &SheetFindPrevious, window, cx| this.sheet_find_shortcut(false, window, cx)))
            .on_action(cx.listener(|this, _: &CycleReference, _, cx| {
                if this.cell_edit().is_some() { this.cycle_reference(cx); }
                else { this.repeat_sheet_edit(cx); }
            }))
            .on_action(cx.listener(|this, _: &CellEnter, window, cx| this.cell_enter(window, cx)))
            .on_action(cx.listener(|this, _: &CellFillSelection, _, cx| this.fill_selection_with_entry(cx)))
            .on_action(cx.listener(|this, _: &FillDown, _, cx| {
                // With shapes selected, ⌘D duplicates them (as in Excel).
                if this.selected_shapes().is_empty() {
                    this.fill_selection_edge(crate::fill::FillDirection::Down, cx);
                } else {
                    this.duplicate_selected(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenCellFormat, window, cx| this.open_custom_format(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleFilter, _, cx| this.toggle_auto_filter(cx)))
            .on_action(cx.listener(|this, _: &FillRight, _, cx| this.fill_selection_edge(crate::fill::FillDirection::Right, cx)))
            .on_action(cx.listener(|this, _: &FillUp, _, cx| this.fill_selection_edge(crate::fill::FillDirection::Up, cx)))
            .on_action(cx.listener(|this, _: &FillLeft, _, cx| this.fill_selection_edge(crate::fill::FillDirection::Left, cx)))
            .on_action(cx.listener(|this, _: &InsertDate, _, cx| this.insert_now_stamp(true, cx)))
            .on_action(cx.listener(|this, _: &InsertTime, _, cx| this.insert_now_stamp(false, cx)))
            .on_action(cx.listener(|this, _: &SelectColumns, _, cx| this.select_selection_lines(Axis::Columns, cx)))
            .on_action(cx.listener(|this, _: &SelectRows, _, cx| this.select_selection_lines(Axis::Rows, cx)))
            .on_action(cx.listener(|this, _: &CellLineBreak, _, cx| this.cell_line_break(cx)))
            .on_action(cx.listener(|this, _: &PickFromList, window, cx| this.pick_from_drop_down_list(window, cx)))
            .on_action(cx.listener(|this, _: &FlashFill, _, cx| this.flash_fill_column(cx)))
            .on_action(cx.listener(|this, _: &HideRows, _, cx| this.hide_lines(Axis::Rows, true, cx)))
            .on_action(cx.listener(|this, _: &HideColumns, _, cx| this.hide_lines(Axis::Columns, true, cx)))
            .on_action(cx.listener(|this, _: &UnhideRows, _, cx| this.hide_lines(Axis::Rows, false, cx)))
            .on_action(cx.listener(|this, _: &UnhideColumns, _, cx| this.hide_lines(Axis::Columns, false, cx)))
            .on_action(cx.listener(|this, _: &CalculateNow, _, cx| {
                this.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::CalculateNow)], cx);
            }))
            .on_action(cx.listener(|this, _: &CalculateSheet, _, cx| {
                let slide = this.current_slide;
                this.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::CalculateSheet { sheet: slide })], cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleShowFormulas, _, cx| this.toggle_show_formulas(cx)))
            .on_action(cx.listener(|this, _: &ReapplyFilter, _, cx| this.reapply_auto_filter(cx)))
            .on_action(cx.listener(|this, _: &EditNote, window, cx| this.begin_note_edit(window, cx)))
            // Shift+F3 is Find Previous while the find panel is open, and Insert Function otherwise.
            .on_action(cx.listener(|this, _: &InsertFunction, window, cx| {
                if this.sheet_state().is_some_and(|st| st.find.is_some()) {
                    this.sheet_find_shortcut(false, window, cx);
                } else {
                    this.insert_function_action(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousComment, _, cx| this.select_next_comment(false, cx)))
            .on_action(cx.listener(|this, _: &NextComment, _, cx| this.select_next_comment(true, cx)))
            .on_action(cx.listener(|this, _: &ToggleShowAllNotes, _, cx| this.toggle_show_all_notes(cx)))
            .on_action(cx.listener(|this, _: &SheetInsert, _, cx| this.smart_insert(cx)))
            .on_action(cx.listener(|this, _: &SheetDelete, _, cx| this.smart_delete(cx)))
            .on_action(cx.listener(|this, _: &CellDelete, window, cx| {
                if this.cells_take_typing(window, cx) {
                    this.cell_delete(true, cx);
                } else {
                    cx.propagate();
                }
            }))
    }

    /// Select the cell a key such as Ctrl+→ goes to, or (`extend`) stretch
    /// the selected range's far corner there.
    fn jump(&mut self, jump: Jump, extend: bool, cx: &mut Context<Self>) {
        // Ctrl and an arrow with a shape selected (not being edited) moves it a pixel, as Excel does (`shell::shape_nudge`), and does not jump the cell cursor (Shift and Ctrl with an arrow is the range's).
        if let Jump::Edge(dx, dy) = jump
            && !extend
            && self.editing.is_none()
            && !self.selected_ids().is_empty()
        {
            let grid = self.current_sheet().map(|(shape, sheet)| {
                (
                    crate::shell::shape_nudge::GridLines::Listed(sheet.column_offsets().iter().map(|o| o + shape.frame.x).collect()),
                    crate::shell::shape_nudge::GridLines::Listed(sheet.row_offsets().iter().map(|o| o + shape.frame.y).collect()),
                )
            });
            self.nudge_selected(crate::shell::shape_nudge::Screen::Workbook, dx as i64, dy as i64, crate::shell::shape_nudge::ArrowKeys { ctrl: true, ..Default::default() }, grid, cx);
            return;
        }
        let key=match jump{Jump::First=>Some(("home",true)),Jump::Last=>Some(("end",true)),Jump::RowStart=>Some(("home",false)),Jump::Edge(dx,0) if extend&&dx!=0=>Some((if dx<0{"left"}else{"right"},true)),_=>None};
        if let Some((key,control))=key{if self.formula_edit_command(key,Modifiers{control,shift:extend,..Default::default()},cx){return;}}
        if let Jump::Edge(dx,dy)=jump {if self.formula_reference_key(dx,dy,extend,true,cx){return;}}
        if self.editing.is_some() {
            return;
        }
        let (Some((_, sheet)), Some(range), Some((column, row))) = (self.current_sheet(), self.selected_range(), self.current_cell()) else {
            return;
        };
        let last = |sizes: &[i64]| sizes.len().saturating_sub(1) as u32;
        let (cap_columns, cap_rows) = self.grid_caps();
        // The limited grid (#273, T18) ends where it ends, not where the allocated lines do.
        let (last_column, last_row) = (last(&sheet.columns).min(cap_columns - 1), last(&sheet.rows).min(cap_rows - 1));
        // From the far corner when stretching (as `extend_cells`), else from
        // the selected cell's edge on the side it moves to.
        let merged = sheet.merge_at(row, column).unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
        let from = if extend {
            let far_column = if column > range.first_column { range.first_column } else { range.last_column };
            let far_row = if row > range.first_row { range.first_row } else { range.last_row };
            (far_column, far_row)
        } else {
            (column, row)
        };
        let filled = |column: u32, row: u32| {
            // A merged range's cells are filled if its top-left one is.
            let (column, row) = sheet.merge_at(row, column).map_or((column, row), |m| (m.first_column, m.first_row));
            sheet.cell(row, column).is_some_and(|cell| !cell.text.is_empty())
        };
        let (whole_rows, whole_cols) = self.selection_whole_axes(sheet, range);
        let to = match jump {
            Jump::Edge(dx, 0) => {
                if extend && whole_rows && dx > 0 {
                    from
                } else {
                    let at = match (extend, dx > 0) {
                        (true, _) => from.0,
                        (false, true) => merged.last_column,
                        (false, false) => merged.first_column,
                    };
                    // Whole-column selection probes data along the active row (row 0) rather than the bottom sheet edge (K0266).
                    let probe_row = if extend && whole_cols { row } else { from.1 };
                    (data_edge(at, dx, &sheet.columns, |c| filled(c, probe_row)), from.1)
                }
            }
            Jump::Edge(_, dy) => {
                if extend && whole_cols && dy > 0 {
                    from
                } else {
                    let at = match (extend, dy > 0) {
                        (true, _) => from.1,
                        (false, true) => merged.last_row,
                        (false, false) => merged.first_row,
                    };
                    // Whole-row selection probes data along the active column (col 0) rather than the far-right sheet edge (K0266).
                    let probe_col = if extend && whole_rows { column } else { from.0 };
                    (from.0, data_edge(at, dy, &sheet.rows, |r| filled(probe_col, r)))
                }
            }
            Jump::RowStart => (0, from.1),
            Jump::First => {
                let (columns, rows) = sheet.frozen.unwrap_or((0, 0));
                (columns.min(last_column), rows.min(last_row))
            }
            Jump::Last => {
                let used = sheet.cells.iter().fold((0, 0), |(c, r), cell| (c.max(cell.column), r.max(cell.row)));
                (used.0.min(last_column), used.1.min(last_row))
            }
        };
        let to = (to.0.min(cap_columns - 1), to.1.min(cap_rows - 1));
        if extend {
            let was_kept = self.selected_ranges().len() > 1;
            if to == (column, row) {
                let slide = self.current_slide;
                self.wb_mut().cell_ends.remove(&slide);
            } else {
                let slide = self.current_slide;
                self.wb_mut().cell_ends.insert(slide, to);
            }
            self.extra_ranges_follow(was_kept);
            self.scroll_selection_end_into_view_for_extension(from, to);
        } else {
            self.set_selection(Vec::new());
            self.set_cell(to.0, to.1);
            self.scroll_selection_end_into_view();
        }
        cx.notify();
    }

    /// What the name box shows: a matching defined name if one refers to the
    /// selected cell/range, otherwise the selected cell or range; nothing
    /// while a shape is selected.
    fn name_box_text(&self) -> String {
        let (None, Some((_, sheet)), Some((column, row)), Some(range)) =
            (self.selection, self.current_sheet(), self.current_cell(), self.selected_range())
        else {
            return String::new();
        };
        if let Some(name) = self.defined_name_for_range(self.current_slide, range) {
            return name;
        }
        let cell = sheet.merge_at(row, column).unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
        if range == cell { cell_name(column, row) } else { range_name(range) }
    }

    /// Defined name matching `(slide, range)` (sheet-local name first, then workbook-global).
    pub(crate) fn defined_name_for_range(&self, slide: SlideId, range: CellRange) -> Option<String> {
        let workbook = self.presentation().workbook.as_ref()?;
        let index = workbook.sheets.iter().position(|s| s.slide == Some(slide));
        let matches_range = |n: &ibis_doc_model::DefinedName| -> bool {
            if n.hidden || n.name.starts_with("_xlnm.") || n.name.is_empty() {
                return false;
            }
            let Some(target) = parse_reference(n.formula.trim().trim_start_matches('=')) else {
                return false;
            };
            if matches!(target.target, Target::Name(_)) {
                return false;
            }
            self.resolve_reference(&target) == Some((slide, range))
        };
        workbook
            .names
            .iter()
            .find(|n| n.sheet.is_some() && n.sheet == index && matches_range(n))
            .or_else(|| workbook.names.iter().find(|n| n.sheet.is_none() && matches_range(n)))
            .map(|n| n.name.clone())
    }

    /// Visible defined names for the Name Box dropdown, sorted case-insensitively.
    pub(crate) fn name_box_defined_names(&self) -> Vec<String> {
        let Some(workbook) = self.presentation().workbook.as_ref() else {
            return Vec::new();
        };
        let index = workbook.sheets.iter().position(|s| s.slide == Some(self.current_slide));
        let mut names: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for n in workbook
            .names
            .iter()
            .filter(|n| n.sheet == index)
            .chain(workbook.names.iter().filter(|n| n.sheet.is_none()))
            .chain(workbook.names.iter().filter(|n| n.sheet.is_some() && n.sheet != index))
        {
            if !n.hidden && !n.name.starts_with("_xlnm.") && !n.name.is_empty() {
                if seen.insert(n.name.to_lowercase()) {
                    names.push(n.name.clone());
                }
            }
        }
        names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        names
    }

    /// Show the selection in the name box, unless something is being typed in it.
    fn sync_name_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.name_box_text();
        let typing = self.wb().jump.name_box.read(cx).focus_handle(cx).is_focused(window);
        let differs = text != self.wb().jump.name_box_shown || self.wb().jump.name_box.read(cx).value().as_ref() != text;
        // blur-sync-ok: Excel name box intentionally reverts on blur without committing a jump (#406 B5)
        if !typing && differs {
            self.wb().jump.name_box.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
            self.wb_mut().jump.name_box_shown = text;
        }
    }

    /// The sheet and cells a reference points to: on the sheet named (by
    /// its tab's name, in any case) or the current one, cut to its grid.
    // limit-ok: one step: a defined name that stands for another name is refused (returns None) before the call
    pub(crate) fn resolve_reference(&self, reference: &Reference) -> Option<(SlideId, CellRange)> {
        let slides = &self.presentation().slides;
        let slide = match &reference.sheet {
            Some(name) => {
                let name = name.to_lowercase();
                slides.iter().enumerate().find(|(index, slide)| {
                    let tab = slide.name.clone().unwrap_or_else(|| format!("Sheet{}", index + 1));
                    tab.to_lowercase() == name
                })?.1
            }
            None => self.slide(),
        };
        let (_, sheet) = sheet_of(slide)?;
        let range = match &reference.target {
            Target::Cells(range) => *range,
            Target::Name(name) if is_print_area(name) => sheet.print_area?,
            Target::Name(name) => {
                // A defined name: the range it stands for (the sheet's own name first).
                let index = self.presentation().workbook.as_ref().and_then(|w| w.sheets.iter().position(|s| s.slide == Some(slide.id)));
                let names = &self.presentation().workbook.as_ref()?.names;
                let defined = names.iter().find(|n| n.name.eq_ignore_ascii_case(name) && n.sheet.is_some() && n.sheet == index).or_else(|| names.iter().find(|n| n.name.eq_ignore_ascii_case(name) && n.sheet.is_none()))?;
                let target = parse_reference(defined.formula.trim().trim_start_matches('='))?;
                if matches!(target.target, Target::Name(_)) {
                    return None;
                }
                return self.resolve_reference(&target);
            }
        };
        let (cap_columns, cap_rows) = self.grid_caps();
        let last_column = cap_columns.saturating_sub(1);
        let last_row = cap_rows.saturating_sub(1);
        Some((
            slide.id,
            CellRange {
                first_row: range.first_row.min(last_row),
                first_column: range.first_column.min(last_column),
                last_row: range.last_row.min(last_row),
                last_column: range.last_column.min(last_column),
            },
        ))
    }

    /// Select what `text` refers to, as the name box and ジャンプ do: the
    /// sheet shown if it names one, the range selected with its top-left
    /// cell as the selected one, and scrolled to the view's top left if it
    /// is out of view. False (nothing changed) if it refers to nothing.
    pub fn go_to_reference(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((slide, range)) = parse_reference(text).and_then(|r| self.resolve_reference(&r)) else {
            return false;
        };
        self.commit_edit(window, cx);
        if slide != self.current_slide {
            self.select_slide(slide, window, cx);
        }
        self.set_selection(Vec::new());
        self.set_cell(range.first_column, range.first_row);
        if (range.last_column, range.last_row) != (range.first_column, range.first_row) {
            self.wb_mut().cell_ends.insert(slide, (range.last_column, range.last_row));
        }
        if self.workspace_bounds.is_some() {
            self.scroll_range_into_view(true);
        } else {
            self.wb_mut().jump.pending_scroll = true;
        }
        self.status = None;
        cx.notify();
        true
    }

    /// Ctrl+G or F5 (or ⌘G on Mac): open the ジャンプ dialog.
    pub fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_workbook() || self.editing.is_some() {
            return cx.propagate();
        }
        if self.dialog.active {
            self.close_dialog(window, cx);
        }
        self.wb_mut().jump.goto_open = true;
        self.sidebar_open = true;
        self.wb_mut().jump.goto_error = None;
        let initial_val = self.wb().jump.goto_history.first().cloned().unwrap_or_default();
        self.wb().jump.goto_input.update(cx, |input, cx| {
            input.set_value(&initial_val, window, cx);
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Add a jump reference to recent history (up to 30 items, duplicates moved to top).
    pub(crate) fn add_goto_history(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let jump = &mut self.wb_mut().jump;
        jump.goto_history.retain(|h| !h.eq_ignore_ascii_case(text));
        jump.goto_history.insert(0, text.to_string());
        if jump.goto_history.len() > 30 {
            jump.goto_history.truncate(30);
        }
    }

    /// Select an item from the destination list into the input box.
    pub(crate) fn select_goto_item(&mut self, item: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.wb().jump.goto_input.update(cx, |input, cx| {
            input.set_value(item, window, cx);
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        self.wb_mut().jump.goto_error = None;
        cx.notify();
    }

    /// Double click an item: select and immediately confirm jump.
    pub(crate) fn double_click_goto_item(&mut self, item: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select_goto_item(item, window, cx);
        self.confirm_goto(window, cx);
    }

    /// Special... button: Go To Special is a child of the Go To dialog (K0134 P-02): Go To stays behind it and is the open dialog again when the special dialog is cancelled.
    pub fn open_goto_special_from_goto(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_child_dialog(|_| {});
        self.open_goto_special_panel(cx);
    }

    /// The Go To dialog as it is behind Go To Special.
    pub(crate) fn goto_parent_panel(&mut self, cx: &mut Context<Self>) -> Option<crate::shell::chrome::SidebarPanel> {
        let special = self.sheet_state_mut()?.panels.goto_special.take();
        let panel = self.goto_panel(cx);
        if let Some(s) = self.sheet_state_mut() {
            s.panels.goto_special = special;
        }
        panel
    }

    /// Collect defined names and history for the Go To dialog.
    pub(crate) fn goto_destinations(&self) -> Vec<(String, bool)> {
        let mut list = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // 1. Defined names from workbook (visible, non-system)
        if let Some(workbook) = self.presentation().workbook.as_ref() {
            let mut names: Vec<_> = workbook
                .names
                .iter()
                .filter(|n| !n.hidden && !n.name.starts_with("_xlnm.") && !n.name.is_empty())
                .map(|n| n.name.clone())
                .collect();
            names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
            for name in names {
                if seen.insert(name.to_lowercase()) {
                    list.push((name, true));
                }
            }
        }

        // 2. Recent history
        for history in &self.wb().jump.goto_history {
            if seen.insert(history.to_lowercase()) {
                list.push((history.clone(), false));
            }
        }

        list
    }

    /// OK in the ジャンプ dialog: jump, or say the reference is wrong and
    /// keep the dialog open.
    pub(crate) fn confirm_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.wb().jump.goto_input.read(cx).value().trim().to_string();
        if self.go_to_reference(&text, window, cx) {
            self.add_goto_history(&text);
            self.close_goto(window, cx);
        } else {
            self.wb_mut().jump.goto_error = Some(crate::shell::i18n::text("_xlsx.invalid-reference").into());
            self.wb().jump.goto_input.update(cx, |input, cx| input.select_all(window, cx));
            cx.notify();
        }
    }

    pub(crate) fn close_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The shared dialog's close clears `goto_open` (`discard_xlsx_dialog`).
        self.wb_mut().jump.goto_open = false;
        self.close_dialog(window, cx);
    }

    /// Esc in the name box or the ジャンプ dialog: leave it, the selection
    /// as it was. False if neither has the keys.
    pub(crate) fn cancel_cell_jump(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.cancel_pointer_drag(cx) {
            return true;
        }
        if !self.is_workbook() {
            return false;
        }
        if self.cancel_sheet_drag(cx) {
            return true;
        }
        if self.completion_dismiss(cx) {
            return true;
        }
        if self.cancel_cell_edit(cx) {
            return true;
        }
        if let Some(state) = self.sheet_state_mut() {
            if state.panels.cells_dialog.is_some() {
                state.panels.cells_dialog = None;
                cx.notify();
                return true;
            }
        }
        if self.wb().jump.goto_open {
            self.close_goto(window, cx);
            return true;
        }
        if self.wb().jump.name_box.read(cx).focus_handle(cx).is_focused(window) {
            // Shown again from the selection.
            self.wb_mut().jump.name_box_shown = String::new();
            self.focus_handle.focus(window, cx);
            cx.notify();
            return true;
        }
        false
    }

    /// Cancel any active mouse drag in the worksheet (cell selection, fill handle, move, header resize, etc.).
    pub(crate) fn cancel_sheet_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(edit) = self.cell_edit_mut() {
            if let Some(anchor) = edit.dragging.take() {
                edit.dragging_in_bar = false;
                edit.anchor = None;
                edit.caret = anchor;
                cx.notify();
                return true;
            }
        }
        let slide = self.current_slide;
        let mut restore_ranges = None;
        let mut cancelled = false;
        if let Some(state) = self.sheet_state_mut() {
            if let Some(src) = state.fill_source.take() {
                state.fill_copy = false;
                if (src.last_column, src.last_row) == (src.first_column, src.first_row) {
                    state.cell_ends.remove(&slide);
                } else {
                    state.cell_ends.insert(slide, (src.last_column, src.last_row));
                }
                cancelled = true;
            }
            if state.cell_move.take().is_some() {
                cancelled = true;
            }
            if state.header_drag.take().is_some() {
                cancelled = true;
            }
            if state.header_select.take().is_some() {
                cancelled = true;
            }
            if state.split_drag.take().is_some() {
                cancelled = true;
            }
            if state.timeline_drag.take().is_some() {
                cancelled = true;
            }
            if state.control_drag.take().is_some() {
                cancelled = true;
            }
            if state.ruler_margin_drag.take().is_some() {
                cancelled = true;
            }
            if state.tab_drag.take().is_some() {
                cancelled = true;
            }
            if state.table_resize.take().is_some() {
                cancelled = true;
            }
            if let Some(drag) = state.deselect_drag.take() {
                restore_ranges = Some(drag.base_ranges);
                cancelled = true;
            }
            if state.cell_drag {
                state.cell_drag = false;
                state.cell_ends.remove(&slide);
                cancelled = true;
            }
        }
        if let Some(ranges) = restore_ranges {
            self.set_selected_ranges(&ranges);
        }
        if cancelled {
            cx.notify();
        }
        cancelled
    }

    /// The ジャンプ dialog (the shared modal dialog): destinations list and 参照先; OK, 特殊 and キャンセル.
    pub(crate) fn goto_panel(&mut self, cx: &mut Context<Self>) -> Option<crate::shell::chrome::SidebarPanel> {
        if !self.sheet_state().is_some_and(|s| s.jump.goto_open && s.panels.goto_special.is_none()) { return None; }
        let theme = cx.theme();
        let destinations = self.goto_destinations();
        let current_val = self.wb().jump.goto_input.read(cx).value().trim().to_string();
        let list = v_flex()
            .id("goto-destinations-list")
            .h(px(130.))
            .overflow_y_scroll()
            .border_1()
            .border_color(theme.border)
            .rounded_sm()
            .bg(theme.background)
            .p_1()
            .gap_0p5()
            .children(if destinations.is_empty() {
                vec![div().p_2().text_xs().text_color(theme.muted_foreground).child(crate::shell::i18n::text("xlsx.goto-no-destinations")).into_any_element()]
            } else {
                destinations.into_iter().enumerate().map(|(idx, (dest, is_named))| {
                    let is_selected = current_val.eq_ignore_ascii_case(&dest);
                    let d_clone = dest.clone();
                    let d_clone2 = dest.clone();
                    h_flex()
                        .id(ElementId::NamedInteger("goto-item".into(), idx as u64))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .items_center()
                        .justify_between()
                        .when(is_selected, |s| s.bg(theme.primary.opacity(0.15)))
                        .hover(|h| h.bg(theme.muted))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_goto_item(&d_clone, window, cx);
                        }))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            if ev.button == MouseButton::Left && ev.click_count >= 2 {
                                this.double_click_goto_item(&d_clone2, window, cx);
                            }
                        }))
                        .child(div().text_xs().child(dest))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(if is_named { crate::shell::i18n::text("xlsx.goto-type-name") } else { crate::shell::i18n::text("xlsx.goto-type-history") })
                        )
                        .into_any_element()
                }).collect()
            });
        let body = crate::shell::chrome::panel_form()
            .child(v_flex().gap_1()
                .child(div().text_xs().text_color(theme.muted_foreground).child(crate::shell::i18n::text("xlsx.goto-destination")))
                .child(list))
            .child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("_xlsx.reference"), crate::shell::chrome::text_field(&self.wb().jump.goto_input).full_width()))
            .when_some(self.wb().jump.goto_error.clone(), |d, error| d.child(div().text_xs().text_color(theme.danger).child(error)));
        // The primary button first, then the other answers, Cancel last.
        let actions = crate::shell::chrome::action_bar()
            .action(crate::shell::chrome::ActionDefinition::new("goto-ok", "OK", crate::shell::chrome::ActionButtonKind::Primary)
                .on_click(cx.listener(|this, _, window, cx| this.confirm_goto(window, cx))))
            .action(crate::shell::chrome::ActionDefinition::new("goto-special", crate::shell::i18n::text("xlsx.goto-special-button"), crate::shell::chrome::ActionButtonKind::Normal)
                .on_click(cx.listener(|this, _, window, cx| this.open_goto_special_from_goto(window, cx))))
            .action(crate::shell::chrome::dialog_cancel_definition(cx));
        Some(crate::shell::chrome::SidebarPanel::with_footer(crate::shell::i18n::text("_xlsx.go-to"), body.into_any_element(), actions))
    }
}

#[cfg(test)]
mod tests {
    use super::{OPEN_END, Reference, Target, column_letters, data_edge, parse_reference, range_name};
    use ibis_doc_model::CellRange;

    fn cells(first_column: u32, first_row: u32, last_column: u32, last_row: u32) -> Target {
        Target::Cells(CellRange { first_row, first_column, last_row, last_column })
    }

    fn here(target: Target) -> Option<Reference> {
        Some(Reference { sheet: None, target })
    }

    #[test]
    fn references_are_read_as_excel_does() {
        assert_eq!(parse_reference("B12"), here(cells(1, 11, 1, 11)));
        assert_eq!(parse_reference("$B$12"), here(cells(1, 11, 1, 11)));
        assert_eq!(parse_reference("b$12"), here(cells(1, 11, 1, 11)));
        assert_eq!(parse_reference(" a201 "), here(cells(0, 200, 0, 200)));
        assert_eq!(parse_reference("A1:C5"), here(cells(0, 0, 2, 4)));
        // Corners in either order.
        assert_eq!(parse_reference("C5:A1"), here(cells(0, 0, 2, 4)));
        assert_eq!(parse_reference("XFD1048576"), here(cells(16_383, 1_048_575, 16_383, 1_048_575)));
        // Whole columns and rows.
        assert_eq!(parse_reference("B:D"), here(cells(1, 0, 3, OPEN_END)));
        assert_eq!(parse_reference("$3:$5"), here(cells(0, 2, OPEN_END, 4)));
    }

    #[test]
    fn references_may_name_a_sheet() {
        let on = |sheet: &str, target| Some(Reference { sheet: Some(sheet.into()), target });
        assert_eq!(parse_reference("Sheet2!A1"), on("Sheet2", cells(0, 0, 0, 0)));
        assert_eq!(parse_reference("'Sheet name'!$A$1:B2"), on("Sheet name", cells(0, 0, 1, 1)));
        assert_eq!(parse_reference("'売上 (2024)'!C3"), on("売上 (2024)", cells(2, 2, 2, 2)));
        assert_eq!(parse_reference("'It''s'!A1"), on("It's", cells(0, 0, 0, 0)));
        assert_eq!(parse_reference("集計!Print_Area"), on("集計", Target::Name("Print_Area".into())));
    }

    #[test]
    fn names_are_kept_and_the_rest_refused() {
        assert_eq!(parse_reference("Print_Area"), here(Target::Name("Print_Area".into())));
        for wrong in ["", "A1:B", "A:3", "A1:B2:C3", "!A1", "'Sheet!A1", "'Sheet'A1", "1A", "B 12", "$", "A1-"] {
            assert_eq!(parse_reference(wrong), None, "{wrong}");
        }
        // Past Excel's limits: no cells (only a name, which the workbook lacks).
        for past in ["A0", "XFE1", "A1048577"] {
            assert_eq!(parse_reference(past), here(Target::Name(past.into())), "{past}");
        }
    }

    #[test]
    fn ranges_are_named_as_in_the_name_box() {
        assert_eq!(range_name(CellRange { first_row: 11, first_column: 1, last_row: 11, last_column: 1 }), "B12");
        assert_eq!(range_name(CellRange { first_row: 0, first_column: 0, last_row: 4, last_column: 2 }), "A1:C5");
    }

    #[test]
    fn control_arrow_stops_at_the_data_region_edge() {
        // Rows 0-2 filled, 3-4 empty, 5-6 filled, 7 hidden, 8 filled, 9 empty.
        let sizes = [1, 1, 1, 1, 1, 1, 1, 0, 1, 1];
        let filled = |i: u32| [0, 1, 2, 5, 6, 8].contains(&i);
        // In a block: to its end.
        assert_eq!(data_edge(0, 1, &sizes, filled), 2);
        // At its end: to the next block.
        assert_eq!(data_edge(2, 1, &sizes, filled), 5);
        // Past the hidden row, as if it were not there.
        assert_eq!(data_edge(5, 1, &sizes, filled), 8);
        // From an empty cell, with nothing filled after it: to the edge.
        assert_eq!(data_edge(8, 1, &sizes, filled), 9);
        assert_eq!(data_edge(9, 1, &sizes, filled), 9);
        assert_eq!(data_edge(4, -1, &sizes, filled), 2);
        assert_eq!(data_edge(2, -1, &sizes, filled), 0);
    }

    #[test]
    fn column_letters_follow_excel() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(701), "ZZ");
        assert_eq!(column_letters(702), "AAA");
    }

    #[test]
    fn row_header_width_expands_for_large_row_counts() {
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(0), 44.0);
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(10), 44.0);
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(9999), 44.0);
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(10000), 52.0); // 5 digits
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(100000), 60.0); // 6 digits
        assert_eq!(crate::shell::sheet_metrics::row_header_width_for_rows(1048576), 68.0); // 7 digits (Excel max rows)
    }

    #[test]
    fn spill_outline_and_ghost_formula_normal_and_blocked() {
        use ibis_doc_model::{
            CellEdit, CellInput, CellValue, Command, Document, EmuRect, EmuSize, Presentation, Shape, ShapeKind, Sheet,
            SheetCommand, Slide, Workbook, WorkbookSheet,
        };
        use std::sync::Arc;

        let mut p = Presentation::empty(EmuSize::WIDESCREEN);
        let slide_id = p.new_slide_id();
        let mut slide = Slide::new(slide_id);
        slide.name = Some("Sheet1".into());
        let shape_id = p.new_shape_id();
        let sheet = Sheet { columns: vec![100; 6], rows: vec![100; 6], ..Sheet::default() };
        slide.shapes.push(Shape {
            id: shape_id,
            frame: EmuRect::new(0, 0, 1000, 1000),
            rotation: 0,
            flip_h: false,
            flip_v: false,
            kind: ShapeKind::Sheet(Arc::new(sheet)),
            floating: None,
        });
        p.slides.push(slide);
        p.workbook = Some(Arc::new(Workbook {
            sheets: vec![WorkbookSheet { name: "Sheet1".into(), state: Default::default(), slide: Some(slide_id), hidden: None, other: false, hidden_shapes: Vec::new() }],
            ..Default::default()
        }));
        let mut doc = Document::new(p);

        // 1. Put =SEQUENCE(3,3,1,1) in A1 (0, 0)
        doc.execute(vec![Command::Sheet(SheetCommand::SetCells {
            sheet: slide_id,
            edits: vec![CellEdit { row: 0, column: 0, input: CellInput::Formula("SEQUENCE(3,3,1,1)".into()) }],
        })])
        .unwrap();

        let expected_range = CellRange { first_row: 0, first_column: 0, last_row: 2, last_column: 2 };
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(doc.presentation().slide(slide_id).unwrap()).unwrap();

        // Anchor cell (0, 0) has its own formula (not a ghost formula), and spilled cells (0..=2, 0..=2) have ghost formula
        assert_eq!(super::spilled_ghost_formula_on(sheet, 0, 0), None);
        for r in 0..=2 {
            for c in 0..=2 {
                if (r, c) != (0, 0) {
                    assert_eq!(
                        super::spilled_ghost_formula_on(sheet, r, c).as_deref(),
                        Some("=SEQUENCE(3,3,1,1)"),
                        "spilled cell ({r}, {c}) should show ghost formula"
                    );
                }
                // Selecting any cell in the 3x3 spill range shows the unblocked solid outline (is_blocked = false)
                let sel = CellRange { first_row: r, first_column: c, last_row: r, last_column: c };
                assert_eq!(
                    super::active_spill_outlines_on(doc.presentation(), slide_id, sheet, Some((c, r)), &[sel]),
                    vec![(expected_range, false)]
                );
            }
        }
        // Selecting D4 (3, 3) outside the spill range shows no spill outline
        let outside = CellRange { first_row: 3, first_column: 3, last_row: 3, last_column: 3 };
        assert!(super::active_spill_outlines_on(doc.presentation(), slide_id, sheet, Some((3, 3)), &[outside]).is_empty());

        // 2. Block the spill by putting "blocker" in B2 (1, 1) -> A1 becomes #SPILL!
        doc.execute(vec![Command::Sheet(SheetCommand::SetCells {
            sheet: slide_id,
            edits: vec![CellEdit { row: 1, column: 1, input: CellInput::Value(CellValue::Text("blocker".into())) }],
        })])
        .unwrap();

        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(doc.presentation().slide(slide_id).unwrap()).unwrap();
        assert_eq!(sheet.cell(0, 0).unwrap().value, CellValue::Error(ibis_doc_model::CellError::Spill));
        // When blocked, B2 is no longer a spilled ghost cell
        assert_eq!(super::spilled_ghost_formula_on(sheet, 1, 1), None);
        assert_eq!(super::spilled_ghost_formula_on(sheet, 0, 1), None);
        // Selecting the #SPILL! cell A1 (0, 0) shows the intended 3x3 spill range with is_blocked = true (dashed border)
        let a1_sel = CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 };
        assert_eq!(
            super::active_spill_outlines_on(doc.presentation(), slide_id, sheet, Some((0, 0)), &[a1_sel]),
            vec![(expected_range, true)]
        );
    }

    #[test]
    fn header_cache_tracks_in_place_sheet_mutations_and_release() {
        let mut sheet = std::sync::Arc::new(ibis_doc_model::Sheet {
            columns: vec![914_400, 914_400, 914_400],
            rows: vec![254_000, 254_000],
            ..Default::default()
        });
        super::clear_header_cache();
        let (xs1, ys1, hidden_c1, hidden_r1) =
            super::cached_sheet_headers(&sheet, 1.0 / 9_525.0, 0.0, 0.0, 0, 0, 800.0, 600.0, (16_384, 1_048_576));
        assert_eq!(std::sync::Arc::strong_count(&sheet), 1, "header cache must not force full-sheet copy-on-write");
        assert_eq!(&hidden_c1[..3], &[false, false, false]);
        assert_eq!(&hidden_r1[..2], &[false, false]);
        let col1_before = xs1[1];

        // Even without calling release_layouts(), Arc::make_mut disassociates Weak<Sheet>
        // so the cache automatically invalidates on the next lookup.
        {
            let s = std::sync::Arc::make_mut(&mut sheet);
            s.columns[0] = 1_828_800;
            s.columns[1] = 0;
        }
        let (xs2, _, hidden_c2, _) =
            super::cached_sheet_headers(&sheet, 1.0 / 9_525.0, 0.0, 0.0, 0, 0, 800.0, 600.0, (16_384, 1_048_576));
        assert!(xs2[1] > col1_before, "widened column must invalidate header cache");
        assert_eq!(&hidden_c2[..3], &[false, true, false]);

        // After release_layouts() clears HEADER_CACHE, Arc::make_mut mutates in place at the same address;
        // the next lookup must still observe the updated row height and hidden flag.
        crate::sheet_view::release_layouts();
        let ptr_before = std::sync::Arc::as_ptr(&sheet);
        {
            let s = std::sync::Arc::make_mut(&mut sheet);
            s.rows[0] = 0;
        }
        assert_eq!(std::sync::Arc::as_ptr(&sheet), ptr_before);
        let (_, ys3, _, hidden_r3) =
            super::cached_sheet_headers(&sheet, 1.0 / 9_525.0, 0.0, 0.0, 0, 0, 800.0, 600.0, (16_384, 1_048_576));
        assert_eq!(&hidden_r3[..2], &[true, false]);
        assert!(ys3[1] < ys1[1], "hidden row must reflect updated geometry after release_layouts()");
        super::clear_header_cache();
    }
}

type HeaderCacheKey = (u32, u32, u32, i64, i64, u32, u32, usize, usize);
type HeaderCacheVal = (
    std::sync::Arc<Vec<f32>>,
    std::sync::Arc<Vec<f32>>,
    std::sync::Arc<Vec<bool>>,
    std::sync::Arc<Vec<bool>>,
);

ibis_tls::thread_local! {
    static HEADER_CACHE: std::cell::RefCell<Option<(std::sync::Weak<ibis_doc_model::Sheet>, HeaderCacheKey, HeaderCacheVal)>> =
        const { std::cell::RefCell::new(None) };
    static HEADER_SHAPES: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<ShapedLine>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Drop cached sheet header geometry and shaped header labels. Called from
/// `sheet_view::release_layouts()` so caches stay in sync with layout clears.
pub(crate) fn clear_header_cache() {
    HEADER_CACHE.with(|cell| *cell.borrow_mut() = None);
    HEADER_SHAPES.with(|cell| cell.borrow_mut().clear());
}

#[allow(clippy::too_many_arguments)]
fn cached_sheet_headers(
    sheet: &std::sync::Arc<ibis_doc_model::Sheet>,
    scale: f32,
    origin_x: f32,
    origin_y: f32,
    frame_x: i64,
    frame_y: i64,
    view_w: f32,
    view_h: f32,
    (col_cap, row_cap): (usize, usize),
) -> HeaderCacheVal {
    let cache_key: HeaderCacheKey = (
        scale.to_bits(),
        origin_x.to_bits(),
        origin_y.to_bits(),
        frame_x,
        frame_y,
        view_w.to_bits(),
        view_h.to_bits(),
        col_cap,
        row_cap,
    );
    HEADER_CACHE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some((cached_weak, k, v)) = guard.as_ref()
            && *k == cache_key
            && cached_weak.upgrade().is_some_and(|cached_sheet| std::sync::Arc::ptr_eq(&cached_sheet, sheet))
        {
            return v.clone();
        }
        let zoom = super::sheet_view::screen_zoom_for_scale(scale);
        let z_cols = sheet.zoomed_column_offsets(zoom);
        let z_rows = sheet.zoomed_row_offsets(zoom);
        let z_def_col = sheet.zoomed_default_column(zoom);
        let z_def_row = sheet.zoomed_default_row(zoom);
        let to_px = |origin: f32, at: i64, offset: i64| origin + ((at + offset) as f32 * scale).round();
        let mut xs: Vec<f32> = z_cols.iter().map(|&o| to_px(origin_x, frame_x, o)).collect();
        let mut ys: Vec<f32> = z_rows.iter().map(|&o| to_px(origin_y, frame_y, o)).collect();
        let target_right_px = to_px(origin_x, frame_x, 0) + view_w + 2000.0;
        let target_bottom_px = to_px(origin_y, frame_y, 0) + view_h + 2000.0;
        let last_column_emu: i64 = *z_cols.last().unwrap_or(&0);
        let last_row_emu: i64 = *z_rows.last().unwrap_or(&0);
        let mut cur_x = *xs.last().unwrap_or(&0.0);
        let mut col_count = sheet.columns.len();
        while cur_x < target_right_px && col_count < col_cap {
            let extra = (col_count + 1 - sheet.columns.len()) as i64 * z_def_col;
            cur_x = to_px(origin_x, frame_x, last_column_emu + extra);
            xs.push(cur_x);
            col_count += 1;
        }
        let mut cur_y = *ys.last().unwrap_or(&0.0);
        let mut row_count = sheet.rows.len();
        while cur_y < target_bottom_px && row_count < row_cap {
            let extra = (row_count + 1 - sheet.rows.len()) as i64 * z_def_row;
            cur_y = to_px(origin_y, frame_y, last_row_emu + extra);
            ys.push(cur_y);
            row_count += 1;
        }
        if col_cap < 16_384 {
            xs.truncate(col_cap + 1);
            ys.truncate(row_cap + 1);
        }
        // Hidden columns and rows: where a run of them starts, the headers' line is drawn green and 2 px wide (Excel's own mark is a doubled line).
        let hidden_columns: Vec<bool> = sheet.columns.iter().map(|&w| w == 0).collect();
        let hidden_rows: Vec<bool> = sheet.rows.iter().map(|&h| h == 0).collect();
        let val = (
            std::sync::Arc::new(xs),
            std::sync::Arc::new(ys),
            std::sync::Arc::new(hidden_columns),
            std::sync::Arc::new(hidden_rows),
        );
        *guard = Some((std::sync::Arc::downgrade(sheet), cache_key, val.clone()));
        val
    })
}
