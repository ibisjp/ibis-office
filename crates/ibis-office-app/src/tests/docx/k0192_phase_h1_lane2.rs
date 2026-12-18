// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 1 Lane 2 end-to-end layout and PDF geometry tests
//! (H4-5 `wrapTopAndBottom` + H1-1 `external_leading_em`: T14, T15, T16, T19, T20, T21, T22, T23, T29).
//! All fixtures are minimal synthetic OOXML with fictional text; reference numbers come from
//! `tasks/doc/test-design/K0192-phase-h1-vml-compat-varfont.md` §2 & §5 (Windows Word 365 COM).

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

struct PdfPageInfo {
    chars: Vec<CharBox>,
    images: Vec<PdfRect>,
}

impl PdfPageInfo {
    /// Distinct visual lines sorted top-to-bottom as `(y0, y1, text)`.
    fn text_lines(&self) -> Vec<(f32, f32, String)> {
        let mut lines: Vec<(f32, f32, Vec<&CharBox>)> = Vec::new();
        for c in &self.chars {
            if c.ch.is_whitespace() {
                continue;
            }
            if let Some(line) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 4.0) {
                line.0 = line.0.min(c.rect_pt.y0);
                line.1 = line.1.max(c.rect_pt.y1);
                line.2.push(c);
            } else {
                lines.push((c.rect_pt.y0, c.rect_pt.y1, vec![c]));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        lines
            .into_iter()
            .map(|(y0, y1, mut cs)| {
                cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
                let s: String = cs.into_iter().map(|c| c.ch).collect();
                (y0, y1, s)
            })
            .collect()
    }
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPageInfo> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let mut pages = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        let mut images = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawImage { bounds, .. } | DisplayCmd::DrawPicture { bounds, .. } => {
                    images.push(*bounds);
                }
                _ => {}
            }
        }
        pages.push(PdfPageInfo { chars: scene.text_index.chars, images });
        Ok(())
    })
    .expect("visit PDF scenes");
    pages
}

fn export_pdf(docx: &[u8], name: &str) -> Vec<PdfPageInfo> {
    let presentation = ibis_formats::read(docx).expect("read docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_h1_l2_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(presentation, &options).expect("export PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF"))
}

fn solid_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([60, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("encode png");
    out.into_inner()
}

fn build_docx(body: &str, sect_pr: &str, styles_override: Option<&str>, settings_override: Option<&str>, with_image: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let rid = if with_image {
        pkg.set_bytes("word/media/image1.png", solid_png());
        Some(pkg.add_relationship("word/document.xml", REL_IMAGE, "media/image1.png", false).expect("add image rel"))
    } else {
        None
    };
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"><w:body>{body}{sect_pr}</w:body></w:document>"#
    );
    let doc_xml = if let Some(ref id) = rid { doc_xml.replace("rIdImg1", id) } else { doc_xml };
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    if let Some(styles) = styles_override {
        pkg.set_bytes("word/styles.xml", styles.as_bytes().to_vec());
    }
    if let Some(settings) = settings_override {
        pkg.set_bytes("word/settings.xml", settings.as_bytes().to_vec());
    }
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn letter_sect_pr(doc_grid: &str) -> String {
    format!(
        r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>{doc_grid}</w:sectPr>"#
    )
}

fn wrap_top_bottom_anchor(rel_v: &str, pos_x_emu: i64, pos_y_emu: i64, cx_emu: i64, cy_emu: i64, dist_b_emu: i64) -> String {
    format!(
        r#"<w:drawing><wp:anchor distT="0" distB="{dist_b_emu}" distL="114300" distR="114300" simplePos="0" relativeHeight="251658240" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:posOffset>{pos_x_emu}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{rel_v}"><wp:posOffset>{pos_y_emu}</wp:posOffset></wp:positionV><wp:extent cx="{cx_emu}" cy="{cy_emu}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapTopAndBottom/><wp:docPr id="1" name="Picture 1"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx_emu}" cy="{cy_emu}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing>"#
    )
}

fn single_spaced_styles(font: &str, sz_half_pt: u32) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/><w:sz w:val="{sz_half_pt}"/><w:szCs w:val="{sz_half_pt}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    )
}

/// Convert `ibis_pdf::CharBox.rect_pt.y0` (em-box top) to layout line top (pt) by measuring
/// an unfloated reference paragraph at the 72.0 pt top margin in the same font/size.
fn calibri12_y0_to_line_top() -> f32 {
    let body = r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>Reference top line.</w:t></w:r></w:p>"#;
    let docx = build_docx(body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, false);
    let pages = export_pdf(&docx, "ref_top_margin");
    let lines = pages[0].text_lines();
    72.0 - lines[0].0
}

/// K0192 Phase H1 Lane 2 T14: DrawingML `wrapTopAndBottom` with `relativeFrom="margin"`,
/// `posOffset=77470` (`6.10 pt`), `cy=475488` (`37.44 pt`), image `78.1..115.5 pt`.
/// First text line must sit below the image bottom (`>= 115.5 pt`; Word 365 COM: line top `115.54 pt`, glyph top `117.98 pt`).
#[test]
fn k0192_h1_t14_wrap_top_and_bottom_margin_offset_no_overlap() {
    let to_line_top = calibri12_y0_to_line_top();
    // 57.7 pt from margin -> 72 + 57.7 = 129.7 pt left; width 335.9 pt -> right 465.6 pt (matching §2.2 probe).
    let anchor = wrap_top_bottom_anchor("margin", 732_790, 77_470, 4_265_930, 475_488, 0);
    let body = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{anchor}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>First line below the top-and-bottom floating image.</w:t></w:r></w:p>"#
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true);
    let pages = export_pdf(&docx, "t14_margin_offset");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].images.len(), 1, "expected 1 image");
    let img = pages[0].images[0];
    assert!((img.y0 - 78.1).abs() < 1.0, "image top expected ~78.1 pt, got {}", img.y0);
    assert!((img.y1 - 115.5).abs() < 1.0, "image bottom expected ~115.5 pt, got {}", img.y1);
    let lines = pages[0].text_lines();
    assert!(!lines.is_empty(), "expected body text line");
    let line0_top = lines[0].0 + to_line_top;
    assert!(
        line0_top >= img.y1 - 0.1,
        "text line must not overlap image: line0_top={line0_top:.2} < img.y1={:.2}",
        img.y1
    );
    assert!(
        (line0_top - 115.54).abs() < 0.6,
        "line0 top expected 115.54 ± 0.6 pt (Word 365 COM glyph top 117.98 pt), got {line0_top:.2}"
    );
}

