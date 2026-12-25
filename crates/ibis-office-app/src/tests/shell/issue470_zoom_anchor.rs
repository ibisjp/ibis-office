// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #470: Zoom anchor point specification across DOCX, XLSX, and PPTX
//! (`tasks/doc/test-design/issue-470.md`).
//!
//! All the automated scenarios (T01-T20, and T22-T25 of what the Windows check T21 found) run in `all()`.

use crate::docx::ext::*;
use crate::shell::editor::{MAX_ZOOM, MIN_ZOOM};
use crate::shell::scenario::{Scenario, button_probe};
use crate::shell::sheet_metrics::{COLUMN_HEADER_HEIGHT, row_header_width};
use crate::xlsx::ext::*;
use gpui_kit::{Bounds, Pixels, Point, point, px};
use ibis_doc_model::{Block, Command, EmuRect, FlowPos, Shape, ShapeKind, SheetCommand, Table};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue470_t01_pptx_no_selection_zooms_about_center", t01_pptx_no_selection_center as fn()),
        ("shell::issue470_t02_pointer_wheel_and_pinch_keep_pointer_anchor", t02_pointer_wheel_and_pinch),
        ("shell::issue470_t03_zoom_preserves_clean_state_selection_and_limits", t03_clean_state_and_limits),
        ("shell::issue470_t04_empty_docs_and_narrow_window_zoom_safe", t04_empty_and_narrow_safe),
        ("shell::issue470_t05_docx_offscreen_caret_keeps_current_view", t05_docx_offscreen_caret_keeps_view),
        ("shell::issue470_t06_docx_caret_vertical_zoom_in", t06_docx_caret_vertical_zoom_in),
        ("shell::issue470_t07_docx_caret_horizontal_and_vertical_zoom", t07_docx_caret_horizontal_and_vertical),
        ("shell::issue470_t08_docx_caret_zoom_in_out_roundtrip", t08_docx_caret_roundtrip),
        ("shell::issue470_t09_docx_zoom_fit_keeps_caret_visible", t09_docx_zoom_fit_keeps_caret),
        ("shell::issue470_t10_docx_table_cell_caret_zoom", t10_docx_table_cell_caret_zoom),
        ("shell::issue470_t11_xlsx_active_cell_zoom_in", t11_xlsx_active_cell_zoom_in),
        ("shell::issue470_t12_xlsx_active_cell_zoom_out_and_range", t12_xlsx_active_cell_zoom_out_and_range),
        ("shell::issue470_t13_xlsx_offscreen_active_cell_scrolls_into_view", t13_xlsx_offscreen_cell_scrolls_in),
        ("shell::issue470_t14_xlsx_frozen_panes_zoom_anchor", t14_xlsx_frozen_panes_zoom),
        ("shell::issue470_t15_xlsx_rtl_active_cell_zoom", t15_xlsx_rtl_active_cell_zoom),
        ("shell::issue470_t16_xlsx_cell_edit_zoom_anchor", t16_xlsx_cell_edit_zoom),
        ("shell::issue470_t17_pptx_text_edit_caret_zoom_in", t17_pptx_text_edit_caret_zoom_in),
        ("shell::issue470_t18_pptx_text_edit_caret_roundtrip_and_slide2", t18_pptx_caret_roundtrip_slide2),
        ("shell::issue470_t19_pptx_table_cell_caret_zoom", t19_pptx_table_cell_caret_zoom),
        ("shell::issue470_t20_all_non_pointer_zoom_entries_use_anchor", t20_non_pointer_zoom_entries),
        ("shell::issue470_t22_docx_typing_after_status_bar_zoom_buttons", t22_docx_typing_after_status_zoom),
        ("shell::issue470_t23_pptx_typing_after_status_bar_zoom_buttons", t23_pptx_typing_after_status_zoom),
        ("shell::issue470_t24_pptx_text_edit_numpad_plus_zooms", t24_pptx_text_edit_numpad_plus_zooms),
        ("shell::issue470_t25_docx_zoom_slider_follows_every_drag", t25_docx_zoom_slider_follows_every_drag),
    ]
}

// ----- Shared geometry helpers -----

fn ws_rect(s: &mut Scenario) -> (f32, f32, f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace_bounds");
        (
            f32::from(ws.origin.x),
            f32::from(ws.origin.y),
            f32::from(ws.origin.x + ws.size.width),
            f32::from(ws.origin.y + ws.size.height),
        )
    })
}

fn docx_caret_screen(s: &mut Scenario) -> (usize, f32, f32) {
    s.with(|e, _| {
        let (_, caret) = e.text_selection().expect("DOCX caret must exist");
        let lines = e.flow_lines_arc();
        let (page, x_pt, y_pt, h_pt) = e.caret_box(&lines, caret).expect("DOCX caret_box");
        let (origin, k) = e.page_origin(page).expect("DOCX page_origin");
        (page, f32::from(origin.x) + x_pt * k, f32::from(origin.y) + (y_pt + h_pt * 0.5) * k)
    })
}

fn docx_point_in_ws(x: f32, y: f32, ws: (f32, f32, f32, f32), margin: f32) -> bool {
    x >= ws.0 - margin && x <= ws.2 + margin && y >= ws.1 - margin && y <= ws.3 + margin
}

/// Visible scrollable cell area in window coordinates (excluding headings and frozen panes when `include_frozen` is false).
fn xlsx_visible_cell_rect(s: &mut Scenario, exclude_frozen: bool) -> (f32, f32, f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace_bounds");
        let (_, sheet) = e.current_sheet().expect("current_sheet");
        let row_hdr = if sheet.headings { row_header_width(sheet) } else { 0.0 };
        let col_hdr = if sheet.headings { COLUMN_HEADER_HEIGHT } else { 0.0 };
        let mut left = f32::from(ws.origin.x);
        let mut right = f32::from(ws.origin.x + ws.size.width);
        let mut top = f32::from(ws.origin.y) + col_hdr;
        let bottom = f32::from(ws.origin.y + ws.size.height);
        if sheet.right_to_left {
            right -= row_hdr;
        } else {
            left += row_hdr;
        }
        if exclude_frozen {
            if let Some((fc, fr)) = sheet.frozen {
                if fc > 0 && !sheet.right_to_left {
                    if let Some(corner) = e.cell_corner(fc - 1, 0) {
                        left = left.max(f32::from(corner.x));
                    }
                }
                if fr > 0 {
                    if let Some(corner) = e.cell_corner(0, fr - 1) {
                        top = top.max(f32::from(corner.y));
                    }
                }
            }
        }
        (left, top, right, bottom)
    })
}

fn xlsx_cell_screen(s: &mut Scenario, col: u32, row: u32) -> (f32, f32) {
    s.with(|e, _| {
        let pt = e.cell_center(col, row).expect("cell_center");
        (f32::from(pt.x), f32::from(pt.y))
    })
}

fn pptx_caret_screen(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let b: Bounds<Pixels> = e.caret_bounds().expect("PPTX caret_bounds while text_editing");
        (
            f32::from(b.origin.x + b.size.width * 0.5),
            f32::from(b.origin.y + b.size.height * 0.5),
        )
    })
}

