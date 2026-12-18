// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0238 T9 rule test (`tasks/doc/test-design/K0238.md` RN6, RN9):
//! 1. `settings_associations.rs` sizes its columns from the language's own text (`fit_text_column` / `fit_button_column`),
//!    without hardcoded pixel constants (`TABLE_COLUMN_WIDTH`, `MAC_CURRENT`, `MAC_ACTIONS`).
//! 2. `settings_dialog.rs` keeps `NARROW_WIDTH` separate from `DIALOG_WIDTH` and documents why `DIALOG_WIDTH` has its value.
//! 3. Neither `settings_associations.rs` nor `settings_dialog.rs` truncates labels with `.truncate()`.

#[test]
fn k0238_t9_associations_columns_are_fitted_not_hardcoded() {
    let assoc = include_str!("../../ibis-office-shell/src/settings_associations.rs");
    for forbidden in ["TABLE_COLUMN_WIDTH", "MAC_CURRENT", "MAC_ACTIONS"] {
        assert!(!assoc.contains(forbidden), "settings_associations.rs must not keep hardcoded column width constant `{forbidden}`");
    }
    assert!(assoc.contains(".fit_text_column("), "settings_associations.rs must size heading/text columns via DataTable::fit_text_column");
    assert!(assoc.contains(".fit_button_column("), "settings_associations.rs must size button columns via DataTable::fit_button_column");
    assert!(!assoc.contains(".truncate()"), "settings_associations.rs must not clip labels with .truncate()");
}

#[test]
fn k0238_t9_settings_dialog_width_and_no_truncation() {
    let dialog = include_str!("../../ibis-office-shell/src/settings_dialog.rs");
    assert!(dialog.contains("const NARROW_WIDTH: f32 = 720.;"), "settings_dialog.rs keeps the 720 px narrow-layout threshold");
    assert!(dialog.contains("const DIALOG_WIDTH: f32"), "settings_dialog.rs defines DIALOG_WIDTH");
    assert!(!dialog.contains(".truncate()"), "settings_dialog.rs must not clip labels with .truncate()");
}
