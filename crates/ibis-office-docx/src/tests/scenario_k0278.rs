// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0278 (test design `tasks/doc/test-design/K0278.md`): a reference to a number stays a number, in the window and in the file saved, through F9, a caption put in, a copy and the opening of a
//! file that asks for its fields to be brought up to date. `terms.docx` is a made-up agreement whose first article refers to article 3, paragraph 2, item 2 (Word: 3, 2, 2).
use ibis_doc_model::flow_command::{self, FlowCommand, FlowPos};
use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRunKind};

use crate::ext::*;
use crate::scenarios::DocSteps;
use crate::shell::scenario::{Scenario, fixture, repo_root, scenario_dir};

const FOLDER: &str = "test/fixtures/office-truth/k0278";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0278_t06_numbers_after_an_edit_and_f9", t06_numbers_after_an_edit_and_f9),
        ("docx::k0278_t07_a_caption_leaves_the_references_numbers", t07_a_caption_leaves_the_references_numbers),
        ("docx::k0278_t10_files_that_ask_for_an_update_keep_the_numbers", t10_files_that_ask_for_an_update_keep_the_numbers),
        ("docx::k0278_t11_a_save_leaves_the_fields_as_they_are", t11_a_save_leaves_the_fields_as_they_are),
        ("docx::k0278_t12_a_copied_reference_is_still_one", t12_a_copied_reference_is_still_one),
    ]
}

fn terms() -> String {
    format!("{FOLDER}/terms.docx")
}

fn references_of(p: &FlowParagraph) -> Vec<String> {
    p.runs
        .iter()
        .filter_map(|r| match &r.kind {
            FlowRunKind::Field { instruction, shown } if instruction.trim_start().starts_with("REF ") => Some(shown.clone()),
            _ => None,
        })
        .collect()
}

fn references(doc: &FlowDocument) -> Vec<String> {
    flow_command::all_paragraphs(doc).into_iter().flat_map(references_of).collect()
}

fn named(doc: &FlowDocument, bookmark: &str) -> FlowParagraph {
    flow_command::all_paragraphs(doc).into_iter().find(|p| p.bookmarks.iter().any(|b| b == bookmark)).expect("the bookmark").clone()
}

/// The results of the fields in the file, and the file read again.
fn saved(s: &mut Scenario, name: &str) -> (Vec<String>, String) {
    let path = s.save_as(name);
    let data = std::fs::read(path).unwrap();
    let xml = ibis_formats::test_files::part_text(&data, "word/document.xml").unwrap();
    (references(ibis_formats::read(&data).unwrap().flow.as_ref().unwrap()), xml)
}

/// T06: the words of the paragraph named change, then F9 and a save: still its number. An article more before it, and F9: the number is one more.
fn t06_numbers_after_an_edit_and_f9() {
    let mut s = Scenario::open(&terms());
    assert_eq!(references(&s.document()), ["3", "2", "2"]);
    let article = named(&s.document(), "_RefA3");
    s.click_text(FlowPos::new(article.id, 2));
    s.type_text("Q");
    s.update(|e, _, cx| e.update_fields(false, cx));
    assert_eq!(references(&s.document()), ["3", "2", "2"], "F9 after an edit");
    assert_eq!(saved(&mut s, "k0278-t06.docx").0, ["3", "2", "2"], "saved");

    let doc = s.document();
    let (container, index) = flow_command::locate(&doc, article.id).unwrap();
    let more = FlowParagraph { id: doc.new_id(), bookmarks: Vec::new(), ..article };
    s.update(|e, _, cx| e.run_flow(vec![FlowCommand::ReplaceBlockRange { container, index, remove: 0, blocks: vec![Block::Paragraph(more)] }], cx));
    s.update(|e, _, cx| e.update_fields(false, cx));
    assert_eq!(references(&s.document()), ["4", "2", "2"], "an article more before it");
    assert_eq!(saved(&mut s, "k0278-t06-more.docx").0, ["4", "2", "2"]);
}

