// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 5 end-to-end & unit tests (`T01`–`T21`):
//! - H5-1: Inline `<wp:inline><wpg:wgp>` group shapes (indent, `<w:br/>`, height occupancy) [T01-T03]
//! - H5-2: Header/footer `wrapSquare`/`wrapTight`/`wrapTopAndBottom` obstacle propagation & body wrap [T04-T07]
//! - H5-3: `relativeFrom="paragraph"` `space_before`-before origin in `compatMode <= 14` [T08-T10]
//! - H5-4: `wrapSquare(bothSides)` narrow-slot mid-word split prevention [T11-T12]
//! - H5-5: Line-overflowing trailing `<w:tab/>` wrap [T13-T14]
//! - H5-6: `<w:themeFontLang w:bidi>` + `<a:font script="..."/>` & Times New Roman CS fallback [T15-T16]
//! - H5-7: Empty `<w:bidi/>` paragraph line height via `szCs` / `cs_font` [T17-T18]
//! - H5-8: ECMA-376 §17.7.2 style-derived `<w:numPr>` `<w:ind>` priority vs direct `<w:numPr>` [T19-T21]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h5-pictures-rtl.md`.
//! All fixtures are minimal synthetic OOXML with invented text (zero corpus/personal data).

use crate::export::{Format, Options, export};
use ibis_doc_model::Block;
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const WPG_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const V_NS: &str = "urn:schemas-microsoft-com:vml";
const W10_NS: &str = "urn:schemas-microsoft-com:office:word";

const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_FOOTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";

const CT_NUMBERING: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const CT_FOOTER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";

// 1x1 solid red PNG (valid minimal PNG for synthetic image fixtures).
const TINY_PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const LETTER_SECT: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;

struct PdfPageInfo {
    chars: Vec<CharBox>,
    rects: Vec<PdfRect>,
    images: Vec<PdfRect>,
}

impl PdfPageInfo {
    fn visual_lines(&self) -> Vec<(f32, Vec<&CharBox>)> {
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in &self.chars {
            if c.ch.is_whitespace() {
                continue;
            }
            if let Some(line) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 4.0) {
                line.0 = line.0.min(c.rect_pt.y0);
                line.1.push(c);
            } else {
                lines.push((c.rect_pt.y0, vec![c]));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, cs) in &mut lines {
            cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        }
        lines
    }

    fn find_word(&self, needle: &str) -> Option<(f32, f32, f32)> {
        let want: Vec<char> = needle.chars().collect();
        for (y0, cs) in self.visual_lines() {
            if cs.len() < want.len() {
                continue;
            }
            for start in 0..=cs.len() - want.len() {
                if (0..want.len()).all(|j| cs[start + j].ch == want[j]) {
                    let x0 = cs[start].rect_pt.x0;
                    let x1 = cs[start + want.len() - 1].rect_pt.x1;
                    return Some((x0, x1, y0));
                }
            }
        }
        None
    }

    fn line_strings(&self) -> Vec<(f32, f32, f32, String)> {
        self.visual_lines()
            .into_iter()
            .map(|(y0, cs)| {
                let x0 = cs.first().map_or(0.0, |c| c.rect_pt.x0);
                let x1 = cs.last().map_or(0.0, |c| c.rect_pt.x1);
                let text: String = cs.iter().map(|c| c.ch).collect();
                (y0, x0, x1, text)
            })
            .collect()
    }
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPageInfo> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for (page_index, _) in page_list.iter().enumerate() {
        let scene = interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut rects = Vec::new();
        let mut images = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } if fill_rgba.is_some() => {
                    let r = PdfRect {
                        x0: rect.x0.min(rect.x1),
                        y0: rect.y0.min(rect.y1),
                        x1: rect.x0.max(rect.x1),
                        y1: rect.y0.max(rect.y1),
                    };
                    if (r.x1 - r.x0) >= 4.0 && (r.y1 - r.y0) >= 4.0 {
                        rects.push(r);
                    }
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } if fill_rgba.is_some() || stroke_rgba.is_some() => {
                    let r = PdfRect {
                        x0: bounds.x0.min(bounds.x1),
                        y0: bounds.y0.min(bounds.y1),
                        x1: bounds.x0.max(bounds.x1),
                        y1: bounds.y0.max(bounds.y1),
                    };
                    if (r.x1 - r.x0) >= 4.0 && (r.y1 - r.y0) >= 4.0 {
                        rects.push(r);
                    }
                }
                DisplayCmd::DrawImage { bounds, .. } => {
                    images.push(PdfRect {
                        x0: bounds.x0.min(bounds.x1),
                        y0: bounds.y0.min(bounds.y1),
                        x1: bounds.x0.max(bounds.x1),
                        y1: bounds.y0.max(bounds.y1),
                    });
                }
                _ => {}
            }
        }
        pages.push(PdfPageInfo {
            chars: scene.text_index.chars,
            rects,
            images,
        });
    }
    pages
}

struct ExtraPart<'a> {
    path: &'a str,
    rel_placeholder: &'a str,
    rel_type: &'a str,
    content_type: &'a str,
    bytes: Vec<u8>,
}

fn build_docx_with(
    body_xml: &str,
    sect_pr: &str,
    settings_xml: Option<&str>,
    styles_xml: Option<&str>,
    theme_xml: Option<&str>,
    extra: &[ExtraPart<'_>],
    sub_rels: &[(&str, &str, &str, &str)], // (owner_part, placeholder, rel_type, target)
) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    if let Some(s) = settings_xml {
        pkg.set_bytes("word/settings.xml", s.as_bytes().to_vec());
    }
    if let Some(st) = styles_xml {
        pkg.set_bytes("word/styles.xml", st.as_bytes().to_vec());
    }
    if let Some(th) = theme_xml {
        pkg.set_bytes("word/theme/theme1.xml", th.as_bytes().to_vec());
        let _ = pkg.set_override("word/theme/theme1.xml", CT_THEME);
        // Ensure document.xml has theme relationship (blank_file already has it, add if missing).
        let rels = pkg.relationships("word/document.xml").unwrap_or_default();
        if !rels.iter().any(|r| r.kind.ends_with("/theme")) {
            let _ = pkg.add_relationship("word/document.xml", REL_THEME, "theme/theme1.xml", false);
        }
    }
    let mut doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}" xmlns:wpg="{WPG_NS}" xmlns:wps="{WPS_NS}" xmlns:v="{V_NS}" xmlns:w10="{W10_NS}" mc:Ignorable="wpg wps"><w:body>{body_xml}{sect_pr}</w:body></w:document>"#
    );
    let mut part_texts: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
    for p in extra {
        part_texts.insert(p.path.to_string(), p.bytes.clone());
        if !p.content_type.is_empty() {
            pkg.set_override(p.path, p.content_type).expect("set override");
        } else if p.path.ends_with(".png") {
            pkg.set_override(p.path, "image/png").expect("set png override");
        }
        if !p.rel_placeholder.is_empty() {
            let target = p.path.strip_prefix("word/").unwrap_or(p.path);
            let rid = pkg
                .add_relationship("word/document.xml", p.rel_type, target, false)
                .expect("add doc rel");
            doc_xml = doc_xml.replace(p.rel_placeholder, &rid);
        }
    }
    for &(owner, placeholder, rel_type, target) in sub_rels {
        let rid = pkg.add_relationship(owner, rel_type, target, false).expect("add sub rel");
        if let Some(bytes) = part_texts.get_mut(owner) {
            if let Ok(s) = std::str::from_utf8(bytes) {
                *bytes = s.replace(placeholder, &rid).into_bytes();
            }
        }
    }
    for (path, bytes) in part_texts {
        pkg.set_bytes(&path, bytes);
    }
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save synthetic docx")
}

