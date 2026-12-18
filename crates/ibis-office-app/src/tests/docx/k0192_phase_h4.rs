// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 4 end-to-end tests:
//! - H4-1: Header/footer first-visible-paragraph `beforeAutospacing` suppression (Word 365 COM) [T01-T05]
//! - H4-2: Nested table `w:tblCellSpacing` horizontal inset accounting in autofit column widths [T06-T08]
//! - H4-3: Continuation-page top border restoration for page-splitting tables without `w:tblHeader` [T09-T12]
//! - H4-4: List label descent exclusion when sharing a line with body text [T13-T15]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h4-residuals.md`.
//! All fixtures are minimal synthetic OOXML with invented text (zero corpus/personal data).

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

const REL_SETTINGS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const REL_STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_FOOTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

const CT_SETTINGS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
const CT_STYLES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const CT_NUMBERING: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const CT_FOOTER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";

// 1x1 PNG (valid minimal PNG for synthetic inline header image tests).
const TINY_PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

struct PdfPageInfo {
    width: f32,
    chars: Vec<CharBox>,
    hlines: Vec<PdfRect>,
    vlines: Vec<PdfRect>,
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

    fn distinct_hlines_y(&self, min_width: f32) -> Vec<f32> {
        let mut ys: Vec<f32> = self
            .hlines
            .iter()
            .filter(|r| (r.x1 - r.x0) >= min_width)
            .map(|r| (r.y0 + r.y1) * 0.5)
            .collect();
        ys.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::new();
        for y in ys {
            if out.last().is_none_or(|&prev| (y - prev).abs() > 0.4) {
                out.push(y);
            }
        }
        out
    }

    fn distinct_vlines_x(&self, min_height: f32) -> Vec<f32> {
        let mut xs: Vec<f32> = self
            .vlines
            .iter()
            .filter(|r| (r.y1 - r.y0) >= min_height)
            .map(|r| (r.x0 + r.x1) * 0.5)
            .collect();
        xs.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::new();
        for x in xs {
            if out.last().is_none_or(|&prev| (x - prev).abs() > 0.4) {
                out.push(x);
            }
        }
        out
    }

    fn hlines_near_y(&self, y: f32, tol: f32, min_width: f32) -> Vec<PdfRect> {
        self.hlines
            .iter()
            .copied()
            .filter(|r| (r.x1 - r.x0) >= min_width && (((r.y0 + r.y1) * 0.5) - y).abs() <= tol)
            .collect()
    }
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPageInfo> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_list = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages");
    let mut pages = Vec::with_capacity(page_list.len());
    for (page_index, page_info) in page_list.iter().enumerate() {
        let scene = interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let page_w = (page_info.media_box.x1 - page_info.media_box.x0).abs();
        let mut hlines = Vec::new();
        let mut vlines = Vec::new();
        let mut images = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect { x0: rect.x0.min(rect.x1), y0: rect.y0.min(rect.y1), x1: rect.x0.max(rect.x1), y1: rect.y0.max(rect.y1) };
                    let w = r.x1 - r.x0;
                    let h = r.y1 - r.y0;
                    if fill_rgba.is_some() {
                        if w >= 4.0 && h <= 2.5 {
                            hlines.push(r);
                        } else if h >= 4.0 && w <= 2.5 {
                            vlines.push(r);
                        }
                    }
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
                    let r = PdfRect { x0: bounds.x0.min(bounds.x1), y0: bounds.y0.min(bounds.y1), x1: bounds.x0.max(bounds.x1), y1: bounds.y0.max(bounds.y1) };
                    let w = r.x1 - r.x0;
                    let h = r.y1 - r.y0;
                    if fill_rgba.is_some() || stroke_rgba.is_some() {
                        if w >= 4.0 && h <= 2.5 {
                            hlines.push(r);
                        } else if h >= 4.0 && w <= 2.5 {
                            vlines.push(r);
                        }
                    }
                }
                DisplayCmd::DrawImage { bounds, .. } => {
                    images.push(PdfRect { x0: bounds.x0.min(bounds.x1), y0: bounds.y0.min(bounds.y1), x1: bounds.x0.max(bounds.x1), y1: bounds.y0.max(bounds.y1) });
                }
                _ => {}
            }
        }
        pages.push(PdfPageInfo {
            width: page_w,
            chars: scene.text_index.chars,
            hlines,
            vlines,
            images,
        });
    }
    pages
}

struct DocxPart<'a> {
    path: &'a str,
    rel_id: &'a str,
    rel_type: &'a str,
    content_type: &'a str,
    xml: String,
}

fn build_docx(body_xml: &str, sect_pr: &str, parts: &[DocxPart<'_>]) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let mut doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"><w:body>{body_xml}{sect_pr}</w:body></w:document>"#
    );
    for part in parts {
        pkg.set_bytes(part.path, part.xml.as_bytes().to_vec());
        if !matches!(part.path, "word/settings.xml" | "word/styles.xml") {
            let ct_path = format!("/{}", part.path);
            pkg.set_override(&ct_path, part.content_type).expect("set content type override");
            let target = part.path.strip_prefix("word/").unwrap_or(part.path);
            let actual_rid = pkg
                .add_relationship("word/document.xml", part.rel_type, target, false)
                .expect("add relationship");
            doc_xml = doc_xml.replace(part.rel_id, &actual_rid);
        }
    }
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("pack synthetic docx")
}

