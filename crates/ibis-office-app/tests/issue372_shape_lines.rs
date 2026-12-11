// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #372 (d): the lines of a worksheet's text box are where Excel prints them. `test/fixtures/office-truth/372-shape-lines/text-boxes.xlsx`: text boxes of four lines "Hxg" in
//! Times New Roman, Arial, Calibri, Georgia, Cambria, Segoe UI, Verdana and Tahoma at 8 to 24 pt, a row of boxes a size, down the page (Excel 365 COM, `AddTextbox`). Excel starts the text at
//! the box's exact top and its inset and puts each baseline on a printer pixel (600 dpi) from there; ibisOffice started it at the top GPUI's layout had snapped to a device pixel,
//! 0.1 to 0.32 pt off by where the box was (Times New Roman 11 in F10: 0.15 pt). Printed by Excel for Windows' rules, which only a Windows PC has the metrics of.
#![cfg(windows)]
use std::path::Path;
use std::process::Command;

/// Excel 365's (Windows, a development PC, 2026-12-08, the workbook's PDF by COM) baselines of the lines of page 1 (x, y of each "H", pt), ordered by box column and down the page.
const EXCEL_LINES: [(f32, f32); 175] = [
    (67.82, 74.90),
    (67.82, 84.14),
    (67.82, 93.38),
    (67.82, 102.50),
    (67.82, 131.06),
    (67.82, 141.38),
    (67.82, 151.70),
    (67.82, 162.14),
    (67.82, 193.10),
    (67.82, 204.62),
    (67.82, 216.02),
    (67.82, 227.54),
    (67.82, 261.17),
    (67.82, 273.77),
    (67.82, 286.37),
    (67.82, 299.09),
    (67.82, 334.97),
    (67.82, 348.77),
    (67.82, 362.57),
    (67.82, 376.37),
    (67.82, 415.73),
    (67.82, 431.81),
    (67.82, 447.89),
    (67.82, 463.97),
    (67.82, 508.27),
    (67.82, 526.63),
    (67.82, 545.02),
    (67.82, 563.50),
    (67.82, 612.55),
    (67.82, 633.34),
    (67.82, 653.98),
    (67.82, 674.74),
    (67.82, 728.86),
    (67.82, 751.78),
    (67.82, 774.82),
    (164.78, 75.02),
    (164.78, 84.14),
    (164.78, 93.38),
    (164.78, 102.50),
    (164.78, 131.06),
    (164.78, 141.50),
    (164.78, 151.82),
    (164.78, 162.14),
    (164.78, 193.10),
    (164.78, 204.62),
    (164.78, 216.14),
    (164.78, 227.66),
    (164.78, 261.17),
    (164.78, 273.77),
    (164.78, 286.49),
    (164.78, 299.09),
    (164.78, 335.09),
    (164.78, 348.89),
    (164.78, 362.69),
    (164.78, 376.49),
    (164.78, 415.73),
    (164.78, 431.93),
    (164.78, 448.01),
    (164.78, 464.09),
    (164.78, 508.27),
    (164.78, 526.63),
    (164.78, 545.14),
    (164.78, 563.50),
    (164.78, 612.67),
    (164.78, 633.34),
    (164.78, 654.10),
    (164.78, 674.74),
    (164.78, 728.86),
    (164.78, 751.90),
    (164.78, 774.94),
    (261.65, 75.02),
    (261.65, 84.86),
    (261.65, 94.58),
    (261.65, 104.42),
    (261.65, 131.18),
    (261.65, 142.22),
    (261.65, 153.26),
    (261.65, 164.18),
    (261.65, 193.22),
    (261.65, 205.46),
    (261.65, 217.70),
    (261.65, 229.82),
    (261.65, 261.29),
    (261.65, 274.73),
    (261.65, 288.17),
    (261.65, 301.61),
    (261.65, 335.21),
    (261.65, 349.85),
    (261.65, 364.49),
    (261.65, 379.13),
    (261.65, 415.97),
    (261.65, 433.13),
    (261.65, 450.17),
    (261.65, 467.21),
    (261.65, 508.51),
    (261.65, 528.07),
    (261.65, 547.54),
    (261.65, 567.10),
    (261.65, 612.91),
    (261.65, 634.90),
    (261.65, 656.86),
    (261.65, 678.82),
    (261.65, 729.22),
    (261.65, 753.58),
    (261.65, 778.06),
    (358.51, 74.78),
    (358.51, 83.90),
    (358.51, 93.02),
    (358.51, 102.02),
    (358.51, 130.94),
    (358.51, 141.14),
    (358.51, 151.34),
    (358.51, 161.66),
    (358.51, 192.86),
    (358.51, 204.26),
    (358.51, 215.66),
    (358.51, 226.94),
    (358.51, 260.93),
    (358.51, 273.41),
    (358.51, 285.89),
    (358.51, 298.37),
    (358.51, 334.85),
    (358.51, 348.41),
    (358.51, 362.09),
    (358.51, 375.77),
    (358.51, 415.49),
    (358.51, 431.45),
    (358.51, 447.29),
    (358.51, 463.25),
    (358.51, 507.91),
    (358.51, 526.15),
    (358.51, 544.30),
    (358.51, 562.54),
    (358.51, 612.31),
    (358.51, 632.74),
    (358.51, 653.14),
    (358.51, 673.66),
    (358.51, 728.50),
    (358.51, 751.18),
    (358.51, 773.98),
    (455.50, 75.02),
    (455.50, 84.38),
    (455.50, 93.86),
    (455.50, 103.22),
    (455.50, 131.18),
    (455.50, 141.74),
    (455.50, 152.30),
    (455.50, 162.86),
    (455.50, 193.22),
    (455.50, 204.98),
    (455.50, 216.74),
    (455.50, 228.38),
    (455.50, 261.29),
    (455.50, 274.25),
    (455.50, 287.09),
    (455.50, 299.93),
    (455.50, 335.21),
    (455.50, 349.25),
    (455.50, 363.29),
    (455.50, 377.45),
    (455.50, 415.97),
    (455.50, 432.41),
    (455.50, 448.73),
    (455.50, 465.17),
    (455.50, 508.51),
    (455.50, 527.23),
    (455.50, 545.98),
    (455.50, 564.82),
    (455.50, 612.91),
    (455.50, 633.94),
    (455.50, 655.06),
    (455.50, 676.18),
    (455.50, 729.10),
    (455.50, 752.62),
    (455.50, 776.02),
];