fn settings_compat(mode: u32, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:defaultTabStop w:val="720"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{mode}"/></w:compat>{extra}</w:settings>"#
    )
}

fn calibri_styles(extra_styles: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Times New Roman"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{extra_styles}</w:styles>"#
    )
}

pub(crate) fn export_pdf_bytes(docx: &[u8], tag: &str) -> Vec<u8> {
    if let Ok(dump_dir) = std::env::var("IBIS_K0192_H5_DUMP_PROBES") {
        let dir = std::path::PathBuf::from(dump_dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{tag}.docx")), docx);
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let unique = format!("k0192_h5_{tag}_{id}");
    let presentation = ibis_formats::read(docx).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&unique);
    let opts = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: unique.clone(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{unique}.docx")),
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
    export(presentation, &opts).expect("export docx to pdf");
    let pdf = std::fs::read(out_dir.join(format!("{unique}.pdf"))).expect("read exported pdf");
    let _ = std::fs::remove_dir_all(&out_dir);
    pdf
}

fn export_pdf_pages(docx: &[u8], tag: &str) -> Vec<PdfPageInfo> {
    read_pdf(&export_pdf_bytes(docx, tag))
}

fn inline_wgp_xml(img_rid: &str, cx: i64, cy: i64, pic_x: i64, pic_y: i64, pic_cx: i64, pic_cy: i64, rect_x: i64, rect_y: i64, rect_cx: i64, rect_cy: i64) -> String {
    format!(
        concat!(
            r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">"#,
            r#"<wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
            r#"<wp:docPr id="10" name="InlineGroup"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup">"#,
            r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/>"#,
            r#"<a:chOff x="0" y="0"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></wpg:grpSpPr>"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="11" name="ChildImg"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="{img_rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="{pic_x}" y="{pic_y}"/><a:ext cx="{pic_cx}" cy="{pic_cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"<wps:wsp><wps:cNvPr id="12" name="ChildRect"/><wps:cNvSpPr/>"#,
            r#"<wps:spPr><a:xfrm><a:off x="{rect_x}" y="{rect_y}"/><a:ext cx="{rect_cx}" cy="{rect_cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="3366CC"/></a:solidFill></wps:spPr>"#,
            r#"<wps:bodyPr/></wps:wsp>"#,
            r#"</wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing>"#
        ),
        cx = cx,
        cy = cy,
        img_rid = img_rid,
        pic_x = pic_x,
        pic_y = pic_y,
        pic_cx = pic_cx,
        pic_cy = pic_cy,
        rect_x = rect_x,
        rect_y = rect_y,
        rect_cx = rect_cx,
        rect_cy = rect_cy,
    )
}

// ============================================================================
// H5-1: Inline `<wp:inline><wpg:wgp>` group shapes (T01-T03)
// ============================================================================

#[test]
fn t01_inline_wgp_indent_br_height() {
    let wgp = inline_wgp_xml("__IMG1__", 1_828_800, 1_371_600, 0, 0, 914_400, 914_400, 457_200, 457_200, 914_400, 685_800);
    let body = format!(
        r#"<w:p><w:pPr><w:ind w:left="720"/></w:pPr><w:r><w:t>BeforeLine</w:t><w:br/><w:br/></w:r><w:r>{wgp}</w:r></w:p><w:p><w:r><w:t>AfterGroup</w:t></w:r></w:p>"#
    );
    let docx = build_docx_with(
        &body,
        LETTER_SECT,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[ExtraPart {
            path: "word/media/image1.png",
            rel_placeholder: "__IMG1__",
            rel_type: REL_IMAGE,
            content_type: "",
            bytes: TINY_PNG.to_vec(),
        }],
        &[],
    );
    // Model check: inline wgp children must NOT have a synthetic FloatingAnchor.
    let pres = ibis_formats::read(&docx).expect("read");
    let flow = pres.flow.as_ref().expect("flow");
    let shapes: Vec<&ibis_doc_model::Shape> = match &flow.body[0] {
        Block::Paragraph(p) => p
            .runs
            .iter()
            .filter_map(|r| match &r.kind {
                ibis_doc_model::FlowRunKind::Shape(s) => Some(s.as_ref()),
                _ => None,
            })
            .collect(),
        _ => panic!("expected paragraph"),
    };
    assert_eq!(shapes.len(), 2, "T01: 2 child shapes in inline group");
    assert!(shapes.iter().all(|s| s.floating.is_none()), "T01: inline wgp children must have floating=None");

    let pages = export_pdf_pages(&docx, "t01_inline_wgp");
    let p0 = &pages[0];
    let img = p0.images.first().expect("T01: image drawn");
    let child_rect = p0
        .rects
        .iter()
        .find(|r| ((r.x1 - r.x0) - 72.0).abs() < 2.0 && ((r.y1 - r.y0) - 54.0).abs() < 2.0)
        .expect("T01: child rect drawn");
    let after = p0.find_word("AfterGroup").expect("T01: AfterGroup text");

    // Margin left 72 + indent 36 = 108 pt; child rect at +36 = 144 pt.
    assert!((img.x0 - 108.0).abs() < 0.6, "T01: img.x0 expected 108.0, got {:.2}", img.x0);
    assert!(img.y0 > 95.0 && img.y0 < 103.0, "T01: img.y0 expected ~98.9 after 2 <w:br/>, got {:.2}", img.y0);
    assert!((child_rect.x0 - 144.0).abs() < 0.6, "T01: child_rect.x0 expected 144.0, got {:.2}", child_rect.x0);
    assert!((child_rect.y0 - (img.y0 + 36.0)).abs() < 0.6, "T01: child_rect.y0 expected img.y0+36, got {:.2} vs {:.2}", child_rect.y0, img.y0 + 36.0);
    // Group height is 108 pt, so AfterGroup sits below img.y0 + 108 pt (no overlap).
    assert!(after.2 >= img.y0 + 106.0, "T01: AfterGroup y={:.2} overlaps inline group bottom {:.2}", after.2, img.y0 + 108.0);
}

#[test]
fn t02_inline_wgp_boundaries() {
    let wgp1 = inline_wgp_xml("__IMG1__", 914_400, 685_800, 0, 0, 457_200, 457_200, 457_200, 228_600, 457_200, 457_200);
    let wgp2 = inline_wgp_xml("__IMG2__", 1_828_800, 914_400, 0, 0, 914_400, 914_400, 914_400, 0, 914_400, 914_400);
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t>PrefixText </w:t></w:r><w:r>{wgp1}</w:r><w:r><w:t> SuffixText</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r>{wgp2}</w:r></w:p>"#
        ),
        wgp1 = wgp1,
        wgp2 = wgp2,
    );
    let docx = build_docx_with(
        &body,
        LETTER_SECT,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[
            ExtraPart { path: "word/media/image1.png", rel_placeholder: "__IMG1__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
            ExtraPart { path: "word/media/image2.png", rel_placeholder: "__IMG2__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
        ],
        &[],
    );
    let pages = export_pdf_pages(&docx, "t02_inline_wgp_bounds");
    let p0 = &pages[0];
    let prefix = p0.find_word("PrefixText").expect("T02: PrefixText");
    let suffix = p0.find_word("SuffixText").expect("T02: SuffixText");
    assert!(suffix.0 >= prefix.1 + 70.0, "T02: SuffixText x0={:.2} must sit after 72pt inline group (prefix x1={:.2})", suffix.0, prefix.1);
    // Centered second group (width 144pt in 468pt text area): x0 = 72 + (468 - 144)/2 = 234pt.
    let img2 = p0.images.iter().find(|im| ((im.x1 - im.x0) - 72.0).abs() < 2.0).expect("T02: second group image");
    assert!((img2.x0 - 234.0).abs() < 1.5, "T02: centered group img2.x0 expected ~234.0, got {:.2}", img2.x0);
}

#[test]
fn t03_floating_wgp_and_nested_grpsp_non_regression() {
    let body = r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>1270000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>1905000</wp:posOffset></wp:positionV><wp:extent cx="1828800" cy="914400"/><wp:wrapNone/><wp:docPr id="20" name="FloatGroup"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="914400"/><a:chOff x="0" y="0"/><a:chExt cx="200" cy="100"/></a:xfrm></wpg:grpSpPr><wpg:grpSp><wpg:cNvPr id="21" name="Inner"/><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="100" y="0"/><a:ext cx="100" cy="100"/><a:chOff x="0" y="0"/><a:chExt cx="100" cy="100"/></a:xfrm></wpg:grpSpPr><wps:wsp><wps:cNvPr id="22" name="NestedRect"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="CC3333"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></wpg:grpSp></wpg:wgp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t>BodyText</w:t></w:r></w:p>"#;
    let docx = build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&calibri_styles("")), None, &[], &[]);
    let pages = export_pdf_pages(&docx, "t03_float_wgp");
    let p0 = &pages[0];
    // Page x = 100pt, inner offset = +72pt -> x0 = 172pt, y0 = 150pt, w = 72pt, h = 72pt.
    let rect = p0
        .rects
        .iter()
        .find(|r| (r.x0 - 172.0).abs() < 1.5 && (r.y0 - 150.0).abs() < 1.5)
        .expect("T03: floating nested grpSp rect at (172, 150)");
    assert!(((rect.x1 - rect.x0) - 72.0).abs() < 1.5);
    assert!(((rect.y1 - rect.y0) - 72.0).abs() < 1.5);
}

