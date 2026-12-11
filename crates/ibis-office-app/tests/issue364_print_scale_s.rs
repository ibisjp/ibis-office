// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #364, T14 and T17 (`tasks/doc/test-design/issue-364.md` section 6): the room Excel for Windows leaves under the last baseline of a cell aligned to the bottom, by the
//! workbook's Normal font (`ibis_doc_model::sheet::print_scale_s`, the measured table) and the cell's font. Every row of the table: the 102 workbooks Excel 365 printed
//! (`test/fixtures/office-truth/364-s/s-<i>.xlsx`, one per Normal font and size, 10 cell fonts each; the gaps in `2026-12-07-364-print-scale-s.tsv`), and 10 cell fonts the table was not
//! made from under 3 Normal fonts (`364-s-cells`, `2026-12-07-364-print-scale-cells.tsv`). Exported by this program, each gap (the baseline of "Ag" to the top of the border under it, in
//! printer pixels of 1/600 in) is Excel's in whole pixels. Printed by Excel for Windows' rules, which only a Windows PC has the metrics of (GDI).
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::DisplayCmd;
use std::path::Path;
use std::process::Command;

/// The gaps of a PDF, top to bottom: from each baseline of a run of text that has "Ag" down to the first horizontal line under it, in printer pixels; `None` for a baseline with no line
/// under it on its page (the last row of a page, whose border this program draws on the next page only: a separate fault, not the room under the baseline).
fn gaps(pdf: &Path) -> Vec<Option<f32>> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    let mut out = Vec::new();
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        // A character's box goes from its baseline (the glyph space's 0) to an em over it.
        let chars = &scene.text_index.chars;
        let mut baselines: Vec<f32> = chars.windows(2).filter(|w| w[0].ch == 'A' && w[1].ch == 'g').map(|w| w[0].rect_pt.y0.max(w[0].rect_pt.y1)).collect();
        // The borders: filled rectangles less than 2 pt high, their tops.
        let mut lines: Vec<f32> = scene
            .display_list
            .iter()
            .filter_map(|cmd| match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba: Some(_) } if rect.y1 - rect.y0 < 2.0 && rect.x1 - rect.x0 > 5.0 => Some(rect.y0),
                DisplayCmd::DrawPath { bounds, fill_rgba: Some(_), .. } if bounds.y1 - bounds.y0 < 2.0 && bounds.x1 - bounds.x0 > 5.0 => Some(bounds.y0),
                _ => None,
            })
            .collect();
        baselines.sort_by(f32::total_cmp);
        // Only what is inside the top margin (0.75 in): the page draws the row before it too, clipped away.
        baselines.retain(|&b| b > 54.0);
        lines.sort_by(f32::total_cmp);
        for b in baselines {
            out.push(lines.iter().find(|&&l| l > b).map(|l| (l - b) * 600.0 / 72.0));
        }
    }
    out
}

/// (workbook index, row, Normal font and size, cell font and size, Excel's gap in whole printer pixels) of a TSV of scripts/corpus/excel_print_scale_364.py.
fn truth(name: &str) -> Vec<(usize, String, i32)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth");
    std::fs::read_to_string(root.join(name))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("normal_font"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let index = f[6].trim_start_matches("s-").trim_end_matches(".pdf").parse().unwrap();
            // The PDF's gap ends at the top of Excel's border line, 0.08 of a pixel over the pixel's edge.
            (index, format!("{} {} / {} {}", f[0], f[1], f[3], f[4]), (f[5].parse::<f32>().unwrap() + 0.08).round() as i32)
        })
        .collect()
}

fn check(folder: &str, tsv: &str) {
    check_on(folder, tsv, false);
}

/// `check` with GDI or without it (`IBIS_WITHOUT_GDI`, the path of macOS, Linux and the browser: GitHub issue #364 reopened, `tasks/doc/test-design/issue-364.md` section 7).
fn check_on(folder: &str, tsv: &str, without_gdi: bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue364-s").join(folder).join(if without_gdi { "without-gdi" } else { "gdi" });
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = truth(tsv);
    let books = rows.iter().map(|r| r.0).max().unwrap() + 1;
    let mut wrong = Vec::new();
    for i in 0..books {
        let file = root.join("test/fixtures/office-truth").join(folder).join(format!("s-{i}.xlsx"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
        command.args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(&file);
        if without_gdi {
            command.env("IBIS_WITHOUT_GDI", "1");
        } else {
            command.env_remove("IBIS_WITHOUT_GDI");
        }
        let done = command.output().expect("the app runs");
        assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
        let ours = gaps(&dir.join(format!("s-{i}.pdf")));
        let excel: Vec<&(usize, String, i32)> = rows.iter().filter(|r| r.0 == i).collect();
        assert_eq!(ours.len(), excel.len(), "s-{i}: {ours:?}");
        for (o, (_, what, e)) in ours.iter().zip(excel) {
            let Some(o) = o else { continue };
            if o.round() as i32 != *e {
                wrong.push(format!("{what}: {o:.2} against Excel's {e}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} gaps differ from Excel's:\n{}", wrong.len(), wrong.join("\n"));
}

/// T14: every row of the table, 10 cell fonts each (1020 gaps).
#[test]
fn issue364_t14_every_normal_font_of_the_table() {
    check("364-s", "2026-12-07-364-print-scale-s.tsv");
}

/// T17: cell fonts the table was not made from (游明朝, Calibri, 游ゴシック, Arial, ＭＳ Ｐゴシック 11 pt, Segoe UI, Verdana, Tahoma, Yu Gothic UI 9 pt, Arial 18 pt) under Calibri 11,
/// ＭＳ Ｐゴシック 11 and 游ゴシック 11.
#[test]
fn issue364_t17_cell_fonts_not_in_the_measurements() {
    check("364-s-cells", "2026-12-07-364-print-scale-cells.tsv");
}

/// T25: T14 on the path without GDI (macOS, Linux, the browser): the same 1020 gaps (GitHub issue #364 reopened).
#[test]
fn issue364_t25_t14_without_gdi() {
    check_on("364-s", "2026-12-07-364-print-scale-s.tsv", true);
}

/// T25: T17 on the path without GDI.
#[test]
fn issue364_t25_t17_without_gdi() {
    check_on("364-s-cells", "2026-12-07-364-print-scale-cells.tsv", true);
}
