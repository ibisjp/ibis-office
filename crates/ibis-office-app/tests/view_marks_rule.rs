// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Whether the editing marks are shown is decided by one answer, `BaseEditor::is_view_only_window` (GitHub issue #331, test design T01, T02): every state that cannot be edited shows no marks,
//! the desktop too. The marks' state, the ¶ button and the menu read that and nothing of their own (not `host.read_only`, `embed::is_view_only`, `is_read_mode`, `is_mark_as_final`...), and
//! the answer is made of `is_read_only` (every reason the window is read-only) and the format's `edit_blocked_by_file`, so that a way in added there is followed by the marks.

use std::path::Path;

fn text(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

/// The body of `fn name` up to the next function at the same indent (a plain search).
fn body(source: &str, name: &str) -> String {
    let start = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name}"));
    let rest = &source[start..];
    let end = rest[1..].find("\n    pub").or_else(|| rest[1..].find("\n    fn ")).or_else(|| rest[1..].find("\n    ///")).map_or(rest.len(), |i| i + 1);
    rest[..end].to_string()
}

#[test]
fn the_editing_marks_read_one_answer() {
    let prefs = text("ibis-office-docx/src/prefs.rs");
    for name in ["marks_state", "edit_marks"] {
        let b = body(&prefs, name);
        assert!(b.contains("is_view_only_window"), "{name} asks `is_view_only_window`");
        for other in ["host.read_only", "embed::is_view_only", "is_read_mode", "is_mark_as_final", "is_viewing_mode", "is_protection_read_only", "is_read_only()", "file_read_only"] {
            assert!(!b.contains(other), "{name} reads `{other}` itself: it is `is_view_only_window`'s (every state that cannot be edited)");
        }
    }
    let lib = text("ibis-office-docx/src/lib.rs");
    assert!(lib.contains("editor.is_view_only_window()"), "the window's setup asks `is_view_only_window` for the marks");
}

#[test]
fn the_answer_is_every_way_the_window_cannot_be_edited() {
    let host = text("ibis-office-shell/src/host_editor.rs");
    let answer = body(&host, "is_view_only_window");
    assert!(answer.contains("is_uneditable") && !answer.contains("file_read_only"), "the answer: what refuses edits, and not a file with the read-only attribute (it is edited, saved elsewhere)");
    let uneditable = body(&host, "is_uneditable");
    assert!(uneditable.contains("is_read_only()") && uneditable.contains("edit_blocked_by_file"), "what refuses edits: every reason of `is_read_only` and the format's `edit_blocked_by_file`");
    let docx = text("ibis-office-docx/src/lib.rs");
    let blocked = body(&docx, "edit_blocked_by_file");
    for way in ["is_mark_as_final", "is_read_mode", "is_viewing_mode", "is_protection_read_only"] {
        assert!(blocked.contains(way), "a document is not edited when `{way}`");
    }
    // #460 (the C plan): the bar of 「常に読み取り専用で開く」 is the shell's, on every screen: one of `is_read_only`'s reasons.
    let editor = text("ibis-office-shell/src/editor.rs");
    assert!(body(&editor, "is_read_only").contains("read_only_bar"), "a file opened with the bar of 「常に読み取り専用で開く」 is not edited (`is_read_only`)");
    let editing = text("ibis-office-docx/src/editing.rs");
    assert!(body(&editing, "alert_edit_blocked").contains("is_uneditable"), "the refusal of a panel's button goes by the same answer");
}
