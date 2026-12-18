// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 2-D (`tasks/doc/test-design/issue-404-stage2d-handout.md`):
//! `:::handout` parsing, slide delimiter/nesting protection, single-source PPTX + handout DOCX
//! generation, Markdown round-trip preservation, path confinement, and safety limits (T01-T11, T19-T24).

use std::path::PathBuf;

use ibis_doc_model::{Block, FlowRunKind, Presentation, Shape, ShapeKind, Slide};
use ibis_formats::marp::handout::{HandoutOptions, MAX_HANDOUT_SLIDES, export_handout_docx};
use ibis_formats::markdown::open_markdown_file;
use ibis_formats::{Kind, SaveOptions};

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404-handout")
}

fn read_fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn open_deck(name: &str) -> ibis_formats::Opened {
    let opened = open_markdown_file(read_fixture(name), Some(&fixture_dir())).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(opened.presentation.marp.is_some(), "{name} must open as a Marp presentation");
    opened
}

fn slide_all_text(slide: &Slide) -> String {
    slide.shapes.iter().map(shape_text).collect::<Vec<_>>().join("\n")
}

fn shape_text(shape: &Shape) -> String {
    match &shape.kind {
        ShapeKind::TextBox(body) => body_text(body),
        ShapeKind::Auto(auto) => auto.text.as_ref().map(body_text).unwrap_or_default(),
        ShapeKind::Table(table) => table
            .rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .map(|c| body_text(&c.text))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn body_text(body: &ibis_doc_model::text::TextBody) -> String {
    body.paragraphs
        .iter()
        .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn docx_xml(docx_bytes: &[u8], part: &str) -> String {
    let pkg = ibis_ooxml::Package::open(docx_bytes.to_vec()).expect("valid docx zip");
    String::from_utf8(pkg.read(part).unwrap_or_else(|e| panic!("read {part}: {e}"))).expect("utf-8 xml")
}

fn docx_media_names(docx_bytes: &[u8]) -> Vec<String> {
    let pkg = ibis_ooxml::Package::open(docx_bytes.to_vec()).expect("valid docx zip");
    let mut names: Vec<String> = pkg
        .names()
        .filter(|n| n.starts_with("word/media/"))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

fn flow_all_text(doc: &ibis_doc_model::FlowDocument) -> String {
    let mut out = Vec::new();
    for block in &doc.body {
        match block {
            Block::Paragraph(p) => {
                let s: String = p
                    .runs
                    .iter()
                    .filter_map(|r| match &r.kind {
                        FlowRunKind::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                out.push(s);
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        for b in &cell.blocks {
                            if let Block::Paragraph(p) = b {
                                let s: String = p
                                    .runs
                                    .iter()
                                    .filter_map(|r| match &r.kind {
                                        FlowRunKind::Text(t) => Some(t.as_str()),
                                        _ => None,
                                    })
                                    .collect();
                                out.push(s);
                            }
                        }
                    }
                }
            }
        }
    }
    out.join("\n")
}

// T01: single-source.md opens as 4 slides; `:::handout` text NEVER leaks into slide shapes or presenter notes.
#[test]
fn t01_single_source_excludes_handout_from_slides_and_notes() {
    let opened = open_deck("single-source.md");
    let pres = &opened.presentation;
    assert_eq!(pres.slides.len(), 4, "single-source.md has 4 slides");

    let all_slide_text: String = pres.slides.iter().map(slide_all_text).collect::<Vec<_>>().join("\n");
    let all_notes: String = pres.slides.iter().map(|s| s.notes.as_str()).collect::<Vec<_>>().join("\n");

    // Slide text and presenter note are preserved.
    assert!(all_slide_text.contains("2026年度 四半期レビュー"), "{all_slide_text}");
    assert!(all_slide_text.contains("主要成果"), "{all_slide_text}");
    assert!(all_slide_text.contains("指標サマリー"), "{all_slide_text}");
    assert!(all_notes.contains("発表者メモ：時間配分3分"), "{all_notes}");

    // Handout-only markers never appear in PPTX slides or notes.
    for forbidden in [
        "詳細解説",
        "render_pipeline",
        "計測条件と補足表",
        "latency_gain",
        "補足 1（日本語メモ）",
        "Appendix 2 (English Summary)",
        ":::handout",
    ] {
        assert!(!all_slide_text.contains(forbidden), "slide text leaked {forbidden}");
        assert!(!all_notes.contains(forbidden), "presenter notes leaked {forbidden}");
    }

    // Exported .pptx also contains zero handout markers in ppt/slides/ and ppt/notesSlides/.
    let pptx = opened.source.save(pres, SaveOptions::default()).expect("save pptx");
    let pkg = ibis_ooxml::Package::open(pptx).expect("open pptx");
    for name in pkg.names() {
        if name.starts_with("ppt/slides/") || name.starts_with("ppt/notesSlides/") {
            let xml = String::from_utf8_lossy(&pkg.read(name).unwrap()).into_owned();
            assert!(!xml.contains("render_pipeline"), "{name} leaked handout body");
            assert!(!xml.contains("Appendix 2 (English Summary)"), "{name} leaked handout block");
        }
    }
}

// T02 & T03: delimiters (`---`, `***`, `___`, `headingDivider`), inner code fences, slide code fence, and 4-colon nesting.
#[test]
fn t02_t03_delimiters_code_fences_and_four_colon_nesting() {
    let opened = open_deck("delimiters-and-nesting.md");
    let pres = &opened.presentation;
    // Exactly 3 slides (headingDivider: 2 must NOT split inside :::handout).
    assert_eq!(pres.slides.len(), 3, "delimiters-and-nesting.md must produce exactly 3 slides");

    // Slide 2's code fence contains literal `:::handout` which must stay on the slide as code (NOT parsed as handout).
    let s2_text = slide_all_text(&pres.slides[1]);
    assert!(s2_text.contains(":::handout"), "literal :::handout inside slide code fence must remain on slide 2: {s2_text}");

    // Export handout DOCX and verify all inner content survived without premature closing.
    let res = export_handout_docx(pres, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("handout docx");
    assert_eq!(res.slide_count, 3);
    // Slide 1 (1 block) + Slide 3 (1 four-colon block) = 2 handout blocks (Slide 2's fenced example is slide code).
    assert_eq!(res.handout_block_count, 2);

    let reopened = ibis_odf::read(&res.docx_bytes).expect("reopen handout docx");
    let doc = reopened.flow.as_ref().expect("flow document");
    let text = flow_all_text(doc);
    assert!(text.contains("配布資料内見出し"), "{text}");
    assert!(text.contains("配布資料内小見出し"), "{text}");
    assert!(text.contains("ここはコードフェンス内の三連コロンなので閉じない"), "{text}");
    assert!(text.contains("区切り線とコードブロックの後も同一ハンドアウト本文として続く。"), "{text}");
    // T03: 4-colon block preserves inner `:::` lines and trailing content.
    assert!(text.contains("外側は 4 コロンで開いています。"), "{text}");
    assert!(text.contains("内側の 3 コロン行では閉じません。"), "{text}");
    assert!(text.contains("4 コロンで閉じる前の本文です。"), "{text}");
}

// T04, T05, T06: DOCX structure (Heading1 per slide, Title, author), default note exclusion vs include_notes=true.
#[test]
fn t04_t05_t06_structure_and_presenter_notes_separation() {
    let opened = open_deck("single-source.md");
    let pres = &opened.presentation;

    // Default options (include_notes = false, include_slide_summary = true).
    let default_res = export_handout_docx(pres, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("default handout");
    assert_eq!(default_res.slide_count, 4);
    assert_eq!(default_res.handout_block_count, 4); // slide2(1) + slide3(1) + slide4(2)

    let doc_xml = docx_xml(&default_res.docx_bytes, "word/document.xml");
    // 4 slides -> 4 Heading1 chapters.
    let h1_count = doc_xml.matches("w:val=\"Heading1\"").count();
    assert_eq!(h1_count, 4, "expected 4 Heading1 chapters, got {h1_count}");
    assert!(doc_xml.contains("w:val=\"Title\""), "expected document Title style");

    let reopened = ibis_odf::read(&default_res.docx_bytes).expect("reopen docx");
    let doc = reopened.flow.as_ref().expect("flow document");
    let text = flow_all_text(doc);

    // Document metadata & slide summaries & handout bodies present.
    assert_eq!(doc.properties.title.as_deref(), Some("2026年度 四半期レビュー"));
    assert_eq!(doc.properties.creator.as_deref(), Some("企画チーム"));
    assert!(text.contains("1. 2026年度 四半期レビュー"), "{text}");
    assert!(text.contains("2. 主要成果"), "{text}");
    assert!(text.contains("3. 指標サマリー"), "{text}");
    assert!(text.contains("4. 今後の展開と Q&A"), "{text}");
    assert!(text.contains("処理速度を 3.2 倍改善"), "{text}");
    assert!(text.contains("render_pipeline"), "{text}");
    assert!(text.contains("計測条件と補足表"), "{text}");
    assert!(text.contains("補足 1（日本語メモ）"), "{text}");
    assert!(text.contains("Appendix 2 (English Summary)"), "{text}");

    // T05: Presenter notes are strictly excluded by default.
    assert!(!text.contains("発表者メモ：時間配分3分"), "presenter note leaked in default handout");

    // T06: include_notes = true includes presenter notes.
    let with_notes = export_handout_docx(
        pres,
        &HandoutOptions {
            base_dir: Some(&fixture_dir()),
            include_notes: true,
            ..Default::default()
        },
    )
    .expect("handout with notes");
    let notes_doc = ibis_odf::read(&with_notes.docx_bytes).unwrap();
    let notes_text = flow_all_text(notes_doc.flow.as_ref().unwrap());
    assert!(notes_text.contains("発表者メモ：時間配分3分"), "presenter note missing when include_notes=true");

    // include_slide_summary = false omits slide bullet summary while keeping chapters and handout bodies.
    let no_summary = export_handout_docx(
        pres,
        &HandoutOptions {
            base_dir: Some(&fixture_dir()),
            include_slide_summary: false,
            ..Default::default()
        },
    )
    .expect("handout without slide summary");
    let no_sum_doc = ibis_odf::read(&no_summary.docx_bytes).unwrap();
    let no_sum_text = flow_all_text(no_sum_doc.flow.as_ref().unwrap());
    assert!(no_sum_text.contains("render_pipeline"));
    assert!(!no_sum_text.contains("処理速度を 3.2 倍改善"), "slide summary should be omitted");
}

// T07 & T08: Rich Markdown elements (bold, italic, code, links, nested lists, GFM table, code block, quote, relative PNG).
#[test]
fn t07_t08_rich_markdown_elements_and_relative_image_embedding() {
    let opened = open_deck("single-source.md");
    let res = export_handout_docx(&opened.presentation, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("handout");
    let doc_xml = docx_xml(&res.docx_bytes, "word/document.xml");
    let rels_xml = docx_xml(&res.docx_bytes, "word/_rels/document.xml.rels");

    assert!(doc_xml.contains("<w:b/>") || doc_xml.contains("<w:b "), "bold run missing");
    assert!(doc_xml.contains("<w:i/>") || doc_xml.contains("<w:i "), "italic run missing");
    assert!(doc_xml.contains("<w:tbl>"), "GFM table missing");
    assert!(doc_xml.contains("w:hyperlink"), "hyperlink missing");
    assert!(rels_xml.contains("https://example.invalid/specs"), "hyperlink target missing in rels");
    assert!(doc_xml.contains("fn latency_gain"), "code block text missing");
    assert!(doc_xml.contains("計測はすべてオフラインの合成データセットで実施しています。"), "blockquote text missing");

    // T08: relative image `handout-diagram.png` embedded in word/media/.
    let media = docx_media_names(&res.docx_bytes);
    assert!(!media.is_empty(), "expected handout-diagram.png in word/media/");
    assert!(doc_xml.contains("<w:drawing"), "expected w:drawing element for embedded image");

    // Slide thumbnails option also embeds PNGs into word/media/.
    let png = read_fixture("handout-diagram.png");
    let with_thumb = export_handout_docx(
        &opened.presentation,
        &HandoutOptions {
            base_dir: Some(&fixture_dir()),
            thumbnails: vec![(1, png)],
            ..Default::default()
        },
    )
    .expect("handout with thumbnail");
    assert_eq!(docx_media_names(&with_thumb.docx_bytes).len(), media.len() + 1, "thumbnail should add one media part");
}

// T09 & T21: empty handout, handout-only slide, unclosed handout at EOF, no-handout deck, and path-traversal image rejection.
#[test]
fn t09_t21_edges_no_handout_and_path_confinement() {
    // edges.md: 4 slides including empty handout, handout-only slide, missing/traversal images, and unclosed handout.
    let edges = open_deck("edges.md");
    assert_eq!(edges.presentation.slides.len(), 4);
    let edges_res = export_handout_docx(&edges.presentation, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("edges handout");
    assert_eq!(edges_res.slide_count, 4);

    // T21: does-not-exist.png, /etc/passwd, ../../etc/passwd must NEVER be embedded in word/media/.
    assert!(docx_media_names(&edges_res.docx_bytes).is_empty(), "disallowed/missing images must not be embedded");

    let reopened = ibis_odf::read(&edges_res.docx_bytes).unwrap();
    let text = flow_all_text(reopened.flow.as_ref().unwrap());
    assert!(text.contains("スライド本文ゼロで配布資料だけが存在するスライドの本文です。"), "handout-only slide body missing: {text}");
    assert!(text.contains("ファイル末尾まで閉じずに終わる配布資料の本文です。"), "unclosed handout body missing: {text}");

    // no-handout.md (D3): deck with zero :::handout blocks still exports all 3 slides cleanly without notes.
    let no_h = open_deck("no-handout.md");
    assert_eq!(no_h.presentation.slides.len(), 3);
    let no_h_res = export_handout_docx(&no_h.presentation, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("no-handout docx");
    assert_eq!(no_h_res.slide_count, 3);
    assert_eq!(no_h_res.handout_block_count, 0);
    let no_h_doc = ibis_odf::read(&no_h_res.docx_bytes).unwrap();
    let no_h_text = flow_all_text(no_h_doc.flow.as_ref().unwrap());
    assert!(no_h_text.contains("1. 第 1 スライド"), "{no_h_text}");
    assert!(no_h_text.contains("2. 第 2 スライド"), "{no_h_text}");
    assert!(no_h_text.contains("3. 第 3 スライド"), "{no_h_text}");
    assert!(!no_h_text.contains("発表者ノート 1"), "notes must stay excluded by default");
}

// T10: non-Marp standard .pptx also produces a valid handout DOCX via the exact same generator.
#[test]
fn t10_plain_pptx_handout_export() {
    let sample_pptx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/pptx-plan.pptx");
    let raw = std::fs::read(&sample_pptx).unwrap_or_else(|e| panic!("{}: {e}", sample_pptx.display()));
    let pres = ibis_odf::read(&raw).expect("read plain pptx");
    assert!(pres.marp.is_none(), "fixture must be a plain non-Marp pptx");
    let expected_slides = pres.slides.len();
    assert!(expected_slides >= 1);

    let res = export_handout_docx(&pres, &HandoutOptions::default()).expect("plain pptx handout");
    assert_eq!(res.slide_count, expected_slides);
    assert_eq!(res.handout_block_count, 0);
    let doc_xml = docx_xml(&res.docx_bytes, "word/document.xml");
    assert_eq!(doc_xml.matches("w:val=\"Heading1\"").count(), expected_slides);
    let reopened = ibis_odf::read(&res.docx_bytes).expect("reopen plain pptx handout docx");
    assert!(reopened.flow.is_some());
}

// T11: Marp theme and inline brand colours/fonts are reflected in handout DOCX `word/styles.xml`.
#[test]
fn t11_brand_and_theme_reflected_in_docx_styles() {
    let md = "\
---
marp: true
theme: gaia
title: Branded Handout
brand:
  heading: \"#1A56DB\"
  heading_font: Georgia
  body_font: Arial
---

# ブランド適用スライド

- 要点 A

:::handout
ブランド色と見出しフォントの検証本文です。
:::
";
    let opened = open_markdown_file(md.as_bytes().to_vec(), None).expect("open branded deck");
    let res = export_handout_docx(&opened.presentation, &HandoutOptions::default()).expect("branded handout");
    let styles_xml = docx_xml(&res.docx_bytes, "word/styles.xml");
    assert!(styles_xml.to_ascii_uppercase().contains("1A56DB"), "brand heading colour #1A56DB missing in styles.xml");
    assert!(styles_xml.contains("Georgia"), "brand heading_font Georgia missing in styles.xml");
}

// T19 (unit): editing a slide and saving back to Markdown preserves `:::handout` blocks without duplicating handout images into slide body.
#[test]
fn t19_roundtrip_write_preserves_handout_blocks_and_no_image_duplication() {
    let opened = open_deck("single-source.md");
    let mut pres = opened.presentation.clone();

    // Unedited round-trip is byte-for-byte identical.
    let untouched = ibis_formats::marp::write::write(&pres);
    let original = String::from_utf8(read_fixture("single-source.md")).unwrap();
    assert_eq!(untouched, original);

    // Edit slide 3 (which has a table AND a :::handout containing `![](handout-diagram.png)`).
    let edited = pres.slides[2]
        .shapes
        .iter_mut()
        .find_map(|s| s.text_body_mut())
        .and_then(|body| body.paragraphs.first_mut())
        .and_then(|p| p.runs.first_mut())
        .expect("slide 3 title run");
    edited.text = "指標サマリー（改訂）".to_string();
    let rewritten = ibis_formats::marp::write::write(&pres);
    assert!(rewritten.contains("指標サマリー（改訂）"), "{rewritten}");
    assert!(rewritten.contains("計測条件と補足表"), "slide 3 handout lost on rewrite:\n{rewritten}");
    assert!(rewritten.contains("render_pipeline"), "slide 2 handout lost:\n{rewritten}");
    assert!(rewritten.contains("補足 1（日本語メモ）"), "slide 4 handout A lost:\n{rewritten}");
    assert!(rewritten.contains("Appendix 2 (English Summary)"), "slide 4 handout B lost:\n{rewritten}");

    // `handout-diagram.png` must appear ONCE (inside :::handout), NOT duplicated into slide 3 body.
    assert_eq!(
        rewritten.matches("handout-diagram.png").count(),
        1,
        "handout image must not be duplicated into slide body:\n{rewritten}"
    );

    // Re-opening rewritten Markdown still yields 4 slides and 4 handout blocks.
    let reopened = open_markdown_file(rewritten.into_bytes(), Some(&fixture_dir())).expect("reopen rewritten md");
    assert_eq!(reopened.presentation.slides.len(), 4);
    let res = export_handout_docx(&reopened.presentation, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("re-export handout");
    assert_eq!(res.handout_block_count, 4);
}

// T20: plain Markdown without `marp: true` (even if it contains `:::handout`) still opens as Document, not Presentation.
#[test]
fn t20_plain_markdown_stays_document() {
    let plain = b"# Regular Document\n\n:::handout\nNormal paragraph.\n:::\n";
    assert_eq!(Kind::of_file("md", plain), Some(Kind::Document));
    let opened = open_markdown_file(plain.to_vec(), None).expect("open plain md");
    assert!(opened.presentation.marp.is_none());
    assert!(opened.presentation.flow.is_some());
}

// T22: multiple :::handout blocks on one slide appear in order with Japanese + English UTF-8 preserved.
#[test]
fn t22_multiple_handout_blocks_order_and_utf8() {
    let opened = open_deck("single-source.md");
    let res = export_handout_docx(&opened.presentation, &HandoutOptions { base_dir: Some(&fixture_dir()), ..Default::default() }).expect("handout");
    let doc = ibis_odf::read(&res.docx_bytes).unwrap();
    let text = flow_all_text(doc.flow.as_ref().unwrap());
    let pos_a = text.find("補足 1（日本語メモ）").expect("block A missing");
    let pos_b = text.find("Appendix 2 (English Summary)").expect("block B missing");
    assert!(pos_a < pos_b, "handout blocks must appear in source order");
    assert!(text.contains("次期リリースでは単一 Markdown ソースからスライドと配布資料を一貫生成できます。"));
    assert!(text.contains("Single-source publishing keeps slides and audience handouts aligned"));
}

// T23: safety limit rejects presentations exceeding MAX_HANDOUT_SLIDES without panicking.
#[test]
fn t23_safety_limits_reject_oversized_handout() {
    let mut pres = Presentation::default();
    for i in 0..=MAX_HANDOUT_SLIDES {
        pres.slides.push(Slide::new(ibis_doc_model::SlideId(i as u64 + 1)));
    }
    let err = export_handout_docx(&pres, &HandoutOptions::default()).expect_err("must reject > MAX_HANDOUT_SLIDES");
    assert!(err.to_string().contains("上限"), "unexpected error: {err}");
}

// T24: structural check that `handout.rs` reuses `crate::markdown::open_markdown_with_base_dir` (no duplicate DOCX XML writer).
#[test]
fn t24_reuses_markdown_rs_converter() {
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/marp/handout.rs"),
    )
    .expect("read handout.rs");
    assert!(
        src.contains("crate::markdown::open_markdown_with_base_dir"),
        "handout.rs must delegate Markdown->DOCX conversion to crate::markdown::open_markdown_with_base_dir"
    );
    assert!(
        !src.contains("<w:document") && !src.contains("<w:p>"),
        "handout.rs must not hand-write raw OOXML word/document.xml"
    );
}
