// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #376 follow-up test suite (`tasks/doc/test-design/issue-376-epub-corpus-fixes.md`, T01–T20):
//! R01 Alternate Style Tags `<link>` priority, R02 `mimetype` 64 B tolerance, R03 English CLI errors,
//! R04 RTL horizontal languages (`ar`/`he`/`fa`/`ur`) vs CJK vertical, R05 EPUB 3 SVG spine items,
//! and R06 large-spine O(N) linear scaling (including 017-mahabharata.epub when present).

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use ibis_doc_model::{Block, CellDirection, FlowParagraph, SectionBreak};
use ibis_formats::{
    epub,
    ibis_ooxml::zip::{EntryMeta, Writer},
};

struct RawEpub {
    mimetype: Vec<u8>,
    parts: Vec<(String, Vec<u8>)>,
}

impl RawEpub {
    fn new() -> Self {
        Self { mimetype: b"application/epub+zip".to_vec(), parts: Vec::new() }
    }

    fn mimetype(mut self, bytes: impl AsRef<[u8]>) -> Self {
        self.mimetype = bytes.as_ref().to_vec();
        self
    }

    fn part(mut self, name: &str, data: impl AsRef<[u8]>) -> Self {
        self.parts.push((name.to_owned(), data.as_ref().to_vec()));
        self
    }

    fn container(self) -> Self {
        self.part(
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="OEBPS/package.opf"/></rootfiles></container>"#,
        )
    }

    fn build(&self) -> Vec<u8> {
        let mut zip = Writer::new();
        let mime = &self.mimetype;
        zip.add_raw("mimetype", EntryMeta::new(), 0, ibis_formats::ibis_ooxml::zip::crc32(mime), mime.len(), mime)
            .unwrap();
        for (name, data) in &self.parts {
            zip.add(name, EntryMeta::new(), data).unwrap();
        }
        zip.finish().unwrap()
    }
}

struct ReadDoc {
    flow: ibis_doc_model::FlowDocument,
    document: String,
    docx: Vec<u8>,
}

fn read_docx(epub_bytes: &[u8]) -> ReadDoc {
    let docx = epub::to_docx(epub_bytes).expect("epub::to_docx succeeded");
    let opened = ibis_formats::open(docx.clone()).expect("open converted docx");
    let flow = (*opened.presentation.flow.unwrap()).clone();
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(docx.clone().into()).unwrap();
    let entry = zip.entries().iter().find(|e| e.name == "word/document.xml").unwrap();
    let document = String::from_utf8(zip.read(entry).unwrap()).unwrap();
    ReadDoc { flow, document, docx }
}

fn paragraphs(flow: &ibis_doc_model::FlowDocument) -> Vec<&FlowParagraph> {
    flow.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect()
}

fn build_simple_epub(metadata_extra: &str, spine_attrs: &str, manifest_extra: &str, spine_items: &[(&str, &str, &str)], extra_parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut manifest = String::from(manifest_extra);
    let mut spine = String::new();
    let mut book = RawEpub::new().container();
    for (idx, &(href, media_type, itemref_attrs)) in spine_items.iter().enumerate() {
        let id = format!("s{idx}");
        let _ = write!(manifest, r#"<item id="{id}" href="{href}" media-type="{media_type}"/>"#);
        let _ = write!(spine, r#"<itemref idref="{id}"{itemref_attrs}/>"#);
    }
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Test</dc:title>{metadata_extra}</metadata>
  <manifest>{manifest}</manifest>
  <spine{spine_attrs}>{spine}</spine>
</package>"#
    );
    book = book.part("OEBPS/package.opf", opf);
    for &(name, data) in extra_parts {
        book = book.part(name, data);
    }
    book.build()
}

// ---- T01–T06: R01 Alternate Style Tags / <link> priority --------------------

#[test]
fn issue376_t01_preferred_titled_stylesheet_wins_over_later_title() {
    let ch = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ja-JP">
<head>
  <link rel="stylesheet" href="v.css" class="vertical" title="縦組"/>
  <link rel="stylesheet" href="h.css" class="horizontal" title="横組"/>
</head>
<body><p>吾輩は猫である。</p></body>
</html>"#
        .as_bytes();
    let epub_bytes = build_simple_epub(
        "<dc:language>ja-JP</dc:language>",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; -epub-writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; -webkit-writing-mode: horizontal-tb; }"),
        ],
    );
    let r = read_docx(&epub_bytes);
    assert_eq!(r.flow.page.direction, CellDirection::TbRl, "T01: first preferred title='縦組' must win");
    assert!(r.document.contains(r#"<w:textDirection w:val="tbRl""#), "T01: document.xml must contain tbRl");
}

#[test]
fn issue376_t02_alternate_stylesheet_rel_is_ignored() {
    // Case A: persistent vertical + alternate horizontal -> TbRl
    let ch_a = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="v.css"/>
  <link rel="alternate stylesheet" href="h.css" title="横組"/>
</head><body><p>縦書き本文</p></body></html>"#
        .as_bytes();
    let epub_a = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch_a),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; }"),
        ],
    );
    assert_eq!(read_docx(&epub_a).flow.page.direction, CellDirection::TbRl, "T02(A): alternate stylesheet ignored");

    // Case B: leading alternate vertical + persistent horizontal -> LrTb
    let ch_b = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="ALTERNATE StyleSheet" href="v.css" title="縦組"/>
  <link rel="stylesheet" href="h.css"/>
