// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase G automated tests (T01–T21, T23):
//! - G-D1 (T01–T05): complex field (`w:fldChar`) result-run `<w:rPr>` preservation & `<w:delInstrText>`/`<w:delText>` collection
//! - G-D2 (T06–T09): table row `w:trPr/w:gridBefore` & `w:gridAfter` model, layout placement, boundaries, roundtrip
//! - G-D3 (T10–T12): header/footer auto-width `<w:framePr>` container width & consecutive `yAlign="inline"` vertical stacking
//! - G-D4 (T13–T14): `<w:r><w:br/></w:r>` blank-line height from run formatting (not `<w:pPr><w:rPr>`), `pe11`/`pe08` non-regression
//! - G-D5 (T15–T17): negative `w:pgMar/@w:top` & `@w:bottom` fixed exact margin preservation & roundtrip
//! - G-D6 (T18–T20): footnote-aware `keep_lines`/`widow_control` (G-D6a), mixed-size Symbol bullet height (G-D6b), landscape large inline image pagination (G-D6c)
//! - T21: D1/D2 non-regression (`pg09a/b`, `pg05`, `pg12`, `pg03`, `pg13`)
//! - T23: Word 365 COM self-verification hook (`IBIS_K0192_PHASE_G_WORD_PDFS`)
//!
//! Design: `tasks/doc/test-design/K0192-phase-g-next-gaps.md`.
//! All fixtures below are synthetic fictional OOXML generated in-test.

use std::path::PathBuf;
use std::sync::Arc;

use super::flow_layout::{Item, Page, Pagination};
use crate::shell::scenario::Scenario;
use gpui_kit::{Font, FontStyle, FontWeight};
use ibis_doc_model::{Block, FlowDocument, FlowRunKind, Link, RevisionKind, Rgb};
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0192_pg_t01_complex_hyperlink_result_rpr", k0192_pg_t01_complex_hyperlink_result_rpr as fn()),
        ("docx::k0192_pg_t02_ins_wrapped_complex_hyperlink", k0192_pg_t02_ins_wrapped_complex_hyperlink),
        ("docx::k0192_pg_t03_ref_date_filename_pageref_and_del_field", k0192_pg_t03_ref_date_filename_pageref_and_del_field),
        ("docx::k0192_pg_t04_hyperlink_multi_result_runs_distinct_formats", k0192_pg_t04_hyperlink_multi_result_runs_distinct_formats),
        ("docx::k0192_pg_t05_field_boundaries_empty_nested_eq_form", k0192_pg_t05_field_boundaries_empty_nested_eq_form),
        ("docx::k0192_pg_t06_table_grid_before_after_pg08", k0192_pg_t06_table_grid_before_after_pg08),
        ("docx::k0192_pg_t07_table_fixed_grid_before_ea63_structure", k0192_pg_t07_table_fixed_grid_before_ea63_structure),
        ("docx::k0192_pg_t08_table_grid_before_after_boundaries_and_rtl", k0192_pg_t08_table_grid_before_after_boundaries_and_rtl),
        ("docx::k0192_pg_t09_table_grid_before_after_roundtrip", k0192_pg_t09_table_grid_before_after_roundtrip),
        ("docx::k0192_pg_t10_hf_auto_width_frame_right_align", k0192_pg_t10_hf_auto_width_frame_right_align),
        ("docx::k0192_pg_t11_hf_consecutive_inline_frames_stack", k0192_pg_t11_hf_consecutive_inline_frames_stack),
        ("docx::k0192_pg_t12_explicit_width_center_dropcap_body_frame_non_regression", k0192_pg_t12_explicit_width_center_dropcap_body_frame_non_regression),
        ("docx::k0192_pg_t13_run_br_blank_line_height_pg06", k0192_pg_t13_run_br_blank_line_height_pg06),
        ("docx::k0192_pg_t14_pe11_and_pe08_non_regression", k0192_pg_t14_pe11_and_pe08_non_regression),
        ("docx::k0192_pg_t15_negative_pgmar_fixed_exact_pg10", k0192_pg_t15_negative_pgmar_fixed_exact_pg10),
        ("docx::k0192_pg_t16_positive_pgmar_and_extreme_negative_boundaries", k0192_pg_t16_positive_pgmar_and_extreme_negative_boundaries),
        ("docx::k0192_pg_t17_negative_pgmar_roundtrip", k0192_pg_t17_negative_pgmar_roundtrip),
        ("docx::k0192_pg_t18_footnote_keep_lines_widow_control_deduction", k0192_pg_t18_footnote_keep_lines_widow_control_deduction),
        ("docx::k0192_pg_t19_symbol_bullet_mixed_size_verdana_10pt_and_12pt", k0192_pg_t19_symbol_bullet_mixed_size_verdana_10pt_and_12pt),
        ("docx::k0192_pg_t20_landscape_large_inline_image_no_blank_page", k0192_pg_t20_landscape_large_inline_image_no_blank_page),
        ("docx::k0192_pg_t21_d1_d2_non_regression_and_pg03_pg13", k0192_pg_t21_d1_d2_non_regression_and_pg03_pg13),
        ("docx::k0192_pg_t23_word365_com_self_verify_hook", k0192_pg_t23_word365_com_self_verify_hook),
        ("docx::k0192_h6_form_fields_are_shaded_on_the_screen", k0192_h6_form_fields_are_shaded_on_the_screen),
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

fn settings_with(compat: u32, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  {extra}
  <w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{compat}"/></w:compat>
</w:settings>"#
    )
}

struct PgDocSpec {
    body: String,
    sect_pr: String,
    styles_xml: Option<String>,
    settings_xml: Option<String>,
    numbering_xml: Option<String>,
    footnotes_xml: Option<String>,
    header_xml: Option<String>,
    footer_xml: Option<String>,
    media: Vec<(String, Vec<u8>)>,
}

impl PgDocSpec {
    fn new(body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            sect_pr: LETTER_SECT.to_string(),
            styles_xml: Some(default_styles()),
            settings_xml: Some(settings_with(15, "")),
            numbering_xml: None,
            footnotes_xml: None,
            header_xml: None,
            footer_xml: None,
            media: Vec::new(),
        }
    }
}

fn tiny_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(8, 8);
    for px in img.pixels_mut() {
        *px = image::Rgba([0x22, 0x55, 0x88, 255]);
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(encoder, img.as_raw(), 8, 8, image::ExtendedColorType::Rgba8).expect("encode png");
    out
}

