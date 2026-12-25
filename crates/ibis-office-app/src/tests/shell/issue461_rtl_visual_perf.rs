// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #461 independent test suite (`tasks/doc/test-design/issue-461.md`, T01–T14, T20–T24).
//!
//! Uses only minimal synthetic OOXML fixtures built in memory — no external user
//! attachments are stored or referenced. All 19 UI/render scenarios run in `all()`.

use std::path::PathBuf;

use gpui_kit::*;
use ibis_doc_model::{Command, Fill, ShapeKind};
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

use crate::docx::ext::*;
use crate::docx::flow_layout::Item;
use crate::pptx::ext::*;
use crate::shell::scenario::{Scenario, find_item, scenario_dir, write_input};

/// All #461 UI/render scenarios (`T01`–`T14`, `T20`–`T24`).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue461_t01_docx_arabic_joins_across_split_runs", t01_docx_arabic_joins_across_split_runs as fn()),
        ("shell::issue461_t02_docx_arabic_joins_across_identical_runs_and_words", t02_docx_arabic_joins_across_identical_runs_and_words),
        ("shell::issue461_t03_docx_single_run_arabic_guard", t03_docx_single_run_arabic_guard),
        ("shell::issue461_t04_pptx_zwnj_zero_width_in_persian", t04_pptx_zwnj_zero_width_in_persian),
        ("shell::issue461_t05_pptx_rtl_mixed_english_non_overlap_guard", t05_pptx_rtl_mixed_english_non_overlap_guard),
        ("shell::issue461_t06_pptx_round2diagrect_picture_stroke_follows_geometry", t06_pptx_round2diagrect_picture_stroke_follows_geometry),
        ("shell::issue461_t07_pptx_ellipse_and_snip_picture_stroke_follows_geometry", t07_pptx_ellipse_and_snip_picture_stroke_follows_geometry),
        ("shell::issue461_t08_pptx_rect_picture_stroke_guard", t08_pptx_rect_picture_stroke_guard),
        ("shell::issue461_t09_pptx_rotated_round2diagrect_picture_stroke_guard", t09_pptx_rotated_round2diagrect_picture_stroke_guard),
        ("shell::issue461_t10_pptx_fade_transition_caches_old_slide_across_frames", t10_pptx_fade_transition_caches_old_slide_across_frames),
        ("shell::issue461_t11_pptx_spin_transition_caches_old_slide_across_frames", t11_pptx_spin_transition_caches_old_slide_across_frames),
        ("shell::issue461_t12_pptx_fade_through_black_and_cut_guard", t12_pptx_fade_through_black_and_cut_guard),
        ("shell::issue461_t13_pptx_slide_edit_invalidates_transition_cache_guard", t13_pptx_slide_edit_invalidates_transition_cache_guard),
        ("shell::issue461_t14_pptx_empty_transition_p14_dur_parses_guard", t14_pptx_empty_transition_p14_dur_parses_guard),
        ("shell::issue461_t20_pptx_thumbnail_delete_and_backspace_keys_delete_slide", t20_pptx_thumbnail_delete_and_backspace_keys_delete_slide),
        ("shell::issue461_t21_pptx_delete_slide_menu_and_cut_guard", t21_pptx_delete_slide_menu_and_cut_guard),
        ("shell::issue461_t22_pptx_canvas_shape_delete_does_not_delete_slide_guard", t22_pptx_canvas_shape_delete_does_not_delete_slide_guard),
        ("shell::issue461_t23_docx_wordart_zero_glow_does_not_paint_blur_shadow", t23_docx_wordart_zero_glow_does_not_paint_blur_shadow),
        ("shell::issue461_t24_docx_wordart_positive_glow_guard", t24_docx_wordart_positive_glow_guard),
    ]
}

// ---------------------------------------------------------------------------
// Synthetic OOXML fixture builders (in memory -> scenario_dir temp file)
// ---------------------------------------------------------------------------

/// Minimal valid 1x1 blue PNG for synthetic picture slides.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60, 0x60, 0xF8, 0x0F,
    0x00, 0x01, 0x04, 0x01, 0x00, 0x5B, 0x9F, 0x4B, 0x5A, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn zip_part(zw: &mut ZipWriter, name: &str, bytes: &[u8]) {
    zw.add(name, EntryMeta::new(), bytes).unwrap();
}

fn write_temp_fixture(tag: &str, filename: &str, bytes: &[u8]) -> PathBuf {
    let dir = scenario_dir(tag);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(filename);
    write_input(&path, bytes).unwrap();
    path
}

fn open_synthetic(tag: &str, filename: &str, bytes: &[u8]) -> Scenario {
    let path = write_temp_fixture(tag, filename, bytes);
    let mut s = Scenario::open(path.to_str().expect("utf8 path"));
    s.size(1280., 800.);
    s
}

fn record_paints(s: &mut Scenario) -> Vec<PaintRecord> {
    s.update(|_, window, _| {
        window.record_paints();
        window.refresh();
    });
    s.update_without_settle(|_, window, _| window.take_recorded_paints().unwrap_or_default())
}

