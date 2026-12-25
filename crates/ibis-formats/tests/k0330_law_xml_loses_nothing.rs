// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0330 (design: tasks/doc/test-design/K0330.md): a statute opened as a document and saved has every element, attribute and text it had: for each element in each place and each attribute that e-Gov's
//! schema allows (`test/fixtures/k0330/cases.tsv`, made by `make.py` there). Formatting put on in the window leaves no `**` in the text, and a text with such characters keeps them.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::Presentation;
use ibis_doc_model::flow::{Block, FlowRun, FlowRunKind};
use ibis_formats::lawtext::{export_presentation_to_law_xml, export_presentation_to_lawtext, path_input_to_markdown};
use ibis_formats::markdown::open_markdown_file;

fn cases() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0330/cases.tsv");
    std::fs::read_to_string(path).unwrap().lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// As the window opens it (`read_file.rs`), and saves it. If opening or saving takes other functions after the fix, these two change; the tests do not.
fn opened(law: &str) -> Result<Presentation, String> {
    let markdown = path_input_to_markdown(Path::new("law.xml"), law.as_bytes()).map_err(|e| e.to_string())?.ok_or("not taken as a statute")?;
    Ok(open_markdown_file(markdown.into_bytes(), None).map_err(|e| e.to_string())?.presentation)
}

fn saved(p: &Presentation) -> Result<String, String> {
    export_presentation_to_law_xml(p).map_err(|e| e.to_string())
}

/// Every element, attribute and text with its path, and how many there are.
fn parts(xml: &str) -> BTreeMap<String, i64> {
    let doc = roxmltree::Document::parse(xml).unwrap_or_else(|e| panic!("not XML ({e}):\n{xml}"));
    let mut out = BTreeMap::new();
    for node in doc.descendants() {
        let path = node.ancestors().filter(|n| n.is_element()).map(|n| n.tag_name().name().to_string()).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
        if node.is_element() {
            *out.entry(format!("<{path}>")).or_default() += 1;
            for a in node.attributes() {
                *out.entry(format!("{path}@{}={}", a.name(), a.value())).or_default() += 1;
            }
        } else if let Some(text) = node.text().map(|t| t.trim_matches([' ', '\n', '\r', '\t'])).filter(|t| node.is_text() && !t.is_empty()) {
            *out.entry(format!("{path}: {text}")).or_default() += 1;
        }
    }
    out
}

/// What `now` lacks (-) and has besides (+).
fn difference(was: &str, now: &str) -> Vec<String> {
    let mut count = parts(was);
    for (part, n) in parts(now) {
        *count.entry(part).or_default() -= n;
    }
    count.into_iter().filter(|(_, n)| *n != 0).map(|(part, n)| format!("{}{part}", if n > 0 { "-" } else { "+" })).collect()
}

fn each_text(p: &mut Presentation, f: &mut dyn FnMut(&mut String) -> bool) -> bool {
    fn blocks(all: &mut [Block], f: &mut dyn FnMut(&mut String) -> bool) -> bool {
        all.iter_mut().any(|b| match b {
            Block::Paragraph(p) => p.runs.iter_mut().any(|r| if let FlowRunKind::Text(t) = &mut r.kind { f(t) } else { false }),
            Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).any(|c| blocks(&mut c.blocks, f)),
        })
    }
    blocks(&mut Arc::make_mut(p.flow.as_mut().expect("a document")).body, f)
}

/// The first `from` of the document typed over with `to`; false: it is not shown.
fn typed(p: &mut Presentation, from: &str, to: &str) -> bool {
    each_text(p, &mut |t| {
        let has = t.contains(from);
        if has {
            *t = t.replacen(from, to, 1);
        }
        has
    })
}

/// The text of the first `Sentence` under `parent`.
fn sentence_in(law: &str, parent: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(law).unwrap();
    let top = doc.descendants().find(|n| n.has_tag_name(parent))?;
    top.descendants().find(|n| n.has_tag_name("Sentence")).and_then(|n| n.text()).filter(|t| t.starts_with('〔')).map(str::to_string)
}