fn export_pdf_pages(docx: &[u8]) -> Vec<PdfPageInfo> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tag = format!("k0192_h4_{id}");
    let presentation = ibis_formats::read(docx).expect("read synthetic docx");
    let out_dir = crate::test_support::private_dir(&tag);
    let opts = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: tag.clone(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{tag}.docx")),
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
    let pdf = std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read exported pdf");
    let _ = std::fs::remove_dir_all(&out_dir);
    read_pdf(&pdf)
}

fn settings_part(extra: &str) -> DocxPart<'static> {
    DocxPart {
        path: "word/settings.xml",
        rel_id: "",
        rel_type: REL_SETTINGS,
        content_type: CT_SETTINGS,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat>{extra}</w:settings>"#
        ),
    }
}

fn styles_part(ppr_default: &str, extra_styles: &str) -> DocxPart<'static> {
    DocxPart {
        path: "word/styles.xml",
        rel_id: "",
        rel_type: REL_STYLES,
        content_type: CT_STYLES,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{ppr_default}</w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{extra_styles}</w:styles>"#
        ),
    }
}

fn header_part(path: &'static str, rel_id: &'static str, inner: &str) -> DocxPart<'static> {
    DocxPart {
        path,
        rel_id,
        rel_type: REL_HEADER,
        content_type: CT_HEADER,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">{inner}</w:hdr>"#
        ),
    }
}

fn footer_part(path: &'static str, rel_id: &'static str, inner: &str) -> DocxPart<'static> {
    DocxPart {
        path,
        rel_id,
        rel_type: REL_FOOTER,
        content_type: CT_FOOTER,
        xml: format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{W_NS}" xmlns:r="{R_NS}">{inner}</w:ftr>"#
        ),
    }
}

fn numbering_part(inner: &str) -> DocxPart<'static> {
    DocxPart {
        path: "word/numbering.xml",
        rel_id: "rIdNum",
        rel_type: REL_NUMBERING,
        content_type: CT_NUMBERING,
        xml: format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W_NS}">{inner}</w:numbering>"#),
    }
}

/// T01 (H4-1, R01/R03): `h4_p03` — `docDefaults` `beforeAutospacing="1" afterAutospacing="1"` with
/// `HeaderCustom` (`before="0" after="0"`, no explicit `beforeAutospacing="0"`). Header must not push
/// body line 1 down beyond `pgMar top`, while body paragraph auto-spacing stays intact.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t01_h4_1_header_autospacing_no_body_pushdown() {
    let styles = styles_part(
        r#"<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="240" w:lineRule="auto"/>"#,
        r#"<w:style w:type="paragraph" w:styleId="HeaderCustom"><w:name w:val="HeaderCustom"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr></w:style>"#,
    );
    let hdr = header_part(
        "word/header1.xml",
        "rIdHdr1",
        r#"<w:p><w:pPr><w:pStyle w:val="HeaderCustom"/></w:pPr><w:r><w:t>HeaderBanner</w:t></w:r></w:p>"#,
    );
    let body = r#"<w:p><w:r><w:t>BodyFirst</w:t></w:r></w:p><w:p><w:r><w:t>BodySecond</w:t></w:r></w:p>"#;
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHdr1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1417" w:right="1440" w:bottom="1440" w:left="1440" w:header="737" w:footer="720"/></w:sectPr>"#;

    let pages = export_pdf_pages(&build_docx(body, sect, &[settings_part(""), styles, hdr]));
    assert_eq!(pages.len(), 1);
    let (_, _, y1) = pages[0].find_word("BodyFirst").expect("BodyFirst");
    let (_, _, y2) = pages[0].find_word("BodySecond").expect("BodySecond");
    // Control without header: body must start at identical y1 (0.0 pt header pushdown).
    let sect_no_hdr = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1417" w:right="1440" w:bottom="1440" w:left="1440" w:header="737" w:footer="720"/></w:sectPr>"#;
    let styles_ctrl = styles_part(
        r#"<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="240" w:lineRule="auto"/>"#,
        "",
    );
    let pages_ctrl = export_pdf_pages(&build_docx(body, sect_no_hdr, &[settings_part(""), styles_ctrl]));
    let (_, _, y1_ctrl) = pages_ctrl[0].find_word("BodyFirst").expect("BodyFirst ctrl");
    assert!(
        (y1 - y1_ctrl).abs() <= 0.25,
        "T01: BodyFirst must start at pgMar top without header pushdown (with_hdr={y1:.2}, ctrl={y1_ctrl:.2})"
    );
    let pitch = y2 - y1;
    assert!(
        (pitch - 27.80).abs() <= 0.8,
        "T01: body auto-spacing pitch must stay intact (~27.80 pt, got {pitch:.2})"
    );
}

