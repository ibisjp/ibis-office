// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The charts of a workbook follow its cells: after an edit each chart that reads cells (`Chart::cell_refs`) takes its
//! series' names, categories and values from them again, as Excel redraws a chart when the cells it plots change.

use std::collections::HashMap;
use std::sync::Arc;

use crate::chart::{Chart, Number, SeriesCells};
use crate::sheet::Sheet;
use crate::sheet_calc::sheet_of_slide;
use crate::{CellValue, Presentation, ShapeKind};

/// A sheet and a range: `Sheet1!$A$2:$A$5`, `'Sheet 1'!B2`.
fn parse(reference: &str) -> Option<(String, (u32, u32, u32, u32))> {
    let (sheet, range) = reference.trim_start_matches('=').rsplit_once('!')?;
    let name = ibis_calc::formula::unquote_sheet(sheet);
    let (first, last) = range.split_once(':').unwrap_or((range, range));
    let (c0, r0) = address(first)?;
    let (c1, r1) = address(last)?;
    Some((name, (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1))))
}

/// A cell address `$B$12` as (column, row), 0-based.
fn address(text: &str) -> Option<(u32, u32)> {
    let text = text.replace('$', "");
    let split = text.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let column = letters.to_ascii_uppercase().bytes().fold(0u32, |n, b| n * 26 + (b - b'A' + 1) as u32).checked_sub(1)?;
    let row: u32 = digits.parse().ok()?;
    Some((column, row.checked_sub(1)?))
}

/// What the cells of `reference` show, in order (down a column, then across); cells of hidden rows and columns left
/// out when `visible_only`. `None` where the reference names no sheet of the workbook.
fn cells<'a>(sheets: &'a [(String, Arc<Sheet>)], reference: &str, visible_only: bool) -> Option<Vec<Option<&'a crate::sheet::SheetCell>>> {
    let (name, (r0, c0, r1, c1)) = parse(reference)?;
    let sheet = sheets.iter().find(|(n, _)| *n == name || n.to_lowercase() == name.to_lowercase()).map(|(_, s)| s)?;
    if (r1 - r0 + 1) as u64 * (c1 - c0 + 1) as u64 > 200_000 {
        return None;
    }
    let mut out = Vec::new();
    for column in c0..=c1 {
        if visible_only && sheet.hidden_columns.contains_key(&column) {
            continue;
        }
        for row in r0..=r1 {
            if visible_only && (sheet.hidden_rows.contains_key(&row) || sheet.filtered_rows.contains(&row)) {
                continue;
            }
            out.push(sheet.cell(row, column));
        }
    }
    Some(out)
}

/// The cells of a series' categories by level, the innermost (the labels next to the axis) first: one level for a range of one row or column. A range of several rows and columns is a
/// level a column (the last is the innermost) for values that stand in a column, a level a row for values in a row, as Excel reads it (`c:multiLvlStrRef`).
fn category_cells<'a>(sheets: &'a [(String, Arc<Sheet>)], reference: &str, values: Option<&str>, visible_only: bool) -> Option<Vec<Vec<Option<&'a crate::sheet::SheetCell>>>> {
    let (name, (r0, c0, r1, c1)) = parse(reference)?;
    if r0 == r1 || c0 == c1 {
        return Some(vec![cells(sheets, reference, visible_only)?]);
    }
    let sheet = sheets.iter().find(|(n, _)| *n == name || n.to_lowercase() == name.to_lowercase()).map(|(_, s)| s)?;
    if u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1) > 200_000 {
        return None;
    }
    let in_columns = match values.and_then(parse).map(|(_, r)| r) {
        Some((vr0, vc0, vr1, vc1)) if vc0 == vc1 && vr1 > vr0 => true,
        Some((vr0, vc0, vr1, vc1)) if vr0 == vr1 && vc1 > vc0 => false,
        _ => r1 - r0 >= c1 - c0,
    };
    let rows: Vec<u32> = (r0..=r1).filter(|row| !visible_only || !(sheet.hidden_rows.contains_key(row) || sheet.filtered_rows.contains(row))).collect();
    let columns: Vec<u32> = (c0..=c1).filter(|column| !visible_only || !sheet.hidden_columns.contains_key(column)).collect();
    let levels: Vec<Vec<_>> = if in_columns {
        columns.iter().rev().map(|&column| rows.iter().map(|&row| sheet.cell(row, column)).collect()).collect()
    } else {
        rows.iter().rev().map(|&row| columns.iter().map(|&column| sheet.cell(row, column)).collect()).collect()
    };
    Some(if levels.is_empty() { vec![Vec::new()] } else { levels })
}