/// Each case, with the text of `parent`'s first sentence changed (`None`: nothing changed). `told`: a save that is refused with a reason is accepted (but never for a preamble).
fn run(what: &str, edit: Option<&str>, only: impl Fn(&str) -> bool) {
    let (mut bad, mut lost, mut told, mut of) = (Vec::new(), BTreeMap::<String, usize>::new(), 0, 0);
    for (name, law) in cases().into_iter().filter(|(n, _)| only(n)) {
        let mut want = law.clone();
        let from = match edit.map(|parent| sentence_in(&law, parent)) {
            Some(None) => continue,
            Some(from) => from,
            None => None,
        };
        of += 1;
        let result = opened(&law).and_then(|mut p| {
            if let Some(from) = &from {
                let to = from.replace('〕', "改〕");
                want = law.replacen(from.as_str(), &to, 1);
                if !typed(&mut p, from, &to) {
                    return Ok(None);
                }
            }
            saved(&p).map(Some)
        });
        match result {
            Err(e) if !e.trim().is_empty() && !law.contains("<Preamble") => {
                told += 1;
                eprintln!("{name}: told: {e}");
            }
            Err(e) => bad.push(format!("{name}: refused: {e:?}")),
            Ok(None) => bad.push(format!("{name}: {} is not in the window", from.unwrap())),
            Ok(Some(now)) => {
                let wrong = difference(&want, &now);
                if !wrong.is_empty() {
                    for w in wrong.iter().filter(|w| w.starts_with("-<")) {
                        *lost.entry(w.rsplit('/').next().unwrap().to_string()).or_default() += 1;
                    }
                    bad.push(format!("{name}: {}", wrong.join("  ")));
                }
            }
        }
    }
    assert!(of > 0);
    eprintln!("{what}: {of} statutes, {told} refused with a reason, {} wrong; elements lost: {lost:?}", bad.len());
    assert!(bad.is_empty(), "{what}: {} of {of} statutes are not as they were (- lost, + new); elements lost: {lost:?}\n{}", bad.len(), bad.join("\n"));
}

/// L01.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l01_opened_and_saved_a_statute_has_all_it_had() {
    run("nothing changed", None, |_| true);
}

/// L02.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l02_with_a_sentence_of_the_body_changed_all_else_is_as_it_was() {
    run("a sentence of the body changed", Some("MainProvision"), |_| true);
}

/// L03.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l03_with_a_sentence_of_the_preamble_or_the_enactment_changed_only_that_is_new() {
    run("a sentence of the preamble changed", Some("Preamble"), |_| true);
    let law = LAW.to_string();
    let mut p = opened(&law).unwrap();
    assert!(typed(&mut p, "ここに公布する", "ここに公布します"), "the enactment is in the window");
    assert_eq!(difference(&law.replace("ここに公布する", "ここに公布します"), &saved(&p).unwrap()), Vec::<String>::new());
}

/// A statute with an enactment, a preamble of two paragraphs, two articles and a supplement.
const LAW: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Law Era=\"Reiwa\" Year=\"7\" Num=\"12\" LawType=\"Act\" Lang=\"ja\"><LawNum>令和七年法律第十二号</LawNum><LawBody><LawTitle>見本に関する法律</LawTitle><EnactStatement>見本に関する法律をここに公布する。</EnactStatement><Preamble><Paragraph Num=\"1\"><ParagraphNum/><ParagraphSentence><Sentence>われらは、見本を定める。</Sentence></ParagraphSentence></Paragraph><Paragraph Num=\"2\"><ParagraphNum/><ParagraphSentence><Sentence>われらは、見本を守る。</Sentence></ParagraphSentence></Paragraph></Preamble><MainProvision><Article Num=\"1\"><ArticleCaption>（目的）</ArticleCaption><ArticleTitle>第一条</ArticleTitle><Paragraph Num=\"1\"><ParagraphNum/><ParagraphSentence><Sentence>この法律は、記号を定める。</Sentence></ParagraphSentence></Paragraph></Article><Article Num=\"2\"><ArticleCaption>（定義）</ArticleCaption><ArticleTitle>第二条</ArticleTitle><Paragraph Num=\"1\"><ParagraphNum/><ParagraphSentence><Sentence>次の用語を使う。</Sentence></ParagraphSentence><Item Num=\"1\"><ItemTitle>一</ItemTitle><ItemSentence><Sentence>見本の用語</Sentence></ItemSentence></Item></Paragraph></Article></MainProvision><SupplProvision><SupplProvisionLabel>附則</SupplProvisionLabel><Paragraph Num=\"1\"><ParagraphNum/><ParagraphSentence><Sentence>この法律は、公布の日から施行する。</Sentence></ParagraphSentence></Paragraph></SupplProvision></LawBody></Law>";