// ============================================================================
// H5-2: Header/footer `wrapSquare` obstacle propagation & body wrap (T04-T07)
// ============================================================================

#[test]
fn t04_header_wrapsquare_center_and_body_wrap() {
    let hdr = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">"#,
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>"#,
            r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="1270000" cy="1270000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="1" name="Logo"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="2" name="LogoPic"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="__HIMG1__"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing><w:t>HeaderTitleOne</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>HeaderSubtitleTwo</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>This centered third header line is intentionally long so that it must wrap into two lines beside the square logo</w:t></w:r></w:p>"#,
            r#"</w:hdr>"#
        ),
        W_NS = W_NS,
        R_NS = R_NS,
        WP_NS = WP_NS,
        A_NS = A_NS,
        PIC_NS = PIC_NS,
    );
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1080" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let body = r#"<w:p><w:r><w:t>BodyLineOneWrapsRight</w:t></w:r></w:p><w:p><w:r><w:t>BodyLineTwo</w:t></w:r></w:p>"#;
    let docx = build_docx_with(
        body,
        sect,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[
            ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: hdr.into_bytes() },
            ExtraPart { path: "word/media/hlogo.png", rel_placeholder: "", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
        ],
        &[("word/header1.xml", "__HIMG1__", REL_IMAGE, "media/hlogo.png")],
    );
    let pages = export_pdf_pages(&docx, "t04_hdr_wrapsquare");
    let p0 = &pages[0];
    let h1 = p0.find_word("HeaderTitleOne").expect("T04: H1");
    let h2 = p0.find_word("HeaderSubtitleTwo").expect("T04: H2");
    let h3_start = p0.find_word("This").expect("T04: H3 start");
    let h3_end = p0.find_word("logo").expect("T04: H3 end");
    let body1 = p0.find_word("BodyLineOneWrapsRight").expect("T04: body1");

    // Logo occupies x = 72..172 + distR(9) = 181pt; center of [181..540] is 360.5pt (full page center would be 306pt).
    let h1_mid = (h1.0 + h1.1) * 0.5;
    let h2_mid = (h2.0 + h2.1) * 0.5;
    assert!((h2_mid - h1_mid).abs() < 2.0, "T04: H2 must center in same reduced slot as H1 (h1_mid={h1_mid:.2}, h2_mid={h2_mid:.2})");
    assert!(h2_mid > 345.0, "T04: H2 mid expected ~360.5 (shifted right of logo), got {h2_mid:.2}");
    // H3 must wrap onto at least 2 lines beside logo and stay right of logo.
    assert!(h3_end.2 > h3_start.2 + 8.0, "T04: H3 must wrap to 2+ lines (start y={:.2}, end y={:.2})", h3_start.2, h3_end.2);
    assert!(h3_start.0 >= 179.0, "T04: H3 must not overlap logo (x0={:.2})", h3_start.0);
    // Body line 1 must sit below H3 AND wrap right of protruding logo (logo bottom = 36 + 100 = 136pt).
    assert!(body1.2 > h3_end.2 + 8.0, "T04: body1 y={:.2} must sit below H3 y={:.2}", body1.2, h3_end.2);
    assert!((body1.0 - 181.0).abs() < 2.0, "T04: body1 x0 expected ~181.0 (right of logo), got {:.2}", body1.0);
}

#[test]
fn t05_header_fullwidth_wgp_banner_pushes_body() {
    // Full-width (612pt = 7_772_400 EMU) banner at page (0, 0), height 90pt (1_143_000 EMU), wrapSquare.
    let hdr = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:hdr xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:wpg="{WPG_NS}" xmlns:wps="{WPS_NS}" mc:Ignorable="wpg wps">"#,
            r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="7772400" cy="1143000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="1" name="Banner"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup">"#,
            r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="7772400" cy="1143000"/><a:chOff x="0" y="0"/><a:chExt cx="7772400" cy="1143000"/></a:xfrm></wpg:grpSpPr>"#,
            r#"<wps:wsp><wps:cNvPr id="2" name="Bar"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="7772400" cy="1143000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="1F4E79"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            r#"</wpg:wgp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>HeaderBelowBanner</w:t></w:r></w:p></w:hdr>"#
        ),
        W_NS = W_NS,
        R_NS = R_NS,
        WP_NS = WP_NS,
        A_NS = A_NS,
        WPG_NS = WPG_NS,
        WPS_NS = WPS_NS,
    );
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let body = r#"<w:p><w:r><w:t>MainHeading</w:t></w:r></w:p>"#;
    let docx = build_docx_with(
        body,
        sect,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: hdr.into_bytes() }],
        &[],
    );
    let pages = export_pdf_pages(&docx, "t05_hdr_banner");
    let p0 = &pages[0];
    let hdr_txt = p0.find_word("HeaderBelowBanner").expect("T05: header text");
    let main_hdg = p0.find_word("MainHeading").expect("T05: main heading");
    assert!(hdr_txt.2 >= 90.0, "T05: header text y={:.2} must sit below 90pt banner", hdr_txt.2);
    assert!(main_hdg.2 >= hdr_txt.2 + 10.0, "T05: MainHeading y={:.2} must sit below header text y={:.2}", main_hdg.2, hdr_txt.2);
}