</head><body><p>横書き本文</p></body></html>"#
        .as_bytes();
    let epub_b = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch_b),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; }"),
        ],
    );
    assert_eq!(read_docx(&epub_b).flow.page.direction, CellDirection::LrTb, "T02(B): leading alternate vertical ignored");
}

#[test]
fn issue376_t03_persistent_and_same_title_stylesheets_apply() {
    let ch = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="base.css" title=""/>
  <link rel="stylesheet" href="v1.css" title="縦組"/>
  <link rel="stylesheet" href="v2.css" title="縦組"/>
  <link rel="stylesheet" href="h.css" title="横組"/>
</head><body><p>同じタイトル組</p></body></html>"#
        .as_bytes();
    let epub_bytes = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch),
            ("OEBPS/base.css", b"body { writing-mode: horizontal-tb; }"),
            ("OEBPS/v1.css", b"body { color: black; }"),
            ("OEBPS/v2.css", b"body { writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"body { writing-mode: horizontal-tb; }"),
        ],
    );
    assert_eq!(
        read_docx(&epub_bytes).flow.page.direction,
        CellDirection::TbRl,
        "T03: persistent + second link of same preferred title='縦組' applies, later title='横組' ignored"
    );
}

#[test]
fn issue376_t04_horizontal_preferred_wins_over_vertical_alternate() {
    let ch = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="h.css" title="横組"/>
  <link rel="stylesheet" href="v.css" title="縦組"/>
</head><body><p>横優先本文</p></body></html>"#
        .as_bytes();
    let epub_bytes = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; }"),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }"),
        ],
    );
    assert_eq!(read_docx(&epub_bytes).flow.page.direction, CellDirection::LrTb, "T04: leading title='横組' must win");
}

#[test]
fn issue376_t05_media_filter_inline_override_and_content_preserved() {
    // media="print" horizontal must not override screen vertical; ruby/heading/table/link preserved.
    let ch_media = r##"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="v.css" media="screen"/>
  <link rel="stylesheet" href="h.css" media="print"/>
</head><body>
  <h1 id="top">見出し</h1>
  <p><ruby>漢字<rt>かんじ</rt></ruby>と<a href="#top">戻りリンク</a></p>
  <table><tr><th>列A</th><th>列B</th></tr><tr><td>1</td><td>2</td></tr></table>
</body></html>"##
        .as_bytes();
    let epub_media = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[
            ("OEBPS/c1.xhtml", ch_media),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; }"),
        ],
    );
    let r = read_docx(&epub_media);
    assert_eq!(r.flow.page.direction, CellDirection::TbRl, "T05: media=print ignored, media=screen applied");
    assert!(r.document.contains("<w:ruby"), "T05: ruby preserved");
    assert!(r.document.contains("w:anchor="), "T05: internal link preserved");
    assert!(r.flow.body.iter().any(|b| matches!(b, Block::Table(_))), "T05: table preserved");
    assert!(paragraphs(&r.flow).iter().any(|p| p.text().contains("見出し")), "T05: heading preserved");

    // Inline <body style="writing-mode: horizontal-tb"> overrides linked vertical CSS.
    let ch_inline = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="v.css" media="all"/>