fn build_minimal_docx(body_xml: &str) -> Vec<u8> {
    let mut zw = ZipWriter::new();
    zip_part(
        &mut zw,
        "[Content_Types].xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#,
    );
    zip_part(
        &mut zw,
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
    );
    zip_part(
        &mut zw,
        "word/_rels/document.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
    );
    zip_part(
        &mut zw,
        "word/styles.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:rPr>
      <w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/>
      <w:sz w:val="24"/><w:szCs w:val="24"/>
    </w:rPr>
  </w:style>
</w:styles>"#,
    );
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">
  <w:body>
    {body_xml}
    <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
  </w:body>
</w:document>"#
    );
    zip_part(&mut zw, "word/document.xml", doc.as_bytes());
    zw.finish().unwrap()
}

/// Builds a synthetic `.pptx` with `slides` (each tuple is `(slide_xml_body, extra_rels_xml, transition_xml)`).
fn build_minimal_pptx(slides: &[(&str, &str, &str)], include_png: bool) -> Vec<u8> {
    let mut zw = ZipWriter::new();
    let mut overrides = String::from(
        r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
    );
    let mut sld_id_lst = String::new();
    let mut pres_rels = String::from(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
    );
    for idx in 1..=slides.len() {
        overrides.push_str(&format!(
            r#"
  <Override PartName="/ppt/slides/slide{idx}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        ));
        let rid = idx + 2;
        let sid = 255 + idx;
        sld_id_lst.push_str(&format!(r#"<p:sldId id="{sid}" r:id="rId{rid}"/>"#));
        pres_rels.push_str(&format!(
            r#"
  <Relationship Id="rId{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{idx}.xml"/>"#
        ));
    }

    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  {overrides}
</Types>"#
    );
    zip_part(&mut zw, "[Content_Types].xml", ct.as_bytes());
    zip_part(
        &mut zw,
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#,
    );
    let pres = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
  <p:sldIdLst>{sld_id_lst}</p:sldIdLst>
  <p:sldSz cx="9144000" cy="6858000"/>
  <p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>"#
    );
    zip_part(&mut zw, "ppt/presentation.xml", pres.as_bytes());
    zip_part(
        &mut zw,
        "ppt/_rels/presentation.xml.rels",
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  {pres_rels}
</Relationships>"#
        )
        .as_bytes(),
    );
    zip_part(
        &mut zw,
        "ppt/theme/theme1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office">
  <a:themeElements>
    <a:clrScheme name="Office">
      <a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2>
      <a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2>
      <a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4>
      <a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="Office">
      <a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface="Arial"/></a:majorFont>
      <a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface="Arial"/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Office">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#,
    );
    zip_part(
        &mut zw,
        "ppt/slideMasters/slideMaster1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"#,
    );
    zip_part(
        &mut zw,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#,
    );
    zip_part(
        &mut zw,
        "ppt/slideLayouts/slideLayout1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
</p:sldLayout>"#,
    );
    zip_part(
        &mut zw,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#,
    );
    if include_png {
        zip_part(&mut zw, "ppt/media/image1.png", TINY_PNG);
    }
    for (i, (body, extra_rels, transition)) in slides.iter().enumerate() {
        let idx = i + 1;
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
       xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main">
  <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="101820"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{body}</p:spTree>
  </p:cSld>
  {transition}
</p:sld>"#
        );
        zip_part(&mut zw, &format!("ppt/slides/slide{idx}.xml"), xml.as_bytes());
        let rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  {extra_rels}
</Relationships>"#
        );
        zip_part(&mut zw, &format!("ppt/slides/_rels/slide{idx}.xml.rels"), rels.as_bytes());
    }
    zw.finish().unwrap()
}