/// The labels of a series' categories (`reference`, for the values at `values`) by level, the innermost first, as the workbook's cells are now; `None` when they are not cells of it.
pub fn category_labels(presentation: &Presentation, reference: &str, values: Option<&str>, visible_only: bool) -> Option<Vec<Vec<String>>> {
    let named = if parse(reference).is_none() || values.is_some_and(|v| parse(v).is_none()) { named_references(presentation) } else { HashMap::new() };
    let now = |r: &str| named.get(r).cloned().unwrap_or_else(|| r.to_string());
    let levels = category_cells(&sheets_of(presentation), &now(reference), values.map(now).as_deref(), visible_only)?.into_iter().map(|level| level.into_iter().map(shown).collect()).collect();
    Some(levels)
}

/// The groups of an outer level of the categories: each starts at a label and runs to the next one (first category, how many, name).
pub fn level_groups(labels: &[String]) -> Vec<(usize, usize, String)> {
    let starts: Vec<usize> = (0..labels.len()).filter(|&i| !labels[i].is_empty()).collect();
    starts.iter().enumerate().map(|(k, &i)| (i, starts.get(k + 1).unwrap_or(&labels.len()) - i, labels[i].clone())).collect()
}

/// The outer levels of the categories (`levels`: all of them, the innermost first) on the category axis that shows them.
pub fn set_category_levels(axes: &mut [crate::chart::Axis], levels: &[Vec<String>]) {
    if let Some(axis) = axes.iter_mut().find(|a| a.kind == crate::chart::AxisKind::Category && !a.deleted) {
        axis.category_levels = levels.iter().skip(1).map(|level| level_groups(level)).collect();
    }
}

fn shown(cell: Option<&crate::sheet::SheetCell>) -> String {
    cell.map(|c| c.text.clone()).unwrap_or_default()
}

fn number(cell: Option<&crate::sheet::SheetCell>) -> Option<Number> {
    match cell.map(|c| &c.value) {
        Some(CellValue::Number(v)) => Some(Number(*v)),
        _ => None,
    }
}

/// The ONE place that decides a value axis's number format (loading, a cell edit, the screen and every export read `Axis::format`, which
/// this sets): an axis with `source_linked` (`c:numFmt sourceLinked="1"`) shows the number format of the cells its first series plots (a
/// scatter chart's X axis: the cells of its X values), as Excel does; any other axis keeps the `formatCode` the file gave. A linked axis
/// whose cells cannot be read (no such sheet, an empty range) keeps the format it has.
pub fn link_axis_formats(chart: &mut Chart, sheets: &[(String, Arc<Sheet>)]) {
    if chart.ex.is_some() || chart.pivot_source.is_some() {
        return;
    }
    let mut next = 0usize;
    let mut found: Vec<(u32, String)> = Vec::new();
    for group in &chart.groups {
        let scatter = matches!(group.kind, crate::chart::ChartType::Scatter { .. } | crate::chart::ChartType::Bubble { .. });
        if let Some(r) = chart.cell_refs.get(next).filter(|_| !group.series.is_empty()) {
            for (i, id) in group.axes.iter().enumerate() {
                let reference = if i == 0 { r.categories.as_deref().filter(|_| scatter) } else { r.values.as_deref() };
                let Some(reference) = reference else { continue };
                if found.iter().any(|(f, _)| f == id) {
                    continue;
                }
                let Some((name, (row, column, _, _))) = parse(reference) else { continue };
                let Some((_, sheet)) = sheets.iter().find(|(n, _)| n.to_lowercase() == name.to_lowercase()) else { continue };
                let Some(cell) = sheet.cell(row, column) else { continue };
                if let Some(style) = sheet.styles.get(cell.style as usize) {
                    found.push((*id, style.number_format.clone()));
                }
            }
        }
        next += group.series.len();
    }
    for axis in chart.axes.iter_mut().filter(|a| a.source_linked && a.kind == crate::chart::AxisKind::Value) {
        if let Some((_, format)) = found.iter().find(|(id, _)| *id == axis.id) {
            axis.format = format.clone();
        }
    }
}

