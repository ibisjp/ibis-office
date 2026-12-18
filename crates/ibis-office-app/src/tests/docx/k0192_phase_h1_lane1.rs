// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 1 Lane 1 end-to-end layout, PDF geometry, and raster RGB tests
//! (H0-a + H4-1..H4-4: T01, T02, T06, T07, T08, T10, T12, T17, T18).
//! All fixtures are original minimal synthetic OOXML with fictional text; reference numbers come
//! from `tasks/doc/test-design/K0192-phase-h1-vml-compat-varfont.md` §2 & §5.

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const V_NS: &str = "urn:schemas-microsoft-com:vml";
const O_NS: &str = "urn:schemas-microsoft-com:office:office";
const W10_NS: &str = "urn:schemas-microsoft-com:office:word";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

struct PdfPageInfo {
    chars: Vec<CharBox>,
    images: Vec<PdfRect>,
}

impl PdfPageInfo {
    fn find_span_x(&self, needle: &str) -> Option<(f32, f32, f32)> {
        let target: Vec<char> = needle.chars().filter(|c| !c.is_whitespace()).collect();
        let non_ws: Vec<&CharBox> = self.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
        if target.is_empty() || non_ws.len() < target.len() {
            return None;
        }
        for i in 0..=non_ws.len() - target.len() {
            if non_ws[i..i + target.len()].iter().zip(&target).all(|(c, &t)| c.ch == t) {
                let first = non_ws[i].rect_pt;
                let last = non_ws[i + target.len() - 1].rect_pt;
                return Some((first.x0, last.x1, first.y0));
            }
        }
        None
    }

    fn text_lines(&self) -> Vec<(f32, f32, f32)> {
        let mut lines: Vec<(f32, f32, f32)> = Vec::new();
        for c in &self.chars {
            if c.ch.is_whitespace() {
                continue;
            }
            if let Some(line) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 4.0) {
                line.1 = line.1.min(c.rect_pt.x0);
                line.2 = line.2.max(c.rect_pt.x1);
            } else {
                lines.push((c.rect_pt.y0, c.rect_pt.x0, c.rect_pt.x1));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        lines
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
        pages.push(PdfPageInfo {
            chars: scene.text_index.chars,
            images,
        });
        Ok(())
    })
    .expect("visit PDF scenes");
    pages
}

fn export_options(out_dir: std::path::PathBuf, name: &str, format: Format, dpi: u32) -> Options {
    Options {
        format,
        out_dir,
        name: name.to_string(),
        width: 1920,
        dpi,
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
    }
}

fn export_pdf(docx: &[u8], name: &str) -> Vec<PdfPageInfo> {
    let presentation = ibis_formats::read(docx).expect("read docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_h1_l1_{name}"));
    let options = export_options(out_dir.clone(), name, Format::Pdf, 0);
    export(presentation, &options).expect("export PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF"))
}

fn export_png(docx: &[u8], name: &str, dpi: u32) -> image::RgbaImage {
    let presentation = ibis_formats::read(docx).expect("read docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_h1_l1_png_{name}"));
    let options = export_options(out_dir.clone(), name, Format::Png, dpi);
    export(presentation, &options).expect("export PNG");
    let path = std::fs::read_dir(&out_dir)
        .expect("read png out_dir")
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "png"))
        .expect("exported PNG file");
    image::open(&path).expect("open exported PNG").to_rgba8()
}

/// 64×64 PNG with a 6px dark border `(20,20,20)` and 4 colour quadrants (red/green/blue/yellow).
fn quad_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(64, 64);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = if x < 6 || y < 6 || x >= 58 || y >= 58 {
            image::Rgba([20, 20, 20, 255])
        } else if x < 32 && y < 32 {
            image::Rgba([220, 40, 40, 255])
        } else if x >= 32 && y < 32 {
            image::Rgba([40, 180, 60, 255])
        } else if x < 32 && y >= 32 {
            image::Rgba([40, 80, 220, 255])
        } else {
            image::Rgba([230, 200, 30, 255])
        };
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("encode png");
    out.into_inner()
}

