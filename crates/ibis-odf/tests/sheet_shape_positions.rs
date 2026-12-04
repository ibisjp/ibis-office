// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A picture, a shape or a text box put on a sheet below the last row that holds data (or beyond the last column, or under hidden rows) is saved in an `.ods` where it is, and read back there
//! (the `.xlsx` has the same test in ibis-formats; the pptx担当 found that the picture lay over the top of the sheet, 2026-12-01).
use ibis_doc_model::{AutoShape, Color, Command, Document, EmuRect, Fill, Geometry, Picture, Rgb, Shape, ShapeKind, Stroke};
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

fn shapes(p: &ibis_doc_model::Presentation) -> Vec<Shape> {
    p.slides[0].shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))).cloned().collect()
}

fn check_round_trip(at: &[(u32, u32)], hide_rows: u8, what: &str) {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("a blank workbook");
    let mut opened = ibis_formats::open(blank).expect("opens");
    if hide_rows >= 1 {
        for shape in &mut opened.presentation.slides[0].shapes {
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
    let ods = ibis_odf::write_ods(d.presentation()).expect("an .ods");
    let again = ibis_odf::read(&ods).expect("read again");
    // An .ods holds the frames cell by cell, in the order of the cells: compare in that order.
    let mut order: Vec<usize> = (0..at.len()).collect();
    order.sort_by_key(|&i| (at[i].1, at[i].0));
    let frames: Vec<EmuRect> = order.iter().map(|&i| frames[i]).collect();
    let at: Vec<(u32, u32)> = order.iter().map(|&i| at[i]).collect();
    let at = &at[..];
    let mut back = shapes(&again);
    back.sort_by_key(|s| (s.frame.y, s.frame.x));
    assert_eq!(back.len(), frames.len(), "{what}: the shapes");
    // An .ods holds the cell a frame is in and the offset in it: the cell is what has to be the same (the default row height and column width of the sheet are the reader's own where the .ods
    // does not hold them, so the distance from the top is not compared), and the offset in the cell within the centimetres an .ods keeps (4 places, about 360 EMU).
    let sheet_before = ibis_doc_model::sheet_calc::sheet_of_slide(&d.presentation().slides[0]).unwrap().clone();
    let sheet_after = ibis_doc_model::sheet_calc::sheet_of_slide(&again.slides[0]).unwrap().clone();
    for (n, ((shape, frame), &(column, row))) in back.iter().zip(&frames).zip(at).enumerate() {
        let ((c, cx), (r, ry)) = sheet_after.locate_emu(shape.frame.x, shape.frame.y);
        assert_eq!((c, r), (column, row), "{what}: shape {n} was in cell {column},{row} ({frame:?}), is in {c},{r} ({:?}) after saving as .ods and opening", shape.frame);
        let ((_, cx0), (_, ry0)) = sheet_before.locate_emu(frame.x, frame.y);
        assert!((cx - cx0).abs() <= 400 && (ry - ry0).abs() <= 400, "{what}: shape {n} was {cx0},{ry0} into its cell, is {cx},{ry}");
        assert!((shape.frame.width - frame.width).abs() <= 400, "{what}: shape {n} width");
    }
}

#[test]
fn ods_a_shape_below_the_last_row_of_data_is_saved_in_its_row() {
    check_round_trip(&[(2, 299), (3, 4999), (1, 99_999)], 0, "rows 300, 5000, 100000");
}
#[test]
fn ods_a_shape_in_the_last_rows_and_columns_of_the_sheet_is_saved_where_it_is() {
    check_round_trip(&[(16_300, 1_048_000), (200, 7), (0, 1_048_570)], 0, "the far corner");
}
#[test]
fn ods_a_shape_under_hidden_rows_is_saved_where_it_is() {
    check_round_trip(&[(1, 25), (2, 26), (3, 400), (1, 19)], 1, "under hidden rows");
}
#[test]
fn ods_a_shape_below_rows_of_data_of_other_heights_is_saved_where_it_is() {
    check_round_trip(&[(1, 299), (2, 61), (3, 60), (0, 59), (4, 10_000)], 2, "below 60 stored rows");
}
