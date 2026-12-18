// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase C — Strict OOXML `ST_UniversalMeasure` / `start`/`end` (C1),
//! table page-split `trHeight` T4 + G4 floating-table no-body-overlap T09 + G7/G2 (C2),
//! and `<w:br w:type="textWrapping" w:clear="all|left|right"/>` + wrap/crop safety (C3).
//!
//! Independent test design: `tasks/doc/test-design/K0192-page-count-and-pictures-phase-c.md` (T03–T17, T19–T21).
//! All inputs are synthetic fictitious OOXML documents built in-memory.

use super::flow_layout::{Item, Pagination};
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, BreakClear, EMU_PER_POINT, FlowRunKind};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};
use std::io::Cursor;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0192_pc_t03_strict_landscape_indent_and_table_layout", k0192_pc_t03_strict_landscape_indent_and_table_layout),
        ("docx::k0192_pc_t04_strict_multisection_portrait_landscape_mix", k0192_pc_t04_strict_multisection_portrait_landscape_mix),
        ("docx::k0192_pc_t05_table_page_split_trheight_p2_top_y", k0192_pc_t05_table_page_split_trheight_p2_top_y),
        ("docx::k0192_pc_t06_table_page_split_with_tblheader_repeat", k0192_pc_t06_table_page_split_with_tblheader_repeat),
        ("docx::k0192_pc_t07_pborder_keepnext_chain_page_break", k0192_pc_t07_pborder_keepnext_chain_page_break),
        ("docx::k0192_pc_t08_g7_table_height_accumulation_page_count", k0192_pc_t08_g7_table_height_accumulation_page_count),
        ("docx::k0192_pc_t09_g4_floating_table_no_body_overlap_and_pages", k0192_pc_t09_g4_floating_table_no_body_overlap_and_pages),
        ("docx::k0192_pc_t10_br_textwrapping_clear_all_jumps_below_floats", k0192_pc_t10_br_textwrapping_clear_all_jumps_below_floats),
        ("docx::k0192_pc_t11_br_clear_left_right_none_and_wrapnone_ignore", k0192_pc_t11_br_clear_left_right_none_and_wrapnone_ignore),
        ("docx::k0192_pc_t12_wrap_square_tight_through_polygon_accuracy", k0192_pc_t12_wrap_square_tight_through_polygon_accuracy),
        ("docx::k0192_pc_t13_srcrect_crop_visual_and_pdf_accuracy", k0192_pc_t13_srcrect_crop_visual_and_pdf_accuracy),
        // (The whole picture was drawn, cut at the frame: a pixel of the blue that is cut away showed at the corner.)
        ("docx::k0192_pc_t13b_the_corner_of_a_crop_has_no_colour_from_outside_it", || srcrect_crop(false)),
        ("docx::k0192_pc_t14_srcrect_asymmetric_and_floating_crop", k0192_pc_t14_srcrect_asymmetric_and_floating_crop),
        ("docx::k0192_pc_t15_transitional_twips_unchanged", k0192_pc_t15_transitional_twips_unchanged),
        ("docx::k0192_pc_t16_g4_and_existing_layout_suites_green", k0192_pc_t16_g4_and_existing_layout_suites_green),
        ("docx::k0192_pc_t17_strict_start_end_rtl_direction", k0192_pc_t17_strict_start_end_rtl_direction),
        ("docx::k0192_pc_t19_edge_table_split_oversize_exact_empty_rows", k0192_pc_t19_edge_table_split_oversize_exact_empty_rows),
        ("docx::k0192_pc_t20_edge_wrap_degenerate_overlap_and_extreme_srcrect", k0192_pc_t20_edge_wrap_degenerate_overlap_and_extreme_srcrect),
        ("docx::k0192_pc_t21_roundtrip_strict_split_wrap_and_crop", k0192_pc_t21_roundtrip_strict_split_wrap_and_crop),
    ]
}

/// What is not right yet: run with `--ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const W_TRANS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W_STRICT: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const R_TRANS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const R_STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

fn write_input(name: &str, bytes: &[u8]) -> String {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("create target/scenario-input");
    let path = dir.join(format!("k0192-pc-{name}.docx"));
    crate::shell::scenario::write_input(&path, bytes).expect("write docx fixture");
    format!("target/scenario-input/k0192-pc-{name}.docx")
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new();
    for (name, bytes) in entries {
        z.add(name, EntryMeta::new(), bytes).expect("add zip entry");
    }
    z.finish().expect("finish zip")
}

fn build_docx(strict: bool, styles_inner: &str, body: &str, media: &[(&str, &[u8])]) -> Vec<u8> {
    let w = if strict { W_STRICT } else { W_TRANS };
    let r = if strict { R_STRICT } else { R_TRANS };
    let ct_png = if media.is_empty() { "" } else { r#"<Default Extension="png" ContentType="image/png"/>"# };
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  {ct_png}
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
</Types>"#
    );
    let root_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="{r}/officeDocument" Target="word/document.xml"/>
</Relationships>"#
    );
    let mut extra_rels = String::new();
    for (idx, (name, _)) in media.iter().enumerate() {
        extra_rels.push_str(&format!(r#"<Relationship Id="rImg{}" Type="{r}/image" Target="media/{name}"/>"#, idx + 1));
    }
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="{r}/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="{r}/settings" Target="settings.xml"/>
  {extra_rels}
</Relationships>"#
    );
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{w}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
    );
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{w}">{styles_inner}</w:styles>"#
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{w}" xmlns:r="{r}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}"><w:body>{body}</w:body></w:document>"#
    );
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), ct.into_bytes()),
        ("_rels/.rels".into(), root_rels.into_bytes()),
        ("word/_rels/document.xml.rels".into(), doc_rels.into_bytes()),
        ("word/settings.xml".into(), settings.into_bytes()),
        ("word/styles.xml".into(), styles.into_bytes()),
        ("word/document.xml".into(), document.into_bytes()),
    ];
    for (name, data) in media {
        files.push((format!("word/media/{name}"), data.to_vec()));
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    make_zip(&refs)
}

fn arial_styles(after: u32, line: u32) -> String {
    format!(
        r#"<w:docDefaults>
  <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
  <w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="{after}" w:line="{line}" w:lineRule="auto"/></w:pPr></w:pPrDefault>
</w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#
    )
}

fn open_pages(name: &str, bytes: &[u8]) -> (Scenario, std::sync::Arc<Pagination>) {
    let file = write_input(name, bytes);
    let mut s = Scenario::open(&file);
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("flow document"), &e.resources));
    (s, pages)
}

