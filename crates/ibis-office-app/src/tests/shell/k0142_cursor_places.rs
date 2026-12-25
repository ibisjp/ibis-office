// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 (design: `tasks/doc/test-design/K0142-cursor.md`; the numbers are that document's): the cursor over the text, the cells and the slide is
//! Office's, place by place, on the three screens. The answers are Windows' Microsoft 365, measured (T27,
//! `test/fixtures/office-truth/2026-12-07-K0142-windows-cursor-places.tsv`); each row names the place (`CursorPlace`) the screen must answer
//! and, where Office shows a system cursor, that cursor. Every wrong row is collected and shown at once.

use super::Scenario;
#[allow(unused_imports)]
use crate::docx::ext::*;
use crate::shell::cursor_place::CursorPlace;
use crate::xlsx::scenarios::SheetSteps;
use crate::xlsx::ext::*;
use gpui_kit::CursorStyle;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0142_t28_document_cursor_table_matches_word", t28_document),
        ("shell::k0142_t29_sheet_cursor_table_matches_excel", t29_sheet),
        ("shell::k0142_t30_slide_cursor_table_matches_powerpoint", t30_slide),
        ("shell::k0142_t31_the_cursor_is_the_same_from_every_entry", t31_entries),
        ("shell::k0142_t32_a_drag_keeps_the_cursor_it_started_with", t32_drag_keeps),
        ("shell::k0142_t36_points_for_the_real_window", t36_points),
        ("shell::k0142_crop_handles_show_the_window_resize_cursor", crop_handles),
        ("shell::k0142_t37_zoom_and_width_do_not_change_the_cursor", t37_zoom),
        ("shell::k0142_t40_the_cursor_changes_at_a_shape_s_edge", t40_shape_edge),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The cursor the window asks for with the mouse at `at` (the paint after the move decides it), coming from `from` first (a place of
/// another cursor: what was shown before must not stay).
fn cursor_from(s: &mut Scenario, from: (f32, f32), at: (f32, f32)) -> CursorStyle {
    s.hover(from);
    s.settle();
    s.hover(at);
    s.settle();
    s.hover(at);
    s.settle();
    s.update(|_, w, _| w.requested_cursor_style())
}

fn cursor_at(s: &mut Scenario, at: (f32, f32)) -> CursorStyle {
    s.hover(at);
    s.settle();
    s.hover(at);
    s.settle();
    s.update(|_, w, _| w.requested_cursor_style())
}

/// One row of 3 節: the design's number, the state, what the point is, and the place Office's cursor there is (T27).
struct Row {
    id: &'static str,
    state: &'static str,
    what: String,
    at: (f32, f32),
    want: CursorPlace,
}

/// Checks the rows (each from a neutral point first) and collects what is wrong.
fn check(s: &mut Scenario, rows: &[Row], from: (f32, f32), wrong: &mut Vec<String>) {
    for r in rows {
        let got = cursor_from(s, from, r.at);
        if got != r.want.cursor() {
            wrong.push(format!("{} {} {} at ({:.0}, {:.0}): {:?}, Office's is {:?} ({:?})", r.id, r.state, r.what, r.at.0, r.at.1, got, r.want, r.want.cursor()));
        }
    }
}

fn row(id: &'static str, state: &'static str, what: &str, at: (f32, f32), want: CursorPlace) -> Row {
    Row { id, state, what: what.to_string(), at, want }
}

// ---- The document (3.1) ----

/// A point of the text of paragraph `para` at character `offset` (the middle of its line), in window pixels.
fn doc_text_point(s: &mut Scenario, para: u32, offset: usize) -> Option<(f32, f32)> {
    s.update(|e, _, _| {
        let lines = e.flow_lines();
        let (page, x, y, h) = e.caret_box(&lines, ibis_doc_model::FlowPos::new(para, offset))?;
        let (o, k) = e.page_origin(page)?;
        Some((f32::from(o.x) + x * k + 2.0, f32::from(o.y) + (y + h / 2.0) * k))
    })
}

/// The first paragraph whose first line holds at least `n` characters (their caret boxes on one line, apart).
fn doc_paragraph_with_text(s: &mut Scenario, n: usize) -> u32 {
    s.with(move |e, _| {
        let lines = e.flow_lines();
        (0..60u32)
            .find(|&p| {
                let a = e.caret_box(&lines, ibis_doc_model::FlowPos::new(p, 0));
                let b = e.caret_box(&lines, ibis_doc_model::FlowPos::new(p, n));
                matches!((a, b), (Some(a), Some(b)) if a.0 == b.0 && a.2 == b.2 && b.1 - a.1 > 20.0)
            })
            .unwrap_or(0)
    })
}

fn document_rows(s: &mut Scenario) -> (Vec<Row>, (f32, f32)) {
    let mut rows = Vec::new();
    let (o, k) = s.with(|e, _| e.page_origin(0)).expect("the first page");
    let (ox, oy) = (f32::from(o.x), f32::from(o.y));
    let para = doc_paragraph_with_text(s, 12);
    let text = doc_text_point(s, para, 3).expect("the text's place");
    let line_left = doc_text_point(s, para, 0).expect("the line's start").0 - 2.0;
    rows.push(row("W01", "N", "the body's text", text, CursorPlace::Text));
    // The line's end: the last caret place on the same line as the text.
    let end = (0..400).filter_map(|i| doc_text_point(s, para, i)).take_while(|p| (p.1 - text.1).abs() < 1.0).map(|p| p.0).fold(text.0, f32::max);
    rows.push(row("W02", "N", "right of the line's end", (end + 40.0, text.1), CursorPlace::Text));
    rows.push(row("W03", "N", "the left margin, 30 px from the text", (line_left - 30.0, text.1), CursorPlace::Plain));
    rows.push(row("W04", "N", "the top margin", (text.0, oy + 12.0 * k), CursorPlace::Text));
    rows.push(row("W07", "N", "outside the page", (ox - 30.0, text.1), CursorPlace::Plain));
    (rows, text)
}

/// The document's table (its first page of it), brought into the window: the rows of a cell's text and of its borders, and a point outside the page level with them. (Where the lines are higher, as with
/// macOS's typefaces, the table is below the window as the file is opened: the places of `document_rows` are asked for before this, which scrolls.)
fn table_rows(s: &mut Scenario) -> (Vec<Row>, (f32, f32)) {
    let cells = s.with(|e, _| e.flow_cells().to_vec());
    let (page, table) = cells.first().map(|c| (c.page, c.table)).expect("the document has a table");
    let cell = |row: u32, col: u32| cells.iter().find(|c| c.page == page && c.table == table && c.row == row && c.col == col).unwrap_or_else(|| panic!("the table's cell {row}, {col}"));
    let (c11, c12, c21) = (cell(0, 0), cell(0, 1), cell(1, 0));
    let (top, height) = (c11.y, c21.y + c21.h - c11.y);
    s.update(move |e, _, cx| e.scroll_into_view(page, top, height, cx));
    s.settle();
    let (o, k) = s.with(move |e, _| e.page_origin(page)).expect("the table's page");
    let p = |x: f32, y: f32| (f32::from(o.x) + x * k, f32::from(o.y) + y * k);
    let rows = vec![
        row("W09", "N", "a cell's text", p(c12.x + 8.0, c12.y + c12.h / 2.0), CursorPlace::Text),
        row("W13", "N", "the column border", p(c12.x, c11.y + c11.h / 2.0), CursorPlace::ColumnBorder),
        row("W14", "N", "the row border", p(c11.x + c11.w / 2.0, c21.y), CursorPlace::RowBorder),
    ];
    let height = s.update(|_, w, _| f32::from(w.viewport_size().height));
    assert!(rows.iter().all(|r| r.at.1 > 0.0 && r.at.1 < height), "the table is in the window of {height}: {:?}", rows.iter().map(|r| r.at).collect::<Vec<_>>());
    let beside = (f32::from(o.x) - 60.0, rows[0].at.1);
    (rows, beside)
}

/// T28: 3.1 on the document screen (docx-report.docx: a body, a table): the body's text and the margins, the page's outside, a cell's text, a table's borders;
/// the selection's text (W08), the insert mode over the text (W22).
fn t28_document() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200.0, 900.0);
    s.settle();
    let mut wrong = Vec::new();
    let (rows, text) = document_rows(&mut s);
    let (o, _) = s.with(|e, _| e.page_origin(0)).expect("the first page");
    let neutral = (f32::from(o.x) - 60.0, text.1);
    check(&mut s, &rows, neutral, &mut wrong);
    // W22: the insert mode over the text.
    s.menu("shape.rect");
    s.settle();
    check(&mut s, &[row("W22", "I", "the insert mode over the text", text, CursorPlace::Insert)], neutral, &mut wrong);
    s.key("escape");
    s.settle();
    let (rows, beside) = table_rows(&mut s);
    check(&mut s, &rows, beside, &mut wrong);
    assert!(wrong.is_empty(), "the document's cursors are not Word's (T27): {wrong:#?}");
}

