// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0324 (design: tasks/doc/test-design/K0324.md, S01): the dependency index of a workbook read a sheet at a time. One made ahead when only the sheet shown is read knows nothing of the other sheets'
//! formulas: carried over the end of the reading, it would leave them as they are when a cell they read is edited.
use std::collections::HashSet;

use ibis_calc::recalc::CellId;
use ibis_doc_model::{BookView, Presentation, ensure_calc_index};

/// How many formulas the index the workbook holds knows (`None`: it holds none), and the cells to calculate when each of `edited` changes.
fn index(p: &Presentation, edited: &[CellId]) -> Option<(usize, Vec<HashSet<CellId>>)> {
    let held = p.workbook.as_deref().unwrap().calc_index.0.lock().unwrap();
    held.as_ref().map(|i| (i.parsed.len(), edited.iter().map(|c| i.find_dirty(&[*c])).collect()))
}

#[test]
fn k0324_s01_the_index_after_a_staged_read_knows_every_sheets_formulas() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-sales.xlsx");
    let data = std::fs::read(path).unwrap();
    let whole = ibis_formats::open(data.clone()).unwrap().presentation;
    let formulas = BookView::new(&whole).formula_cells().len();
    let edited: Vec<CellId> = (0..whole.workbook.as_deref().unwrap().sheets.len()).flat_map(|s| (0..40).flat_map(move |r| (0..12).map(move |c| (s, r, c)))).collect();
    ensure_calc_index(&whole);
    let (count, right) = index(&whole, &edited).unwrap();
    assert_eq!(count, formulas);
    assert!(edited.iter().zip(&right).any(|(cell, dirty)| dirty.iter().any(|d| d.0 != cell.0)), "a formula of the sample reads another sheet");

    for made_ahead in [false, true] {
        let (opened, rest) = ibis_formats::open_staged(data.clone()).unwrap();
        let (mut read, mut rest) = (opened.presentation, rest.expect("read a sheet at a time"));
        if made_ahead {
            // As the window does after its first frame, from a copy that shares the workbook.
            ensure_calc_index(&read.clone());
            assert!(index(&read, &[]).is_some_and(|i| i.0 < formulas), "only a part of the workbook is read");
        }
        while !rest.finished() {
            for piece in rest.step() {
                piece.put_into(&mut read);
            }
        }
        rest.finish(&mut read).unwrap();
        if let Some((count, _)) = index(&read, &[]) {
            assert_eq!(count, formulas, "made ahead {made_ahead}: an index of a part of the workbook was carried over");
        }
        ensure_calc_index(&read);
        let (count, now) = index(&read, &edited).unwrap();
        assert_eq!(count, formulas, "made ahead {made_ahead}");
        assert!(now == right, "made ahead {made_ahead}: other cells are calculated than in the workbook read whole");
    }
}