/// The places formatting is put on: a title, a number, the preamble, a caption, a sentence, an item, the supplement.
const PLACES: [&str; 7] = ["見本に関する法律", "われらは、見本を定める。", "目的", "この法律は、記号を定める。", "次の用語を使う。", "見本の用語", "この法律は、公布の日から施行する。"];

/// `text`, all of it or its second and third characters, made a run of its own that `format` changes.
fn formatted(p: &mut Presentation, text: &str, whole: bool, format: &dyn Fn(&mut FlowRun)) {
    let flow = Arc::make_mut(p.flow.as_mut().unwrap());
    for block in &mut flow.body {
        let Block::Paragraph(paragraph) = block else { continue };
        let found = paragraph.runs.iter().position(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.contains(text)));
        let Some(at) = found else { continue };
        let run = paragraph.runs[at].clone();
        let FlowRunKind::Text(all) = &run.kind else { unreachable!() };
        let start = all.find(text).unwrap();
        let place = |n: usize| start + text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
        let (from, to) = if whole { (start, start + text.len()) } else { (place(1), place(3).min(start + text.len())) };
        let mut pieces = Vec::new();
        for (part, on) in [(&all[..from], false), (&all[from..to], true), (&all[to..], false)] {
            if !part.is_empty() {
                let mut piece = run.clone();
                piece.kind = FlowRunKind::Text(part.to_string());
                if on {
                    format(&mut piece);
                }
                pieces.push(piece);
            }
        }
        paragraph.runs.splice(at..=at, pieces);
        return;
    }
    panic!("{text} is not in the window");
}

/// The runs of a Markdown text: the formatting as the reader of Markdown makes it.
fn sample(markdown: &str) -> FlowRun {
    let p = open_markdown_file(format!("{markdown}\n").into_bytes(), None).unwrap().presentation;
    p.flow.unwrap().body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == "sample")).cloned() } else { None }).expect(markdown)
}