fn docx_text_items(s: &mut Scenario) -> Vec<(f32, f32, String)> {
    s.with(|e, _| {
        let layout = crate::docx::flow_layout::pages(e.flow().expect("flow document"), &e.resources);
        layout
            .pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|item| match item {
                Item::Text { x, y, text, .. } | Item::Scaled { x, y, text, .. } => Some((*x, *y, text.to_string())),
                _ => None,
            })
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Item A: RTL (Dari / Persian) cursive joining & ZWNJ
// ---------------------------------------------------------------------------

/// T01: DOCX Persian `یک` split across two `<w:r>` runs with identical Arial font
/// (`w:hint="cs"` on `ی`, `w:hint="eastAsia"` on `ک` — exact pattern of EIGRP/OSPF/Proposal.docx)
/// must be shaped as a single joined Arabic/Persian run rather than isolated `ی` + `ک`.
fn t01_docx_arabic_joins_across_split_runs() {
    let body = r#"
    <w:p><w:pPr><w:bidi/></w:pPr>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/></w:rPr><w:t>یک</w:t></w:r>
    </w:p>
    <w:p><w:pPr><w:bidi/></w:pPr>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:hint="cs"/><w:rtl/></w:rPr><w:t>ی</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:hint="eastAsia"/><w:rtl/></w:rPr><w:t>ک</w:t></w:r>
    </w:p>"#;
    let mut s = open_synthetic("issue461_t01", "split_yek.docx", &build_minimal_docx(body));
    let items = docx_text_items(&mut s);
    let mut ys: Vec<f32> = items.iter().map(|(_, y, _)| *y).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    assert_eq!(ys.len(), 2, "expected 2 lines (single-run vs split-run), items={items:?}");

    let p1_runs: Vec<&str> = items.iter().filter(|(_, y, _)| (*y - ys[0]).abs() < 1.0).map(|(_, _, t)| t.as_str()).collect();
    let p2_runs: Vec<&str> = items.iter().filter(|(_, y, _)| (*y - ys[1]).abs() < 1.0).map(|(_, _, t)| t.as_str()).collect();
    assert_eq!(p1_runs.len(), 1, "baseline single-run یک should emit 1 joined Item::Text: {p1_runs:?}");
    assert_eq!(
        p2_runs.len(),
        1,
        "split-run ی + ک with identical Arial font must join into 1 shaped Item::Text (not isolated ی‌ک): p1={p1_runs:?}, p2={p2_runs:?}"
    );
    assert_eq!(p2_runs[0], p1_runs[0], "split-run text item must match single-run یک");
}

/// T02: Multi-word Persian sentence with `ی` split into separate identical-`rPr` runs
/// (`OSPFیک` + `مسیرها` + `پیدا` — exact pattern of `OSPF.docx` P2) must join every Persian word.
fn t02_docx_arabic_joins_across_identical_runs_and_words() {
    let body = r#"
    <w:p><w:pPr><w:bidi/></w:pPr>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/></w:rPr><w:t>OSPF</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/></w:rPr><w:t>ی</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/></w:rPr><w:t>ک</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/></w:rPr><w:t xml:space="preserve"> مس</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:hint="cs"/><w:rtl/></w:rPr><w:t>ی</w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:hint="eastAsia"/><w:rtl/></w:rPr><w:t>رها</w:t></w:r>
    </w:p>"#;
    let mut s = open_synthetic("issue461_t02", "ospf_split.docx", &build_minimal_docx(body));
    let items = docx_text_items(&mut s);
    let isolated_ye = items.iter().filter(|(_, _, t)| t.trim() == "ی").count();
    assert_eq!(
        isolated_ye, 0,
        "no split Persian word should emit an isolated single-letter 'ی' Item::Text: {items:?}"
    );
    let joined_masirha = items.iter().any(|(_, _, t)| t.contains("مسیرها"));
    assert!(joined_masirha, "split 'مس'+'ی'+'رها' must join into 'مسیرها' in one shaped run: {items:?}");
}

/// T03 (Guard): Single-run DOCX Persian `یک` + mixed English `IGP` remains joined and non-overlapping.
fn t03_docx_single_run_arabic_guard() {
    let body = r#"
    <w:p><w:pPr><w:bidi/></w:pPr>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/></w:rPr><w:t>یک پروتوکول </w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/></w:rPr><w:t>IGP</w:t></w:r>
    </w:p>"#;
    let mut s = open_synthetic("issue461_t03", "single_run_rtl.docx", &build_minimal_docx(body));
    let items = docx_text_items(&mut s);
    assert!(items.iter().any(|(_, _, t)| t.contains("یک")), "single-run یک must remain intact: {items:?}");
    assert!(items.iter().any(|(_, _, t)| t.contains("IGP")), "mixed LTR token IGP must be emitted: {items:?}");
}

/// T04: PPTX Persian ZWNJ (`U+200C`, e.g. `می‌تواند`, `سخت‌افزار` on AAA Slide 4) must NOT
/// introduce a space-like horizontal gap; its painted width must stay close to `میتواند`
/// rather than inflating toward `می تواند` (with ASCII space).
fn t04_pptx_zwnj_zero_width_in_persian() {
    let slide_body = r#"
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="ZwnjTest"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="457200" y="457200"/><a:ext cx="8229600" cy="5486400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
      <p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>
        <a:p><a:pPr algn="r" rtl="1"/><a:r><a:rPr lang="fa-IR" sz="3200"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>میتواند</a:t></a:r></a:p>
        <a:p><a:pPr algn="r" rtl="1"/><a:r><a:rPr lang="fa-IR" sz="3200"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>می&#x200C;تواند</a:t></a:r></a:p>
        <a:p><a:pPr algn="r" rtl="1"/><a:r><a:rPr lang="fa-IR" sz="3200"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>می تواند</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>"#;
    let mut s = open_synthetic("issue461_t04", "pptx_zwnj.pptx", &build_minimal_pptx(&[(slide_body, "", "")], false));
    let paints = record_paints(&mut s);

    // Collect large slide glyphs (font_size >= 16px, ignoring UI chrome/thumbnails).
    let mut glyphs: Vec<(f32, f32, f32)> = paints
        .iter()
        .filter_map(|r| match r {
            PaintRecord::Glyph { origin, font_size, .. } if f32::from(*font_size) >= 16.0 => {
                Some((f32::from(origin.x), f32::from(origin.y), f32::from(*font_size)))
            }
            _ => None,
        })
        .collect();
    glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
    // Group into 3 visual lines by baseline y.
    let mut lines: Vec<Vec<(f32, f32)>> = Vec::new();
    for (x, y, sz) in glyphs {
        if let Some(last) = lines.last_mut()
            && (last[0].1 - y).abs() < sz * 0.5
        {
            last.push((x, y));
        } else {
            lines.push(vec![(x, y)]);
        }
    }
    assert_eq!(lines.len(), 3, "expected 3 Persian test lines on slide, got {} lines", lines.len());

    let span = |line: &[(f32, f32)]| -> f32 {
        let min_x = line.iter().map(|g| g.0).fold(f32::MAX, f32::min);
        let max_x = line.iter().map(|g| g.0).fold(f32::MIN, f32::max);
        max_x - min_x
    };
    let w_joined = span(&lines[0]);
    let w_zwnj = span(&lines[1]);
    let w_space = span(&lines[2]);
    // Also check max adjacent glyph gap on each line: ZWNJ must not create a space-wide gap.
    let max_gap = |line: &[(f32, f32)]| -> f32 {
        let mut xs: Vec<f32> = line.iter().map(|g| g.0).collect();
        xs.sort_by(f32::total_cmp);
        xs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max)
    };
    let gap_joined = max_gap(&lines[0]);
    let gap_zwnj = max_gap(&lines[1]);
    let gap_space = max_gap(&lines[2]);
    assert!(
        w_space > w_joined + 2.0,
        "sanity: ASCII space line ({w_space:.1}) must be wider than joined ({w_joined:.1})"
    );
    // ZWNJ should be noticeably tighter than an ASCII space (must not add >= 65% of a space gap).
    assert!(
        gap_zwnj < gap_space * 0.85 || (w_zwnj - w_joined) < (w_space - w_joined) * 0.65,
        "U+200C ZWNJ rendered with a space-like gap: span(joined={w_joined:.1}, zwnj={w_zwnj:.1}, space={w_space:.1}), max_gap(joined={gap_joined:.1}, zwnj={gap_zwnj:.1}, space={gap_space:.1})"
    );
}

/// T05 (Guard — K0129): Multi-line Dari/Persian RTL + mixed English `(Hardware-based Authorization)`
/// stays inside the slide text box with non-overlapping baselines (regression guard for 0.8.12 Slide 4 explosion).
fn t05_pptx_rtl_mixed_english_non_overlap_guard() {
    let slide_body = r#"
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="RtlMixed"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="457200" y="914400"/><a:ext cx="8229600" cy="4572000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
      <p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>
        <a:p><a:pPr algn="r" rtl="1"/>
          <a:r><a:rPr lang="en-US" sz="2000"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Authorization</a:t></a:r>
          <a:r><a:rPr lang="fa-IR" sz="2000"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t> به این معناست که چه کسی به چه چیزی در شبکه دسترسی داشته باشد.</a:t></a:r>
        </a:p>
        <a:p><a:pPr algn="r" rtl="1"/>
          <a:r><a:rPr lang="fa-IR" sz="2000"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>مجوزدهی بر مبنای سخت افزار (</a:t></a:r>
          <a:r><a:rPr lang="en-US" sz="2000"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Hardware-based Authorization</a:t></a:r>
          <a:r><a:rPr lang="fa-IR" sz="2000"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>): در این روش کنترل دسترسی انجام میشود.</a:t></a:r>
        </a:p>
      </p:txBody>
    </p:sp>"#;
    let mut s = open_synthetic("issue461_t05", "pptx_rtl_guard.pptx", &build_minimal_pptx(&[(slide_body, "", "")], false));
    let paints = record_paints(&mut s);
    let slide_glyphs: Vec<(f32, f32, f32)> = paints
        .iter()
        .filter_map(|r| match r {
            PaintRecord::Glyph { origin, font_size, .. } if f32::from(*font_size) >= 12.0 && f32::from(origin.y) > 120.0 => {
                Some((f32::from(origin.x), f32::from(origin.y), f32::from(*font_size)))
            }
            _ => None,
        })
        .collect();
    assert!(slide_glyphs.len() > 20, "expected Persian+English slide glyphs, got {}", slide_glyphs.len());
    let mut baselines: Vec<f32> = slide_glyphs.iter().map(|g| g.1).collect();
    baselines.sort_by(f32::total_cmp);
    baselines.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    assert!(baselines.len() >= 2, "expected at least 2 distinct lines, got {baselines:?}");
    let min_font = slide_glyphs.iter().map(|g| g.2).fold(f32::MAX, f32::min);
    for pair in baselines.windows(2) {
        assert!(
            pair[1] - pair[0] >= min_font * 0.8,
            "adjacent RTL baselines overlapped: {:.1} vs {:.1} (font_size={min_font:.1})",
            pair[0],
            pair[1]
        );
    }
}

// ---------------------------------------------------------------------------
// Item B: PPTX picture with non-Rect `prstGeom` + `<a:ln>` border
// ---------------------------------------------------------------------------

fn picture_slide_xml(prst: &str, av_lst: &str, rot_attr: &str, border_hex: &str, border_w: i64) -> String {
    format!(
        r#"<p:pic>
      <p:nvPicPr><p:cNvPr id="5" name="Picture 5"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr>
        <a:xfrm{rot_attr}><a:off x="1828800" y="1371600"/><a:ext cx="4572000" cy="3657600"/></a:xfrm>
        <a:prstGeom prst="{prst}"><a:avLst>{av_lst}</a:avLst></a:prstGeom>
        <a:ln w="{border_w}" cap="sq"><a:solidFill><a:srgbClr val="{border_hex}"/></a:solidFill></a:ln>
      </p:spPr>
    </p:pic>"#
    )
}

const PIC_REL: &str = r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/>"#;

fn is_bright_magenta_stroke(c: Hsla) -> bool {
    let rgb = c.to_rgb();
    rgb.a > 0.9 && rgb.r > 0.85 && rgb.g < 0.15 && rgb.b > 0.85
}

fn count_magenta_quad_and_path_borders(paints: &[PaintRecord]) -> (usize, usize) {
    let mut sharp_quads = 0usize;
    let mut stroked_paths = 0usize;
    for r in paints {
        match r {
            PaintRecord::Quad { background, border_color, border_widths, corner_radii, bounds, .. }
                if f32::from(bounds.size.width).max(f32::from(bounds.size.height)) > 80.0
                    && f32::from(corner_radii.top_left) < 0.5
                    && (background.as_solid().is_some_and(is_bright_magenta_stroke)
                        || (f32::from(border_widths.top) > 1.0 && is_bright_magenta_stroke(*border_color))) =>
            {
                sharp_quads += 1;
            }
            PaintRecord::Path { color, .. }
                if color.as_solid().is_some_and(is_bright_magenta_stroke) =>
            {
                stroked_paths += 1;
            }
            _ => {}
        }
    }
    (sharp_quads, stroked_paths)
}

/// T06: Unturned picture with `prst="round2DiagRect"` (`adj1=16667, adj2=0`, exact `AAA.Network.Security.pptx`
/// Slide 8 Picture 5) + thick `<a:ln>` border MUST stroke the `round2DiagRect` geometry path rather than
/// drawing a sharp-cornered rectangular `PaintRecord::Quad`.
fn t06_pptx_round2diagrect_picture_stroke_follows_geometry() {
    let body = picture_slide_xml(
        "round2DiagRect",
        r#"<a:gd name="adj1" fmla="val 16667"/><a:gd name="adj2" fmla="val 0"/>"#,
        "",
        "FF00FF",
        88900,
    );
    let mut s = open_synthetic("issue461_t06", "pic_round2diag.pptx", &build_minimal_pptx(&[(&body, PIC_REL, "")], true));
    let paints = record_paints(&mut s);
    let (sharp_quads, stroked_paths) = count_magenta_quad_and_path_borders(&paints);
    assert_eq!(
        sharp_quads, 0,
        "unturned round2DiagRect picture must NOT draw a sharp rectangular Quad border (sharp_quads={sharp_quads}, stroked_paths={stroked_paths})"
    );
    assert!(
        stroked_paths >= 1,
        "unturned round2DiagRect picture must stroke its geometry outline as a Path (sharp_quads={sharp_quads}, stroked_paths={stroked_paths})"
    );
}

/// T07: Unturned pictures with `prst="ellipse"` and `prst="snip2DiagRect"` + `<a:ln>` border
/// must likewise stroke their custom geometry outline rather than a sharp rectangle.
fn t07_pptx_ellipse_and_snip_picture_stroke_follows_geometry() {
    for (tag, prst, av) in [
        ("issue461_t07_ellipse", "ellipse", ""),
        ("issue461_t07_snip", "snip2DiagRect", r#"<a:gd name="adj1" fmla="val 20000"/><a:gd name="adj2" fmla="val 0"/>"#),
    ] {
        let body = picture_slide_xml(prst, av, "", "FF00FF", 88900);
        let mut s = open_synthetic(tag, &format!("pic_{prst}.pptx"), &build_minimal_pptx(&[(&body, PIC_REL, "")], true));
        let paints = record_paints(&mut s);
        let (sharp_quads, stroked_paths) = count_magenta_quad_and_path_borders(&paints);
        assert_eq!(
            sharp_quads, 0,
            "unturned {prst} picture must NOT draw a sharp rectangular Quad border (sharp_quads={sharp_quads}, stroked_paths={stroked_paths})"
        );
        assert!(
            stroked_paths >= 1,
            "unturned {prst} picture must stroke its geometry Path (sharp_quads={sharp_quads}, stroked_paths={stroked_paths})"
        );
    }
}

/// T08 (Guard): Unturned plain `prst="rect"` picture + solid `<a:ln>` border keeps drawing its border.
fn t08_pptx_rect_picture_stroke_guard() {
    let body = picture_slide_xml("rect", "", "", "FF00FF", 88900);
    let mut s = open_synthetic("issue461_t08", "pic_rect.pptx", &build_minimal_pptx(&[(&body, PIC_REL, "")], true));
    let paints = record_paints(&mut s);
    let (sharp_quads, stroked_paths) = count_magenta_quad_and_path_borders(&paints);
    assert!(
        sharp_quads + stroked_paths >= 1,
        "plain rect picture with <a:ln> must paint its border (sharp_quads={sharp_quads}, stroked_paths={stroked_paths})"
    );
}

/// T09 (Guard): Rotated (`18°`) `round2DiagRect` picture + `<a:ln>` border already strokes `geometry_outlines`.
fn t09_pptx_rotated_round2diagrect_picture_stroke_guard() {
    let body = picture_slide_xml(
        "round2DiagRect",
        r#"<a:gd name="adj1" fmla="val 16667"/><a:gd name="adj2" fmla="val 0"/>"#,
        r#" rot="1080000""#,
        "FF00FF",
        88900,
    );
    let mut s = open_synthetic("issue461_t09", "pic_rot_round2diag.pptx", &build_minimal_pptx(&[(&body, PIC_REL, "")], true));
    let paints = record_paints(&mut s);
    let (sharp_quads, stroked_paths) = count_magenta_quad_and_path_borders(&paints);
    assert_eq!(sharp_quads, 0, "rotated round2DiagRect picture must not paint a sharp Quad border");
    assert!(stroked_paths >= 1, "rotated round2DiagRect picture must stroke geometry Path");
}

// ---------------------------------------------------------------------------
// Item C: PPTX heavy transition caching (`TransitionPlan::Fade` / `Spin`)
// ---------------------------------------------------------------------------

fn build_heavy_gradient_slide(seed_hex_a: &str, seed_hex_b: &str) -> String {
    let mut body = String::new();
    for i in 0..36 {
        let col = i % 6;
        let row = i / 6;
        let x = 300_000 + col * 1_400_000;
        let y = 300_000 + row * 1_000_000;
        body.push_str(&format!(
            r#"<p:sp>
      <p:nvSpPr><p:cNvPr id="{}" name="Grad{i}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
      <p:spPr>
        <a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="1200000" cy="800000"/></a:xfrm>
        <a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>
        <a:gradFill><a:gsLst>
          <a:gs pos="0"><a:srgbClr val="{seed_hex_a}"/></a:gs>
          <a:gs pos="100000"><a:srgbClr val="{seed_hex_b}"/></a:gs>
        </a:gsLst><a:lin ang="2700000" scaled="1"/></a:gradFill>
        <a:effectLst><a:outerShdw blurRad="57240" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="45000"/></a:srgbClr></a:outerShdw></a:effectLst>
      </p:spPr>
    </p:sp>"#,
            i + 10
        ));
    }
    body
}

fn measure_cached_transition_frame_paths(tag: &str, transition_xml: &str) -> (usize, usize) {
    let s1 = build_heavy_gradient_slide("2255AA", "88BBFF");
    let s2 = build_heavy_gradient_slide("AA3322", "FFBB88");
    let bytes = build_minimal_pptx(&[(&s1, "", ""), (&s2, "", transition_xml)], false);
    let mut s = open_synthetic(tag, "heavy_trans.pptx", &bytes);
    let in_place = s.update(|_, w, _| w.offscreens_painted_in_place());
    assert!(!in_place, "headless Scenario must support offscreen textures");

    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    // Advance from slide 1 -> slide 2 (starts transition).
    s.key("space");
    // Frame 1 at t=200ms warms up the cached slide offscreen textures and presents to the renderer
    // so `needs_present` is cleared (matching a real display frame and `issue324_retained.rs`).
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.transition_at = Some(200.0);
        }
        cx.notify();
    });
    s.render_frame();

    // Frame 2 & 3 at t=400ms, 700ms (mid-transition for spd="slow" = 1000ms) must reuse cached
    // offscreens for BOTH old and new slides instead of repainting 36 gradients + 36 shadows directly.
    // Note: in `GpuiMode::test()`, `cx.notify()` inside `update_without_settle` triggers `App::flush_effects()`
    // which performs the single frame draw immediately while `needs_present` is still false.
    let mut path_counts = Vec::new();
    for ms in [400.0f32, 700.0f32] {
        s.update_without_settle(|e, window, cx| {
            if let Some(show) = e.slideshow_mut() {
                show.transition_at = Some(ms);
            }
            window.record_paints();
            cx.notify();
        });
        let paints = s.update_without_settle(|_, window, _| {
            let _ = window.render_to_image();
            window.take_recorded_paints().unwrap_or_default()
        });
        let paths = paints.iter().filter(|r| matches!(r, PaintRecord::Path { .. })).count();
        path_counts.push(paths);
    }
    s.key("escape");
    s.settle();
    (path_counts[0], path_counts[1])
}

