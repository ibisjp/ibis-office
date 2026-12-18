// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 1 tests: Markdown/DOCX accessibility defaults (T1, T3-T7),
//! shared Pure-Rust accessibility lint rules across DOCX/XLSX/PPTX (T8-T16),
//! and sub-200ms performance guard on huge documents (T26).

use std::time::Instant;

use ibis_doc_model::sheet::{CellKind, CellStyle, CellUnderline, CellValue, Hyperlink, Sheet, SheetCell, SheetTable};
use ibis_doc_model::{
    AltText, AutoShape, Block, CharacterFormat, Color, EmuRect, Fill, FlowBorder, FlowCell,
    FlowDocument, FlowParagraph, FlowRow, FlowRun, FlowRunKind, FlowRunStyle, FlowStyle,
    FlowTable, Geometry, Link, Media, MediaFormat, MediaId, Picture, PictureLook, Placeholder,
    Presentation, Rgb, Shape, ShapeId, ShapeKind, Slide, SlideId, SlideLink, Stroke, Table,
    TableCell, TableRow, TableStyleOptions, TextBody, TextStyle, VerticalMerge,
};
use ibis_formats::accessibility::{
    AccessibilityRuleId, AccessibilitySeverity, check_docx_accessibility, check_pptx_accessibility,
    check_xlsx_accessibility, contrast_ratio, is_placeholder_alt_text, required_text_contrast,
};
use ibis_formats::markdown::{export_docx_to_markdown, import_markdown_to_docx_bytes};
use ibis_ooxml::package::Package;

const TINY_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn xml_of(docx: &[u8], part: &str) -> String {
    let pkg = Package::open(docx.to_vec()).expect("open docx package");
    let bytes = pkg.read(part).unwrap_or_else(|e| panic!("missing {part}: {e}"));
    String::from_utf8(bytes).expect("utf8 xml")
}

fn clean_docx_base() -> FlowDocument {
    let mut doc = FlowDocument::default();
    doc.properties.title = Some("Accessible Report".to_string());
    doc.properties.language = Some("ja-JP".to_string());
    let styles = std::sync::Arc::make_mut(&mut doc.styles);
    for lvl in 1..=4 {
        styles.styles.insert(
            format!("Heading{lvl}"),
            FlowStyle { name: format!("heading {lvl}"), ..Default::default() },
        );
    }
    doc
}

fn para(id: u32, style: Option<&str>, text: &str) -> FlowParagraph {
    let mut p = FlowParagraph::default();
    p.id = id;
    p.style = style.map(str::to_string);
    if !text.is_empty() {
        p.runs.push(FlowRun::new(
            FlowRunKind::Text(text.to_string()),
            FlowRunStyle { size: 1100, color: Rgb::BLACK, ..FlowRunStyle::default() },
        ));
    }
    p
}

/// T1 (A1): Markdown tables emit `<w:tblHeader/>` on row 1 only (normal table, 1-column table, 30-row multi-page table).
#[test]
fn issue417_t1_markdown_table_header_row() {
    let mut md = String::from("---\ntitle: 表テスト\nlang: ja-JP\n---\n\n# 表テスト\n\n");
    // Table 1: normal 2-column table
    md.push_str("| 項目 | 値 |\n| --- | --- |\n| 売上 | 100 |\n| 利益 | 20 |\n\n");
    // Table 2: 1-column table
    md.push_str("| 単独列 |\n| --- |\n| 行1 |\n| 行2 |\n\n");
    // Table 3: 30-row table spanning page break
    md.push_str("| No | 説明 |\n| --- | --- |\n");
    for i in 1..=30 {
        md.push_str(&format!("| {i} | 行データ {i} |\n"));
    }

    let docx = import_markdown_to_docx_bytes(md.as_bytes()).expect("md -> docx");
    let doc_xml = xml_of(&docx, "word/document.xml");
    let xml_doc = roxmltree::Document::parse(&doc_xml).expect("parse document.xml");
    let tables: Vec<_> = xml_doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "tbl")
        .collect();
    assert_eq!(tables.len(), 3, "expected 3 tables in document.xml");

    for (ti, tbl) in tables.iter().enumerate() {
        let rows: Vec<_> = tbl
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "tr")
            .collect();
        assert!(rows.len() >= 3, "table {ti} has header + body rows");
        for (ri, tr) in rows.iter().enumerate() {
            let has_header = tr
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "trPr")
                .is_some_and(|pr| pr.children().any(|c| c.is_element() && c.tag_name().name() == "tblHeader"));
            if ri == 0 {
                assert!(has_header, "table {ti} row 0 must have <w:tblHeader/>");
            } else {
                assert!(!has_header, "table {ti} row {ri} must NOT have <w:tblHeader/>");
            }
        }
    }

    // Re-read model and verify lint reports 0 MissingTableHeader issues
    let pres = ibis_formats::read_docx(&docx).expect("re-read docx");
    let flow = pres.flow.as_ref().expect("flow");
    let report = check_docx_accessibility(flow);
    assert!(
        !report.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingTableHeader),
        "Markdown tables must not trigger MissingTableHeader: {:?}",
        report.issues
    );
}