fn build_docx(body: &str, sect_pr: &str, with_image: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let rid = if with_image {
        pkg.set_bytes("word/media/img1.png", quad_png());
        Some(pkg.add_relationship("word/document.xml", REL_IMAGE, "media/img1.png", false).expect("add image rel"))
    } else {
        None
    };
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    pkg.set_bytes("word/styles.xml", styles.into_bytes());
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:v="{V_NS}" xmlns:o="{O_NS}" xmlns:w10="{W10_NS}"
            xmlns:mc="{MC_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}" xmlns:wps="{WPS_NS}">
  <w:body>
    {body}
    <w:sectPr>{sect_pr}</w:sectPr>
  </w:body>
</w:document>"#
    );
    let doc_xml = if let Some(ref id) = rid { doc_xml.replace("__RID__", id) } else { doc_xml };
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

const LETTER_SECT: &str = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#;
const A4_SECT: &str = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>"#;

fn assert_rect_near(actual: PdfRect, expected: (f32, f32, f32, f32), tol: f32, label: &str) {
    assert!(
        (actual.x0 - expected.0).abs() <= tol
            && (actual.y0 - expected.1).abs() <= tol
            && (actual.x1 - expected.2).abs() <= tol
            && (actual.y1 - expected.3).abs() <= tol,
        "{label}: expected ({:.2}, {:.2}, {:.2}, {:.2}) ± {tol}, got ({:.2}, {:.2}, {:.2}, {:.2})",
        expected.0,
        expected.1,
        expected.2,
        expected.3,
        actual.x0,
        actual.y0,
        actual.x1,
        actual.y1
    );
}

#[test]
fn k0192_h1_t01_t02_hyperlink_tab_layout_matches_word365() {
    // T01: normal TOC HYPERLINK with left tab at 2520 twips (126pt -> x=198pt) and right tab at 8320 twips.
    let body_t01 = r#"<w:p>
      <w:pPr><w:tabs><w:tab w:val="left" w:pos="2520"/><w:tab w:val="right" w:leader="dot" w:pos="8320"/></w:tabs></w:pPr>
      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
      <w:r><w:instrText xml:space="preserve"> HYPERLINK \l "_Toc001" </w:instrText></w:r>
      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
      <w:r><w:t>SECTION 1.</w:t></w:r>
      <w:r><w:tab/></w:r>
      <w:r><w:t>Overview of Sample Chapter</w:t></w:r>
      <w:r><w:tab/></w:r>
      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
      <w:r><w:instrText xml:space="preserve"> PAGEREF _Toc001 \h </w:instrText></w:r>
      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
      <w:r><w:t>1</w:t></w:r>
      <w:r><w:fldChar w:fldCharType="end"/></w:r>
      <w:r><w:fldChar w:fldCharType="end"/></w:r>
    </w:p>
    <w:p><w:bookmarkStart w:id="0" w:name="_Toc001"/><w:r><w:t>Target Heading</w:t></w:r><w:bookmarkEnd w:id="0"/></w:p>"#;
    let pages = export_pdf(&build_docx(body_t01, LETTER_SECT, false), "t01");
    assert_eq!(pages.len(), 1);
    let (sec_x0, _, sec_y) = pages[0].find_span_x("SECTION 1.").expect("SECTION 1.");
    let (ov_x0, ov_x1, ov_y) = pages[0].find_span_x("Overview of Sample Chapter").expect("Overview");
    assert!((sec_x0 - 72.0).abs() <= 1.5, "SECTION 1. x0={sec_x0}");
    assert!((ov_x0 - 198.0).abs() <= 1.0, "Overview x0={ov_x0} (Word 365: 198.05 pt)");
    assert!((ov_y - sec_y).abs() <= 2.0, "Overview must stay on same line as SECTION 1. (sec_y={sec_y}, ov_y={ov_y})");
    // Page number "1" must sit to the right of Overview on the same line.
    let trailing_digit = pages[0]
        .chars
        .iter()
        .find(|c| c.ch == '1' && c.rect_pt.x0 > ov_x1 && (c.rect_pt.y0 - sec_y).abs() <= 2.0);
    assert!(trailing_digit.is_some(), "page number 1 should be at right edge on same line");

    // T02: deleted TOC HYPERLINK stays on 1 visual line (no 2-line wrap from doubled trailing tabs).
    let body_t02 = r#"<w:p>
      <w:pPr><w:tabs><w:tab w:val="left" w:pos="2520"/><w:tab w:val="right" w:leader="dot" w:pos="8320"/></w:tabs></w:pPr>
      <w:del w:id="1" w:author="Reviewer" w:date="2026-01-01T00:00:00Z">
        <w:r><w:fldChar w:fldCharType="begin"/></w:r>
        <w:r><w:delInstrText xml:space="preserve"> HYPERLINK \l "_Toc002" </w:delInstrText></w:r>
        <w:r><w:fldChar w:fldCharType="separate"/></w:r>
        <w:r><w:delText>SECTION 1.</w:delText></w:r>
        <w:r><w:tab/></w:r>
        <w:r><w:delText>Overview of Sample Chapter</w:delText></w:r>
        <w:r><w:tab/></w:r>
        <w:r><w:fldChar w:fldCharType="begin"/></w:r>
        <w:r><w:delInstrText xml:space="preserve"> PAGEREF _Toc002 \h </w:delInstrText></w:r>
        <w:r><w:fldChar w:fldCharType="separate"/></w:r>
        <w:r><w:delText>12</w:delText></w:r>
        <w:r><w:fldChar w:fldCharType="end"/></w:r>
        <w:r><w:fldChar w:fldCharType="end"/></w:r>
      </w:del>
    </w:p>"#;
    let pages2 = export_pdf(&build_docx(body_t02, LETTER_SECT, false), "t02");
    assert_eq!(pages2.len(), 1);
    let lines = pages2[0].text_lines();
    assert!(lines.len() <= 1, "deleted HYPERLINK TOC line must not wrap into 2 lines: {lines:?}");
}

