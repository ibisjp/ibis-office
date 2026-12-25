// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a protected sheet refuses: the one rule of the screen and of the MCP tools (K0402).
use std::collections::HashSet;

use crate::model::SlideId;
use crate::sheet::{CellRange, Sheet};
use crate::sheet_command::{Axis, SheetCommand, StyleChange};
use crate::sheet_limits::{MAX_COLUMNS, MAX_ROWS};

/// What an operation needs on a protected sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guarded {
    /// Changing the cells' content (locked ones refused).
    Cells,
    /// Typing into a label of a pivot table (renaming it): like `Cells` for a protected sheet, but not refused by the table.
    PivotLabel,
    FormatCells,
    FormatColumns,
    FormatRows,
    InsertColumns,
    InsertRows,
    DeleteColumns,
    DeleteRows,
    Sort,
    AutoFilter,
    InsertHyperlinks,
    Objects,
    /// Putting the AutoFilter on the ranges, or taking it off: only the criteria of the one that is there may be changed (with the permission).
    AutoFilterOf,
    /// No permission lets it be done (merging, a validation, a table, groups, subtotals, the lock itself).
    Unprotected,
}

/// What the size of a line, and whether it is shown, are to the sheet's protection.
pub fn size_guard(axis: Axis) -> Guarded {
    match axis {
        Axis::Rows => Guarded::FormatRows,
        Axis::Columns => Guarded::FormatColumns,
    }
}

impl Guarded {
    /// The permission (a field of `ProtectionAllowed`) that lets it be done by itself; `None` for the cells' content, which only unlocked cells let, and for what none lets.
    pub fn permission(self) -> Option<&'static str> {
        Some(match self {
            Guarded::Cells | Guarded::PivotLabel | Guarded::AutoFilterOf | Guarded::Unprotected => return None,
            Guarded::FormatCells => "format_cells",
            Guarded::FormatColumns => "format_columns",
            Guarded::FormatRows => "format_rows",
            Guarded::InsertColumns => "insert_columns",
            Guarded::InsertRows => "insert_rows",
            Guarded::DeleteColumns => "delete_columns",
            Guarded::DeleteRows => "delete_rows",
            Guarded::Sort => "sort",
            Guarded::AutoFilter => "auto_filter",
            Guarded::InsertHyperlinks => "insert_hyperlinks",
            Guarded::Objects => "objects",
        })
    }
}

/// What a command asks of the protection of a sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtectionNeed {
    /// Nothing of a sheet's protection (the window's view, the page, the workbook; the workbook's structure has its own protection, which the command itself respects).
    Nothing,
    /// All of these, on the cells of the ranges.
    All(SlideId, Vec<Guarded>, Vec<CellRange>),
    /// The sheet of the name not protected (`Guarded::Unprotected`), if there is one.
    UnprotectedSheet(String),
    /// What Excel does was not measured (K0402): let through.
    Undecided,
}

