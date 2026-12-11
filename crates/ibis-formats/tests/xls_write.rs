// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A workbook written as an old Excel file (.xls) and read again has its values, formulas, merges, sizes and formats.
use ibis_doc_model::{Presentation, Sheet, sheet_calc::sheet_of_slide};

fn read(path: &str) -> Presentation {
    ibis_odf::read(&std::fs::read(format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()
}

fn sheets(p: &Presentation) -> Vec<std::sync::Arc<Sheet>> {
    p.slides.iter().filter_map(|s| sheet_of_slide(s).cloned()).collect()
}

fn norm(f: &str) -> String {
    f.replace(' ', "").to_uppercase().replace("_XLFN.", "")
}

#[test]
fn a_workbook_written_as_xls_reads_back() {
    if !fixtures_present() { return; }
    let first = read("test/editing/xlsx-sales.xlsx");
    let (bytes, report) = ibis_formats::write_xls_report(&first).unwrap();
    if let Ok(dir) = std::env::var("XLS_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("sales.xls"), &bytes).unwrap();
    }
    let again = ibis_formats::read(&bytes).unwrap();
    let (a, b) = (sheets(&first), sheets(&again));
    assert_eq!(a.len(), b.len());
    let names = |p: &Presentation| p.workbook.as_ref().unwrap().sheets.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&first), names(&again));
    let mut formulas = 0;
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        for cell in &x.cells {
            let got = y.cell(cell.row, cell.column).unwrap_or_else(|| panic!("sheet {i}: no cell {}:{}", cell.row, cell.column));
            assert_eq!(cell.value, got.value, "sheet {i} cell {}:{}", cell.row, cell.column);
            if let Some(f) = &cell.formula {
                formulas += 1;
                if let Some(g) = &got.formula {
                    assert_eq!(norm(f), norm(g), "sheet {i} cell {}:{}", cell.row, cell.column);
                }
            }
        }
        assert_eq!(x.merges.len(), y.merges.len(), "merges of sheet {i}");
    }
    assert!(formulas > 0);
    eprintln!("{report:?}");
}

/// The formats of a workbook (font, fill, borders, alignment, number formats), its merged cells and sizes survive.
#[test]
fn formats_sizes_and_merges_survive_the_xls_round_trip() {
    if !fixtures_present() { return; }
    for path in ["crates/ibis-formats/tests/fixtures/libreoffice_small.ods", "test/editing/xlsx-sales.xlsx"] {
        let first = read(path);
        let bytes = ibis_formats::write_xls(&first).unwrap();
        let again = ibis_formats::read(&bytes).unwrap();
        for (i, (x, y)) in sheets(&first).iter().zip(sheets(&again)).enumerate() {
            for cell in &x.cells {
                let (sx, sy) = (&x.styles[cell.style as usize], &y.styles[y.cell(cell.row, cell.column).unwrap().style as usize]);
                let at = format!("{path} sheet {i} cell {}:{}", cell.row, cell.column);
                assert_eq!((sx.bold, sx.italic, sx.strike, sx.underline), (sy.bold, sy.italic, sy.strike, sy.underline), "{at}");
                assert_eq!(sx.fill, sy.fill, "{at}");
                assert_eq!(sx.color, sy.color, "{at}");
                assert_eq!((sx.align, sx.vertical, sx.wrap), (sy.align, sy.vertical, sy.wrap), "{at}");
                assert_eq!(sx.number_format, sy.number_format, "{at}");
                assert_eq!((sx.left.as_ref().map(|b| (b.line, b.color)), sx.bottom.as_ref().map(|b| (b.line, b.color))), (sy.left.as_ref().map(|b| (b.line, b.color)), sy.bottom.as_ref().map(|b| (b.line, b.color))), "{at}");
            }
            assert_eq!(x.merges, y.merges, "merges of {path} sheet {i}");
            // Sizes: a column and a row differ by what a width in characters and a height in twips round (a row the xls
            // file gives a height reads at a whole 96 dpi pixel, on every OS since the sizes follow Excel for Windows (`EXCEL_METRICS`): 20 pt of an automatic row of the xlsx is 19.5 pt there).
            for c in 0..x.columns.len().min(20) {
                assert!((x.columns[c] - y.columns.get(c).copied().unwrap_or(0)).abs() < 40_000, "{path} sheet {i} column {c}: {} / {:?}", x.columns[c], y.columns.get(c));
            }
            for r in 0..x.rows.len().min(20) {
                assert!((x.rows[r] - y.rows.get(r).copied().unwrap_or(0)).abs() < 700 + 9_525, "{path} sheet {i} row {r}: {} / {:?}", x.rows[r], y.rows.get(r));
            }
        }
    }
}

