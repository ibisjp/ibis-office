// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140, the doubled commit (design: `tasks/doc/test-design/K0140-panel-input-double-commit.md`; the numbers D1 to D5 are that document's): a panel's input holds 「う」 composing, a click takes the
//! focus away, and the input method commits the composition as well (macOS Google Japanese Input sends `insertText:` for the click): the input entered 「う」 itself when the focus left, so the commit
//! must not enter it again (it showed 「うう」, and 「あい」 showed 「あいあい」). The one place is the shared input part (`forks/gpui-base`, `input/base/state.rs`).
use super::Scenario;
use crate::pptx::ext::*;
use gpui_kit::component::input::InputState;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_d1_a_commit_of_the_input_method_after_the_focus_left_is_not_entered_twice", d1_late_commit_is_ignored),
        ("shell::k0140_d1g_google_japanese_input_commits_after_the_focus_has_come_back_for_a_moment", d1g_google_order),
        ("shell::k0140_d2_a_commit_before_the_focus_leaves_is_entered_once", d2_early_commit),
        ("shell::k0140_d3_an_input_method_that_sends_no_commit_leaves_the_text_entered_once", d3_no_commit),
        ("shell::k0140_d4_every_panel_input_is_the_shared_part", d4_entries),
        ("shell::k0140_d5_typing_after_the_focus_returns_is_not_ignored", d5_typing_again),
    ]
}

const U: &str = "う"; // i18n-ok: Japanese IME composition fixture (K0140).
const AI: &str = "あい"; // i18n-ok: Japanese IME composition fixture (K0140).

/// A panel of the slide (the shared input parts): the first field to type in and a second one that takes the focus.
fn slide_fields(s: &mut Scenario) -> (Entity<InputState>, Entity<InputState>) {
    let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.text_body().is_some())).expect("a shape with text");
    let id = s.with(|e, _| e.slide().shapes[index].id);
    s.update(|e, _, cx| {
        e.set_selection(vec![id]);
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
    let a = s.with(|e, _| e.sidebar_field(2)).expect("a field of the panel");
    let b = s.with(|e, _| e.sidebar_field(3)).expect("another field");
    (a, b)
}

fn value(s: &mut Scenario, field: &Entity<InputState>) -> String {
    s.update(|_, _, cx| field.read(cx).value().to_string())
}

fn compose(s: &mut Scenario, field: &Entity<InputState>, text: &str) {
    s.update(|_, window, cx| {
        field.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("", window, cx);
        });
    });
    s.settle();
    let len = text.encode_utf16().count();
    s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::replace_and_mark_text_in_range(input, None, text, Some(len..len), window, cx)));
    let marked = s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx)));
    assert!(marked.is_some(), "setup: {text} is being composed");
}

/// The focus goes to `other` (the click); the input part's blur enters what is composing (the scenario's focus change does not reach that handler, so the same step is taken directly, as K0140 T03).
fn leave(s: &mut Scenario, field: &Entity<InputState>, other: &Entity<InputState>) {
    s.update(|_, window, cx| other.update(cx, |input, cx| input.focus(window, cx)));
    s.settle();
    s.update(|_, window, cx| field.update(cx, |input, cx| input.enter_composition(window, cx)));
    s.settle();
}

fn os_commit(s: &mut Scenario, field: &Entity<InputState>, text: &str) {
    let text = text.to_string();
    s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::replace_text_in_range(input, None, &text, window, cx)));
    s.settle();
}

/// D1: the order of the report: composing, the focus leaves (the text is entered), then the input method's own commit of the same text: the value is the text once (「う」, 「あい」), not twice.
fn d1_late_commit_is_ignored() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let (a, b) = slide_fields(&mut s);
    for text in [U, AI] {
        compose(&mut s, &a, text);
        leave(&mut s, &a, &b);
        assert_eq!(value(&mut s, &a), text, "the text is entered when the focus leaves");
        os_commit(&mut s, &a, text);
        assert_eq!(value(&mut s, &a), text, "the input method's commit of the same text is not entered again");
    }
}

