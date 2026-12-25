// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 (tasks/doc/test-design/K0215-segment-row-dropdown-width.md, T26-T31 and T43): the rules read from the source.
//! - every segment row is in `segment_row_sites.tsv` (a new one is looked at against the row rule, T20 and T21);
//! - `.fit_items(` only on the dropdowns of `fit_items_sites.tsv`, each of 20 items at most;
//! - the page setup's two dropdowns have no width of their own;
//! - only the dropdown measures its items; no screen computes a segment row's width by taking the label column off;
//! - the label column of a row is built in one place;
//! - the time and the curve of a selection's motion are defined once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if !["tests", "target", "examples", "bin"].iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// The production lines of every crate's `src` (the files under `tests` and the items marked `#[cfg(test)]` left out), by the path from `crates/`.
fn production() -> BTreeMap<String, Vec<(usize, String)>> {
    let crates = crates_dir();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let lines = production_source::production(&text).into_iter().map(|(n, l)| (n, l.to_string())).collect();
            (p.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/"), lines)
        })
        .collect()
}

/// The rows of a table next to this file (tab-separated, `#` lines left out).
fn table(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

fn count(lines: &[(usize, String)], needle: &str) -> usize {
    lines.iter().map(|(_, l)| l.matches(needle).count()).sum()
}

/// T26: the places that make a segment row are the table's (a new one, or one gone, fails until the table says so).
#[test]
fn segment_rows_are_listed() {
    let mut found = BTreeMap::new();
    for (file, lines) in production() {
        if file.ends_with("chrome/control_row.rs") {
            continue;
        }
        let n = count(&lines, "segment_control_row(") + count(&lines, "SegmentControlRow::new") + count(&lines, "LabeledSegments {");
        if n > 0 {
            found.insert(file, n);
        }
    }
    let listed: BTreeMap<String, usize> = table("segment_row_sites.tsv").into_iter().map(|r| (r[0].clone(), r[1].parse().unwrap())).collect();
    let mut bad = Vec::new();
    for (file, n) in &found {
        match listed.get(file) {
            Some(m) if m == n => {}
            Some(m) => bad.push(format!("{file}: {n} segment rows, the table says {m}")),
            None => bad.push(format!("{file}: {n} segment rows not in segment_row_sites.tsv")),
        }
    }
    for file in listed.keys().filter(|f| !found.contains_key(*f)) {
        bad.push(format!("{file}: in the table but makes no segment row"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T27: `.fit_items(` only on the listed dropdowns, each 20 items at most, the most items as the source says.
#[test]
fn fit_items_used_only_for_short_lists() {
    let rows = table("fit_items_sites.tsv");
    let mut bad = Vec::new();
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for (file, lines) in production() {
        if file.contains("chrome/dropdown") || file.ends_with("chrome/control_row.rs") {
            continue;
        }
        for (n, line) in &lines {
            if line.contains(".fit_items(") {
                let id = rows.iter().find(|r| r[0] == file && line.contains(&format!("\"{}\"", r[1])));
                match id {
                    Some(r) => *found.entry(format!("{file} {}", r[1])).or_default() += 1,
                    None => bad.push(format!("{file}:{n}: .fit_items( on a dropdown not in fit_items_sites.tsv")),
                }
            }
        }
    }
    for r in &rows {
        let most: usize = r[3].parse().unwrap();
        if most > 20 {
            bad.push(format!("{} {}: {most} items, more than 20", r[0], r[1]));
        }
        if !found.contains_key(&format!("{} {}", r[0], r[1])) {
            bad.push(format!("{} {}: listed but not found", r[0], r[1]));
        }
    }
    // The counts are the source's: PageColumns::MAX, and the paper list and ユーザー設定.
    assert_eq!(ibis_doc_model::PageColumns::MAX, rows.iter().find(|r| r[1] == "page-setup-columns").unwrap()[3].parse::<usize>().unwrap());
    let page_setup = std::fs::read_to_string(crates_dir().join("ibis-office-docx/src/page_setup.rs")).unwrap();
    let papers: usize = page_setup.split("const PAPERS: [(&str, i64, i64); ").nth(1).and_then(|s| s.split(']').next()).and_then(|n| n.trim().parse().ok()).expect("PAPERS");
    assert_eq!(papers + 1, rows.iter().find(|r| r[1] == "page-setup-paper").unwrap()[3].parse::<usize>().unwrap());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The text of the expression of the dropdown `id` in `text`: from `Dropdown::new("id"` to the end of its line.
fn dropdown_expression<'a>(text: &'a str, id: &str) -> &'a str {
    let at = text.find(&format!("Dropdown::new(\"{id}\"")).unwrap_or_else(|| panic!("{id}"));
    let rest = &text[at..];
    &rest[..rest.find('\n').unwrap_or(rest.len())]
}

/// T28: 段数 and 用紙サイズ have no width of their own and fit their items.
#[test]
fn page_setup_dropdowns_have_no_width_of_their_own() {
    let text = std::fs::read_to_string(crates_dir().join("ibis-office-docx/src/page_setup.rs")).unwrap();
    for id in ["page-setup-columns", "page-setup-paper"] {
        let e = dropdown_expression(&text, id);
        for bad in [".fill_width(", ".button_width(", ".wide(", ".w("] {
            assert!(!e.contains(bad), "{id}: {bad}");
        }
        assert!(e.contains(".fit_items()"), "{id}: no fit_items");
    }
}

/// T29: the calls that measure text are no more than before outside the dropdown's files (a screen measuring its longest item for a button's width fails).
#[test]
fn only_the_dropdown_measures_its_items() {
    // The other uses of these measures (text layout, menus, tables, the sheet, ...) as on the day of K0215.
    const BASELINE: &[(&str, usize)] = &[
        ("ibis-doc-service/src/tools_docx_read.rs", 2),
        ("ibis-office-app/src/export.rs", 1),
        ("ibis-office-docx/src/doc_ui.rs", 4),
        ("ibis-office-docx/src/page_view.rs", 6),
        ("ibis-office-docx/src/ruby_panel.rs", 1),
        ("ibis-office-pdf/src/render.rs", 2),
        ("ibis-office-pptx/src/clip_bar.rs", 2),
        ("ibis-office-pptx/src/thumbnails.rs", 2),
        ("ibis-office-render/src/math_view.rs", 4),
        ("ibis-office-render/src/rich_text.rs", 5),
        ("ibis-office-render/src/rotated_text.rs", 2),
        ("ibis-office-render/src/shape_view.rs", 4), // fe822fd286: the letters of a document's text, no item of a list; K0192 Phase E: shaped_line_width for Arabic/CS text layout alongside emoji measure; K0129: shaped_advances where the typeface lacks the letters (a47e87416c)
        ("ibis-office-render/src/wordart_vertical.rs", 2),
        ("ibis-office-shell/src/chrome.rs", 9), // 32ad9a1ab1: the menu search, a name and its key in a row, with the shared label_width; #447: measure_menu_text, the one place that measures a menu line (2210aa87e4)
        ("ibis-office-shell/src/chrome/data_table.rs", 1),
        ("ibis-office-shell/src/chrome/number_stepper.rs", 1),
        ("ibis-office-shell/src/chrome/segment_control.rs", 3),
        ("ibis-office-shell/src/menu_bar.rs", 7),
        ("ibis-office-xlsx/src/cell_edit.rs", 1),
        ("ibis-office-xlsx/src/formula_layout.rs", 2),
        ("ibis-office-xlsx/src/sheet_ui.rs", 3),
        ("ibis-office-xlsx/src/sheet_view.rs", 6),
    ];
    let mut bad = Vec::new();
    for (file, lines) in production() {
        if file.contains("chrome/dropdown") {
            continue;
        }
        let n = count(&lines, "label_width(") + count(&lines, "content_width(") + count(&lines, "shape_line(");
        let base = BASELINE.iter().find(|(f, _)| *f == file).map(|(_, n)| *n).unwrap_or(0);
        if n > base {
            bad.push(format!("{file}: {n} text measures, {base} before K0215"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T30: no screen works out a segment row's width by taking the label column off, beyond chart_series.rs's (D3).
#[test]
fn segment_row_width_is_not_computed_by_screens() {
    let mut bad = Vec::new();
    for (file, lines) in production() {
        if file.contains("chrome/") {
            continue;
        }
        let n = lines.iter().filter(|(_, l)| (l.contains("Mode::Proportional") && l.contains("132")) || l.contains("LabeledSegments {") && l.contains("available")).count()
            + count(&lines, "- px(132.)")
            + count(&lines, "- 132.");
        let base = if file == "ibis-office-xlsx/src/chart_series.rs" { 3 } else { 0 };
        if n > base {
            bad.push(format!("{file}: {n} widths with the label column taken off, {base} allowed"));
        }
    }
    let page_setup = std::fs::read_to_string(crates_dir().join("ibis-office-docx/src/page_setup.rs")).unwrap();
    assert!(!page_setup.contains("Mode::Proportional"), "page_setup.rs: a proportional segment");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T31: the label column is built once in control_row.rs (one `w(FIELD_WIDTH` with the label's text size), and the three rows use it.
#[test]
fn row_label_is_built_once() {
    let text = std::fs::read_to_string(crates_dir().join("ibis-office-shell/src/chrome/control_row.rs")).unwrap();
    let lines = production_source::production(&text);
    let built: Vec<usize> = lines.iter().filter(|(_, l)| l.contains(".w(FIELD_WIDTH") && (l.contains("text_size(") || l.contains("flex_none()"))).map(|(n, _)| *n).collect();
    assert_eq!(built.len(), 1, "the label column is built at lines {built:?}");
    let calls = lines.iter().filter(|(_, l)| l.contains("row_label(") && !l.contains("fn row_label(")).count();
    assert!(calls >= 3, "row_label is called {calls} times (ControlRow, SegmentControlRow, inline_row)");
}

/// T43: the seconds and the curve of a selection's motion are written once (chrome/motion.rs); the segment and the tab call it.
#[test]
fn motion_time_is_defined_once() {
    let shell = crates_dir().join("ibis-office-shell/src/chrome");
    for name in ["segment_control.rs", "tab_control.rs"] {
        let text = std::fs::read_to_string(shell.join(name)).unwrap();
        let lines = production_source::production(&text);
        assert!(!lines.iter().any(|(_, l)| l.contains("/ 0.18") || l.contains("/0.18") || l.contains("powi(3)") || l.contains("as_secs_f32() /")), "{name}: its own seconds or curve");
        assert!(text.contains("motion::selection_progress"), "{name}: does not call motion::selection_progress");
    }
    let n: usize = production().values().map(|l| count(l, "as_secs_f32() /")).sum();
    assert_eq!(n, 0, "as_secs_f32() / in the production source");
}

/// T2: in the page setup every segment row has its label (seg_row takes one), no radio group has an empty label, and the headings are only those of D1.
#[test]
fn k0215_page_setup_has_no_heading_over_one_control() {
    let text = std::fs::read_to_string(crates_dir().join("ibis-office-docx/src/page_setup.rs")).unwrap();
    let lines = production_source::production(&text);
    let made: Vec<&str> = lines.iter().filter(|(_, l)| l.contains("SegmentControlRow::new")).map(|(_, l)| *l).collect();
    assert_eq!(made.len(), 1, "one place makes the segment rows: {made:?}");
    assert!(made[0].contains(".label("), "seg_row gives each row its label");
    assert!(lines.iter().all(|(_, l)| !l.contains("seg_row()")), "a seg_row with no label");
    assert!(lines.iter().all(|(_, l)| !l.contains("radio_group_row(\"\"")), "a radio group with no label");
    let headings: Vec<String> = lines.iter().filter_map(|(_, l)| l.split("heading(\"").nth(1).and_then(|r| r.split('"').next()).map(str::to_string)).collect();
    assert_eq!(headings, ["fix.help-panels.header-footer-edge", "_xlsx.page-number"], "the headings");
}
