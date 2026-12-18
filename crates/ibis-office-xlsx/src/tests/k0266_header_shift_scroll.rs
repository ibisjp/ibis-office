// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0266 T01–T18 (`tasks/doc/test-design/K0266-xlsx-header-shift-scroll.md`):
//! Preventing orthogonal-axis scrolling when extending whole-row or whole-column selections via keyboard
//! (`Shift+arrow`, `Shift+PageDown/PageUp`, `Ctrl+Shift+arrow`), while keeping normal cell selection
//! scrolling intact across regular views, Freeze Panes, Split Panes, RTL sheets, hidden lines, and merges.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, point, px};
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{CellKind, CellRange, CellStyle, CellValue, ShapeKind, SheetCell};

use crate::ext::*;
use crate::shell::scenario::Scenario;

fn temp_xlsx_path(tag: &str) -> PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .join("target")
        .join("k0266-scenarios");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{tag}-{}.xlsx", std::process::id()))
}

struct GridSpec {
    cols: u32,
    rows: u32,
    sparse_edge_col_for_t05: bool,
    frozen: Option<(u32, u32)>,
    right_to_left: bool,
    hidden_row: Option<u32>,
    hidden_col: Option<u32>,
    merge: Option<CellRange>,
}

impl Default for GridSpec {
    fn default() -> Self {
        Self {
            cols: 25,
            rows: 60,
            sparse_edge_col_for_t05: false,
            frozen: None,
            right_to_left: false,
            hidden_row: None,
            hidden_col: None,
            merge: None,
        }
    }
}

/// Build a clean `.xlsx` file on disk with `cols x rows` populated cells and open it at 800x500 so
/// `is_dirty() == false`, undo stack is empty, and 20+ columns / 40+ rows overflow the viewport.
fn open_grid(tag: &str, spec: GridSpec) -> Scenario {
    let raw = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("blank workbook");
    let mut opened = ibis_formats::open(raw).expect("open blank workbook");
    {
        let slide = opened.presentation.slides.first_mut().expect("slide 0");
        let shape = slide.shapes.iter_mut().find(|sh| matches!(sh.kind, ShapeKind::Sheet(_))).expect("sheet shape");
        let ShapeKind::Sheet(sheet_arc) = &mut shape.kind else { unreachable!() };
        let sheet = Arc::make_mut(sheet_arc);
        let default_col = if sheet.default_column > 0 { sheet.default_column } else { 72 * ibis_doc_model::EMU_PER_POINT };
        let default_row = if sheet.default_row > 0 { sheet.default_row } else { 20 * ibis_doc_model::EMU_PER_POINT };
        sheet.columns = vec![default_col; spec.cols as usize];
        sheet.rows = vec![default_row; spec.rows as usize];
        if let Some(hr) = spec.hidden_row {
            sheet.rows[hr as usize] = 0;
        }
        if let Some(hc) = spec.hidden_col {
            sheet.columns[hc as usize] = 0;
        }
        sheet.frozen = spec.frozen;
        sheet.right_to_left = spec.right_to_left;
        if let Some(m) = spec.merge {
            sheet.merges.push(m);
        }
        if sheet.styles.is_empty() {
            sheet.styles.push(CellStyle::default());
        }
        sheet.cells.clear();
        for r in 0..spec.rows {
            for c in 0..spec.cols {
                if spec.sparse_edge_col_for_t05 {
                    // Column A (0) has data in rows 0..40; far-right columns (c >= 15) only have rows 0..10 (or empty).
                    if c == 0 && r >= 40 {
                        continue;
                    }
                    if c >= 15 && r >= 10 {
                        continue;
                    }
                }
                let text = format!("R{}C{}", r + 1, c + 1);
                sheet.cells.push(SheetCell {
                    row: r,
                    column: c,
                    value: CellValue::Text(text.clone()),
                    text,
                    kind: CellKind::Text,
                    formula: None,
                    style: 0,
                    phonetic: None,
                    runs: None,
                });
            }
        }
    }
    let bytes = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save fixture");
    let path = temp_xlsx_path(tag);
    std::fs::write(&path, bytes).expect("write fixture");
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(800., 500.);
    s.draw_once();
    if spec.right_to_left {
        s.update(|e, _, _| {
            let slide = e.current_slide;
            if let Some(st) = e.sheet_state_mut() {
                st.sheet_scrolls.remove(&slide);
            }
            e.start_right_to_left_sheet();
        });
    }
    s.draw_once();
    s
}