/// Collect `(para_id, char_len)` for every paragraph (body and inside tables) in `blocks`.
fn collect_all_paras(blocks: &[Block], out: &mut Vec<(u32, usize)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                let len: usize = p.runs.iter().map(|r| r.len()).sum();
                out.push((p.id, len));
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_all_paras(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

/// Find a paragraph in a DOCX whose caret falls in the requested vertical band of the workspace
/// (`ws_top + frac_min * ws_h .. ws_top + frac_max * ws_h`), returning `FlowPos`.
fn find_docx_caret_in_band(s: &mut Scenario, frac_min: f32, frac_max: f32, at_line_end: bool) -> FlowPos {
    let (ws_l, ws_t, ws_r, ws_b) = ws_rect(s);
    let ws_h = ws_b - ws_t;
    let y_lo = ws_t + ws_h * frac_min;
    let y_hi = ws_t + ws_h * frac_max;
    s.with(|e, _| {
        let lines = e.flow_lines_arc();
        let mut paras = Vec::new();
        if let Some(doc) = e.document.presentation().flow.as_ref() {
            collect_all_paras(&doc.body, &mut paras);
        }
        let mut best: Option<(f32, FlowPos)> = None;
        let target_y = (y_lo + y_hi) * 0.5;
        for (pid, len) in paras {
            let off = if at_line_end { len } else { 0 };
            let pos = FlowPos::new(pid, off);
            let Some((page, x_pt, y_pt, h_pt)) = e.caret_box(&lines, pos) else { continue };
            let Some((origin, k)) = e.page_origin(page) else { continue };
            let sx = f32::from(origin.x) + x_pt * k;
            let sy = f32::from(origin.y) + (y_pt + h_pt * 0.5) * k;
            if sy < y_lo || sy > y_hi || sx < ws_l || sx > ws_r {
                continue;
            }
            let dist = (sy - target_y).abs();
            if best.is_none_or(|b| dist < b.0) {
                best = Some((dist, pos));
            }
        }
        best.expect("found a DOCX paragraph caret in the requested vertical viewport band").1
    })
}

/// Find a table cell paragraph ID inside a DOCX document.
fn collect_table_para_ids(blocks: &[Block], out: &mut Vec<u32>) {
    for b in blocks {
        if let Block::Table(t) = b {
            for row in &t.rows {
                for cell in &row.cells {
                    for cb in &cell.blocks {
                        if let Block::Paragraph(p) = cb {
                            out.push(p.id);
                        }
                    }
                }
            }
        }
    }
}

/// Pick a visible XLSX cell near `(frac_x, frac_y)` of the visible cell area.
fn pick_xlsx_cell_at_fraction(s: &mut Scenario, frac_x: f32, frac_y: f32, exclude_frozen: bool) -> (u32, u32) {
    let (l, t, r, b) = xlsx_visible_cell_rect(s, exclude_frozen);
    let target_x = l + (r - l) * frac_x;
    let target_y = t + (b - t) * frac_y;
    let mut best: Option<(f32, u32, u32)> = None;
    s.with(|e, _| {
        let (_, sheet) = e.current_sheet().expect("sheet");
        let (start_col, start_row) = if exclude_frozen { sheet.frozen.unwrap_or((0, 0)) } else { (0, 0) };
        for row in start_row..(start_row + 45) {
            for col in start_col..(start_col + 25) {
                let Some(pt) = e.cell_center(col, row) else { continue };
                let (x, y) = (f32::from(pt.x), f32::from(pt.y));
                if x < l + 8.0 || x > r - 8.0 || y < t + 8.0 || y > b - 8.0 {
                    continue;
                }
                let d2 = (x - target_x).powi(2) + (y - target_y).powi(2);
                if best.is_none_or(|b| d2 < b.0) {
                    best = Some((d2, col, row));
                }
            }
        }
    });
    let (_, col, row) = best.expect("found visible XLSX cell near requested fraction");
    (col, row)
}

fn assert_scroll_valid(s: &mut Scenario, label: &str) {
    s.with(|e, _| {
        let off = e.workspace_scroll.offset();
        let (ox, oy) = (f32::from(off.x), f32::from(off.y));
        assert!(ox.is_finite() && oy.is_finite(), "{label}: scroll offset not finite ({ox}, {oy})");
        if let (Some(content), Some(ws)) = (e.workspace_content(), e.workspace_bounds) {
            let min_x = (f32::from(ws.size.width) - f32::from(content.size.width)).min(0.0);
            let min_y = (f32::from(ws.size.height) - f32::from(content.size.height)).min(0.0);
            assert!(
                ox <= 1.0 && ox >= min_x - 1.0,
                "{label}: scroll x={ox} out of [{min_x}, 0]"
            );
            assert!(
                oy <= 1.0 && oy >= min_y - 1.0,
                "{label}: scroll y={oy} out of [{min_y}, 0]"
            );
        }
    });
}

// =========================================================================
// Guard tests in all() — must PASS on current origin/main (T01-T05)
// =========================================================================

/// T01 (R5): PPTX with no selection zooms about the center of the workspace.
fn t01_pptx_no_selection_center() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.set_selection(Vec::new());
        e.set_zoom(Some(1.0), w, cx);
    });
    s.settle();

    let (ws_l, ws_t, ws_r, ws_b) = ws_rect(&mut s);
    let mid_x = (ws_l + ws_r) * 0.5;
    let mid_y = (ws_t + ws_b) * 0.5;

    // Slide EMU point currently under the workspace center at 100%.
    let center_emu_before = s.with(|e, _| {
        let l = e.slide_layout().expect("slide_layout before");
        (
            (mid_x - f32::from(l.origin.x)) / l.scale,
            (mid_y - f32::from(l.origin.y)) / l.scale,
        )
    });

    // Zoom in to 250% with no selection.
    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let screen_after = s.with(|e, _| {
        let l = e.slide_layout().expect("slide_layout after 250%");
        (
            f32::from(l.origin.x) + center_emu_before.0 * l.scale,
            f32::from(l.origin.y) + center_emu_before.1 * l.scale,
        )
    });
    assert!(
        (screen_after.0 - mid_x).abs() <= 4.0 && (screen_after.1 - mid_y).abs() <= 4.0,
        "T01 PPTX no-selection 100%->250%: center point drifted from ({mid_x:.1}, {mid_y:.1}) to ({:.1}, {:.1})",
        screen_after.0,
        screen_after.1
    );

    // Zoom back out to 100%.
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();
    let screen_back = s.with(|e, _| {
        let l = e.slide_layout().expect("slide_layout back 100%");
        (
            f32::from(l.origin.x) + center_emu_before.0 * l.scale,
            f32::from(l.origin.y) + center_emu_before.1 * l.scale,
        )
    });
    assert!(
        (screen_back.0 - mid_x).abs() <= 4.0 && (screen_back.1 - mid_y).abs() <= 4.0,
        "T01 PPTX no-selection 250%->100%: center point drifted to ({:.1}, {:.1}) vs ({mid_x:.1}, {mid_y:.1})",
        screen_back.0,
        screen_back.1
    );
}

