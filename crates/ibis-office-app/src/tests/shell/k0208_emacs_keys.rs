// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0208 (the Mac's Emacs-style text keys: ⌃A ⌃E ⌃F ⌃B ⌃N ⌃P and ⌃K, wherever text is typed): the scenarios of the design `tasks/doc/test-design/K0208.md`.
//!
//! The oracle of the movement keys is the plain key the Mac's text system maps them to (Cocoa's `NSStandardKeyBindingResponding`: ⌃A is `moveToBeginningOfLine:`,
//! the Home key's; ⌃E the End key's; ⌃F, ⌃B, ⌃N, ⌃P the arrows'): from the same starting state, the ⌃ key and its plain key leave the same text, caret and selection. So no
//! position is written in the tests; they say "the same as". ⌃K (`deleteToEndOfParagraph:`) is checked by the text it leaves.
//! Every test is for a Mac (the keys are the Mac's; on Windows and Linux Ctrl+A is Select All): `tasks/doc/requests/K0208-windows.md` asks the other OSs for the keys that must not change.
use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use ibis_doc_model::FlowPos;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    // The keys are the Mac's (on Windows and Linux Ctrl+A is Select All): the scenarios are for a Mac only.
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    vec![
        ("docx::k0208_t1_movement_keys_are_the_plain_keys_in_the_body", t1_docx_movement),
        ("docx::k0208_t2_ctrl_k_deletes_to_the_end_of_the_line", t2_docx_kill),
        ("docx::k0208_t3_ctrl_k_at_the_end_joins_the_next_paragraph_and_is_one_undo_step", t3_docx_kill_at_end),
        ("xlsx::k0208_t4_movement_keys_are_the_plain_keys_in_a_cell", t4_xlsx_movement),
        ("xlsx::k0208_t5_ctrl_k_and_ctrl_e_in_a_cell_and_the_formula_bar", t5_xlsx_kill_and_ctrl_e),
        ("shell::k0208_t6_movement_keys_in_a_text_field", t6_field_movement),
        ("shell::k0208_t7_ctrl_k_in_a_text_field", t7_field_kill),
        // The pptx shape's text had the keys before the shared part: the scenario states what stays as it was while they moved into it.
        ("pptx::k0208_t8_shape_text_keeps_the_emacs_keys", t8_shape_text),
        // The shell's own unit tests cannot be built (its test target hits the macro recursion limit), so the pure parts are checked here.
        ("shell::k0208_the_emacs_keys_are_the_plain_keys_on_a_mac_only", keys_table),
        ("shell::k0208_the_emacs_keys_are_not_taken_while_an_input_method_composes", keys_not_taken_while_composing),
        ("shell::web_macos_t05_input_select_all_and_undo_boundaries", t05_input_select_all_and_undo_boundaries),
    ]
}

/// T9 states the design's decision D2 (⌃⇧ extends the selection): it waits for the user's decision.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0208_t9_shift_keeps_the_selection_like_the_plain_keys", t9_shift_selection)]
}

/// ⌃key and the plain key it stands for. ⌃N and ⌃P are the arrows' (a line down and up).
const PAIRS: [(&str, &str); 6] = [("ctrl-a", "home"), ("ctrl-e", "end"), ("ctrl-f", "right"), ("ctrl-b", "left"), ("ctrl-n", "down"), ("ctrl-p", "up")];

/// The state after the ⌃ key and after its plain key, from the same start. The two Scenarios are never alive together (a second one waits for the first for ever).
fn pair(make: impl Fn() -> Scenario, state: fn(&mut Scenario) -> String, emacs: &str, plain: &str) -> (String, String) {
    let after_emacs = {
        let mut a = make();
        a.key(emacs);
        state(&mut a)
    };
    let after_plain = {
        let mut b = make();
        b.key(plain);
        state(&mut b)
    };
    (after_emacs, after_plain)
}

// ---- docx body ----

const L1: &str = "hello world";
const L2: &str = "second line here";

/// A document of two paragraphs, the caret `column` characters into paragraph `para`.
fn docx_at(para: usize, column: usize) -> Scenario {
    // A blank document has no paragraph to put the caret in: open a report, put the caret in its first paragraph and replace everything.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.key("cmd-a");
    s.type_text(L1);
    s.key("enter");
    s.type_text(L2);
    if para == 0 {
        s.key("up");
    }
    s.key("home");
    for _ in 0..column {
        s.key("right");
    }
    s
}

