// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #305: Excel for Windows breaks a printed cell's text with the font's pair kerning (游ゴシック's GPOS `kern`: し 246 and す 82 units of 2048 short in `折り返して表示する長い文字列`)
//! where no printed cell that is not wrapped holds a character past Latin-1, and without it where one does. The two workbooks are the same cells (five Japanese texts in ten columns of 8 to 18
//! characters, wrapped); the second has an あ in A1, which is not wrapped. Excel 365's PDFs of them, read as text by this program (`--export txt`), are `test/editing/*.excel.txt`; the lines of
//! this program's own PDFs agree with them in every line (they agreed in 40 of 48 and 31 of 49 before the print scale was taken as Excel takes it: the digit of the font at the scale and the column's width
//! in the printer's pixels at the scale, `text_items`).
use std::path::Path;
use std::process::Command;

fn lines_of_ours(root: &Path, name: &str) -> Vec<String> {
    let dir = root.join("target/issue305-kern").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = env!("CARGO_BIN_EXE_ibisOffice");
    let done = Command::new(exe).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(root.join(format!("test/editing/{name}.xlsx"))).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let done = Command::new(exe).args(["--export", "txt", "--out-dir"]).arg(&dir).arg(dir.join(format!("{name}.pdf"))).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    std::fs::read_to_string(dir.join(format!("{name}.txt"))).unwrap().lines().map(str::to_string).collect()
}

fn agreeing(root: &Path, name: &str) -> (usize, usize, Vec<bool>) {
    let ours = lines_of_ours(root, name);
    let excel: Vec<String> = std::fs::read_to_string(root.join(format!("test/editing/{name}.excel.txt"))).unwrap().lines().map(str::to_string).collect();
    assert_eq!(ours.len(), excel.len(), "{name}: the same number of lines of text");
    let same: Vec<bool> = ours.iter().zip(&excel).map(|(a, b)| a == b).collect();
    (same.iter().filter(|s| **s).count(), same.len(), same)
}

#[test]
fn a_sheet_with_no_japanese_outside_wrapped_cells_is_laid_out_with_the_pair_kerning() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (agree, total, same) = agreeing(&root, "xlsx-kerned-wrap");
    // The first text (A9's) in all ten widths is the first 9 lines of the page: every one is Excel's.
    assert!(same[..9].iter().all(|s| *s), "the first text's lines: {same:?}");
    assert_eq!(agree, total, "{agree} of {total} lines agree with Excel: {same:?}");
}

#[test]
fn a_sheet_with_japanese_in_a_cell_that_is_not_wrapped_is_laid_out_without_it() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (agree, total, same) = agreeing(&root, "xlsx-unkerned-wrap");
    // With the kerning forced on this sheet 11 of the 49 lines agreed; without it 31, and every one with the print scale as Excel takes it.
    assert_eq!(agree, total, "{agree} of {total} lines agree with Excel: {same:?}");
}

/// Calibri as the Normal font, 游ゴシック 10.5 pt text in wrapped cells of 21 widths (20 to 30 characters by halves) and two texts: every line Excel's PDF has is one of this program's
/// (the room a printed wrapped text leaves, `2 * ceil(digit / 4) + 6` pixels with the kerning, not the 21 pixels the sweep of GitHub issue #68 was once fitted with).
#[test]
fn the_wrap_of_a_sweep_of_widths_is_excels() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ours = lines_of_ours(&root, "xlsx-wrap-sweep");
    let excel: Vec<String> = std::fs::read_to_string(root.join("test/editing/xlsx-wrap-sweep.excel.txt")).unwrap().lines().map(str::to_string).collect();
    assert_eq!(ours.len(), excel.len());
    let mut missing = Vec::new();
    for (i, (a, b)) in excel.iter().zip(&ours).enumerate() {
        let ours_here: Vec<&str> = b.split(' ').collect();
        for piece in a.split(' ') {
            if !ours_here.contains(&piece) {
                missing.push((i, piece.to_string()));
            }
        }
    }
    assert!(missing.is_empty(), "lines of Excel's that this program does not have: {missing:?}");
}

/// One column of 10 kana (游ゴシック 11, the Normal font too) in 52 sheets: four widths (17.625 to 19.125) at each of 13 print scales (100 to 40 %), the scale set on the sheet. Excel 365's PDF of it
/// (`xlsx-wrap-scales.excel.txt`: a line of the page per sheet) breaks every one of them where this program does: at a scale Excel prints the font at whole pixels of the printer (`scaled_em`), the column is its
/// width in pixels times the scale rounded, and the text's padding is `2 * ceil(digit / 4) + 6` pixels of the digit of the font at that size (GitHub issue #305: kern-new.xlsx at 85 %: 10 kana of 78 pixels in a
/// column of 808 less 28).
#[test]
fn the_wrap_at_every_print_scale_is_excels() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (agree, total, same) = agreeing(&root, "xlsx-wrap-scales");
    assert_eq!(agree, total, "{agree} of {total} lines agree with Excel: {same:?}");
}