impl SheetCommand {
    /// What the command asks of the protection of its sheet. (No `_`: a new command has to say it.)
    pub fn protection_need(&self) -> ProtectionNeed {
        use Guarded as G;
        use ProtectionNeed::{All, Nothing, Undecided};
        use SheetCommand as C;
        let one = |row: u32, column: u32| CellRange { first_row: row, last_row: row, first_column: column, last_column: column };
        let cells = |sheet: &SlideId, ranges: Vec<CellRange>| All(*sheet, vec![G::Cells], ranges);
        let of = |sheet: &SlideId, what: G| All(*sheet, vec![what], Vec::new());
        match self {
            C::SetCells { sheet, edits } => cells(sheet, edits.iter().map(|e| one(e.row, e.column)).collect()),
            C::PasteCells { sheet, cells: put } => cells(sheet, put.iter().map(|c| one(c.row, c.column)).collect()),
            C::SetRuns { sheet, row, column, .. } | C::SetCellPhonetic { sheet, row, column, .. } => cells(sheet, vec![one(*row, *column)]),
            C::ClearDataTable { sheet, range } => cells(sheet, vec![*range]),
            C::MoveCells { sheet, from, row, column } => {
                let to = CellRange { first_row: *row, last_row: row + (from.last_row - from.first_row), first_column: *column, last_column: column + (from.last_column - from.first_column) };
                cells(sheet, vec![*from, to])
            }
            C::Sort { sheet, range, .. } | C::SortByKeys { sheet, range, .. } => All(*sheet, vec![G::Sort, G::Cells], vec![*range]),
            // Whether a cell is locked, and whether its formula is hidden, are the protection's own.
            C::SetFormat { sheet, change: StyleChange::Locked(_) | StyleChange::FormulaHidden(_), .. } => of(sheet, G::Unprotected),
            C::SetFormat { sheet, .. }
            | C::AddConditional { sheet, .. }
            | C::UpdateConditional { sheet, .. }
            | C::DuplicateConditionalRule { sheet, .. }
            | C::DeleteConditionalRule { sheet, .. }
            | C::MoveConditionalRule { sheet, .. }
            | C::SetConditionalStop { sheet, .. }
            | C::ClearConditional { sheet, .. } => of(sheet, G::FormatCells),
            C::ClearFormats { sheet, ranges } => All(*sheet, vec![G::FormatCells, G::Cells], ranges.clone()),
            C::Merge { sheet, .. }
            | C::Unmerge { sheet, .. }
            | C::SetValidation { sheet, .. }
            | C::SetTable { sheet, .. }
            | C::InsertOrDeleteCells { sheet, .. }
            | C::Group { sheet, .. }
            | C::Ungroup { sheet, .. }
            | C::RemoveDuplicates { sheet, .. }
            | C::ApplySubtotal { sheet, .. }
            | C::RemoveSubtotal { sheet, .. } => of(sheet, G::Unprotected),
            C::Insert { sheet, axis, .. } => of(sheet, if *axis == Axis::Rows { G::InsertRows } else { G::InsertColumns }),
            // (The lines whose cells are all unlocked.)
            C::Delete { sheet, axis: Axis::Rows, at, count } => All(*sheet, vec![G::DeleteRows, G::Cells], vec![CellRange { first_row: *at, last_row: at + count.max(&1) - 1, first_column: 0, last_column: MAX_COLUMNS - 1 }]),
            C::Delete { sheet, axis: Axis::Columns, at, count } => All(*sheet, vec![G::DeleteColumns, G::Cells], vec![CellRange { first_row: 0, last_row: MAX_ROWS - 1, first_column: *at, last_column: at + count.max(&1) - 1 }]),
            C::SetSize { sheet, axis, .. } | C::SetHidden { sheet, axis, .. } => of(sheet, size_guard(*axis)),
            C::SetColumnWidthAuto { sheet, .. } | C::SetColumnWidthFitted { sheet, .. } => of(sheet, G::FormatColumns),
            C::SetRowHeightFitted { sheet, .. } => of(sheet, G::FormatRows),
            C::SetHyperlink { sheet, range, .. } => All(*sheet, vec![G::InsertHyperlinks, G::Cells], vec![*range]),
            C::SetAutoFilter { sheet, filter } => All(*sheet, vec![G::AutoFilterOf], filter.iter().map(|f| f.range).collect()),
            C::SetTableFilter { sheet, .. } => of(sheet, G::AutoFilter),
            C::SetComment { sheet, .. } | C::SetThreadedComment { sheet, .. } | C::EditControl { sheet, .. } | C::PlacePictureInCell { sheet, .. } | C::PlacePictureOverCells { sheet, .. } => of(sheet, G::Objects),
            // A query's sheet is written again as text imported again is, which Excel refuses whatever is allowed (a query's own run was not measured); the first time a sheet is made.
            C::LoadQuery { query, .. } => query.output.clone().map_or(Nothing, ProtectionNeed::UnprotectedSheet),
            C::PasteMerge { .. }
            | C::CollapseGroup { .. }
            | C::ShowOutlineLevel { .. }
            | C::SetDataTable { .. }
            | C::AdvancedFilter { .. }
            | C::Consolidate { .. }
            | C::AddScenario { .. }
            | C::EditScenario { .. }
            | C::DeleteScenario { .. }
            | C::ShowScenario { .. }
            | C::MergeScenarios { .. }
            | C::EditSlicer { .. }
            | C::EditTimeline { .. }
            | C::MoveChart { .. }
            | C::ReplaceSheet { .. }
            | C::SetPhoneticProperties { .. }
            | C::AddSparklineGroup { .. }
            | C::EditSparklineGroup { .. }
            | C::DeleteSparklineGroup { .. }
            | C::ClearSparklines { .. }
            | C::BreakExternalLink { .. } => Undecided,
            C::SetCalculationCompatibilityVersion { .. }
            | C::SetCalculationMode { .. }
            | C::SetCalculationOnSave { .. }
            | C::SetFullPrecision { .. }
            | C::SetIterativeCalculation { .. }
            | C::CalculateNow
            | C::CalculateSheet { .. }
            | C::Restore(..)
            | C::RestoreAll { .. }
            | C::RestoreSheetSizes(..)
            | C::RestoreSizes { .. }
            | C::SetName { .. }
            | C::MoveName { .. }
            | C::SetProtection { .. }
            | C::SetProtectedRanges { .. }
            | C::SetWorkbookProtection { .. }
            | C::SetWindowHidden { .. }
            | C::CreateScenarioSummary { .. }
            | C::CreateReportSheet { .. }
            | C::SetQueries { .. }
            | C::SetSolverNames { .. }
            | C::AddCustomView { .. }
            | C::DeleteCustomView { .. }
            | C::ShowCustomView { .. }
            | C::ShowPivotDetails { .. }
            | C::RefreshExternalBook { .. }
            | C::AddExternalBook { .. }
            | C::ChangeExternalBookSource { .. }
            | C::IgnoreErrors { .. }
            | C::ResetIgnoredErrors { .. }
            | C::SetTabColor { .. }
            | C::SetOutlineSummary { .. }
            | C::SetGridLines { .. }
            | C::SetHeadings { .. }
            | C::SetZoom { .. }
            | C::SetPageBreakPreview { .. }
            | C::SetPageLayout { .. }
            | C::SetShowRuler { .. }
            | C::SetShowFormulas { .. }
            | C::SetShowZeros { .. }
            | C::SetRightToLeft { .. }
            | C::SetHideInk { .. }
            | C::Freeze { .. }
            | C::Split { .. }
            | C::SetPrint { .. }
            | C::SetGrid { .. }
            | C::MoveSheet { .. }
            | C::CopySheet { .. }
            | C::InsertSheetFrom { .. }
            | C::HideSheet { .. }
            | C::AddSheet { .. }
            | C::DeleteSheet { .. }
            | C::RenameSheet { .. }
            | C::AddCustomCellStyle { .. }
            | C::DeleteCustomCellStyle { .. }
            | C::SetDocumentProperties(..)
            | C::SetShowPhonetic { .. } => Nothing,
        }
    }
}

