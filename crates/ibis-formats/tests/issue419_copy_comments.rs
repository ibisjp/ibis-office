// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #419 (`tasks/doc/test-design/issue-419.md`, T1–T8):
//! `Writer::write_copy` must preserve comment markers (`w:commentRangeStart`, `w:commentRangeEnd`,
//! `w:commentReference`) belonging to the copied/new paragraph while stripping unreferenced template
//! comment markers and all non-comment template marks (`bookmarkStart`/`End`, `permStart`/`End`,
//! `subDoc`, `sectPr`, `rsid*`).

use ibis_doc_model::flow_command::{
    CommentAuthor, add_comment, reply_comment, resolve_comment,
};
use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowDocument, FlowParagraph, FlowPos, FlowRunKind};
use ibis_formats::{Kind, SaveOptions};

fn author(name: &str) -> CommentAuthor {
    CommentAuthor {
        author: name.into(),
        initials: name.chars().next().unwrap_or('A').to_string(),
        date: "2026-12-12T00:00:00Z".into(),
    }
}

fn flow(p: &ibis_doc_model::Presentation) -> &FlowDocument {
    p.flow.as_ref().expect("flow document")
}

fn body_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            Block::Table(_) => None,
        })
        .collect()
}

fn para_comment_marks(p: &FlowParagraph) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let (mut starts, mut ends, mut refs) = (Vec::new(), Vec::new(), Vec::new());
    for r in &p.runs {
        match r.kind {
            FlowRunKind::CommentStart(id) => starts.push(id),
            FlowRunKind::CommentEnd(id) => ends.push(id),
            FlowRunKind::CommentRef(id) => refs.push(id),
            _ => {}
        }
    }
    (starts, ends, refs)
}

/// Inspect `<w:p>` elements in `word/document.xml` in order, returning `(starts, ends, refs)` per paragraph.
fn xml_paragraph_comment_marks(docx: &[u8]) -> Vec<(Vec<u32>, Vec<u32>, Vec<u32>)> {
    let xml = ibis_formats::test_files::part_text(docx, "word/document.xml").expect("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("parse document.xml");
    let body = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
        .expect("w:body");
    body.children()
        .filter(|n| n.is_element() && n.tag_name().name() == "p")
        .map(|p| {
            let (mut starts, mut ends, mut refs) = (Vec::new(), Vec::new(), Vec::new());
            for n in p.descendants().filter(|n| n.is_element()) {
                let id = n
                    .attributes()
                    .find(|a| a.name() == "id")
                    .and_then(|a| a.value().parse::<u32>().ok());
                match (n.tag_name().name(), id) {
                    ("commentRangeStart", Some(id)) => starts.push(id),
                    ("commentRangeEnd", Some(id)) => ends.push(id),
                    ("commentReference", Some(id)) => refs.push(id),
                    _ => {}
                }
            }
            (starts, ends, refs)
        })
        .collect()
}

fn xml_comment_ids(docx: &[u8]) -> Vec<u32> {
    let xml = ibis_formats::test_files::part_text(docx, "word/comments.xml").expect("word/comments.xml");
    let doc = roxmltree::Document::parse(&xml).expect("parse comments.xml");
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "comment")
        .filter_map(|n| n.attributes().find(|a| a.name() == "id").and_then(|a| a.value().parse::<u32>().ok()))
        .collect()
}

fn run_flow(doc: &mut Document, commands: Vec<FlowCommand>) {
    doc.execute(commands.into_iter().map(Command::Flow).collect())
        .expect("flow command succeeds");
}

fn seed_docx_with_text(text: &str) -> Vec<u8> {
    let opened = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0 = body_paragraphs(flow(doc.presentation()))[0].id;
    run_flow(
        &mut doc,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0, 0),
            text: text.into(),
            format: None,
        }],
    );
    opened.source.save(doc.presentation(), SaveOptions::default()).unwrap()
}