/// T3 (A3 / D6): Markdown image alt text (`descr`), empty alt (`a1611:decorative val="1"`), and placeholder alt (flagged by Lint T9).
#[test]
fn issue417_t3_markdown_image_alt() {
    let md = format!(
        "---\ntitle: 画像テスト\nlang: ja-JP\n---\n\n# 画像\n\n\
         ![グラフの説明](data:image/png;base64,{TINY_PNG_B64})\n\n\
         ![](data:image/png;base64,{TINY_PNG_B64})\n\n\
         ![image.png](data:image/png;base64,{TINY_PNG_B64})\n"
    );
    let docx = import_markdown_to_docx_bytes(md.as_bytes()).expect("md -> docx");
    let doc_xml = xml_of(&docx, "word/document.xml");
    assert!(doc_xml.contains(r#"descr="グラフの説明""#), "meaningful alt written to wp:docPr/@descr");
    assert!(doc_xml.contains("a1611:decorative"), "empty alt marked decorative (D6)");
    assert!(doc_xml.contains(r#"descr="image.png""#), "placeholder alt preserved in descr");

    let pres = ibis_formats::read_docx(&docx).expect("re-read docx");
    let flow = pres.flow.as_ref().expect("flow");
    let report = check_docx_accessibility(flow);
    // Decorative image must NOT be flagged as MissingAltText
    assert!(
        !report.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingAltText),
        "decorative empty-alt image must not trigger MissingAltText: {:?}",
        report.issues
    );
    // `image.png` must be flagged as PlaceholderAltText (T9)
    assert!(
        report.issues.iter().any(|i| i.rule == AccessibilityRuleId::PlaceholderAltText),
        "image.png must trigger PlaceholderAltText: {:?}",
        report.issues
    );
}

/// T4 (A4): Frontmatter `title` & `lang` propagate to `docProps/core.xml`, `w:themeFontLang`, and `docDefaults/w:lang`;
/// missing `lang` is not fabricated and is flagged by Lint T16.
#[test]
fn issue417_t4_markdown_title_and_lang() {
    // 1. ja-JP
    let md_ja = "---\ntitle: 報告書\nlang: ja-JP\n---\n\n# 概要\n\n本文です。\n";
    let docx_ja = import_markdown_to_docx_bytes(md_ja.as_bytes()).expect("ja docx");
    let core_ja = xml_of(&docx_ja, "docProps/core.xml");
    let settings_ja = xml_of(&docx_ja, "word/settings.xml");
    let styles_ja = xml_of(&docx_ja, "word/styles.xml");
    assert!(core_ja.contains("<dc:title>報告書</dc:title>"));
    assert!(core_ja.contains("<dc:language>ja-JP</dc:language>"));
    assert!(settings_ja.contains(r#"w:eastAsia="ja-JP""#));
    assert!(styles_ja.contains(r#"w:eastAsia="ja-JP""#));

    // 2. en-US
    let md_en = "---\ntitle: Annual Report\nlang: en-US\n---\n\n# Overview\n\nBody text.\n";
    let docx_en = import_markdown_to_docx_bytes(md_en.as_bytes()).expect("en docx");
    let core_en = xml_of(&docx_en, "docProps/core.xml");
    let settings_en = xml_of(&docx_en, "word/settings.xml");
    let styles_en = xml_of(&docx_en, "word/styles.xml");
    assert!(core_en.contains("<dc:title>Annual Report</dc:title>"));
    assert!(core_en.contains("<dc:language>en-US</dc:language>"));
    assert!(settings_en.contains(r#"w:val="en-US""#));
    assert!(styles_en.contains(r#"w:val="en-US""#));

    // 3. No `lang` in frontmatter -> `dc:language` not fabricated, flagged by Lint T16
    let md_nolang = "---\ntitle: 言語なし\n---\n\n# 概要\n\n本文です。\n";
    let docx_nolang = import_markdown_to_docx_bytes(md_nolang.as_bytes()).expect("nolang docx");
    let core_nolang = xml_of(&docx_nolang, "docProps/core.xml");
    assert!(!core_nolang.contains("<dc:language>"), "must not fabricate dc:language when omitted");
    let pres_nolang = ibis_formats::read_docx(&docx_nolang).expect("read nolang");
    let report = check_docx_accessibility(pres_nolang.flow.as_ref().unwrap());
    assert!(
        report.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentLanguage),
        "missing frontmatter lang must trigger MissingDocumentLanguage"
    );
}

/// T5 (A5): DOCX -> Markdown -> DOCX roundtrip preserves heading levels, table header row, alt text, decorative flag, title, and lang.
#[test]
fn issue417_t5_markdown_round_trip_keeps_a11y() {
    let md = format!(
        "---\ntitle: 往復検証レポート\nlang: ja-JP\n---\n\n# 第1章\n\n## 第1節\n\n\
         ![売上グラフ](data:image/png;base64,{TINY_PNG_B64})\n\n\
         ![](data:image/png;base64,{TINY_PNG_B64})\n\n\
         | 項目 | 金額 |\n| --- | --- |\n| A | 100 |\n"
    );
    let docx1 = import_markdown_to_docx_bytes(md.as_bytes()).expect("md -> docx1");
    let exported_md = export_docx_to_markdown(&docx1).expect("docx1 -> md");
    assert!(exported_md.contains("title: 往復検証レポート"), "title preserved: {exported_md}");
    assert!(exported_md.contains("lang: ja-JP"), "lang preserved: {exported_md}");
    assert!(exported_md.contains("# 第1章") && exported_md.contains("## 第1節"), "headings preserved");
    assert!(exported_md.contains("![売上グラフ]("), "alt text preserved");
    assert!(exported_md.contains("![]("), "decorative empty alt preserved");
    assert!(exported_md.contains("項目") && exported_md.contains("金額") && exported_md.contains("|---") || exported_md.contains("| ---"), "table header preserved: {exported_md}");

    let docx2 = import_markdown_to_docx_bytes(exported_md.as_bytes()).expect("md -> docx2");
    let pres2 = ibis_formats::read_docx(&docx2).expect("read docx2");
    let flow2 = pres2.flow.as_ref().unwrap();
    assert_eq!(flow2.properties.title.as_deref(), Some("往復検証レポート"));
    assert_eq!(flow2.properties.language.as_deref(), Some("ja-JP"));
    let report = check_docx_accessibility(flow2);
    assert!(
        report.is_clean(),
        "clean roundtripped document must stay clean: {:?}",
        report.issues
    );
}

/// T6 (A5): Hand-built/Word-style DOCX (Heading 1..3, picture with alt text, table with header row) -> Markdown keeps structure.
#[test]
fn issue417_t6_word_docx_to_markdown() {
    let mut doc = clean_docx_base();
    doc.body.push(Block::Paragraph(para(10, Some("Heading1"), "章タイトル")));
    doc.body.push(Block::Paragraph(para(11, Some("Heading2"), "節タイトル")));
    doc.body.push(Block::Paragraph(para(12, Some("Heading3"), "項タイトル")));

    let png_bytes = base64_decode(TINY_PNG_B64);
    let media = vec![Media { id: MediaId(1), format: MediaFormat::Png, data: png_bytes.into() }];
    let mut look = PictureLook::default();
    look.alt_text.description = "組織構成図".to_string();
    let mut img_p = FlowParagraph::default();
    img_p.id = 13;
    img_p.runs.push(FlowRun::new(
        FlowRunKind::Picture {
            media: MediaId(1),
            size: ibis_doc_model::EmuSize::new(914_400, 914_400),
            look,
        },
        FlowRunStyle::default(),
    ));
    doc.body.push(Block::Paragraph(img_p));

    let mut tbl = FlowTable::default();
    tbl.id = 14;
    tbl.columns = vec![2_000_000, 2_000_000];
    let mk_cell = |id, text| FlowCell { id, blocks: vec![Block::Paragraph(para(id + 100, None, text))], ..Default::default() };
    tbl.rows.push(FlowRow { id: 15, header: true, cells: vec![mk_cell(20, "列A"), mk_cell(21, "列B")], ..Default::default() });
    tbl.rows.push(FlowRow { id: 16, header: false, cells: vec![mk_cell(22, "値1"), mk_cell(23, "値2")], ..Default::default() });
    doc.body.push(Block::Table(tbl));

    let md = ibis_formats::markdown::export_markdown(&doc, &media);
    assert!(md.contains("# 章タイトル"));
    assert!(md.contains("## 節タイトル"));
    assert!(md.contains("### 項タイトル"));
    assert!(md.contains("![組織構成図]("));
    assert!(md.contains("| 列A | 列B |"));
    assert!(md.contains("title: Accessible Report"));
    assert!(md.contains("lang: ja-JP"));
}

/// T7 (A7): Opening and saving an existing DOCX/PPTX without edits adds no header row, decorative flag, or language.
#[test]
fn issue417_t7_open_and_save_adds_nothing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rel in ["test/editing/docx-report.docx", "test/editing/pptx-plan.pptx"] {
        let orig = std::fs::read(root.join(rel)).expect("read fixture");
        let opened = ibis_formats::open(orig.clone()).expect("open fixture");
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save unchanged");
        let p_orig = Package::open(orig).expect("pkg orig");
        let p_saved = Package::open(saved).expect("pkg saved");
        let read_str = |p: &Package, name: &str| p.read(name).ok().and_then(|b| String::from_utf8(b).ok());
        if rel.ends_with(".docx") {
            let doc_orig = read_str(&p_orig, "word/document.xml").unwrap();
            let doc_saved = read_str(&p_saved, "word/document.xml").unwrap();
            assert_eq!(doc_orig.matches("tblHeader").count(), doc_saved.matches("tblHeader").count(), "{rel}: must not add tblHeader");
            assert_eq!(doc_orig.matches("decorative").count(), doc_saved.matches("decorative").count(), "{rel}: must not add decorative");
        }
        assert_eq!(
            read_str(&p_orig, "docProps/core.xml").map(|x| x.contains("dc:language")),
            read_str(&p_saved, "docProps/core.xml").map(|x| x.contains("dc:language")),
            "{rel}: must not fabricate dc:language"
        );
    }
}

/// T8 (L1 / L4): Missing alt text on Picture / Shape / Chart / SmartArt across all 3 screens; decorative excluded;
/// same rule ID and severity across all 3 screens.
#[test]
fn issue417_t8_missing_alt_every_screen() {
    // DOCX
    let mut doc = clean_docx_base();
    let mut p = FlowParagraph::default();
    p.id = 1;
    // Inline picture missing alt
    p.runs.push(FlowRun::new(
        FlowRunKind::Picture { media: MediaId(1), size: Default::default(), look: PictureLook::default() },
        FlowRunStyle::default(),
    ));
    // Decorative inline picture -> must NOT be flagged
    let mut dec_look = PictureLook::default();
    dec_look.decorative = true;
    p.runs.push(FlowRun::new(
        FlowRunKind::Picture { media: MediaId(2), size: Default::default(), look: dec_look },
        FlowRunStyle::default(),
    ));
    // Auto shape with no text -> flagged
    p.runs.push(FlowRun::new(
        FlowRunKind::Shape(Box::new(Shape::new(
            ShapeId(10),
            EmuRect::default(),
            ShapeKind::Auto(AutoShape::new(Geometry::Rect, Fill::Solid(Color::WHITE), None)),
        ))),
        FlowRunStyle::default(),
    ));
    // SmartArt placeholder -> flagged
    p.runs.push(FlowRun::new(
        FlowRunKind::Shape(Box::new(Shape::new(
            ShapeId(11),
            EmuRect::default(),
            ShapeKind::Placeholder(Placeholder::Diagram),
        ))),
        FlowRunStyle::default(),
    ));
    // Non-empty text box -> NOT flagged (matches Word)
    p.runs.push(FlowRun::new(
        FlowRunKind::Shape(Box::new(Shape::text_box(ShapeId(12), EmuRect::default(), "本文テキストボックス"))),
        FlowRunStyle::default(),
    ));
    doc.body.push(Block::Paragraph(p));
    let docx_rep = check_docx_accessibility(&doc);
    let docx_missing: Vec<_> = docx_rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingAltText).collect();
    assert_eq!(docx_missing.len(), 3, "DOCX: pic + empty shape + SmartArt (decorative & text box excluded): {docx_missing:?}");
    assert!(docx_missing.iter().all(|i| i.severity == AccessibilitySeverity::Error));

    // XLSX & PPTX helper
    let make_slide = |id: u64, title: &str| {
        let mut s = Slide::new(SlideId(id));
        s.name = Some(title.to_string());
        s.shapes.push(Shape::new(
            ShapeId(1),
            EmuRect::default(),
            ShapeKind::Picture(Picture {
                media: MediaId(1), crop: Default::default(), stroke: None, corner: 0, duotone: None, clear: None,
                luminance: None, clip: None, shadow: None, reflection: None, soft_edge: None,
                alt_text: AltText::default(), decorative: false, name: "Img1".into(), geometry: None,
                effects: Default::default(), tile: None, fill_rect: None, artistic_effect: None,
            }),
        ));
        // Decorative picture -> excluded
        s.shapes.push(Shape::new(
            ShapeId(2),
            EmuRect::default(),
            ShapeKind::Picture(Picture {
                media: MediaId(2), crop: Default::default(), stroke: None, corner: 0, duotone: None, clear: None,
                luminance: None, clip: None, shadow: None, reflection: None, soft_edge: None,
                alt_text: AltText::default(), decorative: true, name: "Dec".into(), geometry: None,
                effects: Default::default(), tile: None, fill_rect: None, artistic_effect: None,
            }),
        ));
        s.decorative_shapes.insert(ShapeId(2));
        // SmartArt -> flagged
        s.shapes.push(Shape::new(ShapeId(3), EmuRect::default(), ShapeKind::Placeholder(Placeholder::Diagram)));
        // Non-empty text box -> excluded
        s.shapes.push(Shape::text_box(ShapeId(4), EmuRect::default(), "Label"));
        s
    };

    let mut xlsx_pres = Presentation::default();
    xlsx_pres.properties.title = Some("Book".into());
    xlsx_pres.properties.language = Some("ja-JP".into());
    xlsx_pres.slides.push(make_slide(1, "売上集計"));
    let xlsx_rep = check_xlsx_accessibility(&xlsx_pres);
    let xlsx_missing: Vec<_> = xlsx_rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingAltText).collect();
    assert_eq!(xlsx_missing.len(), 2, "XLSX: pic + SmartArt: {xlsx_missing:?}");

    let mut pptx_pres = Presentation::default();
    pptx_pres.properties.title = Some("Deck".into());
    pptx_pres.properties.language = Some("ja-JP".into());
    pptx_pres.slides.push(make_slide(1, "表紙"));
    let pptx_rep = check_pptx_accessibility(&pptx_pres);
    let pptx_missing: Vec<_> = pptx_rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingAltText).collect();
    assert_eq!(pptx_missing.len(), 2, "PPTX: pic + SmartArt: {pptx_missing:?}");

    // Same rule ID and severity across all 3 screens
    assert_eq!(docx_missing[0].rule.id(), xlsx_missing[0].rule.id());
    assert_eq!(xlsx_missing[0].rule.id(), pptx_missing[0].rule.id());
    assert_eq!(docx_missing[0].severity, xlsx_missing[0].severity);
    assert_eq!(xlsx_missing[0].severity, pptx_missing[0].severity);
}

/// T9 (L1): Placeholder alt text detection (`image.png`, `IMG_0012.JPG`, `図1`, `Figure 3`, `写真`, whitespace)
/// vs descriptive alt text (`図1 売上の推移`).
#[test]
fn issue417_t9_placeholder_alt() {
    for bad in ["image.png", "IMG_0012.JPG", "図1", "Figure 3", "写真", "   "] {
        assert!(is_placeholder_alt_text(bad), "must flag placeholder: {bad:?}");
    }
    assert!(!is_placeholder_alt_text("図1 売上の推移"));
    assert!(!is_placeholder_alt_text("Figure 3: Annual sales trend"));

    let mut doc = clean_docx_base();
    let mut p = FlowParagraph::default();
    p.id = 1;
    for (idx, alt) in ["image.png", "IMG_0012.JPG", "図1", "Figure 3", "写真", "図1 売上の推移"].iter().enumerate() {
        let mut look = PictureLook::default();
        look.alt_text.description = (*alt).to_string();
        p.runs.push(FlowRun::new(
            FlowRunKind::Picture { media: MediaId(idx as u64 + 1), size: Default::default(), look },
            FlowRunStyle::default(),
        ));
    }
    doc.body.push(Block::Paragraph(p));
    let rep = check_docx_accessibility(&doc);
    let ph_count = rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::PlaceholderAltText).count();
    assert_eq!(ph_count, 5, "5 placeholders flagged, descriptive alt excluded");
}

/// T10 (L1): Heading hierarchy: missing H1 (H2 start), H1->H3, H2->H4 flagged; H1->H2->H3 and H3->H2 clean.
#[test]
fn issue417_t10_heading_levels() {
    // 1. Starts with H2 (MissingH1) + skips H2->H4 (SkippedHeadingLevel)
    let mut bad = clean_docx_base();
    bad.body.push(Block::Paragraph(para(1, Some("Heading2"), "最初の見出し")));
    bad.body.push(Block::Paragraph(para(2, Some("Heading4"), "飛んだ見出し")));
    let rep_bad = check_docx_accessibility(&bad);
    assert!(rep_bad.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingH1));
    assert!(rep_bad.issues.iter().any(|i| i.rule == AccessibilityRuleId::SkippedHeadingLevel));

    // 2. H1 -> H3 skip
    let mut skip13 = clean_docx_base();
    skip13.body.push(Block::Paragraph(para(1, Some("Heading1"), "章")));
    skip13.body.push(Block::Paragraph(para(2, Some("Heading3"), "項")));
    let rep_13 = check_docx_accessibility(&skip13);
    assert!(!rep_13.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingH1));
    assert_eq!(rep_13.issues.iter().filter(|i| i.rule == AccessibilityRuleId::SkippedHeadingLevel).count(), 1);

    // 3. Valid H1 -> H2 -> H3 -> H2 (stepping back up is valid)
    let mut good = clean_docx_base();
    good.body.push(Block::Paragraph(para(1, Some("Heading1"), "章")));
    good.body.push(Block::Paragraph(para(2, Some("Heading2"), "節1")));
    good.body.push(Block::Paragraph(para(3, Some("Heading3"), "項1")));
    good.body.push(Block::Paragraph(para(4, Some("Heading2"), "節2")));
    let rep_good = check_docx_accessibility(&good);
    assert!(rep_good.issues.is_empty(), "valid heading hierarchy must have 0 issues: {:?}", rep_good.issues);
}

/// T11 (L1): PPTX missing slide title and duplicate slide title use the shared rule table.
#[test]
fn issue417_t11_pptx_slide_titles() {
    let mut pres = Presentation::default();
    pres.slides.clear();
    pres.properties.title = Some("Deck".into());
    pres.properties.language = Some("ja-JP".into());
    pres.slides.push(Slide::new(SlideId(1))); // Missing title
    let mut s2 = Slide::new(SlideId(2));
    s2.name = Some("アジェンダ".into());
    let mut s3 = Slide::new(SlideId(3));
    s3.name = Some("アジェンダ".into());
    pres.slides.push(s2);
    pres.slides.push(s3);

    let rep = check_pptx_accessibility(&pres);
    assert_eq!(rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingSlideTitle).count(), 1);
    assert_eq!(rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::DuplicateSlideTitle).count(), 2);
}

/// T12 (L1): Ambiguous phrases (`こちら`, `詳細`, `ここ`, `click here`, `more`), raw URLs, color-only links vs clean links across 3 screens.
#[test]
fn issue417_t12_links() {
    let mut doc = clean_docx_base();
    let mut p = FlowParagraph::default();
    p.id = 1;
    let add_link = |p: &mut FlowParagraph, label: &str, underline: bool| {
        let mut r = FlowRun::new(
            FlowRunKind::Text(label.to_string()),
            FlowRunStyle { size: 1100, color: Rgb(0x0563C1), underline, ..FlowRunStyle::default() },
        );
        r.format.underline = Some(underline);
        r.link = Some(Link::Url("https://example.com/spec".into()));
        p.runs.push(r);
    };
    for amb in ["こちら", "詳細", "ここ", "click here", "more"] {
        add_link(&mut p, amb, true);
    }
    add_link(&mut p, "https://example.com/spec", true); // raw URL
    add_link(&mut p, "2026年度 アクセシビリティ方針", false); // color-only (no underline)
    add_link(&mut p, "2026年度 事業計画書", true); // clean
    doc.body.push(Block::Paragraph(p));

    let rep = check_docx_accessibility(&doc);
    assert_eq!(rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::AmbiguousLinkText).count(), 5);
    assert_eq!(rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::RawUrlLink).count(), 1);
    assert_eq!(rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ColorOnlyLink).count(), 1);

    // XLSX
    let mut xlsx = Presentation::default();
    xlsx.properties.title = Some("Book".into());
    xlsx.properties.language = Some("ja-JP".into());
    let mut slide = Slide::new(SlideId(1));
    slide.name = Some("リンク確認".into());
    let mut sheet = Sheet::default();
    sheet.styles.push(CellStyle { color: Rgb(0x0563C1), underline: CellUnderline::Single, font_size: 1100, ..Default::default() });
    sheet.styles.push(CellStyle { color: Rgb(0x0563C1), underline: CellUnderline::None, font_size: 1100, ..Default::default() });
    let add_cell = |sheet: &mut Sheet, row: u32, text: &str, style: u32| {
        sheet.cells.push(SheetCell {
            row, column: 0, value: CellValue::Empty, text: text.into(), kind: CellKind::Text,
            formula: None, style, phonetic: None, runs: None,
        });
        sheet.hyperlinks.push(Hyperlink {
            range: ibis_doc_model::sheet::CellRange { first_row: row, first_column: 0, last_row: row, last_column: 0 },
            target: Some("https://example.com".into()), location: None, tooltip: None,
        });
    };
    add_cell(&mut sheet, 0, "詳細", 0);
    add_cell(&mut sheet, 1, "https://example.com", 0);
    add_cell(&mut sheet, 2, "製品仕様書", 1); // color-only
    add_cell(&mut sheet, 3, "公式ドキュメント", 0); // clean
    slide.shapes.push(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::Sheet(std::sync::Arc::new(sheet))));
    xlsx.slides.push(slide);
    let xrep = check_xlsx_accessibility(&xlsx);
    assert_eq!(xrep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::AmbiguousLinkText).count(), 1);
    assert_eq!(xrep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::RawUrlLink).count(), 1);
    assert_eq!(xrep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ColorOnlyLink).count(), 1);

    // PPTX
    let mut pptx = Presentation::default();
    pptx.properties.title = Some("Deck".into());
    pptx.properties.language = Some("ja-JP".into());
    let mut pslide = Slide::new(SlideId(1));
    pslide.name = Some("Links".into());
    let mut tb = TextBody::plain("click here", TextStyle { color: Rgb(0x0563C1), font_size: 1800, ..TextStyle::default() });
    tb.format_runs(0, 10, &CharacterFormat { link: Some(Some(SlideLink::Url("https://example.com".into()))), underline: Some(false), ..Default::default() });
    pslide.shapes.push(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::TextBox(tb)));
    pptx.slides.push(pslide);
    let prep = check_pptx_accessibility(&pptx);
    assert_eq!(prep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::AmbiguousLinkText).count(), 1);
    assert_eq!(prep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ColorOnlyLink).count(), 1);
}

