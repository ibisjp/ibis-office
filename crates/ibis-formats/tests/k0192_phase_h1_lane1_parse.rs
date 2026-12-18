// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 1 Lane 1 parser & model tests (H0-a + H4-1..H4-4: T01..T13, T17..T18).
//! All fixtures are original minimal synthetic OOXML packages constructed in memory.

use ibis_doc_model::{Block, Crop, FlowParagraph, FlowRunKind, RevisionKind, ShapeKind};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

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
const WPG_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

fn sample_png() -> Vec<u8> {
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

fn build_docx(body: &str, with_image: bool) -> (Vec<u8>, Option<String>) {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let rid = if with_image {
        pkg.set_bytes("word/media/img1.png", sample_png());
        let id = pkg.add_relationship("word/document.xml", REL_IMAGE, "media/img1.png", false).expect("add image rel");
        Some(id)
    } else {
        None
    };
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:v="{V_NS}" xmlns:o="{O_NS}" xmlns:w10="{W10_NS}"
            xmlns:mc="{MC_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"
            xmlns:wps="{WPS_NS}" xmlns:wpg="{WPG_NS}" mc:Ignorable="w14 wp14">
  <w:body>
    {body}
    <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
  </w:body>
</w:document>"#
    );
    let doc_xml = if let Some(ref id) = rid { doc_xml.replace("__RID__", id) } else { doc_xml };
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    (pkg.save(SaveOptions::default()).expect("save docx"), rid)
}

fn first_para(docx: &[u8]) -> FlowParagraph {
    let pres = ibis_formats::read(docx).expect("read docx");
    let doc = pres.flow.expect("flow doc");
    match doc.body.first().expect("first block") {
        Block::Paragraph(p) => p.clone(),
        Block::Table(_) => panic!("expected paragraph"),
    }
}

fn describe_runs(p: &FlowParagraph) -> Vec<String> {
    p.runs
        .iter()
        .map(|r| match &r.kind {
            FlowRunKind::Text(s) => format!("Text({s})"),
            FlowRunKind::Field { shown, .. } => format!("Field({shown})"),
            FlowRunKind::PageRef { shown, .. } => format!("PageRef({shown})"),
            FlowRunKind::Tab => "Tab".to_string(),
            FlowRunKind::LineBreak => "Break".to_string(),
            FlowRunKind::Picture { .. } => "Picture".to_string(),
            FlowRunKind::Shape(_) => "Shape".to_string(),
            other => format!("Other({other:?})"),
        })
        .collect()
}

// ---- H0-a: T01..T05 ----------------------------------------------------

#[test]
fn k0192_h1_t01_hyperlink_tab_order_preserved() {
    let body = r#"<w:p>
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
    </w:p>"#;
    let (bytes, _) = build_docx(body, false);
    let p = first_para(&bytes);
    assert_eq!(
        describe_runs(&p),
        vec!["Field(SECTION 1.)", "Tab", "Field(Overview of Sample Chapter)", "Tab", "PageRef(1)"]
    );
    // Roundtrip save verifies read.atoms 1:1 invariant.
    let opened = ibis_formats::save::open(bytes).expect("open for save");
    let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("roundtrip save");
    assert!(!saved.is_empty());
}

#[test]
fn k0192_h1_t02_deleted_hyperlink_tab_order_preserved() {
    let body = r#"<w:p>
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
    let (bytes, _) = build_docx(body, false);
    let p = first_para(&bytes);
    assert_eq!(
        describe_runs(&p),
        vec!["Field(SECTION 1.)", "Tab", "Field(Overview of Sample Chapter)", "Tab", "PageRef(12)"]
    );
    for r in &p.runs {
        assert_eq!(r.revision.as_ref().map(|rev| rev.kind.clone()), Some(RevisionKind::Delete));
    }
}

