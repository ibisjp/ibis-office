// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The worksheet's fixed measures and colours that the window's workspace draws too (the row and column headers, the selection's green,
//! the frozen panes' line): they are the workbook's, shared here so the window need not name the workbook.

/// Height of the column headers (A, B, C…), in pixels.
pub const COLUMN_HEADER_HEIGHT: f32 = 20.0;

/// Width of the row headers (1, 2, 3…), in pixels (base width for up to 4 digits).
pub const ROW_HEADER_WIDTH: f32 = 44.0;

/// The largest an outline button gets, in pixels (Microsoft 365 Excel at 96 DPI: 42 px from about 175 % up for every Normal font, `tasks/doc/requests/2026-11-26-291-outline-zoom-result.md`,
/// and 9 Normal fonts at 25 to 400 % in 2026-12-08's measure below).
const OUTLINE_BUTTON_MAX: f32 = 42.0;

/// Excel's size of an outline button (a level button or a - / + button, a square with its border, in pixels) on the screen: one pixel less than the lower of
/// - the Normal font's row at the zoom: Excel's row of the font (`ibis_formats::font_digit::screen_row_px`) where the em is the size times the zoom in pixels, rounded (as GDI
///   rounds a font's height), and
/// - the sheet's standard row at the zoom: its row at 100 % in whole pixels, times the zoom, rounded,
///
/// and not above `OUTLINE_BUTTON_MAX`. So a button fits in a standard row at every zoom, and in a sheet of high rows it is the font's size, not the row's.
/// Measured on this PC's Microsoft 365 Excel at 96 DPI (2026-12-08, GitHub issue #291, the level buttons of `tasks/scratch/291z`): 9 Normal fonts (ＭＳ Ｐゴシック 11, ＭＳ ゴシック 11, 游ゴシック 9
/// and 11, メイリオ 11, Calibri 11 and 20, Arial 10 and 16) at 25 to 400 % (18 zooms), and ＭＳ Ｐゴシック 11 and 游ゴシック 11 with every row 9, 10, 30 and 40 pt at 50 to 200 %:
/// 186 of 186 to the pixel (ＭＳ Ｐゴシック 11 at 100 %: 17; 游ゴシック 11: 24; with rows of 9 pt: 11; 游ゴシック 11 with rows of 40 pt: 24).
/// Where the Normal font cannot be measured (`Sheet::normal_font_rows` is `None`), the sheet's row alone.
pub fn outline_button_size(sheet: &ibis_doc_model::Sheet) -> f32 {
    let zoom = f64::from(sheet.zoom.unwrap_or(100)) / 100.0;
    // (A sheet made here has no default row of its own: its rows are all stored, the last one as high as a row with nothing in it.)
    let standard = if sheet.default_row > 0 { sheet.default_row } else { sheet.rows.last().copied().filter(|r| *r > 0).unwrap_or(ibis_doc_model::EMU_PER_POINT * 15) };
    let row_100 = (standard as f64 / ibis_doc_model::EMU_PER_POINT as f64 * 4.0 / 3.0 + 0.5).floor();
    let row = (row_100 * zoom + 0.5).floor().max(2.0) as i32;
    let font_row = sheet.normal_font_rows.as_ref().map(|(size, rows)| {
        let ppem = (f64::from(*size) / 100.0 * zoom * 4.0 / 3.0 + 0.5).floor().max(1.0) as usize;
        // Past the table the row is past the largest button.
        rows.get(ppem - 1).map_or(i32::MAX, |r| i32::from(*r))
    });
    ((row.min(font_row.unwrap_or(i32::MAX)) - 1) as f32).clamp(1.0, OUTLINE_BUTTON_MAX)
}

/// The rows of `Sheet::normal_font_rows`: `row(ppem)` from an em of 1 pixel up to the first row that makes a button of `OUTLINE_BUTTON_MAX` (no larger one is asked for).
pub fn normal_font_rows(row: impl Fn(i32) -> i32) -> std::sync::Arc<[u16]> {
    let mut rows = Vec::new();
    for ppem in 1..=400 {
        let r = row(ppem).clamp(0, i32::from(u16::MAX));
        rows.push(r as u16);
        if r as f32 - 1.0 >= OUTLINE_BUTTON_MAX {
            break;
        }
    }
    rows.into()
}

fn outline_depth(levels: &std::collections::BTreeMap<u32, u8>) -> u32 {
    u32::from(levels.values().copied().max().unwrap_or(0))
}

