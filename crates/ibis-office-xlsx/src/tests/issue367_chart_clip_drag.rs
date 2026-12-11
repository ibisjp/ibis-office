// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #367 (4)(5): a chart selected is what ⌘C, ⌘X and ⌘V take (not the cells under it), and a shape held by the
//! pointer follows it when the sheet scrolls under it (the wheel, the edge). Test design: tasks/doc/test-design/issue-367-rest.md
//! (R4-xx, R5-xx) and issue-367-copy-and-drag.md (T18a ...).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::shape_gesture::ShapeDrag;
use gpui_kit::*;
use ibis_doc_model::{EmuRect, ShapeId, ShapeKind};

fn charts(s: &mut Scenario) -> Vec<(ShapeId, EmuRect)> {
    s.with(|e, _| e.slide().shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Chart(_))).map(|x| (x.id, x.frame)).collect())
}

fn refs(s: &mut Scenario, id: ShapeId) -> String {
    s.with(move |e, _| match &e.slide().shape(id).unwrap().kind {
        ShapeKind::Chart(c) => format!("{:?}", c.cell_refs),
        _ => panic!("not a chart"),
    })
}

/// A scatter chart of B2:C7 of the sales sheet, inserted and selected.
fn chart_sheet() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    let from = s.with(|e, _| e.cell_center(1, 2).unwrap());
    let to = s.with(|e, _| e.cell_center(2, 7).unwrap());
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() }),
    ]);
    s.menu("pptx.insert-chart.scatter");
    s
}

fn selected_chart(s: &mut Scenario) -> ShapeId {
    s.with(|e, _| e.selected_ids().into_iter().find(|id| matches!(e.slide().shape(*id).map(|x| &x.kind), Some(ShapeKind::Chart(_))))).expect("a chart is selected")
}

fn select_shape(s: &mut Scenario, id: ShapeId) {
    s.update(move |e, _, cx| {
        e.set_selection(vec![id]);
        cx.notify();
    });
}

fn cells(s: &mut Scenario) -> Vec<Option<String>> {
    s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (0..12).flat_map(|r| (0..10).map(move |c| (r, c))).map(|(r, c)| sh.cell(r, c).map(|c| c.text.clone())).collect()
    })
}

/// R4-01, R4-02, R4-03, R4-06 (T18a, T19a for the chart): the keys, from a chart selected.
pub(crate) fn copy_and_cut_take_the_chart() {
    let _probe = buttons::Probe::new();
    let mut s = chart_sheet();
    let original = selected_chart(&mut s);
    let n = charts(&mut s).len();
    let before = cells(&mut s);
    s.key("cmd-c");
    // R4-01/R4-02: pasted at the active cell, a chart of the same cells; the cells are not pasted.
    s.click_cell("H20");
    let origin = s.with(|e, _| e.sheet_insertion_origin());
    s.key("cmd-v");
    let after = charts(&mut s);
    assert_eq!(after.len(), n + 1, "copy then paste: a second chart, not the cells");
    let pasted = selected_chart(&mut s);
    assert_ne!(pasted, original);
    let frame = s.with(move |e, _| e.slide().shape(pasted).unwrap().frame);
    assert_eq!((frame.x, frame.y), origin, "the chart is put at the active cell");
    assert_eq!(refs(&mut s, pasted), refs(&mut s, original), "the same cells feed both charts");
    assert!(refs(&mut s, original) != "[]", "the chart reads cells");
    assert_eq!(cells(&mut s), before, "the cells are as they were");
    // R4-03: cut takes the chart away, the paste brings it back; one undo takes the paste away, the next brings the chart back.
    select_shape(&mut s, original);
    s.key("cmd-x");
    assert_eq!(charts(&mut s).len(), n, "cut takes the chart away");
    assert!(s.with(move |e, _| e.slide().shape(original).is_none()));
    s.click_cell("J30");
    s.key("cmd-v");
    assert_eq!(charts(&mut s).len(), n + 1, "and the paste brings it back");
    s.key("cmd-z");
    assert_eq!(charts(&mut s).len(), n, "one undo: the paste is gone");
    s.key("cmd-z");
    assert_eq!(charts(&mut s).len(), n + 1, "the next: the chart cut is back");
    assert!(s.with(move |e, _| e.slide().shape(original).is_some()), "the chart cut is back in its place");
    // R4-06: cells copied after the chart are pasted as cells (the chart kept for the paste ends with the next copy).
    s.click_cell("B2");
    s.key("cmd-c");
    s.click_cell("B40");
    s.key("cmd-v");
    assert_eq!(charts(&mut s).len(), n + 1, "cells copied since: no chart is pasted");
    let b2 = s.shown("B2");
    assert_eq!(s.shown("B40"), b2, "the cell is pasted");
}

