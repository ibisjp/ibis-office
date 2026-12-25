// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400: a table with spacing between its cells (`w:tblCellSpacing`) stands where Word has it, in modes 12, 14 and 15.
//! The documents are `test/fixtures/k0192-table-spacing` (invented text), the numbers Windows Word's PDFs of them, 2026-12-17.

#[cfg(windows)]
use crate::docx_k0192_phase_h6::{PdfPage, export_pdf_pages};

#[cfg(windows)]
fn fixture(name: &str) -> Vec<PdfPage> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-table-spacing/{name}.docx"));
    export_pdf_pages(&std::fs::read(path).expect("the fixture"), &format!("k0192_{name}"))
}

/// A table's row: the x of its two cells' texts and of the cells' four side lines (none without borders).
#[cfg(windows)]
type Row = (&'static str, f32, f32, &'static [f32]);

/// The x of the text's first letter, whose own place in its box is a little in from the pen's: the same for every one of these texts.
#[cfg(windows)]
fn left_of(page: &PdfPage, word: &str) -> f32 {
    page.find_word(word).unwrap_or_else(|| panic!("no {word}")).0
}

#[cfg(windows)]
fn check(name: &str, rows: &[Row]) -> Vec<String> {
    let pages = fixture(name);
    let mut wrong = Vec::new();
    for (table, a, b, lines) in rows {
        let (first, second) = (format!("{table}0a"), format!("{table}0b"));
        let page = pages.iter().find(|p| p.find_word(&first).is_some()).unwrap_or_else(|| panic!("no {first}"));
        for (word, want) in [(&first, a), (&second, b)] {
            let got = left_of(page, word);
            if (got - want).abs() > 0.35 {
                wrong.push(format!("{name} {word}: x {got:.2}, Word {want:.2}"));
            }
        }
        let foot = page.find_word(&first).expect("the word").3;
        let mut drawn: Vec<f32> = page.vlines.iter().map(|(r, _)| r).chain(page.boxes.iter().map(|b| &b.rect)).filter(|r| r.x1 - r.x0 < 4.0 && r.y1 - r.y0 > 10.0 && r.y0 < foot - 3.0 && r.y1 > foot - 3.0).map(|r| (r.x0 + r.x1) / 2.0).collect();
        drawn.sort_by(f32::total_cmp);
        drawn.dedup_by(|x, y| (*x - *y).abs() < 0.2);
        if drawn.len() != lines.len() || drawn.iter().zip(*lines).any(|(got, want)| (got - want).abs() > 0.45) {
            wrong.push(format!("{name} {table}: lines {drawn:.2?}, Word {lines:.2?}"));
        }
    }
    wrong
}

/// `tblInd` is to the first cell's text before mode 15 and to the table's edge in mode 15; a cell is as wide as its `tcW` with its borders inside it, and the spacing is the table's, not the cell's.
#[test]
#[cfg(windows)]
fn the_cells_of_a_spaced_table_are_where_word_has_them() {
    let older: &[Row] = &[
        ("T0", 72.02, 171.98, &[71.5, 171.5, 321.6]),
        ("T1", 72.02, 174.02, &[71.2, 170.4, 173.2, 322.4]),
        ("T2", 80.18, 182.18, &[79.3, 178.5, 181.3, 330.6]),
        ("T3", 72.02, 177.98, &[71.2, 170.4, 177.1, 326.5]),
        ("T4", 72.02, 177.98, &[]),
        ("T5", 80.18, 186.14, &[78.2, 175.2, 184.2, 331.2]),
        ("T6", 72.02, 183.98, &[71.2, 170.4, 183.1, 332.5]),
        ("T7", 181.22, 283.25, &[180.4, 279.7, 282.4, 431.7]),
        ("T8", 179.30, 285.29, &[178.5, 277.6, 284.4, 433.6]),
        ("T11", 72.02, 177.98, &[71.7, 170.9, 177.6, 326.9]),
    ];
    let newer: &[Row] = &[
        ("T0", 72.86, 172.94, &[72.4, 172.5, 322.5]),
        ("T1", 75.62, 177.62, &[74.8, 174.0, 176.8, 326.1]),
        ("T2", 83.78, 185.78, &[82.9, 182.2, 184.9, 334.3]),
        ("T3", 79.70, 185.66, &[78.9, 178.0, 184.8, 334.0]),
        ("T4", 78.50, 184.58, &[]),
        ("T5", 91.22, 197.21, &[89.2, 186.2, 195.2, 342.2]),
        ("T6", 85.70, 197.69, &[84.9, 184.0, 196.9, 346.0]),
        ("T7", 181.34, 283.37, &[180.4, 279.7, 282.4, 431.7]),
        ("T8", 179.30, 285.29, &[178.5, 277.6, 284.4, 433.6]),
        ("T9", 278.93, 384.91, &[278.1, 377.2, 384.1, 533.3]),
        ("T11", 79.22, 185.18, &[78.9, 178.0, 184.8, 334.0]),
    ];
    let mut wrong = Vec::new();
    for (name, rows) in [("spacing-12", older), ("spacing-14", older), ("spacing-15", newer)] {
        wrong.extend(check(name, rows));
    }
    // Where no `w:tblInd` is said the table's edge is at the text's, in the older modes too.
    wrong.extend(check("spacing-noind-14", &[("N0", 72.50, 172.58, &[72.0, 172.0, 322.0]), ("N1", 75.26, 177.26, &[74.4, 173.7, 176.4, 325.6]), ("N2", 81.50, 187.58, &[79.5, 176.5, 185.6, 332.5]), ("N3", 78.50, 184.58, &[])]));
    wrong.extend(check("spacing-noind-15", &[("N1", 75.62, 177.62, &[74.8, 174.0, 176.8, 326.1]), ("N2", 83.06, 189.02, &[81.1, 178.0, 187.0, 334.1])]));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The indent read from a file and written back for a table whose indent changed is the file's `w:tblInd` again, less what it was changed by.
#[test]
fn a_spaced_tables_indent_is_saved_as_it_is_read() {
    use ibis_doc_model::Block;
    for mode in [14, 15] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-table-spacing/spacing-{mode}.docx"));
        let data = std::fs::read(path).expect("the fixture");
        let indents = |data: Vec<u8>| -> Vec<i64> { ibis_formats::open(data).expect("opens").presentation.flow.expect("a text document").body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t.indent) } else { None }).collect() };
        let before = indents(data.clone());
        let mut opened = ibis_formats::open(data).expect("opens");
        for block in std::sync::Arc::make_mut(opened.presentation.flow.as_mut().expect("a text document")).body.iter_mut() {
            if let Block::Table(t) = block {
                t.indent += 12_700;
            }
        }
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("saves");
        assert_eq!(indents(saved), before.iter().map(|i| i + 12_700).collect::<Vec<_>>(), "mode {mode}");
    }
}
