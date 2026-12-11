// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Written by masanork (sorane-dev/docs cd9953f2, under the ibisOffice CLA); modified by ibis inc. for this tree (#376): the navigation document is not
// in the text (D4), a link into a cell goes to its table, a table in a cell is its text, and the chapters of another direction are sections of the model.
use ibis_formats::{
    epub,
    ibis_ooxml::zip::{EntryMeta, Writer},
};

fn book(fixed: bool, mixed: bool) -> Vec<u8> {
    let mut zip = Writer::new();
    let mime = b"application/epub+zip";
    zip.add_raw(
        "mimetype",
        EntryMeta::new(),
        0,
        ibis_formats::ibis_ooxml::zip::crc32(mime),
        mime.len(),
        mime,
    )
    .unwrap();
    let mut add = |name, text: &str| zip.add(name, EntryMeta::new(), text.as_bytes()).unwrap();
    add(
        "META-INF/container.xml",
        r#"<container><rootfiles><rootfile full-path="book/content.opf"/></rootfiles></container>"#,
    );
    let layout = if fixed {
        r#"<meta property="rendition:layout">pre-paginated</meta>"#
    } else {
        ""
    };
    add(
        "book/content.opf",
        &format!(
            r#"<package version="3.0"><metadata><title>試験</title>{layout}</metadata><manifest>
        <item id="two" href="two.xhtml" media-type="application/xhtml+xml"/>
        <item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
        <item id="one" href="one.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="one"/><itemref idref="two"/></spine></package>"#
        ),
    );
    add(
        "book/nav.xhtml",
        r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="one.xhtml#one">第一章へのリンク</a></li><li><a href="two.xhtml#two">第二章へのリンク</a></li></ol></nav></body></html>"#,
    );
    add(
        "book/one.xhtml",
        r##"<html xmlns:epub="http://www.idpf.org/2007/ops"><body style="writing-mode: vertical-rl"><h1 id="one">第一章</h1>
        <p><ruby>山路<rt>やまみち</rt></ruby>の脚注<a href="two.xhtml#note" epub:type="noteref">1</a>。</p>
        <p><span id="inline">本文内の目印</span> <a id="old" class="note-d" href="two.xhtml#oldnote">[2]</a></p>
        <table id="table"><tr><th colspan="2">見出し</th><th>数</th></tr><tr><td rowspan="2">分類</td><td id="cell">甲</td><td>1</td></tr><tr><td>乙<table><tr><td>内側</td><td><ruby>山路<rt>やまみち</rt></ruby></td></tr></table></td><td>2</td></tr></table>
        <p><img src="pic%20one.png" alt="検証画像" width="12" height="9"/></p><p><img src="https://example.invalid/remote.png" alt="外部画像"/></p>
        </body></html>"##,
    );
    let second_chapter = r##"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><h1 id="two">第二章</h1>
        <p><a href="one.xhtml#inline">本文内へのリンク</a> <a href="one.xhtml#cell">セルへのリンク</a></p>
        <aside id="note" epub:type="footnote"><p>脚注の本文。</p></aside>
        <ul><li id="oldnote"><a href="one.xhtml#old">[2]</a>旧形式の脚注。</li><li>普通の項目</li></ul></body></html>"##;
    let second_chapter = if mixed {
        second_chapter.replace("<body>", "<body style=\"writing-mode:horizontal-tb\">")
    } else {
        second_chapter.to_owned()
    };
    add("book/two.xhtml", &second_chapter);
    let png = base64::Engine::decode(&base64::engine::general_purpose::STANDARD,
        "iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAIAAAA7ljmRAAAAE0lEQVR4nGNkYPjPAANMcBY6BwAkeAEF0tyqqAAAAABJRU5ErkJggg==").unwrap();
    zip.add("book/pic one.png", EntryMeta::new(), &png).unwrap();
    zip.finish().unwrap()
}