fn docx_state(s: &mut Scenario) -> String {
    let texts: Vec<String> = (0..s.document().body.len()).map(|i| s.paragraph(i).1).collect();
    format!("{texts:?} {:?}", s.selection())
}

fn t1_docx_movement() {
    for (para, column) in [(0, 0), (0, 5), (0, L1.len()), (1, 0), (1, 7), (1, L2.len())] {
        for (emacs, plain) in PAIRS {
            let (x, y) = pair(|| docx_at(para, column), docx_state, emacs, plain);
            assert_eq!(x, y, "{emacs} is {plain}, from paragraph {para} column {column}");
        }
    }
    // The keys do something here: ⌃A from the middle of the line goes to its start (not the same state as before).
    let mut s = docx_at(0, 5);
    let before = docx_state(&mut s);
    s.key("ctrl-a");
    assert_ne!(docx_state(&mut s), before, "⌃A moved the caret");
    // And they type nothing and select nothing: the text is as it was, and ⌃A is not Select All.
    assert_eq!(s.paragraph(0).1, L1);
    assert_eq!(s.selection().map(|(a, b)| a == b), Some(true), "⌃A leaves no selection");
}

fn t2_docx_kill() {
    let mut s = docx_at(0, 5);
    s.key("ctrl-k");
    assert_eq!(s.paragraph(0).1, "hello", "⌃K deletes from the caret to the end of the line");
    assert_eq!(s.paragraph(1).1, L2, "and leaves the next paragraph");
    s.key("ctrl-k");
    assert_eq!(s.paragraph(0).1, format!("hello{L2}"), "at the end of the line ⌃K takes the paragraph break");
    // From the start of the line the whole line goes (the paragraph stays, empty).
    drop(s);
    let mut s = docx_at(1, 0);
    s.key("ctrl-k");
    assert_eq!(s.paragraph(1).1, "");
    assert_eq!(s.paragraph(0).1, L1);
}

fn t3_docx_kill_at_end() {
    let mut s = docx_at(0, L1.len());
    s.key("ctrl-k");
    assert_eq!(s.document().body.len(), 1, "the two paragraphs are one");
    assert_eq!(s.paragraph(0).1, format!("{L1}{L2}"));
    s.key("cmd-z");
    assert_eq!(s.document().body.len(), 2, "one step undoes the joining");
    assert_eq!(s.paragraph(0).1, L1);
    s.key("cmd-shift-z");
    assert_eq!(s.paragraph(0).1, format!("{L1}{L2}"), "and redoes it");
}

// ---- xlsx cell and formula bar ----

/// A cell A1 edited with F2 (the arrows move the caret in the text), the caret `column` characters in.
fn xlsx_at(column: usize) -> Scenario {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 800.);
    s.click_cell("A1");
    s.type_text(L1);
    s.key("f2");
    s.key("home");
    for _ in 0..column {
        s.key("right");
    }
    s
}

fn xlsx_state(s: &mut Scenario) -> String {
    let edit = s.with(|e, _| e.cell_edit().map(|c| (c.text.clone(), c.caret, c.anchor)));
    format!("{edit:?} A1={:?} A2={:?}", s.value("A1"), s.value("A2"))
}

fn t4_xlsx_movement() {
    for column in [0, 5, L1.len()] {
        for (emacs, plain) in PAIRS {
            let (x, y) = pair(|| xlsx_at(column), xlsx_state, emacs, plain);
            assert_eq!(x, y, "{emacs} is {plain} while a cell is edited, from column {column}");
        }
    }
}

fn t5_xlsx_kill_and_ctrl_e() {
    let mut s = xlsx_at(5);
    s.key("ctrl-k");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("hello"), "⌃K in a cell deletes to the end of the text");
    // ⌃E is the Flash Fill key of the sheet; while a cell is edited it is the line's end (and fills nothing).
    drop(s);
    let mut s = xlsx_at(2);
    s.key("ctrl-e");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.caret)), Some(L1.len()), "⌃E goes to the end of the cell's text");
    assert_eq!(s.value("A2"), ibis_calc::CellValue::Empty, "and did not run Flash Fill");
    // The formula bar: the same keys.
    drop(s);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.click_cell("A6");
    s.click((600.0, 123.0));
    s.key("home");
    s.key("ctrl-f");
    s.key("ctrl-f");
    let caret = s.with(|e, _| e.cell_edit().map(|c| c.caret));
    drop(s);
    let mut p = Scenario::open("test/editing/xlsx-sales.xlsx");
    p.click_cell("A6");
    p.click((600.0, 123.0));
    p.key("home");
    p.key("right");
    p.key("right");
    assert_eq!(caret, p.with(|e, _| e.cell_edit().map(|c| c.caret)), "⌃F in the formula bar is →");
    drop(p);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.click_cell("A6");
    s.click((600.0, 123.0));
    s.key("home");
    s.key("right");
    s.key("right");
    s.key("ctrl-k");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.chars().count())), Some(2), "⌃K in the formula bar deletes to the end");
}