</head><body style="writing-mode: horizontal-tb"><p>インライン優先</p></body></html>"#
        .as_bytes();
    let epub_inline = build_simple_epub(
        "",
        "",
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[("OEBPS/c1.xhtml", ch_inline), ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }")],
    );
    assert_eq!(read_docx(&epub_inline).flow.page.direction, CellDirection::LrTb, "T05: inline body style overrides CSS link");
}

#[test]
fn issue376_t06_alternate_styles_mixed_sections_roundtrip() {
    let ch_v1 = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="v.css" title="縦組"/>
  <link rel="stylesheet" href="h.css" title="横組"/>
</head><body><p>縦一</p></body></html>"#
        .as_bytes();
    let ch_h = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="h.css"/>
</head><body><p>横二</p></body></html>"#
        .as_bytes();
    let ch_v2 = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
  <link rel="stylesheet" href="v.css" title="縦組"/>
  <link rel="stylesheet" href="h.css" title="横組"/>
</head><body><p>縦三</p></body></html>"#
        .as_bytes();
    let epub_bytes = build_simple_epub(
        "",
        "",
        "",
        &[
            ("c1.xhtml", "application/xhtml+xml", ""),
            ("c2.xhtml", "application/xhtml+xml", ""),
            ("c3.xhtml", "application/xhtml+xml", ""),
        ],
        &[
            ("OEBPS/c1.xhtml", ch_v1),
            ("OEBPS/c2.xhtml", ch_h),
            ("OEBPS/c3.xhtml", ch_v2),
            ("OEBPS/v.css", b"html { writing-mode: vertical-rl; }"),
            ("OEBPS/h.css", b"html { writing-mode: horizontal-tb; }"),
        ],
    );
    let r = read_docx(&epub_bytes);
    let breaks: Vec<_> = paragraphs(&r.flow).into_iter().filter(|p| p.section_break != SectionBreak::None).collect();
    assert_eq!(breaks.len(), 2, "T06: 3 sections -> 2 section breaks");
    assert_eq!(breaks[0].section.as_ref().unwrap().page.direction, CellDirection::TbRl);
    assert_eq!(breaks[1].section.as_ref().unwrap().page.direction, CellDirection::LrTb);
    assert_eq!(r.flow.page.direction, CellDirection::TbRl);

    // Save and re-open roundtrip preserves all 3 sections.
    let opened = ibis_formats::open(r.docx).unwrap();
    let resaved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let reopened = ibis_formats::open(resaved).unwrap();
    let flow2 = reopened.presentation.flow.unwrap();
    let breaks2: Vec<_> = paragraphs(&flow2).into_iter().filter(|p| p.section_break != SectionBreak::None).collect();
    assert_eq!(breaks2.len(), 2);
    assert_eq!(breaks2[0].section.as_ref().unwrap().page.direction, CellDirection::TbRl);
    assert_eq!(breaks2[1].section.as_ref().unwrap().page.direction, CellDirection::LrTb);
    assert_eq!(flow2.page.direction, CellDirection::TbRl);
}

// ---- T07–T08: R02/R03 mimetype tolerance & English errors -------------------

