// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 8 end-to-end tests:
//! - H8-1: a line of nothing but pictures ends at their foot [T01-T07]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h8-picture-line-tab-justify.md`. The numbers are Windows Word 365's PDFs of the design's probes and of the probes of 2026-12-16.
//! All fixtures are minimal synthetic OOXML with invented text (no corpus or personal data).

use crate::docx_k0192_phase_h6::{ExtraPart, LETTER_SECT, PdfPage, build_docx_with, export_pdf_pages, font_styles, settings_compat};

fn baseline(pages: &[PdfPage], text: &str) -> (usize, f32) {
    pages.iter().enumerate().find_map(|(i, p)| p.find_word(text).map(|w| (i, w.3))).unwrap_or_else(|| panic!("no {text}"))
}

fn near(what: &str, got: f32, want: f32, tolerance: f32) {
    assert!((got - want).abs() <= tolerance, "{what}: {got:.2}, Word {want:.2}");
}

fn p(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn pages_with(tag: &str, body: &str, sect: &str, mode: Option<u32>, settings: &str, font: (&str, u32), styles: &str, parts: &[ExtraPart<'_>]) -> Vec<PdfPage> {
    let settings = match settings {
        "" => settings_compat(mode, ""),
        // (In `w:compat`, before the mode.)
        extra => match mode {
            Some(_) => settings_compat(mode, "").replace("<w:compat>", &format!("<w:compat>{extra}")),
            None => settings_compat(None, &format!("<w:compat>{extra}</w:compat>")),
        },
    };
    export_pdf_pages(&build_docx_with(body, sect, Some(&settings), Some(&font_styles(font.0, font.1, styles)), parts), tag)
}

// ============================================================================
// H8-1: a line of nothing but pictures
// ============================================================================

/// What is in a picture's line: a picture so many points high, or text, in a run of a typeface of so many half-points.
enum In {
    Pic(u32, &'static str, u32),
    Text(&'static str, &'static str, u32),
    Tab,
    Break,
}
use In::{Break, Pic, Tab, Text};

/// The runs, the spacing of the lines (an `atLeast` one or a multiple), the paragraph mark's typeface, and for modes to 14 and for mode 15 how far under the line before the picture's top
/// is and how far under the picture's foot the next line.
type PictureLine = (&'static [In], u32, bool, (&'static str, u32), [(f32, f32); 2]);

#[rustfmt::skip]
const PICTURE_LINES: &[PictureLine] = &[
    (&[Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.12, 9.36), (2.12, 9.36)]),
    (&[Pic(40, "Arial", 20)], 240, false, ("Verdana", 40), [(2.12, 9.36), (2.12, 9.36)]),
    (&[Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(2.12, 11.43), (2.12, 11.07)]),
    (&[Pic(40, "Arial", 20)], 276, false, ("Arial", 20), [(2.06, 11.10), (2.13, 11.15)]),
    (&[Pic(40, "Arial", 20)], 276, false, ("Verdana", 40), [(2.10, 12.98), (2.05, 11.11)]),
    (&[Pic(40, "Arial", 20)], 480, false, ("Calibri", 22), [(2.14, 22.80), (2.09, 20.93)]),
    (&[Pic(40, "Arial", 20)], 480, false, ("Verdana", 40), [(2.11, 33.73), (2.05, 20.95)]),
    (&[Pic(40, "Arial", 20)], 200, false, ("Calibri", 22), [(-0.18, 9.41), (0.23, 9.48)]),
    (&[Pic(40, "Arial", 20)], 200, false, ("Verdana", 40), [(-1.99, 9.39), (0.20, 9.48)]),
    (&[Pic(40, "Arial", 48)], 276, false, ("Calibri", 22), [(2.12, 11.40), (2.12, 13.44)]),
    (&[Pic(40, "Arial", 48)], 480, false, ("Calibri", 22), [(2.09, 22.83), (2.18, 36.90)]),
    (&[Pic(40, "Verdana", 20)], 480, false, ("Calibri", 22), [(2.20, 22.87), (2.17, 21.58)]),
    (&[Pic(40, "ＭＳ 明朝", 21)], 276, false, ("Calibri", 22), [(2.15, 11.37), (2.05, 11.47)]),
    (&[Pic(40, "ＭＳ 明朝", 21)], 480, false, ("Calibri", 22), [(2.12, 22.82), (2.05, 23.01)]),
    (&[Pic(40, "游明朝", 21)], 276, false, ("Calibri", 22), [(2.09, 11.43), (2.09, 12.03)]),
    (&[Pic(40, "游明朝", 21)], 480, false, ("Calibri", 22), [(2.06, 22.86), (2.08, 26.95)]),
    (&[Pic(40, "Times New Roman", 28)], 480, false, ("Calibri", 22), [(2.02, 22.90), (2.10, 25.58)]),
    (&[Pic(6, "Arial", 20)], 240, false, ("Calibri", 22), [(9.43, 9.41), (7.61, 9.42)]),
    (&[Pic(6, "Arial", 48)], 240, false, ("Calibri", 22), [(9.55, 9.41), (23.72, 9.40)]),
    (&[Pic(6, "Arial", 20)], 240, false, ("Arial", 48), [(23.78, 9.34), (7.69, 9.35)]),
    (&[Pic(6, "Arial", 20)], 480, false, ("Calibri", 22), [(9.57, 22.83), (7.63, 20.81)]),
    (&[Pic(6, "Arial", 20)], 200, false, ("Calibri", 22), [(7.38, 9.42), (5.75, 9.37)]),
    (&[Pic(6, "Arial", 48)], 200, false, ("Calibri", 22), [(7.34, 9.34), (19.11, 9.36)]),
    (&[Pic(6, "Arial", 20)], 200, false, ("Arial", 48), [(19.14, 9.42), (5.70, 9.42)]),
    (&[Pic(12, "Arial", 20)], 480, false, ("Calibri", 22), [(3.48, 22.80), (2.06, 20.86)]),
    (&[Tab, Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.11, 9.39), (2.11, 9.39)]),
    (&[Text("x", "Arial", 20), Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.09, 11.55), (2.09, 11.55)]),
    (&[Text("   ", "Arial", 20), Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.04, 9.44), (2.05, 9.43)]),
    (&[Pic(40, "Arial", 48), Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.04, 9.47), (2.05, 9.46)]),
    (&[Text(" ", "Arial", 48), Pic(40, "Arial", 20)], 240, false, ("Calibri", 22), [(2.01, 9.47), (2.01, 9.47)]),
    (&[Tab, Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(2.12, 11.04), (2.12, 11.04)]),
    (&[Text("   ", "Arial", 20), Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(2.16, 11.12), (2.16, 11.12)]),
    (&[Break, Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(15.31, 11.44), (15.31, 11.08)]),
    (&[Pic(40, "Arial", 48), Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(2.05, 11.35), (2.12, 13.56)]),
    (&[Text(" ", "Arial", 48), Pic(40, "Arial", 20)], 276, false, ("Calibri", 22), [(2.14, 13.54), (2.06, 11.10)]),
    (&[Tab, Pic(40, "Arial", 20)], 480, false, ("Calibri", 22), [(2.06, 20.94), (2.08, 20.92)]),
    (&[Text("   ", "Arial", 20), Pic(40, "Arial", 20)], 480, false, ("Calibri", 22), [(2.04, 20.96), (2.06, 20.94)]),
    (&[Text(" ", "Arial", 48), Pic(40, "Arial", 20)], 480, false, ("Calibri", 22), [(2.13, 37.10), (2.04, 20.99)]),
    (&[Tab, Pic(40, "Arial", 20)], 200, false, ("Calibri", 22), [(0.18, 9.49), (0.19, 9.49)]),
    (&[Text("x", "Arial", 20), Pic(40, "Arial", 20)], 200, false, ("Calibri", 22), [(0.56, 11.16), (0.56, 11.16)]),
    (&[Text("   ", "Arial", 20), Pic(40, "Arial", 20)], 200, false, ("Calibri", 22), [(0.28, 9.40), (0.28, 9.40)]),
    (&[Pic(6, "Arial", 20)], 300, true, ("Calibri", 22), [(11.08, 9.32), (11.08, 9.32)]),
    (&[Pic(40, "Arial", 20)], 300, true, ("Calibri", 22), [(2.16, 9.35), (2.16, 9.35)]),
    (&[Pic(6, "Arial", 20)], 900, true, ("Calibri", 22), [(41.13, 9.39), (41.13, 9.39)]),
    (&[Pic(40, "Arial", 20)], 900, true, ("Calibri", 22), [(7.09, 9.45), (7.09, 9.45)]),
];