#[test]
fn k0192_h1_t06_t07_floating_vml_t75_and_negative_offset_banner_pdf() {
    // T06: h4_r2_vml_abs_t75_full -> Word 365: imgs(1)=[(108.0, 90.0, 288.0, 180.0)].
    let body_t06 = r##"<w:p>
      <w:r><w:pict>
        <v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"/>
        <v:shape id="Pic1" type="#_x0000_t75"
                 style="position:absolute;margin-left:36pt;margin-top:18pt;width:180pt;height:90pt;z-index:-251658752;mso-position-horizontal-relative:margin;mso-position-vertical-relative:text">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </w:pict></w:r>
      <w:r><w:t>First line over floating image.</w:t></w:r>
    </w:p>
    <w:p><w:r><w:t>Second line over floating image.</w:t></w:r></w:p>"##;
    let pages = export_pdf(&build_docx(body_t06, LETTER_SECT, true), "t06");
    assert_eq!(pages[0].images.len(), 1, "floating VML t75 image must be drawn");
    assert_rect_near(pages[0].images[0], (108.0, 90.0, 288.0, 180.0), 1.0, "T06");
    assert_eq!(pages[0].text_lines().len(), 2, "behind-text image must not displace body lines");

    // T07: negative-offset banner across page top.
    let banner_sect = r#"<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1147" w:right="1701" w:bottom="1147" w:left="1701"/>"#;
    let body_t07 = r##"<w:p>
      <w:r><w:pict>
        <v:shape id="Banner" type="#_x0000_t75"
                 style="position:absolute;margin-left:-85.05pt;margin-top:-57.35pt;width:599.05pt;height:154.65pt;z-index:-251658752;mso-position-horizontal-relative:text;mso-position-vertical-relative:text">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </w:pict></w:r>
      <w:r><w:t>Banner title</w:t></w:r>
    </w:p>"##;
    let pages7 = export_pdf(&build_docx(body_t07, banner_sect, true), "t07");
    assert_eq!(pages7[0].images.len(), 1, "negative-offset VML banner must be drawn");
    let b = pages7[0].images[0];
    assert!(b.x0.abs() <= 2.0, "banner x0 should be ~0pt, got {:.2}", b.x0);
    assert!((b.width() - 599.05).abs() <= 2.0, "banner width should be ~599pt, got {:.2}", b.width());
}

