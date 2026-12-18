// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0223 (design: `tasks/doc/test-design/k0223-live-update.md`, the numbers are that document's): リアルタイム更新 of 線種と網かけ.
//! The part is the shell's `LiveUpdate`; here the panel of the document screen is looked at.

use crate::borders_shading::{Scope, Setting, COMMAND, LIVE_UPDATE_KEY};
use crate::shell::scenario::button_probe as buttons;
use crate::ext::*;
use super::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos, Rgb};

const CHECK: &str = "borders-shading-live-update";
const APPLY: &str = "borders-shading-apply";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0223_t01_t03_t15_on_by_default_without_a_bar", t01_default_on),
        ("docx::k0223_t04_off_has_apply_alone", t04_off_apply_alone),
        ("docx::k0223_t05_t13_on_every_change_applies_one_step_each", t05_on_applies),
        ("docx::k0223_t06_t07_t18_off_waits_on_applies_the_rest", t06_t07_off_waits),
        ("docx::k0223_t08_t09_the_choice_is_kept_in_the_settings", t08_t09_kept),
        ("docx::k0223_t14_on_the_panel_follows_the_selection", t14_follows),
    ]
}

fn base() -> Scenario {
    let mut s = Scenario::open("test/fixtures/office-truth/k0151/k0151-base.docx");
    s.size(1200., 900.);
    let doc = s.document();
    let id = doc.body.iter().find_map(|b| if let Block::Table(t) = b { match t.rows[0].cells[0].blocks.first() { Some(Block::Paragraph(p)) => Some(p.id), _ => None } } else { None }).expect("a table");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
    s
}

fn open(s: &mut Scenario) {
    s.menu(COMMAND);
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "the panel is open");
}

fn ids(s: &mut Scenario) -> Vec<String> {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::all()
}

/// The box pressed (the probe is on while it is drawn and pressed).
fn press_check(s: &mut Scenario) {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::click(s, CHECK);
    s.settle();
}

/// Whether the box shows on, as drawn.
fn check_shows_on(s: &mut Scenario) -> Option<bool> {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::toggles().into_iter().find(|t| t.0.contains(CHECK)).map(|t| t.1)
}

fn has(s: &mut Scenario, id: &str) -> bool {
    ids(s).iter().any(|k| k.contains(id))
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn live(s: &mut Scenario) -> bool {
    s.with(|e, _| e.doc_state().and_then(|d| d.borders_shading.as_ref()).expect("the panel").live)
}

/// T01, T03, T15, T02: the check box is there and on, no 適用 and no 閉じる; the box is on a finger's height.
fn t01_default_on() {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = base();
    open(&mut s);
    assert!(live(&mut s), "T01: on when nothing is set");
    assert!(has(&mut s, CHECK), "T02: the check box is in the panel");
    assert!(!has(&mut s, APPLY) && !has(&mut s, "borders-shading-close"), "T03: no 適用 and no 閉じる while on");
    let on = check_shows_on(&mut s);
    assert_eq!(on, Some(true), "T01: the box shows on");
}

/// T04: off, 適用 alone; no 閉じる.
fn t04_off_apply_alone() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
    let mut s = base();
    open(&mut s);
    assert!(!live(&mut s));
    assert!(has(&mut s, APPLY), "T04: 適用 is there");
    assert!(!has(&mut s, "borders-shading-close") && !has(&mut s, "borders-shading-ok") && !has(&mut s, "borders-shading-cancel"), "T04: no 閉じる, OK or キャンセル");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// T05, T13: on, a change of the panel is in the document at once, one undo step each.
fn t05_on_applies() {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = base();
    open(&mut s);
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Cell, cx));
    let (before, steps) = (s.document(), undo_len(&mut s));
    s.update(|e, _, cx| e.choose_borders_setting(Setting::Box, cx));
    s.settle();
    let one = s.document();
    assert_ne!(one.body, before.body, "T05: the borders changed without 適用");
    assert_eq!(undo_len(&mut s), steps + 1, "T13: one step");
    s.update(|e, _, cx| e.choose_borders_shading(Some(Rgb(0xFF0000)), cx));
    s.settle();
    assert_ne!(s.document().body, one.body, "T05: the fill changed without 適用");
    assert_eq!(undo_len(&mut s), steps + 2, "T13: one step each");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(s.document().body, before.body, "T13: two undos give the first");
}

