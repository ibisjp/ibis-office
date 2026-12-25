// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #484 (`tasks/doc/test-design/issue-484.md`): at zoom != 100% on the spreadsheet screen (XLSX),
//! both touch selection corner knobs (`touch_corner`: TopLeft and BottomRight) must stay aligned
//! with the zoomed selection cursor frame (`render_cell_cursor` / `cell_center`) in both drawn
//! pixel position and touch hit-testing, including cells far from A1 (`Z50`, `AA100`).

use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::touch_corner::Corner;
use gpui_kit::*;

const WIN_W: f32 = 1200.0;
const WIN_H: f32 = 900.0;

/// Expected zoomed window coordinates of the TopLeft and BottomRight corners of `first..=last`,
/// derived from the zoomed cell layout (`cell_center`, which uses `screen_zoom_for_scale` + `zoomed_*`).
fn expected_zoomed_corners(s: &mut Scenario, first: (u32, u32), last: (u32, u32)) -> (Point<Pixels>, Point<Pixels>) {
    s.with(|e, _| {
        let layout = e.slide_layout().expect("slide_layout");
        let (shape, sheet) = e.current_sheet().expect("current_sheet");
        let zoom = crate::sheet_view::screen_zoom_for_scale(layout.scale);
        let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
        let (def_col, def_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
        let axis = |offsets: &[i64], i: u32, def: i64| -> i64 {
            if (i as usize) < offsets.len() {
                offsets[i as usize]
            } else {
                offsets.last().copied().unwrap_or(0) + (i as usize - offsets.len().saturating_sub(1)) as i64 * def.max(1)
            }
        };
        let corner_pt = |edge_col: u32, edge_row: u32, cell_col: u32, cell_row: u32| -> Point<Pixels> {
            let delta = e.workspace_content().map_or_else(|| e.main_pane_lead(), |c| e.cell_pane_delta(c, cell_row, cell_col));
            let cx = layout.turned_x(shape.frame.x + axis(&xs, edge_col, def_col));
            let cy = shape.frame.y + axis(&ys, edge_row, def_row);
            point(layout.origin.x + delta.x + layout.to_px(cx), layout.origin.y + delta.y + layout.to_px(cy))
        };
        let tl = corner_pt(first.0, first.1, first.0, first.1);
        let br = corner_pt(last.0 + 1, last.1 + 1, last.0, last.1);
        (tl, br)
    })
}

fn open_touch_sheet(zoom: f32) -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(WIN_W, WIN_H);
    s.update(move |e, w, cx| {
        e.set_touch_seen(true);
        e.set_zoom(Some(zoom), w, cx);
        cx.notify();
    });
    s.settle();
    s
}

/// Select `first..=last` and scroll the viewport so that the selected range is comfortably visible.
fn select_and_scroll(s: &mut Scenario, first: (u32, u32), last: (u32, u32)) {
    s.update(move |e, _, cx| {
        e.set_touch_seen(true);
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, first);
            state.cell_ends.insert(slide, last);
        }
        cx.notify();
    });
    s.settle();
    // Scroll so `first` sits roughly near (240, 200) inside the workspace when it is far from A1.
    if first.0 > 4 || first.1 > 8 {
        let scroll_to = s.with(|e, _| {
            let layout = e.slide_layout()?;
            let (shape, sheet) = e.current_sheet()?;
            let zoom = crate::sheet_view::screen_zoom_for_scale(layout.scale);
            let (xs, ys) = (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom));
            let (def_col, def_row) = (sheet.zoomed_default_column(zoom), sheet.zoomed_default_row(zoom));
            let axis = |offsets: &[i64], i: u32, def: i64| -> i64 {
                if (i as usize) < offsets.len() {
                    offsets[i as usize]
                } else {
                    offsets.last().copied().unwrap_or(0) + (i as usize - offsets.len().saturating_sub(1)) as i64 * def.max(1)
                }
            };
            let target_x = layout.to_px(shape.frame.x + axis(&xs, first.0, def_col));
            let target_y = layout.to_px(shape.frame.y + axis(&ys, first.1, def_row));
            // Keep enough room on the left so dragging 2 columns left at 200% zoom stays outside EDGE_ZONE (40px).
            let sx = -(f32::from(target_x) - 420.0).max(0.0);
            let sy = -(f32::from(target_y) - 240.0).max(0.0);
            Some(point(px(sx), px(sy)))
        });
        if let Some(off) = scroll_to {
            s.update(move |e, _, cx| {
                e.workspace_scroll.set_offset(off);
                cx.notify();
            });
            s.settle();
        }
    } else {
        // `set_zoom` anchors around the viewport centre and can scroll A1 off-screen at >100% zoom; reset to origin.
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        });
        s.settle();
    }
}