#[test]
fn t06_header_behind_doc_and_wrap_none_non_interference() {
    let make = |bg_xml: &str| {
        let hdr = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:wps="{WPS_NS}"><w:p>{bg_xml}<w:r><w:t>PlainHeader</w:t></w:r></w:p></w:hdr>"#
        );
        let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
        let body = r#"<w:p><w:r><w:t>BodyUnmoved</w:t></w:r></w:p>"#;
        build_docx_with(
            body,
            sect,
            Some(&settings_compat(15, "")),
            Some(&calibri_styles("")),
            None,
            &[ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: hdr.into_bytes() }],
            &[],
        )
    };
    let control = export_pdf_pages(&make(""), "t06_control");
    let behind_none = export_pdf_pages(
        &make(r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="1" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="3000000" cy="2000000"/><wp:wrapNone/><wp:docPr id="1" name="Bg"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="2000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="EEEEEE"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#),
        "t06_behind_none",
    );
    let behind_sq = export_pdf_pages(
        &make(r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="1" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="3000000" cy="2000000"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="1" name="BgSq"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="2000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="EEEEEE"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#),
        "t06_behind_sq",
    );
    let c_body = control[0].find_word("BodyUnmoved").expect("control body");
    for (label, pgs) in [("behindDoc+wrapNone", &behind_none), ("behindDoc+wrapSquare", &behind_sq)] {
        let b = pgs[0].find_word("BodyUnmoved").expect("body");
        assert!((b.0 - 72.0).abs() < 0.3, "T06 ({label}): body x0={:.2} must stay 72.0", b.0);
        assert!((b.2 - c_body.2).abs() < 0.3, "T06 ({label}): body y={:.2} must match control {:.2}", b.2, c_body.2);
    }
}

#[test]
fn t07_footer_wrapsquare_and_plain_header_non_regression() {
    let ftr = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:ftr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:wps="{WPS_NS}">"#,
            r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="914400" cy="508000"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="1" name="FtrBox"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="508000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="999999"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing><w:t>FooterLine1</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>FooterLine2Wrapped</w:t></w:r></w:p></w:ftr>"#
        ),
        W_NS = W_NS,
        R_NS = R_NS,
        WP_NS = WP_NS,
        A_NS = A_NS,
        WPS_NS = WPS_NS,
    );
    let hdr = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}"><w:p><w:r><w:t>NormalHeader</w:t></w:r></w:p></w:hdr>"#);
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:footerReference w:type="default" r:id="__FTR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let body = r#"<w:p><w:r><w:t>PlainBody</w:t></w:r></w:p>"#;
    let docx = build_docx_with(
        body,
        sect,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[
            ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: hdr.into_bytes() },
            ExtraPart { path: "word/footer1.xml", rel_placeholder: "__FTR1__", rel_type: REL_FOOTER, content_type: CT_FOOTER, bytes: ftr.into_bytes() },
        ],
        &[],
    );
    let pages = export_pdf_pages(&docx, "t07_ftr_wrapsquare");
    let p0 = &pages[0];
    let f2 = p0.find_word("FooterLine2Wrapped").expect("T07: FooterLine2Wrapped");
    let nh = p0.find_word("NormalHeader").expect("T07: NormalHeader");
    let pb = p0.find_word("PlainBody").expect("T07: PlainBody");
    // Footer box 72pt + distR 9pt -> FooterLine2Wrapped starts at 72 + 72 + 9 = 153pt.
    assert!((f2.0 - 153.0).abs() < 1.5, "T07: FooterLine2Wrapped x0 expected ~153.0, got {:.2}", f2.0);
    assert!((nh.0 - 72.0).abs() < 0.3, "T07: NormalHeader x0 expected 72.0, got {:.2}", nh.0);
    assert!((pb.0 - 72.0).abs() < 0.3, "T07: PlainBody x0 expected 72.0, got {:.2}", pb.0);
}

// ============================================================================
// H5-3: `relativeFrom="paragraph"` `space_before` origin in compatMode <= 14 (T08-T10)
// ============================================================================

fn build_posv_para_doc(compat_mode: u32, relative_v: &str, before_twips: u32) -> Vec<u8> {
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t>FirstPara</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:spacing w:before="{before}" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>"#,
            r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="{rel_v}"><wp:posOffset>127000</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="914400" cy="914400"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="1" name="AnchorPic"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="2" name="P"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="__IMG1__"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing><w:t>WrappedBody</w:t></w:r></w:p>"#
        ),
        before = before_twips,
        rel_v = relative_v,
    );
    build_docx_with(
        &body,
        LETTER_SECT,
        Some(&settings_compat(compat_mode, "")),
        Some(&calibri_styles("")),
        None,
        &[ExtraPart { path: "word/media/image1.png", rel_placeholder: "__IMG1__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() }],
        &[],
    )
}

#[test]
fn t08_posv_paragraph_space_before_compat14() {
    let p14 = export_pdf_pages(&build_posv_para_doc(14, "paragraph", 240), "t08_compat14");
    let p15 = export_pdf_pages(&build_posv_para_doc(15, "paragraph", 240), "t08_compat15");
    let img14 = p14[0].images[0];
    let img15 = p15[0].images[0];
    let wrapped = p14[0].find_word("WrappedBody").expect("T08: WrappedBody");
    assert!((img14.y0 - img15.y0).abs() < 0.4, "T08: compat14 img.y0={:.2} must match compat15 {:.2}", img14.y0, img15.y0);
    assert!((img14.y0 - 95.45).abs() < 1.0, "T08: compat14 img.y0 expected ~95.45, got {:.2}", img14.y0);
    assert!((wrapped.0 - 153.0).abs() < 0.6, "T08: WrappedBody x0 expected 153.0, got {:.2}", wrapped.0);
}

#[test]
fn t09_posv_paragraph_space_before_compat11_dml_and_vml() {
    // 1. Mid-page compatMode=11 matches compatMode=15.
    let p11 = export_pdf_pages(&build_posv_para_doc(11, "paragraph", 240), "t09_compat11");
    let p15 = export_pdf_pages(&build_posv_para_doc(15, "paragraph", 240), "t09_compat15_ref");
    assert!((p11[0].images[0].y0 - p15[0].images[0].y0).abs() < 0.4, "T09: mid-page compat11 img.y0={:.2} vs compat15 {:.2}", p11[0].images[0].y0, p15[0].images[0].y0);

    // 2. Page-top DML (before=240, +10pt -> y0 = 72 + 10 = 82pt) + mid-page VML rect (before=240, margin-top:10pt).
    let body = concat!(
        r#"<w:p><w:pPr><w:spacing w:before="240" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>"#,
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
        r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
        r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>127000</wp:posOffset></wp:positionV>"#,
        r#"<wp:extent cx="508000" cy="508000"/><wp:wrapNone/><wp:docPr id="1" name="TopDml"/><wp:cNvGraphicFramePr/>"#,
        r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
        r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="508000" cy="508000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="339933"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
        r#"</a:graphicData></a:graphic></wp:anchor></w:drawing><w:t>TopPara</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>SpacerPara</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:spacing w:before="240" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>"#,
        r##"<w:r><w:pict><v:rect id="VmlBox" style="position:absolute;margin-left:0pt;margin-top:10pt;width:40pt;height:40pt" fillcolor="#cc6600"/></w:pict><w:t>VmlPara</w:t></w:r></w:p>"##
    );
    let docx11 = build_docx_with(body, LETTER_SECT, Some(&settings_compat(11, "")), Some(&calibri_styles("")), None, &[], &[]);
    let docx15 = build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&calibri_styles("")), None, &[], &[]);
    let pgs11 = export_pdf_pages(&docx11, "t09_top_vml_11");
    let pgs15 = export_pdf_pages(&docx15, "t09_top_vml_15");
    let mut r11: Vec<f32> = pgs11[0].rects.iter().filter(|r| ((r.x1 - r.x0) - 40.0).abs() < 2.0).map(|r| r.y0).collect();
    let mut r15: Vec<f32> = pgs15[0].rects.iter().filter(|r| ((r.x1 - r.x0) - 40.0).abs() < 2.0).map(|r| r.y0).collect();
    r11.sort_by(|a, b| a.total_cmp(b));
    r15.sort_by(|a, b| a.total_cmp(b));
    assert!(r11.len() >= 2 && r15.len() >= 2, "T09: expected both DML and VML rects: r11={r11:?} r15={r15:?}");
    assert!((r11[0] - 82.0).abs() < 0.6, "T09: page-top DML y0 expected 82.0, got {:.2}", r11[0]);
    assert!((r11[1] - r15[1]).abs() < 0.6, "T09: mid-page VML compat11 y0={:.2} must match compat15 {:.2}", r11[1], r15[1]);
}