/// T02 (R8): Pointer-anchored zoom (Ctrl+Wheel and trackpad pinch) preserves the point under the pointer.
fn t02_pointer_wheel_and_pinch() {
    // 1. PPTX: wheel zoom at an off-center pointer keeps the slide point under the pointer (not center).
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
        s.settle();

        let (ws_l, ws_t, ws_r, ws_b) = ws_rect(&mut s);
        let px_at = ws_l + (ws_r - ws_l) * 0.25;
        let py_at = ws_t + (ws_b - ws_t) * 0.25;

        let emu_before = s.with(|e, _| {
            let l = e.slide_layout().expect("layout");
            ((px_at - f32::from(l.origin.x)) / l.scale, (py_at - f32::from(l.origin.y)) / l.scale)
        });
        let z_before = s.with(|e, _| e.current_zoom());
        s.wheel_zoom_lines((px_at, py_at), 3.0);
        s.settle();
        let z_after = s.with(|e, _| e.current_zoom());
        assert!(z_after > z_before, "T02 PPTX Ctrl+Wheel increased zoom ({z_before} -> {z_after})");

        let pt_after = s.with(|e, _| {
            let l = e.slide_layout().expect("layout after");
            (f32::from(l.origin.x) + emu_before.0 * l.scale, f32::from(l.origin.y) + emu_before.1 * l.scale)
        });
        assert!(
            (pt_after.0 - px_at).abs() <= 6.0 && (pt_after.1 - py_at).abs() <= 6.0,
            "T02 PPTX Ctrl+Wheel must anchor at pointer ({px_at:.1}, {py_at:.1}), got ({:.1}, {:.1})",
            pt_after.0,
            pt_after.1
        );

        // Pinch at bottom-right pointer.
        let px2 = ws_l + (ws_r - ws_l) * 0.72;
        let py2 = ws_t + (ws_b - ws_t) * 0.72;
        let emu2 = s.with(|e, _| {
            let l = e.slide_layout().expect("layout2");
            ((px2 - f32::from(l.origin.x)) / l.scale, (py2 - f32::from(l.origin.y)) / l.scale)
        });
        s.pinch((px2, py2), 0.25);
        s.settle();
        let pt2 = s.with(|e, _| {
            let l = e.slide_layout().expect("layout2 after");
            (f32::from(l.origin.x) + emu2.0 * l.scale, f32::from(l.origin.y) + emu2.1 * l.scale)
        });
        assert!(
            (pt2.0 - px2).abs() <= 6.0 && (pt2.1 - py2).abs() <= 6.0,
            "T02 PPTX pinch must anchor at pointer ({px2:.1}, {py2:.1}), got ({:.1}, {:.1})",
            pt2.0,
            pt2.1
        );
    }

    // 2. XLSX: Ctrl+Wheel zooms at pointer without crashing and keeps pointer point anchored when not clamped.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, w, cx| {
            e.set_zoom(Some(1.0), w, cx);
            e.workspace_scroll.set_offset(point(px(-200.0), px(-200.0)));
            cx.notify();
        });
        s.settle();
        let (ws_l, ws_t, ws_r, ws_b) = ws_rect(&mut s);
        let px_at = ws_l + (ws_r - ws_l) * 0.30;
        let py_at = ws_t + (ws_b - ws_t) * 0.30;
        let emu_before = s.with(|e, _| {
            let l = e.slide_layout().expect("xlsx layout");
            ((px_at - f32::from(l.origin.x)) / l.scale, (py_at - f32::from(l.origin.y)) / l.scale)
        });
        s.wheel_zoom_lines((px_at, py_at), 2.0);
        s.settle();
        let pt_after = s.with(|e, _| {
            let l = e.slide_layout().expect("xlsx layout after");
            (f32::from(l.origin.x) + emu_before.0 * l.scale, f32::from(l.origin.y) + emu_before.1 * l.scale)
        });
        assert!(
            (pt_after.0 - px_at).abs() <= 6.0 && (pt_after.1 - py_at).abs() <= 6.0,
            "T02 XLSX Ctrl+Wheel must keep pointer anchor ({px_at:.1}, {py_at:.1}), got ({:.1}, {:.1})",
            pt_after.0,
            pt_after.1
        );
    }

    // 3. DOCX: pinch zooms and keeps scroll valid.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s.settle();
        let (ws_l, ws_t, ws_r, ws_b) = ws_rect(&mut s);
        let z0 = s.with(|e, _| e.current_zoom());
        s.pinch((ws_l + (ws_r - ws_l) * 0.3, ws_t + (ws_b - ws_t) * 0.3), 0.3);
        s.settle();
        assert!(s.with(|e, _| e.current_zoom()) > z0, "T02 DOCX pinch increased zoom");
        assert_scroll_valid(&mut s, "T02 DOCX pinch");
    }
}

/// T03 (R9): Zooming across all 3 screens preserves dirty=false, empty undo stack, selection/cell/slide, and clamps MIN_ZOOM..=MAX_ZOOM.
fn t03_clean_state_and_limits() {
    for (file, kind) in [
        ("test/editing/docx-report.docx", Kind::Document),
        ("test/editing/xlsx-sales.xlsx", Kind::Workbook),
        ("test/editing/pptx-plan.pptx", Kind::Presentation),
    ] {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        s.settle();

        let slide_before = s.with(|e, _| e.current_slide);
        let dirty_before = s.with(|e, _| e.is_dirty());
        let undo_before = s.with(|e, _| e.document.can_undo());
        let cell_before = s.with(|e, _| e.current_cell());
        let caret_before = s.with(|e, _| e.text_selection());
        assert!(!dirty_before, "T03 {kind:?}: freshly opened file is clean");
        assert!(!undo_before, "T03 {kind:?}: freshly opened file has empty undo stack");

        s.update(|e, w, cx| e.set_zoom(Some(0.01), w, cx));
        s.settle();
        assert!(
            (s.with(|e, _| e.current_zoom()) - MIN_ZOOM).abs() < 1e-4,
            "T03 {kind:?}: clamped to MIN_ZOOM"
        );
        s.update(|e, w, cx| e.set_zoom(Some(99.0), w, cx));
        s.settle();
        assert!(
            (s.with(|e, _| e.current_zoom()) - MAX_ZOOM).abs() < 1e-4,
            "T03 {kind:?}: clamped to MAX_ZOOM"
        );
        s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s.settle();

        if kind != Kind::Document {
            assert_eq!(s.with(|e, _| e.current_slide), slide_before, "T03 {kind:?}: active slide/sheet unchanged");
        }
        assert!(!s.with(|e, _| e.is_dirty()), "T03 {kind:?}: zooming must not dirty the document");
        assert!(!s.with(|e, _| e.document.can_undo()), "T03 {kind:?}: zooming must not push undo entry");
        if kind == Kind::Workbook {
            assert_eq!(s.with(|e, _| e.current_cell()), cell_before, "T03 XLSX: active cell unchanged");
        }
        if kind == Kind::Document {
            assert_eq!(s.with(|e, _| e.text_selection()), caret_before, "T03 DOCX: caret unchanged");
        }
    }
}