/// Whether rows or columns are grouped (the outline's strips are there).
pub fn has_outline(sheet: &ibis_doc_model::Sheet) -> bool {
    !(sheet.outline_rows.is_empty() && sheet.outline_columns.is_empty())
}

/// The outline's strip at the left of the row numbers: a level button for each level of the grouped rows and one more, and 5 px
/// (Excel at 100 %: 74 px for two levels, 97 px for three); 0 when nothing is grouped.
pub fn outline_width(sheet: &ibis_doc_model::Sheet) -> f32 {
    // Only columns grouped: Excel has no strip at the left; the columns' level buttons sit above the row numbers (#291 W1).
    if sheet.outline_rows.is_empty() {
        return 0.0;
    }
    outline_button_size(sheet) * (outline_depth(&sheet.outline_rows) + 1) as f32 + 5.0
}

/// The outline's strip above the column headers: a button for each level of the grouped columns and one more, and 2 px (Excel at 100 %: 71 px
/// for two levels). With only rows grouped, the one band of the row level buttons.
pub fn outline_height(sheet: &ibis_doc_model::Sheet) -> f32 {
    if !has_outline(sheet) {
        return 0.0;
    }
    let b = outline_button_size(sheet);
    // Only rows grouped: Excel puts the level buttons in the column headers' own band (no strip above it); the band is as high as a button and its 2 px.
    // Our headers are lower than a button, so the strip is only what the band lacks.
    if sheet.outline_columns.is_empty() {
        return (b + 2.0 - COLUMN_HEADER_HEIGHT).max(0.0);
    }
    b * (outline_depth(&sheet.outline_columns) + 1) as f32 + outline_extra(sheet).1
}

/// What the columns' level buttons are further from the row numbers' start (x), and the strip higher (y), than the buttons themselves, as measured on Excel
/// (#291 W1). y: 3 px at every zoom from 25 to 400 % (the strip is 3 buttons + 3 px). x: 5 px at 100 %; Excel's own x is 1..6 px up to 175 % and then
/// grows with the row numbers' width (9 px at 200 %, 39 px at 400 %), which the window does not follow: this is the 100 % value times the zoom, rounded.
pub fn outline_extra(sheet: &ibis_doc_model::Sheet) -> (f32, f32) {
    ((5.0 * f32::from(sheet.zoom.unwrap_or(100)) / 100.0).round(), 3.0)
}

/// Height of the column headers with the outline's strip above them.
pub fn column_header_height(sheet: &ibis_doc_model::Sheet) -> f32 {
    COLUMN_HEADER_HEIGHT + outline_height(sheet)
}

/// Width of the row headers with the outline's strip at their left.
pub fn row_header_width(sheet: &ibis_doc_model::Sheet) -> f32 {
    row_number_width(sheet) + outline_width(sheet)
}

/// The room the row headers take at the left of the cells, and at their right: they are at the left, and at the right of a sheet that runs right to left (K0129 T51;
/// `ibis_office_base::text_direction` says which side).
pub fn row_header_room(sheet: &ibis_doc_model::Sheet) -> (f32, f32) {
    use ibis_office_base::text_direction::{Direction, Side};
    let width = if sheet.headings { row_header_width(sheet) } else { 0.0 };
    match Direction::from_right_to_left(sheet.right_to_left).side(Side::Left) {
        Side::Left => (width, 0.0),
        Side::Right => (0.0, width),
    }
}

/// Width of the row headers dynamically sized based on sheet row count digits (Excel specification), without the outline.
pub fn row_number_width(sheet: &ibis_doc_model::Sheet) -> f32 {
    // The rows with a size of their own, or with a cell (the cells are in row order: the last one is the lowest). Not
    // `row_offsets()`, which builds a million entries just to count them (issue #137).
    let max_row = sheet.rows.len().max(sheet.cells.last().map_or(0, |c| c.row as usize + 1));
    row_header_width_for_rows(max_row)
}

pub fn row_header_width_for_rows(max_row: usize) -> f32 {
    let digits = max_row.max(1).to_string().len().max(4);
    // 4 digits (up to 9,999): base 44.0 px
    // Each additional digit adds 8.0 px (character width ~7.0px at 11pt + margin)
    // 5 digits (10k+): 52.0px, 6 digits (100k+): 60.0px, 7 digits (1M+, e.g. 1,048,576): 68.0px
    ROW_HEADER_WIDTH + (digits.saturating_sub(4) as f32) * 8.0
}

/// Excel's green, for the selected cell and sheet tab.
pub const SELECTION_COLOR: u32 = 0x107c41;

/// The line along the edge of frozen panes.
pub const FROZEN_LINE: u32 = 0x9b9b9b;
