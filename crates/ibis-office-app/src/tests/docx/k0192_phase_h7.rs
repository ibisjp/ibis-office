// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 7 end-to-end tests:
//! - H7-1: a text box that fits its text (`a:spAutoFit`, `mso-fit-shape-to-text`) grows as well as shrinks [T01-T04]
//! - H7-2: a text box that does not wrap (`wrap="none"`) is as wide as its text, whatever its autofit [T05-T07]
//! - H7-3: the separators of the notes are the file's paragraphs, where the settings name them [T08-T12]
//! - H7-4: paragraphs join in one box of borders by the box's left edge [T13-T15]
//! - H7-5: the inside borders of a table style's parts, and `nil` in them [T16-T17]
//! - H7-6: the margins and the alignment of the cells in a table style's parts [T18-T19]
//! - H7-7: the cells of a row have one top and one bottom margin [T20]
//! - H7-8: a table without `w:tblInd` before mode 15 [T21]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h7-textbox-footnotes-pbdr.md`. The numbers are Windows Word 365's PDFs of the design's probes and of the probes of
//! 2026-12-15 and 16 (the tests with a letter after the number). All fixtures are minimal synthetic OOXML with invented text (no corpus or personal data).

use crate::docx_k0192_phase_h6::{ExtraPart, PdfPage, build_docx_with, export_pdf_pages, font_styles, settings_compat, LETTER_SECT, W_NS};

/// The letters' baseline and left edge of `text` on the page (the box begins at the letters' ink or origin: up to 1 pt apart).
fn at(page: &PdfPage, text: &str) -> (f32, f32) {
    let (x0, _, _, base) = page.find_word(text).unwrap_or_else(|| panic!("no {text} on the page"));
    (x0, base)
}

fn near(what: &str, got: f32, want: f32, tolerance: f32) {
    assert!((got - want).abs() <= tolerance, "{what}: {got:.2}, Word {want:.2}");
}