/// T04 (R10): Empty documents and narrow windows (640x480) handle extreme zooms & fit safely without NaN/panic/out-of-bounds scroll.
fn t04_empty_and_narrow_safe() {
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        for (w, h) in [(1200., 800.), (640., 480.)] {
            let mut s = Scenario::new_document(kind);
            s.size(w, h);
            s.settle();
            for z in [Some(MIN_ZOOM), Some(1.0), Some(2.5), Some(MAX_ZOOM), Some(0.5), None] {
                if z.is_none() && kind == Kind::Workbook {
                    continue; // Workbook does not support fit-to-window zoom.
                }
                s.update(|e, win, cx| e.set_zoom(z, win, cx));
                s.settle();
                assert_scroll_valid(&mut s, &format!("T04 {kind:?} {w}x{h} zoom={z:?}"));
            }
        }
    }
}

/// T05 (R2): DOCX with caret scrolled off-screen keeps the currently viewed position (Word 365 WO behavior), never jumping back to page 1.
fn t05_docx_offscreen_caret_keeps_view() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    // Place caret at the very beginning of page 1.
    let first_para = s.with(|e, _| e.flow_lines_arc().first().expect("first line").para);
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(first_para, 0), false, cx));
    s.settle();

    // Scroll far down so the caret on page 1 is completely above the viewport.
    let (scroll_before_y, max_scroll_before) = s.update(|e, _, cx| {
        let content = e.workspace_content().expect("content");
        let ws = e.workspace_bounds.expect("ws");
        let max_y = (f32::from(content.size.height) - f32::from(ws.size.height)).max(0.0);
        let target = -(max_y * 0.85);
        e.workspace_scroll.set_offset(point(px(0.0), px(target)));
        cx.notify();
        (target, max_y)
    });
    s.settle();
    assert!(max_scroll_before > 600.0, "T05 fixture must be multi-page (max_scroll={max_scroll_before})");

    let (_, _, caret_y_before) = docx_caret_screen(&mut s);
    let ws = ws_rect(&mut s);
    assert!(
        caret_y_before < ws.1 - 100.0,
        "T05 precondition: caret must be off-screen above viewport (caret_y={caret_y_before:.1}, ws_top={:.1})",
        ws.1
    );

    // Zoom 100% -> 200%.
    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.settle();

    let scroll_after_y = s.with(|e, _| f32::from(e.workspace_scroll.offset().y));
    let (_, _, caret_y_after) = docx_caret_screen(&mut s);
    // Must stay near the scrolled lower portion (far from 0), NOT jump back to page 1.
    assert!(
        scroll_after_y < scroll_before_y * 1.4,
        "T05 DOCX off-screen caret should keep lower view (before={scroll_before_y:.1}, after={scroll_after_y:.1})"
    );
    assert!(
        caret_y_after < ws.1 - 100.0,
        "T05 DOCX off-screen caret must not jump back into view (caret_y_after={caret_y_after:.1}, ws_top={:.1})",
        ws.1
    );
}

// =========================================================================
// Unimplemented #470 tests in ignored() — must FAIL on current origin/main (T06-T20)
// =========================================================================

/// T06 (R1): DOCX vertical zoom-in (100% -> 250%) anchors at the visible caret in the lower viewport band
/// (Word 365 W1: caret stays at the same screen Y and inside the workspace).
fn t06_docx_caret_vertical_zoom_in() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    // Scroll slightly into the document so neither top nor bottom scroll clamp interferes, then place caret near 82% down the viewport.
    s.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(0.0), px(-350.0)));
        cx.notify();
    });
    s.settle();

    let pos = find_docx_caret_in_band(&mut s, 0.78, 0.92, false);
    s.update(move |e, _, cx| e.set_caret(pos, false, cx));
    s.settle();

    let ws = ws_rect(&mut s);
    let (_, x_before, y_before) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_before, y_before, ws, 0.0),
        "T06 precondition: caret ({x_before:.1}, {y_before:.1}) inside ws {ws:?}"
    );

    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let (_, x_after, y_after) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_after, y_after, ws, 0.0),
        "T06 DOCX 100%->250%: caret left workspace! before=({x_before:.1}, {y_before:.1}) after=({x_after:.1}, {y_after:.1}) ws={ws:?}"
    );
    assert!(
        (y_after - y_before).abs() <= 8.0,
        "T06 DOCX 100%->250%: caret Y should stay anchored (Word 365 W1): before={y_before:.1}, after={y_after:.1}"
    );
}

/// T07 (R1): DOCX high-zoom (150% -> 350%) with caret near the right end of a line anchors both X and Y
/// (Word 365 WH: horizontal scroll follows caret so it does not fly off the right edge).
fn t07_docx_caret_horizontal_and_vertical() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1000., 760.);
    s.update(|e, w, cx| e.set_zoom(Some(1.5), w, cx));
    s.settle();

    // Pick a long line in the lower half of the viewport and place caret at its rightmost character.
    s.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(0.0), px(-250.0)));
        cx.notify();
    });
    s.settle();

    let ws = ws_rect(&mut s);
    let ws_mid_x = (ws.0 + ws.2) * 0.5;
    let pos = s.with(|e, _| {
        let lines = e.flow_lines_arc();
        let mut paras = Vec::new();
        if let Some(doc) = e.document.presentation().flow.as_ref() {
            collect_all_paras(&doc.body, &mut paras);
        }
        let mut best: Option<(f32, FlowPos)> = None;
        for (pid, len) in paras {
            if len == 0 {
                continue;
            }
            // Probe several offsets along the paragraph to find one positioned near the right side of the viewport.
            let step = (len / 12).max(1);
            let mut off = step;
            while off <= len {
                let pos = FlowPos::new(pid, off);
                if let Some((page, x_pt, y_pt, h_pt)) = e.caret_box(&lines, pos) {
                    if let Some((origin, k)) = e.page_origin(page) {
                        let sx = f32::from(origin.x) + x_pt * k;
                        let sy = f32::from(origin.y) + (y_pt + h_pt * 0.5) * k;
                        if sy >= ws.1 + (ws.3 - ws.1) * 0.60
                            && sy <= ws.3 - 30.0
                            && sx >= ws_mid_x + 150.0
                            && sx <= ws.2 - 10.0
                            && best.is_none_or(|b| sx > b.0)
                        {
                            best = Some((sx, pos));
                        }
                    }
                }
                if off == len {
                    break;
                }
                off = (off + step).min(len);
            }
        }
        best.expect("found a DOCX caret near the right side of the viewport").1
    });
    s.update(move |e, _, cx| e.set_caret(pos, false, cx));
    s.settle();

    let (_, x_before, y_before) = docx_caret_screen(&mut s);
    assert!(x_before > ws_mid_x + 150.0, "T07 precondition: caret on right side ({x_before:.1} > {:.1})", ws_mid_x + 150.0);

    s.update(|e, w, cx| e.set_zoom(Some(3.5), w, cx));
    s.settle();

    let (_, x_after, y_after) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_after, y_after, ws, 0.0),
        "T07 DOCX 150%->350%: caret flew outside workspace! before=({x_before:.1}, {y_before:.1}) after=({x_after:.1}, {y_after:.1}) ws={ws:?}"
    );
    assert!(
        (x_after - x_before).abs() <= 12.0 && (y_after - y_before).abs() <= 12.0,
        "T07 DOCX 150%->350%: caret (X,Y) should stay anchored (Word 365 WH): before=({x_before:.1}, {y_before:.1}) after=({x_after:.1}, {y_after:.1})"
    );
}

