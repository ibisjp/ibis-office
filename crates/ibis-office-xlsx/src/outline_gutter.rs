// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! アウトラインの欄 (GitHub issue #291): the rows (columns) that are grouped (データ > グループ化) show a bracket line at the left (top) of the
//! headers, a − button at the row (column) after each group that hides it (a + button when it is hidden), and the level buttons 1, 2, … at the
//! corner that show the groups down to that level. The sizes are Excel's, measured (`ibis_office_shell::sheet_metrics::outline_button_size`).

use std::collections::BTreeMap;

use gpui_kit::*;
use ibis_doc_model::sheet::Sheet;
use ibis_doc_model::sheet_command::{Axis, outline_summary_line};
use ibis_doc_model::{Command, SheetCommand};

use crate::ext::*;
use crate::shell::editor::BaseEditor;

// Excel's: the lines (171, 171, 171) and the buttons' edges (130, 135, 144).
const LINE: u32 = 0xABABAB;
const BOX_BORDER: u32 = 0x828790;
const BOX_BACKGROUND: u32 = 0xE4E4E4;
const BUTTON_TEXT: u32 = 0x404040;
// Excel 365 (96 DPI, 100%, tasks/doc/test-design/issue-469.md §6 E1/E2): a 2 px outline line takes clicks on
// `[line - 1, line + 4)` (dx/dy = -1..=+3, 5 px wide: 1 px before the 2 px line through 2 px toward the hook side).
const LINE_HIT_BEFORE: f32 = 1.0;
const LINE_HIT_WIDTH: f32 = 5.0;

/// What `paint` recorded for hit-testing and inspection.
pub(crate) struct PaintedOutline {
    pub(crate) buttons: Vec<OutlineButton>,
    pub(crate) line_hits: Vec<OutlineButton>,
    pub(crate) lines: Vec<(f32, f32, f32, f32)>,
}

/// What a press in the outline's area does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutlineAction {
    /// Hide (`hide`) or show the rows (columns) `first..=last` of a group.
    Toggle { axis: Axis, first: u32, last: u32, hide: bool },
    /// The level button numbered `level` (1, 2, …): the groups above that level are shown, the rows of `level` and deeper are hidden.
    Level { axis: Axis, level: u8 },
}

/// A button as it was painted: its rectangle in window pixels (x, y, width, height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OutlineButton {
    pub(crate) rect: (f32, f32, f32, f32),
    pub(crate) action: OutlineAction,
}

/// The runs of consecutive rows (columns) whose level is `level` or deeper, as `(first, last)`.
pub(crate) fn runs(levels: &BTreeMap<u32, u8>, level: u8) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (&line, &l) in levels {
        if l < level {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 + 1 == line => last.1 = line,
            _ => out.push((line, line)),
        }
    }
    out
}

/// Whether line `i` is hidden (its size is 0).
fn hidden(sizes: &[i64], i: u32) -> bool {
    sizes.get(i as usize) == Some(&0)
}

/// The command a press does: the model works out what is hidden, shown and marked collapsed (`SheetCommand::CollapseGroup`, `ShowOutlineLevel`).
pub(crate) fn command_for(slide: ibis_doc_model::SlideId, action: OutlineAction) -> Command {
    Command::Sheet(match action {
        OutlineAction::Toggle { axis, first, last, hide } => SheetCommand::CollapseGroup { sheet: slide, axis, first, last, collapse: hide },
        OutlineAction::Level { axis, level } => SheetCommand::ShowOutlineLevel { sheet: slide, axis, level },
    })
}

/// The most levels either axis has.
fn depth(levels: &BTreeMap<u32, u8>) -> u8 {
    levels.values().copied().max().unwrap_or(0)
}