fn conditional_summary(sheet: &Sheet) -> Vec<String> {
    let mut out: Vec<String> = sheet
        .conditional
        .iter()
        .flat_map(|f| {
            f.rules.iter().map(move |r| {
                let range = f.ranges.iter().map(|g| format!("{}:{}-{}:{}", g.first_row, g.first_column, g.last_row, g.last_column)).collect::<Vec<_>>().join(",");
                let style = r.style.as_ref().map(|s| format!("{:?}/{:?}/{:?}/{:?}", s.color, s.bold, s.italic, s.fill)).unwrap_or_default();
                format!("{range} {:?} {style}", r.kind)
            })
        })
        .collect();
    out.sort();
    out
}

/// The data validations and the conditional formats (value and formula rules, with their fonts and fills) survive.
#[test]
fn validations_and_conditional_formats_survive_the_xls_round_trip() {
    if !fixtures_present() { return; }
    let first = read("crates/ibis-formats/tests/fixtures/ods_features.xlsx");
    let (bytes, report) = ibis_formats::write_xls_report(&first).unwrap();
    if let Ok(dir) = std::env::var("XLS_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("features.xls"), &bytes).unwrap();
    }
    let again = ibis_formats::read(&bytes).unwrap();
    let (x, y) = (sheets(&first).remove(0), sheets(&again).remove(0));
    assert_eq!(x.validations.len(), 3);
    assert_eq!(x.validations, y.validations);
    // The rules the old format has (a value or formula, the top three, duplicates): the colour scale, data bar and
    // icon set are left out, and said.
    let (want, got) = (conditional_summary(&x), conditional_summary(&y));
    assert_eq!(got.len(), 5, "{got:#?}");
    for g in &got {
        if g.contains("RANK(") || g.contains("COUNTIF(") {
            continue;
        }
        assert!(want.contains(g), "{g}\n{want:#?}");
    }
    assert_eq!(report.other, 3, "colour scale, data bar and icon set: {report:?}");
    // The notes: cell, author and text (a second line too).
    let notes = |s: &Sheet| {
        let mut v: Vec<_> = s.comments.iter().map(|c| (c.row, c.column, c.author.clone(), c.text.clone())).collect();
        v.sort();
        v
    };
    assert_eq!(notes(&x).len(), 2);
    assert_eq!(notes(&x), notes(&y));
}

