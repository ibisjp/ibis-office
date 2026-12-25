// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 挿入 > グラフ in a workbook: a chart of the selected cells (or of the
//! table around the selected cell), its series in columns or rows as
//! Excel takes them (more rows than columns: in columns), placed at the
//! selected cell.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use ibis_doc_model::{CellRange, CellValue, Command, EmuRect};
use ibis_formats::NewChartKind;

use crate::shell::chrome::{MenuEntry, MenuItem, PRIMARY_BUTTON_BG, SidebarPanel};
use crate::shell::editor::BaseEditor;
use crate::shell::palette::rgb;
use crate::ext::*;

/// State of the「おすすめグラフ」right-pane panel (#128).
#[derive(Clone, Debug, Default)]
pub struct RecommendedChartsPanel {
    pub(crate) selected: usize,
}

/// The kinds of chart 挿入 > グラフ offers on a sheet, in menu order: the
/// item's id, its icon and the kind (`None` for a separator).
pub(crate) fn chart_items() -> Vec<MenuEntry> {
    // 「おすすめグラフ...」 first, then every kind as a picture (a 4:3 chart of the selected cells over its name),
    // three to a row (K0032, `menu_tiles.rs`).
    let mut items = vec![
        MenuItem::new("xlsx.recommended-charts", crate::shell::i18n::text("xlsx.recommended-charts.menu")).icon("insert_chart").on(|this: &mut BaseEditor, window, cx| this.open_recommended_charts(window, cx)).into(),
        MenuEntry::Separator,
    ];
    items.extend(crate::shell::chart_insert::chart_items_with_thumbs(BaseEditor::insert_sheet_chart, Some(BaseEditor::chart_kind_thumbnail)));
    // The kinds of Excel 2016 (chartEx), a workbook's only: over the selected cells.
    items.extend(crate::shell::chart_insert::chart_ex_items_with_thumbs(BaseEditor::insert_sheet_chart, BaseEditor::chart_kind_thumbnail));
    items
}

/// A chartEx chart over one column: its heading (if text) names the series, the numbers below are its values.
fn ex_refs_of_column(current: &ibis_doc_model::Presentation, sheet: &str, range: CellRange) -> Option<Vec<ibis_formats::SeriesRefs>> {
    if range.last_column != range.first_column {
        return None;
    }
    let model = ibis_formats::sheet_of(current, sheet)?;
    let heading = matches!(model.cell(range.first_row, range.first_column).map(|c| &c.value), Some(ibis_doc_model::CellValue::Text(_)));
    let first = range.first_row + u32::from(heading);
    if first > range.last_row {
        return None;
    }
    let one = |r0: u32, r1: u32| ibis_formats::format_ref(sheet, CellRange { first_row: r0, last_row: r1, ..range });
    Some(vec![ibis_formats::SeriesRefs { name: heading.then(|| one(range.first_row, range.first_row)), categories: None, values: Some(one(first, range.last_row)), ..Default::default() }])
}

/// A hierarchy for a treemap or a sunburst: a column of text for each level, the last column the sizes, under a
/// heading row if the sizes' heading is text. The categories are all the columns before the last.
fn ex_refs_of_hierarchy(current: &ibis_doc_model::Presentation, sheet: &str, range: CellRange) -> Option<Vec<ibis_formats::SeriesRefs>> {
    if range.last_column <= range.first_column {
        return None;
    }
    let model = ibis_formats::sheet_of(current, sheet)?;
    let size_column = range.last_column;
    let heading = matches!(model.cell(range.first_row, size_column).map(|c| &c.value), Some(ibis_doc_model::CellValue::Text(_)));
    let first = range.first_row + u32::from(heading);
    if first > range.last_row {
        return None;
    }
    let sizes_are_numbers = (first..=range.last_row).all(|r| matches!(model.cell(r, size_column).map(|c| &c.value), Some(ibis_doc_model::CellValue::Number(_)) | None));
    if !sizes_are_numbers {
        return None;
    }
    let part = |r0: u32, c0: u32, r1: u32, c1: u32| ibis_formats::format_ref(sheet, CellRange { first_row: r0, first_column: c0, last_row: r1, last_column: c1 });
    Some(vec![ibis_formats::SeriesRefs {
        name: heading.then(|| part(range.first_row, size_column, range.first_row, size_column)),
        categories: Some(part(first, range.first_column, range.last_row, size_column - 1)),
        values: Some(part(first, size_column, range.last_row, size_column)),
        ..Default::default()
    }])
}

