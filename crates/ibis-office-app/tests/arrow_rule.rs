// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How far an arrow key moves a selected shape is decided in one place, `ibis-office-shell/src/shape_nudge.rs` (GitHub issue #327, K0132's rule: the three
//! screens share one part). A screen's source (`ibis-office-docx`, `ibis-office-xlsx`, `ibis-office-pptx`) has no amount of its own for the keys, and asks that
//! part for it. Looked for in the source with a plain search, as `clock_rule.rs` does.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn a_screen_has_no_arrow_key_amount_of_its_own_and_asks_the_shared_part() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut asked = Vec::new();
    for (screen, uses) in [("ibis-office-docx", "nudge::step_emu"), ("ibis-office-xlsx", "nudge_selected("), ("ibis-office-pptx", "nudge_selected(")] {
        let mut files = Vec::new();
        rust_files(&root.join(screen).join("src"), &mut files);
        let mut found = false;
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            for forbidden in ["const NUDGE", "FINE_NUDGE", "const GRID_PT", "GRID_PT *"] {
                assert!(!text.contains(forbidden), "{}: an amount of the arrow keys of its own (`{forbidden}`): it is `shape_nudge`'s", f.display());
            }
            found |= text.contains(uses);
        }
        asked.push((screen, found));
    }
    for (screen, found) in asked {
        assert!(found, "{screen} does not move the selected shapes with the shared part");
    }
    // The shared part holds the amounts, and the move of the selected shapes of a slide and a sheet is `nudge_selected`, which asks it.
    let shape_editing = std::fs::read_to_string(root.join("ibis-office-shell/src/shape_editing.rs")).unwrap();
    assert!(shape_editing.contains("shape_nudge::step_emu"));
}
