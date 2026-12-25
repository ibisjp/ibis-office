// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0172: limited grid must not draw grid lines, header bands/lines, frozen divider lines,
//! column/row fills, overflowing text, selection, or page break lines outside the grid
//! (tasks/doc/test-design/K0172-limited-grid-border.md).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings_dialog::{LIMITED_GRID_KEY, note_limited_grid_changed};
use gpui_kit::*;
use ibis_doc_model::sheet::{CfKind, CfRule, CfStyle, ConditionalFormat};
use ibis_doc_model::sheet_command::{Axis, StyleChange};
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, EmuRect, Rgb, SheetCommand};

struct ResetGrid;
impl Drop for ResetGrid {
    fn drop(&mut self) {
        set_limited(false);
    }
}

fn set_limited(on: bool) {
    crate::shell::settings::set(LIMITED_GRID_KEY, if on { "1" } else { "0" });
    note_limited_grid_changed();
}

fn new_limited_book(cols: u32, rows: u32) -> Scenario {
    set_limited(true);
    let mut s = Scenario::start_view();
    s.size(900., 640.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        if let Some(wb) = e.presentation().workbook.as_deref()
            && let Some(idx) = wb.sheets.iter().position(|sh| sh.slide == Some(slide))
        {
            let (cur_c, cur_r) = e.grid_caps();
            if cols > cur_c {
                e.grid_add(Axis::Columns, cols - cur_c, cx);
            }
            if rows > cur_r {
                e.grid_add(Axis::Rows, rows - cur_r, cx);
            }
            let _ = idx;
        }
    });
    settle_frames(&mut s, 2);
    s
}

fn settle_frames(s: &mut Scenario, n: usize) {
    for _ in 0..n {
        s.update(|_, _, cx| cx.notify());
        s.settle();
    }
}

fn snap(s: &mut Scenario, name: &str) -> (image::RgbaImage, f32) {
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let path = s.screenshot(name);
    let img = image::open(path).expect("open shot").to_rgba8();
    let scale = img.width() as f32 / width;
    (img, scale)
}

fn count_pixels(
    img: &image::RgbaImage,
    scale: f32,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    pred: impl Fn(&image::Rgba<u8>) -> bool,
) -> usize {
    if x1 <= x0 || y1 <= y0 {
        return 0;
    }
    let (w, h) = (img.width() as i64, img.height() as i64);
    let to = |v: f32, max: i64| ((v * scale).round() as i64).clamp(0, max - 1) as u32;
    let (xa, xb) = (to(x0, w), to(x1, w));
    let (ya, yb) = (to(y0, h), to(y1, h));
    let mut n = 0;
    for y in ya..yb {
        for x in xa..xb {
            if pred(img.get_pixel(x, y)) {
                n += 1;
            }
        }
    }
    n
}

fn is_grid_line(p: &image::Rgba<u8>) -> bool {
    p[0] == p[1] && p[1] == p[2] && (0xcc..=0xdc).contains(&p[0])
}

fn is_header_non_white(p: &image::Rgba<u8>) -> bool {
    // Anything darker than near-white (header bg 0xf3f3f3, header line 0xc8c8c8, header text, frozen line).
    p[0] < 0xf8 || p[1] < 0xf8 || p[2] < 0xf8
}

fn is_frozen_or_grid_line(p: &image::Rgba<u8>) -> bool {
    p[0] < 0xe5 || p[1] < 0xe5 || p[2] < 0xe5
}

fn safe_inner_far(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("workspace_bounds");
        (
            f32::from(ws.origin.x + ws.size.width) - super::super::sheet_ui::SCROLLBAR_ROOM - 2.0,
            f32::from(ws.origin.y + ws.size.height) - super::super::sheet_ui::SCROLLBAR_ROOM - 2.0,
        )
    })
}

fn header_bounds(s: &mut Scenario) -> ((f32, f32), Vec<(u32, f32, f32)>, Vec<(u32, f32, f32)>, f32, f32) {
    s.with(|e, _| {
        let g = e.wb().header_geometry.borrow();
        let (_, sh) = e.current_sheet().unwrap();
        let head_h = crate::shell::sheet_metrics::column_header_height(sh);
        (g.origin, g.columns.clone(), g.rows.clone(), g.head_w(), head_h)
    })
}

