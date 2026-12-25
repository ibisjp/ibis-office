// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The height of the rows Microsoft Excel measures by their fonts.
//!
//! A row with no `customHeight` of its own is not as high as the file says (the height stored is what the program that saved
//! it measured): Excel for Windows measures it again by the fonts in it, never below the Normal font's row. Microsoft Excel 365's
//! rows of a Normal font set to each of 43 typefaces at 6 to 72 pt (`font-rows`, 11,438 rows; ppem is the size in whole pixels
//! at 96 dpi, `round(pt × 4 / 3)`; a row is `S` pixels, 0.75 pt each) follow
//!
//! `S = tmAscent + tmDescent + pad + extra`
//!
//! (`ibis_formats::font_digit::screen_row_px`, the one place of the rule: the Normal font's standard row is the same function. A `tmDescent` under 2 is taken as 2 and the em grows
//! by what it lacked: BIZ UD at 6 to 9 pt, GitHub issue #364.)
//!
//! - `tmAscent`, `tmDescent` (GDI's TEXTMETRIC at 96 dpi): `yMax` and `−yMin` of the font's `VDMX` row for the ppem, when the font
//!   has a `VDMX` group for the DEFAULT charset at 1:1 (Arial, Times New Roman, Segoe UI, Verdana, Georgia ...); otherwise
//!   `round(usWinAscent × ppem / unitsPerEm)` and `round(usWinDescent × ppem / unitsPerEm)`. Measured: GDI's values equal these for
//!   ppem 11 to 99 in 14 typefaces (the VDMX group is read as the table says; hinting needs not be run).
//! - `pad = floor(|ppem − tmAscent| + 1.5)`. Known: it equals `|ppem − tmAscent| + 1`, and with the rounded `tmAscent` (not the
//!   exact `usWinAscent × ppem / unitsPerEm`) it fits ＭＳ Ｐゴシック at 72 pt as well. Unknown: why Excel adds it, and why it is
//!   the distance from the ascent to the em that is added.
//! - `extra = 2 × max(0, floor((round(EL) − t) / 2))` with `t = 0` where `tmAscent = ppem` (the row's `pad` is 1) and `t = 1` where it is not,
//!   with the external leading
//!   `EL = max(0, hhea.lineGap + hhea.ascender − hhea.descender − usWinAscent − usWinDescent) / unitsPerEm × ppem`
//!   (GDI's tmExternalLeading is built so). Known: it is 0 for typefaces without it (Calibri, Segoe UI ...), and gives the steps of
//!   2 pixels at EL = 2.5, 4.5, 6.5 ... in Arial (ppem 77 on), Times New Roman (ppem 59 on) and SimSun (ppem 18, 33, 47, 61, 75).
//!   Unknown: why Excel adds twice the external leading in steps (the parity of the steps).
//!
//! It holds for ppem 11 to 100 in each of the 86 sizes of Calibri, Cambria, Candara, Consolas, Constantia, Corbel, Tahoma,
//! Gabriola, Cascadia Code, Bahnschrift, メイリオ, Meiryo UI, Segoe UI, Verdana, Georgia, Courier New, Palatino Linotype, Arial,
//! Times New Roman, SimSun, ＭＳ Ｐゴシック, ＭＳ ゴシック and ＭＳ 明朝 (checked against the font files of this PC's Windows;
//! the others of the 43 were checked with the earlier form of `pad` with the exact ascent, and not with this one).
//!
//! 游ゴシック and 游明朝: the formula gives 游ゴシック 11 pt (ppem 15, usWinAscent 2017, usWinDescent 619, hhea lineGap 1024:
//! 15 + 5 + 1 + 4) 25 pixels = 18.75 pt, which is Excel 365's standard height of a workbook in that font (COM measurement, 2026-11-09).
//! With `t` as above (2026-11-26, Windows scenario `xlsx::row_fit_paths_agree`: a 14 pt bold 游ゴシック row, 32 px in Excel, 30 px with `t = 1`
//! throughout) it fits the 90 sizes (ppem 11 to 100) of each of 游ゴシック and 游明朝 of `tasks/doc/m77-row-height-table.tsv`, and the other five
//! typefaces of that table as before (630 of 630). Unknown: why the step comes one pixel of EL earlier where the ascent is the em.
//! A typeface that is not installed (a stand-in's file would give the stand-in's rows) and sizes under 11 ppem (the bitmap fonts) keep the
//! height the file stores.

use std::sync::Arc;

use ibis_doc_model::{Presentation, ShapeKind};

use crate::render::font_metrics::WinRowMetrics;
use crate::render::shape_view::Resources;

/// The height of a row of `name` at `size` (hundredths of a point), in 96 dpi pixels.
fn row_pixels(res: &Resources, name: &str, size: u32) -> Option<f64> {
    row_parts(res, name, size).map(|(above, below)| f64::from(above + below))
}

/// `row_pixels` over the line's baseline and under it (`ibis_formats::font_digit::screen_row_parts`).
fn row_parts(res: &Resources, name: &str, size: u32) -> Option<(i32, i32)> {
    let name = name.trim();
    // The installed typeface's file, or the Windows values of the table of the typefaces Office ships (游ゴシック and 游明朝 where there is no GDI: macOS' own YuGothic is not Microsoft's).
    let metrics = res.excel_row_metrics(name)?;
    // A font without bitmaps of its glyphs at the size has the formula's row under 11 ppem too (Microsoft Excel 365's rows of Calibri, Arial, Times New Roman, 游ゴシック, Meiryo UI
    // and Segoe UI at 6, 6.5, 7 and 7.5 pt, ppem 8 to 10: 24 of 24 in a book of standard typeface Calibri 1; `test/editing/issue372/f15-small-rows.xlsx` is that book with Calibri 6).
    // Under 8 ppem too (GitHub issue #372 (b), `test/editing/issue372/f17-small-rows-normal1.xlsx`: the Normal font Calibri 1, so that its row is no floor; Calibri, Arial, Times New
    // Roman, 游ゴシック, Meiryo UI, Segoe UI, Tahoma and Verdana at ppem 3 to 10, 96 of 96 rows as Excel 365's fit): what looked like rows over the formula at ppem 4, 5 and 7 is the
    // formula's line keeping 2 pixels under its baseline (`screen_row_parts`: a `tmDescent` of 1 is taken as 2 and the em grows by the pixel), `ppem + 4` there. One with bitmaps
    // there (ＭＳ Ｐゴシック's strikes of 7 to 22 ppem: 1.5 pt over the formula at ppem 8 to 10; Calibri's begin at 12) has rows from 11 ppem only.
    let ppem = ppem_of(size);
    if ppem < 11.0 && !res.has_bitmaps_at(name, ppem as u32) {
        return Some(line_parts(&metrics, size));
    }
    (ppem >= 11.0).then(|| line_parts(&metrics, size))
}

/// The rows of `name` at each em in pixels (`Sheet::normal_font_rows`, for the size of the outline's buttons): the rule of `line_parts` at every em, `None` where the typeface
/// cannot be measured (as `row_parts`).
pub(crate) fn rows_by_ppem(res: &Resources, name: &str) -> Option<Arc<[u16]>> {
    let metrics = res.excel_row_metrics(name)?;
    Some(crate::shell::sheet_metrics::normal_font_rows(|ppem| {
        let (ascent, descent) = metrics.gdi_ascent_descent(ppem as u32);
        ibis_formats::font_digit::screen_row_px(ascent, descent, metrics.gdi_external_leading(ppem as u32), ppem)
    }))
}

/// The pixels to the em of `size` (hundredths of a point) on the screen, as GDI rounds it.
fn ppem_of(size: u32) -> f64 {
    (f64::from(size) / 100.0 * 4.0 / 3.0 + 0.5).floor()
}

/// The formula in the module's comment, from the font file's values.
#[cfg(test)]
fn pixels_from_metrics(m: &WinRowMetrics, size: u32) -> Option<f64> {
    let ppem = (f64::from(size) / 100.0 * 4.0 / 3.0 + 0.5).floor();
    if ppem < 11.0 {
        return None;
    }
    Some(line_pixels(m, size))
}

/// The same formula without the 11 ppem floor: the height of one line of text of the font at a size under it (the furigana's line, whose
/// size is often 6 to 9 pt; `pixels_from_metrics` does not give a row there, the bitmap fonts decide those rows).
/// The rule is `ibis_formats::font_digit::screen_row_px` (the standard row of the Normal font is the same function), from GDI's ascent, descent and external leading as
/// the file gives them (`WinRowMetrics::gdi_ascent_descent`, `gdi_external_leading`).
fn line_pixels(m: &WinRowMetrics, size: u32) -> f64 {
    let (above, below) = line_parts(m, size);
    f64::from(above + below)
}

/// `line_pixels` over the baseline and under it.
fn line_parts(m: &WinRowMetrics, size: u32) -> (i32, i32) {
    let ppem = (f64::from(size) / 100.0 * 4.0 / 3.0 + 0.5).floor() as u32;
    let (ascent, descent) = m.gdi_ascent_descent(ppem);
    ibis_formats::font_digit::screen_row_parts(ascent, descent, m.gdi_external_leading(ppem), ppem as i32)
}

/// The height of a row with no cell of its own in a sheet: the tallest of the columns' fonts (see `Sheet::column_fonts`), and of the
/// Normal font where `<cols>` leaves a column out. `None` when a column's typeface is not known.
fn sheet_floor(res: &Resources, sheet: &ibis_doc_model::Sheet, normal_name: &str, normal_size: u32, normal: f64) -> Option<f64> {
    floor_from(&sheet.column_fonts, normal, |font, size| row_pixels(res, font.as_deref().unwrap_or(normal_name), if size > 0 { size } else { normal_size }))
}

fn floor_from(column_fonts: &[(u32, u32, Option<String>, u32)], normal: f64, pixels: impl Fn(&Option<String>, u32) -> Option<f64>) -> Option<f64> {
    let mut floor: f64 = 0.0;
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for (first, last, font, size) in column_fonts {
        let px = if *size == 0 && font.is_none() { normal } else { pixels(font, *size)? };
        floor = floor.max(px);
        ranges.push((*first, *last));
    }
    ranges.sort_unstable();
    let mut next = 0u32;
    for (first, last) in ranges {
        if first > next {
            break;
        }
        next = next.max(last.saturating_add(1));
    }
    if next < 16_384 {
        floor = floor.max(normal);
    }
    Some(floor)
}