#[test]
fn opens_reflowable_epub_with_editable_ruby_images_and_footnotes() {
    let bytes = book(false, false);
    assert!(epub::is_epub(&bytes));
    let md = epub::to_markdown(&bytes).unwrap();
    assert!(md.find("# 第一章").unwrap() < md.find("# 第二章").unwrap());
    assert!(!md.contains("第一章へのリンク"), "the table of contents of the navigation document is not text");
    assert!(md.contains("{山路|やまみち}の脚注[^1]"));
    assert!(md.contains("![検証画像](data:image/png;base64,"));
    assert!(md.contains("外部画像"));
    assert!(!md.contains("example.invalid"));
    let opened = ibis_formats::open(bytes).unwrap();
    let docx = opened
        .source
        .save(&opened.presentation, Default::default())
        .unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(docx.into()).unwrap();
    let xml_part = |path| {
        let entry = archive
            .entries()
            .iter()
            .find(|entry| entry.name == path)
            .unwrap();
        String::from_utf8(archive.read(entry).unwrap()).unwrap()
    };
    let main = xml_part("word/document.xml");
    assert!(main.contains("<w:ruby>"));
    assert!(main.contains("w:name=\"epub2\""));
    assert!(main.contains("<w:drawing"));
    // 12 x 9 pixels: made 10 points on its shorter side, the proportion kept (13.33 pt x 10 pt).
    let extent = main.split("<wp:extent ").nth(1).unwrap();
    let number = |name: &str| extent.split(&format!("{name}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap();
    assert_eq!(number("cy"), 127000.0);
    assert!((number("cx") / number("cy") - 12.0 / 9.0).abs() < 0.001, "{}", number("cx"));
    assert!(main.contains("w:name=\"epub3\""));
    assert!(main.contains("w:anchor=\"epub3\""));
    let tree = roxmltree::Document::parse(&main).unwrap();
    let table = tree.descendants().find(|n| n.has_tag_name("tbl")).unwrap();
    // The link to the cell goes to the bookmark just before its table.
    let link = tree
        .descendants()
        .find(|n| n.has_tag_name("hyperlink") && n.descendants().any(|t| t.is_text() && t.text() == Some("セルへのリンク")))
        .unwrap();
    let name = link.attributes().find(|a| a.name() == "anchor").unwrap().value();
    let before_table = table.prev_sibling_element().unwrap();
    assert!(before_table.descendants().any(|n| n.has_tag_name("bookmarkStart") && n.attributes().any(|a| a.name() == "name" && a.value() == name)));
    assert!(main.contains("<w:tbl>"));
    assert!(main.contains("w:gridSpan"));
    // The table in the cell is its text, the cells of its row apart by " / ".
    assert_eq!(table.descendants().filter(|n| n.has_tag_name("tbl")).count(), 1);
    assert!(md.contains("内側 / {山路"), "{md}");
    assert!(main.contains("内側 / "));
    assert!(main.contains("w:vMerge"));
    assert!(main.contains("tbRl"));
    let footnotes = xml_part("word/footnotes.xml");
    assert!(footnotes.contains("旧形式の脚注。"));
    assert!(!main.contains("旧形式の脚注。"));
    assert!(xml_part("word/footnotes.xml").contains("脚注の本文。"));
}

#[test]
fn rejects_fixed_layout() {
    assert!(epub::to_markdown(&book(true, false)).is_err());
}

#[test]
fn mixed_writing_directions_survive_the_docx_round_trip() {
    // The first chapter vertical, the second horizontal: the first ends a vertical section on its own page, the document's (last) section is horizontal.
    let docx = epub::to_docx(&book(false, true)).unwrap();
    let opened = ibis_formats::open(docx).unwrap();
    let flow = opened.presentation.flow.unwrap();
    assert_eq!(flow.page.direction, ibis_doc_model::CellDirection::LrTb);
    let ends: Vec<_> = flow
        .body
        .iter()
        .filter_map(|block| match block {
            ibis_doc_model::Block::Paragraph(p) if p.section_break != ibis_doc_model::SectionBreak::None => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].section_break, ibis_doc_model::SectionBreak::NextPage);
    assert_eq!(ends[0].section.as_ref().unwrap().page.direction, ibis_doc_model::CellDirection::TbRl);
}
