// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #455: on Windows AltGr comes as Ctrl+Alt, and a key that types a character with it is typing, not a shortcut; AltGr alone is not Alt alone (tasks/doc/test-design/issue-455.md).
//! The keys are sent as GPUI gets them from Windows (`KeyDownEvent::prefer_character_input`, then the character when nothing took the key). The message layer itself is not in these tests.
use gpui_kit::{KeyDownEvent, Keystroke, Modifiers};
use ibis_formats::Kind;

use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::shell::access_key;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue455_t01_altgr_letters_are_typed_in_shapes", in_shapes as fn()),
        ("shell::issue455_t02_altgr_letters_are_typed_in_texts_cells_and_fields", in_texts_cells_and_fields),
        ("shell::issue455_t03_altgr_alone_does_not_go_to_the_bar", altgr_alone),
        ("shell::issue455_t04_altgr_on_a_selected_shape_is_a_letter", on_a_selected_shape),
        ("shell::issue455_t05_alt_alone_still_goes_to_the_bar", alt_alone),
        ("shell::issue455_t06_real_ctrl_alt_shortcuts_act", real_ctrl_alt),
        ("shell::issue455_t07_ctrl_shortcuts_act_in_a_slides_text", ctrl_alone),
        ("shell::issue455_t08_a_character_with_no_ctrl_is_typed", other_systems),
    ]
}

fn altgr(shift: bool) -> Modifiers {
    Modifiers { control: true, alt: true, shift, ..Default::default() }
}

/// (layout, key, with Shift, the character AltGr types with it): the letters of the layouts whose key is one of a Ctrl shortcut (A B C F I S U V X) or of a Ctrl+Alt one (C E F G L M S V 0).
const LETTERS: [(&str, &str, bool, &str); 27] = [
    ("pl", "a", false, "ą"),
    ("pl", "c", false, "ć"),
    ("pl", "s", false, "ś"),
    ("pl", "e", false, "ę"),
    ("pl", "l", false, "ł"),
    ("pl", "n", false, "ń"),
    ("pl", "o", false, "ó"),
    ("pl", "z", false, "ż"),
    ("pl", "x", false, "ź"),
    ("pl", "u", false, "€"),
    ("pl", "a", true, "Ą"),
    ("pl", "c", true, "Ć"),
    ("pl", "s", true, "Ś"),
    ("pl", "x", true, "Ź"),
    ("de", "q", false, "@"),
    ("de", "e", false, "€"),
    ("de", "m", false, "µ"),
    ("fr", "0", false, "@"),
    ("cs", "v", false, "@"),
    ("cs", "f", false, "["),
    ("cs", "g", false, "]"),
    ("cs", "b", false, "{"),
    ("hu", "c", false, "&"),
    ("hu", "i", false, "Í"),
    ("hu", "w", false, "|"),
    ("pl", "4", false, "¤"),
    ("es", "2", false, "@"),
];

/// A key as Windows gives it; true when something in the window took it (no character comes then).
fn key(s: &mut Scenario, modifiers: Modifiers, key: &str, character: Option<&str>) -> bool {
    let keystroke = Keystroke { modifiers, key: key.into(), key_char: character.map(str::to_string) };
    let taken = s.key_down(KeyDownEvent { keystroke, is_held: false, prefer_character_input: character.is_some() && modifiers.control });
    if !taken && let Some(character) = character {
        // WM_CHAR: a character with no key (a name no shortcut has).
        s.key_stroke(Keystroke { modifiers: Modifiers::default(), key: "packet".into(), key_char: Some(character.to_string()) });
    }
    taken
}

/// AltGr held, the key, AltGr let go: Ctrl is the first to come and the first to go, so Alt is alone for a moment at the end.
fn altgr_key(s: &mut Scenario, letter: &str, shift: bool, character: &str) {
    press_altgr(s);
    key(s, altgr(shift), letter, Some(character));
    release_altgr(s, true);
}

fn press_altgr(s: &mut Scenario) {
    s.modifiers_changed(Modifiers { control: true, ..Default::default() });
    s.modifiers_changed(altgr(false));
}

fn release_altgr(s: &mut Scenario, control_first: bool) {
    s.modifiers_changed(if control_first { Modifiers { alt: true, ..Default::default() } } else { Modifiers { control: true, ..Default::default() } });
    s.modifiers_changed(Modifiers::default());
}

type Place = (&'static str, fn() -> Scenario, fn(&mut Scenario) -> String);

fn edited(s: &mut Scenario) -> String {
    s.with(|e, _| e.edited_text()).unwrap_or_default()
}

fn slide_box() -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.menu("pptx.new-slide");
    s.menu("insert.text-box");
    let at = s.with(|e, _| {
        let l = e.slide_layout().expect("the slide");
        (f32::from(l.origin.x) + 150.0, f32::from(l.origin.y) + 150.0)
    });
    s.drag(at, (at.0 + 220.0, at.1 + 90.0));
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    s
}

