// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0433 and K0434 on the screen (designs: tasks/doc/test-design/K0433.md, K0434.md): letters typed over a selection beside a content control, a bound control typed in, and what the status line
//! says when a control for text only was saved as a rich text one.

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowCommand, FlowParagraph, FlowPos, FlowRunKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0433_v01_typed_over_a_selection_beside_a_control", v01_beside),
        ("docx::k0433_v02_the_status_line_says_what_was_made_rich", v02_said),
        ("docx::k0434_v01_a_bound_control_typed_in", v03_bound),
        ("docx::k0434_v02_a_pasted_control_is_not_bound", v04_pasted),
    ]
}

fn first(s: &mut Scenario) -> FlowParagraph {
    let doc = s.document();
    let Some(Block::Paragraph(p)) = doc.body.first() else { panic!("a paragraph") };
    p.clone()
}

/// The paragraph's letters, a control's in brackets.
fn line(p: &FlowParagraph) -> String {
    p.runs
        .iter()
        .map(|r| match &r.kind {
            FlowRunKind::Text(t) => t.clone(),
            FlowRunKind::PlainText { text, .. } | FlowRunKind::RichText { text, .. } => format!("[{text}]"),
            _ => "<>".into(),
        })
        .collect()
}

/// Measured in Windows Word 16.0.20625: the letters typed go where the selection was, outside the control beside it.
fn v01_beside() {
    for (from, to, wanted) in [(8, 10, "Aa [Title]Qz"), (1, 3, "AQ[Title] zz")] {
        let mut s = Scenario::open("test/fixtures/k0434/run-title.docx");
        s.size(1200., 900.);
        let p = first(&mut s);
        assert_eq!(line(&p), "Aa [Title] zz");
        s.click_text(FlowPos::new(p.id, from));
        s.update(|e, _, cx| e.set_caret(FlowPos::new(p.id, to), true, cx));
        s.type_text("Q");
        assert_eq!(line(&first(&mut s)), wanted);
        s.key("cmd-z");
        assert_eq!(line(&first(&mut s)), "Aa [Title] zz", "undone at once");
        // The letter before the control pasted there: with its format, and with the format it finds.
        for paste in ["cmd-v", "edit.paste-match"] {
            let select = |s: &mut Scenario, a: usize, b: usize| {
                s.click_text(FlowPos::new(p.id, a));
                s.update(|e, _, cx| e.set_caret(FlowPos::new(p.id, b), true, cx));
            };
            select(&mut s, 0, 1);
            s.key("cmd-c");
            select(&mut s, from, to);
            if paste.starts_with("cmd") { s.key(paste) } else { s.menu(paste) }
            assert_eq!(line(&first(&mut s)), wanted.replace('Q', "A"), "{paste}");
            s.key("cmd-z");
            assert_eq!(line(&first(&mut s)), "Aa [Title] zz", "{paste}, undone at once");
        }
    }
}

fn v02_said() {
    let mut s = Scenario::open("test/fixtures/k0433/block-plain.docx");
    s.size(1200., 900.);
    let p = first(&mut s);
    let say = |s: &mut Scenario| {
        s.save_as("k0433-said.docx");
        s.update(|e, _, cx| e.report_save(Ok(()), cx));
        s.status_texts().join("\n")
    };
    let words = |name: &str| crate::shell::i18n::format("docx.controls-made-rich", &[("controls", &name)]);
    s.click_text(FlowPos::new(p.id, 5));
    s.type_text("Q");
    assert!(!say(&mut s).contains(&words("here")), "letters only: nothing to say");
    // Another paragraph in the control (Enter).
    s.key("enter");
    let said = say(&mut s);
    assert!(said.contains(&words("here")), "{said}");
    s.screenshot("k0433-said");
}

/// The title set by the properties dialog's command.
fn set(s: &mut Scenario, title: &str) {
    s.update(|e, _, cx| {
        let mut properties = e.flow().unwrap().properties.clone();
        properties.title = Some(title.into());
        assert!(e.run_flow(vec![FlowCommand::SetDocumentProperties(properties)], cx));
    });
}

fn v03_bound() {
    let mut s = Scenario::open("test/fixtures/k0434/two.docx");
    s.size(1200., 900.);
    let p = first(&mut s);
    s.click_text(FlowPos::new(p.id, 0));
    s.type_text("N");
    let both = |s: &mut Scenario| {
        let doc = s.document();
        let lines: Vec<String> = doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(line(p)) } else { None }).take(2).collect();
        (lines, doc.properties.title.clone().unwrap_or_default())
    };
    assert_eq!(both(&mut s), (vec!["NTitle".to_string(), "Again [NTitle]".to_string()], "NTitle".to_string()));
    s.screenshot("k0434-typed");
    s.key("cmd-z");
    assert_eq!(both(&mut s), (vec!["Title".to_string(), "Again [Title]".to_string()], "Title".to_string()));
    set(&mut s, "Set");
    assert_eq!(both(&mut s).0, ["Set", "Again [Set]"]);
}

/// A paragraph with a bound control pasted where the title is another (as in another document): the control says what was copied, and is no longer bound.
fn v04_pasted() {
    let mut s = Scenario::open("test/fixtures/k0434/run-title.docx");
    s.size(1200., 900.);
    let p = first(&mut s);
    s.click_text(FlowPos::new(p.id, 0));
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p.id, p.len()), true, cx));
    s.key("cmd-c");
    set(&mut s, "More");
    s.click_text(FlowPos::new(p.id, 0));
    s.key("cmd-v");
    let lines = |s: &mut Scenario| s.document().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(line(p)) } else { None }).take(2).collect::<Vec<_>>();
    assert_eq!(lines(&mut s), ["Aa [Title] zz", "Aa [More] zz"]);
    set(&mut s, "Last");
    assert_eq!(lines(&mut s), ["Aa [Title] zz", "Aa [Last] zz"]);
}
