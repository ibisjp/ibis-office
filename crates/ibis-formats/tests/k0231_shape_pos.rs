// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0231: Excel 96 dpi screen pixel quantization for sheet defaultRowHeight & row/@ht,
//! twoCellAnchor shape alignment relative to oneCellAnchor background image,
//! save roundtrip preservation of declared defaultRowHeight, and edge cases
//! (tasks/doc/test-design/K0231-xlsx-shape-pos.md: T01, T02, T03, T06, T07).
use std::path::Path;

use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, Document, EMU_PER_POINT, EmuRect, ShapeKind, Sheet, SheetCommand, Slide};
use ibis_formats::{Kind, SaveOptions, open, read};

fn emu_to_pt(v: i64) -> f64 {
    v as f64 / EMU_PER_POINT as f64
}

fn ensure_office_digit() {
    // k0231-shape-on-image.xlsx Normal typeface (Yu Gothic 12pt @ 96dpi = 16 ppem)
    // Windows Excel GDI measured value (matches font_digit.rs and font_metrics.rs table).
    ibis_formats::font_digit::set_office_digit(|font, ppem| match (font, ppem) {
        ("游ゴシック" | "Yu Gothic", 16) => Some((Some(9), 2048.0, 1139.0)), // i18n-ok (Excel typeface name)
        _ => None,
    });
}

fn fixture_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0231-shape-on-image.xlsx")
}

fn sheet_of(slide: &Slide) -> &Sheet {
    slide
        .shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::Sheet(sh) => Some(sh.as_ref()),
            _ => None,
        })
        .expect("sheet shape")
}

fn shape_frame_by_name(slide: &Slide, name: &str) -> EmuRect {
    let id = slide
        .shape_names
        .iter()
        .find(|(_, n)| n.as_str() == name)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("shape named {name:?} not found; names={:?}", slide.shape_names));
    slide.shape(id).unwrap().frame
}

fn make_single_sheet_xlsx(sheet_xml: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let mut pkg = ibis_ooxml::Package::open(blank).unwrap();
    pkg.set_bytes(
        "xl/styles.xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="1"><font><sz val="12"/><name val="游ゴシック"/><scheme val="minor"/></font></fonts>
  <fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
  <borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>
  <cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>"#
            .as_bytes()
            .to_vec(),
    );
    pkg.set_bytes("xl/worksheets/sheet1.xml", sheet_xml.as_bytes().to_vec());
    pkg.save(SaveOptions::default()).unwrap()
}

/// T01: Windows Excel 365 COM M1a sweep (19.00..21.00, 15.00, 18.75, 20.1 pt) for both
/// `<sheetFormatPr defaultRowHeight="..." customHeight="1"/>` and individual `<row ht="..." customHeight="1"/>`.
#[test]
fn k0231_screen_row_offsets_match_excel_pixel_quantization() {
    ensure_office_digit();
    // (declared_pt, expected_excel_365_com_screen_pitch_pt) from M1a measurement.
    let cases: &[(f64, f64)] = &[
        (19.00, 18.75),
        (19.25, 18.75),
        (19.50, 19.50),
        (19.75, 19.50),
        (20.00, 19.50),
        (20.25, 20.25),
        (20.50, 20.25),
        (20.75, 20.25),
        (21.00, 21.00),
        (15.00, 15.00),
        (18.75, 18.75),
        (20.10, 19.50),
    ];

    for &(declared, expected_pitch) in cases {
        // 1) defaultRowHeight + customHeight="1"
        let def_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetFormatPr baseColWidth="10" defaultRowHeight="{declared}" customHeight="1"/>
  <sheetData><row r="11"><c r="A11" t="inlineStr"><is><t>X</t></is></c></row></sheetData>
</worksheet>"#
        );
        let pres = read(&make_single_sheet_xlsx(&def_xml)).unwrap();
        let sheet = sheet_of(&pres.slides[0]);
        let ys = sheet.row_offsets();
        let pitch_def = emu_to_pt(ys[10]) / 10.0;
        assert!(
            (pitch_def - expected_pitch).abs() < 1e-3,
            "defaultRowHeight={declared}: expected pitch {expected_pitch} pt, got {pitch_def} pt (ys[10]={})",
            emu_to_pt(ys[10])
        );
        assert!(
            (emu_to_pt(sheet.declared_default_row.0) - declared).abs() < 1e-3,
            "defaultRowHeight={declared}: declared_default_row must preserve {declared}, got {}",
            emu_to_pt(sheet.declared_default_row.0)
        );

        // 2) individual <row ht="..." customHeight="1"/>
        let rows_xml: String = (1..=10)
            .map(|r| format!(r#"<row r="{r}" ht="{declared}" customHeight="1"/>"#))
            .collect();
        let ind_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetFormatPr baseColWidth="10" defaultRowHeight="15" customHeight="1"/>
  <sheetData>{rows_xml}<row r="11"><c r="A11" t="inlineStr"><is><t>X</t></is></c></row></sheetData>
</worksheet>"#
        );
        let pres_ind = read(&make_single_sheet_xlsx(&ind_xml)).unwrap();
        let sheet_ind = sheet_of(&pres_ind.slides[0]);
        let ys_ind = sheet_ind.row_offsets();
        let pitch_ind = emu_to_pt(ys_ind[10]) / 10.0;
        assert!(
            (pitch_ind - expected_pitch).abs() < 1e-3,
            "row/@ht={declared}: expected pitch {expected_pitch} pt, got {pitch_ind} pt"
        );
    }
}

