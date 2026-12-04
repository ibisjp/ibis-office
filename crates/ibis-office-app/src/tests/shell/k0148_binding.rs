// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17 (a): the three kinds of binding behave as `shell/chrome/binding.rs` says. B3-17-04 (a value out of range is not kept), B3-17-05 and 06 (a dialog's draft: nothing is written before OK, OK writes
//! once, Cancel drops it), the live mode (the same type: each change is written), and the saved binding (always saved, read back).
use super::Scenario;
use crate::shell::chrome::binding::{Binding, DialogDraft, DraftMode, Saved, SealedSettingKey, SettingKey};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0148_binding_saved_is_always_saved_and_read_back", saved),
        ("shell::k0148_binding_a_value_out_of_range_is_not_kept", out_of_range),
        ("shell::k0148_binding_draft_writes_once_on_ok_and_nothing_on_cancel", draft),
        ("shell::k0148_binding_live_draft_writes_each_change", live),
        ("shell::k0148_binding_sealed_value_goes_through_its_own_functions", sealed),
    ]
}

static FLAG: SettingKey<bool> = SettingKey::new("app.k0148-test-flag", || false);
static SIZE: SettingKey<f32> = SettingKey::new("app.k0148-test-size", || 12.0).valid(|v| (1.0..=100.0).contains(v));

fn clean() {
    crate::shell::settings::remove("app.k0148-test-flag");
    crate::shell::settings::remove("app.k0148-test-size");
}

/// A change through a saved binding is in the settings file at once, and the binding reads it back.
fn saved() {
    clean();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let flag = Binding::<bool, Saved>::setting(&FLAG);
    assert!(!s.with_app(|cx| flag.get(cx)), "the default");
    s.with_app(|cx| flag.set(true, cx));
    assert_eq!(crate::shell::settings::get("app.k0148-test-flag").as_deref(), Some("1"), "saved at once, in the file's form");
    assert!(s.with_app(|cx| flag.get(cx)));
    clean();
}

/// B3-17-04: a value out of range is not stored and what is kept that is not valid reads as the default.
fn out_of_range() {
    clean();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let size = Binding::<f32, Saved>::setting(&SIZE);
    s.with_app(|cx| size.set(50.0, cx));
    assert_eq!(s.with_app(|cx| size.get(cx)), 50.0);
    s.with_app(|cx| size.set(500.0, cx));
    assert_eq!(s.with_app(|cx| size.get(cx)), 50.0, "500 is out of range: not kept");
    crate::shell::settings::set("app.k0148-test-size", "not a number");
    assert_eq!(s.with_app(|cx| size.get(cx)), 12.0, "what is kept and is not a value reads as the default");
    crate::shell::settings::set("app.k0148-test-size", "0");
    assert_eq!(s.with_app(|cx| size.get(cx)), 12.0, "a kept value out of range reads as the default");
    clean();
}

/// B3-17-05 and 06: a dialog's draft. Changes are the draft's; OK writes once; Cancel drops it (a new draft starts from the real value).
fn draft() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let written = Rc::new(RefCell::new(Vec::<f32>::new()));
    let sink = written.clone();
    let draft = DialogDraft::new(10.0f32, DraftMode::OnOk, move |v, _| sink.borrow_mut().push(v));
    let field = draft.binding();
    s.with_app(|cx| {
        field.set(11.0, cx);
        field.set(12.0, cx);
        field.set(125.0, cx);
    });
    assert!(written.borrow().is_empty(), "nothing is written before OK");
    assert_eq!(s.with_app(|cx| field.get(cx)), 125.0, "the field shows the draft");
    assert!(draft.is_changed());
    s.with_app(|cx| draft.ok(cx));
    assert_eq!(*written.borrow(), vec![125.0], "OK writes once, with the last value (not once for each change)");
    s.with_app(|cx| draft.ok(cx));
    assert_eq!(written.borrow().len(), 1, "OK again with no change writes nothing");
    // Cancel.
    s.with_app(|cx| field.set(7.0, cx));
    draft.cancel();
    assert_eq!(s.with_app(|cx| field.get(cx)), 125.0, "Cancel puts the draft back to what it was (the value OK wrote)");
    assert!(!draft.is_changed());
    assert_eq!(written.borrow().len(), 1, "Cancel writes nothing");
}

/// The same draft type in the live mode: each change is written, and OK writes nothing more.
fn live() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let written = Rc::new(RefCell::new(Vec::<bool>::new()));
    let sink = written.clone();
    let draft = DialogDraft::new(false, DraftMode::Live, move |v, _| sink.borrow_mut().push(v));
    let field = draft.binding();
    s.with_app(|cx| {
        field.set(true, cx);
        field.set(false, cx);
    });
    assert_eq!(*written.borrow(), vec![true, false], "each change is written at once");
    s.with_app(|cx| draft.ok(cx));
    assert_eq!(written.borrow().len(), 2, "OK writes nothing more in the live mode");
}

thread_local! {
    static SEALED: RefCell<Option<String>> = const { RefCell::new(None) };
}

static KEY: SealedSettingKey<String> = SealedSettingKey::new("k0148-sealed", |_| SEALED.with(|s| s.borrow().clone()), |_, v| SEALED.with(|s| *s.borrow_mut() = Some(v.clone())));

/// A sealed value (the AI's key): through its own functions, never as text in the settings file.
fn sealed() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    SEALED.with(|s| *s.borrow_mut() = None);
    let key = Binding::<Option<String>, Saved>::sealed(&KEY);
    assert_eq!(s.with_app(|cx| key.get(cx)), None);
    s.with_app(|cx| key.set(Some("secret".into()), cx));
    assert_eq!(s.with_app(|cx| key.get(cx)).as_deref(), Some("secret"));
    assert!(crate::shell::settings::get("k0148-sealed").is_none(), "nothing of it is in the settings file");
    SEALED.with(|s| *s.borrow_mut() = None);
}