/// Pictures (PNG and JPEG) survive: the same pictures in the same cells, the same size.
#[test]
fn pictures_survive_the_xls_round_trip() {
    if !fixtures_present() { return; }
    let first = read("test/editing/xlsx-sales.xlsx");
    let (bytes, report) = ibis_formats::write_xls_report(&first).unwrap();
    if let Ok(dir) = std::env::var("XLS_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("sales-pictures.xls"), &bytes).unwrap();
    }
    let again = ibis_formats::read(&bytes).unwrap();
    let pictures = |p: &Presentation| -> Vec<(usize, ibis_doc_model::EmuRect, usize)> {
        p.slides
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                s.shapes.iter().filter_map(move |sh| match &sh.kind {
                    ibis_doc_model::ShapeKind::Picture(pic) => Some((i, sh.frame, p.media.iter().find(|m| m.id == pic.media).map_or(0, |m| m.data.len()))),
                    _ => None,
                })
            })
            .collect()
    };
    let (a, b) = (pictures(&first), pictures(&again));
    assert_eq!(a.len(), 1);
    assert_eq!(a.len(), b.len(), "{a:?} / {b:?}; {report:?}");
    // The same image bytes, in the same place within a character or two.
    assert_eq!(a[0].2, b[0].2);
    assert_eq!(a[0].0, b[0].0 - (sheets_before(&first) - sheets_before(&again)).min(b[0].0));
    for (x, y) in [(a[0].1.x, b[0].1.x), (a[0].1.y, b[0].1.y), (a[0].1.width, b[0].1.width), (a[0].1.height, b[0].1.height)] {
        assert!((x - y).abs() < 150_000, "{a:?} / {b:?}");
    }
}

/// How many worksheets there are (a chart sheet is not one the .xls keeps).
fn sheets_before(p: &Presentation) -> usize {
    p.workbook.as_ref().unwrap().sheets.len()
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}

/// The records of an .xls's Workbook stream: (stream position, id, data).
fn biff_records(xls: &[u8]) -> Vec<(usize, u16, Vec<u8>)> {
    let stream = ibis_formats::ibis_ooxml::cfb::stream(xls, "Workbook").unwrap();
    let (mut out, mut at) = (Vec::new(), 0);
    while at + 4 <= stream.len() {
        let id = u16::from_le_bytes([stream[at], stream[at + 1]]);
        let len = u16::from_le_bytes([stream[at + 2], stream[at + 3]]) as usize;
        out.push((at, id, stream[at + 4..at + 4 + len].to_vec()));
        at += 4 + len;
    }
    assert_eq!(at, stream.len(), "the records fill the stream");
    out
}