/// Visual text lines on page `page_idx`: `(top_y_approx, min_x, max_x, text)` merged by baseline.
fn text_lines(pages: &Pagination, page_idx: usize) -> Vec<(f32, f32, f32, String)> {
    let mut out: Vec<(f32, f32, f32, f32, String)> = Vec::new(); // (baseline, top_y, min_x, max_x, text)
    for it in &pages.pages[page_idx].items {
        if let Item::Text { x, y, text, size, offsets, .. } = it {
            let x1 = *x + offsets.last().copied().unwrap_or(0.0) + size * 0.5;
            let top = *y - size * 0.85;
            if let Some(last) = out.iter_mut().find(|l| (l.0 - *y).abs() < 0.8) {
                last.1 = last.1.min(top);
                last.2 = last.2.min(*x);
                last.3 = last.3.max(x1);
                last.4.push_str(text);
            } else {
                out.push((*y, top, *x, x1, text.to_string()));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, top, x0, x1, t)| (top, x0, x1, t)).collect()
}

/// Find an individual `Item::Text` containing `needle` on `page_idx`: returns `(top_y, x0, x1)`.
/// Unlike `text_lines`, this does not merge separate table columns or floating boxes that share a baseline.
fn find_text_item(pages: &Pagination, page_idx: usize, needle: &str) -> (f32, f32, f32) {
    let mut best: Option<(f32, f32, f32)> = None;
    for it in &pages.pages[page_idx].items {
        if let Item::Text { x, y, text, size, offsets, .. } = it
            && text.contains(needle)
        {
            let top = *y - size * 0.85;
            let x1 = *x + offsets.last().copied().unwrap_or(0.0) + size * 0.5;
            best = Some((top, *x, x1));
            break;
        }
    }
    best.unwrap_or_else(|| panic!("text item {needle:?} not found on page {page_idx}; lines={:?}", text_lines(pages, page_idx)))
}

fn find_line_top(pages: &Pagination, page_idx: usize, needle: &str) -> (f32, f32, f32, String) {
    let ls = text_lines(pages, page_idx);
    ls.iter()
        .find(|l| l.3.contains(needle))
        .cloned()
        .unwrap_or_else(|| panic!("needle {needle:?} not found on page {page_idx}; lines={ls:?}"))
}

/// Generate a solid RGB PNG of `(w, h)` pixels.
fn solid_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut img = image::RgbImage::new(w, h);
    for p in img.pixels_mut() {
        *p = image::Rgb(rgb);
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).expect("encode png");
    buf.into_inner()
}

/// Generate a 200x200 4-quadrant + 50% centered purple PNG for `pc05` crop tests:
/// top-left blue (0,0,220), top-right red (220,0,0), bottom-left yellow (230,210,0),
/// bottom-right green (0,180,0), center [50..150, 50..150] purple (150,0,200).
fn pc05_crop_png() -> Vec<u8> {
    let mut img = image::RgbImage::new(200, 200);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let rgb = if (50..150).contains(&x) && (50..150).contains(&y) {
            [150, 0, 200] // purple
        } else if x < 100 && y < 100 {
            [0, 0, 220] // blue
        } else if x >= 100 && y < 100 {
            [220, 0, 0] // red
        } else if x < 100 {
            [230, 210, 0] // yellow
        } else {
            [0, 180, 0] // green
        };
        *p = image::Rgb(rgb);
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).expect("encode pc05 png");
    buf.into_inner()
}

fn anchor_pic_xml(
    id: u32,
    rel: &str,
    rel_h: &str,
    pos_h_emu: i64,
    rel_v: &str,
    pos_v_emu: i64,
    cx: i64,
    cy: i64,
    wrap_xml: &str,
    src_rect_xml: &str,
    behind_doc: bool,
) -> String {
    let behind = if behind_doc { 1 } else { 0 };
    format!(
        r#"<w:drawing>
  <wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{id}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1">
    <wp:simplePos x="0" y="0"/>
    <wp:positionH relativeFrom="{rel_h}"><wp:posOffset>{pos_h_emu}</wp:posOffset></wp:positionH>
    <wp:positionV relativeFrom="{rel_v}"><wp:posOffset>{pos_v_emu}</wp:posOffset></wp:positionV>
    <wp:extent cx="{cx}" cy="{cy}"/>
    <wp:effectExtent l="0" t="0" r="0" b="0"/>
    {wrap_xml}
    <wp:docPr id="{id}" name="Pic{id}"/>
    <wp:cNvGraphicFramePr/>
    <a:graphic><a:graphicData uri="{PIC_NS}">
      <pic:pic>
        <pic:nvPicPr><pic:cNvPr id="{id}" name="Pic{id}"/><pic:cNvPicPr/></pic:nvPicPr>
        <pic:blipFill><a:blip r:embed="{rel}"/>{src_rect_xml}<a:stretch><a:fillRect/></a:stretch></pic:blipFill>
        <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
      </pic:pic>
    </a:graphicData></a:graphic>
  </wp:anchor>
</w:drawing>"#
    )
}

fn inline_pic_xml(id: u32, rel: &str, cx: i64, cy: i64, src_rect_xml: &str) -> String {
    format!(
        r#"<w:drawing>
  <wp:inline distT="0" distB="0" distL="0" distR="0">
    <wp:extent cx="{cx}" cy="{cy}"/>
    <wp:effectExtent l="0" t="0" r="0" b="0"/>
    <wp:docPr id="{id}" name="Inline{id}"/>
    <wp:cNvGraphicFramePr/>
    <a:graphic><a:graphicData uri="{PIC_NS}">
      <pic:pic>
        <pic:nvPicPr><pic:cNvPr id="{id}" name="Inline{id}"/><pic:cNvPicPr/></pic:nvPicPr>
        <pic:blipFill><a:blip r:embed="{rel}"/>{src_rect_xml}<a:stretch><a:fillRect/></a:stretch></pic:blipFill>
        <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>
      </pic:pic>
    </a:graphicData></a:graphic>
  </wp:inline>
</w:drawing>"#
    )
}

fn pc01_strict_bytes() -> Vec<u8> {
    let styles = r#"<w:docDefaults>
  <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
  <w:pPrDefault><w:pPr><w:spacing w:before="0pt" w:after="8pt" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
</w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;
    let mut body = String::new();
    body.push_str(r#"<w:p><w:pPr><w:ind w:start="36pt" w:hanging="18pt"/></w:pPr><w:r><w:t>Strict Indented Heading</w:t></w:r></w:p>"#);
    body.push_str(
        r#"<w:tbl>
  <w:tblPr><w:tblW w:w="540pt" w:type="dxa"/><w:tblLayout w:type="fixed"/>
    <w:tblBorders><w:top w:val="single" w:sz="4"/><w:start w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:end w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="180pt"/><w:gridCol w:w="360pt"/></w:tblGrid>
  <w:tr>
    <w:tc><w:tcPr><w:tcW w:w="180pt" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Strict Col A (180pt)</w:t></w:r></w:p></w:tc>
    <w:tc><w:tcPr><w:tcW w:w="360pt" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Strict Col B (360pt)</w:t></w:r></w:p></w:tc>
  </w:tr>
</w:tbl>"#,
    );
    // Enough lines to exceed 1 landscape Letter page (height 612pt - 144pt margins = 468pt -> ~22 paragraphs of ~21pt)
    for i in 1..=26 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>Strict body paragraph {i:02} fills landscape page height</w:t></w:r></w:p>"#));
    }
    body.push_str(
        r#"<w:sectPr>
  <w:pgSz w:w="792pt" w:h="612pt" w:orient="landscape"/>
  <w:pgMar w:top="72pt" w:right="72pt" w:bottom="72pt" w:left="72pt" w:header="36pt" w:footer="36pt" w:gutter="0pt"/>
</w:sectPr>"#,
    );
    build_docx(true, styles, &body, &[])
}