/// Every chart of a sheet of the workbook: its linked axes (`link_axis_formats`) take their number formats from the cells (after loading).
pub fn link_charts_axis_formats(presentation: &mut Presentation) {
    if presentation.workbook.is_none() {
        return;
    }
    let sheets = sheets_of(presentation);
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ShapeKind::Chart(chart) = &mut shape.kind
                && chart.axes.iter().any(|a| a.source_linked)
            {
                let mut next = (**chart).clone();
                link_axis_formats(&mut next, &sheets);
                if next != **chart {
                    **chart = next;
                }
            }
        }
    }
}

/// What the references of the charts that are names (`[0]!Amounts`, `Sheet1!Amounts`) stand for now: the reference as the file has it, and
/// the range (`Sheet1!$A$2:$A$5`) the name gives, which may be worked out (`OFFSET(..)`). A name that gives no range is not in it, nor is
/// one of another workbook (`[1]!Amounts`).
fn named_references(presentation: &Presentation) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(workbook) = presentation.workbook.as_deref() else { return out };
    let charts = presentation.slides.iter().flat_map(|s| &s.shapes).chain(hidden_shapes(presentation)).filter_map(|sh| match &sh.kind {
        ShapeKind::Chart(c) => Some(c),
        _ => None,
    });
    let mut view = None;
    for reference in charts.flat_map(|c| &c.cell_refs).flat_map(|r| [&r.name, &r.categories, &r.values, &r.sizes]).flatten() {
        if parse(reference).is_some() || out.contains_key(reference) {
            continue;
        }
        let Some((prefix, name)) = reference.trim_start_matches('=').rsplit_once('!') else { continue };
        let prefix = ibis_calc::formula::unquote_sheet(prefix);
        let sheet = match workbook.sheets.iter().position(|s| s.name.to_lowercase() == prefix.to_lowercase()) {
            Some(i) => i,
            // The workbook's own name: worked out from a sheet that has none of its own by that name.
            None if prefix == "[0]" => (0..workbook.sheets.len()).find(|i| !workbook.names.iter().any(|n| n.sheet == Some(*i) && n.name.to_lowercase() == name.to_lowercase())).unwrap_or(0),
            None => continue,
        };
        // Only a name: a formula is not what a series' reference holds.
        if !workbook.names.iter().any(|n| n.name.to_lowercase() == name.to_lowercase()) {
            continue;
        }
        let view = view.get_or_insert_with(|| crate::sheet_calc::BookView::new(presentation));
        let Some(a) = ibis_calc::recalc::evaluate_area(view, (sheet, 0, 0), name) else { continue };
        let Some(of) = workbook.sheets.get(a.sheet) else { continue };
        let (first, last) = (crate::sheet::cell_name(a.first_column, a.first_row), crate::sheet::cell_name(a.last_column, a.last_row));
        out.insert(reference.clone(), format!("'{}'!{first}:{last}", of.name.replace('\'', "''")));
    }
    out
}