/// K0192 Phase H1 Lane 2 T15: DrawingML `wrapTopAndBottom` with `relativeFrom="margin"`,
/// `posOffset=254000` (`20.0 pt`), `cy=457200` (`36.0 pt`), image `92.0..128.0 pt`.
/// Line 1 (`14.64 pt`) fits above the image (`line_top = 72.0 pt`, Word 365 glyph top `74.40 pt`);
/// line 2 goes below (`line_top = 128.0 pt`, Word 365 glyph top `130.46 pt`).
#[test]
fn k0192_h1_t15_wrap_top_and_bottom_margin_splits_lines_above_and_below() {
    let to_line_top = calibri12_y0_to_line_top();
    let anchor = wrap_top_bottom_anchor("margin", 0, 254_000, 2_286_000, 457_200, 0);
    let long_text = "Alpha line one fills the first row completely before wrapping cleanly onto the second row below the floating figure in this synthetic paragraph.";
    let body = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{anchor}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>{long_text}</w:t></w:r></w:p>"#
    );
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true);
    let pages = export_pdf(&docx, "t15_margin_split");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].images.len(), 1);
    let img = pages[0].images[0];
    assert!((img.y0 - 92.0).abs() < 1.0, "image top expected 92.0 pt, got {}", img.y0);
    assert!((img.y1 - 128.0).abs() < 1.0, "image bottom expected 128.0 pt, got {}", img.y1);

    let lines = pages[0].text_lines();
    assert!(lines.len() >= 2, "expected at least 2 lines, got {lines:?}");
    let y0_top = lines[0].0 + to_line_top;
    let y1_top = lines[1].0 + to_line_top;
    assert!(
        (y0_top - 72.0).abs() < 0.5,
        "line 1 must stay above image at 72.0 ± 0.5 pt (Word 365 glyph top 74.40 pt), got {y0_top:.2}"
    );
    assert!(
        (y1_top - 128.0).abs() < 0.6,
        "line 2 must start below image at 128.0 ± 0.6 pt (Word 365 glyph top 130.46 pt), got {y1_top:.2}"
    );

    // Also check two-paragraph case: short para 1 ends above image, para 2 clears image bottom.
    let two_para_body = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{anchor}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>Short paragraph above image.</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>Second paragraph clears below image.</w:t></w:r></w:p>"#
    );
    let docx2 = build_docx(&two_para_body, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true);
    let pages2 = export_pdf(&docx2, "t15_two_para");
    let lines2 = pages2[0].text_lines();
    assert_eq!(lines2.len(), 2, "expected 2 lines across 2 paragraphs: {lines2:?}");
    assert!((lines2[0].0 + to_line_top - 72.0).abs() < 0.5, "para 1 above image, got {:.2}", lines2[0].0 + to_line_top);
    assert!((lines2[1].0 + to_line_top - 128.0).abs() < 0.6, "para 2 clears image bottom 128.0 pt, got {:.2}", lines2[1].0 + to_line_top);
}

