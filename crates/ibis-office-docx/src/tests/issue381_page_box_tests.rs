// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Found with GitHub issue #381: a floating text box placed from the page (`relativeFrom="page"`), the margins or the paper's edges whose anchor
//! is in the second of two columns was drawn that column's offset to the right (350 pt from the page at 599.9). Word 365 on Windows
//! (`tasks/doc/requests/2026-12-07-381-page-boxes-word.md`) puts it where it puts the same box anchored in the first column; a box placed
//! from `column` is set from the second column's left.

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::issue381_a_box_placed_from_the_page_is_where_word_puts_it_in_any_column", page_boxes as fn())]
}

/// The boxes: where they are placed from, the offset (points) or the alignment.
const CASES: [(&str, f32, Option<&str>); 8] = [
    ("page", 350.0, None),
    ("margin", 300.0, None),
    ("column", 40.0, None),
    ("leftMargin", 10.0, None),
    ("page", 0.0, Some("right")),
    ("margin", 0.0, Some("center")),
    ("column", 0.0, Some("right")),
    ("rightMargin", 0.0, Some("left")),
];

/// Word's PDF of the same file (`target/w381b/gen.py`, exported by Word 365): the x of each box's text (points), the boxes anchored in the
/// first column and then in the second. The boxes have no insets, so the text's x is the box's left and the glyph's own side bearing.
const WORD_FIRST: [f32; 8] = [350.35, 385.39, 125.30, 10.20, 535.66, 282.05, 237.89, 538.90];
const WORD_SECOND: [f32; 8] = [350.35, 385.39, 366.31, 10.20, 535.66, 282.05, 478.90, 538.90];

fn anchored(i: usize, (rel, off, align): (&str, f32, Option<&str>)) -> String {
    let pos = match align { Some(a) => format!("<wp:align>{a}</wp:align>"), None => format!("<wp:posOffset>{}</wp:posOffset>", (off * 12_700.0) as i64) };
    format!(
        r#"<w:p><w:r><w:t>anchor</w:t></w:r><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{i}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{rel}">{pos}</wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="762000" cy="254000"/><wp:wrapNone/><wp:docPr id="{i}" name="b{i}"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="762000" cy="254000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>b{i}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0"><a:noAutofit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p><w:p/><w:p/>"#
    )
}

fn make() -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
    let first: String = CASES.iter().enumerate().map(|(k, c)| anchored(1 + k, *c)).collect();
    let second: String = CASES.iter().enumerate().map(|(k, c)| anchored(20 + k, *c)).collect();
    // A4, margins left 85.05 (1701 twips), right, top and bottom 56.7 pt; two columns 28.35 pt apart.
    let sect = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1701" w:header="567" w:footer="567" w:gutter="0"/><w:cols w:num="2" w:space="567"/></w:sectPr>"#;
    let document = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{first}<w:p><w:r><w:br w:type="column"/></w:r></w:p>{second}{sect}</w:body></w:document>"#);
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join("issue381-page-boxes.docx"), z.finish().unwrap()).unwrap();
    "target/scenario-input/issue381-page-boxes.docx".into()
}

/// Each box anchored in the second column is as far right of the same box in the first column as Word puts it (0 for the page, the margins
/// and the paper's edges, the column's offset for `column`), within 0.5 pt; and every box within 1 pt of Word's x (the text's glyph has its
/// side bearing in Word's).
fn page_boxes() {
    let mut s = Scenario::open(&make());
    let boxes: Vec<(u64, f32)> = s.with(|e, _| {
        let p = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        p.pages[0].items.iter().filter_map(|it| if let crate::flow_layout::Item::Shape { shape, x, .. } = it { Some((shape.id.0, *x)) } else { None }).collect()
    });
    let at = |id: usize| boxes.iter().find(|(n, _)| *n == id as u64).map(|(_, x)| *x).unwrap_or_else(|| panic!("box b{id} on page 1: {boxes:?}"));
    let mut failures = Vec::new();
    for (k, case) in CASES.iter().enumerate() {
        let (a, b) = (at(1 + k), at(20 + k));
        let (want, got) = (WORD_SECOND[k] - WORD_FIRST[k], b - a);
        if (got - want).abs() > 0.5 {
            failures.push(format!("{case:?}: the box in the second column is {got:.2} pt right of the first column's, Word {want:.2}"));
        }
        for (x, word, column) in [(a, WORD_FIRST[k], 1), (b, WORD_SECOND[k], 2)] {
            if (x - word).abs() > 1.0 {
                failures.push(format!("{case:?} in column {column}: the box at {x:.2}, Word's text at {word:.2}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
