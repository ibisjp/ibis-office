// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0333 V01 (design: tasks/doc/test-design/K0333.md) and K0341 V01 (tasks/doc/test-design/K0341.md) on the screen: a paragraph with a line break, a field, a content control or a symbol,
//! in a tracked insertion or not, made bold, typed in, pasted in, parted, linked, its letters deleted and replaced, is saved and read back as it is seen.

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowParagraph, FlowPos, FlowRunKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0333_v01_edits_inside_a_tracked_insertion_are_saved", v01_inside_an_insertion),
        ("docx::k0341_v01_what_stands_between_letters_stays_there", v01_between_letters),
        ("docx::k0369_v01_replace_all_goes_into_the_text_boxes", k0369_replace_all),
    ]
}

/// The place in tracked-<kind>.docx of the paragraph of the case `kind/name` (cases.tsv has them in the order of the paragraphs).
fn case(kind: &str, name: &str) -> usize {
    let cases = std::fs::read_to_string(crate::shell::scenario::repo_root().join("test/fixtures/k0333/cases.tsv")).unwrap();
    let wanted = format!("{kind}/{name}");
    let of_kind = format!("{kind}/");
    cases.lines().filter_map(|l| l.split('\t').next()).filter(|c| c.starts_with(&of_kind)).position(|c| c == wanted).expect("the case")
}

fn nth(s: &mut Scenario, index: usize) -> FlowParagraph {
    let doc = s.document();
    let Some(Block::Paragraph(p)) = doc.body.iter().filter(|b| matches!(b, Block::Paragraph(_))).nth(index) else { panic!("paragraph {index}") };
    p.clone()
}

/// The paragraph in a line: the letters (`+` before those of a tracked insertion), `[…]` the text of a content control, `<>` another thing.
fn line(p: &FlowParagraph) -> String {
    let mut out = String::new();
    let mut inserted = false;
    for r in &p.runs {
        let now = r.revision.as_ref().is_some_and(|v| v.insertion().is_some());
        if now != inserted {
            out.push('+');
            inserted = now;
        }
        match (&r.kind, &r.control) {
            (FlowRunKind::Text(t), Some(_)) => out.push_str(&format!("[{t}]")),
            (FlowRunKind::Text(t), None) => out.push_str(t),
            _ => out.push_str("<>"),
        }
    }
    out
}

fn select(s: &mut Scenario, id: u32, from: usize, to: usize) {
    s.click_text(FlowPos::new(id, from));
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, to), true, cx));
    assert_eq!(s.selection(), Some((FlowPos::new(id, from), FlowPos::new(id, to))));
}

fn v01_inside_an_insertion() {
    for name in ["br", "field-result"] {
        let index = case("ins", name);
        let mut s = Scenario::open("test/fixtures/k0333/tracked-ins.docx");
        s.size(1200., 900.);
        let p = nth(&mut s, index);
        select(&mut s, p.id, 0, p.len());
        s.key("cmd-b");
        let bold = nth(&mut s, index);
        assert!(bold.runs.iter().all(|r| r.style.bold), "{name}: bold");
        assert_eq!(line(&bold), line(&p), "{name}: nothing moved");
        s.save_as("k0333-bold.docx");
        let saved = s.reopen();
        assert_eq!(saved_line(&saved, index), (line(&bold), true), "{name}: saved bold");

        // Inside the insertion (`ab` before it, `cd` its first letters): a letter, a paste, a paragraph parted.
        s.click_text(FlowPos::new(p.id, 3));
        s.type_text("Q");
        s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("貼る".into()))); // i18n-ok: what is pasted.
        s.key("cmd-v");
        s.key("enter");
        let (first, second) = (nth(&mut s, index), nth(&mut s, index + 1));
        let text = |p: &FlowParagraph| line(p).replace('+', "");
        assert_eq!(text(&first) + &text(&second), text(&p).replacen("cd", "cQ貼るd", 1), "{name}: typed, pasted and parted"); // i18n-ok: what is pasted.
        s.save_as("k0333-typed.docx");
        let saved = s.reopen();
        assert_eq!((saved_line(&saved, index).0, saved_line(&saved, index + 1).0), (line(&first), line(&second)), "{name}: saved as seen");
    }
}

fn saved_line(saved: &ibis_doc_model::Presentation, index: usize) -> (String, bool) {
    let doc = saved.flow.as_deref().unwrap();
    let Some(Block::Paragraph(p)) = doc.body.iter().filter(|b| matches!(b, Block::Paragraph(_))).nth(index) else { panic!("paragraph {index}") };
    (line(p), p.runs.iter().all(|r| r.style.bold))
}