/// The Normal font of a workbook (name, size in hundredths of a point): what a cell, a column or a row with no font of its own is
/// measured in. Excel's is the first font of `styles.xml` (a COM measurement: a file whose `cellXfs[0]` and first font are
/// Yu Gothic 11 and whose Normal cell style names Calibri 12 has the standard height 18.75 pt, Yu Gothic 11's row, not Calibri 12's 15.75).
pub(crate) fn normal_font(presentation: &Presentation) -> (String, u32) {
    let default = presentation.workbook.as_ref().and_then(|w| w.default_style.clone()).unwrap_or_default();
    (default.font.clone().unwrap_or_else(|| "Calibri".into()), if default.font_size > 0 { default.font_size } else { 1100 })
}

/// One line of text in `font` at `size` (hundredths of a point; 0 is the Normal size), in points: Excel's row of that font
/// (`row_pixels`). `None` where the typeface cannot be measured.
/// One line of the furigana in `font` at `size`, in points: the formula of `line_pixels` at any size (Microsoft Excel 365, Arial 6 pt: 11 px
/// by the formula, 11 measured; ＭＳ ゴシック 6 pt: 10 and 10), `None` where the typeface cannot be measured.
pub(crate) fn ruby_line_pt(res: &Resources, normal: &(String, u32), font: Option<&str>, size: u32) -> Option<f32> {
    let size = if size > 0 { size } else { normal.1 };
    let name = font.unwrap_or(&normal.0).trim();
    res.excel_row_metrics(name).map(|m| (line_pixels(&m, size) * 0.75) as f32)
}

pub(crate) fn line_pt(res: &Resources, normal: &(String, u32), font: Option<&str>, size: u32) -> Option<f32> {
    let size = if size > 0 { size } else { normal.1 };
    row_pixels(res, font.unwrap_or(&normal.0), size).map(|px| (px * 0.75) as f32)
}

/// The height of a row with nothing in it, in points, by the sheet's rule, the file's default row (`declared_pt`: the sheet's
/// `defaultRowHeight`, or `APP_DEFAULT_ROW_PT` where there is no `<sheetFormatPr>`) and the Normal font's row (`normal_row_pt`; `None` where
/// the font cannot be measured: the file's value stays). Microsoft Excel 365 for Windows' COM measurement, 27 workbooks
/// (`tasks/doc/row-height-rowprobe.txt`).
pub(crate) fn empty_row_pt(rule: ibis_doc_model::DefaultRowRule, declared_pt: f32, normal_row_pt: Option<f32>) -> f32 {
    match rule {
        ibis_doc_model::DefaultRowRule::ByFont => normal_row_pt.unwrap_or(declared_pt),
        ibis_doc_model::DefaultRowRule::AsSaved | ibis_doc_model::DefaultRowRule::CustomHeight | ibis_doc_model::DefaultRowRule::NoFormat => declared_pt,
    }
}

/// Whether the row has a cell of its own: written (`written_fonts`), a style of its own (`row_fonts`), or, with `text`, a cell.
fn row_has_data(sheet: &ibis_doc_model::Sheet, row: u32, text: bool) -> bool {
    sheet.row_fonts.contains_key(&row) || sheet.written_fonts.contains_key(&row) || (text && sheet.cells.get(sheet.cells.partition_point(|c| c.row < row)).is_some_and(|c| c.row == row))
}

/// The height Excel fits row `row` to, in points: the tallest line of any cell in it (the written ones, empty too, and the row's own
/// style), a cell of wrapped text as many lines as the drawing breaks it into (`drawn`: `sheet_view::drawn_line_counts`) and a cell of
/// text with line breaks as many as it has, never below the sheet's default row. A merged cell does not set the height of its rows.
///
/// This is the one place that says how high a row is for its content: opening a file (`fit_measured_rows`), a row's
/// 行の高さの自動調整, and the refit after an edit, a paste, a column's width or wrapping being changed all call it. `None` where a
/// typeface cannot be measured and `fallback` is false (the row then keeps the height it has); with `fallback` the default row scaled
/// by the size stands for the line. Without `text` only the fonts count (a row of a big file at opening: no cell is visited).
pub(crate) fn fitted_height_pt(sheet: &ibis_doc_model::Sheet, res: &Resources, normal: &(String, u32), row: u32, drawn: &std::collections::HashMap<(u32, u32), usize>, text: bool, fallback: bool, data_floor_pt: Option<f32>) -> Option<f32> {
    let default_pt = sheet.default_row as f32 / ibis_doc_model::EMU_PER_POINT as f32;
    let line = |font: Option<&str>, size: u32| -> Option<f32> {
        line_pt(res, normal, font, size).or_else(|| fallback.then(|| default_pt * if size > 0 { size } else { normal.1 } as f32 / normal.1.max(1) as f32))
    };
    // A row with nothing in it is the sheet's default row (Excel's: `APP_DEFAULT_ROW_PT`); one with cells is at least the row of the fonts
    // of its unwritten cells (the Normal font, the columns' fonts: `data_floor_pt`).
    let has_data = row_has_data(sheet, row, text);
    let mut height = match sheet.row_fonts.get(&row) {
        Some((font, size, _)) => line(font.as_deref(), *size)?,
        None if has_data => data_floor_pt?,
        None => default_pt,
    };
    // The tallest line of the row's own fonts and cells, without the floor of the sheet's rows: a row that takes a line for furigana is that
    // line and the furigana's, not the floor and the furigana's (Microsoft Excel 365, 游ゴシック 6 pt furigana, text in a 11 pt font: ＭＳ Ｐゴシック
    // 13.5 + 9 = 22.5 pt, Arial 14.25 + 9, Calibri 15 + 9, Meiryo UI 15.75 + 9, 游ゴシック 18.75 + 9, 游ゴシック 14: 24 + 9; where the floor of 18.75 would have
    // made the first three 27.75, #307).
    let mut own = match sheet.row_fonts.get(&row) {
        Some((font, size, _)) => line(font.as_deref(), *size)?,
        None => 0.0,
    };
    // The lines at the bottom of their cells stand on one baseline (`ibis_formats::font_digit::screen_row_parts`, GitHub issue #189): the row is at least the tallest part of
    // them over it and the tallest under it. The cells no one wrote are among them when their format is at the bottom: the row's style, or `cellXfs[0]` in the Normal font (the
    // columns' styles are not: not measured).
    let parts = |font: Option<&str>, size: u32| row_parts(res, font.unwrap_or(&normal.0), if size > 0 { size } else { normal.1 });
    let mut baseline = (0, 0);
    match sheet.row_fonts.get(&row) {
        Some((font, size, true)) => stand(&mut baseline, parts(font.as_deref(), *size)),
        None if has_data && *sheet.unwritten_on_the_baseline => stand(&mut baseline, parts(None, 0)),
        _ => {}
    }
    for (font, size, bottom) in sheet.written_fonts.get(&row).into_iter().flatten() {
        let one = line(font.as_deref(), *size)?;
        height = height.max(one);
        own = own.max(one);
        if *bottom {
            stand(&mut baseline, parts(font.as_deref(), *size));
        }
    }
    let thick = if thick_bottom(sheet, row) { THICK_BOTTOM_PT } else { 0.0 };
    height = height.max((baseline.0 + baseline.1) as f32 * PIXEL_PT);
    height += thick;
    // A row that takes a line for furigana (a cell shows it, or the row has `row/@ph`) is that much taller: the text's line plus P, which
    // depends on the furigana's font and size alone (Microsoft Excel 365: 游ゴシック 6, 9, 12, 14, 18 pt: 12, 19, 24, 29, 36 px whatever
    // the text, `tasks/doc/m121-xlsx-phonetic.md`). The formula for P is not known; the row of that font stands for it (it is 1 px over at 6,
    // 12 and 14 pt and 2 px at 18 pt for 游ゴシック), and the reader's estimate where the typeface cannot be measured. A row with
    // `customHeight` is not fitted, so it never gets it.
    let ruby = sheet.phonetic_info.rows.get(&row).map_or(0.0, |(font, size, estimate)| ruby_line_pt(res, normal, font.as_deref(), *size).unwrap_or(*estimate as f32 / 100.0));
    if !text {
        return Some(height + ruby);
    }
    let mut cells_have_lines = false;
    // Excel's most a row is (409.5 pt) cuts the text's height, never a single line of a font taller than that (Microsoft Excel 365 COM: a
    // cell of 409 pt is a row of 660.75 pt; 10 kana turned 90 degrees in 72 pt are 409.5 pt, `tasks/doc/vertical-row-cases.tsv`).
    let mut one_line = height;
    // The cells are in row-major order: the row's are found by search.
    let start = sheet.cells.partition_point(|c| c.row < row);
    for cell in sheet.cells[start..].iter().take_while(|c| c.row == row) {
        let Some(style) = sheet.styles.get(cell.style as usize) else { continue };
        let merged = sheet.merge_at(cell.row, cell.column).is_some_and(|m| m.first_row != m.last_row || m.first_column != m.last_column);
        if merged {
            continue;
        }
        // An empty cell of rotated or stacked text takes no line (Microsoft Excel 365 COM: Meiryo UI 11 pt empty, 15.75 pt horizontal,
        // 12 pt at 90, 45 and stacked: K0145, the user's organisation chart's rows of 11 pt stacked cells are 12 pt).
        if cell.text.is_empty() && style.rotation != 0 {
            continue;
        }
        // A part of the text in a larger size sets the line.
        let size = cell.runs.iter().flat_map(|r| r.iter()).filter_map(|r| r.size).max().map_or(style.font_size, |s| s.max(style.font_size));
        let one = line(style.font.as_deref(), size)?;
        one_line = one_line.max(one + thick);
        height = height.max(one + thick);
        own = own.max(one);
        // One line at the bottom stands on the row's baseline (a text of more lines is measured by its lines, as before: not measured).
        let one_line_of_text = if style.wrap { drawn.get(&(cell.row, cell.column)).copied().unwrap_or(1) <= 1 } else { !cell.text.contains('\n') };
        if style.on_the_baseline() && one_line_of_text {
            stand(&mut baseline, parts(style.font.as_deref(), size));
            let stacked = (baseline.0 + baseline.1) as f32 * PIXEL_PT;
            one_line = one_line.max(stacked + thick);
            height = height.max(stacked + thick);
        }
        if cell.text.is_empty() {
            continue;
        }
        cells_have_lines = true;
        // A stacked text (rotation 255, not wrapped) is one line of the font's row for each character, a line break among them (a character
        // for Excel's count), and 2 px (1.5 pt) over: Microsoft Excel 365 COM, AutoFit of Meiryo UI, Calibri, Arial and Yu Gothic at 9, 11, 14 and
        // 20 pt, 1 to 12 characters (Latin, kana, mixed, with a break): `n x row + 2 px` in every one (Calibri 11, 6 characters: 91.5 pt = 6 x 15 + 1.5;
        // `scripts/corpus/excel_vrow_win.ps1`, K0145 and #364 T13). Wrapped, it is the lines the drawing breaks into as for any text.
        if style.rotation == 255 && !style.wrap {
            let stacked = one * cell.text.chars().count() as f32 + STACKED_PAD_PT;
            height = height.max(stacked + thick);
            own = own.max(stacked);
            continue;
        }
        // A turned text (1 to 180: 1 to 90 up, 91 to 180 down), not wrapped, is as high as its turned extent (`rotated_text_height_px`).
        if (1..=180).contains(&style.rotation) && !style.wrap {
            let turned = rotated_text_height_px(res, normal, style, &cell.text, size, one / PIXEL_PT).map_or(0.0, |px| px as f32 * PIXEL_PT);
            height = height.max(turned + thick);
            own = own.max(turned);
            continue;
        }
        // A wrapped text turned 90 degrees (either way) or stacked lays its lines side by side across the column (`wrapped_turned_height_pt`).
        if style.wrap && matches!(style.rotation, 90 | 180 | 255) {
            let column_px = sheet.columns.get(cell.column as usize).copied().filter(|&w| w > 0).unwrap_or(sheet.default_column) as f32 / EMU_PER_PIXEL;
            if let Some(turned) = wrapped_turned_height_pt(res, normal, style, &cell.text, size, column_px, one) {
                height = height.max(turned + thick);
                own = own.max(turned);
                continue;
            }
        }
        let lines = if style.wrap { drawn.get(&(cell.row, cell.column)).copied().unwrap_or(1) } else { cell.text.split('\n').count() };
        height = height.max(one * lines.max(1) as f32 + thick);
        own = own.max(one * lines.max(1) as f32);
    }
    // With a line for furigana, a row of text is the text's line and the furigana's (not under the floor).
    let cap = super::headers::MAX_ROW_HEIGHT_PT.max(one_line + ruby);
    if ruby > 0.0 && cells_have_lines && own > 0.0 {
        return Some((own + thick + ruby).min(cap));
    }
    Some((height + ruby).min(cap))
}