/// T02 (H4-1, R01/R04): `NormalWeb` header with inline image (`45 pt` tall, `header=35.4 pt`, `top=72 pt`).
/// Image top must sit near `35.4 pt`, not pushed down by `14 pt` to `49.4 pt`.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t02_h4_1_normalweb_header_image_top() {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank");
    let mut pkg = Package::open(blank).expect("open");
    pkg.set_bytes("word/settings.xml", settings_part("").xml.into_bytes());
    let styles = styles_part(
        r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#,
        r#"<w:style w:type="paragraph" w:styleId="NormalWeb"><w:name w:val="Normal (Web)"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1"/></w:pPr></w:style>"#,
    );
    pkg.set_bytes("word/styles.xml", styles.xml.into_bytes());
    pkg.set_bytes("word/media/hdr_img.png", TINY_PNG.to_vec());
    pkg.set_override("/word/header1.xml", CT_HEADER).expect("override hdr");
    let hdr_rid = pkg.add_relationship("word/document.xml", REL_HEADER, "header1.xml", false).expect("hdr rel");
    let img_rid = pkg.add_relationship("word/header1.xml", REL_IMAGE, "media/hdr_img.png", false).expect("img rel");
    // 45 pt = 571500 EMU, 90 pt = 1143000 EMU
    let hdr_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"><w:p><w:pPr><w:pStyle w:val="NormalWeb"/></w:pPr><w:r><w:drawing><wp:inline><wp:extent cx="1143000" cy="571500"/><wp:docPr id="1" name="Banner"/><a:graphic><a:graphicData uri="{PIC_NS}"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Banner"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{img_rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1143000" cy="571500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:hdr>"#
    );
    pkg.set_bytes("word/header1.xml", hdr_xml.into_bytes());
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body><w:p><w:r><w:t>BodyText</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="{hdr_rid}"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="720"/></w:sectPr></w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    let bytes = pkg.save(SaveOptions::default()).expect("save");

    let pages = export_pdf_pages(&bytes);
    assert_eq!(pages.len(), 1);
    assert!(!pages[0].images.is_empty(), "T02: header image must render");
    let img_y0 = pages[0].images[0].y0;
    assert!(
        (img_y0 - 35.4).abs() <= 0.8,
        "T02: NormalWeb header image top must sit near 35.4 pt, not 49.4 pt (got {img_y0:.2})"
    );
}

/// T03 (H4-1, R02): Footer with `beforeAutospacing="1" afterAutospacing="1"` (`footer=36 pt`, `bottom=72 pt`).
/// Suppressing first-paragraph `beforeAutospacing` keeps footer height within the 36 pt footer band so it
/// does not push body bottom upward, matching Word 365 COM `probe_d1_tight_1p_ftr` (`y0 ≈ 728.7 pt`).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t03_h4_1_footer_autospacing_no_body_pushup() {
    let styles = styles_part(
        r#"<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="240" w:lineRule="auto"/>"#,
        "",
    );
    let ftr = footer_part("word/footer1.xml", "rIdFtr1", r#"<w:p><w:r><w:t>FooterLabel</w:t></w:r></w:p>"#);
    // 46 lines of 12pt (zero spacing on body) = 46 * 13.8 = 634.8 pt <= 648 pt (792 - 72 - 72).
    // If footer were 41.8 pt tall (unsuppressed before+after), body bottom would shrink to 714.2 pt -> 642.2 pt,
    // and with 46 lines (634.8 pt) + margin it stays on 1 page; use 47 lines (648.6 pt) vs 46 lines (634.8 pt)
    // and check footer y0 directly against Word 365 COM (728.7 pt).
    let mut body = String::new();
    for i in 1..=46 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:spacing w:before="0" w:beforeAutospacing="0" w:after="0" w:afterAutospacing="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>BodyRow{i}</w:t></w:r></w:p>"#
        ));
    }
    let sect = r#"<w:sectPr><w:footerReference w:type="default" r:id="rIdFtr1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/></w:sectPr>"#;

    let pages = export_pdf_pages(&build_docx(&body, sect, &[settings_part(""), styles, ftr]));
    assert_eq!(pages.len(), 1, "T03: 46 body lines must stay on 1 page without footer push-up");
    let (_, _, fy) = pages[0].find_word("FooterLabel").expect("FooterLabel");
    // Word 365 COM `probe_d1_tight_1p_ftr`: footer box top = 792 - 36 - 27.8 = 728.2 pt
    // (ibis_pdf CharBox.rect_pt.y0 sits ~0.88 pt above box top -> ~727.32 pt, matching Word COM to <0.1 pt).
    assert!(
        (fy - 727.32).abs() <= 1.2,
        "T03: footer top must match Word 365 COM ~727.32 pt (got {fy:.2})"
    );
}

