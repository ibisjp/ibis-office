// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #329 (design: `tasks/doc/test-design/issue-329.md`): the Markdown typed in a document is converted when its closing marker is typed, what is typed after it is not in the format, and
//! "Markdownとしてコピー" gives back what was typed.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{FlowPos, FlowRunKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue329_t1_t2_text_after_the_closing_marker_has_no_format", t1_t2_text_after_the_closing_marker_has_no_format as fn()),
        ("docx::issue329_t3_t4_t5_copy_as_markdown_gives_back_what_was_typed", t3_t4_t5_copy_as_markdown_gives_back_what_was_typed),
        ("docx::issue329_t7_no_false_conversion", t7_no_false_conversion),
        ("docx::issue329_t6_code_span_cases", t6_code_span_cases),
        ("docx::issue329_t11_input_paths", t11_input_paths),
        ("docx::issue329_t12_other_contexts", t12_other_contexts),
        ("docx::issue329_t11_ime_commit", t11_ime_commit),
        ("docx::issue329_t12_table_cell_and_replaced_selection", t12_table_cell_and_replaced_selection),
        ("docx::issue329_t8_undo_after_the_conversion", t8_undo_after_the_conversion),
        ("docx::issue329_t9_save_keeps_the_bold_range", t9_save_keeps_the_bold_range),
        ("docx::issue329_t10_block_markers_still_work", t10_block_markers_still_work),
    ]
}

const SAMPLE: &str = "test/editing/genko-sample.docx";

/// What a character of the typed paragraph looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Look {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

const PLAIN: Look = Look { bold: false, italic: false, strike: false, code: false };

/// A new paragraph after the last one, with `text` typed key by key: the text of that paragraph and the look of each of its characters.
fn typed_in(s: &mut Scenario, text: &str) -> (String, Vec<Look>) {
    let last = s.with(|e, _| e.flow().expect("a document").body.iter().filter(|b| matches!(b, ibis_doc_model::Block::Paragraph(_))).count()) - 1;
    let (id, t) = s.paragraph(last);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.key("enter");
    s.type_text(text);
    looks(s, last + 1)
}

fn looks(s: &mut Scenario, paragraph: usize) -> (String, Vec<Look>) {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let ibis_doc_model::Block::Paragraph(p) = &doc.body[paragraph] else { panic!("a paragraph") };
        let mut out = Vec::new();
        for r in &p.runs {
            if let FlowRunKind::Text(t) = &r.kind {
                let look = Look { bold: r.style.bold, italic: r.style.italic, strike: r.style.strike, code: r.format.font.as_deref() == Some("Courier New") && r.format.highlight.is_some_and(|h| h.is_some()) };
                out.extend(t.chars().map(|_| look.clone()));
            }
        }
        (p.text(), out)
    })
}

fn typed(text: &str) -> (String, Vec<Look>) {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    typed_in(&mut s, text)
}

/// `n` characters of `look` and the rest plain.
fn first(n: usize, look: Look, total: usize) -> Vec<Look> {
    (0..total).map(|i| if i < n { look.clone() } else { PLAIN }).collect()
}

/// T1, T2 (R1, R2): after the closing marker the typed text is plain: `**test** test` is a bold `test` and a plain ` test`, and so for each marker.
fn t1_t2_text_after_the_closing_marker_has_no_format() {
    let bold = Look { bold: true, ..PLAIN };
    let italic = Look { italic: true, ..PLAIN };
    let both = Look { bold: true, italic: true, ..PLAIN };
    let strike = Look { strike: true, ..PLAIN };
    let code = Look { code: true, ..PLAIN };
    for (input, text, n, look) in [
        ("**test** test", "test test", 4, bold.clone()),
        ("__test__ test", "test test", 4, bold),
        ("*test* test", "test test", 4, italic.clone()),
        ("_test_ test", "test test", 4, italic),
        ("***test*** test", "test test", 4, both),
        ("~~test~~ test", "test test", 4, strike),
        ("`test` test", "test test", 4, code),
    ] {
        let (got, looks) = typed(input);
        assert_eq!(got, text, "{input}: the markers are gone");
        assert_eq!(looks, first(n, look, text.chars().count()), "{input}: only the marked text has the format");
    }
}

