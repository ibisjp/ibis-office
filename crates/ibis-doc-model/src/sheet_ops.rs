// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Changes to a workbook's structure: rows and columns inserted and
//! deleted. They move cells, merged ranges and row heights or column
//! widths, and every formula of the workbook (and every defined name) that
//! refers to the sheet, as Excel does; references to deleted cells become
//! `#REF!`.
//!
//! The same functions change the model when the user edits it and, when
//! saving, the model as it was read, so that the saved file's cells can be
//! compared with the edited ones after the file's XML has had the same
//! changes (see `ibis-formats/src/save/xlsx.rs`). The workbook keeps the
//! list of structural changes in the order they were made
//! ([`crate::Workbook::structure`]).

use std::sync::Arc;

use ibis_calc::formula::{Axis, adjust_name_references_in, adjust_references_in};

use crate::geometry::{Emu, EmuRect};
use crate::model::{Presentation, Shape, ShapeId, ShapeKind, Slide, SlideId};
use crate::sheet::{CellKind, CellRange, CellValue, Sheet, SheetCell, WorkbookSheet};

/// A structural change, on the sheet at `sheet` in the workbook's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructureEdit {
    /// `count` rows (or columns) inserted before `at` (0-based).
    Insert { sheet: usize, axis: Axis, at: u32, count: u32 },
    /// `count` rows (or columns) deleted from `at`.
    Delete { sheet: usize, axis: Axis, at: u32, count: u32 },
    /// A new worksheet at `sheet`, on a new slide (with the ids given).
    AddSheet { sheet: usize, name: String, slide: SlideId, shape: ShapeId, content: Arc<Sheet> },
    /// The worksheet at `sheet` deleted: references to it become `#REF!`.
    DeleteSheet { sheet: usize },
    /// The worksheet at `sheet` renamed: references follow.
    RenameSheet { sheet: usize, name: String },
    /// The worksheet at `sheet` moved to position `to` (in the workbook's order).
    MoveSheet { sheet: usize, to: usize },
    /// The worksheet at `sheet` hidden (its slide goes), or shown again
    /// (on a new slide, with the ids given).
    HideSheet { sheet: usize, hidden: bool, slide: SlideId, shape: ShapeId },
}

impl StructureEdit {
    pub fn sheet(&self) -> usize {
        match self {
            Self::Insert { sheet, .. } | Self::Delete { sheet, .. } | Self::AddSheet { sheet, .. } | Self::DeleteSheet { sheet } | Self::RenameSheet { sheet, .. } | Self::HideSheet { sheet, .. } | Self::MoveSheet { sheet, .. } => *sheet,
        }
    }

    /// A row or column change as (axis, at, signed count: positive to insert).
    pub fn shift(&self) -> (Axis, u32, i64) {
        match self {
            Self::Insert { axis, at, count, .. } => (*axis, *at, *count as i64),
            Self::Delete { axis, at, count, .. } => (*axis, *at, -(*count as i64)),
            _ => (Axis::Rows, 0, 0),
        }
    }
}

/// A position moved by the change: `None` if it is deleted.
pub fn move_index(i: u32, at: u32, count: i64) -> Option<u32> {
    if count > 0 {
        Some(if i >= at { i + count as u32 } else { i })
    } else {
        let n = (-count) as u32;
        if i < at {
            Some(i)
        } else if i < at + n {
            None
        } else {
            Some(i - n)
        }
    }
}

/// A range moved, grown or shrunk by the change: `None` if it is all deleted.
pub fn move_range(r: CellRange, axis: Axis, at: u32, count: i64) -> Option<CellRange> {
    let (s, e) = match axis {
        Axis::Rows => (r.first_row, r.last_row),
        Axis::Columns => (r.first_column, r.last_column),
    };
    let (ns, ne) = if count > 0 {
        let n = count as u32;
        (if s >= at { s + n } else { s }, if e >= at { e + n } else { e })
    } else {
        let n = (-count) as u32;
        let end = at + n - 1;
        if s >= at && e <= end {
            return None;
        }
        (if s < at { s } else if s <= end { at } else { s - n }, if e < at { e } else if e <= end { at - 1 } else { e - n })
    };
    Some(match axis {
        Axis::Rows => CellRange { first_row: ns, last_row: ne, ..r },
        Axis::Columns => CellRange { first_column: ns, last_column: ne, ..r },
    })
}

/// Where the cell at `row`, `column` is after rows or columns are put in or taken out (`None`: it was taken out).
fn move_cell(row: u32, column: u32, axis: Axis, at: u32, count: i64) -> Option<(u32, u32)> {
    match axis {
        Axis::Rows => Some((move_index(row, at, count)?, column)),
        Axis::Columns => Some((row, move_index(column, at, count)?)),
    }
}

/// The inner ids of the rows (or columns) follow the change: the ones deleted go, the ones inserted are new (`Sheet::line_id`).
fn change_line_ids(sheet: &mut Sheet, axis: Axis, at: u32, count: i64) {
    let extent = match axis {
        Axis::Rows => sheet.rows.len().max(sheet.cells.iter().map(|c| c.row as usize + 1).max().unwrap_or(0)),
        Axis::Columns => sheet.columns.len().max(sheet.cells.iter().map(|c| c.column as usize + 1).max().unwrap_or(0)),
    };
    let ids = match axis {
        Axis::Rows => &mut sheet.row_ids.0,
        Axis::Columns => &mut sheet.column_ids.0,
    };
    // The ids of the rows the sheet had, as they are not made yet: the id of the row at `i` is `i + 1`.
    let wanted = extent.max(at as usize + 1);
    while ids.len() < wanted {
        ids.push(ids.len() as u32 + 1);
    }
    let mut fresh = ids.iter().copied().max().unwrap_or(0).max(Sheet::FRESH_LINE_ID - 1);
    let at = at as usize;
    if count > 0 {
        for _ in 0..count {
            fresh += 1;
            ids.insert(at, fresh);
        }
    } else {
        let n = ((-count) as usize).min(ids.len().saturating_sub(at));
        ids.drain(at..at + n);
        // The length stays (the grid's sizes keep theirs too): the rows that came in at the end are new.
        for _ in 0..n {
            fresh += 1;
            ids.push(fresh);
        }
    }
}

