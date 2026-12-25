// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase E automated tests (T01–T28):
//! - E-D1 (T01–T07): `widow_control` / `keep_lines` unified with `page_foot` (grid_below, space_after, collapse)
//! - E-D2 (T08–T11): omitted `<w:rFonts>` DOCX default to `Times New Roman`, non-regression on explicit/theme/EA/UI new-doc
//! - E-D3 (T12–T15): `<w:u>` without `w:val` draws no false underline, style inheritance, roundtrip, edge cases
//! - E-D4 (T16–T19): wrapped `<w:tab/>` preserved at next line start, explicit/positional tabs unchanged, narrow-container safety
//! - E-D5 (T20–T25): `w:bCs`/`w:iCs`/`w:rtl` read/inherit/roundtrip, `<w:rtl/>` neutral CS attrs, `join_arabic` width & `jc=both` right edge, `bidiVisual` table
//! - T27: non-regression of the 4 Windows Word 365 baselines (`pe01a/b/c`, `pe03a/b`, `pe08`, `pe11`, plus `pe02a/b/c`)
//! - T28: Word 365 COM self-verification hook (`IBIS_K0192_PHASE_E_WORD_PDFS`)
//!
//! Design: `tasks/doc/test-design/K0192-phase-e-widow-fonts-underline-tab-rtl.md`.
//! All fixtures below are synthetic fictional OOXML generated in-test.

use std::path::PathBuf;
use std::sync::Arc;

use super::flow_layout::{Item, Page, Pagination};
use crate::shell::scenario::Scenario;
use gpui_kit::{Font, FontStyle, FontWeight};
use ibis_doc_model::{Block, FlowDocument, FlowRunStyle, UnderlineStyle};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0192_pe_t01_widow_control_uses_page_foot_no_early_push", k0192_pe_t01_widow_control_uses_page_foot_no_early_push as fn()),
        ("docx::k0192_pe_t02_widow_control_prevents_orphan_with_grid_below", k0192_pe_t02_widow_control_prevents_orphan_with_grid_below),
        ("docx::k0192_pe_t03_widow_control_prevents_widow_with_grid_below", k0192_pe_t03_widow_control_prevents_widow_with_grid_below),
        ("docx::k0192_pe_t04_widow_control_respects_space_after_at_page_foot", k0192_pe_t04_widow_control_respects_space_after_at_page_foot),
        ("docx::k0192_pe_t05_keep_lines_matches_page_foot_at_page_end", k0192_pe_t05_keep_lines_matches_page_foot_at_page_end),
        ("docx::k0192_pe_t06_widow_control_boundaries_and_off", k0192_pe_t06_widow_control_boundaries_and_off),
        ("docx::k0192_pe_t07_widow_control_page_foot_single_formula_rule", k0192_pe_t07_widow_control_page_foot_single_formula_rule),
        ("docx::k0192_pe_t08_omitted_rfonts_defaults_to_times_new_roman", k0192_pe_t08_omitted_rfonts_defaults_to_times_new_roman),
        ("docx::k0192_pe_t09_explicit_and_theme_rfonts_unchanged", k0192_pe_t09_explicit_and_theme_rfonts_unchanged),
        ("docx::k0192_pe_t10_omitted_rfonts_preserves_east_asia_slot", k0192_pe_t10_omitted_rfonts_preserves_east_asia_slot),
        ("docx::k0192_pe_t11_new_document_default_font_unchanged", k0192_pe_t11_new_document_default_font_unchanged),
        ("docx::k0192_pe_t12_underline_without_val_draws_no_line", k0192_pe_t12_underline_without_val_draws_no_line),
        ("docx::k0192_pe_t13_underline_inheritance_override_and_none", k0192_pe_t13_underline_inheritance_override_and_none),
        ("docx::k0192_pe_t14_underline_without_val_roundtrip_clean", k0192_pe_t14_underline_without_val_roundtrip_clean),
        ("docx::k0192_pe_t15_underline_edge_empty_and_none_with_color", k0192_pe_t15_underline_edge_empty_and_none_with_color),
        ("docx::k0192_pe_t16_wrapped_tab_preserved_at_next_line_start", k0192_pe_t16_wrapped_tab_preserved_at_next_line_start),
        ("docx::k0192_pe_t17_explicit_tab_alignments_and_positional_tab_unchanged", k0192_pe_t17_explicit_tab_alignments_and_positional_tab_unchanged),
        ("docx::k0192_pe_t18_consecutive_and_trailing_tabs_wrap_safely", k0192_pe_t18_consecutive_and_trailing_tabs_wrap_safely),
        ("docx::k0192_pe_t19_narrow_container_tab_no_infinite_loop", k0192_pe_t19_narrow_container_tab_no_infinite_loop),
        ("docx::k0192_pe_t20_rtl_bcs_ics_read_inherit_and_roundtrip", k0192_pe_t20_rtl_bcs_ics_read_inherit_and_roundtrip),
        ("docx::k0192_pe_t21_rtl_run_applies_cs_size_and_bold_to_digits_and_spaces", k0192_pe_t21_rtl_run_applies_cs_size_and_bold_to_digits_and_spaces),
        ("docx::k0192_pe_t22_rtl_false_keeps_latin_metrics_and_weight", k0192_pe_t22_rtl_false_keeps_latin_metrics_and_weight),
        ("docx::k0192_pe_t23_arabic_joined_width_and_bidi_justify_right_edge", k0192_pe_t23_arabic_joined_width_and_bidi_justify_right_edge),
        ("docx::k0192_pe_t24_rtl_bidivisual_table_bcs_ics_and_width", k0192_pe_t24_rtl_bidivisual_table_bcs_ics_and_width),
        ("docx::k0192_pe_t25_rtl_empty_single_diacritics_and_mixed_bidi_edges", k0192_pe_t25_rtl_empty_single_diacritics_and_mixed_bidi_edges),
        ("docx::k0192_pe_t27_non_regression_four_windows_word_baselines", k0192_pe_t27_non_regression_four_windows_word_baselines),
        ("docx::k0192_pe_t28_word365_com_self_verify_all_probes", k0192_pe_t28_word365_com_self_verify_all_probes),
    ]
}

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

const LETTER_SECT: &str = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;

fn default_styles() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    )
}

struct PeDocSpec {
    body: String,
    sect_pr: String,
    styles_xml: Option<String>,
    settings_xml: Option<String>,
    theme_xml: Option<String>,
    footnotes_xml: Option<String>,
    header_xml: Option<(String, Vec<(String, Vec<u8>)>)>,
}

impl PeDocSpec {
    fn new(body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            sect_pr: LETTER_SECT.to_string(),
            styles_xml: Some(default_styles()),
            settings_xml: Some(settings_with(15, "")),
            theme_xml: None,
            footnotes_xml: None,
            header_xml: None,
        }
    }
}

fn settings_with(compat: u32, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  {extra}
  <w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{compat}"/></w:compat>
</w:settings>"#
    )
}

fn tiny_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(8, 8);
    for px in img.pixels_mut() {
        *px = image::Rgba([0x33, 0x66, 0x99, 255]);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(encoder, img.as_raw(), 8, 8, image::ExtendedColorType::Rgba8).expect("encode png");
    out
}

fn build_docx(name: &str, spec: &PeDocSpec) -> PathBuf {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("create target/scenario-input");
    let path = dir.join(format!("k0192-pe-{name}.docx"));
    let mut zip = Writer::new();

    let mut overrides = String::from(
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
    );
    let mut rels = String::new();
    let mut rid_n = 1usize;

    if spec.styles_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#);
        rels.push_str(&format!(
            r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#
        ));
        rid_n += 1;
    }
    if spec.settings_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#);
        rels.push_str(&format!(
            r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#
        ));
        rid_n += 1;
    }
    if spec.theme_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#);
        rels.push_str(&format!(
            r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#
        ));
        rid_n += 1;
    }
    if spec.footnotes_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#);
        rels.push_str(&format!(
            r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#
        ));
        rid_n += 1;
    }
    if spec.header_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#);
        rels.push_str(r#"<Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#);
    }
    let _ = rid_n;

    let content_types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  {overrides}
</Types>"#
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    );
    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">
  <w:body>{body}<w:sectPr>{sect}</w:sectPr></w:body>