fn scroll_xy(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let o = e.workspace_scroll.offset();
        (f32::from(o.x), f32::from(o.y))
    })
}

fn set_scroll_xy(s: &mut Scenario, x: f32, y: f32) {
    s.update(move |e, _, _| e.workspace_scroll.set_offset(point(px(x), px(y))));
    s.draw_once();
    s.draw_once();
}

fn click_row_header(s: &mut Scenario, row: u32, shift: bool) {
    let pos = s.with(move |e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        let (_, top, bottom) = g.rows.iter().find(|r| r.0 == row).copied().unwrap_or_else(|| panic!("row {row} header not visible"));
        point(px((g.row_numbers.0 + g.row_numbers.1) / 2.0), px((top + bottom) / 2.0))
    });
    let modifiers = Modifiers { shift, ..Default::default() };
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: pos, click_count: 1, modifiers, ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: pos, click_count: 1, modifiers, ..Default::default() }),
    ]);
    s.draw_once();
}

fn click_col_header(s: &mut Scenario, col: u32, shift: bool) {
    let pos = s.with(move |e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        let (_, left, right) = g.columns.iter().find(|c| c.0 == col).copied().unwrap_or_else(|| panic!("col {col} header not visible"));
        point(px((left + right) / 2.0), px(g.origin.1 + g.outline.1 + 10.0))
    });
    let modifiers = Modifiers { shift, ..Default::default() };
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: pos, click_count: 1, modifiers, ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: pos, click_count: 1, modifiers, ..Default::default() }),
    ]);
    s.draw_once();
}

fn click_corner_select_all(s: &mut Scenario) {
    let pos = s.with(|e, _| {
        let g = e.sheet_state().unwrap().header_geometry.borrow().clone();
        point(px((g.row_numbers.0 + g.row_numbers.1) / 2.0), px(g.origin.1 + g.outline.1 + 10.0))
    });
    s.click((f32::from(pos.x), f32::from(pos.y)));
    s.draw_once();
}

fn click_cell_xy(s: &mut Scenario, col: u32, row: u32) {
    let pos = s.with(move |e, _| e.cell_center(col, row)).expect("cell visible");
    s.click((f32::from(pos.x), f32::from(pos.y)));
    s.draw_once();
}

fn selected(s: &mut Scenario) -> CellRange {
    s.with(|e, _| e.selected_range()).expect("selected range")
}

/// T01: Row header click (`scroll_x == 0`, 25 cols) + `Shift+Down` (in-view and past viewport bottom) + `Shift+Up`
/// keeps `offset.x == 0.0` with 0 px drift, preserves whole-row selection, and scrolls Y when passing viewport bottom.
pub(crate) fn t01_row_header_shift_down_up_keeps_scroll_x_zero() {
    let mut s = open_grid("t01", GridSpec::default());
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0));
    click_row_header(&mut s, 2, false);
    let r0 = selected(&mut s);
    assert_eq!((r0.first_column, r0.first_row, r0.last_row), (0, 2, 2));
    assert!(r0.last_column >= 24, "whole row covers all columns: {r0:?}");
    assert_eq!(scroll_xy(&mut s).0, 0.0);

    // 3 steps inside viewport
    for step in 1..=3u32 {
        s.key("shift-down");
        s.draw_once();
        let (x, _) = scroll_xy(&mut s);
        assert_eq!(x, 0.0, "T01 step {step}: scroll_x drifted to {x}");
        let r = selected(&mut s);
        assert_eq!((r.first_column, r.last_column, r.first_row, r.last_row), (0, r0.last_column, 2, 2 + step));
    }
    // Extend past viewport bottom (25 more rows)
    for step in 4..=28u32 {
        s.key("shift-down");
        s.draw_once();
        let (x, _) = scroll_xy(&mut s);
        assert_eq!(x, 0.0, "T01 past-bottom step {step}: scroll_x drifted to {x}");
    }
    assert!(scroll_xy(&mut s).1 < 0.0, "T01: vertical scroll followed past viewport bottom");
    assert_eq!(selected(&mut s).last_row, 30);

    // Shrink back up with Shift+Up
    for _ in 0..5 {
        s.key("shift-up");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).0, 0.0, "T01 shift-up: scroll_x drifted");
    }
    assert_eq!(selected(&mut s).last_row, 25);
    assert_eq!(selected(&mut s).first_column, 0);
    assert_eq!(selected(&mut s).last_column, r0.last_column);
}