/// The sheet's own changes: cells, merged ranges, sizes, print settings.
fn change_sheet(sheet: &mut Sheet, axis: Axis, at: u32, count: i64) {
    change_line_ids(sheet, axis, at, count);
    let mut cells = std::mem::take(&mut sheet.cells);
    cells.retain_mut(|c| {
        let i = if axis == Axis::Rows { c.row } else { c.column };
        match move_index(i, at, count) {
            Some(n) => {
                if axis == Axis::Rows {
                    c.row = n
                } else {
                    c.column = n
                }
                true
            }
            None => false,
        }
    });
    cells.sort_by_key(|c| (c.row, c.column));
    sheet.cells = cells;
    sheet.merges = sheet.merges.iter().filter_map(|m| move_range(*m, axis, at, count)).filter(|m| m.first_row != m.last_row || m.first_column != m.last_column).collect();
    sheet.print_area = sheet.print_area.and_then(|r| move_range(r, axis, at, count));
    // Sizes: new rows and columns at the default size; the grid keeps its length when rows go.
    let (sizes, default): (&mut Vec<Emu>, Emu) = match axis {
        Axis::Rows => (&mut sheet.rows, sheet.default_row),
        Axis::Columns => (&mut sheet.columns, sheet.default_column),
    };
    let default = if default > 0 { default } else { sizes.first().copied().unwrap_or(0) };
    let at_i = (at as usize).min(sizes.len());
    if count > 0 {
        for _ in 0..count {
            sizes.insert(at_i, default);
        }
    } else {
        let n = ((-count) as usize).min(sizes.len() - at_i);
        sizes.drain(at_i..at_i + n);
        sizes.extend(std::iter::repeat_n(default, n));
    }
    if axis == Axis::Rows {
        sheet.custom_rows = std::mem::take(&mut sheet.custom_rows).into_iter().filter_map(|r| move_index(r, at, count)).collect();
        // The rows the app measured follow their rows (the ones deleted are gone).
        sheet.measured_rows.0 = sheet.measured_rows.iter().filter_map(|&r| move_index(r, at, count)).collect();
        sheet.fitted_rows.0 = std::mem::take(&mut sheet.fitted_rows.0).into_iter().filter_map(|(r, h)| Some((move_index(r, at, count)?, h))).collect();
    }
    // A pivot table goes with its cells (K0382), and with all of them when they are taken out.
    sheet.pivots.retain_mut(|p| {
        let place = |(row, column): (u32, u32)| move_cell(row, column, axis, at, count);
        let Some(location) = move_range(p.location, axis, at, count) else { return false };
        p.location = location;
        p.buttons = p.buttons.iter().filter_map(|&b| place(b)).collect();
        p.corner = p.corner.and_then(place);
        true
    });
    for cf in sheet.conditional.iter_mut() {
        cf.ranges = cf.ranges.iter().filter_map(|r| move_range(*r, axis, at, count)).collect();
    }
    sheet.conditional.retain(|cf| !cf.ranges.is_empty());
    for v in sheet.validations.iter_mut() {
        v.ranges = v.ranges.iter().filter_map(|r| move_range(*r, axis, at, count)).collect();
    }
    sheet.validations.retain(|v| !v.ranges.is_empty());
    for g in sheet.sparklines.iter_mut() {
        g.sparklines.retain_mut(|s| {
            let i = if axis == Axis::Rows { &mut s.row } else { &mut s.column };
            move_index(*i, at, count).map(|n| *i = n).is_some()
        });
    }
    sheet.sparklines.retain(|g| !g.sparklines.is_empty());
    sheet.auto_filter = sheet.auto_filter.take().and_then(|mut f| {
        f.range = move_range(f.range, axis, at, count)?;
        if axis == Axis::Columns {
            f.columns = f.columns.into_iter().filter_map(|(c, x)| Some((move_index(c, at, count)?, x))).collect();
        }
        Some(f)
    });
    if sheet.auto_filter.is_none() {
        sheet.filtered_rows.clear();
    } else if axis == Axis::Rows {
        sheet.filtered_rows = std::mem::take(&mut sheet.filtered_rows).into_iter().filter_map(|row| move_index(row, at, count)).collect();
    }
    sheet.hyperlinks = std::mem::take(&mut sheet.hyperlinks).into_iter().filter_map(|mut h| {
        h.range = move_range(h.range, axis, at, count)?;
        Some(h)
    }).collect();
    sheet.comments = std::mem::take(&mut sheet.comments).into_iter().filter_map(|mut c| {
        match axis {
            Axis::Rows => c.row = move_index(c.row, at, count)?,
            Axis::Columns => c.column = move_index(c.column, at, count)?,
        }
        Some(c)
    }).collect();
    sheet.threads = std::mem::take(&mut sheet.threads).into_iter().filter_map(|mut c| {
        match axis {
            Axis::Rows => c.row = move_index(c.row, at, count)?,
            Axis::Columns => c.column = move_index(c.column, at, count)?,
        }
        Some(c)
    }).collect();
    sheet.cell_images = std::mem::take(&mut sheet.cell_images).into_iter().filter_map(|mut img| {
        match axis {
            Axis::Rows => img.row = move_index(img.row, at, count)?,
            Axis::Columns => img.column = move_index(img.column, at, count)?,
        }
        Some(img)
    }).collect();
    sheet.web_images = std::mem::take(&mut sheet.web_images).into_iter().filter_map(|((r, c), spec)| {
        let (r, c) = match axis {
            Axis::Rows => (move_index(r, at, count)?, c),
            Axis::Columns => (r, move_index(c, at, count)?),
        };
        Some(((r, c), spec))
    }).collect();
    sheet.spills = std::mem::take(&mut sheet.spills)
        .into_iter()
        .filter_map(|(a, r)| {
            let (row, column) = match axis {
                Axis::Rows => (move_index(a.0, at, count)?, a.1),
                Axis::Columns => (a.0, move_index(a.1, at, count)?),
            };
            let r = move_range(r, axis, at, count).unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
            Some(((row, column), r))
        })
        .collect();
    let outline = match axis {
        Axis::Rows => &mut sheet.outline_rows,
        Axis::Columns => &mut sheet.outline_columns,
    };
    *outline = std::mem::take(outline).into_iter().filter_map(|(i, l)| Some((move_index(i, at, count)?, l))).collect();
    // Lines inserted take the outline level of the line above them (Excel's insert keeps the format of the line above; measured on Windows,
    // GitHub issue #291 W6): inside a group they join it, right below a group (its summary line's place) they join it too, above a group's first
    // line (the line above is level 0) they do not.
    if count > 0 && at > 0 {
        if let Some(&above) = outline.get(&(at - 1)) {
            for line in at..at + count as u32 {
                outline.insert(line, above);
            }
        }
    }
    let collapsed = match axis {
        Axis::Rows => &mut sheet.collapsed_rows,
        Axis::Columns => &mut sheet.collapsed_columns,
    };
    *collapsed = std::mem::take(collapsed).into_iter().filter_map(|i| move_index(i, at, count)).collect();
    if axis == Axis::Columns {
        sheet.custom_columns = std::mem::take(&mut sheet.custom_columns).into_iter().filter_map(|i| move_index(i, at, count)).collect();
        sheet.widened_columns = std::mem::take(&mut sheet.widened_columns).into_iter().filter_map(|i| move_index(i, at, count)).collect();
    }
    let hidden = match axis {
        Axis::Rows => &mut sheet.hidden_rows,
        Axis::Columns => &mut sheet.hidden_columns,
    };
    *hidden = std::mem::take(hidden).into_iter().filter_map(|(i, size)| Some((move_index(i, at, count)?, size))).collect();
    let breaks = match axis {
        Axis::Rows => &mut sheet.print.row_breaks,
        Axis::Columns => &mut sheet.print.column_breaks,
    };
    *breaks = breaks.iter().filter_map(|b| move_index(*b, at, count)).collect();
    let mut new_table_headers = Vec::new();
    sheet.tables = std::mem::take(&mut sheet.tables)
        .into_iter()
        .filter_map(|mut t| {
            let new_range = move_range(t.range, axis, at, count)?;
            if axis == Axis::Columns {
                let first = t.range.first_column;
                let last = t.range.last_column;
                if count > 0 {
                    let n = count as u32;
                    if at > first && at <= last {
                        let rel_at = (at - first) as usize;
                        for i in 0..n {
                            let name = unused_table_column_name(&t.columns, (i + 1) as usize);
                            t.columns.insert(rel_at + i as usize, name.clone());
                            if !t.totals.is_empty() {
                                t.totals.insert(rel_at + i as usize, Default::default());
                            }
                            if t.header_rows > 0 {
                                let row = t.range.first_row;
                                let col = at + i;
                                let style = sheet.cells.iter()
                                    .find(|c| c.row == row && (c.column == first || c.column == last + n))
                                    .map(|c| c.style)
                                    .unwrap_or(0);
                                new_table_headers.push(SheetCell {
                                    row,
                                    column: col,
                                    value: CellValue::Text(name.clone()),
                                    formula: None,
                                    text: name,
                                    kind: CellKind::Text,
                                    style,
                                    runs: None,
                                    phonetic: None,
                                });
                            }
                        }
                    }
                } else {
                    let n = (-count) as u32;
                    let end = at + n - 1;
                    if at <= last && end >= first {
                        let del_start = at.max(first);
                        let del_end = end.min(last);
                        let rel_start = (del_start - first) as usize;
                        let del_len = (del_end - del_start + 1) as usize;
                        if rel_start < t.columns.len() {
                            let end_idx = (rel_start + del_len).min(t.columns.len());
                            t.columns.drain(rel_start..end_idx);
                        }
                        if !t.totals.is_empty() && rel_start < t.totals.len() {
                            let end_idx = (rel_start + del_len).min(t.totals.len());
                            t.totals.drain(rel_start..end_idx);
                        }
                        if t.columns.is_empty() {
                            return None;
                        }
                    }
                }
            }
            t.range = new_range;
            if let Some(f) = &mut t.filter {
                if let Some(fr) = move_range(f.range, axis, at, count) {
                    f.range = fr;
                    if axis == Axis::Columns {
                        f.columns = std::mem::take(&mut f.columns)
                            .into_iter()
                            .filter_map(|(c, x)| Some((move_index(c, at, count)?, x)))
                            .collect();
                    }
                } else {
                    t.filter = None;
                }
            }
            Some(t)
        })
        .collect();
    if !new_table_headers.is_empty() {
        sheet.cells.extend(new_table_headers);
        sheet.cells.sort_by_key(|c| (c.row, c.column));
    }
    let move_pos = |(r, c): (u32, u32)| -> Option<(u32, u32)> {
        match axis {
            Axis::Rows => Some((move_index(r, at, count)?, c)),
            Axis::Columns => Some((r, move_index(c, at, count)?)),
        }
    };
    sheet.data_tables = std::mem::take(&mut sheet.data_tables)
        .into_iter()
        .filter_map(|mut t| {
            t.range = move_range(t.range, axis, at, count)?;
            if let Some(p) = t.row_input {
                t.row_input = Some(move_pos(p)?);
            }
            if let Some(p) = t.column_input {
                t.column_input = Some(move_pos(p)?);
            }
            Some(t)
        })
        .collect();
}

