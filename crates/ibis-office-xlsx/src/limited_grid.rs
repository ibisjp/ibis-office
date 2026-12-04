// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 限られたグリッド表示 (#273): with the setting `xlsx.grid.limited` on, the sheet shows a grid of a size of its own (the design `tasks/doc/design/273-limited-grid.md`), not Excel's
//! whole grid: the size the sheet's hidden name `_ibis_grid` says (`ibis_doc_model::grid_size`), or the settings' for a sheet with no name, and never less than its data needs. The
//! grid does not grow by itself when the selection nears its edge; the + after the last column and below the last row, and a paste that is larger, make it larger. Off (the
//! default), nothing here is used.

use ibis_doc_model::grid_size::named_grid;
use ibis_doc_model::{Emu, Presentation, Sheet, SlideId};

/// The columns and rows of the limited grid of the sheet on `slide` (counts): what the name `_ibis_grid` of the sheet says, or the settings' size for a sheet with no name
/// (`default`), and never less than the cells, the merged cells and the sheet's drawn things need (a file that has data outside its name keeps it: the grid grows to show it,
/// within Excel's own limits). A limited grid is not made smaller than 1 x 1.
pub(crate) fn size(presentation: &Presentation, slide: SlideId, sheet: &Sheet, default: (u32, u32)) -> (u32, u32) {
    let named = presentation.workbook.as_deref().and_then(|wb| wb.sheets.iter().position(|s| s.slide == Some(slide)).and_then(|index| named_grid(wb, index)));
    let (mut columns, mut rows) = named.unwrap_or(default);
    for cell in sheet.cells.iter() {
        columns = columns.max(cell.column + 1);
        rows = rows.max(cell.row + 1);
    }
    for m in &sheet.merges {
        columns = columns.max(m.last_column + 1);
        rows = rows.max(m.last_row + 1);
    }
    (columns.clamp(1, 16_384), rows.clamp(1, 1_048_576))
}

/// The model to save with the size of every worksheet's grid in its name `_ibis_grid` (the setting on: T50, T54): the name a sheet has or, for a sheet with none, the settings' size, and
/// the larger one when the cells of the sheet go beyond it. A model that has the names already is not copied.
pub(crate) fn with_names(presentation: std::borrow::Cow<'_, Presentation>, default: (u32, u32)) -> std::borrow::Cow<'_, Presentation> {
    let Some(workbook) = presentation.workbook.as_deref() else { return presentation };
    let mut wanted: Vec<(usize, (u32, u32))> = Vec::new();
    for (index, entry) in workbook.sheets.iter().enumerate() {
        let Some(slide) = entry.slide else { continue };
        let Some(sheet) = presentation.slide(slide).and_then(ibis_doc_model::sheet_calc::sheet_of_slide) else { continue };
        let size = size(&presentation, slide, sheet, default);
        if named_grid(workbook, index) != Some(size) {
            wanted.push((index, size));
        }
    }
    if wanted.is_empty() {
        return presentation;
    }
    let mut copy = presentation.into_owned();
    if let Some(workbook) = copy.workbook.as_mut() {
        let workbook = std::sync::Arc::make_mut(workbook);
        for (index, (columns, rows)) in wanted {
            ibis_doc_model::grid_size::set_named_grid(workbook, index, columns, rows);
        }
    }
    std::borrow::Cow::Owned(copy)
}

/// The offset of the edge before line `n` (the sum of the first `n` sizes, then the default size for each one past the list).
pub(crate) fn offset_at(sizes: &[Emu], default: Emu, n: u32) -> Emu {
    let n = n as usize;
    let listed: Emu = sizes.iter().take(n).sum();
    listed + n.saturating_sub(sizes.len()) as Emu * default
}

/// The size in pixels of the grid to show for `sheet` at `scale` (pixels per EMU), if this window limits it (`Resources::grid_limit`).
pub(crate) fn limit_px(sheet: &Sheet, scale: f32, limit: Option<(u32, u32)>) -> Option<(f32, f32)> {
    let (columns, rows) = limit?;
    Some((offset_at(&sheet.columns, sheet.default_column, columns) as f32 * scale, offset_at(&sheet.rows, sheet.default_row, rows) as f32 * scale))
}
