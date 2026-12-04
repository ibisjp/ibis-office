// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Issues #350, #351: a selection of whole columns and rows (a million rows by 16,384 columns) is not drawn as one SVG picture (it would hold 17 billion flags).
use ibis_doc_model::{CellRange, Sheet};

#[test]
fn a_whole_sheet_selection_is_not_copied_as_an_svg_picture() {
    let sheet = Sheet::default();
    let range = CellRange { first_row: 0, first_column: 0, last_row: 1_048_575, last_column: 16_383 };
    assert!(ibis_office_xlsx::copy_picture::sheet_range_svg(&sheet, range).is_none());
}