/// Finds an unused table column name such as "列1", "列2", etc.
pub(crate) fn unused_table_column_name(existing: &[String], start: usize) -> String {
    let mut k = start;
    loop {
        let name = format!("列{k}");
        if !existing.iter().any(|c| c.eq_ignore_ascii_case(&name)) {
            return name;
        }
        k += 1;
    }
}

/// Apply a structural change to the model (without calculating anything
/// again). Returns the formula cells whose formula changed, as (sheet
/// index, row, column) after the change.
pub fn apply_structure(presentation: &mut Presentation, edit: &StructureEdit) -> Vec<(usize, u32, u32)> {
    apply_structure_cells(presentation, edit)
}

/// The formula cells (sheet index, row, column) whose value may be another after an edit that moved, took away or put in cells, rows, columns or sheets, or changed
/// their order: the one place that says so for every such edit (K0429; each edit saying it for itself, a formula that sees the moved cells through a table or a whole
/// column kept its old value). `slides` and `before` are the workbook before the edit. Those are the formulas
///  - at a place that had another formula or value,
///  - that read (as they resolve now) a place whose content is another,
///  - that use a name or a table that is another now, or an array that has to be laid out again.
/// A formula that is none of these was worth the same before, at the same place, from the same cells.
pub(crate) fn formulas_after(presentation: &Presentation, slides: &[crate::model::Slide], before: &crate::sheet::Workbook) -> Vec<(usize, u32, u32)> {
    let Some(workbook) = presentation.workbook.as_deref() else { return Vec::new() };
    let mut out = Vec::new();
    let mut changed = ibis_calc::recalc::ChangedCells::new();
    for (index, ws) in workbook.sheets.iter().enumerate() {
        let Some(now) = sheet_of_entry(&presentation.slides, ws) else { continue };
        let was = entry_before(workbook, before, index).and_then(|ws| sheet_of_entry(slides, ws));
        if was.is_some_and(|was| std::ptr::eq(was, now)) {
            continue;
        }
        let columns = changed.entry(index).or_default();
        for (row, column, formula) in cells_that_differ(was, now) {
            columns.entry(column).or_default().push(row);
            if formula {
                out.push((index, row, column));
            }
        }
        if columns.is_empty() {
            changed.remove(&index);
            continue;
        }
        // An array may have to be laid out again though it reads nothing that changed: another cell stands in its way, or none any more.
        // (One in its own cell alone has none to stand in; every formula typed is such an array.)
        out.extend(now.spills.iter().filter(|(_, r)| r.first_row != r.last_row || r.first_column != r.last_column).map(|(&(row, column), _)| (index, row, column)));
        out.extend(now.cells.iter().filter(|c| c.formula.is_some() && c.value == CellValue::Error(ibis_calc::value::CellError::Spill)).map(|c| (index, c.row, c.column)));
    }
    out.extend(definition_dependents(presentation, slides, before));
    if !changed.is_empty() {
        out.extend(crate::sheet_calc::BookView::new(presentation).readers(&changed));
        // (A cell that no formula reads still has the volatile functions calculated again, as an edit of a cell does.)
        if out.is_empty()
            && let Some((&sheet, columns)) = changed.iter().next()
            && let Some((&column, rows)) = columns.iter().next()
        {
            out.push((sheet, rows[0], column));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The entry in `before` of the sheet at `index` of `workbook`: the one of its name, or, where the edit renamed one sheet, the one whose name is gone. None: the sheet is new.
fn entry_before<'a>(workbook: &crate::sheet::Workbook, before: &'a crate::sheet::Workbook, index: usize) -> Option<&'a WorkbookSheet> {
    let has = |w: &crate::sheet::Workbook, name: &str| w.sheets.iter().any(|s| s.name.to_lowercase() == name.to_lowercase());
    let name = &workbook.sheets[index].name;
    if let Some(ws) = before.sheets.iter().find(|s| s.name.to_lowercase() == name.to_lowercase()) {
        return Some(ws);
    }
    let gone: Vec<&WorkbookSheet> = before.sheets.iter().filter(|s| !has(workbook, &s.name)).collect();
    match gone[..] {
        [one] if workbook.sheets.len() == before.sheets.len() => Some(one),
        _ => None,
    }
}

/// The places whose cell is not the same in `was` and `now` (row by row), and whether there is a formula now. A cell with neither value nor formula is none.
fn cells_that_differ(was: Option<&Sheet>, now: &Sheet) -> Vec<(u32, u32, bool)> {
    let filled = |c: &&SheetCell| c.formula.is_some() || !c.value.is_empty();
    let mut old = was.into_iter().flat_map(|s| s.cells.iter()).filter(filled).peekable();
    let mut out = Vec::new();
    for c in now.cells.iter().filter(filled) {
        while let Some(o) = old.next_if(|o| (o.row, o.column) < (c.row, c.column)) {
            out.push((o.row, o.column, false));
        }
        match old.next_if(|o| (o.row, o.column) == (c.row, c.column)) {
            Some(o) if o.value == c.value && o.formula == c.formula && o.phonetic == c.phonetic => {}
            _ => out.push((c.row, c.column, c.formula.is_some())),
        }
    }
    out.extend(old.map(|o| (o.row, o.column, false)));
    out
}

/// The formula cells that use a name or a table that is not what it was (K0328), directly or through other names.
fn definition_dependents(presentation: &Presentation, slides: &[crate::model::Slide], before: &crate::sheet::Workbook) -> Vec<(usize, u32, u32)> {
    let Some(workbook) = presentation.workbook.as_deref() else { return Vec::new() };
    let (was, now) = (tables_of(slides, before), tables_of(&presentation.slides, workbook));
    let mut tables: Vec<String> = was.iter().filter(|(k, v)| now.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
    tables.extend(now.keys().filter(|k| !was.contains_key(*k)).cloned());
    let mut out = name_dependents(presentation, &before.names, &tables);
    if !tables.is_empty() {
        out.extend(formula_cells(presentation, &|f| {
            // `[@Amount]` in the table itself names no table.
            let own = f.match_indices('[').any(|(i, _)| match f[..i].chars().next_back() {
                Some(c) if c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?') => false,
                // (`Table1[[#Data],[Amount]:[Tax]]`: inside the brackets of a table that is named.)
                Some('[' | ',' | ':') => f[i..].starts_with("[@"),
                _ => true,
            });
            own || {
                let f = f.to_lowercase();
                tables.iter().any(|t| f.contains(t.as_str()))
            }
        }));
    }
    out
}

/// Every table of the workbook by its name (lower case): its range and its columns.
fn tables_of(slides: &[crate::model::Slide], workbook: &crate::sheet::Workbook) -> std::collections::HashMap<String, (CellRange, Vec<String>)> {
    let mut out = std::collections::HashMap::new();
    for ws in &workbook.sheets {
        if let Some(sheet) = sheet_of_entry(slides, ws) {
            for t in &sheet.tables {
                out.insert(t.name.to_lowercase(), (t.range, t.columns.clone()));
            }
        }
    }
    out
}

/// The sheet of a workbook's entry: its page's, or its content while it is hidden.
fn sheet_of_entry<'a>(slides: &'a [crate::model::Slide], ws: &'a WorkbookSheet) -> Option<&'a Sheet> {
    match ws.slide {
        Some(id) => slides.iter().find(|s| s.id == id).and_then(|s| s.shapes.iter().find_map(|sh| match &sh.kind {
            ShapeKind::Sheet(sheet) => Some(sheet.as_ref()),
            _ => None,
        })),
        None => ws.hidden.as_deref(),
    }
}

/// The formula cells (sheet index, row, column) whose formula `uses` says yes to.
fn formula_cells(presentation: &Presentation, uses: &dyn Fn(&str) -> bool) -> Vec<(usize, u32, u32)> {
    let Some(workbook) = presentation.workbook.as_deref() else { return Vec::new() };
    let mut out = Vec::new();
    for (index, ws) in workbook.sheets.iter().enumerate() {
        for cell in sheet_of_entry(&presentation.slides, ws).into_iter().flat_map(|s| s.cells.iter()) {
            if cell.formula.as_deref().is_some_and(uses) {
                out.push((index, cell.row, cell.column));
            }
        }
    }
    out
}

/// The formula cells (sheet index, row, column) that use a defined name whose content is not what it was in `before` (changed, taken
/// away or made), directly or through other names (K0328: a formula that sees a deleted sheet through a name kept its old value).
fn name_dependents(presentation: &Presentation, before: &[crate::sheet::DefinedName], tables: &[String]) -> Vec<(usize, u32, u32)> {
    use std::collections::{HashMap, HashSet};
    let Some(workbook) = presentation.workbook.as_deref() else { return Vec::new() };
    // A name by its scope (`localSheetId`): the same name of two sheets is two names.
    let key = |n: &crate::sheet::DefinedName| (n.name.to_lowercase(), n.sheet);
    let was: HashMap<(String, Option<usize>), &str> = before.iter().map(|n| (key(n), n.formula.as_str())).collect();
    let now: HashMap<(String, Option<usize>), &str> = workbook.names.iter().map(|n| (key(n), n.formula.as_str())).collect();
    // The words touched (a name is used by its word, whatever its scope).
    let mut touched: HashSet<String> = was.iter().filter(|(k, f)| now.get(*k) != Some(*f)).map(|(k, _)| k.0.clone()).collect();
    touched.extend(now.iter().filter(|(k, f)| was.get(*k) != Some(*f)).map(|(k, _)| k.0.clone()));
    // Names that see a table whose rows or columns changed (`tables`: their names in lower case).
    touched.extend(workbook.names.iter().filter(|n| {
        let f = n.formula.to_lowercase();
        tables.iter().any(|t| f.contains(t.as_str()))
    }).map(|n| n.name.to_lowercase()));
    if touched.is_empty() {
        return Vec::new();
    }
    // Names that see a touched name are touched too: each name's formula read once, into who uses which word.
    let mut users: HashMap<String, Vec<String>> = HashMap::new();
    for n in &workbook.names {
        for (_, word) in ibis_calc::formula::name_candidates(&n.formula) {
            users.entry(word.to_lowercase()).or_default().push(n.name.to_lowercase());
        }
    }
    let mut todo: Vec<String> = touched.iter().cloned().collect();
    while let Some(word) = todo.pop() {
        for user in users.get(&word).into_iter().flatten() {
            if touched.insert(user.clone()) {
                todo.push(user.clone());
            }
        }
    }
    formula_cells(presentation, &|f| ibis_calc::formula::name_candidates(f).iter().any(|(_, w)| touched.contains(&w.to_lowercase())))
}

fn apply_structure_cells(presentation: &mut Presentation, edit: &StructureEdit) -> Vec<(usize, u32, u32)> {
    match edit {
        StructureEdit::AddSheet { .. } | StructureEdit::DeleteSheet { .. } | StructureEdit::RenameSheet { .. } | StructureEdit::HideSheet { .. } | StructureEdit::MoveSheet { .. } => return apply_sheet_edit(presentation, edit),
        _ => {}
    }
    let Some(workbook) = presentation.workbook.clone() else { return Vec::new() };
    let target = edit.sheet();
    let Some(target_name) = workbook.sheets.get(target).map(|s| s.name.clone()) else { return Vec::new() };
    let (axis, at, count) = edit.shift();
    let sheets: Vec<String> = workbook.sheets.iter().map(|s| s.name.clone()).collect();
    let mut changed = Vec::new();
    for (index, ws) in workbook.sheets.iter().enumerate() {
        let own = ws.name.clone();
        let mut apply = |sheet: &mut Sheet| {
            if index == target {
                change_sheet(sheet, axis, at, count);
            }
            rewrite_rules(sheet, &|f| adjust_references_in(f, &sheets, &own, &target_name, axis, at, count));
            for cell in sheet.cells.iter_mut() {
                if let Some(f) = &cell.formula {
                    let new = adjust_references_in(f, &sheets, &own, &target_name, axis, at, count);
                    if new != *f {
                        cell.formula = Some(new);
                        changed.push((index, cell.row, cell.column));
                    }
                }
            }
        };
        match ws.slide {
            Some(id) => {
                let Some(slide) = presentation.slide_mut(id) else { continue };
                if index == target {
                    slide.ensure_sheet_anchors();
                }
                let (old_cell_images, old_xs, old_ys) = if index == target {
                    if let Some(sh) = slide.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Sheet(_))) {
                        if let ShapeKind::Sheet(sheet) = &sh.kind {
                            (sheet.cell_images.clone(), sheet.column_offsets().to_vec(), sheet.row_offsets().to_vec())
                        } else {
                            (Vec::new(), Vec::new(), Vec::new())
                        }
                    } else {
                        (Vec::new(), Vec::new(), Vec::new())
                    }
                } else {
                    (Vec::new(), Vec::new(), Vec::new())
                };

                for shape in slide.shapes.iter_mut() {
                    if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                        let s = Arc::make_mut(sheet);
                        apply(s);
                        if index == target {
                            // The grid's size.
                            shape.frame.width = s.columns.iter().sum();
                            shape.frame.height = s.rows.iter().sum();
                        }
                    }
                }

                if index == target && !old_cell_images.is_empty() {
                    let (new_xs, new_ys, new_cell_images) = if let Some(sh) = slide.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Sheet(_))) {
                        if let ShapeKind::Sheet(sheet) = &sh.kind {
                            (sheet.column_offsets().to_vec(), sheet.row_offsets().to_vec(), sheet.cell_images.clone())
                        } else {
                            (Vec::new(), Vec::new(), Vec::new())
                        }
                    } else {
                        (Vec::new(), Vec::new(), Vec::new())
                    };

                    let mut shapes_to_remove = std::collections::HashSet::new();
                    for old_img in &old_cell_images {
                        let old_c = old_img.column as usize;
                        let old_r = old_img.row as usize;
                        if old_c + 1 >= old_xs.len() || old_r + 1 >= old_ys.len() {
                            continue;
                        }
                        let (ox0, oy0) = (old_xs[old_c], old_ys[old_r]);
                        let (ox1, oy1) = (old_xs[old_c + 1], old_ys[old_r + 1]);

                        let new_img = new_cell_images.iter().find(|img| {
                            match axis {
                                Axis::Rows => move_index(old_img.row, at, count) == Some(img.row) && img.column == old_img.column,
                                Axis::Columns => move_index(old_img.column, at, count) == Some(img.column) && img.row == old_img.row,
                            }
                        });

                        for shape in slide.shapes.iter_mut() {
                            if matches!(shape.kind, ShapeKind::Picture(_)) {
                                let cx = shape.frame.x + shape.frame.width / 2;
                                let cy = shape.frame.y + shape.frame.height / 2;
                                if (ox0..=ox1).contains(&cx) && (oy0..=oy1).contains(&cy) {
                                    if let Some(target_img) = new_img {
                                        let tc = target_img.column as usize;
                                        let tr = target_img.row as usize;
                                        if tc + 1 < new_xs.len() && tr + 1 < new_ys.len() {
                                            let (nx0, ny0) = (new_xs[tc], new_ys[tr]);
                                            let (nx1, ny1) = (new_xs[tc + 1], new_ys[tr + 1]);
                                            let (cw, ch) = ((nx1 - nx0).max(1), (ny1 - ny0).max(1));
                                            let (w, h) = (shape.frame.width.max(1), shape.frame.height.max(1));
                                            let scale = (cw as f64 / w as f64).min(ch as f64 / h as f64);
                                            let (fw, fh) = ((w as f64 * scale) as i64, (h as f64 * scale) as i64);
                                            shape.frame = EmuRect::new(nx0 + (cw - fw) / 2, ny0 + (ch - fh) / 2, fw.max(1), fh.max(1));
                                        }
                                    } else {
                                        shapes_to_remove.insert(shape.id);
                                    }
                                    break;
                                }
                            }
                        }
                    }
                    if !shapes_to_remove.is_empty() {
                        slide.shapes.retain(|s| !shapes_to_remove.contains(&s.id));
                    }
                }
                if index == target && !slide.shape_anchors.is_empty() {
                    let placements: Vec<(ShapeId, crate::model::ObjectPlacement)> = slide
                        .shapes
                        .iter()
                        .map(|s| (s.id, crate::sheet_anchor::effective_placement(slide, s)))
                        .collect();
                    for (sid, placement) in placements {
                        if let Some(anchor) = slide.shape_anchors.get_mut(&sid) {
                            *anchor = crate::sheet_anchor::shift_anchor(*anchor, placement, axis, at, count);
                        }
                    }
                    slide.sync_anchored_shapes();
                }
            }
            None => {
                if let Some(hidden) = presentation.workbook.as_mut().and_then(|w| Arc::make_mut(w).sheets[index].hidden.as_mut()) {
                    apply(Arc::make_mut(hidden));
                }
            }
        }
    }
    // Defined names and chart references refer to sheets by name.
    if let Some(wb) = presentation.workbook.as_mut() {
        let wb = Arc::make_mut(wb);
        for name in wb.names.iter_mut() {
            let own = name.sheet.and_then(|i| workbook.sheets.get(i)).map_or(target_name.as_str(), |s| s.name.as_str()).to_string();
            name.formula = adjust_name_references_in(&name.formula, &sheets, &own, &target_name, axis, at, count);
        }
    }
    crate::chart_refresh::rewrite_chart_references(presentation, &|f| adjust_references_in(f, &sheets, "", &target_name, axis, at, count));
    rewrite_pivot_sources(presentation, &|f| adjust_references_in(f, &sheets, "", &target_name, axis, at, count));
    changed
}