#[test]
fn t10_posv_compat15_zero_before_and_relative_line_non_regression() {
    let p_para = export_pdf_pages(&build_posv_para_doc(15, "paragraph", 240), "t10_para");
    let p_zero = export_pdf_pages(&build_posv_para_doc(14, "paragraph", 0), "t10_zero");
    let p_line = export_pdf_pages(&build_posv_para_doc(14, "line", 240), "t10_line");
    assert!((p_para[0].images[0].y0 - p_zero[0].images[0].y0).abs() < 0.4, "T10: space_before must not shift relativeFrom=paragraph");
    assert!((p_line[0].images[0].y0 - (p_para[0].images[0].y0 + 12.0)).abs() < 0.6, "T10: relativeFrom=line must remain anchored to line top (+12pt): line={:.2} vs para={:.2}", p_line[0].images[0].y0, p_para[0].images[0].y0);
}

// ============================================================================
// H5-4: `wrapSquare(bothSides)` narrow-slot word skip (T11-T12)
// ============================================================================

#[test]
fn t11_wrapsquare_bothsides_narrow_slot_no_midword_split() {
    // Text width = 468pt (margin L/R = 72pt). Place wrapSquare(bothSides) obstacle whose right edge
    // leaves right-side slots of 18, 26, 34, 48 pt respectively; fill the left slot with a deterministic
    // inline spacer so `end_word` always arrives at the exact start of the right-side slot.
    let make_para = |gap_pt: i64, end_word: &str, id: u32| {
        let obs_w_pt = 100i64;
        let left_w_pt = 468 - gap_pt - obs_w_pt;
        let spacer_w_pt = left_w_pt - 34; // "Alpha" (~26pt) + space + spacer fills left slot, leaving <8pt so end_word enters right slot.
        format!(
            concat!(
                r#"<w:p><w:pPr><w:spacing w:after="240"/></w:pPr><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
                r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{ox}</wp:posOffset></wp:positionH>"#,
                r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
                r#"<wp:extent cx="{ow}" cy="381000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/>"#,
                r#"<wp:docPr id="{id}" name="Obs{id}"/><wp:cNvGraphicFramePr/>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
                r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{ow}" cy="381000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="CCCCCC"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
                r#"</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
                r#"<w:t xml:space="preserve">Alpha </w:t></w:r>"#,
                r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{sw}" cy="101600"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
                r#"<wp:docPr id="{sid}" name="Sp{id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{sid}" name="SpP{id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="__IMG1__"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{sw}" cy="101600"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
                r#"</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#,
                r#"<w:r><w:t xml:space="preserve"> {end_word} FollowingWord</w:t></w:r></w:p>"#
            ),
            ox = left_w_pt * 12_700,
            ow = obs_w_pt * 12_700,
            sw = spacer_w_pt * 12_700,
            id = id,
            sid = id + 100,
            end_word = end_word,
        )
    };
    let body = format!(
        "{}{}{}{}{}",
        make_para(18, "Lambda18", 1),
        make_para(26, "End26", 2),
        make_para(34, "End34", 3),
        make_para(48, "Omega", 4),
        r#"<w:p><w:r><w:t>SpacerA0</w:t></w:r></w:p>"#
    );
    let docx = build_docx_with(
        &body,
        LETTER_SECT,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles("")),
        None,
        &[ExtraPart { path: "word/media/sp1.png", rel_placeholder: "__IMG1__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() }],
        &[],
    );
    let pages = export_pdf_pages(&docx, "t11_narrow_slot");
    let p0 = &pages[0];
    // Lambda18 and End26 must appear INTACT on line 2 (zero mid-word split into narrow 18/26pt right slots!).
    let lam = p0.find_word("Lambda18").unwrap_or_else(|| panic!("T11: Lambda18 must not be split across lines; lines={:?}", p0.line_strings()));
    let end26 = p0.find_word("End26").unwrap_or_else(|| panic!("T11: End26 must not be split across lines; lines={:?}", p0.line_strings()));
    assert!((lam.0 - 72.0).abs() < 1.5, "T11: Lambda18 expected wrapped intact to x0=72pt, got {:.2}", lam.0);
    assert!((end26.0 - 72.0).abs() < 1.5, "T11: End26 expected wrapped intact to x0=72pt, got {:.2}", end26.0);
    // End34 (~29pt) fits in 34pt right slot (x >= 72 + 468 - 34 = 506pt), Omega (~33pt) fits in 48pt right slot (x >= 72 + 468 - 48 = 492pt).
    let end34 = p0.find_word("End34").expect("T11: End34 intact");
    let omega = p0.find_word("Omega").expect("T11: Omega intact");
    assert!(end34.0 >= 504.0, "T11: End34 expected in 34pt right slot (>=504pt), got x0={:.2}", end34.0);
    assert!(omega.0 >= 490.0, "T11: Omega expected in 48pt right slot (>=490pt), got x0={:.2}", omega.0);
    assert!(p0.find_word("SpacerA0").is_some(), "T11: SpacerA0 present");
}

#[test]
fn t12_wrapsquare_narrow_slot_boundaries() {
    // (a) 80-char unbreakable token wider than full_room beside obstacle -> no infinite loop.
    // (b) Centered obstacle leaving 18pt left + 18pt right -> English word skips both slots and lands below obstacle.
    // (c) CJK text beside bothSides obstacle -> fills both left and right slots character-by-character.
    let long_word = "W".repeat(80);
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>228600</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="5486400" cy="381000"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="1" name="CenterWide"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="5486400" cy="381000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="DDDDDD"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing><w:t>SkippedBelowBox</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>{long_word}</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>2540000</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="2540000" cy="381000"/><wp:wrapSquare wrapText="bothSides"/>"#,
            r#"<wp:docPr id="2" name="CjkObs"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2540000" cy="381000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="CCCCCC"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing>"#,
            r#"<w:t>あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろ</w:t></w:r></w:p>"#
        ),
        long_word = long_word,
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&calibri_styles("")), None, &[], &[]);
    let pages = export_pdf_pages(&docx, "t12_narrow_bounds");
    let p0 = &pages[0];
    let skipped = p0.find_word("SkippedBelowBox").expect("T12: SkippedBelowBox intact");
    // Obstacle starts at y=72, height=30pt -> SkippedBelowBox sits below y=102pt at x=72pt.
    assert!(skipped.2 >= 100.0, "T12: SkippedBelowBox y={:.2} must sit below 30pt obstacle (y>=100)", skipped.2);
    assert!((skipped.0 - 72.0).abs() < 1.0, "T12: SkippedBelowBox x0 expected 72.0, got {:.2}", skipped.0);
    // 80 W's all rendered across wrapped lines.
    let w_count = p0.chars.iter().filter(|c| c.ch == 'W').count();
    assert_eq!(w_count, 80, "T12: all 80 chars of super-long word must render");
    // CJK text fills right-side slot past obstacle (x = 72 + 200 + 200 = 472pt).
    assert!(p0.chars.iter().any(|c| c.rect_pt.x0 >= 470.0 && c.ch > '\u{3000}'), "T12: CJK characters must still use right-side slot");
}

// ============================================================================
// H5-5: Line-overflowing trailing `<w:tab/>` wrap (T13-T14)
// ============================================================================