// ---- The sheet (3.2) ----

fn sheet_point(s: &mut Scenario, column: u32, row: u32) -> (f32, f32) {
    let p = s.with(move |e, _| e.cell_center(column, row)).expect("the cell's place");
    (f32::from(p.x), f32::from(p.y))
}

/// T29: 3.2 on the sheet screen: the cells, the headings and their borders, the cell being edited, the fill handle, the insert mode.
fn t29_sheet() {
    let mut s = Scenario::start_view();
    s.size(1200.0, 900.0);
    s.update(|e, w, cx| e.new_file(Kind::Workbook, w, cx));
    s.settle();
    s.click_cell("B2");
    s.enter("text", "enter");
    s.click_cell("A1");
    s.settle();
    let mut wrong = Vec::new();
    let b2 = sheet_point(&mut s, 1, 1);
    let c5 = sheet_point(&mut s, 2, 4);
    let neutral = sheet_point(&mut s, 6, 12);
    let col_c = s.header("C");
    let row_4 = s.header("4");
    let col_line = s.header_line("B");
    let row_line = s.header_line("3");
    let mut rows = vec![
        row("X01", "N", "an empty cell", c5, CursorPlace::Cell),
        row("X01", "N", "a cell with a value", b2, CursorPlace::Cell),
        row("X07", "N", "a column's heading", col_c, CursorPlace::ColumnHeading),
        row("X08", "N", "a row's heading", row_4, CursorPlace::RowHeading),
        row("X09", "N", "a column heading's border", col_line, CursorPlace::ColumnBorder),
        row("X10", "N", "a row heading's border", row_line, CursorPlace::RowBorder),
    ];
    let corner = s.header_corner();
    rows.push(row("X12", "N", "the corner", corner, CursorPlace::Cell));
    check(&mut s, &rows, neutral, &mut wrong);
    // X02, X03: a cell being edited, another cell then.
    s.click_cell("B2");
    s.key("f2");
    s.settle();
    check(&mut s, &[row("X02", "E", "the cell being edited", b2, CursorPlace::Text), row("X03", "E", "another cell while editing", c5, CursorPlace::Cell)], neutral, &mut wrong);
    s.key("escape");
    s.settle();
    // X22: the insert mode over a cell.
    s.menu("shape.rect");
    s.settle();
    check(&mut s, &[row("X22", "I", "the insert mode over a cell", c5, CursorPlace::Insert)], neutral, &mut wrong);
    s.key("escape");
    s.settle();
    assert!(wrong.is_empty(), "the sheet's cursors are not Excel's (T27): {wrong:#?}");
}