/// T08 (R1): DOCX repeated zoom in -> out round-trip (100% -> 250% -> 100% -> 50% -> 100%) keeps caret inside viewport at every step.
fn t08_docx_caret_roundtrip() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.workspace_scroll.set_offset(point(px(0.0), px(-350.0)));
        cx.notify();
    });
    s.settle();

    let pos = find_docx_caret_in_band(&mut s, 0.75, 0.94, false);
    s.update(move |e, _, cx| e.set_caret(pos, false, cx));
    s.settle();

    let ws = ws_rect(&mut s);
    for z in [2.5_f32, 1.0, 0.5, 1.0, 2.0, 1.0] {
        s.update(|e, w, cx| e.set_zoom(Some(z), w, cx));
        s.settle();
        let (_, x, y) = docx_caret_screen(&mut s);
        assert!(
            docx_point_in_ws(x, y, ws, 0.0),
            "T08 DOCX roundtrip at zoom={z}: caret ({x:.1}, {y:.1}) left ws {ws:?}"
        );
        assert_scroll_valid(&mut s, &format!("T08 DOCX zoom={z}"));
    }
}

/// T09 (R2): DOCX fit-to-window (`view.zoom-fit` / `set_zoom(None)`) keeps a visible caret in view.
fn t09_docx_zoom_fit_keeps_caret() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    // Start at 50% and position a mid-document paragraph caret near the bottom 85% of the viewport.
    s.update(|e, w, cx| e.set_zoom(Some(0.5), w, cx));
    s.settle();

    let target_para = s.with(|e, _| {
        let mut paras = Vec::new();
        if let Some(doc) = e.document.presentation().flow.as_ref() {
            collect_all_paras(&doc.body, &mut paras);
        }
        assert!(!paras.is_empty(), "T09 precondition: docx-report.docx has paragraphs");
        paras[paras.len() * 2 / 3].0
    });
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(target_para, 0), false, cx));
    s.settle();

    let ws = ws_rect(&mut s);
    let desired_y = ws.1 + (ws.3 - ws.1) * 0.85;
    let (_, _, cur_y) = docx_caret_screen(&mut s);
    s.update(move |e, _, cx| {
        let off = e.workspace_scroll.offset();
        let new_y = (f32::from(off.y) + (desired_y - cur_y)).min(0.0);
        e.workspace_scroll.set_offset(point(off.x, px(new_y)));
        cx.notify();
    });
    s.settle();

    let (_, x_before, y_before) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_before, y_before, ws, 0.0) && y_before > ws.1 + (ws.3 - ws.1) * 0.72,
        "T09 precondition: caret near bottom at 50% ({x_before:.1}, {y_before:.1}) in ws {ws:?}"
    );

    // Fit to window (~140% width fit, ~2.8x zoom): center-anchor pushes bottom-band caret far below the viewport.
    s.menu("view.zoom-fit");
    s.settle();

    let (_, x_after, y_after) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_after, y_after, ws, 0.0),
        "T09 DOCX view.zoom-fit from 50%: caret left workspace! before=({x_before:.1}, {y_before:.1}) after=({x_after:.1}, {y_after:.1}) ws={ws:?}"
    );
}

/// T10 (R1): DOCX caret inside a table cell also anchors zoom.
fn t10_docx_table_cell_caret_zoom() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    // Locate a table cell paragraph and scroll so that cell sits near the bottom 82% of the viewport.
    let table_paras = s.with(|e, _| {
        let mut out = Vec::new();
        if let Some(doc) = e.document.presentation().flow.as_ref() {
            collect_table_para_ids(&doc.body, &mut out);
        }
        out
    });
    assert!(!table_paras.is_empty(), "T10 precondition: docx-report.docx has table paragraphs");

    let target_para = table_paras[table_paras.len() / 2];
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(target_para, 0), false, cx));
    s.settle();

    // Position the table cell caret near 82% of workspace height.
    let ws = ws_rect(&mut s);
    let desired_y = ws.1 + (ws.3 - ws.1) * 0.82;
    let (_, _, cur_y) = docx_caret_screen(&mut s);
    s.update(move |e, _, cx| {
        let off = e.workspace_scroll.offset();
        let new_y = (f32::from(off.y) + (desired_y - cur_y)).min(0.0);
        e.workspace_scroll.set_offset(point(off.x, px(new_y)));
        cx.notify();
    });
    s.settle();

    let (_, x_before, y_before) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_before, y_before, ws, 0.0) && y_before > ws.1 + (ws.3 - ws.1) * 0.72,
        "T10 precondition: table caret near bottom ({x_before:.1}, {y_before:.1}) in ws {ws:?}"
    );

    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let (_, x_after, y_after) = docx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(x_after, y_after, ws, 0.0),
        "T10 DOCX table cell caret 100%->250%: caret left workspace! before=({x_before:.1}, {y_before:.1}) after=({x_after:.1}, {y_after:.1}) ws={ws:?}"
    );
}

/// T11 (R3): XLSX active cell in the bottom-right quadrant stays inside the visible cell area on 100% -> 250% zoom-in.
fn t11_xlsx_active_cell_zoom_in() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.82, 0.82, false);
    s.update(move |e, _, cx| {
        e.set_cell(col, row);
        cx.notify();
    });
    s.settle();

    let vis = xlsx_visible_cell_rect(&mut s, false);
    let (x_before, y_before) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_before >= vis.0 && x_before <= vis.2 && y_before >= vis.1 && y_before <= vis.3,
        "T11 precondition: cell ({col},{row}) at ({x_before:.1},{y_before:.1}) inside {vis:?}"
    );

    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let (x_after, y_after) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_after >= vis.0 && x_after <= vis.2 && y_after >= vis.1 && y_after <= vis.3,
        "T11 XLSX 100%->250%: active cell ({col},{row}) left visible area! before=({x_before:.1},{y_before:.1}) after=({x_after:.1},{y_after:.1}) vis={vis:?}"
    );
}

/// T12 (R3): XLSX active cell with multi-cell range selection stays visible across zoom-in and zoom-out (100% -> 250% -> 50% -> 100%).
fn t12_xlsx_active_cell_zoom_out_and_range() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    // Select a cell in the lower-right area and extend selection by Shift+Right/Down.
    let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.80, 0.80, false);
    s.update(move |e, _, cx| {
        e.set_cell(col, row);
        cx.notify();
    });
    s.key("shift-right");
    s.key("shift-down");
    s.settle();

    let vis = xlsx_visible_cell_rect(&mut s, false);
    for z in [2.5_f32, 0.5, 2.0, 1.0] {
        s.update(|e, w, cx| e.set_zoom(Some(z), w, cx));
        s.settle();
        let (x, y) = xlsx_cell_screen(&mut s, col, row);
        assert!(
            x >= vis.0 && x <= vis.2 && y >= vis.1 && y <= vis.3,
            "T12 XLSX range zoom={z}: active cell ({col},{row}) at ({x:.1},{y:.1}) left visible area {vis:?}"
        );
        assert_scroll_valid(&mut s, &format!("T12 XLSX zoom={z}"));
    }
}

