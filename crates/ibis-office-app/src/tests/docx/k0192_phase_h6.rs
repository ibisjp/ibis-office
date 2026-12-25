// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase H Wave 6 end-to-end tests:
//! - H6-1: `relativeFrom="paragraph"|"line"` floating shape eviction & `Wrap::None` unclamped + compatMode clamp [T01-T05]
//! - H6-2: `RowSplit::split()` honouring `widowControl`, `keepLines`, `keepWithNext` + multi-col convergence [T06-T09]
//! - H6-3: `line_metrics()` styled `(win_ascent, win_descent)` + `external_leading()` consistency [T10-T11]
//! - H6-4: Legacy `fldChar` (`FORMCHECKBOX` default/checked/size/vector box, no PDF `0xd9d9d9` shading, `FORMTEXT` empty result) [T12-T14]
//! - H6-5: Floating table (`w:tblpPr`) horizontal position without ad-hoc `-0.9 pt` / border-half bleed [T15]
//! - H6-6: Compound border vertical height `pt(b.total())` & grid-column-span horizontal border collapse [T16-T19]
//! - Cluster C & false-hypothesis non-regression (`h6_p05`/`h6_p08`/`h6_p09`/`h6_p10`/`h6_p13`/`h6_p14`) [T20]
//!
//! Independent test design: `tasks/doc/test-design/K0192-phase-h6-tabs-fldchar-comments.md`.
//! All fixtures are minimal synthetic OOXML with invented text (zero corpus/personal data).

use crate::docx_k0192_phase_h5::export_pdf_bytes;
use ibis_doc_model::{Block, FlowRunKind, FormFieldKind};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfContainer, PdfRect, interpret};

pub(crate) const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WPS_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const V_NS: &str = "urn:schemas-microsoft-com:vml";
const O_NS: &str = "urn:schemas-microsoft-com:office:office";
const W10_NS: &str = "urn:schemas-microsoft-com:office:word";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

const REL_HEADER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const REL_COMMENTS_EXT: &str = "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";

const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const CT_COMMENTS_EXT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml";
const CT_NUMBERING: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";

pub(crate) struct ExtraPart<'a> {
    pub(crate) path: &'a str,
    pub(crate) rel_placeholder: &'a str,
    pub(crate) rel_type: &'a str,
    pub(crate) content_type: &'a str,
    pub(crate) bytes: Vec<u8>,
}

pub(crate) fn build_docx_with(
    body_xml: &str,
    sect_pr: &str,
    settings_xml: Option<&str>,
    styles_xml: Option<&str>,
    extra_parts: &[ExtraPart<'_>],
) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let mut doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:wps="{WPS_NS}" xmlns:v="{V_NS}" xmlns:o="{O_NS}" xmlns:w10="{W10_NS}" xmlns:w14="{W14_NS}" xmlns:w15="{W15_NS}"><w:body>{body_xml}{sect_pr}</w:body></w:document>"#
    );
    if let Some(s) = settings_xml {
        pkg.set_bytes("word/settings.xml", s.as_bytes().to_vec());
    }
    if let Some(s) = styles_xml {
        pkg.set_bytes("word/styles.xml", s.as_bytes().to_vec());
    }
    for p in extra_parts {
        pkg.set_bytes(p.path, p.bytes.clone());
        if !p.content_type.is_empty() {
            // `Package::set_override` prepends `/` internally (avoid `//word/...` for Word 365 COM validity).
            pkg.set_override(p.path, p.content_type).expect("override");
        }
        let target = p.path.strip_prefix("word/").unwrap_or(p.path);
        let rels = pkg.relationships("word/document.xml").unwrap_or_default();
        let rid = if let Some(existing) = rels.iter().find(|r| r.kind == p.rel_type && r.target == target) {
            existing.id.clone()
        } else {
            pkg.add_relationship("word/document.xml", p.rel_type, target, false).expect("rel")
        };
        if !p.rel_placeholder.is_empty() {
            doc_xml = doc_xml.replace(p.rel_placeholder, &rid);
        }
    }
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("pack docx")
}

pub(crate) fn settings_compat(mode: Option<u32>, extra: &str) -> String {
    let compat = match mode {
        Some(m) => format!(
            r#"<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{m}"/></w:compat>"#
        ),
        None => String::new(),
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:defaultTabStop w:val="720"/>{compat}{extra}</w:settings>"#
    )
}

pub(crate) fn font_styles(font: &str, sz_hp: u32, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/><w:sz w:val="{sz_hp}"/><w:szCs w:val="{sz_hp}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{extra}</w:styles>"#
    )
}

pub(crate) const LETTER_SECT: &str = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
const LETTER_LANDSCAPE_SECT: &str = r#"<w:sectPr><w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;

#[derive(Clone, Debug)]
pub(crate) struct DrawnBox {
    pub(crate) rect: PdfRect,
    pub(crate) fill: Option<[u8; 4]>,
}

pub(crate) struct PdfPage {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) chars: Vec<CharBox>,
    pub(crate) boxes: Vec<DrawnBox>,
    pub(crate) hlines: Vec<(PdfRect, Option<[u8; 4]>)>,
    pub(crate) vlines: Vec<(PdfRect, Option<[u8; 4]>)>,
    pub(crate) diag_strokes: Vec<PdfRect>,
    // Read only by the tests that run on Windows (`k0192_phase_h8`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) pictures: Vec<PdfRect>,
}

impl PdfPage {
    pub(crate) fn find_word(&self, needle: &str) -> Option<(f32, f32, f32, f32)> {
        let mut lines: Vec<(f32, Vec<&CharBox>)> = Vec::new();
        for c in &self.chars {
            if let Some(l) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y0).abs() < 4.0) {
                l.0 = l.0.min(c.rect_pt.y0);
                l.1.push(c);
            } else {
                lines.push((c.rect_pt.y0, vec![c]));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, mut cs) in lines {
            cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let text: String = cs.iter().map(|c| c.ch).collect();
            if let Some(byte_idx) = text.find(needle) {
                let ci = text[..byte_idx].chars().count();
                let clen = needle.chars().count();
                let slice = &cs[ci..ci + clen];
                let x0 = slice.iter().map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
                let x1 = slice.iter().map(|c| c.rect_pt.x1).fold(f32::NEG_INFINITY, f32::max);
                let y0 = slice.iter().map(|c| c.rect_pt.y0).fold(f32::INFINITY, f32::min);
                let y1 = slice.iter().map(|c| c.rect_pt.y1).fold(f32::NEG_INFINITY, f32::max);
                return Some((x0, x1, y0, y1));
            }
        }
        None
    }

    /// The baseline of `needle` where it is within 1 pt of `baseline`: for texts beside each other a little higher and lower, which `find_word` takes for one line.
    fn word_near(&self, needle: &str, baseline: f32) -> Option<f32> {
        let mut line: Vec<&CharBox> = self.chars.iter().filter(|c| (c.rect_pt.y1 - baseline).abs() <= 1.0).collect();
        line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        let text: String = line.iter().map(|c| c.ch).collect();
        let first = text[..text.find(needle)?].chars().count();
        line.get(first).map(|c| c.rect_pt.y1)
    }

    fn has_gray_d9_rect(&self) -> bool {
        self.boxes.iter().any(|b| {
            let w = b.rect.x1 - b.rect.x0;
            let h = b.rect.y1 - b.rect.y0;
            w > 1.0
                && h > 1.0
                && w < self.width - 10.0
                && b.fill.is_some_and(|[r, g, bl, a]| a > 0 && r.abs_diff(0xd9) <= 2 && g.abs_diff(0xd9) <= 2 && bl.abs_diff(0xd9) <= 2)
        })
    }

    fn colored_boxes(&self) -> Vec<&DrawnBox> {
        self.boxes
            .iter()
            .filter(|b| {
                let w = b.rect.x1 - b.rect.x0;
                let h = b.rect.y1 - b.rect.y0;
                w > 5.0
                    && h > 5.0
                    && !(w > self.width - 5.0 && h > self.height - 5.0)
                    && b.fill.is_some_and(|[r, g, bl, a]| a > 0 && !(r >= 250 && g >= 250 && bl >= 250) && r.max(g).max(bl) > 40) // (the letters are black outlines)
            })
            .collect()
    }
}

pub(crate) fn export_pdf_pages(docx: &[u8], tag: &str) -> Vec<PdfPage> {
    if let Ok(dump_dir) = std::env::var("IBIS_K0192_H6_DUMP_PROBES")
        && !dump_dir.is_empty()
    {
        let _ = std::fs::create_dir_all(&dump_dir);
        let _ = std::fs::write(std::path::Path::new(&dump_dir).join(format!("{tag}.docx")), docx);
    }
    let mut container = PdfContainer::from_bytes(export_pdf_bytes(docx, tag)).expect("parse pdf");
    let count = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect pages").len();
    let mut out = Vec::new();
    for i in 0..count {
        let scene = interpret::interpret_page_scene(&mut container, i).expect("interpret page");
        let w = scene.info.crop_box.x1 - scene.info.crop_box.x0;
        let h = scene.info.crop_box.y1 - scene.info.crop_box.y0;
        let mut boxes = Vec::new();
        let mut hlines = Vec::new();
        let mut vlines = Vec::new();
        let mut diag_strokes = Vec::new();
        let mut pictures = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => {
                    let r = PdfRect {
                        x0: rect.x0.min(rect.x1),
                        y0: rect.y0.min(rect.y1),
                        x1: rect.x0.max(rect.x1),
                        y1: rect.y0.max(rect.y1),
                    };
                    let rw = r.x1 - r.x0;
                    let rh = r.y1 - r.y0;
                    if fill_rgba.is_some() {
                        if rw >= 3.0 && rh <= 2.5 {
                            hlines.push((r, *fill_rgba));
                        } else if rh >= 3.0 && rw <= 2.5 {
                            vlines.push((r, *fill_rgba));
                        }
                    }
                    boxes.push(DrawnBox { rect: r, fill: *fill_rgba });
                }
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
                    let r = PdfRect {
                        x0: bounds.x0.min(bounds.x1),
                        y0: bounds.y0.min(bounds.y1),
                        x1: bounds.x0.max(bounds.x1),
                        y1: bounds.y0.max(bounds.y1),
                    };
                    let rw = r.x1 - r.x0;
                    let rh = r.y1 - r.y0;
                    let col = stroke_rgba.or(*fill_rgba);
                    if col.is_some() {
                        if rw >= 3.0 && rh <= 2.5 {
                            hlines.push((r, col));
                        } else if rh >= 3.0 && rw <= 2.5 {
                            vlines.push((r, col));
                        } else if stroke_rgba.is_some() && fill_rgba.is_none() && rw >= 3.0 && rh >= 3.0 && rw <= 25.0 && rh <= 25.0 {
                            diag_strokes.push(r);
                        }
                    }
                    boxes.push(DrawnBox { rect: r, fill: *fill_rgba });
                }
                DisplayCmd::DrawImage { bounds, .. } | DisplayCmd::DrawPicture { bounds, .. } => pictures.push(PdfRect {
                    x0: bounds.x0.min(bounds.x1),
                    y0: bounds.y0.min(bounds.y1),
                    x1: bounds.x0.max(bounds.x1),
                    y1: bounds.y0.max(bounds.y1),
                }),
                _ => {}
            }
        }
        out.push(PdfPage {
            width: w,
            height: h,
            chars: scene.text_index.chars,
            boxes,
            hlines,
            vlines,
            diag_strokes,
            pictures,
        });
    }
    out
}

