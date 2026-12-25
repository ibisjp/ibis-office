// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140 T20 (design: `tasks/doc/test-design/K0140-ime-commit-on-focus.md`): the rectangle every input gives the input method for the text it is composing (where the candidate window opens) is at the
//! input: inside the window, not at its top-left corner, and at the box or the caret being typed into, for the very first character and before anything is painted (on a Mac, the candidates opened at
//! the top left of the screen when "a" was typed into a text box just made).
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::format::with_format;
use crate::shell::scenario::Scenario;
use gpui_kit::EntityInputHandler as _;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_t20_candidate_rect_docx_body", docx_body),
        ("shell::k0140_t20_candidate_rect_docx_new_text_box", docx_new_box),
        ("shell::k0140_t20_candidate_rect_docx_existing_text_box", docx_existing_box),
        ("shell::k0140_t20_candidate_rect_xlsx_new_text_box", xlsx_new_box),
        ("shell::k0140_t20_candidate_rect_pptx_new_text_box", pptx_new_box),
        ("shell::k0140_t20_candidate_rect_panel_field_of_every_screen", panel_fields),
        ("shell::k0140_t23_candidate_rect_follows_the_wrap_and_the_window", follows),
    ]
}

const A: &str = "\u{3042}"; // i18n-ok: Japanese IME composition fixture ("a").

/// The first character asked at once, as the platform does (no paint between the mark and the question), then again after a paint. Each rectangle is where the input is.
fn check(s: &mut Scenario, what: &str, region: Option<(f32, f32, f32, f32)>) {
    // (R5/R6 of `realistic-input-parts.md`: the question right after the mark is the scenario's `ime_ask_before_paint`; the one after the paint asks the same character again.)
    let mut answers = Vec::new();
    for (first, when) in [(true, "at once"), (false, "after the paint")] {
        let r = if first {
            s.ime_ask_before_paint(A)
        } else {
            s.settle();
            s.update(|e, w, cx| with_format!(e, bounds_for_range(e, 0..1, Default::default(), w, cx)))
        }
        .unwrap_or_else(|| panic!("{what}: the input gives no rectangle"));
        let (x, y) = (f32::from(r.origin.x), f32::from(r.origin.y));
        assert!(x.is_finite() && y.is_finite(), "{what} {when}: {r:?}");
        assert!(x >= 0.0 && y >= 0.0 && x <= 1200.0 && y <= 720.0, "{what} {when}: outside the window: {r:?}");
        assert!(x > 30.0 || y > 30.0, "{what} {when}: at the window's top-left corner: {r:?}");
        if let Some((rx, ry, rw, rh)) = region {
            let slack = 40.0;
            assert!(x >= rx - slack && x <= rx + rw + slack && y >= ry - slack && y <= ry + rh + slack, "{what} {when}: {r:?} is not at the input {:?}", (rx, ry, rw, rh));
        }
        answers.push((x, y));
    }
    // R6: the answer before anything is painted is the character's own place, the one the painted text gives (D8: a box's top-left corner stood for it, a line above the text).
    let ((x0, y0), (x1, y1)) = (answers[0], answers[1]);
    assert!((x0 - x1).abs() <= 3.0 && (y0 - y1).abs() <= 3.0, "{what}: before the paint ({x0}, {y0}) is not where the painted text gives ({x1}, {y1})");
}

fn docx_body() {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s.settle();
    let caret = s.with(|e, _| e.caret_bounds()).map(|b| (f32::from(b.origin.x), f32::from(b.origin.y), 4.0, 30.0));
    check(&mut s, "the document's body", caret);
}

fn docx_new_box() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    // The text box of a document is a cross armed by the menu and placed by a click (K0142), and is edited when placed.
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "the text box just made is edited");
    let rect = crate::scenario_list::scenario_fix::docx_box_win_rect(&mut s);
    check(&mut s, "a text box of a document just made", Some(rect));
}

fn docx_existing_box() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    // Leave the box (Esc keeps it selected), then go into it again with a double click: an existing box.
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_none())), "left the text box");
    let rect = crate::scenario_list::scenario_fix::docx_box_win_rect(&mut s);
    s.double_click((rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "entered the text box");
    check(&mut s, "an existing text box of a document", Some(rect));
}