/// T02: Row header click at mid horizontal scroll (`offset.x = -300.0`) + `Shift+Down` / `Shift+Up`
/// preserves exact `offset.x == -300.0` (moves neither to 0 nor to right edge) while Y follows past bottom.
pub(crate) fn t02_row_header_shift_down_up_keeps_mid_scroll_x() {
    let mut s = open_grid("t02", GridSpec::default());
    set_scroll_xy(&mut s, -300.0, 0.0);
    let mid_x = scroll_xy(&mut s).0;
    assert!((mid_x - (-300.0)).abs() < 0.5, "mid scroll x setup: {mid_x}");
    click_row_header(&mut s, 2, false);
    assert_eq!(scroll_xy(&mut s).0, mid_x);

    for _ in 0..28 {
        s.key("shift-down");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).0, mid_x, "T02 shift-down changed mid scroll_x");
    }
    assert!(scroll_xy(&mut s).1 < 0.0, "T02: scroll_y followed");
    for _ in 0..4 {
        s.key("shift-up");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).0, mid_x, "T02 shift-up changed mid scroll_x");
    }
}

/// T03: `Shift+Space` (select whole row from `B3`) + `Shift+Down` / `Shift+Up` keeps `scroll_x == 0.0`.
pub(crate) fn t03_shift_space_row_select_shift_down_keeps_scroll_x() {
    let mut s = open_grid("t03", GridSpec::default());
    click_cell_xy(&mut s, 1, 2); // B3
    s.key("shift-space");
    s.draw_once();
    let r0 = selected(&mut s);
    assert_eq!((r0.first_column, r0.first_row, r0.last_row), (0, 2, 2));
    assert!(r0.last_column >= 24);
    assert_eq!(scroll_xy(&mut s).0, 0.0);

    s.key("shift-down");
    s.key("shift-down");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).0, 0.0, "T03 Shift+Space + Shift+Down drifted scroll_x");
    assert_eq!(selected(&mut s), CellRange { first_column: 0, last_column: r0.last_column, first_row: 2, last_row: 4 });
    s.key("shift-up");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).0, 0.0, "T03 Shift+Up drifted scroll_x");
    assert_eq!(selected(&mut s).last_row, 3);
}

/// T04: Whole-row selection + `Shift+PageDown` / `Shift+PageUp` at both `scroll_x = 0` and mid `scroll_x = -250`.
pub(crate) fn t04_row_select_shift_pagedown_pageup_keeps_scroll_x() {
    let mut s = open_grid("t04", GridSpec { cols: 25, rows: 120, ..Default::default() });
    for start_x in [0.0f32, -250.0] {
        set_scroll_xy(&mut s, start_x, 0.0);
        let init_x = scroll_xy(&mut s).0;
        click_row_header(&mut s, 2, false);
        s.key("shift-pagedown");
        s.draw_once();
        let (x1, y1) = scroll_xy(&mut s);
        assert_eq!(x1, init_x, "T04 Shift+PageDown drifted scroll_x from {init_x} to {x1}");
        assert!(y1 < 0.0, "T04 Shift+PageDown must scroll vertically");
        assert!(selected(&mut s).last_row > 10);

        s.key("shift-pageup");
        s.draw_once();
        let (x2, y2) = scroll_xy(&mut s);
        assert_eq!(x2, init_x, "T04 Shift+PageUp drifted scroll_x from {init_x} to {x2}");
        assert!(y2 > y1, "T04 Shift+PageUp must scroll back up");
    }
}

