// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Hostile ODT format-change inputs (#249 ODF-T5):
//! 1. Large table (20,000 cells) with `<ibis:before-table>` finishes in linear time (single-pass forward builder).
//! 2. Many tables referencing the same `ibis:table-format-change` id consume the id on the first table only.
//! 3. Many paragraphs referencing the same `ibis:para-format-change` id (and duplicate `<ibis:before-page>`) consume each id once.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use ibis_ooxml::zip::{EntryMeta, STORED, Writer, crc32};

const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";

fn build_odt(auto_styles: &str, body: &str) -> Vec<u8> {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content office:version="1.3"
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:dc="http://purl.org/dc/elements/1.1/"
  xmlns:ibis="https://ibis.ne.jp/ns/ibisOffice">
  <office:automatic-styles>{auto_styles}</office:automatic-styles>
  <office:body><office:text>{body}</office:text></office:body>
</office:document-content>"#
    );
    let bytes = content.as_bytes();
    let mut zip = Writer::new();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(MIME), MIME.len(), MIME).unwrap();
    // Use STORED so large repetitive test XML exercises the ODT importer rather than hitting the zip-bomb ratio guard.
    zip.add_raw("content.xml", EntryMeta::new(), STORED, crc32(bytes), bytes.len(), bytes).unwrap();
    zip.finish().unwrap()
}

fn document_xml(docx: &[u8]) -> String {
    let archive = ibis_formats::zip::Archive::new(docx).expect("docx archive");
    String::from_utf8(archive.read_bounded("word/document.xml", 64 * 1024 * 1024).unwrap().expect("word/document.xml")).unwrap()
}