// ---- a text field (the find panel's, a shared `text_field`) ----

/// The find panel's field with `L1`, the caret `column` characters in (a marker typed at the caret shows where it is).
fn field_at(column: usize) -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.key("cmd-f");
    s.type_text(L1);
    s.key("home");
    for _ in 0..column {
        s.key("right");
    }
    s
}

/// The field's text with `|` typed at the caret: the text and the caret in one string.
fn field_state(s: &mut Scenario) -> String {
    s.type_text("|");
    s.with(|e, cx| e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.read(cx).value().to_string())).unwrap_or_default()
}

fn t6_field_movement() {
    for column in [0, 5, L1.len()] {
        for (emacs, plain) in PAIRS.iter().filter(|(_, p)| !matches!(*p, "up" | "down")) {
            let (x, y) = pair(|| field_at(column), field_state, emacs, plain);
            assert_eq!(x, y, "{emacs} is {plain} in a text field, from column {column}");
        }
    }
    let mut s = field_at(5);
    s.key("ctrl-a");
    assert_eq!(field_state(&mut s), format!("|{L1}"), "⌃A goes to the start of the field's text");
}

fn t7_field_kill() {
    let mut s = field_at(5);
    s.key("ctrl-k");
    assert_eq!(field_state(&mut s), "hello|", "⌃K deletes to the end of the field's text");
    // At the end there is nothing to delete.
    drop(s);
    let mut s = field_at(L1.len());
    s.key("ctrl-k");
    assert_eq!(field_state(&mut s), format!("{L1}|"));
}

// ---- a shape's text (already has the keys: a regression test) ----

fn shape_at(column: usize) -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    s.page(1);
    s.double_click_shape(1);
    s.key("secondary-a");
    s.type_text(L1);
    s.key("home");
    for _ in 0..column {
        s.key("right");
    }
    s
}

fn shape_state(s: &mut Scenario) -> String {
    format!("{:?}", s.with(|e, _| e.text_editing().map(|t| (t.anchor, t.caret, e.edited_text()))))
}

fn t8_shape_text() {
    if !cfg!(target_os = "macos") {
        return;
    }
    for column in [0, 5, L1.len()] {
        for (emacs, plain) in PAIRS {
            let (x, y) = pair(|| shape_at(column), shape_state, emacs, plain);
            assert_eq!(x, y, "{emacs} is {plain} in a shape's text, from column {column}");
        }
    }
    let mut s = shape_at(5);
    s.key("ctrl-k");
    assert_eq!(s.with(|e, _| e.edited_text()).as_deref(), Some("hello"));
}

// ---- Shift ----

/// Cocoa has ⌃⇧A ⌃⇧E ⌃⇧F ⌃⇧B ⌃⇧N ⌃⇧P as the arrows' selecting forms (`...AndModifySelection:`)? The Mac's default key bindings give them to ⌃⇧ only for some;
/// the design's decision D2: the shifted forms extend the selection like the plain keys with ⇧. This test states D2 (ask the user before the implementation if it is not wanted).
fn t9_shift_selection() {
    for (emacs, plain) in [("ctrl-shift-f", "shift-right"), ("ctrl-shift-b", "shift-left"), ("ctrl-shift-a", "shift-home"), ("ctrl-shift-e", "shift-end")] {
        let (x, y) = pair(|| docx_at(0, 5), docx_state, emacs, plain);
        assert_eq!(x, y, "{emacs} is {plain}");
    }
}

// ---- the part that turns the keys (`emacs_keys::plain_keys`) ----

fn key(s: &str) -> gpui_kit::Keystroke {
    gpui_kit::Keystroke::parse(s).unwrap()
}

fn keys_table() {
    use crate::shell::emacs_keys::plain_keys;
    assert_eq!(plain_keys(&key("ctrl-a"), true, false), Some(&["home"][..]));
    assert_eq!(plain_keys(&key("ctrl-n"), true, false), Some(&["down"][..]));
    assert_eq!(plain_keys(&key("ctrl-k"), true, false), Some(&["shift-end", "delete"][..]));
    assert_eq!(plain_keys(&key("ctrl-a"), false, false), None, "Ctrl+A is Select All off a Mac");
    assert_eq!(plain_keys(&key("cmd-a"), true, false), None);
    assert_eq!(plain_keys(&key("ctrl-shift-f"), true, false), None, "the outline's keys are not the Emacs keys");
    assert_eq!(plain_keys(&key("ctrl-alt-k"), true, false), None);
    assert_eq!(plain_keys(&key("ctrl-d"), true, false), None);
}