/// T05: Whole-row selection + `Ctrl+Shift+Down` / `Ctrl+Shift+Up`:
/// `scroll_x` stays 0.0 AND `data_edge` probes column A (data rows 1..40) rather than sparse column T.
pub(crate) fn t05_row_select_ctrl_shift_down_up_keeps_scroll_x() {
    let mut s = open_grid("t05", GridSpec { cols: 25, rows: 60, sparse_edge_col_for_t05: true, ..Default::default() });
    click_row_header(&mut s, 1, false); // row 2 (0-based 1)
    assert_eq!(scroll_xy(&mut s).0, 0.0);

    s.key("ctrl-shift-down");
    s.draw_once();
    let (x1, y1) = scroll_xy(&mut s);
    assert_eq!(x1, 0.0, "T05 Ctrl+Shift+Down drifted scroll_x to {x1}");
    assert!(y1 < 0.0, "T05 Ctrl+Shift+Down must scroll Y to row 40");
    assert_eq!(selected(&mut s).last_row, 39, "T05 data_edge must follow active col A (row 40 = idx 39)");

    s.key("ctrl-shift-up");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).0, 0.0, "T05 Ctrl+Shift+Up drifted scroll_x");
    assert_eq!(selected(&mut s).last_row, 1, "T05 Ctrl+Shift+Up returns to anchor row");
}

/// T06: Column header click (`scroll_y == 0`, 60 rows) + `Shift+Right` (in-view and past right edge) + `Shift+Left`
/// keeps `offset.y == 0.0` with 0 px drift, preserves whole-column selection, and scrolls X past right edge.
pub(crate) fn t06_col_header_shift_right_left_keeps_scroll_y_zero() {
    let mut s = open_grid("t06", GridSpec::default());
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0));
    click_col_header(&mut s, 2, false); // col C
    let r0 = selected(&mut s);
    assert_eq!((r0.first_row, r0.first_column, r0.last_column), (0, 2, 2));
    assert!(r0.last_row >= 59, "whole column covers all rows: {r0:?}");

    for step in 1..=3u32 {
        s.key("shift-right");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, 0.0, "T06 step {step}: scroll_y drifted");
        let r = selected(&mut s);
        assert_eq!((r.first_row, r.last_row, r.first_column, r.last_column), (0, r0.last_row, 2, 2 + step));
    }
    // Extend past viewport right edge
    for step in 4..=16u32 {
        s.key("shift-right");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, 0.0, "T06 past-right step {step}: scroll_y drifted");
    }
    assert!(scroll_xy(&mut s).0 < 0.0, "T06: horizontal scroll followed past right edge");
    assert_eq!(selected(&mut s).last_column, 18);

    for _ in 0..4 {
        s.key("shift-left");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, 0.0, "T06 shift-left: scroll_y drifted");
    }
    assert_eq!(selected(&mut s).last_column, 14);
    assert_eq!((selected(&mut s).first_row, selected(&mut s).last_row), (0, r0.last_row));
}