fn assert_corners_match(s: &mut Scenario, first: (u32, u32), last: (u32, u32), tol: f32, label: &str) {
    let (exp_tl, exp_br) = expected_zoomed_corners(s, first, last);
    let (got_tl, got_tl_cell) = s.with(|e, _| e.touch_corner(Corner::TopLeft)).expect("TopLeft knob");
    let (got_br, got_br_cell) = s.with(|e, _| e.touch_corner(Corner::BottomRight)).expect("BottomRight knob");
    let exp_tl_cell = s.with(|e, _| e.cell_center(first.0, first.1)).expect("first cell_center");
    let exp_br_cell = s.with(|e, _| e.cell_center(last.0, last.1)).expect("last cell_center");

    let dist = |a: Point<Pixels>, b: Point<Pixels>| ((f32::from(a.x - b.x)).powi(2) + (f32::from(a.y - b.y)).powi(2)).sqrt();
    let d_tl = dist(got_tl, exp_tl);
    let d_br = dist(got_br, exp_br);
    let d_tl_cell = dist(got_tl_cell, exp_tl_cell);
    let d_br_cell = dist(got_br_cell, exp_br_cell);

    assert!(
        d_tl <= tol,
        "{label}: TopLeft knob drifted {d_tl:.2}px (got={got_tl:?}, expected={exp_tl:?}, tol={tol})"
    );
    assert!(
        d_br <= tol,
        "{label}: BottomRight knob drifted {d_br:.2}px (got={got_br:?}, expected={exp_br:?}, tol={tol})"
    );
    assert!(
        d_tl_cell <= tol,
        "{label}: TopLeft cell_center drifted {d_tl_cell:.2}px (got={got_tl_cell:?}, expected={exp_tl_cell:?}, tol={tol})"
    );
    assert!(
        d_br_cell <= tol,
        "{label}: BottomRight cell_center drifted {d_br_cell:.2}px (got={got_br_cell:?}, expected={exp_br_cell:?}, tol={tol})"
    );
}

/// True for the touch knob fill color (`hsla(0.58, 0.9, 0.5, 1.0)` ≈ bright sky blue).
fn is_knob_blue(p: &image::Rgba<u8>) -> bool {
    p[2] >= 180 && p[1] >= 80 && p[0] <= 80 && p[2] > p[0].saturating_add(120)
}

/// Find the centroid of painted blue knob pixels within `radius` logical px of `expected` in `shot`.
fn find_rendered_knob_centroid(shot: &image::RgbaImage, sf: f32, expected: Point<Pixels>, radius: f32) -> Option<(f32, f32, usize)> {
    let cx = f32::from(expected.x) * sf;
    let cy = f32::from(expected.y) * sf;
    let r = radius * sf;
    let x0 = (cx - r).max(0.0).floor() as u32;
    let y0 = (cy - r).max(0.0).floor() as u32;
    let x1 = ((cx + r).ceil() as u32).min(shot.width().saturating_sub(1));
    let y1 = ((cy + r).ceil() as u32).min(shot.height().saturating_sub(1));
    let (mut sx, mut sy, mut count) = (0.0f64, 0.0f64, 0usize);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if is_knob_blue(shot.get_pixel(x, y)) {
                sx += x as f64;
                sy += y as f64;
                count += 1;
            }
        }
    }
    if count < 10 {
        return None;
    }
    Some(((sx / count as f64) as f32 / sf, (sy / count as f64) as f32 / sf, count))
}

fn assert_rendered_knobs_match(s: &mut Scenario, first: (u32, u32), last: (u32, u32), tag: &str, tol: f32) {
    let (exp_tl, exp_br) = expected_zoomed_corners(s, first, last);
    let shot_path = s.screenshot(tag);
    let shot = image::open(&shot_path).expect("open shot").to_rgba8();
    let sf = shot.width() as f32 / WIN_W;

    for (name, exp) in [("TopLeft", exp_tl), ("BottomRight", exp_br)] {
        let found = find_rendered_knob_centroid(&shot, sf, exp, 12.0);
        let (gx, gy, count) = found.unwrap_or_else(|| {
            panic!("{tag} {name}: no blue knob pixels found within 12px of expected zoomed corner {exp:?}")
        });
        let err = ((gx - f32::from(exp.x)).powi(2) + (gy - f32::from(exp.y)).powi(2)).sqrt();
        assert!(
            err <= tol,
            "{tag} {name}: rendered knob centroid ({gx:.2}, {gy:.2}) [{count}px] drifted {err:.2}px from expected zoomed corner ({:.2}, {:.2}) (tol={tol})",
            f32::from(exp.x),
            f32::from(exp.y),
        );
    }
}

