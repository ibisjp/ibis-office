// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #364, reopened 2026-12-08 (`tasks/doc/test-design/issue-364.md` section 7, T22 to T24): the rows of wrapped text Excel for Windows prints are the same where
//! there is no GDI (macOS, Linux, the browser), which work Excel's rows out of the typeface's file or the table of the typefaces Office ships. On macOS 0.8.11 printed the reporter's
//! `wrap-row-height.xlsx` 19.92, 39.12, 59.04, 78.36, 97.56 and 117.48 pt where Excel prints 18.48 to 110.90. Run on Windows twice: with GDI and with `IBIS_WITHOUT_GDI=1`, the
//! path of the other systems (`ibis_formats::font_digit::gdi_available`), so it is compared with Excel's PDF on the PC that has Excel.
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::DisplayCmd;
use std::path::Path;
use std::process::Command;

/// Excel's rows (`test/fixtures/office-truth/2026-12-08-364-wrap-rows.tsv`): (row, lines, height in pt).
fn truth() -> Vec<(u32, u32, f32)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth");
    std::fs::read_to_string(root.join("2026-12-08-364-wrap-rows.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("row"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].parse().unwrap(), f[1].parse().unwrap(), f[2].parse().unwrap())
        })
        .collect()
}

/// The PDF of the workbook exported by this program, with GDI or without it (into a folder of the test's own: the tests run at once): the centres of the horizontal borders top to bottom, and the tops and bottoms of the characters' boxes.
fn export(test: &str, without_gdi: bool) -> (Vec<f32>, Vec<(f32, f32)>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue364-wrap").join(test).join(if without_gdi { "without-gdi" } else { "gdi" });
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
    command.args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(root.join("test/fixtures/office-truth/364-wrap/wrap-rows.xlsx"));
    if without_gdi {
        command.env("IBIS_WITHOUT_GDI", "1");
    } else {
        command.env_remove("IBIS_WITHOUT_GDI");
    }
    let done = command.output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(dir.join("wrap-rows.pdf")).unwrap()).expect("our PDF opens");
    let scene = doc.page_scene(0).expect("the page reads");
    let mut lines: Vec<f32> = scene
        .display_list
        .iter()
        .filter_map(|cmd| match cmd {
            DisplayCmd::DrawRect { rect, fill_rgba: Some(_) } if rect.y1 - rect.y0 < 2.0 && rect.x1 - rect.x0 > 50.0 => Some((rect.y0 + rect.y1) / 2.0),
            DisplayCmd::DrawPath { bounds, fill_rgba: Some(_), .. } if bounds.y1 - bounds.y0 < 2.0 && bounds.x1 - bounds.x0 > 50.0 => Some((bounds.y0 + bounds.y1) / 2.0),
            _ => None,
        })
        .collect();
    lines.sort_by(f32::total_cmp);
    lines.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    // Each character's top and bottom.
    let chars = scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).map(|c| (c.rect_pt.y0.min(c.rect_pt.y1), c.rect_pt.y0.max(c.rect_pt.y1))).collect();
    (lines, chars)
}

/// T22 (with GDI) and T23 (without it): each row is Excel's height within 0.25 pt, its text is drawn in Excel's count of lines, and no character that starts in
/// the row goes over its bottom border.
fn check(test: &str, without_gdi: bool) -> Vec<f32> {
    let (lines, chars) = export(test, without_gdi);
    let rows = truth();
    assert_eq!(lines.len(), rows.len() + 1, "the borders: {lines:?}");
    let heights: Vec<f32> = lines.windows(2).map(|w| w[1] - w[0]).collect();
    let mut wrong = Vec::new();
    for ((row, n, excel), (h, w)) in rows.iter().zip(heights.iter().zip(lines.windows(2))) {
        if (h - excel).abs() > 0.25 {
            wrong.push(format!("row {row} ({n} lines): {h:.2} pt against Excel's {excel:.2}"));
        }
        let in_row: Vec<(f32, f32)> = chars.iter().copied().filter(|&(top, _)| top > w[0] && top < w[1]).collect();
        let mut drawn: Vec<f32> = in_row.iter().map(|&(_, bottom)| bottom).collect();
        drawn.sort_by(f32::total_cmp);
        drawn.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        if drawn.len() != *n as usize {
            wrong.push(format!("row {row}: {} lines drawn against Excel's {n}", drawn.len()));
        }
        if let Some(b) = in_row.iter().map(|&(_, bottom)| bottom).reduce(f32::max).filter(|&b| b > w[1] + 0.3) {
            wrong.push(format!("row {row} ({n} lines): the text goes {:.2} pt under the border", b - w[1]));
        }
    }
    let path = if without_gdi { "without GDI" } else { "with GDI" };
    assert!(wrong.is_empty(), "{path}, {} rows differ from Excel's:\n{}", wrong.len(), wrong.join("\n"));
    heights
}

#[test]
fn issue364_t22_wrapped_rows_with_gdi_are_excels() {
    check("t22", false);
}

#[test]
fn issue364_t23_wrapped_rows_without_gdi_are_excels() {
    check("t23", true);
}

/// T24: both paths print the same rows (to the printer's pixel, 0.12 pt).
#[test]
fn issue364_t24_the_paths_with_and_without_gdi_print_the_same_rows() {
    let (with, without) = (export("t24", false).0, export("t24", true).0);
    assert_eq!(with.len(), without.len());
    for (a, b) in with.iter().zip(&without) {
        assert!((a - b).abs() < 0.12, "with GDI {with:?}\nwithout {without:?}");
    }
}
