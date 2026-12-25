// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #464 (`tasks/doc/test-design/issue-464.md` T18〜T20): the rules that keep every way to a PDF on one road.
//!
//! - T18: whether a sheet prints its grid lines is read from a file in one place (`read_print` of the xlsx reader; .xls and
//!   .ods come to it as the xlsx's XML), and that place reads `gridLines` only: Excel ignores `gridLinesSet` and
//!   `showGridLines` when it prints (measured, `test/fixtures/issue464/golden.windows.tsv`).
//! - T19: the screen's own lines (the sheet's 枠線 on the screen, Word's 表のグリッド線・グリッド線, PowerPoint's グリッド線) are read
//!   only by the files listed here, each for a reason; where one is drawn, the same line says it is not the print (`print`).
//! - T20: every PDF is made by `export::export` with the options `export_options` builds (the command line, the Web version);
//!   the window's export and print and the MCP server's `app_export_document` run the program's `--export`.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The `.rs` files under `dir`, without tests (`tests/`, `*tests.rs`, `scenarios.rs`).
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = entry.path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                if name != "tests" {
                    stack.push(p);
                }
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") && name != "scenarios.rs" {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The lines of a file before its `#[cfg(test)]` module.
fn code_lines(path: &Path) -> Vec<(usize, String)> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().enumerate().take_while(|(_, l)| !l.trim_start().starts_with("#[cfg(test)]")).filter(|(_, l)| !l.trim_start().starts_with("//")).map(|(i, l)| (i + 1, l.to_string())).collect()
}

fn rel(p: &Path) -> String {
    p.strip_prefix(root()).unwrap_or(p).to_string_lossy().replace('\\', "/").trim_start_matches("./").trim_start_matches("../").to_string()
}

fn all_crate_sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root().join("crates")).unwrap().flatten() {
        let src = entry.path().join("src");
        if src.is_dir() {
            out.extend(sources(&src));
        }
    }
    out
}

/// T18 (a): the attribute `gridLines` of `<printOptions>` is read by one line of the readers: the xlsx reader's `read_print`.
#[test]
fn issue464_t18_print_gridlines_read_in_one_place() {
    let mut hits = Vec::new();
    for f in all_crate_sources() {
        for (n, l) in code_lines(&f) {
            if l.contains("\"gridLines\"") && (l.contains("attr") || l.contains("attribute")) && !rel(&f).contains("/save/") {
                hits.push(format!("{}:{n}", rel(&f)));
            }
        }
    }
    assert_eq!(hits.len(), 1, "印刷の枠線を読む所は 1 か所（xlsx の read_print）：{hits:#?}");
    assert!(hits[0].starts_with("crates/ibis-formats/src/xlsx.rs:"), "{hits:#?}");
}