/// T07: Column header click at mid vertical scroll (`offset.y = -400.0`) + `Shift+Right` / `Shift+Left`
/// preserves exact `offset.y == -400.0` while X follows past right edge.
pub(crate) fn t07_col_header_shift_right_left_keeps_mid_scroll_y() {
    let mut s = open_grid("t07", GridSpec::default());
    set_scroll_xy(&mut s, 0.0, -400.0);
    let mid_y = scroll_xy(&mut s).1;
    assert!((mid_y - (-400.0)).abs() < 0.5, "mid scroll y setup: {mid_y}");
    click_col_header(&mut s, 2, false);
    assert_eq!(scroll_xy(&mut s).1, mid_y);

    for _ in 0..16 {
        s.key("shift-right");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, mid_y, "T07 shift-right drifted mid scroll_y");
    }
    assert!(scroll_xy(&mut s).0 < 0.0, "T07: scroll_x followed");
    for _ in 0..3 {
        s.key("shift-left");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, mid_y, "T07 shift-left drifted mid scroll_y");
    }
}

/// T08: `Ctrl+Space` (select whole column from `C5`) + `Shift+Right` / `Shift+Left` keeps `scroll_y == 0.0`.
pub(crate) fn t08_ctrl_space_col_select_shift_right_keeps_scroll_y() {
    let mut s = open_grid("t08", GridSpec::default());
    click_cell_xy(&mut s, 2, 4); // C5
    s.key("ctrl-space");
    s.draw_once();
    let r0 = selected(&mut s);
    assert_eq!((r0.first_row, r0.first_column, r0.last_column), (0, 2, 2));
    assert!(r0.last_row >= 59);
    assert_eq!(scroll_xy(&mut s).1, 0.0);

    s.key("shift-right");
    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).1, 0.0, "T08 Ctrl+Space + Shift+Right drifted scroll_y");
    assert_eq!(selected(&mut s), CellRange { first_row: 0, last_row: r0.last_row, first_column: 2, last_column: 4 });
    s.key("shift-left");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).1, 0.0);
    assert_eq!(selected(&mut s).last_column, 3);
}

/// T09: Whole-column selection + `Ctrl+Shift+Right` / `Ctrl+Shift+Left` keeps `scroll_y == 0.0` while X follows.
pub(crate) fn t09_col_select_ctrl_shift_right_left_keeps_scroll_y() {
    let mut s = open_grid("t09", GridSpec::default());
    click_col_header(&mut s, 1, false); // col B
    assert_eq!(scroll_xy(&mut s).1, 0.0);

    s.key("ctrl-shift-right");
    s.draw_once();
    let (x1, y1) = scroll_xy(&mut s);
    assert_eq!(y1, 0.0, "T09 Ctrl+Shift+Right drifted scroll_y to {y1}");
    assert!(x1 < 0.0, "T09 Ctrl+Shift+Right must scroll X to right edge");
    assert_eq!(selected(&mut s).last_column, 24);

    s.key("ctrl-shift-left");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).1, 0.0, "T09 Ctrl+Shift+Left drifted scroll_y");
    assert_eq!(selected(&mut s).last_column, 1);
}

/// T10: Normal single-cell selection non-regression: `Shift+Right`, `Shift+Down`, `Ctrl+Shift+Right/Down`
/// scroll both axes to keep the moving end cell in view.
pub(crate) fn t10_normal_cell_shift_arrows_scroll_both_axes() {
    let mut s = open_grid("t10", GridSpec::default());
    click_cell_xy(&mut s, 0, 0); // A1
    for _ in 0..16 {
        s.key("shift-right");
        s.draw_once();
    }
    assert!(scroll_xy(&mut s).0 < 0.0, "T10: Shift+Right scrolled X");
    for _ in 0..28 {
        s.key("shift-down");
        s.draw_once();
    }
    assert!(scroll_xy(&mut s).1 < 0.0, "T10: Shift+Down scrolled Y");

    // Reset to A1 at (0,0) and test Ctrl+Shift+Right + Ctrl+Shift+Down
    set_scroll_xy(&mut s, 0.0, 0.0);
    click_cell_xy(&mut s, 0, 0);
    s.key("ctrl-shift-right");
    s.draw_once();
    assert!(scroll_xy(&mut s).0 < 0.0, "T10: Ctrl+Shift+Right scrolled X");
    s.key("ctrl-shift-down");
    s.draw_once();
    assert!(scroll_xy(&mut s).1 < 0.0, "T10: Ctrl+Shift+Down scrolled Y");
}

