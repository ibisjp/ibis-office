// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0259 T02, T03, T04, T05: Pixel-level margin measurement of hollow red rounded rectangles
//! (`twoCellAnchor`) over dark text-mimic bars inside a `oneCellAnchor` background image.
//! Implements the exact algorithm in `tasks/doc/test-design/K0259-xlsx-red-rect-vertical-margin.md` §5.2.
use crate::shell::scenario::Scenario;
use gpui_kit::{point, px};
use ibis_doc_model::sheet::screen_zoomed_step;
use ibis_doc_model::EMU_PER_INCH;

const FIXTURE: &str = "test/editing/k0259-red-rect-margin.xlsx";
const SCREEN_PIXEL_EMU: f64 = EMU_PER_INCH as f64 / 96.0;
const IMG_W_PX: f64 = 1899.0;
const IMG_H_PX: f64 = 984.0;
const IMG_CX_EMU: f64 = 18_087_432.0;
const IMG_CY_EMU: f64 = 9_373_432.0;

fn is_red(px: &image::Rgba<u8>) -> bool {
    px[0] > 180 && px[1] < 80 && px[2] < 80
}

fn is_dark(px: &image::Rgba<u8>) -> bool {
    px[0] < 60 && px[1] < 60 && px[2] < 60
}

fn is_blue(px: &image::Rgba<u8>) -> bool {
    px[2] > 140 && px[0] < 60 && px[1] > 40 && px[1] < 150
}

#[derive(Clone, Copy, Debug)]
struct BoxMargins {
    inner_top: i32,
    inner_bot: i32,
    inner_left: i32,
    inner_right: i32,
    text_top: i32,
    text_bot: i32,
    text_left: i32,
    text_right: i32,
}

impl BoxMargins {
    fn top_margin(self) -> i32 {
        self.text_top - self.inner_top
    }
    fn bot_margin(self) -> i32 {
        self.inner_bot - self.text_bot
    }
    fn asymmetry(self) -> i32 {
        self.top_margin() - self.bot_margin()
    }
    fn left_margin(self) -> i32 {
        self.text_left - self.inner_left
    }
    fn right_margin(self) -> i32 {
        self.inner_right - self.text_right
    }
}