// ---- The slide (3.3) ----

/// The middle of the slide's shape `index` on the screen.
fn slide_shape_point(s: &mut Scenario, index: usize) -> Option<(f32, f32)> {
    s.with(move |e, _| {
        let l = e.slide_layout()?;
        let f = e.slide().shapes.get(index)?.frame;
        Some((f32::from(l.origin.x + l.to_px(f.x + f.width / 2)), f32::from(l.origin.y + l.to_px(f.y + f.height / 2))))
    })
}

/// T30: 3.3 on the slide screen (pptx-plan.pptx): the placeholder's text (not selected), the slide where there is no text, outside the slide, the insert mode.
fn t30_slide() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200.0, 900.0);
    s.settle();
    let mut wrong = Vec::new();
    let title = slide_shape_point(&mut s, 0).expect("the title");
    let (left, top, bottom) = s.with(|e, _| {
        let l = e.slide_layout().unwrap();
        let h = e.presentation().slide_size.height;
        (f32::from(l.origin.x), f32::from(l.origin.y), f32::from(l.origin.y + l.to_px(h)))
    });
    // Outside the slide: halfway between the pane's left edge and the slide's.
    let pane_left = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().origin.x));
    let neutral = ((pane_left + left) / 2.0, (top + bottom) / 2.0);
    let rows = vec![
        row("P01", "N", "a placeholder's text", title, CursorPlace::Text),
        row("P03", "N", "the slide where there is no text", (left + 12.0, bottom - 12.0), CursorPlace::Plain),
        row("P04", "N", "outside the slide", neutral, CursorPlace::Plain),
    ];
    check(&mut s, &rows, neutral, &mut wrong);
    s.menu("shape.rect");
    s.settle();
    check(&mut s, &[row("P14", "I", "the insert mode over the text", title, CursorPlace::Insert)], neutral, &mut wrong);
    s.key("escape");
    s.settle();
    assert!(wrong.is_empty(), "the slide's cursors are not PowerPoint's (T27): {wrong:#?}");
}