#[test]
fn k0192_h1_t03_hyperlink_consecutive_tabs_and_break() {
    let body = r#"<w:p>
      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
      <w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.invalid" </w:instrText></w:r>
      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
      <w:r><w:t>A</w:t></w:r>
      <w:r><w:tab/></w:r>
      <w:r><w:tab/></w:r>
      <w:r><w:br/></w:r>
      <w:r><w:t>B</w:t></w:r>
      <w:r><w:fldChar w:fldCharType="end"/></w:r>
    </w:p>"#;
    let (bytes, _) = build_docx(body, false);
    let p = first_para(&bytes);
    assert_eq!(describe_runs(&p), vec!["Field(A)", "Tab", "Tab", "Break", "Field(B)"]);
    // Save must succeed cleanly, verifying `read.atoms.len() == runs.len()`.
    let opened = ibis_formats::save::open(bytes).expect("open for save");
    opened.source.save(&opened.presentation, SaveOptions::default()).expect("save with atoms aligned");
}

#[test]
fn k0192_h1_t04_hyperlink_distinct_formats_and_tab_no_back_merge() {
    let body = r#"<w:p>
      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
      <w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.invalid" </w:instrText></w:r>
      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
      <w:r><w:rPr><w:b/></w:rPr><w:t>BoldPart</w:t></w:r>
      <w:r><w:t>NormalBefore</w:t></w:r>
      <w:r><w:tab/></w:r>
      <w:r><w:t>NormalAfter</w:t></w:r>
      <w:r><w:fldChar w:fldCharType="end"/></w:r>
    </w:p>"#;
    let (bytes, _) = build_docx(body, false);
    let p = first_para(&bytes);
    assert_eq!(describe_runs(&p), vec!["Field(BoldPart)", "Field(NormalBefore)", "Tab", "Field(NormalAfter)"]);
    assert!(p.runs[0].style.bold);
    assert!(!p.runs[1].style.bold);
    assert!(!p.runs[3].style.bold);
}

#[test]
fn k0192_h1_t05_hyperlink_without_tab_keeps_contiguous_merging() {
    let body = r#"<w:p>
      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
      <w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.invalid" </w:instrText></w:r>
      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
      <w:r><w:t>Hello </w:t></w:r>
      <w:r><w:t>World</w:t></w:r>
      <w:r><w:fldChar w:fldCharType="end"/></w:r>
    </w:p>"#;
    let (bytes, _) = build_docx(body, false);
    let p = first_para(&bytes);
    assert_eq!(describe_runs(&p), vec!["Field(Hello World)"]);
}

// ---- H4-1..H4-4: T06..T13, T17..T18 ------------------------------------

#[test]
fn k0192_h1_t06_floating_vml_t75_picture_and_t07_negative_offset() {
    // T06: type="#_x0000_t75" floating VML image behind text.
    let body_t06 = r##"<w:p>
      <w:r><w:pict>
        <v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"/>
        <v:shape id="Pic1" type="#_x0000_t75"
                 style="position:absolute;margin-left:36pt;margin-top:18pt;width:180pt;height:90pt;z-index:-251658752;mso-position-horizontal-relative:margin;mso-position-vertical-relative:text">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </w:pict></w:r>
    </w:p>"##;
    let (bytes, _) = build_docx(body_t06, true);
    let p = first_para(&bytes);
    assert_eq!(p.runs.len(), 1);
    let FlowRunKind::Shape(shape) = &p.runs[0].kind else { panic!("expected floating Shape") };
    assert!(matches!(shape.kind, ShapeKind::Picture(_)));
    let f = shape.floating.as_ref().expect("floating anchor");
    assert!(f.behind_doc);
    assert_eq!(f.offset_x, 36 * 12_700);
    assert_eq!(f.offset_y, 18 * 12_700);
    assert_eq!(f.relative_h, "margin");
    assert_eq!(f.relative_v, "paragraph");
    assert_eq!((shape.frame.width, shape.frame.height), (180 * 12_700, 90 * 12_700));

    // T07: negative offset floating VML banner.
    let body_t07 = r##"<w:p>
      <w:r><w:pict>
        <v:shape id="Banner" type="#_x0000_t75"
                 style="position:absolute;margin-left:-85.05pt;margin-top:-57.35pt;width:599.05pt;height:154.65pt;z-index:-251658752;mso-position-horizontal-relative:text;mso-position-vertical-relative:text">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </w:pict></w:r>
    </w:p>"##;
    let (bytes7, _) = build_docx(body_t07, true);
    let p7 = first_para(&bytes7);
    let FlowRunKind::Shape(s7) = &p7.runs[0].kind else { panic!("expected floating banner Shape") };
    let f7 = s7.floating.as_ref().expect("floating anchor");
    assert_eq!(f7.offset_x, (-85.05 * 12_700.0_f64).round() as i64);
    assert_eq!(f7.offset_y, (-57.35 * 12_700.0_f64).round() as i64);
    assert_eq!(f7.relative_h, "column");
    assert_eq!(f7.relative_v, "paragraph");
    assert!(f7.behind_doc);
}