#[test]
fn k0192_h1_t08_floating_vml_right_wrap_square_matches_word365() {
    // T08: h4_r2_vml_abs_wrap_full -> Word 365: imgs(1)=[(379.3, 72.0, 523.3, 144.0)], 4 wrapped lines with x1 <= 371pt.
    let body_t08 = r##"<w:p>
      <w:r><w:pict>
        <v:shape id="WrapPic" type="#_x0000_t75"
                 style="position:absolute;width:144pt;height:72pt;mso-position-horizontal:right;mso-position-horizontal-relative:margin;mso-position-vertical-relative:margin">
          <v:imagedata r:id="__RID__"/>
          <w10:wrap type="square" side="left"/>
        </v:shape>
      </w:pict></w:r>
      <w:r><w:t>Alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi.</w:t></w:r>
    </w:p>"##;
    let pages = export_pdf(&build_docx(body_t08, A4_SECT, true), "t08");
    assert_eq!(pages[0].images.len(), 1);
    assert_rect_near(pages[0].images[0], (379.3, 72.0, 523.3, 144.0), 1.5, "T08");
    let lines = pages[0].text_lines();
    assert!(lines.len() >= 4, "wrapped text should flow into at least 4 lines beside image, got {}", lines.len());
    for (y, _x0, x1) in &lines {
        if *y < 144.0 {
            assert!(*x1 <= 371.0, "wrapped line at y={y:.2} extends to x1={x1:.2} > 371.0 pt");
        }
    }
}

#[test]
fn k0192_h1_t10_vml_inline_crop_removes_black_border_in_raster() {
    // T10: 25% crop on all four sides (`16384f`) removes the 6px dark border (20,20,20);
    // inside the visible frame `(72..216pt, 72..144pt)`, top-left must show red (220,40,40)
    // and zero dark border pixels may remain (matching Word 365).
    let body_t10 = r#"<w:p><w:r><w:pict>
      <v:shape style="width:144pt;height:72pt">
        <v:imagedata r:id="__RID__" croptop="16384f" cropbottom="16384f" cropleft="16384f" cropright="16384f"/>
      </v:shape>
    </w:pict></w:r></w:p>"#;
    let docx = build_docx(body_t10, LETTER_SECT, true);
    let pages = export_pdf(&docx, "t10");
    assert_eq!(pages[0].images.len(), 1);
    let png = export_png(&docx, "t10", 150);
    let sx_scale = png.width() as f32 / 612.0;
    let sy_scale = png.height() as f32 / 792.0;
    let px_at = |x_pt: f32, y_pt: f32| png.get_pixel((x_pt * sx_scale).round() as u32, (y_pt * sy_scale).round() as u32).0;
    // Frame sits at margin (72pt, 72pt) with size 144pt × 72pt.
    let top_left = px_at(72.0 + 4.0, 72.0 + 4.0);
    assert!(
        top_left[0] > 180 && top_left[1] < 80 && top_left[2] < 80,
        "T10 top-left cropped pixel should be red ~(220,40,40), got {top_left:?} (black border was not cropped)"
    );
    let top_right = px_at(216.0 - 4.0, 72.0 + 4.0);
    assert!(top_right[1] > 140 && top_right[0] < 90, "T10 top-right should be green, got {top_right:?}");
    let bot_left = px_at(72.0 + 4.0, 144.0 - 4.0);
    assert!(bot_left[2] > 170 && bot_left[0] < 90, "T10 bottom-left should be blue, got {bot_left:?}");
    let bot_right = px_at(216.0 - 4.0, 144.0 - 4.0);
    assert!(bot_right[0] > 180 && bot_right[1] > 150 && bot_right[2] < 80, "T10 bottom-right should be yellow, got {bot_right:?}");
    // Confirm zero dark border pixels `(20,20,20)` remain anywhere inside the drawn frame.
    let x_start = (72.0 * sx_scale).ceil() as u32;
    let x_end = (216.0 * sx_scale).floor() as u32;
    let y_start = (72.0 * sy_scale).ceil() as u32;
    let y_end = (144.0 * sy_scale).floor() as u32;
    let mut dark = 0usize;
    for y in y_start..y_end {
        for x in x_start..x_end {
            let p = png.get_pixel(x, y).0;
            if p[0] < 35 && p[1] < 35 && p[2] < 35 {
                dark += 1;
            }
        }
    }
    assert_eq!(dark, 0, "T10 cropped VML image must have 0 dark border pixels inside frame");
}