/// T13 (L1): Missing table headers, merged cells, nested tables across DOCX / PPTX / XLSX.
#[test]
fn issue417_t13_tables() {
    // DOCX: no header + merged cell + nested table
    let mut doc = clean_docx_base();
    let mut nested = FlowTable::default();
    nested.id = 99;
    nested.columns = vec![1_000_000];
    nested.rows.push(FlowRow {
        id: 100, header: true,
        cells: vec![FlowCell { id: 101, blocks: vec![Block::Paragraph(para(102, None, "内"))], ..Default::default() }],
        ..Default::default()
    });
    let mut outer = FlowTable::default();
    outer.id = 10;
    outer.columns = vec![2_000_000, 2_000_000];
    outer.rows.push(FlowRow {
        id: 11, header: false,
        cells: vec![FlowCell { id: 12, span: 2, merge: VerticalMerge::None, blocks: vec![Block::Table(nested)], ..Default::default() }],
        ..Default::default()
    });
    doc.body.push(Block::Table(outer));
    let drep = check_docx_accessibility(&doc);
    assert_eq!(drep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingTableHeader).count(), 1);
    assert_eq!(drep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ComplexTable).count(), 1);

    // PPTX: no first_row + merged cell
    let mut pptx = Presentation::default();
    pptx.properties.title = Some("Deck".into());
    pptx.properties.language = Some("ja-JP".into());
    let mut pslide = Slide::new(SlideId(1));
    pslide.name = Some("Tables".into());
    let tbl = Table {
        columns: vec![1_000_000, 1_000_000],
        column_sources: Vec::new(),
        rows: vec![TableRow {
            height: 400_000,
            cells: vec![TableCell {
                text: TextBody::plain("H", TextStyle::default()),
                fill: Fill::None, borders: Default::default(), column_span: 2, row_span: 1, merged: false,
            }],
            source: None,
        }],
        style_options: TableStyleOptions { first_row: false, ..Default::default() },
        style_id: None,
        right_to_left: false,
    };
    pslide.shapes.push(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::Table(Box::new(tbl))));
    pptx.slides.push(pslide);
    let prep = check_pptx_accessibility(&pptx);
    assert_eq!(prep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingTableHeader).count(), 1);
    assert_eq!(prep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ComplexTable).count(), 1);

    // XLSX: ListObject table without header row
    let mut xlsx = Presentation::default();
    xlsx.properties.title = Some("Book".into());
    xlsx.properties.language = Some("ja-JP".into());
    let mut xslide = Slide::new(SlideId(1));
    xslide.name = Some("Data".into());
    let mut sheet = Sheet::default();
    sheet.tables.push(SheetTable {
        name: "Sales".into(),
        range: ibis_doc_model::sheet::CellRange { first_row: 0, first_column: 0, last_row: 3, last_column: 2 },
        header_rows: 0, totals_rows: 0, columns: vec!["A".into(), "B".into(), "C".into()],
        style: None, filter: None, totals: Vec::new(),
    });
    xslide.shapes.push(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::Sheet(std::sync::Arc::new(sheet))));
    xlsx.slides.push(xslide);
    let xrep = check_xlsx_accessibility(&xlsx);
    assert_eq!(xrep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::MissingTableHeader).count(), 1);
}