fn range(s: &mut Scenario) -> (u32, u32, u32, u32) {
    let r = s.with(|e, _| e.selected_range()).expect("selected_range");
    (r.first_column, r.first_row, r.last_column, r.last_row)
}

/// T01 (R1): 50% and 75% zoom — hit-test coordinates (`touch_corner`) align with zoomed cell corners near A1 and far (`Z50`, `AA100:AC103`).
pub(crate) fn t01_zoom_50_75_hit_coords_near_and_far() {
    for zoom in [0.50f32, 0.75] {
        let mut s = open_touch_sheet(zoom);
        for (first, last, name) in [((1, 1), (3, 3), "B2:D4"), ((25, 49), (25, 49), "Z50"), ((26, 99), (28, 102), "AA100:AC103")] {
            select_and_scroll(&mut s, first, last);
            assert_corners_match(&mut s, first, last, 1.5, &format!("T01 zoom={:.0}% {name}", zoom * 100.0));
        }
    }
}

/// T02 (R1): 125%, 150%, and 200% zoom — hit-test coordinates (`touch_corner`) align with zoomed cell corners near A1 and far (`Z50`, `AA100:AC103`).
pub(crate) fn t02_zoom_125_150_200_hit_coords_near_and_far() {
    for zoom in [1.25f32, 1.50, 2.00] {
        let mut s = open_touch_sheet(zoom);
        for (first, last, name) in [((1, 1), (3, 3), "B2:D4"), ((25, 49), (25, 49), "Z50"), ((26, 99), (28, 102), "AA100:AC103")] {
            select_and_scroll(&mut s, first, last);
            assert_corners_match(&mut s, first, last, 1.5, &format!("T02 zoom={:.0}% {name}", zoom * 100.0));
        }
    }
}

/// T03 (R1): Fractional zooms (85%, 95%, 115%) — `Z50` and `AA100` hit-test coordinates align within 1.5 px.
pub(crate) fn t03_zoom_95_hit_coords_far_cell() {
    for zoom in [0.85f32, 0.95, 1.15] {
        let mut s = open_touch_sheet(zoom);
        for (first, last, name) in [((25, 49), (25, 49), "Z50"), ((26, 99), (26, 99), "AA100")] {
            select_and_scroll(&mut s, first, last);
            assert_corners_match(&mut s, first, last, 1.5, &format!("T03 zoom={:.0}% {name}", zoom * 100.0));
        }
    }
}

/// T04 (R2): Real rendered pixels at 75% and 150% zoom on `Z50:AB52` — blue knobs painted on both zoomed selection frame corners.
pub(crate) fn t04_rendered_knob_pixels_align_at_zoom_75_and_150() {
    for zoom in [0.75f32, 1.50] {
        let mut s = open_touch_sheet(zoom);
        select_and_scroll(&mut s, (25, 49), (27, 51));
        assert_rendered_knobs_match(&mut s, (25, 49), (27, 51), &format!("issue484-t04-z{:.0}", zoom * 100.0), 2.5);
    }
}

/// T05 (R2): Real rendered pixels at 50%, 125%, and 200% zoom on `AA100` — blue knobs painted on both zoomed corners.
pub(crate) fn t05_rendered_knob_pixels_align_at_zoom_50_125_200() {
    for zoom in [0.50f32, 1.25, 2.00] {
        let mut s = open_touch_sheet(zoom);
        select_and_scroll(&mut s, (26, 99), (26, 99));
        assert_rendered_knobs_match(&mut s, (26, 99), (26, 99), &format!("issue484-t05-z{:.0}", zoom * 100.0), 2.5);
    }
}