/// T1 (R1, R3): Markdown CriticMarkup comments survive saving to `.docx`, reloading, and re-exporting to Markdown.
#[test]
fn issue419_t01_markdown_comment_saved_to_docx_and_roundtrips() {
    let md = "最初の段落。\n\n本文テキスト{>>Alice: 確認済<<}の続き。\n\n別の段落{>>Bob: 要修正<<}です。\n";
    let opened = ibis_formats::markdown::open_markdown(md.as_bytes().to_vec()).unwrap();
    let docx = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();

    let comment_ids = xml_comment_ids(&docx);
    assert_eq!(comment_ids.len(), 2, "comments.xml should have 2 comments: {comment_ids:?}");
    let xml_marks = xml_paragraph_comment_marks(&docx);
    let all_starts: Vec<u32> = xml_marks.iter().flat_map(|m| m.0.iter().copied()).collect();
    let all_ends: Vec<u32> = xml_marks.iter().flat_map(|m| m.1.iter().copied()).collect();
    let all_refs: Vec<u32> = xml_marks.iter().flat_map(|m| m.2.iter().copied()).collect();
    assert_eq!(all_starts, comment_ids, "commentRangeStart IDs must match comments.xml");
    assert_eq!(all_ends, comment_ids, "commentRangeEnd IDs must match comments.xml");
    assert_eq!(all_refs, comment_ids, "commentReference IDs must match comments.xml");

    let reread = ibis_formats::open(docx).unwrap();
    let reread_flow = flow(&reread.presentation);
    assert_eq!(reread_flow.comments.len(), 2);
    let model_refs: Vec<u32> = body_paragraphs(reread_flow)
        .iter()
        .flat_map(|p| para_comment_marks(p).2)
        .collect();
    assert_eq!(model_refs, comment_ids, "reloaded FlowDocument must preserve CommentRef runs");

    let reexported = ibis_formats::markdown::export_presentation_to_markdown(&reread.presentation).unwrap();
    assert!(reexported.contains("{>>Alice: 確認済<<}"), "missing Alice comment after docx roundtrip:\n{reexported}");
    assert!(reexported.contains("{>>Bob: 要修正<<}"), "missing Bob comment after docx roundtrip:\n{reexported}");
}

/// T2 (R1, R2): Splitting a commented paragraph before the comment moves the comment into the copied second half without duplicating it on the first half.
#[test]
fn issue419_t02_split_paragraph_keeps_comment_in_copied_second_half() {
    let base = seed_docx_with_text("前半テキスト 後半対象テキスト");
    let opened = ibis_formats::open(base).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0 = body_paragraphs(flow(doc.presentation()))[0].id;
    let cmds = add_comment(flow(doc.presentation()), FlowPos::new(p0, 7), FlowPos::new(p0, 11), &author("Alice"), "後半の確認").unwrap();
    run_flow(&mut doc, cmds);
    let seeded = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();

    // Reopen, split before the comment so the second half is written via `write_copy`.
    let opened2 = ibis_formats::open(seeded).unwrap();
    let mut doc2 = Document::new(opened2.presentation);
    let p0_id = body_paragraphs(flow(doc2.presentation()))[0].id;
    run_flow(
        &mut doc2,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, 6),
            text: "\n".into(),
            format: None,
        }],
    );
    let saved = opened2.source.save(doc2.presentation(), SaveOptions::default()).unwrap();

    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks.len(), 2, "expected 2 paragraphs: {xml_marks:?}");
    assert_eq!(xml_marks[0], (vec![], vec![], vec![]), "first half must not retain template comment markers");
    assert_eq!(xml_marks[1].0.len(), 1, "copied second half must keep commentRangeStart: {:?}", xml_marks[1]);
    assert_eq!(xml_marks[1].1, xml_marks[1].0, "copied second half must keep commentRangeEnd: {:?}", xml_marks[1]);
    assert_eq!(xml_marks[1].2, xml_marks[1].0, "copied second half must keep commentReference: {:?}", xml_marks[1]);

    let reread = ibis_formats::open(saved).unwrap();
    let paras = body_paragraphs(flow(&reread.presentation));
    assert_eq!(para_comment_marks(paras[0]), (vec![], vec![], vec![]));
    assert_eq!(para_comment_marks(paras[1]), xml_marks[1]);
}

