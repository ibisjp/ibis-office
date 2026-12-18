// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0234: Reloading an externally updated workbook keeps the visible top row, left column,
//! sub-cell offset, zoom, active sheet and selection even with AutoFilter-hidden rows,
//! manually hidden rows, collapsed outline groups, frozen panes and multi-sheet books.
//! Test design: `tasks/doc/test-design/K0234.md` (T1-T13).
use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::{Scenario, button_probe as buttons};
use crate::shell::dialog::InteractionLayer;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use crate::xlsx::view_state::{SheetScrollPosition, first_visible_scroll_position};

const F1: &str = "test/editing/k0234/filter-hidden.xlsx";
const F1E: &str = "test/editing/k0234/filter-hidden-resaved.xlsx";
const F1B: &str = "test/editing/k0234/filter-hidden-plus50.xlsx";
const F1C: &str = "test/editing/k0234/filter-hidden-condB.xlsx";
const F1D: &str = "test/editing/k0234/filter-hidden-100.xlsx";
const F1S: &str = "test/editing/k0234/filter-hidden-2sheets.xlsx";
const F1S_E: &str = "test/editing/k0234/filter-hidden-2sheets-resaved.xlsx";
const F2: &str = "test/editing/k0234/nofilter.xlsx";
const F2E: &str = "test/editing/k0234/nofilter-resaved.xlsx";
const F3: &str = "test/editing/k0234/manual-hidden.xlsx";
const F3E: &str = "test/editing/k0234/manual-hidden-resaved.xlsx";
const F4: &str = "test/editing/k0234/grouped.xlsx";
const F4E: &str = "test/editing/k0234/grouped-resaved.xlsx";
const F5: &str = "test/editing/k0234/frozen.xlsx";
const F5E: &str = "test/editing/k0234/frozen-resaved.xlsx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0234_t1_filter_hidden_reload", t1_filter_hidden_reload),
        ("shell::k0234_t2_nofilter_reload", t2_nofilter_reload),
        ("shell::k0234_t3_manual_hidden_and_grouped", t3_manual_hidden_and_grouped),
        ("shell::k0234_t4_zoom_levels", t4_zoom_levels),
        ("shell::k0234_t5_repeated_reloads", t5_repeated_reloads),
        ("shell::k0234_t6_rows_added_at_top", t6_rows_added_at_top),
        ("shell::k0234_t7_filter_condition_changed", t7_filter_condition_changed),
        ("shell::k0234_t8_truncated_to_100_rows", t8_truncated_to_100_rows),
        ("shell::k0234_t9_selection_preserved_and_clamped", t9_selection_preserved_and_clamped),
        ("shell::k0234_t10_two_sheets_switch_back", t10_two_sheets_switch_back),
        ("shell::k0234_t11_window_resized_before_reload", t11_window_resized_before_reload),
        ("shell::k0234_t12_frozen_panes", t12_frozen_panes),
        ("shell::k0234_t13_not_an_edit_and_save_as_reload", t13_not_an_edit_and_save_as_reload),
    ]
}

#[derive(Debug, Clone)]
struct ObservedView {
    pos: SheetScrollPosition,
    zoom: Option<i32>,
    page: usize,
    selection: String,
}

fn root(path: &str) -> PathBuf {
    crate::shell::scenario::repo_root().join(path)
}

fn file_of(s: &mut Scenario) -> PathBuf {
    s.with(|e, _| e.path.clone()).expect("the file has a path")
}

fn other_app_copies(from: &Path, to: &Path) {
    std::fs::copy(from, to).unwrap_or_else(|e| panic!("copy {} -> {}: {e}", from.display(), to.display()));
}

fn check(s: &mut Scenario) {
    s.update(|e, _, cx| e.check_external_update(cx));
}

fn dialog_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.watch.dialog && e.interaction_layer() == InteractionLayer::FileChanged)
}

fn observe_view(s: &mut Scenario) -> ObservedView {
    let selection = format!("{:?} {:?}", s.selected(), s.with(|e, _| e.selected_range()));
    s.with(|e, _| ObservedView {
        pos: first_visible_scroll_position(e).expect("a worksheet is open"),
        zoom: e.zoom.map(|z| (z * 100.0).round() as i32),
        page: e.presentation().slide_index(e.current_slide).unwrap_or(0) + 1,
        selection,
    })
}

