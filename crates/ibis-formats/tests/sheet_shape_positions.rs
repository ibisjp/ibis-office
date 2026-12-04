// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A picture, a text box, a shape or a line put on a sheet BELOW the last row that holds data (row 300, row 5000, the last row of the sheet), or to the right of the last column, is saved where
//! it is: the anchor in the file (`xdr:from`, `xdr:to`) has the row and column it is in, not row 0 (the picture lay over the top of the sheet when the file was opened again; reported by the
//! pptx担当, 2026-12-01). Also under hidden rows and beside merged cells. Round trip: the frame read back is the frame saved.
use ibis_doc_model::{AutoShape, Color, Command, Document, EmuRect, Fill, Geometry, Picture, Rgb, Shape, ShapeKind, Stroke};
use ibis_formats::SaveOptions;
use std::sync::Arc;

fn a_small_png() -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(data);
        let mut crc = 0xffff_ffffu32;
        for &b in kind.iter().chain(data) {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { 0xedb8_8320 ^ (crc >> 1) } else { crc >> 1 };
            }
        }
        out.extend((!crc).to_be_bytes());
    };
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    let raw = [0u8, 0x44, 0x72, 0xc4];
    let (mut s1, mut s2) = (1u32, 0u32);
    for b in raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let mut z = vec![0x78, 0x01, 0x01, raw.len() as u8, 0, !(raw.len() as u8), 0xff];
    z.extend(raw);
    z.extend(((s2 << 16) | s1).to_be_bytes());
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The shapes of the first sheet other than the sheet itself, in order.
fn shapes(p: &ibis_doc_model::Presentation) -> Vec<Shape> {
    p.slides[0].shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))).cloned().collect()
}

/// A workbook whose first sheet has rows 20 to 24 hidden (height 0) and is otherwise as a new one is, with shapes put in the cells `at` (column, row), one of each kind, `inset` into the cell.
fn workbook_with_shapes(at: &[(u32, u32)], hide_rows: u8) -> (ibis_formats::Opened, Document, Vec<EmuRect>) {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("a blank workbook");
    let mut opened = ibis_formats::open(blank).expect("opens");
    if hide_rows >= 1 {
        let slide = &mut opened.presentation.slides[0];
        for shape in &mut slide.shapes {
            if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                let sheet = Arc::make_mut(sheet);
                let default = sheet.default_row;
                if sheet.rows.len() < 30 {
                    sheet.rows.resize(30, default);
                }
                if hide_rows == 1 {
                    for r in 20..25 {
                        sheet.hidden_rows.insert(r as u32, sheet.rows[r]);
                        sheet.rows[r] = 0;
                    }
                } else {
                    // The rows of the data (60 of them, of other heights than the default) and a merged range, as a sheet with a table has.
                    sheet.rows.resize(60, default);
                    for (r, h) in sheet.rows.iter_mut().enumerate() {
                        *h = 200_000 + (r as i64 % 7) * 30_000;
                    }
                    sheet.merges.push(ibis_doc_model::CellRange { first_row: 10, last_row: 12, first_column: 1, last_column: 3 });
                }
            }
        }
    }
    let mut d = Document::new(opened.presentation.clone());
    let sheet = d.presentation().slides[0].id;
    let media = d.ids().add_media(ibis_doc_model::MediaFormat::Png, a_small_png());
    let mut frames = Vec::new();
    for (n, &(column, row)) in at.iter().enumerate() {
        let cell = ibis_doc_model::sheet_calc::sheet_of_slide(&d.presentation().slides[0]).unwrap().cell_bounds_emu(column, row);
        let frame = EmuRect::new(cell.x + 50_000, cell.y + 40_000, 600_000, 300_000);
        let kind = match n % 3 {
            0 => ShapeKind::Picture(Picture::new(media)),
            1 => ShapeKind::Auto(AutoShape::new(Geometry::Ellipse, Fill::Solid(Color::opaque(Rgb(0xed7d31))), Some(Stroke::solid(Color::opaque(Rgb(0x2f528f)), 12_700)))),
            _ => ShapeKind::TextBox(ibis_doc_model::TextBody::plain("memo", Default::default())),
        };
        let id = d.ids().new_shape_id();
        let index = d.presentation().slides[0].shapes.len();
        d.execute(vec![Command::InsertShape { slide: sheet, shapes: vec![(index, Shape::new(id, frame, kind))] }]).unwrap();
        frames.push(frame);
    }
    (opened, d, frames)
}