fn p(text: &str, ppr: &str) -> String {
    let ppr = if ppr.is_empty() { String::new() } else { format!("<w:pPr>{ppr}</w:pPr>") };
    format!(r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn pages_of(tag: &str, body: &str, mode: Option<u32>, styles_extra: &str) -> Vec<PdfPage> {
    let docx = build_docx_with(body, LETTER_SECT, Some(&settings_compat(mode, "")), Some(&font_styles("Arial", 22, styles_extra)), &[]);
    export_pdf_pages(&docx, tag)
}

/// The same in Calibri, as the probes of the tables are.
fn calibri_pages_of(tag: &str, body: &str, mode: Option<u32>, styles_extra: &str) -> Vec<PdfPage> {
    let docx = build_docx_with(body, LETTER_SECT, Some(&settings_compat(mode, "")), Some(&font_styles("Calibri", 22, styles_extra)), &[]);
    export_pdf_pages(&docx, tag)
}

// ============================================================================
// Tables
// ============================================================================

const NORMAL_TABLE: &str = r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#;

const RED: [u8; 3] = [0xff, 0, 0];
const GREEN: [u8; 3] = [0, 0xaa, 0];
const BLACK: [u8; 3] = [0, 0, 0];

/// A border of 3 pt of `color`, or none.
fn edge(name: &str, color: [u8; 3]) -> String {
    format!(r#"<w:{name} w:val="single" w:sz="24" w:space="0" w:color="{:02X}{:02X}{:02X}"/>"#, color[0], color[1], color[2])
}

fn nil(name: &str) -> String {
    format!(r#"<w:{name} w:val="nil"/>"#)
}

/// Thin black borders round a table and inside it.
fn grid_borders() -> String {
    ["top", "left", "bottom", "right", "insideH", "insideV"].map(|n| format!(r#"<w:{n} w:val="single" w:sz="8" w:space="0" w:color="000000"/>"#)).concat()
}

fn part(kind: &str, borders: &str, rest: &str) -> String {
    let borders = if borders.is_empty() { String::new() } else { format!("<w:tcBorders>{borders}</w:tcBorders>") };
    format!(r#"<w:tblStylePr w:type="{kind}"><w:tcPr>{borders}{rest}</w:tcPr></w:tblStylePr>"#)
}

fn table_style(parts: &str, bands: (u32, u32)) -> String {
    format!(
        r#"{NORMAL_TABLE}<w:style w:type="table" w:customStyle="1" w:styleId="TS"><w:name w:val="TS"/><w:basedOn w:val="TableNormal"/><w:tblPr><w:tblStyleRowBandSize w:val="{}"/><w:tblStyleColBandSize w:val="{}"/></w:tblPr>{parts}</w:style>"#,
        bands.0, bands.1
    )
}

/// A table of `rows` × `cols` cells 75 pt wide in the style `TS`; `look`: the parts it uses; `cell` gives a cell's own properties, `row` each row's.
fn table(rows: usize, cols: usize, look: &[&str], borders: &str, row: &str, cell: &dyn Fn(usize, usize) -> String) -> String {
    let look: String = ["firstRow", "lastRow", "firstColumn", "lastColumn", "noHBand", "noVBand"]
        .iter()
        .map(|n| {
            let on = if let Some(band) = n.strip_prefix("no") { !look.contains(&band) } else { look.contains(n) };
            format!(r#" w:{n}="{}""#, u8::from(on))
        })
        .collect();
    let borders = if borders.is_empty() { String::new() } else { format!("<w:tblBorders>{borders}</w:tblBorders>") };
    let mut s = format!(r#"<w:tbl><w:tblPr><w:tblStyle w:val="TS"/><w:tblW w:w="{}" w:type="dxa"/>{borders}<w:tblLook{look}/></w:tblPr><w:tblGrid>{}</w:tblGrid>"#, 1500 * cols, r#"<w:gridCol w:w="1500"/>"#.repeat(cols));
    for r in 0..rows {
        s.push_str("<w:tr>");
        s.push_str(row);
        for c in 0..cols {
            s.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/>{}</w:tcPr>{}</w:tc>"#, cell(r, c), p(&format!("c{r}{c}"), "")));
        }
        s.push_str("</w:tr>");
    }
    s.push_str("</w:tbl>");
    s
}

/// The borders of a table of `rows` × `cols` cells as letters, for each row the borders above its cells, a space, and the ones down beside them (one more than the cells); the
/// borders under the last row end it. `R` red, `G` green, `k` black, `.` none.
fn border_map(page: &PdfPage, rows: usize, cols: usize) -> String {
    let letter = |found: Option<&crate::docx_k0192_phase_h6::DrawnBox>| match found.and_then(|b| b.fill) {
        Some([r, g, b, _]) if [r, g, b] == RED => 'R',
        Some([r, g, b, _]) if [r, g, b] == GREEN => 'G',
        Some(_) => 'k',
        None => '.',
    };
    let xs: Vec<f32> = (0..cols).map(|c| at(page, &format!("c0{c}")).0).collect();
    let ys: Vec<f32> = (0..rows).map(|r| at(page, &format!("c{r}0")).1).collect();
    // The borders' middles are about this far from the letters: above the row's baseline, and before its text.
    let (above, before) = (11.5, 6.0);
    let across = |y: f32, x: f32| page.boxes.iter().find(|b| b.fill.is_some_and(|f| f[3] > 0) && b.rect.y1 - b.rect.y0 < 4.0 && b.rect.x0 < x + 20.0 && b.rect.x1 > x + 40.0 && ((b.rect.y0 + b.rect.y1) / 2.0 - y).abs() < 4.0);
    let down = |x: f32, y: f32| page.boxes.iter().find(|b| b.fill.is_some_and(|f| f[3] > 0) && b.rect.x1 - b.rect.x0 < 4.0 && b.rect.y0 < y - 5.0 && b.rect.y1 > y - 3.0 && ((b.rect.x0 + b.rect.x1) / 2.0 - x).abs() < 4.0);
    let mut out = String::new();
    for &y in &ys {
        out.extend(xs.iter().map(|x| letter(across(y - above, *x))));
        out.push(' ');
        out.extend(xs.iter().map(|x| x - before).chain([xs[cols - 1] - before + 75.0]).map(|x| letter(down(x, y))));
        out.push(' ');
    }
    let foot = ys[rows - 1] + (ys[rows - 1] - ys[rows - 2]).min(16.5) - above;
    out.extend(xs.iter().map(|x| letter(across(foot, *x))));
    out
}


// ============================================================================
// H7-1, H7-2: text boxes as large as their text (T01-T07)
// ============================================================================

fn emu(points: f32) -> i64 {
    (points * 12_700.0).round() as i64
}

/// A yellow text box of the word processing shape kind, at the top of its paragraph, with an outline of `line` points.
struct TextBox<'a> {
    text: String,
    size: (f32, f32),
    /// How far right of the column's left edge.
    x: f32,
    y: f32,
    /// `a:spAutoFit` and the like.
    fit: &'a str,
    /// More of `wps:bodyPr`'s attributes.
    body: &'a str,
    wrap: &'a str,
    geometry: &'a str,
    line: f32,
    insets: (f32, f32),
    text_box: bool,
    position_v: Option<&'a str>,
    inline: bool,
}

const FITS: &str = "<a:spAutoFit/>";
const DOES_NOT_FIT: &str = "<a:noAutofit/>";
const ONE_LINE: &str = r#" wrap="none""#;
const BELOW: &str = "<wp:wrapTopAndBottom/>";
const OVER: &str = "<wp:wrapNone/>";

impl Default for TextBox<'_> {
    fn default() -> Self {
        TextBox { text: String::new(), size: (150.0, 14.4), x: 0.0, y: 0.0, fit: FITS, body: "", wrap: BELOW, geometry: "rect", line: 1.0, insets: (7.2, 3.6), text_box: true, position_v: None, inline: false }
    }
}

impl TextBox<'_> {
    fn run(&self) -> String {
        let (w, h) = (emu(self.size.0), emu(self.size.1));
        let line = if self.line > 0.0 { format!(r#"<a:ln w="{}"><a:solidFill><a:srgbClr val="CC0000"/></a:solidFill></a:ln>"#, emu(self.line)) } else { "<a:ln><a:noFill/></a:ln>".into() };
        let (side, above) = (emu(self.insets.0), emu(self.insets.1));
        let shape = format!(
            r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr{}/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{}"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFEE99"/></a:solidFill>{line}</wps:spPr><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx><wps:bodyPr lIns="{side}" tIns="{above}" rIns="{side}" bIns="{above}"{}>{}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic>"#,
            if self.text_box { r#" txBox="1""# } else { "" },
            self.geometry,
            self.text,
            self.body,
            self.fit
        );
        let wp = r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#;
        if self.inline {
            return format!(r#"<w:r><w:drawing><wp:inline {wp} distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="1" name="T"/>{shape}</wp:inline></w:drawing></w:r>"#);
        }
        let v = self.position_v.map_or_else(|| format!(r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>{}</wp:posOffset></wp:positionV>"#, emu(self.y)), str::to_string);
        format!(
            r#"<w:r><w:drawing><wp:anchor {wp} distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{}</wp:posOffset></wp:positionH>{v}<wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{}<wp:docPr id="1" name="T"/><wp:cNvGraphicFramePr/>{shape}</wp:anchor></w:drawing></w:r>"#,
            emu(self.x),
            self.wrap
        )
    }

    fn pages(&self, tag: &str) -> Vec<PdfPage> {
        box_pages(tag, &self.run())
    }
}

/// A paragraph with the box and `Anchor0`, and one after it.
fn box_pages(tag: &str, boxes: &str) -> Vec<PdfPage> {
    pages_of(tag, &format!("<w:p>{boxes}<w:r><w:t>Anchor0</w:t></w:r></w:p>{}", p("After0", "")), Some(15), "")
}

/// The yellow boxes on the page as left, top, width and height, from the top.
fn yellow(page: &PdfPage) -> Vec<[f32; 4]> {
    let mut found: Vec<[f32; 4]> = page.boxes.iter().filter(|b| matches!(b.fill, Some([0xff, 0xee, 0x99, _]))).map(|b| [b.rect.x0, b.rect.y0, b.rect.x1 - b.rect.x0, b.rect.y1 - b.rect.y0]).collect();
    found.sort_by(|a, b| a[1].total_cmp(&b[1]));
    found
}

fn same_box(what: &str, got: [f32; 4], word: [f32; 4]) {
    for (side, (got, word)) in ["left", "top", "width", "height"].into_iter().zip(got.into_iter().zip(word)) {
        near(&format!("{what}: {side}"), got, word, 0.6);
    }
}

fn lines(n: usize) -> String {
    (0..n).map(|i| p(&format!("Box{i}"), "")).collect()
}

const LONG: &str = "Long text that exceeds the saved width";

fn very_long() -> String {
    p(&"Very long text ".repeat(12), "")
}

#[test]
fn t01_a_box_grows_to_its_text_and_the_text_below_it_moves() {
    let pages = TextBox { text: lines(4), ..Default::default() }.pages("h7_tb01");
    same_box("the box", yellow(&pages[0])[0], [72.0, 72.0, 150.0, 58.8]);
    for i in 0..4 {
        near(&format!("Box{i}"), at(&pages[0], &format!("Box{i}")).1, 86.42 + 12.65 * i as f32, 0.4);
    }
    near("the paragraph under it", at(&pages[0], "Anchor0").1, 141.14, 0.5);
}

#[test]
fn t02_the_space_after_the_last_paragraph_counts() {
    let text = [0, 1].map(|i| p(&format!("Box{i}"), r#"<w:spacing w:after="240"/>"#)).concat();
    let pages = TextBox { text, ..Default::default() }.pages("h7_tb08");
    same_box("the box", yellow(&pages[0])[0], [72.0, 72.0, 150.0, 57.5]);
    assert!(pages[0].find_word("Box1").is_some());
}

#[test]
fn t03_a_box_shrinks_to_its_text() {
    let pages = TextBox { text: lines(1), size: (150.0, 120.0), ..Default::default() }.pages("h7_shrink");
    same_box("the box", yellow(&pages[0])[0], [72.0, 72.0, 150.0, 20.85]);
    // An empty paragraph is a line.
    for (saved, name) in [(5.0, "grow"), (100.0, "shrink")] {
        let pages = TextBox { text: "<w:p/>".into(), size: (150.0, saved), ..Default::default() }.pages(&format!("h7_empty_{name}"));
        near(name, yellow(&pages[0])[0][3], if saved < 10.0 { 17.65 } else { 20.85 }, 0.6);
    }
}

#[test]
fn t03b_the_outlines_inner_half_is_no_room_for_the_text() {
    // (outline, the box's height, the text's left edge and baseline)
    for (line, high, x, y) in [(0.0, 57.8, 79.22, 85.94), (0.25, 58.05, 79.34, 86.06), (1.0, 58.8, 79.70, 86.42), (6.0, 63.8, 82.22, 88.94)] {
        let pages = TextBox { text: lines(4), line, ..Default::default() }.pages(&format!("h7_line_{}", emu(line)));
        near(&format!("outline {line}: height"), yellow(&pages[0])[0][3], high, 0.5);
        let got = at(&pages[0], "Box0");
        near(&format!("outline {line}: left"), got.0, x, 1.0);
        near(&format!("outline {line}: baseline"), got.1, y, 0.3);
    }
    // At the bottom and in the middle of a box that does not fit its text.
    for (anchor, line, y) in [("b", 0.0, 143.42), ("b", 6.0, 140.42), ("ctr", 0.0, 114.74), ("ctr", 6.0, 114.74)] {
        let body = format!(r#" anchor="{anchor}""#);
        let pages = TextBox { text: lines(2), size: (150.0, 90.0), fit: DOES_NOT_FIT, body: &body, line, ..Default::default() }.pages(&format!("h7_line_{anchor}_{}", emu(line)));
        near(&format!("{anchor}, outline {line}"), at(&pages[0], "Box0").1, y, 0.3);
    }
}

#[test]
fn t03c_other_shapes_and_places() {
    for (geometry, saved, text, high) in [("ellipse", 14.4, 4, 63.0), ("diamond", 200.0, 2, 133.5), ("roundRect", 120.0, 2, 45.2), ("roundRect", 14.4, 4, 60.2)] {
        let pages = TextBox { text: lines(text), size: (150.0, saved), geometry, text_box: false, ..Default::default() }.pages(&format!("h7_{geometry}_{text}"));
        near(geometry, yellow(&pages[0])[0][3], high, 0.6);
    }
    // Aligned on the page: by the fitted height.
    for (align, y) in [("top", 72.0), ("center", 366.6), ("bottom", 661.2)] {
        let v = format!(r#"<wp:positionV relativeFrom="margin"><wp:align>{align}</wp:align></wp:positionV>"#);
        let pages = TextBox { text: lines(4), wrap: r#"<wp:wrapSquare wrapText="bothSides"/>"#, position_v: Some(&v), ..Default::default() }.pages(&format!("h7_align_{align}"));
        same_box(align, yellow(&pages[0])[0], [72.0, y, 150.0, 58.8]);
    }
    // In the line.
    for (name, text, saved, high) in [("grow", 4, 15.0, 58.8), ("shrink", 1, 90.0, 20.85)] {
        let pages = TextBox { text: lines(text), size: (150.0, saved), inline: true, ..Default::default() }.pages(&format!("h7_inline_{name}"));
        same_box(name, yellow(&pages[0])[0], [72.0, 72.0, 150.0, high]);
    }
}

#[test]
fn t04_vml_fit_shape_to_text() {
    let vml = |text: &str, h: u32, fit: &str, inset: &str, shape_style: &str, id: u32| {
        format!(
            r##"<w:r><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml" id="s{id}" type="#_x0000_t202" path="m,l,21600r21600,l21600,xe" coordsize="21600,21600" style="position:absolute;margin-left:0;margin-top:0;width:150pt;height:{h}pt;z-index:{id};mso-position-horizontal-relative:text;mso-position-vertical-relative:text{shape_style}" fillcolor="#ffee99" strokecolor="#cc0000"><v:textbox style="{fit}"{inset}><w:txbxContent>{text}</w:txbxContent></v:textbox><w10:wrap xmlns:w10="urn:schemas-microsoft-com:office:word" type="topAndBottom"/></v:shape></w:pict></w:r>"##
        )
    };
    for (fit, first, second) in [("mso-fit-shape-to-text:t", 51.35, 20.6), ("mso-fit-shape-to-text:true", 51.35, 20.6), ("mso-fit-shape-to-text:f", 15.0, 120.0), ("", 15.0, 120.0)] {
        let name = fit.rsplit(':').next().unwrap_or_default();
        let pages = box_pages(&format!("h7_vml_grow_{name}"), &vml(&lines(4), 15, fit, r#" inset="0,0,0,0""#, "", 1));
        near(&format!("'{fit}': four lines without insets"), yellow(&pages[0])[0][3], first, 0.6);
        let pages = box_pages(&format!("h7_vml_shrink_{name}"), &vml(&lines(1), 120, fit, "", "", 1));
        near(&format!("'{fit}': one line"), yellow(&pages[0])[0][3], second, 0.6);
    }
    for (fit, high) in [("mso-fit-shape-to-text:t", 20.6), ("", 36.0)] {
        let pages = box_pages(&format!("h7_vml_one_line_{}", high as u32), &vml(&p(LONG, ""), 36, fit, "", ";mso-wrap-style:none", 1));
        let got = yellow(&pages[0])[0];
        near("width", got[2], 205.35, 1.0);
        near("height", got[3], high, 0.6);
    }
}

#[test]
fn t05_a_box_that_does_not_wrap_is_as_wide_as_its_text_whatever_its_autofit() {
    let natural = 205.6 - 15.4 + 1.0; // Word's width of `LONG` in Arial 11 with the outline, without insets.
    for (fit, high) in [(DOES_NOT_FIT, 36.0), (FITS, 13.65), ("", 36.0), ("<a:normAutofit/>", 36.0)] {
        let pages = TextBox { text: p(LONG, ""), size: (72.0, 36.0), y: 40.0, fit, body: ONE_LINE, wrap: OVER, insets: (0.0, 0.0), ..Default::default() }.pages(&format!("h7_tb06_{}", fit.len()));
        let got = yellow(&pages[0])[0];
        near(&format!("'{fit}': width"), got[2], natural, 1.5);
        near(&format!("'{fit}': height"), got[3], high, 0.6);
        let (first, last) = (at(&pages[0], "Long"), at(&pages[0], "width"));
        assert!((first.1 - last.1).abs() < 0.1, "'{fit}': the text is in one line");
    }
}

#[test]
fn t06_text_boxes_and_other_shapes_alike_wider_and_narrower() {
    for text_box in [true, false] {
        for (text, saved, wide) in [(LONG, 72.0, 205.6), ("Hi", 172.0, 25.8)] {
            let pages = TextBox { text: p(text, ""), size: (saved, 36.0), fit: DOES_NOT_FIT, body: ONE_LINE, wrap: OVER, text_box, ..Default::default() }.pages(&format!("h7_tb07_{text_box}_{}", text.len()));
            same_box(&format!("{text}, text box {text_box}"), yellow(&pages[0])[0], [72.0, 72.0, wide, 36.0]);
        }
    }
    let pages = TextBox { text: p(LONG, ""), size: (72.0, 36.0), body: ONE_LINE, inline: true, ..Default::default() }.pages("h7_one_line_inline");
    same_box("in the line", yellow(&pages[0])[0], [72.0, 72.0, 205.6, 20.85]);
}

#[test]
fn t06b_boxes_of_one_id_have_each_their_own_text() {
    let one = |text: &str, y: f32| TextBox { text: p(text, ""), size: (72.0, 36.0), y, body: ONE_LINE, wrap: OVER, ..Default::default() }.run();
    let pages = box_pages("h7_one_id", &(one("First", 60.0) + &one("Second", 120.0)));
    assert!(pages[0].find_word("First").is_some() && pages[0].find_word("Second").is_some());
    // A centred line is as long as the others.
    let centred = TextBox { text: p(LONG, r#"<w:jc w:val="center"/>"#), size: (72.0, 36.0), x: 200.0, body: ONE_LINE, wrap: OVER, ..Default::default() }.pages("h7_centred");
    near("centred: left", yellow(&centred[0])[0][0], 272.0, 0.6);
    near("centred: width", yellow(&centred[0])[0][2], 205.6, 1.0);
}

#[test]
fn t07_it_is_no_wider_than_the_column_wherever_it_is() {
    // The text's room and the insets are the column's 468 pt, wherever the box begins: it goes on over the margin, and the page's edge.
    for (x, inline, word) in [(0.0, false, 72.0), (100.0, false, 172.0), (-50.0, false, 22.0), (0.0, true, 72.0)] {
        let pages = TextBox { text: very_long(), size: (72.0, 36.0), x, body: ONE_LINE, wrap: OVER, inline, ..Default::default() }.pages(&format!("h7_cap_{x}_{inline}"));
        same_box(&format!("{x} pt right, inline {inline}"), yellow(&pages[0])[0], [word, 72.0, 469.0, 33.5]);
    }
    // One that is not wider than the column is as wide as its text past the right margin.
    let pages = TextBox { text: p(LONG, ""), size: (72.0, 36.0), x: 350.0, fit: DOES_NOT_FIT, body: ONE_LINE, wrap: OVER, ..Default::default() }.pages("h7_past_the_margin");
    same_box("past the margin", yellow(&pages[0])[0], [422.0, 72.0, 205.6, 36.0]);
}


// ============================================================================
// H7-3: the separators of the notes (T08-T12)
// ============================================================================

const SEPARATOR: &str = "<w:r><w:separator/></w:r>";
const CONTINUATION: &str = "<w:r><w:continuationSeparator/></w:r>";

fn para(inner: &str, ppr: &str) -> String {
    let ppr = if ppr.is_empty() { String::new() } else { format!("<w:pPr>{ppr}</w:pPr>") };
    format!("<w:p>{ppr}{inner}</w:p>")
}

struct Notes<'a> {
    /// `foot` or `end`.
    kind: &'a str,
    separator: String,
    continuation: String,
    /// The ids the settings name.
    named: &'a [i32],
    /// How many paragraphs the note has.
    paragraphs: usize,
    mode: u32,
    /// A line grid of 18 pt.
    grid: bool,
}

impl Notes<'_> {
    fn new(separator: String) -> Self {
        Notes { kind: "foot", separator, continuation: para(CONTINUATION, ""), named: &[-1, 0], paragraphs: 1, mode: 15, grid: false }
    }

    /// A document with the text before and after the one of the note's mark.
    fn docx(&self, before: &str, after: &str) -> Vec<u8> {
        let kind = self.kind;
        let body = format!(r#"{before}<w:p><w:r><w:t>Marked</w:t></w:r><w:r><w:{kind}noteReference w:id="1"/></w:r></w:p>{after}"#);
        let note: String = (0..self.paragraphs).map(|i| p(&format!("Note{i:02}"), "")).collect();
        let (separator, continuation) = (&self.separator, &self.continuation);
        let part = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{kind}notes xmlns:w="{W_NS}"><w:{kind}note w:type="separator" w:id="-1">{separator}</w:{kind}note><w:{kind}note w:type="continuationSeparator" w:id="0">{continuation}</w:{kind}note><w:{kind}note w:id="1">{note}</w:{kind}note></w:{kind}notes>"#
        );
        let named: String = self.named.iter().map(|id| format!(r#"<w:{kind}note w:id="{id}"/>"#)).collect();
        let settings = settings_compat(Some(self.mode), "");
        let settings = if named.is_empty() { settings } else { settings.replace("<w:compat>", &format!("<w:{kind}notePr>{named}</w:{kind}notePr><w:compat>")) };
        let path = format!("word/{kind}notes.xml");
        let rel = format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}notes");
        let content_type = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}notes+xml");
        let parts = [ExtraPart { path: &path, rel_placeholder: "", rel_type: &rel, content_type: &content_type, bytes: part.into_bytes() }];
        let section = if self.grid { LETTER_SECT.replace("</w:sectPr>", r#"<w:docGrid w:type="lines" w:linePitch="360"/></w:sectPr>"#) } else { LETTER_SECT.to_string() };
        build_docx_with(&body, &section, Some(&settings), Some(&font_styles("Arial", 22, "")), &parts)
    }
}

/// The lines across the page that are no text: left, top, width, thickness and colour.
fn rules(page: &PdfPage) -> Vec<(f32, f32, f32, f32, [u8; 3])> {
    let mut out: Vec<_> = page
        .boxes
        .iter()
        .filter(|b| b.rect.x1 - b.rect.x0 > 50.0 && b.rect.y1 - b.rect.y0 < 4.0)
        .filter_map(|b| b.fill.filter(|f| f[3] > 0).map(|f| (b.rect.x0, b.rect.y0, b.rect.x1 - b.rect.x0, b.rect.y1 - b.rect.y0, [f[0], f[1], f[2]])))
        .collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

#[test]
fn t08_t09_t10_separator_paragraphs_of_the_file() {
    // (the paragraphs, Word's line: left, top, width; none).
    let spacing = |before: u32, after: u32| format!(r#"<w:spacing w:before="{before}" w:after="{after}"/>"#);
    let cases: Vec<(&str, String, Option<(f32, f32, f32)>)> = vec![
        ("plain", para(SEPARATOR, ""), Some((72.02, 702.22, 144.02))),
        ("T08: 20 pt after it, 36 pt in", para(SEPARATOR, &(spacing(200, 400) + r#"<w:ind w:left="720"/>"#)), Some((108.02, 682.18, 144.02))),
        ("T09: an empty paragraph after it", para(SEPARATOR, "") + "<w:p/>", Some((72.02, 689.62, 144.02))),
        ("T10: an empty paragraph", "<w:p/>".into(), None),
        ("centred", para(SEPARATOR, r#"<w:jc w:val="center"/>"#), Some((234.05, 702.22, 144.02))),
        ("at the right", para(SEPARATOR, r#"<w:jc w:val="right"/>"#), Some((396.07, 702.22, 144.02))),
        ("in 108 pt", para(SEPARATOR, r#"<w:ind w:right="7200"/>"#), Some((72.02, 702.22, 108.0))),
        ("after text", para(&format!("<w:r><w:t>TXT</w:t></w:r>{SEPARATOR}<w:r><w:t>AFTER</w:t></w:r>"), ""), Some((92.78, 702.22, 144.02))),
        ("a line of 25 pt", para(SEPARATOR, r#"<w:spacing w:line="500" w:lineRule="exact"/>"#), Some((72.02, 699.58, 144.02))),
        ("a line across", para(CONTINUATION, ""), Some((72.02, 702.22, 468.07))),
        ("a line across between indents", para(CONTINUATION, r#"<w:ind w:left="720" w:right="1440"/>"#), Some((108.02, 702.22, 360.07))),
    ];
    for (k, (name, separator, want)) in cases.into_iter().enumerate() {
        let pages = export_pdf_pages(&Notes::new(separator).docx("", ""), &format!("h7_separator_{k}"));
        near(&format!("{name}: the note"), at(&pages[0], "Note00").1, 717.82, 0.3);
        let found = rules(&pages[0]);
        assert_eq!(found.len(), usize::from(want.is_some()), "{name}: {found:?}");
        if let Some((x, y, w)) = want {
            let (left, top, width, thick, color) = found[0];
            near(&format!("{name}: left"), left, x, 0.2);
            near(&format!("{name}: top"), top, y, 0.3);
            near(&format!("{name}: width"), width, w, 0.2);
            near(&format!("{name}: thickness"), thick, 0.6, 0.02);
            assert_eq!(color, BLACK, "{name}");
        }
    }
}

#[test]
fn t08b_separator_line_is_the_strike_of_its_run() {
    // (typeface, half points, Word's top and thickness of the line above a note of Arial 11).
    let cases = [("Arial", 8, 705.46, 0.24), ("Arial", 40, 698.14, 0.96), ("Arial", 96, 684.82, 2.4), ("Calibri", 22, 701.74, 0.72), ("Calibri", 40, 696.94, 1.32), ("Calibri", 96, 682.54, 3.12)];
    for (font, size, y, thick) in cases {
        let rpr = format!(r#"<w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/><w:sz w:val="{size}"/></w:rPr>"#);
        let separator = para(&format!("<w:r>{rpr}<w:separator/></w:r>"), &rpr);
        let pages = export_pdf_pages(&Notes::new(separator).docx("", ""), &format!("h7_separator_{font}_{size}"));
        let found = rules(&pages[0]);
        assert_eq!(found.len(), 1, "{font} {size}: {found:?}");
        near(&format!("{font} {size}: top"), found[0].1, y, 0.35);
        // (The page's drawing has no rule thinner than a device pixel, 0.32 pt in a PDF: `page_view`'s `Item::Rect`.)
        near(&format!("{font} {size}: thickness"), found[0].3, f32::max(thick, 0.32), 0.02);
    }
    let red = para(r#"<w:r><w:rPr><w:color w:val="FF0000"/></w:rPr><w:separator/></w:r>"#, "");
    let pages = export_pdf_pages(&Notes::new(red).docx("", ""), "h7_separator_red");
    assert_eq!(rules(&pages[0])[0].4, RED);
}

#[test]
fn t11_separator_the_settings_do_not_name_is_words_own() {
    for (k, separator) in ["<w:p/>".to_string(), para(SEPARATOR, r#"<w:spacing w:before="400" w:after="400"/>"#)].into_iter().enumerate() {
        let notes = Notes { named: &[], ..Notes::new(separator) };
        let pages = export_pdf_pages(&notes.docx("", ""), &format!("h7_unnamed_{k}"));
        let found = rules(&pages[0]);
        assert_eq!(found.len(), 1, "{found:?}");
        near("left", found[0].0, 72.02, 0.2);
        near("top", found[0].1, 702.22, 0.3);
        near("width", found[0].2, 144.02, 0.2);
    }
}

#[test]
fn t11b_endnotes_have_their_own_separators() {
    let end = |separator: String| Notes { kind: "end", ..Notes::new(separator) };
    // (Mode 15: the space before the first paragraph is left out.)
    let pages = export_pdf_pages(&end(para(SEPARATOR, r#"<w:spacing w:before="400"/><w:ind w:left="720"/>"#)).docx("", ""), "h7_end");
    let found = rules(&pages[0]);
    near("left", found[0].0, 108.02, 0.2);
    near("top", found[0].1, 92.18, 0.3);
    near("the note", at(&pages[0], "Note00").1, 107.66, 0.3);
    let pages = export_pdf_pages(&end("<w:p/>".into()).docx("", ""), "h7_end_empty");
    assert!(rules(&pages[0]).is_empty());
    near("the note under an empty separator", at(&pages[0], "Note00").1, 107.66, 0.3);
    // On the next page the separator for the notes that go on.
    let fill: String = (0..30).map(|i| p(&format!("L{i:02}"), "")).collect();
    let notes = Notes {
        continuation: para(CONTINUATION, r#"<w:spacing w:before="400"/><w:ind w:left="1440"/>"#),
        paragraphs: 40,
        ..end(para(SEPARATOR, r#"<w:ind w:left="720"/>"#))
    };
    let pages = export_pdf_pages(&notes.docx(&fill, ""), "h7_end_over");
    assert_eq!(pages.len(), 2);
    let (first, second) = (rules(&pages[0]), rules(&pages[1]));
    near("page 1: left", first[0].0, 108.02, 0.2);
    near("page 1: top", first[0].1, 471.67, 0.4);
    near("page 2: left", second[0].0, 144.02, 0.2);
    near("page 2: top", second[0].1, 79.46, 0.4);
    near("page 2: width", second[0].2, 396.07, 0.2);
    near("page 2: the first note", at(&pages[1], "Note19").1, 94.94, 0.4);
}

#[test]
fn t12_footnotes_that_go_on_are_under_the_same_separator() {
    // Word's PDF: 49 lines of the note on page 1, 11 on page 2, under the separator of the first page's kind both times.
    let fill: String = (0..60).map(|i| p(&format!("L{i:02}"), "")).collect();
    let notes = Notes { paragraphs: 60, ..Notes::new(para(SEPARATOR, r#"<w:ind w:left="720"/>"#)) };
    let pages = export_pdf_pages(&notes.docx("", &fill), "h7_foot_over");
    assert!(pages[0].find_word("Note48").is_some() && pages[0].find_word("Note49").is_none());
    for (page, top) in [(0, 95.06), (1, 575.71)] {
        let found = rules(&pages[page]);
        assert_eq!(found.len(), 1, "page {page}: {found:?}");
        near("left", found[0].0, 108.02, 0.2);
        near("top", found[0].1, top, 0.4);
        near("width", found[0].2, 144.02, 0.2);
    }
}

#[test]
fn t08c_space_before_a_separator_is_the_footnotes_and_in_the_older_modes_the_endnotes() {
    let fill: String = (0..60).map(|i| p(&format!("L{i:02}"), "")).collect();
    let separator = || para(SEPARATOR, r#"<w:spacing w:before="800" w:after="0"/>"#);
    for mode in [12, 15] {
        let docx = Notes { mode, ..Notes::new(separator()) }.docx("", &fill);
        let pages = export_pdf_pages(&docx, &format!("h7_foot_before_{mode}"));
        assert!(pages[0].find_word("L44").is_some() && pages[0].find_word("L45").is_none(), "mode {mode}: 40 pt, three lines of text, less on page 1");
        near("the line", rules(&pages[0])[0].1, 702.34, 0.3);
    }
    let fill: String = (0..30).map(|i| p(&format!("L{i:02}"), "")).collect();
    for (mode, line, note) in [(12, 511.63, 547.15), (15, 471.55, 507.19)] {
        let separator = para(SEPARATOR, r#"<w:spacing w:before="800" w:after="400"/>"#);
        let docx = Notes { kind: "end", mode, ..Notes::new(separator) }.docx(&fill, "");
        let pages = export_pdf_pages(&docx, &format!("h7_end_before_{mode}"));
        near(&format!("mode {mode}: the line"), rules(&pages[0])[0].1, line, 0.4);
        near(&format!("mode {mode}: the note"), at(&pages[0], "Note00").1, note, 0.4);
    }
}

#[test]
fn t12b_the_separators_lines_are_not_on_the_line_grid() {
    for mode in [12, 15] {
        let fill: String = (0..5).map(|i| p(&format!("L{i:02}"), "")).collect();
        let pages = export_pdf_pages(&Notes { kind: "end", mode, grid: true, ..Notes::new(para(SEPARATOR, "")) }.docx(&fill, ""), &format!("h7_end_grid_{mode}"));
        near(&format!("mode {mode}: the line"), rules(&pages[0])[0].1, 187.5, 0.4);
        near(&format!("mode {mode}: the note"), at(&pages[0], "Note00").1, 205.7, 0.4);
    }
}

// ============================================================================
// H7-4: paragraphs of one box of borders (T13-T15)
// ============================================================================

fn box_borders(space: u32, more: &str) -> String {
    let sides: String = ["top", "left", "bottom", "right"].iter().map(|n| format!(r#"<w:{n} w:val="single" w:sz="8" w:space="{space}" w:color="000000"/>"#)).collect();
    format!("<w:pBdr>{sides}{more}</w:pBdr>")
}

fn ind(left: u32, first: u32, hanging: u32, right: u32) -> String {
    format!(r#"<w:ind w:left="{left}" w:right="{right}"{}{}/>"#, if first > 0 { format!(r#" w:firstLine="{first}""#) } else { String::new() }, if hanging > 0 { format!(r#" w:hanging="{hanging}""#) } else { String::new() })
}

/// The baselines of the paragraphs `texts` (and of the one after them), in each mode.
fn bordered(tag: &str, modes: &[u32], paragraphs: &[(&str, String)], word: &[(&str, f32)]) {
    let body: String = paragraphs.iter().map(|(text, ppr)| p(text, ppr)).collect::<String>() + &p("end", "");
    for &mode in modes {
        let pages = pages_of(&format!("h7_{tag}_{mode}"), &body, Some(mode), "");
        for (text, y) in word {
            near(&format!("mode {mode}, {text}"), at(&pages[0], text).1, *y, 0.4);
        }
    }
}

#[test]
fn t13_a_box_of_borders_ends_where_the_next_ones_left_edge_is_another() {
    let of = |own: String| box_borders(1, "") + &own;
    let paragraphs = [("A0", of(String::new())), ("B0", of(ind(720, 360, 0, 0))), ("C0", of(ind(720, 0, 360, 0))), ("D0", of(ind(1440, 0, 0, 0))), ("E0", of(ind(720, 0, 0, 0)))];
    bordered("pbdr_edges", &[12, 15], &paragraphs, &[("A0", 84.38), ("B0", 101.06), ("C0", 117.62), ("D0", 134.30), ("E0", 150.98), ("end", 165.62)]);
}

#[test]
fn t14_a_hanging_indent_moves_the_left_edge_and_a_first_lines_does_not() {
    let of = |own: String| box_borders(1, "") + &own;
    // G1 and G2 are in one box, G3 (its hanging line begins at 18 pt) and G4, G6 and G7; G5 has another right edge.
    let paragraphs = [
        ("G1", of(ind(720, 360, 0, 0))),
        ("G2", of(ind(720, 0, 0, 0))),
        ("G3", of(ind(720, 0, 360, 0))),
        ("G4", of(ind(360, 0, 0, 0))),
        ("G5", of(ind(360, 0, 0, 360))),
        ("G6", of(ind(0, 360, 0, 0))),
        ("G7", of(String::new())),
    ];
    bordered("pbdr_hanging", &[12, 15], &paragraphs, &[("G1", 84.38), ("G2", 96.98), ("G3", 113.66), ("G4", 126.26), ("G5", 142.94), ("G6", 159.62), ("G7", 172.22), ("end", 186.86)]);
}

#[test]
fn t14b_indents_in_characters() {
    // As Word writes them: `w:leftChars` is where the first line of a hanging indent begins, `w:left` where the others do.
    let of = |own: &str| box_borders(1, "") + own;
    let paragraphs = [
        ("H1", of(r#"<w:ind w:leftChars="200" w:left="440"/>"#)),
        ("H2", of(r#"<w:ind w:leftChars="200" w:left="660" w:hangingChars="100" w:hanging="220"/>"#)),
        ("H3", of(r#"<w:ind w:leftChars="100" w:left="220"/>"#)),
        ("H4", of(r#"<w:ind w:leftChars="100" w:left="220" w:firstLineChars="100" w:firstLine="220"/>"#)),
    ];
    bordered("pbdr_chars", &[12, 15], &paragraphs, &[("H1", 84.38), ("H2", 96.98), ("H3", 113.66), ("H4", 126.26)]);
}

#[test]
fn t15_boxes_of_borders_that_were_right() {
    // The space to the text of 10 pt; a border between two paragraphs of one box, one of them shaded; a table's cell.
    let wide = |own: String| box_borders(10, "") + &own;
    bordered("pbdr_space", &[15], &[("S1", wide(String::new())), ("S2", wide(ind(720, 0, 0, 0))), ("S3", wide(String::new()))], &[("S1", 93.38), ("S2", 128.06), ("S3", 162.62), ("end", 186.26)]);
    let between = box_borders(1, r#"<w:between w:val="single" w:sz="8" w:space="4" w:color="FF0000"/>"#);
    let shaded = format!(r#"{between}<w:shd w:val="clear" w:color="auto" w:fill="DDDDFF"/>"#);
    bordered("pbdr_between", &[15], &[("T1", between.clone()), ("T2", shaded), ("T3", between)], &[("T1", 84.38), ("T2", 105.98), ("T3", 127.70), ("end", 142.34)]);
    let of = |text: &str, own: String| p(text, &(box_borders(1, "") + &own));
    let cell = of("U1", ind(360, 0, 0, 0)) + &of("U2", ind(720, 0, 360, 0)) + &of("U3", ind(720, 0, 0, 0));
    let body = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="3000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{cell}</w:tc></w:tr></w:tbl>{}"#, p("end", ""));
    let pages = pages_of("h7_pbdr_cell", &body, Some(15), "");
    for (text, y) in [("U1", 84.38), ("U2", 96.98), ("U3", 113.66), ("end", 128.30)] {
        near(text, at(&pages[0], text).1, y, 0.4);
    }
}


// ============================================================================
// H7-5: the borders of a table style's parts (T16, T17)
// ============================================================================

#[test]
fn t16_inside_borders_of_the_first_row_and_of_a_band() {
    let parts = part("firstRow", &edge("insideV", RED), "") + &part("band1Horz", &edge("insideH", GREEN).replace(r#"w:sz="24""#, r#"w:sz="16""#), "");
    let body = table(5, 3, &["firstRow", "HBand"], "", "", &|_, _| String::new()) + &p("end", "");
    let pages = pages_of("h7_ts03", &body, Some(15), &table_style(&parts, (2, 1)));
    assert_eq!(border_map(&pages[0], 5, 3), "... .RR. ... .... GGG .... ... .... ... .... ...");
}

#[test]
fn t16b_each_part_has_its_borders_round_it_and_its_inside_ones_in_it() {
    // (parts, look, rows and columns of a band, Word's map without borders of the table's own, the same with black ones).
    type Case = (&'static str, String, &'static [&'static str], (u32, u32), &'static str, &'static str);
    let red = |names: &[&str]| names.iter().map(|n| edge(n, RED)).collect::<String>();
    let green = |names: &[&str]| names.iter().map(|n| edge(n, GREEN)).collect::<String>();
    // (`w:tcBorders` has its elements in the order top, start, bottom, end, insideH, insideV.)
    let cases: [Case; 14] = [
        ("first row's inside down", part("firstRow", &red(&["insideV"]), ""), &["firstRow"], (1, 1), ".... .RRR. .... ..... .... ..... .... ..... .... ..... ....", "kkkk kRRRk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk"),
        ("first row's ends", part("firstRow", &red(&["left", "right"]), ""), &["firstRow"], (1, 1), ".... R...R .... ..... .... ..... .... ..... .... ..... ....", "kkkk RkkkR kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk"),
        ("first row's top and bottom", part("firstRow", &red(&["top", "bottom"]), ""), &["firstRow"], (1, 1), "RRRR ..... RRRR ..... .... ..... .... ..... .... ..... ....", "RRRR kkkkk RRRR kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk"),
        ("first column's inside across", part("firstCol", &red(&["insideH"]), ""), &["firstColumn"], (1, 1), ".... ..... R... ..... R... ..... R... ..... R... ..... ....", "kkkk kkkkk Rkkk kkkkk Rkkk kkkkk Rkkk kkkkk Rkkk kkkkk kkkk"),
        ("first column's top and bottom", part("firstCol", &red(&["top", "bottom"]), ""), &["firstColumn"], (1, 1), "R... ..... .... ..... .... ..... .... ..... .... ..... R...", "Rkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk Rkkk"),
        ("last column's left and inside across", part("lastCol", &red(&["left", "insideH"]), ""), &["lastColumn"], (1, 1), ".... ...R. ...R ...R. ...R ...R. ...R ...R. ...R ...R. ....", "kkkk kkkRk kkkR kkkRk kkkR kkkRk kkkR kkkRk kkkR kkkRk kkkk"),
        ("last row's top and inside down", part("lastRow", &red(&["top", "insideV"]), ""), &["lastRow"], (1, 1), ".... ..... .... ..... .... ..... .... ..... RRRR .RRR. ....", "kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk RRRR kRRRk kkkk"),
        // Bands of two rows: the table ends in the middle of the last one, whose inside border is at the table's foot.
        ("a band's inside across", part("band1Horz", &red(&["insideH"]), ""), &["HBand"], (2, 1), ".... ..... RRRR ..... .... ..... .... ..... .... ..... RRRR", "kkkk kkkkk RRRR kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk RRRR"),
        ("a band's top and bottom", part("band1Horz", &red(&["top", "bottom"]), ""), &["HBand"], (2, 1), "RRRR ..... .... ..... RRRR ..... .... ..... RRRR ..... ....", "RRRR kkkkk kkkk kkkkk RRRR kkkkk kkkk kkkkk RRRR kkkkk kkkk"),
        ("a band's inside both ways", part("band1Horz", &(red(&["insideH"]) + &green(&["insideV"])), ""), &["HBand"], (2, 1), ".... .GGG. RRRR .GGG. .... ..... .... ..... .... .GGG. RRRR", "kkkk kGGGk RRRR kGGGk kkkk kkkkk kkkk kkkkk kkkk kGGGk RRRR"),
        ("a band of columns' ends", part("band1Vert", &red(&["left", "right"]), ""), &["VBand"], (1, 2), ".... R.R.. .... R.R.. .... R.R.. .... R.R.. .... R.R.. ....", "kkkk RkRkk kkkk RkRkk kkkk RkRkk kkkk RkRkk kkkk RkRkk kkkk"),
        // Its inside border down is not drawn, the one across is.
        ("a band of columns' inside both ways", part("band1Vert", &(green(&["insideH"]) + &red(&["insideV"])), ""), &["VBand"], (1, 2), ".... ..... GG.. ..... GG.. ..... GG.. ..... GG.. ..... ....", "kkkk kkkkk GGkk kkkkk GGkk kkkkk GGkk kkkkk GGkk kkkkk kkkk"),
        (
            "the first row over the first column",
            part("firstRow", &red(&["bottom", "insideV"]), "") + &part("firstCol", &green(&["right", "insideH"]), ""),
            &["firstRow", "firstColumn"],
            (1, 1),
            ".... .RRR. RRRR .G... G... .G... G... .G... G... .G... ....",
            "kkkk kRRRk RRRR kGkkk Gkkk kGkkk Gkkk kGkkk Gkkk kGkkk kkkk",
        ),
        // Word draws none of the borders of a part for the whole table.
        ("the whole table", part("wholeTable", &(red(&["top", "left", "insideH"]) + &green(&["insideV"])), ""), &[], (1, 1), ".... ..... .... ..... .... ..... .... ..... .... ..... ....", "kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk"),
    ];
    let mut wrong = Vec::new();
    for (k, (name, parts, look, bands, bare, ruled)) in cases.iter().enumerate() {
        for (borders, want) in [(String::new(), bare), (grid_borders(), ruled)] {
            let body = table(5, 4, look, &borders, "", &|_, _| String::new()) + &p("end", "");
            let pages = pages_of(&format!("h7_parts_{k}_{}", borders.is_empty()), &body, Some(15), &table_style(parts, *bands));
            let got = border_map(&pages[0], 5, 4);
            if got != **want {
                wrong.push(format!("{name}:\n  {got}\n  {want} (Word)"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn t17_nil_in_a_part_takes_the_tables_border_away() {
    let parts = part("firstRow", &nil("insideV"), "") + &part("nwCell", "", r#"<w:shd w:val="clear" w:color="auto" w:fill="FFCC00"/>"#);
    let body = table(5, 4, &["firstRow", "firstColumn"], &grid_borders(), "", &|_, _| String::new()) + &p("end", "");
    let pages = pages_of("h7_ts09", &body, Some(15), &table_style(&parts, (1, 1)));
    assert_eq!(border_map(&pages[0], 5, 4), "kkkk k...k kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk kkkkk kkkk");
    let yellow: Vec<_> = pages[0].boxes.iter().filter(|b| b.fill.is_some_and(|[r, g, b, a]| a > 0 && r == 0xff && g == 0xcc && b == 0)).collect();
    assert!(!yellow.is_empty() && yellow.iter().all(|b| b.rect.x1 < 150.0 && b.rect.y1 < 90.0), "the corner cell's shading, and only its: {yellow:?}");
}

#[test]
fn t17b_a_cells_own_border_is_over_its_parts() {
    let parts = part("firstRow", &(edge("bottom", RED) + &edge("insideV", RED)), "");
    // c01 says it has no left border, c02 a green bottom one.
    let cell = |r: usize, c: usize| match (r, c) {
        (0, 1) => format!("<w:tcBorders>{}</w:tcBorders>", nil("left")),
        (0, 2) => format!("<w:tcBorders>{}</w:tcBorders>", edge("bottom", GREEN)),
        _ => String::new(),
    };
    let body = table(3, 4, &["firstRow"], "", "", &cell) + &p("end", "");
    let pages = pages_of("h7_own_over_part", &body, Some(15), &table_style(&parts, (1, 1)));
    let map = border_map(&pages[0], 3, 4);
    assert!(map.starts_with("...."), "{map}");
    assert_eq!(map.split(' ').nth(2), Some("RRGR"), "{map}");
    assert_eq!(map.split(' ').nth(1).map(|d| &d[2..]), Some("RR."), "{map}");
}


// ============================================================================
// H7-6: the cell properties of a table style's parts (T18, T19)
// ============================================================================

fn margins(sides: &[(&str, u32)]) -> String {
    format!("<w:tcMar>{}</w:tcMar>", sides.iter().map(|(side, w)| format!(r#"<w:{side} w:w="{w}" w:type="dxa"/>"#)).collect::<String>())
}

fn v_align(to: &str) -> String {
    format!(r#"<w:vAlign w:val="{to}"/>"#)
}

fn row_height(twips: u32, rule: &str) -> String {
    format!(r#"<w:trPr><w:trHeight w:val="{twips}" w:hRule="{rule}"/></w:trPr>"#)
}

#[test]
fn t18_margins_and_alignment_of_the_first_and_the_last_row() {
    let parts = part("firstRow", "", &(margins(&[("top", 200), ("left", 400), ("bottom", 200)]) + &v_align("center"))) + &part("lastRow", "", &v_align("bottom"));
    let body = table(3, 2, &["firstRow", "lastRow"], "", &row_height(1000, "exact"), &|_, _| String::new()) + &p("end", "");
    let pages = pages_of("h7_ts02", &body, Some(15), &table_style(&parts, (1, 1)));
    near("row 0: left", at(&pages[0], "c00").0, 92.06, 1.0);
    // (The design has the tops of the letters' boxes, 95.99, 132.35 and 219.71: these are the baselines of the same PDF.)
    for (text, y) in [("c00", 105.98), ("c01", 105.98), ("c10", 142.34), ("c20", 229.70)] {
        near(text, at(&pages[0], text).1, y, 0.4);
    }
}

#[test]
fn t18b_a_parts_margins_are_the_rows_and_below_mode_15_its_alignment_too() {
    // A table of 4 × 4 cells, rows of 40 pt at least. Where the text of each row (and, for the alignment, of each column) is moved by a part's `left` of 30 pt, `top` of 15 pt and
    // `vAlign` bottom: Windows Word's PDFs of 2026-12-16.
    let all: &[usize] = &[0, 1, 2, 3];
    // (part, look, the rows its margins are in, the columns its alignment is in from mode 15; in the older modes all of them)
    let cases: [(&str, &[&str], &[usize], &[usize]); 8] = [
        ("firstRow", &["firstRow"], &[0], all),
        ("lastRow", &["lastRow"], &[3], all),
        ("firstCol", &["firstColumn"], all, &[0]),
        ("lastCol", &["lastColumn"], all, &[3]),
        ("band1Horz", &["HBand"], &[0, 2], all),
        ("band2Vert", &["VBand"], all, &[1, 3]),
        ("nwCell", &["firstRow", "firstColumn"], &[0], &[0]),
        ("wholeTable", &[], &[], &[]),
    ];
    let row = row_height(800, "atLeast");
    let lay = |kind: &str, look: &[&str], mode: u32, property: &str, tag: &str| {
        let body = table(4, 4, look, &grid_borders(), &row, &|_, _| String::new()) + &p("end", "");
        let pages = calibri_pages_of(&format!("h7_part_{kind}_{tag}_{mode}"), &body, Some(mode), &table_style(&part(kind, "", property), (1, 1)));
        (0..4).map(|r| (0..4).map(|c| at(&pages[0], &format!("c{r}{c}"))).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    for mode in [12, 15] {
        let plain = lay("firstRow", &["firstRow"], mode, "", "plain");
        near("plain: left", plain[0][0].0, if mode == 12 { 72.02 } else { 77.90 }, 1.0);
        near("plain: baseline", plain[0][0].1, 83.42, 0.4);
        for (kind, look, rows, cols) in cases {
            // The table is set by its first cell's margin in the older modes.
            let shift = if mode == 12 && rows.contains(&0) { -24.6 } else { 0.0 };
            let got = lay(kind, look, mode, &margins(&[("left", 600)]), "left");
            for r in 0..4 {
                for c in 0..4 {
                    near(&format!("mode {mode}, {kind}'s left, c{r}{c}"), got[r][c].0 - plain[r][c].0, shift + if rows.contains(&r) { 24.6 } else { 0.0 }, 0.15);
                }
            }
            let got = lay(kind, look, mode, &margins(&[("top", 300)]), "top");
            let mut lower = 0.0;
            for r in 0..4 {
                if rows.contains(&r) {
                    lower += 15.0;
                }
                for c in 0..4 {
                    near(&format!("mode {mode}, {kind}'s top, c{r}{c}"), got[r][c].1 - plain[r][c].1, lower, 0.2);
                }
            }
            let got = lay(kind, look, mode, &v_align("bottom"), "bottom");
            for r in 0..4 {
                for c in 0..4 {
                    let moved = rows.contains(&r) && (mode == 12 || cols.contains(&c));
                    near(&format!("mode {mode}, {kind}'s vAlign, c{r}{c}"), got[r][c].1 - plain[r][c].1, if moved { 26.6 } else { 0.0 }, 0.3);
                }
            }
        }
        // Word takes no direction from a part.
        let got = lay("firstRow", &["firstRow"], mode, r#"<w:textDirection w:val="tbRl"/>"#, "down");
        assert!(got.iter().flatten().zip(plain.iter().flatten()).all(|(a, b)| (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05), "mode {mode}: {got:?}");
    }
}

#[test]
fn t19_a_cells_own_properties_are_over_the_parts_and_the_later_part_over_the_earlier() {
    // The first row's margins are over the first column's, in all of row 0; c02 has margins and an alignment of its own, c20 an alignment.
    let parts = [
        part("firstRow", "", &(margins(&[("top", 200), ("left", 400), ("bottom", 200)]) + &v_align("center"))),
        part("firstCol", "", &(margins(&[("left", 600)]) + &v_align("bottom"))),
        part("lastRow", "", &(r#"<w:textDirection w:val="btLr"/>"#.to_string() + &v_align("bottom"))),
        part("lastCol", "", "<w:noWrap/>"),
    ]
    .concat();
    let own = |r: usize, c: usize| match (r, c) {
        (0, 2) => margins(&[("top", 0), ("left", 0)]) + &v_align("top"),
        (2, 0) => v_align("top"),
        _ => String::new(),
    };
    let body = table(4, 4, &["firstRow", "lastRow", "firstColumn", "lastColumn"], &grid_borders(), &row_height(1000, "atLeast"), &own) + &p("end", "");
    let word_12: [[(f32, f32); 4]; 4] = [
        [(72.02, 111.74), (147.02, 111.74), (202.61, 93.50), (297.05, 111.74)],
        [(81.98, 191.06), (156.98, 191.06), (232.01, 191.06), (307.01, 191.06)],
        [(81.98, 205.46), (156.98, 242.06), (232.01, 242.06), (307.01, 242.06)],
        [(81.98, 293.09), (156.98, 293.09), (232.01, 293.09), (307.01, 293.09)],
    ];
    let word_15: [[(f32, f32); 4]; 4] = [
        [(92.54, 111.74), (167.54, 111.74), (223.01, 93.50), (317.57, 111.74)],
        [(102.50, 191.06), (177.50, 154.46), (252.53, 154.46), (327.55, 154.46)],
        [(102.50, 205.46), (177.50, 205.46), (252.53, 205.46), (327.55, 205.46)],
        [(102.50, 293.09), (177.50, 293.09), (252.53, 293.09), (327.55, 293.09)],
    ];
    for (mode, word) in [(12, word_12), (15, word_15)] {
        let pages = calibri_pages_of(&format!("h7_own_over_parts_{mode}"), &body, Some(mode), &table_style(&parts, (1, 1)));
        for (r, row) in word.iter().enumerate() {
            for (c, &(x, y)) in row.iter().enumerate() {
                let got = at(&pages[0], &format!("c{r}{c}"));
                near(&format!("mode {mode}, c{r}{c}: left"), got.0, x, 1.0);
                near(&format!("mode {mode}, c{r}{c}: baseline"), got.1, y, 0.4);
            }
        }
    }
}

#[test]
fn t19b_the_styles_own_cell_properties() {
    let style = table_style("", (1, 1)).replace("</w:tblPr></w:style>", &format!("</w:tblPr><w:tcPr>{}{}</w:tcPr></w:style>", margins(&[("top", 200), ("left", 400)]), v_align("bottom")));
    // (`NORMAL_TABLE` ends in the same way: its own cells are not in use.)
    let body = table(3, 3, &[], &grid_borders(), "", &|_, _| String::new()) + &p("end", "");
    let pages = calibri_pages_of("h7_style_cells", &body, Some(15), &style);
    for (r, y) in [93.50, 117.86, 142.34].into_iter().enumerate() {
        for (c, x) in [92.54, 167.54, 242.57].into_iter().enumerate() {
            let got = at(&pages[0], &format!("c{r}{c}"));
            near(&format!("c{r}{c}: left"), got.0, x, 1.0);
            near(&format!("c{r}{c}: baseline"), got.1, y, 0.4);
        }
    }
}

#[test]
fn t19c_of_the_parts_in_a_row_the_last_cells_margins_are_the_rows() {
    // (parts and their `left`, look; the text of the first cell of each row, from mode 15)
    let all: &[&str] = &["firstRow", "lastRow", "firstColumn", "lastColumn"];
    let cases: [(&str, &[(&str, u32)], &[&str], [f32; 4]); 4] = [
        ("bands", &[("band1Vert", 400), ("band2Vert", 600), ("band1Horz", 200)], &["HBand", "VBand"], [102.50; 4]),
        ("edges", &[("firstRow", 400), ("lastCol", 600), ("lastRow", 200), ("firstCol", 300)], all, [92.54, 102.50, 102.50, 82.58]),
        ("corners", &[("firstRow", 400), ("nwCell", 600), ("neCell", 800), ("swCell", 200)], all, [112.58, 77.90, 77.90, 82.58]),
        ("one_corner", &[("firstRow", 400), ("nwCell", 600)], all, [92.54, 77.90, 77.90, 77.90]),
    ];
    for (name, parts, look, word) in cases {
        let parts: String = parts.iter().map(|(kind, left)| part(kind, "", &margins(&[("left", *left)]))).collect();
        let body = table(4, 4, look, &grid_borders(), &row_height(800, "atLeast"), &|_, _| String::new()) + &p("end", "");
        let pages = calibri_pages_of(&format!("h7_row_of_parts_{name}"), &body, Some(15), &table_style(&parts, (1, 1)));
        for (r, x) in word.into_iter().enumerate() {
            near(&format!("{name}, row {r}"), at(&pages[0], &format!("c{r}0")).0, x, 1.0);
        }
    }
    let parts = part("band1Vert", "", &margins(&[("top", 400)])) + &part("band2Vert", "", &margins(&[("top", 200)]));
    let body = table(4, 4, &["HBand", "VBand"], &grid_borders(), &row_height(800, "atLeast"), &|_, _| String::new()) + &p("end", "");
    let pages = calibri_pages_of("h7_row_of_parts_top", &body, Some(15), &table_style(&parts, (1, 1)));
    for (r, y) in [93.50, 144.50, 195.50, 246.53].into_iter().enumerate() {
        near(&format!("top, row {r}"), at(&pages[0], &format!("c{r}1")).1, y, 0.5);
    }
}

// ============================================================================
// H7-7: one top and one bottom margin for the cells of a row (T20)
// ============================================================================

#[test]
fn t20_cells_of_a_row_have_the_widest_margins_of_it() {
    let row = |cells: [(&str, String); 3], height: &str| {
        let cells: String = cells.iter().map(|(text, own)| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/>{own}</w:tcPr>{}</w:tc>"#, p(text, ""))).collect();
        format!("<w:tr>{height}{cells}</w:tr>")
    };
    let table = |rows: &[String]| {
        let grid = r#"<w:gridCol w:w="1500"/>"#.repeat(3);
        format!(r#"<w:tbl><w:tblPr><w:tblStyle w:val="TS"/><w:tblW w:w="4500" w:type="dxa"/><w:tblBorders>{}</w:tblBorders></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{}</w:tbl>{}"#, grid_borders(), rows.concat(), p("-", ""))
    };
    let plain = |texts: [&'static str; 3]| row(texts.map(|t| (t, String::new())), "");
    let (none, top) = (String::new, |w: u32| margins(&[("top", w)]));
    let body = [
        table(&[row([("A0", top(200)), ("A1", top(0)), ("A2", top(400))], ""), plain(["A3", "A4", "A5"])]),
        table(&[row([("B0", top(400) + &v_align("bottom")), ("B1", v_align("bottom")), ("B2", v_align("center"))], &row_height(1200, "atLeast"))]),
        table(&[row([("C0", top(400)), ("C1", v_align("bottom")), ("C2", v_align("center"))], &row_height(1000, "exact"))]),
        table(&[row([("D0", margins(&[("bottom", 400)])), ("D1", v_align("bottom")), ("D2", margins(&[("bottom", 100)]) + &v_align("bottom"))], "")]),
        // A cell that goes on from the row above counts too.
        table(&[
            row([("E0", r#"<w:vMerge w:val="restart"/>"#.to_string() + &top(500)), ("E1", none()), ("E2", none())], ""),
            row([("", "<w:vMerge/>".to_string() + &top(500)), ("E4", none()), ("E5", none())], ""),
            plain(["E6", "E7", "E8"]),
        ]),
        table(&[plain(["F0", "F1", "F2"]), row([("F3", top(300)), ("F4", none()), ("F5", none())], ""), plain(["F6", "F7", "F8"])]),
    ]
    .concat();
    let word: &[(&[&str], f32)] = &[
        (&["A0", "A1", "A2"], 103.46),
        (&["A3", "A4", "A5"], 117.86),
        (&["B0", "B1"], 213.26),
        (&["B2"], 189.98),
        (&["C0"], 262.13),
        (&["C1"], 277.73),
        (&["C2"], 269.93),
        (&["D0", "D1", "D2"], 306.65),
        (&["E0", "E1", "E2"], 380.45),
        (&["E4", "E5"], 419.95),
        (&["E6", "E7", "E8"], 434.35),
        (&["F0", "F1", "F2"], 463.15),
        (&["F3", "F4", "F5"], 492.67),
        (&["F6", "F7", "F8"], 507.07),
    ];
    for mode in [12, 15] {
        let pages = calibri_pages_of(&format!("h7_row_margins_{mode}"), &body, Some(mode), &table_style("", (1, 1)));
        for (texts, y) in word {
            for text in *texts {
                near(&format!("mode {mode}, {text}"), at(&pages[0], text).1, *y, 0.5);
            }
        }
    }
}

// ============================================================================
// H7-8: a table that says no indent (T21)
// ============================================================================

#[test]
fn t20b_the_tables_bottom_border_is_under_the_last_rows_text() {
    // Rows of 50 pt, the same height or more; the middle and the foot of the last one are over the border. (Windows Word's PDFs of 2026-12-16: the border's width, and half of it.)
    let mut body = String::new();
    for rule in ["atLeast", "exact"] {
        let name = if rule == "exact" { ["C", "D"] } else { ["A", "B"] };
        let rows: String = name
            .iter()
            .map(|r| {
                let cells: String = ["top", "center", "bottom"].iter().map(|v| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/>{}</w:tcPr>{}</w:tc>"#, v_align(v), p(&format!("{r}{}", &v[..1]), ""))).collect();
                format!("<w:tr>{}{cells}</w:tr>", row_height(1000, rule))
            })
            .collect();
        let borders = grid_borders().replace(r#"w:sz="8""#, r#"w:sz="48""#);
        body.push_str(&format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4500" w:type="dxa"/><w:tblBorders>{borders}</w:tblBorders></w:tblPr><w:tblGrid>{}</w:tblGrid>{rows}</w:tbl>{}"#, r#"<w:gridCol w:w="1500"/>"#.repeat(3), p("-", "")));
    }
    let pages = pages_of("h7_foot", &body, Some(15), "");
    for (text, y) in [("Bc", 163.0), ("Bb", 181.7), ("Dc", 284.7), ("Db", 300.4)] {
        near(text, at(&pages[0], text).1, y, 0.4);
    }
}

#[test]
fn t21_table_without_an_indent_before_mode_15() {
    // Five tables: plain, an indent of 15 pt, a left margin of 15 pt, none, centred. (the styles, the modes, Word's left edge of each table's text)
    let no_indent = NORMAL_TABLE.replace(r#"<w:tblInd w:w="0" w:type="dxa"/>"#, "");
    let older: &[Option<u32>] = &[None, Some(12), Some(14)];
    let newer: &[Option<u32>] = &[Some(15)];
    let cases: [(&str, &str, &[Option<u32>], [f32; 5]); 6] = [
        ("the Normal Table", NORMAL_TABLE, older, [72.02, 87.02, 72.02, 72.02, 198.89]),
        ("the Normal Table without an indent", &no_indent, older, [72.02, 87.02, 72.02, 72.02, 198.89]),
        ("no table style", "", older, [72.50, 87.02, 87.02, 72.50, 194.09]),
        ("the Normal Table", NORMAL_TABLE, newer, [77.90, 92.90, 87.50, 72.98, 198.89]),
        ("the Normal Table without an indent", &no_indent, newer, [77.90, 92.90, 87.50, 72.98, 198.89]),
        ("no table style", "", newer, [72.98, 87.98, 87.50, 72.98, 194.09]),
    ];
    let left = |w: u32| format!(r#"<w:tblCellMar><w:left w:w="{w}" w:type="dxa"/></w:tblCellMar>"#);
    let said = [(String::new(), String::new()), (r#"<w:tblInd w:w="300" w:type="dxa"/>"#.into(), String::new()), (String::new(), left(300)), (String::new(), left(0)), (r#"<w:jc w:val="center"/>"#.into(), String::new())];
    let mut body = String::new();
    for (k, (own, cells)) in said.iter().enumerate() {
        let grid = r#"<w:gridCol w:w="1500"/>"#.repeat(3);
        let row: String = (0..3).map(|c| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>{}</w:tc>"#, p(&format!("H{k}0{c}"), ""))).collect();
        body.push_str(&format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4500" w:type="dxa"/>{own}<w:tblBorders>{}</w:tblBorders>{cells}</w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{row}</w:tr></w:tbl>{}"#, grid_borders(), p("-", "")));
    }
    for (name, styles, modes, word) in cases {
        for mode in modes {
            let pages = calibri_pages_of(&format!("h7_indent_{}_{}", name.replace(' ', "_"), mode.unwrap_or(0)), &body, *mode, styles);
            for (k, x) in word.into_iter().enumerate() {
                near(&format!("{name}, mode {mode:?}, table {k}"), at(&pages[0], &format!("H{k}00")).0, x, 0.3);
            }
        }
    }
}
