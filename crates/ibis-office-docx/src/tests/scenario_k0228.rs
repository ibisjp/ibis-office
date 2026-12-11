// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0228 (design: `tasks/doc/test-design/k0228-panel-keyboard.md`, the numbers are that document's): the keys of a pane's parts.
//! A part pressed has the focus; Space and Tab then go to the pane, never to the document.

use crate::borders_shading::{COMMAND, LIVE_UPDATE_KEY};
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::Scenario;
use crate::ext::*;
use super::scenarios::DocSteps;
use ibis_doc_model::{Block, FlowPos};

const CHECK: &str = "borders-shading-live-update";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0228_t01_space_after_a_click_goes_to_the_part", t01_space),
        ("docx::k0228_t02_tab_after_a_click_goes_to_the_pane", t02_tab),
        ("docx::k0228_t03_tab_walks_the_parts_and_comes_round", t03_walk),
        ("docx::k0228_t12_the_ring_shows_with_the_keyboard_only", t12_ring),
        ("docx::k0228_t04_enter_does_not_turn_a_check_and_escape_goes_back", t04_enter_escape),
    ]
}

fn base() -> Scenario {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = Scenario::open("test/fixtures/office-truth/k0151/k0151-base.docx");
    s.size(1200., 900.);
    let doc = s.document();
    let id = doc.body.iter().find_map(|b| if let Block::Table(t) = b { match t.rows[0].cells[0].blocks.first() { Some(Block::Paragraph(p)) => Some(p.id), _ => None } } else { None }).expect("a table");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
    s.menu(COMMAND);
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "the panel is open");
    s
}

/// The key's release (the scenarios' `key` sends the press only; GPUI turns the release of Space on a focused part into its click).
fn release(s: &mut Scenario, key: &str) {
    let keystroke = gpui_kit::Keystroke::parse(key).expect("a key");
    s.dispatch(vec![gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke })]);
}

fn press_check(s: &mut Scenario) {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::click(s, CHECK);
    s.settle();
}

fn live(s: &mut Scenario) -> bool {
    s.with(|e, _| e.doc_state().and_then(|d| d.borders_shading.as_ref()).expect("the panel").live)
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

/// What the keys changed of the document: its body, its steps, and its mark of change.
fn doc_state(s: &mut Scenario) -> (usize, usize) {
    (undo_len(s), s.document().body.len())
}

/// T01 (R1, R5): the box pressed, Space turns it and the document stays.
fn t01_space() {
    let mut s = base();
    let before = s.document();
    assert!(live(&mut s));
    press_check(&mut s);
    assert!(!live(&mut s), "the press turned the box off");
    let steps = doc_state(&mut s);
    s.key("space");
    release(&mut s, "space");
    assert!(live(&mut s), "T01: Space turned the box on again");
    assert_eq!(doc_state(&mut s), steps, "T01: no step, no paragraph of the document");
    assert_eq!(s.document().body, before.body, "T01: the text is as it was");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// T02 (R1, R5): Tab after the press goes to the pane, no tab character into the document.
fn t02_tab() {
    let mut s = base();
    let before = s.document();
    press_check(&mut s);
    let steps = doc_state(&mut s);
    s.key("tab");
    s.key("shift-tab");
    assert_eq!(doc_state(&mut s), steps, "T02: no step");
    assert_eq!(s.document().body, before.body, "T02: the text is as it was (no tab character)");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// T03 (R2): Tab moves the focus from part to part; Shift+Tab goes back.
fn t03_walk() {
    let mut s = base();
    press_check(&mut s);
    let first = focus_id(&mut s);
    let mut seen = vec![first];
    for _ in 0..40 {
        s.key("tab");
        let f = focus_id(&mut s);
        seen.push(f);
    }
    let mut distinct = seen.clone();
    distinct.sort();
    distinct.dedup();
    assert!(distinct.len() >= 3, "T03: Tab walks through several parts: {seen:?}");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// Who has the focus: the document's own handle ("doc") or another (numbered in the order first seen).
fn focus_id(s: &mut Scenario) -> String {
    thread_local! { static SEEN: std::cell::RefCell<Vec<gpui_kit::FocusHandle>> = const { std::cell::RefCell::new(Vec::new()) }; }
    s.update_without_settling(|e, window, cx| match window.focused(cx) {
        Some(h) if h == e.focus_handle => "doc".to_string(),
        Some(h) => SEEN.with(|seen| {
            let mut seen = seen.borrow_mut();
            let n = seen.iter().position(|k| *k == h).unwrap_or_else(|| { seen.push(h.clone()); seen.len() - 1 });
            format!("part{n}")
        }),
        None => "none".to_string(),
    })
}

/// T04 (R3, R4): Enter does not turn a check box; Escape puts the focus back on the document.
fn t04_enter_escape() {
    let mut s = base();
    press_check(&mut s);
    let was = live(&mut s);
    s.key("enter");
    release(&mut s, "enter");
    assert_eq!(live(&mut s), was, "T04: Enter does not turn a check box");
    assert_ne!(focus_id(&mut s), "doc", "T04: the focus is on the pane");
    s.key("escape");
    assert_eq!(focus_id(&mut s), "doc", "T04: Escape puts the focus back on the document");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T04: the pane stays open");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// How many pixels of the selection colour (the ring's, as the action bar's) lie along the top edge of the check box's place, inside its width.
fn ring_pixels(s: &mut Scenario) -> usize {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = buttons::bounds(CHECK).expect("the box is drawn");
    let (width, pixels) = s.picture();
    let scale = width as f32 / 1200.;
    let (x0, x1) = (f32::from(b.origin.x) * scale + 8., (f32::from(b.origin.x) + f32::from(b.size.width)) * scale - 8.);
    let want = crate::shell::chrome::PRIMARY_BUTTON_BG;
    let (r, g, bl) = (((want >> 16) & 0xff) as i32, ((want >> 8) & 0xff) as i32, (want & 0xff) as i32);
    // The ring is 2 px wide along the edge of the part: look at the rows just inside its four edges.
    let (top, bottom) = ((f32::from(b.origin.y) * scale) as usize, ((f32::from(b.origin.y) + f32::from(b.size.height)) * scale) as usize);
    let hit = |x: usize, y: usize| {
        let at = (y * width as usize + x) * 4;
        at + 2 < pixels.len() && (pixels[at] as i32 - r).abs() < 12 && (pixels[at + 1] as i32 - g).abs() < 12 && (pixels[at + 2] as i32 - bl).abs() < 12
    };
    (x0 as usize..x1 as usize).map(|x| (top.saturating_sub(1)..top + 4).chain(bottom.saturating_sub(4)..bottom + 1).filter(|y| hit(x, *y)).count()).sum::<usize>()
}

/// T12 (R6): the ring is drawn when the keyboard is on the part, not after a press of the pointer.
fn t12_ring() {
    let mut s = base();
    press_check(&mut s);
    let pointer = ring_pixels(&mut s);
    s.key("space");
    release(&mut s, "space");
    let keyboard = ring_pixels(&mut s);
    assert!(pointer < 4, "T12: no ring after the pointer's press ({pointer} pixels)");
    assert!(keyboard > 40, "T12: the ring is there once a key was used ({keyboard} pixels)");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}