fn check_round_trip(at: &[(u32, u32)], hide_rows: u8, what: &str) {
    let (opened, d, frames) = workbook_with_shapes(at, hide_rows);
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).expect("saved");
    let again = ibis_formats::open(saved.clone()).expect("opened again");
    let back = shapes(&again.presentation);
    assert_eq!(back.len(), frames.len(), "{what}: the shapes");
    for (n, (shape, frame)) in back.iter().zip(&frames).enumerate() {
        let f = shape.frame;
        assert!((f.x - frame.x).abs() <= 2 && (f.y - frame.y).abs() <= 2 && (f.width - frame.width).abs() <= 2 && (f.height - frame.height).abs() <= 2, "{what}: shape {n} was {frame:?}, is {f:?} after saving and opening");
    }
    // The anchor in the file has the row it is in.
    let package = ibis_ooxml::Package::open(saved).unwrap();
    let drawing = String::from_utf8(package.read("xl/drawings/drawing1.xml").unwrap()).unwrap();
    let rows: Vec<u32> = drawing.split("<xdr:from>").skip(1).filter_map(|s| s.split("<xdr:row>").nth(1)).filter_map(|s| s.split("</xdr:row>").next()).filter_map(|s| s.parse().ok()).collect();
    for (&(_, row), written) in at.iter().zip(&rows) {
        assert_eq!(*written, row, "{what}: xdr:from row {written} for a shape in row {row}: {rows:?}");
    }
}

#[test]
fn a_shape_below_the_last_row_of_data_is_saved_in_its_row() {
    check_round_trip(&[(2, 299), (3, 4999), (1, 99_999)], 0, "rows 300, 5000, 100000");
}
#[test]
fn a_shape_in_the_last_rows_and_columns_of_the_sheet_is_saved_where_it_is() {
    check_round_trip(&[(16_300, 1_048_000), (200, 7), (0, 1_048_570)], 0, "the far corner");
}
#[test]
fn a_shape_under_hidden_rows_is_saved_where_it_is() {
    check_round_trip(&[(1, 25), (2, 26), (3, 400), (1, 19)], 1, "under hidden rows");
}
#[test]
fn a_shape_below_rows_of_data_of_other_heights_is_saved_where_it_is() {
    check_round_trip(&[(1, 299), (2, 61), (3, 60), (0, 59), (4, 10_000)], 2, "below 60 stored rows");
}

/// The cell and the offset in it of a frame's top left on `sheet`.
fn cell_of(p: &ibis_doc_model::Presentation, frame: EmuRect) -> ((u32, i64), (u32, i64)) {
    ibis_doc_model::sheet_calc::sheet_of_slide(&p.slides[0]).unwrap().locate_emu(frame.x, frame.y)
}

