// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! tasks/doc/test-design/xlsx-picture-over-header.md (0.8.11): a picture (or any object) floating on a sheet is drawn only in the area of the cells: never over the column headers, the
//! row headers or across the line of a frozen pane. The screenshot is read where the headers are: no pixel of the picture's colour there, at any scroll.
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use crate::shell::scenario::Scenario;
// K0227 T16 (the list of scenarios, `scenario_list.rs`, is another's in this change: the scenario is listed here).
#[path = "../xlsx/k0227_anchor_zero_ext.rs"]
mod k0227_anchor_zero_ext;
#[path = "../xlsx/issue439_image_cell_anchor.rs"]
mod issue439_image_cell_anchor;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all: Vec<(&'static str, fn())> = vec![
        ("shell::x2_x3_a_picture_is_not_drawn_over_the_headers_at_any_scroll", (|| headers_at_any_scroll(Thing::Picture)) as fn()),
        ("shell::x5_a_picture_is_not_drawn_across_the_line_of_a_frozen_pane", (|| frozen_panes(Thing::Picture)) as fn()),
        ("shell::x2_x3_a_gradient_trapezoid_is_not_drawn_over_the_headers_on_a_phone_in_touch_mode", (|| {
            crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Touch.value());
            headers_at_any_scroll_at(Thing::GradientTrapezoid, 390.);
            crate::shell::settings::set(ibis_office_base::touch_mode::SETTING_KEY, ibis_office_base::touch_mode::Setting::Auto.value());
        }) as fn()),
        ("shell::x2_x3_a_gradient_trapezoid_is_not_drawn_over_the_headers_at_any_scroll", (|| headers_at_any_scroll(Thing::GradientTrapezoid)) as fn()),
        ("shell::x5_a_gradient_trapezoid_is_not_drawn_across_the_line_of_a_frozen_pane", (|| frozen_panes(Thing::GradientTrapezoid)) as fn()),
    ];
    all.extend(k0227_anchor_zero_ext::all());
    all.extend(issue439_image_cell_anchor::all());
    all
}

const RED: [u8; 3] = [220, 30, 30];

/// What is put on the sheet: a red picture, or a pink gradient trapezoid (the user's screen, 2026-12-04: 台形でピンクのグラデーション).
#[derive(Clone, Copy)]
enum Thing {
    Picture,
    GradientTrapezoid,
}

fn red_png(side: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([RED[0], RED[1], RED[2], 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).expect("a PNG");
    out
}

/// The colour of the thing: red, or a pink (a gradient from a light pink to a magenta) that no header, cell or grid line has.
fn is_red(p: &image::Rgba<u8>) -> bool {
    let reddish = p[0].abs_diff(RED[0]) <= 6 && p[1].abs_diff(RED[1]) <= 6 && p[2].abs_diff(RED[2]) <= 6;
    let pink = p[0] >= 200 && p[1] <= 150 && p[2] >= 120 && p[0].saturating_sub(p[1]) >= 80;
    reddish || pink
}

/// The red pixels in the logical rectangle (x0, y0, x1, y1) of the screenshot (`k` device pixels to a logical one).
fn red_in(shot: &image::RgbaImage, k: f32, (x0, y0, x1, y1): (f32, f32, f32, f32)) -> usize {
    let (px0, py0, px1, py1) = ((x0 * k) as u32, (y0 * k) as u32, ((x1 * k) as u32).min(shot.width()), ((y1 * k) as u32).min(shot.height()));
    (py0..py1).flat_map(|y| (px0..px1).map(move |x| (x, y))).filter(|&(x, y)| is_red(shot.get_pixel(x, y))).count()
}

/// A sheet with a red picture (the biggest a picture is inserted at) at B3, at 1200 x 800.
fn sheet_with_picture(thing: Thing) -> Scenario {
    sheet_with_picture_at(thing, 1200.)
}

fn sheet_with_picture_at(thing: Thing, width: f32) -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(width, 800.);
    s.settle();
    s.click_cell("B3");
    match thing {
        Thing::Picture => {
            let bytes = red_png(400);
            s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture");
        }
        Thing::GradientTrapezoid => {
            use ibis_doc_model::{Color, Command, Fill, GradientStop, Rgb};
            s.update(move |e, _, cx| {
                let (x, y) = e.sheet_insertion_origin();
                let id = e.insert_sheet_shape("trapezoid", cx);
                let slide = e.current_slide;
                e.run_sheet(vec![Command::SetFrame { slide, frames: vec![(id, ibis_doc_model::EmuRect::new(x, y, 3_810_000, 3_810_000))], with_attached: true }], cx);
                let (slide, stops) = (e.current_slide, vec![GradientStop { position: 0, color: Color::opaque(Rgb(0xff90e0)) }, GradientStop { position: 100_000, color: Color::opaque(Rgb(0xe040c0)) }]);
                e.run_sheet(vec![Command::SetFill { slide, shape: id, fill: Fill::Linear { angle: 5_400_000, scaled: false, stops } }], cx);
            });
        }
    }
    s.click_cell("Z40");
    s
}