/// Excel's baselines of the lines on page 2 of `text-boxes-reversed.xlsx` (the same boxes, 24 pt at the top and 8 pt at the bottom: 11 pt across the page break and 10, 9 and 8 pt on page 2,
/// which begins 720.72 pt down the sheet), in the same order (Excel 365, a development PC, 2026-12-08).
const EXCEL_LINES_PAGE_2: [(f32, f32); 65] = [
    (67.82, 57.26),
    (67.82, 91.34),
    (67.82, 102.86),
    (67.82, 114.26),
    (67.82, 125.78),
    (67.82, 157.44),
    (67.82, 167.78),
    (67.82, 178.10),
    (67.82, 188.54),
    (67.82, 217.61),
    (67.82, 226.85),
    (67.82, 236.09),
    (67.82, 245.21),
    (164.78, 57.26),
    (164.78, 91.34),
    (164.78, 102.86),
    (164.78, 114.38),
    (164.78, 125.90),
    (164.78, 157.44),
    (164.78, 167.90),
    (164.78, 178.22),
    (164.78, 188.54),
    (164.78, 217.73),
    (164.78, 226.85),
    (164.78, 236.09),
    (164.78, 245.21),
    (261.65, 59.78),
    (261.65, 91.46),
    (261.65, 103.70),
    (261.65, 115.94),
    (261.65, 128.06),
    (261.65, 157.56),
    (261.65, 168.62),
    (261.65, 179.66),
    (261.65, 190.58),
    (261.65, 217.73),
    (261.65, 227.57),
    (261.65, 237.29),
    (261.65, 247.13),
    (358.51, 56.54),
    (358.51, 91.10),
    (358.51, 102.50),
    (358.51, 113.90),
    (358.51, 125.18),
    (358.51, 157.32),
    (358.51, 167.54),
    (358.51, 177.74),
    (358.51, 188.06),
    (358.51, 217.49),
    (358.51, 226.61),
    (358.51, 235.73),
    (358.51, 244.73),
    (455.50, 58.10),
    (455.50, 91.46),
    (455.50, 103.22),
    (455.50, 114.98),
    (455.50, 126.62),
    (455.50, 157.56),
    (455.50, 168.14),
    (455.50, 178.70),
    (455.50, 189.26),
    (455.50, 217.73),
    (455.50, 227.09),
    (455.50, 236.57),
    (455.50, 245.93),
];

