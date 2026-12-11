// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0218 (the hint under the ruby dialog's preview) and K0219 (its 適用 button); design `tasks/doc/test-design/k0218-k0219-ruby-dialog-help-apply.md`.
//! T2, T3 (the hint's words follow the touch test), T12, T13 (the buttons' order), T14, T15, T17, T20, T22, T23, T24 (what 適用 writes, the dialog open).

use super::issue380_tests::{body, field, open, rubies, select_and_open, state, text_p};
use crate::ext::*;
use crate::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0218_t02_t03_the_hint_follows_the_touch_test", hint_words as fn()),
        ("docx::k0219_t12_t13_d1_apply_is_right_of_cancel_which_reads_close_after_an_apply", button_order),
        ("docx::k0219_t14_t15_t17_apply_writes_as_ok_and_keeps_the_dialog_open", apply_is_ok_kept_open),
        ("docx::k0219_t20_t22_t23_t24_undo_cancel_and_remove_after_an_apply", undo_cancel_remove),
    ]
}

const SENTENCE: &str = "徳川家康と豊臣秀吉は戦った。";

fn sentence(name: &str) -> Scenario {
    crate::ruby_reading::give_readings(Some(super::issue380_tests::readings));
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
    open(name, &text_p(SENTENCE, "游明朝", 21), "")
}

fn apply(s: &mut Scenario) {
    s.update(|e, w, cx| e.apply_ruby_dialog_keep(w, cx));
}

/// T2, T3: the mouse's words, then the finger's, then the mouse's again with the dialog still open.
fn hint_words() {
    let mut s = sentence("k0218-hint");
    select_and_open(&mut s, 0, 0, None);
    s.update(|e, _, cx| {
        e.set_touch_seen(false);
        cx.notify();
    });
    assert_eq!(s.with(|e, _| e.ruby_help_key()), "docx.ruby-panel.help-mouse");
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    assert_eq!(s.with(|e, _| e.ruby_help_key()), "docx.ruby-panel.help-touch", "T3: a finger, the dialog still open");
    let ja = crate::shell::i18n::text("docx.ruby-panel.help-touch").to_string();
    assert!(ja.contains("長押し") && !ja.contains("右クリック"), "T2: {ja}");
    s.draw_once();
    s.update(|e, _, cx| {
        e.set_touch_seen(false);
        cx.notify();
    });
    assert_eq!(s.with(|e, _| e.ruby_help_key()), "docx.ruby-panel.help-mouse");
}

/// T12, T13: OK, キャンセル, 適用, ルビの削除 on one row, in this order.
fn button_order() {
    let _probe = button_probe::Probe::new();
    let mut s = sentence("k0218-order");
    select_and_open(&mut s, 0, 0, None);
    s.draw_once();
    let b = |id: &str| button_probe::bounds(id).unwrap_or_else(|| panic!("{id} drawn"));
    let (ok, cancel, keep, remove) = (b("ruby-apply"), b("dialog-cancel"), b("ruby-apply-keep"), b("ruby-remove"));
    assert!(ok.right() <= cancel.left() && cancel.right() <= keep.left() && keep.right() <= remove.left(), "T13: the order");
    assert_eq!(keep.origin.y, cancel.origin.y, "T13: one row");
    assert_eq!(keep.origin.y, remove.origin.y, "T13: one row");
    assert!(button_probe::bounds("dialog-close").is_none(), "D1: キャンセル before 適用");
    // D1 (the user 12-10): after 適用 キャンセル reads 閉じる, in the same place.
    apply(&mut s);
    button_probe::clear();
    s.draw_once();
    let close = b("dialog-close");
    assert!(button_probe::bounds("dialog-cancel").is_none(), "D1: no キャンセル after 適用");
    assert!(ok.right() <= close.left() && close.right() <= b("ruby-apply-keep").left(), "D1: 閉じる where キャンセル was");
}

fn ruby_count(s: &mut Scenario) -> usize {
    body(&s.document()).iter().map(|p| rubies(p).len()).sum()
}

/// T14, T15, T17: 適用 then OK is the document OK alone writes; the dialog stays open after 適用 with its values; 適用 twice is 適用 once.
fn apply_is_ok_kept_open() {
    let mut a = sentence("k0218-ok");
    select_and_open(&mut a, 0, 0, None);
    super::issue380_tests::ok_button(&mut a);
    let by_ok = a.document();
    drop(a);
    let mut b = sentence("k0218-keep");
    select_and_open(&mut b, 0, 0, None);
    let before = state(&mut b, |r, _| (r.pairs.clone(), r.current, r.align, r.size_pt));
    let text = field(&mut b, |r| &r.text);
    apply(&mut b);
    assert!(b.with(|e, _| e.ruby_dialog_open()), "T14: the dialog stays open");
    assert_eq!(state(&mut b, |r, _| (r.pairs.clone(), r.current, r.align, r.size_pt)), before, "T14: the values stay");
    assert_eq!(field(&mut b, |r| &r.text), text, "T14: the field stays");
    let once = b.document();
    assert_eq!(body(&once).iter().map(rubies).collect::<Vec<_>>(), body(&by_ok).iter().map(rubies).collect::<Vec<_>>(), "T15: the rubies OK writes");
    apply(&mut b);
    assert_eq!(b.document(), once, "T17: a second 適用 changes nothing");
    super::issue380_tests::ok_button(&mut b);
    let (x, y) = (b.document(), by_ok);
    assert_eq!((x.body, x.doc_variables), (y.body, y.doc_variables), "T15: 適用 then OK is OK");
}

/// T20, T22, T23, T24: one undo per 適用; キャンセル after a 適用 keeps it; キャンセル alone writes nothing; ルビの削除 after a 適用 takes the rubies of the written text.
fn undo_cancel_remove() {
    let mut s = sentence("k0218-undo");
    let original = s.document();
    select_and_open(&mut s, 0, 0, None);
    apply(&mut s);
    let applied = s.document();
    assert!(ruby_count(&mut s) > 0);
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert_eq!(s.document(), applied, "T22: キャンセル keeps what 適用 wrote");
    s.key("cmd-z");
    assert_eq!(s.document(), original, "T20: one undo takes the 適用 back");
    select_and_open(&mut s, 0, 0, None);
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert_eq!(s.document(), original, "T23: キャンセル without 適用");
    select_and_open(&mut s, 0, 0, None);
    apply(&mut s);
    s.update(|e, w, cx| e.remove_ruby_dialog(w, cx));
    assert_eq!(ruby_count(&mut s), 0, "T24: the rubies gone");
    assert_eq!(body(&s.document())[0].runs.iter().map(|r| r.len()).sum::<usize>(), body(&original)[0].len(), "T24: the bases stay");
    s.key("cmd-z");
    assert_eq!(s.document(), applied, "T24: one undo is the written text");
}