fn scroll_to(s: &mut Scenario, x: f32, y: f32) {
    s.update(move |e, _, cx| {
        e.workspace_scroll.set_offset(gpui_kit::point(gpui_kit::px(-x), gpui_kit::px(-y)));
        cx.notify();
    });
    for _ in 0..3 {
        s.wait(50);
        s.settle();
    }
}

/// (the workspace's bounds as logical x0, y0, x1, y1, the headers' height, the row headers' width)
fn geometry(s: &mut Scenario) -> ((f32, f32, f32, f32), f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("the workspace");
        let (_, sheet) = e.current_sheet().expect("a sheet");
        let (x0, y0) = (f32::from(ws.origin.x), f32::from(ws.origin.y));
        ((x0, y0, x0 + f32::from(ws.size.width), y0 + f32::from(ws.size.height)), crate::xlsx::sheet_ui::COLUMN_HEADER_HEIGHT.max(crate::shell::sheet_metrics::column_header_height(sheet)), crate::xlsx::sheet_ui::row_header_width(sheet))
    })
}

/// X2 and X3: the picture, scrolled so that it is partly above and partly left of the cells, leaves the band of the column headers and the column of the row headers its own colour.
fn headers_at_any_scroll(thing: Thing) {
    headers_at_any_scroll_at(thing, 1200.)
}

fn headers_at_any_scroll_at(thing: Thing, width: f32) {
    let mut s = sheet_with_picture_at(thing, width);
    let ((x0, y0, x1, y1), head_h, head_w) = geometry(&mut s);
    let mut seen = 0;
    for (n, (sx, sy)) in [(0.0, 0.0), (0.0, 30.0), (0.0, 70.0), (60.0, 0.0), (120.0, 70.0), (40.0, 100.0), (300.0, 150.0)].into_iter().enumerate() {
        scroll_to(&mut s, sx, sy);
        let shot = image::open(s.screenshot(&format!("x2-{n}"))).expect("the screenshot").to_rgba8();
        let k = shot.width() as f32 / width;
        let in_cells = red_in(&shot, k, (x0 + head_w + 2.0, y0 + head_h + 2.0, x1 - 20.0, y1 - 20.0));
        seen += in_cells;
        let over_columns = red_in(&shot, k, (x0 + head_w + 2.0, y0 + 2.0, x1 - 20.0, y0 + head_h - 2.0));
        let over_rows = red_in(&shot, k, (x0 + 2.0, y0 + head_h + 2.0, x0 + head_w - 2.0, y1 - 20.0));
        eprintln!("x2 scroll ({sx}, {sy}): in the cells {in_cells}, over the column headers {over_columns}, over the row headers {over_rows}");
        assert_eq!(over_columns, 0, "X2: scroll ({sx}, {sy}): the picture is not over the column headers");
        assert_eq!(over_rows, 0, "X3: scroll ({sx}, {sy}): the picture is not over the row headers");
    }
    assert!(seen > 1000, "the picture is drawn in the cells (the test is not empty: {seen})");
}

/// X5: with the first row and the first column frozen, the picture scrolled under them is cut at their line (the frozen row's area, the frozen column's area), and the headers stay clean.
fn frozen_panes(thing: Thing) {
    let mut s = sheet_with_picture(thing);
    s.click_cell("B2");
    s.menu("xlsx.freeze-at-selection");
    let ((x0, y0, x1, y1), head_h, head_w) = geometry(&mut s);
    // (The frozen row and column are one cell: 20 logical pixels at 100%.)
    let mut seen = 0;
    for (n, (sx, sy)) in [(0.0, 0.0), (0.0, 60.0), (80.0, 0.0), (80.0, 60.0), (200.0, 120.0)].into_iter().enumerate() {
        scroll_to(&mut s, sx, sy);
        let shot = image::open(s.screenshot(&format!("x5-{n}"))).expect("the screenshot").to_rgba8();
        let k = shot.width() as f32 / 1200.0;
        let in_cells = red_in(&shot, k, (x0 + head_w + 2.0, y0 + head_h + 2.0, x1 - 20.0, y1 - 20.0));
        seen += in_cells;
        let over_columns = red_in(&shot, k, (x0 + head_w + 2.0, y0 + 2.0, x1 - 20.0, y0 + head_h - 2.0));
        let over_rows = red_in(&shot, k, (x0 + 2.0, y0 + head_h + 2.0, x0 + head_w - 2.0, y1 - 20.0));
        eprintln!("x5 scroll ({sx}, {sy}): in the cells {in_cells}, over the column headers {over_columns}, over the row headers {over_rows}");
        assert_eq!(over_columns, 0, "X5: scroll ({sx}, {sy}): frozen: the picture is not over the column headers");
        assert_eq!(over_rows, 0, "X5: scroll ({sx}, {sy}): frozen: the picture is not over the row headers");
    }
    assert!(seen > 500, "the picture is drawn (frozen: {seen})");
}
