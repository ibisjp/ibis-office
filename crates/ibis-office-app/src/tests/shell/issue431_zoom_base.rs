// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #431: 100 % is as big as in the Office of the OS: 96 pixels an inch on Windows, Linux and the Web, 72 on a Mac (tasks/doc/test-design/issue-431.md).
//! Measured from what the window paints, not from the constant.
use gpui_kit::*;
use ibis_doc_model::EMU_PER_INCH;
use ibis_formats::Kind;

use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue431_t05_the_zoom_of_a_file_is_not_written_anew", file_zoom as fn()),
        ("shell::issue431_t06_fitted_to_the_window_is_as_big_as_before", fitted),
    ]
}

/// Until #431 is done.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue431_t01_the_size_painted_at_each_zoom", painted_size as fn()),
        ("shell::issue431_t02_one_number_in_every_place", one_number),
        ("shell::issue431_t03_an_arrow_key_is_one_pixel", arrow_step),
        ("shell::issue431_t04_the_percent_of_a_fitted_page", fitted_percent),
    ]
}

/// The pixels an inch has at 100 % on this OS (the user's decision of 2026-12-16). iOS and Android stay as they are.
const WANTED: f32 = if cfg!(any(target_os = "macos", target_os = "ios", target_os = "android")) { 72.0 } else { 96.0 };
const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

fn at(kind: Kind, zoom: f32) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(1400., 1000.);
    if kind == Kind::Workbook {
        s.click_cell("B2");
        s.type_text("7");
        s.key("enter");
    }
    s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
    s
}

fn records(s: &mut Scenario) -> Vec<PaintRecord> {
    s.update(|_, window, _| {
        window.record_paints();
        window.refresh();
    });
    s.update_without_settle(|_, window, _| window.take_recorded_paints().unwrap_or_default())
}

/// The pixels an inch of the page has on the screen: the page's (the slide's) white sheet against its width; a sheet's, the size its figure is drawn with against its points.
fn inch(s: &mut Scenario, kind: Kind) -> f32 {
    if kind == Kind::Workbook {
        s.click_cell("B2"); // In view, at every zoom.
    }
    let paints = records(s);
    if kind == Kind::Workbook {
        let points = 11.0; // A new workbook's standard font.
        let (cell, zoom) = s.with(|e, _| (e.cell_center(1, 1).expect("B2 is shown"), e.current_zoom()));
        let glyphs: Vec<(f32, f32, f32)> = paints
            .iter()
            .filter_map(|r| match r {
                PaintRecord::Glyph { origin, font_size, .. } => Some((f32::from(origin.x - cell.x), f32::from(origin.y - cell.y), f32::from(*font_size))),
                _ => None,
            })
            .collect();
        let near = glyphs.iter().filter(|(x, y, _)| x.abs() < 45. * zoom && y.abs() < 12. * zoom).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let size = near.unwrap_or_else(|| panic!("the figure of B2 at {cell:?}, zoom {zoom}: {} glyphs, {:?}", glyphs.len(), glyphs.iter().filter(|g| g.0.abs() < 300. && g.1.abs() < 100.).collect::<Vec<_>>())).2;
        return size / points * 72.;
    }
    let (page_w, page_h) = s.with(|e, _| {
        let size = e.presentation().slide_size;
        (size.width as f32 / EMU_PER_INCH as f32, size.height as f32 / EMU_PER_INCH as f32)
    });
    paints
        .iter()
        .filter_map(|r| match r {
            PaintRecord::Quad { bounds, background, .. } if background.as_solid().is_some_and(|c| c.a > 0.99 && c.l > 0.99) => Some((f32::from(bounds.size.width), f32::from(bounds.size.height))),
            _ => None,
        })
        // The page has its own proportions; nothing else white of the window does.
        .filter(|(w, h)| *w > 60. && (w / h - page_w / page_h).abs() < 0.01)
        .map(|(w, _)| w / page_w)
        .fold(0.0, f32::max)
}