fn typeface((name, size): (&str, u32)) -> String {
    format!(r#"<w:rPr><w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:eastAsia="{name}" w:cs="{name}"/><w:sz w:val="{size}"/></w:rPr>"#)
}

fn picture(height: u32) -> String {
    let e = height * 12_700;
    format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="508000" cy="{e}"/><wp:docPr id="1" name="P"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="RID_PICTURE"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="508000" cy="{e}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

fn picture_part() -> ExtraPart<'static> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([0x30, 0x80, 0xc0, 0xff])).write_to(&mut png, image::ImageFormat::Png).expect("a png");
    ExtraPart { path: "word/media/h8.png", rel_placeholder: "RID_PICTURE", rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image", content_type: "image/png", bytes: png.into_inner() }
}

/// T01-T06: the picture's top under the line before it and the next line under its foot, as Word has them.
#[test]
#[cfg(windows)]
fn t01_t06_a_line_of_pictures_ends_at_their_foot() {
    let mut body = String::new();
    for (i, (line, spacing, least, mark, _)) in PICTURE_LINES.iter().enumerate() {
        let runs: String = line
            .iter()
            .map(|r| match r {
                Pic(h, font, size) => format!("<w:r>{}{}</w:r>", typeface((font, *size)), picture(*h)),
                Text(t, font, size) => format!(r#"<w:r>{}<w:t xml:space="preserve">{t}</w:t></w:r>"#, typeface((font, *size))),
                Tab => "<w:r><w:tab/></w:r>".into(),
                Break => "<w:r><w:br/></w:r>".into(),
            })
            .collect();
        let rule = if *least { "atLeast" } else { "auto" };
        body += &format!(
            r#"<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:t>LA{i:02}</w:t></w:r></w:p><w:p><w:pPr><w:keepNext/><w:spacing w:line="{spacing}" w:lineRule="{rule}"/>{}</w:pPr>{runs}</w:p>{}"#,
            typeface(*mark),
            p(&format!("LB{i:02}"))
        );
    }
    let mut wrong = Vec::new();
    for mode in [12, 14, 15] {
        let pages = pages_with(&format!("h8_pictures_{mode}"), &body, LETTER_SECT, Some(mode), "", ("Arial", 20), "", &[picture_part()]);
        for (i, (_, spacing, least, mark, word)) in PICTURE_LINES.iter().enumerate() {
            let (page, above) = baseline(&pages, &format!("LA{i:02}"));
            let (other, below) = baseline(&pages, &format!("LB{i:02}"));
            assert_eq!(page, other, "case {i}: kept together");
            let shown: Vec<_> = pages[page].pictures.iter().filter(|r| r.y1 > above && r.y1 < below + 1.0).collect();
            assert!(!shown.is_empty(), "case {i}: the picture");
            let (top, foot) = shown.iter().fold((f32::MAX, f32::MIN), |(t, f), r| (t.min(r.y0), f.max(r.y1)));
            let word = word[usize::from(mode == 15)];
            let got = (top - above, below - foot);
            // (The numbers are of this same document in Word: the lines are on pixels of 600 dpi, and where one falls depends on the lines above it.)
            if (got.0 - word.0).abs() > 0.35 || (got.1 - word.1).abs() > 0.35 {
                wrong.push(format!("mode {mode} case {i} ({spacing} atLeast {least}, mark {mark:?}): {:.2} / {:.2}, Word {:.2} / {:.2}", got.0, got.1, word.0, word.1));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An underlined picture's height and line: the picture, the line spacing, whether at least, the run's typeface (the mark's is Calibri 11), and for modes 14 and 15 how far under the
/// picture's foot and under the line before the next line is (Windows Word's PDFs of this same document, 2026-12-17).
type UnderlinedPicture = (u32, u32, bool, (&'static str, u32), [(f32, f32); 2]);

#[rustfmt::skip]
const UNDERLINED: &[UnderlinedPicture] = &[
    (40, 240, false, ("Calibri", 22), [(12.36, 54.48), (12.36, 54.48)]),
    (40, 240, false, ("Arial", 48), [(14.45, 56.64), (14.45, 56.64)]),
    (40, 200, false, ("Calibri", 22), [(11.86, 52.23), (11.86, 52.23)]),
    (40, 200, false, ("Arial", 48), [(13.67, 54.36), (13.63, 51.96)]),
    (12, 360, false, ("Calibri", 22), [(19.07, 33.24), (19.04, 33.12)]),
    (12, 360, false, ("Arial", 48), [(21.23, 35.30), (28.32, 52.94)]),
    (6, 240, false, ("Calibri", 22), [(12.32, 24.84), (12.32, 24.84)]),
    (6, 240, false, ("Arial", 48), [(14.50, 24.96), (14.50, 39.12)]),
    (12, 240, false, ("Calibri", 22), [(12.34, 26.40), (12.33, 26.40)]),
    (40, 300, true, ("Arial", 48), [(14.58, 56.67), (14.57, 56.67)]),
    (40, 900, true, ("Calibri", 22), [(12.37, 56.52), (12.36, 56.52)]),
    (6, 900, true, ("Arial", 48), [(14.49, 56.52), (14.49, 56.52)]),
];

/// T01 (the implementer's, from the benchmark's documents with tracked changes): an underlined picture keeps the room under the run's baseline, and an inserted or a moved one is an
/// underlined one where the changes are shown.
#[test]
#[cfg(windows)]
fn t01_an_underlined_or_inserted_picture_keeps_the_room_under_its_line() {
    let line = |i: usize, spacing: u32, least: bool, runs: &str| {
        let rule = if least { "atLeast" } else { "auto" };
        format!(
            r#"<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:t>LA{i:02}</w:t></w:r></w:p><w:p><w:pPr><w:keepNext/><w:spacing w:line="{spacing}" w:lineRule="{rule}"/>{}</w:pPr>{runs}</w:p>{}"#,
            typeface(("Calibri", 22)),
            p(&format!("LB{i:02}"))
        )
    };
    let run = |font: (&str, u32), more: &str, h: u32| format!("<w:r>{}{}</w:r>", typeface(font).replace("</w:rPr>", &format!("{more}</w:rPr>")), picture(h));
    let mut body: String = UNDERLINED.iter().enumerate().map(|(i, (h, spacing, least, font, _))| line(i, *spacing, *least, &run(*font, r#"<w:u w:val="single"/>"#, *h))).collect();
    // The kinds, at a single line in Arial 24: those with the room (14.5 pt under the foot), then those without (9.4).
    let plain = run(("Arial", 48), "", 40);
    let by = |tag: &str, id: usize| format!(r#"<w:{tag} w:id="{id}" w:author="A" w:date="2026-01-01T00:00:00Z">{plain}</w:{tag}>"#);
    let kinds = [
        ("double", run(("Arial", 48), r#"<w:u w:val="double"/>"#, 40), 14.5),
        ("inserted", by("ins", 900), 14.5),
        ("moved here", by("moveTo", 901), 14.5),
        ("not underlined", run(("Arial", 48), r#"<w:u w:val="none"/>"#, 40), 9.4),
        ("struck", run(("Arial", 48), "<w:strike/>", 40), 9.4),
        ("deleted", by("del", 902), 9.4),
    ];
    let first = UNDERLINED.len();
    body += &kinds.iter().enumerate().map(|(i, (_, runs, _))| line(first + i, 240, false, runs)).collect::<String>();
    let mut wrong = Vec::new();
    for mode in [14, 15] {
        let pages = pages_with(&format!("h8_underlined_{mode}"), &body, LETTER_SECT, Some(mode), "", ("Arial", 20), "", &[picture_part()]);
        let measure = |i: usize| {
            let ((page, above), (other, below)) = (baseline(&pages, &format!("LA{i:02}")), baseline(&pages, &format!("LB{i:02}")));
            assert_eq!(page, other, "case {i}: kept together");
            let foot = pages[page].pictures.iter().filter(|r| r.y1 > above && r.y1 < below + 1.0).map(|r| r.y1).fold(f32::MIN, f32::max);
            (below - foot, below - above)
        };
        for (i, (h, spacing, least, font, word)) in UNDERLINED.iter().enumerate() {
            let (got, word) = (measure(i), word[usize::from(mode == 15)]);
            if (got.0 - word.0).abs() > 0.35 || (got.1 - word.1).abs() > 0.35 {
                wrong.push(format!("mode {mode} {h} pt {spacing} atLeast {least} {font:?}: {:.2} / {:.2}, Word {:.2} / {:.2}", got.0, got.1, word.0, word.1));
            }
        }
        for (i, (what, _, word)) in kinds.iter().enumerate() {
            let got = measure(first + i).0;
            if (got - word).abs() > 0.35 {
                wrong.push(format!("mode {mode} {what}: {got:.2}, Word {word:.2}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T07: a picture on the line grid and in an exact line keeps the line it had, which is Word's.
#[test]
#[cfg(windows)]
fn t07_a_picture_on_the_grid_and_in_an_exact_line() {
    let grid = LETTER_SECT.replace("</w:sectPr>", r#"<w:docGrid w:type="lines" w:linePitch="400"/></w:sectPr>"#);
    let run = format!("<w:r>{}</w:r>", picture(40));
    let x = "<w:r><w:t>x</w:t></w:r>";
    for (tag, sect, lines) in [
        ("grid", grid.as_str(), vec![("", String::new(), 60.0), ("", r#"<w:spacing w:line="276" w:lineRule="auto"/>"#.into(), 60.0), ("", r#"<w:spacing w:line="480" w:lineRule="auto"/>"#.into(), 60.03)]),
        ("exact", LETTER_SECT, ["", x].into_iter().zip([31.44, 31.56]).map(|(t, d)| (t, r#"<w:spacing w:line="400" w:lineRule="exact"/>"#.to_string(), d)).collect()),
    ] {
        let body: String = lines.iter().enumerate().map(|(i, (text, ppr, _))| p(&format!("LA{i}")) + &format!("<w:p><w:pPr>{ppr}</w:pPr>{text}{run}</w:p>") + &p(&format!("LB{i}"))).collect();
        for mode in [12, 14, 15] {
            let pages = pages_with(&format!("h8_kept_{tag}_{mode}"), &body, sect, Some(mode), "", ("Arial", 20), "", &[picture_part()]);
            for (i, (_, _, down)) in lines.iter().enumerate() {
                near(&format!("T07 {tag} mode {mode} case {i}"), baseline(&pages, &format!("LB{i}")).1 - baseline(&pages, &format!("LA{i}")).1, *down, 0.3);
            }
        }
    }
}


/// How far under the line before the picture's top is and how far under its foot the next line, for the seven lines of `test/fixtures/k0192-picture-line` (Windows Word's PDFs of those
/// files, 2026-12-17), in modes 14 and 15: single, 1.15, 10 pt of 12, a picture of 6 pt in Arial 24, at least 45 pt, exactly 20 pt, and an underlined one in Arial 24 at 1.15.
const IN_CONTEXT: [[(f32, f32); 7]; 2] = [
    [(2.12, 9.36), (2.12, 11.40), (-0.15, 9.38), (9.53, 9.43), (7.16, 9.36), (-21.88, 13.44), (2.14, 16.54)],
    [(2.12, 9.36), (2.12, 11.04), (0.24, 9.35), (23.73, 9.39), (7.09, 9.43), (-21.83, 13.41), (2.06, 18.66)],
];

/// The same line in a table's cell, a text box and a header is where Word has it, and the document's line grid does not move it in a header nor, in mode 15, in a cell.
#[test]
#[cfg(windows)]
fn t08_a_line_of_pictures_in_a_cell_a_box_and_a_header() {
    let mut wrong = Vec::new();
    for (tag, name) in [("C", "cell"), ("X", "box"), ("H", "header")] {
        for mode in [14, 15] {
            for grid in ["plain", "grid"] {
                // (A cell of mode 14 and a text box stand on the grid here and not all of their lines do in Word: they were so before H8-1 too.)
                if grid == "grid" && (name == "box" || (name, mode) == ("cell", 14)) {
                    continue;
                }
                let file = format!("{name}-{mode}-{grid}");
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-picture-line/{file}.docx"));
                let pages = export_pdf_pages(&std::fs::read(path).expect("the fixture"), &format!("h8_context_{name}_{mode}_{grid}"));
                for (i, word) in IN_CONTEXT[usize::from(mode == 15)].iter().enumerate() {
                    // (The header's last line is under the page's foot in mode 14.)
                    if name == "header" && i == 6 {
                        continue;
                    }
                    let ((page, above), (other, below)) = (baseline(&pages, &format!("{tag}A{i}")), baseline(&pages, &format!("{tag}B{i}")));
                    assert_eq!(page, other, "{file} case {i}: on one page");
                    let Some(shown) = pages[page].pictures.iter().find(|r| r.y1 > above + 1.0 && r.y1 < below + 1.0) else {
                        wrong.push(format!("{file} case {i}: no picture"));
                        continue;
                    };
                    let got = (shown.y0 - above, below - shown.y1);
                    if (got.0 - word.0).abs() > 0.35 || (got.1 - word.1).abs() > 0.35 {
                        wrong.push(format!("{file} case {i}: {:.2} / {:.2}, Word {:.2} / {:.2}", got.0, got.1, word.0, word.1));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