/// Paint the outline of both axes as Excel draws it (measured at 96 DPI, `tasks/doc/requests/2026-11-24-291-outline-measure-result.md`): `rows` and
/// `columns` are where the headers were painted (index, start, end in window pixels), `o` the top left of the headers, `(gw, gh)` the size of the
/// outline's strips and `(head_w, head_h)` the size of the headers with them, `b` the side of a button. Returns the buttons painted.
///
/// Rows: the level buttons side by side in the band of the column headers (above them when no column is grouped), one line 2 px wide for each group
/// in the column of its level (`b` apart) from 1 px below the group's top, with a 6 px hook there, down to 1 px above the next row, where the − (or +)
/// button of the group is. Columns: the same turned about: the level buttons one under the other above the row numbers, lines in the row of their
/// level, the buttons at the middle of the column after the group; a dot at each detail line. Also returns the lines and dots painted (x, y, width, height). With the totals above (left), the button is in the row (column)
/// before the group and the line runs from below it to the group's far end, with the hook there (`Sheet::outline_summary_above`, `outline_summary_left`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint(
    window: &mut Window,
    cx: &mut App,
    sheet: &Sheet,
    o: Point<Pixels>,
    (gw, gh): (f32, f32),
    (head_w, head_h): (f32, f32),
    rows: &[(u32, f32, f32)],
    columns: &[(u32, f32, f32)],
    label: &dyn Fn(&mut Window, &mut App, String, Rgba, Pixels, Pixels, Pixels, Pixels),
    // The window's width when the sheet runs right to left: the row strip is at the right edge (outside the row numbers), its lines, buttons and hooks turned over in it.
    window_width: Option<f32>,
) -> PaintedOutline {
    let mut buttons = Vec::new();
    let mut line_hits = Vec::new();
    let b = crate::shell::sheet_metrics::outline_button_size(sheet);
    let (line, border, background, text) = (rgb(LINE), rgb(BOX_BORDER), rgb(BOX_BACKGROUND), rgb(BUTTON_TEXT));
    let (dr, dc) = (depth(&sheet.outline_rows), depth(&sheet.outline_columns));
    let (ox, oy) = (f32::from(o.x), f32::from(o.y));
    // `x` of a thing `w` wide, measured from the strip's start (the left edge in a sheet that runs left to right), turned over in the window's width for one that runs right to left.
    let flip = |x: f32, w: f32| window_width.map_or(x, |width| ox + width - (x - ox) - w);
    let quad = |window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Rgba| window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(w), px(h))), color));
    // A line of a group (or a detail's dot), painted and kept for what is measured of it (`HeaderGeometry::outline_lines`).
    let lines = std::cell::RefCell::new(Vec::new());
    let bar = |window: &mut Window, x: f32, y: f32, w: f32, h: f32| {
        lines.borrow_mut().push((x, y, w, h));
        quad(window, x, y, w, h, line);
    };
    // A button: a square with a border, and what is in it.
    let button = |window: &mut Window, cx: &mut App, x: f32, y: f32, glyph: &str| {
        quad(window, x, y, b, b, border);
        quad(window, x + 1., y + 1., b - 2., b - 2., background);
        match glyph {
            "-" | "+" => {
                let (bar, thick) = ((b / 2.).round(), (b / 12.).round().max(1.));
                let (cx0, cy0) = (x + (b / 2.).floor(), y + (b / 2.).floor());
                quad(window, cx0 - (bar / 2.).floor(), cy0, bar, thick, text);
                if glyph == "+" {
                    quad(window, cx0, cy0 - (bar / 2.).floor(), thick, bar, text);
                }
            }
            number => label(window, cx, number.to_string(), text, px(x), px(y), px(b), px(b)),
        }
    };
    // The level buttons: 1 to the deepest level + 1.
    for level in 1..=dr.saturating_add(1) {
        if dr == 0 {
            break;
        }
        let (x, y) = (flip(ox + 2.0 + b * f32::from(level - 1), b), if dc > 0 { oy + gh + 1.0 } else { oy });
        button(window, cx, x, y, &level.to_string());
        buttons.push(OutlineButton { rect: (x, y, b, b), action: OutlineAction::Level { axis: Axis::Rows, level } });
    }
    for level in 1..=dc.saturating_add(1) {
        if dc == 0 {
            break;
        }
        let (x, y) = (flip(ox + gw + crate::shell::sheet_metrics::outline_extra(sheet).0, b), oy + b * f32::from(level - 1));
        button(window, cx, x, y, &level.to_string());
        buttons.push(OutlineButton { rect: (x, y, b, b), action: OutlineAction::Level { axis: Axis::Columns, level } });
    }
    // Where a line of level `level` lies across its strip: the button's start and the line's, in the strip.
    let line_at = |level: u8| (2.0 + b * f32::from(level - 1), 2.0 + b * f32::from(level - 1) + (b / 2.).floor() - 3.0);
    let hook = 6.0;
    // The groups of the rows.
    let strip_top = oy + head_h;
    let strip_bottom = rows.iter().map(|r| r.2).fold(strip_top, f32::max);
    // What scrolls under the headers is cut off at the strips' edges, in the picture and for the presses (#291 W1).
    let clip = |rect: (f32, f32, f32, f32), (min_x, min_y): (f32, f32)| -> Option<(f32, f32, f32, f32)> {
        let (x, y) = (rect.0.max(min_x), rect.1.max(min_y));
        let (w, h) = (rect.0 + rect.2 - x, rect.1 + rect.3 - y);
        (w > 0.0 && h > 0.0).then_some((x, y, w, h))
    };
    let mask = |x: f32, y: f32| Some(ContentMask { bounds: Bounds::new(point(px(x), px(y)), size(px(100_000.), px(100_000.))) });
    // ... and it does not run over the level buttons (which are taller than our column headers).
    let level_bottom = oy + if dc > 0 { gh + 1.0 } else { 0.0 } + b;
    let row_clip = (ox, if dr > 0 { strip_top.max(level_bottom) } else { strip_top });
    window.with_content_mask(mask(row_clip.0, row_clip.1), |window| {
    for level in 1..=dr {
        let (button_x, line_x) = line_at(level);
        let (button_x, line_x) = (ox + button_x, ox + line_x);
        for (first, last) in runs(&sheet.outline_rows, level) {
            let span = |i: u32| rows.iter().find(|r| r.0 == i).map(|r| (r.1, r.2));
            let summary_line = outline_summary_line(first, last, sheet.outline_summary_above);
            let is_hidden = summary_line.is_some_and(|l| sheet.collapsed_rows.contains(&l)) || (sheet.rows.len() > last as usize && (first..=last).all(|i| hidden(&sheet.rows, i)));
            let (last_seen, first_seen) = (rows.last().map(|r| r.0), rows.first().map(|r| r.0));
            if last_seen.is_some_and(|r| first > r + u32::from(sheet.outline_summary_above)) || first_seen.is_some_and(|r| last + u32::from(!sheet.outline_summary_above) < r) {
                continue;
            }
            let summary = summary_line.and_then(span).filter(|s| s.1 > s.0);
            if !is_hidden {
                if sheet.outline_summary_above {
                    // Totals above: the line runs from below the total row's own grid line to the last row's lower edge, the hook at that end.
                    let top = summary.map_or(strip_top, |s| s.1).max(strip_top);
                    let bottom = span(last).map_or(strip_bottom, |s| s.1 + 1.0);
                    if bottom > top {
                        bar(window, flip(line_x, 2.0), top, 2.0, bottom - top);
                        if let Some(rect) = clip((flip(line_x - LINE_HIT_BEFORE, LINE_HIT_WIDTH), top, LINE_HIT_WIDTH, bottom - top), row_clip) {
                            line_hits.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Rows, first, last, hide: true } });
                        }
                        if let Some(s) = span(last) {
                            bar(window, flip(line_x, hook), s.1 - 1.0, hook, 2.0);
                        }
                    }
                } else {
                    let top = span(first).map_or(strip_top, |s| s.0 + 1.0).max(strip_top);
                    // It stops on the grid line above the total row (Excel 365, #291 8.2: at 315 over a button at 316..332, also over a row 40 px high, where the
                    // button is 11 px further down): it never runs into the button, which is inside the row.
                    let bottom = summary.map_or(strip_bottom, |s| s.0);
                    if bottom > top {
                        bar(window, flip(line_x, 2.0), top, 2.0, bottom - top);
                        if let Some(rect) = clip((flip(line_x - LINE_HIT_BEFORE, LINE_HIT_WIDTH), top, LINE_HIT_WIDTH, bottom - top), row_clip) {
                            line_hits.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Rows, first, last, hide: true } });
                        }
                        if span(first).is_some() {
                            bar(window, flip(line_x, hook), top, hook, 2.0);
                        }
                    }
                }
            }
            if let Some((s_top, s_bottom)) = summary {
                let button_x = flip(button_x, b);
                // Inside the total row (its grid line is its last pixel): at the middle of a row higher than the button, cut to the row in one lower (Excel 365, #291 8.2:
                // 316..332 in the row 315..333, 327..343 in a row of 40 px, 410..420 of 407..423 in a row of 12 px), so it touches neither the rows around it nor the headers.
                let (inside_top, inside_bottom) = (s_top, s_bottom - 1.0);
                let y = inside_top + ((inside_bottom - inside_top - b) / 2.0).floor();
                window.with_content_mask(Some(ContentMask { bounds: Bounds::new(point(px(button_x), px(inside_top)), size(px(b), px((inside_bottom - inside_top).max(0.0)))) }), |window| {
                    button(window, cx, button_x, y, if is_hidden { "+" } else { "-" });
                });
                let row_rect = (button_x, y.max(inside_top), b, (y + b).min(inside_bottom) - y.max(inside_top));
                if let Some(rect) = clip(row_rect, row_clip).filter(|r| r.3 > 0.0) {
                    buttons.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Rows, first, last, hide: !is_hidden } });
                }
            }
        }
    }
    });
    // The groups of the columns, likewise.
    // (The row numbers are at the right of a sheet that runs right to left: the columns' strip begins at the window's left edge.)
    let strip_left = if window_width.is_some() { ox } else { ox + head_w };
    let strip_right = columns.iter().map(|c| c.2).fold(strip_left, f32::max);
    let column_clip = (if dc > 0 && window_width.is_none() { strip_left.max(ox + gw + crate::shell::sheet_metrics::outline_extra(sheet).0 + b) } else { strip_left }, oy);
    window.with_content_mask(mask(column_clip.0, column_clip.1), |window| {
    // A total column's button: at the middle of the column inside its grid line (Excel 365, #291 8.2: 559..575 in the column 532..603).
    let column_button_x = |(left, right): (f32, f32)| left + ((right - 1.0 - left - b) / 2.0).floor();
    for level in 1..=dc {
        let (button_y, line_y) = line_at(level);
        let (button_y, line_y) = (oy + button_y, oy + line_y);
        for (first, last) in runs(&sheet.outline_columns, level) {
            let span = |i: u32| columns.iter().find(|c| c.0 == i).map(|c| (c.1, c.2));
            let summary_line = outline_summary_line(first, last, sheet.outline_summary_left);
            let is_hidden = summary_line.is_some_and(|l| sheet.collapsed_columns.contains(&l)) || (sheet.columns.len() > last as usize && (first..=last).all(|i| hidden(&sheet.columns, i)));
            let (last_seen, first_seen) = (columns.last().map(|c| c.0), columns.first().map(|c| c.0));
            if last_seen.is_some_and(|c| first > c + u32::from(sheet.outline_summary_left)) || first_seen.is_some_and(|c| last + u32::from(!sheet.outline_summary_left) < c) {
                continue;
            }
            let summary = summary_line.and_then(span).filter(|s| s.1 > s.0);
            if !is_hidden {
                if sheet.outline_summary_left {
                    let left = summary.map_or(strip_left, |s| column_button_x(s) + b + 2.0).max(strip_left);
                    let right = span(last).map_or(strip_right, |s| s.1 + 1.0);
                    if right > left {
                        bar(window, left, line_y, right - left, 2.0);
                        if let Some(rect) = clip((left, line_y - LINE_HIT_BEFORE, right - left, LINE_HIT_WIDTH), column_clip) {
                            line_hits.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Columns, first, last, hide: true } });
                        }
                        if let Some(s) = span(last) {
                            bar(window, s.1 - 1.0, line_y, 2.0, hook);
                        }
                    }
                } else {
                    let left = span(first).map_or(strip_left, |s| s.0 + 1.0).max(strip_left);
                    // Up to the button's left edge (Excel 365, #291 8.2: 558 before a button at 559..575).
                    let right = summary.map_or(strip_right, column_button_x);
                    if right > left {
                        bar(window, left, line_y, right - left, 2.0);
                        if let Some(rect) = clip((left, line_y - LINE_HIT_BEFORE, right - left, LINE_HIT_WIDTH), column_clip) {
                            line_hits.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Columns, first, last, hide: true } });
                        }
                        if span(first).is_some() {
                            bar(window, left, line_y, 2.0, hook);
                        }
                    }
                }
            }
            if let Some((s_left, s_right)) = summary {
                let x = column_button_x((s_left, s_right));
                // Inside the total column (cut to it where it is narrower than the button, as the rows'), so it does not reach into the columns beside it.
                let (inside_left, inside_right) = (s_left, s_right - 1.0);
                window.with_content_mask(Some(ContentMask { bounds: Bounds::new(point(px(inside_left), px(button_y)), size(px((inside_right - inside_left).max(0.0)), px(b))) }), |window| {
                    button(window, cx, x, button_y, if is_hidden { "+" } else { "-" });
                });
                let column_rect = (x.max(inside_left), button_y, (x + b).min(inside_right) - x.max(inside_left), b);
                if let Some(rect) = clip(column_rect, column_clip).filter(|r| r.2 > 0.0) {
                    buttons.push(OutlineButton { rect, action: OutlineAction::Toggle { axis: Axis::Columns, first, last, hide: !is_hidden } });
                }
            }
        }
    }
    });
    // The line along the edge of the frozen panes goes on through the outline's strips (Excel's does; measured on Windows, #291 W7).
    if let Some((frozen_columns, frozen_rows)) = sheet.frozen {
        let frozen = rgb(crate::shell::sheet_metrics::FROZEN_LINE);
        if let Some(&(_, _, bottom)) = rows.iter().find(|r| frozen_rows > 0 && r.0 == frozen_rows - 1).filter(|_| gw > 0.0) {
            quad(window, flip(ox, gw), bottom - 1.0, gw, 1.0, frozen);
        }
        if let Some(&(_, _, right)) = columns.iter().find(|c| frozen_columns > 0 && c.0 == frozen_columns - 1).filter(|_| gh > 0.0) {
            quad(window, right - 1.0, oy, 1.0, gh, frozen);
        }
    }
    // A dot (2 x 2 px) at each detail row (column), in the column (row) of the level after its own.
    for &(row, top, bottom) in rows.iter().filter(|r| r.2 > r.1) {
        if let Some(&level) = sheet.outline_rows.get(&row) {
            let (_, line_x) = line_at(level + 1);
            bar(window, flip(ox + line_x, 2.0), (top + bottom) / 2. - 1.0, 2.0, 2.0);
        }
    }
    for &(column, left, right) in columns.iter().filter(|c| c.2 > c.1) {
        if let Some(&level) = sheet.outline_columns.get(&column) {
            let (_, line_y) = line_at(level + 1);
            bar(window, (left + right) / 2. - 1.0, oy + line_y, 2.0, 2.0);
        }
    }
    PaintedOutline { buttons, line_hits, lines: lines.into_inner() }
}

