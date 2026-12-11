// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0187 (tasks/doc/test-design/K0187-filter-live-update.md) T4, T6 and T61, looked for in the source: the ▼ panel's リアルタイム更新 is the shared check box row,
//! its words are in every language's table, and every way the panel closes goes through one function.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The code of `filter.rs` without its tests (`#[cfg(test)]` and after).
fn filter_source() -> String {
    let all = read("crates/ibis-office-xlsx/src/filter.rs");
    all.split("#[cfg(test)]").next().unwrap().to_string()
}

/// T4: the box is a check box of the shared check box row (`checkbox_row` with `checkbox_button`), under the list and over OK.
#[test]
fn the_box_is_a_shared_row() {
    let source = filter_source();
    let at = source.find("\"filter-live-update\"").expect("the box's id");
    let before = &source[..at];
    let row = before.rfind("LIVE_UPDATE.row(").expect("in the shared live update row (K0223)");
    assert!(row < at, "the row of the shared part");
    let list = source.find("\"filter-values-box\"").expect("the list");
    let ok = source.find("\"filter-ok\"").expect("OK");
    assert!(list < at && at < ok, "under the list, over OK in the panel's order");
}

/// T6: the words are in the table of every language, not empty; Japanese 「リアルタイム更新」 (K0223: one shared key, `_shell.live-update`).
#[test]
fn the_words_are_in_every_language() {
    let dir = root().join("crates/ibis-office-base/i18n");
    let mut languages = 0;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path().join("shell.tsv");
        if !path.exists() {
            continue;
        }
        languages += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        let value = text.lines().find_map(|l| l.strip_prefix("_shell.live-update\t")).unwrap_or_else(|| panic!("{}: no _shell.live-update", path.display()));
        assert!(!value.trim().is_empty(), "{}: empty", path.display());
        if entry.file_name() == "ja" {
            assert_eq!(value, "リアルタイム更新"); // i18n-ok (the Japanese words checked)
        }
    }
    assert!(languages >= 19, "{languages} languages");
}

/// T61: the panel is taken away in one place, `finish_filter_panel` (`filter_panel.take()`); nothing else in `filter.rs` sets `filter_panel = None`, and its
/// OK, キャンセル, Esc, Enter, a click outside and a dialog's OK all go through it.
#[test]
fn every_way_of_closing_goes_through_one_function() {
    let source = filter_source();
    assert!(!source.contains("filter_panel = None"), "the panel is closed only by finish_filter_panel");
    assert_eq!(source.matches("filter_panel.take()").count(), 1, "one place takes the panel away");
    let finish = source.find("fn finish_filter_panel(").expect("finish_filter_panel");
    let take = source.find("filter_panel.take()").unwrap();
    let next_fn = source[finish + 3..].find("\n    pub").map(|i| finish + 3 + i).unwrap_or(source.len());
    assert!(take > finish && take < next_fn, "the take is in finish_filter_panel");
    for how in ["PanelClose::Ok", "PanelClose::Cancel", "PanelClose::Outside"] {
        assert!(source.matches(how).count() >= 2, "{how} is used to close the panel");
    }
    // The other code of the crate does not close it on its own.
    let mut others = Vec::new();
    for entry in walk(&root().join("crates/ibis-office-xlsx/src")) {
        if entry.ends_with("filter.rs") || entry.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        if std::fs::read_to_string(&entry).unwrap_or_default().contains("filter_panel = None") {
            others.push(entry);
        }
    }
    assert!(others.is_empty(), "{others:?}");
}

/// K0187 追補 O20 (tasks/doc/test-design/K0187-ok-reapply.md): the ▼ panel's OK and データ > 再適用 work the filter out again through one function
/// (`reapply_filter`), and the filter commands are made in one place (`run_filter_command`, which `set_column_filter` and `reapply_filter` call): no
/// more places make `SetAutoFilter` or `SetTableFilter` than the filter's own switch and clear (3 each).
#[test]
fn ok_and_reapply_share_one_function() {
    let source = filter_source();
    let body = |name: &str| {
        let at = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("{name}"));
        let rest = &source[at + 3..];
        let end = [rest.find("\n    pub"), rest.find("\n    fn "), rest.find("\n    ///")].into_iter().flatten().min().map(|i| at + 3 + i).unwrap_or(source.len());
        source[at..end].to_string()
    };
    assert!(body("reapply_auto_filter").contains("self.reapply_filter("), "データ > 再適用 goes through reapply_filter");
    assert!(body("run_filter_panel").contains("self.reapply_filter("), "the panel's OK goes through reapply_filter");
    assert!(body("reapply_filter").contains("self.run_filter_command("));
    assert!(body("set_column_filter").contains("self.run_filter_command("));
    for command in ["SheetCommand::SetAutoFilter {", "SheetCommand::SetTableFilter {"] {
        assert!(source.matches(command).count() <= 3, "{command}: made in {} places", source.matches(command).count());
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}
