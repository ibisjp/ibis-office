// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 hostile DOCX limits and page setup normalization tests (T01-T09, T16).
//! All fixtures are minimal original synthetic OOXML packages constructed in memory.

use ibis_formats::ibis_ooxml::{Package, SaveOptions, nesting};
use std::time::{Duration, Instant};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_FOOTNOTES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";

fn docx_with_body(body_inner: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body>{body_inner}</w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

#[test]
fn t01_excessive_attributes_rejected_fast() {
    let mut attrs = String::new();
    for i in 0..2_000 {
        attrs.push_str(&format!(" a{i}=\"0\""));
    }
    let xml = format!(r#"<w:document xmlns:w="{W_NS}"><w:body><w:p{attrs}><w:r><w:t>x</w:t></w:r></w:p></w:body></w:document>"#);
    let t0 = Instant::now();
    assert!(nesting::check("word/document.xml", &xml).is_err(), "nesting::check must reject 2,000 attributes");
    assert!(t0.elapsed() < Duration::from_secs(1), "nesting::check took too long: {:?}", t0.elapsed());

    let docx = docx_with_body(&format!("<w:p{attrs}><w:r><w:t>x</w:t></w:r></w:p><w:sectPr/>"));
    let t1 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject 2,000 attributes on one element");
    assert!(t1.elapsed() < Duration::from_secs(1), "read took too long: {:?}", t1.elapsed());
}

#[test]
fn t02_attributes_within_limit_and_quoted_specials_ok() {
    let mut attrs = String::new();
    for i in 0..200 {
        attrs.push_str(&format!(" a{i}=\"v={i}&gt;\""));
    }
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><!-- <fake a="1" b="2"/> --><root{attrs} q1="a=b>c'd" q2='x=y>z"w'><![CDATA[<raw a="1" b="2"/>]]></root>"#
    );
    assert_eq!(nesting::check("ok.xml", &xml), Ok(()));

    let body = r#"<!-- comment with <w:p a="1"/> --><w:p w:rsidR="00112233"><w:r><w:t><![CDATA[a=b>c]]></w:t></w:r></w:p><w:sectPr/>"#;
    let docx = docx_with_body(body);
    let pres = ibis_formats::read(&docx).expect("valid XML within attribute limit must read");
    assert!(pres.flow.is_some());
}

#[test]
fn t03_excessive_paragraphs_rejected() {
    let count = ibis_doc_model::MAX_FLOW_PARAGRAPHS + 1;
    let mut body = String::with_capacity(count * 6 + 16);
    for _ in 0..count {
        body.push_str("<w:p/>");
    }
    body.push_str("<w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} paragraphs", count);
    assert!(t0.elapsed() < Duration::from_secs(10), "paragraph rejection too slow: {:?}", t0.elapsed());
}

#[test]
fn t04_excessive_xml_elements_rejected_before_dom() {
    let count = nesting::MAX_DOCX_XML_ELEMENTS + 1;
    let mut body = String::with_capacity(count * 6 + 16);
    for _ in 0..count {
        body.push_str("<w:p/>");
    }
    body.push_str("<w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} DOCX XML elements before DOM", count);
    assert!(t0.elapsed() < Duration::from_secs(10), "DOCX XML element rejection too slow: {:?}", t0.elapsed());

    // Also verify the shared generic XML element limit directly.
    let mut big = String::with_capacity((nesting::MAX_XML_ELEMENTS + 2) * 4 + 8);
    big.push_str("<r>");
    for _ in 0..=nesting::MAX_XML_ELEMENTS {
        big.push_str("<a/>");
    }
    big.push_str("</r>");
    let t1 = Instant::now();
    assert!(nesting::check_bytes("big.xml", big.as_bytes()).is_err());
    assert!(t1.elapsed() < Duration::from_secs(5), "generic element scan too slow: {:?}", t1.elapsed());
}

#[test]
fn t05_excessive_runs_per_paragraph_rejected() {
    let count = ibis_doc_model::MAX_RUNS_PER_PARAGRAPH + 1;
    let unit = r#"<w:r><w:commentReference w:id="0"/></w:r>"#;
    let mut body = String::with_capacity(count * unit.len() + 32);
    body.push_str("<w:p>");
    for _ in 0..count {
        body.push_str(unit);
    }
    body.push_str("</w:p><w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} runs in a single paragraph", count);
    assert!(t0.elapsed() < Duration::from_secs(10), "run limit rejection too slow: {:?}", t0.elapsed());
}

#[test]
fn t06_paragraphs_across_tables_and_parts_counted() {
    // Distribute paragraphs across body (70k), table cell (70k), header (40k), and footnote (20,001) = 200,001 > MAX_FLOW_PARAGRAPHS.
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");

    let hdr_rid = pkg.add_relationship("word/document.xml", REL_HEADER, "header1.xml", false).expect("add header rel");
    let _fn_rid = pkg.add_relationship("word/document.xml", REL_FOOTNOTES, "footnotes.xml", false).expect("add footnotes rel");

    let body_paras = "<w:p/>".repeat(70_000);
    let cell_paras = "<w:p/>".repeat(70_000);
    let hdr_paras = "<w:p/>".repeat(40_000);
    let fn_paras = "<w:p/>".repeat(ibis_doc_model::MAX_FLOW_PARAGRAPHS + 1 - 70_000 - 70_000 - 40_000);

    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body>{body_paras}<w:tbl><w:tr><w:tc>{cell_paras}</w:tc></w:tr></w:tbl><w:sectPr><w:headerReference w:type="default" r:id="{hdr_rid}"/></w:sectPr></w:body></w:document>"#
    );
    let hdr_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}">{hdr_paras}</w:hdr>"#
    );
    let fn_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:footnotes xmlns:w="{W_NS}"><w:footnote w:id="1">{fn_paras}</w:footnote></w:footnotes>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.set_bytes("word/header1.xml", hdr_xml.into_bytes());
    pkg.set_bytes("word/footnotes.xml", fn_xml.into_bytes());
    let docx = pkg.save(SaveOptions::default()).expect("save docx");

    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "cumulative paragraphs across body, table cells, header, and footnote must be rejected");
}