fn sheet_box() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    s
}

fn document_box() -> Scenario {
    let mut s = document_body();
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    let r = crate::scenario_list::scenario_fix::docx_box_win_rect(&mut s);
    s.double_click((r.0 + r.2 / 2.0, r.1 + r.3 / 2.0));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "entered the text box");
    s
}

/// A short document with the caret at its start (a blank one has no paragraph until something is put in it).
fn document_body() -> Scenario {
    use ibis_doc_model::{Block, FlowPos};
    let mut s = Scenario::open("test/editing/k0066-letters-big.docx");
    let id = s.document().body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).expect("a paragraph");
    s.update(|e, _, cx| {
        let state = e.doc_state_mut().expect("a document");
        (state.anchor, state.caret) = (Some(FlowPos::new(id, 0)), Some(FlowPos::new(id, 0)));
        cx.notify();
    });
    s.type_text("qz");
    assert!(document_text(&mut s).contains("qz"), "letters go into the document");
    s
}

/// What was typed into a document, its text boxes too: all of it, in which the letters are counted before and after.
fn document_text(s: &mut Scenario) -> String {
    format!("{:?}", s.document())
}

fn cell() -> Scenario {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.click_cell("B2");
    s
}

fn formula_bar() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.click_cell("A6");
    s.click((600.0, 123.0));
    assert!(s.with(|e, _| e.cell_edit().is_some()), "pressing the bar begins the edit");
    s
}

fn cell_text(s: &mut Scenario) -> String {
    s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).unwrap_or_default()
}

fn find_field(kind: Kind) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.menu("edit.find-replace");
    s.settle();
    s
}

fn field_text(s: &mut Scenario) -> String {
    use crate::shell::text_field_registry as fields;
    s.update(|_, window, cx| {
        let id = fields::focused_field(window, cx)?;
        fields::painted_fields(window, cx).into_iter().find(|f| f.entity_id() == id).map(|f| f.read(cx).value().to_string())
    })
    .expect("the field has the focus")
}

fn types_all(places: &[Place]) -> Vec<String> {
    let _on = access_key::override_supported(true);
    let mut wrong = Vec::new();
    for (name, open, read) in places {
        let mut kept: Option<Scenario> = None;
        for (layout, letter, shift, character) in LETTERS {
            let pair = character.repeat(2);
            let problems = wrong.len();
            let mut s = kept.take().unwrap_or_else(open);
            let before = read(&mut s).matches(&pair).count();
            // Two: the first must not have left the text (a selection the second would type over, a menu, another focus).
            altgr_key(&mut s, letter, shift, character);
            altgr_key(&mut s, letter, shift, character);
            let text = read(&mut s);
            if text.matches(&pair).count() != before + 1 {
                let text = if text.chars().count() > 60 { "(a long text)".into() } else { text };
                wrong.push(format!("{name}: {layout} AltGr{}+{letter} twice: {character}{character} wanted, {text:?}", if shift { "+Shift" } else { "" }));
            }
            if s.with(|e, _| e.bar_keys.focus.is_some() || e.open_menu.is_some()) {
                wrong.push(format!("{name}: {layout} AltGr+{letter}: the menu bar has the keys"));
            }
            // The next letter goes after this one; from the start again after a wrong one, and always for a selected cell (its first letter begins the edit).
            if wrong.len() == problems && *name != "a cell" {
                kept = Some(s);
            }
        }
    }
    wrong
}