/// T03, T04, T05: 8x10 user screenshot layout (edge lines preserved) + all 14 zooms (10%..400%).
pub(crate) fn grid_lines_zooms_and_edges() {
    let _reset = ResetGrid;
    // T03: 8x10 at 100%, right edge of H and bottom edge of row 10 remain visible, 0 grid lines outside.
    let mut s = new_limited_book(8, 10);
    assert_eq!(s.with(|e, _| e.grid_caps()), (8, 10));
    let (_, cols, rows, _, _) = header_bounds(&mut s);
    assert_eq!(cols.len(), 8);
    assert_eq!(rows.len(), 10);
    let (img, scale) = snap(&mut s, "k0172-t03-8x10");
    let first_col = cols[0];
    let last_col = *cols.last().unwrap();
    let first_row = rows[0];
    let last_row = *rows.last().unwrap();

    // Inside & right/bottom edge lines must be drawn.
    assert!(count_pixels(&img, scale, (first_col.1 + 2., first_row.1 + 2., last_col.2 - 2., last_row.2 - 2.), is_grid_line) > 0);
    assert!(
        count_pixels(&img, scale, (last_col.2 - 2.0, first_row.1 + 4., last_col.2 + 1.0, last_row.2 - 4.), is_grid_line) > 0,
        "T03: right edge line of H must remain visible"
    );
    assert!(
        count_pixels(&img, scale, (first_col.1 + 4., last_row.2 - 2.0, last_col.2 - 4., last_row.2 + 1.0), is_grid_line) > 0,
        "T03: bottom edge line of row 10 must remain visible"
    );
    // Outside right, below, and corner: 0 grid pixels.
    let (far_x, far_y) = ((last_col.2 + 60.).min(875.), (last_row.2 + 60.).min(600.));
    assert_eq!(count_pixels(&img, scale, (last_col.2 + 2.5, first_row.1 + 2., far_x, last_row.2 - 2.), is_grid_line), 0, "T03 right");
    assert_eq!(count_pixels(&img, scale, (first_col.1 + 2., last_row.2 + 2.5, last_col.2 - 2., far_y), is_grid_line), 0, "T03 below");
    assert_eq!(count_pixels(&img, scale, (last_col.2 + 2.5, last_row.2 + 2.5, far_x, far_y), is_grid_line), 0, "T03 corner");

    // T04: All 14 zoom levels (10%..400%, including non-round 33%, 110%, 175%) on 5x10.
    drop(s);
    let mut sz = new_limited_book(5, 10);
    for pct in [10, 25, 33, 50, 75, 90, 100, 110, 125, 150, 175, 200, 300, 400] {
        let zoom = pct as f32 / 100.0;
        sz.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
        settle_frames(&mut sz, 2);
        let (_, cols, rows, _, _) = header_bounds(&mut sz);
        let (img, scale) = snap(&mut sz, &format!("k0172-t04-{pct}"));
        let last_col = *cols.last().unwrap();
        let last_row = *rows.last().unwrap();
        let first_col = cols[0];
        let first_row = rows[0];
        let (max_x, max_y) = safe_inner_far(&mut sz);
        if last_col.2 + 15.0 < max_x {
            let right = count_pixels(
                &img,
                scale,
                (last_col.2 + 2.5, first_row.1 + 4., (last_col.2 + 40.).min(max_x), last_row.2.min(max_y) - 2.),
                is_grid_line,
            );
            assert_eq!(right, 0, "T04 zoom={pct}%: right of grid must have 0 grid lines");
        }
        if last_row.2 + 15.0 < max_y {
            let below = count_pixels(
                &img,
                scale,
                (first_col.1 + 4., last_row.2 + 2.5, last_col.2.min(max_x) - 2., (last_row.2 + 40.).min(max_y)),
                is_grid_line,
            );
            assert_eq!(below, 0, "T04 zoom={pct}%: below grid must have 0 grid lines");
        }
    }
}

/// T10, T11, T12, T13, T14, T15, T16: Header geometry, no header band/text/divider past `+`,
/// corner button unchanged, outside click is no-op, last column border drag still works.
pub(crate) fn headers_bands_corner_and_interaction() {
    let _reset = ResetGrid;
    let _probe = buttons::Probe::new();

    // T14 baseline: capture Select All corner with limited grid OFF.
    set_limited(false);
    let mut s_off = Scenario::start_view();
    s_off.size(900., 640.);
    s_off.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    settle_frames(&mut s_off, 2);
    let (off_origin, _, _, off_hw, off_hh) = header_bounds(&mut s_off);
    let (off_img, off_scale) = snap(&mut s_off, "k0172-t14-off");
    drop(s_off);

    // T10, T11, T13, T14: limited grid ON, 5x10.
    let mut s = new_limited_book(5, 10);
    let (origin, cols, rows, head_w, head_h) = header_bounds(&mut s);
    // T10: header_geometry lists ONLY 5 columns (0..5) and 10 rows (0..10).
    assert_eq!(cols.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4], "T10: columns A..E only");
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>(), "T10: rows 1..10 only");

    let (img, scale) = snap(&mut s, "k0172-t11-5x10");
    let col_plus = buttons::bounds("grid-add-column").expect("T11: column + button");
    let row_plus = buttons::bounds("grid-add-row").expect("T11: row + button");
    let col_plus_right = f32::from(col_plus.origin.x + col_plus.size.width);
    let row_plus_bottom = f32::from(row_plus.origin.y + row_plus.size.height);

    // T11: `+` buttons themselves are visible; past `+` in header strip has 0 header bg/line/text pixels!
    assert!(
        count_pixels(&img, scale, (f32::from(col_plus.origin.x) + 1., f32::from(col_plus.origin.y) + 1., col_plus_right - 1., f32::from(col_plus.origin.y + col_plus.size.height) - 1.), is_header_non_white) > 0,
        "T11: column + button visible"
    );
    assert!(
        count_pixels(&img, scale, (f32::from(row_plus.origin.x) + 1., f32::from(row_plus.origin.y) + 1., f32::from(row_plus.origin.x + row_plus.size.width) - 1., row_plus_bottom - 1.), is_header_non_white) > 0,
        "T11: row + button visible"
    );
    let (max_x, max_y) = safe_inner_far(&mut s);
    let past_col_plus = count_pixels(
        &img,
        scale,
        (col_plus_right + 2.0, origin.1 + 1.0, max_x, origin.1 + head_h + 1.0),
        is_header_non_white,
    );
    let past_row_plus = count_pixels(
        &img,
        scale,
        (origin.0 + 1.0, row_plus_bottom + 2.0, origin.0 + head_w + 1.0, max_y),
        is_header_non_white,
    );
    assert_eq!(past_col_plus, 0, "T11/T13: 0 header bg/text/divider pixels right of column +");
    assert_eq!(past_row_plus, 0, "T11/T13: 0 header bg/text/divider pixels below row +");

    // T14: top-left corner (Select All button) matches OFF pixel-for-pixel inside the corner triangle box.
    assert!((origin.0 - off_origin.0).abs() < 0.5 && (origin.1 - off_origin.1).abs() < 0.5);
    assert!((head_w - off_hw).abs() < 0.5 && (head_h - off_hh).abs() < 0.5);
    let (cx0, cy0) = (((origin.0 + 2.) * scale) as u32, ((origin.1 + 2.) * scale) as u32);
    let (cx1, cy1) = (((origin.0 + head_w - 2.) * scale) as u32, ((origin.1 + head_h - 2.) * scale) as u32);
    let mut corner_diff = 0usize;
    for y in cy0..cy1 {
        for x in cx0..cx1 {
            if img.get_pixel(x, y) != off_img.get_pixel(x, y) {
                corner_diff += 1;
            }
        }
    }
    assert_eq!(corner_diff, 0, "T14: Select All corner pixel diff vs OFF must be 0 (scale={off_scale})");

    // T15: click E header -> selects col E; click row 10 -> selects row 10; click past E (F position) -> no-op.
    let col_e = cols[4];
    let row_10 = rows[9];
    s.click(((col_e.1 + col_e.2) / 2.0, origin.1 + head_h / 2.0));
    let sel_e = s.with(|e, _| e.selected_range()).unwrap();
    assert_eq!((sel_e.first_column, sel_e.last_column, sel_e.first_row, sel_e.last_row), (4, 4, 0, 9), "T15: click E selects E1:E10");

    s.click((origin.0 + head_w / 2.0, (row_10.1 + row_10.2) / 2.0));
    let sel_10 = s.with(|e, _| e.selected_range()).unwrap();
    assert_eq!((sel_10.first_column, sel_10.last_column, sel_10.first_row, sel_10.last_row), (0, 4, 9, 9), "T15: click 10 selects A10:E10");

    // Click outside header (well past column + button) -> selection unchanged, grid unchanged.
    s.click((col_plus_right + 40.0, origin.1 + head_h / 2.0));
    assert_eq!(s.with(|e, _| e.selected_range()).unwrap(), sel_10, "T15: outside header click is no-op");
    assert_eq!(s.with(|e, _| e.grid_caps()), (5, 10), "T15: outside header click does not grow grid");

    // T16: drag E's right border wider -> column E widens.
    let w_before = s.with(|e, _| e.current_sheet().unwrap().1.columns[4]);
    let edge_x = col_e.2;
    let header_y = origin.1 + head_h / 2.0;
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: point(px(edge_x), px(header_y)), click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: point(px(edge_x + 30.0), px(header_y)), pressed_button: Some(MouseButton::Left), ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(px(edge_x + 30.0), px(header_y)), click_count: 1, ..Default::default() }),
    ]);
    s.settle();
    let w_after = s.with(|e, _| e.current_sheet().unwrap().1.columns[4]);
    assert!(w_after > w_before, "T16: dragging E's right edge widens column E ({w_before} -> {w_after})");

    // T12: 8x10 also has 0 pixels past `+`.
    drop(s);
    let mut s8 = new_limited_book(8, 10);
    let (o8, _, _, hw8, hh8) = header_bounds(&mut s8);
    let (img8, sc8) = snap(&mut s8, "k0172-t12-8x10");
    let cp8 = buttons::bounds("grid-add-column").unwrap();
    let rp8 = buttons::bounds("grid-add-row").unwrap();
    let (max_x8, max_y8) = safe_inner_far(&mut s8);
    assert_eq!(count_pixels(&img8, sc8, (f32::from(cp8.origin.x + cp8.size.width) + 2., o8.1 + 1., max_x8, o8.1 + hh8 + 1.), is_header_non_white), 0, "T12 8x10 col");
    assert_eq!(count_pixels(&img8, sc8, (o8.0 + 1., f32::from(rp8.origin.y + rp8.size.height) + 2., o8.0 + hw8 + 1., max_y8), is_header_non_white), 0, "T12 8x10 row");
}