/// The formula cells whose text a structural change leaves as it is but whose value may be another (K0332): those with a 3-D reference over the changed sheet
/// (`Jan:Mar!A2`, which does not move), those that ask which sheet it is or how many there are, and those that named a sheet before there was one. The others are
/// `formulas_after`'s.
pub(crate) fn other_values(presentation: &Presentation, before: &crate::sheet::Workbook, edit: &StructureEdit) -> Vec<(usize, u32, u32)> {
    if matches!(edit, StructureEdit::HideSheet { .. } | StructureEdit::Insert { .. }) {
        return Vec::new();
    }
    // The name of a sheet that was not there.
    let new = match edit {
        StructureEdit::AddSheet { name, .. } | StructureEdit::RenameSheet { name, .. } => Some(name.to_lowercase()),
        _ => None,
    };
    let of_sheets = !matches!(edit, StructureEdit::Delete { .. });
    let place = |name: &str| before.sheets.iter().position(|s| s.name.to_lowercase() == name.to_lowercase());
    let over = |formula: &str| {
        let upper = |call: &str| formula.as_bytes().windows(call.len()).any(|w| w.eq_ignore_ascii_case(call.as_bytes()));
        if of_sheets && (upper("SHEET(") || upper("SHEETS(")) {
            return true;
        }
        if let Some(new) = &new {
            return formula.contains('!') && formula.to_lowercase().contains(new.as_str());
        }
        // (Read only where a sheet's name has a `:` before it or in it: most formulas of a big workbook have none.)
        if !formula.contains(':') || !formula.contains('!') {
            return false;
        }
        ibis_calc::formula::lexer::tokenize(formula).is_ok_and(|tokens| {
            tokens.iter().any(|t| match &t.token {
                ibis_calc::formula::lexer::Token::Sheet { first, last: Some(last), book: None, .. } => match (place(first), place(last)) {
                    (Some(a), Some(b)) => matches!(edit, StructureEdit::MoveSheet { .. }) || (a.min(b)..=a.max(b)).contains(&edit.sheet()),
                    _ => false,
                },
                _ => false,
            })
        })
    };
    let view = crate::sheet_calc::BookView::new(presentation);
    let cells = view.formula_cells();
    use ibis_calc::eval::Book;
    cells.into_iter().filter(|&(s, r, c)| view.formula(s, r, c).is_some_and(over)).collect()
}