/// T11: Orthogonal/boundary Shift+arrow cases:
/// (1) Whole-row selection + `Shift+Right` does NOT move end or scroll X.
/// (2) Whole-column selection + `Shift+Down` does NOT move end or scroll Y.
/// (3) Row 0 + `Shift+Up` and Col 0 + `Shift+Left` keep scroll invariant without panic.
pub(crate) fn t11_orthogonal_and_boundary_shift_arrows() {
    let mut s = open_grid("t11", GridSpec::default());
    // 1) Whole row + Shift+Right (already at right edge)
    click_row_header(&mut s, 2, false);
    let r_before = selected(&mut s);
    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T11 whole-row Shift+Right must not scroll");
    assert_eq!(selected(&mut s), r_before);

    // 2) Whole col + Shift+Down (already at bottom edge)
    click_col_header(&mut s, 2, false);
    let c_before = selected(&mut s);
    s.key("shift-down");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T11 whole-col Shift+Down must not scroll");
    assert_eq!(selected(&mut s), c_before);

    // 3) Row 0 + Shift+Up and Col 0 + Shift+Left
    click_row_header(&mut s, 0, false);
    s.key("shift-up");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T11 row 0 Shift+Up must not scroll");

    click_col_header(&mut s, 0, false);
    s.key("shift-left");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T11 col 0 Shift+Left must not scroll");
}

/// T12: Header `Shift+Click` keeps orthogonal scroll invariant on both rows and columns.
pub(crate) fn t12_header_shift_click_keeps_orthogonal_scroll() {
    let mut s = open_grid("t12", GridSpec::default());
    click_row_header(&mut s, 2, false);
    click_row_header(&mut s, 7, true);
    assert_eq!(scroll_xy(&mut s).0, 0.0, "T12 row Shift+Click must keep scroll_x == 0");
    assert_eq!(s.with(|e, _| e.whole_lines(Axis::Rows)), [(2, 7)]);

    click_col_header(&mut s, 1, false);
    click_col_header(&mut s, 5, true);
    assert_eq!(scroll_xy(&mut s).1, 0.0, "T12 col Shift+Click must keep scroll_y == 0");
    assert_eq!(s.with(|e, _| e.whole_lines(Axis::Columns)), [(1, 5)]);
}

/// T13: Freeze Panes (`frozen = Some((2, 2))`): row header `Shift+Down` keeps `scroll_x` (at 0 and mid),
/// col header `Shift+Right` keeps `scroll_y` (at 0).
pub(crate) fn t13_freeze_panes_header_shift_arrows_keep_orthogonal_scroll() {
    let mut s = open_grid("t13", GridSpec { frozen: Some((2, 2)), ..Default::default() });
    // Unfrozen row 5 (idx 4) at scroll_x = 0 and mid scroll_x = -200
    for start_x in [0.0f32, -200.0] {
        set_scroll_xy(&mut s, start_x, 0.0);
        let init_x = scroll_xy(&mut s).0;
        click_row_header(&mut s, 4, false);
        for _ in 0..24 {
            s.key("shift-down");
            s.draw_once();
            assert_eq!(scroll_xy(&mut s).0, init_x, "T13 freeze row Shift+Down drifted scroll_x");
        }
        assert!(scroll_xy(&mut s).1 < 0.0, "T13 freeze row Shift+Down followed Y");
    }
    // Unfrozen col 5 (idx 4) at scroll_y = 0
    set_scroll_xy(&mut s, 0.0, 0.0);
    click_col_header(&mut s, 4, false);
    for _ in 0..14 {
        s.key("shift-right");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, 0.0, "T13 freeze col Shift+Right drifted scroll_y");
    }
    assert!(scroll_xy(&mut s).0 < 0.0, "T13 freeze col Shift+Right followed X");
}