/// Take a line's parts over and under the baseline (`row_parts`) into the tallest of each so far; a line whose font cannot be measured counts by its height alone.
fn stand(baseline: &mut (i32, i32), parts: Option<(i32, i32)>) {
    if let Some((over, under)) = parts {
        *baseline = (baseline.0.max(over), baseline.1.max(under));
    }
}

/// A medium border under a row makes its fitted height one pixel (0.75 pt) taller (Microsoft Excel 365 COM, xlsx-sales.xlsx: row 9, whose cells
/// have a medium bottom border, is 20.25 pt against the 19.5 pt of the rows beside it; row 2, which has no cell, is 20.25 pt too, its
/// bottom edge being row 3's top border; without that border it is 19.5 pt again; a medium border on the top of a row does not change that row:
/// `tasks/doc/m72-xlsx-sales-row-heights.md`). #M73 (Calibri 11, 游ゴシック 11/14, ＭＳ Ｐゴシック 11; under A1, over A2, under A1:B1): hair and thin
/// lines (dashed and dotted ones too) add nothing, medium (its dashed forms too), thick and double add one pixel, in every font.
const THICK_BOTTOM_PT: f32 = 0.75;

/// The 2 pixels a stacked text's row has over its characters' lines (see `fitted_height_pt`).
const STACKED_PAD_PT: f32 = 1.5;

/// Whether a row's height was made for the turned text of a cell of `style` in it: neither the file nor the person fixed it, so it is `fitted_height_pt`'s (or the one Excel fitted
/// and the file stored), which counts this text's whole length: not a merged cell's, nor that of one wrapped at an oblique angle, nor where the fitting stopped at the highest row
/// there is; the rows of an .xls stay as saved (`Sheet::rows_as_saved`), fitted by no one here. Where the drawing finds such a text longer than its row, it is the two measures of one text that differ, not a text that does not fit.
pub(crate) fn row_holds_turned_text(sheet: &ibis_doc_model::Sheet, row: u32, style: &ibis_doc_model::CellStyle, merged: bool) -> bool {
    (1..=180).contains(&style.rotation)
        && !merged
        && (!style.wrap || style.rotation % 90 == 0)
        && !sheet.custom_rows.contains(&row)
        && !*sheet.rows_as_saved
        && !sheet.row_at_limit(row)
}

/// Whether a cell of this style is measured by its text, not by its font alone: wrapped text (its lines) and turned or stacked text
/// (its turned width, its characters stacked: K0145). The reader leaves such rows out of `measured_rows`, and opening measures them
/// in the first screens.
fn measured_by_text(style: &ibis_doc_model::CellStyle) -> bool {
    style.wrap || style.rotation != 0
}

/// A pixel of the screen in points (96 dpi).
const PIXEL_PT: f32 = 0.75;

/// How high a row is for a cell of turned text (not wrapped), in pixels: the one place that says it (R2 of
/// `tasks/doc/test-design/xlsx-vertical-row-height.md`); `fitted_height_pt` calls it, so opening, the autofit command and every refit agree.
///
/// Microsoft Excel 365 for Windows (COM `Rows(i).AutoFit`, `scripts/corpus/excel_vrow_win.ps1`, 8 typefaces x 18 sizes of 6 to 48 pt,
/// `tasks/doc/vertical-row-height.tsv`): the text turned 90 degrees (either way) is `W + 2 ceil(d / 4) + 1` pixels, `W` what GDI's
/// `GetTextExtentPoint32` says the text is wide at the font's pixel size (96 dpi), `d` the widest digit of the font there; the
/// 2 ceil(d / 4) + 1 is ECMA-376's padding of a column's width, the cell's side margins (468 of 468 sizes and texts, bar the rows cut at
/// 409.5 pt). A line break does not break an unwrapped line and has the width GDI gives it in the typeface (none in the Japanese typefaces). The row is never under the one line of the font
/// (`fitted_height_pt`'s floor).
///
/// An angle between is the text and the font's line (`row_px`) turned, and the cell's two side margins (`m = ceil(d / 4)` each, the padding being
/// `2 m + 1`) turned with them, each to a whole pixel: `round(W sin + row cos) + 2 round(m sin) + 1` (`turned_extent_px`), which is `W + 2 m + 1` at
/// 90 degrees. All 744 single-line rows of `tasks/doc/vertical-row-height.tsv` at 1, 15, 30, 45 and 60 degrees (up and down) in Meiryo UI, メイリオ,
/// 游ゴシック, 游明朝, ＭＳ Ｐゴシック and the Latin texts of Calibri, Arial and Segoe UI are this to the pixel (K0145 H17; the earlier
/// `ceil((W + padding) sin + row cos)` was 1 or 2 pixels off in 358 of 620, the 45-degree rows 0.75 pt high). Kana in a Latin typeface (GDI's width
/// is not the one Excel links to) and lines broken by a line feed are not.
pub(crate) fn rotated_text_height_px(res: &Resources, normal: &(String, u32), style: &ibis_doc_model::CellStyle, text: &str, size: u32, row_px: f32) -> Option<u32> {
    let degrees = match style.rotation {
        r @ 1..=90 => f32::from(r),
        r @ 91..=180 => f32::from(r - 90),
        _ => return None,
    };
    let name = style.font.as_deref().unwrap_or(normal.0.as_str());
    let pt = f64::from(size) / 100.0;
    // The text as it is, line feeds too: GDI gives a line feed the typeface's own width (none in the Japanese typefaces, Calibri's default character in Calibri), and Excel's rows have it.
    let width = turned_text_width_px(res, name, style, text, size);
    let digit = ibis_formats::font_digit::digit_px(name, pt, 96.0);
    Some(turned_extent_px(width, digit, row_px, degrees))
}

/// EMU in a pixel of the screen (96 dpi).
const EMU_PER_PIXEL: f32 = 9525.0;