impl Sheet {
    /// Whether the sheet is protected and refuses `what` on the ranges' cells. `unlocked`: the names of the ranges with a password that has been given.
    pub fn protection_refuses(&self, what: Guarded, ranges: &[CellRange], unlocked: &HashSet<String>) -> bool {
        let Some(p) = &self.protection else { return false };
        let a = p.allowed;
        match what {
            Guarded::Cells | Guarded::PivotLabel => self.locked_in(ranges, unlocked),
            Guarded::FormatCells => !a.format_cells,
            Guarded::FormatColumns => !a.format_columns,
            Guarded::FormatRows => !a.format_rows,
            Guarded::InsertColumns => !a.insert_columns,
            Guarded::InsertRows => !a.insert_rows,
            Guarded::DeleteColumns => !a.delete_columns,
            Guarded::DeleteRows => !a.delete_rows,
            Guarded::Sort => !a.sort,
            Guarded::AutoFilter => !a.auto_filter,
            Guarded::InsertHyperlinks => !a.insert_hyperlinks,
            Guarded::Objects => !a.objects,
            Guarded::AutoFilterOf => !a.auto_filter || !ranges.iter().any(|r| self.auto_filter.as_ref().is_some_and(|f| f.range == *r)),
            Guarded::Unprotected => true,
        }
    }

