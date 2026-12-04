// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #309 (a text box with `wrap="none"` and `spAutoFit` that Word widened to its text: ibisOffice kept the saved 2 in width and cut the text).

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::issue309_wrap_none_autofit_text_box_is_as_wide_as_its_text", widened as fn())]
}

/// A page of A4 landscape with a box (saved 144 x 144 pt, `wrap="none"`, `spAutoFit`) of `text` at 93.1 pt from the page's left.
fn make(name: &str, text: &str) -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><w:body><w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>1182180</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1828800" cy="1828800"/><wp:wrapNone/><wp:docPr id="1" name="t"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="1828800"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:sz w:val="72"/></w:rPr><w:t>{text}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr wrap="none" lIns="74295" tIns="8890" rIns="74295" bIns="8890"><a:spAutoFit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p><w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1701" w:right="1985" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("issue309-{name}.docx")), z.finish().unwrap()).unwrap();
    format!("target/scenario-input/issue309-{name}.docx")
}

/// The width of the box on the page, and the right edge of the text area (points).
fn box_width(name: &str, text: &str) -> (f32, f32, f32) {
    let mut s = Scenario::open(&make(name, text));
    s.with(|e, _| {
        let p = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let page = &p.pages[0];
        let (x, w) = page.items.iter().find_map(|it| if let super::flow_layout::Item::Shape { x, w, .. } = it { Some((*x, *w)) } else { None }).expect("the box");
        (x, w, page.text_area[2])
    })
}

/// Word's PDF of the issue's file: the box of 2 characters (36 pt) is as wide as them and the insets (36 x 2 + 11.7 pt), starting at its saved left; the one of 32 characters is
/// as wide as its widest line (17 characters) and the insets, within the room to the right margin, the text broken there.
fn widened() {
    let (x, w, edge) = box_width("short", "文字");
    assert!((w - (72.0 + 11.7)).abs() < 1.0, "a box of two characters is {w} pt wide");
    assert!((x - 93.1).abs() < 0.5, "it starts at {x}");
    let (x, w, edge_long) = box_width("long", &"文字".repeat(16));
    assert!((w - (17.0 * 36.0 + 11.7)).abs() < 1.0, "a box of 32 characters is {w} pt wide, 17 characters and the insets");
    assert!(x + w <= edge_long + 0.1 && edge == edge_long, "inside the margin");
}