/// Fallback series references for any range that has at least one numeric cell (#137).
/// Handles single-column, single-row, headerless numeric ranges, and repeats columns when a chart kind
/// (such as Bubble or Stock) requires multiple value series.
// limit-ok: at most the columns of the sheet (16,384) or 5
fn fallback_series_refs(
    current: &ibis_doc_model::Presentation,
    sheet: &str,
    range: CellRange,
    kind: NewChartKind,
    by_columns: bool,
) -> Option<Vec<ibis_formats::SeriesRefs>> {
    let model = ibis_formats::sheet_of(current, sheet)?;
    let is_number = |r: u32, c: u32| matches!(model.cell(r, c).map(|x| &x.value), Some(CellValue::Number(_)));
    let has_any_number = (range.first_row..=range.last_row).any(|r| (range.first_column..=range.last_column).any(|c| is_number(r, c)));
    if !has_any_number {
        return None;
    }
    let (r0, c0, r1, c1) = (range.first_row, range.first_column, range.last_row, range.last_column);
    let one = |ra: u32, ca: u32, rb: u32, cb: u32| ibis_formats::format_ref(sheet, CellRange { first_row: ra, first_column: ca, last_row: rb, last_column: cb });

    if by_columns {
        let has_header = r1 > r0 && (c0..=c1).any(|c| !is_number(r0, c)) && (c0..=c1).any(|c| (r0 + 1..=r1).any(|r| is_number(r, c)));
        let data_r0 = if has_header { r0 + 1 } else { r0 };
        let has_cat_col = c1 > c0 && (data_r0..=r1).all(|r| !is_number(r, c0));
        let val_c0 = if has_cat_col { c0 + 1 } else { c0 };
        let cat_ref = has_cat_col.then(|| one(data_r0, c0, r1, c0));
        let mut num_cols: Vec<u32> = (val_c0..=c1).filter(|&c| (data_r0..=r1).any(|r| is_number(r, c))).collect();
        if num_cols.is_empty() {
            num_cols.push(val_c0);
        }
        let needed = match kind {
            NewChartKind::StockHLC => 3,
            NewChartKind::StockOHLC | NewChartKind::StockVHLC => 4,
            NewChartKind::StockVOHLC => 5,
            NewChartKind::ComboColumnLine | NewChartKind::ComboColumnLineSecondaryAxis | NewChartKind::ComboAreaColumn => 2,
            _ if kind.is_chart_ex() => 1,
            _ => num_cols.len(),
        };
        let mut out = Vec::with_capacity(needed.max(1));
        for k in 0..needed.max(1) {
            let c = num_cols[k % num_cols.len()];
            let val_ref = one(data_r0, c, r1, c);
            let size_ref = if matches!(kind, NewChartKind::Bubble) {
                let sc = num_cols.get(k + 1).copied().unwrap_or(c);
                Some(one(data_r0, sc, r1, sc))
            } else {
                None
            };
            out.push(ibis_formats::SeriesRefs {
                name: has_header.then(|| one(r0, c, r0, c)),
                categories: cat_ref.clone(),
                values: Some(val_ref),
                sizes: size_ref,
            });
        }
        Some(out)
    } else {
        let has_header = c1 > c0 && !is_number(r0, c0) && (c0 + 1..=c1).any(|c| is_number(r0, c));
        let data_c0 = if has_header { c0 + 1 } else { c0 };
        let val_ref = one(r0, data_c0, r0, c1);
        let needed = match kind {
            NewChartKind::StockHLC => 3,
            NewChartKind::StockOHLC | NewChartKind::StockVHLC => 4,
            NewChartKind::StockVOHLC => 5,
            NewChartKind::ComboColumnLine | NewChartKind::ComboColumnLineSecondaryAxis | NewChartKind::ComboAreaColumn => 2,
            _ => 1,
        };
        let mut out = Vec::with_capacity(needed);
        for _ in 0..needed {
            out.push(ibis_formats::SeriesRefs {
                name: has_header.then(|| one(r0, c0, r0, c0)),
                categories: None,
                values: Some(val_ref.clone()),
                sizes: matches!(kind, NewChartKind::Bubble).then(|| val_ref.clone()),
            });
        }
        Some(out)
    }
}

/// The most rows and columns a picture of a chart reads (`chart_preview_range`).
const PREVIEW_ROWS: u32 = 24;
const PREVIEW_COLUMNS: u32 = 12;

/// The pictures of the 挿入 > グラフ menu (#203): the menu has 52 of them, each a chart made, saved and read again (about 6 ms), which held the menu's first frame for 0.6 s. They are made off the window's thread, in parallel (a copy
/// of the workbook goes with each), and drawn as they come: an empty tile that asks for the next frame stands for a picture not made yet. Where there are no threads (the web) they are made in the frames, as the time
/// allows (a bucket of `PREVIEW_BUCKET_MS` that fills half a millisecond for each that passes).
const PREVIEW_BUCKET_MS: f64 = 24.0;

/// What `chart_preview_within_budget` found: the picture (or that there is none to draw), that its turn has not come yet, or the job that makes it (started by the tile that stands for it).
enum Preview {
    Ready(Option<std::sync::Arc<ibis_doc_model::Chart>>),
    Later,
    #[cfg(not(target_family = "wasm"))]
    Job(PreviewJob),
}

/// Everything a picture is made from, with the workbook copied (it goes to another thread).
#[cfg(not(target_family = "wasm"))]
struct PreviewJob {
    key: PreviewKey,
    source: std::sync::Arc<ibis_formats::Source>,
    current: ibis_doc_model::Presentation,
    slide: ibis_doc_model::SlideId,
    frame: EmuRect,
    kind: NewChartKind,
    refs: Vec<ibis_formats::SeriesRefs>,
    last_row: u32,
}

type PreviewKey = (String, u32, u64);