/// T3 (R2, R6): Copying a commented template paragraph into a new paragraph with no comment strips all template comment markers from the copy.
#[test]
fn issue419_t03_copy_without_comment_strips_template_comment_markers() {
    let base = seed_docx_with_text("コメント対象文");
    let opened = ibis_formats::open(base).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0 = body_paragraphs(flow(doc.presentation()))[0].id;
    let cmds = add_comment(flow(doc.presentation()), FlowPos::new(p0, 0), FlowPos::new(p0, 4), &author("Alice"), "元段落コメント").unwrap();
    run_flow(&mut doc, cmds);
    let seeded = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();

    let opened2 = ibis_formats::open(seeded).unwrap();
    let mut doc2 = Document::new(opened2.presentation);
    let p0_para = body_paragraphs(flow(doc2.presentation()))[0];
    let (p0_id, p0_len) = (p0_para.id, p0_para.len());
    run_flow(
        &mut doc2,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, p0_len),
            text: "\nコメントなしの新しい段落".into(),
            format: None,
        }],
    );
    let saved = opened2.source.save(doc2.presentation(), SaveOptions::default()).unwrap();

    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks.len(), 2, "{xml_marks:?}");
    assert_eq!(xml_marks[0].0.len(), 1, "original paragraph keeps its comment: {:?}", xml_marks[0]);
    assert_eq!(xml_marks[0].1, xml_marks[0].0);
    assert_eq!(xml_marks[0].2, xml_marks[0].0);
    assert_eq!(xml_marks[1], (vec![], vec![], vec![]), "copied paragraph without comment must have zero comment markers");
}

/// T4 (R4): Splitting inside a commented span keeps `commentRangeStart` in the first paragraph and `commentRangeEnd` + `commentReference` in the copied second paragraph.
#[test]
fn issue419_t04_split_inside_comment_range_spans_paragraphs() {
    let base = seed_docx_with_text("前側対象と後側対象");
    let opened = ibis_formats::open(base).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0 = body_paragraphs(flow(doc.presentation()))[0].id;
    let cmds = add_comment(flow(doc.presentation()), FlowPos::new(p0, 0), FlowPos::new(p0, 9), &author("Alice"), "段落跨ぎコメント").unwrap();
    run_flow(&mut doc, cmds);
    let seeded = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();

    // Split inside the commented range (offset 0 is CommentStart, 1..=4 is "前側対象", split after "前側対象").
    let opened2 = ibis_formats::open(seeded).unwrap();
    let mut doc2 = Document::new(opened2.presentation);
    let p0_para = body_paragraphs(flow(doc2.presentation()))[0];
    let split_at = p0_para.text().find('と').map(|b| p0_para.text()[..b].chars().count()).expect("split char");
    let p0_id = p0_para.id;
    run_flow(
        &mut doc2,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, split_at),
            text: "\n".into(),
            format: None,
        }],
    );
    let saved = opened2.source.save(doc2.presentation(), SaveOptions::default()).unwrap();

    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks.len(), 2, "{xml_marks:?}");
    let cid = xml_marks[0].0[0];
    assert_eq!(xml_marks[0], (vec![cid], vec![], vec![]), "first paragraph should have only commentRangeStart");
    assert_eq!(xml_marks[1], (vec![], vec![cid], vec![cid]), "copied second paragraph should have commentRangeEnd and commentReference");

    let reread = ibis_formats::open(saved).unwrap();
    let paras = body_paragraphs(flow(&reread.presentation));
    assert_eq!(para_comment_marks(paras[0]), (vec![cid], vec![], vec![]));
    assert_eq!(para_comment_marks(paras[1]), (vec![], vec![cid], vec![cid]));
}