/// `chart` read again from the cells its series name, `None` if nothing changed. `named`: `named_references`.
fn refreshed(chart: &Chart, sheets: &[(String, Arc<Sheet>)], named: &HashMap<String, String>) -> Option<Chart> {
    let total: usize = chart.groups.iter().map(|g| g.series.len()).sum();
    if chart.ex.is_some() || chart.pivot_source.is_some() || chart.cell_refs.len() != total {
        return None;
    }
    let mut out = chart.clone();
    let scatter: Vec<bool> = out.groups.iter().flat_map(|g| g.series.iter().map(|_| matches!(g.kind, crate::chart::ChartType::Scatter { .. } | crate::chart::ChartType::Bubble { .. }))).collect();
    let now = |r: &Option<String>| r.as_ref().map(|r| named.get(r).unwrap_or(r).clone());
    let refs: Vec<SeriesCells> = chart.cell_refs.iter().map(|r| SeriesCells { name: now(&r.name), categories: now(&r.categories), values: now(&r.values), sizes: now(&r.sizes) }).collect();
    let refs: &[SeriesCells] = &refs;
    let mut levels: Option<Vec<Vec<String>>> = None;
    for ((series, r), is_scatter) in out.groups.iter_mut().flat_map(|g| g.series.iter_mut()).zip(refs).zip(scatter) {
        if let Some(cells) = r.name.as_deref().and_then(|f| cells(sheets, f, false)) {
            series.name = cells.into_iter().map(shown).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        }
        if is_scatter {
            if let Some(cells) = r.categories.as_deref().and_then(|f| cells(sheets, f, chart.plot_vis_only)) {
                series.x_values = cells.into_iter().map(number).collect();
            }
        } else if let Some(cells) = r.categories.as_deref().and_then(|f| category_cells(sheets, f, r.values.as_deref(), chart.plot_vis_only)) {
            let labels: Vec<Vec<String>> = cells.into_iter().map(|level| level.into_iter().map(shown).collect()).collect();
            series.categories = labels[0].clone();
            levels.get_or_insert(labels);
        }
        if let Some(cells) = r.values.as_deref().and_then(|f| cells(sheets, f, chart.plot_vis_only)) {
            series.values = cells.into_iter().map(number).collect();
        }
        if let Some(cells) = r.sizes.as_deref().and_then(|f| cells(sheets, f, chart.plot_vis_only)) {
            series.bubble_sizes = cells.into_iter().map(number).collect();
        }
    }
    if let Some(levels) = levels {
        set_category_levels(&mut out.axes, &levels);
    }
    // The axes' formats are of the cells the names stand for; the chart keeps its references as they are.
    let own = std::mem::replace(&mut out.cell_refs, refs.to_vec());
    link_axis_formats(&mut out, sheets);
    out.cell_refs = own;
    (out != *chart).then_some(out)
}

/// The cells of `range` of the sheet named (in lower case) `name`: text, number and number format of each.
fn grid(sheets: &[(String, Arc<Sheet>)], name: &str, range: crate::CellRange) -> Option<crate::chart::ExCells> {
    let (_, sheet) = sheets.iter().find(|(n, _)| n.to_lowercase() == name.to_lowercase())?;
    let last_row = range.last_row.min(sheet.cells.iter().map(|c| c.row).max().unwrap_or(0));
    let last_column = range.last_column.min(sheet.cells.iter().map(|c| c.column).max().unwrap_or(0));
    let mut out = Vec::new();
    for row in range.first_row..=last_row {
        let mut line = Vec::new();
        for column in range.first_column..=last_column {
            line.push(match sheet.cell(row, column) {
                Some(c) => (c.text.clone(), if let CellValue::Number(n) = c.value { Some(n) } else { None }, sheet.styles.get(c.style as usize).map(|s| s.number_format.clone()).unwrap_or_else(|| "General".into())),
                None => (String::new(), None, "General".into()),
            });
        }
        out.push(line);
    }
    Some(out)
}

/// A chartEx chart made again from its cells; what the user set on it (title, legend, …) stays.
fn refreshed_ex(chart: &Chart, sheets: &[(String, Arc<Sheet>)]) -> Option<Chart> {
    let source = chart.ex_source.as_ref().filter(|s| s.1)?;
    let new = source.0.rebuild(&|name, range| grid(sheets, name, range))?;
    let mut out = chart.clone();
    out.groups = new.groups;
    out.axes = new.axes;
    out.ex = new.ex;
    (out != *chart).then_some(out)
}