fn assert_same_view(after: &ObservedView, before: &ObservedView, label: &str) {
    assert_eq!(after.page, before.page, "{label}: sheet changed: {after:?} vs {before:?}");
    assert_eq!(after.zoom, before.zoom, "{label}: zoom changed: {after:?} vs {before:?}");
    assert_eq!(after.selection, before.selection, "{label}: selection changed: {after:?} vs {before:?}");
    assert_eq!(after.pos.top_row, before.pos.top_row, "{label}: top_row drifted: {after:?} vs {before:?}");
    assert_eq!(after.pos.left_column, before.pos.left_column, "{label}: left_column drifted: {after:?} vs {before:?}");
    assert!(
        (after.pos.top_offset_px - before.pos.top_offset_px).abs() <= 0.5,
        "{label}: top_offset_px drifted: {after:?} vs {before:?}"
    );
    assert!(
        (after.pos.left_offset_px - before.pos.left_offset_px).abs() <= 0.5,
        "{label}: left_offset_px drifted: {after:?} vs {before:?}"
    );
}

/// Scroll down by `visible_rows_down` visible rows (plus `extra_y_px` sub-row offset) and optionally sideways by `x_px`.
fn scroll_visible_rows(s: &mut Scenario, zoom: f32, visible_rows_down: usize, extra_y_px: f32, x_px: f32) {
    s.update(|e, window, cx| {
        e.set_zoom(Some(zoom), window, cx);
        let (shape, sheet) = e.current_sheet().expect("a sheet is open");
        let ys = sheet.row_offsets();
        let (_, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
        let scale = zoom * e.px_per_inch_at_100() / ibis_doc_model::EMU_PER_INCH as f32;
        let line_y = if frozen_rows > 0 {
            ys[frozen_rows as usize]
        } else {
            -shape.frame.y
        };
        let mut seen = 0usize;
        let mut target_row = frozen_rows as usize;
        for r in (frozen_rows as usize)..sheet.rows.len() {
            if sheet.rows[r] > 0 {
                if seen == visible_rows_down {
                    target_row = r;
                    break;
                }
                seen += 1;
            }
        }
        let scroll_y = ((ys[target_row] - line_y) as f32 * scale) + extra_y_px;
        e.workspace_scroll.set_offset(point(px(-x_px), px(-scroll_y)));
        e.clamp_workspace_scroll();
    });
    // Design H4: settle twice before observing.
    s.settle();
    s.settle();
}

/// Overwrite the open file with `from`, answer Yes / Discard, and settle twice (H4).
fn reload_with(s: &mut Scenario, from: &str) {
    let path = file_of(s);
    other_app_copies(&root(from), &path);
    check(s);
    assert!(dialog_open(s), "external update dialog should open for {from}");
    let yes = if buttons::all().contains(&"file-changed-yes".to_string()) {
        "file-changed-yes"
    } else {
        "file-changed-discard"
    };
    buttons::click(s, yes);
    s.settle();
    s.settle();
    assert!(!dialog_open(s), "external update dialog should close after clicking {yes}");
}

/// Expected visible row under R3a from the reloaded sheet's model (`hidden_rows` / `filtered_rows`).
fn expected_row_from_model(s: &mut Scenario, old_top_row: u32) -> u32 {
    s.with(|e, _| {
        let (_, sheet) = e.current_sheet().expect("a sheet is open");
        let is_hidden = |r: u32| sheet.is_row_hidden(r) || sheet.filtered_rows.contains(&r);
        let data_rows = sheet.cells.iter().map(|c| c.row + 1).max().unwrap_or(0);
        if old_top_row < data_rows && !is_hidden(old_top_row) {
            return old_top_row;
        }
        for r in (old_top_row + 1)..data_rows {
            if !is_hidden(r) {
                return r;
            }
        }
        (0..data_rows).rev().find(|&r| !is_hidden(r)).unwrap_or(0)
    })
}

fn select_cell(s: &mut Scenario, col: u32, row: u32) {
    s.update(|e, _, _| {
        e.set_selected_ranges(&[ibis_doc_model::CellRange { first_row: row, last_row: row, first_column: col, last_column: col }]);
    });
    s.settle();
}

/// T1 (R1, R2): AutoFilter with 300 leading hidden rows, scrolled 400 visible rows down, reloaded with F1e.
fn t1_filter_hidden_reload() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 6.0, 24.0);
    // Select a visible row near the scroll position (row 1501 = row 1502 in 1-based).
    select_cell(&mut s, 1, 1501);
    let before = observe_view(&mut s);
    assert_eq!(before.pos.top_row, 1498, "scrolled past header + 300 hidden + 399 visible rows: {before:?}");
    reload_with(&mut s, F1E);
    let after = observe_view(&mut s);
    assert_same_view(&after, &before, "T1 F1 -> F1e");
}

