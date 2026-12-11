// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0180 (a source rule, tasks/doc/test-design/k0180-numeric-undo.md N12 / U6):
//! Typing undo coalescing across all three screens' sidebar numeric panels goes through the ONE shared
//! mechanism in `ibis-office-shell` (`BaseEditor::typed_step` / `run_typed` / `end_typed`):
//! 1. No per-screen panel keeps its own `amend_last` typing-coalescing state (e.g., `text_box_panel.rs`
//!    must not keep a separate `typing` field or call `amend_last`).
//! 2. Every live-typing panel / shared component (`picture_panel`, `text_box_panel`, `sidebar_settings`,
//!    `effect_editor`, `SyncedFields` `Commit::Typing`) routes its edits through `typed_step` / `run_typed`.
//! 3. Spinners (`chrome.rs`) and tab switches (`shape_format_pane.rs`) break the typing session via `end_typed`.

use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn production_code(rel: &str) -> String {
    let text = std::fs::read_to_string(crates().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
    let body = text.split("#[cfg(test)]").next().unwrap_or(&text);
    body.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn one_shared_typing_undo_mechanism() {
    // 1. No screen panel maintains its own `amend_last` typing coalescing.
    let panels = [
        "ibis-office-docx/src/picture_panel.rs",
        "ibis-office-docx/src/text_box_panel.rs",
        "ibis-office-pptx/src/sidebar_settings.rs",
        "ibis-office-xlsx/src/frame_panel.rs",
    ];
    for rel in panels {
        let code = production_code(rel);
        assert!(
            !code.contains("amend_last("),
            "{rel} must not use its own `amend_last` typing coalescing; use `BaseEditor::typed_step` / `run_typed`"
        );
    }
    let text_box = production_code("ibis-office-docx/src/text_box_panel.rs");
    assert!(
        !text_box.contains("typing: Option<EntityId>"),
        "text_box_panel.rs must not keep a separate `typing: Option<EntityId>` state"
    );

    // 2. Every live-applying panel and shared component routes through `typed_step` or `run_typed`.
    let required_callers = [
        "ibis-office-docx/src/picture_panel.rs",
        "ibis-office-docx/src/text_box_panel.rs",
        "ibis-office-pptx/src/sidebar_settings.rs",
        "ibis-office-shell/src/effect_editor.rs",
        "ibis-office-shell/src/chrome/synced_field.rs",
    ];
    for rel in required_callers {
        let code = production_code(rel);
        assert!(
            code.contains(".typed_step(") || code.contains(".run_typed("),
            "{rel} must route live-typing edits through `BaseEditor::typed_step` / `run_typed`"
        );
        assert!(
            code.contains(".end_typed()"),
            "{rel} must end the typing undo session on Enter/Blur via `end_typed()`"
        );
    }

    // 2b. `sidebar_settings.rs` must not bypass `run_typed` / `typed_step` inside `apply_sidebar_setting`.
    let sidebar = production_code("ibis-office-pptx/src/sidebar_settings.rs");
    let apply_body = sidebar
        .split("fn apply_sidebar_setting(")
        .nth(1)
        .expect("apply_sidebar_setting must exist in sidebar_settings.rs")
        .split("fn apply_sidebar_effects(")
        .next()
        .unwrap_or_default();
    assert!(
        !apply_body.contains("self.run("),
        "apply_sidebar_setting in sidebar_settings.rs must use `run_typed` / `typed_step`, not bare `self.run(`"
    );

    // 3. Spinners (`chrome.rs`) and tab switches (`shape_format_pane.rs`) break the typing undo session.
    let chrome = production_code("ibis-office-shell/src/chrome.rs");
    assert!(
        chrome.contains("this.end_typed()"),
        "chrome.rs spinners must call `end_typed()` so each spinner step is its own Undo step"
    );
    let pane = production_code("ibis-office-shell/src/shape_format_pane.rs");
    assert!(
        pane.contains("end_typed()"),
        "shape_format_pane.rs tab switches must call `end_typed()`"
    );

    // 4. The single shared implementation lives in `ibis-office-shell/src/shape_editing.rs`.
    let shared = production_code("ibis-office-shell/src/shape_editing.rs");
    assert!(shared.contains("pub fn typed_step("), "shared `typed_step` must live in shell/shape_editing.rs");
    assert!(shared.contains("pub fn run_typed("), "shared `run_typed` must live in shell/shape_editing.rs");
    assert!(shared.contains("pub fn end_typed("), "shared `end_typed` must live in shell/shape_editing.rs");
}
