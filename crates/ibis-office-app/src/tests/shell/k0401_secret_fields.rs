// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0401: every field a password or a key is typed in says that its text is a secret (`hides_text`), so that no platform gives it to an input method, also while the eye shows it.
//! That a new field that hides its text comes here is watched by `tests/secret_field_rule.rs`.
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0401_every_password_and_key_field_says_its_text_is_a_secret", every_field)]
}

fn check(s: &mut Scenario, what: &str, count: usize, fields: Vec<Entity<InputState>>) {
    assert_eq!(fields.len(), count, "{what}");
    for (n, field) in fields.into_iter().enumerate() {
        assert!(s.update(move |_, window, cx| field.update(cx, |field, cx| field.hides_text(window, cx))), "{what}: field {n}");
    }
}

fn every_field() {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    type Open = fn(&mut crate::shell::editor::BaseEditor, &mut Window, &mut Context<crate::shell::editor::BaseEditor>);
    let asked: [(&str, Open); 5] = [
        ("the password of a protected file", |e, w, cx| e.ask_password_to_open("a.docx".into(), None, false, w, cx)),
        ("a new password", |e, w, cx| e.ask_password_to_set(false, w, cx)),
        ("the password that takes the protection off", |e, w, cx| e.ask_password_to_set(true, w, cx)),
        ("the password to modify", |e, w, cx| e.ask_password_to_modify(w, cx)),
        ("a new password to modify", |e, w, cx| e.ask_password_to_set_modify(false, w, cx)),
    ];
    for (what, open) in asked {
        s.update(open);
        let fields = s.with(|e, _| e.password_dialog.as_ref().map(|d| d.secret_fields()).unwrap_or_default());
        check(&mut s, what, 2, fields);
        s.update(|e, _, _| e.password_dialog = None);
    }

    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_AI, w, cx));
    s.update(|e, w, cx| e.ai_edit_open(None, w, cx));
    s.settle();
    s.update(|e, w, cx| e.ai_edit_type_key_for_scenarios("made-up-key", w, cx));
    for (what, shown) in [("the key", false), ("the key the eye shows", true), ("the key hidden again", false)] {
        if what != "the key" {
            s.update(|e, w, cx| e.ai_edit_toggle_reveal(w, cx));
        }
        let field = s.with(|e, _| e.ai_edit_key_field_for_scenarios()).expect("the editor of the connection");
        let masked = s.with({
            let field = field.clone();
            move |_, cx| field.read(cx).context_menu_capabilities().is_masked()
        });
        assert_eq!(masked, !shown, "{what}");
        check(&mut s, what, 1, vec![field]);
    }
    drop(s);

    let panels: [(&str, usize, Open); 3] = [
        ("the protection of a sheet", 2, |e, w, cx| e.open_protect_panel(w, cx)),
        ("the protection of a workbook", 2, |e, w, cx| e.open_protect_workbook_panel(w, cx)),
        ("a range that may be edited", 1, |e, w, cx| e.open_allow_edit_ranges_panel(w, cx)),
    ];
    for (what, count, open) in panels {
        let mut s = Scenario::new_document(Kind::Workbook);
        s.update(open);
        let fields = s.with(|e, _| e.protection_secret_fields());
        check(&mut s, what, count, fields);
    }
}