/// T2 (R1 control): Same data without AutoFilter (F2).
fn t2_nofilter_reload() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F2);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 6.0, 24.0);
    select_cell(&mut s, 1, 405);
    let before = observe_view(&mut s);
    assert_eq!(before.pos.top_row, 400);
    reload_with(&mut s, F2E);
    let after = observe_view(&mut s);
    assert_same_view(&after, &before, "T2 F2 -> F2e");
}

/// T3 (R1): Manually hidden 300 rows (F3) and outline-collapsed 300 rows + hidden col C (F4).
fn t3_manual_hidden_and_grouped() {
    let _probe = buttons::Probe::new();
    {
        let mut s = Scenario::open(F3);
        s.size(1200., 720.);
        scroll_visible_rows(&mut s, 1.0, 400, 5.0, 0.0);
        select_cell(&mut s, 2, 705);
        let before = observe_view(&mut s);
        assert!(before.pos.top_row >= 700, "manual hidden skipped: {before:?}");
        reload_with(&mut s, F3E);
        assert_same_view(&observe_view(&mut s), &before, "T3 F3 manual-hidden");
    }
    {
        let mut s = Scenario::open(F4);
        s.size(1200., 720.);
        // Scroll horizontally past hidden column C (index 2) into column D (index 3).
        scroll_visible_rows(&mut s, 1.0, 400, 5.0, 140.0);
        select_cell(&mut s, 3, 705);
        let before = observe_view(&mut s);
        assert!(before.pos.top_row >= 700, "grouped rows skipped: {before:?}");
        assert_ne!(before.pos.left_column, 2, "hidden column C is skipped: {before:?}");
        reload_with(&mut s, F4E);
        assert_same_view(&observe_view(&mut s), &before, "T3 F4 grouped + hidden col");
    }
}

/// T4 (R6): Zoom 50%, 100%, 150% on F1.
fn t4_zoom_levels() {
    let _probe = buttons::Probe::new();
    for zoom in [0.5f32, 1.0, 1.5] {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        scroll_visible_rows(&mut s, zoom, 400, 4.0, 20.0);
        select_cell(&mut s, 1, 1501);
        let before = observe_view(&mut s);
        assert_eq!(before.zoom, Some((zoom * 100.0).round() as i32));
        reload_with(&mut s, F1E);
        assert_same_view(&observe_view(&mut s), &before, &format!("T4 zoom={zoom}"));
    }
}

/// T5 (R4): Three consecutive reloads accumulate zero drift.
fn t5_repeated_reloads() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 7.0, 18.0);
    select_cell(&mut s, 1, 1501);
    let initial = observe_view(&mut s);
    for (i, src) in [F1E, F1, F1E].iter().enumerate() {
        reload_with(&mut s, src);
        assert_same_view(&observe_view(&mut s), &initial, &format!("T5 reload #{}", i + 1));
    }
}

/// T6 (R3a): 50 rows inserted at top (F1 -> F1b) keeps row index (or next visible below if hidden).
fn t6_rows_added_at_top() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 5.0, 0.0);
    let before = observe_view(&mut s);
    reload_with(&mut s, F1B);
    let after = observe_view(&mut s);
    let expected = expected_row_from_model(&mut s, before.pos.top_row);
    assert_eq!(after.pos.top_row, expected, "T6 F1 -> F1b: before={before:?}, after={after:?}");
}

/// T7 (R3a): Filter condition changed from Cat=A to Cat=B (F1 -> F1c).
fn t7_filter_condition_changed() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 5.0, 0.0);
    let before = observe_view(&mut s);
    reload_with(&mut s, F1C);
    let after = observe_view(&mut s);
    let expected = expected_row_from_model(&mut s, before.pos.top_row);
    assert_eq!(after.pos.top_row, expected, "T7 F1 -> F1c: before={before:?}, after={after:?}");
    assert!(after.pos.top_row > before.pos.top_row, "T7 old Cat=A row is hidden under Cat=B -> next visible below");
    assert!(after.pos.top_offset_px <= 0.5, "T7 jumped to a new row -> starts at its top: {after:?}");
}