/// T10: During `TransitionPlan::Fade` (plain fade, `wireless_.pptx`), cached frames after the initial
/// warm-up must NOT repaint `old` slide's 36 gradient shapes directly (hundreds of `PaintRecord::Path`s).
fn t10_pptx_fade_transition_caches_old_slide_across_frames() {
    let (p1, p2) = measure_cached_transition_frame_paths(
        "issue461_t10",
        r#"<p:transition spd="slow"><p:fade/></p:transition>"#,
    );
    assert!(
        p1 <= 10 && p2 <= 10,
        "Fade transition must cache old slide in offscreen texture across animation frames; repainted {p1} and {p2} Path primitives on frames 2 & 3"
    );
}

/// T11: During `TransitionPlan::Spin` (`newsflash`), cached frames after warm-up must likewise
/// reuse an offscreen texture for `old` slide instead of calling `page(old)` uncached on every frame.
fn t11_pptx_spin_transition_caches_old_slide_across_frames() {
    let (p1, p2) = measure_cached_transition_frame_paths(
        "issue461_t11",
        r#"<p:transition spd="slow"><p:newsflash/></p:transition>"#,
    );
    assert!(
        p1 <= 10 && p2 <= 10,
        "Spin/newsflash transition must cache old slide in offscreen texture; repainted {p1} and {p2} Path primitives on frames 2 & 3"
    );
}