/// The Japanese input method of a Mac uses ⌃K, ⌃J, ⌃L and ⌃F ⌃B ⌃N ⌃P while it has unsettled text: those keys are its own then, and are not taken.
fn keys_not_taken_while_composing() {
    use crate::shell::emacs_keys::plain_keys;
    for k in ["ctrl-a", "ctrl-e", "ctrl-f", "ctrl-b", "ctrl-n", "ctrl-p", "ctrl-k"] {
        assert!(plain_keys(&key(k), true, false).is_some(), "{k} is an Emacs key when nothing is composed");
        assert_eq!(plain_keys(&key(k), true, true), None, "{k} is the input method's while it composes");
    }
}

/// T05 (tasks/doc/test-design/web-macos-select-all.md): single-line & multi-line Input boundaries
/// (empty, 1-char, Japanese + emoji, repeated SelectAll, Backspace, Undo, Redo).
fn t05_input_select_all_and_undo_boundaries() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.key("cmd-f");
    let query_val = |s: &mut Scenario| s.with(|e, cx| e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.read(cx).value().to_string())).unwrap_or_default();

    // Empty input: SelectAll + Backspace stays empty safely.
    s.key("cmd-a");
    s.key("backspace");
    assert_eq!(query_val(&mut s), "", "T05 empty input");

    // 1-char and Japanese + emoji, repeated SelectAll, atomic replace (Backspace then type / Undo / Redo).
    for (initial, replaced) in [("a", "b"), ("あいう🎉.docx", "新規.pptx")] {
        s.key("cmd-a");
        s.key("backspace");
        s.type_text(initial);
        assert_eq!(query_val(&mut s), initial);
        s.key("cmd-a");
        s.key("cmd-a");
        s.key("backspace");
        assert_eq!(query_val(&mut s), "", "T05 SelectAll + Backspace cleared `{initial}`");
        s.key("cmd-z");
        assert_eq!(query_val(&mut s), initial, "T05 undo restores `{initial}`");
        s.key("cmd-shift-z");
        assert_eq!(query_val(&mut s), "", "T05 redo re-clears `{initial}`");
        s.type_text(replaced);
        assert_eq!(query_val(&mut s), replaced, "T05 replaced `{initial}` -> `{replaced}`");
    }

    // Multi-line AI input field: 2 lines replaced as a whole via SelectAll, Undo restores both lines.
    s.key("escape");
    {
        use ibis_office_shell::ai::connection::{self, Connection, Service, Status};
        connection::replace_vault_for_scenarios();
        connection::save(&Connection {
            id: "t05ai".into(),
            name: "t05ai".into(),
            service: Service::Compat,
            base_url: "http://127.0.0.1:9/v1".into(),
            env: None,
            status: Status::Untested,
            region: String::new(),
            api_format: Default::default(),
            reasoning: String::new(),
        });
        connection::select("t05ai");
    }
    s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
    s.settle();
    s.settle();
    let areas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
    assert!(!areas.is_empty(), "T05 AI panel: expected painted textarea");
    let ai_in = areas[0].clone();
    s.update(|_, w, cx| ai_in.update(cx, |input, cx| input.focus(w, cx)));
    s.settle();
    let ai_val = |s: &mut Scenario| s.update(|_, _, cx| ai_in.read(cx).value().to_string());
    s.type_text("1行目");
    s.key("shift-enter");
    s.type_text("2行目🎉");
    assert_eq!(ai_val(&mut s), "1行目\n2行目🎉", "T05 multi-line typed");
    s.key("cmd-a");
    s.key("backspace");
    assert_eq!(ai_val(&mut s), "", "T05 multi-line SelectAll + Backspace cleared all lines");
    s.key("cmd-z");
    assert_eq!(ai_val(&mut s), "1行目\n2行目🎉", "T05 multi-line Undo restored both lines");
    s.key("cmd-shift-z");
    assert_eq!(ai_val(&mut s), "", "T05 multi-line Redo cleared again");
    s.type_text("1行");
    assert_eq!(ai_val(&mut s), "1行", "T05 multi-line replaced with single line");
}