/// T04 (H4-1, R01/R03): 2-paragraph auto-spaced header + fixed `before="240"` header against Word 365 COM.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t04_h4_1_two_para_and_fixed_before_header() {
    // Part A: 2-paragraph auto-spaced header (Word 365 COM `probe_d1_2para_hdr`: H1=36.47, H2=64.31, B1=92.05)
    let styles_a = styles_part(
        r#"<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="240" w:lineRule="auto"/>"#,
        "",
    );
    let hdr_a = header_part(
        "word/header1.xml",
        "rIdHdr1",
        r#"<w:p><w:r><w:t>HdrOne</w:t></w:r></w:p><w:p><w:r><w:t>HdrTwo</w:t></w:r></w:p>"#,
    );
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="rIdHdr1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/></w:sectPr>"#;
    let pages_a = export_pdf_pages(&build_docx(r#"<w:p><w:r><w:t>BodyOne</w:t></w:r></w:p>"#, sect, &[settings_part(""), styles_a, hdr_a]));
    let (_, _, h1) = pages_a[0].find_word("HdrOne").expect("HdrOne");
    let (_, _, h2) = pages_a[0].find_word("HdrTwo").expect("HdrTwo");
    let (_, _, b1) = pages_a[0].find_word("BodyOne").expect("BodyOne");
    assert!((h1 - 35.16).abs() <= 1.2, "T04a: HdrOne must start at header=36pt without beforeAutospacing (CharBox y0 ~35.16, got {h1:.2})");
    assert!((h2 - h1 - 27.80).abs() <= 0.6, "T04a: middle header auto spacing expected ~27.80, got {:.2}", h2 - h1);
    assert!((b1 - h2 - 27.80).abs() <= 0.6, "T04a: trailing header afterAutospacing expected ~27.80 (Word 365 COM), got {:.2}", b1 - h2);

    // Part B: Explicit non-auto `before="240"` (12 pt) header (Word 365 COM `probe_d1_fixed_hdr`: H1=36+12=48pt, B1=72pt)
    let styles_b = styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, "");
    let hdr_b = header_part(
        "word/header1.xml",
        "rIdHdr1",
        r#"<w:p><w:pPr><w:spacing w:before="240" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>FixedHdr</w:t></w:r></w:p>"#,
    );
    let pages_b = export_pdf_pages(&build_docx(r#"<w:p><w:r><w:t>BodyFixed</w:t></w:r></w:p>"#, sect, &[settings_part(""), styles_b, hdr_b]));
    let (_, _, fh) = pages_b[0].find_word("FixedHdr").expect("FixedHdr");
    let (_, _, fb) = pages_b[0].find_word("BodyFixed").expect("BodyFixed");
    assert!((fh - h1 - 12.0).abs() <= 0.4, "T04b: explicit before=240 header must sit +12.0 pt below auto header (fh={fh:.2}, h1={h1:.2})");
    assert!((fb - 71.16).abs() <= 1.2, "T04b: BodyFixed must stay at pgMar top=72pt (CharBox y0 ~71.16, got {fb:.2})");
}

/// T05 (H4-1, R01/R12): Multi-section (`first`/`even`/`default`) headers and leading hidden paragraph (`w:vanish`).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t05_h4_1_multisection_and_vanish_header() {
    let styles = styles_part(
        r#"<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1" w:line="240" w:lineRule="auto"/>"#,
        "",
    );
    // Leading hidden paragraph followed by visible paragraph -> visible paragraph is still first visible!
    let hdr_first = header_part(
        "word/header1.xml",
        "rIdHdrFirst",
        r#"<w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:rPr><w:vanish/></w:rPr><w:t>HiddenLead</w:t></w:r></w:p><w:p><w:r><w:t>FirstHdrVis</w:t></w:r></w:p>"#,
    );
    let hdr_even = header_part("word/header2.xml", "rIdHdrEven", r#"<w:p><w:r><w:t>EvenHdrVis</w:t></w:r></w:p>"#);
    let hdr_def = header_part("word/header3.xml", "rIdHdrDef", r#"<w:p><w:r><w:t>DefHdrVis</w:t></w:r></w:p>"#);
    let body = r#"<w:p><w:r><w:t>PageOneBody</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>PageTwoBody</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>PageThreeBody</w:t></w:r></w:p>"#;
    let sect = r#"<w:sectPr><w:headerReference w:type="first" r:id="rIdHdrFirst"/><w:headerReference w:type="even" r:id="rIdHdrEven"/><w:headerReference w:type="default" r:id="rIdHdrDef"/><w:titlePg/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/></w:sectPr>"#;

    let pages = export_pdf_pages(&build_docx(body, sect, &[settings_part("<w:evenAndOddHeaders/>"), styles, hdr_first, hdr_even, hdr_def]));
    assert_eq!(pages.len(), 3);
    let (_, _, y_first) = pages[0].find_word("FirstHdrVis").expect("FirstHdrVis on p1");
    let (_, _, y_even) = pages[1].find_word("EvenHdrVis").expect("EvenHdrVis on p2");
    let (_, _, y_def) = pages[2].find_word("DefHdrVis").expect("DefHdrVis on p3");
    assert!((y_first - 36.5).abs() <= 1.5, "T05: first header after vanish para must start at ~36.5, got {y_first:.2}");
    assert!((y_even - 36.5).abs() <= 1.5, "T05: even header must start at ~36.5, got {y_even:.2}");
    assert!((y_def - 36.5).abs() <= 1.5, "T05: default header must start at ~36.5, got {y_def:.2}");
}

fn build_h4_p12_docx(nested_spacing: Option<u32>, outer_fixed: bool) -> Vec<u8> {
    let spacing_xml = nested_spacing.map_or(String::new(), |v| format!(r#"<w:tblCellSpacing w:w="{v}" w:type="dxa"/>"#));
    let layout_xml = if outer_fixed { r#"<w:tblLayout w:type="fixed"/>"# } else { "" };
    let bdr = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>"#;
    let cell_mar_0 = r#"<w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar>"#;
    let nested = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/>{spacing_xml}{cell_mar_0}</w:tblPr><w:tblGrid><w:gridCol w:w="1201"/><w:gridCol w:w="72"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/></w:rPr><w:t>123456789</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="0" w:type="auto"/></w:tcPr><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:p></w:tc></w:tr></w:tbl>"#
    );
    let outer = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="9015" w:type="dxa"/>{layout_xml}{bdr}{cell_mar_0}</w:tblPr><w:tblGrid><w:gridCol w:w="1820"/><w:gridCol w:w="932"/><w:gridCol w:w="1392"/><w:gridCol w:w="967"/><w:gridCol w:w="1489"/><w:gridCol w:w="2415"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1908" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Col0</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="932" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C1</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="1392" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Col2</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="967" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C3</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="1205" w:type="dxa"/></w:tcPr>{nested}<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2611" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Col5LongTextHere</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
    );
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(&outer, sect, &[settings_part(""), styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, "")])
}

/// T06 (H4-2, R05): `h4_p12` — Outer autofit table with nested `tblCellSpacing=22 dxa` table in col 4.
/// Col 4 must widen to hold 9 digits + horizontal spacing on 1 single line (~68 pt width, ~30 pt row height).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t06_h4_2_nested_table_cell_spacing_autofit_single_line() {
    let pages = export_pdf_pages(&build_h4_p12_docx(Some(22), false));
    assert_eq!(pages.len(), 1);
    let word = pages[0].find_word("123456789");
    assert!(word.is_some(), "T06: 9-digit number '123456789' must stay unbroken on 1 line inside col 4");
    let vs = pages[0].distinct_vlines_x(10.0);
    assert!(vs.len() >= 7, "T06: expected 7 vertical borders for 6-col outer table, got {vs:?}");
    let col4_w = vs[5] - vs[4];
    assert!(
        col4_w >= 65.5 && col4_w <= 72.0,
        "T06: col 4 width should accommodate 9 digits + 2*(2+1)*1.1pt spacing (~66.6-68.0 pt, got {col4_w:.2})"
    );
    let hs = pages[0].distinct_hlines_y(30.0);
    assert!(hs.len() >= 2, "T06: expected top & bottom horizontal rules, got {hs:?}");
    let row0_h = hs.last().unwrap() - hs.first().unwrap();
    assert!(
        row0_h <= 34.0,
        "T06: Row 0 must remain 1-line height (~29.5-32 pt, not wrapped 49.95 pt; got {row0_h:.2})"
    );
}

/// T07 (H4-2, R05/R06): Control — no `tblCellSpacing` and fixed layout (`tblLayout="fixed"`).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t07_h4_2_no_spacing_and_fixed_layout_control() {
    // Fixed layout strictly obeys tcW (1205 dxa = 60.25 pt) even with nested spacing
    let pages_fixed = export_pdf_pages(&build_h4_p12_docx(Some(22), true));
    let vs_fixed = pages_fixed[0].distinct_vlines_x(10.0);
    assert!(vs_fixed.len() >= 7);
    let col4_fixed = vs_fixed[5] - vs_fixed[4];
    assert!(
        (col4_fixed - 60.25).abs() <= 1.5,
        "T07: fixed-layout outer table must keep col 4 near tcW/grid (~60.25 pt, got {col4_fixed:.2})"
    );

    // Without tblCellSpacing, col 4 does not add 6.6 pt of spacing overhead
    let pages_no_sp = export_pdf_pages(&build_h4_p12_docx(None, false));
    let vs_no_sp = pages_no_sp[0].distinct_vlines_x(10.0);
    assert!(vs_no_sp.len() >= 7);
    let col4_no_sp = vs_no_sp[5] - vs_no_sp[4];
    let pages_with_sp = export_pdf_pages(&build_h4_p12_docx(Some(22), false));
    let vs_with_sp = pages_with_sp[0].distinct_vlines_x(10.0);
    let col4_with_sp = vs_with_sp[5] - vs_with_sp[4];
    assert!(
        col4_with_sp > col4_no_sp + 4.0,
        "T07: nested tblCellSpacing=22 must widen col 4 over spacing=0 control (with={col4_with_sp:.2}, without={col4_no_sp:.2})"
    );
}

/// T08 (H4-2, R05/R12): Extreme `tblCellSpacing` (`1000 dxa = 50 pt`) and 2-level nested table clamp safely.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t08_h4_2_extreme_cell_spacing_and_double_nesting_clamps_safely() {
    let pages = export_pdf_pages(&build_h4_p12_docx(Some(1000), false));
    assert!(!pages.is_empty());
    let vs = pages[0].distinct_vlines_x(5.0);
    if let (Some(&first_x), Some(&last_x)) = (vs.first(), vs.last()) {
        assert!(first_x >= 0.0 && last_x <= pages[0].width + 1.0, "T08: table must stay within page width (x={first_x:.1}..{last_x:.1}, page_w={:.1})", pages[0].width);
    }

    // 2-level nested autofit tables both carrying cell spacing
    let inner2 = r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblCellSpacing w:w="40" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="800"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Deep</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let inner1 = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblCellSpacing w:w="40" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="1200"/></w:tblGrid><w:tr><w:tc>{inner2}<w:p/></w:tc></w:tr></w:tbl>"#);
    let outer = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2500"/><w:gridCol w:w="2500"/></w:tblGrid><w:tr><w:tc>{inner1}<w:p/></w:tc><w:tc><w:p><w:r><w:t>Side</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#);
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    let pages2 = export_pdf_pages(&build_docx(&outer, sect, &[settings_part(""), styles_part("", "")]));
    assert!(pages2[0].find_word("Deep").is_some(), "T08: 2-level nested table text must render cleanly");
}