/// Saved as an .xls (65536 rows and 256 columns at most) and read again, each shape is in the cell it was in (the offset to 1/256 of the row and 1/1024 of the column).
#[test]
fn an_xls_keeps_the_cell_of_a_shape_below_the_last_row_of_data() {
    let at = [(2u32, 299u32), (3, 4999), (1, 60_000), (200, 7), (0, 65_000)];
    let (_opened, d, frames) = workbook_with_shapes(&at, 0);
    let xls = ibis_formats::write_xls(d.presentation()).expect("an .xls");
    let again = ibis_formats::read(&xls).expect("read again");
    let mut back = shapes(&again);
    back.sort_by_key(|s| (cell_of(&again, s.frame).1.0, cell_of(&again, s.frame).0.0));
    // The .xls writer writes the pictures only (the shapes and the charts are counted as left out in its report): the pictures are the shapes 0 and 3.
    let mut expected: Vec<((u32, u32), EmuRect)> = at.iter().copied().zip(frames.iter().copied()).enumerate().filter(|(n, _)| n % 3 == 0).map(|(_, e)| e).collect();
    expected.sort_by_key(|((c, r), _)| (*r, *c));
    assert_eq!(back.len(), expected.len(), "the shapes");
    for (shape, ((column, row), frame)) in back.iter().zip(&expected) {
        let ((c, _), (r, _)) = cell_of(&again, shape.frame);
        assert_eq!((c, r), (*column, *row), "was {frame:?}, is {:?} after saving as .xls and opening", shape.frame);
    }
}

/// A chart below the data: its anchor in the saved .xlsx and .xls is in the row it is in.
#[test]
fn a_chart_below_the_last_row_of_data_is_saved_in_its_row() {
    use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, SheetCommand};
    use ibis_formats::NewChartKind;
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    let mut d = Document::new(opened.presentation.clone());
    let sheet = d.presentation().slides[0].id;
    let name = d.presentation().slides[0].name.clone().unwrap_or_default();
    let mut edits = Vec::new();
    for (r, label) in ["", "a", "b", "c"].iter().enumerate() {
        for c in 0..2u32 {
            let input = match (r, c) {
                (0, 0) => CellInput::Value(CellValue::Text(String::new())),
                (0, _) => CellInput::Value(CellValue::Text("series".into())),
                (_, 0) => CellInput::Value(CellValue::Text((*label).into())),
                _ => CellInput::Value(CellValue::Number((r * 10) as f64)),
            };
            edits.push(CellEdit { row: r as u32, column: c, input });
        }
    }
    d.execute(vec![ibis_doc_model::Command::Sheet(SheetCommand::SetCells { sheet, edits })]).unwrap();
    let refs = ibis_formats::refs_for_range(d.presentation(), &name, CellRange { first_row: 0, first_column: 0, last_row: 3, last_column: 1 }, true).expect("references");
    let cell = ibis_doc_model::sheet_calc::sheet_of_slide(&d.presentation().slides[0]).unwrap().cell_bounds_emu(3, 399);
    let frame = EmuRect::new(cell.x, cell.y + 30_000, 3_000_000, 1_800_000);
    let id = d.ids().new_shape_id();
    let shape = opened.source.new_sheet_chart(d.presentation(), sheet, id, frame, NewChartKind::ClusteredColumn, refs).unwrap();
    let index = d.presentation().slides[0].shapes.len();
    d.execute(vec![Command::InsertShape { slide: sheet, shapes: vec![(index, shape)] }]).unwrap();
    // .xlsx
    let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
    let package = ibis_ooxml::Package::open(saved.clone()).unwrap();
    let drawing = String::from_utf8(package.read("xl/drawings/drawing1.xml").unwrap()).unwrap();
    let row: u32 = drawing.split("<xdr:row>").nth(1).and_then(|s| s.split("</xdr:row>").next()).and_then(|s| s.parse().ok()).expect("a row");
    assert_eq!(row, 399, "the chart's xdr:from row: {drawing}");
    let again = ibis_formats::open(saved).unwrap();
    let chart = again.presentation.slides[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Chart(_))).expect("the chart");
    assert_eq!(cell_of(&again.presentation, chart.frame).1.0, 399, "the chart's row after .xlsx");
    // .xls: the writer leaves a chart out and says so (it does not write it in another place).
    let (xls, report) = ibis_formats::write_xls_report(d.presentation()).expect("an .xls");
    assert_eq!(report.drawings, 1, "the chart is counted as left out of the .xls");
    let back = ibis_formats::read(&xls).expect("read again");
    assert!(back.slides[0].shapes.iter().all(|s| !matches!(s.kind, ShapeKind::Chart(_))), "no chart in the .xls");
}