/// T5 (R5): Multiple adjacent and nested comments inside a copied paragraph are all written and reloaded with distinct matching IDs.
#[test]
fn issue419_t05_multiple_and_nested_comments_in_copied_paragraph() {
    let base = seed_docx_with_text("先頭段落");
    let opened = ibis_formats::open(base).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0_para = body_paragraphs(flow(doc.presentation()))[0];
    let (p0_id, p0_len) = (p0_para.id, p0_para.len());
    run_flow(
        &mut doc,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, p0_len),
            text: "\nAAA BBB CCC DDD EEE".into(),
            format: None,
        }],
    );
    let p1_id = body_paragraphs(flow(doc.presentation()))[1].id;
    // Adjacent comments: "AAA" and "BBB"
    let c1 = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, 0), FlowPos::new(p1_id, 3), &author("A"), "c1").unwrap();
    run_flow(&mut doc, c1);
    let p1_text = body_paragraphs(flow(doc.presentation()))[1].text();
    let b_start = p1_text.find("BBB").map(|b| p1_text[..b].chars().count()).unwrap();
    let c2 = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, b_start), FlowPos::new(p1_id, b_start + 3), &author("B"), "c2").unwrap();
    run_flow(&mut doc, c2);
    // Nested comments: outer "CCC DDD EEE" and inner "DDD"
    let p1_text = body_paragraphs(flow(doc.presentation()))[1].text();
    let c_start = p1_text.find("CCC").map(|b| p1_text[..b].chars().count()).unwrap();
    let e_end = p1_text.find("EEE").map(|b| p1_text[..b].chars().count() + 3).unwrap();
    let c3 = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, c_start), FlowPos::new(p1_id, e_end), &author("C"), "outer").unwrap();
    run_flow(&mut doc, c3);
    let p1_text = body_paragraphs(flow(doc.presentation()))[1].text();
    let d_start = p1_text.find("DDD").map(|b| p1_text[..b].chars().count()).unwrap();
    let c4 = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, d_start), FlowPos::new(p1_id, d_start + 3), &author("D"), "inner").unwrap();
    run_flow(&mut doc, c4);

    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();
    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks.len(), 2, "{xml_marks:?}");
    let mut s = xml_marks[1].0.clone();
    let mut e = xml_marks[1].1.clone();
    let mut r = xml_marks[1].2.clone();
    s.sort();
    e.sort();
    r.sort();
    assert_eq!(s.len(), 4, "all 4 commentRangeStart markers must be present: {:?}", xml_marks[1]);
    assert_eq!(s, e, "commentRangeEnd IDs must match starts");
    assert_eq!(s, r, "commentReference IDs must match starts");

    let reread = ibis_formats::open(saved).unwrap();
    let reread_flow = flow(&reread.presentation);
    assert_eq!(reread_flow.comments.len(), 4);
    let p1_marks = para_comment_marks(body_paragraphs(reread_flow)[1]);
    assert_eq!(p1_marks.0.len(), 4);
    assert_eq!(p1_marks.1.len(), 4);
    assert_eq!(p1_marks.2.len(), 4);
}