/// T31: the entries. The same place shows the same cursor (1) moved there, (2) from a place of another cursor; the document's text after typing and Esc.
fn t31_entries() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200.0, 900.0);
    s.settle();
    let (rows, text) = document_rows(&mut s);
    let mut wrong = Vec::new();
    let entries = |s: &mut Scenario, rows: &[Row], other: (f32, f32), wrong: &mut Vec<String>| {
        for r in rows {
            for from in [other, (r.at.0 + 1.0, r.at.1)] {
                let got = cursor_from(s, from, r.at);
                if got != r.want.cursor() {
                    wrong.push(format!("{} {} from ({:.0}, {:.0}): {:?}", r.id, r.what, from.0, from.1, got));
                }
            }
        }
    };
    entries(&mut s, &rows, text, &mut wrong);
    s.click(text);
    s.type_text("a");
    s.key("escape");
    s.settle();
    if cursor_at(&mut s, text) != CursorPlace::Text.cursor() {
        wrong.push("W01 after typing and Esc: not the I beam".to_string());
    }
    // The table's places, from a cell's text (another cursor than the borders') and from outside the page (another than the text's).
    let (rows, beside) = table_rows(&mut s);
    let cell_text = rows[0].at;
    entries(&mut s, &rows[..1], beside, &mut wrong);
    entries(&mut s, &rows[1..], cell_text, &mut wrong);
    assert!(wrong.is_empty(), "the cursor depends on the way in: {wrong:#?}");
}

/// T37: the zoom and the window's width do not change the kind of the cursor (the document's W01 W13, the sheet's X01 X07 X09 by their places).
fn t37_zoom() {
    let mut wrong = Vec::new();
    for (zoom, width) in [(50.0, 800.0), (100.0, 1600.0), (200.0, 1600.0)] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(width, 900.0);
        s.update(move |e, w, cx| e.set_zoom(Some(zoom / 100.0), w, cx));
        s.settle();
        let (rows, text) = document_rows(&mut s);
        let (o, _) = s.with(|e, _| e.page_origin(0)).expect("the first page");
        let mut here = Vec::new();
        check(&mut s, &rows.into_iter().filter(|r| r.id == "W01").collect::<Vec<_>>(), (f32::from(o.x) - 40.0, text.1), &mut here);
        let (rows, beside) = table_rows(&mut s);
        check(&mut s, &rows.into_iter().filter(|r| r.id == "W13").collect::<Vec<_>>(), beside, &mut here);
        wrong.extend(here.into_iter().map(|w| format!("{zoom}% {width}px: {w}")));
    }
    assert!(wrong.is_empty(), "the zoom or the width changes the cursor: {wrong:#?}");
}

