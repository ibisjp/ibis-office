// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #466 (design: `tasks/doc/test-design/issue-466.md`):
//! returning to ibisOffice via Windows `Alt+Tab` must not leave the menu bar
//! highlighted / focused in access-key mode; typing and shortcuts must go straight
//! back to the active document, spreadsheet, or presentation, while preserving
//! normal standalone `Alt` / `Alt+letter` / `F10` / `AltGr` behavior.
use gpui_kit::{Keystroke, Modifiers};
use ibis_formats::Kind;
use ibis_office_docx::ext::*;
use ibis_office_docx::scenarios::DocSteps;
use ibis_office_xlsx::ext::*;
use ibis_office_xlsx::scenarios::SheetSteps;

use super::Scenario;
use crate::shell::access_key;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue466_t01_docx_alt_tab_return_does_not_activate_menu_bar", t01_docx_alt_tab_return as fn()),
        ("shell::issue466_t02_docx_typing_immediately_after_alt_tab_enters_document", t02_docx_typing_after_alt_tab as fn()),
        ("shell::issue466_t03_xlsx_alt_tab_return_keeps_sheet_focus", t03_xlsx_alt_tab_return as fn()),
        ("shell::issue466_t04_pptx_alt_tab_return_keeps_slide_focus", t04_pptx_alt_tab_return as fn()),
        ("shell::issue466_t05_start_window_alt_tab_return_unhighlighted", t05_start_window_alt_tab_return as fn()),
        ("shell::issue466_t06_deactivate_while_alt_held_clears_alt_state", t06_deactivate_while_alt_held as fn()),
        ("shell::issue466_t07_repeated_alt_tab_roundtrips_stay_in_canvas", t07_repeated_alt_tab_roundtrips as fn()),
        ("shell::issue466_t08_deactivate_from_bar_mode_clears_bar_focus", t08_deactivate_from_bar_mode as fn()),
        ("shell::issue466_t09_dialog_open_alt_tab_return_keeps_dialog_focus", t09_dialog_open_alt_tab_return as fn()),
        ("shell::issue466_t10_menu_open_alt_tab_return_no_stuck_highlight", t10_menu_open_alt_tab_return as fn()),
        ("shell::issue466_t11_normal_alt_alone_works_after_alt_tab_return", t11_normal_alt_alone_after_return as fn()),
        ("shell::issue466_t12_ime_composition_alt_tab_return", t12_ime_composition_alt_tab_return as fn()),
    ]
}

fn alt() -> Modifiers {
    Modifiers { alt: true, ..Default::default() }
}

/// Simulates Windows `Alt+Tab` switching away and returning, matching `forks/gpui-pre-windows/src/events.rs:995-1016`:
/// 1. `WM_ACTIVATE(WA_INACTIVE)` -> `active_status_change(false)`
/// 2. `WM_ACTIVATE(WA_ACTIVE)` -> synchronous `ModifiersChanged(alt=true)` while window is still reactivating
/// 3. asynchronous `active_status_change(true)`
/// 4. `WM_SYSKEYUP(VK_MENU)` -> `ModifiersChanged(alt=false)` when user releases `Alt`.
fn alt_tab_return(s: &mut Scenario) {
    s.simulate_window_active(false);
    s.modifiers_changed(alt());
    s.simulate_window_active(true);
    s.modifiers_changed(Modifiers::default());
}

fn assert_bar_clear(s: &mut Scenario, ctx: &str) {
    let (focus, alt_held) = s.with(|e, _| (e.bar_keys.focus, e.bar_keys.alt_held));
    assert!(focus.is_none(), "{ctx}: menu bar must not be focused, got {focus:?}");
    assert!(!alt_held, "{ctx}: menu bar access key underlines must not stay lit");
}

fn doc_text(s: &mut Scenario) -> String {
    format!("{:?}", s.document())
}

/// Opens a fresh synthetic DOCX document with a first paragraph and caret placed at offset 0.
fn open_docx_with_caret(tag: &str) -> Scenario {
    use ibis_doc_model::{Block, FlowPos};
    let dir = crate::test_support::private_dir(&format!("issue466_{tag}"));
    let path = dir.join("doc.docx");
    std::fs::write(&path, ibis_formats::blank_file(Kind::Document).expect("blank docx")).expect("write docx");
    let mut s = Scenario::open(path.to_str().expect("path"));
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    let id = s
        .document()
        .body
        .iter()
        .find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None })
        .expect("blank docx has a first paragraph");
    s.update(|e, window, cx| {
        e.focus_handle.focus(window, cx);
        let state = e.doc_state_mut().expect("docx state");
        (state.anchor, state.caret) = (Some(FlowPos::new(id, 0)), Some(FlowPos::new(id, 0)));
        cx.notify();
    });
    s
}