/// T14: Split Panes: row selection `Shift+Down/Up` keeps horizontal split state (`ws_x`, `panes.shift.x`,
/// `panes.main_lead.x`) invariant; col selection `Shift+Right/Left` keeps vertical split state invariant.
pub(crate) fn t14_split_panes_header_shift_arrows_keep_orthogonal_scroll() {
    let mut s = open_grid("t14", GridSpec::default());
    click_cell_xy(&mut s, 3, 4); // split at D5
    s.update(|e, _, cx| e.toggle_split(cx));
    s.draw_once();
    s.draw_once();

    let split_state = |s: &mut Scenario| {
        s.with(|e, _| {
            let ws = e.workspace_scroll.offset();
            let p = e.split_panes().expect("split active");
            (f32::from(ws.x), f32::from(ws.y), f32::from(p.shift.x), f32::from(p.shift.y), f32::from(p.main_lead.x), f32::from(p.main_lead.y))
        })
    };

    // Row selection + Shift+Down/Up -> horizontal state completely invariant
    click_row_header(&mut s, 6, false);
    let (wx0, _, sx0, _, lx0, _) = split_state(&mut s);
    for _ in 0..22 {
        s.key("shift-down");
        s.draw_once();
        let (wx, _, sx, _, lx, _) = split_state(&mut s);
        assert_eq!((wx, sx, lx), (wx0, sx0, lx0), "T14 split row Shift+Down mutated horizontal pane state");
    }
    s.key("shift-up");
    s.draw_once();
    let (wx, _, sx, _, lx, _) = split_state(&mut s);
    assert_eq!((wx, sx, lx), (wx0, sx0, lx0), "T14 split row Shift+Up mutated horizontal pane state");

    // Column selection + Shift+Right/Left -> vertical state completely invariant
    click_col_header(&mut s, 4, false);
    let (_, wy0, _, sy0, _, ly0) = split_state(&mut s);
    for _ in 0..14 {
        s.key("shift-right");
        s.draw_once();
        let (_, wy, _, sy, _, ly) = split_state(&mut s);
        assert_eq!((wy, sy, ly), (wy0, sy0, ly0), "T14 split col Shift+Right mutated vertical pane state");
    }
    s.key("shift-left");
    s.draw_once();
    let (_, wy, _, sy, _, ly) = split_state(&mut s);
    assert_eq!((wy, sy, ly), (wy0, sy0, ly0), "T14 split col Shift+Left mutated vertical pane state");
}

/// T15: RTL sheet (`right_to_left = true`): row selection `Shift+Down/Up` keeps horizontal `offset.x` invariant,
/// column selection `Shift+Left/Right` keeps vertical `offset.y` invariant.
pub(crate) fn t15_rtl_sheet_header_shift_arrows_keep_orthogonal_scroll() {
    let mut s = open_grid("t15", GridSpec { right_to_left: true, ..Default::default() });
    let rtl_from_right = |s: &mut Scenario| s.with(|e, _| e.resources.sheet_from_right.get().1);
    let rtl_x0 = scroll_xy(&mut s).0;
    let from_right0 = rtl_from_right(&mut s);
    assert!(rtl_x0 < 0.0, "T15 RTL sheet should start scrolled to the right edge (got {rtl_x0})");
    click_row_header(&mut s, 2, false);
    for _ in 0..24 {
        s.key("shift-down");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).0, rtl_x0, "T15 RTL row Shift+Down drifted scroll_x");
        assert_eq!(rtl_from_right(&mut s), from_right0, "T15 RTL row Shift+Down drifted sheet_from_right");
    }
    s.key("shift-up");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).0, rtl_x0, "T15 RTL row Shift+Up drifted scroll_x");
    assert_eq!(rtl_from_right(&mut s), from_right0, "T15 RTL row Shift+Up drifted sheet_from_right");

    set_scroll_xy(&mut s, rtl_x0, 0.0);
    click_col_header(&mut s, 2, false);
    for _ in 0..14 {
        // On RTL sheet, Shift+Left moves visually toward higher column indices.
        s.key("shift-left");
        s.draw_once();
        assert_eq!(scroll_xy(&mut s).1, 0.0, "T15 RTL col Shift+Left drifted scroll_y");
    }
    // On an unbounded RTL sheet, layout re-normalizes `workspace_scroll.offset().x` to `-screenful`
    // while advancing `resources.sheet_from_right` (distance from column A at the right edge).
    assert!(
        rtl_from_right(&mut s) > from_right0,
        "T15 RTL col Shift+Left should advance sheet_from_right toward higher columns (before={from_right0}, after={})",
        rtl_from_right(&mut s)
    );
    assert_eq!(selected(&mut s).last_column, 16, "T15 RTL col Shift+Left x14 from col 2 reaches col 16");
    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).1, 0.0, "T15 RTL col Shift+Right drifted scroll_y");
}