#[test]
fn t13_trailing_tab_overflow_wraps_and_inbounds_stays() {
    let inline_pic = |rid: &str, cx: i64, cy: i64, id: u32| {
        format!(
            concat!(
                r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
                r#"<wp:docPr id="{id}" name="Pic{id}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="P{id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
                r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#
            ),
            cx = cx,
            cy = cy,
            id = id,
            rid = rid,
        )
    };
    // Text width = 468pt, default tab = 36pt.
    // Case 1: <tab/> (36pt) + pic1 (200pt) + pic2 (200pt) = 436pt -> <tab/> advances to 468pt (fits), 2nd <tab/> to 504pt (>468pt) -> wraps!
    // Case 2: pic3 (100pt) + <tab/> (to 108pt <= 468pt) -> stays 1 line!
    let make = |with_trailing_overflow_tabs: bool| {
        let extra_tabs = if with_trailing_overflow_tabs { "<w:tab/><w:tab/>" } else { "" };
        let body = format!(
            concat!(
                r#"<w:p><w:r><w:tab/>{p1}{p2}{extra_tabs}</w:r></w:p>"#,
                r#"<w:p><w:r><w:t>AfterOverflow</w:t></w:r></w:p>"#,
                r#"<w:p><w:r>{p3}<w:tab/></w:r></w:p>"#,
                r#"<w:p><w:r><w:t>AfterInBounds</w:t></w:r></w:p>"#
            ),
            p1 = inline_pic("__IMG1__", 2_540_000, 762_000, 1),
            p2 = inline_pic("__IMG2__", 2_540_000, 762_000, 2),
            p3 = inline_pic("__IMG3__", 1_270_000, 508_000, 3),
            extra_tabs = extra_tabs,
        );
        build_docx_with(
            &body,
            LETTER_SECT,
            Some(&settings_compat(15, "")),
            Some(&calibri_styles("")),
            None,
            &[
                ExtraPart { path: "word/media/i1.png", rel_placeholder: "__IMG1__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
                ExtraPart { path: "word/media/i2.png", rel_placeholder: "__IMG2__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
                ExtraPart { path: "word/media/i3.png", rel_placeholder: "__IMG3__", rel_type: REL_IMAGE, content_type: "", bytes: TINY_PNG.to_vec() },
            ],
            &[],
        )
    };
    let with_tabs = export_pdf_pages(&make(true), "t13_trailing_tab_wrap");
    let no_tabs = export_pdf_pages(&make(false), "t13_no_trailing_tab");
    let y_with = with_tabs[0].find_word("AfterOverflow").expect("T13: AfterOverflow").2;
    let y_without = no_tabs[0].find_word("AfterOverflow").expect("T13: AfterOverflow ref").2;
    // Overflowing trailing tab adds 1 text line (~13.4pt).
    assert!((y_with - y_without - 13.4).abs() < 2.0, "T13: overflowing trailing tab must add 1 line (y_with={y_with:.2}, y_without={y_without:.2})");
    // In-bounds trailing tab after p3 (40pt high) must NOT add an extra line: AfterInBounds sits directly below p3 (~40pt + line_h of AfterOverflow).
    let y_in_with = with_tabs[0].find_word("AfterInBounds").expect("T13: AfterInBounds").2;
    let delta_inbounds = y_in_with - y_with;
    assert!(delta_inbounds < 60.0, "T13: in-bounds trailing tab must not add an extra blank line (delta={delta_inbounds:.2})");
}

#[test]
fn t14_trailing_tab_boundaries() {
    let body = concat!(
        r#"<w:p><w:r><w:t>ShortText</w:t><w:tab/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>AfterShort</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA</w:t><w:tab/><w:tab/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>AfterLong</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:tab/></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>AfterEmptyTab</w:t></w:r></w:p>"#
    );
    let body_no_tab = body.replace("<w:tab/>", "");
    let p_tab = export_pdf_pages(&build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&calibri_styles("")), None, &[], &[]), "t14_tabs");
    let p_no = export_pdf_pages(&build_docx_with(&body_no_tab, LETTER_SECT, Some(&settings_compat(15, "")), Some(&calibri_styles("")), None, &[], &[]), "t14_notabs");

    let s_tab = p_tab[0].find_word("AfterShort").expect("AfterShort").2;
    let s_no = p_no[0].find_word("AfterShort").expect("AfterShort ref").2;
    assert!((s_tab - s_no).abs() < 0.2, "T14(a): in-bounds trailing tab must not add a line ({s_tab:.2} vs {s_no:.2})");

    let l_tab = p_tab[0].find_word("AfterLong").expect("AfterLong").2;
    let l_no = p_no[0].find_word("AfterLong").expect("AfterLong ref").2;
    assert!(l_tab > l_no + 10.0, "T14(b): overflowing trailing tab after text must add 1 line ({l_tab:.2} vs {l_no:.2})");

    let e_tab = p_tab[0].find_word("AfterEmptyTab").expect("AfterEmptyTab").2;
    let delta_empty = e_tab - l_tab;
    assert!(delta_empty < 35.0, "T14(c): empty paragraph with 1 tab must stay 1 line (delta={delta_empty:.2})");
}

// ============================================================================
// H5-6: `<w:themeFontLang w:bidi>` + `<a:font script="..."/>` (T15-T16)
// ============================================================================

fn bidi_theme_xml(major_cs: &str, minor_cs: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<a:theme xmlns:a="{A_NS}" name="TestTheme"><a:themeElements>"#,
            r#"<a:clrScheme name="Office"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>"#,
            r#"<a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2>"#,
            r#"<a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2>"#,
            r#"<a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4>"#,
            r#"<a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6>"#,
            r#"<a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme>"#,
            r#"<a:fontScheme name="Office">"#,
            r#"<a:majorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface="{major_cs}"/>"#,
            r#"<a:font script="Jpan" typeface="MS Gothic"/><a:font script="Arab" typeface="Times New Roman"/><a:font script="Hebr" typeface="David"/></a:majorFont>"#,
            r#"<a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface="{minor_cs}"/>"#,
            r#"<a:font script="Jpan" typeface="Yu Mincho"/><a:font script="Arab" typeface="Arial"/><a:font script="Hebr" typeface="David"/></a:minorFont>"#,
            r#"</a:fontScheme>"#,
            r#"<a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>"#,
            r#"<a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>"#,
            r#"<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>"#,
            r#"<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>"#,
            r#"</a:themeElements></a:theme>"#
        ),
        A_NS = A_NS,
        major_cs = major_cs,
        minor_cs = minor_cs,
    )
}