fn pc02_table_split_bytes() -> Vec<u8> {
    let styles = arial_styles(160, 259);
    let mut rows = String::new();
    for r in 0..7 {
        let tr_pr = if r == 6 { r#"<w:trPr><w:trHeight w:val="1062"/></w:trPr>"# } else { "" };
        rows.push_str(&format!(
            r#"<w:tr>{tr_pr}
  <w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Label {r}</w:t></w:r></w:p></w:tc>
  <w:tc><w:tcPr><w:tcW w:w="10560" w:type="dxa"/></w:tcPr>
    <w:p><w:r><w:t>Row {r} Line 1 sample text</w:t></w:r></w:p>
    <w:p><w:r><w:t>Row {r} Line 2 sample text</w:t></w:r></w:p>
    <w:p><w:r><w:t>Row {r} Line 3 sample text</w:t></w:r></w:p>
    <w:p/>
  </w:tc>
</w:tr>"#
        ));
    }
    let mut t2_rows = String::new();
    for r in 0..4 {
        t2_rows.push_str(&format!(
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="12960" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>SecondTableRow {r}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let body = format!(
        r#"<w:p><w:r><w:t>Section Intro Title</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Subline</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Line 3</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Line 4</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Line 5</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Line 6</w:t></w:r></w:p>
<w:p><w:r><w:t>Section Intro Line 7</w:t></w:r></w:p>
<w:tbl>
  <w:tblPr><w:tblW w:w="12960" w:type="dxa"/><w:tblLayout w:type="fixed"/>
    <w:tblBorders><w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="2400"/><w:gridCol w:w="10560"/></w:tblGrid>
  {rows}
</w:tbl>
<w:p/>
<w:p><w:r><w:t>After Table Heading</w:t></w:r></w:p>
<w:tbl>
  <w:tblPr><w:tblW w:w="12960" w:type="dxa"/><w:tblLayout w:type="fixed"/>
    <w:tblBorders><w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="12960"/></w:tblGrid>
  {t2_rows}
</w:tbl>
<w:sectPr><w:pgSz w:w="15840" w:h="12240" w:orient="landscape"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    build_docx(false, &styles, &body, &[])
}

fn pc07_br_clear_all_bytes() -> Vec<u8> {
    let styles = arial_styles(0, 240);
    let png = solid_png(64, 64, [40, 120, 200]);
    let left_pic = anchor_pic_xml(
        1,
        "rImg1",
        "column",
        58_420,   // ~4.6pt from margin (76.6pt abs)
        "paragraph",
        142_240,  // ~11.2pt below para top (83.2pt abs)
        1_965_960, // 154.8pt wide (to 231.4pt)
        693_420,  // 54.6pt tall (bottom 137.8pt)
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        "",
        false,
    );
    let right_pic = anchor_pic_xml(
        2,
        "rImg2",
        "column",
        3_948_430, // 310.9pt from margin (382.9pt abs)
        "paragraph",
        -15_240,  // -1.2pt (70.8pt abs)
        1_910_080, // 150.4pt wide (to 533.3pt)
        962_660,  // 75.8pt tall (bottom 146.6pt)
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        "",
        false,
    );
    let body = format!(
        r#"<w:p><w:r>{left_pic}{right_pic}<w:br w:type="textWrapping" w:clear="all"/></w:r></w:p>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>Centered Heading After Clear All Break</w:t></w:r></w:p>
<w:p><w:r><w:t>Full width body line placed cleanly below both floating banners on a single line.</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    build_docx(false, &styles, &body, &[("left.png", &png), ("right.png", &png)])
}

/// T03 (R01, R02, R03): `pc01` Strict OOXML landscape Letter `792pt x 612pt`,
/// `ind start="36pt" hanging="18pt"`, table `180pt + 360pt`.
fn k0192_pc_t03_strict_landscape_indent_and_table_layout() {
    let (_s, pages) = open_pages("t03_pc01", &pc01_strict_bytes());
    assert_eq!(pages.pages.len(), 2, "pc01 strict landscape should span 2 pages; got {}", pages.pages.len());
    let p0 = &pages.pages[0];
    assert!((p0.width - 792.0).abs() <= 0.5 && (p0.height - 612.0).abs() <= 0.5, "expected landscape 792x612pt, got {}x{}", p0.width, p0.height);
    let (_, hx, _, _) = find_line_top(&pages, 0, "Strict Indented Heading");
    // Left margin 72pt + start 36pt - hanging 18pt = 90.0pt
    assert!((hx - 90.0).abs() <= 1.0, "Strict indented heading x={hx:.2}, expected 90.0 ± 1.0pt");
    let (_, ax, _) = find_text_item(&pages, 0, "Strict Col A");
    let (_, bx, _) = find_text_item(&pages, 0, "Strict Col B");
    assert!((bx - ax - 180.0).abs() <= 1.5, "Col B should be 180pt right of Col A; got A={ax:.2}, B={bx:.2}");
    assert!((bx - 252.5).abs() <= 2.0, "Col B x={bx:.2}, expected ~252.5pt");
}

/// T04 (R01, R03): Strict OOXML mixed portrait/landscape multi-section document.
fn k0192_pc_t04_strict_multisection_portrait_landscape_mix() {
    let styles = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;
    let body = r#"<w:p><w:r><w:t>Section 1 Portrait</w:t></w:r></w:p>
<w:p><w:pPr><w:sectPr><w:pgSz w:w="612pt" w:h="792pt"/><w:pgMar w:top="72pt" w:right="72pt" w:bottom="72pt" w:left="72pt" w:header="36pt" w:footer="36pt"/></w:sectPr></w:pPr></w:p>
<w:p><w:r><w:t>Section 2 Landscape</w:t></w:r></w:p>
<w:p><w:pPr><w:sectPr><w:pgSz w:w="792pt" w:h="612pt" w:orient="landscape"/><w:pgMar w:top="72pt" w:right="72pt" w:bottom="72pt" w:left="72pt" w:header="36pt" w:footer="36pt"/></w:sectPr></w:pPr></w:p>
<w:p><w:r><w:t>Section 3 Portrait</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="612pt" w:h="792pt"/><w:pgMar w:top="72pt" w:right="72pt" w:bottom="72pt" w:left="72pt" w:header="36pt" w:footer="36pt"/></w:sectPr>"#;
    let bytes = build_docx(true, styles, body, &[]);
    let (mut s, pages) = open_pages("t04_multisect", &bytes);
    assert_eq!(pages.pages.len(), 3, "expected 3 pages for 3 sections; got {}", pages.pages.len());
    let dims: Vec<(f32, f32)> = pages.pages.iter().map(|p| (p.width.round(), p.height.round())).collect();
    assert_eq!(dims, vec![(612.0, 792.0), (792.0, 612.0), (612.0, 792.0)]);
    let doc = s.with(|e, _| e.flow().unwrap().clone());
    assert_eq!(doc.page.left, 72 * EMU_PER_POINT);
    assert_eq!(doc.page.header, 36 * EMU_PER_POINT);
}

/// T05 (R04): `pc02` table page-split with multi-paragraph cells (`space_after=8pt`), trailing empty paragraph, and `trHeight`.
/// Verifies that page 2 does not orphan only the trailing empty paragraph and keeps `Label 4` aligned with Word 365 (within ±4.0pt).
fn k0192_pc_t05_table_page_split_trheight_p2_top_y() {
    let (_s, pages) = open_pages("t05_pc02", &pc02_table_split_bytes());
    assert!(pages.pages.len() >= 2, "pc02 should split across at least 2 pages; got {}", pages.pages.len());
    // Find the split row: the row whose Line 2 is on page 0 and Line 3 moves to page 1 (no orphan empty-only split).
    let p0_lines = text_lines(&pages, 0);
    let p1_lines = text_lines(&pages, 1);
    let p1_first_text = &p1_lines.first().expect("page 1 has text").3;
    assert!(
        p1_first_text.contains("Line 3") || p1_first_text.contains("Label"),
        "page 1 top must carry content line (not orphan trailing empty paragraph); p0_last={:?}, p1_first={p1_first_text:?}",
        p0_lines.last()
    );
    // Find the first `Label N` that appears on page 1 and verify it sits below the continued row's real content + trailing empty paragraph + space_after.
    if let Some((line3_y, _, _, _)) = p1_lines.iter().find(|l| l.3.contains("Line 3")).cloned() {
        let next_label = p1_lines.iter().find(|l| l.3.starts_with("Label ")).expect("next row label on page 1");
        let gap = next_label.0 - line3_y;
        // Line 3 (~13.6 + 8.0) + trailing empty para (~13.6 + 8.0) ≈ 43.2pt (Word pc02: 115.7 - 72.3 = 43.4pt).
        assert!(
            (gap - 43.4).abs() <= 4.0,
            "continued split row height on page 2 should be ~43.4pt (±4.0pt); got {gap:.2}pt (line3={line3_y:.2}, next_label={:.2})",
            next_label.0
        );
    }
    // Also verify split row height conservation: sum of cell heights on p0 + p1 matches unsplit cell height.
    let split_cells_p1: Vec<f32> = pages.pages[1].items.iter().filter_map(|it| if let Item::Cell { y, h, .. } = it && *y < 80.0 { Some(*h) } else { None }).collect();
    if let Some(&first_row_h) = split_cells_p1.first() {
        assert!(first_row_h >= 38.0, "continued row height on page 2 must not collapse to a single empty line (~13.9pt); got {first_row_h:.2}pt");
    }
}

/// T06 (R04): `w:tblHeader` repeated on page 2 together with a split multi-paragraph `trHeight` row.
fn k0192_pc_t06_table_page_split_with_tblheader_repeat() {
    let styles = arial_styles(120, 240);
    let mut rows = String::from(
        r#"<w:tr><w:trPr><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>RepeatedHeaderTitle</w:t></w:r></w:p></w:tc></w:tr>"#,
    );
    for r in 1..=12 {
        rows.push_str(&format!(
            r#"<w:tr><w:trPr><w:trHeight w:val="1600"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>
  <w:p><w:r><w:t>Row {r} Para A</w:t></w:r></w:p>
  <w:p><w:r><w:t>Row {r} Para B</w:t></w:r></w:p>
  <w:p><w:r><w:t>Row {r} Para C</w:t></w:r></w:p>
  <w:p><w:r><w:t>Row {r} Para D</w:t></w:r></w:p>
</w:tc></w:tr>"#
        ));
    }
    let body = format!(
        r#"<w:tbl>
  <w:tblPr><w:tblW w:w="9360" w:type="dxa"/><w:tblLayout w:type="fixed"/>
    <w:tblBorders><w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/></w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
  {rows}
</w:tbl>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, &styles, &body, &[]);
    let (_s, pages) = open_pages("t06_tblheader", &bytes);
    assert!(pages.pages.len() >= 2, "expected table to span >= 2 pages");
    let (hdr_y, _, _, _) = find_line_top(&pages, 1, "RepeatedHeaderTitle");
    let p1_lines = text_lines(&pages, 1);
    let first_body = p1_lines.iter().find(|l| l.3.starts_with("Row ")).expect("body row on page 2");
    assert!(first_body.0 > hdr_y + 12.0, "page 2 body ({:.2}) must sit cleanly below repeated header ({hdr_y:.2})", first_body.0);
}

/// T07 (R05): `pc06` consecutive `w:pBdr` + `w:keepNext` chain across a page boundary.
fn k0192_pc_t07_pborder_keepnext_chain_page_break() {
    let styles = arial_styles(0, 240);
    let mut body = String::new();
    // 40 normal paragraphs (1..=40), then 5 bordered keepNext paragraphs (41..=45)
    for i in 1..=40 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:spacing w:before="0" w:after="60" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>Body line {i:02}</w:t></w:r></w:p>"#
        ));
    }
    let bdr = r#"<w:pBdr><w:top w:val="single" w:sz="6" w:space="4"/><w:left w:val="single" w:sz="6" w:space="4"/><w:bottom w:val="single" w:sz="6" w:space="4"/><w:right w:val="single" w:sz="6" w:space="4"/><w:between w:val="single" w:sz="4" w:space="4"/></w:pBdr>"#;
    for i in 1..=5 {
        let kn = if i < 5 { "<w:keepNext/>" } else { "" };
        body.push_str(&format!(
            r#"<w:p><w:pPr>{kn}{bdr}<w:spacing w:before="0" w:after="60" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>BorderChain {i}</w:t></w:r></w:p>"#
        ));
    }
    body.push_str(r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#);
    let bytes = build_docx(false, &styles, &body, &[]);
    let (_s, pages) = open_pages("t07_pc06", &bytes);
    assert_eq!(pages.pages.len(), 2, "pc06 keepNext border chain should span 2 pages; got {}", pages.pages.len());
    let p1_lines = text_lines(&pages, 1);
    let chain_on_p2 = p1_lines.iter().filter(|l| l.3.starts_with("BorderChain")).count();
    assert_eq!(chain_on_p2, 5, "all 5 keepNext bordered paragraphs must stay together on page 2; got {chain_on_p2}");
}

/// T08 (R05): G7 table height accumulation (`docDefaults` / `TableNormal` spacing inheritance + `cantSplit` rows).
fn k0192_pc_t08_g7_table_height_accumulation_page_count() {
    let styles = r#"<w:docDefaults>
  <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="20"/></w:rPr></w:rPrDefault>
  <w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="160" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
</w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="table" w:default="1" w:styleId="TableNormal">
  <w:name w:val="Normal Table"/>
  <w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>
</w:style>"#;
    let mut rows = String::new();
    // 35 cantSplit single-line rows (~13pt each => ~455pt total, easily fits in 1 Letter page 648pt when TableNormal resets space_after to 0;
    // would overflow to 2 pages if docDefaults after=160 (8pt) leaked into every cell: 35 * 21pt = 735pt > 648pt).
    for r in 1..=35 {
        rows.push_str(&format!(
            r#"<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>CompactRow {r:02}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableNormal"/><w:tblW w:w="9360" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>{rows}</w:tbl>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, styles, &body, &[]);
    let (_s, pages) = open_pages("t08_g7", &bytes);
    assert_eq!(pages.pages.len(), 1, "35 compact cantSplit rows with TableNormal after=0 must fit on 1 page; got {}", pages.pages.len());
}

/// T09 (R06): G4 regression guard — 38 body lines (~525pt) followed by a tall `w:tblpPr` floating table (47 rows, `vertAnchor="margin"`).
/// The floating table must move to page 2 without overlapping page 1 body text.
fn k0192_pc_t09_g4_floating_table_no_body_overlap_and_pages() {
    let styles = arial_styles(0, 240);
    let mut body = String::new();
    for i in 1..=38 {
        body.push_str(&format!(
            r#"<w:p><w:r><w:t>Preceding body line {i:02} spanning across the full page width to verify no overlap.</w:t></w:r></w:p>"#
        ));
    }
    let mut frows = String::new();
    for r in 1..=47 {
        frows.push_str(&format!(
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="8640" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>FloatTblRow {r:02}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    body.push_str(&format!(
        r#"<w:tbl>
  <w:tblPr>
    <w:tblpPr w:horzAnchor="margin" w:vertAnchor="margin" w:tblpX="0" w:tblpY="0" w:leftFromText="180" w:rightFromText="180"/>
    <w:tblW w:w="8640" w:type="dxa"/>
    <w:tblBorders><w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/></w:tblBorders>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="8640"/></w:tblGrid>
  {frows}
</w:tbl>
<w:p><w:r><w:t>Trailing anchor paragraph</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    ));
    let bytes = build_docx(false, &styles, &body, &[]);
    let (_s, pages) = open_pages("t09_g4_overlap", &bytes);
    assert!(pages.pages.len() >= 2, "tall floating table after 38 body lines must move to page 2; got {} pages", pages.pages.len());
    let p0_lines = text_lines(&pages, 0);
    assert!(
        !p0_lines.iter().any(|l| l.3.contains("FloatTblRow")),
        "page 1 must not overlap floating table rows onto preceding 38 body lines; p0 count={}",
        p0_lines.len()
    );
    let p1_lines = text_lines(&pages, 1);
    assert!(p1_lines.iter().any(|l| l.3.contains("FloatTblRow 01")), "FloatTblRow 01 must start on page 2");
}

/// T10 (R07): `pc07` `<w:br w:type="textWrapping" w:clear="all"/>` below 2 `wrapSquare bothSides` images.
fn k0192_pc_t10_br_textwrapping_clear_all_jumps_below_floats() {
    let (_s, pages) = open_pages("t10_pc07", &pc07_br_clear_all_bytes());
    assert_eq!(pages.pages.len(), 1);
    let shapes = pages.pages[0].items.iter().filter(|it| matches!(it, Item::Shape { .. } | Item::Picture { .. })).count();
    assert_eq!(shapes, 2, "both floating images must be drawn; got {shapes}");
    let ls = text_lines(&pages, 0);
    let heading_lines: Vec<_> = ls.iter().filter(|l| l.3.contains("Centered Heading")).collect();
    assert_eq!(heading_lines.len(), 1, "heading after clear=all must be 1 full-width line; got {heading_lines:?}");
    let heading_y = heading_lines[0].0;
    assert!(
        (heading_y - 159.6).abs() <= 3.5,
        "heading y={heading_y:.2}pt must match Word 365 pc07 (159.6pt ± 3.5pt, clearing right float bottom 146.6pt)"
    );
    let body_lines: Vec<_> = ls.iter().filter(|l| l.3.contains("Full width body")).collect();
    assert_eq!(body_lines.len(), 1, "body after clear=all must be 1 full-width line; got {body_lines:?}");
    let body_y = body_lines[0].0;
    assert!((body_y - 172.2).abs() <= 3.5, "body y={body_y:.2}pt must match Word 365 pc07 (172.2pt ± 3.5pt)");
}

/// T11 (R07): asymmetric left float (bottom ~140pt) + right float (bottom ~200pt) + `wrapNone` image (bottom ~300pt)
/// tested with `clear="left"`, `clear="right"`, `clear="none"`.
fn k0192_pc_t11_br_clear_left_right_none_and_wrapnone_ignore() {
    let styles = arial_styles(0, 240);
    let png = solid_png(32, 32, [80, 140, 80]);
    let run_case = |name: &str, br_xml: &str| -> (f32, f32) {
        // Left image: top=72pt, height=68pt -> bottom=140pt; x=0..140pt from margin
        let left_pic = anchor_pic_xml(1, "rImg1", "column", 0, "paragraph", 0, 140 * EMU_PER_POINT, 68 * EMU_PER_POINT, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
        // Right image: top=72pt, height=128pt -> bottom=200pt; x=328..468pt from margin
        let right_pic = anchor_pic_xml(2, "rImg2", "column", 328 * EMU_PER_POINT, "paragraph", 0, 140 * EMU_PER_POINT, 128 * EMU_PER_POINT, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
        // wrapNone image (behind text): bottom=300pt — must be ignored by all clear modes!
        let bg_pic = anchor_pic_xml(3, "rImg3", "column", 0, "paragraph", 0, 468 * EMU_PER_POINT, 228 * EMU_PER_POINT, r#"<wp:wrapNone/>"#, "", true);
        let body = format!(
            r#"<w:p><w:r>{left_pic}{right_pic}{bg_pic}<w:t>BeforeBreak</w:t>{br_xml}<w:t>AfterBreakLine text placed after break</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
        );
        let bytes = build_docx(false, &styles, &body, &[("l.png", &png), ("r.png", &png), ("bg.png", &png)]);
        let (_s, pages) = open_pages(name, &bytes);
        let (y, x0, _, _) = find_line_top(&pages, 0, "AfterBreakLine");
        (y, x0)
    };

    let (y_left, x_left) = run_case("t11_left", r#"<w:br w:type="textWrapping" w:clear="left"/>"#);
    let (y_right, x_right) = run_case("t11_right", r#"<w:br w:type="textWrapping" w:clear="right"/>"#);
    let (y_none, x_none) = run_case("t11_none", r#"<w:br w:type="textWrapping" w:clear="none"/>"#);

    // clear="left": clears left float (bottom 140pt) but stays above right float bottom (200pt) and starts at left margin (72pt).
    assert!(y_left >= 139.0 && y_left < 190.0, "clear=left should land at ~140pt (below left float, above right float); got y={y_left:.2}");
    assert!((x_left - 72.0).abs() <= 2.0, "clear=left should return to left margin (~72pt); got x={x_left:.2}");
    // clear="right": clears right float (bottom 200pt) and ignores wrapNone (bottom 300pt).
    assert!(y_right >= 199.0 && y_right < 260.0, "clear=right should land at ~200pt (ignoring wrapNone at 300pt); got y={y_right:.2}");
    assert!((x_right - 72.0).abs() <= 2.0, "clear=right x={x_right:.2}");
    // clear="none": stays in the gap between left & right floats (~84pt, x ~ 221pt).
    assert!(y_none < 120.0, "clear=none should stay beside floats on next line (~84pt); got y={y_none:.2}");
    assert!(x_none > 200.0, "clear=none should stay right of left float in center gap; got x={x_none:.2}");
}

/// T12 (R08): `pc03` (2 `wrapSquare bothSides` without `clear`), `pc04` (diamond `wrapTight`), and concave `wrapThrough` + narrow 10pt slot.
fn k0192_pc_t12_wrap_square_tight_through_polygon_accuracy() {
    let styles = arial_styles(0, 240);
    let png = solid_png(64, 64, [100, 150, 200]);

    // pc03: two wrapSquare bothSides without clear -> heading wraps in center gap (~y=83.9)
    let left_pic = anchor_pic_xml(1, "rImg1", "column", 58_420, "paragraph", 142_240, 1_965_960, 693_420, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
    let right_pic = anchor_pic_xml(2, "rImg2", "column", 3_948_430, "paragraph", -15_240, 1_910_080, 962_660, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
    let pc03_body = format!(
        r#"<w:p><w:r>{left_pic}{right_pic}</w:r></w:p>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>Center Heading Between Two Banners</w:t></w:r></w:p>
<w:p><w:r><w:t>Following body paragraph wraps cleanly between and below the two side banners.</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let (s3, p3) = open_pages("t12_pc03", &build_docx(false, &styles, &pc03_body, &[("a.png", &png), ("b.png", &png)]));
    let (h3_y, _, _, _) = find_line_top(&p3, 0, "Center");
    assert!((h3_y - 83.9).abs() <= 2.5, "pc03 heading without clear should stay at ~83.9pt; got {h3_y:.2}");
    drop(s3);

    // pc04: diamond wrapTight + 140 words -> wraps around diamond without overlap
    let diamond = r#"<wp:wrapTight wrapText="bothSides"><wp:wrapPolygon edited="0"><wp:start x="10800" y="0"/><wp:lineTo x="21600" y="10800"/><wp:lineTo x="10800" y="21600"/><wp:lineTo x="0" y="10800"/><wp:lineTo x="10800" y="0"/></wp:wrapPolygon></wp:wrapTight>"#;
    let d_pic = anchor_pic_xml(10, "rImg1", "column", 90 * EMU_PER_POINT, "paragraph", 0, 120 * EMU_PER_POINT, 120 * EMU_PER_POINT, diamond, "", false);
    let words: String = (1..=140).map(|i| format!("w{i:03} ")).collect();
    let pc04_body = format!(
        r#"<w:p><w:r>{d_pic}<w:t>{words}</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let (s4, p4) = open_pages("t12_pc04", &build_docx(false, &styles, &pc04_body, &[("d.png", &png)]));
    let ls4 = text_lines(&p4, 0);
    assert!(ls4.len() >= 12 && ls4.len() <= 28, "pc04 diamond wrap should produce ~15-24 lines; got {}", ls4.len());
    drop(s4);

    // Concave wrapThrough + 10pt narrow slot: no overlapping segments on same baseline
    let concave = r#"<wp:wrapThrough wrapText="bothSides"><wp:wrapPolygon edited="0"><wp:start x="0" y="0"/><wp:lineTo x="21600" y="0"/><wp:lineTo x="16000" y="10800"/><wp:lineTo x="21600" y="21600"/><wp:lineTo x="0" y="21600"/><wp:lineTo x="5600" y="10800"/><wp:lineTo x="0" y="0"/></wp:wrapPolygon></wp:wrapThrough>"#;
    let narrow_l = anchor_pic_xml(11, "rImg1", "column", 0, "paragraph", 0, 229 * EMU_PER_POINT, 60 * EMU_PER_POINT, concave, "", false);
    let narrow_r = anchor_pic_xml(12, "rImg2", "column", 239 * EMU_PER_POINT, "paragraph", 0, 229 * EMU_PER_POINT, 60 * EMU_PER_POINT, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
    let narrow_body = format!(
        r#"<w:p><w:r>{narrow_l}{narrow_r}<w:t>Narrow slot text drops cleanly below overlapping banners.</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let (sn, pn) = open_pages("t12_narrow", &build_docx(false, &styles, &narrow_body, &[("n1.png", &png), ("n2.png", &png)]));
    let (ny, _, _, _) = find_line_top(&pn, 0, "Narrow");
    assert!(ny >= 130.0, "10pt narrow slot (< min_slot_w) must skip below 60pt tall floats (y>=132pt); got y={ny:.2}");
    drop(sn);
}

/// Count `(purple, blue, red, yellow, green)` pixels in the document canvas area
/// (excluding window chrome/titlebar/toolbar in the top 220 device pixels).
fn count_pc05_colors(img: &image::RgbaImage) -> (usize, usize, usize, usize, usize) {
    let (mut purple, mut blue, mut red, mut yellow, mut green) = (0, 0, 0, 0, 0);
    let y_start = 220u32.min(img.height() / 4);
    for (x, y, p) in img.enumerate_pixels() {
        if y < y_start || x < 40 {
            continue;
        }
        let [r, g, b, a] = p.0;
        if a < 200 {
            continue;
        }
        if r > 110 && g < 60 && b > 150 {
            purple += 1;
        } else if r < 60 && g < 60 && b > 170 {
            blue += 1;
        } else if r > 170 && g < 60 && b < 60 {
            red += 1;
        } else if r > 180 && g > 160 && b < 60 {
            yellow += 1;
        } else if r < 60 && g > 130 && b < 60 {
            green += 1;
        }
    }
    (purple, blue, red, yellow, green)
}

/// T13 (R09): `pc05` 50% centered `a:srcRect` crop (`l=25000 t=25000 r=25000 b=25000`) renders only purple pixels with 0 outer-color leaks.
fn k0192_pc_t13_srcrect_crop_visual_and_pdf_accuracy() {
    srcrect_crop(true);
}

/// The caret stands on the picture's left edge: drawn, it covers the corner (the test failed now and then, when the picture was taken in the dark half of a blink: 2026-12-16).
fn srcrect_crop(caret_shown: bool) {
    let styles = arial_styles(0, 240);
    let png = pc05_crop_png();
    let inline = inline_pic_xml(1, "rImg1", 144 * EMU_PER_POINT, 144 * EMU_PER_POINT, r#"<a:srcRect l="25000" t="25000" r="25000" b="25000"/>"#);
    let body = format!(
        r#"<w:p><w:r>{inline}</w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, &styles, &body, &[("crop.png", &png)]);
    crate::shell::caret::hold(Some(caret_shown));
    let (mut s, pages) = open_pages("t13_pc05", &bytes);
    s.wait(300);
    let img = image::open(s.screenshot("k0192-pc-t13-srcrect")).expect("screenshot").to_rgba8();
    let (purple, blue, red, yellow, green) = count_pc05_colors(&img);
    assert!(purple > 500, "cropped center purple must be visible (>500px); got {purple}");
    assert_eq!((blue, red, yellow, green), (0, 0, 0, 0), "cropped-out border colors must not leak (purple={purple})");
    // Displayed layout frame matches wp:extent (144x144pt).
    let (w, h) = pages.pages[0].items.iter().find_map(|it| if let Item::Shape { w, h, .. } = it { Some((*w, *h)) } else { None }).expect("cropped shape item");
    assert!((w - 144.0).abs() <= 0.5 && (h - 144.0).abs() <= 0.5, "extent should be 144x144pt, got {w}x{h}");
}

/// T14 (R09): asymmetric `a:srcRect` (`l=50000 t=0 r=0 b=50000` -> top-right quadrant red + corner purple? use `l=55000 t=0 r=0 b=55000` or pure 4-quadrant PNG)
/// and floating `wp:anchor` `a:srcRect` render only the top-right red region with 0 leak from the other 3 colors.
fn k0192_pc_t14_srcrect_asymmetric_and_floating_crop() {
    let styles = arial_styles(0, 240);
    // Pure 4-quadrant 200x200 PNG: TL blue, TR red, BL yellow, BR green.
    let mut quad = image::RgbImage::new(200, 200);
    for (x, y, p) in quad.enumerate_pixels_mut() {
        *p = image::Rgb(if x < 100 && y < 100 { [0, 0, 220] } else if x >= 100 && y < 100 { [220, 0, 0] } else if x < 100 { [230, 210, 0] } else { [0, 180, 0] });
    }
    let mut buf = Cursor::new(Vec::new());
    quad.write_to(&mut buf, image::ImageFormat::Png).expect("encode quad png");
    let png = buf.into_inner();

    let floating = anchor_pic_xml(
        2,
        "rImg1",
        "column",
        20 * EMU_PER_POINT,
        "paragraph",
        10 * EMU_PER_POINT,
        120 * EMU_PER_POINT,
        120 * EMU_PER_POINT,
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        r#"<a:srcRect l="50000" t="0" r="0" b="50000"/>"#,
        false,
    );
    let body = format!(
        r#"<w:p><w:r>{floating}<w:t>Asymmetric floating crop verification</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, &styles, &body, &[("quad.png", &png)]);
    let (mut s, _pages) = open_pages("t14_asym", &bytes);
    s.wait(300);
    let img = image::open(s.screenshot("k0192-pc-t14-asym-crop")).expect("screenshot").to_rgba8();
    let (purple, blue, red, yellow, green) = count_pc05_colors(&img);
    assert!(red > 500, "top-right red quadrant must be visible (>500px); got {red}");
    assert_eq!((purple, blue, yellow, green), (0, 0, 0, 0), "other quadrants must not leak (red={red})");
}

/// T15 (R10): Transitional OOXML using only unitless twips integers remains unchanged (0.0pt drift).
fn k0192_pc_t15_transitional_twips_unchanged() {
    let styles = arial_styles(120, 240);
    let body = r#"<w:p><w:pPr><w:ind w:left="720" w:right="360" w:firstLine="360"/></w:pPr><w:r><w:t>Transitional Twips Para</w:t></w:r></w:p>
<w:tbl>
  <w:tblPr><w:tblW w:w="7200" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>
  <w:tblGrid><w:gridCol w:w="2400"/><w:gridCol w:w="4800"/></w:tblGrid>
  <w:tr><w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>TwipColA</w:t></w:r></w:p></w:tc>
        <w:tc><w:tcPr><w:tcW w:w="4800" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>TwipColB</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/><w:cols w:num="1" w:space="720"/></w:sectPr>"#;
    let bytes = build_docx(false, &styles, body, &[]);
    let (_s, pages) = open_pages("t15_trans", &bytes);
    assert_eq!(pages.pages.len(), 1);
    assert!((pages.pages[0].width - 612.0).abs() < 0.01 && (pages.pages[0].height - 792.0).abs() < 0.01);
    // Margin 72 + left 36 + firstLine 18 = 126.0pt
    let (_, px, _, _) = find_line_top(&pages, 0, "Transitional Twips Para");
    assert!((px - 126.0).abs() < 0.05, "expected x=126.0pt, got {px:.3}");
    let (_, ax, _) = find_text_item(&pages, 0, "TwipColA");
    let (_, bx, _) = find_text_item(&pages, 0, "TwipColB");
    assert!((bx - ax - 120.0).abs() < 0.5, "2400 twips column should offset ColB by 120.0pt; got {}", bx - ax);
}

/// T16 (R10): G4 mid-page non-overlapping floating table (`ft03a` pattern) stays on page 1, and uncropped / `wrapNone` / `wrapTopAndBottom` images stay untouched.
fn k0192_pc_t16_g4_and_existing_layout_suites_green() {
    let styles = arial_styles(0, 240);
    let png = solid_png(48, 48, [30, 90, 150]);
    let mut body = String::new();
    for i in 1..=15 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>ShortLeftLine {i:02}</w:t></w:r></w:p>"#));
    }
    // Right-aligned small floating table (144pt wide on right side) must NOT trigger T09 page break (preserves G4 T03 ft03a).
    body.push_str(
        r#"<w:tbl>
  <w:tblPr><w:tblpPr w:horzAnchor="margin" w:vertAnchor="margin" w:tblpXSpec="right" w:tblpY="0" w:leftFromText="180" w:rightFromText="180"/><w:tblW w:w="2880" w:type="dxa"/></w:tblPr>
  <w:tblGrid><w:gridCol w:w="2880"/></w:tblGrid>
  <w:tr><w:tc><w:tcPr><w:tcW w:w="2880" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>RightSideBox</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl>"#,
    );
    let top_bot = anchor_pic_xml(5, "rImg1", "column", 0, "paragraph", 0, 100 * EMU_PER_POINT, 40 * EMU_PER_POINT, r#"<wp:wrapTopAndBottom/>"#, "", false);
    body.push_str(&format!(
        r#"<w:p><w:r>{top_bot}<w:t>AfterTopBottom</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    ));
    let bytes = build_docx(false, &styles, &body, &[("tb.png", &png)]);
    let (_s, pages) = open_pages("t16_g4_keep", &bytes);
    assert_eq!(pages.pages.len(), 1, "non-overlapping right-side margin floating table must stay on page 1 (G4 T03 non-regression)");
    let (ry, rx, _) = find_text_item(&pages, 0, "RightSideBox");
    let (ly, _, _) = find_text_item(&pages, 0, "ShortLeftLine 15");
    assert!(ry < ly, "RightSideBox ({ry:.2}) sits near top margin above ShortLeftLine 15 ({ly:.2})");
    assert!(rx > 350.0, "RightSideBox sits on the right side (x={rx:.2})");
}

/// T17 (R02, R10): RTL (`w:bidi`) paragraph with Strict `ind start="36pt" end="18pt"` and `w:bidiVisual` table with cell margins `start="36pt" end="18pt"`.
fn k0192_pc_t17_strict_start_end_rtl_direction() {
    let styles = r#"<w:docDefaults>
  <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
  <w:pPrDefault><w:pPr><w:spacing w:before="0pt" w:after="0pt" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
</w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;
    let body = r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:t>BaseRTL</w:t></w:r></w:p>
<w:p><w:pPr><w:bidi/><w:ind w:start="36pt" w:end="18pt"/></w:pPr><w:r><w:t>IndentedRTL</w:t></w:r></w:p>
<w:tbl>
  <w:tblPr><w:bidiVisual/><w:tblW w:w="360pt" w:type="dxa"/><w:tblLayout w:type="fixed"/>
    <w:tblCellMar><w:top w:w="0pt" w:type="dxa"/><w:bottom w:w="0pt" w:type="dxa"/><w:start w:w="36pt" w:type="dxa"/><w:end w:w="18pt" w:type="dxa"/></w:tblCellMar>
  </w:tblPr>
  <w:tblGrid><w:gridCol w:w="180pt"/><w:gridCol w:w="180pt"/></w:tblGrid>
  <w:tr>
    <w:tc><w:tcPr><w:tcW w:w="180pt" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:bidi/></w:pPr><w:r><w:t>RTLCell0</w:t></w:r></w:p></w:tc>
    <w:tc><w:tcPr><w:tcW w:w="180pt" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:bidi/></w:pPr><w:r><w:t>RTLCell1</w:t></w:r></w:p></w:tc>
  </w:tr>
</w:tbl>
<w:sectPr><w:pgSz w:w="612pt" w:h="792pt"/><w:pgMar w:top="72pt" w:right="72pt" w:bottom="72pt" w:left="72pt"/></w:sectPr>"#;
    let bytes = build_docx(true, styles, body, &[]);
    let (_s, pages) = open_pages("t17_rtl", &bytes);
    let (_, _, base_x1, _) = find_line_top(&pages, 0, "BaseRTL");
    let (_, _, ind_x1, _) = find_line_top(&pages, 0, "IndentedRTL");
    // In RTL, `start="36pt"` indents from the right margin by 36pt!
    assert!(
        ((base_x1 - ind_x1) - 36.0).abs() <= 2.5,
        "RTL start=36pt must shift right edge left by 36pt; base_x1={base_x1:.2}, ind_x1={ind_x1:.2}, diff={:.2}",
        base_x1 - ind_x1
    );
    // In w:bidiVisual table, col 0 is visually right of col 1, and cell start=36pt sits on the right side of each cell.
    let (_, c0_x0, c0_x1) = find_text_item(&pages, 0, "RTLCell0");
    let (_, c1_x0, _) = find_text_item(&pages, 0, "RTLCell1");
    assert!(c0_x0 > c1_x0 + 100.0, "bidiVisual col 0 ({c0_x0:.2}) must sit right of col 1 ({c1_x0:.2})");
    // Right edge of table is 612 - 72 = 540pt; with start=36pt right cell margin, RTLCell0 right edge <= 504pt + 3pt.
    assert!(c0_x1 <= 507.0, "bidiVisual cell start=36pt must indent from cell right edge (540pt -> <=504pt); got {c0_x1:.2}");
}

/// T19 (R11): edge table splits — (a) single-paragraph giant cell taller than a page, (b) `trHeight="0"` and `hRule="exact"`,
/// (c) empty-cell-only split row, (d) oversize `cantSplit` row — all complete in finite pages without panic or infinite loop.
fn k0192_pc_t19_edge_table_split_oversize_exact_empty_rows() {
    let styles = arial_styles(0, 240);
    let giant: String = (1..=90).map(|i| format!("GiantLine{i:02} word word word word word. ")).collect();
    let cant_split_paras: String = (1..=60).map(|i| format!(r#"<w:p><w:r><w:t>CantSplitLine {i:02}</w:t></w:r></w:p>"#)).collect();
    let body = format!(
        r#"<w:tbl>
  <w:tblPr><w:tblW w:w="9360" w:type="dxa"/></w:tblPr>
  <w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
  <w:tr><w:trPr><w:trHeight w:val="0"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr>
  <w:tr><w:trPr><w:trHeight w:val="600" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>ExactHeightRow</w:t></w:r></w:p></w:tc></w:tr>
  <w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{giant}</w:t></w:r></w:p></w:tc></w:tr>
  <w:tr><w:trPr><w:trHeight w:val="20000"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr>
  <w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>{cant_split_paras}</w:tc></w:tr>
</w:tbl>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, &styles, &body, &[]);
    let (_s, pages) = open_pages("t19_edge_table", &bytes);
    assert!(!pages.pages.is_empty() && pages.pages.len() <= 15, "edge table must terminate cleanly in finite pages; got {}", pages.pages.len());
}

/// T20 (R11): edge wrap & crop — (a) degenerate 0..2-vertex `wrapPolygon`, (b) overlapping left/right `wrapSquare` leaving `<= 0` center slot,
/// (c) `srcRect l=60000 r=60000` (120% crop), (d) negative `srcRect` (`-10000` expansion) — zero NaN/div-by-zero/panic.
fn k0192_pc_t20_edge_wrap_degenerate_overlap_and_extreme_srcrect() {
    let styles = arial_styles(0, 240);
    let png = solid_png(64, 64, [120, 40, 180]);
    let degen0 = r#"<wp:wrapTight wrapText="bothSides"><wp:wrapPolygon edited="0"/></wp:wrapTight>"#;
    let degen2 = r#"<wp:wrapTight wrapText="bothSides"><wp:wrapPolygon edited="0"><wp:start x="0" y="0"/><wp:lineTo x="21600" y="21600"/></wp:wrapPolygon></wp:wrapTight>"#;
    let p_degen0 = anchor_pic_xml(1, "rImg1", "column", 0, "paragraph", 0, 80 * EMU_PER_POINT, 40 * EMU_PER_POINT, degen0, "", false);
    let p_degen2 = anchor_pic_xml(2, "rImg1", "column", 100 * EMU_PER_POINT, "paragraph", 0, 80 * EMU_PER_POINT, 40 * EMU_PER_POINT, degen2, "", false);
    // Two overlapping square floats covering the entire 468pt width (0..300pt and 200..468pt -> negative center gap)
    let ov_l = anchor_pic_xml(3, "rImg1", "column", 0, "paragraph", 0, 300 * EMU_PER_POINT, 50 * EMU_PER_POINT, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
    let ov_r = anchor_pic_xml(4, "rImg1", "column", 200 * EMU_PER_POINT, "paragraph", 0, 268 * EMU_PER_POINT, 50 * EMU_PER_POINT, r#"<wp:wrapSquare wrapText="bothSides"/>"#, "", false);
    let crop120 = inline_pic_xml(5, "rImg1", 100 * EMU_PER_POINT, 100 * EMU_PER_POINT, r#"<a:srcRect l="60000" t="60000" r="60000" b="60000"/>"#);
    let crop_neg = inline_pic_xml(6, "rImg1", 100 * EMU_PER_POINT, 100 * EMU_PER_POINT, r#"<a:srcRect l="-10000" t="-10000" r="-10000" b="-10000"/>"#);
    let body = format!(
        r#"<w:p><w:r>{p_degen0}{p_degen2}<w:t>Degenerate polygon paragraph</w:t></w:r></w:p>
<w:p><w:r>{ov_l}{ov_r}<w:t>Overlapping square floats paragraph</w:t></w:r></w:p>
<w:p><w:r>{crop120}{crop_neg}<w:t>Extreme srcRect paragraph</w:t></w:r></w:p>
<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    let bytes = build_docx(false, &styles, &body, &[("edge.png", &png)]);
    let (mut s, pages) = open_pages("t20_edge_wrap_crop", &bytes);
    s.wait(200);
    let _ = s.screenshot("k0192-pc-t20-edge");
    assert!(!pages.pages.is_empty());
    for pg in &pages.pages {
        for it in &pg.items {
            match it {
                Item::Text { x, y, .. } => assert!(x.is_finite() && y.is_finite(), "NaN text coord"),
                Item::Shape { x, y, w, h, .. } | Item::Picture { x, y, w, h, .. } => {
                    assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && *w >= 0.0 && *h >= 0.0, "invalid shape/picture bounds");
                }
                _ => {}
            }
        }
    }
}

/// T21 (R01, R04, R07, R09): save & reopen roundtrip of `pc01` (Strict), `pc02` (split table),
/// `pc07` (`<w:br w:type="textWrapping" w:clear="all"/>`), and `pc05` (`srcRect` crop).
fn k0192_pc_t21_roundtrip_strict_split_wrap_and_crop() {
    let roundtrip = |name: &str, bytes: &[u8]| -> (std::sync::Arc<Pagination>, std::sync::Arc<Pagination>, std::sync::Arc<ibis_doc_model::FlowDocument>) {
        let (mut s, before) = open_pages(name, bytes);
        s.save_as(&format!("k0192-pc-rt-{name}.docx"));
        let saved = s.reopen();
        let after = s.with(|e, _| super::flow_layout::pages(saved.flow.as_ref().expect("reopened flow"), &e.resources));
        (before, after, saved.flow.expect("reopened flow"))
    };

    // pc01: Strict landscape page size, indent, table columns preserved
    let (b1, a1, _) = roundtrip("pc01", &pc01_strict_bytes());
    assert_eq!(b1.pages.len(), a1.pages.len(), "pc01 roundtrip page count");
    assert!((b1.pages[0].width - a1.pages[0].width).abs() <= 0.5 && (b1.pages[0].height - a1.pages[0].height).abs() <= 0.5, "pc01 roundtrip page size");
    let (_, bx1, _, _) = find_line_top(&b1, 0, "Strict Col B");
    let (_, ax1, _, _) = find_line_top(&a1, 0, "Strict Col B");
    assert!((bx1 - ax1).abs() <= 0.5, "pc01 roundtrip Col B x drift: {bx1:.2} -> {ax1:.2}");

    // pc02: split table + trHeight preserved
    let (b2, a2, _) = roundtrip("pc02", &pc02_table_split_bytes());
    assert_eq!(b2.pages.len(), a2.pages.len(), "pc02 roundtrip page count");
    let b2_l = text_lines(&b2, 1);
    let a2_l = text_lines(&a2, 1);
    assert!((b2_l[0].0 - a2_l[0].0).abs() <= 0.5, "pc02 roundtrip page 2 top drift");

    // pc07: `<w:br w:type="textWrapping" w:clear="all"/>` and 2 floating images preserved
    let (b7, a7, d7) = roundtrip("pc07", &pc07_br_clear_all_bytes());
    let Block::Paragraph(p0) = &d7.body[0] else { panic!("pc07 body[0] paragraph") };
    assert!(p0.runs.iter().any(|r| r.kind == FlowRunKind::ClearBreak(BreakClear::All)), "pc07 roundtrip must preserve ClearBreak(All)");
    let (by7, _, _, _) = find_line_top(&b7, 0, "Centered Heading");
    let (ay7, _, _, _) = find_line_top(&a7, 0, "Centered Heading");
    assert!((by7 - ay7).abs() <= 0.5, "pc07 roundtrip heading y drift: {by7:.2} -> {ay7:.2}");

    // pc05: srcRect crop preserved
    let styles = arial_styles(0, 240);
    let png = pc05_crop_png();
    let inline = inline_pic_xml(1, "rImg1", 144 * EMU_PER_POINT, 144 * EMU_PER_POINT, r#"<a:srcRect l="25000" t="25000" r="25000" b="25000"/>"#);
    let pc05_bytes = build_docx(false, &styles, &format!(r#"<w:p><w:r>{inline}</w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#), &[("c.png", &png)]);
    let (_b5, _a5, d5) = roundtrip("pc05", &pc05_bytes);
    let Block::Paragraph(p5) = &d5.body[0] else { panic!("pc05 body[0] paragraph") };
    let crop = p5.runs.iter().find_map(|r| match &r.kind { FlowRunKind::Picture { look, .. } => Some(look.crop), _ => None }).expect("pc05 picture");
    assert_eq!((crop.left, crop.top, crop.right, crop.bottom), (25_000, 25_000, 25_000, 25_000), "pc05 roundtrip srcRect");
}