/// T02: Screen coordinates of twoCellAnchor red rounded rects relative to the oneCellAnchor background image
/// match Windows Excel 365 COM (M1b) within 0.5 pt.
#[test]
fn k0231_two_cell_shape_relative_to_one_cell_image_on_screen() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0231-shape-on-image.xlsx");
    let pres = read(&bytes).unwrap();
    let slide = &pres.slides[0];
    let img = shape_frame_by_name(slide, "BgImage");
    assert_eq!((img.x, img.y), (0, 0));
    assert!((emu_to_pt(img.width) - 1424.207).abs() < 0.05);
    assert!((emu_to_pt(img.height) - 738.065).abs() < 0.05);

    // Windows Excel 365 COM M1b measurements (pt, relative to BgImage origin (0, 0)):
    let expected: &[(&str, (f64, f64, f64, f64))] = &[
        ("RedA", (22.680, 92.874, 93.887, 17.656)),
        ("RedB", (1201.986, 157.623, 135.065, 17.536)),
        ("RedC", (1201.715, 225.389, 215.106, 17.656)),
        ("Note21", (156.000, 409.500, 234.000, 39.000)),
    ];
    for &(name, (ex, ey, ew, eh)) in expected {
        let f = shape_frame_by_name(slide, name);
        let (dx, dy, w, h) = (
            emu_to_pt(f.x - img.x),
            emu_to_pt(f.y - img.y),
            emu_to_pt(f.width),
            emu_to_pt(f.height),
        );
        assert!(
            (dx - ex).abs() <= 0.5 && (dy - ey).abs() <= 0.5 && (w - ew).abs() <= 0.5 && (h - eh).abs() <= 0.5,
            "T02 {name}: got ({dx:.3}, {dy:.3}, {w:.3}, {h:.3}) pt, Excel COM ({ex:.3}, {ey:.3}, {ew:.3}, {eh:.3}) pt"
        );
    }
}

/// T03: editAs variants (omitted, oneCell, absolute) and absoluteAnchor relative to oneCellAnchor image.
#[test]
fn k0231_anchor_variants_relative_to_image() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0231-shape-on-image.xlsx");
    let pres = read(&bytes).unwrap();
    let slide = &pres.slides[1];
    let img = shape_frame_by_name(slide, "BgImage");

    let expected: &[(&str, (f64, f64, f64, f64))] = &[
        ("TwoOmitted", (78.0, 97.5, 156.0, 19.5)),
        ("TwoOneCell", (312.0, 156.0, 156.0, 19.5)),
        ("TwoAbsolute", (546.0, 214.5, 156.0, 19.5)),
        ("AbsAnchor", (100.0, 250.0, 120.0, 40.0)),
    ];
    for &(name, (ex, ey, ew, eh)) in expected {
        let f = shape_frame_by_name(slide, name);
        let (dx, dy, w, h) = (
            emu_to_pt(f.x - img.x),
            emu_to_pt(f.y - img.y),
            emu_to_pt(f.width),
            emu_to_pt(f.height),
        );
        assert!(
            (dx - ex).abs() <= 0.05 && (dy - ey).abs() <= 0.05 && (w - ew).abs() <= 0.05 && (h - eh).abs() <= 0.05,
            "T03 {name}: got ({dx:.3}, {dy:.3}, {w:.3}, {h:.3}) pt, Excel COM ({ex:.3}, {ey:.3}, {ew:.3}, {eh:.3}) pt"
        );
    }
}