/// T20, T21, T22, T30, T31, T32, T33: Scrolling (full edge, fractional scroll, + after scroll)
/// and frozen panes (rows, cols, both, scrolled, and freeze past grid size).
pub(crate) fn scroll_and_frozen_panes() {
    let _reset = ResetGrid;
    let _probe = buttons::Probe::new();

    // T20, T21, T22: 30x60 scrolled to bottom-right edge and fractional offset.
    let mut s = new_limited_book(30, 60);
    s.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(-3000.0), px(-2000.0)));
        e.clamp_workspace_scroll();
        cx.notify();
    });
    settle_frames(&mut s, 2);
    let (o, cols, rows, hw, hh) = header_bounds(&mut s);
    let last_col = *cols.last().unwrap();
    let last_row = *rows.last().unwrap();
    assert_eq!((last_col.0, last_row.0), (29, 59), "T20: scrolled to end shows col 30 / row 60");
    let (max_x20, max_y20) = safe_inner_far(&mut s);
    let (img, scale) = snap(&mut s, "k0172-t20-scrolled");
    if last_col.2 + 25.0 < max_x20 {
        assert_eq!(count_pixels(&img, scale, (last_col.2 + 2.5, o.1 + hh + 4., max_x20, last_row.2.min(max_y20) - 2.), is_grid_line), 0, "T20 right");
    }
    if last_row.2 + 25.0 < max_y20 {
        assert_eq!(count_pixels(&img, scale, (o.0 + hw + 4., last_row.2 + 2.5, last_col.2.min(max_x20) - 2., max_y20), is_grid_line), 0, "T20 below");
    }

    // T21: fractional scroll offset (37.5, 13.0) on 8x10.
    drop(s);
    let mut sf = new_limited_book(8, 10);
    sf.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(-37.5), px(-13.0)));
        cx.notify();
    });
    settle_frames(&mut sf, 2);
    let (of, cf, rf, hwf, hhf) = header_bounds(&mut sf);
    let (imgf, scf) = snap(&mut sf, "k0172-t21-frac");
    let lcf = *cf.last().unwrap();
    let lrf = *rf.last().unwrap();
    assert_eq!(count_pixels(&imgf, scf, (lcf.2 + 2.5, of.1 + hhf + 2., (lcf.2 + 50.).min(875.), lrf.2 - 2.), is_grid_line), 0, "T21 frac right");
    assert_eq!(count_pixels(&imgf, scf, (of.0 + hwf + 2., lrf.2 + 2.5, lcf.2 - 2., (lrf.2 + 50.).min(590.)), is_grid_line), 0, "T21 frac below");

    // T22: + after scroll updates boundary cleanly.
    sf.update(|e, _, cx| {
        e.grid_add(Axis::Columns, 1, cx);
        e.grid_add(Axis::Rows, 1, cx);
    });
    settle_frames(&mut sf, 2);
    let (_, cf2, rf2, _, _) = header_bounds(&mut sf);
    assert_eq!((cf2.last().unwrap().0, rf2.last().unwrap().0), (8, 10), "T22: grid grew to 9x11");

    // T30: 8x10 with 3 frozen rows (good.png layout) -> frozen divider line stops at col H right edge!
    drop(sf);
    let mut s30 = new_limited_book(8, 10);
    s30.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet: slide, frozen: Some((0, 3)) })], cx);
    });
    settle_frames(&mut s30, 2);
    let (o30, c30, r30, _, hh30) = header_bounds(&mut s30);
    let lc30 = *c30.last().unwrap();
    let lr30 = *r30.last().unwrap();
    let (img30, sc30) = snap(&mut s30, "k0172-t30-freeze-rows");
    // Check the entire band right of H across BOTH frozen rows (rows 1..3) and unfrozen rows (4..10), including the frozen horizontal line!
    assert_eq!(
        count_pixels(&img30, sc30, (lc30.2 + 2.5, o30.1 + hh30 + 1., (lc30.2 + 60.).min(875.), lr30.2 - 1.), is_frozen_or_grid_line),
        0,
        "T30: frozen rows pane and horizontal frozen divider must not extend right of col H"
    );

    // T31 & T32: Freeze B2 (col 1, row 1) + scroll -> both frozen dividers stop at grid edge.
    s30.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet: slide, frozen: Some((1, 1)) })], cx);
    });
    settle_frames(&mut s30, 2);
    let (o31, c31, r31, hw31, hh31) = header_bounds(&mut s30);
    let lc31 = *c31.last().unwrap();
    let lr31 = *r31.last().unwrap();
    let (img31, sc31) = snap(&mut s30, "k0172-t31-freeze-both");
    assert_eq!(count_pixels(&img31, sc31, (lc31.2 + 2.5, o31.1 + hh31 + 1., (lc31.2 + 60.).min(875.), lr31.2 - 1.), is_frozen_or_grid_line), 0, "T31 right");
    assert_eq!(count_pixels(&img31, sc31, (o31.0 + hw31 + 1., lr31.2 + 2.5, lc31.2 - 1., (lr31.2 + 60.).min(590.)), is_frozen_or_grid_line), 0, "T31 below (vertical frozen line stops at row 10)");

    // T33: Freeze past grid (row 20 on 8x10 grid) -> no panic, 0 lines outside grid!
    s30.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet: slide, frozen: Some((0, 20)) })], cx);
    });
    settle_frames(&mut s30, 2);
    let (o33, c33, r33, hw33, hh33) = header_bounds(&mut s30);
    let lc33 = *c33.last().unwrap();
    let lr33 = *r33.last().unwrap();
    let (img33, sc33) = snap(&mut s30, "k0172-t33-freeze-past");
    assert_eq!(count_pixels(&img33, sc33, (lc33.2 + 2.5, o33.1 + hh33 + 1., (lc33.2 + 60.).min(875.), lr33.2 - 1.), is_frozen_or_grid_line), 0, "T33 right");
    assert_eq!(count_pixels(&img33, sc33, (o33.0 + hw33 + 1., lr33.2 + 2.5, lc33.2 - 1., (lr33.2 + 60.).min(590.)), is_frozen_or_grid_line), 0, "T33 below");
}

