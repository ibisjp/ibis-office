// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A cell anywhere in Excel's grid (up to row 1,048,576 and column XFD = 16,384) is saved and read back (found by #273's T57: a cell at row 1,000,000 was dropped by the save).

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, Document, SheetCommand};
use ibis_formats::SaveOptions;

fn round_trip(cells: &[(u32, u32)]) -> Vec<(u32, u32, CellValue)> {
    round_trip_in(cells, false)
}

fn round_trip_in(cells: &[(u32, u32)], new_sheet: bool) -> Vec<(u32, u32, CellValue)> {
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-sales.xlsx")).unwrap();
    let opened = ibis_formats::open(data).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let mut slide = d.presentation().slides.iter().find(|s| s.name.as_deref() == Some("月次売上")).unwrap().id;
    if new_sheet {
        let (new_slide, new_shape) = (d.ids().new_slide_id(), d.ids().new_shape_id());
        d.execute(vec![Command::Sheet(SheetCommand::AddSheet { index: 1, name: "far".into(), sheet: new_slide, shape: new_shape })]).unwrap();
        slide = new_slide;
    }
    let edits = cells.iter().enumerate().map(|(i, &(row, column))| CellEdit { row, column, input: CellInput::Value(CellValue::Number(1000.0 + i as f64)) }).collect();
    d.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits })]).unwrap();
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
    let again = ibis_formats::read(&saved).unwrap();
    let s = again.slides.iter().find(|s| s.name.as_deref() == Some(if new_sheet { "far" } else { "月次売上" })).unwrap();
    let sheet = sheet_of_slide(s).unwrap();
    cells.iter().map(|&(row, column)| (row, column, sheet.cell(row, column).map(|c| c.value.clone()).unwrap_or_default())).collect()
}

/// The last cell of the grid (XFD1048576) and the edges before it: each is in the saved file and read back.
#[test]
fn cells_at_the_edges_of_the_grid_are_saved() {
    if !fixtures_present() { return; }
    // (row, column), zero-based: the numbers are Excel's limits written out here.
    let cells = [(0, 16_383), (1_048_575, 0), (1_048_575, 16_383), (1_048_574, 16_382), (999_999, 9_999), (65_535, 255), (65_536, 256), (100_000, 1_000), (32_767, 32)];
    let got = round_trip(&cells);
    for (i, (row, column, value)) in got.into_iter().enumerate() {
        assert_eq!(value, CellValue::Number(1000.0 + i as f64), "row {} column {} (zero-based)", row, column);
    }
}

/// One cell at a time too (a far cell must not need the others).
#[test]
fn a_cell_at_the_last_row_alone_is_saved() {
    if !fixtures_present() { return; }
    for cell in [(1_048_575, 3), (999_999, 9_999), (1_048_575, 16_383)] {
        let got = round_trip(&[cell]);
        assert_eq!(got[0].2, CellValue::Number(1000.0), "{cell:?}");
    }
}

/// A sheet added in the session (it has no sheet in the file to change) is saved with its far cells too.
#[test]
fn cells_at_the_edges_of_a_new_sheet_are_saved() {
    if !fixtures_present() { return; }
    for cell in [(0, 16_383), (1_048_575, 0), (1_048_575, 16_383), (999_999, 9_999), (65_535, 255), (100, 3)] {
        let got = round_trip_in(&[cell], true);
        assert_eq!(got[0].2, CellValue::Number(1000.0), "{cell:?}");
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