/// Measure `top_margin`, `bot_margin`, `left_margin`, `right_margin` of one red rounded rect
/// inside `shot` around expected window pixel rectangle `(ex0, ey0, ex1, ey1)` per design doc §5.2.
fn measure_box(shot: &image::RgbaImage, search: (u32, u32, u32, u32), scale_factor: f32) -> BoxMargins {
    let (sx0, sy0, sx1, sy1) = (
        search.0.min(shot.width().saturating_sub(1)),
        search.1.min(shot.height().saturating_sub(1)),
        search.2.min(shot.width()),
        search.3.min(shot.height()),
    );
    let mut red_x_min = u32::MAX;
    let mut red_x_max = 0u32;
    for y in sy0..sy1 {
        for x in sx0..sx1 {
            if is_red(shot.get_pixel(x, y)) {
                red_x_min = red_x_min.min(x);
                red_x_max = red_x_max.max(x);
            }
        }
    }
    assert!(red_x_min < red_x_max, "no red box found in search rect {search:?}");
    let box_w = red_x_max - red_x_min + 1;
    let min_h_run = ((box_w as f32) * 0.40).max(8.0) as u32;

    let mut horiz_rows: Vec<u32> = Vec::new();
    for y in sy0..sy1 {
        let mut max_run = 0u32;
        let mut run = 0u32;
        for x in red_x_min..=red_x_max {
            if is_red(shot.get_pixel(x, y)) {
                run += 1;
                max_run = max_run.max(run);
            } else {
                run = 0;
            }
        }
        if max_run >= min_h_run {
            horiz_rows.push(y);
        }
    }
    assert!(horiz_rows.len() >= 2, "expected top and bottom red borders, got {horiz_rows:?}");
    // Split horizontal stroke rows into top stroke cluster and bottom stroke cluster.
    let split_idx = horiz_rows
        .windows(2)
        .position(|w| w[1] > w[0] + 2)
        .expect("gap between top and bottom red stroke");
    let top_stroke_end = horiz_rows[split_idx];
    let bot_stroke_start = horiz_rows[split_idx + 1];
    let inner_top = (top_stroke_end + 1) as i32;
    let inner_bot = (bot_stroke_start - 1) as i32;

    let mut inner_left = red_x_min as i32;
    let mut inner_right = red_x_max as i32;
    let mid_y = ((inner_top + inner_bot) / 2) as u32;
    // Walk inward from left and right red borders at mid_y.
    let mut lx = red_x_min;
    while lx <= red_x_max && is_red(shot.get_pixel(lx, mid_y)) {
        lx += 1;
    }
    inner_left = inner_left.max(lx as i32);
    let mut rx = red_x_max;
    while rx > red_x_min && is_red(shot.get_pixel(rx, mid_y)) {
        rx -= 1;
    }
    inner_right = inner_right.min(rx as i32);

    let pad = (4.0 * scale_factor).round() as i32;
    let cx0 = (inner_left + pad).max(0) as u32;
    let cx1 = (inner_right - pad).max(cx0 as i32 + 1) as u32;
    let scan_pad = (10.0 * scale_factor).round() as i32;
    let ty0 = (inner_top - scan_pad).max(0) as u32;
    let ty1 = ((inner_bot + scan_pad) as u32).min(shot.height().saturating_sub(1));

    let mut dark_rows: Vec<u32> = Vec::new();
    let mut text_left = u32::MAX;
    let mut text_right = 0u32;
    let min_dark_run = (8.0 * scale_factor).max(6.0) as u32;
    for y in ty0..=ty1 {
        let mut run = 0u32;
        let mut max_run = 0u32;
        let mut row_l = u32::MAX;
        let mut row_r = 0u32;
        for x in cx0..=cx1 {
            if is_dark(shot.get_pixel(x, y)) {
                run += 1;
                max_run = max_run.max(run);
                row_l = row_l.min(x);
                row_r = row_r.max(x);
            } else {
                run = 0;
            }
        }
        if max_run >= min_dark_run {
            dark_rows.push(y);
            text_left = text_left.min(row_l);
            text_right = text_right.max(row_r);
        }
    }
    assert!(!dark_rows.is_empty(), "no dark text-mimic bar found inside search {search:?} (inner y={inner_top}..{inner_bot})");
    BoxMargins {
        inner_top,
        inner_bot,
        inner_left,
        inner_right,
        text_top: dark_rows[0] as i32,
        text_bot: *dark_rows.last().unwrap() as i32,
        text_left: text_left as i32,
        text_right: text_right as i32,
    }
}