/// T06: Saving an edited workbook preserves declared `defaultRowHeight="20" customHeight="1"` (not downgraded to 19.5)
/// and leaves untouched shape anchors, adj, and red stroke color intact.
#[test]
fn k0231_save_preserves_declared_default_row_height_and_anchors() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0231-shape-on-image.xlsx");
    let opened = open(bytes).unwrap();
    let slide_id = opened.presentation.slides[0].id;
    let before_red_a = shape_frame_by_name(&opened.presentation.slides[0], "RedA");
    let before_red_c = shape_frame_by_name(&opened.presentation.slides[0], "RedC");

    // Edit one unrelated cell (A2) so save performs an in-place sheet update.
    let mut doc = Document::new(opened.presentation);
    doc.execute(vec![Command::Sheet(SheetCommand::SetCells {
        sheet: slide_id,
        edits: vec![CellEdit {
            row: 1,
            column: 0,
            input: CellInput::Value(CellValue::Text("Edited".into())),
        }],
    })])
    .unwrap();

    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).expect("save");

    // Inspect saved XML directly: defaultRowHeight must remain 20 (never downgraded to 19.5).
    let pkg = ibis_ooxml::Package::open(saved.clone()).unwrap();
    let sheet_xml = String::from_utf8(pkg.read("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let doc_xml = roxmltree::Document::parse(&sheet_xml).unwrap();
    let fmt = doc_xml
        .descendants()
        .find(|n| n.tag_name().name() == "sheetFormatPr")
        .expect("T06: sheetFormatPr preserved");
    let saved_default_ht: f64 = fmt
        .attribute("defaultRowHeight")
        .expect("T06: defaultRowHeight attr")
        .parse()
        .unwrap();
    assert!(
        (saved_default_ht - 20.0).abs() < 1e-6 && fmt.attribute("customHeight") == Some("1"),
        "T06: declared defaultRowHeight=20 customHeight=1 must be preserved, got {saved_default_ht} / {:?}",
        fmt.attribute("customHeight")
    );

    let drawing_xml = String::from_utf8(pkg.read("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert!(drawing_xml.contains(r#"val="FF0000""#), "T06: red stroke color preserved");
    assert!(drawing_xml.contains(r#"val 16667"#), "T06: roundRect adj preserved");
    assert!(drawing_xml.contains("<xdr:rowOff>188900</xdr:rowOff>"), "T06: RedA rowOff preserved");
    assert!(drawing_xml.contains("<xdr:rowOff>138295</xdr:rowOff>"), "T06: RedC rowOff preserved");

    // Reopen and verify exact coordinates match before save.
    let reopened = read(&saved).unwrap();
    assert_eq!(shape_frame_by_name(&reopened.slides[0], "RedA"), before_red_a);
    assert_eq!(shape_frame_by_name(&reopened.slides[0], "RedC"), before_red_c);
}

/// T07: Edge cases — (0,0) origin, hidden rows & column crossed by twoCellAnchor, mixed custom & default heights,
/// single-shape sheet, and empty sheet.
#[test]
fn k0231_edge_cases_hidden_rows_zero_origin_and_mixed_heights() {
    ensure_office_digit();
    let bytes = std::fs::read(fixture_path()).expect("read k0231-shape-on-image.xlsx");
    let pres = read(&bytes).unwrap();

    // Sheet 3: EdgeCases
    let edge = &pres.slides[2];
    let z = shape_frame_by_name(edge, "ZeroOrigin");
    assert!((emu_to_pt(z.x) - 0.0).abs() < 0.05 && (emu_to_pt(z.y) - 0.0).abs() < 0.05);
    assert!((emu_to_pt(z.width) - 78.0).abs() < 0.05 && (emu_to_pt(z.height) - 19.5).abs() < 0.05);

    // CrossHidden: from (col 1, row 2) to (col 4, row 9), col 2 (1-based 3) hidden, rows 3-4 (1-based 4-5) hidden,
    // row 7 (1-based 8) custom ht=25 -> floor(25/0.75)*0.75 = 24.75 pt; rows 0,1,2,5,6,8 = 19.5 pt.
    // Width = cols 1, 3 (col 2 hidden) = 2 * 78 = 156 pt.
    // Top = rows 0, 1 = 2 * 19.5 = 39.0 pt.
    // Height = rows 2(19.5), 3(0), 4(0), 5(19.5), 6(19.5), 7(24.75), 8(19.5) = 102.75 pt!
    let ch = shape_frame_by_name(edge, "CrossHidden");
    assert!(
        (emu_to_pt(ch.x) - 78.0).abs() < 0.05
            && (emu_to_pt(ch.y) - 39.0).abs() < 0.05
            && (emu_to_pt(ch.width) - 156.0).abs() < 0.05
            && (emu_to_pt(ch.height) - 102.75).abs() < 0.05,
        "T07 CrossHidden: got ({:.3}, {:.3}, {:.3}, {:.3}) pt, expected (78.0, 39.0, 156.0, 102.75) pt",
        emu_to_pt(ch.x),
        emu_to_pt(ch.y),
        emu_to_pt(ch.width),
        emu_to_pt(ch.height)
    );

    // Sheet 4: SingleShape
    let single = &pres.slides[3];
    let one = shape_frame_by_name(single, "OnlyOne");
    assert!(
        (emu_to_pt(one.x) - 156.0).abs() < 0.05
            && (emu_to_pt(one.y) - 195.0).abs() < 0.05
            && (emu_to_pt(one.width) - 156.0).abs() < 0.05
            && (emu_to_pt(one.height) - 19.5).abs() < 0.05,
        "T07 SingleShape: got ({:.3}, {:.3}, {:.3}, {:.3}) pt",
        emu_to_pt(one.x),
        emu_to_pt(one.y),
        emu_to_pt(one.width),
        emu_to_pt(one.height)
    );

    // Sheet 5: EmptySheet (no crash, default row is 19.5 pt)
    let empty = &pres.slides[4];
    let empty_sheet = sheet_of(empty);
    assert!((emu_to_pt(empty_sheet.default_row) - 19.5).abs() < 0.05);
}