fn make_table_xml(name: &str, rows: usize, cols: usize, row_style: &str, cell_style: &str, extra_attr: &str) -> String {
    let mut row_xml = String::with_capacity(cols * 56 + 64);
    let _ = write!(row_xml, r#"<table:table-row table:style-name="{row_style}">"#);
    for _ in 0..cols {
        let _ = write!(row_xml, r#"<table:table-cell table:style-name="{cell_style}"><text:p/></table:table-cell>"#);
    }
    row_xml.push_str("</table:table-row>");

    let mut out = String::with_capacity(row_xml.len() * rows + 256);
    let _ = write!(out, r#"<table:table table:name="{name}" table:style-name="T1"{extra_attr}><table:table-column table:style-name="Col1" table:number-columns-repeated="{cols}"/>"#);
    for _ in 0..rows {
        out.push_str(&row_xml);
    }
    out.push_str("</table:table>");
    out
}

#[test]
fn large_table_format_change_finishes_in_linear_time() {
    // 1,000 rows × 20 cols = 20,000 cells, every row and every cell differing from before-table (> 21,000 injected XML nodes).
    let auto_styles = r##"
      <style:style style:name="T1" style:family="table"><style:table-properties style:width="20cm" table:align="left"/></style:style>
      <style:style style:name="Col1" style:family="table-column"><style:table-column-properties style:column-width="1cm"/></style:style>
      <style:style style:name="RNow" style:family="table-row"><style:table-row-properties style:row-height="0.6cm"/></style:style>
      <style:style style:name="RBefore" style:family="table-row"><style:table-row-properties style:row-height="0.8cm" fo:keep-together="always"/></style:style>
      <style:style style:name="CNow" style:family="table-cell"><style:table-cell-properties fo:background-color="#ffffff"/></style:style>
      <style:style style:name="CBefore" style:family="table-cell"><style:table-cell-properties fo:background-color="#ddeeff"/></style:style>
    "##;
    let before_tbl = make_table_xml("Before20k", 1_000, 20, "RBefore", "CBefore", "");
    let now_tbl = make_table_xml("Now20k", 1_000, 20, "RNow", "CNow", r#" ibis:table-format-change="ct20k""#);
    let body = format!(
        r#"<text:tracked-changes><text:changed-region text:id="ct20k"><text:format-change><office:change-info><dc:creator>Perf</dc:creator><dc:date>2026-12-16T00:00:00Z</dc:date></office:change-info><ibis:before-table>{before_tbl}</ibis:before-table></text:format-change></text:changed-region></text:tracked-changes>{now_tbl}"#
    );
    let odt = build_odt(auto_styles, &body);

    let t0 = Instant::now();
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("20,000-cell table format-change must import");
    let elapsed = t0.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "20,000-cell table format-change took {elapsed:?} (expected linear time < 5s)"
    );

    let xml = document_xml(&docx);
    assert_eq!(xml.matches("<w:tblPrChange ").count(), 1);
    assert_eq!(xml.matches("<w:trPrChange ").count(), 1_000);
    assert_eq!(xml.matches("<w:tcPrChange ").count(), 20_000);
}

#[test]
fn repeated_table_format_change_id_is_applied_only_once() {
    // One 1,000-cell before-table referenced by 1,000 tables sharing the same id.
    let auto_styles = r##"
      <style:style style:name="T1" style:family="table"><style:table-properties style:width="10cm" table:align="left"/></style:style>
      <style:style style:name="Col1" style:family="table-column"><style:table-column-properties style:column-width="1cm"/></style:style>
      <style:style style:name="RNow" style:family="table-row"><style:table-row-properties style:row-height="0.5cm"/></style:style>
      <style:style style:name="RBefore" style:family="table-row"><style:table-row-properties style:row-height="0.8cm"/></style:style>
      <style:style style:name="CNow" style:family="table-cell"><style:table-cell-properties fo:background-color="#ffffff"/></style:style>
      <style:style style:name="CBefore" style:family="table-cell"><style:table-cell-properties fo:background-color="#ffeecc"/></style:style>
    "##;
    let before_tbl = make_table_xml("BeforeHeavy", 100, 10, "RBefore", "CBefore", "");
    let mut body = format!(
        r#"<text:tracked-changes><text:changed-region text:id="shared_tbl"><text:format-change><office:change-info><dc:creator>Hostile</dc:creator></office:change-info><ibis:before-table>{before_tbl}</ibis:before-table></text:format-change></text:changed-region></text:tracked-changes>"#
    );
    for i in 0..1_000 {
        let _ = write!(
            body,
            r#"<table:table table:name="T{i}" table:style-name="T1" ibis:table-format-change="shared_tbl"><table:table-column table:style-name="Col1"/><table:table-row table:style-name="RNow"><table:table-cell table:style-name="CNow"><text:p>x</text:p></table:table-cell></table:table-row></table:table>"#
        );
    }
    let odt = build_odt(auto_styles, &body);

    let t0 = Instant::now();
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("repeated table-format-change id must import");
    let elapsed = t0.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "1,000 tables sharing one table-format-change id took {elapsed:?} (expected < 5s)"
    );

    let xml = document_xml(&docx);
    assert_eq!(xml.matches("<w:tblPrChange ").count(), 1, "a table-format-change id must be consumed on its first table only");
}

#[test]
fn repeated_para_format_change_id_and_before_page_are_applied_once() {
    // One large before-para (with 100 tab stops) referenced by 5,000 paragraphs, plus 1,000 duplicate before-page regions.
    let mut tabs = String::new();
    for i in 1..=100 {
        let _ = write!(tabs, r#"<style:tab-stop style:position="{}mm" style:type="left"/>"#, i * 2);
    }
    let mut regions = format!(
        r#"<text:changed-region text:id="shared_p"><text:format-change><office:change-info><dc:creator>Hostile</dc:creator></office:change-info><ibis:before-para ibis:style="Heading1"><style:paragraph-properties fo:text-align="center" fo:margin-left="1cm"><style:tab-stops>{tabs}</style:tab-stops></style:paragraph-properties></ibis:before-para></text:format-change></text:changed-region>"#
    );
    for i in 0..1_000 {
        let _ = write!(
            regions,
            r#"<text:changed-region text:id="pg{i}"><text:format-change><office:change-info><dc:creator>P</dc:creator></office:change-info><ibis:before-page ibis:section="0" ibis:section-last="true"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/></ibis:before-page></text:format-change></text:changed-region>"#
        );
    }
    let mut body = format!("<text:tracked-changes>{regions}</text:tracked-changes>");
    for _ in 0..5_000 {
        body.push_str(r#"<text:p ibis:para-format-change="shared_p">p</text:p>"#);
    }
    let odt = build_odt("", &body);

    let t0 = Instant::now();
    let docx = ibis_odf::import_odt_to_docx_bytes(&odt).expect("repeated para-format-change and before-page must import");
    let elapsed = t0.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "5,000 paragraphs sharing one para-format-change id + 1,000 duplicate before-page took {elapsed:?} (expected < 5s)"
    );

    let xml = document_xml(&docx);
    assert_eq!(xml.matches("<w:pPrChange ").count(), 1, "a para-format-change id must be consumed on its first paragraph only");
    assert_eq!(xml.matches("<w:sectPrChange ").count(), 1, "before-page must be applied at most once per section");
}
