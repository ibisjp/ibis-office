// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #430 (tasks/doc/test-design/issue-430-header-right-click-selection.md T15, T22): the lines a command acts on are handed over by one place
//! (`crates/ibis-office-xlsx/src/line_ranges.rs`), so that no way of giving it looks at the first selected range only.

use std::path::{Path, PathBuf};

fn sources() -> Vec<(String, String)> {
    let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-xlsx/src");
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("the sources")
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).expect("a source").replace("\r\n", "\n")))
        .collect();
    out.sort();
    out
}

/// The text of the function `head`, to its closing brace at the same depth.
fn body_of<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text.find(head).unwrap_or_else(|| panic!("{head} not found"));
    let open = start + text[start..].find('{').unwrap();
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &text[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    panic!("{head} does not end");
}

/// The commands on whole lines take them from the one place, and none looks at the one range `selected_range` gives.
#[test]
fn the_commands_take_the_lines_from_one_place() {
    let sources = sources();
    let of = |file: &str| &sources.iter().find(|s| s.0 == file).unwrap_or_else(|| panic!("{file}")).1;
    for (file, function, takes) in [
        ("toolbar.rs", "fn insert_lines(", "lines_to_change("),
        ("toolbar.rs", "fn lines_to_change(", "command_lines("),
        ("toolbar.rs", "fn delete_lines(", "lines_to_change("),
        ("toolbar.rs", "fn hide_lines(", "command_lines("),
        ("toolbar.rs", "fn group_lines_on_axis(", "command_lines("),
        ("toolbar.rs", "fn clear_all_cells(", "selected_ranges("),
        ("limited_grid_edit.rs", "fn grid_insert_lines_ask(", "command_lines("),
        ("limited_grid_edit.rs", "fn grid_insert_lines(", "lines_to_change("),
        ("row_col_size.rs", "fn open_row_col_size_panel(", "command_lines("),
        ("row_col_size.rs", "fn set_selected_row_height(", "command_lines("),
        ("row_col_size.rs", "fn set_selected_column_width(", "command_lines("),
        ("headers.rs", "fn fit_selected(", "command_lines("),
        ("headers.rs", "fn fit_columns(", "pressed_lines("),
        ("headers.rs", "fn fit_rows(", "pressed_lines("),
        ("headers.rs", "fn on_header_up(", "pressed_lines("),
        ("headers.rs", "fn on_header_right_down(", "whole_lines("),
        ("clipboard.rs", "fn clear_cell_formats(", "selected_ranges("),
    ] {
        let body = body_of(of(file), function);
        assert!(body.contains(takes), "{file}: {function}: takes its lines by {takes}..)");
        assert!(!body.contains("selected_range()"), "{file}: {function}: looks at one range only");
    }
}

/// The model's commands on lines are made in those places, and in the ones below that are given their line by something else than the selection.
#[test]
fn no_other_place_makes_a_command_on_lines() {
    // A table's own rows and columns (the cell's table), and the sheets selected together (the same commands copied).
    // A macro names the lines itself (`Rows(5).Insert`), whatever is selected.
    let given = ["toolbar.rs", "table_design.rs", "table_edit.rs", "sheet_group.rs", "vba_bridge.rs"];
    let mut found = Vec::new();
    for (file, text) in sources() {
        for what in ["Insert", "Delete", "SetHidden", "Group", "Ungroup"] {
            if text.contains(&format!("SheetCommand::{what} {{ sheet")) && !given.contains(&file.as_str()) {
                found.push(format!("{file}: SheetCommand::{what}"));
            }
        }
    }
    assert!(found.is_empty(), "take the lines from `command_lines` (line_ranges.rs) in toolbar.rs: {found:#?}");
}