fn build_multipage_table(floating: bool, with_header: bool, borders_none: bool, rows: usize, row_h_dxa: u32) -> Vec<u8> {
    let tblp = if floating {
        r#"<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="margin" w:tblpX="0" w:tblpY="2280"/>"#
    } else {
        ""
    };
    let bval = if borders_none { "none" } else { "single" };
    let bdr = format!(
        r#"<w:tblBorders><w:top w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="{bval}" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>"#
    );
    let mut rows_xml = String::new();
    for r in 0..rows {
        let hdr_tag = if with_header && r == 0 { "<w:tblHeader/>" } else { "" };
        let label = if with_header && r == 0 { "HeaderTitle".to_string() } else { format!("RowItem{r}") };
        rows_xml.push_str(&format!(
            r#"<w:tr><w:trPr>{hdr_tag}<w:cantSplit/><w:trHeight w:val="{row_h_dxa}" w:hRule="atLeast"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{label}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Val{r}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let tbl = format!(
        r#"<w:tbl><w:tblPr>{tblp}<w:tblW w:w="9000" w:type="dxa"/>{bdr}</w:tblPr><w:tblGrid><w:gridCol w:w="4500"/><w:gridCol w:w="4500"/></w:tblGrid>{rows_xml}</w:tbl>"#
    );
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="720" w:left="1440"/></w:sectPr>"#;
    build_docx(&tbl, sect, &[settings_part(""), styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, "")])
}

/// T09 (H4-3, R07): `h4_p14` — Floating 8-row table (`vertAnchor="page" tblpY=2280`, no `w:tblHeader`)
/// splitting across 2 pages must draw full-width top border at p2 top (`y ≈ 36.24 pt`).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t09_h4_3_floating_table_continuation_top_border() {
    let pages = export_pdf_pages(&build_multipage_table(true, false, false, 8, 2000));
    assert_eq!(pages.len(), 2, "T09: 8-row floating table must span 2 pages");
    let p1_hs = pages[0].distinct_hlines_y(150.0);
    assert!((p1_hs[0] - 114.25).abs() <= 0.6, "T09: p1 top rule expected ~114.25, got {:.2}", p1_hs[0]);
    let p2_hs = pages[1].distinct_hlines_y(150.0);
    assert!(
        p2_hs.first().is_some_and(|&y| (y - 36.25).abs() <= 0.6),
        "T09: p2 must draw continuation top border near y=36.25 pt (got p2 hlines={p2_hs:?})"
    );
    assert!(p2_hs.len() >= 3, "T09: expected top + interior + bottom hlines on p2, got {p2_hs:?}");
}