#[test]
fn t07_excessive_table_rows_rejected() {
    let rows = ibis_doc_model::MAX_TABLE_ROWS + 1;
    let unit = "<w:tr><w:tc><w:p/></w:tc></w:tr>";
    let mut body = String::with_capacity(rows * unit.len() + 32);
    body.push_str("<w:tbl>");
    for _ in 0..rows {
        body.push_str(unit);
    }
    body.push_str("</w:tbl><w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} rows in a single table", rows);
    assert!(t0.elapsed() < Duration::from_secs(10), "table row rejection too slow: {:?}", t0.elapsed());
}

#[test]
fn t08_excessive_total_table_cells_rejected() {
    // 50 columns x 4,001 rows = 200,050 cells (> MAX_TABLE_CELLS = 200,000), while 4,001 <= MAX_TABLE_ROWS (20,000).
    let cols = 50usize;
    let rows = (ibis_doc_model::MAX_TABLE_CELLS / cols) + 1;
    assert!(rows <= ibis_doc_model::MAX_TABLE_ROWS);
    let mut row = String::from("<w:tr>");
    for _ in 0..cols {
        row.push_str("<w:tc><w:p/></w:tc>");
    }
    row.push_str("</w:tr>");
    let mut body = String::with_capacity(rows * row.len() + 32);
    body.push_str("<w:tbl>");
    for _ in 0..rows {
        body.push_str(&row);
    }
    body.push_str("</w:tbl><w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} total table cells", rows * cols);
    assert!(t0.elapsed() < Duration::from_secs(10), "table cell rejection too slow: {:?}", t0.elapsed());
}

