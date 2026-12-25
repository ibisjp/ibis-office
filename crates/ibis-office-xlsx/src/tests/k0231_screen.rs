// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0231 T05: Rendered screen pixels of twoCellAnchor red rounded rect over oneCellAnchor background image
//! align with Windows Excel 365 COM coordinates at both 95% (workbook zoomScale) and 100% zoom.
use crate::shell::scenario::Scenario;
use ibis_doc_model::EMU_PER_POINT;

fn is_red(px: &image::Rgba<u8>) -> bool {
    px[0] > 180 && px[1] < 80 && px[2] < 80
}

fn is_blue_border(px: &image::Rgba<u8>) -> bool {
    px[2] > 120 && px[0] < 90 && px[1] < 120
}

pub(crate) fn drawn_round_rect_aligns_with_image_markers() {
    let mut s = Scenario::open("test/editing/k0231-shape-on-image.xlsx");
    s.size(1200., 800.);
    s.settle();

    // Verify model row height stays 19.5 pt after row_fit runs on open.
    let (default_pt, red_a_y_pt, note21_y_pt) = s.with(|e, _| {
        let (_, sheet) = e.current_sheet().expect("sheet");
        let find = |name: &str| {
            let id = e
                .slide()
                .shape_names
                .iter()
                .find(|(_, n)| n.as_str() == name)
                .map(|(id, _)| *id)
                .expect("named shape");
            e.slide().shape(id).unwrap().frame.y as f64 / EMU_PER_POINT as f64
        };
        (
            sheet.default_row as f64 / EMU_PER_POINT as f64,
            find("RedA"),
            find("Note21"),
        )
    });
    assert!((default_pt - 19.5).abs() < 0.01, "T05: default_row after open = {default_pt} pt (expected 19.5)");
    assert!((red_a_y_pt - 92.874).abs() < 0.1, "T05: RedA y after open = {red_a_y_pt:.3} pt (expected 92.874)");
    assert!((note21_y_pt - 409.5).abs() < 0.1, "T05: Note21 y after open = {note21_y_pt:.3} pt (expected 409.5)");

    // Check rendered screenshot pixels at both 95% (workbook zoomScale) and 100% zoom.
    for zoom in [0.95_f32, 1.0_f32] {
        s.update(move |e, _, cx| {
            e.zoom = Some(zoom);
            cx.notify();
        });
        s.settle();
        let shot_path = s.screenshot(&format!("k0231-zoom-{}", (zoom * 100.0) as u32));
        let shot = image::open(&shot_path).expect("open scenario screenshot").to_rgba8();
        let scale_factor = shot.width() as f32 / 1200.0;
        let (ws_x, ws_y) = s.with(|e, _| {
            let ws = e.workspace_bounds.expect("workspace");
            (f32::from(ws.origin.x), f32::from(ws.origin.y))
        });
        let x_start = ((ws_x + 30.0) * scale_factor) as u32;
        let y_start = ((ws_y + 20.0) * scale_factor) as u32;
        let x_end = shot.width().min(x_start + (500.0 * scale_factor) as u32);
        let y_end = shot.height().min(y_start + (650.0 * scale_factor) as u32);

        // Locate the top-left corner of the background image (dark blue 1 px border of make_grid_png).
        let mut img_top = None;
        let mut img_left = None;
        for y in y_start..y_end {
            let mut run = 0u32;
            let mut first_x = 0u32;
            for x in x_start..x_end {
                if is_blue_border(shot.get_pixel(x, y)) {
                    if run == 0 {
                        first_x = x;
                    }
                    run += 1;
                    if run >= 40 {
                        img_top = Some(y);
                        img_left = Some(first_x);
                        break;
                    }
                } else {
                    run = 0;
                }
            }
            if img_top.is_some() {
                break;
            }
        }
        let (ix, iy) = (
            img_left.expect("T05: background image top-left blue border found"),
            img_top.expect("T05: background image top blue border found"),
        );

        // 1 pt is SHEET_PX_PER_INCH_AT_100 / 72 logical px at 100% zoom (#431), scaled by zoom * HiDPI scale_factor.
        let px_per_pt = zoom * scale_factor * crate::shell::editor::SHEET_PX_PER_INCH_AT_100 / 72.0;

        // Find the top-most red pixel of RedA (strictly below image top border iy).
        let red_a_min_y = (iy + 10..y_end)
            .find(|&y| (ix..ix + (250.0 * px_per_pt) as u32).any(|x| x < shot.width() && is_red(shot.get_pixel(x, y))))
            .expect("T05: RedA red border pixels found");
        // Find Note21 top-most red pixel (below RedA, around dy = 409.5 pt).
        let note21_search_y = iy + (250.0 * px_per_pt) as u32;
        let note21_min_y = (note21_search_y..y_end)
            .find(|&y| (ix + (100.0 * px_per_pt) as u32..x_end).any(|x| is_red(shot.get_pixel(x, y))))
            .expect("T05: Note21 red border pixels found");

        // K0259: At 95% zoom, Windows Excel 365 quantizes 26 px rows to 25 px (19.7368 pt/row),
        // moving twoCellAnchor shapes to 93.821 pt (RedA) and 414.474 pt (Note21); at 100% zoom
        // rows stay 26 px (19.5000 pt/row -> 92.874 pt and 409.500 pt).
        let measured_red_a_pt = (red_a_min_y - iy) as f32 / px_per_pt;
        let measured_note21_pt = (note21_min_y - iy) as f32 / px_per_pt;
        let (want_red_a, want_note21) = if (zoom - 0.95).abs() < 0.01 {
            (93.821_f32, 414.474_f32)
        } else {
            (92.874_f32, 409.500_f32)
        };
        // Red stroke is 2.25 pt centered on edge -> top red pixel is ~1.125 pt above box top;
        // tighten tolerance from ±2.5 pt to ±1.6 pt around the top stroke edge (K0259 T09).
        let stroke_half_pt = 1.125_f32;
        assert!(
            (measured_red_a_pt - (want_red_a - stroke_half_pt)).abs() <= 1.5,
            "T05 zoom={zoom}: RedA drawn top={measured_red_a_pt:.2} pt vs Excel {:.2} pt",
            want_red_a - stroke_half_pt
        );
        assert!(
            (measured_note21_pt - (want_note21 - stroke_half_pt)).abs() <= 1.5,
            "T05 zoom={zoom}: Note21 drawn top={measured_note21_pt:.2} pt vs Excel {:.2} pt",
            want_note21 - stroke_half_pt
        );
    }
}