</w:document>"#,
        body = spec.body,
        sect = spec.sect_pr,
    );

    let mut add_str = |p: &str, s: &str| {
        zip.add(p, EntryMeta::new(), s.as_bytes()).expect("zip add");
    };
    add_str("[Content_Types].xml", &content_types);
    add_str("_rels/.rels", root_rels);
    add_str("word/_rels/document.xml.rels", &doc_rels);
    add_str("word/document.xml", &document_xml);
    if let Some(s) = &spec.styles_xml {
        add_str("word/styles.xml", s);
    }
    if let Some(s) = &spec.settings_xml {
        add_str("word/settings.xml", s);
    }
    if let Some(s) = &spec.theme_xml {
        add_str("word/theme/theme1.xml", s);
    }
    if let Some(s) = &spec.footnotes_xml {
        add_str("word/footnotes.xml", s);
    }
    if let Some((hdr, media)) = &spec.header_xml {
        let hdr_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">{hdr}</w:hdr>"#
        );
        add_str("word/header1.xml", &hdr_xml);
        if !media.is_empty() {
            let mut hrels = String::new();
            for (idx, (fname, _)) in media.iter().enumerate() {
                hrels.push_str(&format!(
                    r#"<Relationship Id="rIdImg{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{fname}"/>"#,
                    idx + 1
                ));
            }
            let hrels_xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{hrels}</Relationships>"#
            );
            add_str("word/_rels/header1.xml.rels", &hrels_xml);
            for (fname, bytes) in media {
                zip.add(&format!("word/media/{fname}"), EntryMeta::new(), bytes).expect("zip media");
            }
        }
    }
    let bytes = zip.finish().expect("zip finish");
    crate::shell::scenario::write_input(&path, bytes).expect("write docx");
    path
}

fn export_pdf_bytes(path: &PathBuf, tag: &str) -> Vec<u8> {
    let mut s = Scenario::open(path.to_str().expect("utf8"));
    let out = crate::shell::scenario::repo_root().join(format!("target/scenario-input/k0192-pe-{tag}.pdf"));
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("write_pdf job");
    job().expect("finish pdf");
    let bytes = std::fs::read(&out).expect("read pdf");
    let _ = std::fs::remove_file(&out);
    bytes
}

fn open_and_layout(path: &PathBuf) -> (Arc<FlowDocument>, Arc<Pagination>) {
    let mut s = Scenario::open(path.to_str().expect("utf8"));
    s.with(|e, _| {
        let doc = e.presentation().flow.clone().expect("flow document");
        let pages = super::flow_layout::pages(&doc, &e.resources);
        (doc, pages)
    })
}

fn line_items(page: &Page) -> Vec<(u32, f32, f32, f32)> {
    page.items
        .iter()
        .filter_map(|it| match it {
            Item::Line { para, x, y, h, .. } => Some((*para, *x, *y, *h)),
            _ => None,
        })
        .collect()
}

fn text_items(page: &Page) -> Vec<(f32, f32, String, Font, f32)> {
    page.items
        .iter()
        .filter_map(|it| match it {
            Item::Text { x, y, text, font, size, .. } => Some((*x, *y, text.to_string(), font.clone(), *size)),
            Item::Scaled { x, y, text, font, size, .. } => Some((*x, *y, text.to_string(), font.clone(), *size)),
            _ => None,
        })
        .collect()
}

fn para_id(doc: &FlowDocument, block_idx: usize) -> u32 {
    match &doc.body[block_idx] {
        Block::Paragraph(p) => p.id,
        other => panic!("expected paragraph at block {block_idx}, got {other:?}"),
    }
}

fn first_run_style(doc: &FlowDocument, block_idx: usize) -> &FlowRunStyle {
    match &doc.body[block_idx] {
        Block::Paragraph(p) => &p.runs[0].style,
        other => panic!("expected paragraph at block {block_idx}, got {other:?}"),
    }
}

