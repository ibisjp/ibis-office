// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #189: Excel sets the bottom-aligned lines of a row on one baseline when it fits the row (`ibis_formats::font_digit::screen_row_parts`). The books of
//! `test/fixtures/office-truth/189-rows` opened in Microsoft Excel 365 for Windows (`excel-rows.tsv`, COM `RowHeight` on opening, no `ht` in the file): 6 Normal fonts x 61 cell
//! fonts, with the Normal (`cellXfs[0]`) at the bottom and the cells at the bottom, the top and the middle, and with the Normal at the middle and the cells at the bottom; and
//! row 1 of the user's workbook of #189 (ＭＳ 明朝 10.5 with a cell of Arial 8: 13.5 pt, where each line alone is 12.75 and 11.25).

/// Every row of every book is Excel's to the pixel when the book is opened (`row_fit::fit_measured_rows`).
#[test]
#[cfg(windows)] // メイリオ and Microsoft's 游ゴシック
fn issue189_rows_of_bottom_aligned_lines_are_excels() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/189-rows");
    let table = std::fs::read_to_string(root.join("excel-rows.tsv")).expect("excel-rows.tsv");
    let mut books: std::collections::BTreeMap<String, Vec<(usize, f64)>> = std::collections::BTreeMap::new();
    for line in table.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        books.entry(f[0].to_string()).or_default().push((f[1].parse().unwrap(), f[2].parse().unwrap()));
    }
    assert_eq!(books.len(), 25, "the 25 books of excel-rows.tsv");
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let mut wrong = Vec::new();
    let mut rows = 0;
    for (name, excel) in &books {
        let mut p = ibis_formats::read(&std::fs::read(root.join(format!("{name}.xlsx"))).expect("the book")).expect("a workbook");
        let resources = cx.update(|app| {
            let r = crate::render::shape_view::Resources::new(&p, app);
            r.preload.wait_all();
            r
        });
        crate::xlsx::row_fit::fit_measured_rows(&mut p, &resources);
        let sheet = p.slides[0].shapes.iter().find_map(|s| if let ibis_doc_model::ShapeKind::Sheet(s) = &s.kind { Some(s.clone()) } else { None }).expect("a sheet");
        for &(row, pt) in excel {
            let ours = sheet.rows.get(row - 1).copied().filter(|&h| h > 0).unwrap_or(sheet.default_row) as f64 / 12700.0;
            rows += 1;
            if (ours - pt).abs() > 0.01 {
                wrong.push(format!("{name} row {row}: ours {ours} pt, Excel's {pt}"));
            }
        }
    }
    assert_eq!(rows, 1465);
    assert!(wrong.is_empty(), "{} of {rows} rows differ:\n{}", wrong.len(), wrong.join("\n"));
}