/// Where a formula given to [`rewrite_formulas`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    /// The sheet's index; a defined name's own sheet, or `usize::MAX` for a name of the whole book and for what a chart or a pivot table reads.
    pub sheet: usize,
    /// The cell (row, column), if it is a cell's.
    pub cell: Option<(u32, u32)>,
    /// A defined name's formula, whose references without a `$` are seen from the cell that uses it.
    pub name: bool,
}

/// Every formula of the workbook (and every defined name) passed through
/// `f` (given where it is); the cells whose formula changed.
pub(crate) fn rewrite_formulas(presentation: &mut Presentation, f: &dyn Fn(Place, &str) -> String) -> Vec<(usize, u32, u32)> {
    let Some(workbook) = presentation.workbook.clone() else { return Vec::new() };
    let mut changed = Vec::new();
    for (index, ws) in workbook.sheets.iter().enumerate() {
        let mut apply = |sheet: &mut Sheet| {
            rewrite_rules(sheet, &|text| f(Place { sheet: index, cell: None, name: false }, text));
            for cell in sheet.cells.iter_mut() {
                if let Some(text) = &cell.formula {
                    let new = f(Place { sheet: index, cell: Some((cell.row, cell.column)), name: false }, text);
                    if new != *text {
                        cell.formula = Some(new);
                        changed.push((index, cell.row, cell.column));
                    }
                }
            }
        };
        match ws.slide {
            Some(id) => {
                if let Some(slide) = presentation.slide_mut(id) {
                    for shape in slide.shapes.iter_mut() {
                        if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                            apply(Arc::make_mut(sheet));
                        }
                    }
                }
            }
            None => {
                if let Some(h) = presentation.workbook.as_mut().and_then(|w| Arc::make_mut(w).sheets[index].hidden.as_mut()) {
                    apply(Arc::make_mut(h));
                }
            }
        }
    }
    if let Some(wb) = presentation.workbook.as_mut() {
        for name in Arc::make_mut(wb).names.iter_mut() {
            name.formula = f(Place { sheet: name.sheet.unwrap_or(usize::MAX), cell: None, name: true }, &name.formula);
        }
    }
    let elsewhere = Place { sheet: usize::MAX, cell: None, name: false };
    crate::chart_refresh::rewrite_chart_references(presentation, &|r| f(elsewhere, r));
    rewrite_pivot_sources(presentation, &|r| f(elsewhere, r));
    changed
}