/// T14 (L1): WCAG 2.1 contrast ratio boundaries (21.00, 4.48 fail, 4.54 pass, 18pt/14pt bold large text 3.2 pass,
/// 14pt normal 3.2 fail, cell shading, shape stroke 3.0).
#[test]
fn issue417_t14_contrast() {
    let r2 = |a, b| (contrast_ratio(a, b) * 100.0).round() / 100.0;
    assert_eq!(r2(Rgb::BLACK, Rgb::WHITE), 21.00);
    assert_eq!(r2(Rgb(0x777777), Rgb::WHITE), 4.48);
    assert_eq!(r2(Rgb(0x767676), Rgb::WHITE), 4.54);
    assert_eq!(required_text_contrast(1800, true), 3.0);
    assert_eq!(required_text_contrast(1400, true), 3.0);
    assert_eq!(required_text_contrast(1400, false), 4.5);

    // #909090 on white is ~3.23:1 (passes large text >= 3.0, fails normal text < 4.5)
    let ratio_90 = r2(Rgb(0x909090), Rgb::WHITE);
    assert!(ratio_90 > 3.0 && ratio_90 < 4.5, "got {ratio_90}");

    let mut doc = clean_docx_base();
    let mk_run_p = |id, color, size, bold| {
        let mut p = FlowParagraph::default();
        p.id = id;
        p.runs.push(FlowRun::new(
            FlowRunKind::Text("サンプル".into()),
            FlowRunStyle { color, size, bold, ..FlowRunStyle::default() },
        ));
        p
    };
    doc.body.push(Block::Paragraph(mk_run_p(1, Rgb(0x777777), 1100, false))); // 4.48 -> fail
    doc.body.push(Block::Paragraph(mk_run_p(2, Rgb(0x767676), 1100, false))); // 4.54 -> pass
    doc.body.push(Block::Paragraph(mk_run_p(3, Rgb(0x909090), 1800, true)));  // 3.23 large -> pass
    doc.body.push(Block::Paragraph(mk_run_p(4, Rgb(0x909090), 1400, false))); // 3.23 normal -> fail
    // Light border (< 3.0:1 on white)
    let mut tbl = FlowTable::default();
    tbl.id = 5;
    tbl.columns = vec![2_000_000];
    tbl.borders = [Some(Some(FlowBorder {
        color: Rgb(0xCCCCCC),
        width: 12_700,
        style: ibis_doc_model::BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    })); 6];
    tbl.rows.push(FlowRow {
        id: 6, header: true,
        cells: vec![FlowCell { id: 7, shading: Some(Rgb(0x222222)), blocks: vec![Block::Paragraph(mk_run_p(8, Rgb(0x333333), 1100, false))], ..Default::default() }],
        ..Default::default()
    });
    doc.body.push(Block::Table(tbl));
    // Low-contrast shape stroke
    let mut sp = FlowParagraph::default();
    sp.id = 9;
    let mut shape_auto = AutoShape::new(Geometry::Rect, Fill::Solid(Color::WHITE), Some(Stroke::solid(Color::opaque(Rgb(0xD0D0D0)), 12_700)));
    shape_auto.text = Some(TextBody::plain("OK", TextStyle { color: Rgb::BLACK, font_size: 1200, ..Default::default() }));
    sp.runs.push(FlowRun::new(FlowRunKind::Shape(Box::new(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::Auto(shape_auto)))), FlowRunStyle::default()));
    doc.body.push(Block::Paragraph(sp));

    let rep = check_docx_accessibility(&doc);
    let text_issues: Vec<_> = rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::InsufficientContrast).collect();
    assert_eq!(text_issues.len(), 3, "p1 (#777777), p4 (14pt #909090), and cell p8 (#333 on #222): {text_issues:?}");
    let non_text: Vec<_> = rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::InsufficientNonTextContrast).collect();
    assert_eq!(non_text.len(), 2, "table border #CCC and shape outline #D0D0D0: {non_text:?}");
}

