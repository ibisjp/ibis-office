// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #364 T7b (tasks/doc/test-design/issue-364.md section 6), looked for in the source: the MapPaperSize percents are in one table
//! (`LETTER_ON_A4_PERCENT`, crates/ibis-doc-model/src/sheet.rs) with where they were measured, and `letter_on_a4` is drawn smaller only through it.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// (1) and (2): one table, its comment saying the Excel, the day, the method and the measurements' file.
#[test]
fn the_map_paper_size_table_is_one_with_its_source() {
    let sheet = read("crates/ibis-doc-model/src/sheet.rs");
    assert_eq!(sheet.matches("const LETTER_ON_A4_PERCENT").count(), 1);
    let at = sheet.find("const LETTER_ON_A4_PERCENT").unwrap();
    let comment = &sheet[sheet[..at].rfind("\n\n").unwrap()..at];
    for said in ["16.0.20625.20174", "2026-12-07", "gen_map_paper_364.py", "excel_print_364_win.ps1", "2026-12-07-364-map-paper-size.tsv", "SHA-256", "MapPaperSize"] {
        assert!(comment.contains(said), "the table's comment says {said}");
    }
}

/// (3) and (5): no `LETTER_ON_A4` factor and no 0.95 by the side of `letter_on_a4` in the export; the drawn scale and the box in the middle both take
/// `letter_on_a4_factor`.
#[test]
fn letter_on_a4_is_drawn_smaller_only_through_the_table() {
    let export = read("crates/ibis-office-app/src/export.rs");
    assert!(!export.contains("const LETTER_ON_A4"), "no constant factor");
    for (i, line) in export.lines().enumerate() {
        if line.contains("letter_on_a4") && !line.trim_start().starts_with("//") {
            assert!(!line.contains("0.95") && !line.contains("0.9067"), "line {}: {line}", i + 1);
        }
    }
    assert!(export.matches("letter_on_a4_factor()").count() >= 2, "the drawn scale and the box in the middle");
}

/// (1), (2) and (4) for S, and T19 (S once): one table with where it was measured; the export reads it once, by the Normal font, into the sheet; the room under the last baseline is the only
/// thing that reads it, and no screen pixel's worth of the printer is written as a number beside it (`ceil(600 / 96)` stays the old path's, for a Normal font not measured, #364 R6).
#[test]
fn the_print_scale_table_is_one_and_read_once() {
    let sheet = read("crates/ibis-doc-model/src/sheet.rs");
    assert_eq!(sheet.matches("const PRINT_SCALE_S").count(), 1);
    let at = sheet.find("const PRINT_SCALE_S").unwrap();
    let comment = &sheet[sheet[..at].rfind("\n\n").unwrap()..at];
    for said in ["16.0.20625.20174", "2026-12-07", "excel_print_364_win.ps1", "excel_print_scale_364.py", "print_scale_s_364.py", "2026-12-07-364-print-scale-s.tsv", "SHA-256"] {
        assert!(comment.contains(said), "the table's comment says {said}");
    }
    let export = read("crates/ibis-office-app/src/export.rs");
    assert_eq!(export.matches("print_scale_s(").count(), 1, "the export reads the table once, by the Normal font");
    let view = read("crates/ibis-office-xlsx/src/sheet_view.rs");
    assert!(view.matches("printed_scale_s").count() >= 1 && view.lines().filter(|l| l.contains("printed_scale_s")).all(|l| l.contains("printed_bottom_below")), "only the room under the last baseline");
    let digit = read("crates/ibis-formats/src/font_digit.rs");
    assert_eq!(digit.matches("print_scale.unwrap_or(").count(), 1, "one place where S or the old 7 is taken");
    for path in ["crates/ibis-office-docx/src", "crates/ibis-office-pptx/src"] {
        for entry in std::fs::read_dir(root().join(path)).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            assert!(!text.contains("print_scale_s") && !text.contains("printed_scale_s"), "{:?}: S is the workbooks' only (T21)", entry.path());
        }
    }
}