/// L04: the formatting cannot be written in the XML: the text is as it was, without `**`, `*`, `~~`, `<u>`, `[...](...)`.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l04_formatting_put_on_leaves_no_marks_in_the_text() {
    let markdown = |m: &'static str| {
        let from = sample(m);
        Box::new(move |r: &mut FlowRun| {
            r.style = from.style.clone();
            r.format = from.format.clone();
            r.link = from.link.clone();
            r.char_style = from.char_style.clone();
        }) as Box<dyn Fn(&mut FlowRun)>
    };
    let formats: Vec<(&str, Box<dyn Fn(&mut FlowRun)>)> = vec![
        ("bold", markdown("**sample**")),
        ("italic", markdown("*sample*")),
        ("bold and italic", markdown("***sample***")),
        ("strike", markdown("~~sample~~")),
        ("code", markdown("`sample`")),
        ("link", markdown("[sample](https://example.com/)")),
        ("underline", Box::new(|r| r.style.underline = true)),
        ("large", Box::new(|r| r.style.size = 2400)),
    ];
    let plain = opened(LAW).unwrap();
    let texts = [saved(&plain).unwrap(), export_presentation_to_lawtext(&plain).unwrap()];
    let mut bad = Vec::new();
    for (name, format) in &formats {
        for place in PLACES {
            for whole in [true, false] {
                let mut p = opened(LAW).unwrap();
                formatted(&mut p, place, whole, format.as_ref());
                let part = if whole { "all" } else { "part" };
                match saved(&p) {
                    Ok(now) => {
                        let wrong = difference(&texts[0], &now);
                        if !wrong.is_empty() {
                            bad.push(format!("{name}, {part} of {place}, xml: {}", wrong.join("  ")));
                        }
                    }
                    Err(e) => bad.push(format!("{name}, {part} of {place}, xml: refused: {e}")),
                }
                let now = export_presentation_to_lawtext(&p).unwrap_or_else(|e| format!("refused: {e}"));
                if now != texts[1] {
                    let line = now.lines().zip(texts[1].lines()).find(|(a, b)| a != b);
                    bad.push(format!("{name}, {part} of {place}, lawtext: {line:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} are not the text:\n{}", bad.len(), formats.len() * PLACES.len() * 4, bad.join("\n"));
}

/// L05: a table put in the body: kept in the file as a table, or the save is refused with a reason; never `|` and `:---` in a sentence.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l05_a_table_put_in_is_a_table_or_the_save_tells() {
    let table = open_markdown_file(b"| ab | cd |\n| :--- | :--- |\n| ef | gh |\n".to_vec(), None).unwrap().presentation.flow.unwrap().body.iter().find(|b| matches!(b, Block::Table(_))).cloned().unwrap();
    let mut bad = Vec::new();
    let blocks = opened(LAW).unwrap().flow.unwrap().body.len();
    for at in 1..=blocks {
        let mut p = opened(LAW).unwrap();
        Arc::make_mut(p.flow.as_mut().unwrap()).body.insert(at, table.clone());
        match saved(&p) {
            Err(e) => assert!(!e.trim().is_empty()),
            Ok(now) => {
                let doc = roxmltree::Document::parse(&now).unwrap();
                let cells: Vec<String> = doc.descendants().filter(|n| n.has_tag_name("TableColumn")).map(|n| n.descendants().filter_map(|t| t.text().filter(|_| t.is_text())).collect::<String>().trim().to_string()).collect();
                let lost: Vec<String> = difference(LAW, &now).into_iter().filter(|d| d.starts_with('-')).collect();
                if cells != ["ab", "cd", "ef", "gh"] || now.contains('|') || now.contains(":--") || !lost.is_empty() {
                    bad.push(format!("before block {at}: cells {cells:?}, `|` {}, lost {lost:?}", now.contains('|')));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {blocks}:\n{}", bad.len(), bad.join("\n"));
}

/// L06: a text with the characters Markdown or XML gives a meaning is kept as it is: in the file (opened and saved) and typed in the window.
#[test]
#[ignore = "K0330: 実装待ち"]
fn k0330_l06_a_text_that_looks_like_markdown_is_kept() {
    let texts = [
        "**甲**", "*甲*", "_甲_", "__甲__", "~~甲~~", "`甲`", "[甲](乙)", "![甲](乙)", "[^1]", "# 甲", "## 甲", "- 甲", "* 甲", "+ 甲", "1. 甲", "1) 甲", "> 甲", "| 甲 | 乙 |", "甲|乙", "---", "***", "```", "~~~", "$甲$", "\\甲\\",
        "甲\\*乙", "a < b & c > d", "<br>", "<u>甲</u>", "<!-- 甲 -->", "&amp;", "&nbsp;", "https://example.com/", "{#甲}", "==甲==", "H~2~O", "甲:乙:", "　甲", "甲　　乙", "a  b", "第三条　甲", "２　甲", "二　甲", "（甲）", "附　則", "law_title: 甲", "\"甲\" '乙'",
    ];
    let sentence = "次の用語を使う。";
    // What is lost whatever the text is: L01's.
    let always = difference(LAW, &saved(&opened(LAW).unwrap()).unwrap());
    let mut bad = Vec::new();
    for text in texts {
        let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        for (how, new, xml) in [("alone", text.to_string(), escaped.clone()), ("in a sentence", format!("次の{text}を使う。"), format!("次の{escaped}を使う。"))] {
            let law = LAW.replace(sentence, &xml);
            let mut p = opened(LAW).unwrap();
            assert!(typed(&mut p, sentence, &new));
            for (from, now) in [("the file", opened(&law).and_then(|p| saved(&p))), ("typed", saved(&p))] {
                match now {
                    Ok(now) => {
                        let wrong = difference(&law, &now).into_iter().filter(|d| !always.contains(d)).collect::<Vec<_>>();
                        if !wrong.is_empty() {
                            bad.push(format!("{new} ({how}, {from}): {}", wrong.join("  ")));
                        }
                    }
                    Err(e) => bad.push(format!("{new} ({how}, {from}): refused: {e}")),
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} are not kept:\n{}", bad.len(), texts.len() * 4, bad.join("\n"));
}