#[test]
fn issue376_t07_mimetype_trailing_crlf_and_whitespace_accepted() {
    let mut padded_64 = b"application/epub+zip".to_vec();
    padded_64.resize(64, b' ');
    let cases: [&[u8]; 4] = [
        b"application/epub+zip\r\n",
        b"application/epub+zip\n",
        b" application/epub+zip \r\n",
        &padded_64,
    ];
    for (idx, mime) in cases.iter().enumerate() {
        let epub_bytes = RawEpub::new()
            .mimetype(mime)
            .container()
            .part(
                "OEBPS/package.opf",
                r#"<package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata><title>M</title></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
            )
            .part("OEBPS/c1.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Hello EPUB</p></body></html>"#)
            .build();
        assert!(epub::is_epub(&epub_bytes), "T07 case {idx}: is_epub must accept {}B mimetype", mime.len());
        let r = read_docx(&epub_bytes);
        assert!(paragraphs(&r.flow).iter().any(|p| p.text().contains("Hello EPUB")), "T07 case {idx}: body imported");
    }
}

#[test]
fn issue376_t08_oversized_or_invalid_mimetype_rejected_in_english() {
    let mut over_65 = b"application/epub+zip".to_vec();
    over_65.resize(65, b' ');
    for (label, mime) in [("65B", over_65.as_slice()), ("wrong-mime", b"text/plain".as_slice())] {
        let epub_bytes = RawEpub::new()
            .mimetype(mime)
            .container()
            .part(
                "OEBPS/package.opf",
                r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>M</title></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
            )
            .part("OEBPS/c1.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>x</p></body></html>"#)
            .build();
        let err = epub::to_docx(&epub_bytes).expect_err(label).to_string();
        assert!(err.is_ascii(), "T08 ({label}): error must be pure ASCII English, got: {err}");
    }
}

// ---- T11–T14: R04 RTL horizontal languages vs CJK vertical ------------------

#[test]
fn issue376_t11_arabic_and_hebrew_rtl_books_stay_horizontal_bidi() {
    for (lang, text) in [
        ("ar", "مرحبا بالعالم"),
        ("ar-SA", "النص العربي"),
        ("he", "שלום עולם"),
        ("he-IL", "טקסט בעברית"),
        ("iw", "עברית ישנה"),
        ("fa", "سلام دنیا"),
        ("ur", "اردو متن"),
    ] {
        let ch = format!(r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="{lang}"><body><p>{text}</p></body></html>"#);
        let epub_bytes = build_simple_epub(
            &format!("<dc:language>{lang}</dc:language>"),
            r#" page-progression-direction="rtl""#,
            "",
            &[("c1.xhtml", "application/xhtml+xml", "")],
            &[("OEBPS/c1.xhtml", ch.as_bytes())],
        );
        let r = read_docx(&epub_bytes);
        assert_eq!(r.flow.page.direction, CellDirection::LrTb, "T11 ({lang}): must be horizontal LrTb, not TbRl");
        assert!(!r.document.contains(r#"<w:textDirection w:val="tbRl""#), "T11 ({lang}): must not emit tbRl");
        assert!(r.document.contains("<w:bidi/>"), "T11 ({lang}): must emit <w:bidi/>");
        assert!(paragraphs(&r.flow).iter().any(|p| p.bidi && p.text().contains(text)), "T11 ({lang}): reopened paragraph keeps bidi=true");
    }
}

#[test]
fn issue376_t12_cjk_and_unspecified_ppd_rtl_remain_vertical() {
    for (meta, ch) in [
        ("<dc:language>ja</dc:language>", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ja"><body><p>日本語縦書き</p></body></html>"#),
        ("<dc:language>ja-JP</dc:language>", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ja-JP"><body><p>日本語縦書き</p></body></html>"#),
        ("<dc:language>zh-Hant</dc:language>", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="zh-Hant"><body><p>繁體中文</p></body></html>"#),
        ("", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>縦</p></body></html>"#),
    ] {
        let epub_bytes = build_simple_epub(
            meta,
            r#" page-progression-direction="rtl""#,
            "",
            &[("c1.xhtml", "application/xhtml+xml", "")],
            &[("OEBPS/c1.xhtml", ch.as_bytes())],
        );
        let r = read_docx(&epub_bytes);
        assert_eq!(r.flow.page.direction, CellDirection::TbRl, "T12 ({meta}): CJK / unspecified ppd=rtl must remain TbRl");
        assert!(!r.document.contains("<w:bidi/>"), "T12 ({meta}): vertical CJK must not emit w:bidi");
    }
}

#[test]
fn issue376_t13_explicit_css_writing_mode_overrides_language_default() {
    // Arabic + explicit vertical-rl -> TbRl
    let ar_vert = build_simple_epub(
        "<dc:language>ar</dc:language>",
        r#" page-progression-direction="rtl""#,
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[(
            "OEBPS/c1.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ar"><body style="writing-mode: vertical-rl"><p>نص عمودي</p></body></html>"#.as_bytes(),
        )],
    );
    assert_eq!(read_docx(&ar_vert).flow.page.direction, CellDirection::TbRl, "T13: explicit vertical-rl overrides ar");

    // Japanese + explicit horizontal-tb -> LrTb
    let ja_horz = build_simple_epub(
        "<dc:language>ja</dc:language>",
        r#" page-progression-direction="rtl""#,
        "",
        &[("c1.xhtml", "application/xhtml+xml", "")],
        &[(
            "OEBPS/c1.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ja"><body style="writing-mode: horizontal-tb"><p>横書き</p></body></html>"#.as_bytes(),
        )],
    );
    assert_eq!(read_docx(&ja_horz).flow.page.direction, CellDirection::LrTb, "T13: explicit horizontal-tb overrides ja ppd=rtl");
}

#[test]
fn issue376_t14_rtl_ltr_mixed_and_empty_chapter() {
    let epub_bytes = build_simple_epub(
        "<dc:language>ar</dc:language>",
        r#" page-progression-direction="rtl""#,
        "",
        &[
            ("c1.xhtml", "application/xhtml+xml", ""),
            ("c2.xhtml", "application/xhtml+xml", ""),
            ("c3.xhtml", "application/xhtml+xml", ""),
        ],
        &[
            ("OEBPS/c1.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ar" dir="rtl"><body><p>فصل عربي</p></body></html>"#.as_bytes()),
            ("OEBPS/c2.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="ar" dir="rtl"><body></body></html>"#.as_bytes()),
            ("OEBPS/c3.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" dir="ltr"><body><p>English chapter</p></body></html>"#.as_bytes()),
        ],
    );
    let r = read_docx(&epub_bytes);
    assert_eq!(r.flow.page.direction, CellDirection::LrTb, "T14: no tbRl leak");
    assert!(!r.document.contains(r#"<w:textDirection w:val="tbRl""#));
    let ps = paragraphs(&r.flow);
    let ar_p = ps.iter().find(|p| p.text().contains("فصل عربي")).expect("Arabic paragraph");
    let en_p = ps.iter().find(|p| p.text().contains("English chapter")).expect("English paragraph");
    assert!(ar_p.bidi, "T14: Arabic chapter paragraph has bidi=true");
    assert!(!en_p.bidi, "T14: English chapter paragraph has bidi=false");
}

// ---- T15–T18: R05 EPUB 3 SVG spine items ------------------------------------

#[test]
fn issue376_t15_svg_spine_item_imported_in_reading_order() {
    let svg = r##"<?xml version="1.0" encoding="utf-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
  <title>図タイトル</title>
  <rect x="0" y="0" width="200" height="100" fill="#336699"/>
</svg>"##
        .as_bytes();
    let epub_bytes = build_simple_epub(
        "",
        "",
        "",
        &[
            ("c1.xhtml", "application/xhtml+xml", ""),
            ("pic.svg", "image/svg+xml", ""),
            ("c2.xhtml", "application/xhtml+xml", ""),
        ],
        &[
            ("OEBPS/c1.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>前章テキスト</p></body></html>"#.as_bytes()),
            ("OEBPS/pic.svg", svg),
            ("OEBPS/c2.xhtml", r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>後章テキスト</p></body></html>"#.as_bytes()),
        ],
    );
    let r = read_docx(&epub_bytes);
    let pos_before = r.document.find("前章テキスト").expect("before text");
    let pos_drawing = r.document.find("<w:drawing").expect("svg drawing");
    let pos_after = r.document.find("後章テキスト").expect("after text");
    assert!(pos_before < pos_drawing && pos_drawing < pos_after, "T15: SVG chapter stays in reading order");
    assert!(r.document.contains(r#"descr="図タイトル""#), "T15: SVG <title> preserved as alt text");

    // Roundtrip save keeps the drawing.
    let opened = ibis_formats::open(r.docx).unwrap();
    let resaved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(resaved.into()).unwrap();
    let entry = zip.entries().iter().find(|e| e.name == "word/document.xml").unwrap();
    let xml2 = String::from_utf8(zip.read(entry).unwrap()).unwrap();
    assert!(xml2.contains("<w:drawing"), "T15: SVG drawing survives roundtrip save");
}

#[test]
fn issue376_t16_svg_spine_boundaries_viewbox_links_and_nonlinear() {
    // (1) Single SVG-only chapter EPUB with viewBox="0 0 800 400" (no width/height -> clamped to 5 in = 480x240, 2:1 ratio)
    let svg_vb = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 400"><desc>Ratio 2 to 1</desc><rect width="800" height="400" fill="red"/></svg>"#;
    let svg_only = build_simple_epub(
        "",
        "",
        "",
        &[("only.svg", "image/svg+xml", "")],
        &[("OEBPS/only.svg", svg_vb)],
    );
    let r1 = read_docx(&svg_only);
    assert!(r1.document.contains("<w:drawing"), "T16(1): single SVG chapter imported");
    assert!(r1.document.contains(r#"descr="Ratio 2 to 1""#), "T16(1): <desc> fallback alt text");
    // 5 in = 4_572_000 EMU, 2.5 in = 2_286_000 EMU (2:1 aspect ratio, <= 5 in wide).
    let extent = r1.document.split(r#"<wp:extent "#).nth(1).and_then(|s| s.split("/>").next()).expect("wp:extent");
    let cx: i64 = extent.split(r#"cx=""#).nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
    let cy: i64 = extent.split(r#"cy=""#).nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
    assert!(cx <= 4_572_000 + 10_000, "T16(2): clamped to 5 inches, got cx={cx}");
    let ratio = cx as f64 / cy as f64;
    assert!((ratio - 2.0).abs() < 0.05, "T16(2): 2:1 aspect ratio preserved, got {ratio:.3} (cx={cx}, cy={cy})");

    // (3) Internal link to SVG chapter + (4) linear="no" SVG placed at the end.
    let epub_link = build_simple_epub(
        "",
        "",
        "",
        &[
            ("nl.svg", "image/svg+xml", r#" linear="no""#),
            ("c1.xhtml", "application/xhtml+xml", ""),
            ("c2.xhtml", "application/xhtml+xml", ""),
        ],
        &[
            ("OEBPS/nl.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><title>Nonlinear SVG</title><circle cx="60" cy="40" r="30"/></svg>"#),
            ("OEBPS/c1.xhtml", br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>First <a href="nl.svg">see svg</a></p></body></html>"#),
            ("OEBPS/c2.xhtml", br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Second</p></body></html>"#),
        ],
    );
    let r2 = read_docx(&epub_link);
    assert!(r2.document.contains("w:anchor="), "T16(3): internal link to SVG chapter resolved");
    let pos_second = r2.document.find("Second").expect("Second");
    let pos_drawing = r2.document.find("<w:drawing").expect("nonlinear SVG drawing");
    assert!(pos_second < pos_drawing, "T16(4): linear=no SVG chapter ordered after linear chapters");
}

#[test]
fn issue376_t17_svg_spine_security_and_limits() {
    // (1) XXE / ENTITY declaration rejected cleanly.
    let xxe = br#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg"><text>&xxe;</text></svg>"#;
    let epub_xxe = build_simple_epub("", "", "", &[("a.svg", "image/svg+xml", "")], &[("OEBPS/a.svg", xxe)]);
    let err = epub::to_docx(&epub_xxe).expect_err("T17(1): XXE SVG rejected").to_string();
    assert!(err.is_ascii(), "T17(1): ASCII error: {err}");

    // (1b) Malformed XML SVG rejected cleanly.
    let bad_xml = br#"<svg xmlns="http://www.w3.org/2000/svg"><unclosed>"#;
    let epub_bad = build_simple_epub("", "", "", &[("a.svg", "image/svg+xml", "")], &[("OEBPS/a.svg", bad_xml)]);
    assert!(epub::to_docx(&epub_bad).is_err(), "T17(1b): malformed SVG rejected");

    // (2) Nesting deeper than MAX_DEPTH (1,000) rejected cleanly without stack overflow.
    let mut deep = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg">"#);
    for _ in 0..1_050 {
        deep.push_str("<g>");
    }
    for _ in 0..1_050 {
        deep.push_str("</g>");
    }
    deep.push_str("</svg>");
    let epub_deep = build_simple_epub("", "", "", &[("a.svg", "image/svg+xml", "")], &[("OEBPS/a.svg", deep.as_bytes())]);
    assert!(epub::to_docx(&epub_deep).is_err(), "T17(2): deeply nested SVG rejected");

    // (4) <script> and external https:// image reference: imported without panic or network I/O.
    let active_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><title>Safe</title><script>alert(1)</script><image href="https://example.invalid/x.png" width="100" height="100"/></svg>"#;
    let epub_active = build_simple_epub("", "", "", &[("a.svg", "image/svg+xml", "")], &[("OEBPS/a.svg", active_svg)]);
    let r = read_docx(&epub_active);
    assert!(r.document.contains("<w:drawing"), "T17(4): SVG with script/external ref handled safely without panic");
}

#[test]
fn issue376_t18_non_core_spine_media_type_still_rejected() {
    for mime in ["application/octet-stream", "application/javascript"] {
        let epub_bytes = build_simple_epub(
            "",
            "",
            "",
            &[("blob.bin", mime, "")],
            &[("OEBPS/blob.bin", b"binary")],
        );
        let err = epub::to_docx(&epub_bytes).expect_err(mime).to_string();
        assert!(err.contains("not XHTML"), "T18 ({mime}): unexpected error: {err}");
        assert!(err.is_ascii());
    }
}

// ---- T19–T20: R06 Large spine O(N) linear scaling ---------------------------

fn make_large_mahabharata_like_epub(chapters: usize, spans_per_chapter: usize, alternate_dirs: bool) -> Vec<u8> {
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut book = RawEpub::new().container();
    for c in 0..chapters {
        let id = format!("c{c}");
        let href = format!("c{c}.xhtml");
        let _ = write!(manifest, r#"<item id="{id}" href="{href}" media-type="application/xhtml+xml"/>"#);
        let _ = write!(spine, r#"<itemref idref="{id}"/>"#);
        let style = if alternate_dirs && c % 4 == 0 {
            r#" style="writing-mode: vertical-rl""#
        } else if alternate_dirs && c % 4 == 2 {
            r#" style="writing-mode: horizontal-tb""#
        } else {
            ""
        };
        let mut body = format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body{style}>"#);
        for s in 0..spans_per_chapter {
            let _ = write!(body, r#"<span id="ln{s}">Line {c}-{s} text content</span><br/>"#);
        }
        body.push_str("</body></html>");
        book = book.part(&format!("OEBPS/{href}"), body);
    }
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>Large</title></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    book.part("OEBPS/package.opf", opf).build()
}

#[test]
fn issue376_t19_large_spine_linear_scaling_under_5s() {
    let epub_500 = make_large_mahabharata_like_epub(500, 20, true);
    let epub_2000 = make_large_mahabharata_like_epub(2000, 20, false);

    let t0 = Instant::now();
    let docx_500 = epub::to_docx(&epub_500).expect("500 chapters");
    let d500 = t0.elapsed();

    let t1 = Instant::now();
    let docx_2000 = epub::to_docx(&epub_2000).expect("2000 chapters");
    let d2000 = t1.elapsed();

    assert!(
        d2000 < Duration::from_secs(5),
        "T19: 2,000-chapter synthetic EPUB took {d2000:?} (limit 5s; 500ch={d500:?})"
    );
    let ratio = d2000.as_secs_f64() / d500.as_secs_f64().max(0.01);
    assert!(
        ratio < 6.0,
        "T19: expected near-linear scaling t(2000)/t(500) < 6.0, got {ratio:.2} (500ch={d500:?}, 2000ch={d2000:?})"
    );
    // Verify first and last chapter content survived.
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(docx_2000.into()).unwrap();
    let entry = zip.entries().iter().find(|e| e.name == "word/document.xml").unwrap();
    let doc_xml = String::from_utf8(zip.read(entry).unwrap()).unwrap();
    assert!(doc_xml.contains("Line 0-0 text content") && doc_xml.contains("Line 1999-19 text content"));
    assert!(!docx_500.is_empty());
}

#[test]
fn issue376_t20_real_mahabharata_under_15s_when_present() {
    let candidates = [
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/corpus/epub-150/horizontal-reflow/017-mahabharata.epub"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../ibisOffice/test/corpus/epub-150/horizontal-reflow/017-mahabharata.epub"),
    ];
    let Some(path) = candidates.into_iter().find(|p| p.exists()) else {
        return;
    };
    let bytes = std::fs::read(&path).expect("read mahabharata.epub");
    let start = Instant::now();
    let docx = epub::to_docx(&bytes).expect("017-mahabharata.epub to_docx");
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(15),
        "T20: 017-mahabharata.epub took {elapsed:?} (must be < 15s)"
    );
    assert!(docx.len() > 100_000, "T20: non-empty DOCX output (len={})", docx.len());
}