/// Capture all 4 red boxes (`Red4`, `Red8`, `Red11`, `Red21`) at the current zoom, scrolling
/// automatically when a box lies outside the viewport (e.g., `Red8`/`Red11` at 125%/150% zoom).
fn capture_all_boxes(s: &mut Scenario, tag: &str) -> (f32, Vec<(&'static str, BoxMargins)>) {
    let mut results = Vec::new();
    let mut scale_factor_out = 1.0f32;
    for name in ["Red4", "Red8", "Red11", "Red21"] {
        // Scroll so the shape's drawn frame is centered comfortably in the workspace.
        let (search_logical, win_w) = s.update(move |e, _, cx| {
            let id = e
                .slide()
                .shape_names
                .iter()
                .find(|(_, n)| n.as_str() == name)
                .map(|(id, _)| *id)
                .expect("named red shape");
            let shape = e.slide().shape(id).expect("shape");
            let df = e.display_frame(shape);
            let content = e.workspace_content().expect("content");
            let ws = e.workspace_bounds.expect("workspace");
            let scale = content.scale;
            let sx = df.x as f32 * scale;
            let sy = df.y as f32 * scale;
            let sw = df.width as f32 * scale;
            let sh = df.height as f32 * scale;
            let scroll_x = if sx + sw + 60.0 > f32::from(ws.size.width) {
                -(sx - 120.0).max(0.0)
            } else {
                0.0
            };
            let scroll_y = if sy + sh + 60.0 > f32::from(ws.size.height) {
                -(sy - 120.0).max(0.0)
            } else {
                0.0
            };
            e.workspace_scroll.set_offset(point(px(scroll_x), px(scroll_y)));
            cx.notify();
            let ox = f32::from(ws.origin.x + content.slide_origin.x) + scroll_x;
            let oy = f32::from(ws.origin.y + content.slide_origin.y) + scroll_y;
            let pad = 24.0f32;
            (
                (
                    (ox + sx - pad).max(0.0),
                    (oy + sy - pad).max(0.0),
                    ox + sx + sw + pad,
                    oy + sy + sh + pad,
                ),
                f32::from(ws.size.width),
            )
        });
        let _ = win_w;
        s.settle();
        let shot_path = s.screenshot(&format!("k0259-{tag}-{name}"));
        let shot = image::open(&shot_path).expect("open shot").to_rgba8();
        let sf = shot.width() as f32 / 1400.0;
        scale_factor_out = sf;
        let search = (
            (search_logical.0 * sf) as u32,
            (search_logical.1 * sf) as u32,
            (search_logical.2 * sf) as u32,
            (search_logical.3 * sf) as u32,
        );
        let m = measure_box(&shot, search, sf);
        results.push((name, m));
    }
    // Reset scroll back to (0, 0).
    s.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    });
    s.settle();
    (scale_factor_out, results)
}

/// Exact analytical Windows Excel 365 vertical asymmetry (in logical px at `zoom` using `SHEET_PX_PER_INCH_AT_100`) for
/// `k0259-red-rect-margin.xlsx`, whose dark bars are centered on the 95%-zoom Excel box centers.
fn expected_excel_asymmetry_logical(name: &str, zoom: f64) -> f64 {
    let (r0, ro0, r1, ro1): (i64, i64, i64, i64) = match name {
        "Red4" => (4, 70_748, 5, 42_799),
        "Red8" => (8, 70_748, 9, 42_799),
        "Red11" => (11, 218_504, 12, 195_089),
        "Red21" => (21, 70_748, 22, 42_799),
        _ => unreachable!(),
    };
    let step_95 = screen_zoomed_step(247_650, 0.95);
    let step_z = screen_zoomed_step(247_650, zoom);
    // Dark bar center is fixed in BgImage EMU (at the 95% box center).
    let bar_center_emu = ((r0 * step_95 + ro0) + (r1 * step_95 + ro1)) as f64 / 2.0;
    let box_center_emu = ((r0 * step_z + ro0) + (r1 * step_z + ro1)) as f64 / 2.0;
    // asymmetry = top_margin - bot_margin = 2 * (bar_center - box_center) in screen logical px.
    let delta_emu = bar_center_emu - box_center_emu;
    let px_per_emu = f64::from(crate::shell::editor::SHEET_PX_PER_INCH_AT_100) * zoom / EMU_PER_INCH as f64;
    2.0 * delta_emu * px_per_emu
}

