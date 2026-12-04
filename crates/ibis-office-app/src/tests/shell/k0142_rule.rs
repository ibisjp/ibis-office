// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 (design: `tasks/doc/test-design/K0142-shape-gestures-same.md`; the numbers are that document's), the rules over the sources of the three screens: the insert mode, the cursor of a shape and the
//! rotation handle are decided in the shell, once.

use super::k0141_selection_rule::sources;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0142_t19_one_function_decides_the_rotation_handle", t19_rotation_handle),
        ("shell::k0142_t20_the_cursor_of_a_shape_is_decided_in_the_shell", t20_cursor),
        ("shell::k0142_t21_the_insert_mode_is_the_shells", t21_insert_mode),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const SCREENS: [&str; 3] = ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"];

/// Files (of any screen or of the shell) that place a rotation handle but do not ask `shape_items::can_turn`.
pub(crate) fn rotation_without_can_turn(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(_, t)| t.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("rotation_handle_point(")))
        .filter(|(_, t)| !t.contains("can_turn("))
        .map(|(n, _)| n.clone())
        .collect()
}

/// T19: whether a shape has the rotation handle is `shape_items::can_turn`; every file that places the handle asks it (the document adds only that the shape floats).
fn t19_rotation_handle() {
    let negative = vec![("a.rs".to_string(), "let h = interaction::rotation_handle_point(f, r, a);\n".to_string())];
    assert_eq!(rotation_without_can_turn(&negative), vec!["a.rs".to_string()], "the scan sees a handle that is placed without the condition");
    let mut bad = Vec::new();
    for dir in SCREENS.iter().chain(["ibis-office-shell"].iter()) {
        let files: Vec<_> = sources(dir).into_iter().filter(|(n, _)| n != "interaction.rs").collect();
        for n in rotation_without_can_turn(&files) {
            bad.push(format!("{dir}/{n}"));
        }
    }
    assert!(bad.is_empty(), "a file places a rotation handle without `can_turn`: {bad:?}");
}

/// The lines of `source` that give a cursor of the hand or the I beam.
pub(crate) fn hand_or_ibeam(source: &str) -> Vec<String> {
    source.lines().map(str::trim).filter(|l| !l.starts_with("//")).filter(|l| l.contains("CursorStyle::OpenHand") || l.contains("CursorStyle::IBeam")).map(str::to_string).collect()
}

/// T20: the hand over a shape's frame, body and handles is `selection_handles` (the shell): the three screens name `OpenHand` only where it is not a shape: the sheet's cells (the fill handle, a note).
fn t20_cursor() {
    assert_eq!(hand_or_ibeam("w.set_cursor_style(CursorStyle::OpenHand, &hit);\n").len(), 1, "the scan sees a hand");
    let allowed: [(&str, &str); 2] = [("ibis-office-xlsx", "sheet_ui.rs"), ("ibis-office-xlsx", "notes.rs")];
    let mut bad = Vec::new();
    for dir in SCREENS {
        for (name, text) in sources(dir) {
            if allowed.contains(&(dir, name.as_str())) {
                continue;
            }
            for l in hand_or_ibeam(&text).into_iter().filter(|l| l.contains("OpenHand")) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a screen gives the hand of a shape itself: {bad:?}");
}

/// The lines that declare an insert mode of a screen's own (a field or a type), not the shell's `tool`.
pub(crate) fn own_insert_mode(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.starts_with("let "))
        .filter(|l| l.starts_with("pub draw_shape:") || l.starts_with("draw_shape:") || l.starts_with("pub(crate) draw_shape:") || l.starts_with("pub enum Tool") || l.starts_with("enum Tool") || l.starts_with("pub(crate) enum Tool") || l.contains("shape_edit.tool"))
        .map(str::to_string)
        .collect()
}

/// T21: the insert mode of the three screens is `BaseEditor::tool` (one type, one field): no screen declares a mode of its own (`draw_shape`, an own `Tool`) or reads the old second field.
fn t21_insert_mode() {
    assert_eq!(own_insert_mode("    pub draw_shape: Option<DrawKind>,\n").len(), 1, "the scan sees a mode of its own");
    assert_eq!(own_insert_mode("self.shape_edit.tool = Tool::Select;\n").len(), 1);
    assert!(own_insert_mode("self.tool = Tool::Select;\n").is_empty());
    let mut bad = Vec::new();
    for dir in SCREENS {
        for (name, text) in sources(dir) {
            // `analysis_panel.rs`: its `Tool` is the data analysis tool of the 分析 dialog, not an insert mode.
            if name == "analysis_panel.rs" {
                continue;
            }
            for l in own_insert_mode(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a screen keeps an insert mode of its own: {bad:?}");
}