/// T06, T07, T18: off, nothing is written until 適用; turned on, the values not applied are applied; 適用 with nothing changed is no step.
fn t06_t07_off_waits() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
    let mut s = base();
    open(&mut s);
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Cell, cx));
    let (before, steps) = (s.document(), undo_len(&mut s));
    s.update(|e, w, cx| e.apply_borders_shading(w, cx));
    assert_eq!(undo_len(&mut s), steps, "T18: 適用 with nothing changed is not a step");
    s.update(|e, _, cx| e.choose_borders_setting(Setting::Box, cx));
    s.settle();
    assert_eq!(s.document().body, before.body, "T06: off, the document stays");
    s.update(|e, w, cx| e.apply_borders_shading(w, cx));
    s.settle();
    assert_ne!(s.document().body, before.body, "T06: 適用 writes");
    assert_eq!(undo_len(&mut s), steps + 1);
    // T07: another value waits, then on.
    let waiting = s.document();
    s.update(|e, _, cx| e.choose_borders_shading(Some(Rgb(0x00FF00)), cx));
    s.settle();
    assert_eq!(s.document().body, waiting.body, "T07: waiting");
    press_check(&mut s);
    assert!(live(&mut s), "T07: on");
    assert_ne!(s.document().body, waiting.body, "T07: turned on, the waiting value is applied");
    assert!(!has(&mut s, APPLY), "T03: the bar is gone");
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
}

/// T08, T09: the box writes the settings; a new panel reads them; no value, or one that cannot be read, is on.
fn t08_t09_kept() {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = base();
    open(&mut s);
    press_check(&mut s);
    assert_eq!(crate::shell::settings::get(LIVE_UPDATE_KEY).as_deref(), Some("0"), "T08: off is written");
    s.update(|e, w, cx| {
        if let Some(d) = e.doc_state_mut() {
            d.borders_shading = None;
        }
        e.close_right_pane(w, cx);
    });
    open(&mut s);
    assert!(!live(&mut s), "T08: opened again, off");
    assert!(has(&mut s, APPLY));
    press_check(&mut s);
    assert_eq!(crate::shell::settings::get(LIVE_UPDATE_KEY).as_deref(), Some("1"), "T09: on is written");
    for odd in ["", "x", "yes"] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, odd);
        s.update(|e, w, cx| {
        if let Some(d) = e.doc_state_mut() {
            d.borders_shading = None;
        }
        e.close_right_pane(w, cx);
    });
        open(&mut s);
        assert!(live(&mut s), "T09: {odd:?} is on");
    }
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    s.update(|e, w, cx| {
        if let Some(d) = e.doc_state_mut() {
            d.borders_shading = None;
        }
        e.close_right_pane(w, cx);
    });
    open(&mut s);
    assert!(live(&mut s), "T09: no value is on");
}

/// T14: on, another selection is read into the panel and nothing is written by moving.
fn t14_follows() {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = base();
    open(&mut s);
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Cell, cx));
    s.update(|e, _, cx| e.choose_borders_setting(Setting::Box, cx));
    s.settle();
    let (after, steps) = (s.document(), undo_len(&mut s));
    let doc = s.document();
    let p = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).expect("a paragraph");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p, 0), false, cx));
    s.settle();
    ids(&mut s);
    assert_eq!(s.document().body, after.body, "T14: moving the selection writes nothing");
    assert_eq!(undo_len(&mut s), steps, "T14: no step");
    assert_eq!(s.with(|e, _| e.doc_state().and_then(|d| d.borders_shading.as_ref()).map(|p| p.scope)), Some(Scope::Paragraph), "T14: the panel reads the new selection");
}