/// T13 (R3): XLSX off-screen active cell scrolls into view on zoom (Excel 365 C2 & C3).
fn t13_xlsx_offscreen_cell_scrolls_in() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    let vis = xlsx_visible_cell_rect(&mut s, false);

    // Case A (Excel C2): A1 selected, scrolled far down/right so A1 is off-screen, then zoom 100% -> 200%.
    s.update(|e, _, cx| {
        e.set_cell(0, 0);
        e.workspace_scroll.set_offset(point(px(-900.0), px(-1200.0)));
        cx.notify();
    });
    s.settle();
    let (ax0, ay0) = xlsx_cell_screen(&mut s, 0, 0);
    assert!(ax0 < vis.0 - 100.0 && ay0 < vis.1 - 100.0, "T13a precondition: A1 off-screen ({ax0:.1},{ay0:.1})");

    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.settle();
    let (ax1, ay1) = xlsx_cell_screen(&mut s, 0, 0);
    assert!(
        ax1 >= vis.0 && ax1 <= vis.2 && ay1 >= vis.1 && ay1 <= vis.3,
        "T13a XLSX off-screen A1 must come into view on zoom: got ({ax1:.1},{ay1:.1}), vis={vis:?}"
    );

    // Case B (Excel C3): Far cell Z80 (col=25, row=79) selected, scrolled back to (0,0), then zoom 100% -> 200%.
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.set_cell(25, 79);
        e.workspace_scroll.set_offset(Point::default());
        cx.notify();
    });
    s.settle();
    let (zx0, zy0) = xlsx_cell_screen(&mut s, 25, 79);
    assert!(zx0 > vis.2 + 100.0 && zy0 > vis.3 + 100.0, "T13b precondition: Z80 off-screen ({zx0:.1},{zy0:.1})");

    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.settle();
    let (zx1, zy1) = xlsx_cell_screen(&mut s, 25, 79);
    assert!(
        zx1 >= vis.0 && zx1 <= vis.2 && zy1 >= vis.1 && zy1 <= vis.3,
        "T13b XLSX off-screen Z80 must come into view on zoom: got ({zx1:.1},{zy1:.1}), vis={vis:?}"
    );
}

/// T14 (R4): XLSX frozen panes: (a) unfrozen active cell stays clear of frozen rows/columns on zoom-in (Excel F1),
/// (b) frozen active cell stays visible without resetting unfrozen scroll to 0 (Excel F2).
fn t14_xlsx_frozen_panes_zoom() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.set_cell(2, 2); // C3 -> freeze rows 0..2, cols 0..2
        e.freeze_panes(cx);
    });
    s.settle();

    // (a) Unfrozen active cell near bottom-right of unfrozen pane.
    let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.82, 0.82, true);
    assert!(col >= 2 && row >= 2, "T14a precondition: picked unfrozen cell ({col},{row})");
    s.update(move |e, _, cx| {
        e.set_cell(col, row);
        cx.notify();
    });
    s.settle();

    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let vis_unfrozen = xlsx_visible_cell_rect(&mut s, true);
    let (x_after, y_after) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_after >= vis_unfrozen.0 && x_after <= vis_unfrozen.2 && y_after >= vis_unfrozen.1 && y_after <= vis_unfrozen.3,
        "T14a XLSX frozen panes 100%->250%: unfrozen cell ({col},{row}) at ({x_after:.1},{y_after:.1}) must stay inside unfrozen rect {vis_unfrozen:?}"
    );

    // (b) Frozen active cell A1 while unfrozen area is scrolled down/right: A1 stays visible and scroll does not jump to (0,0).
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.set_cell(0, 0);
        e.workspace_scroll.set_offset(point(px(-400.0), px(-500.0)));
        cx.notify();
    });
    s.settle();
    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.settle();

    let vis_all = xlsx_visible_cell_rect(&mut s, false);
    let (a1x, a1y) = xlsx_cell_screen(&mut s, 0, 0);
    assert!(
        a1x >= vis_all.0 && a1x <= vis_all.2 && a1y >= vis_all.1 && a1y <= vis_all.3,
        "T14b XLSX frozen A1 must remain visible ({a1x:.1},{a1y:.1}) in {vis_all:?}"
    );
    let off_after = s.with(|e, _| e.workspace_scroll.offset());
    assert!(
        f32::from(off_after.x) < -100.0 && f32::from(off_after.y) < -100.0,
        "T14b XLSX frozen A1 must not reset unfrozen scroll to (0,0), got {off_after:?}"
    );
}

/// T15 (R4): XLSX right-to-left (RTL) sheet keeps the active cell visible on 100% -> 250% zoom-in.
fn t15_xlsx_rtl_active_cell_zoom() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        let slide = e.current_slide;
        e.run(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet: slide, on: true })], cx);
        e.set_zoom(Some(1.0), w, cx);
    });
    s.settle();

    // In RTL, column A is on the right, higher columns extend left: pick a cell in the bottom-left quadrant.
    let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.18, 0.82, false);
    s.update(move |e, _, cx| {
        e.set_cell(col, row);
        cx.notify();
    });
    s.settle();

    let vis = xlsx_visible_cell_rect(&mut s, false);
    let (x_before, y_before) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_before >= vis.0 && x_before <= vis.2 && y_before >= vis.1 && y_before <= vis.3,
        "T15 precondition: RTL cell ({col},{row}) at ({x_before:.1},{y_before:.1}) in {vis:?}"
    );

    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let (x_after, y_after) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_after >= vis.0 && x_after <= vis.2 && y_after >= vis.1 && y_after <= vis.3,
        "T15 XLSX RTL 100%->250%: active cell ({col},{row}) left visible area! before=({x_before:.1},{y_before:.1}) after=({x_after:.1},{y_after:.1}) vis={vis:?}"
    );
}

/// T16 (R3): XLSX cell being actively edited stays visible on zoom-in (100% -> 250%).
fn t16_xlsx_cell_edit_zoom() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();

    let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.82, 0.82, false);
    s.update(move |e, _, cx| {
        e.set_cell(col, row);
        cx.notify();
    });
    s.key("f2");
    s.settle();
    assert!(s.with(|e, _| e.cell_edit().is_some()), "T16 precondition: cell_edit is active");

    let vis = xlsx_visible_cell_rect(&mut s, false);
    s.update(|e, w, cx| e.set_zoom(Some(2.5), w, cx));
    s.settle();

    let (x_after, y_after) = xlsx_cell_screen(&mut s, col, row);
    assert!(
        x_after >= vis.0 && x_after <= vis.2 && y_after >= vis.1 && y_after <= vis.3,
        "T16 XLSX cell-edit 100%->250%: edited cell ({col},{row}) left visible area! after=({x_after:.1},{y_after:.1}) vis={vis:?}"
    );
}