/// R4-04, R4-07 (T20a for another sheet, T26a): pasted on another sheet the chart reads the cells of the sheet it was copied from,
/// and it is kept by a save.
pub(crate) fn chart_pasted_on_another_sheet_and_saved() {
    let _probe = buttons::Probe::new();
    let mut s = chart_sheet();
    let original = selected_chart(&mut s);
    let source = refs(&mut s, original);
    s.key("cmd-c");
    s.menu("xlsx.insert-sheet");
    assert!(charts(&mut s).is_empty(), "a new sheet has no chart");
    s.click_cell("B3");
    s.key("cmd-v");
    let pasted = charts(&mut s);
    assert_eq!(pasted.len(), 1, "the chart is pasted on the other sheet");
    assert_eq!(refs(&mut s, pasted[0].0), source, "it reads the cells of the sheet it was copied from");
    let path = s.save_as("issue367-paste.xlsx");
    let opened = s.reopen();
    let saved = opened.slides.iter().map(|sl| sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Chart(_))).count()).collect::<Vec<_>>();
    assert!(saved.iter().filter(|n| **n >= 1).count() >= 2, "both sheets have their chart after the save: {saved:?} ({})", path.display());
}

/// The chart's middle, in window pixels.
fn middle(s: &mut Scenario, id: ShapeId) -> Point<Pixels> {
    s.with(move |e, _| {
        let layout = e.slide_layout().expect("the sheet is laid out");
        let f = e.slide().shape(id).expect("the chart").frame;
        point(layout.origin.x + layout.to_px(f.x + f.width / 2), layout.origin.y + layout.to_px(f.y + f.height / 2))
    })
}

fn hold(s: &mut Scenario, at: Point<Pixels>) {
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), ..Default::default() })]);
}

fn offset_y(s: &mut Scenario) -> Pixels {
    s.with(|e, _| e.workspace_scroll.offset().y)
}

/// The shape drawn during the drag (`gesture_preview`): what the release puts.
fn shown(s: &mut Scenario, id: ShapeId) -> EmuRect {
    s.with(move |e, _| {
        let shape = e.slide().shape(id).unwrap().clone();
        let layout = e.slide_layout().unwrap();
        let Some(crate::shell::editor::Drag::Shape(d)) = e.drag.clone() else { panic!("a shape is held") };
        e.gesture_preview(&d, &shape, &|p| layout.to_emu_len(p), false).0
    })
}

/// R5-02, R5-04 (T29a for the chart): the wheel turned while the chart is held; the release puts it under the pointer, one undo puts it back.
pub(crate) fn a_held_chart_follows_the_wheel() {
    let _probe = buttons::Probe::new();
    let mut s = chart_sheet();
    let id = selected_chart(&mut s);
    let frame = s.with(move |e, _| e.slide().shape(id).unwrap().frame);
    let at = middle(&mut s, id);
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, click_count: 1, ..Default::default() })]);
    let to = point(at.x, at.y + px(40.));
    hold(&mut s, to);
    let y0 = offset_y(&mut s);
    // The wheel, the button still held: the sheet goes up under the pointer.
    s.dispatch(vec![PlatformInput::ScrollWheel(ScrollWheelEvent { position: to, delta: ScrollDelta::Pixels(point(px(0.), px(-200.))), ..Default::default() })]);
    hold(&mut s, to);
    let scrolled = y0 - offset_y(&mut s);
    assert!(scrolled > px(0.), "the wheel scrolls the sheet during the drag");
    let preview = shown(&mut s, id);
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() })]);
    let put = s.with(move |e, _| e.slide().shape(id).unwrap().frame);
    assert_eq!(put, preview, "the release puts the chart where it was drawn");
    let emu = |s: &mut Scenario, d: Pixels| s.with(move |e, _| e.slide_layout().unwrap().to_emu_len(d));
    let expected = frame.y + emu(&mut s, px(40.) + scrolled);
    assert!((put.y - expected).abs() <= emu(&mut s, px(1.)), "under the pointer on the sheet scrolled: {} vs {expected}", put.y);
    assert_eq!(put.x, frame.x);
    s.key("cmd-z");
    assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().frame), frame, "one undo puts it back");
}