/// T06 (R3): Real finger drag at the true zoomed BottomRight corner of `Z50:AB52` at 75% and 150% zoom extends the range to `Z50:AD54`.
pub(crate) fn t06_finger_drag_far_cell_bottom_right_at_zoom_75_150() {
    for zoom in [0.75f32, 1.50] {
        let mut s = open_touch_sheet(zoom);
        select_and_scroll(&mut s, (25, 49), (27, 51));
        let (_, exp_br) = expected_zoomed_corners(&mut s, (25, 49), (27, 51));
        let from_cell = s.with(|e, _| e.cell_center(27, 51)).expect("AB52 center");
        let to_cell = s.with(|e, _| e.cell_center(29, 53)).expect("AD54 center");
        s.finger_drag_at(exp_br, f32::from(to_cell.x - from_cell.x), f32::from(to_cell.y - from_cell.y), 400);
        assert_eq!(
            range(&mut s),
            (25, 49, 29, 53),
            "T06 zoom={:.0}%: dragging zoomed BottomRight corner of Z50:AB52 must extend to Z50:AD54",
            zoom * 100.0
        );
    }
}

/// T07 (R3, R5): Real finger drag at the true zoomed TopLeft corner of `AA100:AC102` at 125% and 200% zoom widens to `Y98:AC102` without adding an undo step.
pub(crate) fn t07_finger_drag_far_cell_top_left_at_zoom_125_200() {
    for zoom in [1.25f32, 2.00] {
        let mut s = open_touch_sheet(zoom);
        select_and_scroll(&mut s, (26, 99), (28, 101));
        let undo_before = s.with(|e, _| e.document.undo_len());
        let (exp_tl, _) = expected_zoomed_corners(&mut s, (26, 99), (28, 101));
        let from_cell = s.with(|e, _| e.cell_center(26, 99)).expect("AA100 center");
        let to_cell = s.with(|e, _| e.cell_center(24, 97)).expect("Y98 center");
        s.finger_drag_at(exp_tl, f32::from(to_cell.x - from_cell.x), f32::from(to_cell.y - from_cell.y), 400);
        assert_eq!(
            range(&mut s),
            (24, 97, 28, 101),
            "T07 zoom={:.0}%: dragging zoomed TopLeft corner of AA100:AC102 must widen to Y98:AC102",
            zoom * 100.0
        );
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before, "T07: selection drag must add no undo step");
    }
}

/// T08 (R4): Custom column widths, custom row heights, and hidden columns/rows before `Z50` at 75% and 150% zoom.
pub(crate) fn t08_custom_sizes_and_hidden_rows_cols_at_zoom() {
    for zoom in [0.75f32, 1.50] {
        let mut s = open_touch_sheet(zoom);
        let sheet_id = s.with(|e, _| e.slide().id);
        s.update(move |e, _, cx| {
            let mut cmds = Vec::new();
            for col in 0..20 {
                cmds.push(ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetColumnWidthFitted {
                    sheet: sheet_id,
                    first: col,
                    last: col,
                    size: 500_000 + (col as i64 % 5) * 111_000,
                }));
            }
            for row in 0..40 {
                cmds.push(ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetRowHeightFitted {
                    sheet: sheet_id,
                    first: row,
                    last: row,
                    size: 190_000 + (row as i64 % 4) * 57_000,
                }));
            }
            cmds.push(ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetHidden {
                sheet: sheet_id,
                axis: ibis_calc::formula::Axis::Columns,
                first: 5,
                last: 5,
                hidden: true,
            }));
            cmds.push(ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetHidden {
                sheet: sheet_id,
                axis: ibis_calc::formula::Axis::Rows,
                first: 10,
                last: 10,
                hidden: true,
            }));
            e.execute(cmds, cx);
        });
        s.settle();
        select_and_scroll(&mut s, (25, 49), (27, 51));
        assert_corners_match(&mut s, (25, 49), (27, 51), 1.5, &format!("T08 custom+hidden zoom={:.0}%", zoom * 100.0));
    }
}

/// T09 (R4): Freeze panes at `B2` + scrolled to `Z50` at 150% zoom — both frozen `A1` TopLeft and scrolled `Z50` BottomRight align.
pub(crate) fn t09_freeze_panes_scrolled_at_zoom() {
    let mut s = open_touch_sheet(1.50);
    select_and_scroll(&mut s, (1, 1), (1, 1));
    s.update(|e, _, cx| e.freeze_panes(cx));
    s.settle();
    select_and_scroll(&mut s, (25, 49), (25, 49));
    // Now extend range from A1 (frozen) to Z50 (scrolled) while keeping the scrolled viewport.
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (0, 0));
            state.cell_ends.insert(slide, (25, 49));
        }
        cx.notify();
    });
    s.settle();
    assert_corners_match(&mut s, (0, 0), (25, 49), 1.5, "T09 freeze B2 A1:Z50 zoom=150%");
}