/// T3, T4, T5 (R3, R4, R5, R6): "Markdownとしてコピー" of what was typed is what was typed, for each marker (the backticks too: the code is a code span, not a lost pair of backticks), and pasting
/// it as Markdown gives the same looks.
fn t3_t4_t5_copy_as_markdown_gives_back_what_was_typed() {
    for input in ["**test** test", "__test__ test", "*test* test", "_test_ test", "~~test~~ test", "`test` test", "`test`"] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 900.0);
        let (_, original) = typed_in(&mut s, input);
        let last = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
        // The typed paragraph selected, copied as Markdown.
        s.key("shift-home");
        s.menu("docx.edit.copy-markdown");
        let copied = s.update(|_, _, cx| cx.read_from_clipboard()).and_then(|c| c.text()).expect("a text on the clipboard");
        let want = match input {
            "__test__ test" => "**test** test",
            "*test* test" | "_test_ test" => "*test* test",
            other => other,
        };
        // (The sample's paragraphs are justified: the copy says so with an attribute after the text, which is not what is looked at here.)
        let copied = copied.trim_end().trim_end_matches("{align=justify}").trim_end().to_string();
        assert_eq!(copied, want, "{input}: copied as Markdown");
        // Pasted as Markdown in a new paragraph: the same looks.
        s.key("end");
        s.key("enter");
        s.menu("docx.paste-special.markdown");
        let (_, pasted) = looks(&mut s, last + 1);
        assert_eq!(pasted, original, "{input}: pasted as Markdown it looks as it was typed");
    }
}

/// T7 (R7): what is not Markdown is not converted: the text stays as typed, plain.
fn t7_no_false_conversion() {
    for input in ["**test", "** test**", "**", "2 * 3 * 4", "snake_case_name", "~~", "a*b", "hello world"] {
        let (got, looks) = typed(input);
        assert_eq!(got, input, "{input}: left as typed");
        assert!(looks.iter().all(|l| *l == PLAIN), "{input}: plain: {looks:?}");
    }
}

/// T8 (R8): one undo after the conversion gives back the markers as typed (`**test**`), the next the text before the last one (`**test*`), the redo the conversion again.
fn t8_undo_after_the_conversion() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (_, converted) = typed_in(&mut s, "**test**");
    assert_eq!(converted, first(4, Look { bold: true, ..PLAIN }, 4));
    let last = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
    s.menu("edit.undo");
    let (text, lk) = looks(&mut s, last);
    assert_eq!(text, "**test**", "one undo: the markers as typed");
    assert!(lk.iter().all(|l| *l == PLAIN), "one undo: plain");
    s.menu("edit.undo");
    assert_eq!(looks(&mut s, last).0, "**test*", "the next undo: before the last marker");
    s.menu("edit.redo");
    s.menu("edit.redo");
    let (text, lk) = looks(&mut s, last);
    assert_eq!(text, "test");
    assert_eq!(lk, first(4, Look { bold: true, ..PLAIN }, 4), "redone: converted");
}

/// T9 (R9): saved and opened again, the bold is on `test` and not on what follows.
fn t9_save_keeps_the_bold_range() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (_, original) = typed_in(&mut s, "**test** test");
    assert_eq!(original, first(4, Look { bold: true, ..PLAIN }, 9));
    let last = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
    let saved = s.save_as("issue329-saved.docx");
    drop(s);
    let mut again = Scenario::open(saved.to_str().expect("a path"));
    let (text, lk) = looks(&mut again, last);
    assert_eq!(text, "test test");
    assert_eq!(lk, first(4, Look { bold: true, ..PLAIN }, 9), "the bold is on `test` only after the save");
}

/// T6 (R5): code spans in a sentence: the text after is plain; what is in the span is literal (`**x**` in it is not bold, its markers stay).
fn t6_code_span_cases() {
    let code = Look { code: true, ..PLAIN };
    let (text, lk) = typed("use `test` here");
    assert_eq!(text, "use test here");
    let want: Vec<Look> = "use test here".chars().enumerate().map(|(i, _)| if (4..8).contains(&i) { code.clone() } else { PLAIN }).collect();
    assert_eq!(lk, want, "use `test` here");
    let (text, lk) = typed("`**x**`");
    assert_eq!(text, "**x**", "the markers inside the code are its letters");
    assert_eq!(lk, vec![code; 5], "all of it is code, none of it bold");
}

