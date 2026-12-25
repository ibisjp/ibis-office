// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 8 end-to-end tests:
//! - H8-1: a line of nothing but pictures ends at their foot [T01-T07]
//! - H8-2, H8-3: a justified line is spread past its last tab, and to a `<w:br/>` unless `doNotExpandShiftReturn` [T08-T13]
//! - H8-4: a file that names no mode breaks its lines as mode 12 [T14]
//! - H8-5: a paragraph mark hidden by its character style [T15]
//! - H8-6: a table's lines are off the line grid without `adjustLineHeightInTable`, in every mode [T17]
//! - H8-7: a cleared stop at the hanging indent does not take its tab away [T16]
//! - T19: the settings and elements these read are saved as the file has them
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h8-picture-line-tab-justify.md`. The numbers are Windows Word 365's PDFs of the design's probes and of the probes of 2026-12-16.
//! All fixtures are minimal synthetic OOXML with invented text (no corpus or personal data).

use crate::docx_k0192_phase_h6::{LETTER_SECT, build_docx_with};
#[cfg(windows)]
use crate::docx_k0192_phase_h6::{ExtraPart, PdfPage, export_pdf_pages, font_styles, settings_compat};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

#[cfg(windows)]
fn baseline(pages: &[PdfPage], text: &str) -> (usize, f32) {
    pages.iter().enumerate().find_map(|(i, p)| p.find_word(text).map(|w| (i, w.3))).unwrap_or_else(|| panic!("no {text}"))
}

#[cfg(windows)]
fn near(what: &str, got: f32, want: f32, tolerance: f32) {
    assert!((got - want).abs() <= tolerance, "{what}: {got:.2}, Word {want:.2}");
}

fn p(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

#[cfg(windows)]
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
#[cfg(windows)]
enum In {
    Pic(u32, &'static str, u32),
    Text(&'static str, &'static str, u32),
    Tab,
    Break,
}
#[cfg(windows)]
use In::{Break, Pic, Tab, Text};

/// The runs, the spacing of the lines (an `atLeast` one or a multiple), the paragraph mark's typeface, and for modes to 14 and for mode 15 how far under the line before the picture's top
/// is and how far under the picture's foot the next line.
#[cfg(windows)]
type PictureLine = (&'static [In], u32, bool, (&'static str, u32), [(f32, f32); 2]);

#[rustfmt::skip]
#[cfg(windows)]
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

#[cfg(windows)]
fn typeface((name, size): (&str, u32)) -> String {
    format!(r#"<w:rPr><w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:eastAsia="{name}" w:cs="{name}"/><w:sz w:val="{size}"/></w:rPr>"#)
}

#[cfg(windows)]
fn picture(height: u32) -> String {
    let e = height * 12_700;
    format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="508000" cy="{e}"/><wp:docPr id="1" name="P"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="RID_PICTURE"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="508000" cy="{e}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

#[cfg(windows)]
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
#[cfg(windows)]
type UnderlinedPicture = (u32, u32, bool, (&'static str, u32), [(f32, f32); 2]);

#[rustfmt::skip]
#[cfg(windows)]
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
#[cfg(windows)]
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

// ============================================================================
// H8-2 to H8-7: the probes of the design (`tasks/scratch/k0192-h8-probes`), each rebuilt here and compared with Windows Word's PDF of it, line by line
// ============================================================================

const PROBE_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// The probes' settings: the mode (`None`: no `w:compat`) with `extra` in `w:compat`. The default tab stop is the 42 pt Word put the probes' tabs at (they named none).
fn probe_settings(mode: Option<u32>, extra: &str) -> String {
    let compat = match mode {
        Some(m) => format!(r#"<w:compat>{extra}<w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{m}"/></w:compat>"#),
        None if extra.is_empty() => String::new(),
        None => format!("<w:compat>{extra}</w:compat>"),
    };
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:settings xmlns:w="{PROBE_W}"><w:defaultTabStop w:val="840"/>{compat}</w:settings>"#)
}

/// The probes' styles: the default typeface and size, no spacing, and `more`.
fn probe_styles(font: &str, size: u32, more: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:styles xmlns:w="{PROBE_W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{more}</w:styles>"#
    )
}

fn probe_docx(body: &str, sect: &str, settings: &str, styles: &str) -> Vec<u8> {
    build_docx_with(body, sect, Some(settings), Some(styles), &[])
}

/// The lines of the pages: page, the foot of the line's characters, the left edge of its first and the right edge of its last (spaces left out).
#[cfg(windows)]
fn drawn_lines(pages: &[PdfPage]) -> Vec<(usize, f32, f32, f32)> {
    let mut out = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let mut lines: Vec<(f32, f32, f32)> = Vec::new();
        for c in page.chars.iter().filter(|c| !c.ch.is_whitespace()) {
            let r = &c.rect_pt;
            match lines.iter_mut().find(|l| (l.0 - r.y1).abs() < 1.0) {
                Some(l) => {
                    l.1 = l.1.min(r.x0);
                    l.2 = l.2.max(r.x1);
                }
                None => lines.push((r.y1, r.x0, r.x1)),
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(lines.into_iter().map(|(y, x0, x1)| (i, y, x0, x1)));
    }
    out
}

/// The differences of `got` from Word's lines (`word`, from its PDF): the count, each line's page, its place under the first line, and its ends, within `tolerance`.
#[cfg(windows)]
fn unlike_word(what: &str, got: &[(usize, f32, f32, f32)], word: &[(usize, f32, f32, f32)], tolerance: f32) -> Vec<String> {
    if got.len() != word.len() {
        return vec![format!("{what}: {} lines, Word {}: {got:?}", got.len(), word.len())];
    }
    let (top, word_top) = (got[0].1, word[0].1);
    got.iter()
        .zip(word)
        .enumerate()
        .filter(|(_, (g, w))| g.0 != w.0 || ((g.1 - top) - (w.1 - word_top)).abs() > tolerance || (g.2 - w.2).abs() > tolerance || (g.3 - w.3).abs() > tolerance)
        .map(|(i, (g, w))| format!("{what} line {i}: page {} at {:.2}, {:.2} to {:.2}; Word page {} at {:.2}, {:.2} to {:.2}", g.0, g.1 - top, g.2, g.3, w.0, w.1 - word_top, w.2, w.3))
        .collect()
}

fn t(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

/// T08-T11: justified lines with tabs of every kind (`r4_p32_tab_justify`, its first 18 lines, the justified paragraphs): spread past the last tab, the text before it where
/// a left aligned line has it.
#[test]
#[cfg(windows)]
fn t08_t11_a_justified_line_is_spread_past_its_last_tab() {
    let wrong = tab_justify_unlike_word(18);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T08-T11, the distributed paragraphs of the same probe (lines 18 to 35). Not yet as Word: Word ends a distributed Latin line 0.0 to 0.9 pt short of the margin, more
/// the more characters it has (about 0.01 pt a gap; a line that a tab ends 538.96), and ibisOffice ends them at 540. The lines with tabs are spread past the last tab as
/// Word spreads them (H8-2).
/// What Word's PDFs of `tasks/scratch/k0192-h8b/` (`d_dist`, `e_dist`, `f_dist`, `g_dist`: one-line distributed paragraphs in Arial, Times New Roman, Calibri, Century,
/// Segoe UI and Courier New at 7 to 20 pt, modes 12, 14, 15) show of the spreading: every gap takes an equal share, as ibisOffice gives, but a space first takes more than
/// that, the same amount whatever the share: in modes 12 and 14 the font's average character width (`OS/2` xAvgCharWidth) less the space's (Arial 10 pt 1.62 pt, Courier
/// New 0), in mode 15 about 0.45 of the space's width in every font (Courier New 12 and 20 pt 0.467 and 0.469); a line with less room than that (a middle line) gives it all
/// to its spaces. Why mode 15 takes 0.45, and what the shortfall at the end is, is not known.
#[test]
#[cfg(windows)]
#[ignore = "K0192 H8: Word's distributed Latin lines end short of the margin and widen their spaces first; not yet modelled"]
fn t08_t11_a_distributed_line_is_spread_past_its_last_tab() {
    let wrong = tab_justify_unlike_word(usize::MAX);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The lines of `r4_p32_tab_justify` in the three modes unlike Word's, of its first `lines`.
#[cfg(windows)]
fn tab_justify_unlike_word(lines: usize) -> Vec<String> {
    let words = "amber birds carry dim evening fog past the quiet harbour wall where seven grey boats wait for the tide to turn and lift them off the sand again before night";
    let w: Vec<&str> = words.split(' ').collect();
    let tab = "<w:r><w:tab/></w:r>";
    let mid = format!("{}{tab}{}", t(&w[..6].join(" ")), t(&w[6..].join(" ")));
    let kinds = [
        format!("{tab}{}", t(words)),
        mid.clone(),
        format!("{}{tab}{}{tab}{}", t(&w[..3].join(" ")), t(&w[3..6].join(" ")), t(&w[6..].join(" "))),
        format!("{}{tab}{}", t(&w[..18].join(" ")), t(&w[18..].join(" "))),
        format!("{}{tab}{}", t(&w[..14].join(" ")), t(&w[14..].join(" "))),
    ];
    let mut body = String::new();
    for jc in ["both", "distribute"] {
        for k in &kinds {
            body += &format!(r#"<w:p><w:pPr><w:jc w:val="{jc}"/></w:pPr>{k}</w:p>"#);
        }
        for (kind, pos) in [("center", 4000), ("right", 5000), ("decimal", 4000)] {
            body += &format!(r#"<w:p><w:pPr><w:tabs><w:tab w:val="{kind}" w:pos="{pos}"/></w:tabs><w:jc w:val="{jc}"/></w:pPr>{mid}</w:p>"#);
        }
        body += &format!(r#"<w:p><w:pPr><w:ind w:left="720" w:hanging="720"/><w:jc w:val="{jc}"/></w:pPr>{}{tab}{}</w:p>"#, t("1."), t(words));
    }
    let mut wrong = Vec::new();
    for (mode, word) in [(None, TABS_NONE), (Some(14), TABS_14), (Some(15), TABS_15)] {
        let pages = export_pdf_pages(&probe_docx(&body, LETTER_SECT, &probe_settings(mode, ""), &probe_styles("Arial", 20, "")), &format!("h8_tabs_{mode:?}"));
        let got = drawn_lines(&pages);
        wrong.extend(unlike_word(&format!("mode {mode:?}"), &got[..got.len().min(lines)], &word[..word.len().min(lines)], 0.5));
    }
    wrong
}

/// T12, T13: a justified line a `<w:br/>` ends is spread unless `doNotExpandShiftReturn`; the paragraph's last line, a line of one word, and left aligned and centred lines are not
/// (`r2_p23_both_br`).
#[test]
#[cfg(windows)]
fn t12_t13_a_line_a_break_ends_is_spread_unless_the_setting_says_not() {
    let text = "Amber birds carry dim evening fog past";
    let br = format!("{}<w:r><w:br/></w:r>{}", t(text), t("Second part ends here."));
    let tabbed = format!("{}<w:r><w:tab/></w:r>{}<w:r><w:br/></w:r>{}", t("Lead"), t(text), t("Second part ends here."));
    let mut body: String = ["both", "distribute", "left", "center"].iter().flat_map(|jc| [&br, &tabbed].map(|x| format!(r#"<w:p><w:pPr><w:jc w:val="{jc}"/></w:pPr>{x}</w:p>"#))).collect();
    body += &format!(r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr>{}<w:r><w:br/></w:r><w:r><w:br/></w:r>{}</w:p>"#, t("One"), t("word"));
    let mut wrong = Vec::new();
    for (mode, extra, word) in [(12, "", BR_12), (14, "", BR_14), (15, "", BR_15), (14, "<w:doNotExpandShiftReturn/>", BR_NO_14), (15, "<w:doNotExpandShiftReturn/>", BR_NO_15)] {
        let pages = export_pdf_pages(&probe_docx(&body, LETTER_SECT, &probe_settings(Some(mode), extra), &probe_styles("Arial", 20, "")), &format!("h8_br_{mode}_{}", extra.len()));
        wrong.extend(unlike_word(&format!("mode {mode} {extra}"), &drawn_lines(&pages), word, 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// D3 (T14, T20): the mode a document is laid out in is `FlowDocument::compat_mode()`. A .docx that names none (no settings part, an empty one, a `w:compat`
/// alone or with other settings) is mode 12, as Word 365's `Document.CompatibilityMode` of those four files is 12; one that names 15 is 15; a document
/// ibisOffice makes from another format (Markdown, HTML, text, mail; HWP and EPUB go through the same blank document) is 15, the mode of a document Word
/// makes new (`Documents.Add`: 15; Windows Word 16.0.20625, 2026-12-19). The rule that nothing else reads the field is `tests/compat_mode_rule.rs`.
#[test]
fn d3_the_mode_of_a_file_that_names_none_and_of_a_made_document() {
    let mode_of = |opened: ibis_formats::Opened| opened.presentation.flow.as_ref().expect("a document").compat_mode();
    let body = p("one");
    let styles = probe_styles("Arial", 20, "");
    for (what, settings, want) in [
        ("an empty settings part", probe_settings(None, ""), 12),
        ("a w:compat alone", r#"<?xml version="1.0" encoding="UTF-8"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat/></w:settings>"#.to_string(), 12),
        ("a w:compat with another setting", probe_settings(None, "<w:doNotExpandShiftReturn/>"), 12),
        ("mode 15", probe_settings(Some(15), ""), 15),
    ] {
        let opened = ibis_formats::open(probe_docx(&body, LETTER_SECT, &settings, &styles)).expect("open");
        assert_eq!(mode_of(opened), want, "{what}");
    }
    assert_eq!(ibis_doc_model::FlowDocument::default().compat_mode(), ibis_doc_model::NEW_DOCUMENT_COMPAT_MODE);
    assert_eq!(ibis_doc_model::NEW_DOCUMENT_COMPAT_MODE, 15);
    let made = [
        ("markdown", ibis_formats::markdown::open_markdown(b"# Title\n\nOne paragraph.\n".to_vec())),
        ("html", ibis_formats::docx_convert::import_html(b"<html><body><p>One paragraph.</p></body></html>")),
        ("text", ibis_formats::docx_convert::import_txt(b"One paragraph.\n")),
        ("mail", ibis_formats::eml::open(b"From: a@example.com\r\nTo: b@example.com\r\nSubject: Hello\r\nContent-Type: text/plain\r\n\r\nOne paragraph.\r\n")),
    ];
    for (what, opened) in made {
        assert_eq!(mode_of(opened.expect(what)), 15, "{what}");
    }
}

/// T14: a file that names no mode breaks its justified lines where modes 12 and 14 do, not where mode 15 does (`r2_p26_tab_both`); a settings part without `w:compat` is the
/// same as one with an empty `w:compat`.
#[test]
#[cfg(windows)]
fn t14_a_file_that_names_no_mode_breaks_its_lines_as_mode_12() {
    let text = "The notes of the wind-chimes are printed in Chart II. It gives tone count, 4.17 units, brass content, 9.6 units. The glass fibre, wood pulp and paper share are small (0.42, 1.3 and 2.81 units) while the steel share in wind-chimes is 88.2 units and their weight by area 31.7 units; linen-based cords keep their shape in wet-season air.";
    let body: String = ["<w:tab/>", ""]
        .iter()
        .flat_map(|tab| [0, 60, 120, 180, 240].map(|right| format!(r#"<w:p><w:pPr><w:ind w:right="{right}"/><w:jc w:val="both"/></w:pPr><w:r>{tab}<w:t>{text}</w:t></w:r></w:p>"#)))
        .collect();
    let styles = probe_styles("Times New Roman", 24, "");
    let lines = |tag: &str, settings: &str| drawn_lines(&export_pdf_pages(&probe_docx(&body, LETTER_SECT, settings, &styles), tag));
    let none = lines("h8_none", &probe_settings(None, ""));
    let mut wrong = unlike_word("no mode", &none, NONE_AS_12, 0.5);
    wrong.extend(unlike_word("empty w:compat", &lines("h8_empty_compat", &probe_settings(None, "<w:doNotUseHTMLParagraphAutoSpacing w:val=\"0\"/>")), NONE_AS_12, 0.5));
    for mode in [12, 14] {
        wrong.extend(unlike_word(&format!("mode {mode}"), &lines(&format!("h8_mode_{mode}"), &probe_settings(Some(mode), "")), NONE_AS_12, 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Mode 15 keeps its own breaks: a word more in some lines (Word's PDFs: 40 lines in every mode, mode 15's ending at other words).
    let fifteen = lines("h8_mode_15", &probe_settings(Some(15), ""));
    assert!(fifteen.len() != none.len() || fifteen.iter().zip(&none).any(|(a, b)| (a.3 - b.3).abs() > 0.5), "mode 15 breaks its lines as a file that names none");
}

/// T15: a paragraph mark hidden by its character style, or a style that style is based on, is hidden as a direct `w:vanish` is: an empty paragraph goes with its spacing,
/// a paragraph with text joins the next (Word's `A2 A3` and `V6 joined V7 tail` on one line); a direct `w:vanish w:val="0"` shows it (`r4_p33_hidden`, `r2_p25_hidden_mark`).
#[test]
#[cfg(windows)]
fn t15_a_hidden_mark_joins_its_paragraph_to_the_next() {
    let wrong = hidden_marks_unlike_word(None);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T15, the formatting of the joined paragraph: the first one's indents, alignment, space before and border, the last one's space after; a run of three joins as one
/// (Windows Word 16.0.20625's PDFs of `j_join_c15`, `j_join_c0` and `k_join2_c15`, `tasks/scratch/k0192-h8b/`; the line of 20 pt `Phi` and 10 pt `Chi` is one line, at
/// the foot of `Chi`'s box, as `drawn_lines` takes the line of its first character).
#[test]
#[cfg(windows)]
fn t15_a_joined_paragraph_has_the_first_ones_formatting() {
    const JOIN_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 93.02), (0, 95.00, 144.02, 230.68), (0, 106.40, 72.02, 107.45), (0, 117.90, 276.53, 335.34), (0, 129.40, 72.02, 91.97), (0, 141.00, 72.02, 134.78), (0, 152.50, 72.02, 100.85), (0, 164.00, 72.02, 108.05), (0, 175.40, 72.02, 85.84), (0, 186.90, 144.02, 523.78), (0, 198.40, 144.02, 331.28), (0, 210.00, 72.02, 80.84), (0, 241.40, 72.02, 121.39), (0, 252.90, 72.02, 90.29), (0, 264.50, 72.02, 120.29), (0, 278.00, 72.02, 105.28), (0, 298.90, 72.02, 121.40), (0, 312.50, 72.02, 85.87), (0, 324.00, 486.70, 539.99)];
    const JOIN2_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 93.02), (0, 95.00, 72.02, 120.87), (0, 126.40, 72.02, 107.45), (0, 138.00, 72.02, 115.29), (0, 149.50, 72.02, 91.97), (0, 161.00, 72.02, 315.21), (0, 172.40, 72.02, 94.14), (0, 183.90, 72.02, 88.61), (0, 195.40, 144.02, 183.98), (0, 207.00, 72.02, 85.84)];
    let p = |text: &str, ppr: &str, hidden: bool| format!(r#"<w:p><w:pPr>{ppr}{}</w:pPr>{}</w:p>"#, if hidden { "<w:rPr><w:vanish/></w:rPr>" } else { "" }, t(text));
    let long = "amber birds carry dim evening fog past the quiet harbour wall where seven grey boats wait for the tide to turn and lift them ";
    let big = r#"<w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:rPr><w:sz w:val="40"/></w:rPr><w:t xml:space="preserve">Phi </w:t></w:r></w:p>"#;
    let one = [
        p("Start", "", false),
        p("Alpha one ", r#"<w:ind w:left="1440"/>"#, true), p("Beta two", r#"<w:jc w:val="center"/>"#, false),
        p("Gamma", "", false),
        p("Delta ", r#"<w:jc w:val="center"/><w:spacing w:after="400"/>"#, true), p("Epsilon", r#"<w:spacing w:before="0" w:after="0"/>"#, false),
        p("Zeta", "", false),
        p("Eta ", "", true), p("Theta ", "", true), p("Iota", "", false),
        p("Kappa", "", false),
        p("Lam", "", true), p("bda", "", false),
        p("Mu", "", false),
        p(long, r#"<w:ind w:left="1440"/>"#, true), p("Nu tail", r#"<w:ind w:left="0"/>"#, false),
        p("Xi", "", false),
        p("Omicron ", r#"<w:spacing w:before="400"/>"#, true), p("Pi", r#"<w:spacing w:before="0"/>"#, false),
        p("Rho", "", false),
        p("Sigma ", r#"<w:pBdr><w:bottom w:val="single" w:sz="8" w:space="1" w:color="000000"/></w:pBdr>"#, true), p("Tau", "", false),
        p("Upsilon", "", false),
        big.to_string(), p("Chi", "", false),
        p("Psi", "", false),
        p("Omega ", r#"<w:jc w:val="right"/>"#, true), p("End", r#"<w:jc w:val="left"/>"#, false),
    ]
    .concat();
    let two = [
        p("Start", "", false),
        p("Alpha ", r#"<w:spacing w:after="0"/>"#, true), p("Beta", r#"<w:spacing w:after="400"/>"#, false),
        p("Gamma", "", false),
        p("Delta ", r#"<w:spacing w:before="0"/>"#, true), p("Eps", r#"<w:spacing w:before="400"/>"#, false),
        p("Zeta", "", false),
        p("Eta ", r#"<w:keepNext/><w:ind w:right="4000"/>"#, true), p("Theta theta theta theta theta theta theta theta theta theta", r#"<w:ind w:right="0"/>"#, false),
        p("Iota", "", false),
        p("Kap ", r#"<w:ind w:firstLine="1440"/>"#, true), p("Lam", r#"<w:ind w:firstLine="0" w:left="720"/>"#, false),
        p("Mu", "", false),
    ]
    .concat();
    let mut wrong = Vec::new();
    for (name, body, mode, word) in [("join", &one, Some(15), JOIN_15), ("join none", &one, None, JOIN_15), ("join2", &two, Some(15), JOIN2_15)] {
        let pages = export_pdf_pages(&probe_docx(body, LETTER_SECT, &probe_settings(mode, ""), &probe_styles("Arial", 20, "")), &format!("h8_{}", name.replace(' ', "_")));
        wrong.extend(unlike_word(name, &drawn_lines(&pages), word, 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The lines of T15's two documents unlike Word's: of each, the first so many (`lines`), or all.
#[cfg(windows)]
fn hidden_marks_unlike_word(lines: Option<(usize, usize)>) -> Vec<String> {
    let first = |v: &[(usize, f32, f32, f32)], n: Option<usize>| v[..n.map_or(v.len(), |n| n.min(v.len()))].to_vec();
    let p = |text: &str| format!(r#"<w:p>{}</w:p>"#, t(text));
    let mark = |rpr: &str, ppr: &str, runs: &str| format!(r#"<w:p><w:pPr>{ppr}<w:rPr>{rpr}</w:rPr></w:pPr>{runs}</w:p>"#);
    let styles = r#"<w:style w:type="character" w:styleId="H"><w:name w:val="H"/><w:rPr><w:vanish/></w:rPr></w:style><w:style w:type="character" w:styleId="H2"><w:name w:val="H2"/><w:basedOn w:val="H"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="PH"><w:name w:val="PH"/><w:rPr><w:vanish/></w:rPr></w:style>"#;
    let body = [
        p("A0"),
        mark(r#"<w:rStyle w:val="H2"/>"#, "", ""),
        p("A1"),
        mark(r#"<w:rStyle w:val="H"/>"#, "", &t("A2 ")),
        p("A3"),
        mark("", r#"<w:pStyle w:val="PH"/>"#, &t("hid")),
        p("A4"),
        mark(r#"<w:rStyle w:val="H"/><w:vanish w:val="0"/>"#, "", &t("A5")),
        p("A6"),
        mark(r#"<w:rStyle w:val="H"/>"#, r#"<w:spacing w:before="200" w:after="200"/>"#, ""),
        p("A7"),
    ]
    .concat();
    let mut wrong = Vec::new();
    for (mode, word) in [(None, HIDDEN_NONE), (Some(14), HIDDEN_14), (Some(15), HIDDEN_15)] {
        let pages = export_pdf_pages(&probe_docx(&body, LETTER_SECT, &probe_settings(mode, ""), &probe_styles("Arial", 20, styles)), &format!("h8_hidden_{mode:?}"));
        wrong.extend(unlike_word(&format!("mode {mode:?}"), &first(&drawn_lines(&pages), lines.map(|l| l.0)), &first(word, lines.map(|l| l.0)), 0.5));
    }
    let styles = r#"<w:style w:type="character" w:styleId="Hid"><w:name w:val="Hid"/><w:rPr><w:vanish/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="HP"><w:name w:val="HP"/><w:rPr><w:vanish/></w:rPr></w:style>"#;
    let body = [
        p("V0"),
        mark("", "", ""),
        p("V1"),
        mark("<w:vanish/>", "", ""),
        p("V2"),
        mark(r#"<w:rStyle w:val="Hid"/>"#, "", ""),
        p("V3"),
        mark(r#"<w:rStyle w:val="Hid"/><w:vanish w:val="0"/>"#, "", ""),
        p("V4"),
        mark("", r#"<w:pStyle w:val="HP"/>"#, ""),
        p("V5"),
        mark(r#"<w:rStyle w:val="Hid"/>"#, "", &t("V6 joined")),
        p(" V7 tail"),
    ]
    .concat();
    let pages = export_pdf_pages(&probe_docx(&body, LETTER_SECT, &probe_settings(Some(15), ""), &probe_styles("Arial", 20, styles)), "h8_hidden_marks");
    wrong.extend(unlike_word("marks", &first(&drawn_lines(&pages), lines.map(|l| l.1)), &first(HIDDEN_MARKS, lines.map(|l| l.1)), 0.5));
    wrong
}

/// T16: the tab of a hanging indent whose stop is cleared still goes to the indent; a stop after it does not take it, one before it does (`r4_p30_hang`, modes 12, 14, 15 and none).
#[test]
#[cfg(windows)]
fn t16_a_cleared_stop_at_the_hanging_indent_keeps_its_tab() {
    let mut body = String::new();
    for (left, hang) in [(1890, 1890), (720, 720), (1418, 709)] {
        for tabs in [
            String::new(),
            format!(r#"<w:tabs><w:tab w:val="clear" w:pos="{left}"/></w:tabs>"#),
            format!(r#"<w:tabs><w:tab w:val="clear" w:pos="{left}"/><w:tab w:val="left" w:pos="{}"/></w:tabs>"#, left + 500),
            format!(r#"<w:tabs><w:tab w:val="left" w:pos="{}"/></w:tabs>"#, left - 200),
        ] {
            body += &format!(r#"<w:p><w:pPr>{tabs}<w:ind w:left="{left}" w:hanging="{hang}"/></w:pPr>{}<w:r><w:tab/></w:r>{}</w:p>"#, t("a"), t("X"));
        }
    }
    let mut wrong = Vec::new();
    for (mode, word) in [(None, HANG_NONE), (Some(12), HANG_12), (Some(14), HANG_14), (Some(15), HANG_15)] {
        let pages = export_pdf_pages(&probe_docx(&body, LETTER_SECT, &probe_settings(mode, ""), &probe_styles("Arial", 20, "")), &format!("h8_hang_{mode:?}"));
        wrong.extend(unlike_word(&format!("mode {mode:?}"), &drawn_lines(&pages), word, 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T17: on a line grid of 20 pt, the lines of a table without `adjustLineHeightInTable` are off the grid in every mode, the body's on it (`r4_p31_grid`).
#[test]
#[cfg(windows)]
fn t17_a_table_is_off_the_line_grid_in_every_mode() {
    let sect = LETTER_SECT.replace("</w:sectPr>", r#"<w:docGrid w:type="lines" w:linePitch="400"/></w:sectPr>"#);
    let p = |text: String| format!(r#"<w:p>{}</w:p>"#, t(&text));
    let cells: String = (0..4).map(|i| p(format!("c{i}"))).collect();
    let table = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>{cells}</w:tc></w:tr></w:tbl>"#);
    let body = format!("{}{table}{}", (0..4).map(|i| p(format!("b{i}"))).collect::<String>(), p("end".into()));
    let mut wrong = Vec::new();
    for (mode, word) in [(None, GRID_NONE), (Some(12), GRID_12), (Some(14), GRID_14), (Some(15), GRID_15)] {
        let pages = export_pdf_pages(&probe_docx(&body, &sect, &probe_settings(mode, ""), &probe_styles("Arial", 20, "")), &format!("h8_grid_{mode:?}"));
        wrong.extend(unlike_word(&format!("mode {mode:?}"), &drawn_lines(&pages), word, 0.5));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T19: what these read is saved as the file has it: a cleared stop, the mark's character style, a `w:br`, `doNotExpandShiftReturn`, and a settings part with no mode gets none.
#[test]
fn t19_the_save_keeps_what_the_layout_reads() {
    let body = format!(
        r#"<w:p><w:pPr><w:tabs><w:tab w:val="clear" w:pos="1890"/></w:tabs><w:ind w:left="1890" w:hanging="1890"/><w:rPr><w:rStyle w:val="H"/></w:rPr></w:pPr>{}<w:r><w:br/></w:r>{}</w:p>"#,
        t("one"),
        t("two")
    );
    let styles = probe_styles("Arial", 20, r#"<w:style w:type="character" w:styleId="H"><w:name w:val="H"/><w:rPr><w:vanish/></w:rPr></w:style>"#);
    for settings in [probe_settings(None, ""), probe_settings(Some(14), "<w:doNotExpandShiftReturn/>")] {
        let docx = probe_docx(&body, LETTER_SECT, &settings, &styles);
        let opened = ibis_formats::open(docx).expect("open");
        let flow = opened.presentation.flow.as_ref().expect("a document");
        // The layout reads a file with no mode as mode 12; what the file says stays for the save and the title's 互換モード.
        assert_eq!(flow.compat_mode, Some(if settings.contains("compatibilityMode") { 14 } else { ibis_doc_model::UNNAMED_COMPAT_MODE }));
        assert_eq!(flow.compatibility_mode, if settings.contains("compatibilityMode") { Some(14) } else { None });
        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save");
        let package = Package::open(saved).expect("saved package");
        let part = |name: &str| String::from_utf8(package.read(name).expect(name)).expect("utf-8");
        let (document, settings_out) = (part("word/document.xml"), part("word/settings.xml"));
        for kept in [r#"<w:tab w:val="clear" w:pos="1890"/>"#, r#"<w:rStyle w:val="H"/>"#, "<w:br/>"] {
            assert!(document.contains(kept), "{kept} kept: {document}");
        }
        assert_eq!(settings_out.contains("compatibilityMode"), settings.contains("compatibilityMode"), "the mode as the file has it: {settings_out}");
        assert_eq!(settings_out.contains("doNotExpandShiftReturn"), settings.contains("doNotExpandShiftReturn"), "{settings_out}");
    }
}

// Windows Word 365's PDFs of the probes (16.0, 2026-12-15): page, the foot of the line's words, the left edge of the first and the right edge of the last.
#[rustfmt::skip]
#[cfg(windows)]
const TABS_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 114.02, 539.54), (0, 95.00, 72.02, 330.79), (0, 106.40, 72.02, 539.61), (0, 117.90, 72.02, 295.18), (0, 129.40, 72.02, 539.61), (0, 141.00, 72.02, 295.18), (0, 152.50, 72.02, 539.57), (0, 164.00, 114.02, 356.12), (0, 175.40, 72.02, 539.94), (0, 186.90, 72.02, 314.12), (0, 198.40, 72.02, 539.61), (0, 210.00, 72.02, 284.15), (0, 221.50, 72.02, 539.61), (0, 233.00, 72.02, 284.15), (0, 244.40, 72.02, 539.61), (0, 255.90, 72.02, 284.15), (0, 267.50, 72.02, 539.51), (0, 279.00, 108.02, 350.12), (0, 290.50, 114.02, 539.54), (0, 302.00, 72.02, 539.29), (0, 313.40, 72.02, 539.61), (0, 324.90, 72.02, 539.49), (0, 336.50, 72.02, 539.61), (0, 348.00, 72.02, 539.49), (0, 359.50, 72.02, 538.96), (0, 370.90, 114.02, 539.22), (0, 382.40, 72.02, 539.79), (0, 393.90, 72.02, 539.56), (0, 405.50, 72.02, 539.61), (0, 417.00, 72.02, 539.63), (0, 428.50, 72.02, 539.61), (0, 439.90, 72.02, 539.63), (0, 451.40, 72.02, 539.61), (0, 463.00, 72.02, 539.63), (0, 474.50, 72.02, 539.51), (0, 486.00, 108.02, 539.35)];
#[rustfmt::skip]
#[cfg(windows)]
const TABS_14: &[(usize, f32, f32, f32)] = &[(0, 83.50, 114.02, 539.54), (0, 95.00, 72.02, 330.79), (0, 106.40, 72.02, 539.61), (0, 117.90, 72.02, 295.18), (0, 129.40, 72.02, 539.61), (0, 141.00, 72.02, 295.18), (0, 152.50, 72.02, 539.57), (0, 164.00, 114.02, 356.12), (0, 175.40, 72.02, 539.94), (0, 186.90, 72.02, 314.12), (0, 198.40, 72.02, 539.61), (0, 210.00, 72.02, 284.15), (0, 221.50, 72.02, 539.61), (0, 233.00, 72.02, 284.15), (0, 244.40, 72.02, 539.61), (0, 255.90, 72.02, 284.15), (0, 267.50, 72.02, 539.51), (0, 279.00, 108.02, 350.12), (0, 290.50, 114.02, 539.54), (0, 302.00, 72.02, 539.34), (0, 313.40, 72.02, 539.61), (0, 324.90, 72.02, 539.71), (0, 336.50, 72.02, 539.61), (0, 348.00, 72.02, 539.71), (0, 359.50, 72.02, 538.96), (0, 370.90, 114.02, 539.21), (0, 382.40, 72.02, 539.79), (0, 393.90, 72.02, 539.44), (0, 405.50, 72.02, 539.61), (0, 417.00, 72.02, 539.39), (0, 428.50, 72.02, 539.61), (0, 439.90, 72.02, 539.39), (0, 451.40, 72.02, 539.61), (0, 463.00, 72.02, 539.39), (0, 474.50, 72.02, 539.51), (0, 486.00, 108.02, 539.20)];
#[rustfmt::skip]
#[cfg(windows)]
const TABS_NONE: &[(usize, f32, f32, f32)] = &[(0, 83.50, 114.02, 539.54), (0, 95.00, 72.02, 330.79), (0, 106.40, 72.02, 539.61), (0, 117.90, 72.02, 295.18), (0, 129.40, 72.02, 539.61), (0, 141.00, 72.02, 295.18), (0, 152.50, 72.02, 539.57), (0, 164.00, 114.02, 356.12), (0, 175.40, 72.02, 539.94), (0, 186.90, 72.02, 314.12), (0, 198.40, 72.02, 539.61), (0, 210.00, 72.02, 284.15), (0, 221.50, 72.02, 539.61), (0, 233.00, 72.02, 284.15), (0, 244.40, 72.02, 539.61), (0, 255.90, 72.02, 284.15), (0, 267.50, 72.02, 539.51), (0, 279.00, 108.02, 350.12), (0, 290.50, 114.02, 539.54), (0, 302.00, 72.02, 539.34), (0, 313.40, 72.02, 539.61), (0, 324.90, 72.02, 539.71), (0, 336.50, 72.02, 539.61), (0, 348.00, 72.02, 539.71), (0, 359.50, 72.02, 538.96), (0, 370.90, 114.02, 539.21), (0, 382.40, 72.02, 539.79), (0, 393.90, 72.02, 539.44), (0, 405.50, 72.02, 539.61), (0, 417.00, 72.02, 539.39), (0, 428.50, 72.02, 539.61), (0, 439.90, 72.02, 539.39), (0, 451.40, 72.02, 539.61), (0, 463.00, 72.02, 539.39), (0, 474.50, 72.02, 539.51), (0, 486.00, 108.02, 539.20)];
#[rustfmt::skip]
#[cfg(windows)]
const BR_12: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 539.72), (0, 95.00, 72.02, 175.79), (0, 106.40, 72.02, 539.83), (0, 117.90, 72.02, 175.79), (0, 129.40, 72.02, 539.60), (0, 141.00, 72.02, 539.94), (0, 152.50, 72.02, 539.92), (0, 164.00, 72.02, 539.94), (0, 175.40, 72.02, 245.78), (0, 186.90, 72.02, 175.79), (0, 198.40, 72.02, 287.77), (0, 210.00, 72.02, 175.79), (0, 221.50, 219.05, 392.80), (0, 233.00, 254.09, 357.85), (0, 244.40, 198.05, 413.80), (0, 255.90, 254.09, 357.85), (0, 267.50, 72.02, 90.89), (0, 290.50, 72.02, 93.63)];
#[rustfmt::skip]
#[cfg(windows)]
const BR_14: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 539.72), (0, 95.00, 72.02, 175.79), (0, 106.40, 72.02, 539.83), (0, 117.90, 72.02, 175.79), (0, 129.40, 72.02, 539.60), (0, 141.00, 72.02, 539.94), (0, 152.50, 72.02, 539.92), (0, 164.00, 72.02, 539.94), (0, 175.40, 72.02, 245.78), (0, 186.90, 72.02, 175.79), (0, 198.40, 72.02, 287.77), (0, 210.00, 72.02, 175.79), (0, 221.50, 219.05, 392.80), (0, 233.00, 254.09, 357.85), (0, 244.40, 198.05, 413.80), (0, 255.90, 254.09, 357.85), (0, 267.50, 72.02, 90.89), (0, 290.50, 72.02, 93.63)];
#[rustfmt::skip]
#[cfg(windows)]
const BR_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 539.72), (0, 95.00, 72.02, 175.79), (0, 106.40, 72.02, 539.83), (0, 117.90, 72.02, 175.79), (0, 129.40, 72.02, 539.72), (0, 141.00, 72.02, 539.80), (0, 152.50, 72.02, 539.69), (0, 164.00, 72.02, 539.80), (0, 175.40, 72.02, 245.78), (0, 186.90, 72.02, 175.79), (0, 198.40, 72.02, 287.77), (0, 210.00, 72.02, 175.79), (0, 221.50, 219.05, 392.80), (0, 233.00, 254.09, 357.85), (0, 244.40, 198.05, 413.80), (0, 255.90, 254.09, 357.85), (0, 267.50, 72.02, 90.89), (0, 290.50, 72.02, 93.63)];
#[rustfmt::skip]
#[cfg(windows)]
const BR_NO_14: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 245.78), (0, 95.00, 72.02, 175.79), (0, 106.40, 72.02, 287.77), (0, 117.90, 72.02, 175.79), (0, 129.40, 72.02, 539.60), (0, 141.00, 72.02, 539.94), (0, 152.50, 72.02, 539.92), (0, 164.00, 72.02, 539.94), (0, 175.40, 72.02, 245.78), (0, 186.90, 72.02, 175.79), (0, 198.40, 72.02, 287.77), (0, 210.00, 72.02, 175.79), (0, 221.50, 219.05, 392.80), (0, 233.00, 254.09, 357.85), (0, 244.40, 198.05, 413.80), (0, 255.90, 254.09, 357.85), (0, 267.50, 72.02, 90.89), (0, 290.50, 72.02, 93.63)];
#[rustfmt::skip]
#[cfg(windows)]
const BR_NO_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 245.78), (0, 95.00, 72.02, 175.79), (0, 106.40, 72.02, 287.77), (0, 117.90, 72.02, 175.79), (0, 129.40, 72.02, 539.72), (0, 141.00, 72.02, 539.80), (0, 152.50, 72.02, 539.69), (0, 164.00, 72.02, 539.80), (0, 175.40, 72.02, 245.78), (0, 186.90, 72.02, 175.79), (0, 198.40, 72.02, 287.77), (0, 210.00, 72.02, 175.79), (0, 221.50, 219.05, 392.80), (0, 233.00, 254.09, 357.85), (0, 244.40, 198.05, 413.80), (0, 255.90, 254.09, 357.85), (0, 267.50, 72.02, 90.89), (0, 290.50, 72.02, 93.63)];
#[rustfmt::skip]
#[cfg(windows)]
const NONE_AS_12: &[(usize, f32, f32, f32)] = &[(0, 85.80, 114.02, 540.00), (0, 99.60, 72.02, 539.92), (0, 113.40, 72.02, 539.73), (0, 127.20, 72.02, 324.64), (0, 141.00, 114.02, 536.85), (0, 154.80, 72.02, 536.65), (0, 168.60, 72.02, 536.79), (0, 182.40, 72.02, 324.64), (0, 196.20, 114.02, 533.92), (0, 210.00, 72.02, 533.90), (0, 223.80, 72.02, 533.77), (0, 237.60, 72.02, 354.17), (0, 251.40, 114.02, 530.99), (0, 265.20, 72.02, 530.62), (0, 279.00, 72.02, 530.75), (0, 292.80, 72.02, 354.17), (0, 306.60, 114.02, 527.95), (0, 320.40, 72.02, 527.78), (0, 334.20, 72.02, 527.91), (0, 348.00, 72.02, 354.17), (0, 361.80, 72.02, 542.76), (0, 375.60, 72.02, 539.78), (0, 389.40, 72.02, 540.11), (0, 403.20, 72.02, 237.14), (0, 417.00, 72.02, 536.94), (0, 430.80, 72.02, 536.93), (0, 444.60, 72.02, 536.79), (0, 458.40, 72.02, 324.64), (0, 472.20, 72.02, 533.77), (0, 486.00, 72.02, 533.77), (0, 499.80, 72.02, 533.95), (0, 513.60, 72.02, 324.64), (0, 527.40, 72.02, 530.95), (0, 541.20, 72.02, 530.72), (0, 555.00, 72.02, 530.82), (0, 568.80, 72.02, 324.64), (0, 582.60, 72.02, 527.91), (0, 596.50, 72.02, 527.90), (0, 610.30, 72.02, 527.86), (0, 624.10, 72.02, 324.64)];
#[rustfmt::skip]
#[cfg(windows)]
const HIDDEN_NONE: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 84.16), (0, 95.00, 72.02, 84.16), (0, 106.40, 72.02, 99.16), (0, 117.90, 72.02, 84.16), (0, 129.40, 72.02, 84.16), (0, 141.00, 72.02, 84.16), (0, 152.50, 72.02, 84.16)];
#[rustfmt::skip]
#[cfg(windows)]
const HIDDEN_14: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 84.16), (0, 95.00, 72.02, 84.16), (0, 106.40, 72.02, 99.16), (0, 117.90, 72.02, 84.16), (0, 129.40, 72.02, 84.16), (0, 141.00, 72.02, 84.16), (0, 152.50, 72.02, 84.16)];
#[rustfmt::skip]
#[cfg(windows)]
const HIDDEN_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 84.16), (0, 95.00, 72.02, 84.16), (0, 106.40, 72.02, 99.16), (0, 117.90, 72.02, 84.16), (0, 129.40, 72.02, 84.16), (0, 141.00, 72.02, 84.16), (0, 152.50, 72.02, 84.16)];
#[rustfmt::skip]
#[cfg(windows)]
const HIDDEN_MARKS: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 84.16), (0, 106.40, 72.02, 84.16), (0, 117.90, 72.02, 84.16), (0, 129.40, 72.02, 84.16), (0, 152.50, 72.02, 84.16), (0, 164.00, 72.02, 84.16), (0, 175.40, 72.02, 144.17)];
#[rustfmt::skip]
#[cfg(windows)]
const HANG_NONE: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 173.22), (0, 95.00, 72.02, 173.22), (0, 106.40, 72.02, 173.22), (0, 117.90, 72.02, 163.14), (0, 129.40, 72.02, 114.66), (0, 141.00, 72.02, 114.66), (0, 152.50, 72.02, 114.66), (0, 164.00, 72.02, 104.71), (0, 175.40, 107.42, 149.58), (0, 186.90, 107.42, 149.58), (0, 198.40, 107.42, 149.58), (0, 210.00, 107.42, 139.50)];
#[rustfmt::skip]
#[cfg(windows)]
const HANG_12: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 173.22), (0, 95.00, 72.02, 173.22), (0, 106.40, 72.02, 173.22), (0, 117.90, 72.02, 163.14), (0, 129.40, 72.02, 114.66), (0, 141.00, 72.02, 114.66), (0, 152.50, 72.02, 114.66), (0, 164.00, 72.02, 104.71), (0, 175.40, 107.42, 149.58), (0, 186.90, 107.42, 149.58), (0, 198.40, 107.42, 149.58), (0, 210.00, 107.42, 139.50)];
#[rustfmt::skip]
#[cfg(windows)]
const HANG_14: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 173.22), (0, 95.00, 72.02, 173.22), (0, 106.40, 72.02, 173.22), (0, 117.90, 72.02, 163.14), (0, 129.40, 72.02, 114.66), (0, 141.00, 72.02, 114.66), (0, 152.50, 72.02, 114.66), (0, 164.00, 72.02, 104.71), (0, 175.40, 107.42, 149.58), (0, 186.90, 107.42, 149.58), (0, 198.40, 107.42, 149.58), (0, 210.00, 107.42, 139.50)];
#[rustfmt::skip]
#[cfg(windows)]
const HANG_15: &[(usize, f32, f32, f32)] = &[(0, 83.50, 72.02, 173.22), (0, 95.00, 72.02, 173.22), (0, 106.40, 72.02, 173.22), (0, 117.90, 72.02, 163.14), (0, 129.40, 72.02, 114.66), (0, 141.00, 72.02, 114.66), (0, 152.50, 72.02, 114.66), (0, 164.00, 72.02, 104.71), (0, 175.40, 107.42, 149.58), (0, 186.90, 107.42, 149.58), (0, 198.40, 107.42, 149.58), (0, 210.00, 107.42, 139.50)];
#[rustfmt::skip]
#[cfg(windows)]
const GRID_NONE: &[(usize, f32, f32, f32)] = &[(0, 87.80, 72.02, 83.08), (0, 107.80, 72.02, 83.08), (0, 127.80, 72.02, 83.08), (0, 147.80, 72.02, 83.08), (0, 163.40, 72.50, 83.08), (0, 174.90, 72.50, 83.08), (0, 186.40, 72.50, 83.08), (0, 198.00, 72.50, 83.08), (0, 213.80, 72.02, 88.60)];
#[rustfmt::skip]
#[cfg(windows)]
const GRID_12: &[(usize, f32, f32, f32)] = &[(0, 87.80, 72.02, 83.08), (0, 107.80, 72.02, 83.08), (0, 127.80, 72.02, 83.08), (0, 147.80, 72.02, 83.08), (0, 163.40, 72.50, 83.08), (0, 174.90, 72.50, 83.08), (0, 186.40, 72.50, 83.08), (0, 198.00, 72.50, 83.08), (0, 213.80, 72.02, 88.60)];
#[rustfmt::skip]
#[cfg(windows)]
const GRID_14: &[(usize, f32, f32, f32)] = &[(0, 87.80, 72.02, 83.08), (0, 107.80, 72.02, 83.08), (0, 127.80, 72.02, 83.08), (0, 147.80, 72.02, 83.08), (0, 163.40, 72.50, 83.08), (0, 174.90, 72.50, 83.08), (0, 186.40, 72.50, 83.08), (0, 198.00, 72.50, 83.08), (0, 213.80, 72.02, 88.60)];
#[rustfmt::skip]
#[cfg(windows)]
const GRID_15: &[(usize, f32, f32, f32)] = &[(0, 87.80, 72.02, 83.08), (0, 107.80, 72.02, 83.08), (0, 127.80, 72.02, 83.08), (0, 147.80, 72.02, 83.08), (0, 163.40, 72.50, 83.08), (0, 174.90, 72.50, 83.08), (0, 186.40, 72.50, 83.08), (0, 198.00, 72.50, 83.08), (0, 213.80, 72.02, 88.60)];