/// R5-01, R5-04, R5-05, T35a: held past the bottom edge, the sheet scrolls on the beat the cells' selection uses (`drag_autoscroll_beat`),
/// the chart comes along; the release puts it there and the scrolling stops.
pub(crate) fn a_held_chart_scrolls_at_the_edge() {
    let _probe = buttons::Probe::new();
    let mut s = chart_sheet();
    let id = selected_chart(&mut s);
    let frame = s.with(move |e, _| e.slide().shape(id).unwrap().frame);
    let at = middle(&mut s, id);
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, click_count: 1, ..Default::default() })]);
    let bottom = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("laid out");
        ws.origin.y + ws.size.height - px(crate::sheet_ui::SCROLLBAR_ROOM)
    });
    let to = point(at.x, bottom + px(6.));
    hold(&mut s, to);
    assert!(s.with(|e, _| e.sheet_state().unwrap().drag_scroll.is_some()), "the timer of the cells' drag runs for the chart");
    let y0 = offset_y(&mut s);
    for _ in 0..5 {
        assert!(s.update(|e, _, cx| e.drag_autoscroll_beat(cx)));
    }
    let scrolled = y0 - offset_y(&mut s);
    assert!(scrolled > px(0.), "the sheet scrolls down");
    let preview = shown(&mut s, id);
    let emu = |s: &mut Scenario, d: Pixels| s.with(move |e, _| e.slide_layout().unwrap().to_emu_len(d));
    let expected = frame.y + emu(&mut s, to.y - at.y + scrolled);
    assert!((preview.y - expected).abs() <= emu(&mut s, px(1.)), "the chart stays under the pointer: {} vs {expected}", preview.y);
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() })]);
    assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().frame), preview, "put where it was drawn");
    let y1 = offset_y(&mut s);
    assert!(!s.update(|e, _, cx| e.drag_autoscroll_beat(cx)), "released: the scrolling is over");
    assert_eq!(offset_y(&mut s), y1);
    s.key("cmd-z");
    assert_eq!(s.with(move |e, _| e.slide().shape(id).unwrap().frame), frame, "one undo puts it back");
}

/// R5-05 / T31a: the follow is the shared drag's (`ShapeDrag::following`), so a resize follows the scroll as a move does.
pub(crate) fn a_held_shape_follows_the_scroll() {
    let _probe = buttons::Probe::new();
    let mut s = chart_sheet();
    let (id, frame) = charts(&mut s)[0];
    let at = point(px(300.), px(300.));
    let before = s.with(|e, _| e.workspace_scroll.offset());
    for drag in [ShapeDrag::carry(vec![(id, frame)], at), ShapeDrag::resize(id, ibis_doc_model::ResizeHandle::Bottom, frame, 0, false, at)] {
        let resize = matches!(drag.gesture, crate::shell::shape_gesture::Gesture::Resize { .. });
        s.update(move |e, _, _| e.workspace_scroll.set_offset(before));
        s.update(move |e, _, _| e.drag = Some(crate::shell::editor::Drag::Shape(drag.at_scroll(before))));
        s.update(|e, _, _| {
            if let Some(crate::shell::editor::Drag::Shape(d)) = e.drag.as_mut() {
                d.current = point(px(300.), px(340.));
            }
        });
        let moved_by_pointer = shown(&mut s, id);
        // The sheet goes up by 100 pixels under the held pointer: the chart's edge is 100 pixels further down the sheet.
        s.update(move |e, _, _| e.workspace_scroll.set_offset(point(before.x, before.y - px(100.))));
        let after = shown(&mut s, id);
        let layout_emu = s.with(|e, _| e.slide_layout().unwrap().to_emu_len(px(100.)));
        assert!(layout_emu > 0);
        if resize {
            assert_eq!(after.bottom() - moved_by_pointer.bottom(), layout_emu, "the edge resized follows the content scrolled under the pointer");
            assert_eq!(after.y, moved_by_pointer.y);
        } else {
            assert_eq!(after.y - moved_by_pointer.y, layout_emu, "the chart follows the content scrolled under the pointer");
            assert_eq!(after.x, moved_by_pointer.x);
        }
        s.update(|e, _, _| e.drag = None);
    }
}