/// T10 (R4): RTL sheet at 75% and 150% zoom on far range `Z50:AB52` — both RTL corners align with zoomed coordinates.
pub(crate) fn t10_rtl_sheet_far_cell_at_zoom() {
    for zoom in [0.75f32, 1.50] {
        let mut s = open_touch_sheet(zoom);
        let sheet_id = s.with(|e, _| e.slide().id);
        s.update(move |e, _, cx| {
            e.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetRightToLeft { sheet: sheet_id, on: true })], cx);
            e.start_right_to_left_sheet();
        });
        s.settle();
        select_and_scroll(&mut s, (25, 49), (27, 51));
        assert_corners_match(&mut s, (25, 49), (27, 51), 1.5, &format!("T10 RTL zoom={:.0}% Z50:AB52", zoom * 100.0));
    }
}

/// T11 (R4): Merged cell `Z50:AB52` at 150% zoom — knobs align with outer zoomed corners of the merged range.
pub(crate) fn t11_merged_cell_far_at_zoom() {
    let mut s = open_touch_sheet(1.50);
    select_and_scroll(&mut s, (25, 49), (27, 51));
    s.update(|e, _, cx| e.merge_cells(false, cx));
    s.settle();
    assert_corners_match(&mut s, (25, 49), (27, 51), 1.5, "T11 merged Z50:AB52 zoom=150%");
}

/// T12 (R5): Boundary cell `A1` `(0, 0)` at 50%, 150%, 200% zoom — corners align and A1 top-left knob still grabs over Select All header corner.
pub(crate) fn t12_a1_boundary_at_zoom_50_150_200() {
    for zoom in [0.50f32, 1.50, 2.00] {
        let mut s = open_touch_sheet(zoom);
        select_and_scroll(&mut s, (0, 0), (0, 0));
        assert_corners_match(&mut s, (0, 0), (0, 0), 1.5, &format!("T12 A1 zoom={:.0}%", zoom * 100.0));
        let (exp_tl, _) = expected_zoomed_corners(&mut s, (0, 0), (0, 0));
        let a1 = s.with(|e, _| e.cell_center(0, 0)).expect("A1");
        let b3 = s.with(|e, _| e.cell_center(1, 2)).expect("B3");
        let touch_start = point(exp_tl.x - px(3.0), exp_tl.y - px(3.0));
        s.finger_drag_at(touch_start, f32::from(b3.x - a1.x), f32::from(b3.y - a1.y), 400);
        assert_eq!(range(&mut s), (0, 0, 1, 2), "T12 zoom={:.0}%: A1 top-left knob must still win over header corner", zoom * 100.0);
    }
}

/// T13 (R5 guard): 100% zoom near A1 and far (`Z50`, `AA100:AC103`) — coordinates and rendered pixels remain aligned.
pub(crate) fn t13_zoom_100_guard_near_and_far() {
    let mut s = open_touch_sheet(1.0);
    for (first, last, name) in [((0, 0), (0, 0), "A1"), ((2, 2), (4, 5), "C3:E6"), ((25, 49), (25, 49), "Z50"), ((26, 99), (28, 102), "AA100:AC103")] {
        select_and_scroll(&mut s, first, last);
        assert_corners_match(&mut s, first, last, 1.0, &format!("T13 zoom=100% {name}"));
    }
    select_and_scroll(&mut s, (25, 49), (27, 51));
    assert_rendered_knobs_match(&mut s, (25, 49), (27, 51), "issue484-t13-z100", 2.5);
}

/// T14 (R5 guard): Untouched states at zoom != 100% — non-touch device and active cell edit hide knobs.
pub(crate) fn t14_untouched_guards_no_touch_and_editing_at_zoom() {
    // Non-touch device at 150% zoom: no knobs.
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.size(WIN_W, WIN_H);
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.50), w, cx);
        let slide = e.current_slide;
        if let Some(state) = e.sheet_state_mut() {
            state.cells.insert(slide, (25, 49));
            state.cell_ends.insert(slide, (27, 51));
        }
        cx.notify();
    });
    s.settle();
    let none_mouse = s.with(|e, _| (e.touch_corner(Corner::TopLeft).is_none(), e.touch_corner(Corner::BottomRight).is_none(), e.touch_corner_elements(1.5).is_empty()));
    assert_eq!(none_mouse, (true, true, true), "T14: non-touch window at 150% zoom must show no knobs");
    drop(s);

    // Touch device + active cell edit at 150% zoom: no knobs.
    let mut s2 = open_touch_sheet(1.50);
    select_and_scroll(&mut s2, (2, 2), (2, 2));
    s2.key("a");
    s2.settle();
    let none_edit = s2.with(|e, _| (e.touch_corner(Corner::TopLeft).is_none(), e.touch_corner(Corner::BottomRight).is_none(), e.touch_corner_elements(1.5).is_empty()));
    assert_eq!(none_edit, (true, true, true), "T14: active cell edit at 150% zoom must hide knobs");
}