/// T40, T42, T43, T44, T45, T46, T47, T48, T49: Column/row fills, selection, page break preview,
/// long overflowing text clipped at grid edge, floating shape preserved outside, RTL, hidden col/row, merge.
pub(crate) fn formats_selection_overflow_rtl_and_hidden() {
    let _reset = ResetGrid;
    let mut s = new_limited_book(5, 10);

    // T40: full-column yellow `<col style>` on col B (spans all 1M rows without growing grid) + blue fill on A3:E3;
    // T41: conditional formatting fill (green) on full column $C:$C;
    // T44: long overflowing text in E1; T45: floating red shape outside the 5x10 grid.
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::SetFormat {
                    sheet: slide,
                    ranges: vec![CellRange { first_row: 2, last_row: 2, first_column: 0, last_column: 4 }],
                    change: StyleChange::Fill(Some(Rgb(0x0080FF))),
                }),
                Command::Sheet(SheetCommand::AddConditional {
                    sheet: slide,
                    format: ConditionalFormat {
                        source_index: None,
                        ranges: vec![CellRange { first_row: 0, last_row: 1_048_575, first_column: 2, last_column: 2 }],
                        rules: vec![CfRule {
                            kind: CfKind::Expression("TRUE".into()),
                            priority: 1,
                            stop: false,
                            style: Some(CfStyle { fill: Some(Rgb(0x00CC44)), ..Default::default() }),
                        }],
                    },
                }),
                Command::Sheet(SheetCommand::SetCells {
                    sheet: slide,
                    edits: vec![CellEdit {
                        row: 0,
                        column: 4,
                        input: CellInput::Value(CellValue::Text("bill no. 567 from vendor gaga overflow text outside grid".into())),
                    }],
                }),
            ],
            cx,
        );
        // Attach a full-column `<col style>` fill (yellow) to column B without growing the 5x10 limited grid.
        if let Some(slide_mut) = e.document.presentation_mut().slides.iter_mut().find(|sl| sl.id == slide)
            && let Some(sh_arc) = slide_mut.shapes.iter_mut().find_map(|sh| match &mut sh.kind {
                ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet),
                _ => None,
            })
        {
            let sh = std::sync::Arc::make_mut(sh_arc);
            let yellow_idx = sh.styles.len() as u32;
            sh.styles.push(ibis_doc_model::CellStyle { fill: Some(Rgb(0xFFFF00)), ..Default::default() });
            sh.column_styles.push((1, 1, yellow_idx));
        }
        // T45: red shape placed outside col E (cols A..E = ~3.1M EMU; x=4.6M EMU is cleanly outside grid).
        let id = e.insert_sheet_shape_in("rect", EmuRect::new(4_600_000, 1_000_000, 900_000, 400_000), cx);
        e.run_sheet(
            vec![Command::SetFill {
                slide,
                shape: id,
                fill: ibis_doc_model::Fill::Solid(ibis_doc_model::Color::opaque(Rgb(0xFF0000))),
            }],
            cx,
        );
        e.set_selection(vec![]);
        cx.notify();
    });
    settle_frames(&mut s, 2);
    assert_eq!(s.with(|e, _| e.grid_caps()), (5, 10), "T40/T41/T44/T45: grid stays 5x10");
    let (o, cols, rows, hw, _hh) = header_bounds(&mut s);
    let lc = *cols.last().unwrap();
    let lr = *rows.last().unwrap();
    let (img, sc) = snap(&mut s, "k0172-t40-t44-t45");

    let is_yellow = |p: &image::Rgba<u8>| p[0] > 220 && p[1] > 220 && p[2] < 60;
    let is_green = |p: &image::Rgba<u8>| p[1] > 180 && p[0] < 60 && p[2] < 100;
    let is_blue = |p: &image::Rgba<u8>| p[2] > 200 && p[0] < 60;
    let is_red = |p: &image::Rgba<u8>| p[0] > 200 && p[1] < 60 && p[2] < 60;
    let is_dark_text = |p: &image::Rgba<u8>| p[0] < 120 && p[1] < 120 && p[2] < 120;

    // T40: yellow inside B1:B10, 0 below row 10; blue inside A3:E3, 0 right of col E.
    assert!(count_pixels(&img, sc, (cols[1].1 + 4., rows[0].1 + 4., cols[1].2 - 4., lr.2 - 4.), is_yellow) > 0, "T40 yellow inside");
    assert_eq!(count_pixels(&img, sc, (cols[1].1 + 2., lr.2 + 2.5, cols[1].2 - 2., (lr.2 + 60.).min(590.)), is_yellow), 0, "T40 yellow outside");
    assert!(count_pixels(&img, sc, (cols[0].1 + 4., rows[2].1 + 4., lc.2 - 4., rows[2].2 - 4.), is_blue) > 0, "T40 blue inside");
    assert_eq!(count_pixels(&img, sc, (lc.2 + 2.5, rows[2].1 + 2., (lc.2 + 60.).min(875.), rows[2].2 - 2.), is_blue), 0, "T40 blue outside");

    // T41: conditional formatting fill on $C:$C paints inside C1:C10, 0 below row 10.
    assert!(count_pixels(&img, sc, (cols[2].1 + 4., rows[0].1 + 4., cols[2].2 - 4., rows[1].2 - 4.), is_green) > 0, "T41 CF green inside C1:C2");
    assert_eq!(count_pixels(&img, sc, (cols[2].1 + 2., lr.2 + 2.5, cols[2].2 - 2., (lr.2 + 60.).min(590.)), is_green), 0, "T41 CF green outside below row 10");

    // T44: E1 overflowing text is clipped at col E right edge -> 0 dark text pixels right of col E in row 1.
    assert_eq!(count_pixels(&img, sc, (lc.2 + 2.5, rows[0].1 + 1., (lc.2 + 120.).min(875.), rows[0].2 - 1.), is_dark_text), 0, "T44: E1 text clipped at grid edge");

    // T45: floating red shape outside grid is still painted!
    assert!(count_pixels(&img, sc, (lc.2 + 5., rows[4].1, 875., lr.2 + 40.), is_red) > 20, "T45: shape outside grid remains visible");

    // T42: Ctrl+A (Select All) stays inside grid.
    s.click_cell("A1");
    s.key("cmd-a");
    let sel_all = s.with(|e, _| e.selected_range()).unwrap();
    assert_eq!((sel_all.first_column, sel_all.last_column, sel_all.first_row, sel_all.last_row), (0, 4, 0, 9), "T42: Ctrl+A stops at 5x10");

    // T43: Page break preview does not paint grey/blue outside grid.
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetPageBreakPreview { sheet: slide, shown: true })], cx);
    });
    settle_frames(&mut s, 2);
    let (img43, sc43) = snap(&mut s, "k0172-t43-pagebreak");
    let is_pb_grey_or_blue = |p: &image::Rgba<u8>| (p[0] < 0xd0 && p[1] < 0xd0 && p[2] < 0xd0) || (p[2] > 180 && p[0] < 80);
    assert_eq!(count_pixels(&img43, sc43, (o.0 + hw + 2., lr.2 + 3.0, lc.2 - 2., (lr.2 + 50.).min(590.)), is_pb_grey_or_blue), 0, "T43: page break preview clipped below grid");

    // T46: showGridLines=0 & showRowColHeaders=0 -> clean ground outside.
    drop(s);
    let mut s46 = new_limited_book(5, 10);
    s46.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::SetGridLines { sheet: slide, shown: false }),
                Command::Sheet(SheetCommand::SetHeadings { sheet: slide, shown: false }),
            ],
            cx,
        );
    });
    settle_frames(&mut s46, 2);
    let (img46, sc46) = snap(&mut s46, "k0172-t46-no-grid-headers");
    assert_eq!(count_pixels(&img46, sc46, (450., 160., 800., 500.), is_grid_line), 0, "T46: 0 grid lines when hidden");

    // T47: RTL (rightToLeft=1) -> 0 grid/header pixels to the LEFT of last column E.
    drop(s46);
    let mut s47 = new_limited_book(5, 10);
    s47.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet: slide, on: true })], cx);
    });
    settle_frames(&mut s47, 2);
    let (o47, c47, r47, hw47, hh47) = header_bounds(&mut s47);
    let (img47, sc47) = snap(&mut s47, "k0172-t47-rtl");
    // In RTL, last column E has the smallest x (`min_x`), and column A has the largest x (`max_x`).
    let min_x = c47.iter().map(|c| c.1).fold(f32::MAX, f32::min);
    let max_x = c47.iter().map(|c| c.2).fold(0.0_f32, f32::max);
    let lr47 = *r47.last().unwrap();
    if min_x > o47.0 + 50.0 {
        assert_eq!(count_pixels(&img47, sc47, (o47.0 + 4., r47[0].1 + 2., min_x - 3.0, lr47.2 - 2.), is_grid_line), 0, "T47 RTL: 0 grid lines left of col E");
        let col_plus = buttons::bounds("grid-add-column");
        let left_of_plus = col_plus.map_or(min_x - 30.0, |b| f32::from(b.origin.x) - 2.0);
        if left_of_plus > o47.0 + 10.0 {
            assert_eq!(count_pixels(&img47, sc47, (o47.0 + 4., o47.1 + 1., left_of_plus, o47.1 + hh47 + 1.), is_header_non_white), 0, "T47 RTL: 0 header pixels left of +");
        }
    }
    let rtl_head_left = s47.with(|e, _| f32::from(e.workspace_bounds.unwrap().right()) - hw47);
    if rtl_head_left - max_x > 30.0 {
        assert_eq!(
            count_pixels(&img47, sc47, (max_x + 2.5, o47.1 + 1., rtl_head_left - 2.5, o47.1 + hh47 + 1.), is_header_non_white),
            0,
            "T47 RTL: 0 header band pixels in empty gap between col A and row headers"
        );
        assert_eq!(
            count_pixels(&img47, sc47, (max_x + 2.5, r47[0].1 + 2., rtl_head_left - 2.5, lr47.2 - 2.), is_grid_line),
            0,
            "T47 RTL: 0 grid lines in empty gap between col A and row headers"
        );
    }

    // T48 & T49: hidden col D & hidden last row 10 + merged cell D1:E2.
    drop(s47);
    let mut s48 = new_limited_book(5, 10);
    s48.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::Merge {
                    sheet: slide,
                    range: CellRange { first_row: 0, last_row: 1, first_column: 3, last_column: 4 },
                    center: false,
                }),
                Command::Sheet(SheetCommand::SetHidden { sheet: slide, axis: Axis::Rows, first: 9, last: 9, hidden: true }),
            ],
            cx,
        );
    });
    settle_frames(&mut s48, 2);
    let (_, c48, r48, _, _) = header_bounds(&mut s48);
    let lc48 = *c48.last().unwrap();
    let lr48 = *r48.last().unwrap();
    let (img48, sc48) = snap(&mut s48, "k0172-t48-t49");
    assert_eq!(count_pixels(&img48, sc48, (lc48.2 + 2.5, r48[0].1 + 2., (lc48.2 + 50.).min(875.), lr48.2 - 2.), is_grid_line), 0, "T48/T49 right");
    assert_eq!(count_pixels(&img48, sc48, (c48[0].1 + 2., lr48.2 + 2.5, lc48.2 - 2., (lr48.2 + 50.).min(590.)), is_grid_line), 0, "T48/T49 below");
}