/// T40: at a shape's edge. Outside it (8 px) the place of the page beneath (the document's text, the sheet's cell, the slide where there is no text), inside its frame the move cursor (T26).
fn t40_shape_edge() {
    let mut wrong = Vec::new();
    for (name, kind, outside) in [("document", Kind::Document, CursorPlace::Text), ("sheet", Kind::Workbook, CursorPlace::Cell), ("slide", Kind::Presentation, CursorPlace::Plain)] {
        // The rectangle of the shape tests (200 x 100 px, its text "ab" typed), nothing selected.
        let (mut s, (x, y, w, h)) = super::k0142_gestures::cursor_shape(kind);
        super::k0142_gestures::deselect(&mut s);
        let away = (x + w / 2.0, y + h + 200.0);
        let beside = (x + w + 8.0, y + h / 2.0);
        // (On the slide, a placeholder of the new slide may lie there: its text is PowerPoint's I beam, P01 P02.)
        let outside = if kind == Kind::Presentation && over_text_shape(&mut s, beside) { CursorPlace::Text } else { outside };
        let rows = [
            row("T40", "N", &format!("{name}: 8 px right of the shape"), beside, outside),
            row("T40", "N", &format!("{name}: on the shape's frame"), (x, y + h / 4.0), CursorPlace::Move),
        ];
        check(&mut s, &rows, away, &mut wrong);
    }
    assert!(wrong.is_empty(), "the cursor at a shape's edge: {wrong:#?}");
}

/// Whether `at` is over a shape of the slide that holds text (a placeholder, a text box).
fn over_text_shape(s: &mut Scenario, at: (f32, f32)) -> bool {
    s.with(move |e, _| {
        let Some(l) = e.slide_layout() else { return false };
        e.slide().shapes.iter().any(|sh| {
            let f = sh.frame;
            let (x0, y0) = (f32::from(l.origin.x + l.to_px(f.x)), f32::from(l.origin.y + l.to_px(f.y)));
            let (x1, y1) = (f32::from(l.origin.x + l.to_px(f.x + f.width)), f32::from(l.origin.y + l.to_px(f.y + f.height)));
            sh.text_body().is_some() && at.0 > x0 + 4.0 && at.0 < x1 - 4.0 && at.1 > y0 + 4.0 && at.1 < y1 - 4.0
        })
    })
}

// ---- T32: a drag keeps the cursor it started with ----

/// The cursor while the left button, pressed at `path[0]`, is held and the mouse has gone through the rest of `path` (not let go).
fn cursor_while_dragging(s: &mut Scenario, path: &[(f32, f32)]) -> CursorStyle {
    use gpui_kit::{point, px, MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput};
    let at = |(x, y): (f32, f32)| point(px(x), px(y));
    // The place's cursor shown first (the frame after the move asks for it), as a hand rests before it presses.
    cursor_at(s, path[0]);
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: at(path[0]), ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(path[0]), click_count: 1, ..Default::default() }),
    ]);
    s.settle();
    for &p in &path[1..] {
        s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at(p), pressed_button: Some(MouseButton::Left), ..Default::default() })]);
        s.settle();
    }
    // Once more at the last point: the frame after the move asks for the cursor.
    let last = *path.last().expect("a path");
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at(last), pressed_button: Some(MouseButton::Left), ..Default::default() })]);
    s.settle();
    s.update(|_, w, _| w.requested_cursor_style())
}

/// The button let go at `at`.
fn let_go(s: &mut Scenario, at: (f32, f32)) {
    use gpui_kit::{point, px, MouseButton, MouseUpEvent, PlatformInput};
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(px(at.0), px(at.1)), click_count: 1, ..Default::default() })]);
    s.settle();
}

/// One drag of T32: pressed at `path[0]` (the place `want`), through the rest of the path; then let go, and where `after` is given the
/// cursor at the last point is that place's again. Undone afterwards (`undo`) when the drag changed the document.
fn check_drag(s: &mut Scenario, id: &str, what: &str, path: &[(f32, f32)], want: CursorPlace, after: Option<CursorPlace>, undo: bool, wrong: &mut Vec<String>) {
    let got = cursor_while_dragging(s, path);
    if got != want.cursor() {
        wrong.push(format!("{id} D {what}: {got:?} while dragging, the press's place is {want:?} ({:?})", want.cursor()));
    }
    let last = *path.last().unwrap();
    let_go(s, last);
    if let Some(after) = after {
        let got = cursor_at(s, last);
        if got != after.cursor() {
            wrong.push(format!("{id} D {what}: {got:?} after letting go, the place's is {after:?} ({:?})", after.cursor()));
        }
    }
    if undo {
        s.key("cmd-z");
        s.settle();
    }
}