/// T15 (L1 / D4): 2 or 3 consecutive empty paragraphs flagged as 1 issue each; single empty paragraph or page break not flagged.
#[test]
fn issue417_t15_empty_paragraphs() {
    let mut doc = clean_docx_base();
    doc.body.push(Block::Paragraph(para(1, None, "段落1")));
    doc.body.push(Block::Paragraph(para(2, None, ""))); // single empty -> OK
    doc.body.push(Block::Paragraph(para(3, None, "段落2")));
    doc.body.push(Block::Paragraph(para(4, None, ""))); // run of 2 -> 1 issue
    doc.body.push(Block::Paragraph(para(5, None, "   ")));
    doc.body.push(Block::Paragraph(para(6, None, "段落3")));
    doc.body.push(Block::Paragraph(para(7, None, ""))); // run of 3 -> 1 issue
    doc.body.push(Block::Paragraph(para(8, None, "")));
    doc.body.push(Block::Paragraph(para(9, None, "")));
    let mut pb = FlowParagraph::default();
    pb.id = 10;
    pb.runs.push(FlowRun::new(FlowRunKind::PageBreak, FlowRunStyle::default()));
    doc.body.push(Block::Paragraph(pb));
    doc.body.push(Block::Paragraph(para(11, None, ""))); // single empty after break -> OK
    doc.body.push(Block::Paragraph(para(12, None, "段落4")));

    let rep = check_docx_accessibility(&doc);
    let empties: Vec<_> = rep.issues.iter().filter(|i| i.rule == AccessibilityRuleId::ConsecutiveEmptyParagraphs).collect();
    assert_eq!(empties.len(), 2, "2 consecutive runs -> 2 issues: {empties:?}");
}

