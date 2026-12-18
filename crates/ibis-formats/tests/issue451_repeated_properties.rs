// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #451: a property element written twice in a .docx (python-docx scripts that append without taking out the first). Word takes them one after the other:
//! the later one wins, and what it does not say stays from the earlier one (Word 16.0.20625, 2026-12-16; tasks/doc/test-design/issue-451.md).
//! Every test compares a file that has the element twice with the file that says the same once.

use ibis_formats::open;
use ibis_ooxml::zip::{EntryMeta, Writer};

/// A document of this body, with no styles of its own.
fn docx(body: &str) -> Vec<u8> {
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zip = Writer::new();
    for (name, data) in [("[Content_Types].xml", types), ("_rels/.rels", rels), ("word/document.xml", &document)] {
        zip.add(name, EntryMeta::new(), data.as_bytes()).unwrap();
    }
    zip.finish().expect("the zip")
}

const SECTION: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="850" w:right="850" w:bottom="850" w:left="1134" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;

/// The document as it is read, as text (the ids are given in the order of reading, so two files that say the same read the same).
fn read(body: &str) -> String {
    let opened = open(docx(body)).unwrap();
    format!("{:#?}", opened.presentation.flow.as_ref().expect("a document"))
}

/// The first line that differs, for the message.
fn difference(a: &str, b: &str) -> Option<String> {
    (a != b).then(|| a.lines().zip(b.lines()).find(|(x, y)| x != y).map_or("one is longer".into(), |(x, y)| format!("{} / {}", x.trim(), y.trim())))
}

/// `twice` and `once` as the properties of what `wrap` makes.
fn compare(cases: &[(&str, &str, &str)], wrap: impl Fn(&str) -> String) -> Vec<String> {
    cases.iter().filter_map(|(what, twice, once)| difference(&read(&wrap(twice)), &read(&wrap(once))).map(|d| format!("{what}: {d}"))).collect()
}

fn table(layout: &str, first: &str) -> String {
    let row = |text: &str| {
        format!(
            r#"<w:tr><w:tc><w:tcPr>{first}</w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:type="dxa" w:w="5128"/></w:tcPr><w:p><w:r><w:t>the right column</w:t></w:r></w:p></w:tc></w:tr>"#
        )
    };
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:type="pct" w:w="5000"/><w:tblLayout w:type="{layout}"/></w:tblPr><w:tblGrid><w:gridCol w:w="5128"/><w:gridCol w:w="5128"/></w:tblGrid>{}{}{}</w:tbl><w:p/>{SECTION}"#,
        row("item 1"),
        row("item 2"),
        row("item 3")
    )
}

