// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0375: on a phone held sideways the soft keyboard leaves the document a height of 0 (test design: `tasks/doc/test-design/K0375-K0377-android.md`; V01... are its numbers). While text is
//! typed there, the menu bar and the toolbar may go (the user's decision). The keyboard is put up the way the platform does (`BaseEditor::soft_keyboard`).
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe};
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0375_v01_what_is_typed_into_is_seen_on_a_phone_held_sideways", v01_seen as fn()),
        ("shell::k0375_v01b_typing_in_a_line_higher_than_the_view_does_not_move_the_page", v01b_steady),
        ("shell::k0375_v02_the_bars_come_back_when_the_keyboard_goes", v02_back),
        ("shell::k0375_v03_the_bars_stay_where_there_is_room", v03_room),
        ("shell::k0375_v04_a_floating_or_a_hardware_keyboard_hides_nothing", v04_no_room_taken),
        ("shell::k0375_v05_turning_the_phone_while_typing", v05_turned),
        ("shell::k0375_v06_the_text_being_typed_is_kept", v06_kept),
    ]
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];
/// Phones held sideways, in points, and their keyboard's height: the 360 pt high Android phone, a taller one, an iPhone.
const SIDEWAYS: [(f32, f32, f32); 3] = [(800., 360., 210.), (915., 412., 230.), (844., 390., 209.)];
/// The least height left for the document: a line of text and its room, the size of what a finger presses (iOS's 44 pt).
const LEAST: f32 = 44.;

fn docked(height: f32) -> SoftKeyboard {
    SoftKeyboard { height, kind: KeyboardKind::Docked, duration: 0.25 }
}