fn xlsx_new_box() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    let at = s.with(|e, _| e.slide().shapes.len() - 1);
    let (cx, cy) = s.shape_position(at);
    check(&mut s, "a text box of a sheet just made", Some((cx - 150.0, cy - 80.0, 300.0, 160.0)));
}

fn pptx_new_box() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.menu("pptx.new-slide");
    s.settle();
    s.menu("insert.text-box");
    s.settle();
    let at = s.with(|e, _| {
        let l = e.slide_layout().unwrap();
        (f32::from(l.origin.x) + 150.0, f32::from(l.origin.y) + 150.0)
    });
    s.drag(at, (at.0 + 220.0, at.1 + 90.0));
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "the new text box is edited");
    check(&mut s, "a text box of a slide just made", Some((at.0, at.1, 220.0, 90.0)));
}

/// The sidebar's zoom field (the shared input component every panel, toolbar, dialog, search and AI field is) of each screen, focused: its rectangle for the first letter is where the field is.
fn panel_fields() {
    for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let mut s = Scenario::new_document(kind);
        s.settle();
        s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
        s.settle();
        let (rect, field) = s.update(|e, w, cx| {
            let input = e.zoom_dialog_input.clone();
            input.update(cx, |st, cx| {
                st.replace_and_mark_text_in_range(None, A, Some(1..1), w, cx);
                let field = st.text_bounds().expect("the field has been painted");
                (st.bounds_for_range(0..1, field, w, cx), field)
            })
        });
        let r = rect.unwrap_or_else(|| panic!("{kind:?}: the field gives no rectangle"));
        let (x, y) = (f32::from(r.origin.x), f32::from(r.origin.y));
        assert!(x > 30.0 || y > 30.0, "{kind:?}: at the window's top-left corner: {r:?}");
        let slack = 40.0;
        let (fx, fy, fw, fh) = (f32::from(field.origin.x), f32::from(field.origin.y), f32::from(field.size.width), f32::from(field.size.height));
        assert!(x >= fx - slack && x <= fx + fw + slack && y >= fy - slack && y <= fy + fh + slack, "{kind:?}: {r:?} is not at the field {field:?}");
    }
}

/// T23: the rectangle is that of the last character of the text composed, and follows the window's width and the scrolling (the wrap of the last line is `issue121_ime`'s).
fn follows() {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s.settle();
    let n = 80;
    let long: String = A.repeat(n);
    s.update(|e, w, cx| with_format!(e, replace_and_mark_text_in_range(e, None, &long, Some(n..n), w, cx)));
    s.settle();
    let at = |s: &mut Scenario, i: usize| s.update(|e, w, cx| with_format!(e, bounds_for_range(e, i..i + 1, Default::default(), w, cx))).expect("a rectangle");
    let (first, last) = (at(&mut s, 0), at(&mut s, n - 1));
    assert!(last.origin.x > first.origin.x || last.origin.y > first.origin.y, "the last character is after the first: {first:?} {last:?}");
    // The page is centred in the window: a narrower window moves the rectangle sideways; scrolling moves it up the screen by what the page moved. (The page is 794 px wide at
    // 100 %, 96 px/in, #431: both windows have room round it, or the page is put at the window's edge.)
    s.size(1600.0, 720.0);
    s.settle();
    let x_wide = f32::from(at(&mut s, n - 1).origin.x);
    s.size(1200.0, 720.0);
    s.settle();
    let x_narrow = f32::from(at(&mut s, n - 1).origin.x);
    assert!((x_wide - x_narrow).abs() > 20.0, "the rectangle follows the window's width: {x_wide} then {x_narrow}");
    let y_before = f32::from(at(&mut s, n - 1).origin.y);
    let page_before = s.with(|e, _| f32::from(e.page_origin(0).unwrap().0.y));
    s.wheel((450.0, 400.0), -150.0);
    s.settle();
    let page_after = s.with(|e, _| f32::from(e.page_origin(0).unwrap().0.y));
    let y_after = f32::from(at(&mut s, n - 1).origin.y);
    assert!((page_after - page_before).abs() > 10.0, "the page scrolled ({page_before} then {page_after})");
    assert!(((y_after - y_before) - (page_after - page_before)).abs() < 1.0, "the rectangle moved with the page: {y_before} then {y_after} for the page's {page_before} then {page_after}");
}