/// T6 (R1, R3): Threaded & resolved comments on a copied paragraph preserve body markers, `comments.xml`, and `commentsExtended.xml`.
#[test]
fn issue419_t06_threaded_comment_on_copied_paragraph() {
    let base = seed_docx_with_text("既存段落");
    let opened = ibis_formats::open(base).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0_para = body_paragraphs(flow(doc.presentation()))[0];
    let (p0_id, p0_len) = (p0_para.id, p0_para.len());
    run_flow(
        &mut doc,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, p0_len),
            text: "\n新しいコピー段落の対象語".into(),
            format: None,
        }],
    );
    let p1_id = body_paragraphs(flow(doc.presentation()))[1].id;
    let c1 = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, 0), FlowPos::new(p1_id, 6), &author("Alice"), "親コメント").unwrap();
    run_flow(&mut doc, c1);
    let parent_id = flow(doc.presentation()).comments[0].id;
    let c2 = reply_comment(flow(doc.presentation()), parent_id, &author("Bob"), "返信コメント").unwrap();
    run_flow(&mut doc, c2);
    let reply_id = flow(doc.presentation()).comments.iter().find(|c| c.parent == Some(parent_id)).unwrap().id;
    let c3 = resolve_comment(flow(doc.presentation()), parent_id, true);
    run_flow(&mut doc, vec![c3]);

    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();
    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks[1].0, vec![parent_id, reply_id], "copied paragraph must keep parent and reply commentRangeStart: {:?}", xml_marks[1]);
    assert_eq!(xml_marks[1].1, vec![parent_id, reply_id], "copied paragraph must keep parent and reply commentRangeEnd: {:?}", xml_marks[1]);
    assert_eq!(xml_marks[1].2, vec![parent_id, reply_id], "copied paragraph must keep parent and reply commentReference: {:?}", xml_marks[1]);
    assert!(
        ibis_formats::test_files::part_text(&saved, "word/commentsExtended.xml").is_some(),
        "commentsExtended.xml must be written for threaded/resolved comments"
    );

    let reread = ibis_formats::open(saved).unwrap();
    let rf = flow(&reread.presentation);
    assert_eq!(rf.comments.len(), 2);
    assert!(rf.comments.iter().all(|c| c.done), "resolved flag must survive roundtrip: {:?}", rf.comments);
    assert!(rf.comments.iter().any(|c| c.parent == Some(parent_id)), "reply parent link must survive roundtrip: {:?}", rf.comments);
    assert_eq!(para_comment_marks(body_paragraphs(rf)[1]).2, vec![parent_id, reply_id]);
}