/// T16 (L1): Missing document title & language flagged on all 3 screens and cleared once populated.
#[test]
fn issue417_t16_title_and_language() {
    // DOCX
    let mut doc = FlowDocument::default();
    let rep = check_docx_accessibility(&doc);
    assert!(rep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentTitle));
    assert!(rep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentLanguage));
    doc.properties.title = Some("報告書".into());
    doc.properties.language = Some("ja-JP".into());
    let rep2 = check_docx_accessibility(&doc);
    assert!(!rep2.issues.iter().any(|i| matches!(i.rule, AccessibilityRuleId::MissingDocumentTitle | AccessibilityRuleId::MissingDocumentLanguage)));

    // XLSX
    let mut xlsx = Presentation::default();
    let mut xs = Slide::new(SlideId(1));
    xs.name = Some("集計".into());
    xlsx.slides.push(xs);
    let xrep = check_xlsx_accessibility(&xlsx);
    assert!(xrep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentTitle));
    assert!(xrep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentLanguage));
    xlsx.properties.title = Some("売上表".into());
    xlsx.properties.language = Some("ja-JP".into());
    let xrep2 = check_xlsx_accessibility(&xlsx);
    assert!(!xrep2.issues.iter().any(|i| matches!(i.rule, AccessibilityRuleId::MissingDocumentTitle | AccessibilityRuleId::MissingDocumentLanguage)));

    // PPTX
    let mut pptx = Presentation::default();
    let mut ps = Slide::new(SlideId(1));
    ps.name = Some("表紙".into());
    pptx.slides.push(ps);
    let prep = check_pptx_accessibility(&pptx);
    assert!(prep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentTitle));
    assert!(prep.issues.iter().any(|i| i.rule == AccessibilityRuleId::MissingDocumentLanguage));
    pptx.properties.title = Some("発表資料".into());
    pptx.properties.language = Some("ja-JP".into());
    let prep2 = check_pptx_accessibility(&pptx);
    assert!(!prep2.issues.iter().any(|i| matches!(i.rule, AccessibilityRuleId::MissingDocumentTitle | AccessibilityRuleId::MissingDocumentLanguage)));
}

