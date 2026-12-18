// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 ODS（ODF-S1〜S6）精度・Excel 365 互換テスト（T01〜T12）。
//! 設計書：`tasks/doc/test-design/issue-249-ods-odt-accuracy.md` §5.1。

#[path = "common/keep.rs"]
mod keep;

use std::sync::Arc;

use ibis_doc_model::pivot::{PivotAliases, PivotSource, PivotTable};
use ibis_doc_model::sheet::{
    CellKind, CellRange, CellRun, CellStyle, CfKind, CfRule, CfStyle, ConditionalFormat, DefinedName,
    SheetCell, SheetPrint, SparklineGroup,
};
use ibis_doc_model::sheet_calc::{BookView, sheet_of_slide};
use ibis_doc_model::{
    AutoShape, CellError, CellValue, Color, EmuRect, Fill, Geometry, Presentation, Rgb, Shape,
    ShapeId, ShapeKind, Stroke, TextBody,
};
use ibis_ooxml::zip::{Archive, EntryMeta, STORED, Writer, crc32};

const ODS_MIME: &str = "application/vnd.oasis.opendocument.spreadsheet";

fn build_ods(auto_styles: &str, body: &str, styles_xml: Option<&str>, settings_xml: Option<&str>, extra: &[(&str, &str)]) -> Vec<u8> {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
  xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink"
  xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0"
  xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2">
  <office:automatic-styles>{auto_styles}</office:automatic-styles>
  <office:body><office:spreadsheet>{body}</office:spreadsheet></office:body>
</office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = ODS_MIME.as_bytes();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    if let Some(s) = styles_xml {
        zip.add("styles.xml", EntryMeta::new(), s.as_bytes()).unwrap();
    }
    if let Some(s) = settings_xml {
        zip.add("settings.xml", EntryMeta::new(), s.as_bytes()).unwrap();
    }
    for &(name, xml) in extra {
        zip.add(name, EntryMeta::new(), xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

fn read(ods: &[u8]) -> Result<Presentation, impl std::fmt::Debug> {
    let read = ibis_odf::read(ods);
    if let Ok(book) = &read {
        keep::keep("ods", ods, || ibis_odf::write_ods(book).unwrap());
    }
    read
}

fn zip_part(bytes: &[u8], name: &str) -> String {
    let archive = Archive::new(bytes.to_vec().into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("missing zip entry {name}"));
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

fn recalc_all(p: &Presentation) -> std::collections::HashMap<(usize, u32, u32), CellValue> {
    let view = BookView::new(p);
    let formulas = view.formula_cells();
    let calculated = view.calculate_only(&formulas);
    let mut map = std::collections::HashMap::new();
    for r in calculated {
        map.insert(r.cell, r.value);
    }
    map
}

fn blank_book() -> Presentation {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    ibis_formats::read(&blank).unwrap()
}

fn sheet_mut(p: &mut Presentation, index: usize) -> &mut ibis_doc_model::Sheet {
    for shape in &mut p.slides[index].shapes {
        if let ShapeKind::Sheet(sheet) = &mut shape.kind {
            return Arc::make_mut(sheet);
        }
    }
    panic!("no sheet on slide {index}");
}

fn push_cell(sheet: &mut ibis_doc_model::Sheet, row: u32, column: u32, value: CellValue, text: &str, style: u32) {
    let kind = CellKind::of(&value);
    sheet.cells.push(SheetCell {
        row,
        column,
        value,
        text: text.to_string(),
        kind,
        formula: None,
        style,
        phonetic: None,
        runs: None,
    });
}

// =========================================================================
// T01 (R01, ODF-S1): number:time-style truncate-on-overflow="false"
// =========================================================================
#[test]
fn t01_elapsed_time_hours_overflow() {
    let ods = build_ods(
        r#"
        <number:time-style style:name="N_LONG" number:truncate-on-overflow="false">
          <number:hours number:style="long"/><number:text>:</number:text>
          <number:minutes number:style="long"/><number:text>:</number:text>
          <number:seconds number:style="long"/>
        </number:time-style>
        <number:time-style style:name="N_SHORT" number:truncate-on-overflow="false">
          <number:hours number:style="short"/><number:text>:</number:text>
          <number:minutes number:style="long"/><number:text>:</number:text>
          <number:seconds number:style="long"/>
        </number:time-style>
        <style:style style:name="ceLong" style:family="table-cell" style:data-style-name="N_LONG"/>
        <style:style style:name="ceShort" style:family="table-cell" style:data-style-name="N_SHORT"/>
        "#,
        r#"
        <table:table table:name="Elapsed">
          <table:table-column/><table:table-column/>
          <table:table-row>
            <table:table-cell table:style-name="ceLong" office:value-type="time" office:time-value="PT36H15M30S"><text:p>36:15:30</text:p></table:table-cell>
            <table:table-cell table:style-name="ceShort" office:value-type="time" office:time-value="PT36H15M30S"><text:p>36:15:30</text:p></table:table-cell>
          </table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    let sheet = sheet_of_slide(&pres.slides[0]).unwrap();
    let c0 = sheet.cell(0, 0).unwrap();
    let c1 = sheet.cell(0, 1).unwrap();
    let fmt0 = &sheet.styles[c0.style as usize].number_format;
    let fmt1 = &sheet.styles[c1.style as usize].number_format;
    assert_eq!(fmt0, "[hh]:mm:ss", "must not corrupt to [[h]h]:mm:ss");
    assert_eq!(fmt1, "[h]:mm:ss");
    assert_eq!(c0.text, "36:15:30");
    assert_eq!(c1.text, "36:15:30");
}

// =========================================================================
// T02 (R02, ODF-S1): 3-section style:map with value()=0 + Excel non-regression
// =========================================================================
#[test]
fn t02_three_section_zero_map_and_excel_compat() {
    let ods = build_ods(
        r#"
        <number:number-style style:name="N_NEG">
          <number:text>(</number:text>
          <number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/>
          <number:text>)</number:text>
        </number:number-style>
        <number:number-style style:name="N_ZERO">
          <number:text>-</number:text>
        </number:number-style>
        <number:number-style style:name="N_MAIN">
          <number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/>
          <style:map style:condition="value()&lt;0" style:apply-style-name="N_NEG"/>
          <style:map style:condition="value()=0" style:apply-style-name="N_ZERO"/>
        </number:number-style>
        <number:number-style style:name="N_EX_POS">
          <number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/>
        </number:number-style>
        <number:number-style style:name="N_EX_MAIN">
          <number:text>-</number:text>
          <number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/>
          <style:map style:condition="value()&gt;=0" style:apply-style-name="N_EX_POS"/>
        </number:number-style>
        <style:style style:name="ce3" style:family="table-cell" style:data-style-name="N_MAIN"/>
        <style:style style:name="ceEx" style:family="table-cell" style:data-style-name="N_EX_MAIN"/>
        "#,
        r#"
        <table:table table:name="Multi">
          <table:table-column/><table:table-column/><table:table-column/>
          <table:table-row>
            <table:table-cell table:style-name="ce3" office:value-type="float" office:value="4200"/>
            <table:table-cell table:style-name="ce3" office:value-type="float" office:value="-4200"/>
            <table:table-cell table:style-name="ce3" office:value-type="float" office:value="0"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell table:style-name="ceEx" office:value-type="float" office:value="1200"/>
            <table:table-cell table:style-name="ceEx" office:value-type="float" office:value="-1200"/>
            <table:table-cell table:style-name="ceEx" office:value-type="float" office:value="0"/>
          </table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    let sheet = sheet_of_slide(&pres.slides[0]).unwrap();
    assert_eq!(sheet.cell(0, 0).unwrap().text, "4,200");
    assert_eq!(sheet.cell(0, 1).unwrap().text, "(4,200)");
    assert_eq!(sheet.cell(0, 2).unwrap().text, "-", "zero section must show '-' not '0'");
    // Excel-style main-negative + value()>=0 non-regression.
    assert_eq!(sheet.cell(1, 0).unwrap().text, "1,200");
    assert_eq!(sheet.cell(1, 1).unwrap().text, "-1,200");
    assert_eq!(sheet.cell(1, 2).unwrap().text, "0");
}

// =========================================================================
// T03 (R03, ODF-S2): style:use-optimal-row-height="true" vs "false"
// =========================================================================
#[test]
fn t03_optimal_row_height_wrap_and_vertical_stacked() {
    let ods = build_ods(
        r#"
        <style:style style:name="coNarrow" style:family="table-column">
          <style:table-column-properties style:column-width="2.0cm"/>
        </style:style>
        <style:style style:name="roOpt" style:family="table-row">
          <style:table-row-properties style:row-height="0.45cm" style:use-optimal-row-height="true"/>
        </style:style>
        <style:style style:name="roFix" style:family="table-row">
          <style:table-row-properties style:row-height="0.45cm" style:use-optimal-row-height="false"/>
        </style:style>
        <style:style style:name="ceWrap" style:family="table-cell">
          <style:table-cell-properties fo:wrap-option="wrap"/>
          <style:text-properties fo:font-size="11pt"/>
        </style:style>
        <style:style style:name="ceVert" style:family="table-cell">
          <style:table-cell-properties style:direction="ttb"/>
          <style:text-properties fo:font-size="11pt"/>
        </style:style>
        "#,
        r#"
        <table:table table:name="Heights">
          <table:table-column table:style-name="coNarrow"/>
          <table:table-row table:style-name="roOpt">
            <table:table-cell table:style-name="ceWrap" office:value-type="string">
              <text:p>Alpha Bravo Charlie Delta Echo Foxtrot Golf Hotel India Juliet Kilo Lima Mike November</text:p>
            </table:table-cell>
          </table:table-row>
          <table:table-row table:style-name="roFix">
            <table:table-cell table:style-name="ceWrap" office:value-type="string">
              <text:p>Alpha Bravo Charlie Delta Echo Foxtrot Golf Hotel India Juliet Kilo Lima Mike November</text:p>
            </table:table-cell>
          </table:table-row>
          <table:table-row table:style-name="roOpt">
            <table:table-cell table:style-name="ceVert" office:value-type="string">
              <text:p>ABCDEF</text:p>
            </table:table-cell>
          </table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    let sheet = sheet_of_slide(&pres.slides[0]).unwrap();
    let row_pt = |r: usize| sheet.rows[r] as f64 / 12_700.0;
    assert!(!sheet.custom_rows.contains(&0), "optimal wrapped row must not have customHeight");
    assert!(sheet.custom_rows.contains(&1), "non-optimal fixed row must keep customHeight");
    assert!(!sheet.custom_rows.contains(&2), "optimal vertical stacked row must not have customHeight");
    assert!(row_pt(0) >= 70.0, "wrapped optimal row should expand >= 70 pt, got {:.1} pt", row_pt(0));
    assert!((row_pt(1) - 12.75).abs() <= 1.0, "fixed 0.45cm row should stay ~12.4-12.8 pt, got {:.1} pt", row_pt(1));
    // Vertical stacked (`rotation == 255`) optimal row must stay unlocked (`!custom_rows`) with no `customHeight`/`ht`
    // in the generated worksheet XML so `ibis-office-xlsx`'s `row_fit` expands it to `n * line + 1.5 pt` (>= 70 pt).
    assert_eq!(sheet.styles[sheet.cell(2, 0).unwrap().style as usize].rotation, 255);
    let xlsx = ibis_odf::to_ooxml(&ods).unwrap().unwrap();
    let sheet_xml = zip_part(&xlsx, "xl/worksheets/sheet1.xml");
    assert!(sheet_xml.contains("<row r=\"1\">"), "optimal wrapped row must omit ht/customHeight: {sheet_xml}");
    assert!(sheet_xml.contains("<row r=\"2\" ht=\"") && sheet_xml.contains("customHeight=\"1\""), "fixed row must keep ht/customHeight: {sheet_xml}");
    assert!(sheet_xml.contains("<row r=\"3\">"), "optimal vertical stacked row must omit ht/customHeight: {sheet_xml}");
}

// =========================================================================
// T04 (R04, ODF-S3): 3D ref, matrix array formula, full-col ref, colon sheet
// =========================================================================
#[test]
fn t04_formulas_3d_array_fullcol_colon_sheet_recalc() {
    // Deliberately omit cached `office:value` on all formula cells so recalc proves formulas evaluate correctly.
    let ods = build_ods(
        "",
        r#"
        <table:table table:name="Sheet1">
          <table:table-row>
            <table:table-cell office:value-type="float" office:value="10"/>
            <table:table-cell office:value-type="float" office:value="1"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="float" office:value="20"/>
            <table:table-cell office:value-type="float" office:value="2"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="float" office:value="30"/>
            <table:table-cell office:value-type="float" office:value="3"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell table:number-columns-repeated="2"/>
            <table:table-cell table:formula="of:=SUM([$Sheet1.A1:$Sheet3.A1])"/>
            <table:table-cell table:formula="of:=SUM([.A1:.A3]*[.B1:.B3])" table:number-matrix-columns-spanned="1" table:number-matrix-rows-spanned="1"/>
            <table:table-cell table:formula="of:=SUM([.A:.A])"/>
            <table:table-cell table:formula="of:=[$'Q1:Q2'.A1]+1"/>
          </table:table-row>
        </table:table>
        <table:table table:name="Sheet2">
          <table:table-row><table:table-cell office:value-type="float" office:value="20"/></table:table-row>
        </table:table>
        <table:table table:name="Sheet3">
          <table:table-row><table:table-cell office:value-type="float" office:value="30"/></table:table-row>
        </table:table>
        <table:table table:name="Q1:Q2">
          <table:table-row><table:table-cell office:value-type="float" office:value="99"/></table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    let s0 = sheet_of_slide(&pres.slides[0]).unwrap();
    assert_eq!(s0.cell(3, 2).unwrap().formula.as_deref(), Some("SUM(Sheet1:Sheet3!A1)"));
    assert_eq!(s0.cell(3, 3).unwrap().formula.as_deref(), Some("SUM(A1:A3*B1:B3)"));
    assert!(s0.spills.contains_key(&(3, 3)), "matrix array formula must be recorded in sheet.spills");
    assert_eq!(s0.cell(3, 4).unwrap().formula.as_deref(), Some("SUM(A:A)"));
    // One cell of the sheet named `Q1:Q2`, not the cells of the sheets from Q1 to Q2: no `@` is shown, and none is written.
    assert_eq!(s0.cell(3, 5).unwrap().formula.as_deref(), Some("'Q1:Q2'!A1+1"));
    let content = zip_part(&ibis_odf::write_ods(&pres).unwrap(), "content.xml");
    assert!(content.contains("of:=[$'Q1:Q2'.A1]+1") && !content.contains("SINGLE"), "{content}");

    let vals = recalc_all(&pres);
    assert_eq!(vals.get(&(0, 3, 2)), Some(&CellValue::Number(60.0)), "3D SUM");
    assert_eq!(vals.get(&(0, 3, 3)), Some(&CellValue::Number(140.0)), "matrix array SUM");
    assert_eq!(vals.get(&(0, 3, 4)), Some(&CellValue::Number(60.0)), "full-column SUM");
    assert_eq!(vals.get(&(0, 3, 5)), Some(&CellValue::Number(100.0)), "colon sheet ref");
}

// =========================================================================
// T05 (R04, ODF-S3): Named expressions + array constant + roundtrip
// =========================================================================
#[test]
fn t05_named_expressions_and_array_constant_roundtrip() {
    let ods = build_ods(
        "",
        r#"
        <table:table table:name="Sheet1">
          <table:table-row><table:table-cell office:value-type="float" office:value="10"/></table:table-row>
          <table:table-row><table:table-cell office:value-type="float" office:value="20"/></table:table-row>
          <table:table-row><table:table-cell office:value-type="float" office:value="30"/></table:table-row>
          <table:table-row>
            <table:table-cell/>
            <table:table-cell table:formula="of:=TotalExpr*TaxRate"/>
            <table:table-cell table:formula="of:=SUM({1;2|3;4})"/>
            <table:table-cell table:formula="of:=SUM([$Sheet1.A1:$Sheet3.A1])"/>
            <table:table-cell table:formula="of:=SUM([.A:.A])"/>
            <table:table-cell table:formula="of:=LocalFactor*5"/>
          </table:table-row>
          <table:named-expressions>
            <table:named-expression table:name="LocalFactor" table:base-cell-address="$Sheet1.$A$1" table:expression="of:=3"/>
          </table:named-expressions>
        </table:table>
        <table:table table:name="Sheet2">
          <table:table-row><table:table-cell office:value-type="float" office:value="20"/></table:table-row>
        </table:table>
        <table:table table:name="Sheet3">
          <table:table-row><table:table-cell office:value-type="float" office:value="30"/></table:table-row>
        </table:table>
        <table:named-expressions>
          <table:named-expression table:name="TaxRate" table:base-cell-address="$Sheet1.$A$1" table:expression="of:=0.1"/>
          <table:named-expression table:name="TotalExpr" table:base-cell-address="$Sheet1.$A$1" table:expression="of:=SUM([$Sheet1.$A$1:$Sheet1.$A$3])"/>
        </table:named-expressions>
        "#,
        None,
        None,
        &[],
    );
    let first = read(&ods).unwrap();
    let v1 = recalc_all(&first);
    assert_eq!(v1.get(&(0, 3, 1)), Some(&CellValue::Number(6.0)));
    assert_eq!(v1.get(&(0, 3, 2)), Some(&CellValue::Number(10.0)));
    assert_eq!(v1.get(&(0, 3, 3)), Some(&CellValue::Number(60.0)));
    assert_eq!(v1.get(&(0, 3, 4)), Some(&CellValue::Number(60.0)));
    assert_eq!(v1.get(&(0, 3, 5)), Some(&CellValue::Number(15.0)));

    let written = ibis_odf::write_ods(&first).unwrap();
    let content = zip_part(&written, "content.xml");
    assert!(content.contains("{1;2|3;4}"), "array constant row separator must be `|`: {content}");
    assert!(content.contains("[.A:.A]"), "full-column reference must be bracketed: {content}");
    assert!(content.contains("[$Sheet1.A1:$Sheet3.A1]"), "3D reference must preserve both sheets: {content}");
    assert!(content.contains("table:name=\"TaxRate\"") && content.contains("table:name=\"TotalExpr\"") && content.contains("table:name=\"LocalFactor\""), "named expressions missing: {content}");

    let second = read(&written).unwrap();
    let v2 = recalc_all(&second);
    assert_eq!(v2.get(&(0, 3, 1)), Some(&CellValue::Number(6.0)));
    assert_eq!(v2.get(&(0, 3, 2)), Some(&CellValue::Number(10.0)));
    assert_eq!(v2.get(&(0, 3, 3)), Some(&CellValue::Number(60.0)));
    assert_eq!(v2.get(&(0, 3, 4)), Some(&CellValue::Number(60.0)));
    assert_eq!(v2.get(&(0, 3, 5)), Some(&CellValue::Number(15.0)));
}

// =========================================================================
// T06 (R05, ODF-S4): Coexistence of calcext:conditional-formats & style:map
// =========================================================================
#[test]
fn t06_conditional_format_coexistence_no_duplicates() {
    let ods = build_ods(
        r##"
        <style:style style:name="cfRed" style:family="table-cell">
          <style:table-cell-properties fo:background-color="#ffc7ce"/>
        </style:style>
        <style:style style:name="cfGreen" style:family="table-cell">
          <style:table-cell-properties fo:background-color="#c6efce"/>
        </style:style>
        <style:style style:name="ceMapB" style:family="table-cell">
          <style:map style:condition="cell-content()&gt;50" style:apply-style-name="cfGreen"/>
        </style:style>
        <style:style style:name="ceMapOverlapA" style:family="table-cell">
          <style:map style:condition="cell-content()&lt;10" style:apply-style-name="cfRed"/>
        </style:style>
        "##,
        r#"
        <table:table table:name="CF">
          <table:table-column/><table:table-column/><table:table-column/>
          <table:table-row>
            <table:table-cell table:style-name="ceMapOverlapA" office:value-type="float" office:value="5"/>
            <table:table-cell table:style-name="ceMapB" office:value-type="float" office:value="80"/>
            <table:table-cell office:value-type="float" office:value="90"/>
          </table:table-row>
          <calcext:conditional-formats>
            <calcext:conditional-format calcext:target-range-address="CF.A1:CF.A1">
              <calcext:condition calcext:apply-style-name="cfRed" calcext:value="&lt;10" calcext:base-cell-address="CF.A1"/>
            </calcext:conditional-format>
            <calcext:conditional-format calcext:target-range-address="CF.C1:CF.C1">
              <calcext:condition calcext:apply-style-name="cfGreen" calcext:value="&gt;50" calcext:base-cell-address="CF.C1"/>
            </calcext:conditional-format>
          </calcext:conditional-formats>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    let sheet = sheet_of_slide(&pres.slides[0]).unwrap();
    let count_for_col = |col: u32| -> usize {
        sheet.conditional.iter().filter(|cf| cf.ranges.iter().any(|r| r.first_column == col && r.last_column == col)).map(|cf| cf.rules.len()).sum()
    };
    assert_eq!(count_for_col(0), 1, "Col A must not duplicate overlapping calcext + style:map rules: {:?}", sheet.conditional);
    assert_eq!(count_for_col(1), 1, "Col B style:map must be preserved alongside calcext: {:?}", sheet.conditional);
    assert_eq!(count_for_col(2), 1, "Col C calcext must be preserved: {:?}", sheet.conditional);
    let col_b_fill = sheet.conditional.iter().find(|cf| cf.ranges.iter().any(|r| r.first_column == 1)).and_then(|cf| cf.rules[0].style.as_ref()).and_then(|s| s.fill);
    assert_eq!(col_b_fill, Some(Rgb(0xC6EFCE)));
}

// =========================================================================
// T07 (R05, ODF-S4): Conditional format write (6 text/error verbs + style:map)
// =========================================================================
#[test]
fn t07_conditional_format_write_text_error_and_style_map() {
    let mut pres = blank_book();
    let sheet = sheet_mut(&mut pres, 0);
    for r in 0..8u32 {
        push_cell(sheet, r, 0, CellValue::Text(format!("val{r}")), &format!("val{r}"), 0);
    }
    let red = Some(CfStyle { fill: Some(Rgb(0xFFC7CE)), ..Default::default() });
    let green = Some(CfStyle { fill: Some(Rgb(0xC6EFCE)), ..Default::default() });
    let single = |r: u32| vec![CellRange { first_row: r, last_row: r, first_column: 0, last_column: 0 }];
    sheet.conditional = vec![
        ConditionalFormat { source_index: None, ranges: single(0), rules: vec![CfRule { kind: CfKind::CellIs { operator: "greaterThan".into(), formulas: vec!["50".into()] }, priority: 1, stop: false, style: green.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(1), rules: vec![CfRule { kind: CfKind::Expression("A2>10".into()), priority: 2, stop: false, style: green.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(2), rules: vec![CfRule { kind: CfKind::Expression("NOT(ISERROR(SEARCH(\"ok\",A3)))".into()), priority: 3, stop: false, style: green.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(3), rules: vec![CfRule { kind: CfKind::Expression("ISERROR(SEARCH(\"bad\",A4))".into()), priority: 4, stop: false, style: red.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(4), rules: vec![CfRule { kind: CfKind::Expression("LEFT(A5,2)=\"go\"".into()), priority: 5, stop: false, style: green.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(5), rules: vec![CfRule { kind: CfKind::Expression("RIGHT(A6,3)=\"end\"".into()), priority: 6, stop: false, style: green.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(6), rules: vec![CfRule { kind: CfKind::Expression("ISERROR(A7)".into()), priority: 7, stop: false, style: red.clone() }] },
        ConditionalFormat { source_index: None, ranges: single(7), rules: vec![CfRule { kind: CfKind::Expression("NOT(ISERROR(A8))".into()), priority: 8, stop: false, style: green }] },
    ];
    let written = ibis_odf::write_ods(&pres).unwrap();
    let content = zip_part(&written, "content.xml");
    for needle in [
        "contains-text(&quot;ok&quot;)",
        "not-contains-text(&quot;bad&quot;)",
        "begins-with(&quot;go&quot;)",
        "ends-with(&quot;end&quot;)",
        "calcext:value=\"is-error\"",
        "calcext:value=\"is-no-error\"",
        "style:map style:condition=\"of:cell-content()&gt;50\"",
        "style:map style:condition=\"of:is-true-formula([.A2]&gt;10)\"",
    ] {
        assert!(content.contains(needle), "expected {needle} in content.xml:\n{content}");
    }
    let again = read(&written).unwrap();
    let back = sheet_of_slide(&again.slides[0]).unwrap();
    assert_eq!(back.conditional.len(), 8, "all 8 conditional format rules must roundtrip: {:?}", back.conditional);
    assert!(matches!(&back.conditional[0].rules[0].kind, CfKind::CellIs { operator, .. } if operator == "greaterThan"));
    assert!(matches!(&back.conditional[2].rules[0].kind, CfKind::Expression(f) if f.contains("SEARCH(\"ok\"")));
    assert!(matches!(&back.conditional[3].rules[0].kind, CfKind::Expression(f) if f.contains("ISERROR(SEARCH(\"bad\"")));
    assert!(matches!(&back.conditional[4].rules[0].kind, CfKind::Expression(f) if f.contains("LEFT(")));
    assert!(matches!(&back.conditional[5].rules[0].kind, CfKind::Expression(f) if f.contains("RIGHT(")));
    assert!(matches!(&back.conditional[6].rules[0].kind, CfKind::Expression(f) if f.contains("ISERROR(")));
    assert!(matches!(&back.conditional[7].rules[0].kind, CfKind::Expression(f) if f.contains("NOT(ISERROR(")));
}

// =========================================================================
// T08 (R06, ODF-S5): Page setup, headers/footers, print area/titles, breaks
// =========================================================================
#[test]
fn t08_page_setup_headers_footers_print_titles_and_breaks() {
    let mut pres = blank_book();
    let sheet_name = pres.workbook.as_ref().unwrap().sheets[0].name.clone();
    {
        let sheet = sheet_mut(&mut pres, 0);
        for r in 0..8u32 {
            for c in 0..6u32 {
                push_cell(sheet, r, c, CellValue::Number((r * 10 + c) as f64), &format!("{}", r * 10 + c), 0);
            }
        }
        sheet.print.paper = SheetPrint::A4;
        sheet.print.landscape = true;
        sheet.print.margins = [720_000, 720_000, 900_000, 900_000];
        sheet.print.fit_to = Some((1, 0));
        sheet.print.grid_lines = true;
        sheet.print.headings = true;
        sheet.print.centered = (true, true);
        sheet.print.over_then_down = true;
        sheet.print.first_page_number = Some(3);
        sheet.print.use_first_page_number = true;
        sheet.print.header_footer.odd_header = Some("&LLeftHdr&C&A&RPage &P/&N".into());
        sheet.print.header_footer.odd_footer = Some("&CFootNote".into());
        sheet.print.column_breaks = vec![3];
        sheet.print.row_breaks = vec![5];
        sheet.print_area = Some(CellRange { first_row: 0, last_row: 7, first_column: 0, last_column: 5 });
    }
    Arc::make_mut(pres.workbook.as_mut().unwrap()).names.push(DefinedName {
        name: "_xlnm.Print_Titles".into(),
        sheet: Some(0),
        formula: format!("{sheet_name}!$1:$2"),
        hidden: false,
    });

    let written = ibis_odf::write_ods(&pres).unwrap();
    let styles_xml = zip_part(&written, "styles.xml");
    let content_xml = zip_part(&written, "content.xml");
    assert!(styles_xml.contains("style:print-orientation=\"landscape\""), "{styles_xml}");
    assert!(styles_xml.contains("style:scale-to-X=\"1\""), "{styles_xml}");
    assert!(content_xml.contains("fo:break-before=\"page\""), "manual row/column break must be written: {content_xml}");
    assert!(content_xml.contains("table:print-ranges=\""), "{content_xml}");
    assert!(content_xml.contains("table:name=\"Print_Titles\""), "{content_xml}");

    let again = read(&written).unwrap();
    let back = sheet_of_slide(&again.slides[0]).unwrap();
    assert!(back.print.landscape);
    assert!((back.print.paper.0 - SheetPrint::A4.0).abs() < 30_000 && (back.print.paper.1 - SheetPrint::A4.1).abs() < 30_000, "{:?}", back.print.paper);
    assert_eq!(back.print.fit_to, Some((1, 0)));
    assert!(back.print.grid_lines && back.print.headings);
    assert_eq!(back.print.centered, (true, true));
    assert!(back.print.over_then_down);
    assert_eq!(back.print.first_page_number, Some(3));
    assert_eq!(back.print.column_breaks, vec![3]);
    assert_eq!(back.print_area, Some(CellRange { first_row: 0, last_row: 7, first_column: 0, last_column: 5 }));
    let hdr = back.print.header_footer.odd_header.as_deref().unwrap_or("");
    assert!(hdr.contains("LeftHdr") && hdr.contains("&A") && hdr.contains("&P") && hdr.contains("&N"), "header={hdr:?}");
    let ftr = back.print.header_footer.odd_footer.as_deref().unwrap_or("");
    assert!(ftr.contains("FootNote"), "footer={ftr:?}");
    let titles = again.workbook.as_ref().unwrap().names.iter().find(|n| n.name.eq_ignore_ascii_case("_xlnm.Print_Titles"));
    assert!(titles.is_some_and(|n| n.formula.contains("$1:$2")), "Print_Titles={titles:?}");
}

// =========================================================================
// T09 (R07, ODF-S5): Freeze panes write/read + Calc settings.xml read
// =========================================================================
#[test]
fn t09_freeze_panes_roundtrip_and_calc_settings() {
    let mut pres = blank_book();
    {
        let sheet = sheet_mut(&mut pres, 0);
        push_cell(sheet, 0, 0, CellValue::Text("Header".into()), "Header", 0);
        sheet.frozen = Some((1, 2)); // 1 column, 2 rows frozen
    }
    let written = ibis_odf::write_ods(&pres).unwrap();
    let settings = zip_part(&written, "settings.xml");
    let manifest = zip_part(&written, "META-INF/manifest.xml");
    assert!(settings.contains("HorizontalSplitMode") && settings.contains("VerticalSplitMode"), "{settings}");
    assert!(manifest.contains("manifest:full-path=\"settings.xml\""), "{manifest}");
    let again = read(&written).unwrap();
    assert_eq!(sheet_of_slide(&again.slides[0]).unwrap().frozen, Some((1, 2)));

    // Direct Calc-style settings.xml read.
    let calc_ods = build_ods(
        "",
        r#"<table:table table:name="CalcView"><table:table-row><table:table-cell office:value-type="string"><text:p>A</text:p></table:table-cell></table:table-row></table:table>"#,
        None,
        Some(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-settings xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" office:version="1.3">
  <office:settings>
    <config:config-item-set config:name="ooo:view-settings">
      <config:config-item-map-indexed config:name="Views">
        <config:config-item-map-entry>
          <config:config-item-map-named config:name="Tables">
            <config:config-item-map-entry config:name="CalcView">
              <config:config-item config:name="HorizontalSplitMode" config:type="short">2</config:config-item>
              <config:config-item config:name="VerticalSplitMode" config:type="short">2</config:config-item>
              <config:config-item config:name="HorizontalSplitPosition" config:type="int">1</config:config-item>
              <config:config-item config:name="VerticalSplitPosition" config:type="int">2</config:config-item>
            </config:config-item-map-entry>
          </config:config-item-map-named>
        </config:config-item-map-entry>
      </config:config-item-map-indexed>
    </config:config-item-set>
  </office:settings>
</office:document-settings>"#,
        ),
        &[],
    );
    let calc_pres = read(&calc_ods).unwrap();
    assert_eq!(sheet_of_slide(&calc_pres.slides[0]).unwrap().frozen, Some((1, 2)));
}

// =========================================================================
// T10 (R08, ODF-S5): Currency, scientific, 3-section, elapsed, col style,
//                    rich text, vertical stacked (rotation=255), version 1.3
// =========================================================================
#[test]
fn t10_formats_col_style_rich_text_vertical_and_version_13() {
    let mut pres = blank_book();
    {
        let sheet = sheet_mut(&mut pres, 0);
        let mut mk = |f: fn(&mut CellStyle)| -> u32 {
            let mut s = CellStyle::default();
            f(&mut s);
            let idx = sheet.styles.len() as u32;
            sheet.styles.push(s);
            idx
        };
        let s_curr = mk(|s| s.number_format = "$#,##0.00".into());
        let s_sci = mk(|s| s.number_format = "0.00E+00".into());
        let s_sec = mk(|s| s.number_format = "#,##0;(#,##0);\"-\"".into());
        let s_elap = mk(|s| s.number_format = "[h]:mm:ss".into());
        let s_vert = mk(|s| s.rotation = 255);
        let s_col_fill = mk(|s| s.fill = Some(Rgb(0xDDEBF7)));

        push_cell(sheet, 0, 0, CellValue::Number(1234.5), "$1,234.50", s_curr);
        push_cell(sheet, 1, 0, CellValue::Number(123_456.0), "1.23E+05", s_sci);
        push_cell(sheet, 2, 0, CellValue::Number(-4200.0), "(4,200)", s_sec);
        push_cell(sheet, 2, 1, CellValue::Number(0.0), "-", s_sec);
        push_cell(sheet, 3, 0, CellValue::Number(1.510_763_888_888_889), "36:15:30", s_elap);
        push_cell(sheet, 4, 0, CellValue::Text("ABCD".into()), "ABCD", s_vert);
        // Rich text cell with bold + red run.
        sheet.cells.push(SheetCell {
            row: 5,
            column: 0,
            value: CellValue::Text("HelloWorld".into()),
            text: "HelloWorld".into(),
            kind: CellKind::Text,
            formula: None,
            style: 0,
            phonetic: None,
            runs: Some(Arc::new(vec![
                CellRun { text: "Hello".into(), ..Default::default() },
                CellRun { text: "World".into(), bold: Some(true), color: Some(Rgb(0xFF0000)), ..Default::default() },
            ])),
        });
        // Column 2 default fill style.
        if sheet.columns.len() < 3 {
            sheet.columns.resize(3, sheet.default_column);
        }
        sheet.column_styles.0.push((2, 2, s_col_fill));
    }

    let written = ibis_odf::write_ods(&pres).unwrap();
    let content = zip_part(&written, "content.xml");
    let styles = zip_part(&written, "styles.xml");
    let manifest = zip_part(&written, "META-INF/manifest.xml");
    assert!(content.contains("office:version=\"1.3\"") && styles.contains("office:version=\"1.3\"") && manifest.contains("manifest:version=\"1.3\""));
    assert!(content.contains("<number:currency-style") && content.contains("office:value-type=\"currency\""), "{content}");
    assert!(content.contains("<number:scientific-number"), "{content}");
    assert!(content.contains("number:truncate-on-overflow=\"false\""), "{content}");
    assert!(content.contains("table:default-cell-style-name=\""), "{content}");
    assert!(content.contains("<text:span text:style-name=\""), "{content}");
    assert!(content.contains("style:direction=\"ttb\""), "{content}");

    let again = read(&written).unwrap();
    let back = sheet_of_slide(&again.slides[0]).unwrap();
    assert_eq!(back.cell(0, 0).unwrap().text, "$1,234.50");
    assert_eq!(back.cell(1, 0).unwrap().text, "1.23E+05");
    assert_eq!(back.cell(2, 0).unwrap().text, "(4,200)");
    assert_eq!(back.cell(2, 1).unwrap().text, "-");
    assert_eq!(back.cell(3, 0).unwrap().text, "36:15:30");
    assert_eq!(back.styles[back.cell(4, 0).unwrap().style as usize].rotation, 255);
    let runs = back.cell(5, 0).unwrap().runs.as_ref().expect("rich text runs preserved");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].text, "World");
    assert_eq!(runs[1].bold, Some(true));
    assert_eq!(runs[1].color, Some(Rgb(0xFF0000)));
    assert!(back.column_styles.0.iter().any(|&(c0, c1, si)| c0 <= 2 && 2 <= c1 && back.styles[si as usize].fill == Some(Rgb(0xDDEBF7))), "{:?}", back.column_styles.0);
}

// =========================================================================
// T11 (R09, ODF-S6): Combo chart (secondary-y, data labels, axis fmt, linked),
//                    multi-series scatter per-series X, and Excel-compat shapes
// =========================================================================
#[test]
fn t11_combo_chart_multiseries_scatter_and_shapes_roundtrip() {
    let combo_chart = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink">
  <office:automatic-styles>
    <number:percentage-style style:name="N_PCT"><number:number number:decimal-places="0" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
    <style:style style:name="chY2" style:family="chart" style:data-style-name="N_PCT"><style:chart-properties chart:link-data-style-to-source="false"/></style:style>
    <style:style style:name="chS0" style:family="chart"><style:chart-properties chart:data-label-number="value"/></style:style>
  </office:automatic-styles>
  <office:body><office:chart>
    <chart:chart chart:class="chart:bar" svg:width="10cm" svg:height="6cm" xlink:href=".." xlink:type="simple">
      <chart:plot-area>
        <chart:axis chart:dimension="x" chart:name="primary-x"><chart:categories table:cell-range-address="Data.A2:Data.A4"/></chart:axis>
        <chart:axis chart:dimension="y" chart:name="primary-y"/>
        <chart:axis chart:dimension="y" chart:name="secondary-y" chart:style-name="chY2"/>
        <chart:series chart:class="chart:bar" chart:attached-axis="primary-y" chart:values-cell-range-address="Data.B2:Data.B4" chart:label-cell-address="Data.B1" chart:style-name="chS0">
          <chart:data-label chart:style-name="chS0"/>
        </chart:series>
        <chart:series chart:class="chart:line" chart:attached-axis="secondary-y" chart:values-cell-range-address="Data.C2:Data.C4" chart:label-cell-address="Data.C1"/>
      </chart:plot-area>
    </chart:chart>
  </office:chart></office:body>
</office:document-content>"#;

    let scatter_chart = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">
  <office:body><office:chart>
    <chart:chart chart:class="chart:scatter" svg:width="10cm" svg:height="6cm">
      <chart:plot-area>
        <chart:axis chart:dimension="x" chart:name="primary-x"/>
        <chart:axis chart:dimension="y" chart:name="primary-y"/>
        <chart:series chart:class="chart:scatter" chart:values-cell-range-address="local-table.B2:.B4" chart:label-cell-address="local-table.B1">
          <chart:domain table:cell-range-address="local-table.A2:.A4"/>
        </chart:series>
        <chart:series chart:class="chart:scatter" chart:values-cell-range-address="local-table.D2:.D4" chart:label-cell-address="local-table.D1">
          <chart:domain table:cell-range-address="local-table.C2:.C4"/>
        </chart:series>
      </chart:plot-area>
      <table:table table:name="local-table">
        <table:table-row>
          <table:table-cell/><table:table-cell office:value-type="string"><text:p>S1</text:p></table:table-cell>
          <table:table-cell/><table:table-cell office:value-type="string"><text:p>S2</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="float" office:value="1"/><table:table-cell office:value-type="float" office:value="10"/>
          <table:table-cell office:value-type="float" office:value="100"/><table:table-cell office:value-type="float" office:value="5"/>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="float" office:value="2"/><table:table-cell office:value-type="float" office:value="20"/>
          <table:table-cell office:value-type="float" office:value="200"/><table:table-cell office:value-type="float" office:value="15"/>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="float" office:value="3"/><table:table-cell office:value-type="float" office:value="30"/>
          <table:table-cell office:value-type="float" office:value="300"/><table:table-cell office:value-type="float" office:value="25"/>
        </table:table-row>
      </table:table>
    </chart:chart>
  </office:chart></office:body>
</office:document-content>"#;

    let ods = build_ods(
        "",
        r#"
        <table:table table:name="Data">
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Month</text:p></table:table-cell>
            <table:table-cell office:value-type="string"><text:p>Units</text:p></table:table-cell>
            <table:table-cell office:value-type="string"><text:p>Rate</text:p></table:table-cell>
            <table:table-cell>
              <draw:frame svg:x="0cm" svg:y="0cm" svg:width="10cm" svg:height="6cm"><draw:object xlink:href="Object 1/"/></draw:frame>
              <draw:frame svg:x="0cm" svg:y="7cm" svg:width="10cm" svg:height="6cm"><draw:object xlink:href="Object 2/"/></draw:frame>
            </table:table-cell>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Jan</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="120"/>
            <table:table-cell office:value-type="float" office:value="0.15"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Feb</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="180"/>
            <table:table-cell office:value-type="float" office:value="0.22"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Mar</text:p></table:table-cell>
            <table:table-cell office:value-type="float" office:value="150"/>
            <table:table-cell office:value-type="float" office:value="0.18"/>
          </table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[("Object 1/content.xml", combo_chart), ("Object 2/content.xml", scatter_chart)],
    );

    let mut first = read(&ods).unwrap();
    // The second chart is 7 cm under the top of its cell, which is in a row far below (the rows are the 15 pt of a sheet with no heights).
    let tops = |p: &Presentation| -> Vec<i64> { p.slides[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Chart(_))).map(|s| s.frame.y).collect() };
    let at = tops(&first);
    assert!(at[0] == 0 && (at[1] - 7 * 360_000).abs() <= 12_700, "{at:?}");
    // Add an AutoShape, TextBox and Line to verify Excel-compatible shape output as well.
    let next_id = first.slides[0].shapes.len() as u64 + 100;
    first.slides[0].shapes.push(Shape::new(
        ShapeId(next_id),
        EmuRect::new(100_000, 100_000, 1_500_000, 700_000),
        ShapeKind::Auto(AutoShape::new(Geometry::Ellipse, Fill::Solid(Color::opaque(Rgb(0x4472C4))), Some(Stroke::solid(Color::opaque(Rgb(0x2F528F)), 12_700)))),
    ));
    first.slides[0].shapes.push(Shape::new(
        ShapeId(next_id + 1),
        EmuRect::new(100_000, 900_000, 1_500_000, 500_000),
        ShapeKind::TextBox(TextBody::plain("ChartNote", Default::default())),
    ));
    first.slides[0].shapes.push(Shape::new(
        ShapeId(next_id + 2),
        EmuRect::new(100_000, 1_500_000, 1_200_000, 300_000),
        ShapeKind::Line(Stroke::solid(Color::opaque(Rgb(0xC00000)), 19_050)),
    ));

    let written = ibis_odf::write_ods(&first).unwrap();
    let content = zip_part(&written, "content.xml");
    let obj1 = zip_part(&written, "Object 1/content.xml");
    let obj2 = zip_part(&written, "Object 2/content.xml");

    // Excel 365 shows no chart of an object that has no `styles.xml` (T13).
    let manifest = zip_part(&written, "META-INF/manifest.xml");
    for dir in ["Object 1", "Object 2"] {
        let styles = zip_part(&written, &format!("{dir}/styles.xml"));
        assert_eq!(roxmltree::Document::parse(&styles).unwrap().root_element().tag_name().name(), "document-styles");
        assert!(manifest.contains(&format!("manifest:full-path=\"{dir}/styles.xml\"")), "{manifest}");
    }
    // Combo chart Excel compatibility checks: inferred sheet range links, secondary-y, data labels, axis numFmt, no `$` on end-cell-address.
    assert!(content.contains("draw:notify-on-update-of-ranges=\"Data."), "combo chart must infer sheet cell links: {content}");
    assert!(!content.contains("table:end-cell-address=\"$"), "end-cell-address must not start with `$`: {content}");
    assert!(obj1.contains("xlink:href=\"..\""), "{obj1}");
    assert!(obj1.contains("chart:name=\"secondary-y\"") && obj1.contains("chart:attached-axis=\"secondary-y\""), "{obj1}");
    assert!(obj1.contains("chart:data-label-number=\"value\""), "{obj1}");
    assert!(obj1.contains("chart:link-data-style-to-source=\"false\"") && obj1.contains("<number:percentage-style"), "{obj1}");
    // Shape Excel compatibility checks: viewBox + enhanced-path + end-cell-address.
    assert!(content.contains("svg:viewBox=\"0 0 21600 21600\"") && content.contains("draw:enhanced-path=\""), "{content}");
    // Multi-series scatter writes separate X columns in local-table.
    assert!(obj2.contains("local-table.A2:.A4") && obj2.contains("local-table.C2:.C4"), "{obj2}");

    let again = read(&written).unwrap();
    // Written and read again the charts are in the same cells (the rows above, which nobody gave a height, are measured anew, so the distance from the top may be a little other).
    let corners = |p: &Presentation| -> Vec<(u32, i64)> {
        let slide = &p.slides[0];
        slide.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Chart(_))).map(|s| slide.shape_anchors[&s.id].from_point().unwrap()).map(|a| (a.row, a.row_off)).collect()
    };
    let (was, now) = (corners(&first), corners(&again));
    assert!(was[1].0 > 10 && was.iter().zip(&now).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() <= 12_700), "{was:?} {now:?}");
    let charts: Vec<&ibis_doc_model::Chart> = again.slides[0]
        .shapes
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::Chart(c) => Some(&**c),
            _ => None,
        })
        .collect();
    assert_eq!(charts.len(), 2);
    // Combo chart roundtrip assertions.
    let c0 = charts[0];
    assert_eq!(c0.groups.len(), 2, "bar + line combo groups");
    assert_eq!(c0.groups[0].series[0].labels.as_ref().map(|l| l.show_value), Some(true));
    let val_axes: Vec<&ibis_doc_model::Axis> = c0.axes.iter().filter(|a| a.kind == ibis_doc_model::AxisKind::Value).collect();
    assert_eq!(val_axes.len(), 2, "primary-y and secondary-y axes must roundtrip");
    assert!(val_axes.iter().any(|a| !a.source_linked && a.format == "0%"), "secondary-y axis format 0% must roundtrip: {val_axes:?}");
    // Multi-series scatter roundtrip assertions: distinct X values per series.
    let c1 = charts[1];
    let x0: Vec<f64> = c1.groups[0].series[0].x_values.iter().flatten().map(|n| n.0).collect();
    let x1: Vec<f64> = c1.groups[0].series[1].x_values.iter().flatten().map(|n| n.0).collect();
    assert_eq!(x0, vec![1.0, 2.0, 3.0]);
    assert_eq!(x1, vec![100.0, 200.0, 300.0]);
    // Shapes roundtrip assertions.
    assert!(again.slides[0].shapes.iter().any(|s| matches!(&s.kind, ShapeKind::Auto(a) if a.geometry == Geometry::Ellipse)));
    assert!(again.slides[0].shapes.iter().any(|s| matches!(
        &s.kind,
        ShapeKind::TextBox(t) | ShapeKind::Auto(AutoShape { text_box: true, text: Some(t), .. }) if t.text() == "ChartNote"
    )));
    assert!(again.slides[0].shapes.iter().any(|s| matches!(&s.kind, ShapeKind::Line(_))));
}

// =========================================================================
// T11c (R09): what Excel 365 asks of a chart object before it draws it (each measured with the same file with and without it; GitHub issue #249)
// =========================================================================
#[test]
fn t11c_every_kind_of_chart_has_what_excel_draws_it_by() {
    let book = read(include_bytes!("fixtures/ods_charts_lo.ods")).unwrap();
    let written = ibis_odf::write_ods(&book).unwrap();
    let (mut pies, mut lines) = (0, 0);
    for k in 1..=4 {
        zip_part(&written, &format!("Object {k}/styles.xml"));
        let content = zip_part(&written, &format!("Object {k}/content.xml"));
        let doc = roxmltree::Document::parse(&content).unwrap();
        let get = |n: roxmltree::Node, name: &str| n.attributes().find(|a| a.name() == name).map(|a| a.value().to_string());
        let axes = |dimension: &str| doc.descendants().filter(|n| n.tag_name().name() == "axis" && get(*n, "dimension").as_deref() == Some(dimension)).count();
        assert_eq!((axes("x"), axes("y")), (1, 1), "Object {k}: {content}");
        for series in doc.descendants().filter(|n| n.tag_name().name() == "series") {
            let class = get(series, "class").unwrap();
            pies += usize::from(class == "chart:circle");
            if class == "chart:line" || class == "chart:scatter" {
                lines += 1;
                let name = get(series, "style-name").unwrap();
                let style = doc.descendants().find(|n| n.tag_name().name() == "style" && get(*n, "name").as_deref() == Some(&name)).unwrap();
                assert!(style.descendants().any(|n| get(n, "symbol-type").is_some()), "Object {k}: {content}");
            }
        }
    }
    assert!(pies > 0 && lines > 1, "{pies} {lines}");
    // Read again, the series have the names, the markers and the widths of their lines.
    let looks = |p: &Presentation| -> Vec<(String, Option<ibis_doc_model::MarkerSymbol>, Option<i64>)> {
        let charts = p.slides[0].shapes.iter().filter_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(c) } else { None });
        let lines = charts.flat_map(|c| &c.groups).filter(|g| matches!(g.kind, ibis_doc_model::ChartType::Line | ibis_doc_model::ChartType::Scatter { .. }));
        lines.flat_map(|g| &g.series).map(|s| (s.name.clone(), s.marker.as_ref().map(|m| m.symbol), s.stroke.as_ref().map(|l| l.width / 1_000))).collect()
    };
    let mut book = book;
    // One chart's series with no markers and a name of its own.
    let chart = book.slides[0].shapes.iter_mut().find_map(|s| if let ShapeKind::Chart(c) = &mut s.kind { matches!(c.groups[0].kind, ibis_doc_model::ChartType::Scatter { .. }).then_some(c) } else { None }).unwrap();
    let series = &mut chart.groups[0].series[0];
    (series.name, series.marker) = ("Named by hand".into(), None);
    let again = read(&ibis_odf::write_ods(&book).unwrap()).unwrap();
    let none = |v: Vec<(String, Option<ibis_doc_model::MarkerSymbol>, Option<i64>)>| -> Vec<_> { v.into_iter().map(|(n, m, w)| (n, m.filter(|m| *m != ibis_doc_model::MarkerSymbol::None), w)).collect::<Vec<_>>() };
    assert_eq!(none(looks(&book)), none(looks(&again)));
}

// =========================================================================
// T11b (R09): a frame placed past its own cell (GitHub issue #249) is in the cell its corner is in, over rows and columns of their own sizes and hidden ones
// =========================================================================
#[test]
fn t11b_a_frame_past_its_cell_is_anchored_where_it_is() {
    let ods = build_ods(
        r#"<style:style style:name="r1" style:family="table-row"><style:table-row-properties style:row-height="1cm" style:use-optimal-row-height="false"/></style:style>
           <style:style style:name="r2" style:family="table-row"><style:table-row-properties style:row-height="2cm" style:use-optimal-row-height="false"/></style:style>
           <style:style style:name="c3" style:family="table-column"><style:table-column-properties style:column-width="3cm"/></style:style>"#,
        r#"
        <table:table table:name="S">
          <table:table-column table:style-name="c3" table:number-columns-repeated="8"/>
          <table:table-row table:style-name="r1">
            <table:table-cell>
              <draw:rect draw:name="within" svg:x="1cm" svg:y="0.5cm" svg:width="2cm" svg:height="1cm"/>
              <draw:rect draw:name="past" svg:x="7cm" svg:y="4.5cm" svg:width="2cm" svg:height="1cm"/>
            </table:table-cell>
          </table:table-row>
          <table:table-row table:style-name="r1" table:visibility="collapse"><table:table-cell/></table:table-row>
          <table:table-row table:style-name="r2" table:number-rows-repeated="3"><table:table-cell office:value-type="float" office:value="1"/></table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let book = read(&ods).unwrap();
    let anchor = |name: &str| {
        let slide = &book.slides[0];
        let id = slide.shape_names.iter().find(|(_, n)| n.as_str() == name).map(|(id, _)| *id).unwrap();
        slide.shape_anchors[&id].from_point().unwrap()
    };
    let close = |a: i64, cm: f64| (a - (cm * 360_000.0) as i64).abs() <= 12_700;
    let p = anchor("within");
    assert!(p.row == 0 && p.col == 0 && close(p.row_off, 0.5) && close(p.col_off, 1.0), "{p:?}");
    // 1 cm, nothing (hidden), then 2 cm each: 4.5 cm is 1.5 cm into the fourth row. 3 cm each: 7 cm is 1 cm into the third column.
    let p = anchor("past");
    assert!(p.row == 3 && p.col == 2 && close(p.row_off, 1.5) && close(p.col_off, 1.0), "{p:?}");
}

// =========================================================================
// T12 (R04, R08): Empty sheet, sheet `'A''B:C'`, `#DIV/0!`, and ods_unkept
// =========================================================================
#[test]
fn t12_boundaries_and_ods_unkept() {
    let ods = build_ods(
        "",
        r#"
        <table:table table:name="EmptySheet"/>
        <table:table table:name="A'B:C">
          <table:table-row>
            <table:table-cell office:value-type="float" office:value="42"/>
            <table:table-cell table:formula="of:=1/0" office:value-type="error"><text:p>#DIV/0!</text:p></table:table-cell>
          </table:table-row>
        </table:table>
        <table:table table:name="Ref">
          <table:table-row>
            <table:table-cell table:formula="of:=[$'A''B:C'.A1]+8"/>
          </table:table-row>
        </table:table>
        "#,
        None,
        None,
        &[],
    );
    let pres = read(&ods).unwrap();
    assert_eq!(pres.slides.len(), 3);
    assert_eq!(sheet_of_slide(&pres.slides[1]).unwrap().cell(0, 1).unwrap().value, CellValue::Error(CellError::Div0));
    assert_eq!(recalc_all(&pres).get(&(2, 0, 0)), Some(&CellValue::Number(50.0)));
    assert!(ibis_odf::ods_unkept(&pres).is_empty());
    assert_eq!(sheet_of_slide(&pres.slides[2]).unwrap().cell(0, 0).unwrap().formula.as_deref(), Some("'A''B:C'!A1+8"));

    // Roundtrip empty sheet + quoted colon/quote sheet name + error cell without panic or malformed XML.
    let written = ibis_odf::write_ods(&pres).unwrap();
    let content = zip_part(&written, "content.xml");
    roxmltree::Document::parse(&content).expect("well-formed content.xml");
    let again = read(&written).unwrap();
    assert_eq!(again.slides.len(), 3);
    assert_eq!(recalc_all(&again).get(&(2, 0, 0)), Some(&CellValue::Number(50.0)));
    assert_eq!(sheet_of_slide(&again.slides[1]).unwrap().cell(0, 1).unwrap().value, CellValue::Error(CellError::Div0));

    // ods_unkept accurately reflects sparklines and pivot tables.
    let mut book = blank_book();
    assert!(ibis_odf::ods_unkept(&book).is_empty());
    {
        let s = sheet_mut(&mut book, 0);
        s.sparklines.push(SparklineGroup::default());
        s.pivots.push(PivotTable {
            name: "Pivot1".into(),
            part: None,
            cache_part: None,
            location: CellRange::default(),
            first_header_row: 0,
            first_data_row: 1,
            first_data_col: 0,
            source: PivotSource { sheet: None, range: None, name: None },
            fields: Vec::new(),
            row_fields: Vec::new(),
            col_fields: Vec::new(),
            page_fields: Vec::new(),
            data_fields: Vec::new(),
            row_items: Vec::new(),
            col_items: Vec::new(),
            row_grand_totals: true,
            col_grand_totals: true,
            compact: true,
            outline: false,
            row_header_caption: None,
            col_header_caption: None,
            grand_total_caption: None,
            data_caption: None,
            missing_caption: None,
            missing_zero: false,
            error_caption: None,
            fill_down_labels: false,
            filters: Vec::new(),
            style: None,
            data_on_rows: false,
            refreshed: false,
            refresh_on_load: false,
            buttons: Vec::new(),
            corner: None,
            merge_item: false,
            auto_fit_columns: true,
            preserve_formatting: true,
            multiple_field_filters: false,
            calculated_items: Vec::new(),
            show_drill: true,
            aliases: PivotAliases::default(),
        });
    }
    assert_eq!(ibis_odf::ods_unkept(&book), vec!["sparklines", "pivot-tables"]);
}

// =========================================================================
// T03b (R03): what is written is `true` but for the rows a person gave a height, so that Excel fits the others to their text
// =========================================================================
#[test]
fn t03b_only_the_heights_a_person_set_are_written_as_fixed() {
    const PT: i64 = 12_700;
    let book = |rule| {
        let mut pres = blank_book();
        let sheet = sheet_mut(&mut pres, 0);
        sheet.default_row = 15 * PT;
        sheet.default_row_rule = ibis_doc_model::Unsaved(rule);
        sheet.rows = vec![15 * PT, 30 * PT, 30 * PT, 0, 15 * PT, 15 * PT, 40 * PT];
        sheet.hidden_rows.insert(3, 22 * PT);
        // Rows 3 and 5 have a set height: one as high as the fitted row above it, one as high as the standard row.
        sheet.custom_rows.extend([2, 4]);
        for row in [0, 1, 2, 5] {
            push_cell(sheet, row, 0, CellValue::Text("a b c".into()), "a b c", 0);
        }
        pres
    };
    // What each row says, by the rows' styles.
    let said = |written: &[u8]| {
        let content = zip_part(written, "content.xml");
        let mut rows = Vec::new();
        for r in content.split("<table:table-row ").skip(1) {
            let attr = |name: &str| r.split('>').next().unwrap().split(&format!("{name}=\"")).nth(1).map(|v| v.split('"').next().unwrap().to_string());
            let style = attr("table:style-name").expect("a row style");
            let body = content.split(&format!("style:name=\"{style}\" style:family=\"table-row\"")).nth(1).expect("the row's style");
            let optimal = body.split("use-optimal-row-height=\"").nth(1).unwrap().starts_with("true");
            rows.extend(vec![optimal; attr("table:number-rows-repeated").map_or(1, |n| n.parse().unwrap())]);
        }
        rows
    };
    use ibis_doc_model::DefaultRowRule;
    let written = ibis_odf::write_ods(&book(DefaultRowRule::ByFont)).unwrap();
    assert_eq!(said(&written), [true, true, false, true, false, true, true]);
    let again = ibis_odf::read(&written).unwrap();
    let back = sheet_of_slide(&again.slides[0]).unwrap();
    assert!(back.custom_rows.contains(&2) && !back.custom_rows.contains(&0) && !back.custom_rows.contains(&1), "{:?}", back.custom_rows);
    assert_eq!(back.rows[3], 0, "the hidden row is hidden");
    // A sheet whose standard height is a set one (`customHeight` of `sheetFormatPr`): its rows with no height of their own are as high as that.
    let written = ibis_odf::write_ods(&book(DefaultRowRule::CustomHeight)).unwrap();
    assert_eq!(said(&written), [false, true, false, true, false, false, true]);
}

// =========================================================================
// T12c (R04, R08): merges of whole columns, of whole rows, and tens of thousands of them: the work goes with the rows and the merges, not with the covered cells
// =========================================================================
#[test]
fn t12c_merges_of_whole_columns_and_rows_and_very_many_are_written_and_read() {
    let range = |first_row, last_row, first_column, last_column| CellRange { first_row, last_row, first_column, last_column };
    let cases: Vec<(&'static str, Vec<CellRange>, usize)> = vec![
        // (What it is, the merges, the most rows the file may have.)
        ("a whole column", vec![range(0, 1_048_575, 1, 1)], 520),
        ("whole columns beside each other and cells", vec![range(0, 1_048_575, 1, 1), range(0, 1_048_575, 2, 5), range(2, 1_048_575, 16_383, 16_383)], 524),
        ("whole rows", (0..20_000).map(|r| range(r, r, 0, 16_383)).collect(), 20_004),
        ("blocks of rows", (0..5_000).map(|r| range(r * 20, r * 20 + 18, 0, 16_383)).collect(), 20_004),
        ("fifty thousand in one column", (0..50_000).map(|r| range(r * 2, r * 2 + 1, 0, 1)).collect(), 100_004),
        ("fifty thousand side by side", (0..50_000u32).map(|i| range(i / 5_000 * 3, i / 5_000 * 3 + 2, i % 5_000 * 3, i % 5_000 * 3 + 1)).collect(), 34),
    ];
    for (what, merges, most_rows) in cases {
        let (done, wait) = std::sync::mpsc::channel();
        let given = merges.clone();
        std::thread::spawn(move || {
            let mut pres = blank_book();
            let sheet = sheet_mut(&mut pres, 0);
            sheet.merges = given;
            push_cell(sheet, 0, 0, CellValue::Text("first".into()), "first", 0);
            push_cell(sheet, 3, 20, CellValue::Text("beside".into()), "beside", 0);
            let written = ibis_odf::write_ods(&pres).unwrap();
            let rows = zip_part(&written, "content.xml").matches("<table:table-row ").count();
            let again = ibis_odf::read(&written).unwrap();
            let mut back = sheet_of_slide(&again.slides[0]).unwrap().merges.clone();
            back.sort_by_key(|m| (m.first_row, m.first_column));
            let _ = done.send((rows, back));
        });
        // (Seconds are enough. Looking through the merges' cells at every row took more than four minutes for the first one.)
        let (rows, back) = wait.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or_else(|_| panic!("{what}: not done in a minute"));
        assert!(rows <= most_rows, "{what}: {rows} rows in the file");
        assert_eq!(back.len(), merges.len(), "{what}");
        let mut merges = merges;
        merges.sort_by_key(|m| (m.first_row, m.first_column));
        assert!(back == merges, "{what}: the merges come back");
    }
}

/// T12c: the cells a merge covers have the format of its first cell when the file is read, its last row and column too (the border at its end), and the cells of a
/// merge that begins where another ends have their own.
#[test]
fn t12d_the_far_end_of_a_long_merge_has_the_format_of_its_first_cell() {
    let mut pres = blank_book();
    let sheet = sheet_mut(&mut pres, 0);
    let style = |sheet: &mut ibis_doc_model::Sheet, fill| {
        let mut s = sheet.styles.first().cloned().unwrap_or_default();
        s.fill = Some(Rgb(fill));
        sheet.styles.push(s);
        sheet.styles.len() as u32 - 1
    };
    let (red, blue) = (style(sheet, 0xff0000), style(sheet, 0x0000ff));
    sheet.merges = vec![
        CellRange { first_row: 0, last_row: 9_999, first_column: 0, last_column: 2 },
        CellRange { first_row: 10_000, last_row: 10_001, first_column: 0, last_column: 1_999 },
    ];
    push_cell(sheet, 0, 0, CellValue::Text("a".into()), "a", red);
    push_cell(sheet, 10_000, 0, CellValue::Text("b".into()), "b", blue);
    let again = ibis_odf::read(&ibis_odf::write_ods(&pres).unwrap()).unwrap();
    let back = sheet_of_slide(&again.slides[0]).unwrap();
    let fill = |row, column| back.cell(row, column).and_then(|c| back.styles[c.style as usize].fill).map(|f| f.0);
    for (row, column) in [(0, 1), (1, 0), (4_000, 2), (9_998, 0), (9_999, 0), (9_999, 2)] {
        assert_eq!(fill(row, column), Some(0xff0000), "row {row} column {column}");
    }
    assert_eq!((fill(10_001, 0), fill(10_001, 1_999)), (Some(0x0000ff), Some(0x0000ff)));
}

// =========================================================================
// T12b (#249 review): number-matrix-columns/rows-spanned 上限クランプ（16,384列・1,048,576行）
// =========================================================================
#[test]
fn t12b_matrix_span_clamped_to_sheet_bounds() {
    let u32_max = u32::MAX.to_string();
    let u64_max = u64::MAX.to_string();
    let body = format!(
        r#"
        <table:table table:name="ClampTop">
          <table:table-row>
            <table:table-cell office:value-type="float" office:value="1"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="{u32_max}"
              table:number-matrix-rows-spanned="{u32_max}"/>
            <table:table-cell office:value-type="float" office:value="2"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="0"
              table:number-matrix-rows-spanned="0"/>
            <table:table-cell office:value-type="float" office:value="3"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="-5"
              table:number-matrix-rows-spanned="-3"/>
            <table:table-cell office:value-type="float" office:value="4"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="abc"
              table:number-matrix-rows-spanned="1"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell/>
            <table:table-cell office:value-type="float" office:value="5"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="{u64_max}"
              table:number-matrix-rows-spanned="{u64_max}"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell table:number-columns-repeated="2"/>
            <table:table-cell office:value-type="float" office:value="6"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="16385"
              table:number-matrix-rows-spanned="1048577"/>
          </table:table-row>
        </table:table>
        <table:table table:name="ClampEdge">
          <table:table-row table:number-rows-repeated="1048574"><table:table-cell/></table:table-row>
          <table:table-row>
            <table:table-cell table:number-columns-repeated="16381"/>
            <table:table-cell office:value-type="float" office:value="7"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="10"
              table:number-matrix-rows-spanned="10"/>
          </table:table-row>
          <table:table-row>
            <table:table-cell table:number-columns-repeated="16383"/>
            <table:table-cell office:value-type="float" office:value="8"
              table:formula="of:=SUM([.A1:.A1])"
              table:number-matrix-columns-spanned="5"
              table:number-matrix-rows-spanned="5"/>
          </table:table-row>
        </table:table>
        <table:table table:name="ClampMerge">
          <table:table-row>
            <table:table-cell table:number-columns-repeated="16382"/>
            <table:table-cell office:value-type="string"
              table:number-columns-spanned="{u32_max}"
              table:number-rows-spanned="{u32_max}"><text:p>EdgeMerge</text:p></table:table-cell>
          </table:table-row>
        </table:table>
        "#
    );

    let ods = build_ods("", &body, None, None, &[]);
    let xlsx = ibis_odf::to_ooxml(&ods).unwrap().expect("ODS -> XLSX");
    let sheet1_xml = zip_part(&xlsx, "xl/worksheets/sheet1.xml");
    let sheet2_xml = zip_part(&xlsx, "xl/worksheets/sheet2.xml");
    let sheet3_xml = zip_part(&xlsx, "xl/worksheets/sheet3.xml");

    // Sheet 1:
    // A1: u32::MAX x u32::MAX -> A1:XFD1048576
    assert!(sheet1_xml.contains(r#"<c r="A1" s="0" cm="1"><f t="array" ref="A1:XFD1048576">"#), "A1 clamp failed:\n{sheet1_xml}");
    // B1: 0 x 0 -> single-cell array ref="B1"
    assert!(sheet1_xml.contains(r#"<c r="B1" s="0" cm="1"><f t="array" ref="B1">"#), "B1 zero clamp failed:\n{sheet1_xml}");
    // C1: negative -5 x -3 -> invalid span ignored, plain formula (no panic)
    assert!(sheet1_xml.contains(r#"<c r="C1" s="0"><f>SUM(A1:A1)</f>"#), "C1 negative span handling failed:\n{sheet1_xml}");
    // D1: invalid col "abc" + valid row "1" -> col defaults to 1, single-cell array ref="D1"
    assert!(sheet1_xml.contains(r#"<c r="D1" s="0" cm="1"><f t="array" ref="D1">"#), "D1 partial invalid span failed:\n{sheet1_xml}");
    // B2: u64::MAX x u64::MAX -> B2:XFD1048576
    assert!(sheet1_xml.contains(r#"<c r="B2" s="0" cm="1"><f t="array" ref="B2:XFD1048576">"#), "B2 u64::MAX clamp failed:\n{sheet1_xml}");
    // C3: 16385 x 1048577 -> C3:XFD1048576
    assert!(sheet1_xml.contains(r#"<c r="C3" s="0" cm="1"><f t="array" ref="C3:XFD1048576">"#), "C3 over-limit clamp failed:\n{sheet1_xml}");

    // Sheet 2 (near & at bottom-right corner of worksheet):
    // XFB1048575 + 10x10 -> XFB1048575:XFD1048576
    assert!(sheet2_xml.contains(r#"<c r="XFB1048575" s="0" cm="1"><f t="array" ref="XFB1048575:XFD1048576">"#), "XFB1048575 edge clamp failed:\n{sheet2_xml}");
    // XFD1048576 + 5x5 -> single-cell XFD1048576
    assert!(sheet2_xml.contains(r#"<c r="XFD1048576" s="0" cm="1"><f t="array" ref="XFD1048576">"#), "XFD1048576 corner clamp failed:\n{sheet2_xml}");

    // Sheet 3 (huge merge span near right edge): XFC1 + u32::MAX -> XFC1:XFD1048576 (no overflow)
    assert!(sheet3_xml.contains(r#"<mergeCell ref="XFC1:XFD1048576"/>"#), "XFC1 merge clamp failed:\n{sheet3_xml}");

    // Open full model and confirm spills stay strictly within 0..16384 cols and 0..1048576 rows.
    // Not `read`: a merge of a whole column takes `write_ods` the square of its rows, which does not end.
    let pres = ibis_odf::read(&ods).expect("read clamped ODS");
    let s1 = sheet_of_slide(&pres.slides[0]).unwrap();
    let a1_spill = s1.spills.get(&(0, 0)).expect("A1 spill");
    assert_eq!(*a1_spill, CellRange { first_row: 0, first_column: 0, last_row: 1_048_575, last_column: 16_383 });
    let s2 = sheet_of_slide(&pres.slides[1]).unwrap();
    let edge_spill = s2.spills.get(&(1_048_574, 16_381)).expect("XFB1048575 spill");
    assert_eq!(*edge_spill, CellRange { first_row: 1_048_574, first_column: 16_381, last_row: 1_048_575, last_column: 16_383 });
    let corner_spill = s2.spills.get(&(1_048_575, 16_383)).expect("XFD1048576 spill");
    assert_eq!(*corner_spill, CellRange { first_row: 1_048_575, first_column: 16_383, last_row: 1_048_575, last_column: 16_383 });
}