#[test]
fn k0192_h1_t12_vml_group_picture_rect_matches_word365() {
    // T12: h4_vml_group_picture -> Word 365: imgs(1)=[(110.0, 100.0, 270.0, 180.0)].
    let body_t12 = r#"<w:p><w:r><w:pict>
      <v:group style="position:absolute;margin-left:18pt;margin-top:18pt;width:200pt;height:100pt"
               coordorigin="0,0" coordsize="2000,1000">
        <v:shape style="left:200;top:100;width:1600;height:800">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </v:group>
    </w:pict></w:r></w:p>"#;
    let pages = export_pdf(&build_docx(body_t12, LETTER_SECT, true), "t12");
    assert_eq!(pages[0].images.len(), 1);
    assert_rect_near(pages[0].images[0], (110.0, 100.0, 270.0, 180.0), 1.0, "T12");
}

#[test]
fn k0192_h1_t17_t18_alternate_content_no_dup_srcrect_and_overflow_crop_safe() {
    // T17: DrawingML a:srcRect asymmetric crop (bottom-right yellow quadrant) + AlternateContent Choice-only.
    let body_t17 = r#"<w:p><w:r><mc:AlternateContent>
      <mc:Choice Requires="wps">
        <w:drawing><wp:inline><wp:extent cx="1828800" cy="914400"/><wp:docPr id="1" name="ChoiceCrop"/>
          <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
            <pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="ChoiceCrop"/><pic:cNvPicPr/></pic:nvPicPr>
              <pic:blipFill><a:blip r:embed="__RID__"/><a:srcRect l="50000" t="50000" r="15000" b="15000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
              <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
            </pic:pic>
          </a:graphicData></a:graphic>
        </wp:inline></w:drawing>
      </mc:Choice>
      <mc:Fallback>
        <w:pict><v:shape style="width:144pt;height:72pt"><v:imagedata r:id="__RID__"/></v:shape></w:pict>
      </mc:Fallback>
    </mc:AlternateContent></w:r></w:p>"#;
    let docx17 = build_docx(body_t17, LETTER_SECT, true);
    let pages17 = export_pdf(&docx17, "t17");
    assert_eq!(pages17[0].images.len(), 1, "AlternateContent Fallback pict must not duplicate Choice drawing");
    let png = export_png(&docx17, "t17", 150);
    let cx = ((72.0 + 72.0) * png.width() as f32 / 612.0).round() as u32;
    let cy = ((72.0 + 36.0) * png.height() as f32 / 792.0).round() as u32;
    let px = png.get_pixel(cx, cy).0;
    assert!(px[0] > 190 && px[1] > 160 && px[2] < 80, "T17 a:srcRect yellow quadrant expected, got {px:?}");

    // T18: overflowing crop (>100%) + negative crop exports cleanly without panic or NaN.
    let body_t18 = r#"<w:p><w:r><w:pict>
      <v:shape style="width:72pt;height:36pt">
        <v:imagedata r:id="__RID__" croptop="40000f" cropbottom="40000f" cropleft="-6554f"/>
      </v:shape>
    </w:pict></w:r></w:p>"#;
    let pages18 = export_pdf(&build_docx(body_t18, LETTER_SECT, true), "t18");
    assert_eq!(pages18.len(), 1);
}