/// The cells every pivot table takes its data from, of the shown and of the hidden sheets, as references passed through `f`.
fn rewrite_pivot_sources(presentation: &mut Presentation, f: &dyn Fn(&str) -> String) {
    on_every_sheet(presentation, &|sheet| {
        let new: Vec<_> = sheet.pivots.iter().map(|p| p.source.followed(f)).collect();
        new.iter().any(Option::is_some).then_some(new)
    }, &|sheet, new| {
        for (pivot, source) in sheet.pivots.iter_mut().zip(new) {
            if let Some(source) = source {
                pivot.source = source;
            }
        }
    });
}

/// `change` made in the sheets, shown and hidden, in which `find` finds something (the others are not copied).
fn on_every_sheet<T>(presentation: &mut Presentation, find: &dyn Fn(&Sheet) -> Option<T>, change: &dyn Fn(&mut Sheet, T)) {
    for shape in presentation.slides.iter_mut().flat_map(|s| &mut s.shapes) {
        if let ShapeKind::Sheet(sheet) = &mut shape.kind
            && let Some(found) = find(sheet)
        {
            change(Arc::make_mut(sheet), found);
        }
    }
    let hidden: Vec<(usize, T)> = presentation.workbook.iter().flat_map(|w| w.sheets.iter().enumerate()).filter_map(|(i, s)| Some((i, find(s.hidden.as_deref()?)?))).collect();
    if hidden.is_empty() {
        return;
    }
    let Some(workbook) = presentation.workbook.as_mut().map(Arc::make_mut) else { return };
    for (i, found) in hidden {
        if let Some(sheet) = workbook.sheets[i].hidden.as_mut() {
            change(Arc::make_mut(sheet), found);
        }
    }
}