/// The baselines of every "H" on page `page` (from 0) of `pdf`, in the order of `EXCEL_LINES`.
fn line_starts(pdf: &Path, page: usize) -> Vec<(f32, f32)> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    let scene = doc.page_scene(page).expect("the page reads");
    // (A character's box is its advance by one em up from its baseline.)
    // (Lines above the page's top margin, 0.75 inch, are clipped: those of a box across the page break that page 1 shows.)
    let mut h: Vec<(f32, f32)> = scene.text_index.chars.iter().filter(|c| c.ch == 'H').map(|c| (c.rect_pt.x0, c.rect_pt.y0.max(c.rect_pt.y1))).filter(|&(_, y)| y > 54.0).collect();
    h.sort_by(|a, b| ((a.0 / 95.0).round(), a.1).partial_cmp(&((b.0 / 95.0).round(), b.1)).unwrap());
    h
}

/// Our baselines of page `page` of `name` (in `372-shape-lines`), exported to PDF, against `excel`, more than 0.18 pt (a pixel and a half of the printer) off, described.
fn lines_off(name: &str, page: usize, excel: &[(f32, f32)]) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue372-shape-lines").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = root.join("test/fixtures/office-truth/372-shape-lines").join(format!("{name}.xlsx"));
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(&file).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let ours = line_starts(&dir.join(format!("{name}.pdf")), page);
    assert_eq!(ours.len(), excel.len(), "the lines of {name}'s page {}", page + 1);
    let wrong: Vec<String> = excel
        .iter()
        .zip(&ours)
        .enumerate()
        .filter(|(_, (e, o))| (o.1 - e.1).abs() > 0.18 || (o.0 - e.0).abs() > 1.0)
        .map(|(i, (e, o))| format!("line {}: Excel ({:.2}, {:.2}), ibisOffice ({:.2}, {:.2})", i + 1, e.0, e.1, o.0, o.1))
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    wrong
}

#[test]
fn issue372_the_lines_of_a_text_box_are_where_excel_prints_them() {
    // The most left is 0.15 pt; it was 0.32.
    let wrong = lines_off("text-boxes", 0, &EXCEL_LINES);
    assert!(wrong.is_empty(), "{} of 175 lines:\n{}", wrong.len(), wrong.join("\n"));
}

/// On a later page too: the text was 0.16 to 0.32 pt above Excel's on page 2, its box where Excel prints it. The layout rounds the page's place in the window to a device pixel
/// and the page is moved back by that rounding; the text started from the unrounded place (`SlidePicture`'s `at_offset`).
#[test]
fn issue372_the_lines_of_a_text_box_on_page_2_are_where_excel_prints_them() {
    let wrong = lines_off("text-boxes-reversed", 1, &EXCEL_LINES_PAGE_2);
    assert!(wrong.is_empty(), "{} of 65 lines:\n{}", wrong.len(), wrong.join("\n"));
}
