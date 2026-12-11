// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #362 T50 (test design `tasks/doc/test-design/issue-362.md`): the calls of the interpreter's Device that changed from hayro-interpret 0.7 to 0.10
//! and had no test of their own: a path filled and stroked at once (`B`), the text render modes (stroke, fill and stroke, invisible), a clip pushed and
//! popped, a stencil image, a Type3 glyph, a constant alpha, and a pattern's colour where a flat colour is drawn (the shading function's eval).

#![cfg(feature = "interpret")]

use ibis_pdf::PdfContainer;
use ibis_pdf::interpret::interpret_page_scene;
use ibis_pdf::scene::{DisplayCmd, PageScene};

/// A one-page PDF (595 x 842): `resources` is the page's resource dictionary, `content` its content stream, `extra` more objects from 5 on.
fn pdf(resources: &str, content: &[u8], extra: &[&[u8]]) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n", offsets.len());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    object(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    object(&mut out, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>");
    object(&mut out, format!("<< /Type /Page /Parent 2 0 R /Resources {resources} /Contents 4 0 R >>").as_bytes());
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    object(&mut out, &stream);
    for body in extra {
        object(&mut out, body);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for off in &offsets {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", offsets.len() + 1);
    out
}

fn scene(bytes: Vec<u8>) -> PageScene {
    let mut container = PdfContainer::from_bytes(bytes).expect("parses");
    interpret_page_scene(&mut container, 0).expect("interprets")
}

/// The paths drawn: (filled colour, stroked colour, line width, bounds width, bounds height).
fn paths(s: &PageScene) -> Vec<(Option<[u8; 4]>, Option<[u8; 4]>, f32, f32, f32)> {
    s.display_list
        .iter()
        .filter_map(|c| match c {
            DisplayCmd::DrawPath { fill_rgba, stroke_rgba, stroke_width, bounds, .. } => Some((*fill_rgba, *stroke_rgba, *stroke_width, bounds.width(), bounds.height())),
            _ => None,
        })
        .collect()
}

const HELVETICA: &str = "<< /Font << /F1 5 0 R >> >>";
const HELVETICA_FONT: &[u8] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

/// `B`: hayro 0.10 gives a path filled and stroked as one drawing (DrawMode::FillAndStroke); the scene has the fill, then the line over it.
#[test]
fn a_path_filled_and_stroked_is_both() {
    let s = scene(pdf("<< >>", b"0 0 1 rg 1 0 0 RG 4 w 50 50 100 100 re B", &[]));
    let p = paths(&s);
    assert_eq!(p.len(), 2, "{p:?}");
    assert_eq!(p[0].0, Some([0, 0, 255, 255]));
    assert_eq!(p[0].1, None);
    assert_eq!(p[1].0, None);
    assert_eq!(p[1].1, Some([255, 0, 0, 255]));
    assert!((p[1].2 - 4.0).abs() < 1e-3, "line width {}", p[1].2);
}

/// The text render modes (`Tr`): 1 strokes the glyphs, 2 fills and strokes them, 3 draws nothing; the text is read in every mode, once (hayro gives
/// `2 Tr` as the run filled and then the same run stroked: its text was read twice, "HH").
#[test]
fn text_render_modes_stroke_fill_and_hide() {
    for (mode, fills, strokes) in [(0, 1, 0), (1, 0, 1), (2, 1, 1), (3, 0, 0)] {
        let content = format!("BT /F1 24 Tf {mode} Tr 72 700 Td (H) Tj ET");
        let s = scene(pdf(HELVETICA, content.as_bytes(), &[HELVETICA_FONT]));
        let p = paths(&s);
        assert_eq!(p.iter().filter(|q| q.0.is_some()).count(), fills, "Tr {mode}: fills {p:?}");
        assert_eq!(p.iter().filter(|q| q.1.is_some()).count(), strokes, "Tr {mode}: strokes {p:?}");
        let text: String = s.text_index.chars.iter().map(|c| c.ch).collect();
        assert_eq!(text, "H", "Tr {mode}: the text read");
    }
}

/// `W n` pushes a clip, `Q` pops it (hayro 0.10's pop_clip): the two are balanced and the clip is the rectangle.
#[test]
fn a_clip_is_pushed_and_popped() {
    let s = scene(pdf("<< >>", b"q 10 10 100 50 re W n 0 0 1 rg 0 0 300 300 re f Q", &[]));
    let pushes: Vec<_> = s.display_list.iter().filter_map(|c| if let DisplayCmd::PushClip(r) = c { Some(*r) } else { None }).collect();
    let pops = s.display_list.iter().filter(|c| matches!(c, DisplayCmd::PopClip)).count();
    assert_eq!(pushes.len(), 1, "{:?}", s.display_list);
    assert_eq!(pops, 1);
    assert!((pushes[0].width() - 100.0).abs() < 1e-3 && (pushes[0].height() - 50.0).abs() < 1e-3, "{:?}", pushes[0]);
}

/// A stencil image (`/ImageMask true`, here inline) is an image of its own size placed by the matrix (hayro 0.10's ImageDrawProps).
#[test]
fn a_stencil_image_is_placed_by_the_matrix() {
    let mut content = b"q 40 0 0 20 100 100 cm BI /IM true /W 2 /H 2 /BPC 1 ID ".to_vec();
    content.extend_from_slice(&[0x80, 0x40]);
    content.extend_from_slice(b" EI Q");
    let s = scene(pdf("<< >>", &content, &[]));
    let images: Vec<_> = s.display_list.iter().filter_map(|c| if let DisplayCmd::DrawImage { bounds, width, height, .. } = c { Some((*bounds, *width, *height)) } else { None }).collect();
    assert_eq!(images.len(), 1, "{:?}", s.display_list);
    let (b, w, h) = images[0];
    assert_eq!((w, h), (2, 2));
    assert!((b.width() - 40.0).abs() < 1e-3 && (b.height() - 20.0).abs() < 1e-3, "{b:?}");
}

/// A Type3 glyph is drawn by its own content stream (hayro 0.10's Type3 interpret with the glyph's matrix): a square of the glyph's em at 20 pt.
#[test]
fn a_type3_glyph_draws_its_procedure() {
    let font = b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 6 0 R >> \
/Encoding << /Type /Encoding /Differences [97 /a] >> /FirstChar 97 /LastChar 97 /Widths [1000] /Resources << >> >>";
    let proc_body = b"1000 0 0 0 1000 1000 d1 0 0 1000 1000 re f";
    let mut proc_obj = format!("<< /Length {} >>\nstream\n", proc_body.len()).into_bytes();
    proc_obj.extend_from_slice(proc_body);
    proc_obj.extend_from_slice(b"\nendstream");
    let s = scene(pdf("<< /Font << /T3 5 0 R >> >>", b"BT /T3 20 Tf 100 100 Td (a) Tj ET", &[font, &proc_obj]));
    let p = paths(&s);
    assert_eq!(p.len(), 1, "{:?}", s.display_list);
    assert!(p[0].0.is_some());
    assert!((p[0].3 - 20.0).abs() < 1e-3 && (p[0].4 - 20.0).abs() < 1e-3, "{p:?}");
}

/// A constant alpha (`/ca` of an ExtGState) is in the colour of the fill (hayro 0.10's colour with its opacity).
#[test]
fn a_constant_alpha_is_in_the_fill() {
    let s = scene(pdf("<< /ExtGState << /G0 << /ca 0.5 >> >> >>", b"/G0 gs 1 0 0 rg 0 0 100 100 re f", &[]));
    let p = paths(&s);
    assert_eq!(p.len(), 1);
    let a = p[0].0.expect("filled")[3];
    assert!((i32::from(a) - 128).abs() <= 1, "alpha {a}");
}

/// A line stroked with an axial shading pattern is drawn in the colour the shading's function gives half way along its domain (the function's eval
/// into a buffer, hayro 0.10): red to blue, the middle is half red and half blue.
#[test]
fn a_pattern_stroke_takes_the_middle_colour() {
    let pattern = b"<< /Type /Pattern /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 100 0] \
/Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >> >>";
    let s = scene(pdf("<< /Pattern << /P0 5 0 R >> >>", b"/Pattern CS /P0 SCN 2 w 0 0 m 100 0 l S", &[pattern]));
    let p = paths(&s);
    assert_eq!(p.len(), 1, "{:?}", s.display_list);
    let c = p[0].1.expect("stroked");
    assert!((i32::from(c[0]) - 128).abs() <= 1 && c[1] == 0 && (i32::from(c[2]) - 128).abs() <= 1, "{c:?}");
}