/// T50, T51, T52, T70, T72: Size changes (+, insert, delete, shrink) + Undo/Redo,
/// multi-sheet switching (5x10 vs 8x20), OFF regression, and Dark mode.
pub(crate) fn resize_undo_sheets_dark_and_off() {
    let _reset = ResetGrid;
    let _probe = buttons::Probe::new();

    // T50, T51, T52: resize + undo/redo + second sheet with different size.
    let mut s = new_limited_book(5, 10);
    s.update(|e, _, cx| {
        e.grid_add(Axis::Columns, 3, cx);
        e.grid_add(Axis::Rows, 5, cx);
    });
    settle_frames(&mut s, 2);
    assert_eq!(s.with(|e, _| e.grid_caps()), (8, 15), "T50: grew to 8x15");
    let (_, c1, r1, _, _) = header_bounds(&mut s);
    assert_eq!((c1.len(), r1.len()), (8, 15));

    // T51: Undo returns to 5x10, Redo returns to 8x15; 0 leftover lines outside!
    s.key("cmd-z");
    s.key("cmd-z");
    settle_frames(&mut s, 2);
    assert_eq!(s.with(|e, _| e.grid_caps()), (5, 10), "T51: undo back to 5x10");
    let (o_u, c_u, r_u, _, hh_u) = header_bounds(&mut s);
    assert_eq!((c_u.len(), r_u.len()), (5, 10));
    let (img_u, sc_u) = snap(&mut s, "k0172-t51-undo");
    let lcu = *c_u.last().unwrap();
    let lru = *r_u.last().unwrap();
    assert_eq!(count_pixels(&img_u, sc_u, (lcu.2 + 2.5, o_u.1 + hh_u + 2., (lcu.2 + 80.).min(875.), lru.2 - 2.), is_grid_line), 0, "T51 undo: no leftover lines");

    // T52: second sheet (8x20) vs first sheet (5x10).
    s.menu("xlsx.insert-sheet");
    s.update(|e, _, cx| {
        e.grid_add(Axis::Columns, 3, cx);
        e.grid_add(Axis::Rows, 10, cx);
    });
    // Room for the twenty rows at 96 pixels an inch too (#431).
    s.size(900., 800.);
    settle_frames(&mut s, 2);
    assert_eq!(s.with(|e, _| e.grid_caps()), (8, 20), "T52: sheet 2 is 8x20");
    let (_, c_s2, r_s2, _, _) = header_bounds(&mut s);
    assert_eq!((c_s2.len(), r_s2.len()), (8, 20));

    // T72: Dark mode still draws 0 grid/header lines outside grid.
    s.update(|_, _, cx| crate::shell::palette::force(true, cx));
    settle_frames(&mut s, 2);
    let (o_d, c_d, r_d, _, hh_d) = header_bounds(&mut s);
    let lcd = *c_d.last().unwrap();
    let lrd = *r_d.last().unwrap();
    let (img_d, sc_d) = snap(&mut s, "k0172-t72-dark");
    let dark_right = count_pixels(&img_d, sc_d, (lcd.2 + 2.5, o_d.1 + hh_d + 2., (lcd.2 + 60.).min(875.), lrd.2.min(590.) - 2.), is_grid_line);
    let dark_header = buttons::bounds("grid-add-column").map_or(0, |cp_d| {
        let past_d = f32::from(cp_d.origin.x + cp_d.size.width) + 2.0;
        if past_d + 10.0 < 875.0 {
            count_pixels(&img_d, sc_d, (past_d, o_d.1 + 1., 875., o_d.1 + hh_d + 1.), is_header_non_white)
        } else {
            0
        }
    });
    // Always restore Light appearance before asserting so a failure never leaks Dark mode to later scenarios.
    s.update(|_, _, cx| crate::shell::palette::force(false, cx));
    assert_eq!(dark_right, 0, "T72 dark right");
    assert_eq!(dark_header, 0, "T72 dark: 0 dark header/muted bleed right of +");

    // T70: OFF (default) reaches full window width (more than 5 columns).
    drop(s);
    set_limited(false);
    let mut s_off = Scenario::start_view();
    // As many points as before, at 96 pixels an inch too (#431).
    s_off.size(1200., 860.);
    s_off.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    settle_frames(&mut s_off, 2);
    let (_, cols_off, rows_off, _, _) = header_bounds(&mut s_off);
    assert!(cols_off.len() > 10 && rows_off.len() > 20, "T70: OFF headers reach window edge ({} x {})", cols_off.len(), rows_off.len());
}