/// The pictures made, by kind, shape and cells (kept while the cells, the kind and the shape do not change), and the keys of those being made now.
static PREVIEWS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PreviewKey, Option<std::sync::Arc<ibis_doc_model::Chart>>>>> = std::sync::LazyLock::new(Default::default);
static PREVIEWS_PENDING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PreviewKey>>> = std::sync::LazyLock::new(Default::default);

fn remember_preview(key: PreviewKey, chart: Option<std::sync::Arc<ibis_doc_model::Chart>>) {
    let mut cache = PREVIEWS.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() > 256 {
        cache.clear();
    }
    cache.insert(key, chart);
}

#[cfg(not(target_family = "wasm"))]
impl PreviewJob {
    /// Make the picture on a thread of the background executor and keep it; the tile asks for frames until it is there.
    fn start(self, cx: &mut App) {
        if !PREVIEWS_PENDING.lock().unwrap_or_else(|e| e.into_inner()).insert(self.key.clone()) {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                // A shape id of its own for each picture (the source keeps the new chart under it while it is made), out of the way of the document's.
                let id = ibis_doc_model::ShapeId(u64::MAX - NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4096);
                let made = self.source.new_sheet_chart_preview(&self.current, self.slide, id, self.frame, self.kind, self.refs, self.last_row).ok();
                self.source.forget_new_chart(id);
                let chart = match made {
                    Some(ibis_doc_model::Shape { kind: ibis_doc_model::ShapeKind::Chart(chart), .. }) => Some(std::sync::Arc::new(*chart)),
                    _ => None,
                };
                remember_preview(self.key.clone(), chart);
                PREVIEWS_PENDING.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.key);
            })
            .detach();
    }
}

ibis_tls::thread_local! {
    /// The time the budget of the frames still allows (milliseconds) and when it was last worked out (where there are no threads).
    static PREVIEW_TIME: std::cell::Cell<(f64, Option<crate::clock::Instant>)> = const { std::cell::Cell::new((PREVIEW_BUCKET_MS, None)) };
}

/// The cells a new chart of `kind` is read from, as the series it shows (as 挿入 > グラフ inserts it, and the
/// recommended-charts panel and the menu's pictures draw it).
fn refs_for_new_chart(current: &ibis_doc_model::Presentation, sheet: &str, range: CellRange, kind: NewChartKind) -> Vec<ibis_formats::SeriesRefs> {
    // Prefer the orientation supported by the cell types, then point count.
    let scatter = matches!(kind, NewChartKind::Scatter | NewChartKind::ScatterSmooth | NewChartKind::ScatterLines);
    // X-Y charts and stock charts read their own layout (X column, date, high, low, close), so Excel's rule applies: in columns unless the range is wider than tall.
    let by_columns = if scatter || matches!(kind, NewChartKind::Bubble | NewChartKind::StockHLC | NewChartKind::StockOHLC | NewChartKind::StockVHLC | NewChartKind::StockVOHLC) {
        range.last_row - range.first_row >= range.last_column - range.first_column
    } else {
        ibis_formats::preferred_series_columns(current,sheet,range)
    };
    // A scatter chart: the first column the X values, a heading row of text above numbers.
    let bubble = matches!(kind, NewChartKind::Bubble);
    let is_stock = matches!(kind, NewChartKind::StockHLC | NewChartKind::StockOHLC | NewChartKind::StockVHLC | NewChartKind::StockVOHLC);
    let refs = if matches!(kind, NewChartKind::Treemap | NewChartKind::Sunburst) {
        // A hierarchy: the columns of text are its levels, the last column the sizes.
        ex_refs_of_hierarchy(current, sheet, range)
    } else if kind.is_chart_ex() {
        // One series: the categories (not for a histogram) and the values; or one column of numbers.
        ibis_formats::refs_for_range(current, sheet, range, true).or_else(|| ex_refs_of_column(current, sheet, range))
    } else if bubble {
        ibis_formats::bubble_refs_for_range(current, sheet, range, by_columns)
            .or_else(|| ibis_formats::bubble_refs_for_range(current, sheet, range, !by_columns))
    } else if is_stock {
        ibis_formats::stock_refs_for_range(current, sheet, range, kind, by_columns)
            .or_else(|| ibis_formats::stock_refs_for_range(current, sheet, range, kind, !by_columns))
    } else {
        if scatter {
            ibis_formats::scatter_refs_for_range(current, sheet, range, by_columns)
                .or_else(|| ibis_formats::scatter_refs_for_range(current, sheet, range, !by_columns))
        } else {
            None
        }
        .or_else(|| ibis_formats::refs_for_range(current, sheet, range, by_columns))
        .or_else(|| ibis_formats::refs_for_range(current, sheet, range, !by_columns))
    }
    .or_else(|| fallback_series_refs(current, sheet, range, kind, by_columns))
    .or_else(|| non_numeric_occupied_series_refs(current, sheet, range, kind));
    refs.unwrap_or_default()
}