/// T01: DOCX document focused -> Alt+Tab away and back leaves menu bar unhighlighted and unfocused.
fn t01_docx_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = open_docx_with_caret("t01");
    s.type_text("hi");

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T01 DOCX after Alt+Tab return");
}

/// T02: Immediately after Alt+Tab return in DOCX, typing `"abc"` and `Ctrl+A` go to the document, not the menu bar.
fn t02_docx_typing_after_alt_tab() {
    let _on = access_key::override_supported(true);
    let mut s = open_docx_with_caret("t02");
    s.type_text("hi");
    assert!(doc_text(&mut s).contains("hi"), "T02 setup: initial text in document");

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T02 after Alt+Tab");
    s.type_text("abc");
    assert!(s.with(|e, _| e.open_menu.is_none()), "T02 typing must not open any menu");
    let body = doc_text(&mut s);
    assert!(body.contains("hiabc"), "T02 text after Alt+Tab must enter document, got {body}");

    // Shortcut (Select All) followed by replacement text proves shortcuts also reach the document.
    s.key("secondary-a");
    s.type_text("Z");
    let replaced = doc_text(&mut s);
    assert!(replaced.contains("\"Z\"") && !replaced.contains("hiabc"), "T02 Ctrl+A + typing must replace document text, got {replaced}");
}

/// T03: XLSX spreadsheet cell editing -> Alt+Tab return keeps sheet/cell focus and accepts typing.
fn t03_xlsx_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    s.click_cell("B2");
    s.type_text("xy");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("xy"));

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T03 XLSX after Alt+Tab");
    s.type_text("z");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("xyz"), "T03 typing after Alt+Tab must enter active cell");
}

/// T04: PPTX slide text box editing -> Alt+Tab return keeps text box focus and accepts typing.
fn t04_pptx_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Presentation);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    let id = s.update(|e, _, cx| {
        let id = e.document.ids().new_shape_id();
        let shape = ibis_doc_model::Shape::text_box(id, ibis_doc_model::EmuRect::new(1_000_000, 1_000_000, 5_000_000, 1_500_000), "");
        e.insert_shape(shape, cx);
        id
    });
    let idx = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.id == id).expect("inserted box"));
    s.double_click_shape(idx);
    s.type_text("ab");

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T04 PPTX after Alt+Tab");
    s.type_text("cd");
    s.key("escape");
    let text = s.with(|e, _| e.slide().shape(id).and_then(|sh| sh.text_body()).map(|b| b.text()));
    assert_eq!(text.as_deref(), Some("abcd"), "T04 typing after Alt+Tab must enter slide text box");
}

/// T05: Start window (no file open) -> Alt+Tab return leaves menu bar unfocused and unhighlighted.
fn t05_start_window_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::start_view();
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T05 start window after Alt+Tab");
}

/// T06: Alt held while deactivating (Alt+Tab away), then returning without Alt (mouse click) clears alt state cleanly.
fn t06_deactivate_while_alt_held() {
    let _on = access_key::override_supported(true);
    let mut s = open_docx_with_caret("t06");
    s.type_text("ok");

    // User presses Alt to start Alt+Tab away.
    s.modifiers_changed(alt());
    assert!(s.with(|e, _| e.bar_keys.alt_held), "T06 Alt down while active underlines bar");
    // Window deactivates while Alt is still down -> must clear alt_held immediately.
    s.simulate_window_active(false);
    assert_bar_clear(&mut s, "T06 immediately after deactivation");

    // User clicks back into the window with Alt no longer held (`WM_ACTIVATE(WA_CLICKACTIVE)` sends alt=false).
    s.modifiers_changed(Modifiers::default());
    s.simulate_window_active(true);
    assert_bar_clear(&mut s, "T06 after mouse click return");
    s.type_text("!");
    assert!(doc_text(&mut s).contains("ok!"), "T06 typing enters document after mouse return");
}