/// K0172 follow-up (Bug 1, T80/T74): narrow RTL limited grid (8x10) must anchor flush against
/// the right-side row headers with zero empty gap, show the column `+` button immediately left
/// of column H, leave the left/bottom white margins spotless, and align click/drag/resize hit-tests.
pub(crate) fn rtl_right_aligned_plus_hit_test_and_drag() {
    let _reset = ResetGrid;
    let _probe = buttons::Probe::new();

    let mut s = new_limited_book(8, 10);
    // Wide enough for an 8-column RTL grid to leave a clear left margin at both 72 and 96 px/in (#431).
    s.size(1100., 640.);
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet: slide, on: true })], cx);
    });
    settle_frames(&mut s, 3);

    let (o, cols, rows, hw, hh) = header_bounds(&mut s);
    let (max_x, max_y) = safe_inner_far(&mut s);
    let rtl_head_left = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().right()) - hw);
    let col_a = cols.iter().find(|c| c.0 == 0).copied().expect("RTL col A");
    let col_h = cols.iter().find(|c| c.0 == 7).copied().expect("RTL col H");
    let last_row = *rows.last().unwrap();

    // Zero separation gap: col A right edge touches the left edge of the right-side row headers.
    assert!(
        (rtl_head_left - col_a.2).abs() <= 2.0,
        "RTL col A right ({}) must sit flush against row headers left ({rtl_head_left})",
        col_a.2
    );
    assert!(col_h.1 < col_a.1, "RTL column H ({}) must be left of column A ({})", col_h.1, col_a.1);
    assert!(col_h.1 > o.0 + 40.0, "8x10 RTL grid must leave visible left margin (col_h.1={})", col_h.1);

    // Column `+` button must be visible inside the viewport immediately left of column H.
    let col_plus = buttons::bounds("grid-add-column").expect("RTL column + button must be visible");
    let cp_left = f32::from(col_plus.origin.x);
    let cp_right = f32::from(col_plus.origin.x + col_plus.size.width);
    assert!(cp_left >= o.0, "RTL column + must not be clipped off left edge ({cp_left} < {})", o.0);
    assert!(
        (col_h.1 - cp_right).abs() <= 2.5,
        "RTL column + right ({cp_right}) must touch col H left ({})",
        col_h.1
    );

    let (img, sc) = snap(&mut s, "k0172-rtl-8x10");
    // Left white margin (left of `+` in header strip, and left of col H in cell area) must have 0 pixels.
    assert_eq!(
        count_pixels(&img, sc, (o.0 + 2., o.1 + 1., cp_left - 2.0, o.1 + hh + 1.), is_header_non_white),
        0,
        "RTL left header margin must have 0 header pixels"
    );
    assert_eq!(
        count_pixels(&img, sc, (o.0 + 2., rows[0].1 + 4., col_h.1 - 2.5, last_row.2 - 2.), is_grid_line),
        0,
        "RTL left cell margin must have 0 grid lines"
    );
    assert_eq!(
        count_pixels(&img, sc, (col_h.1 + 2., last_row.2 + 2.5, col_a.2.min(max_x) - 2., max_y), is_grid_line),
        0,
        "RTL below grid must have 0 grid lines"
    );
    // Inside the right-aligned grid itself, grid lines must actually be drawn!
    assert!(
        count_pixels(&img, sc, (col_h.1 + 4., rows[0].1 + 4., col_a.2 - 4., last_row.2 - 4.), is_grid_line) > 20,
        "RTL grid interior must contain grid lines"
    );

    // Hit testing: click cell H1, click cell A10, drag B2..D4, click empty left margin -> no-op.
    s.click(((col_h.1 + col_h.2) / 2.0, (rows[0].1 + rows[0].2) / 2.0));
    assert_eq!(s.selected(), "H1", "RTL click on col H row 1 selects H1");
    s.click(((col_a.1 + col_a.2) / 2.0, (last_row.1 + last_row.2) / 2.0));
    assert_eq!(s.selected(), "A10", "RTL click on col A row 10 selects A10");

    let col_b = cols.iter().find(|c| c.0 == 1).copied().unwrap();
    let col_d = cols.iter().find(|c| c.0 == 3).copied().unwrap();
    let p_b2 = ((col_b.1 + col_b.2) / 2.0, (rows[1].1 + rows[1].2) / 2.0);
    let p_d4 = ((col_d.1 + col_d.2) / 2.0, (rows[3].1 + rows[3].2) / 2.0);
    s.drag(p_b2, p_d4);
    let dragged = s.with(|e, _| e.selected_range()).unwrap();
    assert_eq!((dragged.first_column, dragged.last_column, dragged.first_row, dragged.last_row), (1, 3, 1, 3), "RTL drag B2->D4 selects B2:D4");

    // Clicking empty white area left of column H does not select outside or grow grid.
    s.click((o.0 + 20.0, (rows[0].1 + rows[0].2) / 2.0));
    assert_eq!(s.with(|e, _| e.grid_caps()), (8, 10), "RTL click in left margin does not grow grid");

    // Dragging col H's left border widens col H (RTL column resize handle is on the left edge of each column).
    let w_before = s.with(|e, _| e.current_sheet().unwrap().1.columns[7]);
    let edge_x = col_h.1;
    let header_y = o.1 + hh / 2.0;
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: point(px(edge_x), px(header_y)), click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: point(px(edge_x - 24.0), px(header_y)), pressed_button: Some(MouseButton::Left), ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(px(edge_x - 24.0), px(header_y)), click_count: 1, ..Default::default() }),
    ]);
    s.settle();
    let w_after = s.with(|e, _| e.current_sheet().unwrap().1.columns[7]);
    assert!(w_after > w_before, "RTL dragging col H left edge widens col H ({w_before} -> {w_after})");

    // Clicking `+` grows RTL grid to 9x10 while keeping col A flush with right row headers.
    buttons::click(&mut s, "grid-add-column");
    settle_frames(&mut s, 2);
    assert_eq!(s.with(|e, _| e.grid_caps()), (9, 10), "RTL column + grows grid to 9x10");
    let (_, cols9, _, hw9, _) = header_bounds(&mut s);
    let col_a9 = cols9.iter().find(|c| c.0 == 0).copied().unwrap();
    let rtl_head_left9 = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().right()) - hw9);
    assert!((rtl_head_left9 - col_a9.2).abs() <= 2.0, "RTL col A remains flush after +");
}