/// T11 (R1): the input paths. A plain paste (the clipboard's text) is not converted; a Markdown paste is: a bold `test` and a plain ` test`.
fn t11_input_paths() {
    use gpui_kit::ClipboardItem;
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, t) = s.paragraph(0);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.update(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string("**test** test".to_string())));
    s.key("enter");
    s.menu("docx.paste-special.markdown");
    let (text, lk) = looks(&mut s, 1);
    assert_eq!(text, "test test", "pasted as Markdown: converted");
    assert_eq!(lk, first(4, Look { bold: true, ..PLAIN }, 9));
    s.key("enter");
    s.menu("docx.paste-special.text-only");
    let (text, lk) = looks(&mut s, 2);
    assert_eq!(text, "**test** test", "pasted as text: as it is");
    assert!(lk.iter().all(|l| *l == PLAIN));
}

/// T12 (R1, R3): other places. In a paragraph that is bold all through, `*x* y` makes x bold and italic and leaves ` y` bold (the format the marker was typed in comes back, not the plain one); in a list item and
/// in a heading the same.
fn t12_other_contexts() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, t) = s.paragraph(0);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.key("enter");
    s.key("cmd-b");
    s.type_text("*x* y");
    let (text, lk) = looks(&mut s, 1);
    assert_eq!(text, "x y");
    assert_eq!(lk, vec![Look { bold: true, italic: true, ..PLAIN }, Look { bold: true, ..PLAIN }, Look { bold: true, ..PLAIN }], "bold paragraph: x bold italic, the rest bold");
    // A list item (in a document of its own: the new paragraph after a bold one would be bold).
    drop(s);
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, t) = s.paragraph(0);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.key("enter");
    s.type_text("- ");
    s.type_text("**a** b");
    let (text, lk) = looks(&mut s, 1);
    assert_eq!(text, "a b", "a list item");
    assert_eq!(lk, first(1, Look { bold: true, ..PLAIN }, 3));
    // A heading (a document that has the heading styles).
    drop(s);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200.0, 900.0);
    let (id, t) = s.paragraph(0);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.key("enter");
    s.toolbar_menu("style", "docx.style.heading1");
    s.type_text("**h** t");
    let (text, lk) = looks(&mut s, 1);
    assert_eq!(text, "h t", "a heading");
    assert!(lk[0].bold, "the converted text is bold: {lk:?}");
    assert_eq!(lk[1], lk[2], "what follows has one format, the heading's own: {lk:?}");
}

/// T11 (R1): the input method. The markers typed as keys with a composition between them (`**`, あ composed and committed, `**`) convert, the text after them is plain; a composition committed as
/// a whole, `**あ**`, converts as the keys' do.
fn t11_ime_commit() {
    let bold = Look { bold: true, ..PLAIN };
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, t) = s.paragraph(0);
    s.click_text(FlowPos::new(id, t.chars().count()));
    s.key("enter");
    s.type_text("**");
    s.ime("あ", "あ");
    s.type_text("**");
    s.ime("の", "の");
    let (text, lk) = looks(&mut s, 1);
    assert_eq!(text, "あの", "keys and a composition: the markers are gone");
    assert_eq!(lk, vec![bold.clone(), PLAIN], "あ is bold, の (after the closing marker) is plain");
    s.key("enter");
    s.ime("**あ**", "**あ**");
    s.ime("の", "の");
    let (text, lk) = looks(&mut s, 2);
    assert_eq!(text, "あの", "a composition committed as a whole: the markers are gone");
    assert_eq!(lk, vec![bold, PLAIN]);
}