#[test]
fn t09_excessive_sections_rejected() {
    let count = ibis_doc_model::MAX_SECTIONS + 1;
    let unit = r#"<w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/></w:sectPr></w:pPr></w:p>"#;
    let mut body = String::with_capacity(count * unit.len() + 16);
    for _ in 0..count {
        body.push_str(unit);
    }
    body.push_str("<w:sectPr/>");
    let docx = docx_with_body(&body);
    let t0 = Instant::now();
    let res = ibis_formats::read(&docx);
    assert!(res.is_err(), "read must reject {} sections", count);
    assert!(t0.elapsed() < Duration::from_secs(5), "section limit rejection too slow: {:?}", t0.elapsed());
}

#[test]
fn t16_page_size_and_margin_boundaries() {
    let default = ibis_doc_model::PageSetup::ooxml_default();

    // (a) Minimum legal 0.1" x 0.1" (144 x 144 twips) with 0 margins is preserved verbatim.
    let docx_min = docx_with_body(
        r#"<w:p><w:r><w:t>min</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="144" w:h="144"/><w:pgMar w:top="0" w:right="0" w:bottom="0" w:left="0" w:header="0" w:footer="0"/></w:sectPr>"#,
    );
    let page_min = ibis_formats::read(&docx_min).expect("min page").flow.expect("flow").page;
    assert_eq!(page_min.size.width, 144 * 635);
    assert_eq!(page_min.size.height, 144 * 635);
    assert_eq!((page_min.left, page_min.right, page_min.top, page_min.bottom), (0, 0, 0, 0));

    // (b) Maximum legal 22" x 22" (31680 x 31680 twips) is preserved verbatim.
    let docx_max = docx_with_body(
        r#"<w:p><w:r><w:t>max</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="31680" w:h="31680"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
    );
    let page_max = ibis_formats::read(&docx_max).expect("max page").flow.expect("flow").page;
    assert_eq!(page_max.size.width, 31_680 * 635);
    assert_eq!(page_max.size.height, 31_680 * 635);

    // (c) Legal negative fixed top margin (-720 twips) retains its absolute magnitude (36 pt).
    let docx_neg = docx_with_body(
        r#"<w:p><w:r><w:t>neg</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="-720" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#,
    );
    let page_neg = ibis_formats::read(&docx_neg).expect("neg margin").flow.expect("flow").page;
    assert_eq!(page_neg.top, 720 * 635);
    assert_eq!(page_neg.bottom, 1440 * 635);

    // (d) Legal page width 12240 twips with left=8000 right=8000 falls back to safe positive body span.
    let docx_overlap = docx_with_body(
        r#"<w:p><w:r><w:t>overlap</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="8000" w:bottom="1440" w:left="8000"/></w:sectPr>"#,
    );
    let page_overlap = ibis_formats::read(&docx_overlap).expect("overlap margin").flow.expect("flow").page;
    assert_eq!(page_overlap.size.width, 12_240 * 635);
    assert!(
        page_overlap.size.width - page_overlap.left - page_overlap.right >= ibis_doc_model::MIN_BODY_SPAN_EMU,
        "overlapping left+right margins must fall back to positive body width: {page_overlap:?}"
    );
    assert_eq!(page_overlap.left, default.left);
    assert_eq!(page_overlap.right, default.right);

    // Out-of-bounds sizes (0 and i32::MAX) fall back to default page size and valid margins.
    let docx_extreme = docx_with_body(
        r#"<w:p><w:r><w:t>extreme</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="2147483647" w:h="2147483647"/><w:pgMar w:top="-2147483648" w:right="0" w:bottom="-2147483648" w:left="0"/></w:sectPr>"#,
    );
    let page_ext = ibis_formats::read(&docx_extreme).expect("extreme page").flow.expect("flow").page;
    assert_eq!(page_ext.size, default.size);
    assert!(page_ext.size.height - page_ext.top - page_ext.bottom >= ibis_doc_model::MIN_BODY_SPAN_EMU);
}
