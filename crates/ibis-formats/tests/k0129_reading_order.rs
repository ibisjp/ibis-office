// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129: 文字の方向 of a cell (`readingOrder`) is read, and kept by a save in each of the workbook's formats.
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{Presentation, ReadingOrder, ShapeKind};

const SAMPLE: &str = "../../test/editing/k0129-rtl-order.xlsx";

/// The reading orders of B3, B5, B7, B9 and B11.
fn orders(presentation: &Presentation) -> Vec<ReadingOrder> {
    let sheet = sheet_of_slide(&presentation.slides[0]).expect("a sheet");
    [2, 4, 6, 8, 10].into_iter().map(|row| sheet.styles[sheet.cell(row, 1).expect("the cell").style as usize].reading_order).collect()
}

#[test]
fn the_direction_of_a_cell_is_read_and_kept() {
    use ReadingOrder::{Context, LeftToRight as Ltr, RightToLeft as Rtl};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE);
    let opened = ibis_formats::open(std::fs::read(path).expect("the sample")).expect("opens");
    let mut book = opened.presentation;
    assert_eq!(orders(&book), [Rtl, Rtl, Ltr, Rtl, Ltr]);

    // Each changed to another one: from the right, from the left, and by the text.
    for slide in &mut book.slides {
        for shape in &mut slide.shapes {
            if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                for style in &mut std::sync::Arc::make_mut(sheet).styles {
                    style.reading_order = match style.reading_order {
                        Rtl => Ltr,
                        Ltr => Context,
                        Context => Context,
                    };
                }
            }
        }
    }
    let changed = [Ltr, Ltr, Context, Ltr, Context];
    let xlsx = opened.source.save(&book, ibis_formats::SaveOptions::default()).expect("saves");
    assert_eq!(orders(&ibis_formats::open(xlsx).expect("opens again").presentation), changed, "xlsx");

    // The same file saved as .xlsb by Excel 365.
    let xlsb = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0129-rtl-order.xlsb")).expect("the .xlsb");
    assert_eq!(orders(&ibis_formats::open(xlsb).expect("opens the .xlsb").presentation), [Rtl, Rtl, Ltr, Rtl, Ltr], "xlsb");

    // And the other formats, from the file's own.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE);
    let book = ibis_formats::open(std::fs::read(path).expect("the sample")).expect("opens").presentation;
    let xls = ibis_formats::write_xls(&book).expect("an .xls");
    assert_eq!(orders(&ibis_formats::open(xls).expect("opens the .xls").presentation), orders(&book), "xls");
    let ods = ibis_odf::write_ods(&book).expect("an .ods");
    assert_eq!(orders(&ibis_odf::open(ods).expect("opens the .ods").presentation), orders(&book), "ods");
}