/// T10 (H4-3, R08): Inline table without `w:tblHeader` splitting across 2 pages draws top border on p2
/// and does not duplicate borders on p1 interior rows.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t10_h4_3_inline_table_continuation_top_border() {
    let pages = export_pdf_pages(&build_multipage_table(false, false, false, 10, 1800));
    assert_eq!(pages.len(), 2, "T10: 10-row inline table must span 2 pages");
    let p2_hs = pages[1].distinct_hlines_y(150.0);
    assert!(
        p2_hs.first().is_some_and(|&y| (y - 36.25).abs() <= 0.6),
        "T10: inline table p2 must draw top border at frame.top (~36.25 pt), got {p2_hs:?}"
    );
    // Verify no duplicate horizontal strokes on p1 interior row boundaries (2 cells per row => <= 2 segments per y)
    let p1_hs = pages[0].distinct_hlines_y(150.0);
    for &y in &p1_hs[1..p1_hs.len().saturating_sub(1)] {
        let count = pages[0].hlines_near_y(y, 0.4, 150.0).len();
        assert!(count <= 2, "T10: interior row boundary y={y:.2} on p1 must not duplicate borders (found {count})");
    }
}

/// T11 (H4-3, R08): Floating and inline tables WITH `w:tblHeader` must NOT emit a duplicate top border
/// below the repeated header row on p2.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t11_h4_3_tblheader_table_no_duplicate_border() {
    for floating in [false, true] {
        let pages = export_pdf_pages(&build_multipage_table(floating, true, false, 10, 1800));
        assert!(pages.len() >= 2, "T11 (floating={floating}): expected >= 2 pages");
        assert!(pages[1].find_word("HeaderTitle").is_some(), "T11 (floating={floating}): header row must repeat on p2");
        let p2_hs = pages[1].distinct_hlines_y(150.0);
        // Header row top is at p2_hs[0]; boundary between header row and first body row is at p2_hs[1].
        assert!(p2_hs.len() >= 3);
        let boundary_y = p2_hs[1];
        let segs = pages[1].hlines_near_y(boundary_y, 0.4, 150.0).len();
        assert!(
            segs <= 2,
            "T11 (floating={floating}): boundary below repeated tblHeader at y={boundary_y:.2} must not duplicate borders (got {segs} segments for 2 cells)"
        );
    }
}