/// T7 (R6): `clean_copy` still removes template `bookmarkStart`/`bookmarkEnd`, `permStart`/`permEnd`, `sectPr`, `rsid*`, and unreferenced template comments while keeping the copy's own comment and untouched paragraphs.
#[test]
fn issue419_t07_clean_copy_still_removes_non_comment_template_marks() {
    // Build a DOCX where paragraph 0 carries bookmark, perm, sectPr, rsidR, and comment 10; paragraph 1 carries comment 20.
    let base = ibis_formats::blank_file(Kind::Document).unwrap();
    let mut pkg = ibis_formats::ibis_ooxml::Package::open(base).unwrap();
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<w:body>
  <w:p w:rsidR="00AA11BB" w:rsidP="00CC22DD">
    <w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:pPr>
    <w:bookmarkStart w:id="1" w:name="TmplMark"/>
    <w:permStart w:id="2" w:edGrp="everyone"/>
    <w:commentRangeStart w:id="10"/>
    <w:r><w:t>テンプレ段落</w:t></w:r>
    <w:commentRangeEnd w:id="10"/>
    <w:r><w:commentReference w:id="10"/></w:r>
    <w:permEnd w:id="2"/>
    <w:bookmarkEnd w:id="1"/>
  </w:p>
  <w:p>
    <w:commentRangeStart w:id="20"/>
    <w:r><w:t>未編集段落</w:t></w:r>
    <w:commentRangeEnd w:id="20"/>
    <w:r><w:commentReference w:id="20"/></w:r>
  </w:p>
  <w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>
</w:body>
</w:document>"#;
    let comments_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="10" w:author="OrigA"><w:p><w:r><w:t>元コメント10</w:t></w:r></w:p></w:comment>
  <w:comment w:id="20" w:author="OrigB"><w:p><w:r><w:t>未編集コメント20</w:t></w:r></w:p></w:comment>
</w:comments>"#;
    let rels_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>
</Relationships>"#;
    pkg.set_bytes("word/document.xml", doc_xml.as_bytes());
    pkg.set_bytes("word/comments.xml", comments_xml.as_bytes());
    pkg.set_bytes("word/_rels/document.xml.rels", rels_xml.as_bytes());
    pkg.set_override("word/comments.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml").unwrap();
    let input = pkg.save(ibis_formats::ibis_ooxml::SaveOptions::default()).unwrap();

    let opened = ibis_formats::open(input).unwrap();
    let mut doc = Document::new(opened.presentation);
    let p0_para = body_paragraphs(flow(doc.presentation()))[0];
    let (p0_id, p0_len) = (p0_para.id, p0_para.len());
    run_flow(
        &mut doc,
        vec![FlowCommand::InsertText {
            at: FlowPos::new(p0_id, p0_len),
            text: "\nコピー先の本文".into(),
            format: None,
        }],
    );
    let p1_id = body_paragraphs(flow(doc.presentation()))[1].id;
    let add = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, 0), FlowPos::new(p1_id, 4), &author("NewC"), "新規コメント").unwrap();
    run_flow(&mut doc, add);
    let new_cid = flow(doc.presentation()).comments.iter().find(|c| c.author == "NewC").unwrap().id;

    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();
    let xml = ibis_formats::test_files::part_text(&saved, "word/document.xml").unwrap();
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let body = parsed.descendants().find(|n| n.is_element() && n.tag_name().name() == "body").unwrap();
    let ps: Vec<_> = body.children().filter(|n| n.is_element() && n.tag_name().name() == "p").collect();
    assert_eq!(ps.len(), 3, "expected 3 paragraphs");

    // Paragraph 1 is the copy: keeps ONLY its new comment, strips bookmark/perm/sectPr/rsid/comment 10.
    let copy_p = ps[1];
    assert!(copy_p.attributes().all(|a| !a.name().starts_with("rsid")), "rsid attrs must be stripped from copied paragraph");
    for forbidden in ["bookmarkStart", "bookmarkEnd", "permStart", "permEnd", "sectPr", "subDoc"] {
        assert!(
            !copy_p.descendants().any(|n| n.is_element() && n.tag_name().name() == forbidden),
            "copied paragraph must not inherit {forbidden}"
        );
    }
    let xml_marks = xml_paragraph_comment_marks(&saved);
    assert_eq!(xml_marks[0], (vec![10], vec![10], vec![10]), "original paragraph 0 keeps comment 10");
    assert_eq!(xml_marks[1], (vec![new_cid], vec![new_cid], vec![new_cid]), "copied paragraph 1 keeps only new comment {new_cid}");
    assert_eq!(xml_marks[2], (vec![20], vec![20], vec![20]), "untouched paragraph 2 keeps comment 20");
}