/// The sheets of the workbook with their names.
fn sheets_of(presentation: &Presentation) -> Vec<(String, Arc<Sheet>)> {
    let mut sheets: Vec<(String, Arc<Sheet>)> = Vec::new();
    let Some(workbook) = presentation.workbook.as_ref() else { return sheets };
    for ws in &workbook.sheets {
        let sheet = match ws.slide {
            Some(id) => presentation.slides.iter().find(|s| s.id == id).and_then(sheet_of_slide).cloned(),
            None => ws.hidden.clone(),
        };
        if let Some(sheet) = sheet {
            sheets.push((ws.name.clone(), sheet));
        }
    }
    sheets
}

/// A chartEx `chart` made again from the cells of the workbook now (after its settings changed), as it is.
pub fn rebuilt_ex(presentation: &Presentation, chart: &Chart) -> Chart {
    let sheets = sheets_of(presentation);
    refreshed_ex(chart, &sheets).unwrap_or_else(|| chart.clone())
}

/// The shapes of the hidden sheets (`WorkbookSheet::hidden_shapes`).
fn hidden_shapes(presentation: &Presentation) -> impl Iterator<Item = &crate::model::Shape> {
    presentation.workbook.iter().flat_map(|w| w.sheets.iter()).flat_map(|ws| ws.hidden_shapes.iter())
}

/// The charts of the hidden sheets, as `new` gives them (`None`: as they are): they follow the cells as those of the shown sheets do
/// (K0331: shown again, a chart is the same as when it was hidden).
fn on_hidden_charts(presentation: &mut Presentation, new: &dyn Fn(&Chart) -> Option<Chart>) {
    let Some(workbook) = presentation.workbook.as_ref() else { return };
    let changes: Vec<(usize, usize, Chart)> = workbook
        .sheets
        .iter()
        .enumerate()
        .flat_map(|(wi, ws)| ws.hidden_shapes.iter().enumerate().map(move |(hi, sh)| (wi, hi, sh)))
        .filter_map(|(wi, hi, sh)| match &sh.kind {
            ShapeKind::Chart(chart) => new(chart).map(|c| (wi, hi, c)),
            _ => None,
        })
        .collect();
    if changes.is_empty() {
        return;
    }
    let workbook = Arc::make_mut(presentation.workbook.as_mut().unwrap());
    for (wi, hi, chart) in changes {
        workbook.sheets[wi].hidden_shapes[hi].kind = ShapeKind::Chart(Box::new(chart));
    }
}

/// Every chart of a sheet of the workbook that reads cells, drawn from them again.
pub fn refresh_charts(presentation: &mut Presentation) {
    if presentation.workbook.is_none() {
        return;
    }
    // Quick out: no chart that follows cells.
    let any = presentation.slides.iter().flat_map(|s| &s.shapes).chain(hidden_shapes(presentation)).any(|sh| matches!(&sh.kind, ShapeKind::Chart(c) if !c.cell_refs.is_empty() || c.ex_source.is_some()));
    if !any {
        return;
    }
    let sheets = sheets_of(presentation);
    let named = named_references(presentation);
    on_hidden_charts(presentation, &|chart| refreshed(chart, &sheets, &named).or_else(|| refreshed_ex(chart, &sheets)));
    let mut changes: Vec<(usize, usize, Chart)> = Vec::new();
    for (si, slide) in presentation.slides.iter().enumerate() {
        for (hi, shape) in slide.shapes.iter().enumerate() {
            if let ShapeKind::Chart(chart) = &shape.kind {
                if let Some(new) = refreshed(chart, &sheets, &named).or_else(|| refreshed_ex(chart, &sheets)) {
                    changes.push((si, hi, new));
                }
            }
        }
    }
    for (si, hi, chart) in changes {
        presentation.slides[si].shapes[hi].kind = ShapeKind::Chart(Box::new(chart));
    }
}