fn apply_sheet_edit(presentation: &mut Presentation, edit: &StructureEdit) -> Vec<(usize, u32, u32)> {
    let Some(workbook) = presentation.workbook.clone() else { return Vec::new() };
    match edit {
        StructureEdit::AddSheet { sheet, name, slide, shape, content } => {
            // The slide goes after the slides of the sheets before it.
            let at = workbook.sheets[..(*sheet).min(workbook.sheets.len())].iter().filter_map(|s| s.slide).filter_map(|id| presentation.slide_index(id)).max().map_or(0, |i| i + 1);
            let mut new = Slide::new(*slide);
            new.name = Some(name.clone());
            let frame = EmuRect::new(0, 0, content.columns.iter().sum(), content.rows.iter().sum());
            // The page is what the sheet uses (A1 on a new sheet), not its whole grid: the page break preview
            // shows that range and greys the rest, and printing it prints that (sheet_command.rs `used_extents`).
            let (w, h) = crate::sheet_command::used_cells_corner(content);
            new.size = Some(crate::geometry::EmuSize::new(w.max(1), h.max(1)));
            new.shapes.push(Shape { id: *shape, frame, rotation: 0, flip_h: false, flip_v: false, kind: ShapeKind::Sheet(content.clone()), floating: None });
            presentation.slides.insert(at.min(presentation.slides.len()), new);
            let wb = Arc::make_mut(presentation.workbook.as_mut().unwrap());
            wb.sheets.insert(*sheet, WorkbookSheet { name: name.clone(), state: Default::default(), slide: Some(*slide), hidden: None, other: false, hidden_shapes: Vec::new() });
            for n in wb.names.iter_mut() {
                if let Some(i) = n.sheet.as_mut()
                    && *i >= *sheet
                {
                    *i += 1;
                }
            }
            Vec::new()
        }
        StructureEdit::DeleteSheet { sheet } => {
            let Some(ws) = workbook.sheets.get(*sheet) else { return Vec::new() };
            let name = ws.name.clone();
            let sheets: Vec<String> = workbook.sheets.iter().map(|s| s.name.clone()).collect();
            if let Some(id) = ws.slide
                && let Some(i) = presentation.slide_index(id)
            {
                presentation.slides.remove(i);
            }
            {
                let wb = Arc::make_mut(presentation.workbook.as_mut().unwrap());
                wb.sheets.remove(*sheet);
                wb.names.retain(|n| n.sheet != Some(*sheet));
                for n in wb.names.iter_mut() {
                    if let Some(i) = n.sheet.as_mut()
                        && *i > *sheet
                    {
                        *i -= 1;
                    }
                }
            }
            rewrite_formulas(presentation, &|_, f| ibis_calc::formula::remove_sheet_in(f, &sheets, &name))
        }
        StructureEdit::MoveSheet { sheet, to } => {
            let (from, to) = (*sheet, *to);
            let count = workbook.sheets.len();
            if from >= count || to >= count || from == to {
                return Vec::new();
            }
            let wb = Arc::make_mut(presentation.workbook.as_mut().unwrap());
            let moved = wb.sheets.remove(from);
            wb.sheets.insert(to, moved);
            // Sheet indexes of names: the permutation.
            let new_index = |i: usize| -> usize {
                if i == from {
                    to
                } else if from < to && i > from && i <= to {
                    i - 1
                } else if to < from && i >= to && i < from {
                    i + 1
                } else {
                    i
                }
            };
            for n in wb.names.iter_mut() {
                if let Some(i) = n.sheet.as_mut() {
                    *i = new_index(*i);
                }
            }
            // The slides follow the workbook's order.
            let order: Vec<SlideId> = wb.sheets.iter().filter_map(|s| s.slide).collect();
            presentation.slides.sort_by_key(|s| order.iter().position(|id| *id == s.id).unwrap_or(usize::MAX));
            Vec::new()
        }
        StructureEdit::HideSheet { sheet, hidden, slide, shape } => {
            let Some(ws) = workbook.sheets.get(*sheet) else { return Vec::new() };
            if *hidden {
                let Some(id) = ws.slide else { return Vec::new() };
                let Some(i) = presentation.slide_index(id) else { return Vec::new() };
                let removed = presentation.slides.remove(i);
                let content = removed.shapes.iter().find_map(|s| match &s.kind {
                    ShapeKind::Sheet(sheet) => Some(sheet.clone()),
                    _ => None,
                });
                let wb = Arc::make_mut(presentation.workbook.as_mut().unwrap());
                let entry = &mut wb.sheets[*sheet];
                entry.slide = None;
                // The page's other shapes go with it and come back when it is shown (K0320).
                entry.hidden_shapes = removed.shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))).cloned().collect();
                entry.hidden = content;
                entry.state = crate::sheet::SheetState::Hidden;
            } else {
                let Some(content) = ws.hidden.clone() else { return Vec::new() };
                let at = workbook.sheets[..*sheet].iter().filter_map(|s| s.slide).filter_map(|id| presentation.slide_index(id)).max().map_or(0, |i| i + 1);
                let mut new = Slide::new(*slide);
                new.name = Some(ws.name.clone());
                let frame = EmuRect::new(0, 0, content.columns.iter().sum(), content.rows.iter().sum());
                new.size = Some(crate::geometry::EmuSize::new(frame.width.max(1), frame.height.max(1)));
                new.shapes.push(Shape { id: *shape, frame, rotation: 0, flip_h: false, flip_v: false, kind: ShapeKind::Sheet(content), floating: None });
                new.shapes.extend(ws.hidden_shapes.iter().cloned());
                presentation.slides.insert(at.min(presentation.slides.len()), new);
                let wb = Arc::make_mut(presentation.workbook.as_mut().unwrap());
                let entry = &mut wb.sheets[*sheet];
                entry.slide = Some(*slide);
                entry.hidden = None;
                entry.hidden_shapes = Vec::new();
                entry.state = crate::sheet::SheetState::Visible;
            }
            Vec::new()
        }
        StructureEdit::RenameSheet { sheet, name } => {
            let Some(ws) = workbook.sheets.get(*sheet) else { return Vec::new() };
            let old = ws.name.clone();
            let sheets: Vec<String> = workbook.sheets.iter().map(|s| s.name.clone()).collect();
            if let Some(id) = ws.slide
                && let Some(s) = presentation.slide_mut(id)
            {
                s.name = Some(name.clone());
            }
            Arc::make_mut(presentation.workbook.as_mut().unwrap()).sheets[*sheet].name = name.clone();
            crate::chart_refresh::rename_pivot_sources(presentation, &old, name);
            rewrite_formulas(presentation, &|_, f| ibis_calc::formula::without_joined_quotes(&ibis_calc::formula::rename_sheet_in(f, &sheets, &old, name)))
        }
        _ => Vec::new(),
    }
}

/// Whether `name` can name a new sheet of the workbook (Excel's rules:
/// 1–31 characters, none of `[]:*?/\`, not starting or ending with `'`,
/// not "History", unique without regard to case).
pub fn valid_sheet_name(presentation: &Presentation, name: &str, except: Option<usize>) -> bool {
    let n = name.chars().count();
    if n == 0 || n > 31 || name.contains(['[', ']', ':', '*', '?', '/', '\\']) || name.starts_with('\'') || name.ends_with('\'') || name.eq_ignore_ascii_case("History") {
        return false;
    }
    presentation.workbook.as_ref().is_none_or(|w| !w.sheets.iter().enumerate().any(|(i, s)| Some(i) != except && s.name.to_lowercase() == name.to_lowercase()))
}