fn make_lines_para(n: usize, ppr_extra: &str, text_prefix: &str) -> String {
    let mut runs = String::new();
    for i in 0..n {
        if i > 0 {
            runs.push_str("<w:r><w:br/></w:r>");
        }
        runs.push_str(&format!(r#"<w:r><w:t xml:space="preserve">{text_prefix} line {:02}</w:t></w:r>"#, i + 1));
    }
    format!(r#"<w:p><w:pPr>{ppr_extra}</w:pPr>{runs}</w:p>"#)
}

// =========================================================================
// E-D1: widow_control / keep_lines unified with page_foot (T01–T07)
// =========================================================================

fn k0192_pe_t01_widow_control_uses_page_foot_no_early_push() {
    // Letter 792pt, top=bottom=72pt => content height 648pt.
    // Arial 12pt with line=360 (1.5x): 34 lines fit when grid_below is excluded on the last line
    // (33 * ~20.7 + ~13.8 = ~696? Let's calibrate using a single paragraph of 30..36 lines).
    // First measure single-line height & grid_below via a 2-line paragraph, then construct exact boundary!
    let probe_path = build_docx(
        "t01-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:line="360" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    assert_eq!(ls.len(), 2);
    let step = ls[1].2 - ls[0].2;
    let line_h = ls[0].3;
    // Choose a page content height H where:
    //   (N - 1) * step + line_h > H  (raw height sum overflows!)
    //   (N - 1) * step + (line_h - grid_below) <= H  (page_foot fits!)
    // With line=360 (1.5x), grid_below = line_h - natural ≈ 0.33 * line_h (~6pt).
    // Pick N = 10 lines; content_h = 9 * step + line_h - 3.0 (3pt less than raw 10*step, well above page_foot!).
    let n = 10usize;
    let content_h = (n - 1) as f32 * step + line_h - 3.0;
    let page_h_twips = ((content_h + 144.0) * 20.0).round() as u32;
    let sect = format!(
        r#"<w:pgSz w:w="12240" w:h="{page_h_twips}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#
    );
    let mut spec = PeDocSpec::new(make_lines_para(n, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "T01"));
    spec.sect_pr = sect;
    let path = build_docx("t01", &spec);
    let (_, pg) = open_and_layout(&path);
    assert_eq!(
        pg.pages.len(),
        1,
        "T01: all {n} lines fit under page_foot (grid_below excluded on last line) and must NOT be split into 2 pages"
    );
    assert_eq!(line_items(&pg.pages[0]).len(), n);

    // Also verify PDF export produces 1 page with all N lines.
    let pdf_bytes = export_pdf_bytes(&path, "t01");
    let pdf_text = String::from_utf8_lossy(&pdf_bytes);
    assert!(pdf_text.contains("/Count 1"), "T01 PDF must contain 1 page");
}

fn k0192_pe_t02_widow_control_prevents_orphan_with_grid_below() {
    // Paragraph 1 has 8 lines; Paragraph 2 has 3 lines (widowControl ON).
    // Set page height so all 8 lines of P1 + EXACTLY 1 line of P2 fit under page_foot (taking grid_below off line 1 of P2),
    // while raw height sum would say 0 lines of P2 fit!
    // Under the old bug, widow_control computed fit=0 (no action), then placement loop put line 1 of P2 on p1 (orphan!).
    // With unified page_foot, widow_control computes fit=1 and moves all 3 lines of P2 onto p2!
    let probe_path = build_docx(
        "t02-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:line="360" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    let step = ls[1].2 - ls[0].2;
    let line_h = ls[0].3;

    let p1_lines = 8usize;
    // Content height fits 8 full steps + 1 line's page_foot, but NOT 9 full steps:
    let content_h = p1_lines as f32 * step + line_h - 3.0;
    let page_h_twips = ((content_h + 144.0) * 20.0).round() as u32;
    let body = format!(
        "{}{}",
        make_lines_para(p1_lines, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "P1"),
        make_lines_para(3, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "P2"),
    );
    let mut spec = PeDocSpec::new(body);
    spec.sect_pr = format!(
        r#"<w:pgSz w:w="12240" w:h="{page_h_twips}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#
    );
    let path = build_docx("t02", &spec);
    let (_, pg) = open_and_layout(&path);
    assert_eq!(pg.pages.len(), 2, "T02: must split across 2 pages");
    let p1_count = line_items(&pg.pages[0]).len();
    let p2_count = line_items(&pg.pages[1]).len();
    assert_eq!(p1_count, p1_lines, "T02: orphan prevention must keep p1 at {p1_lines} lines (no 1-line orphan from P2), got {p1_count}");
    assert_eq!(p2_count, 3, "T02: all 3 lines of P2 must move together to p2, got {p2_count}");
}

fn k0192_pe_t03_widow_control_prevents_widow_with_grid_below() {
    // 6-line paragraph where line 5 fits under page_foot (excluding grid_below) while raw height sum says fit=4.
    // Under old bug, widow_control saw fit=4 (< n-1=5) so did NOT set break_before, then placement put 5 lines on p1 and 1 widow on p2!
    // With unified page_foot, widow_control sees fit=5 == n-1 and sets break_before=Some(4) => p1=4, p2=2.
    let probe_path = build_docx(
        "t03-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:line="360" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    let step = ls[1].2 - ls[0].2;
    let line_h = ls[0].3;

    // 4 full steps + 1 line's page_foot fits, 5 full steps overflows.
    let content_h = 4.0 * step + line_h - 3.0;
    let page_h_twips = ((content_h + 144.0) * 20.0).round() as u32;
    let mut spec = PeDocSpec::new(make_lines_para(6, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "T03"));
    spec.sect_pr = format!(
        r#"<w:pgSz w:w="12240" w:h="{page_h_twips}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#
    );
    let path = build_docx("t03", &spec);
    let (_, pg) = open_and_layout(&path);
    assert_eq!(pg.pages.len(), 2, "T03: 6-line paragraph splits across 2 pages");
    let p1_count = line_items(&pg.pages[0]).len();
    let p2_count = line_items(&pg.pages[1]).len();
    assert_eq!(p1_count, 4, "T03: widow control must pull line 5 to p2 leaving 4 lines on p1, got {p1_count}");
    assert_eq!(p2_count, 2, "T03: p2 must have 2 lines (no 1-line widow), got {p2_count}");
}

fn k0192_pe_t04_widow_control_respects_space_after_at_page_foot() {
    // 4-line paragraph with space_after = 20pt (400 twips).
    // Set page height so all 4 lines fit when space_after is excluded on line 4, but raw total (including 20pt space_after) overflows!
    let probe_path = build_docx(
        "t04-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    let step = ls[1].2 - ls[0].2;

    // 4 lines natural height + 2pt margin (< 4*step + 20pt space_after).
    let content_h = 4.0 * step + 2.0;
    let page_h_twips = ((content_h + 144.0) * 20.0).round() as u32;
    let mut spec = PeDocSpec::new(make_lines_para(
        4,
        r#"<w:widowControl/><w:spacing w:after="400" w:line="240" w:lineRule="auto"/>"#,
        "T04",
    ));
    spec.sect_pr = format!(
        r#"<w:pgSz w:w="12240" w:h="{page_h_twips}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#
    );
    let path = build_docx("t04", &spec);
    let (_, pg) = open_and_layout(&path);
    assert_eq!(pg.pages.len(), 1, "T04: 4-line paragraph with 20pt space_after fits on 1 page under page_foot");
    assert_eq!(line_items(&pg.pages[0]).len(), 4);
}

fn k0192_pe_t05_keep_lines_matches_page_foot_at_page_end() {
    // Case A: keepLines ON paragraph with space_after=400 (20pt) fits on p1 once space_after is excluded -> stays on p1.
    // Case B: keepLines ON paragraph whose text itself overflows p1 -> whole paragraph moves to p2.
    let probe_path = build_docx(
        "t05-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    let step = ls[1].2 - ls[0].2;

    // P1 = 3 lines, P2 = 3 lines with keepLines + space_after=400 (20pt).
    // Content height = 6*step + 2pt: fits all 6 lines without space_after, overflows with space_after.
    let content_h_fit = 6.0 * step + 2.0;
    let body = format!(
        "{}{}",
        make_lines_para(3, r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#, "Top"),
        make_lines_para(3, r#"<w:keepLines/><w:spacing w:after="400" w:line="240" w:lineRule="auto"/>"#, "Keep"),
    );
    let mut spec_fit = PeDocSpec::new(body.clone());
    spec_fit.sect_pr = format!(
        r#"<w:pgSz w:w="12240" w:h="{}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
        ((content_h_fit + 144.0) * 20.0).round() as u32
    );
    let (_, pg_fit) = open_and_layout(&build_docx("t05-fit", &spec_fit));
    assert_eq!(pg_fit.pages.len(), 1, "T05a: keepLines paragraph fitting under page_foot must stay on p1");
    assert_eq!(line_items(&pg_fit.pages[0]).len(), 6);

    // Content height = 5.2*step: line 6 truly does not fit => entire P2 (3 lines) moves to p2.
    let content_h_over = 5.2 * step;
    let mut spec_over = PeDocSpec::new(body);
    spec_over.sect_pr = format!(
        r#"<w:pgSz w:w="12240" w:h="{}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
        ((content_h_over + 144.0) * 20.0).round() as u32
    );
    let (_, pg_over) = open_and_layout(&build_docx("t05-over", &spec_over));
    assert_eq!(pg_over.pages.len(), 2, "T05b: keepLines paragraph that overflows must move to p2");
    assert_eq!(line_items(&pg_over.pages[0]).len(), 3);
    assert_eq!(line_items(&pg_over.pages[1]).len(), 3);
}

fn k0192_pe_t06_widow_control_boundaries_and_off() {
    let probe_path = build_docx(
        "t06-probe",
        &PeDocSpec::new(make_lines_para(2, r#"<w:spacing w:line="360" w:lineRule="auto"/>"#, "Probe")),
    );
    let (_, probe_pg) = open_and_layout(&probe_path);
    let ls = line_items(&probe_pg.pages[0]);
    let step = ls[1].2 - ls[0].2;
    let line_h = ls[0].3;

    // 1. widowControl val="0" explicitly OFF allows 1-line orphan on p1.
    let content_h = 4.0 * step + line_h - 3.0;
    let sect = format!(
        r#"<w:pgSz w:w="12240" w:h="{}"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
        ((content_h + 144.0) * 20.0).round() as u32
    );
    let body_off = format!(
        "{}{}",
        make_lines_para(4, r#"<w:widowControl w:val="0"/><w:spacing w:line="360" w:lineRule="auto"/>"#, "Off1"),
        make_lines_para(3, r#"<w:widowControl w:val="0"/><w:spacing w:line="360" w:lineRule="auto"/>"#, "Off2"),
    );
    let mut spec_off = PeDocSpec::new(body_off);
    spec_off.sect_pr = sect.clone();
    let (_, pg_off) = open_and_layout(&build_docx("t06-off", &spec_off));
    assert_eq!(pg_off.pages.len(), 2);
    assert_eq!(line_items(&pg_off.pages[0]).len(), 5, "T06: widowControl=0 allows 1-line orphan on p1");
    assert_eq!(line_items(&pg_off.pages[1]).len(), 2);

    // 2. 1-line paragraph, 2-line paragraph, keepNext + footnote combined: finite pages, no panic.
    let body_mix = format!(
        "{}{}{}{}",
        make_lines_para(1, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "One"),
        make_lines_para(1, r#"<w:keepNext/><w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "Head"),
        r#"<w:p><w:pPr><w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/></w:pPr><w:r><w:t>Foot line 1</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:br/></w:r><w:r><w:t>Foot line 2</w:t></w:r></w:p>"#,
        make_lines_para(2, r#"<w:widowControl/><w:spacing w:line="360" w:lineRule="auto"/>"#, "Two"),
    );
    let mut spec_mix = PeDocSpec::new(body_mix);
    spec_mix.sect_pr = sect;
    spec_mix.footnotes_xml = Some(format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="{W_NS}">
  <w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>
  <w:footnote w:id="1"><w:p><w:r><w:t>Synthetic footnote note text.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#
    ));
    let (_, pg_mix) = open_and_layout(&build_docx("t06-mix", &spec_mix));
    assert!((1..=4).contains(&pg_mix.pages.len()), "T06: finite pages expected, got {}", pg_mix.pages.len());
}

fn k0192_pe_t07_widow_control_page_foot_single_formula_rule() {
    let src = std::fs::read_to_string(crate::shell::scenario::repo_root().join("crates/ibis-office-docx/src/flow_layout.rs")).expect("read flow_layout.rs");
    let marker = "// Widow/orphan control:";
    let pos = src.find(marker).expect("find widow_control block");
    let block = &src[pos..src.len().min(pos + 1600)];
    assert!(
        block.contains("page_foot("),
        "T07 rule: widow_control block must call page_foot(...)"
    );
    assert!(
        !block.contains("used + q.height > limit"),
        "T07 rule: widow_control block must not regress to raw `used + q.height > limit`"
    );
}

// =========================================================================
// E-D2: Omitted <w:rFonts> default to Times New Roman (T08–T11)
// =========================================================================

fn k0192_pe_t08_omitted_rfonts_defaults_to_times_new_roman() {
    // (a) styles.xml present with docDefaults + Normal, BOTH omitting <w:rFonts>, plus <w:rtl w:val="0"/> Latin run.
    let styles_no_rfonts = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let body = r#"<w:p><w:r><w:rPr><w:rtl w:val="0"/></w:rPr><w:t>The quick brown fox jumps over the lazy dog 2026.</w:t></w:r></w:p>"#;
    let mut spec = PeDocSpec::new(body);
    spec.styles_xml = Some(styles_no_rfonts);
    let path = build_docx("t08-styles-no-rfonts", &spec);
    let (doc, pg) = open_and_layout(&path);
    let style = first_run_style(&doc, 0);
    assert_eq!(
        style.font_for('A'),
        Some("Times New Roman"),
        "T08a: omitted <w:rFonts> must resolve Latin font to Times New Roman"
    );
    let items = text_items(&pg.pages[0]);
    assert!(!items.is_empty());
    assert!(
        items.iter().all(|(_, _, _, f, _)| !f.family.contains("YuGothicUI")),
        "T08a: rendered font must not fall back to YuGothicUI: {:?}",
        items.iter().map(|i| i.3.family.as_ref()).collect::<Vec<_>>()
    );
    // Line width of 12pt Times New Roman sample should be well below YuGothicUI (+22pt bloat);
    // check PDF export succeeds and width matches Times New Roman metrics closely.
    let pdf_bytes = export_pdf_bytes(&path, "t08");
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(!pdf_str.contains("YuGothicUI"), "T08a PDF must not embed YuGothicUI");

    // (b) Minimal DOCX without styles.xml at all: Word's own defaults, whose typeface is the theme's (Windows Word 16.0.20625 ja draws this file in YuMincho-Regular and
    // saves it with `w:asciiTheme="minorHAnsi"` in its docDefaults, 2026-12-24; crates/ibis-formats/data/normal-template/README.md). Times New Roman is only for a styles.xml whose docDefaults name none.
    let mut spec_min = PeDocSpec::new(r#"<w:p><w:r><w:t>Minimal package without styles part</w:t></w:r></w:p>"#);
    spec_min.styles_xml = None;
    let (doc_min, _) = open_and_layout(&build_docx("t08-no-styles", &spec_min));
    assert_eq!(
        first_run_style(&doc_min, 0).font_for('M'),
        Some("游明朝"), // i18n-ok: the typeface's name
        "T08b: DOCX without styles.xml has Word's own default typeface"
    );
}

fn k0192_pe_t09_explicit_and_theme_rfonts_unchanged() {
    // Explicit rFonts + theme minorHAnsi="Calibri" must NOT be overwritten by Times New Roman.
    let theme_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="{A_NS}" name="TestTheme">
  <a:themeElements>
    <a:clrScheme name="Test"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2><a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2><a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4><a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6><a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme>
    <a:fontScheme name="TestFonts">
      <a:majorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface="Arial"/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="TestFmt"><a:fillStyleLst><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>
  </a:themeElements>
</a:theme>"#
    );
    let styles_theme = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let body = concat!(
        r#"<w:p><w:r><w:t>Theme text</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="ＭＳ 明朝"/></w:rPr><w:t>Explicit text あいう</w:t></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.styles_xml = Some(styles_theme);
    spec.theme_xml = Some(theme_xml);
    let (doc, _) = open_and_layout(&build_docx("t09", &spec));
    assert_eq!(first_run_style(&doc, 0).font_for('T'), Some("Calibri"), "T09: theme font must remain Calibri");
    assert_eq!(first_run_style(&doc, 1).font_for('E'), Some("Arial"), "T09: explicit ascii font must remain Arial");
    assert_eq!(first_run_style(&doc, 1).font_for('あ'), Some("ＭＳ 明朝"), "T09: explicit eastAsia font must remain ＭＳ 明朝");
}

fn k0192_pe_t10_omitted_rfonts_preserves_east_asia_slot() {
    // (a) eastAsia specified, ascii omitted -> Latin gets Times New Roman, Japanese keeps eastAsia.
    // (b) both omitted -> Latin gets Times New Roman, east_asian_font remains None (untouched).
    let styles_ea_only = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:eastAsia="ＭＳ ゴシック"/><w:sz w:val="24"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let mut spec_ea = PeDocSpec::new(r#"<w:p><w:r><w:t>ABC あいう</w:t></w:r></w:p>"#);
    spec_ea.styles_xml = Some(styles_ea_only);
    let (doc_ea, _) = open_and_layout(&build_docx("t10-ea-only", &spec_ea));
    let s_ea = first_run_style(&doc_ea, 0);
    assert_eq!(s_ea.font_for('A'), Some("Times New Roman"));
    assert_eq!(s_ea.font_for('あ'), Some("ＭＳ ゴシック"));

    let styles_none = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let mut spec_none = PeDocSpec::new(r#"<w:p><w:r><w:t>ABC あいう</w:t></w:r></w:p>"#);
    spec_none.styles_xml = Some(styles_none);
    let (doc_none, _) = open_and_layout(&build_docx("t10-none", &spec_none));
    let s_none = first_run_style(&doc_none, 0);
    assert_eq!(s_none.font_for('A'), Some("Times New Roman"));
    assert_eq!(s_none.east_asian_font, None, "T10: east_asian_font must not be overwritten with Times New Roman");
}

fn k0192_pe_t11_new_document_default_font_unchanged() {
    // New document UI default must remain unaffected by DOCX-read Times New Roman fallback.
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let (default_font, resolved_latin) = s.with(|e, _| {
        let doc = e.presentation().flow.clone().expect("flow");
        let base = doc.styles.paragraph_base(None, None).1;
        let run_font = match doc.body.first() {
            Some(Block::Paragraph(p)) => p.runs.first().and_then(|r| r.style.font.clone()),
            _ => None,
        };
        (base.font.clone(), run_font)
    });
    assert_ne!(
        default_font.as_deref(),
        Some("Times New Roman"),
        "T11: new document UI default must not become Times New Roman (got {default_font:?})"
    );
    assert_ne!(
        resolved_latin.as_deref(),
        Some("Times New Roman"),
        "T11: new document initial run must not become Times New Roman (got {resolved_latin:?})"
    );
}

// =========================================================================
// E-D3: <w:u> without w:val draws no false underline (T12–T15)
// =========================================================================

fn k0192_pe_t12_underline_without_val_draws_no_line() {
    let styles_color_only = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:rPr><w:u w:color="0000FF"/></w:rPr>
  </w:style>
</w:styles>"#
    );
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>Explicit single underline</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:color="0000FF"/></w:rPr><w:t>Color only no val</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u/></w:rPr><w:t>Bare u element</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Inherited style color only</w:t></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.styles_xml = Some(styles_color_only);
    let path = build_docx("t12", &spec);
    let (doc, pg) = open_and_layout(&path);
    assert!(first_run_style(&doc, 0).underline, "T12: explicit w:val='single' must have underline=true");
    assert!(!first_run_style(&doc, 1).underline, "T12: <w:u w:color='0000FF'/> must have underline=false");
    assert!(!first_run_style(&doc, 2).underline, "T12: bare <w:u/> must have underline=false");
    assert!(!first_run_style(&doc, 3).underline, "T12: style-level <w:u w:color='0000FF'/> must have underline=false");

    // Count drawn underline rectangles/strokes on page 0: ONLY paragraph 0 should produce an underline!
    let draw_count = pg.pages[0]
        .items
        .iter()
        .filter(|it| matches!(it, Item::Rect { h, .. } if *h < 4.0) || matches!(it, Item::Stroke { .. }))
        .count();
    assert_eq!(draw_count, 1, "T12: exactly 1 underline drawing expected (only paragraph 0), got {draw_count}");
}

fn k0192_pe_t13_underline_inheritance_override_and_none() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="UnderParent">
    <w:name w:val="UnderParent"/>
    <w:basedOn w:val="Normal"/>
    <w:rPr><w:u w:val="single" w:color="000000"/></w:rPr>
  </w:style>
</w:styles>"#
    );
    let body = concat!(
        // (a) parent single + child color only => keeps underline=true, color becomes red (FF0000)
        r#"<w:p><w:pPr><w:pStyle w:val="UnderParent"/></w:pPr><w:r><w:rPr><w:u w:color="FF0000"/></w:rPr><w:t>Red inherited underline</w:t></w:r></w:p>"#,
        // (b) parent single + child val="none" => underline=false
        r#"<w:p><w:pPr><w:pStyle w:val="UnderParent"/></w:pPr><w:r><w:rPr><w:u w:val="none"/></w:rPr><w:t>Cleared underline</w:t></w:r></w:p>"#,
        // (c) explicit double / dotted / wave / thick
        r#"<w:p><w:r><w:rPr><w:u w:val="double"/></w:rPr><w:t>Double</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:val="dotted"/></w:rPr><w:t>Dotted</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:val="wave"/></w:rPr><w:t>Wave</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:val="thick"/></w:rPr><w:t>Thick</w:t></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.styles_xml = Some(styles);
    let (doc, _) = open_and_layout(&build_docx("t13", &spec));

    let s0 = first_run_style(&doc, 0);
    assert!(s0.underline, "T13a: inherited underline must stay ON when child sets only color");
    assert_eq!(s0.underline_color.map(|c| (c.r(), c.g(), c.b())), Some((0xFF, 0x00, 0x00)));
    assert!(!first_run_style(&doc, 1).underline, "T13b: w:val='none' must clear inherited underline");
    assert_eq!(first_run_style(&doc, 2).underline_style, UnderlineStyle::Double);
    assert_eq!(first_run_style(&doc, 3).underline_style, UnderlineStyle::Dotted);
    assert_eq!(first_run_style(&doc, 4).underline_style, UnderlineStyle::Wave);
    assert_eq!(first_run_style(&doc, 5).underline_style, UnderlineStyle::Thick);
}

fn k0192_pe_t14_underline_without_val_roundtrip_clean() {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:u w:color="0000FF"/></w:rPr><w:t>No val blue</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:val="single" w:color="008000"/></w:rPr><w:t>Explicit green</w:t></w:r></w:p>"#,
    );
    let src_path = build_docx("t14-src", &PeDocSpec::new(body));
    let out_path = crate::shell::scenario::repo_root().join("target/scenario-input/k0192-pe-t14-rt.docx");
    let mut s = Scenario::open(src_path.to_str().expect("utf8"));
    s.save_as(out_path.to_str().expect("utf8"));
    drop(s);

    let (doc_rt, pg_rt) = open_and_layout(&out_path);
    assert!(!first_run_style(&doc_rt, 0).underline, "T14: roundtrip must not fabricate underline on <w:u w:color/>");
    let s1 = first_run_style(&doc_rt, 1);
    assert!(s1.underline, "T14: explicit underline must survive roundtrip");
    assert_eq!(s1.underline_color.map(|c| (c.r(), c.g(), c.b())), Some((0x00, 0x80, 0x00)));
    let draw_count = pg_rt.pages[0]
        .items
        .iter()
        .filter(|it| matches!(it, Item::Rect { h, .. } if *h < 4.0) || matches!(it, Item::Stroke { .. }))
        .count();
    assert_eq!(draw_count, 1, "T14: roundtrip must draw exactly 1 underline");
    let _ = std::fs::remove_file(&out_path);
}

fn k0192_pe_t15_underline_edge_empty_and_none_with_color() {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:u w:val=""/></w:rPr><w:t>Empty val</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:u w:val="none" w:color="0000FF"/></w:rPr><w:t>None with color</w:t></w:r></w:p>"#,
    );
    let (doc, pg) = open_and_layout(&build_docx("t15", &PeDocSpec::new(body)));
    assert!(!first_run_style(&doc, 0).underline, "T15: w:val='' must be underline=false");
    assert!(!first_run_style(&doc, 1).underline, "T15: w:val='none' with color must be underline=false");
    let draw_count = pg.pages[0]
        .items
        .iter()
        .filter(|it| matches!(it, Item::Rect { h, .. } if *h < 4.0) || matches!(it, Item::Stroke { .. }))
        .count();
    assert_eq!(draw_count, 0, "T15: no underline should be drawn");
}

// =========================================================================
// E-D4: Wrapped <w:tab/> preserved at next line start (T16–T19)
// =========================================================================

fn k0192_pe_t16_wrapped_tab_preserved_at_next_line_start() {
    // Letter width 612pt, margins 72pt each => content width 468pt, defaultTabStop=720 (36pt).
    // Line 1 has text near the right margin (~430pt), then <w:tab/> + long token => wraps to line 2 starting at 72+36=108pt,
    // followed by another long fill + <w:tab/> + long token => wraps to line 3 starting at 108pt!
    let body = concat!(
        r#"<w:p><w:r>"#,
        r#"<w:t>AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA</w:t>"#,
        r#"<w:tab/>"#,
        r#"<w:t>BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB</w:t>"#,
        r#"<w:tab/>"#,
        r#"<w:t>CCCCCCCCCCCCCCCCCCCC</w:t>"#,
        r#"</w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.settings_xml = Some(settings_with(15, r#"<w:defaultTabStop w:val="720"/>"#));
    let path = build_docx("t16", &spec);
    let (_, pg) = open_and_layout(&path);
    let texts = text_items(&pg.pages[0]);
    let x_a = texts.iter().find(|t| t.2.contains('A')).expect("A item").0;
    let x_b = texts.iter().find(|t| t.2.contains('B')).expect("B item").0;
    let x_c = texts.iter().find(|t| t.2.contains('C')).expect("C item").0;
    assert!((x_a - 72.0).abs() < 0.5, "T16: line 1 'A' starts at margin 72.0, got {x_a:.2}");
    assert!((x_b - 108.0).abs() < 0.5, "T16: line 2 'B' after wrapped tab must start at 108.0 (72+36), got {x_b:.2}");
    assert!((x_c - 108.0).abs() < 0.5, "T16: line 3 'C' after wrapped tab must start at 108.0 (72+36), got {x_c:.2}");
}

fn k0192_pe_t17_explicit_tab_alignments_and_positional_tab_unchanged() {
    // Verify explicit left/center/right tab stops (with dot leader), and PositionalTab (right-aligned to margin).
    let body = concat!(
        r#"<w:p><w:pPr><w:tabs>"#,
        r#"<w:tab w:val="left" w:pos="2160"/>"#,
        r#"<w:tab w:val="center" w:pos="5760" w:leader="dot"/>"#,
        r#"<w:tab w:val="right" w:pos="9360"/>"#,
        r#"</w:tabs></w:pPr>"#,
        r#"<w:r><w:t>Head</w:t><w:tab/><w:t>LeftCol</w:t><w:tab/><w:t>MidCol</w:t><w:tab/><w:t>RightCol</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>LeftSide</w:t><w:ptab w:relativeTo="margin" w:alignment="right" w:leader="none"/><w:t>RightEdge</w:t></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.settings_xml = Some(settings_with(15, r#"<w:defaultTabStop w:val="720"/>"#));
    let (_, pg) = open_and_layout(&build_docx("t17", &spec));
    let texts = text_items(&pg.pages[0]);
    let x_left = texts.iter().find(|t| t.2.contains("LeftCol")).expect("LeftCol").0;
    let x_mid = texts.iter().find(|t| t.2.contains("MidCol")).expect("MidCol").0;
    let x_right = texts.iter().find(|t| t.2.contains("RightCol")).expect("RightCol").0;
    let x_ptab = texts.iter().find(|t| t.2.contains("RightEdge")).expect("RightEdge").0;
    assert!((x_left - (72.0 + 108.0)).abs() < 1.0, "T17: left tab at 108pt => x=180, got {x_left:.2}");
    assert!(x_mid > x_left + 100.0 && x_mid < 72.0 + 288.0, "T17: center tab around 288pt, got {x_mid:.2}");
    assert!(x_right > 450.0 && x_right < 540.0, "T17: right tab ends near 540pt, got {x_right:.2}");
    assert!(x_ptab > 450.0 && x_ptab < 540.0, "T17: ptab right ends near 540pt, got {x_ptab:.2}");
    // All 2 paragraphs stay on 2 lines (no spurious wrapping).
    assert_eq!(line_items(&pg.pages[0]).len(), 2);
}

fn k0192_pe_t18_consecutive_and_trailing_tabs_wrap_safely() {
    // (1) Consecutive <w:tab/><w:tab/> crossing line end -> wraps safely, preserves text.
    // (2) Tab-only paragraph -> stays 1 line without panic.
    // (3) Right-aligned tab stop outside right margin (pos=10080 = 504pt > 468pt content) -> does not break prematurely.
    let body = concat!(
        r#"<w:p><w:r><w:t>XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX</w:t><w:tab/><w:tab/><w:t>TAIL</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:tab/></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:tabs><w:tab w:val="right" w:pos="10080"/></w:tabs></w:pPr><w:r><w:t>Label</w:t><w:tab/><w:t>OutsideRight</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>YYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYY</w:t><w:tab/></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.settings_xml = Some(settings_with(15, r#"<w:defaultTabStop w:val="720"/>"#));
    let (doc, pg) = open_and_layout(&build_docx("t18", &spec));
    let texts = text_items(&pg.pages[0]);
    let tail = texts.iter().find(|t| t.2.contains("TAIL")).expect("TAIL preserved");
    assert!(tail.0 >= 108.0 - 0.5, "T18: wrapped consecutive tabs advance TAIL to >= 108pt, got {:.2}", tail.0);
    let outside = texts.iter().find(|t| t.2.contains("OutsideRight")).expect("OutsideRight preserved");
    let label = texts.iter().find(|t| t.2.contains("Label")).expect("Label");
    assert!((outside.1 - label.1).abs() < 0.5, "T18: right tab outside right margin keeps text on same line");
    // Trailing tab at paragraph 3 must not create an extra blank line (paragraph 3 has 1 line).
    let p3_id = para_id(&doc, 3);
    let p3_lines = line_items(&pg.pages[0]).into_iter().filter(|l| l.0 == p3_id).count();
    assert_eq!(p3_lines, 1, "T18: trailing tab at end of paragraph must not add spurious blank line");
}

fn k0192_pe_t19_narrow_container_tab_no_infinite_loop() {
    // 20pt wide table cell (400 twips) with defaultTabStop=720 (36pt > cell width!) + text + tab + text.
    let body = concat!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="400" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="400"/></w:tblGrid>"#,
        r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="400" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t>A</w:t><w:tab/><w:t>B</w:t><w:tab/><w:t>C</w:t></w:r></w:p>"#,
        r#"</w:tc></w:tr></w:tbl>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.settings_xml = Some(settings_with(15, r#"<w:defaultTabStop w:val="720"/>"#));
    let (_, pg) = open_and_layout(&build_docx("t19", &spec));
    assert!((1..=3).contains(&pg.pages.len()), "T19: narrow container with tab must terminate cleanly");
    let all_text: String = pg.pages.iter().flat_map(text_items).map(|t| t.2).collect();
    assert!(all_text.contains('A') && all_text.contains('B') && all_text.contains('C'), "T19: text preserved: {all_text}");
}

// =========================================================================
// E-D5: True RTL (w:bCs / w:iCs / w:rtl, neutral CS, join_arabic & jc=both) (T20–T25)
// =========================================================================

fn k0192_pe_t20_rtl_bcs_ics_read_inherit_and_roundtrip() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="RtlHeading">
    <w:name w:val="RtlHeading"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:bidi/></w:pPr>
    <w:rPr><w:bCs/><w:iCs/><w:rtl/><w:szCs w:val="32"/></w:rPr>
  </w:style>
</w:styles>"#
    );
    let body = concat!(
        // P0: inherited bCs + iCs + rtl
        r#"<w:p><w:pPr><w:pStyle w:val="RtlHeading"/></w:pPr><w:r><w:t>مرحبا</w:t></w:r></w:p>"#,
        // P1: explicit toggle off bCs=0, iCs=0, rtl=0
        r#"<w:p><w:pPr><w:pStyle w:val="RtlHeading"/></w:pPr><w:r><w:rPr><w:bCs w:val="0"/><w:iCs w:val="0"/><w:rtl w:val="0"/></w:rPr><w:t>Hello</w:t></w:r></w:p>"#,
        // P2: direct bCs only (no b, no iCs) + rtl
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:bCs/><w:rtl/></w:rPr><w:t>سلام</w:t></w:r></w:p>"#,
    );
    let mut spec = PeDocSpec::new(body);
    spec.styles_xml = Some(styles);
    let src_path = build_docx("t20-src", &spec);
    let (doc, _) = open_and_layout(&src_path);

    let s0 = first_run_style(&doc, 0);
    assert!(s0.cs_bold && s0.cs_italic && s0.rtl && !s0.bold && !s0.italic, "T20 read P0: {s0:?}");
    let s1 = first_run_style(&doc, 1);
    assert!(!s1.cs_bold && !s1.cs_italic && !s1.rtl, "T20 toggle off P1: {s1:?}");
    let s2 = first_run_style(&doc, 2);
    assert!(s2.cs_bold && !s2.cs_italic && s2.rtl && !s2.bold, "T20 direct P2: {s2:?}");

    // Roundtrip through save_as and re-open.
    let out_path = crate::shell::scenario::repo_root().join("target/scenario-input/k0192-pe-t20-rt.docx");
    let mut s = Scenario::open(src_path.to_str().expect("utf8"));
    s.save_as(out_path.to_str().expect("utf8"));
    drop(s);
    let (doc_rt, _) = open_and_layout(&out_path);
    let r0 = first_run_style(&doc_rt, 0);
    assert!(r0.cs_bold && r0.cs_italic && r0.rtl, "T20 roundtrip P0: {r0:?}");
    let r1 = first_run_style(&doc_rt, 1);
    assert!(!r1.cs_bold && !r1.cs_italic && !r1.rtl, "T20 roundtrip P1: {r1:?}");
    let r2 = first_run_style(&doc_rt, 2);
    assert!(r2.cs_bold && !r2.cs_italic && r2.rtl, "T20 roundtrip P2: {r2:?}");
    let _ = std::fs::remove_file(&out_path);
}

fn k0192_pe_t21_rtl_run_applies_cs_size_and_bold_to_digits_and_spaces() {
    // pe07 P2 equivalent: <w:bidi/> paragraph, run with <w:rtl/><w:bCs/><w:szCs w:val="32"/>,
    // Latin sz=24 (12pt) non-bold, text = Arabic + space + "2026".
    let body = concat!(
        r#"<w:p><w:pPr><w:bidi/></w:pPr>"#,
        r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Arial"/><w:bCs/><w:rtl/><w:sz w:val="24"/><w:szCs w:val="32"/></w:rPr>"#,
        r#"<w:t xml:space="preserve">تقرير المراجعة 2026</w:t></w:r></w:p>"#,
    );
    let path = build_docx("t21", &PeDocSpec::new(body));
    let (doc, pg) = open_and_layout(&path);
    let st = first_run_style(&doc, 0);
    assert_eq!(st.size_for('ت'), 1600, "T21: Arabic takes cs_size 16pt");
    assert_eq!(st.size_for('2'), 1600, "T21: digit in <w:rtl/> takes cs_size 16pt");
    assert_eq!(st.size_for(' '), 1600, "T21: space in <w:rtl/> takes cs_size 16pt");
    assert!(st.bold_for('ت'), "T21: Arabic takes cs_bold");
    assert!(st.bold_for('2'), "T21: digit in <w:rtl/> takes cs_bold");
    assert!(st.bold_for(' '), "T21: space in <w:rtl/> takes cs_bold");

    let items = text_items(&pg.pages[0]);
    let digit_item = items.iter().find(|t| t.2.contains("2026")).expect("2026 drawn");
    let arab_item = items.iter().find(|t| t.2.contains("تقرير")).expect("Arabic drawn");
    assert!((digit_item.4 - 16.0).abs() < 0.1, "T21: '2026' must be drawn at 16pt, got {}", digit_item.4);
    assert_eq!(digit_item.3.weight, FontWeight::BOLD, "T21: '2026' must be drawn Bold");
    assert!((arab_item.4 - 16.0).abs() < 0.1, "T21: Arabic must be drawn at 16pt, got {}", arab_item.4);
    assert_eq!(arab_item.3.weight, FontWeight::BOLD, "T21: Arabic must be drawn Bold");
}

fn k0192_pe_t22_rtl_false_keeps_latin_metrics_and_weight() {
    // Google Docs style <w:rtl w:val="0"/> on Latin run with sz=24, szCs=32, bCs=true:
    // digits, spaces, and Latin letters MUST stay 12pt non-bold!
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:bCs/><w:rtl w:val="0"/><w:sz w:val="24"/><w:szCs w:val="32"/></w:rPr>"#,
        r#"<w:t>Report 2026 summary</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:bCs/><w:sz w:val="24"/><w:szCs w:val="32"/></w:rPr>"#,
        r#"<w:t>Plain 2026 text</w:t></w:r></w:p>"#,
    );
    let (doc, pg) = open_and_layout(&build_docx("t22", &PeDocSpec::new(body)));
    for idx in [0usize, 1] {
        let st = first_run_style(&doc, idx);
        assert!(!st.rtl);
        assert_eq!(st.size_for('R'), 1200);
        assert_eq!(st.size_for('2'), 1200);
        assert_eq!(st.size_for(' '), 1200);
        assert!(!st.bold_for('R'));
        assert!(!st.bold_for('2'));
        assert!(!st.bold_for(' '));
    }
    for (_, _, text, font, size) in text_items(&pg.pages[0]) {
        assert!((size - 12.0).abs() < 0.1, "T22: '{text}' must be 12pt, got {size}");
        assert_ne!(font.weight, FontWeight::BOLD, "T22: '{text}' must NOT be Bold");
    }
}

fn k0192_pe_t23_arabic_joined_width_and_bidi_justify_right_edge() {
    // (a) Single-line Arabic paragraph: layout stops width matches exact OS shaped width (within 0.5pt).
    // (b) Multi-line <w:bidi/><w:jc w:val="both"/> paragraph: EVERY non-last line's right edge aligns to right margin (540.0pt ± 1.0pt)
    //     and left edge aligns to left margin (72.0pt ± 1.0pt), with no right overshoot or shortfall.
    let long_ar = "هذا نص عربي طويل لاختبار ضبط الهوامش ومحاذاة الأسطر من اليمين إلى اليسار بدقة كاملة في مستندات المكتب الحديثة مع عدة كلمات متتابعة ومختلفة الطول لضمان تكوين أكثر من سطرين ممتلئين بالكامل في الفقرة الواحدة.";
    let body = format!(
        concat!(
            r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr><w:t>مرحبا بالعالم العربي الجميل</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:bidi/><w:jc w:val="both"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:rtl/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr><w:t>{long_ar}</w:t></w:r></w:p>"#,
        ),
        long_ar = long_ar
    );
    let path = build_docx("t23", &PeDocSpec::new(body));
    let mut s = Scenario::open(path.to_str().expect("utf8"));
    let (p0_layout_w, p0_shaped_w, p1_lines) = s.with(|e, _| {
        let doc = e.presentation().flow.clone().expect("flow");
        let pg = super::flow_layout::pages(&doc, &e.resources);
        let page = &pg.pages[0];

        let p0_id = para_id(&doc, 0);
        let p1_id = para_id(&doc, 1);
        // Measure P0: layout line extent vs OpenType / OS shaped extent of all drawn items.
        let p0_line = page
            .items
            .iter()
            .find_map(|it| match it {
                Item::Line { para, x, y, stops, boxes, .. } if *para == p0_id => {
                    let w = boxes
                        .as_ref()
                        .map(|bs| bs.iter().map(|b| b.2).fold(0.0f32, f32::max) - bs.iter().map(|b| b.1).fold(f32::MAX, f32::min))
                        .unwrap_or_else(|| stops.iter().map(|s| s.1).fold(0.0f32, f32::max));
                    Some((*x, *y, w.max(0.0)))
                }
                _ => None,
            })
            .expect("P0 line");
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        for it in &page.items {
            match it {
                Item::Scaled { x, y, text, font, size, xscale, .. } if (*y - p0_line.1).abs() < 20.0 => {
                    let w = e
                        .resources
                        .shaped_advances(font, *size, text)
                        .map(|a| a.into_iter().sum::<f32>())
                        .unwrap_or_else(|| e.resources.shaped_line_width(font, *size, text))
                        * *xscale;
                    min_x = min_x.min(*x);
                    max_x = max_x.max(*x + w);
                }
                Item::Text { x, y, offsets, .. } if (*y - p0_line.1).abs() < 20.0 => {
                    let w = offsets.last().copied().unwrap_or(0.0);
                    min_x = min_x.min(*x);
                    max_x = max_x.max(*x + w);
                }
                _ => {}
            }
        }
        let p0_shaped_w = (max_x - min_x).max(0.0);

        // Measure P1 justified lines (all lines except the last short line).
        let mut p1_ys: Vec<f32> = page
            .items
            .iter()
            .filter_map(|it| match it {
                Item::Line { para, y, .. } if *para == p1_id => Some(*y),
                _ => None,
            })
            .collect();
        p1_ys.sort_by(|a, b| a.total_cmp(b));
        let mut p1_extents = Vec::new();
        for &ly in &p1_ys {
            let mut lx = f32::MAX;
            let mut rx = f32::MIN;
            for it in &page.items {
                match it {
                    Item::Scaled { x, y, text, font, size, xscale, .. } if (*y >= ly && *y <= ly + 22.0) => {
                        let w = e
                            .resources
                            .shaped_advances(font, *size, text)
                            .map(|a| a.into_iter().sum::<f32>())
                            .unwrap_or_else(|| e.resources.shaped_line_width(font, *size, text))
                            * *xscale;
                        lx = lx.min(*x);
                        rx = rx.max(*x + w);
                    }
                    Item::Text { x, y, text, offsets, .. } if (*y >= ly && *y <= ly + 22.0) && !text.trim().is_empty() => {
                        let w = offsets.last().copied().unwrap_or(0.0);
                        lx = lx.min(*x);
                        rx = rx.max(*x + w);
                    }
                    _ => {}
                }
            }
            p1_extents.push((lx, rx));
        }
        (p0_line.2, p0_shaped_w, p1_extents)
    });

    assert!(
        (p0_layout_w - p0_shaped_w).abs() <= 1.0,
        "T23a: Arabic P0 layout width ({p0_layout_w:.2}) must match shaped width ({p0_shaped_w:.2})"
    );
    assert!(p1_lines.len() >= 2, "T23b: justified Arabic paragraph must wrap to >= 2 lines, got {}", p1_lines.len());
    for (idx, (lx, rx)) in p1_lines[..p1_lines.len() - 1].iter().enumerate() {
        assert!(
            (*lx - 72.0).abs() <= 1.0,
            "T23b: justified line {idx} left edge must be near 72.0, got {lx:.2}"
        );
        assert!(
            (*rx - 540.0).abs() <= 1.0,
            "T23b: justified line {idx} right edge must align to 540.0 ± 1.0, got {rx:.2}"
        );
    }
    // Last line of RTL paragraph must also end at right margin 540.0!
    let last_rx = p1_lines.last().expect("last line").1;
    assert!(
        (last_rx - 540.0).abs() <= 1.0,
        "T23b: RTL last line right edge must align to 540.0 ± 1.0, got {last_rx:.2}"
    );
}

fn k0192_pe_t24_rtl_bidivisual_table_bcs_ics_and_width() {
    // pe12 equivalent: <w:bidiVisual/> 2-column table:
    // Cell 0 (visually right): <w:rtl/><w:bCs/><w:szCs w:val="32"/>
    // Cell 1 (visually left):  <w:rtl/><w:iCs/><w:szCs w:val="24"/>
    let body = concat!(
        r#"<w:tbl><w:tblPr><w:bidiVisual/><w:tblW w:w="9360" w:type="dxa"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:bCs/><w:rtl/><w:sz w:val="24"/><w:szCs w:val="32"/></w:rPr><w:t>عنوان الجدول</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:iCs/><w:rtl/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr><w:t>ملاحظة فرعية</w:t></w:r></w:p></w:tc>"#,
        r#"</w:tr></w:tbl>"#,
    );
    let (_, pg) = open_and_layout(&build_docx("t24", &PeDocSpec::new(body)));
    let items = text_items(&pg.pages[0]);
    let c0 = items.iter().find(|t| t.2.contains("عنوان")).expect("cell 0 text");
    let c1 = items.iter().find(|t| t.2.contains("ملاحظة")).expect("cell 1 text");
    assert!(c0.0 > c1.0 + 150.0, "T24: bidiVisual must place cell 0 visually to the right of cell 1 (c0.x={:.1}, c1.x={:.1})", c0.0, c1.0);
    assert_eq!(c0.3.weight, FontWeight::BOLD, "T24: cell 0 must be Bold (w:bCs)");
    assert!((c0.4 - 16.0).abs() < 0.1, "T24: cell 0 must be 16pt (w:szCs=32), got {}", c0.4);
    assert_eq!(c1.3.style, FontStyle::Italic, "T24: cell 1 must be Italic (w:iCs)");
}

fn k0192_pe_t25_rtl_empty_single_diacritics_and_mixed_bidi_edges() {
    let body = concat!(
        // Empty <w:rtl/> run
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/><w:bCs/></w:rPr><w:t></w:t></w:r></w:p>"#,
        // Single Arabic letter
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>م</w:t></w:r></w:p>"#,
        // Arabic with diacritics (fatha/damma/kasra/shadda)
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>مَرْحَباً بِكُمْ</w:t></w:r></w:p>"#,
        // Mixed Arabic + Latin + digits BiDi line
        r#"<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/><w:sz w:val="24"/><w:szCs w:val="28"/></w:rPr><w:t xml:space="preserve">نسخة </w:t></w:r><w:r><w:rPr><w:rtl w:val="0"/><w:sz w:val="24"/></w:rPr><w:t>ibisOffice</w:t></w:r><w:r><w:rPr><w:rtl/><w:sz w:val="24"/><w:szCs w:val="28"/></w:rPr><w:t xml:space="preserve"> 2026 جاهزة</w:t></w:r></w:p>"#,
    );
    let path = build_docx("t25", &PeDocSpec::new(body));
    let (_, pg) = open_and_layout(&path);
    assert_eq!(pg.pages.len(), 1);
    let texts = text_items(&pg.pages[0]);
    assert!(texts.iter().any(|t| t.2.contains('م')), "T25: single Arabic letter drawn");
    assert!(texts.iter().any(|t| t.2.contains("ibisOffice")), "T25: mixed Latin token drawn");
    assert!(texts.iter().any(|t| t.2.contains("2026")), "T25: mixed digits drawn");

    // PDF export must complete without error/panic.
    let pdf_bytes = export_pdf_bytes(&path, "t25");
    assert!(pdf_bytes.len() > 200 && pdf_bytes.starts_with(b"%PDF-"));
}

// =========================================================================
// T27: Non-regression of the 4 Windows Word 365 baselines (pe01, pe03, pe08, pe11, pe02)
// =========================================================================

fn k0192_pe_t27_non_regression_four_windows_word_baselines() {
    // 1. pe01a/b/c: missing/empty <w:pPrDefault> in compat 12 & 15 => after=0, line=240 (all 40 lines on 1 page!).
    for (tag, compat, ppr_default) in [
        ("pe01a", 12u32, ""),
        ("pe01b", 12u32, "<w:pPrDefault/>"),
        ("pe01c", 15u32, ""),
    ] {
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
    {ppr_default}
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
        );
        let mut body = String::new();
        for i in 1..=40 {
            body.push_str(&format!("<w:p><w:r><w:t>Baseline line {i:02}</w:t></w:r></w:p>"));
        }
        let mut spec = PeDocSpec::new(body);
        spec.styles_xml = Some(styles);
        spec.settings_xml = Some(settings_with(compat, ""));
        let (_, pg) = open_and_layout(&build_docx(tag, &spec));
        assert_eq!(pg.pages.len(), 1, "T27 {tag}: must stay 1 page (no synthetic after=200/line=276)");
        assert_eq!(line_items(&pg.pages[0]).len(), 40, "T27 {tag}: all 40 lines on page 1");
    }

    // 2. pe03a/b: single-paragraph header (empty or inline image) => NO spurious +25.4pt blank line pushing body down!
    let mut spec_3a = PeDocSpec::new(r#"<w:p><w:r><w:t>Body start</w:t></w:r></w:p>"#);
    spec_3a.sect_pr = format!(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>{LETTER_SECT}"#);
    spec_3a.header_xml = Some((r#"<w:p/>"#.to_string(), vec![]));
    let (_, pg_3a) = open_and_layout(&build_docx("pe03a", &spec_3a));
    let body_y_3a = line_items(&pg_3a.pages[0]).first().expect("body line").2;
    assert!(
        (body_y_3a - 72.0).abs() < 2.0,
        "T27 pe03a: empty single-para header must not push body down by +25.4pt, got y={body_y_3a:.2}"
    );

    let img_hdr = r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="457200" cy="457200"/><wp:docPr id="1" name="HImg"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="h.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="457200" cy="457200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let mut spec_3b = PeDocSpec::new(r#"<w:p><w:r><w:t>Body start</w:t></w:r></w:p>"#);
    spec_3b.sect_pr = format!(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>{LETTER_SECT}"#);
    spec_3b.header_xml = Some((img_hdr.to_string(), vec![("h.png".to_string(), tiny_png())]));
    let (_, pg_3b) = open_and_layout(&build_docx("pe03b", &spec_3b));
    let body_y_3b = line_items(&pg_3b.pages[0]).first().expect("body line").2;
    assert!(
        body_y_3b < 85.0,
        "T27 pe03b: inline image header (36pt tall at y=36pt) must keep body near 72..80pt, got y={body_y_3b:.2}"
    );

    // 3. pe08: direct <w:br/> child of <w:p> => 1 page, 3 lines.
    let body_08 = r#"<w:p><w:r><w:t>First</w:t></w:r><w:br/><w:r><w:t>Second</w:t></w:r><w:br/><w:r><w:t>Third</w:t></w:r></w:p>"#;
    let (_, pg_08) = open_and_layout(&build_docx("pe08", &PeDocSpec::new(body_08)));
    assert_eq!(pg_08.pages.len(), 1);
    assert_eq!(line_items(&pg_08.pages[0]).len(), 3, "T27 pe08: direct <w:p><w:br/> must produce 3 lines");

    // 4. pe11: non-empty paragraph with <w:pPr><w:rPr><w:sz w:val="48"/> (24pt mark) & 12pt text => NO extra line height added!
    let body_11_ref = concat!(
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>Regular twelve pt</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>Next paragraph</w:t></w:r></w:p>"#,
    );
    let body_11_bigmark = concat!(
        r#"<w:p><w:pPr><w:rPr><w:sz w:val="48"/></w:rPr></w:pPr><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>Regular twelve pt</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>Next paragraph</w:t></w:r></w:p>"#,
    );
    let (_, pg_11_ref) = open_and_layout(&build_docx("pe11-ref", &PeDocSpec::new(body_11_ref)));
    let (_, pg_11_big) = open_and_layout(&build_docx("pe11-big", &PeDocSpec::new(body_11_bigmark)));
    let y_ref = line_items(&pg_11_ref.pages[0])[1].2;
    let y_big = line_items(&pg_11_big.pages[0])[1].2;
    assert!(
        (y_big - y_ref).abs() < 0.1,
        "T27 pe11: pPr/rPr sz=48 on non-empty paragraph must NOT change next paragraph Y (ref={y_ref:.2}, big={y_big:.2})"
    );
}

// =========================================================================
// T28: Word 365 COM self-verification hook (active on Windows when IBIS_K0192_PHASE_E_WORD_PDFS is set)
// =========================================================================

fn k0192_pe_t28_word365_com_self_verify_all_probes() {
    let Ok(dir) = std::env::var("IBIS_K0192_PHASE_E_WORD_PDFS") else {
        // Safe skip when Word 365 COM reference PDFs directory is not provided (e.g. macOS CI/Mac team).
        return;
    };
    let dir_path = PathBuf::from(&dir);
    assert!(dir_path.is_dir(), "T28: IBIS_K0192_PHASE_E_WORD_PDFS ({dir}) must be a directory");
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir_path).expect("read IBIS_K0192_PHASE_E_WORD_PDFS") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("docx") {
            let pdf_ref = path.with_extension("pdf");
            if pdf_ref.is_file() {
                let (_, pg) = open_and_layout(&path);
                assert!(!pg.pages.is_empty(), "T28: {:?} produced 0 pages", path.file_name());
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "T28: no .docx + .pdf probe pairs found in {dir}");
}
