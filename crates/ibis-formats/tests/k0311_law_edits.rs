// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0311: what the user rewrites in a statute opened as a document is what `.lawtext` and 法令標準XML are saved with. The front matter the document keeps from its reading (the title, the
//! number, the era, the year, the number of the year and the kind) was written instead of the body.

use ibis_doc_model::Presentation;
use ibis_doc_model::flow::{Block, FlowRunKind};
use ibis_formats::lawtext::{LawDoc, export_presentation_to_law_xml, export_presentation_to_lawtext, parse_law_xml, parse_lawtext, path_input_to_markdown};

const LAW: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Law Era="Heisei" Lang="ja" LawType="Act" Num="088" Year="05">
  <LawNum>平成五年法律第八十八号</LawNum>
  <LawBody>
    <LawTitle>行政手続法</LawTitle>
    <MainProvision>
      <Chapter Num="1">
        <ChapterTitle>第一章　総則</ChapterTitle>
        <Article Num="1">
          <ArticleCaption>（目的等）</ArticleCaption>
          <ArticleTitle>第一条</ArticleTitle>
          <Paragraph Num="1"><ParagraphNum/><ParagraphSentence><Sentence>処分の手続を定める。</Sentence></ParagraphSentence></Paragraph>
          <Paragraph Num="2"><ParagraphNum>２</ParagraphNum><ParagraphSentence><Sentence>別に定める場合を除く。</Sentence></ParagraphSentence>
            <Item Num="1"><ItemTitle>一</ItemTitle><ItemSentence><Sentence>国の処分</Sentence></ItemSentence></Item>
          </Paragraph>
        </Article>
      </Chapter>
    </MainProvision>
    <SupplProvision AmendLawNum="平成六年法律第一号">
      <SupplProvisionLabel>附則</SupplProvisionLabel>
      <Paragraph Num="1"><ParagraphNum/><ParagraphSentence><Sentence>公布の日から施行する。</Sentence></ParagraphSentence></Paragraph>
    </SupplProvision>
    <AppdxTable Num="1"><AppdxTableTitle>別表第一</AppdxTableTitle></AppdxTable>
  </LawBody>
</Law>"#;

/// `LAW` opened as a document, from the XML or from the Lawtext of it.
fn opened(name: &str) -> Presentation {
    let data = if name.ends_with(".xml") { LAW.to_string() } else { ibis_formats::lawtext::to_lawtext(&parse_law_xml(LAW).unwrap()) };
    let markdown = path_input_to_markdown(std::path::Path::new(name), data.as_bytes()).unwrap().expect("a statute");
    ibis_formats::markdown::open_markdown_file(markdown.into_bytes(), None).unwrap().presentation
}

/// The first `from` of the document's text typed over with `to`.
fn rewrite(p: &mut Presentation, from: &str, to: &str) {
    let flow = std::sync::Arc::make_mut(p.flow.as_mut().unwrap());
    for block in &mut flow.body {
        if let Block::Paragraph(paragraph) = block {
            for run in &mut paragraph.runs {
                if let FlowRunKind::Text(text) = &mut run.kind
                    && text.contains(from)
                {
                    *text = text.replacen(from, to, 1);
                    return;
                }
            }
        }
    }
    panic!("no run with {from}");
}