/// The name a copy of the sheet called `base` gets, as Excel names it: a name ending in a
/// number in parentheses ("業務管理(2610)", "Sheet1 (2)") counts that number up to the first
/// name not taken ("業務管理(2611)"); any other name gets " (2)" and on ("Sheet1 (2)").
/// Digits written with leading zeros keep their width ("(007)" → "(008)"). The name is kept
/// within 31 characters by cutting the text before the parentheses.
pub fn copy_sheet_name(presentation: &Presentation, base: &str) -> String {
    let chars: Vec<char> = base.chars().collect();
    let counted = (chars.last() == Some(&')'))
        .then(|| {
            let digits_end = chars.len() - 1;
            let digits_start = chars[..digits_end].iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |i| i + 1);
            (digits_start < digits_end && digits_start > 0 && chars[digits_start - 1] == '(' && digits_end - digits_start <= 18)
                .then(|| (digits_start - 1, chars[digits_start..digits_end].iter().collect::<String>()))
        })
        .flatten();
    let (stem, first, width, spaced): (String, u64, usize, bool) = match counted {
        Some((open, digits)) => {
            let width = if digits.starts_with('0') && digits.len() > 1 { digits.len() } else { 0 };
            (chars[..open].iter().collect(), digits.parse::<u64>().unwrap_or(0).saturating_add(1), width, false)
        }
        None => (base.to_string(), 2, 0, true),
    };
    let mut n = first;
    loop {
        let number = format!("{n:0width$}");
        let tail = format!("{}({number})", if spaced { " " } else { "" });
        let room = 31usize.saturating_sub(tail.chars().count());
        let name = format!("{}{tail}", stem.chars().take(room).collect::<String>());
        if valid_sheet_name(presentation, &name, None) {
            return name;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Unsaved;

    #[test]
    fn measured_rows_follow_inserted_and_deleted_rows() {
        let mut sheet = Sheet { measured_rows: Unsaved(vec![1, 4, 6]), fitted_rows: Unsaved([(1, 10), (4, 40), (6, 60)].into()), rows: vec![5; 10], ..Sheet::default() };
        change_sheet(&mut sheet, Axis::Rows, 3, 2);
        assert_eq!(sheet.measured_rows.0, vec![1, 6, 8]);
        assert_eq!(sheet.fitted_rows.0, [(1, 10), (6, 40), (8, 60)].into());
        change_sheet(&mut sheet, Axis::Rows, 0, -2);
        assert_eq!(sheet.measured_rows.0, vec![4, 6]);
        assert_eq!(sheet.fitted_rows.0, [(4, 40), (6, 60)].into());
    }

    #[test]
    fn copy_names_count_up_the_number_in_parentheses() {
        let mut presentation = Presentation::default();
        let mut workbook = crate::sheet::Workbook::default();
        workbook.sheets.clear();
        for name in ["業務管理(2610)", "業務管理(2611)", "Sheet1", "Sheet1 (2)", "Rep(007)"] {
            workbook.sheets.push(WorkbookSheet { name: name.to_string(), state: Default::default(), slide: None, hidden: None, other: false, hidden_shapes: Vec::new() });
        }
        presentation.workbook = Some(Arc::new(workbook));
        // A taken number is skipped; the text before the parentheses is kept as it is.
        assert_eq!(copy_sheet_name(&presentation, "業務管理(2610)"), "業務管理(2612)");
        assert_eq!(copy_sheet_name(&presentation, "業務管理(2611)"), "業務管理(2612)");
        assert_eq!(copy_sheet_name(&presentation, "Sheet1"), "Sheet1 (3)");
        assert_eq!(copy_sheet_name(&presentation, "Sheet1 (2)"), "Sheet1 (3)");
        assert_eq!(copy_sheet_name(&presentation, "Rep(007)"), "Rep(008)");
        // Past Excel's own limit of 32768 the count goes on.
        assert_eq!(copy_sheet_name(&presentation, "計(32768)"), "計(32769)");
        assert_eq!(copy_sheet_name(&presentation, "計(99999)"), "計(100000)");
        // "()" and "(x)" are not counts.
        assert_eq!(copy_sheet_name(&presentation, "A()"), "A() (2)");
        assert_eq!(copy_sheet_name(&presentation, "(5)"), "(6)");
        // Kept within 31 characters.
        let long = format!("{}(9)", "あ".repeat(27));
        let copy = copy_sheet_name(&presentation, &long);
        assert_eq!(copy.chars().count(), 31);
        assert!(copy.ends_with("(10)"));
    }

    #[test]
    fn moving() {
        assert_eq!(move_index(5, 3, 2), Some(7));
        assert_eq!(move_index(2, 3, 2), Some(2));
        assert_eq!(move_index(3, 3, -2), None);
        assert_eq!(move_index(6, 3, -2), Some(4));
        let r = CellRange { first_row: 1, last_row: 5, first_column: 0, last_column: 0 };
        assert_eq!(move_range(r, Axis::Rows, 2, 3).unwrap().last_row, 8);
        assert_eq!(move_range(r, Axis::Rows, 0, -2).unwrap(), CellRange { first_row: 0, last_row: 3, first_column: 0, last_column: 0 });
        assert!(move_range(r, Axis::Rows, 1, -5).is_none());
    }
}

/// Conditional formulas follow the same structural reference changes as cells.
/// The formulas of the sheet's conditional formats and data validations, and the data of its sparklines, passed through `f`. A sparkline whose data is gone goes
/// (the file keeps it, as `#REF!`).
fn rewrite_rules(sheet: &mut Sheet, f: &dyn Fn(&str) -> String) {
    sheet.map_validation_formulas(f);
    for g in &mut sheet.sparklines {
        if let Some(text) = &mut g.date_range {
            *text = f(text);
        }
        g.sparklines.retain_mut(|s| {
            let of = |row: u32, column: u32| format!("{}{}", crate::sheet::cell_name(column, 0).trim_end_matches('1'), row + 1);
            let prefix = s.sheet.as_ref().map(|n| format!("{}!", ibis_calc::formula::quote_sheet(n))).unwrap_or_default();
            let text = format!("{prefix}{}:{}", of(s.data.first_row, s.data.first_column), of(s.data.last_row, s.data.last_column));
            let new = f(&text);
            if new == text {
                return true;
            }
            let Ok(ibis_calc::formula::Expr::Ref(r)) = ibis_calc::formula::parse(&new) else { return false };
            s.sheet = r.sheet.map(|x| x.first);
            s.data = CellRange { first_row: r.start.row, first_column: r.start.column, last_row: r.end.row, last_column: r.end.column };
            true
        });
    }
    sheet.sparklines.retain(|g| !g.sparklines.is_empty());
    use crate::sheet::{CfKind, CfValue};
    let point = |v: &mut CfValue| { if v.kind == "formula" { if let Some(text) = &mut v.value { *text = f(text); } } };
    for cf in &mut sheet.conditional {
        for r in &mut cf.rules {
            match &mut r.kind {
                CfKind::Expression(text) => *text = f(text),
                CfKind::CellIs { formulas, .. } => { for text in formulas { *text = f(text); } },
                CfKind::ColorScale(points) => { for (v, _) in points { point(v); } },
                CfKind::DataBar { min, max, .. } => { point(min); point(max); },
                CfKind::IconSet { values, .. } => { for v in values { point(v); } },
                _ => {},
            }
        }
    }
}