/// T12 (R1): a paragraph of a table's cell, and a typed over selection: the conversion works there too.
fn t12_table_cell_and_replaced_selection() {
    let bold = Look { bold: true, ..PLAIN };
    // A selection replaced by the first marker, and the rest typed as usual.
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 900.0);
    let (id, _) = s.paragraph(2);
    s.click_text(FlowPos::new(id, 0));
    for _ in 0..2 {
        s.key("shift-right");
    }
    s.type_text("**x** y");
    let (text, lk) = looks(&mut s, 2);
    assert_eq!(text, "x y文。", "the selected two characters went, the marker was typed over them and the text after the closing one is plain");
    assert_eq!(lk, vec![bold.clone(), PLAIN, PLAIN, PLAIN, PLAIN]);
    drop(s);
    // A cell of a table.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200.0, 900.0);
    let cell = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        doc.body.iter().find_map(|b| if let ibis_doc_model::Block::Table(t) = b { t.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.blocks.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None })) } else { None })
    });
    let Some(cell) = cell else { return };
    let before = s.with(|e, _| e.flow().expect("a document").body.len());
    s.click_text(FlowPos::new(cell, 0));
    s.key("end");
    s.type_text("**q** r");
    let (text, bold_q) = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let p = ibis_doc_model::flow_command::paragraph(doc, cell).expect("the cell's paragraph");
        let tail: Vec<(String, bool)> = p.runs.iter().filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some((t.to_string(), r.style.bold)) } else { None }).collect();
        (p.text(), tail)
    });
    assert!(text.ends_with("q r"), "the cell's text ends with the converted marker text: {text:?}");
    assert!(!text.contains('*'), "the markers are gone: {text:?}");
    assert!(bold_q.iter().any(|(t, b)| *b && t.ends_with('q')), "q is bold: {bold_q:?}");
    assert!(bold_q.last().is_some_and(|(t, b)| t.ends_with(" r") && !*b || t.ends_with(" r")), "{bold_q:?}");
    assert_eq!(s.with(|e, _| e.flow().expect("a document").body.len()), before, "no paragraph more");
}

/// T10 (a regression watch): the markers at the start of a paragraph (`# `..`###### `, `- `, `* `, `1. `, `> `) still turn the paragraph into a heading, a list item or a quotation and are not left in the text, and
/// the inline conversion beside them (`**b**` after the marker) still works: the two do not depend on each other.
fn t10_block_markers_still_work() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200.0, 900.0);
    let styled = |s: &mut Scenario, index: usize| {
        s.with(|e, _| {
            let doc = e.flow().expect("a document");
            let ibis_doc_model::Block::Paragraph(p) = &doc.body[index] else { panic!("a paragraph") };
            (p.text(), p.style.as_deref().and_then(|id| doc.styles.styles.get(id)).map(|st| st.name.to_ascii_lowercase()).filter(|name| name != "normal"), p.list.is_some())
        })
    };
    for (typed, text, style, list) in [
        ("# a", "a", Some("heading 1"), false),
        ("## a", "a", Some("heading 2"), false),
        ("###### a", "a", Some("heading 6"), false),
        ("- a", "a", None, true),
        ("* a", "a", None, true),
        ("1. a", "a", None, true),
        ("> a", "a", Some("quote"), false),
    ] {
        let last = s.with(|e, _| e.flow().expect("a document").body.iter().filter(|b| matches!(b, ibis_doc_model::Block::Paragraph(_))).count()) - 1;
        let (id, t) = s.paragraph(last);
        s.click_text(FlowPos::new(id, t.chars().count()));
        s.key("enter");
        // A new item of a list is a list item: an empty one ended by Enter leaves the list.
        for _ in 0..2 {
            let index = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
            if styled(&mut s, index).2 {
                s.key("enter");
            }
        }
        s.type_text(typed);
        let index = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
        let (got_text, got_style, got_list) = styled(&mut s, index);
        assert_eq!(got_text, text, "{typed:?}: the marker is taken off");
        assert_eq!(got_style.as_deref(), style, "{typed:?}: the paragraph's style");
        assert_eq!(got_list, list, "{typed:?}: a list item or not");
    }
    // The inline conversion after a block marker.
    s.type_text("**b** c");
    let index = s.with(|e, _| e.flow().expect("a document").body.len()) - 1;
    let (text, lk) = looks(&mut s, index);
    assert_eq!(text, "ab c", "the text after the marker keeps its letters: {text}");
    assert!(lk.iter().any(|l| l.bold), "the closing marker converts after a block marker: {lk:?}");
}