/// T32 (C4): the cursor of the place pressed stays while the button is down, wherever the mouse goes (out of the window and back too),
/// and the place's cursor comes back when it is let go. The drag's own cursor (a sheet's cells moved, the fill handle) stays the drag's.
fn t32_drag_keeps() {
    let mut wrong = Vec::new();
    // The document.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200.0, 900.0);
        s.settle();
        let para = doc_paragraph_with_text(&mut s, 12);
        let text = doc_text_point(&mut s, para, 3).expect("the text's place");
        let bar = (doc_text_point(&mut s, para, 0).unwrap().0 - 32.0, text.1);
        check_drag(&mut s, "W03", "the selection bar dragged over the text", &[bar, (text.0, text.1 + 4.0), text], CursorPlace::SelectionBar, Some(CursorPlace::Text), false, &mut wrong);
        check_drag(&mut s, "W01", "the text dragged into the left margin", &[text, (text.0 - 10.0, text.1), bar], CursorPlace::Text, Some(CursorPlace::SelectionBar), false, &mut wrong);
        check_drag(&mut s, "W01", "the text dragged out of the window and back", &[text, (-20.0, text.1), (text.0 - 10.0, -20.0), bar], CursorPlace::Text, None, false, &mut wrong);
        let (rows, _) = table_rows(&mut s);
        let (col, row_line) = (rows[1].at, rows[2].at);
        check_drag(&mut s, "W13", "a table's column border dragged", &[col, (col.0 + 6.0, col.1), (col.0 + 30.0, col.1 + 40.0)], CursorPlace::ColumnBorder, None, true, &mut wrong);
        check_drag(&mut s, "W14", "a table's row border dragged", &[row_line, (row_line.0, row_line.1 + 6.0), (row_line.0 + 40.0, row_line.1 + 20.0)], CursorPlace::RowBorder, None, true, &mut wrong);
    }
    // The sheet.
    {
        let mut s = Scenario::start_view();
        s.size(1200.0, 900.0);
        s.update(|e, w, cx| e.new_file(Kind::Workbook, w, cx));
        s.settle();
        s.click_cell("B2");
        s.enter("text", "enter");
        s.click_cell("A1");
        s.settle();
        let col_c = s.header("C");
        let row_4 = s.header("4");
        let c5 = sheet_point(&mut s, 2, 4);
        let col_line = s.header_line("B");
        let row_line = s.header_line("3");
        check_drag(&mut s, "X07", "a column's heading dragged into the cells", &[col_c, (col_c.0 + 20.0, col_c.1), c5], CursorPlace::ColumnHeading, Some(CursorPlace::Cell), false, &mut wrong);
        check_drag(&mut s, "X08", "a row's heading dragged into the cells", &[row_4, (row_4.0, row_4.1 + 20.0), c5], CursorPlace::RowHeading, Some(CursorPlace::Cell), false, &mut wrong);
        check_drag(&mut s, "X01", "cells dragged over the headings", &[c5, (c5.0 + 30.0, c5.1), col_c], CursorPlace::Cell, None, false, &mut wrong);
        check_drag(&mut s, "X09", "a column heading's border dragged", &[col_line, (col_line.0 + 6.0, col_line.1), (col_line.0 + 25.0, col_line.1 + 60.0)], CursorPlace::ColumnBorder, None, true, &mut wrong);
        check_drag(&mut s, "X10", "a row heading's border dragged", &[row_line, (row_line.0, row_line.1 + 6.0), (row_line.0 + 60.0, row_line.1 + 15.0)], CursorPlace::RowBorder, None, true, &mut wrong);
        // X14: the fill handle of B2, dragged over the headings: the fill's cross.
        s.click_cell("B2");
        s.settle();
        let corner = s.with(|e, _| e.cell_corner(1, 1)).expect("B2's corner");
        let handle = (f32::from(corner.x) - 1.0, f32::from(corner.y) - 1.0);
        check_drag(&mut s, "X14", "the fill handle dragged", &[handle, (handle.0, handle.1 + 10.0), (handle.0, handle.1 + 40.0)], CursorPlace::FillHandle, None, true, &mut wrong);
        // X13: the selection's frame (B2's left edge) dragged: the cells are moved, the drag's own cursor.
        s.click_cell("B2");
        s.settle();
        let left = s.with(|e, _| e.cell_corner(0, 1)).expect("A2's corner");
        let b2 = sheet_point(&mut s, 1, 1);
        let edge = (f32::from(left.x) + 1.0, b2.1);
        let frame = cursor_at(&mut s, edge);
        if frame != CursorPlace::CellsFrame.cursor() {
            wrong.push(format!("X13 N the selection's frame at ({:.0}, {:.0}): {frame:?}, not {:?}", edge.0, edge.1, CursorPlace::CellsFrame.cursor()));
        } else {
            check_drag(&mut s, "X13", "the selection's frame dragged", &[edge, (edge.0, edge.1 + 10.0), (edge.0 + 20.0, edge.1 + 60.0)], CursorPlace::CellsMoving, None, true, &mut wrong);
        }
    }
    // The slide: a shape's corner handle dragged towards its middle keeps the sizing arrows.
    {
        let (mut s, (x, y, w, h)) = super::k0142_gestures::cursor_shape(Kind::Presentation);
        if !s.with(|e, _| e.any_shape_selected()) {
            s.click((x + w / 2.0, y));
            s.settle();
        }
        let handle = (x + w, y + h);
        check_drag(&mut s, "P09", "a shape's corner handle dragged in", &[handle, (handle.0 - 10.0, handle.1 - 10.0), (x + w / 2.0, y + h / 2.0)], CursorPlace::Size(crate::shell::cursor_place::Sizing::UpLeftDownRight), None, true, &mut wrong);
    }
    assert!(wrong.is_empty(), "a drag does not keep its cursor (T32): {wrong:#?}");
}