/// Series references for a non-empty (occupied) range that has no numeric cells (text-only ranges,
/// `=""` formulas, error formulas: K0236 Excel 365 measurements D / H1 / H2). Uses only the selected
/// range without expanding to the sheet's used range.
fn non_numeric_occupied_series_refs(
    current: &ibis_doc_model::Presentation,
    sheet: &str,
    range: CellRange,
    kind: NewChartKind,
) -> Option<Vec<ibis_formats::SeriesRefs>> {
    if kind.is_chart_ex()
        || matches!(
            kind,
            NewChartKind::Bubble
                | NewChartKind::StockHLC
                | NewChartKind::StockOHLC
                | NewChartKind::StockVHLC
                | NewChartKind::StockVOHLC
                | NewChartKind::Surface3D
                | NewChartKind::Surface3DWireframe
                | NewChartKind::Contour
                | NewChartKind::ContourWireframe
        )
    {
        return None;
    }
    let model = ibis_formats::sheet_of(current, sheet)?;
    if !super::goto_special::range_has_occupied(model, range) {
        return None;
    }
    let (r0, c0, r1, c1) = (range.first_row, range.first_column, range.last_row, range.last_column);
    let one = |ra: u32, ca: u32, rb: u32, cb: u32| ibis_formats::format_ref(sheet, CellRange { first_row: ra, first_column: ca, last_row: rb, last_column: cb });
    if r0 == r1 && c0 == c1 {
        Some(vec![ibis_formats::SeriesRefs { name: None, categories: None, values: Some(one(r0, c0, r0, c0)), sizes: None }])
    } else if r1 > r0 && c1 > c0 {
        Some(vec![ibis_formats::SeriesRefs {
            name: Some(one(r1, c0, r1, c1 - 1)),
            categories: Some(one(r0, c1, r1 - 1, c1)),
            values: Some(one(r1, c1, r1, c1)),
            sizes: None,
        }])
    } else if c1 > c0 {
        Some(vec![ibis_formats::SeriesRefs {
            name: Some(one(r0, c0, r0, c0)),
            categories: None,
            values: Some(one(r0, c0 + 1, r0, c1)),
            sizes: None,
        }])
    } else {
        Some(vec![ibis_formats::SeriesRefs {
            name: Some(one(r0, c0, r0, c0)),
            categories: None,
            values: Some(one(r0 + 1, c0, r1, c0)),
            sizes: None,
        }])
    }
}