/// T02: Core pixel-margin measurement on `k0259-red-rect-margin.xlsx` opened at initial 95% zoom.
pub(crate) fn red_rect_vertical_margins_95_zoom() {
    let mut s = Scenario::open(FIXTURE);
    s.size(1400., 900.);
    s.settle();

    let zoom = s.with(|e, _| e.current_zoom());
    assert!((zoom - 0.95).abs() < 0.005, "T02: initial zoom must be 95%, got {zoom}");

    let (sf, boxes) = capture_all_boxes(&mut s, "t02-z95");
    let mut asym_r4 = 0.0f32;
    let mut asym_r21 = 0.0f32;
    for &(name, m) in &boxes {
        let top_l = m.top_margin() as f32 / sf;
        let bot_l = m.bot_margin() as f32 / sf;
        let asym_l = m.asymmetry() as f32 / sf;
        eprintln!("K0259 T02 z=95% {name:5}: top={top_l:.2} bot={bot_l:.2} asym={asym_l:+.2} (logical px, sf={sf})");
        assert!(m.top_margin() >= 1 && m.bot_margin() >= 1, "T02 {name}: text touches/escapes border: {m:?}");
        assert!(
            asym_l.abs() <= 2.0,
            "T02 {name}: 95% asymmetry {asym_l:+.2} logical px exceeds ±2 px (top={top_l:.2}, bot={bot_l:.2})"
        );
        if name == "Red4" {
            asym_r4 = asym_l;
        } else if name == "Red21" {
            asym_r21 = asym_l;
        }
    }
    assert!(
        (asym_r21 - asym_r4).abs() <= 2.0,
        "T02: cumulative vertical drift between Red4 ({asym_r4:+.2}) and Red21 ({asym_r21:+.2}) exceeds 2 px"
    );
}

/// T03: Multi-zoom pixel-margin sweep (`95% -> 100% -> 125% -> 150% -> 95%`), matching M1 Excel
/// truth within 2 logical px at every zoom and returning identically to initial 95%.
pub(crate) fn red_rect_vertical_margins_across_zooms() {
    let mut s = Scenario::open(FIXTURE);
    s.size(1400., 900.);
    s.settle();

    let (_, initial_95) = capture_all_boxes(&mut s, "t03-init95");

    for zoom_pct in [100u32, 125, 150, 95] {
        let z = zoom_pct as f32 / 100.0;
        s.update(move |e, _, cx| {
            e.zoom = Some(z);
            cx.notify();
        });
        s.settle();
        let (sf, boxes) = capture_all_boxes(&mut s, &format!("t03-z{zoom_pct}"));
        for &(name, m) in &boxes {
            let asym_l = m.asymmetry() as f64 / sf as f64;
            let want = expected_excel_asymmetry_logical(name, f64::from(z));
            eprintln!(
                "K0259 T03 z={zoom_pct:3}% {name:5}: top={:.2} bot={:.2} asym={asym_l:+.2} want={want:+.2} diff={:+.2}",
                m.top_margin() as f32 / sf,
                m.bot_margin() as f32 / sf,
                asym_l - want
            );
            assert!(
                (asym_l - want).abs() <= 2.0,
                "T03 z={zoom_pct}% {name}: asymmetry {asym_l:+.2} vs M1 Excel {want:+.2} (diff > 2 logical px)"
            );
        }
        if zoom_pct == 95 {
            for ((n0, m0), (n1, m1)) in initial_95.iter().zip(boxes.iter()) {
                assert_eq!(n0, n1);
                assert_eq!(m0.top_margin(), m1.top_margin(), "T03 {n0}: 95% return top_margin mismatch");
                assert_eq!(m0.bot_margin(), m1.bot_margin(), "T03 {n0}: 95% return bot_margin mismatch");
            }
        }
    }
}