/// The menu item `id` of the menu just opened, clicked with the pointer.
fn click_item(s: &mut Scenario, id: &str) {
    let bounds = buttons::bounds(&format!("menu-item-{id}")).unwrap_or_else(|| panic!("{id} is not in the opened menu: {:?}", buttons::all()));
    s.click((f32::from(bounds.center().x), f32::from(bounds.center().y)));
}

fn cell_xy(s: &mut Scenario, column: u32, row: u32) -> (f32, f32) {
    let c = s.with(move |e, _| e.cell_center(column, row).unwrap());
    (f32::from(c.x), f32::from(c.y))
}

/// R4-05: the chart is copied and pasted the same way from every way in: the keys, the menu bar's 編集, the menu of the right button (on the chart, then on
/// the cell) and of the finger held down (the touch screen's right click). Each pastes one chart at the active cell, of the chart's cells, and no cell.
pub(crate) fn every_way_in_copies_the_chart() {
    for way in ["keys", "menu bar", "right button", "long press"] {
        let _probe = buttons::Probe::new();
        let mut s = chart_sheet();
        s.use_test_clock();
        let original = selected_chart(&mut s);
        let n = charts(&mut s).len();
        let before = cells(&mut s);
        let at = middle(&mut s, original);
        let chart_at = (f32::from(at.x), f32::from(at.y));
        match way {
            "keys" => s.key("cmd-c"),
            "menu bar" => s.menu("edit.copy"),
            "right button" => {
                s.right_click(chart_at);
                click_item(&mut s, "edit.copy");
            }
            _ => {
                s.finger_long_press(chart_at, 600);
                click_item(&mut s, "edit.copy");
            }
        }
        s.click_cell("H20");
        let origin = s.with(|e, _| e.sheet_insertion_origin());
        let h20 = cell_xy(&mut s, 7, 19);
        match way {
            "keys" => s.key("cmd-v"),
            "menu bar" => s.menu("edit.paste"),
            "right button" => {
                s.right_click(h20);
                click_item(&mut s, "xlsx.cell-paste");
            }
            _ => {
                s.finger_long_press(h20, 600);
                click_item(&mut s, "xlsx.cell-paste");
            }
        }
        assert_eq!(charts(&mut s).len(), n + 1, "{way}: one chart more");
        let pasted = selected_chart(&mut s);
        assert_ne!(pasted, original, "{way}");
        let frame = s.with(move |e, _| e.slide().shape(pasted).unwrap().frame);
        assert_eq!((frame.x, frame.y), origin, "{way}: at the active cell");
        assert_eq!(refs(&mut s, pasted), refs(&mut s, original), "{way}: the same cells");
        assert_eq!(cells(&mut s), before, "{way}: no cell is pasted");
    }
}