/// Series references when multiple non-contiguous ranges are selected (e.g. `A1:A3, C1:C3`, K0236 Excel measurement G).
fn refs_for_multi_ranges(
    current: &ibis_doc_model::Presentation,
    sheet: &str,
    ranges: &[CellRange],
    kind: NewChartKind,
) -> Option<Vec<ibis_formats::SeriesRefs>> {
    if ranges.len() < 2 || kind.is_chart_ex() {
        return None;
    }
    let model = ibis_formats::sheet_of(current, sheet)?;
    let same_rows = ranges.iter().all(|r| r.first_row == ranges[0].first_row && r.last_row == ranges[0].last_row);
    let is_num = |r: u32, c: u32| matches!(model.cell(r, c).map(|x| &x.value), Some(CellValue::Number(_)));
    let one = |ra: u32, ca: u32, rb: u32, cb: u32| ibis_formats::format_ref(sheet, CellRange { first_row: ra, first_column: ca, last_row: rb, last_column: cb });
    if same_rows {
        let (r0, r1) = (ranges[0].first_row, ranges[0].last_row);
        let mut cols: Vec<u32> = ranges.iter().flat_map(|r| r.first_column..=r.last_column).collect();
        cols.sort_unstable();
        cols.dedup();
        if cols.len() < 2 {
            return None;
        }
        let has_header = r1 > r0 && cols.iter().any(|&c| !is_num(r0, c)) && cols.iter().any(|&c| (r0 + 1..=r1).any(|r| is_num(r, c)));
        let data_r0 = if has_header { r0 + 1 } else { r0 };
        let cat_col = cols[0];
        let has_cat = (data_r0..=r1).all(|r| !is_num(r, cat_col)) && cols[1..].iter().any(|&c| (data_r0..=r1).any(|r| is_num(r, c)));
        let val_cols = if has_cat { &cols[1..] } else { &cols[..] };
        let cat_ref = has_cat.then(|| one(data_r0, cat_col, r1, cat_col));
        let mut out = Vec::new();
        for &c in val_cols {
            if !(data_r0..=r1).any(|r| is_num(r, c)) {
                continue;
            }
            out.push(ibis_formats::SeriesRefs {
                name: has_header.then(|| one(r0, c, r0, c)),
                categories: cat_ref.clone(),
                values: Some(one(data_r0, c, r1, c)),
                sizes: None,
            });
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

#[ibis_office_macros::editor_ext(ChartInsert)]
impl BaseEditor {
    /// The cells a chart is made of: the selected range, or (a single cell
    /// selected) the 8-connected current region around it. Returns `None` when
    /// the resulting range has no occupied cells (blank chart, K0236), without
    /// falling back to the rest of the sheet.
    pub(crate) fn chart_source_range(&self) -> Option<CellRange> {
        let range = self.selected_range().or_else(|| {
            self.current_cell().map(|(c, r)| CellRange { first_row: r, first_column: c, last_row: r, last_column: c })
        })?;
        let candidate = if range.first_row == range.last_row && range.first_column == range.last_column {
            self.current_region().unwrap_or(range)
        } else {
            range
        };
        let (_, sheet) = self.current_sheet()?;
        super::goto_special::range_has_occupied(sheet, candidate).then_some(candidate)
    }

    /// The cells a picture of a chart (the menu's tiles, the recommended-charts panel) is made of: the start of what
    /// `chart_source_range` would give, at most `PREVIEW_ROWS` rows by `PREVIEW_COLUMNS` columns (#203). Uses the same
    /// occupancy check as `chart_source_range`, returning `None` when empty (K0236).
    pub(crate) fn chart_preview_range(&self) -> Option<CellRange> {
        let range = self.selected_range().or_else(|| {
            self.current_cell().map(|(c, r)| CellRange { first_row: r, first_column: c, last_row: r, last_column: c })
        })?;
        let (_, sheet) = self.current_sheet()?;
        let clip = |r: CellRange| CellRange {
            last_row: r.last_row.min(r.first_row.saturating_add(PREVIEW_ROWS - 1)),
            last_column: r.last_column.min(r.first_column.saturating_add(PREVIEW_COLUMNS - 1)),
            ..r
        };
        let candidate = if range.first_row == range.last_row && range.first_column == range.last_column {
            clip(super::goto_special::current_region(sheet, range.first_row, range.first_column, Some(PREVIEW_ROWS)))
        } else {
            clip(range)
        };
        super::goto_special::range_has_occupied(sheet, candidate).then_some(candidate)
    }

    /// 挿入 > グラフ: a chart of `kind` over the selected cells, below them (or a blank chart at the selected cell when empty, K0236).
    pub fn insert_sheet_chart(&mut self, kind: NewChartKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.protection_refuses(super::protection::Guarded::Objects, cx) {
            return;
        }
        self.commit_cell_edit(cx);
        let source = match self.source.clone() {
            Some(s) => s,
            None => {
                let Some(opened) = ibis_formats::blank_file(ibis_formats::Kind::Workbook).ok().and_then(|b| ibis_formats::open(b).ok()) else { return };
                let s = std::sync::Arc::new(opened.source);
                self.source = Some(s.clone());
                s
            }
        };
        let multi = self.selected_ranges();
        let multi_occupied = multi.len() >= 2
            && self.current_sheet().is_some_and(|(_, sheet)| multi.iter().any(|&r| super::goto_special::range_has_occupied(sheet, r)));
        let range = if multi_occupied {
            let first_row = multi.iter().map(|r| r.first_row).min().unwrap_or(0);
            let first_column = multi.iter().map(|r| r.first_column).min().unwrap_or(0);
            let last_row = multi.iter().map(|r| r.last_row).max().unwrap_or(0);
            let last_column = multi.iter().map(|r| r.last_column).max().unwrap_or(0);
            Some(CellRange { first_row, first_column, last_row, last_column })
        } else if multi.len() >= 2 {
            None
        } else {
            self.chart_source_range()
        };
        let slide = self.current_slide;
        let Some(name) = self.presentation().slide(slide).and_then(|s| s.name.clone()) else { return };
        let sheet = ibis_formats::quote_sheet(&name);
        let current = self.presentation().clone();
        let refs = if multi_occupied {
            refs_for_multi_ranges(&current, &sheet, &multi, kind)
                .unwrap_or_else(|| range.map_or_else(Vec::new, |r| refs_for_new_chart(&current, &sheet, r, kind)))
        } else {
            range.map_or_else(Vec::new, |r| refs_for_new_chart(&current, &sheet, r, kind))
        };
        // Below the data when data exists, or at the selected cell for a blank chart (K0236).
        let (x, origin_y) = self.sheet_insertion_origin();
        let y = match range {
            Some(r) => self
                .current_sheet()
                .and_then(|(shape, sheet)| sheet.row_offsets().get(r.last_row as usize + 1).map(|&off| shape.frame.y + off + 190_500))
                .unwrap_or(origin_y),
            None => origin_y,
        };
        // Not on a chart already there: a half inch down and right of it, as Excel cascades them.
        let (mut x, mut y) = (x, y);
        while self.slide().shapes.iter().any(|s| matches!(s.kind, ibis_doc_model::ShapeKind::Chart(_)) && (s.frame.x - x).abs() < 100_000 && (s.frame.y - y).abs() < 100_000) {
            x += 457_200;
            y += 457_200;
        }
        let frame = EmuRect::new(x, y, 4_572_000, 2_743_200);
        let id = self.document.ids().new_shape_id();
        let mut shape = match source.new_sheet_chart(&current, slide, id, frame, kind, refs) {
            Ok(shape) => shape,
            Err(err) => {
                log::warn!("Cannot insert the chart: {err}");
                self.status = Some(crate::shell::i18n::format("_xlsx.this-operation-can-t-be-done-err", &[("err", &err.to_string())]).into());
                cx.notify();
                return;
            }
        };
        if let ibis_doc_model::ShapeKind::Chart(chart) = &mut shape.kind {
            if chart.title.is_none() {
                chart.title = Some(ibis_doc_model::ChartTitle {
                    text: crate::shell::i18n::text("_xlsx.chart-title").to_string(),
                    style: chart.default_text_style(1400, current.effective_theme_fonts()),
                    at: None,
                });
            }
            if !kind.is_chart_ex() {
                // Existing theme accent colors provide the document's colorful series cycle (skipping varyColors=1 groups, K0160 R1/R4).
                chart.apply_default_series_colors(&current.theme_colors, COLOR_PALETTES[0].1.first_chunk::<6>());
            }
        }
        let index = self.slide().shapes.len();
        self.run_sheet(vec![Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
        self.selection = Some(id);
        let _ = window;
        cx.notify();
    }

    /// A picture of the chart `kind` would make of `range`, `width` pixels wide and `ratio` (height over width) as
    /// tall: a tile of the recommended-charts panel (5:3) and of the 挿入 > グラフ menu (4:3) draw it with this one
    /// part. The chart is the one inserting `kind` makes (`refs_for_new_chart`), drawn by the sheet's chart view.
    pub(crate) fn chart_preview_element(&self, kind: NewChartKind, range: CellRange, width: f32, ratio: f32) -> AnyElement {
        const WIDTH_EMU: i64 = 4_572_000;
        let frame = EmuRect::new(0, 0, WIDTH_EMU, (WIDTH_EMU as f32 * ratio).round() as i64);
        match self.chart_preview(kind, range, frame, ratio) {
            Some(chart) => crate::shell::chart_insert::chart_preview_view(self, &chart, width, ratio),
            None => div().size_full().bg(rgb(0xf5f5f5)).into_any_element(),
        }
    }

    /// The 4:3 picture of the chart `kind` in the 挿入 > グラフ menu. Nothing chosen, or a single cell: the same picture as the presentation's
    /// and the document's menus (the kind's own look over the fixed data, `shell::chart_insert::kind_thumbnail`). Cells chosen that draw it: the
    /// chart of those cells, without the title, legend and data table that the other screens' pictures leave out (K0032).
    pub(crate) fn chart_kind_thumbnail(&self, kind: NewChartKind, width: f32) -> AnyElement {
        let single = self.selected_range().is_none_or(|r| r.first_row == r.last_row && r.first_column == r.last_column);
        if !single
            && let Some(range) = self.chart_preview_range()
        {
            // A kind the cells do not draw (a Pareto chart of text) is the fixed picture, not an empty one.
            match self.chart_preview_within_budget(kind, range, EmuRect::new(0, 0, 4_572_000, 3_429_000), 3.0 / 4.0, true) {
                // Its turn has not come: an empty tile that asks for the next frame, where the picture is made (#203).
                Preview::Later => return waiting_tile(None),
                #[cfg(not(target_family = "wasm"))]
                Preview::Job(job) => return waiting_tile(Some(job)),
                Preview::Ready(chart) => {
                    if let Some(chart) = chart.filter(|c| c.groups.iter().any(|g| g.series.iter().any(|s| s.values.iter().any(Option::is_some)))) {
                        return crate::shell::chart_insert::chart_preview_view(self, &crate::shell::chart_insert::chart_without_preview_chrome((*chart).clone()), width, 3.0 / 4.0);
                    }
                }
            }
        }
        crate::shell::chart_insert::kind_thumbnail(self, "xlsx", kind, width, || crate::shell::chart_insert::blank_presentation_chart(kind))
    }

    /// The chart `kind` makes of `range` (kept while the cells, the kind and the shape do not change: the menu draws
    /// dozens of them on every frame).
    fn chart_preview(&self, kind: NewChartKind, range: CellRange, frame: EmuRect, ratio: f32) -> Option<std::sync::Arc<ibis_doc_model::Chart>> {
        match self.chart_preview_within_budget(kind, range, frame, ratio, false) {
            Preview::Ready(chart) => chart,
            _ => None,
        }
    }

    /// `chart_preview`, or (`budgeted`, the menu's pictures) a job that makes it off the window's thread, or `Later` where there are no threads and the time of the frames is used up.
    fn chart_preview_within_budget(&self, kind: NewChartKind, range: CellRange, frame: EmuRect, ratio: f32, budgeted: bool) -> Preview {
        let Some(source) = self.source.as_ref() else { return Preview::Ready(None) };
        let name = self.slide().name.clone().unwrap_or_default();
        let key = (format!("{kind:?}"), ratio.to_bits(), self.chart_data_fingerprint(&name, range));
        if let Some(found) = PREVIEWS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
            return Preview::Ready(found);
        }
        let sheet = ibis_formats::quote_sheet(&name);
        let refs = refs_for_new_chart(self.presentation(), &sheet, range, kind);
        #[cfg(not(target_family = "wasm"))]
        if budgeted {
            if PREVIEWS_PENDING.lock().unwrap_or_else(|e| e.into_inner()).contains(&key) {
                return Preview::Later;
            }
            return Preview::Job(PreviewJob { key, source: source.clone(), current: self.presentation().clone(), slide: self.current_slide, frame, kind, refs, last_row: range.last_row });
        }
        let now = crate::clock::Instant::now();
        if budgeted {
            let (left, last) = PREVIEW_TIME.with(std::cell::Cell::get);
            let refilled = last.map_or(PREVIEW_BUCKET_MS, |t| (left + t.elapsed().as_secs_f64() * 500.0).min(PREVIEW_BUCKET_MS));
            PREVIEW_TIME.with(|t| t.set((refilled, Some(now))));
            if refilled <= 0.0 {
                return Preview::Later;
            }
        }
        let made = source.new_sheet_chart_preview(self.presentation(), self.current_slide, ibis_doc_model::ShapeId(u64::MAX), frame, kind, refs, range.last_row).ok();
        let chart = match made {
            Some(ibis_doc_model::Shape { kind: ibis_doc_model::ShapeKind::Chart(chart), .. }) => Some(std::sync::Arc::new(*chart)),
            _ => None,
        };
        remember_preview(key, chart.clone());
        if budgeted {
            let spent = now.elapsed().as_secs_f64() * 1000.0;
            PREVIEW_TIME.with(|t| {
                let (left, _) = t.get();
                t.set((left - spent, Some(crate::clock::Instant::now())));
            });
        }
        Preview::Ready(chart)
    }

    /// A number that changes when the sheet's name, the range or a cell of the range (the first 512) does.
    fn chart_data_fingerprint(&self, sheet: &str, range: CellRange) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (sheet, range.first_row, range.last_row, range.first_column, range.last_column).hash(&mut hasher);
        if let Some((_, model)) = self.current_sheet() {
            let mut seen = 0;
            'cells: for row in range.first_row..=range.last_row {
                for column in range.first_column..=range.last_column {
                    match model.cell(row, column).map(|c| &c.value) {
                        Some(CellValue::Number(n)) => (1u8, n.to_bits()).hash(&mut hasher),
                        Some(CellValue::Text(t)) => (2u8, t).hash(&mut hasher),
                        Some(_) => 3u8.hash(&mut hasher),
                        None => 0u8.hash(&mut hasher),
                    }
                    seen += 1;
                    if seen >= 512 {
                        break 'cells;
                    }
                }
            }
        }
        hasher.finish()
    }

    /// Returns the list of recommended chart types `(NewChartKind, label_id, icon_name)` for the current selection (#128).
    pub(crate) fn recommended_chart_candidates(&self) -> Vec<(NewChartKind, &'static str, &'static str)> {
        let Some(range) = self.chart_preview_range() else {
            return vec![
                (NewChartKind::ClusteredColumn, "pptx.insert-chart.column", "bar_chart"),
                (NewChartKind::Pie, "pptx.insert-chart.pie", "pie_chart"),
                (NewChartKind::ClusteredBar, "pptx.insert-chart.bar", "bar_chart"),
                (NewChartKind::Line, "pptx.insert-chart.line", "insert_chart"),
            ];
        };
        let rows = (range.last_row - range.first_row).max(1);
        let cols = (range.last_column - range.first_column).max(1);
        // A time axis (dates or times down the first column, or across the first row) makes the line chart the first
        // choice, as in Excel: the dates are the X values and every other column (row) a series over time.
        let time_axis = self.current_sheet().is_some_and(|(_, sheet)| {
            let name = self.slide().name.clone().unwrap_or_default();
            let by_columns = ibis_formats::preferred_series_columns(self.presentation(), &ibis_formats::quote_sheet(&name), range);
            ibis_formats::leading_line_is_time_axis(sheet, range, by_columns)
        });
        if !time_axis && (rows <= 1 || cols <= 1) {
            vec![
                (NewChartKind::ClusteredColumn, "pptx.insert-chart.column", "bar_chart"),
                (NewChartKind::Pie, "pptx.insert-chart.pie", "pie_chart"),
                (NewChartKind::ClusteredBar, "pptx.insert-chart.bar", "bar_chart"),
                (NewChartKind::Line, "pptx.insert-chart.line", "insert_chart"),
            ]
        } else if time_axis || (rows >= 6 && cols <= 3) {
            vec![
                (NewChartKind::Line, "pptx.insert-chart.line", "insert_chart"),
                (NewChartKind::ClusteredColumn, "pptx.insert-chart.column", "bar_chart"),
                (NewChartKind::Area, "pptx.insert-chart.area", "area_chart"),
                (NewChartKind::Scatter, "pptx.insert-chart.scatter", "polyline"),
            ]
        } else {
            vec![
                (NewChartKind::ClusteredColumn, "pptx.insert-chart.column", "bar_chart"),
                (NewChartKind::StackedColumn, "pptx.insert-chart.stacked-column", "bar_chart"),
                (NewChartKind::ClusteredBar, "pptx.insert-chart.bar", "bar_chart"),
                (NewChartKind::Line, "pptx.insert-chart.line", "insert_chart"),
                (NewChartKind::Pie, "pptx.insert-chart.pie", "pie_chart"),
            ]
        }
    }

    /// 挿入 > おすすめグラフ (xlsx.recommended-charts):
    /// Opens the「おすすめグラフ」panel in the right sidebar (#128).
    pub fn open_recommended_charts(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let state = self.wb_mut();
        state.close_settings();
        state.panels.recommended_charts = Some(RecommendedChartsPanel { selected: 0 });
        self.sidebar_open = true;
        cx.notify();
    }

    /// Inserts the currently selected chart from the「おすすめグラフ」panel (#128).
    pub(crate) fn insert_recommended_chart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .sheet_state()
            .and_then(|s| s.panels.recommended_charts.as_ref())
            .map(|p| p.selected)
            .unwrap_or(0);
        let candidates = self.recommended_chart_candidates();
        let kind = candidates
            .get(selected)
            .or_else(|| candidates.first())
            .map(|(k, _, _)| *k)
            .unwrap_or(NewChartKind::ClusteredColumn);
        self.wb_mut().panels.recommended_charts = None;
        self.close_dialog(window, cx);
        self.insert_sheet_chart(kind, window, cx);
        self.status = Some(crate::shell::i18n::text("xlsx.recommended-chart-inserted").into());
        cx.notify();
    }

    /// Renders the「おすすめグラフ」panel in the right sidebar (#128).
    pub fn recommended_charts_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.sheet_state()?.panels.recommended_charts.as_ref()?;
        let selected = p.selected;
        let candidates = self.recommended_chart_candidates();
        let range = self.chart_preview_range();
        let has_num = range.zip(self.current_sheet()).is_some_and(|(range, (_, sheet))| {
            (range.first_row..=range.last_row)
                .any(|r| (range.first_column..=range.last_column).any(|c| matches!(sheet.cell(r, c).map(|x| &x.value), Some(CellValue::Number(_)))))
        });

        let mut body = v_flex().gap_2().px(px(16.)).py(px(10.)).p_0();
        if !has_num {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(crate::shell::i18n::text("xlsx.recommended-charts.empty")),
            );
        }
        let mut tiles=Vec::new();
        for (idx,(kind,label_id,_))in candidates.iter().enumerate(){
            let preview=match range{
                Some(r)=>self.chart_preview_element(*kind,r,220.,0.6),
                None=>crate::shell::chart_insert::kind_thumbnail(self,"xlsx",*kind,220.,||crate::shell::chart_insert::blank_presentation_chart(*kind)),
            };
            tiles.push(v_flex().id(SharedString::from(format!("rec-chart-{idx}"))).flex_1().min_w_0().gap_1().p_2().rounded(px(6.)).cursor_pointer().border_1().border_color(if idx==selected{rgb(PRIMARY_BUTTON_BG).into()}else{cx.theme().border}).hover(|d|d.bg(rgb(0xf3f4f6))).child(div().relative().w_full().h(px(132.)).overflow_hidden().child(preview)).child(div().text_size(px(12.)).child(crate::shell::i18n::text(label_id))).on_click(cx.listener(move |e,_,_,cx|{if let Some(p)=e.wb_mut().panels.recommended_charts.as_mut(){p.selected=idx;}cx.notify();})).into_any_element());
        }
        let mut iter=tiles.into_iter();while let Some(first)=iter.next(){let mut row=h_flex().w_full().gap_2().items_stretch().child(first);if let Some(second)=iter.next(){row=row.child(second);}else{row=row.child(div().flex_1());}body=body.child(row);}
        let footer = crate::shell::chrome::action_bar()
            .action(
                crate::shell::chrome::ActionDefinition::new("rec-chart-insert", "", crate::shell::chrome::ActionButtonKind::Primary)
                    .label(crate::shell::i18n::text("_shell.insert"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.insert_recommended_chart(window, cx);
                    })),
            )

            .action(crate::shell::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(
            crate::shell::i18n::text("xlsx.recommended-charts"),
            body.into_any_element(),
            footer,
        ))
    }
}

