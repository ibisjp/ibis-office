// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The size of a limited grid (#273, the design `tasks/doc/design/273-limited-grid.md`): a sheet's grid is A1 to a last column and a last row, kept in the file as a hidden
//! defined name of the sheet, `_ibis_grid`, whose reference is `Sheet1!$A$1:$E$10` (ECMA-376 18.2.5: a name of any text but `_xlnm.`'s, local to a sheet by `localSheetId`,
//! `hidden`). The name is a reference, so a row or a column put in or taken out inside it moves its last row or column as Excel does for any name.

use crate::sheet::{DefinedName, Workbook};

/// The name of the defined name.
pub const GRID_NAME: &str = "_ibis_grid";
/// The most columns and rows a limited grid has (the user's decision, 2026-11-29: 100 columns and 1000 rows).
pub const MAX_GRID_COLUMNS: u32 = 100;
pub const MAX_GRID_ROWS: u32 = 1000;

/// The columns and rows of the grid the name of `workbook`'s sheet `index` says, if it has one that reads as `A1:<last>` within the limits (a reference that does not start at A1, is
/// empty, is `#REF!`, is on another sheet's cells or is larger than the limits is no size: the grid is then what the cells and the setting say).
pub fn named_grid(workbook: &Workbook, index: usize) -> Option<(u32, u32)> {
    let name = workbook.names.iter().find(|n| n.name.eq_ignore_ascii_case(GRID_NAME) && n.sheet == Some(index))?;
    let (_, range) = name.formula.rsplit_once('!')?;
    let (first, last) = range.split_once(':')?;
    let (first, last) = (ibis_calc::formula::parser::parse_cell(first.trim())?, ibis_calc::formula::parser::parse_cell(last.trim())?);
    if first.row != 0 || first.column != 0 || last.column >= MAX_GRID_COLUMNS || last.row >= MAX_GRID_ROWS {
        return None;
    }
    Some((last.column + 1, last.row + 1))
}

/// The reference text of a grid of `columns` and `rows` on the sheet called `sheet_name`.
pub fn grid_formula(sheet_name: &str, columns: u32, rows: u32) -> String {
    let last = crate::sheet::cell_name(columns.saturating_sub(1).min(MAX_GRID_COLUMNS - 1), 0);
    let last = last.trim_end_matches('1');
    format!("{}!$A$1:${}${}", ibis_calc::formula::quote_sheet(sheet_name), last, rows.clamp(1, MAX_GRID_ROWS))
}

/// Make the name of sheet `index` say `columns` x `rows` (replacing the one it has).
pub fn set_named_grid(workbook: &mut Workbook, index: usize, columns: u32, rows: u32) {
    let columns = columns.clamp(1, MAX_GRID_COLUMNS);
    let rows = rows.clamp(1, MAX_GRID_ROWS);
    let Some(sheet_name) = workbook.sheets.get(index).map(|s| s.name.clone()) else { return };
    workbook.names.retain(|n| !(n.name.eq_ignore_ascii_case(GRID_NAME) && n.sheet == Some(index)));
    workbook.names.push(DefinedName { name: GRID_NAME.into(), sheet: Some(index), formula: grid_formula(&sheet_name, columns, rows), hidden: true });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_text_and_its_reading_agree() {
        assert_eq!(grid_formula("Sheet1", 5, 10), "Sheet1!$A$1:$E$10");
        assert_eq!(grid_formula("My Sheet", 7, 15), "'My Sheet'!$A$1:$G$15");
        assert_eq!(grid_formula("S", 100, 1000), "S!$A$1:$CV$1000");
    }
}