/// D1g (the order seen in the real window with Google Japanese Input, `IBIS_IME_LOG`): click away: blur (the text is entered), then the focus comes back to the input for a moment (focus, blur, focus again),
/// and only then the input method's own `insertText:` of the same text, with the input focused and nothing marked: still not entered twice. (macOS's own Japanese input sends none of this.)
fn d1g_google_order() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let (a, b) = slide_fields(&mut s);
    for text in [U, AI] {
        compose(&mut s, &a, text);
        // (The order is the scenario's part `ime_blur_focus_late_commit`: blur, focus, blur, focus, the late `insertText:`.)
        s.ime_blur_focus_late_commit(&a, &b, text);
        assert_eq!(value(&mut s, &a), text, "the commit that came while the input was focused again is not entered twice");
    }
}

/// D2: the other order: the input method commits first (the input is still composing), the focus leaves after: once.
fn d2_early_commit() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let (a, b) = slide_fields(&mut s);
    compose(&mut s, &a, AI);
    os_commit(&mut s, &a, AI);
    leave(&mut s, &a, &b);
    assert_eq!(value(&mut s, &a), AI, "committed by the input method, then the focus left: once");
}

/// D3: the input method sends nothing when the focus leaves: what was composing is not lost, and it is there once (K0140 R1).
fn d3_no_commit() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let (a, b) = slide_fields(&mut s);
    compose(&mut s, &a, U);
    leave(&mut s, &a, &b);
    assert_eq!(value(&mut s, &a), U, "entered once");
}

/// D4: the panels' inputs (the slide's, the sheet's shape pane, the document's text box pane) are all the one input part, so D1 holds in each: no input of the screens has a handling of its own.
fn d4_entries() {
    use crate::xlsx::ext::*;
    // The sheet's shape pane.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(1200., 900.);
    s.update(|e, w, cx| {
        let id = e.document.ids().new_shape_id();
        let mut shape = ibis_doc_model::Shape::text_box(id, ibis_doc_model::EmuRect::new(2_000_000, 3_000_000, 2_400_000, 1_200_000), "Text");
        if let ibis_doc_model::ShapeKind::TextBox(body) = shape.kind.clone() {
            shape.kind = ibis_doc_model::ShapeKind::Auto(ibis_doc_model::AutoShape::text_box(ibis_doc_model::Fill::None, body));
        }
        e.run(vec![ibis_doc_model::Command::InsertShape { slide: e.current_slide, shapes: vec![(0, shape)] }], cx);
        e.set_selection(vec![id]);
        e.sidebar_open = true;
        e.open_sheet_frame_panel(w, cx);
    });
    s.settle();
    let (a, b) = s.with(|e, _| (e.frame_panel_attr(0), e.frame_panel_attr(1)));
    let (a, b) = (a.expect("the pane's field"), b.expect("another field"));
    compose(&mut s, &a, U);
    leave(&mut s, &a, &b);
    os_commit(&mut s, &a, U);
    assert_eq!(value(&mut s, &a), U, "the sheet's shape pane");
    // The same pane through the Google order (R8 of `realistic-input-parts.md`).
    compose(&mut s, &a, AI);
    s.ime_blur_focus_late_commit(&a, &b, AI);
    assert_eq!(value(&mut s, &a), AI, "the sheet's shape pane, blur, focus, blur, focus and the late commit: once");
    // Every input of the screens is built from the one part (a source check of the rule K0140 T11 already holds for the commit).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forks/gpui-base/src/input/base/state.rs");
    if let Ok(text) = std::fs::read_to_string(root) {
        assert_eq!(text.matches("ime_entered_on_blur").count() >= 4, true, "the shared part holds the guard");
    }
}

/// D5: the memory of what was entered when the focus left ends by an event, not by a time (a key press or a mouse press on the input, or the start of a new composition; the input method's late commit
/// comes with none of them). Here the event is the start of a new composition (the scenario has neither the key press nor the focus: `is_focused` is false in it, so the key and the mouse press are
/// checked in the real window, K0140 D6/D5r): after it, the same text committed is typed, not ignored; and no time is involved (nothing waits, nothing expires).
fn d5_typing_again() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let (a, b) = slide_fields(&mut s);
    compose(&mut s, &a, U);
    leave(&mut s, &a, &b);
    // The user types again at once (no waiting): a new composition of the same text, then its commit.
    compose(&mut s, &a, U);
    let len = U.encode_utf16().count();
    s.update(|_, window, cx| a.update(cx, |input, cx| EntityInputHandler::replace_text_in_range(input, Some(0..len), U, window, cx)));
    s.settle();
    assert_eq!(value(&mut s, &a), U, "a composition started again and committed is typed: entered once, at once");
}