/// T18 (b): the readers do not take `gridLinesSet` for printing the grid (Excel prints by `gridLines` alone: #464).
#[test]
fn issue464_t18b_grid_lines_set_is_not_read_for_printing() {
    let mut hits = Vec::new();
    for f in all_crate_sources() {
        if rel(&f).contains("/save/") {
            continue;
        }
        for (n, l) in code_lines(&f) {
            if l.contains("\"gridLinesSet\"") {
                hits.push(format!("{}:{n}: {}", rel(&f), l.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "読みで gridLinesSet を見ている：{hits:#?}");
}

/// Files that may read a screen-only line flag, and why. A new reader is to be added here with its reason, and if it draws, with `print` on the line.
const SCREEN_FLAG_READERS: &[(&str, &str)] = &[
    ("crates/ibis-office-xlsx/src/sheet_view.rs", "draws the sheet: the screen's grid only when not printing"),
    ("crates/ibis-office-xlsx/src/context_menu.rs", "the menu's check of 枠線"),
    ("crates/ibis-office-xlsx/src/toolbar.rs", "the toolbar's check of 枠線"),
    ("crates/ibis-office-xlsx/src/custom_views.rs", "a custom view keeps the screen's settings"),
    ("crates/ibis-office-xlsx/src/copy_picture.rs", "図としてコピー「画面に合わせる」 copies what the screen shows"),
    ("crates/ibis-office-docx/src/page_view.rs", "draws the page: the table grid lines only when not printing"),
    ("crates/ibis-office-docx/src/doc_ui.rs", "the screen's grid of the document"),
    ("crates/ibis-office-docx/src/menu_items.rs", "the menu's check of グリッド線"),
    ("crates/ibis-office-docx/src/ruler_panel.rs", "the panel's check of グリッド線"),
    ("crates/ibis-office-docx/src/toolbar.rs", "the menu's check of 表のグリッド線の表示"),
    ("crates/ibis-office-pptx/src/master_view.rs", "keeps the slide view's grid settings across the master view"),
    ("crates/ibis-office-pptx/src/slide_view.rs", "hands the screen's settings to the slide's view"),
    ("crates/ibis-office-render/src/shape_view.rs", "the field of the drawing's resources"),
    ("crates/ibis-office-shell/src/shape_editing.rs", "the state of PowerPoint's グリッド線"),
    ("crates/ibis-office-shell/src/tab_document.rs", "the state of Word's グリッド線"),
    ("crates/ibis-office-shell/src/editor.rs", "the state moved between windows"),
    ("crates/ibis-doc-model/src/sheet_command.rs", "a CSV's import sets the view's grid lines (not the print's)"),
    ("crates/ibis-doc-service/src/tools_xlsx_read.rs", "the MCP server reports the view's grid lines (print_gridlines is the print's)"),
    ("crates/ibis-formats/src/xls_write.rs", "writes the view's grid lines to the .xls window record"),
];

const DRAWING_FILES: &[&str] = &["crates/ibis-office-xlsx/src/sheet_view.rs", "crates/ibis-office-docx/src/page_view.rs"];

fn reads_screen_flag(line: &str) -> bool {
    let sheet_screen = (line.contains("sheet.grid_lines") || line.contains("s.grid_lines")) && !line.contains("print.grid_lines");
    sheet_screen || line.contains("table_gridlines") || line.contains("gridlines_open") || line.contains("shape_edit.gridlines")
}

/// T19: the screen-only lines are read by the files of `SCREEN_FLAG_READERS` alone (none of the export's), and where they are drawn the line says `print`.
#[test]
fn issue464_t19_screen_lines_never_reach_the_print() {
    let allowed: Vec<&str> = SCREEN_FLAG_READERS.iter().map(|(f, _)| *f).collect();
    let mut wrong = Vec::new();
    for f in all_crate_sources() {
        let name = rel(&f);
        for (n, l) in code_lines(&f) {
            if !reads_screen_flag(&l) {
                continue;
            }
            if !allowed.contains(&name.as_str()) {
                wrong.push(format!("{name}:{n}: 一覧に無いファイルが画面だけの線を読む：{}", l.trim()));
            } else if DRAWING_FILES.contains(&name.as_str()) && (l.contains(" if ") || l.contains("if !") || l.contains("&&")) && !l.contains("print") {
                wrong.push(format!("{name}:{n}: 描く条件に print が無い：{}", l.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Whether the line names the export's `Format::Pdf` (not `SaveFormat::PdfOriginal`, `DocxConvertFormat::Pdf` and the like).
fn names_export_pdf(line: &str) -> bool {
    line.match_indices("Format::Pdf").any(|(at, m)| {
        let before = line[..at].chars().next_back();
        let after = line[at + m.len()..].chars().next();
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// T20: the PDF's options are built by `export_options` alone: `Format::Pdf` is named outside `export.rs` only by the command line (`lib.rs`) and the
/// Web version (`web_pdf.rs`); the window's export and print (`file_actions.rs`) and the MCP server (`tools_app.rs`) run `--export`; the export draws with `resources.print = true`.
#[test]
fn issue464_t20_every_pdf_goes_through_export() {
    let mut named = Vec::new();
    for f in all_crate_sources() {
        let name = rel(&f);
        if name.ends_with("crates/ibis-office-app/src/export.rs") {
            continue;
        }
        for (n, l) in code_lines(&f) {
            if names_export_pdf(&l) {
                named.push(format!("{name}:{n}"));
            }
        }
    }
    let unexpected: Vec<&String> = named.iter().filter(|h| !h.starts_with("crates/ibis-office-app/src/lib.rs:") && !h.starts_with("crates/ibis-office-app/src/web_pdf.rs:")).collect();
    assert!(unexpected.is_empty(), "PDF の書き出しの別の道：{unexpected:#?}");
    let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap();
    assert!(read("crates/ibis-office-shell/src/file_actions.rs").contains("[\"--export\", export_format"), "窓の PDF の書き出しと印刷は --export を回す");
    assert!(read("crates/ibis-doc-service/src/service.rs").contains("app_export_document") && read("crates/ibis-doc-service/src/tools_app.rs").contains("--export"), "MCP は --export を回す");
    assert!(read("crates/ibis-office-app/src/export.rs").contains("resources.print = true"), "書き出しは印刷として描く");
}