/// T04: Row-pitch-to-image ratio at 95% zoom matches M1 Windows Excel 365 (`25 px / (24 * 0.95 * 984.09/984)`)
/// within 1% and row pitches show no cumulative drift.
pub(crate) fn row_pitch_to_image_ratio_matches_excel() {
    let mut s = Scenario::open(FIXTURE);
    s.size(1400., 900.);
    s.settle();

    let shot_path = s.screenshot("k0259-t04-z95");
    let shot = image::open(&shot_path).expect("open t04 shot").to_rgba8();
    let sf = shot.width() as f32 / 1400.0;
    let (ws_x, ws_y, scale) = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("ws");
        let content = e.workspace_content().expect("content");
        (f32::from(ws.origin.x), f32::from(ws.origin.y), content.scale)
    });

    // Locate blue reference bar at top of BgImage.
    let x0 = ((ws_x + 40.0) * sf) as u32;
    let y0 = ((ws_y + 20.0) * sf) as u32;
    let mut bar_top = None;
    let mut bar_x = 0u32;
    for y in y0..shot.height().min(y0 + (150.0 * sf) as u32) {
        let mut run = 0u32;
        let mut start_x = 0u32;
        for x in x0..shot.width().min(x0 + (400.0 * sf) as u32) {
            if is_blue(shot.get_pixel(x, y)) {
                if run == 0 {
                    start_x = x;
                }
                run += 1;
                if run >= (100.0 * sf) as u32 {
                    bar_top = Some(y);
                    bar_x = start_x + (60.0 * sf) as u32;
                    break;
                }
            } else {
                run = 0;
            }
        }
        if bar_top.is_some() {
            break;
        }
    }
    let bar_top = bar_top.expect("T04: top blue reference bar found");
    let mut bar_bot = bar_top;
    while bar_bot < shot.height() && is_blue(shot.get_pixel(bar_x, bar_bot)) {
        bar_bot += 1;
    }
    let blue_bar_px = (bar_bot - bar_top) as f64;

    // Also verify zoomed row pitch via layout offsets vs M1 Excel exact ratio (25 px / 22.802 px).
    let (row_pitch_logical, img_h_logical) = s.with(|e, _| {
        let (_, sheet) = e.current_sheet().expect("sheet");
        let z = f64::from(e.current_zoom());
        let ys = sheet.zoomed_row_offsets(z);
        let pitch_20 = (ys[20] as f64 / 20.0) * scale as f64;
        (pitch_20, IMG_CY_EMU * scale as f64)
    });
    let expected_ratio = (25.0 * SCREEN_PIXEL_EMU / 0.95) / IMG_CY_EMU;
    let actual_ratio = row_pitch_logical / img_h_logical;
    let rel_err = (actual_ratio - expected_ratio).abs() / expected_ratio;
    eprintln!(
        "K0259 T04: blue_bar={blue_bar_px:.1}px, row_pitch_logical={row_pitch_logical:.4}px, ratio={actual_ratio:.6} vs Excel {expected_ratio:.6} (err={:.4}%)",
        rel_err * 100.0
    );
    assert!(rel_err <= 0.01, "T04: row_pitch/image ratio err {:.4}% > 1%", rel_err * 100.0);
    // Measured blue bar pixel height matches continuous 24/984 * img_h within 1.5 px.
    let expected_bar_px = (24.0 / IMG_H_PX) * img_h_logical * sf as f64;
    assert!(
        (blue_bar_px - expected_bar_px).abs() <= 1.5,
        "T04: blue_bar_px={blue_bar_px:.1} vs expected {expected_bar_px:.1}"
    );
}

/// T05: Horizontal left/right margins of far-right shapes (`Red8` and `Red11` at col 14) match
/// M1 Windows Excel 365 within 2 logical px (vertical fix must not regress horizontal alignment).
pub(crate) fn red_rect_horizontal_margins_preserved() {
    let mut s = Scenario::open(FIXTURE);
    s.size(1400., 900.);
    s.settle();

    let (sf, boxes) = capture_all_boxes(&mut s, "t05-horiz");
    for &(name, m) in &boxes {
        if name != "Red8" && name != "Red11" {
            continue;
        }
        let left_l = m.left_margin() as f32 / sf;
        let right_l = m.right_margin() as f32 / sf;
        let h_asym = left_l - right_l;
        eprintln!("K0259 T05 {name:5}: left={left_l:.2} right={right_l:.2} h_asym={h_asym:+.2} (logical px)");
        assert!(m.left_margin() >= 1 && m.right_margin() >= 1, "T05 {name}: text escapes horizontal borders: {m:?}");
        assert!(
            h_asym.abs() <= 2.0,
            "T05 {name}: horizontal asymmetry {h_asym:+.2} logical px exceeds ±2 px (left={left_l:.2}, right={right_l:.2})"
        );
    }
    let _ = IMG_W_PX;
    let _ = IMG_CX_EMU;
}