#[test]
fn k0192_h1_t08_t09_vml_wrap_alignment_and_distances() {
    // T08: mso-position-horizontal:right + <w10:wrap type="square" side="left"/> + default 9pt distance.
    let body_t08 = r##"<w:p>
      <w:r><w:pict>
        <v:shape id="WrapPic" type="#_x0000_t75"
                 style="position:absolute;width:144pt;height:72pt;mso-position-horizontal:right;mso-position-horizontal-relative:margin;mso-position-vertical-relative:margin">
          <v:imagedata r:id="__RID__"/>
          <w10:wrap type="square" side="left"/>
        </v:shape>
      </w:pict></w:r>
    </w:p>"##;
    let (bytes8, _) = build_docx(body_t08, true);
    let p8 = first_para(&bytes8);
    let FlowRunKind::Shape(s8) = &p8.runs[0].kind else { panic!("expected floating Shape") };
    let f8 = s8.floating.as_ref().expect("floating anchor");
    assert_eq!(f8.align_h.as_deref(), Some("right"));
    assert_eq!(f8.relative_h, "margin");
    assert_eq!(f8.relative_v, "margin");
    assert_eq!(f8.wrap, "square");
    assert_eq!(f8.wrap_text.as_deref(), Some("left"));
    assert_eq!(f8.dist_l, 114_300);
    assert_eq!(f8.dist_r, 114_300);
    assert_eq!(f8.dist_t, 0);
    assert_eq!(f8.dist_b, 0);

    // T09: topAndBottom / tight / through + explicit wrap distances.
    for wrap_kind in ["topAndBottom", "tight", "through"] {
        let body = format!(
            r#"<w:p><w:r><w:pict>
              <v:shape style="position:absolute;width:100pt;height:50pt;mso-wrap-distance-left:18pt;mso-wrap-distance-top:12pt">
                <v:imagedata r:id="__RID__"/>
                <w10:wrap type="{wrap_kind}" side="both"/>
              </v:shape>
            </w:pict></w:r></w:p>"#
        );
        let (bytes, _) = build_docx(&body, true);
        let p = first_para(&bytes);
        let FlowRunKind::Shape(s) = &p.runs[0].kind else { panic!("expected floating Shape") };
        let f = s.floating.as_ref().expect("floating anchor");
        assert_eq!(f.wrap, wrap_kind);
        assert_eq!(f.wrap_text.as_deref(), Some("bothSides"));
        assert_eq!(f.dist_l, 18 * 12_700);
        assert_eq!(f.dist_t, 12 * 12_700);
        assert_eq!(f.dist_r, 114_300);
        assert_eq!(f.dist_b, 0);
    }
}

#[test]
fn k0192_h1_t10_t11_vml_crop_all_three_formats_inline_and_floating() {
    // T10: fixed-point 16384f (25%) inline.
    let body_t10 = r#"<w:p><w:r><w:pict>
      <v:shape style="width:144pt;height:72pt">
        <v:imagedata r:id="__RID__" croptop="16384f" cropbottom="16384f" cropleft="16384f" cropright="16384f"/>
      </v:shape>
    </w:pict></w:r></w:p>"#;
    let (bytes10, _) = build_docx(body_t10, true);
    let p10 = first_para(&bytes10);
    let FlowRunKind::Picture { look, .. } = &p10.runs[0].kind else { panic!("expected inline Picture") };
    assert_eq!(look.crop, Crop { left: 25_000, top: 25_000, right: 25_000, bottom: 25_000 });

    // T11: mixed %, decimal, 0, fixed-point on both inline and floating VML.
    let body_t11 = r#"<w:p>
      <w:r><w:pict>
        <v:shape style="width:100pt;height:50pt">
          <v:imagedata r:id="__RID__" cropleft="50%" croptop="0.5" cropright="0" cropbottom="16384f"/>
        </v:shape>
      </w:pict></w:r>
      <w:r><w:pict>
        <v:shape style="position:absolute;margin-left:10pt;margin-top:10pt;width:100pt;height:50pt">
          <v:imagedata r:id="__RID__" cropleft="50%" croptop="0.5" cropright="0" cropbottom="16384f"/>
        </v:shape>
      </w:pict></w:r>
    </w:p>"#;
    let (bytes11, _) = build_docx(body_t11, true);
    let p11 = first_para(&bytes11);
    let expected = Crop { left: 50_000, top: 50_000, right: 0, bottom: 25_000 };
    let FlowRunKind::Picture { look: inline_look, .. } = &p11.runs[0].kind else { panic!("expected inline Picture") };
    assert_eq!(inline_look.crop, expected);
    let FlowRunKind::Shape(s) = &p11.runs[1].kind else { panic!("expected floating Shape") };
    let ShapeKind::Picture(pic) = &s.kind else { panic!("expected ShapeKind::Picture") };
    assert_eq!(pic.crop, expected);
}

