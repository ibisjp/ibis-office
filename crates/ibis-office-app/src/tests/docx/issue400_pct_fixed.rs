// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #400, a fixed table (`w:tblLayout` fixed) in percent of the text's width whose grid has no widths (as the bench's 16e531d5a8, AIHW's METEOR): a cell's
//! `w:tcW` in percent is that share of the table, and a column without one takes what is left. The documents are `test/fixtures/issue400-pct-fixed` (its
//! `make.py`): the first column's cells say 1250 pct (a quarter), in a table of 5000 pct (pct-100) and of 3000 pct (pct-60).
//!
//! Word for Mac (16, Japanese UI, 2026-12-21) has the second column's text at 178.80 pt in pct-100 and at 127.44 pt in pct-60, the text 512 pt wide from 50 pt
//! and the cells' text 5.4 pt in: the first column a quarter of the table's 513.6 and 308.2 pt. An equal share of the two (before) put it at 311 pt in the bench's document.

use std::path::Path;

use ibis_doc_model::{Block, FlowTable};

fn table(name: &str) -> FlowTable {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-pct-fixed").join(format!("{name}.docx"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let flow = ibis_formats::read(&bytes).expect("the fixture opens").flow.expect("a document");
    flow.body.iter().find_map(|b| match b { Block::Table(t) => Some(t.clone()), _ => None }).expect("a table")
}

/// P1: the first column is a quarter of the table and the second the rest, whatever the table's own share of the text (the layout stretches them in proportion).
#[test]
fn p1_a_cells_width_in_percent_is_its_share_of_a_fixed_table() {
    for name in ["pct-100", "pct-60"] {
        let t = table(name);
        assert_eq!(t.columns.len(), 2, "{name}: two columns");
        let total: i64 = t.columns.iter().sum();
        let first = t.columns[0] as f64 / total as f64;
        assert!((first - 0.25).abs() < 1e-6, "{name}: the first column {first} of the table, not a quarter: {:?}", t.columns);
    }
}