/// T12 (H4-3, R09/R12): (a) `none` borders draw 0 rules on p2, (b) mid-row `RowSplit::split` on `r > 0`
/// draws continuation top border on p2, (c) 0-row table does not panic.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t12_h4_3_none_borders_row_split_and_zero_row_boundaries() {
    // (a) none borders -> 0 horizontal rules on p2
    let pages_none = export_pdf_pages(&build_multipage_table(false, false, true, 10, 1800));
    assert_eq!(pages_none.len(), 2);
    assert!(pages_none[1].distinct_hlines_y(50.0).is_empty(), "T12a: border-none table must emit 0 hlines on p2");

    // (b) Row r=1 splits across page 1 -> page 2 via RowSplit::split (no cantSplit, no tblHeader)
    let mut long_paras = String::new();
    for i in 1..=65 {
        long_paras.push_str(&format!(r#"<w:p><w:r><w:t>SplitCellLine{i}</w:t></w:r></w:p>"#));
    }
    let bdr = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>"#;
    let tbl_split = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/>{bdr}</w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Row0Short</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc>{long_paras}</w:tc></w:tr></w:tbl>"#
    );
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="720" w:left="1440"/></w:sectPr>"#;
    let pages_split = export_pdf_pages(&build_docx(&tbl_split, sect, &[settings_part(""), styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, "")]));
    assert!(pages_split.len() >= 2, "T12b: 65-line row r=1 must split across >= 2 pages");
    let p2_hs = pages_split[1].distinct_hlines_y(150.0);
    assert!(
        p2_hs.first().is_some_and(|&y| (y - 36.25).abs() <= 0.6),
        "T12b: RowSplit::split continuation of r=1 on p2 must draw top border near 36.25 pt (got {p2_hs:?})"
    );

    // (c) 0-row table must not panic
    let tbl_empty = r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid></w:tbl><w:p><w:r><w:t>AfterEmpty</w:t></w:r></w:p>"#;
    let pages_empty = export_pdf_pages(&build_docx(tbl_empty, sect, &[settings_part(""), styles_part("", "")]));
    assert!(pages_empty[0].find_word("AfterEmpty").is_some(), "T12c: 0-row table must not panic");
}

fn build_list_pitch_docx(lbl_font: &str, lbl_sz_hp: Option<u32>, body_font: &str, body_sz_hp: u32, is_bullet: bool, with_mark_sz: bool) -> Vec<u8> {
    let num_fmt = if is_bullet { "bullet" } else { "decimal" };
    let lvl_txt = if is_bullet { "\u{f0b7}" } else { "%1." };
    let sz_xml = lbl_sz_hp.map_or(String::new(), |sz| format!(r#"<w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/>"#));
    let num_inner = format!(
        r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="{num_fmt}"/><w:lvlText w:val="{lvl_txt}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="{lbl_font}" w:hAnsi="{lbl_font}"/>{sz_xml}</w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#
    );
    let mark_rpr = if with_mark_sz {
        format!(r#"<w:rPr><w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}"/><w:sz w:val="{body_sz_hp}"/><w:szCs w:val="{body_sz_hp}"/></w:rPr>"#)
    } else {
        String::new()
    };
    let mut body = String::new();
    for i in 1..=4 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>{mark_rpr}</w:pPr><w:r><w:rPr><w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}"/><w:sz w:val="{body_sz_hp}"/><w:szCs w:val="{body_sz_hp}"/></w:rPr><w:t>Item{i}</w:t></w:r></w:p>"#
        ));
    }
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(&body, sect, &[settings_part(""), styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, ""), numbering_part(&num_inner)])
}

fn measure_4_item_pitch(docx: &[u8]) -> f32 {
    let pages = export_pdf_pages(docx);
    let mut ys = Vec::new();
    for i in 1..=4 {
        let (_, _, y) = pages[0].find_word(&format!("Item{i}")).unwrap_or_else(|| panic!("Item{i} missing"));
        ys.push(y);
    }
    (ys[3] - ys[0]) / 3.0
}

/// T13 (H4-4, R10): `h4_p11` — TNR 12 pt list label (`sz="24"`) + Calibri 8 pt body (`sz="16"`),
/// with and without `pPr/rPr sz="16"`. Pitch must match Word 365 COM `13.36 ± 0.25 pt`.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t13_h4_4_h4_p11_tnr12_calibri8_pitch() {
    for with_mark in [true, false] {
        let pitch = measure_4_item_pitch(&build_list_pitch_docx("Times New Roman", Some(24), "Calibri", 16, false, with_mark));
        assert!(
            (pitch - 13.36).abs() <= 0.25,
            "T13 (with_mark={with_mark}): TNR 12pt label + Calibri 8pt body pitch must match Word 365 COM 13.36 ± 0.25 pt (got {pitch:.2})"
        );
    }
}

/// T14 (H4-4, R10): 3+1 Word 365 COM font variants (TNR 12pt / Arial 12pt / Calibri 12pt / Symbol 12pt × 8pt body).
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t14_h4_4_four_font_variants_match_word_365_com() {
    let cases = [
        ("Times New Roman", "Times New Roman", false, 12.92),
        ("Arial", "Arial", false, 12.95),
        ("Calibri", "Calibri", false, 13.57),
        ("Symbol", "Times New Roman", true, 13.80),
    ];
    for (lbl_font, body_font, is_bullet, word_pitch) in cases {
        let pitch = measure_4_item_pitch(&build_list_pitch_docx(lbl_font, Some(24), body_font, 16, is_bullet, true));
        if cfg!(windows) || lbl_font != "Symbol" {
            assert!(
                (pitch - word_pitch).abs() <= 0.25,
                "T14 ({lbl_font} 12pt + {body_font} 8pt): expected Word 365 COM {word_pitch:.2} ± 0.25 pt, got {pitch:.2}"
            );
        } else {
            // Non-Windows platforms lack Windows `symbol.ttf` (larger ascent -> 13.80 pt in Word 365 COM);
            // bullet fallback resolves to body/TNR-compatible metrics (~12.92 pt on both macOS and Linux).
            // Accept either Windows Symbol metrics (if installed) or TNR fallback, while still rejecting
            // 8pt body-only collapse (~9.2 pt) and un-excluded Symbol inflation (>14.1 pt).
            assert!(
                (pitch - word_pitch).abs() <= 0.25 || (pitch - 12.92).abs() <= 0.25,
                "T14 ({lbl_font} 12pt + {body_font} 8pt, non-Windows): expected Word 365 COM {word_pitch:.2} ± 0.25 pt or TNR-fallback 12.92 ± 0.25 pt, got {pitch:.2}"
            );
        }
    }
}