#[test]
fn k0192_h1_t12_t13_vml_group_transform_and_malformed_boundaries() {
    // T12: coordsize="2000,1000" linear mapping.
    let body_t12 = r#"<w:p><w:r><w:pict>
      <v:group style="position:absolute;margin-left:18pt;margin-top:18pt;width:200pt;height:100pt"
               coordorigin="0,0" coordsize="2000,1000">
        <v:shape style="left:200;top:100;width:1600;height:800">
          <v:imagedata r:id="__RID__"/>
        </v:shape>
      </v:group>
    </w:pict></w:r></w:p>"#;
    let (bytes12, _) = build_docx(body_t12, true);
    let p12 = first_para(&bytes12);
    assert_eq!(p12.runs.len(), 1);
    let FlowRunKind::Shape(s12) = &p12.runs[0].kind else { panic!("expected group picture Shape") };
    assert!(matches!(s12.kind, ShapeKind::Picture(_)));
    let f12 = s12.floating.as_ref().expect("floating");
    assert_eq!(f12.offset_x, 38 * 12_700);
    assert_eq!(f12.offset_y, 28 * 12_700);
    assert_eq!((s12.frame.width, s12.frame.height), (160 * 12_700, 80 * 12_700));

    // T13: coordsize="0,0", non-zero negative coordorigin, missing rId999, depth 20 nesting.
    let mut nested_open = String::new();
    let mut nested_close = String::new();
    for i in 0..20 {
        if i == 0 {
            nested_open.push_str(r#"<v:group style="position:absolute;width:100pt;height:100pt" coordsize="1000,1000">"#);
        } else {
            nested_open.push_str(r#"<v:group style="left:0;top:0;width:1000;height:1000" coordsize="1000,1000">"#);
        }
        nested_close.push_str("</v:group>");
    }
    let body_t13 = format!(
        r#"<w:p>
          <w:r><w:pict>
            <v:group style="position:absolute;width:100pt;height:100pt" coordsize="0,0">
              <v:shape style="left:10;top:10;width:50;height:50"><v:imagedata r:id="__RID__"/></v:shape>
            </v:group>
          </w:pict></w:r>
          <w:r><w:pict>
            <v:group style="position:absolute;margin-left:10pt;margin-top:20pt;width:200pt;height:100pt" coordorigin="-100,-50" coordsize="2000,1000">
              <v:shape style="left:0;top:0;width:1000;height:500"><v:imagedata r:id="__RID__"/></v:shape>
              <v:shape style="left:0;top:0;width:500;height:500"><v:imagedata r:id="rId999"/></v:shape>
            </v:group>
          </w:pict></w:r>
          <w:r><w:pict>{nested_open}<v:shape style="left:0;top:0;width:500;height:500"><v:imagedata r:id="__RID__"/></v:shape>{nested_close}</w:pict></w:r>
        </w:p>"#
    );
    let (bytes13, _) = build_docx(&body_t13, true);
    let p13 = first_para(&bytes13);
    // Only the valid non-zero coordorigin shape should survive (coordsize=0,0 skipped, rId999 skipped, depth 20 stopped at 16).
    assert_eq!(p13.runs.len(), 1);
    let FlowRunKind::Shape(s13) = &p13.runs[0].kind else { panic!("expected Shape") };
    let f13 = s13.floating.as_ref().expect("floating");
    // x = 10pt + (0 - (-100)) * (200pt / 2000) = 20pt; y = 20pt + (0 - (-50)) * (100pt / 1000) = 25pt.
    assert_eq!(f13.offset_x, 20 * 12_700);
    assert_eq!(f13.offset_y, 25 * 12_700);
    assert_eq!((s13.frame.width, s13.frame.height), (100 * 12_700, 50 * 12_700));
}

#[test]
fn k0192_h1_t17_non_regression_and_t18_invalid_vml_boundaries() {
    // T17: uncropped inline VML, VML textbox/line, and <mc:AlternateContent> (Choice drawing only, no Fallback pict duplication).
    let body_t17 = r#"<w:p>
      <w:r><w:pict>
        <v:shape style="width:72pt;height:36pt"><v:imagedata r:id="__RID__"/></v:shape>
      </w:pict></w:r>
      <w:r><w:pict>
        <v:line from="0pt,0pt" to="72pt,0pt" strokecolor="black" strokeweight="1pt"/>
      </w:pict></w:r>
      <w:r><mc:AlternateContent>
        <mc:Choice Requires="wps">
          <w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/><wp:docPr id="1" name="ChoicePic"/>
            <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
              <pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="ChoicePic"/><pic:cNvPicPr/></pic:nvPicPr>
                <pic:blipFill><a:blip r:embed="__RID__"/><a:srcRect l="25000" t="25000" r="25000" b="25000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
                <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
              </pic:pic>
            </a:graphicData></a:graphic>
          </wp:inline></w:drawing>
        </mc:Choice>
        <mc:Fallback>
          <w:pict><v:shape style="width:72pt;height:36pt"><v:imagedata r:id="__RID__"/></v:shape></w:pict>
        </mc:Fallback>
      </mc:AlternateContent></w:r>
    </w:p>"#;
    let (bytes17, _) = build_docx(body_t17, true);
    let p17 = first_para(&bytes17);
    // Exactly 3 runs: inline VML, VML line, Choice DrawingML picture (Fallback pict NOT duplicated).
    assert_eq!(p17.runs.len(), 3);
    assert!(matches!(&p17.runs[0].kind, FlowRunKind::Picture { look, .. } if look.crop == Crop::default()));
    assert!(matches!(&p17.runs[1].kind, FlowRunKind::Shape(s) if matches!(s.kind, ShapeKind::Line(_))));
    assert!(matches!(&p17.runs[2].kind, FlowRunKind::Picture { look, .. } if look.crop == Crop { left: 25_000, top: 25_000, right: 25_000, bottom: 25_000 }));

    // T18: overflowing crop (>100%), negative crop, zero size, missing r:id & o:relid.
    let body_t18 = r#"<w:p>
      <w:r><w:pict>
        <v:shape style="width:72pt;height:36pt">
          <v:imagedata r:id="__RID__" croptop="40000f" cropbottom="40000f" cropleft="-6554f"/>
        </v:shape>
      </w:pict></w:r>
      <w:r><w:pict>
        <v:shape style="width:0pt;height:36pt"><v:imagedata r:id="__RID__"/></v:shape>
      </w:pict></w:r>
      <w:r><w:pict>
        <v:shape style="width:72pt;height:36pt"><v:imagedata/></v:shape>
      </w:pict></w:r>
      <w:r><w:pict>
        <v:shape style="position:absolute;width:72pt;height:36pt"><v:imagedata o:relid="__RID__"/></v:shape>
      </w:pict></w:r>
    </w:p>"#;
    let (bytes18, _) = build_docx(body_t18, true);
    let p18 = first_para(&bytes18);
    // Valid overflowing/negative crop + o:relid fallback produce 2 runs; 0pt and missing relid return None cleanly.
    assert_eq!(p18.runs.len(), 2);
    let FlowRunKind::Picture { look, .. } = &p18.runs[0].kind else { panic!("expected Picture") };
    assert_eq!(look.crop.left, -10_001);
    assert!(look.crop.top > 60_000 && look.crop.bottom > 60_000);
    assert!(matches!(&p18.runs[1].kind, FlowRunKind::Shape(s) if matches!(s.kind, ShapeKind::Picture(_))));
}