fn build_docx(name: &str, spec: &PgDocSpec) -> PathBuf {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("create target/scenario-input");
    let path = dir.join(format!("k0192-pg-{name}.docx"));
    let mut zip = Writer::new();

    let mut overrides = String::from(
        r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
    );
    let mut rels = String::new();
    let mut rid_n = 1usize;

    if spec.styles_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#);
        rels.push_str(&format!(r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#));
        rid_n += 1;
    }
    if spec.settings_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#);
        rels.push_str(&format!(r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#));
        rid_n += 1;
    }
    if spec.numbering_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#);
        rels.push_str(&format!(r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#));
        rid_n += 1;
    }
    if spec.footnotes_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#);
        rels.push_str(&format!(r#"<Relationship Id="rId{rid_n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#));
        rid_n += 1;
    }
    if spec.header_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#);
        rels.push_str(r#"<Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#);
    }
    if spec.footer_xml.is_some() {
        overrides.push_str(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
        rels.push_str(r#"<Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#);
    }
    for (idx, (fname, _)) in spec.media.iter().enumerate() {
        rels.push_str(&format!(
            r#"<Relationship Id="rIdImg{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{fname}"/>"#,
            idx + 1
        ));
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
    if let Some(s) = &spec.numbering_xml {
        add_str("word/numbering.xml", s);
    }
    if let Some(s) = &spec.footnotes_xml {
        add_str("word/footnotes.xml", s);
    }
    if let Some(hdr) = &spec.header_xml {
        let hdr_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">{hdr}</w:hdr>"#
        );
        add_str("word/header1.xml", &hdr_xml);
    }
    if let Some(ftr) = &spec.footer_xml {
        let ftr_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:pic="{PIC_NS}">{ftr}</w:ftr>"#
        );
        add_str("word/footer1.xml", &ftr_xml);
    }
    for (fname, bytes) in &spec.media {
        zip.add(&format!("word/media/{fname}"), EntryMeta::new(), bytes).expect("zip media");
    }
    let bytes = zip.finish().expect("zip finish");
    crate::shell::scenario::write_input(&path, bytes).expect("write docx");
    path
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

fn text_items(page: &Page) -> Vec<(f32, f32, f32, String, Font, f32)> {
    page.items
        .iter()
        .filter_map(|it| match it {
            Item::Text { x, y, offsets, text, font, size, .. } => {
                let w = offsets.last().copied().unwrap_or(0.0);
                Some((*x, *y, w, text.to_string(), font.clone(), *size))
            }
            Item::Scaled { x, y, text, font, size, .. } => Some((*x, *y, 0.0, text.to_string(), font.clone(), *size)),
            _ => None,
        })
        .collect()
}

fn cell_items(page: &Page) -> Vec<(u32, u32, u32, f32, f32, f32, f32)> {
    page.items
        .iter()
        .filter_map(|it| match it {
            Item::Cell { row, col, span, x, y, w, h, .. } => Some((*row, *col, *span, *x, *y, *w, *h)),
            _ => None,
        })
        .collect()
}

fn save_roundtrip(path: &PathBuf) -> Vec<u8> {
    let out = path.with_extension("rt.docx");
    let mut s = Scenario::open(path.to_str().expect("utf8"));
    s.save_as(out.to_str().expect("utf8"));
    drop(s);
    let bytes = std::fs::read(&out).expect("read roundtrip docx");
    let _ = std::fs::remove_file(&out);
    bytes
}

// =========================================================================
// G-D1: Complex field (`w:fldChar`) result-run `<w:rPr>` & `<w:ins>`/`<w:del>` (T01–T05)
// =========================================================================

fn k0192_pg_t01_complex_hyperlink_result_rpr() {
    let body = concat!(
        r#"<w:p>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.com/spec" </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:rPr><w:b/><w:sz w:val="32"/><w:szCs w:val="32"/><w:color w:val="0070C0"/></w:rPr><w:t>Formatted Hyperlink Label</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"</w:p>"#,
    );
    let path = build_docx("t01-hyperlink", &PgDocSpec::new(body));
    let (doc, pages) = open_and_layout(&path);
    let Block::Paragraph(p) = &doc.body[0] else { panic!("expected paragraph") };
    let field_run = p.runs.iter().find(|r| matches!(r.kind, FlowRunKind::Field { .. })).expect("field run");
    assert!(field_run.style.bold, "T01: result run bold preserved");
    assert_eq!(field_run.style.size, 1600, "T01: result run 16pt (1600) preserved");
    assert_eq!(field_run.style.color, Rgb::from_rgb(0x00, 0x70, 0xC0), "T01: result run #0070C0 preserved");
    assert_eq!(field_run.link, Some(Link::Url("https://example.com/spec".into())), "T01: hyperlink URL preserved");

    let texts = text_items(&pages.pages[0]);
    let item = texts.iter().find(|t| t.3.contains("Formatted Hyperlink")).expect("drawn field text");
    assert_eq!(item.4.weight, FontWeight::BOLD, "T01: drawn font is bold");
    assert!((item.5 - 16.0).abs() < 0.05, "T01: drawn size is 16.0pt, got {}", item.5);
    let line_w = pages.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Item::Line { stops, .. } => stops.last().map(|(_, w)| *w),
            _ => None,
        })
        .unwrap_or(item.2);
    assert!(line_w > 195.0, "T01: bold 16pt width must exceed 12pt regular (~157pt), got {line_w:.2}");
}

fn k0192_pg_t02_ins_wrapped_complex_hyperlink() {
    let body = concat!(
        r#"<w:p><w:ins w:id="1" w:author="Reviewer" w:date="2026-12-13T00:00:00Z">"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.com/ins" </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:rPr><w:b/><w:sz w:val="32"/></w:rPr><w:t>Inserted Link</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"</w:ins></w:p>"#,
    );
    let path = build_docx("t02-ins-hyperlink", &PgDocSpec::new(body));
    let (doc, pages) = open_and_layout(&path);
    let Block::Paragraph(p) = &doc.body[0] else { panic!("expected paragraph") };
    let field_run = p.runs.iter().find(|r| matches!(r.kind, FlowRunKind::Field { .. })).expect("ins field run");
    assert!(field_run.style.bold, "T02: bold kept inside w:ins");
    assert_eq!(field_run.style.size, 1600, "T02: 16pt kept inside w:ins");
    assert_eq!(field_run.revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Insert), "T02: Insert revision preserved");
    let has_rev_bar = pages.pages[0].items.iter().any(|it| matches!(it, Item::Rect { x, w, h, .. } if *x < 72.0 && *w <= 3.0 && *h > 5.0));
    assert!(has_rev_bar, "T02: revision bar emitted");
}

fn k0192_pg_t03_ref_date_filename_pageref_and_del_field() {
    let field_xml = |instr: &str, shown: &str, sz: u32| {
        format!(
            concat!(
                r#"<w:p>"#,
                r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
                r#"<w:r><w:instrText xml:space="preserve"> {instr} </w:instrText></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                r#"<w:r><w:rPr><w:b/><w:sz w:val="{sz}"/></w:rPr><w:t>{shown}</w:t></w:r>"#,
                r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
                r#"</w:p>"#,
            ),
            instr = instr,
            shown = shown,
            sz = sz,
        )
    };
    let del_field = concat!(
        r#"<w:p><w:del w:id="2" w:author="Reviewer" w:date="2026-12-13T00:00:00Z">"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:delInstrText xml:space="preserve"> HYPERLINK "https://example.com/del" </w:delInstrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:rPr><w:b/><w:sz w:val="32"/></w:rPr><w:delText>Deleted Field Text</w:delText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"</w:del></w:p>"#,
    );
    let body = format!(
        "{}{}{}{}{}",
        field_xml("REF bm1", "RefResult", 36),
        field_xml("DATE", "2026-12-14", 36),
        field_xml("FILENAME", "sample.docx", 36),
        field_xml("PAGEREF bm1", "7", 36),
        del_field,
    );
    let path = build_docx("t03-fields-and-del", &PgDocSpec::new(body));
    let (doc, pages) = open_and_layout(&path);
    for idx in 0..4 {
        let Block::Paragraph(p) = &doc.body[idx] else { panic!("para {idx}") };
        let run = &p.runs[0];
        assert!(run.style.bold, "T03 para {idx}: bold preserved");
        assert_eq!(run.style.size, 1800, "T03 para {idx}: 18pt preserved");
    }
    let Block::Paragraph(p_del) = &doc.body[4] else { panic!("del para") };
    let del_run = p_del.runs.iter().find(|r| matches!(r.kind, FlowRunKind::Field { .. })).expect("del field run");
    assert!(del_run.style.bold, "T03 del: bold preserved");
    assert_eq!(del_run.style.size, 1600, "T03 del: 16pt preserved");
    assert_eq!(del_run.revision.as_ref().map(|r| &r.kind), Some(&RevisionKind::Delete), "T03 del: Delete revision preserved");
    match &del_run.kind {
        FlowRunKind::Field { shown, .. } => assert_eq!(shown, "Deleted Field Text", "T03 del: delText collected"),
        other => panic!("T03 del: expected Field, got {other:?}"),
    }
    let texts = text_items(&pages.pages[0]);
    assert!(texts.iter().any(|t| t.3.contains("Deleted Field Text") && (t.5 - 16.0).abs() < 0.05), "T03 del: rendered at 16pt");
}

fn k0192_pg_t04_hyperlink_multi_result_runs_distinct_formats() {
    let body = concat!(
        r#"<w:p>"#,
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
        r#"<w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.com/multi" </w:instrText></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        r#"<w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t xml:space="preserve">Normal </w:t></w:r>"#,
        r#"<w:r><w:rPr><w:b/><w:i/><w:sz w:val="32"/><w:color w:val="C00000"/></w:rPr><w:t>Accent</w:t></w:r>"#,
        r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        r#"</w:p>"#,
    );
    let path = build_docx("t04-multi-run-link", &PgDocSpec::new(body));
    let (doc, pages) = open_and_layout(&path);
    let Block::Paragraph(p) = &doc.body[0] else { panic!("expected paragraph") };
    assert!(p.runs.len() >= 2, "T04: distinct result runs preserved (got {})", p.runs.len());
    assert!(!p.runs[0].style.bold && p.runs[0].style.size == 1200, "T04 run 1: normal 12pt");
    assert!(p.runs[1].style.bold && p.runs[1].style.italic && p.runs[1].style.size == 1600, "T04 run 2: bold italic 16pt");
    assert_eq!(p.runs[1].style.color, Rgb::from_rgb(0xC0, 0x00, 0x00), "T04 run 2: red color");
    assert_eq!(p.runs[0].link, p.runs[1].link, "T04: both runs share hyperlink target");

    let texts = text_items(&pages.pages[0]);
    let accent = texts.iter().find(|t| t.3.contains("Accent")).expect("Accent drawn");
    assert_eq!(accent.4.weight, FontWeight::BOLD);
    assert_eq!(accent.4.style, FontStyle::Italic);
    assert!((accent.5 - 16.0).abs() < 0.05);

    // Unedited roundtrip must succeed cleanly (atom_count matches read.atoms).
    let rt = save_roundtrip(&path);
    assert!(rt.starts_with(b"PK"), "T04: clean roundtrip zip");
}

fn k0192_pg_t05_field_boundaries_empty_nested_eq_form() {
    let body = concat!(
        // Empty-result PAGE
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        // PAGE without separate
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        // Nested IF containing PAGE
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> IF </w:instrText></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:instrText> = 1 "One" "Many" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>One</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        // EQ \o enclosure
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> EQ \o\ac(○,1) </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        // FORMTEXT & FORMCHECKBOX
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="Text1"/><w:enabled/><w:textInput/></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Hello</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="Check1"/><w:enabled/><w:checkBox><w:sizeAuto/><w:default w:val="1"/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
    );
    let path = build_docx("t05-field-edges", &PgDocSpec::new(body));
    let (doc, pages) = open_and_layout(&path);
    assert_eq!(doc.body.len(), 6, "T05: all 6 boundary field paragraphs parsed");
    assert_eq!(pages.pages.len(), 1, "T05: laid out without panic");
}

/// フォーム フィールドの網かけ (K0192 Phase H6, H6-4): grey behind the field on the screen, unless the document says `w:doNotShadeFormData`; the run keeps no highlight
/// (that the PDF has none is `k0192_phase_h6::t13` and `t14`). A FORMTEXT with nothing in it has no text and no shading.
fn k0192_h6_form_fields_are_shaded_on_the_screen() {
    let field = |data: &str, name: &str, result: &str| {
        format!(
            r#"<w:p><w:r><w:t>Label </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="F"/><w:enabled/>{data}</w:ffData></w:fldChar></w:r><w:r><w:instrText> {name} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{result}<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
        )
    };
    let body = [
        field("<w:textInput/>", "FORMTEXT", "<w:r><w:t>Hello</w:t></w:r>"),
        field("<w:textInput/>", "FORMTEXT", ""),
        field(r#"<w:checkBox><w:sizeAuto/><w:default w:val="1"/></w:checkBox>"#, "FORMCHECKBOX", ""),
    ]
    .concat();
    for (setting, shaded) in [("", true), ("<w:doNotShadeFormData/>", false)] {
        let mut spec = PgDocSpec::new(body.clone());
        spec.settings_xml = Some(settings_with(15, setting));
        let path = build_docx(if shaded { "h6-shaded" } else { "h6-not-shaded" }, &spec);
        let (doc, pages) = open_and_layout(&path);
        assert_eq!(doc.do_not_shade_form_data, !shaded);
        let grey: gpui_kit::Hsla = gpui_kit::rgb(0xd9d9d9).into();
        let widths: Vec<f32> = pages.pages[0]
            .items
            .iter()
            .filter_map(|i| if let Item::Rect { w, color, .. } = i { (*color == grey).then_some(*w) } else { None })
            .collect();
        assert_eq!(widths.len(), if shaded { 2 } else { 0 }, "the text and the check box, not the empty field: {widths:?}");
        for b in &doc.body {
            let Block::Paragraph(p) = b else { continue };
            assert!(p.runs.iter().all(|r| r.style.highlight.is_none()), "the shading is no format of the run");
            assert_eq!(p.text().chars().count(), p.runs.iter().map(|r| r.len()).sum::<usize>(), "the paragraph's text is as long as its runs");
        }
    }
}

// =========================================================================
// G-D2: Table `w:gridBefore` / `w:gridAfter` (T06–T09)
// =========================================================================

fn pg08_table_body() -> &'static str {
    concat!(
        r#"<w:tbl>"#,
        r#"<w:tblPr><w:tblW w:w="9000" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblBorders>"#,
        r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"<w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/>"#,
        r#"</w:tblBorders></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="3000"/><w:gridCol w:w="5000"/></w:tblGrid>"#,
        // Row 0: gridBefore=1, gridSpan=2, tcW=8000 (400 pt)
        r#"<w:tr><w:trPr><w:gridBefore w:val="1"/><w:wBefore w:w="1000" w:type="dxa"/></w:trPr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="8000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Row zero offset by gridBefore one column</w:t></w:r></w:p></w:tc></w:tr>"#,
        // Row 1: complete row 4000 (span 2) + 5000 (span 1)
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Row1A+B</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Row1C</w:t></w:r></w:p></w:tc></w:tr>"#,
        // Row 2: gridAfter=1 (cols 0 and 1 only)
        r#"<w:tr><w:trPr><w:gridAfter w:val="1"/><w:wAfter w:w="5000" w:type="dxa"/></w:trPr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>R2A</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>R2B</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
        r#"<w:p><w:r><w:t>After table marker</w:t></w:r></w:p>"#,
    )
}

fn k0192_pg_t06_table_grid_before_after_pg08() {
    let path = build_docx("t06-pg08", &PgDocSpec::new(pg08_table_body()));
    let (doc, pages) = open_and_layout(&path);
    let Block::Table(tbl) = &doc.body[0] else { panic!("expected table") };
    assert_eq!(tbl.rows[0].grid_before, 1, "T06: row 0 grid_before=1");
    assert_eq!(tbl.rows[2].grid_after, 1, "T06: row 2 grid_after=1");

    let cells = cell_items(&pages.pages[0]);
    let r0c0 = cells.iter().find(|c| c.0 == 0).expect("row 0 cell");
    assert_eq!(r0c0.1, 1, "T06: row 0 cell placed at grid col 1");
    // Left margin 72 pt + col 0 width 50 pt = 122 pt.
    assert!((r0c0.3 - 122.0).abs() < 1.5, "T06: row 0 cell x near 122 pt, got {:.2}", r0c0.3);
    assert!((r0c0.5 - 400.0).abs() < 1.5, "T06: row 0 cell width near 400 pt, got {:.2}", r0c0.5);

    let after = text_items(&pages.pages[0]).into_iter().find(|t| t.3.contains("After table marker")).expect("after table");
    // Row 0 stays 1 line => after table text near y=116..126, NOT pushed down by +14 pt wrap.
    assert!(after.1 < 130.0, "T06: row 0 did not wrap onto 2 lines (after y={:.2})", after.1);
}

fn k0192_pg_t07_table_fixed_grid_before_ea63_structure() {
    let body = concat!(
        r#"<w:tbl>"#,
        r#"<w:tblPr><w:tblW w:w="10609" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="7"/><w:gridCol w:w="3780"/><w:gridCol w:w="6822"/></w:tblGrid>"#,
        r#"<w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="10602" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Span across cols 1 and 2</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="10602" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Second offset row</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3787" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Left 3787</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="6822" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Right 6822</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
    );
    let mut spec = PgDocSpec::new(body);
    spec.sect_pr = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="720" w:bottom="1440" w:left="720" w:header="720" w:footer="720" w:gutter="0"/>"#.into();
    let path = build_docx("t07-ea63", &spec);
    let (_, pages) = open_and_layout(&path);
    let cells = cell_items(&pages.pages[0]);
    let r0 = cells.iter().find(|c| c.0 == 0).expect("row 0");
    assert!(r0.5 > 500.0, "T07: row 0 width must be ~530pt (10602 dxa), not ~189pt, got {:.2}", r0.5);
    let r2_cells: Vec<_> = cells.iter().filter(|c| c.0 == 2).collect();
    assert_eq!(r2_cells.len(), 2);
    assert!((r2_cells[0].5 - 189.35).abs() < 2.0, "T07: row 2 left cell ~189.35pt, got {:.2}", r2_cells[0].5);
    assert!((r2_cells[1].5 - 341.10).abs() < 2.0, "T07: row 2 right cell ~341.10pt, got {:.2}", r2_cells[1].5);
}

fn k0192_pg_t08_table_grid_before_after_boundaries_and_rtl() {
    let body = concat!(
        r#"<w:tbl>"#,
        r#"<w:tblPr><w:tblW w:w="6000" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
        r#"<w:tr><w:trPr><w:gridBefore w:val="5"/></w:trPr><w:tc><w:p><w:r><w:t>Over before</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:trPr><w:gridBefore w:val="2"/></w:trPr><w:tc><w:tcPr><w:gridSpan w:val="4"/></w:tcPr><w:p><w:r><w:t>Over span</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"<w:tr><w:trPr><w:gridAfter w:val="9"/></w:trPr><w:tc><w:p><w:r><w:t>Over after</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
        // RTL bidiVisual table with gridBefore
        r#"<w:tbl>"#,
        r#"<w:tblPr><w:bidiVisual/><w:tblW w:w="6000" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>"#,
        r#"<w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:p><w:r><w:t>RTL offset</w:t></w:r></w:p></w:tc></w:tr>"#,
        r#"</w:tbl>"#,
    );
    let path = build_docx("t08-grid-bounds", &PgDocSpec::new(body));
    let (_, pages) = open_and_layout(&path);
    assert_eq!(pages.pages.len(), 1, "T08: clamped safely without panic");
}

fn k0192_pg_t09_table_grid_before_after_roundtrip() {
    let path = build_docx("t09-grid-rt", &PgDocSpec::new(pg08_table_body()));
    let rt_bytes = save_roundtrip(&path);
    let rt_path = crate::shell::scenario::repo_root().join("target/scenario-input/k0192-pg-t09-rt-out.docx");
    crate::shell::scenario::write_input(&rt_path, &rt_bytes).expect("write rt docx");
    let (doc_after, pages_after) = open_and_layout(&rt_path);
    let Block::Table(tbl) = &doc_after.body[0] else { panic!("expected table after rt") };
    assert_eq!(tbl.rows[0].grid_before, 1, "T09: gridBefore survived roundtrip");
    assert_eq!(tbl.rows[2].grid_after, 1, "T09: gridAfter survived roundtrip");
    let r0 = cell_items(&pages_after.pages[0]).into_iter().find(|c| c.0 == 0).expect("row 0 cell after rt");
    assert_eq!(r0.1, 1);
    assert!((r0.3 - 122.0).abs() < 1.5, "T09: layout x preserved after roundtrip, got {:.2}", r0.3);
}

// =========================================================================
// G-D3: Header/footer `<w:framePr>` width, alignment, and inline stacking (T10–T12)
// =========================================================================

fn line_right_near_xy(page: &Page, x_hint: f32, y_hint: f32) -> Option<f32> {
    page.items.iter().find_map(|it| match it {
        Item::Line { x, y, h, stops, .. }
            if y_hint >= *y - 2.0 && y_hint <= *y + *h + 4.0 && (x_hint - *x).abs() < 10.0 =>
        {
            Some(*x + stops.last().map_or(0.0, |(_, w)| *w))
        }
        _ => None,
    })
}

fn k0192_pg_t10_hf_auto_width_frame_right_align() {
    let hdr = concat!(
        r#"<w:p><w:pPr>"#,
        r#"<w:framePr w:vAnchor="margin" w:yAlign="inline"/>"#,
        r#"<w:jc w:val="right"/>"#,
        r#"</w:pPr><w:r><w:t>Right Aligned Header Frame</w:t></w:r></w:p>"#,
    );
    let mut spec = PgDocSpec::new(r#"<w:p><w:r><w:t>Body text</w:t></w:r></w:p>"#);
    spec.sect_pr = format!(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>{LETTER_SECT}"#);
    spec.header_xml = Some(hdr.into());
    let path = build_docx("t10-hf-frame-right", &spec);
    let (_, pages) = open_and_layout(&path);
    let texts = text_items(&pages.pages[0]);
    let item = texts.iter().find(|t| t.3.contains("Right Aligned Header Frame")).expect("header frame text");
    let right_edge = line_right_near_xy(&pages.pages[0], item.0, item.1).unwrap_or(item.0 + item.2);
    // Letter 612pt - 72pt right margin = 540pt. Must align near right margin, NOT stuck at x=72pt.
    assert!(item.0 > 300.0, "T10: right-aligned auto-width frame must not stick at left margin 72pt, got x={:.2}", item.0);
    assert!((right_edge - 540.0).abs() < 2.0, "T10: right edge near 540pt, got {:.2}", right_edge);
}

fn k0192_pg_t11_hf_consecutive_inline_frames_stack() {
    let hdr = concat!(
        r#"<w:p><w:pPr>"#,
        r#"<w:framePr w:vAnchor="margin" w:yAlign="inline"/>"#,
        r#"<w:spacing w:after="240"/>"#,
        r#"<w:jc w:val="right"/>"#,
        r#"</w:pPr><w:r><w:t>First Inline Frame</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr>"#,
        r#"<w:framePr w:hAnchor="margin" w:xAlign="right" w:vAnchor="margin" w:yAlign="inline"/>"#,
        r#"</w:pPr><w:r><w:t>Second Inline Frame</w:t></w:r></w:p>"#,
    );
    let mut spec = PgDocSpec::new(r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#);
    spec.sect_pr = format!(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>{LETTER_SECT}"#);
    spec.header_xml = Some(hdr.into());
    let path = build_docx("t11-hf-frame-stack", &spec);
    let (_, pages) = open_and_layout(&path);
    let texts = text_items(&pages.pages[0]);
    let first = texts.iter().find(|t| t.3.contains("First Inline Frame")).expect("first frame");
    let second = texts.iter().find(|t| t.3.contains("Second Inline Frame")).expect("second frame");
    assert!(
        second.1 > first.1 + 12.0,
        "T11: second yAlign=inline frame must stack below first (first y={:.2}, second y={:.2})",
        first.1,
        second.1
    );
    let second_right = line_right_near_xy(&pages.pages[0], second.0, second.1).unwrap_or(second.0 + second.2);
    assert!(
        (second_right - 540.0).abs() < 2.0,
        "T11: second frame keeps xAlign=right near 540pt, got {:.2}",
        second_right
    );
}

fn k0192_pg_t12_explicit_width_center_dropcap_body_frame_non_regression() {
    let body = concat!(
        // Explicit width frame
        r#"<w:p><w:pPr><w:framePr w:w="2880" w:hAnchor="margin" w:x="720" w:vAnchor="text" w:y="0"/></w:pPr><w:r><w:t>Explicit width frame</w:t></w:r></w:p>"#,
        // Centered auto-width frame (`xAlign="center"` must still measure content width)
        r#"<w:p><w:pPr><w:framePr w:hAnchor="margin" w:xAlign="center" w:vAnchor="margin" w:y="1440"/></w:pPr><w:r><w:t>Centered</w:t></w:r></w:p>"#,
        // Drop cap paragraph
        r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3"/></w:pPr><w:r><w:t>Drop cap paragraph body text.</w:t></w:r></w:p>"#,
    );
    let path = build_docx("t12-frame-nonreg", &PgDocSpec::new(body));
    let (_, pages) = open_and_layout(&path);
    let texts = text_items(&pages.pages[0]);
    let exp = texts.iter().find(|t| t.3.contains("Explicit width frame")).expect("explicit");
    assert!((exp.0 - 108.0).abs() < 3.0, "T12: explicit x=36pt from margin 72pt => 108pt, got {:.2}", exp.0);
    let cen = texts.iter().find(|t| t.3.contains("Centered")).expect("centered");
    let mid = cen.0 + cen.2 / 2.0;
    assert!((mid - 306.0).abs() < 5.0, "T12: centered auto-width frame centered on page 306pt, got {:.2}", mid);
}

// =========================================================================
// G-D4: `<w:r><w:br/></w:r>` blank line height (T13–T14)
// =========================================================================

fn k0192_pg_t13_run_br_blank_line_height_pg06() {
    // Use 10pt default font, pPr/rPr sz=28 (14pt), body runs sz=20 (10pt), blank lines via <w:r><w:br/></w:r> and <w:r><w:rPr><w:sz val="20"/></w:rPr><w:br/><w:t>.
    let styles_10pt = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let body_ref = concat!(
        r#"<w:p>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>Line 1</w:t></w:r>"#,
        r#"<w:r><w:br/></w:r>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:br/><w:t>Line 3</w:t></w:r>"#,
        r#"</w:p>"#,
    );
    let body_bigmark = concat!(
        r#"<w:p><w:pPr><w:rPr><w:sz w:val="28"/></w:rPr></w:pPr>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>Line 1</w:t></w:r>"#,
        r#"<w:r><w:br/></w:r>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:br/><w:t>Line 3</w:t></w:r>"#,
        r#"</w:p>"#,
    );
    let body_explicit_40 = concat!(
        r#"<w:p>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>Top</w:t></w:r>"#,
        r#"<w:r><w:br/></w:r>"#,
        r#"<w:r><w:rPr><w:sz w:val="40"/></w:rPr><w:br/></w:r>"#,
        r#"<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>After20ptBr</w:t></w:r>"#,
        r#"</w:p>"#,
    );
    let mut s_ref = PgDocSpec::new(body_ref);
    s_ref.styles_xml = Some(styles_10pt.clone());
    let mut s_big = PgDocSpec::new(body_bigmark);
    s_big.styles_xml = Some(styles_10pt.clone());
    let mut s_40 = PgDocSpec::new(body_explicit_40);
    s_40.styles_xml = Some(styles_10pt);

    let (_, pg_ref) = open_and_layout(&build_docx("t13-br-ref", &s_ref));
    let (_, pg_big) = open_and_layout(&build_docx("t13-br-bigmark", &s_big));
    let (_, pg_40) = open_and_layout(&build_docx("t13-br-sz40", &s_40));

    let y_ref = text_items(&pg_ref.pages[0]).into_iter().find(|t| t.3.contains("Line 3")).expect("Line 3 ref").1;
    let y_big = text_items(&pg_big.pages[0]).into_iter().find(|t| t.3.contains("Line 3")).expect("Line 3 big").1;
    assert!(
        (y_big - y_ref).abs() < 0.2,
        "T13: pPr/rPr sz=28 must NOT inflate <w:r><w:br/></w:r> blank line (ref={y_ref:.2}, big={y_big:.2})"
    );

    let lines_40 = line_items(&pg_40.pages[0]);
    assert!(lines_40.len() >= 3, "T13 sz=40: expected 3 lines, got {}", lines_40.len());
    // Line index 1 is the blank line ended by <w:r><w:rPr><w:sz val="40"/></w:rPr><w:br/></w:r> => ~23pt (20pt Arial), well above 10pt (~11.5pt).
    assert!(lines_40[1].3 > 20.0, "T13: explicit sz=40 on <w:br/> run must use 20pt height, got {:.2}", lines_40[1].3);
}

fn k0192_pg_t14_pe11_and_pe08_non_regression() {
    let body_pe11 = concat!(
        r#"<w:p><w:pPr><w:rPr><w:sz w:val="48"/></w:rPr></w:pPr></w:p>"#,
        r#"<w:p><w:r><w:t>After empty 24pt para</w:t></w:r></w:p>"#,
    );
    let (_, pg_11) = open_and_layout(&build_docx("t14-pe11-empty", &PgDocSpec::new(body_pe11)));
    let l11 = line_items(&pg_11.pages[0]);
    assert!(l11[0].3 > 24.0, "T14 pe11: truly empty paragraph keeps pPr/rPr 24pt height, got {:.2}", l11[0].3);

    let body_pe08 = r#"<w:p><w:r><w:t>First</w:t></w:r><w:br/><w:r><w:t>Second</w:t></w:r><w:br/><w:r><w:t>Third</w:t></w:r></w:p>"#;
    let (_, pg_08) = open_and_layout(&build_docx("t14-pe08", &PgDocSpec::new(body_pe08)));
    assert_eq!(line_items(&pg_08.pages[0]).len(), 3, "T14 pe08: direct <w:p><w:br/> keeps 3 lines");
}

// =========================================================================
// G-D5: Negative `w:pgMar/@w:top` & `@w:bottom` fixed exact margin (T15–T17)
// =========================================================================

fn pg10_spec(top: i32, bottom: i32) -> PgDocSpec {
    let hdr = (1..=5).map(|i| format!(r#"<w:p><w:r><w:t>Tall header line {i}</w:t></w:r></w:p>"#)).collect::<String>();
    let ftr = (1..=4).map(|i| format!(r#"<w:p><w:r><w:t>Tall footer line {i}</w:t></w:r></w:p>"#)).collect::<String>();
    let mut body = String::new();
    for i in 1..=55 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>Body line {i:02}</w:t></w:r></w:p>"#));
    }
    let mut spec = PgDocSpec::new(body);
    spec.sect_pr = format!(
        r#"<w:headerReference w:type="default" r:id="rIdHdr1"/><w:footerReference w:type="default" r:id="rIdFtr1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="{top}" w:right="1440" w:bottom="{bottom}" w:left="1440" w:header="360" w:footer="360" w:gutter="0"/>"#
    );
    spec.header_xml = Some(hdr);
    spec.footer_xml = Some(ftr);
    spec
}

fn k0192_pg_t15_negative_pgmar_fixed_exact_pg10() {
    let path = build_docx("t15-pg10-neg", &pg10_spec(-1134, -1134));
    let (doc, pages) = open_and_layout(&path);
    assert!(doc.page.top_exact && doc.page.bottom_exact, "T15: top_exact and bottom_exact set");
    let first_body = line_items(&pages.pages[0])
        .into_iter()
        .find(|l| l.2 > 40.0)
        .expect("first body line");
    // -1134 twips = 56.7 pt exact top margin (must NOT be pushed down to ~87pt by 5-line header).
    assert!(
        (first_body.2 - 56.7).abs() < 1.0,
        "T15: negative top margin keeps body start at 56.7pt, got {:.2}",
        first_body.2
    );
    // Body lines on page 1 must reach near 792 - 56.7 = 735.3pt without being pushed up by the 4-line footer (~74pt).
    let max_body_bottom = line_items(&pages.pages[0])
        .iter()
        .filter(|l| l.2 > 50.0 && l.2 < 740.0)
        .map(|l| l.2 + l.3)
        .fold(0.0f32, f32::max);
    assert!(
        max_body_bottom > 715.0,
        "T15: negative bottom margin keeps body extending near 735pt, got {:.2}",
        max_body_bottom
    );
}

fn k0192_pg_t16_positive_pgmar_and_extreme_negative_boundaries() {
    // Positive top=1134 with 5-line header MUST still push body down past header (~87pt).
    let (_, pg_pos) = open_and_layout(&build_docx("t16-pos", &pg10_spec(1134, 1134)));
    let first_pos = line_items(&pg_pos.pages[0]).into_iter().find(|l| l.2 > 50.0).expect("pos body");
    assert!(first_pos.2 > 80.0, "T16: positive top margin still pushed by tall header, got {:.2}", first_pos.2);

    // Extreme negative top=-20000 exceeds page height => safe fallback, no panic.
    let (doc_ext, pg_ext) = open_and_layout(&build_docx("t16-ext", &pg10_spec(-20000, -1134)));
    assert!(!doc_ext.page.top_exact && !doc_ext.page.bottom_exact, "T16: extreme negative resets exact flags");
    assert!(!pg_ext.pages.is_empty());

    // Mixed: top="-1134" (exact) + bottom="1440" (positive, pushed by footer).
    let (doc_mix, pg_mix) = open_and_layout(&build_docx("t16-mix", &pg10_spec(-1134, 1440)));
    assert!(doc_mix.page.top_exact && !doc_mix.page.bottom_exact);
    let first_mix = line_items(&pg_mix.pages[0]).into_iter().find(|l| l.2 > 40.0).expect("mix body");
    assert!((first_mix.2 - 56.7).abs() < 1.0, "T16 mix: top stays exact at 56.7pt, got {:.2}", first_mix.2);
}

fn k0192_pg_t17_negative_pgmar_roundtrip() {
    let path = build_docx("t17-neg-rt", &pg10_spec(-1134, -1134));
    let rt_bytes = save_roundtrip(&path);
    let zip = ibis_formats::zip::Archive::new(&rt_bytes).expect("open rt zip");
    let doc_xml = String::from_utf8(zip.read("word/document.xml").unwrap().unwrap()).unwrap();
    assert!(doc_xml.contains(r#"w:top="-1134""#), "T17: roundtrip preserves negative w:top");
    assert!(doc_xml.contains(r#"w:bottom="-1134""#), "T17: roundtrip preserves negative w:bottom");

    let rt_path = crate::shell::scenario::repo_root().join("target/scenario-input/k0192-pg-t17-rt-out.docx");
    crate::shell::scenario::write_input(&rt_path, &rt_bytes).expect("write rt docx");
    let (doc_after, pages_after) = open_and_layout(&rt_path);
    assert!(doc_after.page.top_exact && doc_after.page.bottom_exact);
    let first_body = line_items(&pages_after.pages[0]).into_iter().find(|l| l.2 > 40.0).expect("rt body");
    assert!((first_body.2 - 56.7).abs() < 1.0, "T17: reopened body start stays at 56.7pt, got {:.2}", first_body.2);
}

// =========================================================================
// G-D6: Footnote keep_lines/widow_control, Symbol mixed-size, landscape image (T18–T20)
// =========================================================================

fn k0192_pg_t18_footnote_keep_lines_widow_control_deduction() {
    // Letter 792pt, top=bottom=72pt => frame.bottom = 720pt.
    // Fill most of page 1 with lines + footnote 1 (2 lines), then add a 4-line widowControl paragraph
    // whose line 2 references a 3-line footnote 2, plus a keepLines paragraph with a 3-line footnote 3.
    let footnotes = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="{W_NS}">
  <w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>
  <w:footnote w:id="1"><w:p><w:r><w:t>Existing footnote line one.</w:t></w:r></w:p><w:p><w:r><w:t>Existing footnote line two.</w:t></w:r></w:p></w:footnote>
  <w:footnote w:id="2"><w:p><w:r><w:t>Second note line 1.</w:t></w:r></w:p><w:p><w:r><w:t>Second note line 2.</w:t></w:r></w:p><w:p><w:r><w:t>Second note line 3.</w:t></w:r></w:p></w:footnote>
  <w:footnote w:id="3"><w:p><w:r><w:t>KeepLines note line 1.</w:t></w:r></w:p><w:p><w:r><w:t>KeepLines note line 2.</w:t></w:r></w:p><w:p><w:r><w:t>KeepLines note line 3.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#
    );
    let mut body = String::from(
        r#"<w:p><w:r><w:t>Lead paragraph with note</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#,
    );
    for i in 1..=39 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>Filler line {i:02}</w:t></w:r></w:p>"#));
    }
    // 4-line widowControl paragraph with footnote 2 on line 2
    body.push_str(concat!(
        r#"<w:p><w:pPr><w:widowControl/></w:pPr>"#,
        r#"<w:r><w:t>Widow line 1</w:t></w:r><w:r><w:br/></w:r>"#,
        r#"<w:r><w:t>Widow line 2 with note</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:br/></w:r>"#,
        r#"<w:r><w:t>Widow line 3</w:t></w:r><w:r><w:br/></w:r>"#,
        r#"<w:r><w:t>Widow line 4</w:t></w:r></w:p>"#,
    ));
    // keepLines paragraph with footnote 3 near page 2 bottom
    for i in 1..=38 {
        body.push_str(&format!(r#"<w:p><w:r><w:t>Page2 filler {i:02}</w:t></w:r></w:p>"#));
    }
    body.push_str(concat!(
        r#"<w:p><w:pPr><w:keepLines/></w:pPr>"#,
        r#"<w:r><w:t>KeepLines 1</w:t></w:r><w:r><w:br/></w:r>"#,
        r#"<w:r><w:t>KeepLines 2 with note</w:t></w:r><w:r><w:footnoteReference w:id="3"/></w:r><w:r><w:br/></w:r>"#,
        r#"<w:r><w:t>KeepLines 3</w:t></w:r></w:p>"#,
    ));
    let mut spec = PgDocSpec::new(body);
    spec.footnotes_xml = Some(footnotes);
    let path = build_docx("t18-fn-widow-keep", &spec);
    let (_, pages) = open_and_layout(&path);

    // Every page's body lines must stay above the footnote separator (no body/footnote overlap).
    for (pi, page) in pages.pages.iter().enumerate() {
        let sep_y = page.items.iter().find_map(|it| match it {
            Item::Stroke { y, .. } if *y > 400.0 => Some(*y),
            _ => None,
        });
        if let Some(sy) = sep_y {
            let max_body_line_y = page
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Line { y, h, .. } if *y < sy - 1.0 => Some(*y + *h),
                    _ => None,
                })
                .fold(0.0f32, f32::max);
            assert!(
                max_body_line_y <= sy + 2.0,
                "T18 page {}: body line bottom ({:.2}) overlaps footnote separator ({:.2})",
                pi + 1,
                max_body_line_y,
                sy
            );
        }
    }
    // Verify structural single-formula unification: keep_lines & widow_control both call `footnote_overflow`.
    let src = std::fs::read_to_string(crate::shell::scenario::repo_root().join("crates/ibis-office-docx/src/flow_layout.rs")).expect("read flow_layout.rs");
    assert!(src.matches("footnote_overflow(").count() >= 3, "T18 rule: keep_lines, widow_control, and placement loop share footnote_overflow");
}

fn k0192_pg_t19_symbol_bullet_mixed_size_verdana_10pt_and_12pt() {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="bullet"/>
      <w:lvlText w:val="&#xF0B7;"/>
      <w:lvlJc w:val="left"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
      <w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol" w:hint="default"/></w:rPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"#
    );
    let make_block = |font: &str, sz: u32, tag: &str| {
        let mut s = String::new();
        for i in 1..=4 {
            s.push_str(&format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/><w:sz w:val="{sz}"/></w:rPr><w:t>{tag} item {i}</w:t></w:r></w:p>"#
            ));
        }
        s
    };
    let body = format!(
        "{}{}{}{}",
        make_block("Calibri", 24, "Cal12"),
        make_block("Times New Roman", 24, "Tnr12"),
        make_block("Arial", 24, "Ari12"),
        make_block("Verdana", 20, "Ver10"),
    );
    let mut spec = PgDocSpec::new(body);
    spec.numbering_xml = Some(numbering);
    let path = build_docx("t19-pg01-symbol", &spec);
    let (_, pages) = open_and_layout(&path);
    let lines = line_items(&pages.pages[0]);
    assert_eq!(lines.len(), 16, "T19: 4 groups x 4 bullet lines");

    let pitch = |group: usize| lines[group * 4 + 1].2 - lines[group * 4].2;
    let p_cal = pitch(0);
    let p_tnr = pitch(1);
    let p_ari = pitch(2);
    let p_ver = pitch(3);

    // Windows Word 365 COM pg01 reference pitches:
    // Calibri 12pt: 15.30, TNR 12pt: 14.68, Arial 12pt: 14.61, Verdana 10pt: 14.16.
    // On platforms without Windows Symbol installed, fallback uses body font; on Windows Symbol is installed.
    assert!((p_ver - 14.16).abs() <= 0.15 || p_ver < 14.35, "T19 Verdana 10pt pitch expected ~14.16 (old 14.70), got {p_ver:.3}");
    assert!(p_ver < 14.40, "T19 Verdana 10pt must NOT clamp to 14.70pt, got {p_ver:.3}");
    if cfg!(windows) {
        assert!((p_cal - 15.30).abs() <= 0.20, "T19 Calibri 12pt pitch expected ~15.30, got {p_cal:.3}");
        assert!((p_tnr - 14.68).abs() <= 0.20, "T19 TNR 12pt pitch expected ~14.68, got {p_tnr:.3}");
        assert!((p_ari - 14.61).abs() <= 0.20, "T19 Arial 12pt pitch expected ~14.61, got {p_ari:.3}");
    } else {
        // Without Windows Symbol / Calibri, bundled Carlito / system fallbacks render single-line
        // 12pt pitches without inflating past Windows Symbol height, and do not shrink below 10pt Verdana.
        assert!((13.0..=15.6).contains(&p_cal), "T19 Calibri 12pt (non-Windows) pitch expected in 13.0..=15.6, got {p_cal:.3}");
        assert!((13.0..=15.6).contains(&p_tnr), "T19 TNR 12pt (non-Windows) pitch expected in 13.0..=15.6, got {p_tnr:.3}");
        assert!((13.0..=15.6).contains(&p_ari), "T19 Arial 12pt (non-Windows) pitch expected in 13.0..=15.6, got {p_ari:.3}");
        assert!(p_cal >= p_ver - 0.01 && p_tnr >= p_ver - 0.01 && p_ari >= p_ver - 0.01, "T19 12pt pitches ({p_cal:.3}, {p_tnr:.3}, {p_ari:.3}) must be >= 10pt Verdana ({p_ver:.3})");
    }
}

fn k0192_pg_t20_landscape_large_inline_image_no_blank_page() {
    // Landscape A4 (841.9 x 595.3 pt = 16838 x 11906 twips), top=bottom=56.7pt (1134 twips) => frame.bottom = 538.6 pt.
    // compatMode=14, docGrid linePitch=360 (18pt). 3 consecutive (Heading with keepNext + 426.2pt inline image with space_after).
    // Height 426.2pt = 5_412_740 EMU; width 600pt = 7_620_000 EMU.
    let img_para = |rid: &str| {
        format!(
            concat!(
                r#"<w:p><w:pPr><w:spacing w:after="200"/></w:pPr><w:r><w:drawing>"#,
                r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#,
                r#"<wp:extent cx="7620000" cy="5412740"/>"#,
                r#"<wp:docPr id="1" name="BigImg"/>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p.png"/><pic:cNvPicPr/></pic:nvPicPr>"#,
                r#"<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="7620000" cy="5412740"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>"#,
                r#"</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
            ),
            rid = rid,
        )
    };
    let mut body = String::new();
    for i in 1..=3 {
        // Heading starts at y=56.7 + before(8pt) + 36pt(2 grids) + after(6pt) = 106.7pt ->
        // image (426.2pt on 18pt grid = 432pt, grid_slack = 2.9pt):
        //   real foot = 106.7 + 432.0 - 2.9 = 535.8pt <= frame.bottom (538.6pt),
        //   whereas without grid_below / keep_with_next slack subtraction it would be 538.7..548.7 > 538.6pt.
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:keepNext/><w:spacing w:before="160" w:after="120"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="32"/></w:rPr><w:t>Figure Heading {i}</w:t></w:r></w:p>"#
        ));
        body.push_str(&img_para("rIdImg1"));
    }
    let mut spec = PgDocSpec::new(body);
    spec.sect_pr = r#"<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="708" w:footer="708" w:gutter="0"/><w:docGrid w:type="lines" w:linePitch="360"/>"#.into();
    spec.settings_xml = Some(settings_with(14, ""));
    spec.media = vec![("big.png".into(), tiny_png())];
    let path = build_docx("t20-landscape-img", &spec);
    let (_, pages) = open_and_layout(&path);
    assert_eq!(
        pages.pages.len(),
        3,
        "T20: 3 headings + 3 large 426.2pt images must fit in 3 landscape pages (no blank heading pages), got {}",
        pages.pages.len()
    );
}

// =========================================================================
// T21: D1/D2 non-regression + pg03 + pg13
// =========================================================================

fn k0192_pg_t21_d1_d2_non_regression_and_pg03_pg13() {
    // D1: pg09a/pg09b omitted <w:pPrDefault> must keep after=0, line=240 (40 lines on 1 page).
    for (tag, compat) in [("pg09a", 12u32), ("pg09b", 15u32)] {
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
        );
        let body: String = (1..=40).map(|i| format!(r#"<w:p><w:r><w:t>Line {i:02}</w:t></w:r></w:p>"#)).collect();
        let mut spec = PgDocSpec::new(body);
        spec.styles_xml = Some(styles);
        spec.settings_xml = Some(settings_with(compat, ""));
        let (_, pg) = open_and_layout(&build_docx(tag, &spec));
        assert_eq!(pg.pages.len(), 1, "T21 {tag}: D1 omitted pPrDefault stays 1 page");
    }

    // D2: pg05 All Markup keeps paragraph break on <w:pPr><w:rPr><w:del/>; pg12 header w:del/w:ins renders.
    let body_05 = concat!(
        r#"<w:p><w:pPr><w:rPr><w:del w:id="1" w:author="A" w:date="2026-12-13T00:00:00Z"/></w:rPr></w:pPr><w:r><w:t>First deleted-mark para</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Second para stays separate</w:t></w:r></w:p>"#,
    );
    let (_, pg_05) = open_and_layout(&build_docx("t21-pg05", &PgDocSpec::new(body_05)));
    assert_eq!(line_items(&pg_05.pages[0]).len(), 2, "T21 pg05: All Markup keeps 2 separate lines");

    let mut spec_12 = PgDocSpec::new(r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#);
    spec_12.sect_pr = format!(r#"<w:headerReference w:type="default" r:id="rIdHdr1"/>{LETTER_SECT}"#);
    spec_12.header_xml = Some(r#"<w:p><w:del w:id="2" w:author="A" w:date="2026-12-13T00:00:00Z"><w:r><w:delText>OldHdr</w:delText></w:r></w:del><w:ins w:id="3" w:author="A" w:date="2026-12-13T00:00:00Z"><w:r><w:t>NewHdr</w:t></w:r></w:ins></w:p>"#.into());
    let (_, pg_12) = open_and_layout(&build_docx("t21-pg12", &spec_12));
    let texts_12 = text_items(&pg_12.pages[0]);
    assert!(texts_12.iter().any(|t| t.3.contains("OldHdr")) && texts_12.iter().any(|t| t.3.contains("NewHdr")), "T21 pg12: header del/ins both drawn");

    // pg03: widowControl + atLeast 330 + after 150 stays consistent.
    let mut body_03 = String::new();
    for i in 1..=26 {
        body_03.push_str(&format!(r#"<w:p><w:pPr><w:widowControl/><w:spacing w:after="150" w:line="330" w:lineRule="atLeast"/></w:pPr><w:r><w:t>AtLeast para {i:02}</w:t></w:r></w:p>"#));
    }
    let (_, pg_03) = open_and_layout(&build_docx("t21-pg03", &PgDocSpec::new(body_03)));
    assert_eq!(pg_03.pages.len(), 1, "T21 pg03: 26 lines at 24pt fit cleanly on 1 page");

    // pg13: tblCellSpacing=20 + trHeight=246 + compatMode=14.
    let mut rows = String::new();
    for i in 1..=10 {
        rows.push_str(&format!(r#"<w:tr><w:trPr><w:trHeight w:val="246"/></w:trPr><w:tc><w:p><w:r><w:t>Cell {i}</w:t></w:r></w:p></w:tc></w:tr>"#));
    }
    let body_13 = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblCellSpacing w:w="20" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>{rows}</w:tbl>"#
    );
    let mut spec_13 = PgDocSpec::new(body_13);
    spec_13.settings_xml = Some(settings_with(14, ""));
    let (_, pg_13) = open_and_layout(&build_docx("t21-pg13", &spec_13));
    let cells_13 = cell_items(&pg_13.pages[0]);
    let table_h = cells_13.last().map_or(0.0, |c| c.4 + c.6) - cells_13.first().map_or(0.0, |c| c.4);
    assert!(table_h > 140.0 && table_h < 220.0, "T21 pg13: 10-row spaced table height intact ({table_h:.2}pt)");
}

// =========================================================================
// T23: Word 365 COM self-verification hook (`IBIS_K0192_PHASE_G_WORD_PDFS`)
// =========================================================================

fn k0192_pg_t23_word365_com_self_verify_hook() {
    let Ok(dir) = std::env::var("IBIS_K0192_PHASE_G_WORD_PDFS") else {
        // Safe skip when external Word 365 COM probe directory is not provided.
        return;
    };
    let root = std::path::PathBuf::from(dir);
    assert!(root.is_dir(), "T23: IBIS_K0192_PHASE_G_WORD_PDFS must be a directory: {}", root.display());
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&root).expect("read probe dir").flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("docx") {
            let pdf = p.with_extension("pdf");
            if pdf.is_file() {
                let (_, pages) = open_and_layout(&p);
                let pdf_bytes = std::fs::read(&pdf).expect("read ref pdf");
                let ref_opened = crate::shell::fixed_layout::open_any("ref.pdf", pdf_bytes).expect("open ref pdf");
                assert_eq!(
                    pages.pages.len(),
                    ref_opened.presentation.slides.len(),
                    "T23 probe {}: page count mismatch vs Word 365 COM PDF",
                    p.display()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "T23: found 0 .docx+.pdf pairs in {}", root.display());
}
