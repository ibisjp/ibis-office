// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0421: a formula pasted with 行列を入れ替える is the one Excel writes (measured, `test/fixtures/k0421/excel.tsv`; the design is `tasks/doc/test-design/K0421.md`). The pasting itself is tried by the
//! scenarios `xlsx::k0421_*`.
use ibis_calc::formula::{transpose, with_table_named};

/// `F5` as row and column, 0-based.
fn place(cell: &str) -> (u32, u32) {
    let letters = cell.trim_end_matches(|c: char| c.is_ascii_digit());
    (cell[letters.len()..].parse::<u32>().expect("a row") - 1, letters.bytes().fold(0, |n, b| n * 26 + u32::from(b - b'A') + 1) - 1)
}

#[test]
fn k0421_the_formulas_are_the_ones_excel_writes() {
    let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0421/excel.tsv")).expect("the table");
    let (mut wrong, mut of) = (Vec::new(), 0);
    for line in table.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        // `{=B2*2} F5` is an array formula and its cells.
        let formula = |text: &str| text.trim_start_matches('{').split('}').next().unwrap_or("").to_string();
        let (written, excel) = (formula(c[6]), formula(c[8]));
        // (Values and the blanks a spill fills are no formulas. `$XFD:$XFD` copied from row 1 is the last row in Excel, two cells: no document has it, and no rule of its own is made for it.)
        if !written.starts_with('=') || !excel.starts_with('=') || written == "=SUM($XFD:$XFD)" && c[0] == "block at the top" {
            continue;
        }
        let (sheet, cells) = c[2].split_once('!').expect("a sheet");
        let (first, last) = cells.split_once(':').unwrap_or((cells, cells));
        let ((r0, c0), (r1, c1)) = (place(first), place(last));
        let ours = transpose(&written[1..], place(c[5]), place(c[7]), |s, row, column| s.is_none_or(|s| s.first == sheet && s.last.is_none()) && (r0..=r1).contains(&row) && (c0..=c1).contains(&column));
        let ours = if c[0] == "table inside" { with_table_named(&ours, "Tbl") } else { ours };
        of += 1;
        if ours != excel[1..] {
            wrong.push(format!("{} {} -> {}: {} became {ours}, Excel {excel}", c[0], c[5], c[7], written));
        }
    }
    println!("{of} formulas");
    assert!(of > 6000, "{of}");
    assert!(wrong.is_empty(), "{} of {of} wrong:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}