/// T07: Two consecutive Alt+Tab leave+return roundtrips on XLSX stay in canvas and accept typing.
fn t07_repeated_alt_tab_roundtrips() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    s.click_cell("C3");
    s.type_text("r");

    for round in 1..=2 {
        s.modifiers_changed(alt());
        alt_tab_return(&mut s);
        assert_bar_clear(&mut s, &format!("T07 round {round}"));
        s.type_text(&round.to_string());
    }
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("r12"), "T07 both roundtrips keep cell typing");
}

/// T08: Deactivating while already in menu bar focus mode (`Alt` alone -> `focus == Some(0)`) clears bar focus on return.
fn t08_deactivate_from_bar_mode() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);

    // Enter menu bar mode via normal Alt tap.
    s.modifiers_changed(alt());
    s.modifiers_changed(Modifiers::default());
    assert!(s.with(|e, _| e.bar_keys.focus.is_some()), "T08 setup: menu bar focused");

    // Alt+Tab away and back -> bar focus must be cleared.
    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T08 after Alt+Tab return from bar mode");
}

/// T09: Modal dialog open -> Alt+Tab away and back keeps dialog open without entering menu bar mode or leaving alt_held.
fn t09_dialog_open_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    s.update(|e, w, cx| e.open_page_setup_panel(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_modal()), "T09 setup: page setup dialog open");

    alt_tab_return(&mut s);
    assert!(s.with(|e, _| e.dialog_is_modal()), "T09 dialog stays open across Alt+Tab");
    assert_bar_clear(&mut s, "T09 dialog open after Alt+Tab");
}

/// T10: Menu bar dropdown open (File menu) -> Alt+Tab away and back closes the dropdown without leaving bar focus stuck.
fn t10_menu_open_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);
    s.click_cell("B2");

    // Open File menu via Alt+F.
    s.modifiers_changed(alt());
    s.key_stroke(Keystroke { modifiers: alt(), key: "f".into(), key_char: Some("f".into()) });
    s.modifiers_changed(Modifiers::default());
    assert!(s.with(|e, _| e.open_menu.is_some()), "T10 setup: File menu open");

    alt_tab_return(&mut s);
    assert!(s.with(|e, _| e.open_menu.is_none()), "T10 menu dropdown closes on Alt+Tab away");
    assert_bar_clear(&mut s, "T10 after Alt+Tab return from open menu");
    s.type_text("m");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("m"), "T10 typing resumes in sheet");
}

/// T11: Immediately after Alt+Tab return is suppressed, a deliberate standalone Alt press+release enters bar mode and Esc/Alt exits it.
fn t11_normal_alt_alone_after_return() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1400.0, 800.0);
    s.simulate_window_active(true);

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T11 immediately after Alt+Tab");

    // Deliberate standalone Alt tap on active window must still enter bar mode (one-shot suppression).
    s.modifiers_changed(alt());
    assert!(s.with(|e, _| e.bar_keys.alt_held), "T11 fresh Alt down underlines bar");
    s.modifiers_changed(Modifiers::default());
    assert!(s.with(|e, _| e.bar_keys.focus.is_some()), "T11 fresh Alt release enters menu bar mode");

    // Second Alt tap leaves bar mode.
    s.modifiers_changed(alt());
    s.modifiers_changed(Modifiers::default());
    assert_bar_clear(&mut s, "T11 second Alt tap leaves bar mode");

    // Esc also leaves bar mode.
    s.modifiers_changed(alt());
    s.modifiers_changed(Modifiers::default());
    assert!(s.with(|e, _| e.bar_keys.focus.is_some()));
    s.key("escape");
    assert_bar_clear(&mut s, "T11 Esc leaves bar mode");
}

/// T12: IME composition active when Alt+Tab away and back occurs -> menu bar does not steal focus and editing continues cleanly.
fn t12_ime_composition_alt_tab_return() {
    let _on = access_key::override_supported(true);
    let mut s = open_docx_with_caret("t12");
    s.type_text("pre");
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, "かな", Some(0..0), w, cx)); // i18n-ok: IME composition fixture
    s.settle();

    alt_tab_return(&mut s);
    assert_bar_clear(&mut s, "T12 IME composition after Alt+Tab");
    s.type_text("post");
    let body = doc_text(&mut s);
    assert!(body.contains("post"), "T12 typing after Alt+Tab enters document cleanly, got {body}");
}
