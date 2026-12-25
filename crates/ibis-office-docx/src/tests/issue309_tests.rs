// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #309 (a text box with `wrap="none"` and `spAutoFit` that Word widened to its text: ibisOffice kept the saved 2 in width and cut the text).

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue309_wrap_none_autofit_text_box_is_as_wide_as_its_text", widened as fn()),
        ("docx::issue309_the_reflection_of_a_text_box_text_is_as_words", reflection_in_text_boxes),
        ("docx::issue309_the_reflection_of_body_text_is_as_words", reflection_in_body_text),
    ]
}

/// Word 365's PDF of `docx-reflection-309-{box,body}.docx` (`scripts/corpus/gen_reflection_309.py`, `office_truth_win.ps1`, 300 dpi), row by
/// row: the baseline (points from the page's top), and in the band 0.5 to 16 pt below it (x 63 to 126 pt: the characters, not the caret at their left; the formatting marks are not shown) the mean darkness (0 white, 1
/// black, of the grey `0.299 r + 0.587 g + 0.114 b`) and the last row with ink (darkness above 8 of 255, points below the baseline). The
/// rows: the reporter's preset (a purple gradient, `sy` −90 %, `stA` 53 %, `endPos` 35.5 %), the same in a solid blue, `sy` −100 % with
/// `endPos` 90 %, and 游ゴシック with `endPos` 55 %.
const WORD_BOX: [(f32, f32, f32); 4] = [(99.50, 0.0277, 12.50), (189.50, 0.0321, 12.50), (279.41, 0.0480, 16.10), (369.05, 0.0400, 16.34)];
const WORD_BODY: [(f32, f32, f32); 4] = [(104.66, 0.0274, 12.50), (164.66, 0.0298, 12.26), (224.66, 0.0477, 16.10), (284.69, 0.0391, 16.10)];
/// How far the top of 文 is above the baseline in Word's PDF (游明朝 and 游ゴシック 36 pt alike): the window's baseline is found from it,
/// so that a box's text set higher or lower than Word's (another question) does not move the band.
const TEXT_TOP_ABOVE_BASELINE: f32 = 29.68;

fn reflection_in_text_boxes() {
    reflection_rows("test/editing/docx-reflection-309-box.docx", &WORD_BOX);
}

fn reflection_in_body_text() {
    reflection_rows("test/editing/docx-reflection-309-body.docx", &WORD_BODY);
}

/// The window's pixels (RGB) over `(x, y, w, h)` (points) of the first page, scrolled into view first: columns, rows and the pixels row by row.
fn page_pixels(s: &mut Scenario, (x, y, w, h): (f32, f32, f32, f32)) -> (usize, usize, Vec<[u8; 3]>) {
    s.update(|e, _, cx| e.scroll_into_view(0, y, h, cx));
    let (origin, k) = s.with(|e, _| e.page_origin(0)).expect("the page shown");
    let (width, pixels) = s.picture();
    let scale = width as f32 / 1200.0;
    let left = ((f32::from(origin.x) + x * k) * scale).round() as usize;
    let top = ((f32::from(origin.y) + y * k) * scale).round() as usize;
    let (cols, rows) = ((w * k * scale).round() as usize, (h * k * scale).round() as usize);
    let out = (top..top + rows).flat_map(|py| (left..left + cols).map(move |px| (py, px))).map(|(py, px)| {
        let i = (py * width as usize + px) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    });
    (cols, rows, out.collect())
}

/// The window's reflection of each row against Word's: as dark within 30 % and its ink ending within 2 pt (the fade's length is Word's
/// line above the baseline times `endPos` and `|sy|`, `text_reflection`).
fn reflection_rows(path: &str, word: &[(f32, f32, f32)]) {
    let mut s = Scenario::open(path);
    // Word's PDF has no formatting marks. The marks of the paragraphs the boxes are anchored in reach into the first row's band where the page's lines are lower than on Windows (macOS).
    s.update(|e, _, cx| {
        e.edit_marks(|open, options| (*open, *options) = (false, crate::prefs::FormattingMarksOptions::NONE));
        cx.notify();
    });
    assert!(!s.with(|e, _| { let (open, options) = e.marks_state(); options.any_visible(open) }), "no formatting mark is shown");
    let mut failures = Vec::new();
    for (row, &(base, word_mean, word_last)) in word.iter().enumerate() {
        let (top, height) = (base - 42.0, 60.0);
        let (cols, rows, pixels) = page_pixels(&mut s, (63.0, top, 63.0, height));
        let per_pt = rows as f32 / height;
        let dark = |c: usize, r: usize| {
            let [red, green, blue] = pixels[r * cols + c];
            255.0 - (0.299 * red as f32 + 0.587 * green as f32 + 0.114 * blue as f32)
        };
        let row_dark = |r: usize| (0..cols).map(|c| dark(c, r)).fold(0.0f32, f32::max);
        let Some(text_top) = (0..rows).find(|&r| row_dark(r) > 128.0) else {
            failures.push(format!("{path} row {row}: no text"));
            continue;
        };
        let baseline = text_top as f32 / per_pt + TEXT_TOP_ABOVE_BASELINE;
        let (from, to) = (((baseline + 0.5) * per_pt).round() as usize, (((baseline + 16.0) * per_pt).round() as usize).min(rows));
        let mean = (from..to).flat_map(|r| (0..cols).map(move |c| (c, r))).map(|(c, r)| dark(c, r)).sum::<f32>() / ((to - from) * cols) as f32 / 255.0;
        let last = (from..to).rev().find(|&r| row_dark(r) > 8.0).map_or(0.0, |r| (r + 1) as f32 / per_pt - baseline);
        if (mean - word_mean).abs() > 0.3 * word_mean || (last - word_last).abs() > 2.0 {
            failures.push(format!("{path} row {row}: the reflection's band is {mean:.4} dark (Word {word_mean:.4}), its ink ends {last:.2} pt below the baseline (Word {word_last:.2})"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
    crate::shell::scenario::write_input(dir.join(format!("issue309-{name}.docx")), z.finish().unwrap()).unwrap();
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
/// as wide as the column (657.6 pt; Windows Word 365, 2026-12-16, K0192 H7), the text broken there. (It was held to the room to the right margin here, which Word does not do.)
fn widened() {
    let (x, w, edge) = box_width("short", "文字");
    assert!((w - (72.0 + 11.7)).abs() < 1.0, "a box of two characters is {w} pt wide");
    assert!((x - 93.1).abs() < 0.5, "it starts at {x}");
    let (x, w, edge_long) = box_width("long", &"文字".repeat(16));
    assert!((w - 657.6).abs() < 1.0, "a box of 32 characters is {w} pt wide, as wide as the column");
    assert!((x - 93.1).abs() < 0.5 && edge == edge_long, "it starts at its saved left, past the right margin by as much as it is in from the left one: {x}");
}