/// K0192 Phase H1 Lane 2 T16: `relativeFrom="page"` (`margin_top + 20pt`), `offset_y = 0`,
/// `offset_y` exceeding page height, and `relativeFrom="paragraph"` non-regression.
#[test]
fn k0192_h1_t16_wrap_top_and_bottom_page_zero_overflow_and_paragraph_non_regression() {
    let to_line_top = calibri12_y0_to_line_top();
    let long_text = "Alpha line one fills the first row completely before wrapping cleanly onto the second row below the floating figure in this synthetic paragraph.";

    // (a) relativeFrom="page", offset_y = 72 + 20 = 92 pt (1_168_400 EMU) => matches T15 split.
    let a_page = wrap_top_bottom_anchor("page", 0, 1_168_400, 2_286_000, 457_200, 0);
    let body_page = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{a_page}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>{long_text}</w:t></w:r></w:p>"#
    );
    let p_page = export_pdf(&build_docx(&body_page, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true), "t16_page");
    let lines_page = p_page[0].text_lines();
    assert!(lines_page.len() >= 2);
    assert!((lines_page[0].0 + to_line_top - 72.0).abs() < 0.5, "page line 1 top={:.2}", lines_page[0].0 + to_line_top);
    assert!((lines_page[1].0 + to_line_top - 128.0).abs() < 0.6, "page line 2 top={:.2}", lines_page[1].0 + to_line_top);

    // (b) offset_y = 0 on margin => image 72..108, text below 108 without overlap.
    let a_zero = wrap_top_bottom_anchor("margin", 0, 0, 2_286_000, 457_200, 0);
    let body_zero = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{a_zero}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>Line below zero-offset image.</w:t></w:r></w:p>"#
    );
    let p_zero = export_pdf(&build_docx(&body_zero, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true), "t16_zero");
    assert_eq!(p_zero.len(), 1);
    assert!((p_zero[0].text_lines()[0].0 + to_line_top - 108.0).abs() < 0.6, "zero-offset line top={:.2}", p_zero[0].text_lines()[0].0 + to_line_top);

    // (c) offset_y exceeding page height (1000 pt = 12_700_000 EMU) => no panic, stays 1 page, text at top.
    let a_over = wrap_top_bottom_anchor("margin", 0, 12_700_000, 2_286_000, 457_200, 0);
    let body_over = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{a_over}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>Line stays at page top when offset exceeds page height.</w:t></w:r></w:p>"#
    );
    let p_over = export_pdf(&build_docx(&body_over, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true), "t16_overflow");
    assert_eq!(p_over.len(), 1, "overflow offset must not push blank extra page");
    assert!((p_over[0].text_lines()[0].0 + to_line_top - 72.0).abs() < 0.5, "overflow line top={:.2}", p_over[0].text_lines()[0].0 + to_line_top);

    // (d) relativeFrom="paragraph" non-regression: offset_y = 20 pt splits identically to existing behavior.
    let a_para = wrap_top_bottom_anchor("paragraph", 0, 254_000, 2_286_000, 457_200, 0);
    let body_para = format!(
        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r>{a_para}</w:r><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/></w:rPr><w:t>{long_text}</w:t></w:r></w:p>"#
    );
    let p_para = export_pdf(&build_docx(&body_para, &letter_sect_pr(""), Some(&single_spaced_styles("Calibri", 24)), None, true), "t16_para");
    let lines_para = p_para[0].text_lines();
    assert!(lines_para.len() >= 2);
    assert!((lines_para[0].0 + to_line_top - 72.0).abs() < 0.5, "paragraph line 1 top={:.2}", lines_para[0].0 + to_line_top);
    assert!((lines_para[1].0 + to_line_top - 128.0).abs() < 0.6, "paragraph line 2 top={:.2}", lines_para[1].0 + to_line_top);
}