/// How high a row is for a wrapped cell of text turned 90 degrees (either way, `rotation` 90 or 180) or stacked (255), in points, in a
/// column `column_px` wide, the font's line `line_pt` high. Microsoft Excel 365 for Windows (COM AutoFit, `tasks/doc/vertical-row-cases.tsv`
/// and the wrapped rows of `tasks/doc/vertical-row-height.tsv`): the lines of such a text stand side by side across the column, each
/// a line of the font wide, so the column holds `L = floor((column - padding) / line)` of them, the padding being a column's own
/// (`2 ceil(d / 4) + 1`, ECMA-376); the text is broken into at most `L` lines as short as can be (12 kana in a column of 2 lines are
/// 2 lines of 6), and the row is the longest line's turned extent (`turned_extent_px`). Stacked, the lines are columns of characters:
/// `ceil(n / L)` characters high, each the font's line, and the 1.5 pt a stacked text has. Where no line fits the column (`L` = 0) every
/// character is a line of its own (a column of 3.125 characters: 18.75 pt at 90 degrees, 20.25 pt stacked, for 12 kana).
fn wrapped_turned_height_pt(res: &Resources, normal: &(String, u32), style: &ibis_doc_model::CellStyle, text: &str, size: u32, column_px: f32, line_pt: f32) -> Option<f32> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
    if chars.is_empty() {
        return None;
    }
    let name = style.font.as_deref().unwrap_or(normal.0.as_str());
    let pt = f64::from(size) / 100.0;
    let digit = ibis_formats::font_digit::digit_px(name, pt, 96.0);
    let padding = ibis_formats::font_digit::column_padding_px(f64::from(digit)) as f32;
    let line_px = (line_pt / PIXEL_PT).max(1.0);
    let fit = ((column_px - padding).max(0.0) / line_px).floor() as usize;
    let lines = if fit == 0 { chars.len() } else { fit };
    if style.rotation == 255 {
        return Some(line_pt * chars.len().div_ceil(lines) as f32 + STACKED_PAD_PT);
    }
    // The pieces a line may break between: a word of Latin letters (to the next space), a space, or any other character alone.
    let mut pieces: Vec<String> = Vec::new();
    for c in chars {
        match pieces.last_mut() {
            // Where no line fits, a word is broken too: every character is a line (12 kana or "ABC DEF GHI JKL" in a column of 3.125: 18.75 pt).
            Some(last) if fit > 0 && c.is_ascii_graphic() && last.chars().last().is_some_and(|p| p.is_ascii_graphic()) => last.push(c),
            _ => pieces.push(c.to_string()),
        }
    }
    let width = |t: &str| turned_text_width_px(res, name, style, t, size);
    let widths: Vec<f32> = pieces.iter().map(|p| width(p)).collect();
    // The lines of a greedy break at `limit` pixels (a piece wider than the limit is a line of its own).
    let break_at = |limit: f32| -> Vec<String> {
        let (mut out, mut line, mut used) = (Vec::new(), String::new(), 0.0f32);
        for (piece, w) in pieces.iter().zip(&widths) {
            if !line.is_empty() && used + w > limit && piece != " " {
                out.push(std::mem::take(&mut line));
                used = 0.0;
            }
            if line.is_empty() && piece == " " {
                continue;
            }
            line.push_str(piece);
            used += w;
        }
        if !line.is_empty() {
            out.push(line);
        }
        out
    };
    let (mut low, mut high) = (widths.iter().copied().fold(0.0f32, f32::max), widths.iter().sum::<f32>().max(1.0));
    while high - low > 0.5 {
        let mid = (low + high) / 2.0;
        if break_at(mid).len() <= lines {
            high = mid;
        } else {
            low = mid;
        }
    }
    let longest = break_at(high).iter().map(|l| width(l.trim_end())).fold(0.0f32, f32::max);
    Some(turned_extent_px(longest, digit, line_px, 90.0) as f32 * PIXEL_PT)
}

/// The turned box of a text `width` pixels wide whose font's widest digit is `digit` pixels and whose line is `row_px`, turned `degrees`
/// (0 to 90): `rotated_text_height_px`'s rule, apart from where the numbers come from.
pub(crate) fn turned_extent_px(width: f32, digit: u32, row_px: f32, degrees: f32) -> u32 {
    let margin = (f64::from(digit) / 4.0).ceil();
    if degrees >= 90.0 {
        return (f64::from(width) + 2.0 * margin + 1.0) as u32;
    }
    let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
    // Halves go up (a margin of 3 or 5 pixels at 30 degrees is 2 or 3 pixels: Excel's rows); the 1e-9 is for sin 30 degrees, which is 0.5 less a bit in floating point.
    let round = |v: f64| (v + 0.5 + 1e-9).floor();
    (round(f64::from(width) * sin + f64::from(row_px) * cos) + 2.0 * round(margin * sin) + 1.0) as u32
}

/// The width of `text` in the cell's font in pixels of the screen: GDI's where it measures (Windows), else the drawing's own advances.
fn turned_text_width_px(res: &Resources, name: &str, style: &ibis_doc_model::CellStyle, text: &str, size: u32) -> f32 {
    let pt = f64::from(size) / 100.0;
    // A character the typeface has no glyph for (kana in Calibri) is measured in the typeface Excel takes for it (`missing_glyph_typeface`: ＭＳ ゴシック for Calibri), as Excel does
    // (`text_width_with_fallback_at`); a Japanese typeface has its own.
    let fallback = crate::sheet_view::missing_glyph_typeface(Some(name)).unwrap_or("MS Gothic");
    if let Some(px) = ibis_formats::font_digit::text_width_with_fallback_at(name, fallback, pt, style.bold, text, 96.0) {
        return px as f32;
    }
    let mut sized = style.clone();
    sized.font_size = size;
    let shown: String = text.chars().filter(|c| !c.is_control()).collect();
    crate::sheet_view::text_width_pt(&shown, &sized, res, res.text_system()) / PIXEL_PT
}

/// The lines that make a row's bottom edge add a pixel: medium and its dashed forms, thick, double (#M73). `SlantDashDot` is a medium line
/// in Excel's table of styles (its weight is medium); hair, thin, dotted, dashed, dash-dot and dash-dot-dot are thin.
fn adds_a_pixel(line: ibis_doc_model::BorderLine) -> bool {
    use ibis_doc_model::BorderLine::*;
    matches!(line, Medium | Thick | Double | MediumDashed | MediumDashDot | MediumDashDotDot | SlantDashDot)
}

/// Whether the bottom edge of `row` is a line of medium weight or more (`adds_a_pixel`): a cell of the row has one, or a cell of the row below has one as its top (the edge
/// is shared; the row itself may have no cell).
fn thick_bottom(sheet: &ibis_doc_model::Sheet, row: u32) -> bool {
    let medium = |b: &Option<ibis_doc_model::Border>| b.as_ref().is_some_and(|b| adds_a_pixel(b.line));
    let in_row = |r: u32, pick: &dyn Fn(&ibis_doc_model::CellStyle) -> bool| {
        let start = sheet.cells.partition_point(|c| c.row < r);
        sheet.cells[start..].iter().take_while(|c| c.row == r).any(|c| sheet.styles.get(c.style as usize).is_some_and(pick))
    };
    in_row(row, &|s| medium(&s.bottom)) || in_row(row + 1, &|s| medium(&s.top))
}

/// The row of a sheet's cells that nobody wrote, in points, with its font's rows: the tallest of the Normal font's and the columns'.
pub(crate) fn data_floor_pt(res: &Resources, sheet: &ibis_doc_model::Sheet, normal: &(String, u32)) -> Option<f32> {
    let px = row_pixels(res, &normal.0, normal.1)?;
    sheet_floor(res, sheet, &normal.0, normal.1, px).map(|f| (f * 0.75) as f32)
}

/// The least a row with cells is fitted to when edited or refitted: `data_floor_pt`, and where the Normal font (or a column's) cannot be
/// measured, no more than the height the row has now. The sheet's default row stands for the rows with nothing in them (what the file
/// declares); a row of cells was given its height by the reader's estimate or by the file, and a refit that cannot measure the font
/// has no reason to lift it to the default row (F2 and Enter in a cell with no change moved a row of 游ゴシック 12 from 19.5 pt to the
/// file's 20 pt where the typeface is not installed, #fix51); it still shrinks a taller row to the default row, and grows it by what
/// is in the row.
pub(crate) fn data_floor_or_kept_pt(res: &Resources, sheet: &ibis_doc_model::Sheet, normal: &(String, u32), row: u32) -> f32 {
    let default_pt = sheet.default_row as f32 / ibis_doc_model::EMU_PER_POINT as f32;
    data_floor_pt(res, sheet, normal).unwrap_or_else(|| {
        let current = sheet.rows.get(row as usize).copied().filter(|&h| h > 0).unwrap_or(sheet.default_row);
        default_pt.min(current as f32 / ibis_doc_model::EMU_PER_POINT as f32)
    })
}

/// Set the height of each row Excel measures (`Sheet::measured_rows`) to the one `fitted_height_pt` gives, for the sheets whose fonts are
/// known. A row with nothing in it is the sheet's default row (`ibis_formats::APP_DEFAULT_ROW_PT` unless the file asks for one with
/// `customHeight`: set by the reader), a row with cells the Normal font's row at least. Every sheet at once (a file printed or measured
/// without a window); a window opens with `fit_rows_on_open`.
pub fn fit_measured_rows(presentation: &mut Presentation, res: &Resources) {
    defer_rows(presentation);
    confirm_rows(presentation, res, RowsToConfirm::All);
}

/// A workbook as it opens in a window (GitHub issue #418): only the sheet it opens at is fitted, so its first frame does not wait for the
/// text of every sheet to be laid out (a minute for 66 sheets of Japanese text in the browser); the others are marked
/// (`Sheet::rows_unconfirmed`) and fitted by `confirm_rows` after the first frame, or the moment one is shown, printed, saved or read.
pub fn fit_rows_on_open(presentation: &mut Presentation, res: &Resources) {
    defer_rows(presentation);
    // The sheet the file was left on (`workbookView/@activeTab`, hidden sheets counted), else the first.
    let active = presentation.workbook.as_deref().and_then(|wb| wb.sheets.get(wb.active_tab)).and_then(|s| s.slide).or_else(|| presentation.slides.first().map(|s| s.id));
    if let Some(active) = active {
        confirm_rows(presentation, res, RowsToConfirm::Page(active));
    }
}

/// Which sheets `confirm_rows` fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowsToConfirm {
    /// The sheet of this page (the one shown).
    Page(ibis_doc_model::SlideId),
    /// One sheet, the first not yet fitted (fitting the rest a sheet at a time after the first frame).
    Next,
    /// Every sheet.
    All,
}

fn defer_rows(presentation: &mut Presentation) {
    let pages: Vec<ibis_doc_model::SlideId> = presentation.slides.iter().map(|s| s.id).collect();
    defer_rows_of(presentation, &pages);
}

/// The sheets of `pages` left to fit (`Sheet::rows_unconfirmed`), but those not read yet (`Sheet::unread`, a workbook opened a sheet at a
/// time: their rows are left when they are read, `FormatEditor::sheets_read`).
pub fn defer_rows_of(presentation: &mut Presentation, pages: &[ibis_doc_model::SlideId]) {
    for slide in presentation.slides.iter_mut().filter(|s| pages.contains(&s.id)) {
        for shape in &mut slide.shapes {
            if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                if !*sheet.unread {
                    *Arc::make_mut(sheet).rows_unconfirmed = true;
                }
            }
        }
    }
}

/// Whether a sheet of the workbook is not yet fitted (`confirm_rows` has something to do).
pub fn rows_unconfirmed(presentation: &Presentation) -> bool {
    presentation.slides.iter().flat_map(|slide| &slide.shapes).any(|shape| matches!(&shape.kind, ShapeKind::Sheet(sheet) if *sheet.rows_unconfirmed))
}