fn dml_floating_rect(pos_v_emu: i64, cx_emu: i64, cy_emu: i64, wrap_xml: &str, color_hex: &str, id: u32) -> String {
    format!(
        concat!(
            r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="paragraph"><wp:posOffset>{pos_v_emu}</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="{cx_emu}" cy="{cy_emu}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap_xml}"#,
            r#"<wp:docPr id="{id}" name="Rect{id}"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">"#,
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx_emu}" cy="{cy_emu}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{color_hex}"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            r#"</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
        ),
        pos_v_emu = pos_v_emu,
        cx_emu = cx_emu,
        cy_emu = cy_emu,
        wrap_xml = wrap_xml,
        color_hex = color_hex,
        id = id,
    )
}

// ============================================================================
// H6-1: Floating shape eviction & Wrap::None unclamped (T01-T05)
// ============================================================================

#[test]
fn t01_vml_negative_margin_top_and_bottom_overflow_unclamped() {
    // h6_p01: pgMar top=36pt, VML margin-top:-45pt height:60pt (y=-9..51) + margin-top:760pt height:60pt (off-page).
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let body = concat!(
        r##"<w:p><w:r><w:pict><v:rect id="TopNeg" style="position:absolute;margin-left:0pt;margin-top:-45pt;width:120pt;height:60pt;z-index:1" fillcolor="#cc6600" stroked="f"/></w:pict><w:t>TopPara</w:t></w:r></w:p>"##,
        r##"<w:p><w:r><w:pict><v:rect id="BotOff" style="position:absolute;margin-left:150pt;margin-top:760pt;width:120pt;height:60pt;z-index:2" fillcolor="#3366cc" stroked="f"/></w:pict><w:t>SecondPara</w:t></w:r></w:p>"##,
    );
    let docx = build_docx_with(body, sect, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages = export_pdf_pages(&docx, "h6_p01_vml_neg_margin_top");
    assert_eq!(pages.len(), 1, "T01: Wrap::None VML must stay on 1 page");
    let boxes = pages[0].colored_boxes();
    // Top orange box must sit at y0 ≈ -9.0 pt (NOT clamped to 0.0 pt).
    let top_box = boxes
        .iter()
        .find(|b| b.fill.is_some_and(|[r, g, bl, _]| r > 180 && g > 80 && bl < 40))
        .unwrap_or_else(|| panic!("T01: top orange VML box not found; boxes={boxes:?}"));
    assert!(
        top_box.rect.y0 <= -8.5 && (top_box.rect.y0 - (-9.0)).abs() < 1.0,
        "T01: expected negative y0 ≈ -9.0pt (unclamped), got {:.2}..{:.2}",
        top_box.rect.y0,
        top_box.rect.y1
    );
    // Bottom blue box must NOT be pulled up into 732..792 (stays at y0 > 790 off-page).
    let bad_clamped_blue = boxes
        .iter()
        .find(|b| b.fill.is_some_and(|[r, _, bl, _]| bl > 150 && r < 100) && b.rect.y0 < 780.0);
    assert!(bad_clamped_blue.is_none(), "T01: bottom Wrap::None VML must not be clamped into page; found {bad_clamped_blue:?}");
}

#[test]
fn t02_wrapsquare_over_page_and_margin_evicts_anchor_to_page2() {
    let make = |cy_pt: i64, tag: &str| {
        // Fill landscape Letter (frame.top=72, frame.bottom=540) down to ~y=504pt (32 lines of Calibri 11pt ≈ 430pt -> y≈502pt).
        let mut body = String::new();
        for i in 1..=32 {
            body.push_str(&format!(r#"<w:p><w:r><w:t>FillRow{i:02}</w:t></w:r></w:p>"#));
        }
        let shape = dml_floating_rect(144 * 1_270, 2_540_000, cy_pt * 12_700, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "CC6600", 1);
        body.push_str(&format!(r#"<w:p>{shape}<w:r><w:t>EvictedAnchor</w:t></w:r></w:p>"#));
        let docx = build_docx_with(&body, LETTER_LANDSCAPE_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
        export_pdf_pages(&docx, tag)
    };
    for (label, cy_pt, tag) in [("h6_p02a (over page)", 110, "h6_p02a_wrapsquare_over_page"), ("h6_p02b (over margin)", 75, "h6_p02b_wrapsquare_over_margin")] {
        let pages = make(cy_pt, tag);
        assert_eq!(pages.len(), 2, "T02 {label}: expected 2 pages, got {}", pages.len());
        assert!(pages[1].find_word("EvictedAnchor").is_some(), "T02 {label}: EvictedAnchor must move to page 2");
        let bx = pages[1]
            .colored_boxes()
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("T02 {label}: shape missing on page 2"));
        assert!((bx.rect.y0 - 86.4).abs() < 1.0, "T02 {label}: p2 shape y0 expected ~86.4pt, got {:.2}", bx.rect.y0);
    }
}

#[test]
fn t03_wrapnone_over_page_and_margin_stays_on_page1_unclamped() {
    let make = |cy_pt: i64, tag: &str| {
        let mut body = String::new();
        for i in 1..=32 {
            body.push_str(&format!(r#"<w:p><w:r><w:t>FillRow{i:02}</w:t></w:r></w:p>"#));
        }
        let shape = dml_floating_rect(144 * 1_270, 2_540_000, cy_pt * 12_700, "<wp:wrapNone/>", "CC6600", 2);
        body.push_str(&format!(r#"<w:p>{shape}<w:r><w:t>StayAnchor</w:t></w:r></w:p>"#));
        let docx = build_docx_with(&body, LETTER_LANDSCAPE_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
        export_pdf_pages(&docx, tag)
    };
    let p_over = make(110, "h6_p02c_wrapnone_over_page");
    assert_eq!(p_over.len(), 1, "T03 h6_p02c: wrapNone over page bottom must stay 1 page");
    assert!(p_over[0].find_word("StayAnchor").is_some());
    let bx_c = p_over[0].colored_boxes().into_iter().next().expect("T03 h6_p02c box");
    assert!(bx_c.rect.y0 > 514.0, "T03 h6_p02c: wrapNone must not clamp up to 502pt, got y0={:.2}", bx_c.rect.y0);

    let p_mar = make(75, "h6_p02d_wrapnone_over_margin");
    assert_eq!(p_mar.len(), 1, "T03 h6_p02d: wrapNone over margin must stay 1 page");
    let bx_d = p_mar[0].colored_boxes().into_iter().next().expect("T03 h6_p02d box");
    assert!((bx_c.rect.y0 - bx_d.rect.y0).abs() < 0.5, "T03: wrapNone y0 must match whether h=110 or h=75");
}

#[test]
fn t04_midpage_large_posoffset_clamps_and_wide_or_empty_anchor_evicts() {
    // h6_p17a/b: mid-page y≈372pt (22 lines), posOffset=266pt / 360pt, h=140pt (para_top+h=512<=720) -> 1 page, clamped to 580..720.
    for (pos_pt, tag) in [(266, "h6_p17a_midpage_pos266_narrow"), (360, "h6_p17b_midpage_pos360_over_margin")] {
        let mut body = String::new();
        for i in 1..=22 {
            body.push_str(&format!(r#"<w:p><w:r><w:t>MidLine{i:02}</w:t></w:r></w:p>"#));
        }
        let shape = dml_floating_rect(pos_pt * 12_700, 1_270_000, 140 * 12_700, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "CC6600", 3);
        body.push_str(&format!(r#"<w:p>{shape}<w:r><w:t>MidAnchor</w:t></w:r></w:p>"#));
        let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
        let pages = export_pdf_pages(&docx, tag);
        assert_eq!(pages.len(), 1, "T04 {tag}: expected 1 page, got {}", pages.len());
        let bx = pages[0].colored_boxes().into_iter().next().expect("T04 mid box");
        assert!(
            (bx.rect.y0 - 580.0).abs() < 1.0 && (bx.rect.y1 - 720.0).abs() < 1.0,
            "T04 {tag}: expected clamped 580..720pt, got {:.2}..{:.2}",
            bx.rect.y0,
            bx.rect.y1
        );
    }
    // h6_p17c (page-wide 793pt) & h6_p17d (empty anchor paragraph) at bottom of landscape Letter -> 2 pages.
    for (cx_pt, text, tag) in [
        (793, "WideAnchor", "h6_p17c_botpage_pos14_wide793"),
        (200, "", "h6_p17d_botpage_pos14_empty_anchor"),
    ] {
        let mut body = String::new();
        for i in 1..=32 {
            body.push_str(&format!(r#"<w:p><w:r><w:t>FillRow{i:02}</w:t></w:r></w:p>"#));
        }
        let shape = dml_floating_rect(144 * 1_270, cx_pt * 12_700, 110 * 12_700, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "CC6600", 4);
        let text_run = if text.is_empty() { String::new() } else { format!(r#"<w:r><w:t>{text}</w:t></w:r>"#) };
        body.push_str(&format!(r#"<w:p>{shape}{text_run}</w:p>"#));
        let docx = build_docx_with(&body, LETTER_LANDSCAPE_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
        let pages = export_pdf_pages(&docx, tag);
        assert_eq!(pages.len(), 2, "T04 {tag}: expected 2 pages, got {}", pages.len());
        let bx = pages[1].colored_boxes().into_iter().next().expect("T04 p2 box");
        assert!((bx.rect.y0 - 86.4).abs() < 1.0, "T04 {tag}: p2 shape y0 expected ~86.4pt, got {:.2}", bx.rect.y0);
    }
}

#[test]
fn t05_page_top_tall_wrapsquare_no_infinite_loop() {
    let shape = dml_floating_rect(0, 1_270_000, 800 * 12_700, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "CC6600", 5);
    let body = format!(r#"<w:p>{shape}<w:r><w:t>TallAtTop</w:t></w:r></w:p>"#);
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages = export_pdf_pages(&docx, "t05_tall_at_top");
    assert_eq!(pages.len(), 1, "T05: oversized shape at page top must terminate on 1 page");
    assert!(pages[0].find_word("TallAtTop").is_some());
}

#[test]
fn t05b_wrapping_shape_stays_on_the_page_as_word_keeps_it_in_each_mode() {
    // Windows Word's PDFs of 2026-12-15 (`w:compatibilityMode` 12, 14 and none are the same): (name, lines before, offset, width, height, landscape, wrap, mode 15's page and top,
    // the other modes' page and top).
    const SQUARE: &str = r#"<wp:wrapSquare wrapText="bothSides"/>"#;
    const TOP_BOTTOM: &str = "<wp:wrapTopAndBottom/>";
    type Case = (&'static str, usize, f32, i64, i64, bool, &'static str, (usize, f32), (usize, f32));
    let cases: [Case; 9] = [
        ("evict110", 32, 14.4, 200, 110, true, SQUARE, (1, 86.4), (0, 502.0)),
        ("evict75", 32, 14.4, 200, 75, true, SQUARE, (1, 86.4), (0, 516.1)),
        ("evictneg", 32, -60.0, 200, 75, true, SQUARE, (0, 441.7), (0, 441.7)),
        ("topbot75", 32, 14.4, 200, 75, true, TOP_BOTTOM, (1, 86.4), (0, 516.1)),
        ("clamp266", 22, 266.0, 200, 140, false, SQUARE, (0, 580.0), (0, 633.4)),
        ("clamp360", 22, 360.0, 200, 140, false, SQUARE, (0, 580.0), (0, 652.0)),
        ("clamptb300", 22, 300.0, 200, 140, false, TOP_BOTTOM, (0, 580.0), (0, 652.0)),
        ("negtop", 0, -100.0, 200, 60, false, SQUARE, (0, 72.0), (0, 0.0)),
        ("tall", 20, 0.0, 100, 700, false, SQUARE, (1, 72.0), (0, 92.0)),
    ];
    let mut wrong = Vec::new();
    for mode in [Some(15), Some(14), Some(12), None] {
        for &(name, lines, offset, w, h, landscape, wrap, new, old) in &cases {
            let mut body: String = (0..lines).map(|i| format!("<w:p><w:r><w:t>Fill{i:02}</w:t></w:r></w:p>")).collect();
            let shape = dml_floating_rect((offset * 12_700.0) as i64, w * 12_700, h * 12_700, wrap, "CC6600", 1);
            body.push_str(&format!("<w:p>{shape}<w:r><w:t>Anchor</w:t></w:r></w:p><w:p><w:r><w:t>After</w:t></w:r></w:p>"));
            let sect = if landscape { LETTER_LANDSCAPE_SECT } else { LETTER_SECT };
            let docx = build_docx_with(&body, sect, Some(&settings_compat(mode, "")), Some(&font_styles("Calibri", 22, "")), &[]);
            let pages = export_pdf_pages(&docx, &format!("t05b_{name}_{mode:?}"));
            let want = if mode == Some(15) { new } else { old };
            let got = pages.iter().enumerate().find_map(|(i, p)| p.colored_boxes().first().map(|b| (i, b.rect.y0)));
            if !got.is_some_and(|(i, y)| i == want.0 && (y - want.1).abs() <= 0.6) {
                wrong.push(format!("{name} {mode:?}: {want:?}, got {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "T05b:\n{}", wrong.join("\n"));
}

// ============================================================================
// H6-2: RowSplit widowControl / keepLines / keepWithNext (T06-T09)
// ============================================================================

fn build_rowsplit_probe(p53_ppr: &str, extra_p53_lines: usize) -> Vec<u8> {
    // 1-row 2-col splittable table with 47 1-line paragraphs in col 0 (filling 631pt of the 648pt frame, leaving room for one line)
    // followed by a multi-line paragraph that straddles the page break, then `AfterSplitPara`.
    let mut c0 = String::new();
    for i in 1..=47 {
        c0.push_str(&format!(r#"<w:p><w:r><w:t>RowLine{i:02}</w:t></w:r></w:p>"#));
    }
    let mut wrap_text = String::from("SplitTargetStart ");
    for k in 0..extra_p53_lines {
        wrap_text.push_str(&format!("Segment{k}WordLongEnoughToWrapLine "));
    }
    wrap_text.push_str("SplitTargetEnd");
    c0.push_str(&format!(r#"<w:p>{p53_ppr}<w:r><w:t>{wrap_text}</w:t></w:r></w:p>"#));
    c0.push_str(r#"<w:p><w:r><w:t>AfterSplitPara</w:t></w:r></w:p>"#);
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr>{c0}</w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>SideCol</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
        ),
        c0 = c0
    );
    build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[])
}

#[test]
fn t06_rowsplit_widow_control_on_and_off() {
    // 2-line paragraph straddling page end: default widowControl ON keeps both lines together on page 2.
    let docx_on = build_rowsplit_probe("", 2);
    let pages_on = export_pdf_pages(&docx_on, "h6_p03a_rowsplit_widow_on");
    assert_eq!(pages_on.len(), 2, "T06 widow ON: expected 2 pages");
    assert!(pages_on[0].find_word("SplitTargetStart").is_none(), "T06 widow ON: line 1 must not be orphaned on p1");
    assert!(pages_on[1].find_word("SplitTargetStart").is_some(), "T06 widow ON: whole 2-line para on p2");
    assert!(pages_on[1].find_word("SplitTargetEnd").is_some());
    let y_after_on = pages_on[1].find_word("AfterSplitPara").expect("AfterSplitPara on p2").2;

    // widowControl=0 splits line 1 onto p1, line 2 onto p2 -> AfterSplitPara is 1 line (~13.4pt) higher on p2!
    let docx_off = build_rowsplit_probe(r#"<w:pPr><w:widowControl w:val="0"/></w:pPr>"#, 2);
    let pages_off = export_pdf_pages(&docx_off, "h6_p03b_rowsplit_widow_off");
    assert_eq!(pages_off.len(), 2, "T06 widow OFF: expected 2 pages");
    assert!(pages_off[0].find_word("SplitTargetStart").is_some(), "T06 widow OFF: line 1 stays on p1");
    assert!(pages_off[1].find_word("SplitTargetEnd").is_some(), "T06 widow OFF: line 2 on p2");
    let y_after_off = pages_off[1].find_word("AfterSplitPara").expect("AfterSplitPara on p2").2;
    assert!(
        (y_after_on - y_after_off) > 10.0,
        "T06: widow ON p2 AfterSplitPara ({y_after_on:.2}) must be ~1 line lower than widow OFF ({y_after_off:.2})"
    );
}

#[test]
fn t07_rowsplit_three_line_widow_prevention() {
    // 46 lines leave room for two of the paragraph's three: one alone at the foot and one alone at the top are both refused, so the whole paragraph goes on
    // (Windows Word's PDF of 2026-12-15, `r_w3fit2`; the test design had guessed 1 | 2).
    let mut c0 = String::new();
    for i in 1..=46 {
        c0.push_str(&format!(r#"<w:p><w:r><w:t>Lead{i:02}</w:t></w:r></w:p>"#));
    }
    // 3 explicit lines inside 1 paragraph via `<w:br/>` so line count is deterministic (3 lines).
    c0.push_str(
        r#"<w:p><w:r><w:t>TriLineOne</w:t><w:br/><w:t>TriLineTwo</w:t><w:br/><w:t>TriLineThree</w:t></w:r></w:p>"#,
    );
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>{c0}</w:tc></w:tr></w:tbl>"#
        ),
        c0 = c0
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages = export_pdf_pages(&docx, "t07_rowsplit_3line_widow");
    assert_eq!(pages.len(), 2, "T07: expected 2 pages");
    assert!(pages[0].find_word("Lead46").is_some(), "T07: the lines before stay");
    for w in ["TriLineOne", "TriLineTwo"] {
        assert!(pages[0].find_word(w).is_none() && pages[1].find_word(w).is_some(), "T07: {w} goes on with the last line");
    }
    assert!(pages[1].find_word("TriLineThree").is_some(), "T07: TriLineThree on p2");
}

#[test]
fn t07b_rowsplit_divides_a_paragraph_where_word_does() {
    // Windows Word's PDFs of 2026-12-15 (`r_w*fit*`): 48 lines of Calibri 11 pt fill a page. (Lines of the paragraph, how many of them fit, how many stay on page 1.)
    let table = |cells: &[String]| {
        let w = 9360 / cells.len();
        format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid>{}</w:tblGrid><w:tr>{}</w:tr></w:tbl>"#,
            format!(r#"<w:gridCol w:w="{w}"/>"#).repeat(cells.len()),
            cells.iter().map(|c| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/></w:tcPr>{c}</w:tc>"#)).collect::<String>()
        )
    };
    let lead = |n: usize, t: &str| (0..n).map(|i| format!("<w:p><w:r><w:t>{t}{i:02}</w:t></w:r></w:p>")).collect::<String>();
    let lines = |n: usize, t: &str| format!("<w:p><w:r>{}</w:r></w:p>", (1..=n).map(|i| format!("<w:t>{t}{i}</w:t>")).collect::<Vec<_>>().join("<w:br/>"));
    let pages_of = |cells: &[String], tag: &str| {
        let docx = build_docx_with(&table(cells), LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
        export_pdf_pages(&docx, tag)
    };
    let stay = |pages: &[PdfPage], n: usize, t: &str| (1..=n).filter(|i| pages[0].find_word(&format!("{t}{i}")).is_some()).count();
    for (n, fit, stays) in [(2, 1, 0), (3, 1, 0), (3, 2, 0), (4, 1, 0), (4, 2, 2), (4, 3, 2), (5, 1, 0), (5, 2, 2), (5, 3, 3)] {
        let pages = pages_of(&[format!("{}{}{}", lead(48 - fit, "Row"), lines(n, "Mul"), lead(1, "End"))], &format!("t07b_{n}_{fit}"));
        assert_eq!((pages.len(), stay(&pages, n, "Mul")), (2, stays), "T07b: {n} lines, room for {fit}");
    }
    // Two cells: each is divided by its own rules (`r_col2b`), the second's 48 lines stay beside the first's 47.
    let pages = pages_of(&[format!("{}{}", lead(47, "Row"), lines(2, "Mul")), format!("{}{}{}", lead(46, "Sid"), lines(2, "Pai"), lead(1, "End"))], "t07b_cells");
    assert_eq!((stay(&pages, 2, "Mul"), stay(&pages, 2, "Pai")), (0, 2), "T07b: each cell by itself");
    assert!(pages[0].find_word("End00").is_none() && pages[1].find_word("End00").is_some());
}

#[test]
fn t08_rowsplit_keep_lines_and_keep_with_next() {
    // (a) h6_p03c: widowControl=0 + keepLines -> whole 2-line para moves to p2.
    let docx_kl = build_rowsplit_probe(r#"<w:pPr><w:widowControl w:val="0"/><w:keepLines/></w:pPr>"#, 2);
    let pages_kl = export_pdf_pages(&docx_kl, "h6_p03c_rowsplit_keeplines");
    assert_eq!(pages_kl.len(), 2);
    assert!(pages_kl[0].find_word("SplitTargetStart").is_none(), "T08 keepLines: line 1 must not stay on p1");
    assert!(pages_kl[1].find_word("SplitTargetStart").is_some(), "T08 keepLines: whole para on p2");

    // (b) keepWithNext heading at bottom of splittable cell moves together with following body paragraph to p2.
    let mut c0 = String::new();
    for i in 1..=47 {
        c0.push_str(&format!(r#"<w:p><w:r><w:t>Lead{i:02}</w:t></w:r></w:p>"#));
    }
    c0.push_str(r#"<w:p><w:pPr><w:keepNext/></w:pPr><w:r><w:t>HeadingKeepNext</w:t></w:r></w:p>"#);
    c0.push_str(r#"<w:p><w:r><w:t>BodyAfterHeading</w:t></w:r></w:p>"#);
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>{c0}</w:tc></w:tr></w:tbl>"#
        ),
        c0 = c0
    );
    let docx_kn = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages_kn = export_pdf_pages(&docx_kn, "t08_rowsplit_keep_next");
    assert_eq!(pages_kn.len(), 2);
    assert!(pages_kn[0].find_word("HeadingKeepNext").is_none(), "T08 keepNext: heading must not be stranded on p1");
    assert!(pages_kn[1].find_word("HeadingKeepNext").is_some(), "T08 keepNext: heading moves with body to p2");
    assert!(pages_kn[1].find_word("BodyAfterHeading").is_some());
}

#[test]
fn t09_rowsplit_multicol_convergence_and_oversized_keeplines_no_loop() {
    // (a) Two cells, each with a paragraph of two lines that has room for one of them: neither leaves a line alone.
    let mut c0 = String::new();
    let mut c1 = String::new();
    for i in 1..=47 {
        c0.push_str(&format!(r#"<w:p><w:r><w:t>L{i:02}</w:t></w:r></w:p>"#));
    }
    c0.push_str(r#"<w:p><w:r><w:t>LeftTwoA</w:t><w:br/><w:t>LeftTwoB</w:t></w:r></w:p>"#);
    for i in 1..=47 {
        c1.push_str(&format!(r#"<w:p><w:r><w:t>R{i:02}</w:t></w:r></w:p>"#));
    }
    c1.push_str(r#"<w:p><w:r><w:t>RightTwoA</w:t><w:br/><w:t>RightTwoB</w:t></w:r></w:p>"#);
    c1.push_str(r#"<w:p><w:r><w:t>RightEnd</w:t></w:r></w:p>"#);
    let body_mc = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr>{c0}</w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr>{c1}</w:tc></w:tr></w:tbl>"#
        ),
        c0 = c0,
        c1 = c1
    );
    let docx_mc = build_docx_with(&body_mc, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages_mc = export_pdf_pages(&docx_mc, "t09_rowsplit_multicol");
    assert_eq!(pages_mc.len(), 2);
    assert!(pages_mc[0].find_word("LeftTwoA").is_none() && pages_mc[1].find_word("LeftTwoA").is_some(), "T09: col 0 no orphan");
    assert!(pages_mc[0].find_word("RightTwoA").is_none() && pages_mc[1].find_word("RightTwoA").is_some(), "T09: col 1 no orphan");

    // (b) 70-line keepLines single paragraph in 1 cell (> 1 page) splits cleanly without infinite loop.
    let mut big = String::from(r#"<w:p><w:pPr><w:keepLines/></w:pPr><w:r>"#);
    for i in 1..=70 {
        if i > 1 {
            big.push_str("<w:br/>");
        }
        big.push_str(&format!(r#"<w:t>MegaLine{i:02}</w:t>"#));
    }
    big.push_str("</w:r></w:p>");
    let body_big = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>{big}</w:tc></w:tr></w:tbl>"#
        ),
        big = big
    );
    let docx_big = build_docx_with(&body_big, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages_big = export_pdf_pages(&docx_big, "t09_rowsplit_70line_keeplines");
    assert!(pages_big.len() >= 2, "T09: 70-line keepLines cell must split cleanly across >=2 pages, got {}", pages_big.len());
    assert!(pages_big[0].find_word("MegaLine01").is_some());
    assert!(pages_big.last().unwrap().find_word("MegaLine70").is_some());
}

// ============================================================================
// H6-3: Styled `line_metrics()` consistency (T10-T11)
// ============================================================================

#[test]
fn t10_century_gothic_bold_matches_regular_pitch() {
    let mut body = String::new();
    for i in 1..=20 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>RegLine{i:02}</w:t></w:r></w:p>"#));
    }
    for i in 1..=20 {
        body.push_str(&format!(r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>BoldLine{i:02}</w:t></w:r></w:p>"#));
    }
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Century Gothic", 22, "")), &[]);
    let pages = export_pdf_pages(&docx, "h6_p04_century_gothic_bold");
    assert_eq!(pages.len(), 1);
    let p0 = &pages[0];
    let r1 = p0.find_word("RegLine01").expect("RegLine01").2;
    let r20 = p0.find_word("RegLine20").expect("RegLine20").2;
    let b1 = p0.find_word("BoldLine01").expect("BoldLine01").2;
    let b20 = p0.find_word("BoldLine20").expect("BoldLine20").2;
    let reg_pitch = (r20 - r1) / 19.0;
    let bold_pitch = (b20 - b1) / 19.0;
    assert!((reg_pitch - 13.486).abs() < 0.05, "T10: Century Gothic Regular pitch expected ~13.486pt, got {reg_pitch:.4}");
    assert!((bold_pitch - 13.486).abs() < 0.05, "T10: Century Gothic Bold pitch expected ~13.486pt, got {bold_pitch:.4}");
    assert!((bold_pitch - reg_pitch).abs() < 0.05, "T10: |Bold - Regular| pitch diff must be <= 0.05pt, got {:.4}", (bold_pitch - reg_pitch).abs());
}

/// The faces that ask for their typographic metrics (`OS/2` fsSelection bit 7) have Word's line of them: Aptos, today's typeface of a new document, was 15.25 pt a line at 11 pt and 1.08 lines
/// with the Windows ones, 14.50 in Word (`test/fixtures/office-truth/2026-12-17-word-line-metrics.tsv`). Cambria Math's is from its file, which only Windows has.
#[test]
fn the_line_of_a_face_that_asks_for_typographic_metrics_is_of_them() {
    let mut cases = vec![("Aptos", 22, 240, 13.41), ("Aptos", 22, 259, 14.50), ("Aptos Narrow", 20, 276, 14.04), ("Calibri", 22, 259, 14.49), ("Segoe UI", 20, 240, 13.29)];
    if cfg!(windows) {
        cases.push(("Cambria Math", 20, 240, 11.71));
    }
    for (face, half_points, line, expected) in cases {
        for bold in ["", "<w:b/>"] {
            let body: String = (1..=20)
                .map(|i| format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{line}" w:lineRule="auto"/></w:pPr><w:r><w:rPr>{bold}</w:rPr><w:t>Line{i:02}</w:t></w:r></w:p>"#))
                .collect();
            let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles(face, half_points, "")), &[]);
            let pages = export_pdf_pages(&docx, "k0192_typo_metrics");
            assert_eq!(pages.len(), 1);
            let at = |word: &str| pages[0].find_word(word).unwrap_or_else(|| panic!("{word}")).2;
            let pitch = (at("Line20") - at("Line01")) / 19.0;
            assert!((pitch - expected).abs() < 0.05, "{face} {} pt{}, {line}/240 lines: {pitch:.3} pt a line, {expected} in Word", half_points as f64 / 2.0, if bold.is_empty() { "" } else { " bold" });
        }
    }
}

#[test]
fn t11_east_asian_and_ms_fixed_non_regression() {
    let mut body = String::new();
    for (idx, face) in ["Yu Mincho", "MS Mincho", "MS Gothic", "Meiryo"].iter().enumerate() {
        body.push_str(&format!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="{face}" w:eastAsia="{face}" w:hAnsi="{face}"/><w:sz w:val="21"/></w:rPr><w:t>EaReg{idx}</w:t></w:r></w:p>"#
        ));
        body.push_str(&format!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="{face}" w:eastAsia="{face}" w:hAnsi="{face}"/><w:b/><w:sz w:val="21"/></w:rPr><w:t>EaBold{idx}</w:t></w:r></w:p>"#
        ));
    }
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Yu Mincho", 21, "")), &[]);
    let pages = export_pdf_pages(&docx, "t11_ea_non_regression");
    assert_eq!(pages.len(), 1);
    for idx in 0..4 {
        assert!(pages[0].find_word(&format!("EaReg{idx}")).is_some());
        assert!(pages[0].find_word(&format!("EaBold{idx}")).is_some());
    }
    // Verify MS Mincho 10.5pt line pitch stays ~13.62pt (332/256 * 10.5), never inflated by external leading.
    let y_ms_reg = pages[0].find_word("EaReg1").unwrap().2;
    let y_ms_bold = pages[0].find_word("EaBold1").unwrap().2;
    let ms_pitch = y_ms_bold - y_ms_reg;
    assert!((ms_pitch - 13.62).abs() < 0.5, "T11: MS Mincho 10.5pt pitch expected ~13.62pt, got {ms_pitch:.2}");
}

// ============================================================================
// H6-4: Legacy fldChar form fields (T12-T14)
// ============================================================================

fn checkbox_fld_xml(name: &str, size_xml: &str, default_val: u8, checked_xml: &str, with_separate: bool) -> String {
    let sep = if with_separate {
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#
    } else {
        ""
    };
    format!(
        concat!(
            r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="{name}"/><w:enabled/><w:calcOnExit w:val="0"/>"#,
            r#"<w:checkBox>{size_xml}<w:default w:val="{default_val}"/>{checked_xml}</w:checkBox></w:ffData></w:fldChar></w:r>"#,
            r#"<w:r><w:instrText xml:space="preserve"> FORMCHECKBOX </w:instrText></w:r>{sep}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        ),
        name = name,
        size_xml = size_xml,
        default_val = default_val,
        checked_xml = checked_xml,
        sep = sep
    )
}

#[test]
fn t12_formcheckbox_default_checked_size_roundtrip_and_no_fake_highlight() {
    let body = format!(
        concat!(
            r#"<w:p>{cb1}<w:r><w:t xml:space="preserve"> Def0_NoChecked</w:t></w:r></w:p>"#,
            r#"<w:p>{cb2}<w:r><w:t xml:space="preserve"> Def1_NoChecked</w:t></w:r></w:p>"#,
            r#"<w:p>{cb3}<w:r><w:t xml:space="preserve"> Def1_Checked0</w:t></w:r></w:p>"#,
            r#"<w:p>{cb4}<w:r><w:t xml:space="preserve"> Def0_Checked1_Size28</w:t></w:r></w:p>"#,
        ),
        cb1 = checkbox_fld_xml("C1", "<w:sizeAuto/>", 0, "", true),
        cb2 = checkbox_fld_xml("C2", "<w:sizeAuto/>", 1, "", true),
        cb3 = checkbox_fld_xml("C3", "<w:sizeAuto/>", 1, r#"<w:checked w:val="0"/>"#, true),
        cb4 = checkbox_fld_xml("C4", r#"<w:size w:val="28"/>"#, 0, r#"<w:checked w:val="1"/>"#, true),
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let opened = ibis_formats::open(docx.as_slice()).expect("open checkbox doc");
    let flow = opened.presentation.flow.as_deref().expect("flow");
    let extract = |flow: &ibis_doc_model::FlowDocument| -> Vec<(String, bool, bool, bool, Option<u32>, Option<ibis_doc_model::Rgb>)> {
        let mut res = Vec::new();
        for b in &flow.body {
            if let Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::FormField(ff) = &r.kind
                        && let FormFieldKind::CheckBox { checked, default, size_auto, size } = &ff.kind
                    {
                        res.push((ff.name.clone(), *checked, *default, *size_auto, *size, r.style.highlight));
                    }
                }
            }
        }
        res
    };
    let parsed = extract(flow);
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0], ("C1".into(), false, false, true, None, None));
    assert_eq!(parsed[1], ("C2".into(), true, true, true, None, None), "T12: Def1_NoChecked must fall back to default=true");
    assert_eq!(parsed[2], ("C3".into(), false, true, true, None, None), "T12: Def1_Checked0 must honor explicit checked=0");
    assert_eq!(parsed[3], ("C4".into(), true, false, false, Some(28), None), "T12: explicit w:size=28 preserved with no fake highlight");

    // Re-save (edit paragraph text slightly to exercise save path) and reload.
    let mut pres = opened.presentation.clone();
    if let Some(f) = pres.flow.as_mut()
        && let Some(Block::Paragraph(p)) = std::sync::Arc::make_mut(f).body.first_mut()
    {
        p.runs.push(ibis_doc_model::FlowRun::new(FlowRunKind::Text(" edited".into()), Default::default()));
    }
    let saved = opened.source.save(&pres, SaveOptions::default()).expect("save");
    let saved_pkg = Package::open(saved.clone()).expect("open saved pkg");
    let doc_xml = String::from_utf8(saved_pkg.read("word/document.xml").expect("doc xml")).expect("utf8");
    assert!(!doc_xml.contains("w:highlight"), "T12: saved XML must not inject fake <w:highlight>");

    let reloaded = ibis_formats::read(&saved).expect("reload");
    let re = extract(reloaded.flow.as_deref().expect("reloaded flow"));
    assert_eq!(re, parsed, "T12: checkbox fields must roundtrip identically");
}

#[test]
fn t13_formcheckbox_row_height_size28_and_zero_pdf_shading() {
    // h6_p06: Arial 10pt 5-row table: plain / sizeAuto unchecked / sizeAuto checked / size=28 checked / FORMDROPDOWN.
    let dd_xml = concat!(
        r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="DD1"/><w:enabled/><w:calcOnExit w:val="0"/>"#,
        r#"<w:ddList><w:result w:val="0"/><w:default w:val="0"/><w:listEntry w:val="ChoiceOne"/><w:listEntry w:val="ChoiceTwo"/></w:ddList></w:ffData></w:fldChar></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> FORMDROPDOWN </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    );
    let make_row = |inner: &str| format!(r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p>{inner}</w:p></w:tc></w:tr>"#);
    let body = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
            r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>{r0}{r1}{r2}{r3}{r4}</w:tbl>"#
        ),
        r0 = make_row(r#"<w:r><w:t>PlainRow0</w:t></w:r>"#),
        r1 = make_row(&format!(r#"{}<w:r><w:t xml:space="preserve"> AutoUnchecked1</w:t></w:r>"#, checkbox_fld_xml("A1", "<w:sizeAuto/>", 0, "", false))),
        r2 = make_row(&format!(r#"{}<w:r><w:t xml:space="preserve"> AutoChecked2</w:t></w:r>"#, checkbox_fld_xml("A2", "<w:sizeAuto/>", 1, "", false))),
        r3 = make_row(&format!(r#"{}<w:r><w:t xml:space="preserve"> Size28Row3</w:t></w:r>"#, checkbox_fld_xml("A3", r#"<w:size w:val="28"/>"#, 1, "", false))),
        r4 = make_row(&format!(r#"{dd_xml}<w:r><w:t xml:space="preserve"> DropRow4</w:t></w:r>"#)),
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages = export_pdf_pages(&docx, "h6_p06_formcheckbox_table");
    let p0 = &pages[0];
    assert!(!p0.has_gray_d9_rect(), "T13 h6_p06: PDF must contain 0 gray 0xd9d9d9 shading rects");
    // The rows by the rules between them (the text of a row with a larger box is lower in it).
    let mut rules: Vec<f32> = p0.hlines.iter().filter(|(r, _)| r.x1 - r.x0 > 200.0).map(|(r, _)| (r.y0 + r.y1) / 2.0).collect();
    rules.sort_by(f32::total_cmp);
    rules.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let heights: Vec<f32> = rules.windows(2).map(|w| w[1] - w[0]).collect();
    let [h0, h1, h2, h3, _] = heights[..] else { panic!("T13 h6_p06: five rows, got {heights:?}") };
    assert!((h1 - 12.0).abs() < 0.4 && (h1 - h0).abs() <= 0.3, "T13: sizeAuto row height expected ~12.0pt (same as plain {h0:.2}), got {h1:.2}");
    assert!((h2 - 12.0).abs() < 0.4, "T13: sizeAuto checked row height expected ~12.0pt, got {h2:.2}");
    assert!(h3 >= h1 + 3.0, "T13: size=28 row ({h3:.2}) must be >= 3.0pt taller than sizeAuto ({h1:.2})");
    assert!(p0.diag_strokes.len() >= 4, "T13: checked boxes (A2, A3) must draw diagonal X vector strokes, found {}", p0.diag_strokes.len());

    // h6_p15: separate-delimited 4 checkboxes -> pitch ~11.5pt (no +1.8pt Segoe UI Symbol inflation), 0 gray rects.
    let body15 = format!(
        concat!(
            r#"<w:p>{c1}<w:r><w:t xml:space="preserve"> Def0_NoChecked</w:t></w:r></w:p>"#,
            r#"<w:p>{c2}<w:r><w:t xml:space="preserve"> Def1_NoChecked</w:t></w:r></w:p>"#,
            r#"<w:p>{c3}<w:r><w:t xml:space="preserve"> Def1_Checked0</w:t></w:r></w:p>"#,
            r#"<w:p>{c4}<w:r><w:t xml:space="preserve"> Def0_Checked1</w:t></w:r></w:p>"#,
        ),
        c1 = checkbox_fld_xml("S1", "<w:sizeAuto/>", 0, "", true),
        c2 = checkbox_fld_xml("S2", "<w:sizeAuto/>", 1, "", true),
        c3 = checkbox_fld_xml("S3", "<w:sizeAuto/>", 1, r#"<w:checked w:val="0"/>"#, true),
        c4 = checkbox_fld_xml("S4", "<w:sizeAuto/>", 0, r#"<w:checked w:val="1"/>"#, true),
    );
    let docx15 = build_docx_with(&body15, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages15 = export_pdf_pages(&docx15, "h6_p15_formcheckbox_separate");
    let p15 = &pages15[0];
    assert!(!p15.has_gray_d9_rect(), "T13 h6_p15: PDF must contain 0 gray 0xd9d9d9 shading rects");
    let p15_y0 = p15.find_word("Def0_NoChecked").unwrap().2;
    let p15_y3 = p15.find_word("Def0_Checked1").unwrap().2;
    let pitch15 = (p15_y3 - p15_y0) / 3.0;
    assert!((pitch15 - 11.5).abs() < 0.4, "T13 h6_p15: expected Arial 10pt pitch ~11.5pt, got {pitch15:.2}");
    // Exactly 2 boxes checked (S2, S4) -> 4 diagonal X strokes.
    assert_eq!(p15.diag_strokes.len(), 4, "T13 h6_p15: expected 4 diagonal strokes (2 checked boxes), got {}", p15.diag_strokes.len());
}

#[test]
fn t13b_checkbox_is_a_square_of_its_typefaces_line() {
    // Windows Word's PDFs of 2026-12-15: (typeface, `w:sz` of the run, the middle of the outline's pen left and right, the side from top to bottom, where the text after it begins).
    let cases = [
        ("Arial", 16u32, 73.10f32, 80.06f32, 81.26f32),
        ("Arial", 20, 73.10, 82.34, 83.54),
        ("Arial", 28, 73.10, 86.90, 88.10),
        ("Arial", 72, 73.10, 112.22, 113.42),
        ("Calibri", 20, 73.10, 83.06, 84.26),
        ("Century Gothic", 20, 73.10, 83.06, 84.26),
    ];
    for (face, sz, left, right, after) in cases {
        for own_size in [false, true] {
            let cb = if own_size { checkbox_fld_xml("B", &format!(r#"<w:size w:val="{sz}"/>"#), 1, "", true) } else { checkbox_fld_xml("B", "<w:sizeAuto/>", 1, "", true).replace("<w:r>", &format!(r#"<w:r><w:rPr><w:sz w:val="{sz}"/></w:rPr>"#)) };
            let body = format!("<w:p>{cb}<w:r><w:t>end</w:t></w:r></w:p>");
            let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles(face, 20, "")), &[]);
            let page = &export_pdf_pages(&docx, &format!("t13b_{}_{sz}_{own_size}", face.replace(' ', "")))[0];
            let mid = |r: &PdfRect| ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
            let xs: Vec<f32> = page.vlines.iter().map(|(r, _)| mid(r).0).collect();
            let ys: Vec<f32> = page.hlines.iter().map(|(r, _)| mid(r).1).collect();
            assert_eq!((xs.len(), ys.len()), (2, 2), "T13b {face} {sz}: the outline's four sides");
            let (x0, x1) = (xs[0].min(xs[1]), xs[0].max(xs[1]));
            let side = (ys[0] - ys[1]).abs();
            let end = page.find_word("end").expect("the text after the box").0;
            assert!((x0 - left).abs() <= 0.25 && (x1 - right).abs() <= 0.35, "T13b {face} {sz} own size {own_size}: {left}..{right}, got {x0:.2}..{x1:.2}");
            assert!((side - (right - left)).abs() <= 0.35, "T13b {face} {sz} own size {own_size}: a square of {:.2}, got {side:.2} high", right - left);
            assert!((end - after).abs() <= 0.35, "T13b {face} {sz} own size {own_size}: text after it at {after}, got {end:.2}");
        }
    }
}

#[test]
fn t13c_checkbox_in_east_asian_typefaces_has_words_line() {
    // Windows Word's PDFs of 2026-12-15: the side of the outline (the middle of its pen) and how far its top is above the text's baseline. 10.5 pt by `w:sizeAuto`, 14 pt by `w:size`.
    let cases = [
        ("MS Mincho", 11.28f32, 9.48f32, 15.84f32, 12.96f32),
        ("Yu Mincho", 15.24, 11.28, 21.12, 15.48),
        ("Meiryo", 18.24, 12.36, 25.08, 17.04),
        ("Segoe UI", 11.64, 10.2, 16.32, 13.92),
    ];
    let mut wrong = Vec::new();
    for (face, side, above, side14, above14) in cases {
        for (size_xml, side, above) in [("<w:sizeAuto/>", side, above), (r#"<w:size w:val="28"/>"#, side14, above14)] {
            let body = format!("<w:p>{}<w:r><w:t>H</w:t></w:r></w:p>", checkbox_fld_xml("B", size_xml, 1, "", true));
            let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles(face, 21, "").replace("w:cs=", &format!(r#"w:eastAsia="{face}" w:cs="#))), &[]);
            let page = &export_pdf_pages(&docx, &format!("t13c_{}_{}", face.replace(' ', ""), size_xml.len()))[0];
            let ys: Vec<f32> = page.hlines.iter().map(|(r, _)| (r.y0 + r.y1) / 2.0).collect();
            let xs: Vec<f32> = page.vlines.iter().map(|(r, _)| (r.x0 + r.x1) / 2.0).collect();
            let (top, bottom) = (ys.iter().copied().fold(f32::INFINITY, f32::min), ys.iter().copied().fold(0.0, f32::max));
            let (left, right) = (xs.iter().copied().fold(f32::INFINITY, f32::min), xs.iter().copied().fold(0.0, f32::max));
            let baseline = page.find_word("H").expect("the text").3;
            if (right - left - side).abs() > 0.35 || (bottom - top - side).abs() > 0.35 || (baseline - top - above).abs() > 0.35 {
                wrong.push(format!("{face} {size_xml}: side {side} above {above}, got {:.2} x {:.2}, {:.2}", right - left, bottom - top, baseline - top));
            }
        }
    }
    assert!(wrong.is_empty(), "T13c:\n{}", wrong.join("\n"));
}

#[test]
fn t14_formtext_empty_result_nbsp5_default_typed_and_zero_shading() {
    let formtext = |name: &str, default_xml: &str, result_xml: &str| {
        format!(
            concat!(
                r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="{name}"/><w:enabled/><w:calcOnExit w:val="0"/>"#,
                r#"<w:textInput>{default_xml}</w:textInput></w:ffData></w:fldChar></w:r>"#,
                r#"<w:r><w:instrText xml:space="preserve"> FORMTEXT </w:instrText></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>{result_xml}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
            ),
            name = name,
            default_xml = default_xml,
            result_xml = result_xml
        )
    };
    let body = format!(
        concat!(
            r#"<w:p><w:r><w:t>RefA::END</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>A:</w:t></w:r>{ft_a}<w:r><w:t>:END</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>B:</w:t></w:r>{ft_b}<w:r><w:t>:END</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>C:</w:t></w:r>{ft_c}<w:r><w:t>:END</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>D:</w:t></w:r>{ft_d}<w:r><w:t>:END</w:t></w:r></w:p>"#,
        ),
        ft_a = formtext("FT_A", "", ""),
        ft_b = formtext("FT_B", "", r#"<w:r><w:t xml:space="preserve">&#160;&#160;&#160;&#160;&#160;</w:t></w:r>"#),
        ft_c = formtext("FT_C", r#"<w:default w:val="DefVal"/>"#, ""),
        ft_d = formtext("FT_D", "", r#"<w:r><w:t>TypedText</w:t></w:r>"#),
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages = export_pdf_pages(&docx, "h6_p07_formtext");
    let p0 = &pages[0];
    assert!(!p0.has_gray_d9_rect(), "T14: PDF must contain 0 gray 0xd9d9d9 shading rects");
    // The line that starts with the letter, as (text without its NBSPs, right edge of ":END"). ("A::END" is also the tail of "RefA::END".)
    let line = |label: char| {
        let first = p0.chars.iter().find(|c| c.ch == label && c.rect_pt.x0 < 74.0).unwrap_or_else(|| panic!("T14: the line {label}"));
        let mut cs: Vec<_> = p0.chars.iter().filter(|c| (c.rect_pt.y1 - first.rect_pt.y1).abs() < 1.0 && !matches!(c.ch, ' ' | '\u{a0}')).collect();
        cs.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        (cs.iter().map(|c| c.ch).collect::<String>(), cs.iter().map(|c| c.rect_pt.x1).fold(0.0f32, f32::max))
    };
    let (a, b, c) = (line('A'), line('B'), line('C'));
    assert_eq!((a.0.as_str(), b.0.as_str(), c.0.as_str()), ("A::END", "B::END", "C::END"), "T14: Word shows the field's result, and an empty one stays empty, default text or not");
    // Five spaces of Arial 10 pt (0.278 em each): 13.9 pt (Word: 122.07 - 108.15).
    assert!((b.1 - a.1 - 13.9).abs() < 0.3, "T14 Case B: the five NBSPs keep their width, diff={:.2}", b.1 - a.1);
    assert!(p0.find_word("DefVal").is_none(), "T14 Case C: the default text is not printed");
    assert!(p0.find_word("D:TypedText:END").is_some(), "T14 Case D: typed result rendered");
}

// ============================================================================
// H6-5: Floating table X position without -0.9pt / border half-width bleed (T15)
// ============================================================================

#[test]
fn t15_floating_table_x_position_matches_word_and_vert_anchor_default_preserved() {
    // h6_p11a: pgMar top=36pt (720 dxa), table 1 horzAnchor="page" tblpX="850" (42.5pt), omitted vertAnchor (Margin) tblpY="624" (31.2pt -> y=67.2pt).
    let sect = r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let make_tbl = |tblp: &str, text: &str| {
        format!(
            concat!(
                r#"<w:tbl><w:tblPr>{tblp}<w:tblW w:w="3600" w:type="dxa"/><w:tblBorders>"#,
                r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="3600"/></w:tblGrid>"#,
                r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="3600" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
            ),
            tblp = tblp,
            text = text
        )
    };
    let body_a = format!(
        "{}{}",
        make_tbl(r#"<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:horzAnchor="page" w:tblpX="850" w:tblpY="624"/>"#, "FloatPageTbl"),
        make_tbl(r#"<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" w:horzAnchor="page" w:tblpX="850" w:tblpY="4000"/>"#, "FloatPageTbl2"),
    );
    let docx_a = build_docx_with(&body_a, sect, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages_a = export_pdf_pages(&docx_a, "h6_p11a_tblppr_omitted_vert_and_dx");
    let pa = &pages_a[0];
    let left_v = pa.vlines.iter().map(|(r, _)| (r.x0 + r.x1) / 2.0).fold(f32::INFINITY, f32::min);
    // Compatibility mode 15: the border's outer edge is at the offset, the middle of its 0.5 pt pen a quarter point further.
    assert!((left_v - 42.75).abs() <= 0.1, "T15 h6_p11a: left border X expected 42.75±0.1pt, got {left_v:.2}");
    let top_h = pa.hlines.iter().map(|(r, _)| (r.y0 + r.y1) / 2.0).fold(f32::INFINITY, f32::min);
    assert!((top_h - 67.2).abs() <= 0.5, "T15 h6_p11a: omitted vertAnchor=Margin expected y≈67.2pt, got {top_h:.2}");

    // h6_p11b: horzAnchor="margin" vertAnchor="text" tblpY="-63" -> left border X expected 72.0±0.25pt.
    let body_b = format!(
        concat!(
            r#"<w:p><w:r><w:t>BeforeNegTblpY_Line1</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>BeforeNegTblpY_Line2</w:t></w:r></w:p>{tbl}"#,
        ),
        tbl = make_tbl(r#"<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="text" w:horzAnchor="margin" w:tblpX="0" w:tblpY="-63"/>"#, "MarginTbl")
    );
    let docx_b = build_docx_with(&body_b, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let pages_b = export_pdf_pages(&docx_b, "h6_p11b_tblppr_neg_tblpy");
    let pb = &pages_b[0];
    let left_vb = pb.vlines.iter().map(|(r, _)| (r.x0 + r.x1) / 2.0).fold(f32::INFINITY, f32::min);
    assert!((left_vb - 72.25).abs() <= 0.1, "T15 h6_p11b: horzAnchor=margin left border expected 72.25±0.1pt, got {left_vb:.2}");
}

/// A floating table of two 75 pt columns at `pos` (attributes of `w:tblpPr`), `y` twips down the page, with borders of `sz` eighths and cell margins of `margin` twips left and right.
fn floating_table(text: &str, pos: &str, y: u32, sz: u32, margin: u32) -> String {
    let borders: String =
        ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|e| format!(r#"<w:{e} w:val="{}" w:sz="{sz}" w:space="0" w:color="000000"/>"#, if sz > 0 { "single" } else { "nil" })).collect();
    format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="page" {pos} w:tblpY="{y}"/><w:tblW w:w="3000" w:type="dxa"/><w:tblBorders>{borders}</w:tblBorders>"#,
            r#"<w:tblCellMar><w:left w:w="{margin}" w:type="dxa"/><w:right w:w="{margin}" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>"#
        ),
        pos = pos,
        y = y,
        borders = borders,
        margin = margin,
        text = text
    )
}

#[test]
fn t15b_floating_table_is_set_by_its_border_from_mode_15_and_by_its_text_before() {
    // Windows Word's PDFs of 2026-12-15: where the text of the first cell begins, for an offset of 42.5 pt from the page, 72 + 42.5 from the margins and from the text.
    // (border in eighths, cell margin in twips, the text's x from the offset in mode 15, in the modes before it).
    let cases = [(0u32, 108u32, 5.4f32, 0.0f32), (4, 108, 5.6, 0.0), (12, 108, 6.1, 0.0), (24, 108, 6.85, 0.0), (4, 0, 0.5, 0.0), (4, 300, 15.2, 0.0)];
    for (mode, by_border) in [(Some(15), true), (Some(14), false), (None, false)] {
        for (anchor, origin) in [("page", 42.5f32), ("margin", 114.5), ("text", 114.5)] {
            let pos = format!(r#"w:horzAnchor="{anchor}" w:tblpX="850""#);
            let body: String = cases.iter().enumerate().map(|(k, &(sz, m, ..))| floating_table(&format!("Fx{k}"), &pos, 1500 + k as u32 * 1000, sz, m)).collect();
            let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(mode, "")), Some(&font_styles("Calibri", 22, "")), &[]);
            let page = &export_pdf_pages(&docx, &format!("t15b_{anchor}_{mode:?}"))[0];
            for (k, &(sz, m, new, old)) in cases.iter().enumerate() {
                let x = page.find_word(&format!("Fx{k}")).expect("the table's text").0;
                let want = origin + if by_border { new } else { old };
                assert!((x - want).abs() <= 0.35, "T15b mode {mode:?} {anchor} border {sz} margin {m}: text at {want:.2}, got {x:.2}");
            }
        }
        // Aligned: the same edges at the margin's, and mirrored at the right one (a table of 150 pt with 1.5 pt borders, no cell margins).
        let body: String = ["left", "center", "right"].iter().enumerate().map(|(k, a)| floating_table(&format!("Al{k}"), &format!(r#"w:horzAnchor="margin" w:tblpXSpec="{a}""#), 1500 + k as u32 * 1000, 12, 0)).collect();
        let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(mode, "")), Some(&font_styles("Calibri", 22, "")), &[]);
        let page = &export_pdf_pages(&docx, &format!("t15b_align_{mode:?}"))[0];
        for (k, want) in if by_border { [73.58f32, 231.77, 390.07] } else { [72.02, 231.77, 391.63] }.into_iter().enumerate() {
            let x = page.find_word(&format!("Al{k}")).expect("the table's text").0;
            assert!((x - want).abs() <= 0.35, "T15b mode {mode:?} alignment {k}: text at {want:.2}, got {x:.2}");
        }
    }
}

#[test]
fn t15c_floating_table_set_by_the_margin_stays_where_the_header_pushes_the_body_down() {
    // Windows Word's PDFs of 2026-12-15 (modes 12, 14 and 15 alike): a header of six lines of Calibri 11 puts the body's first baseline at 126.98, and what is set by the
    // margin stays by the margin of 72 pt: 46.4 pt below it (vertAnchor omitted is the margin, and said), at its top, its middle and its bottom, a frame as a table.
    let header: String = (0..6).map(|i| format!("<w:p><w:r><w:t>H{i}</w:t></w:r></w:p>")).collect();
    let header = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}">{header}</w:hdr>"#);
    let sect = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let table = |text: &str, pos: &str| {
        format!(
            r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="180" w:rightFromText="180" w:horzAnchor="page" {pos}/><w:tblW w:w="1500" w:type="dxa"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="1500"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#
        )
    };
    let places = [
        ("Omitted", r#"w:tblpX="850" w:tblpY="928""#, 129.26f32),
        ("Said", r#"w:vertAnchor="margin" w:tblpX="3500" w:tblpY="928""#, 129.26),
        ("Top", r#"w:vertAnchor="margin" w:tblpX="6000" w:tblpYSpec="top""#, 82.94),
        ("Middle", r#"w:vertAnchor="margin" w:tblpX="3500" w:tblpYSpec="center""#, 399.77),
        ("Bottom", r#"w:vertAnchor="margin" w:tblpX="850" w:tblpYSpec="bottom""#, 716.62),
    ];
    for mode in [12, 14, 15] {
        let frame = r#"<w:p><w:pPr><w:framePr w:w="1500" w:hSpace="180" w:wrap="around" w:vAnchor="margin" w:hAnchor="page" w:x="9000" w:y="928"/></w:pPr><w:r><w:t>Frame</w:t></w:r></w:p>"#;
        let body: String = format!("<w:p><w:r><w:t>First</w:t></w:r></w:p>{}{frame}<w:p/>", places.iter().map(|(text, pos, _)| table(text, pos)).collect::<String>());
        let part = ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: header.clone().into_bytes() };
        let docx = build_docx_with(&body, sect, Some(&settings_compat(Some(mode), "")), Some(&font_styles("Calibri", 22, "")), &[part]);
        let page = &export_pdf_pages(&docx, &format!("t15c_header_pushes_{mode}"))[0];
        for (text, want) in places.iter().map(|&(text, _, y)| (text, y)).chain([("Frame", 128.78), ("First", 126.98)]) {
            let y = page.word_near(text, want).expect(text);
            assert!((y - want).abs() <= 0.35, "T15c mode {mode} {text}: baseline at {want:.2}, got {y:.2}");
        }
        // The same tables in the header itself (`m_inhdr_c12`, `m_inhdr_c15`).
        let in_header = header.replace("</w:hdr>", &format!("{}</w:hdr>", places.iter().map(|(text, pos, _)| table(text, pos)).collect::<String>()));
        let part = ExtraPart { path: "word/header1.xml", rel_placeholder: "__HDR1__", rel_type: REL_HEADER, content_type: CT_HEADER, bytes: in_header.into_bytes() };
        let docx = build_docx_with("<w:p><w:r><w:t>First</w:t></w:r></w:p>", sect, Some(&settings_compat(Some(mode), "")), Some(&font_styles("Calibri", 22, "")), &[part]);
        let page = &export_pdf_pages(&docx, &format!("t15c_in_header_{mode}"))[0];
        for &(text, _, want) in &places {
            let y = page.word_near(text, want).expect(text);
            assert!((y - want).abs() <= 0.35, "T15c in the header, mode {mode} {text}: baseline at {want:.2}, got {y:.2}");
        }
    }
}

// ============================================================================
// H6-6: Compound border height `pt(b.total())` & gridSpan collapse (T16-T19)
// ============================================================================

fn border_table_xml(b_val: &str, b_sz: u32, prefix: &str) -> String {
    format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblBorders>"#,
            r#"<w:top w:val="{b_val}" w:sz="{b_sz}" w:space="0" w:color="000000"/>"#,
            r#"<w:bottom w:val="{b_val}" w:sz="{b_sz}" w:space="0" w:color="000000"/>"#,
            r#"<w:left w:val="{b_val}" w:sz="{b_sz}" w:space="0" w:color="000000"/>"#,
            r#"<w:right w:val="{b_val}" w:sz="{b_sz}" w:space="0" w:color="000000"/>"#,
            r#"<w:insideH w:val="{b_val}" w:sz="{b_sz}" w:space="0" w:color="000000"/>"#,
            r#"</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{prefix}Row0</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{prefix}Row1</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{prefix}Row2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
        ),
        b_val = b_val,
        b_sz = b_sz,
        prefix = prefix
    )
}

#[test]
fn t16_compound_border_row_height_uses_total_width() {
    let body = format!(
        "{}<w:p/>{}<w:p/>{}<w:p/>{}",
        border_table_xml("single", 4, "S4"),
        border_table_xml("double", 4, "D4"),
        border_table_xml("double", 2, "D2"),
        border_table_xml("triple", 4, "T4"),
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages = export_pdf_pages(&docx, "h6_p16_double_border_height");
    let p0 = &pages[0];
    let row_pitch = |pref: &str| {
        let y0 = p0.find_word(&format!("{pref}Row0")).unwrap().2;
        let y1 = p0.find_word(&format!("{pref}Row1")).unwrap().2;
        y1 - y0
    };
    let s4 = row_pitch("S4");
    let d4 = row_pitch("D4");
    let d2 = row_pitch("D2");
    let t4 = row_pitch("T4");
    assert!((s4 - 12.0).abs() < 0.3, "T16 single sz=4 expected 12.0±0.3pt, got {s4:.2}");
    assert!((d4 - 13.0).abs() < 0.3, "T16 double sz=4 expected 13.0±0.3pt, got {d4:.2}");
    assert!((d2 - 12.25).abs() < 0.3, "T16 double sz=2 expected 12.25±0.3pt, got {d2:.2}");
    assert!((t4 - 14.0).abs() < 0.4, "T16 triple sz=4 expected 14.0±0.4pt, got {t4:.2}");
}

#[test]
fn t17_single_dashed_exact_and_cellspacing_non_regression() {
    let body = format!(
        concat!(
            "{dashed}<w:p/>",
            // exact row height 20pt (400 dxa) + single sz=4 -> unchanged 20.0pt pitch
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblBorders><w:top w:val="double" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="double" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="double" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="400" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Exact0</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:trPr><w:trHeight w:val="400" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Exact1</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#,
            // tblCellSpacing=40 (2pt) + single sz=4
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblCellSpacing w:w="40" w:type="dxa"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Spaced0</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Spaced1</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
        ),
        dashed = border_table_xml("dashed", 4, "Dash")
    );
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages = export_pdf_pages(&docx, "t17_border_non_regression");
    let p0 = &pages[0];
    let dash_pitch = p0.find_word("DashRow1").unwrap().2 - p0.find_word("DashRow0").unwrap().2;
    assert!((dash_pitch - 12.0).abs() < 0.3, "T17 dashed sz=4 pitch expected ~12.0pt, got {dash_pitch:.2}");
    let exact_pitch = p0.find_word("Exact1").unwrap().2 - p0.find_word("Exact0").unwrap().2;
    assert!((exact_pitch - 20.0).abs() < 0.3, "T17 exact 20pt pitch expected ~20.0pt, got {exact_pitch:.2}");
    assert!(p0.find_word("Spaced0").is_some() && p0.find_word("Spaced1").is_some());
}

#[test]
fn t18_gridspan_alternating_rows_and_mixed_weight_no_duplicate_borders() {
    // (a) h6_p12: [1,1,1,1] / [3,1] / [1,1,1,1] alternating gridSpan with double sz=4 borders.
    let tc_dbl = |w: u32, span: u32, text: &str| {
        let sp = if span > 1 { format!(r#"<w:gridSpan w:val="{span}"/>"#) } else { String::new() };
        format!(
            concat!(
                r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>{sp}<w:tcBorders>"#,
                r#"<w:top w:val="double" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:bottom w:val="double" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:left w:val="double" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"<w:right w:val="double" w:sz="4" w:space="0" w:color="000000"/>"#,
                r#"</w:tcBorders></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#
            ),
            w = w,
            sp = sp,
            text = text
        )
    };
    let body12 = format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="8000" w:type="dxa"/></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr>{r0}</w:tr><w:tr>{r1}</w:tr><w:tr>{r2}</w:tr></w:tbl>"#
        ),
        r0 = format!("{}{}{}{}", tc_dbl(2000, 1, "R0C0"), tc_dbl(2000, 1, "R0C1"), tc_dbl(2000, 1, "R0C2"), tc_dbl(2000, 1, "R0C3")),
        r1 = format!("{}{}", tc_dbl(6000, 3, "R1Span3"), tc_dbl(2000, 1, "R1C3")),
        r2 = format!("{}{}{}{}", tc_dbl(2000, 1, "R2C0"), tc_dbl(2000, 1, "R2C1"), tc_dbl(2000, 1, "R2C2"), tc_dbl(2000, 1, "R2C3")),
    );
    let docx12 = build_docx_with(&body12, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages12 = export_pdf_pages(&docx12, "h6_p12_gridspan_double_borders");
    let p12 = &pages12[0];
    // At the horizontal boundary between Row 1 and Row 2, probing x at center of col 1 (72 + 150 = 222pt) and col 2 (72 + 250 = 322pt):
    // A double border has EXACTLY 2 horizontal strokes at each joint (NOT 4 duplicated strokes!).
    let y_r1 = p12.find_word("R1Span3").unwrap().2;
    let y_r2 = p12.find_word("R2C1").unwrap().2;
    for (col_name, x_mid) in [("col1", 222.0f32), ("col2", 322.0f32)] {
        let joint_lines: Vec<_> = p12
            .hlines
            .iter()
            .filter(|(r, _)| r.x0 <= x_mid && r.x1 >= x_mid && r.y0 > y_r1 && r.y1 < y_r2 + 2.0)
            .collect();
        assert_eq!(
            joint_lines.len(),
            2,
            "T18 h6_p12 {col_name}: expected exactly 2 lines (1 double border, 0 duplicates) between Row 1 and Row 2, got {}",
            joint_lines.len()
        );
    }

    // (b) Mixed weight: Row 0 span=3 red double sz=2 above Row 1 [col0, col1, col2] blue double sz=6 -> only blue draws (0 red at joint).
    let body_mix = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="3"/><w:tcBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="double" w:sz="2" w:space="0" w:color="FF0000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>RedSpan3</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="double" w:sz="6" w:space="0" w:color="0000FF"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Blue0</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="double" w:sz="6" w:space="0" w:color="0000FF"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Blue1</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="double" w:sz="6" w:space="0" w:color="0000FF"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Blue2</w:t></w:r></w:p></w:tc>"#,
        r#"</w:tr></w:tbl>"#
    );
    let docx_mix = build_docx_with(body_mix, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages_mix = export_pdf_pages(&docx_mix, "t18_gridspan_mixed_weight");
    let pm = &pages_mix[0];
    let red_hlines = pm.hlines.iter().filter(|(_, c)| c.is_some_and(|[r, g, b, _]| r > 200 && g < 50 && b < 50)).count();
    let blue_hlines = pm.hlines.iter().filter(|(_, c)| c.is_some_and(|[r, g, b, _]| b > 200 && r < 50 && g < 50)).count();
    assert_eq!(red_hlines, 0, "T18 mixed weight: weaker red span=3 bottom border must be suppressed across all 3 cols");
    assert_eq!(blue_hlines, 6, "T18 mixed weight: stronger blue double borders must draw 2 strokes per col (6 total), got {blue_hlines}");
}

/// A `w:gridSpan` past the grid (any number in a file) is the rest of the row: the borders are found by the grid's columns, not by the number (it was four thousand million turns a cell).
#[test]
fn t18b_gridspan_past_the_grid_ends_at_its_last_column() {
    let border = r#"<w:top w:val="single" w:sz="4" w:color="000000"/><w:left w:val="single" w:sz="4" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:color="000000"/><w:right w:val="single" w:sz="4" w:color="000000"/>"#;
    let cell = |pr: &str, text: &str| format!(r#"<w:tc><w:tcPr>{pr}<w:tcBorders>{border}</w:tcBorders></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#);
    let narrow = format!("<w:tr>{}{}</w:tr>", cell("", "A"), cell("", "B"));
    let wide = format!("<w:tr>{}</w:tr>", cell(r#"<w:gridSpan w:val="4294967295"/>"#, "Wide"));
    let body = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{narrow}{wide}{narrow}</w:tbl><w:p/>"#);
    let docx = build_docx_with(&body, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let page = &export_pdf_pages(&docx, "h6_t18b_gridspan_past_the_grid")[0];
    let wide = page.find_word("Wide").expect("the wide cell");
    // Its bottom border, the joint with the row below, runs under both columns.
    let reach = page.hlines.iter().filter(|(r, _)| r.y0 > wide.2 && r.y0 < wide.2 + 14.0).fold((f32::MAX, f32::MIN), |(a, b), (r, _)| (a.min(r.x0), b.max(r.x1)));
    assert!(reach.1 - reach.0 > 199.0, "{reach:?}");
}

#[test]
fn t19_partial_win_gridspan_and_h4_3_continuation_top_border() {
    // Row 0 span=3 bottom = red single sz=12; Row 1 col 0 = green single sz=4 (loses), col 1 = blue double sz=12 (wins!), col 2 = green single sz=4 (loses).
    // Also place 44 lead paragraphs before a similar 2-row table so Row 1 lands at top of page 2 and H4-3 redraws all 3 cols' top border!
    let mixed_tbl = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="3"/><w:tcBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="12" w:space="0" w:color="FF0000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>SpanTopRow</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="008800"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>SubC0</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="double" w:sz="12" w:space="0" w:color="0000FF"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>SubC1</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="008800"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>SubC2</w:t></w:r></w:p></w:tc>"#,
        r#"</w:tr></w:tbl>"#
    );
    let docx1 = build_docx_with(mixed_tbl, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let p1 = &export_pdf_pages(&docx1, "t19_partial_win_same_page")[0];
    // At col 0 (x=122) and col 2 (x=322): red single wins; at col 1 (x=222): blue double wins (NO red across col 1!).
    let red_at = |x: f32| {
        p1.hlines
            .iter()
            .filter(|(r, c)| r.x0 <= x && r.x1 >= x && c.is_some_and(|[rd, g, b, _]| rd > 200 && g < 50 && b < 50))
            .count()
    };
    let blue_at = |x: f32| {
        p1.hlines
            .iter()
            .filter(|(r, c)| r.x0 <= x && r.x1 >= x && c.is_some_and(|[rd, g, b, _]| b > 200 && rd < 50 && g < 50))
            .count()
    };
    assert_eq!(red_at(122.0), 1, "T19 col 0: red single wins");
    assert_eq!(red_at(222.0), 0, "T19 col 1: red must be suppressed where blue double wins");
    assert_eq!(blue_at(222.0), 2, "T19 col 1: blue double wins (2 strokes)");
    assert_eq!(red_at(322.0), 1, "T19 col 2: red single wins");

    // Page-break H4-3 check: push Row 1 onto page 2 -> ALL 3 columns must have top border at top of page 2!
    let mut lead = String::new();
    for i in 1..=54 {
        lead.push_str(&format!(r#"<w:p><w:r><w:t>Pad{i:02}</w:t></w:r></w:p>"#));
    }
    let body2 = format!("{lead}{mixed_tbl}");
    let docx2 = build_docx_with(&body2, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let pages2 = export_pdf_pages(&docx2, "t19_partial_win_pagebreak");
    assert_eq!(pages2.len(), 2, "T19 pagebreak: expected 2 pages");
    let pg2 = &pages2[1];
    assert!(pg2.find_word("SubC0").is_some(), "T19 pagebreak: Row 1 must land on page 2");
    for (name, x_mid) in [("col0", 122.0f32), ("col1", 222.0f32), ("col2", 322.0f32)] {
        let top_cnt = pg2.hlines.iter().filter(|(r, _)| r.x0 <= x_mid && r.x1 >= x_mid && r.y0 < 78.0).count();
        assert!(top_cnt >= 1, "T19 pagebreak {name}: H4-3 continuation top border missing on p2");
    }
}

// ============================================================================
// Cluster C & false-hypothesis non-regression (T20)
// ============================================================================

#[test]
fn t20_cluster_c_and_false_hypothesis_probes_non_regression() {
    // (1) h6_p05: header with 3 deleted paragraphs -> they keep their lines, which push the body down (Word: baseline 86.78pt).
    let hdr_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="{W_NS}"><w:p><w:del w:id="1" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>DelHdr1</w:delText></w:r></w:del></w:p><w:p><w:del w:id="2" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>DelHdr2</w:delText></w:r></w:del></w:p><w:p><w:del w:id="3" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>DelHdr3</w:delText></w:r></w:del></w:p></w:hdr>"#
    );
    let sect_hdr = r#"<w:sectPr><w:headerReference w:type="default" r:id="__HDR1__"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>"#;
    let docx_p05 = build_docx_with(
        r#"<w:p><w:r><w:t>BodyAfterDelHdr</w:t></w:r></w:p>"#,
        sect_hdr,
        Some(&settings_compat(Some(15), "")),
        Some(&font_styles("Calibri", 22, "")),
        &[ExtraPart {
            path: "word/header1.xml",
            rel_placeholder: "__HDR1__",
            rel_type: REL_HEADER,
            content_type: CT_HEADER,
            bytes: hdr_xml.into_bytes(),
        }],
    );
    let p05 = &export_pdf_pages(&docx_p05, "h6_p05_header_del_paras")[0];
    let y05 = p05.find_word("BodyAfterDelHdr").expect("BodyAfterDelHdr").3;
    assert!((y05 - 86.78).abs() < 0.5, "T20 h6_p05: expected body y≈86.78pt, got {y05:.2}");

    // (2) h6_p08: fldSimple NUMWORDS / NUMCHARS cached values preserved, NUMPAGES updated.
    let body_p08 = r#"<w:p><w:r><w:t xml:space="preserve">Words=</w:t></w:r><w:fldSimple w:instr=" NUMWORDS "><w:r><w:t>999</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> Chars=</w:t></w:r><w:fldSimple w:instr=" NUMCHARS "><w:r><w:t>888</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> Pages=</w:t></w:r><w:fldSimple w:instr=" NUMPAGES "><w:r><w:t>77</w:t></w:r></w:fldSimple></w:p>"#;
    let docx_p08 = build_docx_with(body_p08, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Calibri", 22, "")), &[]);
    let p08 = &export_pdf_pages(&docx_p08, "h6_p08_fldsimple_numwords")[0];
    assert!(p08.find_word("Words=999").is_some(), "T20 h6_p08: cached NUMWORDS preserved");
    assert!(p08.find_word("Chars=888").is_some(), "T20 h6_p08: cached NUMCHARS preserved");
    assert!(p08.find_word("Pages=1").is_some(), "T20 h6_p08: NUMPAGES evaluated to 1");

    // (3) h6_p09 & h6_p10: table comment + resolved comment thread keep Windows Word 365 scaled layout + balloons.
    let comments_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W_NS}" xmlns:w14="{W14_NS}"><w:comment w:id="0" w:author="Reviewer" w:date="2026-01-01T00:00:00Z"><w:p w14:paraId="11111111"><w:r><w:t>ResolvedNote</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let ext_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:commentsEx xmlns:w15="{W15_NS}"><w15:commentEx w15:paraId="11111111" w15:done="1"/></w15:commentsEx>"#
    );
    let body_p10 = r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>AnnotatedBody</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#;
    let docx_p10 = build_docx_with(
        body_p10,
        LETTER_SECT,
        Some(&settings_compat(Some(15), "")),
        Some(&font_styles("Calibri", 22, "")),
        &[
            ExtraPart { path: "word/comments.xml", rel_placeholder: "", rel_type: REL_COMMENTS, content_type: CT_COMMENTS, bytes: comments_xml.into_bytes() },
            ExtraPart { path: "word/commentsExtended.xml", rel_placeholder: "", rel_type: REL_COMMENTS_EXT, content_type: CT_COMMENTS_EXT, bytes: ext_xml.into_bytes() },
        ],
    );
    let p10 = &export_pdf_pages(&docx_p10, "h6_p10_comment_all_resolved")[0];
    let body_w = p10.find_word("AnnotatedBody").expect("AnnotatedBody");
    assert!(body_w.0 < 60.0, "T20 h6_p10: comment pane scaling kept (body x0={:.2} < 60pt)", body_w.0);
    assert!(p10.find_word("ResolvedNote").is_some(), "T20 h6_p10: resolved comment balloon still rendered");

    // (4) h6_p13: Symbol 11pt bullet + Arial 11pt + line=259 pitch non-regression.
    let num_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W_NS}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/><w:sz w:val="22"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let body_p13 = concat!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:after="440" w:line="259" w:lineRule="auto"/></w:pPr><w:r><w:t>BulletItemOne</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:after="440" w:line="259" w:lineRule="auto"/></w:pPr><w:r><w:t>BulletItemTwo</w:t></w:r></w:p>"#,
    );
    let docx_p13 = build_docx_with(
        body_p13,
        LETTER_SECT,
        Some(&settings_compat(Some(15), "")),
        Some(&font_styles("Arial", 22, "")),
        &[ExtraPart { path: "word/numbering.xml", rel_placeholder: "", rel_type: REL_NUMBERING, content_type: CT_NUMBERING, bytes: num_xml.into_bytes() }],
    );
    let p13 = &export_pdf_pages(&docx_p13, "h6_p13_symbol_bullet_line259")[0];
    let pitch13 = p13.find_word("BulletItemTwo").unwrap().2 - p13.find_word("BulletItemOne").unwrap().2;
    assert!((pitch13 - 36.04).abs() < 0.6, "T20 h6_p13: Symbol bullet line=259 pitch expected ~36.04pt, got {pitch13:.2}");

    // (5) h6_p14: all-deleted table rows rendered under All Markup.
    let mut rows14 = String::new();
    for i in 1..=6 {
        rows14.push_str(&format!(
            r#"<w:tr><w:trPr><w:del w:id="{i}" w:author="A" w:date="2026-01-01T00:00:00Z"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:del w:id="{id2}" w:author="A" w:date="2026-01-01T00:00:00Z"><w:r><w:delText>DeletedRow{i:02}</w:delText></w:r></w:del></w:p></w:tc></w:tr>"#,
            i = i,
            id2 = i + 100
        ));
    }
    let body_p14 = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>{rows14}</w:tbl>"#);
    let docx_p14 = build_docx_with(&body_p14, LETTER_SECT, Some(&settings_compat(Some(15), "")), Some(&font_styles("Arial", 20, "")), &[]);
    let p14 = &export_pdf_pages(&docx_p14, "h6_p14_deleted_table_rows")[0];
    assert!(p14.find_word("DeletedRow01").is_some() && p14.find_word("DeletedRow06").is_some(), "T20 h6_p14: deleted table rows rendered");
}