/// Measure average line-to-line pitch (pt) across 4 identical paragraphs in `font` at `sz_half_pt` and `line_240`.
fn measure_line_pitch_pt(font: &str, sz_half_pt: u32, line_240: u32, doc_grid: &str, tag: &str) -> f32 {
    let mut body = String::new();
    for i in 1..=5 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:spacing w:after="0" w:line="{line_240}" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/><w:sz w:val="{sz_half_pt}"/><w:szCs w:val="{sz_half_pt}"/></w:rPr><w:t>Sample Line {i} Hxpq</w:t></w:r></w:p>"#
        ));
    }
    let docx = build_docx(&body, &letter_sect_pr(doc_grid), Some(&single_spaced_styles(font, sz_half_pt)), None, false);
    let pages = export_pdf(&docx, tag);
    let lines = pages[0].text_lines();
    assert_eq!(lines.len(), 5, "{tag}: expected 5 lines, got {}", lines.len());
    (lines[4].0 - lines[0].0) / 4.0
}

/// K0192 Phase H1 Lane 2 T19: `Bookman Old Style` 14pt single (1x) and double (2x) spacing,
/// with and without `docGrid linePitch="360"`, matching Windows Word 365 COM (`16.44 pt` / `32.88 pt`).
#[cfg(windows)]
#[test]
fn k0192_h1_t19_bookman_old_style_external_leading_single_and_double() {
    let dy_1x = measure_line_pitch_pt("Bookman Old Style", 28, 240, "", "t19_bookman_1x");
    assert!(
        (dy_1x - 16.44).abs() <= 0.15,
        "Bookman Old Style 14pt 1x expected 16.44 ± 0.15 pt (Word 365), got {dy_1x:.3}"
    );
    let dy_2x_nogrid = measure_line_pitch_pt("Bookman Old Style", 28, 480, "", "t19_bookman_2x_nogrid");
    let dy_2x_grid = measure_line_pitch_pt("Bookman Old Style", 28, 480, r#"<w:docGrid w:linePitch="360"/>"#, "t19_bookman_2x_grid");
    assert!(
        (dy_2x_nogrid - 32.88).abs() <= 0.20,
        "Bookman Old Style 14pt 2x (no grid) expected 32.88 ± 0.20 pt (Word 365), got {dy_2x_nogrid:.3}"
    );
    assert!(
        (dy_2x_grid - 32.88).abs() <= 0.20,
        "Bookman Old Style 14pt 2x (docGrid 360) expected 32.88 ± 0.20 pt (Word 365), got {dy_2x_grid:.3}"
    );
    assert!((dy_2x_nogrid - dy_2x_grid).abs() < 0.05, "docGrid must not shift Latin Bookman 2x pitch");
}

/// K0192 Phase H1 Lane 2 T20: All 9 reference Latin fonts at 14pt `line=240` match Windows Word 365 COM within `±0.20 pt`.
#[cfg(windows)]
#[test]
fn k0192_h1_t20_nine_latin_fonts_line_height_matches_word365() {
    let cases = [
        ("Georgia", 15.96f32, "t20_georgia"),
        ("Garamond", 15.72, "t20_garamond"),
        ("Verdana", 17.04, "t20_verdana"),
        ("Tahoma", 16.92, "t20_tahoma"),
        ("Calibri", 17.07, "t20_calibri"),
        ("Cambria", 16.44, "t20_cambria"),
        ("Palatino Linotype", 18.96, "t20_palatino"),
        ("Arial", 16.08, "t20_arial"),
        ("Times New Roman", 16.08, "t20_times"),
    ];
    for (font, word_dy, tag) in cases {
        let got = measure_line_pitch_pt(font, 28, 240, "", tag);
        assert!(
            (got - word_dy).abs() <= 0.20,
            "{font} 14pt 1x: expected Word 365 {word_dy:.2} ± 0.20 pt, got {got:.3} pt"
        );
    }
}

/// K0192 Phase H1 Lane 2 T21: East Asian / Japanese fonts keep `external_leading_em == 0.0`
/// and never double-add `hhea` lineGap (e.g. 游明朝 645/2048 = 4.41 pt at 14pt) onto `lead_em` / `ms_room`.
#[cfg(windows)]
#[test]
fn k0192_h1_t21_cjk_fonts_zero_external_leading_and_no_double_addition() {
    // Expected single-line heights at 14pt (no docGrid):
    // - 游明朝 / 游ゴシック: 1.3 * (2636/2048) * 14 = 23.42 pt (if 645/2048 were wrongly added: ~27.83 pt!)
    // - ＭＳ 明朝 / ＭＳ ゴシック / ＭＳ Ｐゴシック: (332/256) * 14 = 18.16 pt
    // - メイリオ: 1.3 * (3072/2048) * 14 = 27.30 pt
    // - BIZ UD明朝: 1.3 * (2048/2048) * 14 = 18.20 pt
    let cases = [
        ("游明朝", 23.42f32, 0.50, "t21_yumin"),
        ("游ゴシック", 23.42, 0.50, "t21_yugoth"),
        ("ＭＳ 明朝", 18.16, 0.40, "t21_msmin"),
        ("ＭＳ ゴシック", 18.16, 0.40, "t21_msgoth"),
        ("ＭＳ Ｐゴシック", 18.16, 0.40, "t21_mspgoth"),
        ("メイリオ", 27.30, 0.50, "t21_meiryo"),
        ("BIZ UD明朝", 18.20, 0.50, "t21_bizud"),
    ];
    for (font, expected, tol, tag) in cases {
        let mut body = String::new();
        for i in 1..=5 {
            body.push_str(&format!(
                r#"<w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}"/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr><w:t>日本語の行高確認 {i}</w:t></w:r></w:p>"#
            ));
        }
        let docx = build_docx(&body, &letter_sect_pr(""), Some(&single_spaced_styles(font, 28)), None, false);
        let pages = export_pdf(&docx, tag);
        let lines = pages[0].text_lines();
        assert_eq!(lines.len(), 5, "{font}: expected 5 lines");
        let dy = (lines[4].0 - lines[0].0) / 4.0;
        assert!(
            (dy - expected).abs() <= tol,
            "{font} 14pt 1x: expected {expected:.2} ± {tol:.2} pt (no external_leading double addition), got {dy:.3} pt"
        );
    }
}

/// K0192 Phase H1 Lane 2 T22: Missing font (`NonExistentFontXYZ`) falls back cleanly without panic,
/// and bundled `OFFICE_FONT_METRICS` Latin fonts keep exact `external_leading` across platforms.
#[test]
fn k0192_h1_t22_missing_font_and_office_font_face_table_fallback() {
    let dy_missing = measure_line_pitch_pt("NonExistentFontXYZ", 24, 240, "", "t22_missing");
    assert!(dy_missing.is_finite() && dy_missing > 8.0 && dy_missing < 24.0, "missing font pitch={dy_missing}");

    // Cross-OS check via `office_font_face` (independent of locally installed system fonts).
    let arial = ibis_office_render::font_metrics::office_font_face("Arial", false, false).expect("Arial in OFFICE_FONT_METRICS");
    assert!((arial.external_leading() - 67.0 / 2048.0).abs() < 1e-4);
    let tnr = ibis_office_render::font_metrics::office_font_face("Times New Roman", false, false).expect("Times New Roman in OFFICE_FONT_METRICS");
    assert!((tnr.external_leading() - 87.0 / 2048.0).abs() < 1e-4);
    let cg = ibis_office_render::font_metrics::office_font_face("Century Gothic", false, false).expect("Century Gothic in OFFICE_FONT_METRICS");
    assert!((cg.external_leading() - 71.0 / 2048.0).abs() < 1e-4);
    assert!(ibis_office_render::font_metrics::office_font_face("NonExistentFontXYZ", false, false).is_none());
}

/// K0192 Phase H1 Lane 2 T23 (D1): `compatMode=12` with missing `<w:pPrDefault>` (PHPWord structure, `en-US`)
/// keeps single spacing `14.64 ± 0.15 pt` and `0 pt` space after, matching Windows Word 365 COM (`ja-JP`).
#[test]
fn k0192_h1_t23_phpword_no_pprdefault_keeps_single_spacing_per_d1() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    );
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="12"/></w:compat><w:themeFontLang w:val="en-US"/></w:settings>"#
    );
    let mut body = String::new();
    for i in 1..=5 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>PHPWord paragraph {i} Hxpq</w:t></w:r></w:p>"#));
    }
    let docx = build_docx(&body, &letter_sect_pr(""), Some(&styles), Some(&settings), false);
    let pages = export_pdf(&docx, "t23_phpword_cm12");
    let lines = pages[0].text_lines();
    assert_eq!(lines.len(), 5, "expected 5 paragraphs on page 1");
    let dy = (lines[4].0 - lines[0].0) / 4.0;
    assert!(
        (dy - 14.64).abs() <= 0.15,
        "D1 PHPWord compatMode=12 missing pPrDefault expected 14.64 ± 0.15 pt (Word 365 COM), got {dy:.3} pt"
    );
}
