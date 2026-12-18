// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0279 (`tasks/doc/test-design/K0279.md` T12, T13): a ruby read from text (EPUB's `<ruby>`, Markdown's `{親文字|ルビ}` and `｜親文字《ルビ》`) has the
//! size, raise and alignment Word gives a new ruby (`ibis_doc_model::new_ruby_defaults`), as the ルビ panel's does: with a raise of 0 it was drawn on its base's
//! own line, over the base ("ものすごく文字がぶつかっていて文章が読めない").
use ibis_doc_model::{Block, FlowRunKind, FlowRunStyle};
use ibis_formats::ibis_ooxml::zip::{Archive, EntryMeta, Writer};

/// A vertical (`writing-mode: vertical-rl`) EPUB of one chapter with `body` as its paragraphs.
fn vertical_book(body: &str) -> Vec<u8> {
    let mut zip = Writer::new();
    let mime = b"application/epub+zip";
    zip.add_raw("mimetype", EntryMeta::new(), 0, ibis_formats::ibis_ooxml::zip::crc32(mime), mime.len(), mime).unwrap();
    let mut add = |name, text: &str| zip.add(name, EntryMeta::new(), text.as_bytes()).unwrap();
    add("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="book/content.opf"/></rootfiles></container>"#);
    add(
        "book/content.opf",
        r#"<package version="3.0"><metadata><title>試し</title></metadata><manifest><item id="one" href="one.xhtml" media-type="application/xhtml+xml"/></manifest><spine page-progression-direction="rtl"><itemref idref="one"/></spine></package>"#,
    );
    add("book/one.xhtml", &format!(r#"<html><head><style>html {{ writing-mode: vertical-rl; }}</style></head><body>{body}</body></html>"#));
    zip.finish().unwrap()
}

/// The rubies of a document: (base, size, raise, alignment), and the size of its base as drawn.
fn rubies(opened: ibis_formats::Opened) -> Vec<(String, u32, u32, ibis_doc_model::RubyAlign, u32)> {
    let flow = opened.presentation.flow.as_ref().expect("a flowing document");
    let mut out = Vec::new();
    for block in &flow.body {
        if let Block::Paragraph(p) = block {
            for run in &p.runs {
                if let FlowRunKind::Ruby { base, size, raise, align, .. } = &run.kind {
                    out.push((base.clone(), *size, *raise, *align, run.style.size));
                }
            }
        }
    }
    out
}

/// T12: the rubies of a vertical EPUB and of a horizontal Markdown text are new rubies' (10.5 pt: 5 pt, raised 9 pt, 均等割り付け 2).
#[test]
fn k0279_imported_ruby_uses_new_ruby_defaults() {
    let book = vertical_book("<p><ruby>山路<rt>やまみち</rt></ruby>を<ruby>登<rt>のぼ</rt></ruby>る。</p><p><ruby><rb>東京</rb><rp>（</rp><rt>とうきょう</rt><rp>）</rp></ruby>。</p>");
    let markdown = ibis_formats::markdown::open_markdown("{山路|やまみち}を｜登《のぼ》る。\n".as_bytes().to_vec()).unwrap();
    for (what, opened, count) in [("EPUB", ibis_formats::open(book).unwrap(), 3), ("Markdown", markdown, 2)] {
        let found = rubies(opened);
        assert_eq!(found.len(), count, "{what}: {found:?}");
        for (base, size, raise, align, base_size) in found {
            let (want_size, want_raise, want_align) = ibis_doc_model::new_ruby_defaults(base_size);
            assert_eq!((size, raise, align), (want_size, want_raise, want_align), "{what} {base}: a new ruby's size, raise and alignment over {base_size}");
            assert!(raise > 0, "{what} {base}: raised over its base");
        }
    }
    // Written to a .docx, the ruby's `w:rubyPr` says so over the size of its run (`w:sz`, the book's text: 10 pt): `w:hps` 10, `w:hpsRaise` 18.
    let docx = ibis_formats::epub::to_docx(&vertical_book("<p><ruby>山路<rt>やまみち</rt></ruby>。</p>")).unwrap();
    let archive = Archive::new(docx.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap();
    let main = String::from_utf8(archive.read(entry).unwrap()).unwrap();
    let run = main.split("<w:ruby>").next().unwrap();
    let base_half: u32 = run.rsplit(r#"<w:sz w:val=""#).next().and_then(|t| t.split('"').next()).and_then(|v| v.parse().ok()).unwrap_or(FlowRunStyle::default().size / 50);
    let (size, raise, _) = ibis_doc_model::new_ruby_defaults(base_half * 50);
    for (name, value) in [("hps", size / 50), ("hpsRaise", raise / 50), ("hpsBaseText", base_half)] {
        assert!(main.contains(&format!(r#"<w:{name} w:val="{value}"/>"#)), "w:{name} {value} in {main}");
    }
}

/// T13: one place decides a new ruby's size, raise and alignment: the ルビ panel and the readers of text call `new_ruby_defaults`, and no reader of text
/// makes a ruby of its own numbers. (The readers of files that state a ruby's size, `docx.rs` and JTD, keep the file's.)
#[test]
fn one_place_decides_new_ruby_defaults() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
    let markdown = read("crates/ibis-formats/src/markdown.rs");
    // (The other `FlowRunKind::Ruby {` of markdown.rs is the writer's pattern, `{ base, text, .. }`.)
    let makers = markdown.matches("FlowRunKind::Ruby {").count() - markdown.matches("FlowRunKind::Ruby { base, text, .. }").count();
    assert_eq!(makers, 1, "markdown.rs makes a ruby in one place (imported_ruby)");
    let maker = markdown.split("fn imported_ruby(").nth(1).expect("imported_ruby").split("\n}\n").next().unwrap();
    assert!(maker.contains("new_ruby_defaults("), "imported_ruby takes Word's new ruby's numbers");
    assert!(!read("crates/ibis-formats/src/epub.rs").contains("FlowRunKind::Ruby {"), "the EPUB reader goes through the Markdown one");
    assert!(read("crates/ibis-office-docx/src/ruby_panel.rs").contains("new_ruby_defaults("), "the ルビ panel takes the same numbers");
}

/// K0279 (after T12): a ruby over a heading is Word's new ruby over the heading's size, not the body's (a 5 pt ruby over a heading of 16 pt was too
/// small): the size, raise and alignment of `new_ruby_defaults` of the base's size as drawn, in an EPUB's `<h1>`, `<h2>` and a Markdown `#`, `##`.
#[test]
fn k0279_a_headings_ruby_is_over_the_headings_size() {
    let book = vertical_book("<h1><ruby>草枕<rt>くさまくら</rt></ruby></h1><h2><ruby>一<rt>いち</rt></ruby></h2><p><ruby>山路<rt>やまみち</rt></ruby></p>");
    let markdown = ibis_formats::markdown::open_markdown("# {草枕|くさまくら}\n\n## ｜一《いち》\n\n{山路|やまみち}\n".as_bytes().to_vec()).unwrap();
    for (what, opened) in [("EPUB", ibis_formats::open(book).unwrap()), ("Markdown", markdown)] {
        let found = rubies(opened);
        assert_eq!(found.len(), 3, "{what}: {found:?}");
        let body = found[2].4;
        for (base, size, raise, align, base_size) in &found {
            assert_eq!((*size, *raise, *align), ibis_doc_model::new_ruby_defaults(*base_size), "{what} {base}: a new ruby over {base_size}");
        }
        assert!(found[0].4 > body && found[0].1 > found[2].1, "{what}: the heading's ruby is bigger than the body's: {found:?}");
    }
}