/// T8 (R3b): Truncated to 100 rows (F1 -> F1d) clamps so the last visible data row is in view with no blank viewport.
fn t8_truncated_to_100_rows() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 0.0, 0.0);
    let before = observe_view(&mut s);
    assert_eq!(before.pos.top_row, 1498, "T8 before truncation: {before:?}");
    reload_with(&mut s, F1D);
    let after = observe_view(&mut s);
    let last_visible = s.with(|e, _| {
        let (_, sheet) = e.current_sheet().expect("sheet");
        (0..100u32).rev().find(|&r| !sheet.is_row_hidden(r) && !sheet.filtered_rows.contains(&r)).unwrap()
    });
    assert!(
        after.pos.top_row <= last_visible,
        "T8 top_row ({}) must be at or above last visible data row ({last_visible}): {after:?}",
        after.pos.top_row
    );
    // Verify the last visible row fits inside the viewport (not scrolled past the data into blank rows).
    let last_visible_in_view = s.with(|e, _| {
        let (shape, sheet) = e.current_sheet().expect("sheet");
        let ys = sheet.row_offsets();
        let scale = e.zoom.unwrap_or(1.0) * e.px_per_inch_at_100() / ibis_doc_model::EMU_PER_INCH as f32;
        let scroll_y = -f32::from(e.workspace_scroll.offset().y);
        let ws_h = f32::from(e.workspace_bounds.expect("workspace bounds").size.height);
        let head_h = crate::shell::sheet_metrics::column_header_height(sheet);
        let last_top = (shape.frame.y + ys[last_visible as usize]) as f32 * scale;
        let last_bot = (shape.frame.y + ys[last_visible as usize + 1]) as f32 * scale;
        last_top >= scroll_y - 1.0 && last_bot <= scroll_y + (ws_h - head_h) + 1.0
    });
    assert!(last_visible_in_view, "T8 last visible row {last_visible} must be inside the viewport: {after:?}");
}

/// T9 (R3c): Selection keeps its exact cell index across F1b / F1c (even when hidden) and clamps inside F1d.
fn t9_selection_preserved_and_clamped() {
    let _probe = buttons::Probe::new();
    // F1 -> F1b: cell B452 (col=1, row=451, visible in F1, hidden in F1b) keeps B452.
    {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        select_cell(&mut s, 1, 451);
        assert_eq!(s.selected(), "B452");
        reload_with(&mut s, F1B);
        assert_eq!(s.selected(), "B452", "T9 F1 -> F1b keeps cell index even if row shifted/hidden");
    }
    // F1 -> F1c: cell B452 (Cat=A, hidden under Cat=B) keeps B452.
    {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        select_cell(&mut s, 1, 451);
        reload_with(&mut s, F1C);
        assert_eq!(s.selected(), "B452", "T9 F1 -> F1c keeps selection on a hidden row");
    }
    // F1 -> F1d (100 rows): cell B452 (row 451 >= 100) clamps within 100 rows (B100 = row 99).
    {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        select_cell(&mut s, 1, 451);
        reload_with(&mut s, F1D);
        let (col, row) = s.with(|e, _| e.current_cell().expect("selected cell"));
        assert_eq!(col, 1, "T9 F1 -> F1d column stays B");
        assert!(row < 100, "T9 F1 -> F1d row {row} clamped within 100 rows");
    }
}

/// T10 (R5): Two sheets (F1s): scroll sheet 1 -> switch to sheet 2 & scroll -> reload -> switch back to sheet 1.
fn t10_two_sheets_switch_back() {
    let _probe = buttons::Probe::new();
    // Control without reload.
    let (ctrl_s2, ctrl_s1) = {
        let mut s = Scenario::open(F1S);
        s.size(1200., 720.);
        scroll_visible_rows(&mut s, 1.0, 350, 4.0, 0.0);
        s.page(2);
        scroll_visible_rows(&mut s, 1.0, 220, 6.0, 0.0);
        let v2 = observe_view(&mut s);
        s.page(1);
        s.settle();
        s.settle();
        let v1 = observe_view(&mut s);
        (v2, v1)
    };
    // With reload on sheet 2, then switch back to sheet 1.
    {
        let mut s = Scenario::open(F1S);
        s.size(1200., 720.);
        scroll_visible_rows(&mut s, 1.0, 350, 4.0, 0.0);
        s.page(2);
        scroll_visible_rows(&mut s, 1.0, 220, 6.0, 0.0);
        reload_with(&mut s, F1S_E);
        let after_s2 = observe_view(&mut s);
        assert_same_view(&after_s2, &ctrl_s2, "T10 sheet 2 after reload");
        s.page(1);
        s.settle();
        s.settle();
        let after_s1 = observe_view(&mut s);
        assert_same_view(&after_s1, &ctrl_s1, "T10 sheet 1 after switching back");
    }
}