/// T12 (Guard): `Fade { through_black: true }` and instant slide advance reach Slide 2 cleanly.
fn t12_pptx_fade_through_black_and_cut_guard() {
    let s1 = build_heavy_gradient_slide("114488", "4488CC");
    let s2 = build_heavy_gradient_slide("884411", "CC8844");
    let bytes = build_minimal_pptx(
        &[
            (&s1, "", ""),
            (&s2, "", r#"<p:transition spd="med"><p:fade thruBlk="1"/></p:transition>"#),
        ],
        false,
    );
    let mut s = open_synthetic("issue461_t12", "fade_black.pptx", &bytes);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    s.key("space");
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.transition_at = Some(500.0);
        }
        cx.notify();
    });
    s.settle();
    assert_eq!(
        s.with(|e, _| e.presentation().slide_index(e.current_slide)),
        Some(1),
        "slideshow should be on slide 2"
    );
    s.key("escape");
    s.settle();
}

/// T13 (Guard): Editing a slide increments `change_serial()` so offscreen transition caches stay coherent.
fn t13_pptx_slide_edit_invalidates_transition_cache_guard() {
    let bytes = build_minimal_pptx(&[("", "", ""), ("", "", r#"<p:transition spd="med"><p:fade/></p:transition>"#)], false);
    let mut s = open_synthetic("issue461_t13", "cache_inval.pptx", &bytes);
    let serial_before = s.with(|e, _| e.document.change_serial());
    let slide1 = s.with(|e, _| e.presentation().slides[0].id);
    s.update(|e, _, cx| {
        e.run(
            vec![Command::SetBackground {
                slide: slide1,
                fill: Fill::Solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb::from_rgb(20, 120, 40))),
            }],
            cx,
        );
    });
    let serial_after = s.with(|e, _| e.document.change_serial());
    assert!(serial_after > serial_before, "slide edit must bump change_serial() to invalidate offscreen caches");
}

/// T14 (Guard): Empty `<p:transition spd="slow" p14:dur="2000"/>` (32 slides of `wireless_.pptx`)
/// opens and advances in slideshow without crashing or hanging.
fn t14_pptx_empty_transition_p14_dur_parses_guard() {
    let bytes = build_minimal_pptx(
        &[
            ("", "", ""),
            ("", "", r#"<p:transition spd="slow" p14:dur="2000"/>"#),
        ],
        false,
    );
    let mut s = open_synthetic("issue461_t14", "empty_trans.pptx", &bytes);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    s.key("space");
    s.settle();
    assert_eq!(
        s.with(|e, _| e.presentation().slide_index(e.current_slide)),
        Some(1),
        "slideshow must advance across empty p14:dur transition"
    );
    s.key("escape");
    s.settle();
}

// ---------------------------------------------------------------------------
// Item D2: PPTX slide delete UX (thumbnail Delete/Backspace key, menu, Cut)
// ---------------------------------------------------------------------------

fn three_slide_deck_with_shape() -> Vec<u8> {
    let shape = r#"<p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Box1"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="914400" y="914400"/><a:ext cx="1828800" cy="1371600"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="4488CC"/></a:solidFill></p:spPr>
    </p:sp>"#;
    build_minimal_pptx(&[(shape, "", ""), ("", "", ""), ("", "", "")], false)
}

/// T20: When the slide thumbnail list (`list_focus`) is focused in PPTX, pressing `Delete`
/// and `Backspace` must delete the currently selected slide (3 -> 2 -> 1) and refuse to delete
/// the last remaining slide (1 -> 1).
fn t20_pptx_thumbnail_delete_and_backspace_keys_delete_slide() {
    let mut s = open_synthetic("issue461_t20", "thumb_del.pptx", &three_slide_deck_with_shape());
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 3);

    // Focus the slide thumbnail pane and select Slide 2.
    s.update(|e, w, cx| {
        let s2 = e.presentation().slides[1].id;
        e.set_current_slide(s2);
        e.list_focus.focus(w, cx);
        cx.notify();
    });
    s.key("delete");
    assert_eq!(
        s.with(|e, _| e.presentation().slides.len()),
        2,
        "pressing Delete while slide thumbnail list is focused must delete the selected slide"
    );

    // Focus thumbnail pane again and press Backspace -> 2 -> 1.
    s.update(|e, w, cx| e.list_focus.focus(w, cx));
    s.key("backspace");
    assert_eq!(
        s.with(|e, _| e.presentation().slides.len()),
        1,
        "pressing Backspace while slide thumbnail list is focused must delete the selected slide"
    );

    // Last slide must never be deleted.
    s.update(|e, w, cx| e.list_focus.focus(w, cx));
    s.key("delete");
    assert_eq!(
        s.with(|e, _| e.presentation().slides.len()),
        1,
        "last remaining slide must not be deleted"
    );
}

/// T21 (Guard): `pptx.delete-slide` menu item, thumbnail context menu entry, and Cmd/Ctrl+X cut
/// all delete a slide; when 1 slide remains, `pptx.delete-slide` is disabled.
fn t21_pptx_delete_slide_menu_and_cut_guard() {
    let mut s = open_synthetic("issue461_t21", "menu_del.pptx", &three_slide_deck_with_shape());
    let entries = s.with(|e, _| e.slide_context_menu_entries());
    assert!(find_item(&entries, "pptx.delete-slide").is_some(), "thumbnail context menu must expose pptx.delete-slide");

    // Delete via Edit > Slide > Delete Slide menu command (3 -> 2).
    s.menu("pptx.delete-slide");
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 2);

    // Cut via thumbnail Ctrl+X / Cmd+X (2 -> 1).
    s.update(|e, w, cx| e.list_focus.focus(w, cx));
    s.key(if cfg!(target_os = "macos") { "cmd-x" } else { "ctrl-x" });
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1);

    // On 1-slide deck, delete-slide entry must be disabled.
    let entries_one = s.with(|e, _| e.slide_context_menu_entries());
    let del_item = find_item(&entries_one, "pptx.delete-slide").expect("pptx.delete-slide present");
    assert!(del_item.disabled, "pptx.delete-slide must be disabled when only 1 slide remains");
}