/// T17 (R6): PPTX text-editing caret inside a bottom-right text box stays inside workspace on 100% -> 300% zoom-in,
/// and text editing mode remains active.
fn t17_pptx_text_edit_caret_zoom_in() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    let id = s.update(|e, w, cx| {
        let sz = e.presentation().slide_size;
        let id = e.document.ids().new_shape_id();
        let rect = EmuRect::new(sz.width * 72 / 100, sz.height * 75 / 100, sz.width * 24 / 100, sz.height * 18 / 100);
        e.insert_shape(Shape::text_box(id, rect, "Bottom-right text box for #470"), cx);
        e.set_zoom(Some(1.0), w, cx);
        id
    });
    s.settle();

    s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "T17 precondition: text_editing active");

    let ws = ws_rect(&mut s);
    let (cx0, cy0) = pptx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(cx0, cy0, ws, 0.0),
        "T17 precondition: caret ({cx0:.1},{cy0:.1}) inside ws {ws:?}"
    );

    s.update(|e, w, cx| e.set_zoom(Some(3.0), w, cx));
    s.settle();

    assert!(s.with(|e, _| e.text_editing().is_some()), "T17 PPTX: text_editing must remain active after zoom");
    let (cx1, cy1) = pptx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(cx1, cy1, ws, 0.0),
        "T17 PPTX caret 100%->300%: caret left workspace! before=({cx0:.1},{cy0:.1}) after=({cx1:.1},{cy1:.1}) ws={ws:?}"
    );
}

/// T18 (R6, R10): PPTX text-editing caret on slide 2 (top-left text box) stays visible across zoom round-trip (100% -> 300% -> 100% -> 50% -> 100%).
fn t18_pptx_caret_roundtrip_slide2() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    s.menu("pptx.new-slide");
    s.settle();

    let id = s.update(|e, w, cx| {
        let sz = e.presentation().slide_size;
        let id = e.document.ids().new_shape_id();
        let rect = EmuRect::new(sz.width * 4 / 100, sz.height * 5 / 100, sz.width * 24 / 100, sz.height * 16 / 100);
        e.insert_shape(Shape::text_box(id, rect, "Slide 2 top-left caret"), cx);
        e.set_zoom(Some(1.0), w, cx);
        id
    });
    s.settle();

    s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();

    let ws = ws_rect(&mut s);
    for z in [3.0_f32, 1.0, 0.5, 2.5, 1.0] {
        s.update(|e, w, cx| e.set_zoom(Some(z), w, cx));
        s.settle();
        assert!(s.with(|e, _| e.text_editing().is_some()), "T18 PPTX slide 2 zoom={z}: text_editing kept");
        let (cx, cy) = pptx_caret_screen(&mut s);
        assert!(
            docx_point_in_ws(cx, cy, ws, 0.0),
            "T18 PPTX slide 2 caret zoom={z}: caret ({cx:.1},{cy:.1}) left ws {ws:?}"
        );
        assert_scroll_valid(&mut s, &format!("T18 PPTX zoom={z}"));
    }
}

/// T19 (R6): PPTX caret inside a table cell placed near bottom-right of slide stays visible on 100% -> 300% zoom-in.
fn t19_pptx_table_cell_caret_zoom() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    let id = s.update(|e, w, cx| {
        let sz = e.presentation().slide_size;
        let id = e.document.ids().new_shape_id();
        let tw = sz.width * 28 / 100;
        let th = sz.height * 22 / 100;
        let mut table = Table::new_grid(2, 2, tw, th);
        table.rows[1].cells[1].text.set_text("Cell R2C2");
        let rect = EmuRect::new(sz.width * 68 / 100, sz.height * 62 / 100, tw, th);
        e.insert_shape(Shape::new(id, rect, ShapeKind::Table(Box::new(table))), cx);
        e.set_zoom(Some(0.75), w, cx);
        id
    });
    s.settle();

    s.update(move |e, w, cx| e.begin_table_cell_edit(id, (1, 1), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some()), "T19 precondition: table cell text_editing active");

    let ws = ws_rect(&mut s);
    let (cx0, cy0) = pptx_caret_screen(&mut s);
    assert!(docx_point_in_ws(cx0, cy0, ws, 0.0), "T19 precondition: table caret inside ws");

    s.update(|e, w, cx| e.set_zoom(Some(3.0), w, cx));
    s.settle();

    assert!(s.with(|e, _| e.text_editing().is_some()), "T19 PPTX: table cell edit stays active");
    let (cx1, cy1) = pptx_caret_screen(&mut s);
    assert!(
        docx_point_in_ws(cx1, cy1, ws, 0.0),
        "T19 PPTX table cell caret 100%->300%: caret left ws! before=({cx0:.1},{cy0:.1}) after=({cx1:.1},{cy1:.1}) ws={ws:?}"
    );
}

/// T20 (R7): Non-pointer zoom entry points (menu view.zoom-200 / view.zoom-in, status bar '+' button, shortcut)
/// all follow the format's edit anchor across DOCX, XLSX, and PPTX.
fn t20_non_pointer_zoom_entries() {
    // 1. DOCX via menu `view.zoom-200` and status bar `+` button.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, w, cx| {
            e.set_zoom(Some(1.0), w, cx);
            e.workspace_scroll.set_offset(point(px(0.0), px(-350.0)));
            cx.notify();
        });
        s.settle();
        let pos = find_docx_caret_in_band(&mut s, 0.80, 0.92, false);
        s.update(move |e, _, cx| e.set_caret(pos, false, cx));
        s.settle();

        let _probe = button_probe::Probe::new();
        let ws = ws_rect(&mut s);
        s.menu("view.zoom-200");
        s.settle();
        let (_, x1, y1) = docx_caret_screen(&mut s);
        assert!(
            docx_point_in_ws(x1, y1, ws, 0.0),
            "T20 DOCX menu view.zoom-200: caret ({x1:.1},{y1:.1}) left ws {ws:?}"
        );

        let plus = button_probe::bounds("status-zoom-in").expect("status-zoom-in bounds");
        let btn = (
            f32::from(plus.origin.x + plus.size.width * 0.5),
            f32::from(plus.origin.y + plus.size.height * 0.5),
        );
        s.click(btn);
        s.settle();
        let (_, x2, y2) = docx_caret_screen(&mut s);
        assert!(
            docx_point_in_ws(x2, y2, ws, 0.0),
            "T20 DOCX status-zoom-in click: caret ({x2:.1},{y2:.1}) left ws {ws:?}"
        );
    }

    // 2. XLSX via status bar `+` button (multiple clicks) and `view.zoom-200` menu.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s.settle();

        let (col, row) = pick_xlsx_cell_at_fraction(&mut s, 0.82, 0.82, false);
        s.update(move |e, _, cx| {
            e.set_cell(col, row);
            cx.notify();
        });
        s.settle();
        let _probe = button_probe::Probe::new();
        let vis = xlsx_visible_cell_rect(&mut s, false);

        s.menu("view.zoom-200");
        s.settle();
        let (x1, y1) = xlsx_cell_screen(&mut s, col, row);
        assert!(
            x1 >= vis.0 && x1 <= vis.2 && y1 >= vis.1 && y1 <= vis.3,
            "T20 XLSX menu view.zoom-200: cell ({col},{row}) at ({x1:.1},{y1:.1}) left vis {vis:?}"
        );

        let plus = button_probe::bounds("status-zoom-in").expect("status-zoom-in bounds");
        let btn = (
            f32::from(plus.origin.x + plus.size.width * 0.5),
            f32::from(plus.origin.y + plus.size.height * 0.5),
        );
        s.click(btn);
        s.settle();
        let (x2, y2) = xlsx_cell_screen(&mut s, col, row);
        assert!(
            x2 >= vis.0 && x2 <= vis.2 && y2 >= vis.1 && y2 <= vis.3,
            "T20 XLSX status-zoom-in click: cell ({col},{row}) at ({x2:.1},{y2:.1}) left vis {vis:?}"
        );
    }

    // 3. PPTX text-editing caret via `view.zoom-200` and `view.zoom-in`.
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let id = s.update(|e, w, cx| {
            let sz = e.presentation().slide_size;
            let id = e.document.ids().new_shape_id();
            let rect = EmuRect::new(sz.width * 72 / 100, sz.height * 75 / 100, sz.width * 24 / 100, sz.height * 18 / 100);
            e.insert_shape(Shape::text_box(id, rect, "Menu zoom test"), cx);
            e.set_zoom(Some(1.0), w, cx);
            id
        });
        s.settle();
        s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
        s.settle();

        let _probe = button_probe::Probe::new();
        let ws = ws_rect(&mut s);
        s.menu("view.zoom-200");
        s.menu("view.zoom-in");
        s.menu("view.zoom-in");
        s.settle();
        assert!(s.with(|e, _| e.text_editing().is_some()), "T20 PPTX: text_editing kept across menu zoom");
        let (cx, cy) = pptx_caret_screen(&mut s);
        assert!(
            docx_point_in_ws(cx, cy, ws, 0.0),
            "T20 PPTX menu zoom: caret ({cx:.1},{cy:.1}) left ws {ws:?}"
        );
    }
}

