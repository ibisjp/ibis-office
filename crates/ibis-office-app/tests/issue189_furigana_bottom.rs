// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #189 (the 16 pt texts aligned to the bottom): a text that shows its furigana keeps at least its printed line's own part under its last baseline, where the
//! screen's room (`printed_line_parts`' third) is less, and the cell beside it without the reading keeps the screen's; under the Normal font ＭＳ 明朝 9 the screen's room of メイリオ
//! counts what its ascent has over the em. `test/fixtures/office-truth/189-furigana-bottom/furigana-bottom.xlsx`: 88 rows of 60 pt, each B with its reading shown and C the same text without,
//! aligned to the bottom (メイリオ, 游ゴシック and ＭＳ 明朝 at 10, 12, 14, 16, 18, 20 and 24 pt, the reading in the text's typeface at 5, 7, 9 and 11 pt, and four rows of 16 pt with the
//! reading in another typeface). Printed by Excel for Windows' rules, which only a Windows PC has the metrics of (GDI).
#![cfg(windows)]
use std::path::Path;
use std::process::Command;

/// How far (printer pixels of 600 dpi) Excel 365 (Windows, a development PC, 2026-12-08, the workbook's PDF by COM) prints the text of B over that of C, row by row: 1 and 4 for メイリオ 14
/// and 16 pt, 2 for 游ゴシック 16, 1 and 2 for ＭＳ 明朝 12 and 18, the same whatever the reading's typeface and size.
const EXCEL_RAISE: [i32; 88] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, //
    4, 4, 2, 2,
];

/// The rows on each page of Excel's PDF (A4, the default margins, rows of 60 pt).
const EXCEL_PAGES: [usize; 7] = [13, 13, 13, 13, 13, 13, 10];

/// The bottoms of the boxes of the texts' first character か (the readings are さしすせ), page by page, as pairs (B, C) from the top: B's are left of 120 pt.
fn text_bottoms(pdf: &Path) -> Vec<(f32, f32)> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    let mut out = Vec::new();
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        let ka: Vec<(f32, f32)> = scene.text_index.chars.iter().filter(|c| c.ch == 'か').map(|c| (c.rect_pt.x0, c.rect_pt.y0.max(c.rect_pt.y1))).collect(); // i18n-ok（試験の入力の和文）
        // Each C with the B of its row (within 2 pt), under the top margin (54 pt) and the page's first `EXCEL_PAGES` rows: the rows round a page's are drawn on it too and cut
        // away by its clip, which this reader does not look at.
        let b: Vec<f32> = ka.iter().filter(|k| k.0 < 120.0 && k.1 > 54.0).map(|k| k.1).collect();
        let mut c: Vec<f32> = ka.iter().filter(|k| k.0 >= 120.0 && k.1 > 54.0).map(|k| k.1).collect();
        c.sort_by(f32::total_cmp);
        let rows = c.into_iter().filter_map(|c| b.iter().copied().filter(|b| (b - c).abs() < 2.0).min_by(|x, y| (x - c).abs().total_cmp(&(y - c).abs())).map(|b| (b, c)));
        out.extend(rows.take(EXCEL_PAGES.get(page).copied().unwrap_or(0)));
    }
    out
}

#[test]
fn issue189_a_bottom_aligned_text_with_its_furigana_is_raised_where_excel_raises_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue189-furigana-bottom");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = root.join("test/fixtures/office-truth/189-furigana-bottom/furigana-bottom.xlsx");
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(&file).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let pairs = text_bottoms(&dir.join("furigana-bottom.pdf"));
    assert_eq!(pairs.len(), EXCEL_RAISE.len(), "88 rows of B and C");
    let wrong: Vec<String> = pairs
        .iter()
        .zip(EXCEL_RAISE)
        .enumerate()
        .filter(|(_, ((b, c), excel))| (c - b - *excel as f32 * 0.12).abs() > 0.06)
        .map(|(row, ((b, c), excel))| format!("row {}: B {:.2} pt over C, Excel's {:.2}", row + 1, c - b, excel as f32 * 0.12))
        .collect();
    assert!(wrong.is_empty(), "{} of 88 rows:\n{}", wrong.len(), wrong.join("\n"));
}