/// T01: the page, the cell and the slide at 50, 100 and 200 %.
fn painted_size() {
    let mut wrong = Vec::new();
    for kind in KINDS {
        for zoom in [0.5, 1.0, 2.0] {
            let mut s = at(kind, zoom);
            let got = inch(&mut s, kind);
            let want = WANTED * zoom;
            if (got - want).abs() > want * 0.02 {
                wrong.push(format!("{kind:?} at {:.0} %: an inch is {got:.1} pixels, wanted {want:.1}", zoom * 100.));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T02: the numbers the code has for it are one: the format's, the shell's own scale, and the one every other part starts from.
fn one_number() {
    for kind in KINDS {
        let mut s = at(kind, 1.0);
        assert_eq!(s.with(|e, _| e.px_per_inch_at_100()), WANTED, "{kind:?}");
    }
    let shell = crate::shell::editor::zoom_scale(1.0) * EMU_PER_INCH as f32;
    assert!((shell - WANTED).abs() < 0.01, "zoom_scale: {shell}");
}

/// T03: an arrow key moves a shape by one pixel of the screen (#327): 9 525 EMU at 100 % on Windows, as Office; half and double at 200 and 50 %.
fn arrow_step() {
    let mut wrong = Vec::new();
    for (file, menu) in [("test/editing/pptx-plan.pptx", "pptx.new-slide"), ("test/editing/xlsx-sales.xlsx", "")] {
        for zoom in [0.5, 1.0, 2.0] {
            let mut s = Scenario::open(file);
            s.size(1400., 1000.);
            if !menu.is_empty() {
                s.menu(menu);
            }
            s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.update(|e, _, cx| {
                use ibis_doc_model::{Command, EmuRect, Shape};
                let (at, id, slide) = (e.slide().shapes.len(), e.document.ids().new_shape_id(), e.current_slide);
                let shape = Shape::text_box(id, EmuRect::new(1_000_000, 1_000_000, 900_000, 400_000), "");
                e.run(vec![Command::InsertShape { slide, shapes: vec![(at, shape)] }], cx);
                e.set_selection(vec![id]);
            });
            let left = |s: &mut Scenario| s.with(|e, _| e.slide().shapes.last().expect("the shape").frame.x);
            let before = left(&mut s);
            s.key("right");
            let moved = (left(&mut s) - before) as f32;
            let want = EMU_PER_INCH as f32 / WANTED / zoom;
            if (moved - want).abs() > 2. {
                wrong.push(format!("{file} at {:.0} %: {moved} EMU, wanted {want:.0}", zoom * 100.));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The document and the presentation fitted to the window.
fn fit(kind: Kind) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(1400., 1000.);
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s
}

/// T04: the percent shown for a fitted page says how big it is (Word said 180 % where ibisOffice said 238 %).
fn fitted_percent() {
    for kind in [Kind::Document, Kind::Presentation] {
        let mut s = fit(kind);
        let (painted, percent) = (inch(&mut s, kind), s.with(|e, _| e.current_zoom()));
        let want = painted / WANTED;
        assert!((percent - want).abs() < want * 0.02, "{kind:?}: {percent} shown, {want} painted");
    }
}

/// T05: the zoom a file says is the zoom it opens at, and is not changed by saving it: a percent means the same in Office and here.
fn file_zoom() {
    for kind in KINDS {
        let (from, name) = match kind {
            Kind::Document => ("test/editing/docx-report.docx", "issue431.docx"),
            Kind::Workbook => ("test/editing/xlsx-sales.xlsx", "issue431.xlsx"),
            _ => ("test/editing/pptx-plan.pptx", "issue431.pptx"),
        };
        let mut s = Scenario::open(from);
        s.update(|e, w, cx| e.set_zoom(Some(1.5), w, cx));
        s.save_as(name);
        s.reopen();
        let zoom = s.with(|e, _| e.current_zoom());
        assert!((zoom - 1.5).abs() < 0.011, "{kind:?}: {zoom}");
    }
}

/// T06: a page fitted to the window fills it as before: the base does not change its size, only its percent.
fn fitted() {
    for kind in [Kind::Document, Kind::Presentation] {
        let mut s = fit(kind);
        let painted = inch(&mut s, kind);
        let room = s.with(|e, _| {
            let size = e.presentation().slide_size;
            (size.width as f32 / EMU_PER_INCH as f32, size.height as f32 / EMU_PER_INCH as f32)
        });
        let (w, h) = (painted * room.0, painted * room.1);
        // A document is fitted to the width of the window, a slide to both.
        assert!(w < 1400. && (kind == Kind::Document || h < 1000.) && w > 500., "{kind:?}: {w} x {h} in 1400 x 1000");
    }
}
