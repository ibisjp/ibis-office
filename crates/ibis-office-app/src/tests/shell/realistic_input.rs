// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: the scenarios here take a finger for granted (no hover before a press).
//! `tasks/doc/test-design/realistic-input-parts.md`: R2 (`tap` is a press and a release, `click` moves first), and the places that took the hover for the way in (R10 a menu name, R11 the arrow of a cut menu,
//! R12 the line-style list) work with a finger's tap. (R13 the clip bar of a slide and R14 the card of a note are the pptx's and the xlsx's scenarios.)
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::scenario::{button_probe as buttons, Scenario};
use gpui_kit::{point, px, PlatformInput};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::realistic_input_r2_tap_is_a_press_and_a_release_and_click_moves_first", r2_tap_and_click),
        ("shell::realistic_input_r10_a_tap_on_another_menu_name_opens_that_menu", r10_menu_name),
        ("shell::realistic_input_r11_a_tap_on_the_arrow_of_a_cut_menu_scrolls_it", r11_menu_arrow),
        ("shell::realistic_input_r12_a_tap_on_a_line_style_chooses_it", r12_line_style),
    ]
}

const DOCX: &str = "test/editing/docx-report.docx";

fn centre(id: &str) -> (f32, f32) {
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("no {id}: {:?}", buttons::all()));
    (f32::from(b.center().x), f32::from(b.center().y))
}

/// R2: a finger's tap is the press and the release and nothing before them; the pointer's click is the move, the press and the release.
fn r2_tap_and_click() {
    let at = point(px(10.), px(20.));
    let kinds = |events: Vec<PlatformInput>| events.iter().map(|e| match e {
        PlatformInput::MouseMove(_) => "move",
        PlatformInput::MouseDown(_) => "down",
        PlatformInput::MouseUp(_) => "up",
        _ => "other",
    }).collect::<Vec<_>>();
    assert_eq!(kinds(Scenario::tap_events(at)), ["down", "up"], "a tap: no move (no hover) before the press");
    assert_eq!(kinds(Scenario::click_events(at)), ["move", "down", "up"], "a click: the pointer moves there first");
}

fn open_menu_index(s: &mut Scenario) -> Option<usize> {
    s.with(|e, _| e.open_menu.as_ref().map(|m| m.index()))
}

/// R10: a press outside an open popup only closes it (`popup_guard`, the same for every popup), so with a menu open a finger's tap on another menu's name closes the menu, and the next tap opens that one (the pointer's
/// hover over a name opens it at once, as before).
fn r10_menu_name() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(DOCX);
    s.size(1200., 900.);
    s.tap(centre("menu-button-menu.file"));
    s.settle();
    let first = open_menu_index(&mut s).expect("the tap on 'file' opens its menu");
    s.tap(centre("menu-button-menu.edit"));
    s.settle();
    assert_eq!(open_menu_index(&mut s), None, "the press outside the open menu only closes it");
    s.tap(centre("menu-button-menu.edit"));
    s.settle();
    let second = open_menu_index(&mut s);
    assert!(second.is_some_and(|ix| ix != first), "the next tap on the name opens that menu ({first} then {second:?})");
    // The pointer's way: the hover over a third name opens it.
    s.hover(centre("menu-button-menu.insert"));
    let third = open_menu_index(&mut s);
    assert!(third.is_some_and(|ix| Some(ix) != second), "the hover over a name opens that menu ({second:?} then {third:?})");
}

/// R11: a menu cut by a short window has an arrow at its foot; a tap on it scrolls the menu by a line (the hover scrolls it for the pointer, a finger has none).
fn r11_menu_arrow() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(DOCX);
    s.size(1200., 320.);
    s.tap(centre("menu-button-menu.insert"));
    s.settle();
    assert!(buttons::bounds("menu-scroll-down").is_some(), "the insert menu is cut at 320 high: {:?}", buttons::all());
    let start = |s: &mut Scenario| s.with(|e, _| e.open_menu.as_ref().map(|m| m.start()));
    let before = start(&mut s).expect("the menu is open");
    s.tap(centre("menu-scroll-down"));
    s.settle();
    let after = start(&mut s).expect("the menu is still open");
    assert!(after > before, "a tap on the arrow scrolls the menu down ({before} then {after})");
}

/// R12: the line-style list of the text box's pane: a tap on an option chooses it, and no hover colour stays.
fn r12_line_style() {
    use crate::shell::shape_format_pane::DASHES;
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(DOCX);
    s.size(1200., 900.);
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    s.update(|e, _, cx| {
        if let Some(st) = e.doc_state_mut().and_then(|d| d.text_box.as_mut()) {
            st.dash_ui.open = true;
        }
        cx.notify();
    });
    s.settle();
    let id = "docx-shape-format-dash-line-dash-opt-2";
    s.tap(centre(id));
    s.settle();
    let (dash, open, hovered) = s.with(|e, _| {
        let st = e.doc_state().and_then(|d| d.text_box.as_ref()).expect("the pane");
        (e.text_box_at_caret().map(|t| t.dash), st.dash_ui.open, st.dash_ui.hovered)
    });
    assert_eq!(dash, Some(DASHES[2]), "the tapped option is applied");
    assert!(!open, "the list closed");
    assert_eq!(hovered, None, "no hover colour is left behind");
}