/// R4-07 for another file (T20a, xlsx to xlsx): a chart copied in one workbook and pasted in another is kept by its save, with the values it showed.
pub(crate) fn chart_pasted_in_another_file_and_saved() {
    let mut s = chart_sheet();
    let original = selected_chart(&mut s);
    s.key("cmd-c");
    let values = s.with(move |e, _| match &e.slide().shape(original).unwrap().kind {
        ShapeKind::Chart(c) => c.groups.iter().flat_map(|g| g.series.iter()).map(|x| format!("{:?}", x.values)).collect::<Vec<_>>(),
        _ => unreachable!(),
    });
    let source = refs(&mut s, original);
    // The other workbook in a window of the same app (the clipboard is the app's).
    let other = crate::shell::scenario::fixture("test/editing/dup-row-control.xlsx");
    s.with_app(move |app| crate::shell::app::open_path_in_app(other, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.path.as_ref().is_some_and(|p| p.ends_with("dup-row-control.xlsx"))), "the other workbook's window");
    s.size(1200., 800.);
    let n = charts(&mut s).len();
    s.click_cell("D4");
    s.key("cmd-v");
    let pasted = charts(&mut s);
    assert_eq!(pasted.len(), n + 1, "the chart is pasted in the other file");
    let id = pasted.last().unwrap().0;
    eprintln!("refs in the source {source}, pasted {}", refs(&mut s, id));
    let path = s.save_as("issue367-other-file.xlsx");
    let opened = s.reopen();
    let saved: Vec<Vec<String>> = opened
        .slides
        .iter()
        .flat_map(|sl| sl.shapes.iter())
        .filter_map(|x| match &x.kind {
            ShapeKind::Chart(c) => Some(c.groups.iter().flat_map(|g| g.series.iter()).map(|x| format!("{:?}", x.values)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(saved.len(), n + 1, "the pasted chart is kept by the save ({})", path.display());
    assert!(saved.contains(&values), "with the values it showed: {values:?}, saved {saved:?}");
    // As Excel pastes a chart of another workbook (W4a, 2026-12-05): an external link to the file it came from, with the cells as its cache,
    // and the references `[1]Sheet!…`.
    let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
    let link = package.names().find(|n| n.starts_with("xl/externalLinks/externalLink") && n.ends_with(".xml")).map(str::to_string).expect("an external link");
    let link_xml = String::from_utf8(package.read(&link).unwrap()).unwrap();
    assert!(link_xml.contains("<sheetDataSet>") && link_xml.contains("<cell "), "the link caches the cells: {link_xml}");
    let linked = package.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(|n| String::from_utf8(package.read(n).unwrap()).unwrap()).any(|x| x.contains("<c:f>[") || x.contains("<c:f>'["));
    assert!(linked, "a chart refers to the other workbook (`[n]Sheet!`)");
    // T20a, to the other screens: a presentation's slide and a document's text (the clipboard still holds the chart).
    for (file, name) in [("test/editing/k0066-emoji.pptx", "issue367-other-file.pptx"), ("test/editing/autospace-letters.docx", "issue367-other-file.docx")] {
        let other = crate::shell::scenario::fixture(file);
        let stem = other.file_name().unwrap().to_owned();
        s.with_app(move |app| crate::shell::app::open_path_in_app(other, app));
        s.settle();
        assert!(s.use_window_showing(move |e| e.path.as_ref().is_some_and(|p| p.file_name() == Some(stem.as_os_str()))), "{file}'s window");
        // The charts of the slides and of the document's text (a chart's debug text: `kind: Chart(`), and that text.
        let count = |p: &ibis_doc_model::Presentation| -> (usize, String) {
            // A document's model holds a shape in more than one place (its anchor, its layout): the charts' distinct ids.
            let text = format!("{:?}{:?}", p.slides, p.flow);
            let ids: std::collections::HashSet<&str> = text
                .split("Shape { id: ShapeId(")
                .skip(1)
                .filter(|part| part.split("Shape { id:").next().is_some_and(|own| own.contains("kind: Chart(")))
                .filter_map(|part| part.split(')').next())
                .collect();
            (ids.len(), text)
        };
        let before = s.with(move |e, _| count(e.presentation()).0);
        s.key("cmd-v");
        s.settle();
        let after = s.with(move |e, _| count(e.presentation()).0);
        assert_eq!(after, before + 1, "{file}: the chart is pasted");
        let path = s.save_as(name);
        let opened = s.reopen();
        let (saved, text) = count(&opened);
        assert_eq!(saved, before + 1, "{file}: the pasted chart is kept by the save ({})", path.display());
        assert!(values.iter().all(|v| text.contains(v.as_str())), "{file}: with the values it showed: {values:?}");
        // As PowerPoint and Word paste a chart of Excel with Ctrl+V (W4a, Microsoft 365 on Windows, 2026-12-05): linked to the workbook's file
        // (an external `oleObject` relationship of the chart) and named by its `externalData`.
        let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
        let folder = if name.ends_with(".pptx") { "ppt" } else { "word" };
        let chart_parts: Vec<String> = package.names().filter(|n| n.starts_with(&format!("{folder}/charts/chart")) && n.ends_with(".xml")).map(str::to_string).collect();
        let linked = chart_parts.iter().any(|c| {
            let xml = String::from_utf8(package.read(c).unwrap()).unwrap();
            xml.contains("externalData") && package.relationships(c).unwrap().iter().any(|r| r.external && r.kind.ends_with("/oleObject") && r.target.starts_with("file:///") && r.target.ends_with(".xlsx"))
        });
        assert!(linked, "{file}: the chart links to the workbook's file (oleObject, externalData)");
    }
}