fn v01_between_letters() {
    let names = ["field", "content-control", "symbol", "tab", "equation", "ruby"];
    // Linked with the dialog, the whole paragraph.
    for name in names {
        let index = case("none", name);
        let mut s = Scenario::open("test/fixtures/k0333/tracked-none.docx");
        s.size(1200., 900.);
        let p = nth(&mut s, index);
        select(&mut s, p.id, 0, p.len());
        s.key("cmd-k");
        s.type_text("https://example.com/k0341");
        s.key("enter");
        s.update(|e, w, cx| e.focus_handle.focus(w, cx));
        let linked = nth(&mut s, index);
        assert!(linked.runs.iter().any(|r| r.link.is_some()), "{name}: linked");
        assert_eq!(line(&linked), line(&p), "{name}: a link moves nothing");
        s.save_as("k0341-linked.docx");
        let saved = s.reopen();
        assert_eq!(saved_line(&saved, index).0, line(&p), "{name}: linked and saved");

        // The letters after the thing deleted with the key.
        let at = p.len() - "efgh".len();
        // (Not by a click: the letters are a link now, and a click on it follows it.)
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(p.id, at), false, cx);
            e.set_caret(FlowPos::new(p.id, at + 2), true, cx);
        });
        assert_eq!(s.selection(), Some((FlowPos::new(p.id, at), FlowPos::new(p.id, at + 2))));
        s.key("delete");
        let deleted = nth(&mut s, index);
        assert_eq!(line(&deleted), line(&p).replacen("efgh", "gh", 1), "{name}: deleted beside it");
        s.save_as("k0341-deleted.docx");
        let saved = s.reopen();
        assert_eq!(saved_line(&saved, index).0, line(&deleted), "{name}: deleted and saved");
    }
    // Replaced everywhere at once.
    let mut s = Scenario::open("test/fixtures/k0333/tracked-none.docx");
    s.size(1200., 900.);
    let before: Vec<(usize, String)> = names.into_iter().map(|n| (case("none", n), n)).map(|(i, _)| (i, line(&nth(&mut s, i)))).collect();
    s.menu("edit.find-replace");
    for (find, new) in [("cd", "新"), ("ef", "字")] {
        assert!(s.update(|e, _, cx| e.replace_all(find, new, cx)) >= names.len(), "{find}: replaced in every paragraph");
    }
    s.save_as("k0341-replaced.docx");
    let saved = s.reopen();
    for (i, was) in before {
        let want = was.replacen("cd", "新", 1).replacen("ef", "字", 1);
        assert_eq!(line(&nth(&mut s, i)), want, "replaced");
        assert_eq!(saved_line(&saved, i).0, want, "replaced and saved");
    }
}

/// Every text of the document in one string: the parts' paragraphs, and after each the text of the boxes in it.
fn texts(doc: &ibis_doc_model::FlowDocument) -> String {
    let notes = doc.footnotes.iter().map(|n| &n.blocks);
    let mut out = String::new();
    for block in [&doc.body, &doc.header].into_iter().chain(notes).flatten() {
        let Block::Paragraph(p) = block else { continue };
        for r in &p.runs {
            match &r.kind {
                FlowRunKind::Text(t) => out.push_str(t),
                FlowRunKind::Shape(shape) => out.push_str(&format!("[{}]", shape.text_body().map(|b| b.text()).unwrap_or_default())),
                _ => {}
            }
        }
        out.push('|');
    }
    out
}

/// K0369 on the screen: "Replace All" changes the text of the boxes too, of the body, a table in one and the header, with the search's options; one step of undo; not while changes are
/// recorded (a change in a box cannot be recorded yet).
fn k0369_replace_all() {
    const FILE: &str = "test/fixtures/k0369/boxes.docx";
    let was = texts(&Scenario::open(FILE).document());
    assert_eq!(was.to_lowercase().matches("cat").count(), 8, "{was}");
    for (whole, wildcards, find, new, count, want) in [
        (false, false, "cat", "dog", 8, was.replace("cat", "dog").replace("Cat", "dog")),
        // (Not the start of "category".)
        (true, false, "cat", "^&s", 7, was.replace("category", "%").replace("cat", "cats").replace("Cat", "Cats").replace('%', "category")),
        (false, true, "cat{e}", "<\\1>", 0, String::new()),
        (false, true, "c(a)t", "\\1", 7, was.replace("cat", "a")),
    ] {
        let mut s = Scenario::open(FILE);
        s.size(1200., 900.);
        s.menu("edit.find-replace");
        s.update(|e, _, _| {
            let find = e.doc_state_mut().unwrap().find.as_mut().unwrap();
            (find.whole_word, find.wildcards, find.match_case) = (whole, wildcards, wildcards);
        });
        let before = s.document();
        assert_eq!(s.update(|e, _, cx| e.replace_all(find, new, cx)), count, "{find} to {new}");
        if count == 0 {
            assert_eq!(s.document(), before, "{find}: nothing found");
            continue;
        }
        let after = s.document();
        assert_eq!(texts(&after), want, "{find} to {new}");
        s.save_as("k0369.docx");
        let saved = s.reopen();
        assert_eq!(texts(saved.flow.as_deref().unwrap()), want, "{find} to {new}: saved");
        s.update(|e, w, cx| e.focus_handle.focus(w, cx));
        s.key("cmd-z");
        assert_eq!(s.document(), before, "one step of undo");
    }
    let mut s = Scenario::open(FILE);
    s.menu("docx.track.record");
    s.menu("edit.find-replace");
    let boxes = |doc: &ibis_doc_model::FlowDocument| texts(doc).split('[').skip(1).map(|t| t.split(']').next().unwrap_or_default().to_owned()).collect::<Vec<_>>();
    let before = boxes(&s.document());
    assert_eq!(s.update(|e, _, cx| e.replace_all("cat", "dog", cx)), 3, "the text, the header and the note");
    assert_eq!(boxes(&s.document()), before, "recorded: the boxes stay");
}
