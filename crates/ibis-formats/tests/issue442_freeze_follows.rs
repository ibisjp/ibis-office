// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #442: rows and columns put in or taken out among the frozen ones move the place the panes are frozen at (tasks/doc/test-design/issue-440-441-442.md).
//! Every number here is what Excel 16.0.20625 has in `ActiveWindow.SplitColumn` and `SplitRow` after the same step (measured 2026-12-16).

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{CellRange, Command, Document, Sheet, SheetCommand, SlideId};
use ibis_formats::{Kind, SaveOptions, blank_file, open};

/// Frozen in every case but those that say so: one column, three rows.
const AT: (u32, u32) = (1, 3);

type Place = Option<(u32, u32)>;

fn book(frozen: Place, split: Place) -> (Document, SlideId, ibis_formats::Opened) {
    let opened = open(blank_file(Kind::Workbook).unwrap()).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let s = d.presentation().slides[0].id;
    for command in [SheetCommand::Freeze { sheet: s, frozen }, SheetCommand::Split { sheet: s, split }] {
        if !matches!(command, SheetCommand::Freeze { frozen: None, .. } | SheetCommand::Split { split: None, .. }) {
            d.execute(vec![Command::Sheet(command)]).unwrap();
        }
    }
    (d, s, opened)
}

fn sheet(d: &Document, s: SlideId) -> &Sheet {
    sheet_of_slide(d.presentation().slide(s).unwrap()).unwrap()
}

/// (what is done, put in or taken out, the lines from `at` (0-based), how many, where it is frozen after).
const ROWS: [(&str, bool, u32, u32, (u32, u32)); 14] = [
    ("a row before row 1", true, 0, 1, (1, 4)),
    ("a row before row 2", true, 1, 1, (1, 4)),
    ("a row before row 3, the last frozen one", true, 2, 1, (1, 4)),
    ("a row before row 4, the first that scrolls", true, 3, 1, (1, 3)),
    ("a row before row 10", true, 9, 1, (1, 3)),
    ("five rows before row 2", true, 1, 5, (1, 8)),
    ("row 1 out", false, 0, 1, (1, 2)),
    ("row 3 out", false, 2, 1, (1, 2)),
    ("row 4 out", false, 3, 1, (1, 3)),
    ("rows 1 and 2 out", false, 0, 2, (1, 1)),
    ("rows 3 to 5 out, across the line", false, 2, 3, (1, 2)),
    // Excel keeps one row frozen when all of them go.
    ("rows 1 to 3 out, all the frozen ones", false, 0, 3, (1, 1)),
    ("rows 1 to 6 out, all the frozen ones and more", false, 0, 6, (1, 1)),
    ("rows 2 to 6 out", false, 1, 5, (1, 1)),
];

const COLUMNS: [(&str, bool, u32, u32, (u32, u32)); 5] = [
    ("a column before A", true, 0, 1, (2, 3)),
    ("a column before B, the first that scrolls", true, 1, 1, (1, 3)),
    ("three columns before A", true, 0, 3, (4, 3)),
    ("column A out, the only frozen one", false, 0, 1, (1, 3)),
    ("column B out", false, 1, 1, (1, 3)),
];

fn command(s: SlideId, axis: Axis, insert: bool, at: u32, count: u32) -> Command {
    Command::Sheet(if insert { SheetCommand::Insert { sheet: s, axis, at, count } } else { SheetCommand::Delete { sheet: s, axis, at, count } })
}

/// T01, T02, T03: each case; undone and done again; saved and opened again, with the pane's first scrolling cell at the new place.
#[test]
fn issue442_t01_frozen_rows_and_columns_follow() {
    let mut wrong = Vec::new();
    for (axis, cases) in [(Axis::Rows, &ROWS[..]), (Axis::Columns, &COLUMNS[..])] {
        for &(case, insert, at, count, after) in cases {
            let (mut d, s, mut opened) = book(Some(AT), None);
            d.execute(vec![command(s, axis, insert, at, count)]).unwrap();
            if sheet(&d, s).frozen != Some(after) {
                wrong.push(format!("{case}: {:?}, Excel {after:?}", sheet(&d, s).frozen));
                continue;
            }
            assert!(d.undo());
            assert_eq!(sheet(&d, s).frozen, Some(AT), "{case}: undone");
            assert!(d.redo());
            assert_eq!(sheet(&d, s).frozen, Some(after), "{case}: done again");
            opened.presentation = d.presentation().clone();
            let saved = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
            let again = open(saved).unwrap();
            let read = sheet_of_slide(&again.presentation.slides[0]).unwrap();
            assert_eq!(read.frozen, Some(after), "{case}: saved and opened");
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T01, other places: frozen along one axis only, and lines of the other axis.
#[test]
fn issue442_t02_frozen_along_one_axis() {
    let cases = [
        ((0, 3), Axis::Rows, false, 0, 3, (0, 1)),
        ((0, 3), Axis::Rows, true, 0, 1, (0, 4)),
        ((0, 3), Axis::Columns, true, 0, 1, (0, 3)),
        ((2, 0), Axis::Columns, true, 1, 1, (3, 0)),
        ((2, 0), Axis::Columns, false, 0, 1, (1, 0)),
        ((2, 0), Axis::Rows, true, 0, 1, (2, 0)),
    ];
    let mut wrong = Vec::new();
    for (frozen, axis, insert, at, count, after) in cases {
        let (mut d, s, _) = book(Some(frozen), None);
        d.execute(vec![command(s, axis, insert, at, count)]).unwrap();
        if sheet(&d, s).frozen != Some(after) {
            wrong.push(format!("{frozen:?}, {axis:?} insert {insert} at {at} x {count}: {:?}, not {after:?}", sheet(&d, s).frozen));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T04: what does not move: split panes, a sheet with nothing frozen, another sheet's panes, cells pushed down or pulled up.
#[test]
fn issue442_t04_what_stays() {
    for axis in [Axis::Rows, Axis::Columns] {
        for insert in [true, false] {
            let (mut d, s, _) = book(None, Some(AT));
            d.execute(vec![command(s, axis, insert, 0, 1)]).unwrap();
            assert_eq!((sheet(&d, s).split, sheet(&d, s).frozen), (Some(AT), None), "split panes, {axis:?}, insert {insert}");
            let (mut d, s, _) = book(None, None);
            d.execute(vec![command(s, axis, insert, 0, 1)]).unwrap();
            assert_eq!((sheet(&d, s).split, sheet(&d, s).frozen), (None, None), "no panes, {axis:?}, insert {insert}");
        }
    }
    for insert in [true, false] {
        for down in [true, false] {
            let (mut d, s, _) = book(Some(AT), None);
            let range = CellRange { first_row: 0, first_column: 0, last_row: 1, last_column: 1 };
            d.execute(vec![Command::Sheet(SheetCommand::InsertOrDeleteCells { sheet: s, range, down, insert })]).unwrap();
            assert_eq!(sheet(&d, s).frozen, Some(AT), "cells, insert {insert}, down {down}");
        }
    }
}
