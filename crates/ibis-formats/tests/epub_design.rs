// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #376: the tests of the design (tasks/doc/test-design/issue-376-epub.md) that need no Word: each `tNN_` is the design's TNN. Every book is made here
//! (D1: only books of our own in the repository) and read the way the window reads it: EPUB, then its .docx, then the .docx opened again (T25).
use ibis_doc_model::{Block, CellDirection, FlowParagraph, SectionBreak};
use ibis_formats::{
    epub,
    ibis_ooxml::zip::{EntryMeta, Writer},
};
use std::time::Duration;

/// A book: its parts besides `mimetype`, and whether `mimetype` comes first, stored, as OCF says.
struct Book {
    parts: Vec<(String, Vec<u8>)>,
    mimetype_first: bool,
}

impl Book {
    fn new() -> Self {
        Book { parts: Vec::new(), mimetype_first: true }
    }
    fn part(mut self, name: &str, data: impl AsRef<[u8]>) -> Self {
        self.parts.push((name.to_owned(), data.as_ref().to_vec()));
        self
    }
    fn container(self) -> Self {
        self.part("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="OEBPS/package.opf"/></rootfiles></container>"#)
    }
    /// A package of version 3.0 whose spine is `spine` (idrefs, `-` before one for `linear="no"`) over chapters `c1.xhtml`… given as bodies.
    fn chapters(self, opf_extra: &str, spine_attrs: &str, chapters: &[&str]) -> Self {
        self.chapters_v("3.0", opf_extra, spine_attrs, chapters)
    }
    fn chapters_v(mut self, version: &str, opf_extra: &str, spine_attrs: &str, chapters: &[&str]) -> Self {
        let mut manifest = String::new();
        let mut spine = String::new();
        for (i, body) in chapters.iter().enumerate() {
            let n = i + 1;
            manifest.push_str(&format!(r#"<item id="c{n}" href="c{n}.xhtml" media-type="application/xhtml+xml"/>"#));
            spine.push_str(&format!(r#"<itemref idref="c{n}"/>"#));
            self = self.part(&format!("OEBPS/c{n}.xhtml"), xhtml(body));
        }
        let opf = format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="{version}"><metadata><title>本</title>{opf_extra}</metadata><manifest>{manifest}</manifest><spine{spine_attrs}>{spine}</spine></package>"#
        );
        self.container().part("OEBPS/package.opf", opf)
    }
    fn bytes(&self) -> Vec<u8> {
        let mut zip = Writer::new();
        let mime = b"application/epub+zip";
        let add_mime = |zip: &mut Writer| zip.add_raw("mimetype", EntryMeta::new(), 0, ibis_formats::ibis_ooxml::zip::crc32(mime), mime.len(), mime).unwrap();
        if self.mimetype_first {
            add_mime(&mut zip);
        }
        for (name, data) in &self.parts {
            zip.add(name, EntryMeta::new(), data).unwrap();
        }
        if !self.mimetype_first {
            add_mime(&mut zip);
        }
        zip.finish().unwrap()
    }
}

fn xhtml(body: &str) -> String {
    format!(r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>章</title></head>{body}</html>"#)
}

/// One chapter of the book, its `<body>` given.
fn one(body: &str) -> Vec<u8> {
    Book::new().chapters("", "", &[body]).bytes()
}

/// The book as the window has it: EPUB to .docx, opened again; its body and the .docx's `word/document.xml`.
struct Read {
    flow: ibis_doc_model::FlowDocument,
    document: String,
    docx: Vec<u8>,
}

fn read(epub_bytes: &[u8]) -> Read {
    let docx = epub::to_docx(epub_bytes).unwrap();
    let opened = ibis_formats::open(docx.clone()).unwrap();
    let flow = (*opened.presentation.flow.unwrap()).clone();
    Read { flow, document: part(&docx, "word/document.xml"), docx }
}

fn part(docx: &[u8], name: &str) -> String {
    try_part(docx, name).unwrap_or_else(|| panic!("{name}"))
}

fn try_part(docx: &[u8], name: &str) -> Option<String> {
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(docx.to_vec().into()).unwrap();
    let entry = zip.entries().iter().find(|e| e.name == name)?;
    Some(String::from_utf8(zip.read(entry).unwrap()).unwrap())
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

fn texts(flow: &ibis_doc_model::FlowDocument) -> Vec<String> {
    paragraphs(flow).iter().map(|p| p.text()).filter(|t| !t.trim().is_empty()).collect()
}

fn error(epub_bytes: &[u8]) -> String {
    match epub::to_docx(epub_bytes) {
        Ok(_) => panic!("opened"),
        Err(e) => e.to_string(),
    }
}

/// A PNG's signature and header only, `w` by `h` pixels (the size the reader takes from the header).
/// A lossless WebP picture of `w` x `h`.
fn webp(w: u32, h: u32) -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::WebP).unwrap();
    out.into_inner()
}

fn png_header(w: u32, h: u32) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&h.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    v
}

#[test]
fn t01_one_chapter_one_paragraph() {
    let r = read(&one("<body><p>こんにちは。</p></body>"));
    assert_eq!(texts(&r.flow), ["こんにちは。"]);
}

#[test]
fn t02_the_spine_order_not_the_manifest_nor_the_names() {
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>本</title></metadata><manifest>
        <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
        <item id="c" href="c.xhtml" media-type="application/xhtml+xml"/><item id="x" href="extra.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="c"/><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
    let book = Book::new()
        .container()
        .part("OEBPS/package.opf", opf)
        .part("OEBPS/a.xhtml", xhtml("<body><p>二</p></body>"))
        .part("OEBPS/b.xhtml", xhtml("<body><p>三</p></body>"))
        .part("OEBPS/c.xhtml", xhtml("<body><p>一</p></body>"))
        .part("OEBPS/extra.xhtml", xhtml("<body><p>外</p></body>"))
        .part("OEBPS/loose.xhtml", xhtml("<body><p>外</p></body>"));
    assert_eq!(texts(&read(&book.bytes()).flow), ["一", "二", "三"]);
}

#[test]
fn t03_linear_no_after_the_reading_order() {
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>本</title></metadata><manifest>
        <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="n" href="n.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="a"/><itemref idref="n" linear="no"/><itemref idref="b"/></spine></package>"#;
    let book = Book::new()
        .container()
        .part("OEBPS/package.opf", opf)
        .part("OEBPS/a.xhtml", xhtml(r##"<body><p>一 <a href="n.xhtml#n">注へ</a></p></body>"##))
        .part("OEBPS/n.xhtml", xhtml(r#"<body><p id="n">注の章</p></body>"#))
        .part("OEBPS/b.xhtml", xhtml("<body><p>二</p></body>"));
    let r = read(&book.bytes());
    assert_eq!(texts(&r.flow), ["一 注へ", "二", "注の章"]);
    // The link to it still has its place.
    let name = r.document.split("w:anchor=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    assert!(r.document.contains(&format!("w:name=\"{name}\"")));
}

#[test]
fn t04_headings_one_to_six() {
    let r = read(&one("<body><h1>一</h1><h2>二</h2><h3>三</h3><h4>四</h4><h5>五</h5><h6>六</h6></body>"));
    for level in 1..=6 {
        assert!(r.document.contains(&format!("<w:pStyle w:val=\"Heading{level}\"/>")), "Heading{level}: {}", r.document);
    }
    let styles: Vec<_> = paragraphs(&r.flow).iter().filter_map(|p| p.style.clone()).collect();
    assert_eq!(styles, (1..=6).map(|l| format!("Heading{l}")).collect::<Vec<_>>());
}

#[test]
fn t05_pictures_of_each_kind_in_place_proportion_kept_no_wider_than_the_text() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20"/></svg>"#;
    let gif = b"GIF89a\x28\x00\x14\x00\x00\x00\x00;".to_vec();
    let book = Book::new()
        .chapters(
            "",
            "",
            &[r#"<body><p>前</p><p><img src="a.png" alt="ピーエヌジー"/></p><p><img src="b.jpg" alt="j"/></p><p><img src="c.gif" alt="g"/></p>
            <p><img src="d.svg" alt="s"/></p><p><img src="e.webp" alt="w"/></p><p><img src="f.webp" alt="壊れたウェブピー"/></p><p><img src="big.png" alt="大"/></p><p>後</p></body>"#],
        )
        .part("OEBPS/a.png", png_header(40, 20))
        .part("OEBPS/b.jpg", b"\xff\xd8\xff\xc0\x00\x11\x08\x00\x14\x00\x28\x03\x01\x22\x00\x02\x11\x01\x03\x11\x01\xff\xd9")
        .part("OEBPS/c.gif", gif)
        .part("OEBPS/d.svg", svg)
        .part("OEBPS/e.webp", webp(40, 20))
        .part("OEBPS/f.webp", b"RIFF\x1a\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x27\x00\x00\x13\x00\x00")
        .part("OEBPS/big.png", png_header(4000, 1000));
    let md = epub::to_markdown(&book.bytes()).unwrap();
    // WebP goes in as PNG (a .docx holds no WebP); one that cannot be read leaves its alternative text.
    assert!(!md.contains("data:image/webp") && md.contains("壊れたウェブピー"));
    assert_eq!(md.matches("](data:image/png;base64,").count(), 3, "a.png, e.webp, big.png");
    for mime in ["png", "jpeg", "gif", "svg+xml"] {
        assert!(md.contains(&format!("](data:image/{mime};base64,")), "{mime}");
    }
    let r = read(&book.bytes());
    let pictures = r.document.matches("<w:drawing").count();
    assert_eq!(pictures, 6, "{}", r.document);
    // Each in its place: between 前 and 後.
    let (before, after) = (r.document.find(">前<").unwrap(), r.document.find(">後<").unwrap());
    assert!(r.document[before..after].matches("<w:drawing").count() == 6);
    assert!(r.document.contains("descr=\"ピーエヌジー\""));
    let extents: Vec<(f64, f64)> = r
        .document
        .split("<wp:extent ")
        .skip(1)
        .map(|e| {
            let n = |k: &str| e.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap();
            (n("cx"), n("cy"))
        })
        .collect();
    // 40 x 20 pictures (the WebP too) keep 2 : 1; the 4000 x 1000 one is 5 in wide (the text's width), 4 : 1.
    assert!((extents[0].0 / extents[0].1 - 2.0).abs() < 0.01, "{extents:?}");
    assert!((extents[4].0 / extents[4].1 - 2.0).abs() < 0.01, "the WebP keeps 2 : 1: {extents:?}");
    assert_eq!(extents[5].0, 5.0 * 914_400.0);
    assert!((extents[5].0 / extents[5].1 - 4.0).abs() < 0.01);
    assert!(extents.iter().all(|e| e.0 <= 5.0 * 914_400.0));
}

/// What is no picture, or declares a side over the limit, leaves its alternative text, not a link whose address is the whole `data:` text (the check of K0188 T10 is after the EPUB reader).
#[test]
fn t05b_a_refused_picture_leaves_its_alternative_text() {
    let book = Book::new()
        .chapters("", "", &[r#"<body><p>前</p><p><img src="a.png" alt="文字の中身"/></p><p><img src="b.jpg" alt="ウェブの頁"/></p><p><img src="c.png" alt="大きすぎ"/></p><p>後</p></body>"#])
        .part("OEBPS/a.png", b"root:x:0:0:root:/root:/bin/sh\n")
        .part("OEBPS/b.jpg", b"<html><body>404</body></html>")
        .part("OEBPS/c.png", png_header(20_000, 1));
    let md = epub::to_markdown(&book.bytes()).unwrap();
    assert!(!md.contains("data:"), "{md}");
    let r = read(&book.bytes());
    assert_eq!(texts(&r.flow), ["前", "文字の中身", "ウェブの頁", "大きすぎ", "後"]);
    assert!(!r.document.contains("<w:drawing") && !r.document.contains("<w:hyperlink"));
}

#[test]
fn t06_ruby() {
    let md = epub::to_markdown(&one(
        "<body><p><ruby>漢字<rt>かんじ</rt></ruby>と<ruby>山<rp>(</rp><rt>やま</rt><rp>)</rp></ruby>と<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>。</p></body>",
    ))
    .unwrap();
    assert!(md.contains("{漢字|かんじ}と{山|やま}と{漢|かん}{字|じ}。"), "{md}");
    let r = read(&one("<body><p><ruby>山<rp>(</rp><rt>やま</rt><rp>)</rp></ruby>と<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>。</p></body>"));
    assert_eq!(r.document.matches("<w:ruby>").count(), 3);
    assert!(!r.document.contains(">(<") && !r.document.contains(">)<"), "the rp parentheses are not text");
    let text = texts(&r.flow).concat();
    assert!(!text.contains('('), "{text}");
}

#[test]
fn t07_footnotes_and_an_endnote_each_once() {
    let book = Book::new().chapters(
        "",
        "",
        &[r##"<body><p>甲<a epub:type="noteref" href="#n1">1</a>乙<a epub:type="noteref" href="#n2">2</a>丙<a epub:type="noteref" href="#n3">3</a>。</p>
        <aside id="n1" epub:type="footnote"><p>注一。</p></aside><aside id="n2" epub:type="footnote"><p>注二。</p></aside>
        <aside id="n3" epub:type="endnote"><p>注三。</p></aside></body>"##],
    );
    let r = read(&book.bytes());
    let notes = part(&r.docx, "word/footnotes.xml");
    let refs = r.document.matches("<w:footnoteReference").count() + r.document.matches("<w:endnoteReference").count();
    assert_eq!(refs, 3);
    for note in ["注一。", "注二。", "注三。"] {
        let in_notes = notes.contains(note) || try_part(&r.docx, "word/endnotes.xml").is_some_and(|e| e.contains(note));
        assert!(in_notes, "{note}");
        assert!(!r.document.contains(note), "{note} is not in the body too");
    }
    // Each reference where its noteref was.
    let body = texts(&r.flow).concat();
    assert!(body.starts_with('甲') && body.contains('乙') && body.contains('丙'));
    assert!(r.document.find(">甲<").unwrap() < r.document.find("Reference").unwrap());
}

#[test]
fn t08_table_header_spans_and_an_empty_cell() {
    let r = read(&one(
        r#"<body><table><thead><tr><th colspan="2">見出し</th><th>三</th></tr></thead><tbody><tr><td rowspan="2">縦</td><td>a</td><td></td></tr><tr><td>b</td><td>c</td></tr></tbody></table></body>"#,
    ));
    let table = r.flow.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("a table");
    assert_eq!(table.rows.len(), 3);
    assert!(r.document.contains("<w:gridSpan w:val=\"2\"/>"));
    assert!(r.document.contains("<w:vMerge w:val=\"restart\"/>"));
    assert!(r.document.matches("<w:vMerge/>").count() == 1, "{}", r.document);
    assert!(r.document.contains("<w:tblHeader"), "the header row repeats as Word's header row");
}

#[test]
fn t09_links_inside_the_book() {
    let book = Book::new().chapters(
        "",
        "",
        &[
            r##"<body><p id="top">一章 <a href="c2.xhtml#far">二章へ</a> <a href="#top">ここへ</a> <a href="c2.xhtml#nowhere">無い所へ</a></p></body>"##,
            r#"<body><p id="far">二章の段落</p></body>"#,
        ],
    );
    let r = read(&book.bytes());
    let anchors: Vec<&str> = r.document.split("w:anchor=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
    assert_eq!(anchors.len(), 2, "two links inside, the third not a link: {anchors:?}");
    for a in &anchors {
        assert!(r.document.contains(&format!("w:name=\"{a}\"")), "{a} has its place");
    }
    // The link to "far" goes to the paragraph of 二章.
    let far = r.document.split(&format!("w:name=\"{}\"", anchors[0])).nth(1).unwrap();
    assert!(far.find("二章の段落").unwrap() < far.find("</w:p>").unwrap());
    assert!(texts(&r.flow).concat().contains("無い所へ"));
}

#[test]
fn t10_vertical_and_horizontal_books() {
    let vertical = Book::new().chapters("", r#" page-progression-direction="rtl""#, &[r#"<body style="writing-mode: vertical-rl"><p>縦</p></body>"#]);
    assert_eq!(read(&vertical.bytes()).flow.page.direction, CellDirection::TbRl);
    let rtl_only = Book::new().chapters("", r#" page-progression-direction="rtl""#, &["<body><p>縦</p></body>"]);
    assert_eq!(read(&rtl_only.bytes()).flow.page.direction, CellDirection::TbRl);
    let horizontal = Book::new().chapters("", "", &["<body><p>横</p></body>"]);
    assert_eq!(read(&horizontal.bytes()).flow.page.direction, CellDirection::LrTb);
}

#[test]
fn t11_alternating_chapters_three_sections() {
    let book = Book::new().chapters(
        "",
        "",
        &[
            r#"<body style="writing-mode: vertical-rl"><p>縦一</p></body>"#,
            r#"<body style="writing-mode: horizontal-tb"><p>横</p></body>"#,
            r#"<body style="writing-mode: vertical-rl"><p>縦二</p></body>"#,
        ],
    );
    let r = read(&book.bytes());
    let ends: Vec<_> = paragraphs(&r.flow).into_iter().filter(|p| p.section_break != SectionBreak::None).collect();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|p| p.section_break == SectionBreak::NextPage), "each direction starts its own page");
    assert_eq!(ends[0].section.as_ref().unwrap().page.direction, CellDirection::TbRl);
    assert_eq!(ends[1].section.as_ref().unwrap().page.direction, CellDirection::LrTb);
    assert_eq!(r.flow.page.direction, CellDirection::TbRl);
    assert_eq!(ends[0].text(), "縦一");
    assert_eq!(ends[1].text(), "横");
    assert_eq!(r.document.matches("<w:sectPr").count(), 3);
}

#[test]
fn t12_inline_formats_lists_quotes_breaks() {
    let r = read(&one(
        "<body><p><em>斜</em><strong>太</strong><u>下</u><s>消</s>H<sub>2</sub>O x<sup>2</sup><br/>次の行</p>\
         <ul><li>一<ul><li>一の一</li></ul></li><li>二</li></ul><ol><li>甲</li><li>乙<ol><li>乙の一</li></ol></li></ol>\
         <blockquote><p>引用</p></blockquote><hr/><p>後</p></body>",
    ));
    let d = &r.document;
    for tag in ["<w:i/>", "<w:b/>", "<w:u w:val=\"single\"/>", "<w:strike/>", "<w:vertAlign w:val=\"subscript\"/>", "<w:vertAlign w:val=\"superscript\"/>", "<w:br/>"] {
        assert!(d.contains(tag), "{tag}");
    }
    let numbered: Vec<_> = paragraphs(&r.flow).into_iter().filter(|p| p.list.is_some()).map(|p| (p.text(), p.list.as_ref().unwrap().level)).collect();
    assert_eq!(numbered, [("一".into(), 0), ("一の一".into(), 1), ("二".into(), 0), ("甲".into(), 0), ("乙".into(), 0), ("乙の一".into(), 1)], "{numbered:?}");
    assert!(texts(&r.flow).contains(&"引用".to_string()));
    assert!(texts(&r.flow).contains(&"後".to_string()));
}

#[test]
fn t14_fixed_layout_refused() {
    let whole = Book::new().chapters(r#"<meta property="rendition:layout">pre-paginated</meta>"#, "", &["<body><p>頁</p></body>"]);
    assert!(error(&whole.bytes()).starts_with(epub::FIXED_LAYOUT_ERROR));
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>本</title></metadata><manifest>
        <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a" properties="rendition:layout-pre-paginated"/></spine></package>"#;
    let chapter = Book::new().container().part("OEBPS/package.opf", opf).part("OEBPS/a.xhtml", xhtml("<body><p>頁</p></body>"));
    assert!(error(&chapter.bytes()).starts_with(epub::FIXED_LAYOUT_ERROR));
    // The window opens nothing (ibis_formats::read is the window's reading).
    assert!(ibis_formats::read(&chapter.bytes()).is_err());
}

#[test]
fn t15_encrypted_text_refused_obfuscated_font_read() {
    let encrypted = |algorithm: &str, uri: &str| {
        format!(
            r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="{algorithm}"/><enc:CipherData><enc:CipherReference URI="{uri}"/></enc:CipherData></enc:EncryptedData></encryption>"#
        )
    };
    let text = Book::new().chapters("", "", &["<body><p>秘</p></body>"]).part("META-INF/encryption.xml", encrypted("http://www.w3.org/2001/04/xmlenc#aes128-cbc", "OEBPS/c1.xhtml"));
    assert!(error(&text.bytes()).starts_with(epub::ENCRYPTED_ERROR));
    let font = Book::new()
        .chapters("", "", &["<body><p>読める</p></body>"])
        .part("OEBPS/f.otf", b"\0\x01\0\0")
        .part("META-INF/encryption.xml", encrypted("http://www.idpf.org/2008/embedding", "OEBPS/f.otf"));
    assert_eq!(texts(&read(&font.bytes()).flow), ["読める"]);
}

#[test]
fn t16_epub2_read_the_same_way() {
    let book = Book::new()
        .chapters_v("2.0", "", r#" toc="ncx""#, &["<body><h1>二の版</h1><p>本文</p></body>"])
        .part("OEBPS/toc.ncx", r#"<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap/></ncx>"#);
    assert_eq!(texts(&read(&book.bytes()).flow), ["二の版", "本文"]);
}

#[test]
fn t36_by_content_not_by_name() {
    // An EPUB whatever its name: ibis_formats::read decides by content, and so does the window's progressive opening.
    let book = one("<body><p>中身</p></body>");
    assert!(epub::is_epub(&book));
    assert!(ibis_formats::read(&book).is_ok());
    // A .docx, a plain ZIP and noise are not EPUBs.
    let docx = epub::to_docx(&book).unwrap();
    assert!(!epub::is_epub(&docx));
    assert!(ibis_formats::read(&docx).is_ok(), "a .docx named .epub opens as the .docx it is");
    let mut zip = Writer::new();
    zip.add("a.txt", EntryMeta::new(), b"a").unwrap();
    let plain = zip.finish().unwrap();
    assert!(!epub::is_epub(&plain));
    assert!(epub::to_docx(&plain).is_err());
    let noise: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    assert!(!epub::is_epub(&noise));
    assert!(epub::to_docx(&noise).is_err());
}

#[test]
fn t40_scripts_never_run_nor_become_text() {
    let r = read(&one(r#"<body onload="document.title='動いた'"><script>document.write('動いた')</script><p onclick="x()">本文</p></body>"#));
    assert_eq!(texts(&r.flow), ["本文"]);
    assert!(!r.document.contains("動いた") && !r.document.contains("document.write"));
}

#[test]
fn t41_nothing_from_the_net() {
    let md = epub::to_markdown(&one(r#"<body><p><img src="https://example.invalid/a.png" alt="外部の画像"/><img src="http://example.invalid/b.png"/></p><link rel="stylesheet" href="https://example.invalid/s.css"/></body>"#)).unwrap();
    assert!(!md.contains("example.invalid"), "{md}");
    assert!(md.contains("外部の画像"), "the alternative text stands where the picture was");
}

#[test]
fn t42_names_outside_the_package() {
    // Chapters that point out of the package, or by absolute paths, read nothing from outside (the reader only reads the ZIP's own entries).
    for href in ["../../evil.xhtml", "/etc/passwd", "C:\\x.xhtml", "file:///etc/passwd"] {
        let opf = format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>本</title></metadata><manifest><item id="a" href="{href}" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#
        );
        let book = Book::new().container().part("OEBPS/package.opf", opf).part("../../evil.xhtml", xhtml("<body><p>外</p></body>"));
        if let Ok(md) = epub::to_markdown(&book.bytes()) {
            assert!(!md.contains("root:"), "{href}");
        }
    }
    // Entries whose names differ by case only: each read by its own name.
    let book = Book::new().chapters("", "", &["<body><p>正</p></body>"]).part("OEBPS/C1.xhtml", xhtml("<body><p>違</p></body>"));
    assert_eq!(texts(&read(&book.bytes()).flow), ["正"]);
}

#[test]
fn t43_entities_not_read_nor_expanded() {
    let xxe = r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY x SYSTEM "file:///C:/Windows/win.ini">]><html xmlns="http://www.w3.org/1999/xhtml"><body><p>&x;</p></body></html>"#;
    let book = Book::new().chapters("", "", &["<body><p>正</p></body>"]);
    let mut book = book;
    book.parts.retain(|(n, _)| n != "OEBPS/c1.xhtml");
    let book = book.part("OEBPS/c1.xhtml", xxe);
    if let Ok(md) = epub::to_markdown(&book.bytes()) {
        assert!(!md.contains("[fonts]") && !md.contains("for 16-bit"), "{md}");
    }
    let mut laughs = String::from(r#"<?xml version="1.0"?><!DOCTYPE html [<!ENTITY a0 "ははは">"#);
    for i in 1..10 {
        laughs.push_str(&format!("<!ENTITY a{i} \"{}\">", format!("&a{};", i - 1).repeat(10)));
    }
    laughs.push_str(r#"]><html xmlns="http://www.w3.org/1999/xhtml"><body><p>&a9;</p></body></html>"#);
    let mut book = Book::new().chapters("", "", &["<body/>"]);
    book.parts.retain(|(n, _)| n != "OEBPS/c1.xhtml");
    let book = book.part("OEBPS/c1.xhtml", laughs);
    let start = std::time::Instant::now();
    let result = epub::to_markdown(&book.bytes());
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(result.map_or(true, |md| md.len() < 64 * 1024 * 1024));
}

#[test]
fn t44_zip_bombs_stop_at_the_limit() {
    // A chapter of 300 MiB of spaces, a few hundred KiB packed.
    let big = vec![b' '; 300 * 1024 * 1024];
    let book = Book::new().chapters("", "", &["<body><p>小</p></body>"]);
    let mut book = book;
    book.parts.retain(|(n, _)| n != "OEBPS/c1.xhtml");
    let book = book.part("OEBPS/c1.xhtml", &big);
    drop(big);
    let bytes = book.bytes();
    let start = std::time::Instant::now();
    assert!(epub::to_docx(&bytes).is_err());
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    // 65,000 entries (a ZIP without ZIP64 holds at most 65,535).
    let mut many = Book::new().chapters("", "", &["<body><p>多</p></body>"]);
    for i in 0..65_000 {
        many.parts.push((format!("x/{i}"), Vec::new()));
    }
    let bytes = many.bytes();
    let start = std::time::Instant::now();
    let _ = epub::to_docx(&bytes);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}

#[test]
fn t45_a_picture_of_too_many_pixels_left_out() {
    let book = Book::new().chapters("", "", &[r#"<body><p>前<img src="huge.png" alt="巨大"/>後</p></body>"#]).part("OEBPS/huge.png", png_header(100_000, 100_000));
    let r = read(&book.bytes());
    assert_eq!(r.document.matches("<w:drawing").count(), 0);
    assert_eq!(texts(&r.flow), ["前巨大後"]);
}

/// D7's 1,000 levels: read on a thread of 1 MiB (the main thread's stack on Windows); more are refused before the XML is parsed.
#[test]
fn t46_deep_nesting_does_not_overflow() {
    let body = format!("<body>{}<p>底</p>{}</body>", "<div>".repeat(990), "</div>".repeat(990));
    let book = one(&body);
    let handle = std::thread::Builder::new().stack_size(1 << 20).spawn(move || epub::to_markdown(&book).unwrap()).unwrap();
    assert!(handle.join().expect("no stack overflow").contains('底'));
    let body = format!("<body>{}<p>底</p>{}</body>", "<div>".repeat(100_000), "</div>".repeat(100_000));
    let book = one(&body);
    let handle = std::thread::Builder::new().stack_size(1 << 20).spawn(move || epub::to_docx(&book).is_ok()).unwrap();
    handle.join().expect("no stack overflow");
}

#[test]
fn t47_broken_structure() {
    // No container.xml: the one .opf is used (D9).
    let mut no_container = Book::new().chapters("", "", &["<body><p>読める</p></body>"]);
    no_container.parts.retain(|(n, _)| n != "META-INF/container.xml");
    assert_eq!(texts(&read(&no_container.bytes()).flow), ["読める"]);
    // No package document: a reason.
    let mut no_opf = Book::new().chapters("", "", &["<body><p>x</p></body>"]);
    no_opf.parts.retain(|(n, _)| !n.ends_with(".opf"));
    assert!(!error(&no_opf.bytes()).is_empty());
    // An empty spine: not opened (D9).
    let empty = Book::new().container().part(
        "OEBPS/package.opf",
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>本</title></metadata><manifest/><spine/></package>"#,
    );
    assert!(error(&empty.bytes()).contains("spine"));
    // mimetype not first: still an EPUB by its content.
    let mut late = Book::new().chapters("", "", &["<body><p>後ろ</p></body>"]);
    late.mimetype_first = false;
    let bytes = late.bytes();
    assert!(epub::is_epub(&bytes));
    assert!(ibis_formats::read(&bytes).is_ok());
}

#[test]
fn t90_every_list_has_epub_alike() {
    assert_eq!(ibis_formats::Kind::from_extension("epub"), Some(ibis_formats::Kind::Document));
    assert_eq!(ibis_formats::Kind::from_extension("EPUB"), Some(ibis_formats::Kind::Document));
    assert!(ibis_formats::Kind::OPENABLE_EXTENSIONS.contains(&"epub"));
    assert!(epub::is_extension("Epub"));
}

#[test]
fn t93_the_reader_never_goes_to_the_net() {
    let source = include_str!("../src/epub.rs");
    for word in ["std::net", "TcpStream", "reqwest", "ureq", "hyper", "curl", "fetch("] {
        assert!(!source.contains(word), "{word}");
    }
}