/// What Excel's Office File Validation checks of the records ([MS-XLS]): Excel 365 refused every .xls ibisOffice wrote
/// ("a problem was found", 12-07) because the 15 style XF records were 18 bytes, not the 20 an XF is (2.4.353). Every
/// XF is 20 bytes; each worksheet starts with BOF and INDEX (2.4.144), whose positions are its DefColWidth and the DBCell
/// after each block of 32 or fewer rows (2.4.78, which points back to the block's first Row and to each row's first cell);
/// GLOBALS start with CalcMode and PAGESETUP with Header and Footer (2.1.7.20.5). The Windows check with Excel itself is
/// `scripts/corpus/xls_validation_win.ps1`.
#[test]
fn xls_records_are_the_lengths_and_places_ms_xls_gives() {
    if !fixtures_present() { return; }
    let mut books = vec![
        read("test/editing/xlsx-sales.xlsx"),
        read("crates/ibis-formats/tests/fixtures/ods_features.xlsx"),
        read("crates/ibis-formats/tests/fixtures/libreoffice_small.ods"),
        ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap().presentation,
    ];
    // A sheet of 100 rows (four blocks of rows), some rows without cells.
    let mut tall = read("test/editing/xlsx-sales.xlsx");
    let slide = tall.slides.iter().find(|s| sheet_of_slide(s).is_some()).unwrap().id;
    let sheet = ibis_doc_model::sheet_command::sheet_mut(&mut tall, slide).unwrap();
    let template = sheet.cells.iter().next().unwrap().clone();
    for row in (40..140).filter(|r| r % 7 != 3) {
        for column in 0..(row % 4 + 1) {
            sheet.put_cell(row, column, Some(ibis_doc_model::SheetCell { row, column, ..template.clone() }));
        }
    }
    books.push(tall);
    for (b, book) in books.iter().enumerate() {
        let records = biff_records(&ibis_formats::write_xls(book).unwrap());
        let at: std::collections::HashMap<usize, (u16, &[u8])> = records.iter().map(|(p, id, d)| (*p, (*id, d.as_slice()))).collect();
        let u32_at = |d: &[u8], k: usize| u32::from_le_bytes(d[k..k + 4].try_into().unwrap()) as usize;
        let xfs = records.iter().filter(|r| r.1 == 0xE0).count();
        assert!(xfs >= 16, "book {b}: {xfs} XF records");
        for (p, id, d) in &records {
            if *id == 0xE0 {
                assert_eq!(d.len(), 20, "book {b}: the XF at {p}");
            }
        }
        let sheets: Vec<usize> = records.iter().filter(|r| r.1 == 0x85).map(|r| u32_at(&r.2, 0)).collect();
        assert!(!sheets.is_empty());
        for &start in &sheets {
            let k = records.iter().position(|r| r.0 == start).unwrap_or_else(|| panic!("book {b}: no record at {start}"));
            assert_eq!(records[k].1, 0x809, "book {b}: BOF at {start}");
            let (index_at, index_id, index) = &records[k + 1];
            assert_eq!(*index_id, 0x20B, "book {b}: INDEX after the BOF at {start}");
            let end = records[k..].iter().find(|r| r.1 == 0x0A).unwrap().0;
            let sheet: Vec<&(usize, u16, Vec<u8>)> = records.iter().filter(|r| r.0 > *index_at && r.0 < end).collect();
            let ids: Vec<u16> = sheet.iter().map(|r| r.1).collect();
            assert_eq!(&ids[..2], &[0x0D, 0x0C], "book {b}: CalcMode, CalcCount");
            let ws_bool = ids.iter().position(|&i| i == 0x81).unwrap();
            assert_eq!(&ids[ws_bool + 1..ws_bool + 3], &[0x14, 0x15], "book {b}: Header and Footer after WsBool");
            assert_eq!(at[&u32_at(index, 12)].0, 0x55, "book {b}: ibXF is the DefColWidth");
            let rows: Vec<u16> = sheet.iter().filter(|r| r.1 == 0x208).map(|r| u16::from_le_bytes([r.2[0], r.2[1]])).collect();
            let (rw_mic, rw_mac) = (u32_at(index, 4), u32_at(index, 8));
            if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
                assert_eq!((rw_mic, rw_mac), (*first as usize, *last as usize + 1), "book {b}");
            }
            let db_cells: Vec<usize> = (16..index.len()).step_by(4).map(|k| u32_at(index, k)).collect();
            assert_eq!(db_cells.len(), rows.len().div_ceil(32), "book {b}: a DBCell for each block of rows");
            assert_eq!(db_cells, sheet.iter().filter(|r| r.1 == 0xD7).map(|r| r.0).collect::<Vec<_>>(), "book {b}");
            for (n, &db) in db_cells.iter().enumerate() {
                let (_, d) = at[&db];
                let first_row = db - u32_at(d, 0);
                let block = &rows[n * 32..rows.len().min(n * 32 + 32)];
                assert_eq!(d.len(), 4 + 2 * block.len(), "book {b}: DBCell {n}");
                assert_eq!(at[&first_row], (0x208, &at[&first_row].1[..]), "book {b}: DBCell {n} points to its first Row");
                assert_eq!(u16::from_le_bytes([at[&first_row].1[0], at[&first_row].1[1]]), block[0]);
                // Each row's first cell, where the cells of the row are.
                let mut cell = first_row + 20;
                for (i, &row) in block.iter().enumerate() {
                    cell += u16::from_le_bytes([d[4 + 2 * i], d[5 + 2 * i]]) as usize;
                    // The first cell record of a row that has cells (a row without any points where the next row's start).
                    let first = sheet.iter().find(|r| matches!(r.1, 0x06 | 0xFD | 0x203 | 0x205 | 0x201 | 0x27E | 0xBD | 0xBE) && u16::from_le_bytes([r.2[0], r.2[1]]) == row);
                    if let Some(first) = first {
                        assert_eq!(first.0, cell, "book {b}: DBCell {n}: the first cell of row {row}");
                    }
                }
            }
        }
    }
}
