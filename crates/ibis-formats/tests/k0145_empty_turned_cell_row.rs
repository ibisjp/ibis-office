// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0145: an empty cell of rotated or stacked text does not make its row as tall as its font (Microsoft Excel 365 COM, Meiryo UI 11 pt
//! in a Normal of 8 pt: empty horizontal 15.75 pt; empty at 90, 45 and stacked 255: 12 pt). The reader lists the fonts a row is fitted
//! to (`Sheet::written_fonts`): the turned empty cell is not in it, the horizontal one and a turned cell with text are.

use ibis_doc_model::sheet_calc::sheet_of_slide;

fn sheet_with(cells: &str, rotation: u32) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("a blank workbook");
    let mut package = ibis_ooxml::Package::open(blank).expect("opens");
    let styles = String::from_utf8(package.read("xl/styles.xml").expect("styles")).expect("text");
    // One more font (11 pt) and two cell formats using it: xf A (the last but one) horizontal, xf B (the last) turned.
    let fonts_at = styles.find("<fonts").expect("fonts");
    let fonts_end = styles[fonts_at..].find("</fonts>").map(|e| fonts_at + e).unwrap();
    let count_of = |tag: &str, s: &str| -> usize {
        let at = s.find(&format!("<{tag} count=\"")).unwrap() + tag.len() + 9;
        s[at..at + s[at..].find('"').unwrap()].parse().unwrap()
    };
    let nfonts = count_of("fonts", &styles);
    let mut s = styles.clone();
    s.insert_str(fonts_end, "<font><sz val=\"11\"/><name val=\"Arial\"/></font>");
    s = s.replacen(&format!("<fonts count=\"{nfonts}\""), &format!("<fonts count=\"{}\"", nfonts + 1), 1);
    let xfs_at = s.find("<cellXfs").expect("cellXfs");
    let xfs_end = s[xfs_at..].find("</cellXfs>").map(|e| xfs_at + e).unwrap();
    let nxfs = count_of("cellXfs", &s);
    s.insert_str(xfs_end, &format!("<xf numFmtId=\"0\" fontId=\"{nfonts}\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"0\" fontId=\"{nfonts}\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment textRotation=\"{rotation}\"/></xf>"));
    s = s.replacen(&format!("<cellXfs count=\"{nxfs}\""), &format!("<cellXfs count=\"{}\"", nxfs + 2), 1);
    package.set_bytes("xl/styles.xml", s.replace("@A", &nxfs.to_string()).into_bytes());
    let sheet = String::from_utf8(package.read("xl/worksheets/sheet1.xml").expect("sheet")).expect("text");
    let cells = cells.replace("@A", &nxfs.to_string()).replace("@B", &(nxfs + 1).to_string());
    let at = sheet.find("<sheetData").expect("data");
    let end = sheet[at..].find("</sheetData>").map(|e| at + e + "</sheetData>".len()).or_else(|| sheet[at..].find("/>").map(|e| at + e + 2)).unwrap();
    let sheet = format!("{}<sheetData>{cells}</sheetData>{}", &sheet[..at], &sheet[end..]);
    package.set_bytes("xl/worksheets/sheet1.xml", sheet.into_bytes());
    package.save(ibis_ooxml::SaveOptions::default()).expect("saved")
}

fn fonts_of_rows(bytes: Vec<u8>) -> Vec<usize> {
    let opened = ibis_formats::open(bytes).expect("opens");
    let sheet = sheet_of_slide(&opened.presentation.slides[0]).expect("a sheet");
    (0..4u32).map(|r| sheet.written_fonts.get(&r).map_or(0, |f| f.len())).collect()
}

#[test]
fn an_empty_turned_cell_is_not_a_font_the_row_is_fitted_to() {
    for rotation in [255, 90, 45] {
        // row 1: an empty horizontal 11 pt cell; row 2: an empty turned one; row 3: a turned one with text.
        let cells = "<row r=\"1\"><c r=\"A1\" s=\"@A\"/></row><row r=\"2\"><c r=\"A2\" s=\"@B\"/></row><row r=\"3\"><c r=\"A3\" s=\"@B\" t=\"inlineStr\"><is><t>x</t></is></c></row>";
        let fonts = fonts_of_rows(sheet_with(cells, rotation));
        assert_eq!(fonts[0], 1, "rotation {rotation}: the empty horizontal cell is fitted to its font");
        assert_eq!(fonts[1], 0, "rotation {rotation}: the empty turned cell is not");
        assert_eq!(fonts[2], 1, "rotation {rotation}: a turned cell with text is");
    }
}
