// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #287 and #289: the grid lines are the drawing grid (`w:drawingGrid*`) and the marks at the corners of the text area stay at the corners of the body when the text direction is vertical, whichever way the paper
//! is turned.

use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellDirection, EMU_PER_POINT};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue287_gridlines_follow_the_text_direction", gridlines_follow_direction),
        ("docx::issue289_text_boundary_corners_are_the_bodys_corners_when_vertical", boundary_corners),
    ]
}

const MARGINS_PT: [i64; 4] = [60, 40, 50, 70]; // left, right, top, bottom

/// The paper `portrait` or landscape, the text `vertical` or across, margins as above and a gutter of `gutter_pt` on the left (`at_top`: on the top).
fn set(s: &mut Scenario, vertical: bool, portrait: bool, gutter_pt: i64, at_top: bool) -> ibis_doc_model::PageSetup {
    s.update(|e, _, cx| {
        e.set_page(
            |p| {
                let (a, b) = (p.size.width.min(p.size.height), p.size.width.max(p.size.height));
                p.size = if portrait { ibis_doc_model::EmuSize { width: a, height: b } } else { ibis_doc_model::EmuSize { width: b, height: a } };
                p.direction = if vertical { CellDirection::TbRl } else { CellDirection::LrTb };
                [p.left, p.right, p.top, p.bottom] = MARGINS_PT.map(|m| m * EMU_PER_POINT);
                p.gutter = gutter_pt * EMU_PER_POINT;
                p.gutter_at_top = at_top;
                p.line_pitch = Some(18 * EMU_PER_POINT);
            },
            cx,
        )
    });
    s.settle();
    s.with(|e, _| e.caret_page().expect("a page"))
}

/// The lines are the drawing grid (`w:drawingGrid*` of the settings), both across and down, in the text area (Word 365 on Windows, `2026-11-24-287-gridlines-word-result.md`
/// and `Document.GridDistanceHorizontal` ...): 9 pt each without the settings, a step of the spacing times the `Every`, from the text area's top left corner (across writing) or
/// top right corner (vertical writing, the lines going left), or from the paper's corner plus the origin with `doNotUseMarginsForDrawingGridOrigin`. The text area of these
/// documents is the paper (595.3 x 841.9 pt) less 72 pt each side.
fn gridlines_follow_direction() {
    let lines = |file: &str| {
        let mut s = Scenario::open(file);
        let page = s.with(|e, _| e.flow().expect("a document").page);
        let (w, h) = (page.size.width as f32 / EMU_PER_POINT as f32, page.size.height as f32 / EMU_PER_POINT as f32);
        let g = crate::doc_ui::gridline_stops(Some(page), w, h, 1.0 / EMU_PER_POINT as f32).expect("lines");
        (g, w, h)
    };
    let steps = |v: &[f32]| v.windows(2).map(|p| (p[1] - p[0]).abs()).collect::<Vec<_>>();
    let all_near = |v: Vec<f32>, want: f32, what: &str| assert!(v.iter().all(|d| (d - want).abs() < 0.05) && !v.is_empty(), "{what}: {v:?} want {want}");
    // No settings: 9 pt in both directions from the corner.
    let (g, w, h) = lines("test/editing/drawing-grid-default.docx");
    assert_eq!(g.area.map(|v| v.round()), [72.0, 72.0, (w - 72.0).round(), (h - 72.0).round()]);
    assert!((g.x_stops[0] - 72.0).abs() < 0.01 && (g.y_stops[0] - 72.0).abs() < 0.01);
    all_near(steps(&g.x_stops), 9.0, "default x");
    all_near(steps(&g.y_stops), 9.0, "default y");
    assert_eq!((g.x_stops.len(), g.y_stops.len()), (51, 78), "the lines of the text area, a line on an edge only where a step falls");
    // Across writing: `Horizontal` 14 pt every 2 between the lines down, `Vertical` 20 pt every 3 between the lines across.
    let (g, ..) = lines("test/editing/drawing-grid-across.docx");
    assert!((g.x_stops[0] - 72.0).abs() < 0.01 && (g.y_stops[0] - 72.0).abs() < 0.01);
    all_near(steps(&g.x_stops), 28.0, "across x");
    all_near(steps(&g.y_stops), 60.0, "across y");
    // Vertical writing: the other way round (`Horizontal` runs along the text), the lines down from the text area's right edge to the left.
    let (g, w, _) = lines("test/editing/drawing-grid-vertical.docx");
    assert!((g.x_stops[0] - (w - 72.0)).abs() < 0.01 && g.x_stops[1] < g.x_stops[0] && (g.y_stops[0] - 72.0).abs() < 0.01);
    all_near(steps(&g.x_stops), 60.0, "vertical x");
    all_near(steps(&g.y_stops), 28.0, "vertical y");
    // `doNotUseMarginsForDrawingGridOrigin` with the origin 18 pt (`Horizontal`) and 36 pt (`Vertical`): counted from the paper's corner over the whole paper (Word 365, screen:
    // the lines down at 18 + 28 k, the lines across at 36 + 60 k, from the paper's edge on, the margins too).
    let (g, w, h) = lines("test/editing/drawing-grid-page-origin.docx");
    assert_eq!(g.area, [0.0, 0.0, w, h]);
    assert!((g.x_stops[0] - 18.0).abs() < 0.01 && (g.y_stops[0] - 36.0).abs() < 0.01, "{:?} {:?}", &g.x_stops[..2], &g.y_stops[..2]);
    all_near(steps(&g.x_stops), 28.0, "origin x");
    all_near(steps(&g.y_stops), 60.0, "origin y");
    // Vertical writing: the spacings swap but the origins do not (Word 365, screen, spacing 14 pt and 20 pt, origins 18 pt and 36 pt: lines down at 18 + 20 k, across at 36 + 14 k).
    let (g, ..) = lines("test/editing/drawing-grid-vertical-origin.docx");
    assert!((g.x_stops[0] - 18.0).abs() < 0.01 && (g.y_stops[0] - 8.0).abs() < 0.01, "{:?} {:?}", &g.x_stops[..2], &g.y_stops[..2]);
    all_near(steps(&g.x_stops), 20.0, "vertical origin x");
    all_near(steps(&g.y_stops), 14.0, "vertical origin y");
    // Shown every 0 steps: no lines (Word 365, screen).
    let (g, ..) = lines("test/editing/drawing-grid-every0.docx");
    assert!(g.x_stops.is_empty() && g.y_stops.is_empty());
}