/// How many pages have a sheet not yet fitted, or not yet read (`Sheet::unread`).
pub fn unconfirmed_pages(presentation: &Presentation) -> usize {
    presentation.slides.iter().filter(|slide| slide.shapes.iter().any(|shape| matches!(&shape.kind, ShapeKind::Sheet(sheet) if *sheet.rows_unconfirmed || *sheet.unread))).count()
}

/// THE place where a sheet's rows are fitted to what is in them after the workbook opened (GitHub issue #418) and the only one that
/// clears `Sheet::rows_unconfirmed`: what shows a sheet (`BaseEditor::set_current_slide`), prints, exports, saves, runs a command or answers
/// a program (MCP) calls it first through `BaseEditor::confirm_rows`, on the desktop and in the browser alike. Returns whether a sheet was
/// fitted. A sheet already fitted is left as it is (a row the person sized keeps its size).
pub fn confirm_rows(presentation: &mut Presentation, res: &Resources, which: RowsToConfirm) -> bool {
    confirm_rows_and_baseline(presentation, None, res, which)
}

/// `confirm_rows` on the open model and on the baseline the file is saved against (`ibis_formats::Source::baseline_to_finish`): the
/// same sheets, fitted by the same measures (measured once), so that fitting later is no change to save, as fitting at opening was not.
pub fn confirm_rows_and_baseline(presentation: &mut Presentation, baseline: Option<&mut Presentation>, res: &Resources, which: RowsToConfirm) -> bool {
    let targets = targets_of(presentation, which);
    finish_pages(presentation, baseline, res, &targets, &Measured::new())
}

/// The lines of the wrapped text of each sheet's rows measured for its fitting, by the sheet's page.
type Measured = std::collections::HashMap<ibis_doc_model::SlideId, (Vec<u32>, std::collections::HashMap<(u32, u32), usize>)>;

fn finish_pages(presentation: &mut Presentation, baseline: Option<&mut Presentation>, res: &Resources, targets: &[ibis_doc_model::SlideId], measured: &Measured) -> bool {
    let done = fit_pages(presentation, res, targets, measured);
    if done.is_empty() {
        return false;
    }
    if let Some(baseline) = baseline {
        let pages: Vec<ibis_doc_model::SlideId> = done.keys().copied().collect();
        fit_pages(baseline, res, &pages, &done);
    }
    true
}

fn targets_of(presentation: &Presentation, which: RowsToConfirm) -> Vec<ibis_doc_model::SlideId> {
    let mut targets: Vec<ibis_doc_model::SlideId> = Vec::new();
    for slide in &presentation.slides {
        let wanted = match which {
            RowsToConfirm::Page(id) => slide.id == id,
            RowsToConfirm::Next => targets.is_empty(),
            RowsToConfirm::All => true,
        };
        if wanted && slide.shapes.iter().any(|shape| matches!(&shape.kind, ShapeKind::Sheet(sheet) if *sheet.rows_unconfirmed)) {
            targets.push(slide.id);
        }
    }
    targets
}

/// The rows of the first sheet not yet fitted, measured a piece at a time ahead of its fitting (`measure_rows_step`).
#[derive(Debug)]
pub struct RowsAhead {
    slide: ibis_doc_model::SlideId,
    /// `Document::change_serial` when the last piece was measured: a change of the document since (anything but these steps) starts again.
    serial: u64,
    window: Vec<u32>,
    done: usize,
    drawn: std::collections::HashMap<(u32, u32), usize>,
    /// How many rows the next piece measures: `ROWS_PER_STEP` at first, twice as many after a piece that took under `PIECE_QUICK`, half
    /// after one over `PIECE_SLOW` (a piece costs a laying out of the rows on top of their text: pieces of 2 rows where the text is short
    /// took three times the time of the sheet measured at once).
    piece: usize,
}

/// A piece of rows measured in less than this is followed by a piece twice as big (`RowsAhead::piece`): a few such pieces in the 50 ms
/// the window gives the steps at a time.
const PIECE_QUICK: std::time::Duration = std::time::Duration::from_millis(8);

/// A piece of rows that took more than this is followed by one half as big: a step stays well under the 200 ms a window may take to answer.
const PIECE_SLOW: std::time::Duration = std::time::Duration::from_millis(25);

/// How many rows of wrapped text the first piece measures (`measure_rows_step`, then `RowsAhead::piece`; the window takes pieces for up to 50 ms, then
/// draws): a row of long Japanese text in a narrow column took up to 14 ms in the browser, a whole sheet's 100 rows up to a third of a
/// second (#418 R3, D2: no task and no gap between frames over 200 ms).
const ROWS_PER_STEP: usize = 2;

/// One step of fitting the sheets left for later after the first frame (#418), its first half: the next rows of the first sheet not yet
/// fitted are measured (into `ahead`, kept by the caller between the steps; `serial` is the document's `change_serial` now, and what was
/// measured under another serial is measured again). Returns true when a piece was measured (the step is done), false when the sheet's rows
/// are all measured (`fit_measured_ahead` fits it) or no sheet is left.
pub fn measure_rows_step(presentation: &Presentation, res: &Resources, ahead: &mut Option<RowsAhead>, serial: u64) -> bool {
    let next = presentation.slides.iter().find_map(|slide| {
        slide.shapes.iter().find_map(|shape| match &shape.kind {
            ShapeKind::Sheet(sheet) if *sheet.rows_unconfirmed => Some((slide.id, sheet)),
            _ => None,
        })
    });
    let Some((slide, sheet)) = next else {
        *ahead = None;
        return false;
    };
    if !ahead.as_ref().is_some_and(|a| a.slide == slide && a.serial == serial) {
        *ahead = Some(RowsAhead { slide, serial, window: window_rows(sheet), done: 0, drawn: Default::default(), piece: ROWS_PER_STEP });
    }
    let state = ahead.as_mut().expect("set above");
    if state.done >= state.window.len() {
        return false;
    }
    let end = (state.done + state.piece).min(state.window.len());
    let piece = state.window[state.done..end].to_vec();
    let start = crate::clock::Instant::now();
    state.drawn.extend(open_line_counts(sheet, res, &piece));
    let took = start.elapsed();
    state.done = end;
    if took < PIECE_QUICK {
        state.piece = state.piece.saturating_mul(2);
    } else if took > PIECE_SLOW {
        state.piece = (state.piece / 2).max(1);
    }
    true
}

/// The second half of a step (`measure_rows_step`): the sheet whose rows are all measured is fitted by `confirm_rows`'s own code with them
/// (on the model and the baseline: `confirm_rows_and_baseline`), the first sheet left for later without them (measured now) where `ahead`
/// has nothing. Returns whether a sheet was fitted.
pub fn fit_measured_ahead(presentation: &mut Presentation, baseline: Option<&mut Presentation>, res: &Resources, ahead: Option<RowsAhead>) -> bool {
    match ahead {
        Some(ahead) if ahead.done >= ahead.window.len() => {
            let measured = Measured::from([(ahead.slide, (ahead.window, ahead.drawn))]);
            finish_pages(presentation, baseline, res, &[ahead.slide], &measured)
        }
        _ => confirm_rows_and_baseline(presentation, baseline, res, RowsToConfirm::Next),
    }
}

/// The rows of a sheet measured by the lines of their text when it is fitted: those of the first screens with a cell of wrapped text, so that
/// opening a file of a million cells does not lay out a million cells; the others keep the height the file stores.
fn window_rows(sheet: &ibis_doc_model::Sheet) -> Vec<u32> {
    (0..OPEN_WINDOW_ROWS.min(sheet.rows.len() as u32))
        .filter(|&r| {
            sheet.rows[r as usize] > 0
                && !sheet.custom_rows.contains(&r)
                && (!*sheet.rows_as_saved || sheet.measured_rows.contains(&r))
                && {
                    let start = sheet.cells.partition_point(|c| c.row < r);
                    sheet.cells[start..].iter().take_while(|c| c.row == r).any(|c| !c.text.is_empty() && sheet.styles.get(c.style as usize).is_some_and(measured_by_text))
                }
        })
        .collect()
}