#[test]
fn t15_theme_bidi_font_with_theme_font_lang() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:eastAsiaTheme="minorEastAsia" w:hAnsiTheme="minorHAnsi" w:cstheme="minorBidi"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr/></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:rFonts w:asciiTheme="majorHAnsi" w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi" w:cstheme="majorBidi"/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr></w:style></w:styles>"#
    );
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>مرحبا بالعالم العربي</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>نص عربي بخط الموضوع</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>שלום עולם בעברית</w:t></w:r></w:p>"#
    );
    let docx = build_docx_with(
        body,
        LETTER_SECT,
        Some(&settings_compat(15, r#"<w:themeFontLang w:val="en-US" w:eastAsia="ja-JP" w:bidi="ar-SA"/>"#)),
        Some(&styles),
        Some(&bidi_theme_xml("", "")),
        &[],
        &[],
    );
    let pres = ibis_formats::read(&docx).expect("read t15");
    let flow = pres.flow.as_ref().expect("flow");
    let Block::Paragraph(p0) = &flow.body[0] else { panic!("p0") };
    let Block::Paragraph(p1) = &flow.body[1] else { panic!("p1") };
    assert_eq!(p0.runs[0].style.cs_font.as_deref(), Some("Times New Roman"), "T15: majorBidi with ar-SA must resolve to Times New Roman");
    assert_eq!(p1.runs[0].style.cs_font.as_deref(), Some("Arial"), "T15: minorBidi with ar-SA must resolve to Arial");
    // PDF check: exports cleanly and does NOT embed Cambria or Calibri for these RTL lines.
    let pdf = export_pdf_bytes(&docx, "t15_theme_bidi_tfl");
    let pages = read_pdf(&pdf);
    assert_eq!(pages.len(), 1);
    assert!(pages[0].visual_lines().len() >= 3, "T15: all 3 RTL lines rendered");
}

#[test]
fn t16_theme_bidi_fallback_and_explicit_cs_and_jpan() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:eastAsiaTheme="minorEastAsia" w:hAnsiTheme="minorHAnsi" w:cstheme="minorBidi"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr/></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:rFonts w:asciiTheme="majorHAnsi" w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi" w:cstheme="majorBidi"/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr></w:style></w:styles>"#
    );
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>عنوان</w:t></w:r></w:p><w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>متن</w:t></w:r></w:p>"#;

    // (a) No themeFontLang + empty <a:cs typeface=""/> -> fallback Times New Roman (never Cambria/Calibri), Jpan unchanged.
    let docx_no_tfl = build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&styles), Some(&bidi_theme_xml("", "")), &[], &[]);
    let pres = ibis_formats::read(&docx_no_tfl).expect("read t16a");
    let flow = pres.flow.as_ref().expect("flow");
    let Block::Paragraph(p0) = &flow.body[0] else { panic!("p0") };
    let Block::Paragraph(p1) = &flow.body[1] else { panic!("p1") };
    assert_eq!(p0.runs[0].style.cs_font.as_deref(), Some("Times New Roman"), "T16(a): majorBidi fallback must be Times New Roman");
    assert_eq!(p1.runs[0].style.cs_font.as_deref(), Some("Times New Roman"), "T16(a): minorBidi fallback must be Times New Roman");
    assert_eq!(p1.runs[0].style.east_asian_font.as_deref(), Some("Yu Mincho"), "T16(a): Jpan eastAsiaTheme non-regression");

    // (b) Explicit non-empty <a:cs typeface="Tahoma"/> takes priority over themeFontLang.
    let docx_explicit = build_docx_with(
        body,
        LETTER_SECT,
        Some(&settings_compat(15, r#"<w:themeFontLang w:bidi="ar-SA"/>"#)),
        Some(&styles),
        Some(&bidi_theme_xml("Tahoma", "Tahoma")),
        &[],
        &[],
    );
    let pres_exp = ibis_formats::read(&docx_explicit).expect("read t16b");
    let Block::Paragraph(pe1) = &pres_exp.flow.as_ref().unwrap().body[1] else { panic!("pe1") };
    assert_eq!(pe1.runs[0].style.cs_font.as_deref(), Some("Tahoma"), "T16(b): explicit <a:cs> wins over <a:font script>");

    // (c) Hebrew themeFontLang w:bidi="he-IL" resolves to <a:font script="Hebr" typeface="David"/>.
    let docx_he = build_docx_with(
        body,
        LETTER_SECT,
        Some(&settings_compat(15, r#"<w:themeFontLang w:bidi="he-IL"/>"#)),
        Some(&styles),
        Some(&bidi_theme_xml("", "")),
        &[],
        &[],
    );
    let pres_he = ibis_formats::read(&docx_he).expect("read t16c");
    let Block::Paragraph(ph1) = &pres_he.flow.as_ref().unwrap().body[1] else { panic!("ph1") };
    assert_eq!(ph1.runs[0].style.cs_font.as_deref(), Some("David"), "T16(c): he-IL resolves Hebr script font David");
}

// ============================================================================
// H5-7: Empty `<w:bidi/>` paragraph line height via `szCs` (T17-T18)
// ============================================================================

#[test]
fn t17_bidi_empty_paragraph_uses_szcs() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    );
    let body = concat!(
        r#"<w:p><w:r><w:t>LineOne</w:t></w:r></w:p>"#,
        // Empty bidi paragraph WITHOUT <w:rtl/> in pPr/rPr: sz=10pt, szCs=18pt.
        r#"<w:p><w:pPr><w:bidi/><w:rPr><w:sz w:val="20"/><w:szCs w:val="36"/></w:rPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>LineTwo</w:t></w:r></w:p>"#,
        // Empty bidi paragraph WITH <w:rtl/> in pPr/rPr: sz=10pt, szCs=18pt.
        r#"<w:p><w:pPr><w:bidi/><w:rPr><w:rtl/><w:sz w:val="20"/><w:szCs w:val="36"/></w:rPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>LineThree</w:t></w:r></w:p>"#
    );
    let docx = build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&styles), None, &[], &[]);
    let pages = export_pdf_pages(&docx, "t17_bidi_empty_szcs");
    let p0 = &pages[0];
    let y1 = p0.find_word("LineOne").expect("LineOne").2;
    let y2 = p0.find_word("LineTwo").expect("LineTwo").2;
    let y3 = p0.find_word("LineThree").expect("LineThree").2;
    // Each Line is 10pt (~11.5pt height); each empty bidi para is 18pt (~20.55pt height).
    // Step from LineOne to LineTwo = 11.5 + 20.55 = ~32.05pt (with bug it was 11.5 + 11.5 = 23.0pt).
    let step1 = y2 - y1;
    let step2 = y3 - y2;
    assert!((step1 - 32.0).abs() < 1.5, "T17: empty bidi para (no rtl) step expected ~32.0pt, got {step1:.2}");
    assert!((step2 - 32.0).abs() < 1.5, "T17: empty bidi para (with rtl) step expected ~32.0pt, got {step2:.2}");
}

#[test]
fn t18_bidi_empty_para_small_szcs_and_ltr_non_regression() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    );
    let body = concat!(
        r#"<w:p><w:r><w:t>StartA</w:t></w:r></w:p>"#,
        // (a) BiDi empty para with smaller szCs=20 (10pt) vs sz=36 (18pt) -> uses 10pt!
        r#"<w:p><w:pPr><w:bidi/><w:rPr><w:sz w:val="36"/><w:szCs w:val="20"/></w:rPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>MidB</w:t></w:r></w:p>"#,
        // (b) LTR empty para with sz=20 (10pt) vs szCs=36 (18pt) -> uses 10pt (#400 G7 non-regression)!
        r#"<w:p><w:pPr><w:rPr><w:sz w:val="20"/><w:szCs w:val="36"/></w:rPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>EndC</w:t></w:r></w:p>"#
    );
    let docx = build_docx_with(body, LETTER_SECT, Some(&settings_compat(15, "")), Some(&styles), None, &[], &[]);
    let pages = export_pdf_pages(&docx, "t18_bidi_small_and_ltr");
    let p0 = &pages[0];
    let ya = p0.find_word("StartA").expect("StartA").2;
    let yb = p0.find_word("MidB").expect("MidB").2;
    let yc = p0.find_word("EndC").expect("EndC").2;
    // Both empty paragraphs must take ~11.5pt (10pt font), so step = ~23.0pt (NOT ~32.0pt).
    assert!(((yb - ya) - 23.0).abs() < 1.5, "T18(a): bidi empty para with small szCs expected ~23.0pt step, got {:.2}", yb - ya);
    assert!(((yc - yb) - 23.0).abs() < 1.5, "T18(b): LTR empty para must ignore szCs (expected ~23.0pt step), got {:.2}", yc - yb);
}

// ============================================================================
// H5-8: ECMA-376 §17.7.2 style-derived `<w:numPr>` `<w:ind>` priority (T19-T21)
// ============================================================================