/// T22 (Guard): Selecting a shape on the canvas and pressing `Delete` deletes ONLY the shape,
/// never the slide itself.
fn t22_pptx_canvas_shape_delete_does_not_delete_slide_guard() {
    let mut s = open_synthetic("issue461_t22", "shape_del.pptx", &three_slide_deck_with_shape());
    let shape_id = s.with(|e, _| e.presentation().slides[0].shapes[0].id);
    s.update(|e, _, cx| {
        e.set_selection(vec![shape_id]);
        cx.notify();
    });
    s.key("delete");
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 3, "deleting a selected shape must not delete the slide");
    assert!(s.with(|e, _| e.presentation().slides[0].shapes.is_empty()), "selected shape must be deleted");
}

// ---------------------------------------------------------------------------
// Item E: DOCX end-of-document WordArt `<w14:glow w14:rad="0">` & effect perf
// ---------------------------------------------------------------------------

fn wordart_docx(glow_rad: i64) -> Vec<u8> {
    let body = format!(
        r#"<w:p>
      <w:r>
        <w:rPr>
          <w:rFonts w:ascii="Arial" w:hAnsi="Arial"/>
          <w:sz w:val="144"/><w:szCs w:val="144"/>
          <w14:glow w14:rad="{glow_rad}"><w14:srgbClr w14:val="FF6600"/></w14:glow>
          <w14:textFill>
            <w14:gradFill>
              <w14:gsLst>
                <w14:gs w14:pos="0"><w14:srgbClr w14:val="00AAFF"/></w14:gs>
                <w14:gs w14:pos="50000"><w14:srgbClr w14:val="0044AA"/></w14:gs>
                <w14:gs w14:pos="100000"><w14:srgbClr w14:val="001144"/></w14:gs>
              </w14:gsLst>
              <w14:path w14:path="circle"><w14:fillToRect w14:l="50000" w14:t="50000" w14:r="50000" w14:b="50000"/></w14:path>
            </w14:gradFill>
          </w14:textFill>
          <w14:reflection w14:blurRad="63500" w14:stA="50000" w14:endPos="50000" w14:dist="0" w14:dir="5400000" w14:sy="-100000" w14:algn="bl"/>
        </w:rPr>
        <w:t>Me</w:t>
      </w:r>
    </w:p>"#
    );
    build_minimal_docx(&body)
}