/// T11 (R7): Window resized from 900x600 to 1200x800 right before reload keeps top_row.
fn t11_window_resized_before_reload() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F1);
    s.size(900., 600.);
    scroll_visible_rows(&mut s, 1.0, 400, 5.0, 0.0);
    let before = observe_view(&mut s);
    s.size(1200., 800.);
    s.settle();
    reload_with(&mut s, F1E);
    let after = observe_view(&mut s);
    assert_same_view(&after, &before, "T11 resized before reload");
}

/// T12 (R8): Frozen row 1 and column A stay frozen while scrolling pane keeps top_row and left_column.
fn t12_frozen_panes() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(F5);
    s.size(1200., 720.);
    scroll_visible_rows(&mut s, 1.0, 400, 5.0, 120.0);
    select_cell(&mut s, 2, 1501);
    let before = observe_view(&mut s);
    assert!(before.pos.top_row >= 1500, "T12 frozen scrolled down: {before:?}");
    assert!(before.pos.left_column >= 1, "T12 frozen scrolled right past col A: {before:?}");
    reload_with(&mut s, F5E);
    let after = observe_view(&mut s);
    assert_same_view(&after, &before, "T12 F5 frozen panes");
    let frozen = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.frozen));
    assert_eq!(frozen, Some((1, 1)), "T12 frozen panes kept");
}

/// T13 (R9): Reload is not an edit (is_dirty / undo_len unchanged), and 名前をつけて保存して開く restores the same view.
fn t13_not_an_edit_and_save_as_reload() {
    let _probe = buttons::Probe::new();
    // Part A: clean reload does not dirty the book or add an undo step.
    {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        scroll_visible_rows(&mut s, 1.0, 400, 6.0, 0.0);
        let before = observe_view(&mut s);
        assert!(!s.with(|e, _| e.is_dirty()));
        assert_eq!(s.with(|e, _| e.document.undo_len()), 0);
        reload_with(&mut s, F1E);
        assert!(!s.with(|e, _| e.is_dirty()), "T13 clean reload stays clean");
        assert_eq!(s.with(|e, _| e.document.undo_len()), 0, "T13 clean reload adds no undo step");
        assert_same_view(&observe_view(&mut s), &before, "T13 clean reload view");
    }
    // Part B: unsaved edit + 名前をつけて保存して開く (`save_as_then_reload_external_update`) restores the same view.
    {
        let mut s = Scenario::open(F1);
        s.size(1200., 720.);
        let path = file_of(&mut s);
        let backup = path.with_file_name("k0234-save-as-copy.xlsx");
        // Make an unsaved edit on cell F1502 (row 1501), then scroll to 400 visible rows down.
        select_cell(&mut s, 5, 1501);
        s.type_text("edited");
        s.key("enter");
        assert!(s.with(|e, _| e.is_dirty()), "T13 edited book is dirty");
        scroll_visible_rows(&mut s, 1.0, 400, 6.0, 0.0);
        select_cell(&mut s, 1, 1501);
        let before = observe_view(&mut s);

        other_app_copies(&root(F1E), &path);
        check(&mut s);
        assert!(dialog_open(&mut s), "T13 dialog opens with 3 choices for dirty book");
        struct PathAnswerGuard;
        impl Drop for PathAnswerGuard {
            fn drop(&mut self) {
                buttons::answer_paths_with(None);
            }
        }
        buttons::answer_paths_with(Some(backup.clone()));
        let _guard = PathAnswerGuard;
        buttons::click(&mut s, "file-changed-save-as");
        s.settle();
        s.settle();
        s.settle();
        drop(_guard);

        assert!(!dialog_open(&mut s), "T13 save-as reload closes dialog");
        assert!(backup.exists(), "T13 save-as wrote the copy to {}", backup.display());
        assert!(!s.with(|e, _| e.is_dirty()), "T13 reloaded book is clean");
        assert_eq!(s.with(|e, _| e.document.undo_len()), 0, "T13 reloaded book has empty undo stack");
        assert_same_view(&observe_view(&mut s), &before, "T13 save-as reload view");
    }
}