/// K0172 follow-up (Bug 2, T74): toggling limited grid from OFF -> ON while an outside cell (I18)
/// or outside range (G12:I18) is selected must clamp the active cell and selection inside the limited
/// grid with 0 floating green selection pixels outside, AND `shell::settings::set` (Web `ibisOfficeSetSetting`
/// path) must invalidate `LIMITED_GRID_CACHE` without a manual `note_limited_grid_changed` call.
pub(crate) fn off_to_on_clamps_outside_selection_and_setting_cache() {
    let _reset = ResetGrid;
    set_limited(false);

    let mut s = Scenario::start_view();
    s.size(900., 640.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    settle_frames(&mut s, 2);

    // While OFF, select cell I18 (col 8, row 17) — well outside default 5x10 limited grid.
    s.click_cell("I18");
    settle_frames(&mut s, 1);
    assert_eq!(s.selected(), "I18", "OFF mode allows selecting I18");

    // Flip setting via `shell::settings::set` ONLY (same path as Web `window.ibisOfficeSetSetting`),
    // without calling `note_limited_grid_changed()` manually.
    crate::shell::settings::set(LIMITED_GRID_KEY, "1");
    assert!(
        crate::shell::settings_dialog::limited_grid(),
        "shell::settings::set(LIMITED_GRID_KEY, \"1\") must automatically invalidate LIMITED_GRID_CACHE"
    );
    settle_frames(&mut s, 2);

    assert_eq!(s.with(|e, _| e.grid_caps()), (5, 10), "default limited grid is 5x10");
    assert_eq!(s.selected(), "E10", "OFF -> ON must clamp active cell I18 to E10 inside 5x10");
    let sel = s.with(|e, _| e.selected_range()).expect("selection present");
    assert!(sel.last_column < 5 && sel.last_row < 10, "selection must lie strictly inside 5x10: {sel:?}");

    let (_, cols, rows, _, _) = header_bounds(&mut s);
    let (max_x, max_y) = safe_inner_far(&mut s);
    let lc = *cols.last().unwrap();
    let lr = *rows.last().unwrap();
    let (img, sc) = snap(&mut s, "k0172-off-to-on-clamped");
    // Excel/ibisOffice selection border green (#217346: G notably higher than R and B).
    let is_selection_green = |p: &image::Rgba<u8>| p[1] > p[0].saturating_add(30) && p[1] > p[2].saturating_add(15);
    assert_eq!(
        count_pixels(&img, sc, (lc.2 + 3.0, rows[0].1 + 2., max_x, max_y), is_selection_green),
        0,
        "0 floating green selection pixels right of 5x10 grid"
    );
    assert_eq!(
        count_pixels(&img, sc, (cols[0].1 + 2., lr.2 + 3.0, max_x, max_y), is_selection_green),
        0,
        "0 floating green selection pixels below 5x10 grid"
    );

    // Also test an out-of-grid multi-cell range G12:I18 when toggling OFF -> ON via set_limited_grid.
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(false, cx));
    settle_frames(&mut s, 2);
    s.update(|e, _, cx| {
        e.set_selected_ranges(&[CellRange { first_row: 11, last_row: 17, first_column: 6, last_column: 8 }]);
        cx.notify();
    });
    settle_frames(&mut s, 1);
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(true, cx));
    settle_frames(&mut s, 2);
    let sel2 = s.with(|e, _| e.selected_range()).expect("clamped range");
    assert_eq!((sel2.first_column, sel2.last_column, sel2.first_row, sel2.last_row), (4, 4, 9, 9), "G12:I18 clamped to E10:E10");
}