/// T01: the text of a shape, in the three screens.
fn in_shapes() {
    let wrong = types_all(&[("a slide's text box", slide_box, edited), ("a sheet's text box", sheet_box, edited), ("a document's text box", document_box, document_text)]);
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02: the other places a text is typed.
fn in_texts_cells_and_fields() {
    let wrong = types_all(&[
        ("a document's text", document_body, document_text),
        ("a cell", cell, cell_text),
        ("the formula bar", formula_bar, cell_text),
        ("a field (document)", || find_field(Kind::Document), field_text),
        ("a field (workbook)", || find_field(Kind::Workbook), field_text),
        ("a field (presentation)", || find_field(Kind::Presentation), field_text),
    ]);
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

fn screens() -> [(&'static str, fn() -> Scenario); 4] {
    [
        ("the start window", Scenario::start_view),
        ("a document", document_body),
        ("a workbook", cell),
        ("a presentation", || Scenario::new_document(Kind::Presentation)),
    ]
}

/// T03: AltGr pressed and let go, with the two orders of its keys, and twice.
fn altgr_alone() {
    let _on = access_key::override_supported(true);
    let mut wrong = Vec::new();
    for (name, open) in screens() {
        for control_first in [true, false] {
            let mut s = open();
            for time in 1..=2 {
                press_altgr(&mut s);
                release_altgr(&mut s, control_first);
                if s.with(|e, _| e.bar_keys.focus.is_some()) {
                    wrong.push(format!("{name} (Ctrl goes first: {control_first}), time {time}: the focus is on the bar"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T04: a shape is selected and not edited: AltGr+A does what the letter ą does from a keyboard that has it, and selects nothing more.
fn on_a_selected_shape() {
    let run = |with_altgr: bool| {
        let mut s = slide_box();
        s.type_text("x");
        s.key("escape");
        s.menu("edit.duplicate");
        let selected = s.with(|e, _| e.selected_ids().len());
        if with_altgr {
            altgr_key(&mut s, "a", false, "ą");
        } else {
            key(&mut s, Modifiers::default(), "ą", Some("ą"));
        }
        (selected, s.with(|e, _| e.selected_ids().len()), edited(&mut s))
    };
    assert_eq!(run(true), run(false));
}

/// T05: Alt pressed and let go alone puts the focus on the bar, also after an AltGr letter.
fn alt_alone() {
    let _on = access_key::override_supported(true);
    for (name, open) in screens() {
        let mut s = open();
        s.modifiers_changed(Modifiers { alt: true, ..Default::default() });
        s.modifiers_changed(Modifiers::default());
        assert!(s.with(|e, _| e.bar_keys.focus.is_some()), "{name}: Alt alone");
    }
    let mut s = cell();
    altgr_key(&mut s, "e", false, "ę");
    s.modifiers_changed(Modifiers { alt: true, ..Default::default() });
    s.modifiers_changed(Modifiers::default());
    assert!(s.with(|e, _| e.bar_keys.focus.is_some()), "Alt alone after AltGr+E");
}

/// T06: Ctrl+Alt with a key that types nothing (the left keys, a layout with no AltGr character there) is the shortcut it was.
fn real_ctrl_alt() {
    if cfg!(target_os = "macos") {
        return; // ⌥⌘ there.
    }
    let _on = access_key::override_supported(true);
    let mut s = document_body();
    let notes = s.document().footnotes.len();
    key(&mut s, altgr(false), "f", None);
    assert_eq!(s.document().footnotes.len(), notes + 1, "a document: Ctrl+Alt+F puts a footnote");
    drop(s);
    let mut s = slide_box();
    s.type_text("x");
    assert!(key(&mut s, altgr(false), "m", None), "a slide's text: Ctrl+Alt+M is taken");
    assert!(s.with(|e, _| e.text_editing().is_none()), "a slide's text: Ctrl+Alt+M goes to the comment");
    drop(s);
    let mut s = slide_box();
    s.type_text("xyz");
    assert!(key(&mut s, altgr(false), "c", None), "a slide's text: Ctrl+Alt+C is taken");
    assert_eq!(edited(&mut s), "xyz");
    drop(s);
    let mut s = cell();
    s.type_text("7");
    s.key("enter");
    s.click_cell("B2");
    s.key("cmd-c");
    assert!(key(&mut s, altgr(false), "v", None), "a sheet: Ctrl+Alt+V is taken");
}

/// T07: Ctrl alone with the same keys, in a slide's text.
fn ctrl_alone() {
    let mut s = slide_box();
    s.type_text("abc");
    s.key("cmd-a");
    s.key("cmd-c");
    s.key("end");
    s.key("cmd-v");
    assert_eq!(edited(&mut s), "abcabc");
    s.key("cmd-a");
    s.key("cmd-b");
    assert!(s.with(|e, _| {
        let id = e.text_editing().expect("editing").shape;
        e.slide().shape(id).and_then(|sh| sh.text_body()).is_some_and(|b| b.paragraphs.iter().flat_map(|p| &p.runs).filter(|r| !r.text.is_empty()).all(|r| b.style.with_run(&r.style).bold))
    }), "Ctrl+B");
    s.key("cmd-x");
    assert_eq!(edited(&mut s), "");
}

/// T08: the character with no Ctrl held, as Linux gives AltGr (no modifier) and macOS gives Option (`alt` with the character).
fn other_systems() {
    let mut given = vec![("no modifier", Modifiers::default())];
    if cfg!(target_os = "macos") {
        given.push(("Option", Modifiers { alt: true, ..Default::default() }));
    }
    for (name, modifiers) in given {
        for (place, open, read) in [("a slide's text box", slide_box as fn() -> Scenario, edited as fn(&mut Scenario) -> String), ("a cell", cell, cell_text)] {
            let mut s = open();
            for (letter, character) in [("a", "ą"), ("c", "ć"), ("s", "ś")] {
                key(&mut s, modifiers, if modifiers.alt { letter } else { character }, Some(character));
            }
            assert!(read(&mut s).ends_with("ąćś"), "{place}, {name}");
        }
    }
}