/// Fit the sheets of `targets` left for later, with the lines already measured in `measured` where the sheet's rows are the same; returns
/// the lines each fitted sheet was fitted with.
fn fit_pages(presentation: &mut Presentation, res: &Resources, targets: &[ibis_doc_model::SlideId], measured: &Measured) -> Measured {
    let mut used = Measured::new();
    let targets: Vec<ibis_doc_model::SlideId> = targets.iter().copied().filter(|id| presentation.slide(*id).is_some_and(|slide| slide.shapes.iter().any(|shape| matches!(&shape.kind, ShapeKind::Sheet(sheet) if *sheet.rows_unconfirmed)))).collect();
    if targets.is_empty() {
        return used;
    }
    let normal_font = normal_font(presentation);
    // Where the Normal font cannot be measured only the rows with nothing in them are set (to the default row); the others keep their height.
    let normal = row_pixels(res, &normal_font.0, normal_font.1);
    let font_rows = rows_by_ppem(res, &normal_font.0).map(|rows| (normal_font.1, rows));
    let emu_pt = |pt: f32| (pt as f64 * ibis_doc_model::EMU_PER_POINT as f64).round() as i64;
    for slide in presentation.slides.iter_mut().filter(|slide| targets.contains(&slide.id)) {
        let slide_id = slide.id;
        // The row tops before and after the rows are measured: the objects anchored to cells follow their rows (`follow_rows`).
        let mut moved: Option<(Vec<i64>, Vec<i64>)> = None;
        for shape in &mut slide.shapes {
            let ShapeKind::Sheet(sheet) = &mut shape.kind else { continue };
            if !*sheet.rows_unconfirmed {
                continue;
            }
            *Arc::make_mut(sheet).rows_unconfirmed = false;
            used.entry(slide_id).or_default();
            if *sheet.normal_font_rows != font_rows {
                *Arc::make_mut(sheet).normal_font_rows = font_rows.clone();
            }
            // A sheet whose every row has a wrapping cell has no `measured_rows` (the reader leaves those rows to the window below),
            // so it is skipped only when no style wraps either.
            if sheet.measured_rows.is_empty() && !sheet.styles.iter().any(|style| measured_by_text(style)) {
                continue;
            }
            let before = sheet.row_offsets();
            // What a row measures at least: the cells no one wrote take their column's style (the Normal one where the column has none,
            // so where `<cols>` does not reach all 16,384 columns), or the row's own style if it has one (`<row s customFormat>`);
            // Excel measures all the cells of a row, the written ones (empty too) and these. A sheet whose every column has a style of
            // a small font has no Normal row as its floor.
            let floor = normal.and_then(|normal| sheet_floor(res, sheet, &normal_font.0, normal_font.1, normal));
            let sheet = Arc::make_mut(sheet);
            let data_floor = floor.map(|f| (f * 0.75) as f32);
            // `<sheetFormatPr>` with no `customHeight`: the default row is the Normal font's row (the file's `defaultRowHeight` is ignored).
            if let (Some(data_floor), ibis_doc_model::DefaultRowRule::ByFont) = (data_floor, *sheet.default_row_rule) {
                sheet.default_row = emu_pt(empty_row_pt(ibis_doc_model::DefaultRowRule::ByFont, sheet.default_row as f32 / ibis_doc_model::EMU_PER_POINT as f32, Some(data_floor)));
            }
            // A row of wrapped text is measured by the lines of its text (a layout of the text): only the rows of the first screens, so
            // that opening a file of a million cells does not lay out a million cells; the others keep the height the file stores.
            let window = window_rows(sheet);
            let drawn = match measured.get(&slide_id) {
                Some((rows, drawn)) if *rows == window => drawn.clone(),
                _ => open_line_counts(sheet, res, &window),
            };
            used.insert(slide_id, (window.clone(), drawn.clone()));
            let as_saved = matches!(*sheet.default_row_rule, ibis_doc_model::DefaultRowRule::AsSaved | ibis_doc_model::DefaultRowRule::CustomHeight);
            // `<sheetFormatPr customHeight="1">` (not a converted .xls or .ods): a row with no height of its own is the default row whatever is in it; Excel fits it only when
            // asked (Microsoft Excel 365, test/editing/issue372/f13-rows-calibri11-custom.xlsx: a row of Calibri 20 is 18.75 pt as opened, 26.25 after AutoFit; without
            // `customHeight` it is 26.25 as opened). An Excel 5.0/95 workbook's rows (converted, `AsSaved` without `rows_as_saved`) are measured: Excel opens
            // `xls-biff5-wrap.xls`'s row of a 24 pt line at 39.75 pt.
            let mut rows: Vec<(u32, f32)> = if *sheet.default_row_rule == ibis_doc_model::DefaultRowRule::CustomHeight {
                let default_pt = sheet.default_row as f32 / ibis_doc_model::EMU_PER_POINT as f32;
                sheet.measured_rows.iter().map(|&r| (r, default_pt)).collect()
            } else {
                sheet.measured_rows.iter().filter(|&&r| !as_saved || row_has_data(sheet, r, false)).filter_map(|&r| fitted_height_pt(sheet, res, &normal_font, r, &drawn, false, false, data_floor).map(|h| (r, h))).collect()
            };
            rows.extend(window.iter().filter_map(|&r| fitted_height_pt(sheet, res, &normal_font, r, &drawn, true, false, data_floor).map(|h| (r, h))));
            // A row with cells but no wrapping text (formatted empty cells of a wrapping style, text on one line) is not one of the
            // `measured_rows` where the sheet has a wrapping style anywhere (the reader leaves every row with a wrapping cell out) and
            // is not in the window either; it is measured by its fonts and lines like the others (a sheet converted from an .xls keeps its rows).
            if !*sheet.rows_as_saved && sheet.styles.iter().any(measured_by_text) {
                let mut wrapped_text = std::collections::HashSet::new();
                for cell in sheet.cells.iter() {
                    if !cell.text.is_empty() && sheet.styles.get(cell.style as usize).is_some_and(measured_by_text) {
                        wrapped_text.insert(cell.row);
                    }
                }
                let measured: std::collections::HashSet<u32> = sheet.measured_rows.iter().copied().chain(window.iter().copied()).collect();
                let rest: Vec<u32> = (0..sheet.rows.len() as u32)
                    .filter(|r| sheet.rows[*r as usize] > 0 && !sheet.custom_rows.contains(r) && !measured.contains(r) && !wrapped_text.contains(r) && row_has_data(sheet, *r, false))
                    .collect();
                rows.extend(rest.into_iter().filter_map(|r| fitted_height_pt(sheet, res, &normal_font, r, &drawn, true, false, data_floor).map(|h| (r, h))));
            }
            for (row, pt) in rows {
                if let Some(h) = sheet.rows.get_mut(row as usize)
                    && *h > 0
                {
                    *h = emu_pt(pt);
                    sheet.fitted_rows.insert(row, *h);
                }
            }
            let after = sheet.row_offsets();
            if before != after {
                // The sheet's shape is its grid's size (as `fit_frame` keeps it after every command).
                shape.frame.height = sheet.rows.iter().sum();
                moved = Some((before.to_vec(), after.to_vec()));
            }
        }
        if let Some((before, after)) = moved {
            // The slide of a sheet is as high as its rows: the rows that grew (游ゴシック 11 pt fits 18.75 pt where a file written by openpyxl declares 15) take the slide's end with them, else
            // the printed pages end where the stored rows did and the last rows of the sheet are not printed (GitHub issue #364: 120 of 150 rows).
            if let (Some(size), Some(&end_before), Some(&end_after)) = (slide.size.as_mut(), before.last(), after.last()) {
                size.height = (size.height + end_after - end_before).max(0);
            }
            follow_rows(slide, &before, &after);
        }
    }
    used
}

/// The objects of a sheet's slide follow the rows when the rows are measured and change height. The reader placed them from the heights
/// the file stores (`xdr:from`/`to` row and `rowOff` against the stored rows); Excel anchors them to the cells, so each corner keeps
/// its row and its offset in the row against the new row tops. One anchored by two cells (`twoCellAnchor`, whatever its `editAs`) has both
/// corners follow; of the others, a `Free` one (`absoluteAnchor`) stays where it is and a `MoveOnly` one (`oneCellAnchor`) keeps its height. Without it a saved file would anchor the
/// object to other cells than the file's (`save::update_two_cell_corners` places the corners against the rows as they are now).
fn follow_rows(slide: &mut ibis_doc_model::Slide, before: &[i64], after: &[i64]) {
    use ibis_doc_model::ObjectPlacement;
    let remap = |y: i64| -> i64 {
        // Below the last stored row (the default rows go on there) the object moves as far as the end of the stored rows did.
        if let (Some(&end_before), Some(&end_after)) = (before.last(), after.last())
            && y >= end_before
        {
            return y + (end_after - end_before);
        }
        let i = before.partition_point(|&o| o <= y).saturating_sub(1).min(before.len().saturating_sub(2));
        match (before.get(i), after.get(i)) {
            (Some(&b), Some(&a)) => a + (y - b),
            _ => y,
        }
    };
    for shape in &mut slide.shapes {
        if matches!(shape.kind, ShapeKind::Sheet(_)) {
            continue;
        }
        let placement = slide.shape_placements.get(&shape.id).copied().unwrap_or_default();
        // One the file anchors by two cells is where its cells are whatever its `editAs` (which says only how it follows later edits): Excel opens and prints a
        // `twoCellAnchor editAs="absolute"` box over the cells of its `from` and `to` (GitHub issue #189, `test/fixtures/office-truth/189-drawings-printed`: 72.36 x 33.24 pt
        // over G3 to H5 + 10.5 pt where its file's rows are 12.75 pt and ibisOffice measures 13.5; it stayed at the rows it was read at, 0.7 pt lower and 1.3 pt taller).
        let two_cell = slide.shape_two_cell.contains(&shape.id);
        if placement == ObjectPlacement::Free && !two_cell {
            continue;
        }
        let (top, bottom) = (remap(shape.frame.y), remap(shape.frame.y + shape.frame.height));
        shape.frame.y = top;
        if placement == ObjectPlacement::MoveAndSize || two_cell {
            shape.frame.height = (bottom - top).max(0);
        }
    }
}

/// How many rows from the top of a sheet are measured by their text when it opens (about two screens).
const OPEN_WINDOW_ROWS: u32 = 100;