/// T15 (R6 structural rule): `touch_corner.rs` must use `screen_zoom_for_scale` + `zoomed_*` (no raw unzoomed `column_offsets()` / `row_offsets()` / `default_column` / `default_row`).
pub(crate) fn t15_touch_corner_uses_zoomed_offsets_rule() {
    let source = include_str!("../touch_corner.rs");
    assert!(
        source.contains("screen_zoom_for_scale"),
        "T15: touch_corner.rs must derive screen zoom via screen_zoom_for_scale (same source of truth as render_cell_cursor & sheet_view)"
    );
    assert!(source.contains("zoomed_column_offsets"), "T15: touch_corner.rs must use zoomed_column_offsets");
    assert!(source.contains("zoomed_row_offsets"), "T15: touch_corner.rs must use zoomed_row_offsets");
    assert!(source.contains("zoomed_default_column"), "T15: touch_corner.rs must use zoomed_default_column");
    assert!(source.contains("zoomed_default_row"), "T15: touch_corner.rs must use zoomed_default_row");
    assert!(!source.contains(".column_offsets()"), "T15: touch_corner.rs must not call unzoomed .column_offsets()");
    assert!(!source.contains(".row_offsets()"), "T15: touch_corner.rs must not call unzoomed .row_offsets()");
    assert!(!source.contains(".default_column"), "T15: touch_corner.rs must not read unzoomed .default_column");
    assert!(!source.contains(".default_row"), "T15: touch_corner.rs must not read unzoomed .default_row");
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue484_t01_zoom_50_75_hit_coords_near_and_far", t01_zoom_50_75_hit_coords_near_and_far),
        ("xlsx::issue484_t02_zoom_125_150_200_hit_coords_near_and_far", t02_zoom_125_150_200_hit_coords_near_and_far),
        ("xlsx::issue484_t03_zoom_95_hit_coords_far_cell", t03_zoom_95_hit_coords_far_cell),
        ("xlsx::issue484_t04_rendered_knob_pixels_align_at_zoom_75_and_150", t04_rendered_knob_pixels_align_at_zoom_75_and_150),
        ("xlsx::issue484_t05_rendered_knob_pixels_align_at_zoom_50_125_200", t05_rendered_knob_pixels_align_at_zoom_50_125_200),
        ("xlsx::issue484_t06_finger_drag_far_cell_bottom_right_at_zoom_75_150", t06_finger_drag_far_cell_bottom_right_at_zoom_75_150),
        ("xlsx::issue484_t07_finger_drag_far_cell_top_left_at_zoom_125_200", t07_finger_drag_far_cell_top_left_at_zoom_125_200),
        ("xlsx::issue484_t08_custom_sizes_and_hidden_rows_cols_at_zoom", t08_custom_sizes_and_hidden_rows_cols_at_zoom),
        ("xlsx::issue484_t09_freeze_panes_scrolled_at_zoom", t09_freeze_panes_scrolled_at_zoom),
        ("xlsx::issue484_t10_rtl_sheet_far_cell_at_zoom", t10_rtl_sheet_far_cell_at_zoom),
        ("xlsx::issue484_t11_merged_cell_far_at_zoom", t11_merged_cell_far_at_zoom),
        ("xlsx::issue484_t12_a1_boundary_at_zoom_50_150_200", t12_a1_boundary_at_zoom_50_150_200),
        ("xlsx::issue484_t13_zoom_100_guard_near_and_far", t13_zoom_100_guard_near_and_far),
        ("xlsx::issue484_t14_untouched_guards_no_touch_and_editing_at_zoom", t14_untouched_guards_no_touch_and_editing_at_zoom),
        ("xlsx::issue484_t15_touch_corner_uses_zoomed_offsets_rule", t15_touch_corner_uses_zoomed_offsets_rule),
    ]
}