/// T01: the file of the issue: `w:tcW` twice (5128, then 1360 twentieths of a point). Word draws the left column 107.5 pt wide, as with 1360 alone, in both layouts.
#[test]
#[ignore = "#451: 実装待ち"]
fn issue451_t01_the_last_width_of_a_cell() {
    const WIDE: &str = r#"<w:tcW w:type="dxa" w:w="5128"/>"#;
    const NARROW: &str = r#"<w:tcW w:w="1360" w:type="dxa"/>"#;
    let mut wrong = Vec::new();
    for layout in ["autofit", "fixed"] {
        let cases = [
            ("wide, narrow", format!("{WIDE}{NARROW}"), NARROW),
            ("narrow, wide", format!("{NARROW}{WIDE}"), WIDE),
            ("three widths", format!(r#"{WIDE}<w:tcW w:w="3000" w:type="dxa"/>{NARROW}"#), NARROW),
        ];
        for (what, twice, once) in &cases {
            wrong.extend(difference(&read(&table(layout, twice)), &read(&table(layout, once))).map(|d| format!("{layout}, {what}: {d}")));
        }
        assert_ne!(read(&table(layout, WIDE)), read(&table(layout, NARROW)), "{layout}: the width of a cell is read");
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T02: the properties of runs. `w:rFonts` is put together: ascii from the first, eastAsia from the second (the same file has it in every run).
#[test]
#[ignore = "#451: 実装待ち"]
fn issue451_t02_run_properties() {
    let cases = [
        ("size", r#"<w:sz w:val="20"/><w:sz w:val="40"/>"#, r#"<w:sz w:val="40"/>"#),
        ("colour", r#"<w:color w:val="FF0000"/><w:color w:val="0000FF"/>"#, r#"<w:color w:val="0000FF"/>"#),
        ("bold, then not", r#"<w:b/><w:b w:val="0"/>"#, r#"<w:b w:val="0"/>"#),
        ("not bold, then bold", r#"<w:b w:val="0"/><w:b/>"#, r#"<w:b/>"#),
        ("underline", r#"<w:u w:val="single"/><w:u w:val="double"/>"#, r#"<w:u w:val="double"/>"#),
        (
            "typefaces",
            r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:rFonts w:eastAsia="Meiryo"/>"#,
            r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Meiryo"/>"#,
        ),
    ];
    let wrong = compare(&cases, |p| format!("<w:p><w:r><w:rPr>{p}</w:rPr><w:t>text</w:t></w:r></w:p>{SECTION}"));
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T03: the properties of paragraphs. `w:spacing` and `w:ind` are put together.
#[test]
#[ignore = "#451: 実装待ち"]
fn issue451_t03_paragraph_properties() {
    let cases = [
        ("alignment", r#"<w:jc w:val="center"/><w:jc w:val="right"/>"#, r#"<w:jc w:val="right"/>"#),
        ("spacing", r#"<w:spacing w:before="240"/><w:spacing w:after="480"/>"#, r#"<w:spacing w:before="240" w:after="480"/>"#),
        ("indents", r#"<w:ind w:left="720"/><w:ind w:right="1440"/>"#, r#"<w:ind w:left="720" w:right="1440"/>"#),
    ];
    let wrong = compare(&cases, |p| format!("<w:p><w:pPr>{p}</w:pPr><w:r><w:t>text</w:t></w:r></w:p>{SECTION}"));
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T04: the properties of cells, rows, tables and sections.
#[test]
#[ignore = "#451: 実装待ち"]
fn issue451_t04_cell_row_table_and_section_properties() {
    let grid = |table: &str, row: &str, cell: &str| {
        format!(
            r#"<w:tbl><w:tblPr>{table}<w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:trPr>{row}</w:trPr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>{cell}</w:tcPr><w:p/></w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>{SECTION}"#
        )
    };
    let cells = [
        ("fill", r#"<w:shd w:val="clear" w:color="auto" w:fill="FF0000"/><w:shd w:val="clear" w:color="auto" w:fill="0000FF"/>"#, r#"<w:shd w:val="clear" w:color="auto" w:fill="0000FF"/>"#),
        ("vertical alignment", r#"<w:vAlign w:val="center"/><w:vAlign w:val="bottom"/>"#, r#"<w:vAlign w:val="bottom"/>"#),
    ];
    let rows = [("height", r#"<w:trHeight w:val="600" w:hRule="exact"/><w:trHeight w:val="1200" w:hRule="exact"/>"#, r#"<w:trHeight w:val="1200" w:hRule="exact"/>"#)];
    let tables = [
        ("table width", r#"<w:tblW w:w="9000" w:type="dxa"/><w:tblW w:w="6000" w:type="dxa"/>"#, r#"<w:tblW w:w="6000" w:type="dxa"/>"#),
        ("table alignment", r#"<w:jc w:val="left"/><w:jc w:val="center"/>"#, r#"<w:jc w:val="center"/>"#),
    ];
    let pages = [("page size", r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgSz w:w="12240" w:h="15840"/>"#, r#"<w:pgSz w:w="12240" w:h="15840"/>"#)];
    let mut wrong = compare(&cells, |p| grid("", "", p));
    wrong.extend(compare(&rows, |p| grid("", p, "")));
    wrong.extend(compare(&tables, |p| grid(p, "", "")));
    wrong.extend(compare(&pages, |p| format!(r#"<w:p/><w:sectPr>{p}<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#)));
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