/// The lines the drawing breaks the wrapped text of `rows` (ascending) into, one layout for each run of consecutive rows.
fn open_line_counts(sheet: &ibis_doc_model::Sheet, res: &Resources, rows: &[u32]) -> std::collections::HashMap<(u32, u32), usize> {
    let mut drawn = std::collections::HashMap::new();
    let mut at = 0;
    while at < rows.len() {
        let first = rows[at];
        let mut last = first;
        while at + 1 < rows.len() && rows[at + 1] == last + 1 {
            at += 1;
            last = rows[at];
        }
        at += 1;
        drawn.extend(super::sheet_view::drawn_line_counts(sheet, res, first, last));
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::{line_pixels, pixels_from_metrics};
    use crate::render::font_metrics::WinRowMetrics;

    fn metrics(win: (f64, f64), hhea: (f64, f64, f64), em: f64, vdmx: Option<Vec<(u16, i16, i16)>>) -> WinRowMetrics {
        WinRowMetrics { win_ascent: win.0, win_descent: win.1, hhea_ascent: hhea.0, hhea_descent: hhea.1, hhea_line_gap: hhea.2, units_per_em: em, y_subscript_size: 0.0, y_superscript_size: 0.0, y_subscript_offset: 0.0, y_superscript_offset: 0.0, code_page_range_1: 0, vdmx, head_y_max: None, typo: None, x_avg_char_width: None }
    }

    /// Rows of Microsoft Excel 365 (font-rows: the Normal font set to the typeface, the standard row in points / 0.75): (pt × 100,
    /// pixels).
    #[test]
    fn the_formula_gives_the_rows_microsoft_excel_measured_without_a_vdmx_group() {
        let fonts: [(WinRowMetrics, [(u32, f64); 6]); 4] = [
            // Calibri
            (metrics((1950.0, 550.0), (1536.0, -512.0, 452.0), 2048.0, None), [(900, 16.0), (1100, 20.0), (1200, 21.0), (2000, 35.0), (3600, 62.0), (7200, 123.0)]),
            // ＭＳ Ｐゴシック (72 pt is ppem 96)
            (metrics((220.0, 36.0), (220.0, -36.0, 0.0), 256.0, None), [(900, 15.0), (1100, 18.0), (1200, 19.0), (2000, 32.0), (3600, 56.0), (7200, 111.0)]),
            // Tahoma
            (metrics((2049.0, 423.0), (2049.0, -423.0, 0.0), 2048.0, None), [(900, 15.0), (1100, 19.0), (1200, 20.0), (2000, 34.0), (3600, 59.0), (7200, 117.0)]),
            // SimSun (lineGap 36: the external leading adds 2 pixels from ppem 18, 4 from 33, 6 from 47 ...; ppem 18, 25, 32, 47, 60, 75)
            (metrics((220.0, 36.0), (220.0, -36.0, 36.0), 256.0, None), [(1350, 24.0), (1875, 32.0), (2400, 42.0), (3525, 61.0), (4500, 75.0), (5625, 97.0)]),
        ];
        for (m, rows) in fonts {
            for (size, px) in rows {
                assert_eq!(pixels_from_metrics(&m, size), Some(px), "winA {} size {size}", m.win_ascent);
            }
        }
    }

    /// The furigana's line under 11 ppem (Microsoft Excel 365, #M121: the row grows by the line of the furigana's font): Arial 6 pt is 11
    /// pixels and 9 pt 16 (measured 11 and 16), where a row of that font is not given (`pixels_from_metrics`). 游ゴシック 6 pt comes out 13
    /// against 12 measured: the one pixel of its known phase (module comment); 9 pt (ppem 12, the ascent is the em: `extra` steps one pixel of EL earlier) is 21, the
    /// 21 px of Excel 365 in `tasks/doc/m77-row-height-table.tsv` (it was 19 before 4324dc5b0). The estimate of a whole row (18 pt, 24 px) it replaced was
    /// 12 px over for the 6 pt lines.
    #[test]
    fn the_furigana_line_is_the_formula_below_11_ppem_too() {
        let arial = metrics((1854.0, 434.0), (1854.0, -434.0, 67.0), 2048.0, None);
        assert_eq!(pixels_from_metrics(&arial, 600), None);
        assert_eq!(line_pixels(&arial, 600), 11.0);
        assert_eq!(line_pixels(&arial, 900), 16.0);
        let yu_gothic = metrics((2017.0, 619.0), (1802.0, -455.0, 1024.0), 2048.0, None);
        assert_eq!(line_pixels(&yu_gothic, 600), 13.0);
        assert_eq!(line_pixels(&yu_gothic, 900), 21.0);
    }

    /// BIZ UDゴシック (usWinAscent 1802, usWinDescent 246, hhea the same, no line gap, 2048 to the em; BIZ UDPゴシック and the BIZ UD明朝 Medium faces have the same values):
    /// at 6 to 9 pt `tmDescent` is 1, taken as 2 with the em one pixel more (GitHub issue #364). Microsoft Excel 365's `StandardHeight` of a workbook whose Normal font is it,
    /// 6 to 10.5 pt (this PC, 2026-12-06): 9, 9.75, 9.75, 10.5, 11.25, 11.25, 12, 12, 12 and 12.75 pt.
    #[test]
    fn a_descent_of_one_pixel_is_taken_as_two() {
        let biz_ud = metrics((1802.0, 246.0), (1802.0, -246.0, 0.0), 2048.0, None);
        for (size, pt) in [(600, 9.0), (650, 9.75), (700, 9.75), (750, 10.5), (800, 11.25), (850, 11.25), (900, 12.0), (950, 12.0), (1000, 12.0), (1050, 12.75)] {
            assert_eq!(line_pixels(&biz_ud, size) * 0.75, pt, "BIZ UDゴシック {size}");
        }
    }

    /// Yu Gothic 11 pt (ppem 15; the values of YuGothR.ttc: usWinAscent 2017, usWinDescent 619, hhea ascender 1802, descender -455,
    /// lineGap 1024, 2048 to the em): 15 + 5 + 1 + 4 = 25 pixels = 18.75 pt, the standard height Microsoft Excel 365 for Windows gives a
    /// workbook whose first font is Yu Gothic 11 (COM measurement 2026-11-09: `StandardHeight` 18.75, a row of 6 lines 112.5).
    #[test]
    fn yu_gothic_11_is_25_pixels() {
        let yu_gothic = metrics((2017.0, 619.0), (1802.0, -455.0, 1024.0), 2048.0, None);
        assert_eq!(pixels_from_metrics(&yu_gothic, 1100), Some(25.0));
    }

    /// Typefaces with a VDMX group: GDI's ascent and descent are its yMax and -yMin (the rows at ppem 77, 80, 96 of Arial and 59,
    /// 80 of Times New Roman, where the external leading adds 2 pixels).
    #[test]
    fn the_formula_takes_the_ascent_and_descent_of_a_vdmx_group() {
        let arial = metrics((1854.0, 434.0), (1854.0, -434.0, 67.0), 2048.0, Some(vec![(77, 70, -17), (80, 72, -17), (96, 86, -21)]));
        for (ppem, px) in [(77u32, 97.0), (80, 100.0), (96, 120.0)] {
            assert_eq!(pixels_from_metrics(&arial, ppem * 75), Some(px), "Arial ppem {ppem}");
        }
        let times = metrics((1825.0, 443.0), (1825.0, -443.0, 87.0), 2048.0, Some(vec![(59, 53, -14), (80, 71, -19)]));
        for (ppem, px) in [(59u32, 76.0), (80, 102.0)] {
            assert_eq!(pixels_from_metrics(&times, ppem * 75), Some(px), "Times New Roman ppem {ppem}");
        }
    }

    /// Excel measures every cell of a row, the unwritten ones with their column's style: a sheet whose `<cols>` styles all 16,384
    /// columns in a small font has that font's row as its floor, not the Normal font's (the Normal font's row where a column is left out).
    #[test]
    fn the_floor_of_a_row_is_the_tallest_column_style() {
        let small = |_: &Option<String>, _: u32| Some(20.0);
        let all = vec![(0, 8, Some("a".to_string()), 900), (9, 16_383, Some("a".to_string()), 900)];
        assert_eq!(super::floor_from(&all, 25.0, small), Some(20.0));
        let gap = vec![(0, 8, Some("a".to_string()), 900), (10, 16_383, Some("a".to_string()), 900)];
        assert_eq!(super::floor_from(&gap, 25.0, small), Some(25.0));
        assert_eq!(super::floor_from(&[], 25.0, small), Some(25.0));
        let unstyled = vec![(0, 16_383, None, 0)];
        assert_eq!(super::floor_from(&unstyled, 25.0, small), Some(25.0));
        assert_eq!(super::floor_from(&all, 25.0, |_, _| None), None);
    }

    /// Excel's empty rows (COM, 27 workbooks: Normal ＭＳ Ｐゴシック 11, 游ゴシック 11, Calibri 11, with and without `<sheetFormatPr>`,
    /// `defaultRowHeight` 13.5, 14.25, 15, 18.75, `customHeight` or not).
    #[test]
    fn empty_rows_follow_the_rule_excel_measured() {
        use ibis_doc_model::DefaultRowRule::{AsSaved, ByFont, CustomHeight, NoFormat};
        let normals = [("MS PGothic", 13.5f32), ("Yu Gothic", 18.75), ("Calibri", 15.0)];
        for (name, row) in normals {
            for declared in [13.5f32, 14.25, 15.0, 18.75] {
                assert_eq!(super::empty_row_pt(CustomHeight, declared, Some(row)), declared, "{name}: customHeight keeps defaultRowHeight {declared}");
                assert_eq!(super::empty_row_pt(AsSaved, declared, Some(row)), declared, "{name}: a converted .xls keeps its DEFAULTROWHEIGHT {declared}");
                assert_eq!(super::empty_row_pt(ByFont, declared, Some(row)), row, "{name}: no customHeight, defaultRowHeight {declared} is ignored");
                assert_eq!(super::empty_row_pt(ByFont, declared, None), declared, "{name}: a font that cannot be measured leaves the file's value");
            }
            // No <sheetFormatPr>: the rows without a <row> are 18.75 whatever the Normal font.
            assert_eq!(super::empty_row_pt(NoFormat, 18.75, Some(row)), 18.75, "{name}: no sheetFormatPr");
        }
    }

    #[test]
    fn bitmap_sizes_are_not_measured() {
        let calibri = metrics((1950.0, 550.0), (1536.0, -512.0, 452.0), 2048.0, None);
        assert_eq!(pixels_from_metrics(&calibri, 700), None);
    }

    /// xlsx-sales.xlsx (Mac Excel's file): the rows Microsoft Excel 365 measured 20.25 pt against 19.5 pt (COM, `tasks/doc/m72-xlsx-sales-row-heights.md`)
    /// are the ones whose bottom edge is a medium line: row 9 by its own cells, row 2 (no cell) by row 3's top border.
    #[test]
    fn a_medium_line_under_a_row_is_found_in_its_cells_or_the_next_rows_top() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xlsx-sales.xlsx");
        let presentation = ibis_formats::read(&std::fs::read(path).unwrap()).unwrap();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&presentation.slides[0]).unwrap();
        let thick: Vec<u32> = (0..12).filter(|&r| super::thick_bottom(sheet, r)).collect();
        assert_eq!(thick, vec![1, 8], "rows 2 and 9");
        // A merged cell of one row (A1:E1, 14 pt) is a written font of its row: Excel's row 1 is the 14 pt row, merged or not.
        assert!(sheet.written_fonts.get(&0).is_some_and(|f| f.iter().any(|(_, size, _)| *size == 1400)), "{:?}", sheet.written_fonts.get(&0));
    }

    /// #M73: which lines under a row add a pixel to its height.
    #[test]
    fn lines_of_medium_weight_and_more_add_a_pixel() {
        use ibis_doc_model::BorderLine::*;
        for line in [Medium, Thick, Double, MediumDashed, MediumDashDot, MediumDashDotDot, SlantDashDot] {
            assert!(super::adds_a_pixel(line), "{line:?}");
        }
        for line in [Thin, Hair, Dotted, Dashed, DashDot, DashDotDot] {
            assert!(!super::adds_a_pixel(line), "{line:?}");
        }
    }

    // ---- K0145: turned and stacked text (tasks/doc/test-design/xlsx-vertical-row-height.md) ----

    /// The measured rows of Excel (R4: every expectation is read from the table, none is written in the test):
    /// (font, size, angle, wrap, text, row in pixels).
    fn excel_rows() -> Vec<(String, String, i32, bool, String, f32)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tasks/doc/vertical-row-height.tsv");
        let Ok(table) = std::fs::read_to_string(path) else { return Vec::new() };
        table
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("font\t"))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                Some((f[0].to_string(), f[1].to_string(), f[2].parse().ok()?, f[3] == "1", f[4].replace("\\n", "\n"), f[5].parse::<f32>().ok()? / 0.75))
            })
            .collect()
    }

    /// 90 degrees, either way: the text's width and the padding of a column's width (H1, H2, H6): the rows of Excel, all of them, in the
    /// typefaces that have the text's letters (a typeface without kana is drawn in another one, whose width this does not measure).
    #[cfg(windows)]
    #[test]
    fn h1_a_text_turned_90_degrees_is_its_width_and_the_padding_as_excel() {
        let rows = excel_rows();
        assert!(!rows.is_empty(), "tasks/doc/vertical-row-height.tsv is missing");
        let own_kana = ["Meiryo UI", "メイリオ", "游ゴシック", "游明朝", "ＭＳ Ｐゴシック"];
        let line = |font: &str, size: &str| rows.iter().find(|r| r.0 == font && r.1 == size && r.2 == 0 && !r.3).map(|r| r.5);
        let (mut checked, mut failed) = (0, Vec::new());
        for (font, size, angle, wrap, text, excel) in &rows {
            if (*angle != 90 && *angle != -90) || *wrap || *excel >= 545.0 || text.contains('\n') {
                continue;
            }
            if !own_kana.contains(&font.as_str()) && !text.is_ascii() {
                continue;
            }
            let pt: f64 = size.parse().unwrap();
            let width = ibis_formats::font_digit::text_width_at(font, pt, false, text, 96.0).unwrap() as f32;
            let digit = ibis_formats::font_digit::max_digit_px(font, pt, 96.0).unwrap();
            let ours = super::turned_extent_px(width, digit, 0.0, 90.0) as f32;
            let ours = ours.max(line(font, size).unwrap_or(0.0));
            checked += 1;
            if (ours - excel).abs() > 0.01 {
                failed.push(format!("{font} {size} pt {angle} {text}: {ours} px, Excel {excel}"));
            }
        }
        assert!(checked > 300, "only {checked} rows checked");
        assert!(failed.is_empty(), "{} of {checked} rows differ: {:?}", failed.len(), &failed[..failed.len().min(8)]);
    }

    /// An angle between (H1, H17): the turned text and line with the two side margins turned, each to a whole pixel, is Excel's row in every
    /// measured text at 1, 15, 30, 45 and 60 degrees, up and down, in the typefaces that have the text's letters; a line feed is no width there too.
    #[cfg(windows)]
    #[test]
    fn h17_a_text_turned_between_is_excels_row_to_the_pixel() {
        let rows = excel_rows();
        let own_kana = ["Meiryo UI", "メイリオ", "游ゴシック", "游明朝", "ＭＳ Ｐゴシック"];
        let line = |font: &str, size: &str| rows.iter().find(|r| r.0 == font && r.1 == size && r.2 == 0 && !r.3).map(|r| r.5);
        let (mut checked, mut failed) = (0, Vec::new());
        for (font, size, angle, wrap, text, excel) in &rows {
            if ![1, 15, 30, 45, 60].contains(&angle.abs()) || *wrap || *excel >= 545.0 {
                continue;
            }
            if !own_kana.contains(&font.as_str()) && !text.is_ascii() {
                continue;
            }
            let Some(row) = line(font, size) else { continue };
            let pt: f64 = size.parse().unwrap();
            let width = ibis_formats::font_digit::text_width_at(font, pt, false, text, 96.0).unwrap() as f32;
            let digit = ibis_formats::font_digit::max_digit_px(font, pt, 96.0).unwrap();
            let ours = super::turned_extent_px(width, digit, row, angle.abs() as f32) as f32;
            checked += 1;
            if (ours - excel).abs() > 0.01 {
                failed.push(format!("{font} {size} pt {angle} {text}: {ours} px, Excel {excel}"));
            }
        }
        assert!(checked > 400, "only {checked} rows checked");
        assert!(failed.is_empty(), "{} of {checked} rows differ: {:?}", failed.len(), &failed[..failed.len().min(8)]);
    }

    /// Kana in a Latin typeface (Calibri, Arial), turned (H17): Excel measures the characters the typeface lacks in ＭＳ ゴシック, the line being the
    /// stacked one-kana row's less its 2 px, and a line feed has Calibri's or Arial's own GDI width. Every measured row is Excel's.
    #[cfg(windows)]
    #[test]
    fn h17_kana_in_a_latin_typeface_are_measured_in_ms_gothic() {
        let rows = excel_rows();
        let line = |font: &str, size: &str| rows.iter().find(|r| r.0 == font && r.1 == size && r.2 == -4166 && !r.3 && r.4 == "あ").map(|r| r.5 - 2.0);
        let (mut checked, mut failed) = (0, Vec::new());
        for (font, size, angle, wrap, text, excel) in &rows {
            if !["Calibri", "Arial"].contains(&font.as_str()) || text.is_ascii() || *wrap || *excel >= 545.0 || [0, -4166].contains(angle) {
                continue;
            }
            let Some(row) = line(font, size) else { continue };
            let pt: f64 = size.parse().unwrap();
            let fallback = crate::sheet_view::missing_glyph_typeface(Some(font)).unwrap_or("MS Gothic");
            let width = ibis_formats::font_digit::text_width_with_fallback_at(font, fallback, pt, false, text, 96.0).unwrap() as f32;
            let digit = ibis_formats::font_digit::max_digit_px(font, pt, 96.0).unwrap();
            let ours = (super::turned_extent_px(width, digit, row, angle.unsigned_abs().min(90) as f32) as f32).max(if angle.abs() == 90 { row } else { 0.0 });
            checked += 1;
            if (ours - excel).abs() > 0.01 {
                failed.push(format!("{font} {size} pt {angle} {text}: {ours} px, Excel {excel}"));
            }
        }
        assert!(checked > 300, "only {checked} rows checked");
        assert!(failed.is_empty(), "{} of {checked} rows differ: {:?}", failed.len(), &failed[..failed.len().min(8)]);
    }

    /// The rule without the font (pure, any OS): Meiryo UI 11 pt, 12 kana of 12 px (digit 9 px): 113.25 pt = 151 px; one kana is the font's own line.
    #[test]
    fn the_turned_box_of_90_degrees_is_the_width_and_the_padding() {
        assert_eq!(super::turned_extent_px(144.0, 9, 21.0, 90.0), 151);
        assert_eq!(super::turned_extent_px(144.0, 9, 21.0, 45.0), 122);
        // Between, the side margins (3 px at digit 9) turn to whole pixels, halves up: 1.5 px each at 30 degrees are 2 (H17).
        assert_eq!(super::turned_extent_px(0.0, 9, 0.0, 30.0), 5);
        // padding 2 ceil(d / 4) + 1: ECMA-376's, 5 px at digit 7 (Calibri 11).
        assert_eq!(super::turned_extent_px(0.0, 7, 0.0, 90.0), 5);
        assert_eq!(super::turned_extent_px(0.0, 8, 0.0, 90.0), 5);
        assert_eq!(super::turned_extent_px(0.0, 9, 0.0, 90.0), 7);
    }

    /// The rust files of this crate that make up the program (not the tests), as (path, text).
    fn program_sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "tests") {
                        walk(&path, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push((path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out
    }

    /// R1: the height of a row for its content is said by `fitted_height_pt` alone. The files that call it are the ones that give a row its
    /// height (opening: `row_fit.rs`; the autofit command and the refit after an edit: `headers.rs`); no other file turns text into a height.
    #[test]
    fn r1_one_function_fits_a_row() {
        let sources = program_sources();
        let mut callers: Vec<&str> = sources.iter().filter(|(_, t)| t.contains("fitted_height_pt(")).map(|(n, _)| n.as_str()).collect();
        callers.sort();
        assert_eq!(callers, vec!["headers.rs", "row_fit.rs"], "the files that call fitted_height_pt");
        // The autofit command makes no height of its own: its body names no rotation, no angle and counts no character.
        let headers = &sources.iter().find(|(n, _)| n == "headers.rs").unwrap().1;
        let from = headers.find("fn fit_rows_commands_for").unwrap();
        let body = &headers[from..from + headers[from..].find("pub(crate) fn auto_fit_commands").unwrap()];
        for word in ["rotation", "sin()", "cos()", "to_radians", "chars().count()"] {
            assert!(!body.contains(word), "fit_rows_commands_for has its own height formula ({word})");
        }
        // The pieces of the formula are named in row_fit.rs only.
        for (name, text) in &sources {
            if name != "row_fit.rs" {
                for piece in ["STACKED_PAD_PT", "rotated_text_height_px", "turned_extent_px"] {
                    assert!(!text.contains(piece), "{name} uses {piece}");
                }
            }
        }
    }

    /// R2: how high turned text is, is `turned_extent_px`'s alone: the other files that turn things by an angle (the drawing of the text,
    /// the format panel) do not make a row's height (they do not call a fitted height or set a row's size).
    #[test]
    fn r2_one_rotated_text_extent() {
        let sources = program_sources();
        for (name, text) in &sources {
            if name == "row_fit.rs" || !text.contains("to_radians") {
                continue;
            }
            assert!(!text.contains("SetRowHeight") && !text.contains("fitted_height_pt"), "{name} turns text and sets a row's height");
        }
    }

    /// R4: the table the tests read is there and has the measured angles, typefaces and sizes of the test design (H1).
    #[test]
    fn r4_expectations_come_from_the_table() {
        let rows = excel_rows();
        assert!(rows.len() > 4000, "{} rows", rows.len());
        for angle in [0, 15, 30, 45, 60, 90, -90, -45, -4166] {
            assert!(rows.iter().any(|r| r.2 == angle), "no row at {angle}");
        }
        for font in ["Meiryo UI", "メイリオ", "Calibri", "Arial", "Segoe UI", "游ゴシック", "游明朝", "ＭＳ Ｐゴシック"] {
            assert!(rows.iter().any(|r| r.0 == font), "no row of {font}");
        }
    }
}