/// Presses the status bar's `+` and then its `-` (the buttons as the mouse presses them).
fn press_status_zoom_buttons(s: &mut Scenario) {
    for id in ["status-zoom-in", "status-zoom-out"] {
        let b = button_probe::bounds(id).unwrap_or_else(|| panic!("{id} bounds"));
        s.click((f32::from(b.center().x), f32::from(b.center().y)));
        s.settle();
    }
}

/// T22 (found on Windows, T21): after the status bar's `+` and `-` are pressed, what is typed goes on into the document (the buttons do not take
/// the keys).
fn t22_docx_typing_after_status_zoom() {
    let _probe = button_probe::Probe::new();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.type_text("Ab");
    let zoom = s.with(|e, _| e.current_zoom());
    press_status_zoom_buttons(&mut s);
    assert!((s.with(|e, _| e.current_zoom()) - zoom).abs() < 0.001, "T22 precondition: + then - is the zoom it was");
    s.type_text("cd");
    s.key("cmd-a");
    assert_eq!(s.with(|e, _| e.selected_text()).trim_end(), "Abcd", "T22 DOCX: what is typed after the status bar's zoom buttons");
}

/// T23 (found on Windows, T21): editing the text of a shape, the status bar's `+` and `-` keep the edit and what is typed goes into the shape.
fn t23_pptx_typing_after_status_zoom() {
    let _probe = button_probe::Probe::new();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    let id = s.update(|e, w, cx| {
        let sz = e.presentation().slide_size;
        let id = e.document.ids().new_shape_id();
        let rect = EmuRect::new(sz.width * 60 / 100, sz.height * 70 / 100, sz.width * 30 / 100, sz.height * 15 / 100);
        e.insert_shape(Shape::text_box(id, rect, "edit"), cx);
        e.set_zoom(Some(1.0), w, cx);
        id
    });
    s.settle();
    s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.key("cmd-end");
    press_status_zoom_buttons(&mut s);
    assert!(s.with(|e, _| e.text_editing().is_some()), "T23 precondition: the edit goes on after the zoom buttons");
    s.type_text("XY");
    s.key("escape");
    let text = s.with(move |e, _| {
        e.slide().shapes.iter().find(|sh| sh.id == id).and_then(|sh| sh.text_body()).map(|b| b.text()).unwrap_or_default()
    });
    assert_eq!(text, "editXY", "T23 PPTX: what is typed after the status bar's zoom buttons");
}

/// T24 (found on Windows, T21): editing the text of a shape, Ctrl with the numeric keypad's `+` zooms in (Windows names it "ctrl-+", as it names
/// Ctrl+Shift+=); Ctrl+Shift+= (the same name without the keypad's key down) is still 上付き and leaves the zoom.
fn t24_pptx_text_edit_numpad_plus_zooms() {
    struct Up;
    impl Drop for Up {
        fn drop(&mut self) {
            crate::shell::text_keys::set_numpad_plus_down_for_test(false);
        }
    }
    let _up = Up;
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 800.);
    let id = s.update(|e, w, cx| {
        let sz = e.presentation().slide_size;
        let id = e.document.ids().new_shape_id();
        e.insert_shape(Shape::text_box(id, EmuRect::new(sz.width / 4, sz.height / 4, sz.width / 3, sz.height / 6), "edit"), cx);
        e.set_zoom(Some(1.0), w, cx);
        id
    });
    s.settle();
    s.update(move |e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    let zoom = s.with(|e, _| e.current_zoom());
    crate::shell::text_keys::set_numpad_plus_down_for_test(true);
    s.key("cmd-+");
    crate::shell::text_keys::set_numpad_plus_down_for_test(false);
    assert!(s.with(|e, _| e.current_zoom()) > zoom + 0.01, "T24 PPTX: Ctrl + the keypad's + zooms in while text is edited");
    assert!(s.with(|e, _| e.text_editing().is_some()), "T24 PPTX: the edit goes on");
    let zoom = s.with(|e, _| e.current_zoom());
    s.key("cmd-+");
    assert!((s.with(|e, _| e.current_zoom()) - zoom).abs() < 0.001, "T24 PPTX: Ctrl+Shift+= (no keypad key down) is 上付き, not the zoom");
}

/// T25 (found on Windows, T21: the document's zoom slider once did not follow a drag): six drags of the status bar's slider, each from where its
/// knob is, right and then left: each one moves the zoom, and the zoom is the slider's.
fn t25_docx_zoom_slider_follows_every_drag() {
    let _probe = button_probe::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.settle();
    let b = button_probe::bounds("status-zoom-slider").expect("status-zoom-slider bounds");
    let (left, width, y) = (f32::from(b.origin.x), f32::from(b.size.width), f32::from(b.center().y));
    // Where the knob of `percent` is (the slider is logarithmic between the limits).
    let knob = |percent: f32| left + width * ((percent / (MIN_ZOOM * 100.)).ln() / (MAX_ZOOM / MIN_ZOOM).ln());
    for (n, dx) in [18., 18., 18., -18., -18., -18.].into_iter().enumerate() {
        let before = s.with(|e, _| e.current_zoom());
        let x = knob(before * 100.);
        s.drag_through(&[(x, y), (x + dx / 3., y), (x + dx * 2. / 3., y), (x + dx, y)]);
        s.settle();
        let (zoom, slider) = s.with(|e, cx| (e.current_zoom(), e.zoom_slider_percent(cx)));
        assert!((zoom - before).abs() > 0.01, "T25 DOCX drag {n} ({dx:+}px from {x:.1}): the zoom stayed {before:.3}");
        assert!((zoom * 100. - slider).abs() < 0.5, "T25 DOCX drag {n}: the zoom {zoom:.3} is not the slider's {slider:.1}");
    }
}