/// T07: a caption put in brings every field up to date.
fn t07_a_caption_leaves_the_references_numbers() {
    let mut s = Scenario::open(&terms());
    let article = named(&s.document(), "_RefA3");
    s.click_text(FlowPos::new(article.id, 0));
    s.menu("docx.caption.insert");
    s.update(|e, w, cx| {
        let panel = e.doc_state_mut().and_then(|st| st.helper.caption.as_mut()).expect("the caption panel");
        panel.text.update(cx, |i, cx| i.set_value("caption", w, cx));
        e.apply_caption_panel(w, cx);
    });
    assert!(flow_command::all_paragraphs(&s.document()).iter().any(|p| p.text().contains("caption")), "the caption is in");
    assert_eq!(references(&s.document()), ["3", "2", "2"]);
    assert_eq!(saved(&mut s, "k0278-t07.docx").0, ["3", "2", "2"]);
}

/// T10: a file with a table of contents marked `w:dirty`, or with `w:updateFields`, has its fields made as it opens and saved as they are then (before the fix: the sentences named, with no edit).
fn t10_files_that_ask_for_an_update_keep_the_numbers() {
    let base = std::fs::read(fixture(&terms())).unwrap();
    for (name, dirty, update_fields) in [("dirty", true, false), ("update-fields", false, true)] {
        let file = scenario_dir("k0278").join(format!("{name}.docx"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, ibis_formats::test_files::docx_with_unupdated_toc(&base, "", dirty, update_fields)).unwrap();
        let mut s = Scenario::open(file.to_str().unwrap());
        assert_eq!(references(&s.document()), ["3", "2", "2"], "{name}: open");
        assert_eq!(saved(&mut s, &format!("k0278-t10-{name}.docx")).0, ["3", "2", "2"], "{name}: saved with no edit");
    }
}

/// T11: saved with nothing changed the file is the same, byte for byte; with a letter more the results of the fields in it are those it had (`OLD`), whatever the window shows.
fn t11_a_save_leaves_the_fields_as_they_are() {
    let file = format!("{FOLDER}/stored.docx");
    let before = std::fs::read(repo_root().join(&file)).unwrap();
    let mut s = Scenario::open(&file);
    let path = s.save_as("k0278-t11.docx");
    assert!(std::fs::read(path).unwrap() == before, "the same file");
    let results = |xml: &str| xml.matches(">OLD<").count();
    let had = results(&ibis_formats::test_files::part_text(&before, "word/document.xml").unwrap());
    assert!(had > 20, "{had} fields");
    let last = flow_command::all_paragraphs(&s.document()).iter().rev().find(|p| !p.text().is_empty()).map(|p| p.id).unwrap();
    s.click_text(FlowPos::new(last, 1));
    s.type_text("Q");
    assert_eq!(results(&saved(&mut s, "k0278-t11-edit.docx").1), had);
}

/// T12: a paragraph with references copied whole, and a part of it copied into a line of text: the copies have the fields and the numbers; the text of the copy has the numbers.
fn t12_a_copied_reference_is_still_one() {
    let mut s = Scenario::open(&terms());
    let p = flow_command::all_paragraphs(&s.document()).into_iter().find(|p| !references_of(p).is_empty()).unwrap().clone();
    let article = named(&s.document(), "_RefA3");
    for (from, at, what) in [(0, 0, "the whole paragraph"), (1, 2, "a part of it")] {
        let before = references(&s.document()).len();
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(p.id, from), false, cx);
            e.set_caret(FlowPos::new(p.id, p.len()), true, cx);
        });
        s.key("cmd-c");
        let text = s.with(|_, cx| cx.read_from_clipboard().and_then(|c| c.text())).unwrap();
        assert!(text.contains("第3条第2項の（2）"), "{what}: {text}");
        s.update(|e, _, cx| e.set_caret(FlowPos::new(article.id, at), false, cx));
        s.key("cmd-v");
        let now = references(&s.document());
        assert_eq!(now.len(), before + 3, "{what}: the fields are in the copy");
        assert!(now.chunks(3).all(|c| c == ["3", "2", "2"] || c == ["4", "2", "2"]), "{what}: {now:?}");
    }
    let (read, _) = saved(&mut s, "k0278-t12.docx");
    assert_eq!(read.len(), 9, "saved");
}