/// T26 (L9 / D9): Large documents (600k-cell workbook, long DOCX, 200-slide PPTX) finish under 200 ms.
#[test]
fn issue417_t26_large_documents_under_200ms() {
    // 1. 600,000-cell workbook (#418 scale)
    let mut xlsx = Presentation::default();
    xlsx.properties.title = Some("Huge".into());
    xlsx.properties.language = Some("ja-JP".into());
    let mut slide = Slide::new(SlideId(1));
    slide.name = Some("大規模データ".into());
    let mut sheet = Sheet::default();
    sheet.styles.push(CellStyle { color: Rgb::BLACK, font_size: 1100, ..Default::default() });
    sheet.cells.reserve(600_000);
    for r in 0..60_000u32 {
        for c in 0..10u32 {
            sheet.cells.push(SheetCell {
                row: r, column: c, value: CellValue::Empty, text: "123".into(), kind: CellKind::Number,
                formula: None, style: 0, phonetic: None, runs: None,
            });
        }
    }
    slide.shapes.push(Shape::new(ShapeId(1), EmuRect::default(), ShapeKind::Sheet(std::sync::Arc::new(sheet))));
    xlsx.slides.push(slide);
    let t0 = Instant::now();
    let xrep = check_xlsx_accessibility(&xlsx);
    let dt_xlsx = t0.elapsed();
    assert!(dt_xlsx.as_millis() < 200, "600k-cell XLSX lint took {:?} (>= 200ms)", dt_xlsx);
    assert!(xrep.truncated, "600k-cell XLSX scan should cap cleanly and set truncated=true");

    // 2. 200-slide PPTX
    let mut pptx = Presentation::default();
    pptx.properties.title = Some("200 Slides".into());
    pptx.properties.language = Some("en-US".into());
    for i in 0..200u64 {
        let mut s = Slide::new(SlideId(i + 1));
        s.name = Some(format!("Slide {}", i + 1));
        s.shapes.push(Shape::text_box(ShapeId(1), EmuRect::default(), "Body text"));
        pptx.slides.push(s);
    }
    let t1 = Instant::now();
    let _prep = check_pptx_accessibility(&pptx);
    let dt_pptx = t1.elapsed();
    assert!(dt_pptx.as_millis() < 200, "200-slide PPTX lint took {:?} (>= 200ms)", dt_pptx);

    // 3. Long DOCX (5,000 paragraphs)
    let mut doc = clean_docx_base();
    for i in 1..=5_000u32 {
        doc.body.push(Block::Paragraph(para(i, None, "これは長い文書の本文段落です。")));
    }
    let t2 = Instant::now();
    let _drep = check_docx_accessibility(&doc);
    let dt_docx = t2.elapsed();
    assert!(dt_docx.as_millis() < 200, "5,000-paragraph DOCX lint took {:?} (>= 200ms)", dt_docx);
}

fn base64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => continue,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}