/// The color palettes offered for series coloring: the spreadsheet's names for the shared colors
/// (`shell::chart_panel::PALETTE_COLORS`).
pub(crate) const COLOR_PALETTES: [(&str, &[u32]); 10] = [
    ("xlsx.chart-palette-1", crate::shell::chart_panel::PALETTE_COLORS[0]),
    ("xlsx.chart-palette-2", crate::shell::chart_panel::PALETTE_COLORS[1]),
    ("xlsx.chart-palette-3", crate::shell::chart_panel::PALETTE_COLORS[2]),
    ("xlsx.chart-palette-4", crate::shell::chart_panel::PALETTE_COLORS[3]),
    ("_xlsx.monochrome-1", crate::shell::chart_panel::PALETTE_COLORS[4]),
    ("_xlsx.monochrome-2", crate::shell::chart_panel::PALETTE_COLORS[5]),
    ("_xlsx.monochrome-3", crate::shell::chart_panel::PALETTE_COLORS[6]),
    ("_xlsx.monochrome-4", crate::shell::chart_panel::PALETTE_COLORS[7]),
    ("_xlsx.monochrome-5", crate::shell::chart_panel::PALETTE_COLORS[8]),
    ("_xlsx.monochrome-6", crate::shell::chart_panel::PALETTE_COLORS[9]),
];

/// The empty tile of a picture that is not made yet (`Preview`): it starts the job it holds, once, when it is drawn, and asks for the next frame until the picture is there.
#[cfg(not(target_family = "wasm"))]
fn waiting_tile(job: Option<PreviewJob>) -> AnyElement {
    let job = std::cell::Cell::new(job);
    div().size_full().bg(rgb(0xf5f5f5)).child(canvas(|_, _, _| (), move |_, _, window, cx| {
        if let Some(job) = job.take() {
            job.start(cx);
        }
        window.request_animation_frame();
    }).size_full()).into_any_element()
}

#[cfg(target_family = "wasm")]
fn waiting_tile(_job: Option<()>) -> AnyElement {
    div().size_full().bg(rgb(0xf5f5f5)).child(canvas(|_, _, _| (), |_, _, window, _| window.request_animation_frame()).size_full()).into_any_element()
}