    /// Whether the sheet is protected and one of the ranges' cells is locked (its format, and no range that may be edited holds it).
    pub fn locked_in(&self, ranges: &[CellRange], unlocked: &HashSet<String>) -> bool {
        if self.protection.is_none() {
            return false;
        }
        ranges.iter().any(|r| {
            (r.first_row..=r.last_row).any(|row| {
                (r.first_column..=r.last_column).any(|column| {
                    let cell_unlocked = self.cell(row, column).is_some_and(|c| self.styles.get(c.style as usize).is_some_and(|s| s.unlocked));
                    if cell_unlocked {
                        return false;
                    }
                    let in_allowed_range = self.protected_ranges.iter().any(|pr| {
                        let in_range = pr.ranges.iter().any(|rg| row >= rg.first_row && row <= rg.last_row && column >= rg.first_column && column <= rg.last_column);
                        if !in_range {
                            return false;
                        }
                        let has_password = pr.hash.is_some() || pr.legacy.is_some();
                        !has_password || unlocked.contains(&pr.name)
                    });
                    !in_allowed_range
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::{CellKind, CellStyle, CellValue, PasswordHash, ProtectedRange, ProtectionAllowed, SheetCell, SheetProtection};

    fn range(first_row: u32, first_column: u32, last_row: u32, last_column: u32) -> CellRange {
        CellRange { first_row, first_column, last_row, last_column }
    }

    /// A1 unlocked, the rest locked.
    fn sheet() -> Sheet {
        let mut sheet = Sheet { styles: vec![CellStyle::default(), CellStyle { unlocked: true, ..CellStyle::default() }].into(), ..Sheet::default() };
        sheet.cells = vec![SheetCell { row: 0, column: 0, value: CellValue::Empty, text: String::new(), kind: CellKind::Empty, formula: None, style: 1, phonetic: None, runs: None }].into();
        sheet.protection = Some(SheetProtection::default());
        sheet
    }

    #[test]
    fn k0402_locked_cells_and_the_ranges_that_may_be_edited() {
        let none = HashSet::new();
        let mut s = sheet();
        assert!(!s.protection_refuses(Guarded::Cells, &[range(0, 0, 0, 0)], &none), "an unlocked cell");
        assert!(s.protection_refuses(Guarded::Cells, &[range(0, 0, 0, 1)], &none), "one of the two is locked");
        s.protected_ranges = vec![ProtectedRange { name: "free".into(), ranges: vec![range(1, 0, 3, 0)], ..Default::default() }, ProtectedRange { name: "word".into(), ranges: vec![range(5, 0, 5, 0)], hash: Some(PasswordHash::default()), ..Default::default() }];
        assert!(!s.protection_refuses(Guarded::Cells, &[range(1, 0, 3, 0)], &none), "a range without a password");
        assert!(s.protection_refuses(Guarded::Cells, &[range(5, 0, 5, 0)], &none), "a range with one that was not given");
        assert!(!s.protection_refuses(Guarded::Cells, &[range(5, 0, 5, 0)], &HashSet::from(["word".to_string()])), "and with one that was");
        s.protection = None;
        assert!(!s.protection_refuses(Guarded::Cells, &[range(8, 8, 9, 9)], &none) && !s.protection_refuses(Guarded::Sort, &[], &none), "not protected");
    }

    #[test]
    fn k0402_each_permission_lets_its_own_and_no_other() {
        type Flag = fn(&mut ProtectionAllowed) -> &mut bool;
        let flags: [(Guarded, Flag); 11] = [
            (Guarded::FormatCells, |a| &mut a.format_cells),
            (Guarded::FormatColumns, |a| &mut a.format_columns),
            (Guarded::FormatRows, |a| &mut a.format_rows),
            (Guarded::InsertColumns, |a| &mut a.insert_columns),
            (Guarded::InsertRows, |a| &mut a.insert_rows),
            (Guarded::DeleteColumns, |a| &mut a.delete_columns),
            (Guarded::DeleteRows, |a| &mut a.delete_rows),
            (Guarded::Sort, |a| &mut a.sort),
            (Guarded::AutoFilter, |a| &mut a.auto_filter),
            (Guarded::InsertHyperlinks, |a| &mut a.insert_hyperlinks),
            (Guarded::Objects, |a| &mut a.objects),
        ];
        for (allowed, flag) in &flags {
            let mut s = sheet();
            *flag(&mut s.protection.as_mut().unwrap().allowed) = true;
            for (asked, _) in &flags {
                assert_eq!(s.protection_refuses(*asked, &[], &HashSet::new()), asked != allowed, "{asked:?} with {allowed:?}");
            }
            assert!(allowed.permission().is_some());
        }
        assert_eq!(Guarded::Cells.permission(), None);
    }

    #[test]
    fn k0402_the_auto_filter_that_is_there_and_what_nothing_allows() {
        use crate::sheet::AutoFilter;
        let (mut s, none, there) = (sheet(), HashSet::new(), range(0, 0, 5, 1));
        s.auto_filter = Some(AutoFilter { range: there, columns: Vec::new() });
        assert!(s.protection_refuses(Guarded::AutoFilterOf, &[there], &none), "not allowed");
        s.protection.as_mut().unwrap().allowed.auto_filter = true;
        assert!(!s.protection_refuses(Guarded::AutoFilterOf, &[there], &none), "its criteria");
        assert!(s.protection_refuses(Guarded::AutoFilterOf, &[range(0, 0, 9, 1)], &none) && s.protection_refuses(Guarded::AutoFilterOf, &[], &none), "another range, and taken off");
        assert!(s.protection_refuses(Guarded::Unprotected, &[], &none));
        s.protection = None;
        assert!(!s.protection_refuses(Guarded::AutoFilterOf, &[], &none) && !s.protection_refuses(Guarded::Unprotected, &[], &none), "not protected");
    }

    #[test]
    fn k0402_what_the_commands_ask() {
        let id = SlideId(1);
        let r = range(1, 0, 4, 1);
        assert_eq!(SheetCommand::Sort { sheet: id, range: r, keys: vec![(0, true)], header: false }.protection_need(), ProtectionNeed::All(id, vec![Guarded::Sort, Guarded::Cells], vec![r]));
        assert_eq!(SheetCommand::MoveCells { sheet: id, from: r, row: 7, column: 2 }.protection_need(), ProtectionNeed::All(id, vec![Guarded::Cells], vec![r, range(7, 2, 10, 3)]), "where they are and where they go");
        assert_eq!(SheetCommand::Delete { sheet: id, axis: Axis::Rows, at: 3, count: 2 }.protection_need(), ProtectionNeed::All(id, vec![Guarded::DeleteRows, Guarded::Cells], vec![range(3, 0, 4, MAX_COLUMNS - 1)]), "all the cells of the rows");
        assert_eq!(SheetCommand::SetZoom { sheet: id, zoom: Some(150) }.protection_need(), ProtectionNeed::Nothing);
    }
}
