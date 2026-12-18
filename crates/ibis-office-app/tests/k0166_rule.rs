// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0166 (source rules, tasks/doc/test-design/K0166-touch-reorder-table-grip.md T6 & T11):
//! 1. T6: Every reorderable table (`reorder_list`, `reorder_list_dnd`, `drag_handles`, `row_dnd`)
//!    across all crates is listed in `K0166_TABLES` and covered by `k0166_touch_reorder.rs`. Adding
//!    a new reorderable table anywhere fails this test until it is added to the list and tested.
//! 2. T11: Touch-grip immediate-lift handling lives only in the shared table component
//!    (`ibis-office-shell/src/chrome/virtual_table.rs` / `row_dnd.rs`), with zero per-screen
//!    `Touch` branching in any of the 12 screen files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// All 12 reorderable table call sites (path relative to `crates/`, table id tested in `k0166_touch_reorder.rs`).
const K0166_TABLES: &[(&str, &str)] = &[
    ("ibis-office-docx/src/merge_panel/workflow/review.rs", "merge-recipient-table"),
    ("ibis-office-docx/src/picture_panel.rs", "docx-selection-floating"),
    ("ibis-office-pptx/src/animation_ui.rs", "anim-table"),
    ("ibis-office-pptx/src/reading_order_pane.rs", "pptx-reading-order-table"),
    ("ibis-office-pptx/src/smartart_pane.rs", "pptx-smartart-text-table"),
    ("ibis-office-shell/src/selection_pane.rs", "pptx-selection-table"),
    ("ibis-office-shell/src/toolbar_customize.rs", "toolbar-customize-order"),
    ("ibis-office-xlsx/src/chart_series.rs", "chart-series-rows"),
    ("ibis-office-xlsx/src/conditional_edit/manager.rs", "conditional-rules-table"),
    ("ibis-office-xlsx/src/pivot_fields.rs", "pivot-fields-table"),
    ("ibis-office-xlsx/src/selection_pane.rs", "sheet-selection-table"),
    ("ibis-office-xlsx/src/sort_edit.rs", "sort-levels-table"),
];

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn production_code(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let body = text.split("#[cfg(test)]").next().unwrap_or(&text);
    body.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn walk_rs(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if matches!(name.as_ref(), "tests" | "test" | "target") {
                continue;
            }
            walk_rs(&path, root, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, path));
        }
    }
}

#[test]
fn k0166_t6_every_reorderable_table_is_listed_and_tested() {
    let root = crates();
    let mut files = Vec::new();
    walk_rs(&root, &root, &mut files);

    let patterns = ["reorder_list(", "reorder_list_dnd(", ".drag_handles()", ".row_dnd("];
    let shared_defs = [
        "ibis-office-shell/src/chrome/data_table.rs",
        "ibis-office-shell/src/chrome/virtual_table.rs",
    ];
    let mut found = BTreeSet::new();
    for (rel, path) in files {
        if shared_defs.contains(&rel.as_str()) {
            continue;
        }
        let code = production_code(&path);
        if patterns.iter().any(|p| code.contains(p)) {
            found.insert(rel);
        }
    }

    let expected: BTreeSet<String> = K0166_TABLES.iter().map(|(rel, _)| (*rel).to_string()).collect();
    assert_eq!(
        found, expected,
        "K0166 T6: reorderable table call sites in crates/ must exactly match K0166_TABLES (update K0166_TABLES and k0166_touch_reorder.rs when adding a table)"
    );

    let scenario_src = std::fs::read_to_string(root.join("ibis-office-app/src/tests/shell/k0166_touch_reorder.rs"))
        .expect("k0166_touch_reorder.rs must exist");
    for (rel, table_id) in K0166_TABLES {
        assert!(
            scenario_src.contains(table_id),
            "K0166 T6: table id `{table_id}` (from {rel}) must be exercised in k0166_touch_reorder.rs"
        );
    }
}

#[test]
fn k0166_t11_touch_grip_handling_lives_only_in_shared_table() {
    let root = crates();
    for (rel, _) in K0166_TABLES {
        let code = production_code(&root.join(rel));
        assert!(
            !code.contains("Touch"),
            "K0166 T11: {rel} must not contain per-screen `Touch` handling; touch grip drag lives only in chrome/virtual_table.rs + row_dnd.rs"
        );
    }

    let vt = production_code(&root.join("ibis-office-shell/src/chrome/virtual_table.rs"));
    assert!(
        vt.contains("TouchDragEvent") && vt.contains("TouchPhase::Started"),
        "K0166 T11: chrome/virtual_table.rs must own the shared touch-grip immediate-lift handler"
    );
}