/// The document saved in both formats and read again.
fn saved(p: &Presentation) -> [(&'static str, String, LawDoc); 2] {
    let lawtext = export_presentation_to_lawtext(p).unwrap();
    let xml = export_presentation_to_law_xml(p).unwrap();
    [("lawtext", lawtext.clone(), parse_lawtext(&lawtext).unwrap()), ("xml", xml.clone(), parse_law_xml(&xml).unwrap())]
}

#[test]
fn what_is_rewritten_is_saved() {
    let edits = [
        ("行政手続法", "行政手続改正法"),
        ("平成五年法律第八十八号", "令和七年政令第十二号"),
        ("第一章　総則", "第一章　通則"),
        ("（目的等）", "（趣旨）"),
        ("処分の手続を定める。", "届出の手続を定める。"),
        ("別に定める場合を除く。", "別に定めるものを除く。"),
        ("国の処分", "県の処分"),
        ("平成六年法律第一号", "平成七年法律第二号"),
        ("公布の日から施行する。", "翌日から施行する。"),
        ("別表第一", "別表第二"),
    ];
    let mut bad = Vec::new();
    for source in ["law.xml", "law.lawtext"] {
        let before = saved(&opened(source));
        for (from, to) in edits {
            let mut p = opened(source);
            rewrite(&mut p, from, to);
            for ((format, text, _), (_, old, _)) in saved(&p).iter().zip(&before) {
                if !old.contains(from) {
                    bad.push(format!("{source} as {format}: {from} is not in the file even before the edit:\n{old}"));
                } else if !text.contains(to) || text.contains(from) || text.contains("{#") {
                    bad.push(format!("{source} as {format}: {from} -> {to} is not saved:\n{text}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} not saved\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn both_the_title_and_the_number_rewritten() {
    for source in ["law.xml", "law.lawtext"] {
        let mut p = opened(source);
        rewrite(&mut p, "行政手続法", "新手続法");
        rewrite(&mut p, "平成五年法律第八十八号", "令和元年法律第三号");
        for (format, text, law) in saved(&p) {
            assert_eq!((law.law_title.as_str(), law.law_num.as_str()), ("新手続法", "令和元年法律第三号"), "{source} as {format}:\n{text}");
        }
    }
}

/// The attributes of `<Law>` say what the number says: a rewritten number takes the era, year, number and kind it names, and none of the old one's where it names none.
#[test]
fn the_attributes_follow_a_rewritten_number() {
    let xml_of = |number: &str| {
        let mut p = opened("law.xml");
        rewrite(&mut p, "平成五年法律第八十八号", number);
        parse_law_xml(&export_presentation_to_law_xml(&p).unwrap()).unwrap()
    };
    let attributes = |law: &LawDoc| [law.era.clone(), law.year.clone(), law.num.clone(), law.law_type.clone()].map(Option::unwrap_or_default);
    assert_eq!(attributes(&xml_of("令和七年政令第十二号")), ["Reiwa", "07", "012", "CabinetOrder"]);
    assert_eq!(attributes(&xml_of("昭和元年法律第百二十三号")), ["Showa", "01", "123", "Act"]);
    assert_eq!(attributes(&xml_of("平成五年法律第八十九号")), ["Heisei", "05", "089", "Act"]);
    assert_eq!(attributes(&xml_of("社内規程二")), ["", "", "", ""], "a number that names none");
}

/// A statute that is not edited is written as before: the same title, number and attributes, once each.
#[test]
fn an_unedited_statute_is_written_as_it_was_read() {
    let source = parse_law_xml(LAW).unwrap();
    for (format, text, law) in saved(&opened("law.xml")) {
        assert_eq!((&law.law_title, &law.law_num), (&source.law_title, &source.law_num), "{format}");
        assert_eq!(text.matches("行政手続法").count(), 1, "{format}:\n{text}");
        assert_eq!(law.main_provision, source.main_provision, "{format}");
        if format == "xml" {
            assert_eq!((law.era, law.year, law.num, law.law_type), (source.era.clone(), source.year.clone(), source.num.clone(), source.law_type.clone()));
        }
    }
}

/// A law's Markdown whose first heading is an article keeps the article, and takes its title from the front matter.
#[test]
fn a_first_heading_that_is_an_article_is_no_title() {
    let markdown = "---\ntype: lawtext\nlaw_title: 行政手続法\nlaw_num: 平成五年法律第八十八号\n---\n\n# 第一条\n\n処分の手続を定める。\n";
    let law = ibis_formats::lawtext::parse_markdown_law(markdown).unwrap();
    assert_eq!((law.law_title.as_str(), law.law_num.as_str(), law.main_provision.len()), ("行政手続法", "平成五年法律第八十八号", 1));
}
