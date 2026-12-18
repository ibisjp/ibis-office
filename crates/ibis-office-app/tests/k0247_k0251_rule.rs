// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Rule tests for `tasks/doc/test-design/K0247-K0251.md` (R6, R7):
//! 1. No special-case exception for Mail Merge (`merge_panel` / `merge.visible = false`) in `ibis-office-docx/src/lib.rs`.
//! 2. Right-pane precedence is decided in one central place in `ibis-office-shell`, never shadowing format modal dialogs behind AI assistant, and format crates never clear `ai_panel = None` ad-hoc.

#[test]
fn k0251_t09_right_pane_has_no_mail_merge_special_exception() {
    let docx_lib = include_str!("../../ibis-office-docx/src/lib.rs");
    assert!(
        !docx_lib.contains("if others.is_none() { return editor.merge_panel(cx); }"),
        "docx/src/lib.rs must not special-case merge_panel fallback outside the shared right-pane rule (R6)"
    );
    assert!(
        !docx_lib.contains("merge.visible = false"),
        "docx/src/lib.rs must not hide mail merge with a one-off `merge.visible = false` when another panel opens (R6)"
    );
}

#[test]
fn k0247_k0251_t09_right_pane_choice_is_centralized_without_ai_shadowing_dialogs() {
    let chrome = include_str!("../../ibis-office-shell/src/chrome.rs");
    let chooser = chrome
        .split("fn choose_dialog_panel_without")
        .nth(1)
        .and_then(|rest| rest.split("pub(crate) const SHELL_DIALOG_KEYS").next())
        .expect("choose_dialog_panel_without found in shell/src/chrome.rs");
    let old_pattern = "else if let Some(panel) = self.ai_assistant_panel(cx) {\n            Some(panel)\n        } else if let Some(panel) = with_format!(self, ruler_panel(self, cx)) {\n            Some(panel)\n        } else {\n            with_format!(self, sidebar(self, window, cx))";
    assert!(
        !chooser.contains(old_pattern),
        "choose_dialog_panel_without must not unconditionally prioritize ai_assistant_panel ahead of format dialogs and later-opened panels (R1, R3, R7)"
    );

    for (name, src) in [
        ("ibis-office-docx/src/lib.rs", include_str!("../../ibis-office-docx/src/lib.rs")),
        ("ibis-office-xlsx/src/lib.rs", include_str!("../../ibis-office-xlsx/src/lib.rs")),
        ("ibis-office-pptx/src/lib.rs", include_str!("../../ibis-office-pptx/src/lib.rs")),
    ] {
        assert!(!src.contains("ai_panel = None"), "{name} must not clear ai_panel individually; right-pane precedence lives in one place in shell (R7)");
    }
}