fn wordart_glow_radii(s: &mut Scenario) -> Vec<i64> {
    s.with(|e, _| {
        let layout = crate::docx::flow_layout::pages(e.flow().expect("flow document"), &e.resources);
        layout
            .pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|item| match item {
                Item::Shape { shape, .. } => match &shape.kind {
                    ShapeKind::Auto(auto) => auto.glow.map(|(_, rad)| rad),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    })
}

fn plain_docx_chrome_image_count() -> usize {
    let mut s = open_synthetic(
        "issue461_t23_baseline",
        "plain_baseline.docx",
        &build_minimal_docx("<w:p><w:r><w:t>Me</w:t></w:r></w:p>"),
    );
    record_paints(&mut s).iter().filter(|r| matches!(r, PaintRecord::Image { .. })).count()
}

/// T23: WordArt with `<w14:glow w14:rad="0">` (exact `Digital.Principal.H.W.docx` Page 9 `"Me"`)
/// MUST NOT attach a zero-radius `auto.glow = Some((_, 0))` or paint a degenerate `blur_shadow`
/// raster image on every scroll frame.
fn t23_docx_wordart_zero_glow_does_not_paint_blur_shadow() {
    let baseline_images = plain_docx_chrome_image_count();
    let mut s = open_synthetic("issue461_t23", "wordart_zero_glow.docx", &wordart_docx(0));
    let glows = wordart_glow_radii(&mut s);
    assert!(
        glows.iter().all(|&r| r > 0),
        "w14:glow rad=0 must NOT emit auto.glow = Some((_, 0)) which triggers round_grow + blur_shadow every frame; got glows={glows:?}"
    );
    let paints = record_paints(&mut s);
    let blur_images = paints.iter().filter(|r| matches!(r, PaintRecord::Image { .. })).count();
    assert_eq!(
        blur_images, baseline_images,
        "w14:glow rad=0 WordArt must NOT paint any blur_shadow raster image beyond UI chrome baseline ({baseline_images}); got {blur_images} PaintRecord::Image(s)"
    );
}

/// T24 (Guard): WordArt with positive `<w14:glow w14:rad="63500">` (5 pt) keeps its glow
/// (`auto.glow = Some((_, r))` with `r > 0`) and paints the glow image.
fn t24_docx_wordart_positive_glow_guard() {
    let baseline_images = plain_docx_chrome_image_count();
    let mut s = open_synthetic("issue461_t24", "wordart_pos_glow.docx", &wordart_docx(63500));
    let glows = wordart_glow_radii(&mut s);
    assert!(
        glows.iter().any(|&r| r > 0),
        "positive w14:glow rad=63500 must emit auto.glow with positive radius; got glows={glows:?}"
    );
    let paints = record_paints(&mut s);
    let blur_images = paints.iter().filter(|r| matches!(r, PaintRecord::Image { .. })).count();
    assert!(
        blur_images > baseline_images,
        "positive w14:glow rad=63500 WordArt must paint its blurred glow image beyond UI chrome baseline ({baseline_images}); got {blur_images}"
    );
}