/// T15 (H4-4, R10/R12): Reverse size (`8pt` label < `14pt` body), equal size (`11pt == 11pt`),
/// unspecified label `sz`, and empty list paragraph.
#[cfg_attr(all(test, not(target_os = "macos")), test)]
fn t15_h4_4_reverse_equal_unspecified_and_empty_list_boundaries() {
    // Reverse: 8pt label + 14pt TNR body -> full 14pt TNR line pitch (~16.10 pt)
    let p_rev = measure_4_item_pitch(&build_list_pitch_docx("Times New Roman", Some(16), "Times New Roman", 28, false, true));
    assert!((p_rev - 16.10).abs() <= 0.30, "T15 reverse (8pt lbl + 14pt TNR): expected ~16.10 pt, got {p_rev:.2}");

    // Equal: 11pt label + 11pt TNR body -> full 11pt TNR line pitch (~12.65 pt)
    let p_eq = measure_4_item_pitch(&build_list_pitch_docx("Times New Roman", Some(22), "Times New Roman", 22, false, true));
    assert!((p_eq - 12.65).abs() <= 0.30, "T15 equal (11pt TNR): expected ~12.65 pt, got {p_eq:.2}");

    // Unspecified label sz (inherits docDefaults 12pt) + 12pt TNR body -> full 12pt TNR line pitch (~13.80 pt)
    let p_unspec = measure_4_item_pitch(&build_list_pitch_docx("Times New Roman", None, "Times New Roman", 24, false, true));
    assert!((p_unspec - 13.80).abs() <= 0.30, "T15 unspecified label sz (12pt TNR): expected ~13.80 pt, got {p_unspec:.2}");

    // Empty list paragraph must not panic and keeps full label height
    let num_inner = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#;
    let body = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr></w:p><w:p><w:r><w:t>AfterEmptyList</w:t></w:r></w:p>"#;
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    let pages = export_pdf_pages(&build_docx(body, sect, &[settings_part(""), styles_part(r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#, ""), numbering_part(num_inner)]));
    let (_, _, y_after) = pages[0].find_word("AfterEmptyList").expect("AfterEmptyList");
    assert!(y_after > 84.0 && y_after < 89.0, "T15 empty list item must keep 12pt line height (~86 pt), got {y_after:.2}");
}

/// Main-thread K0192 Phase H4 tests (must run via `tests/scenarios.rs` on macOS where AppKit
/// requires `MacPlatform` to be created on the OS main thread; Windows/Linux also run `#[test]`).
#[cfg(feature = "scenarios")]
pub(crate) fn scenarios() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0192_h4_t01_header_autospacing_no_body_pushdown", t01_h4_1_header_autospacing_no_body_pushdown),
        ("docx::k0192_h4_t02_normalweb_header_image_top", t02_h4_1_normalweb_header_image_top),
        ("docx::k0192_h4_t03_footer_autospacing_no_body_pushup", t03_h4_1_footer_autospacing_no_body_pushup),
        ("docx::k0192_h4_t04_two_para_and_fixed_before_header", t04_h4_1_two_para_and_fixed_before_header),
        ("docx::k0192_h4_t05_multisection_and_vanish_header", t05_h4_1_multisection_and_vanish_header),
        ("docx::k0192_h4_t06_nested_table_cell_spacing_autofit_single_line", t06_h4_2_nested_table_cell_spacing_autofit_single_line),
        ("docx::k0192_h4_t07_no_spacing_and_fixed_layout_control", t07_h4_2_no_spacing_and_fixed_layout_control),
        ("docx::k0192_h4_t08_extreme_cell_spacing_and_double_nesting_clamps_safely", t08_h4_2_extreme_cell_spacing_and_double_nesting_clamps_safely),
        ("docx::k0192_h4_t09_floating_table_continuation_top_border", t09_h4_3_floating_table_continuation_top_border),
        ("docx::k0192_h4_t10_inline_table_continuation_top_border", t10_h4_3_inline_table_continuation_top_border),
        ("docx::k0192_h4_t11_tblheader_table_no_duplicate_border", t11_h4_3_tblheader_table_no_duplicate_border),
        ("docx::k0192_h4_t12_none_borders_row_split_and_zero_row_boundaries", t12_h4_3_none_borders_row_split_and_zero_row_boundaries),
        ("docx::k0192_h4_t13_h4_p11_tnr12_calibri8_pitch", t13_h4_4_h4_p11_tnr12_calibri8_pitch),
        ("docx::k0192_h4_t14_four_font_variants_match_word_365_com", t14_h4_4_four_font_variants_match_word_365_com),
        ("docx::k0192_h4_t15_reverse_equal_unspecified_and_empty_list_boundaries", t15_h4_4_reverse_equal_unspecified_and_empty_list_boundaries),
    ]
}