fn phone(path: &str, w: f32, h: f32) -> Scenario {
    let mut s = Scenario::open(path);
    s.size(w, h);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

fn keyboard(s: &mut Scenario, k: SoftKeyboard) {
    s.update(move |e, _, cx| {
        e.soft_keyboard = k;
        cx.notify();
    });
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// Typing begins as the user begins it: in the first paragraph, in B3, in the first shape with text.
fn begin(s: &mut Scenario, path: &str) {
    if path.ends_with("docx") {
        let (id, _) = s.paragraph(0);
        s.click_text(ibis_doc_model::FlowPos::new(id, 0));
    } else if path.ends_with("xlsx") {
        s.click_cell("B3");
    } else {
        s.double_click_shape(0);
    }
    s.type_text("q");
    s.settle();
    let editing = s.update(|e, w, cx| crate::shell::format::with_format!(e, selected_text_range(e, false, w, cx)).is_some());
    assert!(editing, "{path}: setup, something is typed into");
}

fn body(s: &mut Scenario) -> Bounds<Pixels> {
    s.with(|e, _| e.workspace_bounds).expect("the document is laid out")
}

/// The box of the last character typed. In the document, where the letter itself is drawn (the caret there is as high as its line, which a title's room above and below makes higher than what is
/// left of the screen).
fn typed(s: &mut Scenario, path: &str) -> Bounds<Pixels> {
    if path.ends_with("docx") {
        let (id, text) = s.paragraph(0);
        assert!(text.starts_with("qw") && text.matches('w').count() == 1, "{path}: setup, {text}");
        let caret = s.with(|e, _| e.text_selection()).expect("a caret").1;
        assert_eq!((caret.para, caret.offset), (id, 2), "{path}: setup, the caret is after the letter");
        // The first w of the page is the title's.
        return s.drawn_letters(0, 'w').into_iter().min_by(|a, b| a.top().partial_cmp(&b.top()).expect("a place")).expect("the letter is drawn");
    }
    s.update(|e, w, cx| {
        let at = crate::shell::format::with_format!(e, selected_text_range(e, false, w, cx)).expect("a caret").range.end;
        crate::shell::format::with_format!(e, bounds_for_range(e, at.saturating_sub(1)..at.max(1), Default::default(), w, cx))
    })
    .expect("the character is laid out")
}

/// What is drawn now of the bars: a button of the menu bar, and one of the toolbar (the probes of this frame only).
fn bars(s: &mut Scenario) -> (Option<Bounds<Pixels>>, bool) {
    let _probe = button_probe::Probe::new();
    button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let menu = button_probe::bounds("menu-button-menu.edit");
    let toolbar = button_probe::all().iter().any(|id| id.contains("undo") || id.contains("save"));
    (menu, toolbar)
}

/// V01: in the three screens and on the three phones, with the keyboard up: at least a line's height is left, and the character just typed is whole in it, above the keyboard and its row.
fn v01_seen() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let mut bad = Vec::new();
    for file in FILES {
        for (w, h, k) in SIDEWAYS {
            let mut s = phone(file, w, h);
            begin(&mut s, file);
            keyboard(&mut s, docked(k));
            s.type_text("w");
            s.settle();
            let (v, c) = (body(&mut s), typed(&mut s, file));
            let height = f32::from(v.size.height);
            if height < LEAST {
                bad.push(format!("{file} {w}x{h}: {height} pt are left for the document"));
            }
            let limit = v.bottom().min(px(h - k - crate::shell::keyboard_toolbar::keyboard_toolbar_height()));
            if c.top() < v.top() - px(0.5) || c.bottom() > limit + px(0.5) || c.left() < v.left() - px(0.5) || c.right() > v.right() + px(0.5) {
                bad.push(format!("{file} {w}x{h}: the character {c:?} is not whole in {v:?} above {limit:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// V01b: typing on in a line higher than what is left of the screen (the title) does not move the page to and fro, and the letter typed stays in view.
fn v01b_steady() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let file = FILES[0];
    let (w, h, k) = SIDEWAYS[0];
    let mut s = phone(file, w, h);
    begin(&mut s, file);
    keyboard(&mut s, docked(k));
    s.type_text("w");
    s.settle();
    let first = typed(&mut s, file);
    let line = s.update(|e, _, _| {
        let caret = e.text_selection().expect("a caret").1;
        let lines = e.flow_lines();
        e.caret_box(&lines, caret).expect("the caret is laid out").3 * e.page_origin(0).expect("the page is placed").1
    });
    let v = body(&mut s);
    assert!(line > f32::from(v.size.height), "setup: the line ({line} px) is higher than the view {v:?}");
    let mut tops = vec![f32::from(first.top())];
    for _ in 0..4 {
        s.type_text("a");
        s.settle();
        let c = s.drawn_letters(0, 'w').into_iter().min_by(|a, b| a.top().partial_cmp(&b.top()).expect("a place")).expect("the letter is drawn");
        assert!(c.top() >= v.top() - px(0.5) && c.bottom() <= v.bottom() + px(0.5), "the letter {c:?} is not whole in {v:?}");
        tops.push(f32::from(c.top()));
    }
    assert!(tops.windows(2).all(|t| (t[0] - t[1]).abs() < 0.5), "the page moves at each letter: {tops:?}");
}

/// V02: the keyboard put away by its ⌄ and by the system: the menu bar, the toolbar and the document are where they were.
fn v02_back() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for file in FILES {
        for by_button in [true, false] {
            let mut s = phone(file, 800., 360.);
            begin(&mut s, file);
            let (before, there) = (bars(&mut s), body(&mut s));
            assert!(before.0.is_some() && before.1, "{file}: the bars are there before ({before:?})");
            keyboard(&mut s, docked(210.));
            assert!(f32::from(body(&mut s).size.height) >= LEAST, "{file}: the document has room while typing");
            if by_button {
                s.update(|e, w, cx| e.hide_soft_keyboard(w, cx));
                s.settle();
            } else {
                keyboard(&mut s, SoftKeyboard::HIDDEN);
            }
            assert_eq!(bars(&mut s), before, "{file} (by the button: {by_button}): the bars are back");
            assert_eq!(body(&mut s), there, "{file} (by the button: {by_button}): the document has its room back");
        }
    }
}

/// V03: a tablet held sideways has room: its bars stay while typing.
fn v03_room() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for file in FILES {
        let mut s = phone(file, 1180., 820.);
        begin(&mut s, file);
        let before = bars(&mut s);
        keyboard(&mut s, docked(400.));
        assert_eq!(bars(&mut s), before, "{file}: a tablet's bars stay");
        assert!(before.0.is_some() && before.1, "{file}: {before:?}");
    }
}

/// V04: a keyboard that takes no room (floating, or a real one) hides no bar, held sideways too.
fn v04_no_room_taken() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for file in FILES {
        for kind in [KeyboardKind::Floating, KeyboardKind::Hardware] {
            let mut s = phone(file, 800., 360.);
            begin(&mut s, file);
            let before = bars(&mut s);
            keyboard(&mut s, SoftKeyboard { height: 0., kind, duration: 0.25 });
            assert_eq!(bars(&mut s), before, "{file} {kind:?}");
            assert!(before.0.is_some(), "{file}: {before:?}");
        }
    }
}

/// V05: upright, sideways and upright again with the keyboard up: what is typed is seen each time, and upright is as it was.
fn v05_turned() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for file in FILES {
        let mut s = phone(file, 360., 800.);
        begin(&mut s, file);
        keyboard(&mut s, docked(300.));
        let upright = (bars(&mut s), body(&mut s).size);
        s.size(800., 360.);
        keyboard(&mut s, docked(210.));
        assert!(f32::from(body(&mut s).size.height) >= LEAST, "{file}: sideways {:?}", body(&mut s));
        s.size(360., 800.);
        keyboard(&mut s, docked(300.));
        assert_eq!((bars(&mut s), body(&mut s).size), upright, "{file}: upright again");
    }
}

/// V06: the bars going and coming back end nothing: typing goes on after the text typed before.
fn v06_kept() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for file in FILES {
        let mut s = phone(file, 800., 360.);
        begin(&mut s, file);
        keyboard(&mut s, docked(210.));
        assert!(f32::from(body(&mut s).size.height) >= LEAST, "{file}: the document has room while typing");
        s.type_text("w");
        keyboard(&mut s, SoftKeyboard::HIDDEN);
        s.type_text("e");
        s.settle();
        let text = if file.ends_with("docx") {
            s.paragraph(0).1
        } else if file.ends_with("xlsx") {
            s.key("enter");
            s.shown("B3")
        } else {
            format!("{:?}", s.with(|e, _| e.document.presentation().clone()))
        };
        assert!(text.contains("qwe"), "{file}: {}", text.chars().take(200).collect::<String>());
    }
}