fn boundary_corners() {
    // A blank document: no header or footer pushes the body in from the margins.
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1200.0, 900.0);
    // The body's corners are the margins' corners, whichever way the text and the paper go (#289: they were turned wrongly, outside the paper), and the gutter is
    // where Word puts it (Windows, #287: on the left of across writing, on the right of vertical writing, on the top with 上とじ), and the area of the grid lines (#287)
    // is the body's.
    for (gutter, at_top) in [(0, false), (20, false), (20, true)] {
        for (vertical, portrait) in [(false, true), (false, false), (true, true), (true, false)] {
            let page = set(&mut s, vertical, portrait, gutter, at_top);
            let area = s.with(|e, _| {
                let doc = e.flow().expect("a document").clone();
                crate::flow_layout::pages(&doc, &e.resources).pages[0].text_area
            });
            let (w, h) = (page.size.width as f32 / EMU_PER_POINT as f32, page.size.height as f32 / EMU_PER_POINT as f32);
            let m = MARGINS_PT.map(|m| m as f32);
            let g = gutter as f32;
            let want = [m[0] + if !vertical && !at_top { g } else { 0.0 }, m[2] + if at_top { g } else { 0.0 }, w - m[1] - if vertical && !at_top { g } else { 0.0 }, h - m[3]];
            let label = format!("gutter {gutter} at top {at_top}, vertical {vertical}, portrait {portrait}: {area:?} want {want:?}");
            assert!(area.iter().zip(want).all(|(a, b)| (a - b).abs() <= 0.5), "{label}");
            let grid = crate::doc_ui::gridline_stops(Some(page), w, h, 1.0 / EMU_PER_POINT as f32).expect("lines");
            assert!(area.iter().zip(grid.area).all(|(a, b)| (a - b).abs() <= 0.5), "{label}: the grid's area {:?} is the body's", grid.area);
        }
    }
}