/// T8 (R1, R2): Edge cases — (a) empty-range point comment, (b) minimal 1-paragraph 1-comment doc duplicated, (c) start-offset-0 and end-of-paragraph comments.
#[test]
fn issue419_t08_edge_empty_range_single_para_and_boundary_offsets() {
    // (a) Empty-range (point) comment on a copied paragraph (CommentStart, CommentEnd, CommentRef adjacent with 0 text)
    {
        let md = "先頭段落。\n\n{>>Edge: 空範囲<<}\n";
        let opened = ibis_formats::markdown::open_markdown(md.as_bytes().to_vec()).unwrap();
        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
        let marks = xml_paragraph_comment_marks(&saved);
        assert_eq!(marks.len(), 2, "(a) {marks:?}");
        assert_eq!(marks[1].0.len(), 1, "(a) empty range start missing: {:?}", marks[1]);
        assert_eq!(marks[1].1, marks[1].0, "(a) empty range end missing: {:?}", marks[1]);
        assert_eq!(marks[1].2, marks[1].0, "(a) empty range ref missing: {:?}", marks[1]);
        let reread = ibis_formats::open(saved).unwrap();
        assert_eq!(para_comment_marks(body_paragraphs(flow(&reread.presentation))[1]), marks[1]);
    }

    // (b) Minimal 1-paragraph 1-comment doc: insert a paragraph before it so the commented paragraph becomes a copy
    {
        let base = seed_docx_with_text("最小文書");
        let opened = ibis_formats::open(base).unwrap();
        let mut doc = Document::new(opened.presentation);
        let p0_id = body_paragraphs(flow(doc.presentation()))[0].id;
        let cmds = add_comment(flow(doc.presentation()), FlowPos::new(p0_id, 0), FlowPos::new(p0_id, 4), &author("Min"), "最小").unwrap();
        run_flow(&mut doc, cmds);
        let seeded = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();

        let opened2 = ibis_formats::open(seeded).unwrap();
        let mut doc2 = Document::new(opened2.presentation);
        let p0_id = body_paragraphs(flow(doc2.presentation()))[0].id;
        // Split at offset 0 (before CommentStart): paragraph 0 becomes empty, paragraph 1 (copied via write_copy) holds the entire original comment.
        run_flow(&mut doc2, vec![FlowCommand::InsertText { at: FlowPos::new(p0_id, 0), text: "\n".into(), format: None }]);
        let saved = opened2.source.save(doc2.presentation(), SaveOptions::default()).unwrap();
        let marks = xml_paragraph_comment_marks(&saved);
        assert_eq!(marks.len(), 2, "(b) {marks:?}");
        assert_eq!(marks[0], (vec![], vec![], vec![]), "(b) empty first para must have no markers");
        assert_eq!(marks[1].0.len(), 1, "(b) copied minimal para must keep its comment: {:?}", marks[1]);
        assert_eq!(marks[1].1, marks[1].0);
        assert_eq!(marks[1].2, marks[1].0);
        let reread = ibis_formats::open(saved).unwrap();
        assert_eq!(para_comment_marks(body_paragraphs(flow(&reread.presentation))[1]), marks[1]);
    }

    // (c) Boundary offsets (offset 0 and end of paragraph) on a copied paragraph
    {
        let base = seed_docx_with_text("先頭段落");
        let opened = ibis_formats::open(base).unwrap();
        let mut doc = Document::new(opened.presentation);
        let p0 = body_paragraphs(flow(doc.presentation()))[0];
        let (p0_id, p0_len) = (p0.id, p0.len());
        run_flow(&mut doc, vec![FlowCommand::InsertText { at: FlowPos::new(p0_id, p0_len), text: "\n先頭と末尾".into(), format: None }]);
        let p1_id = body_paragraphs(flow(doc.presentation()))[1].id;
        let c_head = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, 0), FlowPos::new(p1_id, 2), &author("H"), "先頭").unwrap();
        run_flow(&mut doc, c_head);
        let p1_len = body_paragraphs(flow(doc.presentation()))[1].len();
        let c_tail = add_comment(flow(doc.presentation()), FlowPos::new(p1_id, p1_len - 2), FlowPos::new(p1_id, p1_len), &author("T"), "末尾").unwrap();
        run_flow(&mut doc, c_tail);
        let saved = opened.source.save(doc.presentation(), SaveOptions::default()).unwrap();
        let marks = xml_paragraph_comment_marks(&saved);
        assert_eq!(marks[1].0.len(), 2, "(c) both boundary comments must be present: {:?}", marks[1]);
        assert_eq!(marks[1].1.len(), 2);
        assert_eq!(marks[1].2.len(), 2);
        let reread = ibis_formats::open(saved).unwrap();
        assert_eq!(para_comment_marks(body_paragraphs(flow(&reread.presentation))[1]).2.len(), 2);
    }
}