/// The charts of a sheet that a file wrote without the data they draw (no `c:numCache` or `c:strCache`, as some programs
/// leave them out), read from the cells they name; the other charts are left as the file has them.
pub fn fill_charts_without_data(presentation: &mut Presentation) {
    if presentation.workbook.is_none() {
        return;
    }
    let empty = |c: &Chart| {
        c.cell_refs.iter().zip(c.groups.iter().flat_map(|g| &g.series)).any(|(r, s)| (r.values.is_some() && s.values.iter().all(Option::is_none)) || (r.categories.is_some() && s.categories.iter().all(String::is_empty) && s.x_values.is_empty()))
    };
    let wanted = presentation.slides.iter().flat_map(|s| &s.shapes).chain(hidden_shapes(presentation)).any(|sh| matches!(&sh.kind, ShapeKind::Chart(c) if empty(c)));
    if !wanted {
        return;
    }
    let sheets = sheets_of(presentation);
    let named = named_references(presentation);
    on_hidden_charts(presentation, &|chart| if empty(chart) { refreshed(chart, &sheets, &named) } else { None });
    let mut changes: Vec<(usize, usize, Chart)> = Vec::new();
    for (si, slide) in presentation.slides.iter().enumerate() {
        for (hi, shape) in slide.shapes.iter().enumerate() {
            if let ShapeKind::Chart(chart) = &shape.kind
                && empty(chart)
                && let Some(new) = refreshed(chart, &sheets, &named)
            {
                changes.push((si, hi, new));
            }
        }
    }
    for (si, hi, chart) in changes {
        presentation.slides[si].shapes[hi].kind = ShapeKind::Chart(Box::new(chart));
    }
}

/// Rewrite all chart cell references (`cell_refs` and `ex_source`) in `presentation` using `f`: the charts of the hidden
/// sheets as those of the shown ones.
pub fn rewrite_chart_references(presentation: &mut Presentation, f: &dyn Fn(&str) -> String) {
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ShapeKind::Chart(chart) = &mut shape.kind
                && let Some(new) = with_references(chart, f)
            {
                **chart = new;
            }
        }
    }
    on_hidden_charts(presentation, &|chart| with_references(chart, f));
}

/// The charts of pivot tables on sheet `old`, now called `new`: their pivot table's name (`Sheet1!PivotTable1`) with it (K0382).
pub(crate) fn rename_pivot_sources(presentation: &mut Presentation, old: &str, new: &str) {
    let renamed = |chart: &Chart| chart.pivot_source.as_deref().and_then(|p| crate::pivot::renamed_pivot_source(p, old, new));
    for shape in presentation.slides.iter_mut().flat_map(|s| &mut s.shapes) {
        if let ShapeKind::Chart(chart) = &mut shape.kind
            && let Some(name) = renamed(chart)
        {
            chart.pivot_source = Some(name);
        }
    }
    on_hidden_charts(presentation, &|chart| Some(Chart { pivot_source: Some(renamed(chart)?), ..chart.clone() }));
}

/// `chart` with its cell references passed through `f`; `None` where none of them changes.
fn with_references(chart: &Chart, f: &dyn Fn(&str) -> String) -> Option<Chart> {
    let mut refs = chart.cell_refs.clone();
    for slot in refs.iter_mut().flat_map(|r| [&mut r.name, &mut r.categories, &mut r.values, &mut r.sizes]).flatten() {
        *slot = f(slot);
    }
    let source = chart.ex_source.as_ref().and_then(|source| {
        let mut next = source.0.rewrite_references(f)?;
        next.1 = source.1;
        Some(next)
    });
    if refs == chart.cell_refs && source.is_none() {
        return None;
    }
    let mut new = chart.clone();
    new.cell_refs = refs;
    if source.is_some() {
        new.ex_source = source;
    }
    Some(new)
}

/// The charts of the workbook no longer read cells (what they show stays as it is).
pub fn unlink_charts(presentation: &mut Presentation) {
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ShapeKind::Chart(chart) = &mut shape.kind {
                if !chart.cell_refs.is_empty() {
                    chart.cell_refs.clear();
                }
                // (A chartEx chart keeps its source, for the settings written into its part, but stops following.)
                if let Some(source) = chart.ex_source.as_mut() {
                    source.1 = false;
                }
            }
        }
    }
}
