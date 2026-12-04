// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The drag of a column or row border is one shared part, `ibis-office-shell/src/border_drag.rs` (#355 D1, D2, T21): its grip, its state
//! (`BorderDrag`) and its cursor (`BorderAxis::cursor`). The files that drag a border of a spreadsheet's headers or a document's table do not name the
//! resize cursors themselves and do not keep a state of their own for it. (Other cursors of resizing, a splitter or a panel's edge, are other things.)

use std::path::Path;

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The files that drag a border: where the border's cursor and drag state are NOT written.
const BORDER_FILES: &[&str] = &["ibis-office-docx/src/table_border.rs", "ibis-office-xlsx/src/headers.rs", "ibis-office-pptx/src/slide_view.rs"];

#[test]
fn the_border_cursors_are_chosen_in_the_shared_part_only() {
    for path in BORDER_FILES {
        let source = read(path);
        for (n, line) in source.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            assert!(!code.contains("ResizeLeftRight") && !code.contains("ResizeUpDown"), "{path}:{}: a border's cursor is `BorderAxis::cursor` (shell/border_drag.rs)", n + 1);
        }
    }
    let shared = read("ibis-office-shell/src/border_drag.rs");
    assert!(shared.contains("CursorStyle::ResizeLeftRight") && shared.contains("CursorStyle::ResizeUpDown"));
    // The spreadsheet's lines on the headers take the cursor from the part too.
    let sheet = read("ibis-office-xlsx/src/sheet_ui.rs");
    assert!(sheet.contains("border_drag::BorderAxis::Column.cursor()") && sheet.contains("border_drag::BorderAxis::Row.cursor()"));
}

#[test]
fn a_border_drag_is_the_shared_state_not_a_screens_own() {
    for path in BORDER_FILES {
        let source = read(path);
        assert!(source.contains("BorderDrag"), "{path}: the drag of a border is `shell::border_drag::BorderDrag`");
        // No state of its own: a struct holding the line's start, current position and whether it moved.
        let own_state = source.contains("pub(crate) current: f32") || source.contains("pub current: f32") || source.contains("    current: f32");
        assert!(!own_state, "{path}: a drag's `current` is kept in `BorderDrag`, not in a screen's own struct");
    }
}