// ---- T36: the points for the real window ----

/// T36 (C1, C3): the places of T28-T30 on a window of 1280 x 800 (the client area of the 1296 x 808 window `ibis-drive.ps1` opens),
/// with the cursor each must show, for `scripts/win-screen/k0142-cursor-places.ps1`, which moves the real mouse there and reads
/// `GetCursorInfo`. Writes `target/k0142-cursor/points.tsv` (screen, file, id, state, what, x, y, the cursor).
fn t36_points() {
    let mut out = vec!["screen\tfile\tid\tstate\twhat\tx\ty\tcursor".to_string()];
    let mut put = |screen: &str, file: &str, rows: &[Row]| {
        for r in rows {
            out.push(format!("{screen}\t{file}\t{}\t{}\t{}\t{:.0}\t{:.0}\t{:?}", r.id, r.state, r.what, r.at.0, r.at.1, r.want.cursor()));
        }
    };
    let (w, h) = (1280.0, 800.0);
    let doc = "test/editing/docx-report.docx";
    let mut s = Scenario::open(doc);
    s.size(w, h);
    s.settle();
    let (rows, _) = document_rows(&mut s);
    put("docx", doc, &rows);
    drop(s);
    let book = "test/editing/xlsx-sales.xlsx";
    let mut s = Scenario::open(book);
    s.size(w, h);
    s.settle();
    let rows = vec![
        row("X01", "N", "a cell", sheet_point(&mut s, 2, 6), CursorPlace::Cell),
        row("X07", "N", "a column's heading", s.header("C"), CursorPlace::ColumnHeading),
        row("X08", "N", "a row's heading", s.header("7"), CursorPlace::RowHeading),
        row("X09", "N", "a column heading's border", s.header_line("B"), CursorPlace::ColumnBorder),
        row("X10", "N", "a row heading's border", s.header_line("6"), CursorPlace::RowBorder),
        row("X12", "N", "the corner", s.header_corner(), CursorPlace::Cell),
    ];
    put("xlsx", book, &rows);
    drop(s);
    let deck = "test/editing/pptx-plan.pptx";
    let mut s = Scenario::open(deck);
    s.size(w, h);
    s.settle();
    let title = slide_shape_point(&mut s, 0).expect("the title");
    let (left, bottom) = s.with(|e, _| {
        let l = e.slide_layout().unwrap();
        (f32::from(l.origin.x), f32::from(l.origin.y + l.to_px(e.presentation().slide_size.height)))
    });
    let rows = vec![row("P01", "N", "a placeholder's text", title, CursorPlace::Text), row("P03", "N", "the slide where there is no text", (left + 12.0, bottom - 12.0), CursorPlace::Plain)];
    put("pptx", deck, &rows);
    assert!(out.len() > 12, "the places of the three screens: {out:#?}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("target").join("k0142-cursor");
    std::fs::create_dir_all(&dir).expect("target/k0142-cursor");
    std::fs::write(dir.join("points.tsv"), out.join("\n") + "\n").expect("points.tsv");
}

// ---- The crop's handles: the cursor of resizing a window (the user, 12-07) ----

/// The user (12-07): "トリミングはウィンドウのリサイズのときのマウスがよい". The eight handles of a picture's crop (the overlay all three screens
/// draw, `crop_mode::crop_overlay`) show the OS's window-resize cursors (`CursorPlace::CropSize`: left-right, up-down and the two
/// diagonals), also while one is dragged (T32); the picture inside the crop stays `CropPan` (the user is asked).
fn crop_handles() {
    use ibis_doc_model::ResizeHandle;
    let png = {
        let image = image::RgbaImage::from_fn(120, 60, |x, _| if x < 60 { image::Rgba([220, 40, 40, 255]) } else { image::Rgba([40, 40, 220, 255]) });
        let mut out = std::io::Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let mut s = Scenario::start_view();
    s.size(1200.0, 900.0);
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    s.update(move |e, _, cx| {
        e.insert_picture("k0142-crop.png", png.clone(), cx).expect("the picture goes in");
    });
    s.update(|e, w, cx| e.begin_crop_mode(w, cx));
    s.settle();
    let at = |s: &mut Scenario, handle: Option<ResizeHandle>| {
        s.with(move |e, _| {
            let l = e.slide_layout().expect("laid out");
            let k = e.crop_mode_kept().expect("crop mode");
            let (ax, ay) = handle.map_or((1, 1), |h| h.anchor());
            let x = k.x + k.width * ax as i64 / 2;
            let y = k.y + k.height * ay as i64 / 2;
            // Just inside the handle, towards the picture's middle.
            let (dx, dy) = ((1.0 - ax as f32) * 2.0, (1.0 - ay as f32) * 2.0);
            (f32::from(l.origin.x + l.to_px(x)) + dx, f32::from(l.origin.y + l.to_px(y)) + dy)
        })
    };
    let mut wrong = Vec::new();
    let window_resize = |h: ResizeHandle| match h {
        ResizeHandle::Left | ResizeHandle::Right => CursorStyle::ResizeLeftRight,
        ResizeHandle::Top | ResizeHandle::Bottom => CursorStyle::ResizeUpDown,
        ResizeHandle::TopLeft | ResizeHandle::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    };
    for h in ResizeHandle::ALL {
        let p = at(&mut s, Some(h));
        let got = cursor_at(&mut s, p);
        if got != window_resize(h) {
            wrong.push(format!("the crop's {h:?} handle at ({:.0}, {:.0}): {got:?}, the window's resize cursor is {:?}", p.0, p.1, window_resize(h)));
        }
    }
    let middle = at(&mut s, None);
    let got = cursor_at(&mut s, middle);
    if got != CursorPlace::CropPan.cursor() {
        wrong.push(format!("the picture inside the crop: {got:?}, not CropPan's {:?}", CursorPlace::CropPan.cursor()));
    }
    // A corner handle dragged towards the middle keeps its cursor.
    let corner = at(&mut s, Some(ResizeHandle::BottomRight));
    let got = cursor_while_dragging(&mut s, &[corner, (corner.0 - 8.0, corner.1 - 8.0), (corner.0 - 30.0, corner.1 - 20.0)]);
    if got != CursorStyle::ResizeUpLeftDownRight {
        wrong.push(format!("the crop's corner handle while dragged: {got:?}"));
    }
    let_go(&mut s, (corner.0 - 30.0, corner.1 - 20.0));
    s.key("escape");
    s.settle();
    assert!(wrong.is_empty(), "the crop's handles do not show the window's resize cursor: {wrong:#?}");
}