/// Exact point-in-rectangle hit test against `items`.
fn exact_hit(items: &[OutlineButton], x: f32, y: f32) -> Option<&OutlineButton> {
    items.iter().find(|b| x >= b.rect.0 && x < b.rect.0 + b.rect.2 && y >= b.rect.1 && y < b.rect.1 + b.rect.3)
}

/// The button a press at `(x, y)` is for: the one drawn there; with fingers (`touch`) a press near a button that is smaller than a finger's size (K0113 D, "当たりだけ")
/// is for the nearest of the buttons whose box grown to `min_target` around its middle holds the press (the drawn button is not changed).
pub(crate) fn button_at(buttons: &[OutlineButton], x: f32, y: f32, touch: bool) -> Option<&OutlineButton> {
    if let Some(b) = exact_hit(buttons, x, y) {
        return Some(b);
    }
    if !touch {
        return None;
    }
    let reach = ibis_office_base::touch_mode::min_target() / 2.0;
    let distance = |b: &OutlineButton| {
        let (cx, cy) = (b.rect.0 + b.rect.2 / 2.0, b.rect.1 + b.rect.3 / 2.0);
        ((x - cx).abs() - (b.rect.2 / 2.0).max(reach), (y - cy).abs() - (b.rect.3 / 2.0).max(reach), (x - cx).hypot(y - cy))
    };
    buttons
        .iter()
        .filter(|b| {
            let (dx, dy, _) = distance(b);
            dx < 0.0 && dy < 0.0
        })
        .min_by(|a, b| distance(a).2.total_cmp(&distance(b).2))
}