/// T16: Hidden row (row 4 = idx 3), hidden col (col D = idx 3), and merged cells `A5:C5` (row 4, cols 0..=2):
/// row selection `Shift+Down` skips hidden row 3 to row 4 keeping `offset.x == 0.0`;
/// col selection `Shift+Right` skips hidden col 3 to col 4 keeping `offset.y == 0.0`.
pub(crate) fn t16_hidden_lines_and_merged_cells_keep_orthogonal_scroll() {
    let mut s = open_grid(
        "t16",
        GridSpec {
            hidden_row: Some(3),
            hidden_col: Some(3),
            merge: Some(CellRange { first_row: 4, last_row: 4, first_column: 0, last_column: 2 }),
            ..Default::default()
        },
    );
    click_row_header(&mut s, 2, false); // row 3 (idx 2)
    s.key("shift-down");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).0, 0.0, "T16 hidden row + merge drifted scroll_x");
    assert_eq!(selected(&mut s).last_row, 4, "T16 skipped hidden row 3 to row 4");

    click_col_header(&mut s, 2, false); // col C (idx 2)
    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s).1, 0.0, "T16 hidden col + merge drifted scroll_y");
    assert_eq!(selected(&mut s).last_column, 4, "T16 skipped hidden col 3 to col 4");
}

/// T17: Required invariant A — header selection + `Shift+arrow` never dirties document, leaves Undo stack,
/// cell values, and zoom unchanged.
pub(crate) fn t17_header_shift_scroll_preserves_clean_state() {
    let mut s = open_grid("t17", GridSpec::default());
    let zoom_before = s.with(|e, _| e.zoom);
    let undo_before = s.with(|e, _| e.document.undo_len());
    let cell_before = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(0, 0).map(|c| c.text.clone())));
    assert!(!s.with(|e, _| e.document.is_dirty()));

    click_row_header(&mut s, 2, false);
    s.key("shift-down");
    s.key("shift-down");
    click_col_header(&mut s, 2, false);
    s.key("shift-right");
    s.draw_once();

    assert!(!s.with(|e, _| e.document.is_dirty()), "T17: selection must not dirty document");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "T17: undo stack unchanged");
    assert_eq!(s.with(|e, _| e.zoom), zoom_before, "T17: zoom unchanged");
    assert_eq!(s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(0, 0).map(|c| c.text.clone()))), cell_before);
}

/// T18: Select All (top-left corner click / `Ctrl+A`) + `Shift+Down` / `Shift+Right` does not jump scroll
/// to far-right or bottom edge.
pub(crate) fn t18_select_all_shift_arrow_does_not_jump_scroll() {
    let mut s = open_grid("t18", GridSpec::default());
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0));
    click_corner_select_all(&mut s);
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0));

    s.key("shift-down");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T18 Select All + Shift+Down must not jump scroll");

    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T18 Select All + Shift+Right must not jump scroll");

    // Also verify Ctrl+A path via `select_all_cells`
    s.update(|e, _, cx| e.select_all_cells(cx));
    s.key("shift-down");
    s.key("shift-right");
    s.draw_once();
    assert_eq!(scroll_xy(&mut s), (0.0, 0.0), "T18 Ctrl+A + Shift+arrows must not jump scroll");
}