fn build_h5_8_numbering_doc() -> Vec<u8> {
    // Levels all set left=1080 (54pt), hanging=360 (18pt) -> bullet at 72 + 54 - 18 = 108.0pt.
    let numbering = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W_NS}">"#,
            // abs 1: linked to StyleA, ind left=1080 hanging=360 (lvl bullet = 108pt)
            r#"<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="StyleA"/><w:lvlText w:val="A%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1080" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#,
            // abs 2: linked to StyleB, ind left=1080 hanging=360
            r#"<w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="StyleB"/><w:lvlText w:val="B%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1080" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#,
            // abs 3: NO pStyle link, ind left=1080 hanging=360 (used by StyleC, StyleE, StyleF, ParentG, and direct Case D)
            r#"<w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="C%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1080" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>"#,
            r#"<w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num>"#,
            r#"<w:num w:numId="3"><w:abstractNumId w:val="3"/></w:num>"#,
            r#"</w:numbering>"#
        ),
        W_NS = W_NS,
    );
    let extra_styles = concat!(
        // Case A: pStyle linked, style ind left=360 hanging=360 -> bullet at 72 + 18 - 18 = 72.0pt
        r#"<w:style w:type="paragraph" w:styleId="StyleA"><w:name w:val="StyleA"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:ind w:left="360" w:hanging="360"/></w:pPr></w:style>"#,
        // Case B: pStyle linked, style ind left=756 hanging=360 -> bullet at 72 + 37.8 - 18 = 91.8pt
        r#"<w:style w:type="paragraph" w:styleId="StyleB"><w:name w:val="StyleB"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr><w:ind w:left="756" w:hanging="360"/></w:pPr></w:style>"#,
        // Case C: NO pStyle link, style ind left=660 hanging=360 -> bullet at 72 + 33 - 18 = 87.0pt
        r#"<w:style w:type="paragraph" w:styleId="StyleC"><w:name w:val="StyleC"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr><w:ind w:left="660" w:hanging="360"/></w:pPr></w:style>"#,
        // Case D: ListParagraph with style ind left=720 (NO numPr in style), paragraph sets direct numPr -> lvl wins (bullet 108.0pt)
        r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="720"/></w:pPr></w:style>"#,
        // Case E: style sets ONLY left=500 (25pt), NO hanging -> left=25pt from style + hanging=18pt inherited from lvl -> bullet at 72 + 25 - 18 = 79.0pt, text at 97.0pt
        r#"<w:style w:type="paragraph" w:styleId="StyleE"><w:name w:val="StyleE"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr><w:ind w:left="500"/></w:pPr></w:style>"#,
        // Case F: style has numPr, NO ind -> inherits lvl fully -> bullet at 108.0pt
        r#"<w:style w:type="paragraph" w:styleId="StyleF"><w:name w:val="StyleF"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr></w:style>"#,
        // Case G: ParentG has numPr, ChildG overrides ind left=560 hanging=360 -> bullet at 72 + 28 - 18 = 82.0pt
        r#"<w:style w:type="paragraph" w:styleId="ParentG"><w:name w:val="ParentG"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="ChildG"><w:name w:val="ChildG"/><w:basedOn w:val="ParentG"/><w:pPr><w:ind w:left="560" w:hanging="360"/></w:pPr></w:style>"#,
    );
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="StyleA"/></w:pPr><w:r><w:t>CaseAText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="StyleB"/></w:pPr><w:r><w:t>CaseBText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="StyleC"/></w:pPr><w:r><w:t>CaseCText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>CaseDText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="StyleE"/></w:pPr><w:r><w:t>CaseEText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="StyleF"/></w:pPr><w:r><w:t>CaseFText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="ChildG"/></w:pPr><w:r><w:t>CaseGText</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr><w:ind w:left="1440" w:hanging="360"/></w:pPr><w:r><w:t>CaseD2Text</w:t></w:r></w:p>"#,
    );
    build_docx_with(
        body,
        LETTER_SECT,
        Some(&settings_compat(15, "")),
        Some(&calibri_styles(extra_styles)),
        None,
        &[ExtraPart {
            path: "word/numbering.xml",
            rel_placeholder: "__NUM_UNUSED__",
            rel_type: REL_NUMBERING,
            content_type: CT_NUMBERING,
            bytes: numbering.into_bytes(),
        }],
        &[],
    )
}

#[test]
fn t19_style_numpr_ind_overrides_lvl_cases_abc() {
    let docx = build_h5_8_numbering_doc();
    let pages = export_pdf_pages(&docx, "t19_t20_t21_style_numpr");
    let p0 = &pages[0];
    let lines = p0.line_strings();
    let find_line_x0 = |marker: &str| -> f32 {
        lines
            .iter()
            .find(|(_, _, _, t)| t.contains(marker))
            .unwrap_or_else(|| panic!("line containing {marker} not found in {lines:?}"))
            .1
    };
    assert!((find_line_x0("CaseAText") - 72.0).abs() < 0.3, "T19 Case A bullet x0 expected 72.0, got {:.2}", find_line_x0("CaseAText"));
    assert!((find_line_x0("CaseBText") - 91.8).abs() < 0.3, "T19 Case B bullet x0 expected 91.8, got {:.2}", find_line_x0("CaseBText"));
    assert!((find_line_x0("CaseCText") - 87.0).abs() < 0.3, "T19 Case C bullet x0 expected 87.0, got {:.2}", find_line_x0("CaseCText"));
}

#[test]
fn t20_style_numpr_partial_ind_and_child_style_cases_efg() {
    let docx = build_h5_8_numbering_doc();
    let pages = export_pdf_pages(&docx, "t20_style_numpr_efg");
    let p0 = &pages[0];
    let lines = p0.line_strings();
    let find_line_x0 = |marker: &str| -> f32 {
        lines
            .iter()
            .find(|(_, _, _, t)| t.contains(marker))
            .unwrap_or_else(|| panic!("line containing {marker} not found in {lines:?}"))
            .1
    };
    // Case E: bullet x0 = 79.0pt, text x0 = 97.0pt (left=25pt from style + hanging=18pt from lvl).
    assert!((find_line_x0("CaseEText") - 79.0).abs() < 0.3, "T20 Case E bullet x0 expected 79.0, got {:.2}", find_line_x0("CaseEText"));
    let text_e = p0.find_word("CaseEText").expect("CaseEText");
    assert!((text_e.0 - 97.0).abs() < 0.5, "T20 Case E text x0 expected 97.0, got {:.2}", text_e.0);
    // Case F: inherits lvl fully -> bullet 108.0pt.
    assert!((find_line_x0("CaseFText") - 108.0).abs() < 0.3, "T20 Case F bullet x0 expected 108.0, got {:.2}", find_line_x0("CaseFText"));
    // Case G: child style overrides parent's numPr ind -> bullet 82.0pt.
    assert!((find_line_x0("CaseGText") - 82.0).abs() < 0.3, "T20 Case G bullet x0 expected 82.0, got {:.2}", find_line_x0("CaseGText"));
}

#[test]
fn t21_direct_numpr_overrides_style_and_direct_ind_wins() {
    let docx = build_h5_8_numbering_doc();
    let pages = export_pdf_pages(&docx, "t21_direct_numpr");
    let p0 = &pages[0];
    let lines = p0.line_strings();
    let find_line_x0 = |marker: &str| -> f32 {
        lines
            .iter()
            .find(|(_, _, _, t)| t.contains(marker))
            .unwrap_or_else(|| panic!("line containing {marker} not found in {lines:?}"))
            .1
    };
    // Case D: direct numPr overrides ListParagraph left=720 -> lvl bullet 108.0pt.
    assert!((find_line_x0("CaseDText") - 108.0).abs() < 0.3, "T21 Case D bullet x0 expected 108.0, got {:.2}", find_line_x0("CaseDText"));
    // Case D2: direct ind left=1440 (72pt), hanging=360 (18pt) overrides both -> bullet 72 + 72 - 18 = 126.0pt.
    assert!((find_line_x0("CaseD2Text") - 126.0).abs() < 0.3, "T21 Case D2 direct ind bullet x0 expected 126.0, got {:.2}", find_line_x0("CaseD2Text"));
}