/// The outline control a press at `(x, y)` activates (#291, #469):
/// 1. an exact hit on a button (`+`/`-` or level number),
/// 2. an exact hit on an expanded group's line band (`[line - 1, line + 4)`),
/// 3. in touch mode, finger-expanded reach to the nearest button (K0113).
pub(crate) fn hit_at<'a>(buttons: &'a [OutlineButton], line_hits: &'a [OutlineButton], x: f32, y: f32, touch: bool) -> Option<&'a OutlineButton> {
    exact_hit(buttons, x, y)
        .or_else(|| exact_hit(line_hits, x, y))
        .or_else(|| if touch { button_at(buttons, x, y, true) } else { None })
}

#[ibis_office_macros::editor_ext(OutlineGutter)]
impl BaseEditor {
    /// A press in the outline's area: the button or group line under the pointer does what it says (one undo step).
    pub(crate) fn on_outline_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let (buttons, line_hits) = self
            .sheet_state()
            .map(|s| {
                let g = s.header_geometry.borrow();
                (g.outline_buttons.clone(), g.outline_line_hits.clone())
            })
            .unwrap_or_default();
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let Some(button) = hit_at(&buttons, &line_hits, x, y, ibis_office_base::touch_mode::now()) else { return };
        let axis = match button.action {
            OutlineAction::Toggle { axis, .. } | OutlineAction::Level { axis, .. } => axis,
        };
        if self.outline_refused_by_protection(axis, false) {
            return;
        }
        self.commit_cell_edit(cx);
        let slide = self.current_slide;
        self.run_sheet(vec![command_for(slide, button.action)], cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_doc_model::SlideId;

    fn sheet_with(rows: &[(u32, u8)], hidden_rows: &[u32]) -> Sheet {
        let mut sheet = Sheet { rows: vec![240_000; 12], ..Sheet::default() };
        for &(r, l) in rows {
            sheet.outline_rows.insert(r, l);
        }
        for &r in hidden_rows {
            sheet.rows[r as usize] = 0;
        }
        sheet
    }

    #[core::prelude::v1::test]
    fn a_run_is_the_consecutive_rows_of_that_level_or_deeper() {
        let levels: BTreeMap<u32, u8> = [(1, 1), (2, 2), (3, 2), (4, 1), (7, 1)].into();
        assert_eq!(runs(&levels, 1), vec![(1, 4), (7, 7)]);
        assert_eq!(runs(&levels, 2), vec![(2, 3)]);
        assert!(runs(&levels, 3).is_empty());
    }

    #[core::prelude::v1::test]
    fn a_press_is_one_model_command() {
        let toggle = command_for(SlideId(1), OutlineAction::Toggle { axis: Axis::Rows, first: 3, last: 6, hide: true });
        assert!(matches!(toggle, Command::Sheet(SheetCommand::CollapseGroup { first: 3, last: 6, collapse: true, .. })));
        assert!(matches!(command_for(SlideId(1), OutlineAction::Level { axis: Axis::Columns, level: 2 }), Command::Sheet(SheetCommand::ShowOutlineLevel { level: 2, .. })));
    }

    /// Excel's sizes (96 DPI, `2026-11-24-291-outline-measure-result.md`, `test/fixtures/office-truth/291-outline-button-size.tsv`): the button by the Normal font's rows and
    /// the sheet's row at the zoom, the strips of two levels of rows and columns.
    #[core::prelude::v1::test]
    fn the_strips_and_buttons_have_excels_sizes() {
        use crate::shell::sheet_metrics::{normal_font_rows, outline_button_size, outline_height, outline_width};
        // A Normal font of 11 pt whose row is 25 px at its 15 px em (游ゴシック 11's at 100 %), 5/3 of the em in general, on a sheet of rows of 18.75 pt.
        let rows = normal_font_rows(|ppem| (ppem * 5 + 1) / 3);
        let zoomed = |zoom: Option<u16>| Sheet {
            zoom,
            default_row: ibis_doc_model::EMU_PER_POINT * 75 / 4,
            normal_font_rows: ibis_doc_model::Unsaved(Some((1100, rows.clone()))),
            ..sheet_with(&[(1, 1), (2, 2)], &[])
        };
        // The lower of the font's row at the zoomed em and the sheet's row at the zoom, less a pixel, at most 42 px.
        for (zoom, size) in [(25, 5.0), (50, 11.0), (75, 17.0), (100, 24.0), (125, 29.0), (150, 36.0), (175, 42.0), (200, 42.0), (300, 42.0), (400, 42.0)] {
            assert_eq!(outline_button_size(&zoomed(Some(zoom))), size, "{zoom} %");
        }
        assert_eq!(outline_button_size(&zoomed(None)), 24.0);
        // Rows lower than the font's: the row's (rows of 9 pt, 12 px: 11 px buttons, Excel's of ＭＳ Ｐゴシック 11 so).
        let low = Sheet { default_row: ibis_doc_model::EMU_PER_POINT * 9, ..zoomed(None) };
        assert_eq!(outline_button_size(&low), 11.0);
        // Higher rows do not make it larger; no font's rows: the row's alone.
        let high = Sheet { default_row: ibis_doc_model::EMU_PER_POINT * 40, ..zoomed(None) };
        assert_eq!(outline_button_size(&high), 24.0);
        assert_eq!(outline_button_size(&Sheet { normal_font_rows: ibis_doc_model::Unsaved(None), ..high }), 42.0);
        // Rows of 18 pt (24 px): 23 px buttons at 100 %.
        let zoomed = |zoom: Option<u16>| Sheet { default_row: ibis_doc_model::EMU_PER_POINT * 18, ..zoomed(zoom) };
        assert_eq!(outline_button_size(&zoomed(None)), 23.0);
        // Rows of two levels: 3 buttons and 5 px wide; one band of buttons above the column headers.
        let rows = zoomed(None);
        // Our column headers are 20 px high, so the band of Excel's 25 px (23 + 2) lacks 5 px.
        assert_eq!((outline_width(&rows), outline_height(&rows)), (74.0, 5.0));
        // Columns only: no strip at the left (Excel's level buttons are above the row numbers); 3 buttons + 2 px above.
        let mut columns = zoomed(None);
        columns.outline_rows.clear();
        columns.outline_columns.extend([(2, 1), (3, 2)]);
        assert_eq!((outline_width(&columns), outline_height(&columns)), (0.0, 72.0));
        // At 200 % Excel's strip above the headers is 129 px (42 * 3 + 3), as at every zoom (3 buttons + 3 px); the buttons are 10 px right (Excel 9).
        columns.zoom = Some(200);
        assert_eq!((outline_width(&columns), outline_height(&columns), crate::shell::sheet_metrics::outline_extra(&columns).0), (0.0, 129.0, 10.0));
        // Both axes of two levels: 74 wide, 72 high (Excel's, 3 buttons + 3 px).
        let mut both = zoomed(None);
        both.outline_columns.extend([(2, 1), (3, 2)]);
        assert_eq!((outline_width(&both), outline_height(&both)), (74.0, 72.0));
        assert_eq!(outline_width(&Sheet::default()), 0.0);
        // X14 of the #291 design (`tasks/doc/test-design/issue-291.md`): the width of the row bar of two levels at each measured zoom (Excel, `2026-11-24-291-outline-measure-result.md`
        // 2): the button times the three level buttons plus 5 px.
        for zoom in [50, 75, 100, 125, 150, 175, 200, 300, 400] {
            let sheet = zoomed(Some(zoom));
            assert_eq!(outline_width(&sheet), outline_button_size(&sheet) * 3.0 + 5.0, "{zoom} %");
        }
        // The strip above the columns' headers is always 3 buttons + 3 px (Excel's, at every zoom measured from 25 to 400 %).
        for zoom in [50, 100, 150, 200, 400] {
            let mut both = zoomed(Some(zoom));
            both.outline_columns.extend([(2, 1), (3, 2)]);
            assert_eq!(outline_height(&both), outline_button_size(&both) * 3.0 + 3.0, "{zoom} %");
        }
    }

    #[core::prelude::v1::test]
    fn issue469_hit_at_precedence_and_5px_line_band() {
        let btn = OutlineButton { rect: (2.0, 100.0, 23.0, 23.0), action: OutlineAction::Toggle { axis: Axis::Rows, first: 2, last: 5, hide: true } };
        let level_btn = OutlineButton { rect: (2.0, 0.0, 23.0, 23.0), action: OutlineAction::Level { axis: Axis::Rows, level: 1 } };
        // Level-1 line at x = 10..12 -> hit band [9, 14) along y = 25..100.
        let line1 = OutlineButton { rect: (10.0 - LINE_HIT_BEFORE, 25.0, LINE_HIT_WIDTH, 75.0), action: OutlineAction::Toggle { axis: Axis::Rows, first: 2, last: 5, hide: true } };
        // Level-2 line at x = 33..35 -> hit band [32, 37) along y = 50..80.
        let line2 = OutlineButton { rect: (33.0 - LINE_HIT_BEFORE, 50.0, LINE_HIT_WIDTH, 30.0), action: OutlineAction::Toggle { axis: Axis::Rows, first: 3, last: 4, hide: true } };
        let buttons = [level_btn, btn];
        let lines = [line1, line2];

        // Exact button hit wins over line/touch.
        assert_eq!(hit_at(&buttons, &lines, 11.0, 105.0, false), Some(&btn));
        // 5 px band on line 1: dx = -1..=+3 (x = 9, 10, 11, 12, 13) hits; dx = -2 (x = 8) and dx = +4 (x = 14) miss.
        for x in [9.0, 10.0, 11.0, 12.0, 13.0] {
            assert_eq!(hit_at(&buttons, &lines, x, 60.0, false), Some(&line1), "x={x} should hit line1");
        }
        for x in [8.0, 14.0, 20.0, 31.0, 37.0] {
            assert_eq!(hit_at(&buttons, &lines, x, 60.0, false), None, "x={x} should miss both lines");
        }
        // Nested level-2 line hits only on [32, 37).
        for x in [32.0, 33.0, 34.0, 35.0, 36.0] {
            assert_eq!(hit_at(&buttons, &lines, x, 60.0, false), Some(&line2), "x={x} should hit line2");
        }
        // Touch directly on a line near a level button activates the line, while touch in empty space near the button expands to the button (K0113).
        assert_eq!(hit_at(&buttons, &lines, 11.0, 30.0, true), Some(&line1));
        assert_eq!(hit_at(&buttons, &lines, 20.0, 26.0, true), Some(&level_btn));
    }
}
