// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #440: the current sheet's tab is brought into view however the sheet became the current one. #441: a drag that began in the frozen rows or columns and
//! went past the far edge scrolls back when the pointer comes back. #442 is in crates/ibis-formats/tests/issue442_freeze_follows.rs, and one look at the
//! screen here. The design: tasks/doc/test-design/issue-440-441-442.md (measured with Excel 16.0.20625, 2026-12-16).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{Command, SheetCommand};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue440_t02_the_strip_stays_where_the_user_put_it", strip_stays as fn()),
        ("xlsx::issue441_t02_inside_the_frozen_rows_nothing_scrolls", inside_the_frozen_rows as fn()),
        ("xlsx::issue440_t01_every_way_to_another_sheet_shows_its_tab", every_way_shows_the_tab as fn()),
        ("xlsx::issue441_t01_back_over_the_frozen_rows_scrolls_back", back_over_the_frozen_part as fn()),
        ("xlsx::issue442_t05_the_header_row_stays_frozen_on_the_screen", header_row_stays as fn()),
        ("xlsx::issue441_t03_back_to_the_first_line_that_scrolls", back_to_the_first_line as fn()),
        ("xlsx::issue441_t04_into_the_lines_that_scroll_brings_them_to_their_beginning", into_the_scrolling_lines as fn()),
        ("xlsx::issue441_t05_back_at_the_beginning_the_drag_takes_the_line_under_the_pointer", the_line_under_the_pointer as fn()),
        ("xlsx::issue441_t06_back_at_the_beginning_by_headers_with_shift_and_from_right_to_left", other_drags_back_at_the_beginning as fn()),
        ("xlsx::issue441_t07_the_steps_measured_in_excel", steps_measured_in_excel as fn()),
    ]
}


/// `count` sheets, the first one shown, the strip at its beginning.
fn many_sheets(count: usize) -> Scenario {
    let mut s = super::new_sheet();
    s.size(900., 700.);
    while s.with(|e, _| e.presentation().slides.len()) < count {
        s.menu("xlsx.insert-sheet");
    }
    show(&mut s, 0);
    s
}

/// Shows sheet `index` with its tab in view (as a press on the tab would: the beginning of a case, not what is tested).
fn show(s: &mut Scenario, index: usize) {
    s.update(|e, window, cx| {
        let id = e.presentation().slides[index].id;
        e.select_slide(id, window, cx);
    });
    s.settle();
    let offset = s.with(|e, _| {
        let scroll = &e.wb().tab_scroll;
        let (view, tab) = (scroll.bounds(), scroll.bounds_for_item(index).expect("the tab is laid out"));
        (f32::from(view.left()) - f32::from(tab.left())).clamp(-f32::from(scroll.max_offset().x), 0.)
    });
    s.update(|e, _, cx| {
        e.wb().tab_scroll.set_offset(point(px(offset), px(0.)));
        cx.notify();
    });
    s.settle();
}

/// What of the current sheet's tab is outside the strip (points at the left, at the right; none when the whole tab shows).
fn hidden(s: &mut Scenario) -> Option<String> {
    s.settle();
    s.with(|e, _| {
        let index = e.presentation().slide_index(e.current_slide).expect("a current sheet");
        let scroll = &e.wb().tab_scroll;
        let (view, offset) = (scroll.bounds(), f32::from(scroll.offset().x));
        let tab = scroll.bounds_for_item(index).expect("the tab is laid out");
        let (left, right) = (f32::from(view.left()) - f32::from(tab.left()) - offset, f32::from(tab.right()) + offset - f32::from(view.right()));
        (left > 0.5 || right > 0.5).then(|| format!("sheet {}: {left:.0} pt past the left, {right:.0} pt past the right", index + 1))
    })
}

/// T01: the keys, the commands that make another sheet the current one, undo and redo, a reference, a file that was left on a far sheet.
fn every_way_shows_the_tab() {
    const COUNT: usize = 30;
    let mut wrong: Vec<String> = Vec::new();
    let mut note = |way: &str, s: &mut Scenario| {
        if let Some(what) = hidden(s) {
            wrong.push(format!("{way}: {what}"));
        }
    };
    let mut s = many_sheets(COUNT);
    assert!(s.with(|e, _| f32::from(e.wb().tab_scroll.max_offset().x)) > 500., "the tabs do not fit");
    assert_eq!(hidden(&mut s), None, "the first tab shows at the beginning");

    for (forward, back) in [("ctrl-pagedown", "ctrl-pageup"), ("alt-right", "alt-left")] {
        show(&mut s, 0);
        for step in 1..COUNT {
            s.key(forward);
            assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(step), "{forward} goes on");
            note(forward, &mut s);
        }
        for _ in 1..COUNT {
            s.key(back);
            note(back, &mut s);
        }
    }
    // The last tab is wide, and the one before the first that shows is short.
    show(&mut s, COUNT - 2);
    s.key("ctrl-pagedown");
    s.menu("xlsx.rename-sheet");
    s.key("cmd-a");
    s.enter("a long name of thirty letters.", "enter");
    note("renaming", &mut s);

    // The current sheet far from where the strip is: the command works on it, the strip is where the user left it.
    let far = |s: &mut Scenario| {
        show(s, 14);
        s.update(|e, _, cx| {
            e.wb().tab_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        s.settle();
    };
    for id in ["xlsx.insert-sheet", "xlsx.duplicate-sheet", "xlsx.delete-sheet"] {
        far(&mut s);
        let before = s.with(|e, _| e.current_slide);
        s.menu(id);
        if s.with(|e, _| e.ask.is_some()) {
            // Deleting asks first (K0019): yes.
            s.update(|e, _, cx| e.answer_ask(true, cx));
        }
        s.settle();
        assert_ne!(s.with(|e, _| e.current_slide), before, "{id} shows another sheet");
        note(id, &mut s);
    }
    for (from, to) in [(0, 24), (24, 0)] {
        let name = s.with(|e, _| e.presentation().slides[to].name.clone()).expect("a name");
        show(&mut s, from);
        let reference = format!("'{name}'!B2");
        assert!(s.update(|e, window, cx| e.go_to_reference(&reference, window, cx)), "{reference} is a reference");
        s.settle();
        assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(to), "{reference}");
        note("the name box", &mut s);
    }
    // Find in the whole workbook, the accessibility and other lists go through this.
    show(&mut s, 0);
    s.update(|e, _, cx| {
        let id = e.presentation().slides[20].id;
        e.jump_to_sheet_cell(id, 1, 1, cx);
    });
    note("a result on another sheet", &mut s);

    // A workbook that was left on a far sheet.
    show(&mut s, 24);
    let left_on = s.with(|e, _| e.presentation().slide_index(e.current_slide));
    s.save_as("issue440.xlsx");
    s.reopen();
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), left_on, "opened on the sheet it was left on");
    note("opening a workbook", &mut s);
    assert!(wrong.is_empty(), "{} tabs not whole in view:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02: while the sheet stays the same the strip is the user's: scrolling it away, typing, undo and a press on a cell do not bring the tab back.
fn strip_stays() {
    let mut s = many_sheets(30);
    let max = s.with(|e, _| f32::from(e.wb().tab_scroll.max_offset().x));
    s.update(|e, _, cx| {
        e.wb().tab_scroll.set_offset(point(px(-max), px(0.)));
        cx.notify();
    });
    s.settle();
    let offset = |s: &mut Scenario| s.with(|e, _| f32::from(e.wb().tab_scroll.offset().x));
    let left = offset(&mut s);
    assert!(left < -500., "the strip is at its end: {left}");
    s.click_cell("B2");
    s.enter("1", "enter");
    s.key("cmd-z");
    s.key("pagedown");
    s.size(800., 700.);
    let now = offset(&mut s);
    assert!((now - left).abs() < 120., "the strip went from {left} to {now} although the sheet is the same");
    // A press on a tab that is whole in view does not move the strip.
    show(&mut s, 3);
    s.update(|e, _, cx| {
        e.wb().tab_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    s.settle();
    s.key("ctrl-pageup");
    assert_eq!(offset(&mut s), 0., "the tab was in view: the strip stays");
}

fn pointer(s: &mut Scenario, down: Option<bool>, (x, y): (f32, f32)) {
    let position = point(px(x), px(y));
    let button = MouseButton::Left;
    s.dispatch(vec![match down {
        Some(true) => PlatformInput::MouseDown(MouseDownEvent { button, position, click_count: 1, ..Default::default() }),
        Some(false) => PlatformInput::MouseUp(MouseUpEvent { button, position, click_count: 1, ..Default::default() }),
        None => PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(button), ..Default::default() }),
    }]);
}

fn beats(s: &mut Scenario, count: usize) {
    for _ in 0..count {
        s.update(|e, _, cx| e.drag_autoscroll_beat(cx));
    }
}

fn center(s: &mut Scenario, column: u32, row: u32) -> (f32, f32) {
    let p = s.with(|e, _| e.cell_center(column, row)).expect("the cell is in view");
    (f32::from(p.x), f32::from(p.y))
}

/// How far the cells are scrolled (columns' way, rows' way; 0 at the beginning).
fn scrolled(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let o = e.workspace_scroll.offset();
        (-f32::from(o.x), -f32::from(o.y))
    })
}

/// Two columns and three rows frozen.
fn frozen_book() -> Scenario {
    let mut s = super::new_sheet();
    s.size(900., 700.);
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet, frozen: Some((2, 3)) })], cx);
    });
    s.settle();
    s
}

/// T01 (#441): each axis, the rows' and columns' headers too. Pressed in the frozen part, held past the far edge, brought back over the frozen part: the
/// cells scroll back, faster farther in, to the beginning, and then the frozen cells are selected. (Excel: pressed in C2, below the edge, back on row 3
/// and on row 1 for 0.3 s: from row 44 to row 42 and to row 17; on row 1 for 4 s: row 4 at the top and C1:C2 selected.)
fn back_over_the_frozen_part() {
    let mut wrong = Vec::new();
    // Rows.
    let mut s = frozen_book();
    let (bottom, right) = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("laid out");
        (f32::from(ws.origin.y + ws.size.height) - 4., f32::from(ws.origin.x + ws.size.width) - 4.)
    });
    let (x, y) = center(&mut s, 2, 1);
    let (near, far) = (center(&mut s, 2, 2).1, center(&mut s, 2, 0).1);
    let mut went_back = Vec::new();
    for back in [near, far] {
        pointer(&mut s, Some(true), (x, y));
        pointer(&mut s, None, (x, bottom));
        beats(&mut s, 30);
        let down = scrolled(&mut s).1;
        assert!(down > 300., "held below the edge the rows scroll: {down}");
        pointer(&mut s, None, (x, back));
        beats(&mut s, 3);
        went_back.push(down - scrolled(&mut s).1);
        beats(&mut s, 400);
        let (top, range) = (scrolled(&mut s).1, s.with(|e, _| e.selected_range()).expect("a selection"));
        if top > 0.5 {
            wrong.push(format!("rows: {top:.0} pt from the top after the pointer stayed on the frozen rows"));
        }
        let last = if back == near { (1, 2) } else { (0, 1) };
        if (range.first_row, range.last_row) != last {
            wrong.push(format!("rows: selected {range:?}, not rows {last:?}"));
        }
        pointer(&mut s, Some(false), (x, back));
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        s.settle();
    }
    if !(went_back[0] > 0. && went_back[1] > went_back[0]) {
        wrong.push(format!("rows: three beats scrolled back {went_back:?} pt on the near and the far frozen row"));
    }
    // Columns.
    drop(s);
    let mut s = frozen_book();
    let (x, y) = center(&mut s, 0, 4);
    pointer(&mut s, Some(true), (x, y));
    pointer(&mut s, None, (right, y));
    beats(&mut s, 30);
    let across = scrolled(&mut s).0;
    assert!(across > 300., "held past the right edge the columns scroll: {across}");
    pointer(&mut s, None, (x, y));
    beats(&mut s, 400);
    if scrolled(&mut s).0 > 0.5 {
        wrong.push(format!("columns: {:.0} pt from the left", scrolled(&mut s).0));
    }
    pointer(&mut s, Some(false), (x, y));
    // The row headers.
    drop(s);
    let mut s = frozen_book();
    let x = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().origin.x)) + 8.;
    let y = center(&mut s, 2, 1).1;
    pointer(&mut s, Some(true), (x, y));
    pointer(&mut s, None, (x, bottom));
    beats(&mut s, 30);
    let down = scrolled(&mut s).1;
    assert!(down > 300., "held below the edge the row headers scroll: {down}");
    pointer(&mut s, None, (x, y));
    beats(&mut s, 400);
    if scrolled(&mut s).1 > 0.5 {
        wrong.push(format!("row headers: {:.0} pt from the top", scrolled(&mut s).1));
    }
    pointer(&mut s, Some(false), (x, y));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T02 (#441): a drag that never left the frozen rows does not scroll, though the cells below are scrolled (Excel: C2 to D3 with row 15 at the top: stays).
fn inside_the_frozen_rows() {
    let mut s = frozen_book();
    s.update(|e, _, cx| {
        e.workspace_scroll.set_offset(point(px(0.), px(-400.)));
        cx.notify();
    });
    s.settle();
    let before = scrolled(&mut s);
    assert!(before.1 > 300., "scrolled: {before:?}");
    let (from, to) = (center(&mut s, 0, 1), center(&mut s, 1, 0));
    pointer(&mut s, Some(true), from);
    pointer(&mut s, None, to);
    beats(&mut s, 20);
    pointer(&mut s, Some(false), to);
    assert_eq!(scrolled(&mut s), before, "nothing scrolls");
    let range = s.with(|e, _| e.selected_range()).expect("a selection");
    assert_eq!((range.first_column, range.first_row, range.last_column, range.last_row), (0, 0, 1, 1), "A1:B2");
}

/// T05 (#442): the screen of the model's rule: with a heading in row 3 and three rows frozen, a row put in above leaves the heading (row 4 now) in the part
/// that does not scroll, and undo puts it back.
fn header_row_stays() {
    let mut s = frozen_book();
    let run = |s: &mut Scenario, insert: bool| {
        s.update(|e, _, cx| {
            let (sheet, axis) = (e.current_slide, Axis::Rows);
            let command = if insert { SheetCommand::Insert { sheet, axis, at: 1, count: 1 } } else { SheetCommand::Delete { sheet, axis, at: 1, count: 1 } };
            e.run_sheet(vec![Command::Sheet(command)], cx);
        });
        s.settle();
    };
    let still = |s: &mut Scenario, row: u32| {
        let at_top = center(s, 0, row);
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.), px(-600.)));
            cx.notify();
        });
        s.settle();
        let after = s.with(|e, _| e.cell_center(0, row)).map(|p| (f32::from(p.x), f32::from(p.y)));
        s.update(|e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        s.settle();
        after.is_some_and(|p| (p.1 - at_top.1).abs() < 0.5)
    };
    assert!(still(&mut s, 2) && !still(&mut s, 3), "three rows are frozen");
    run(&mut s, true);
    assert!(still(&mut s, 3) && !still(&mut s, 4), "a row put in: the fourth row is frozen too, the fifth is not");
    s.key("cmd-z");
    assert!(still(&mut s, 2) && !still(&mut s, 3), "undone");
    run(&mut s, false);
    assert!(still(&mut s, 1) && !still(&mut s, 2), "a row taken out: two rows are frozen");
}

/// T03 (#441, Windows 2026-12-16: the top stopped at row 5 with row 4 hidden): pressed in the frozen part, held past the far edge, brought back over the
/// frozen lines and held there, the view goes back to the very first line that scrolls: rows, columns and both; at 100 % and 150 %.
fn back_to_the_first_line() {
    let mut wrong = Vec::new();
    for zoom in [1.0f32, 1.5] {
        for (what, press, far) in [("rows", (2u32, 1u32), (false, true)), ("columns", (0, 4), (true, false)), ("both", (0, 1), (true, true))] {
            let mut s = frozen_book();
            s.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.settle();
            // (The zoom may leave the view scrolled: the axis not dragged stays where it is.)
            let base = scrolled(&mut s);
            let (right, bottom) = s.with(|e, _| {
                let ws = e.workspace_bounds.expect("laid out");
                (f32::from(ws.origin.x + ws.size.width) - 4., f32::from(ws.origin.y + ws.size.height) - 4.)
            });
            let at = center(&mut s, press.0, press.1);
            pointer(&mut s, Some(true), at);
            pointer(&mut s, None, (if far.0 { right } else { at.0 }, if far.1 { bottom } else { at.1 }));
            beats(&mut s, 30);
            let gone = scrolled(&mut s);
            if (far.0 && gone.0 < 200.) || (far.1 && gone.1 < 200.) {
                wrong.push(format!("{what} at {zoom}: held past the edge it scrolled only {gone:?}"));
            }
            // Back over the first frozen line (A1's row and column), and held.
            let first = center(&mut s, 0, 0);
            let back = (if far.0 { first.0 } else { at.0 }, if far.1 { first.1 } else { at.1 });
            pointer(&mut s, None, back);
            beats(&mut s, 400);
            pointer(&mut s, None, (back.0 + 1., back.1 + 1.));
            beats(&mut s, 20);
            let now = scrolled(&mut s);
            let expected = (if far.0 { 0. } else { base.0 }, if far.1 { 0. } else { base.1 });
            if (now.0 - expected.0).abs() > 0.5 || (now.1 - expected.1).abs() > 0.5 {
                wrong.push(format!("{what} at {zoom}: {now:?}, not {expected:?} (before the drag {base:?}), after it was held over the frozen lines"));
            }
            pointer(&mut s, Some(false), back);
            drop(s);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T04 (#441, Excel 16.0.20625 on Windows, 2026-12-16): one column and three rows frozen, row 100 at the top, pressed in C2. Brought down onto the
/// rows that scroll without going past the edge: at once row 4 is at the top and the cells to the pointer's are selected (the window's eighth row:
/// C2:C8); back over row 1: still row 4 at the top, C1:C2. Moved to D in the same frozen row: nothing scrolls. Past the bottom edge first and
/// back onto the rows that scroll: they do not jump to their beginning.
fn into_the_scrolling_lines() {
    let book = || {
        let mut s = super::new_sheet();
        s.size(900., 700.);
        s.update(|e, _, cx| {
            let sheet = e.current_slide;
            e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet, frozen: Some((1, 3)) })], cx);
        });
        s.settle();
        // Row 100 at the top of the rows that scroll.
        let row = s.with(|e, _| e.current_sheet().map(|(_, sh)| sh.default_row as f32)).expect("a sheet");
        let unit = s.with(|e, _| e.workspace_content().map_or(1., |c| c.scale));
        s.update(move |e, _, cx| {
            e.workspace_scroll.set_offset(point(px(0.), px(-(96. * row * unit))));
            cx.notify();
        });
        s.settle();
        s
    };
    let range = |s: &mut Scenario| {
        let r = s.with(|e, _| e.selected_range()).expect("a selection");
        (r.first_column, r.first_row, r.last_column, r.last_row)
    };
    // Onto the rows that scroll, inside the window.
    let mut s = book();
    let before = scrolled(&mut s);
    assert!(before.1 > 300., "scrolled to row 100: {before:?}");
    let c2 = center(&mut s, 2, 1);
    pointer(&mut s, Some(true), c2);
    // The window's eighth row: seven rows below row 1 (the frozen rows are the first three of the window).
    let first = center(&mut s, 2, 0).1;
    let eighth = first + 7. * (c2.1 - first);
    pointer(&mut s, None, (c2.0, eighth));
    assert!(scrolled(&mut s).1 < 0.5, "the rows that scroll went back to their beginning at once: {:?}", scrolled(&mut s));
    let picked = s.with(|e, _| e.cell_under(point(px(c2.0), px(eighth))));
    let r = range(&mut s);
    assert_eq!((r.0, r.1, r.2), (2, 1, 2), "column C from row 2: {r:?}");
    assert!(r.3 >= 3, "to a row that scrolls: {r:?}");
    assert_eq!(picked.map(|p| p.1), Some(7), "the window's eighth row is row 8 now");
    assert_eq!(r.3, 7, "C2:C8: {r:?}");
    // Back over row 1: the top stays, C1:C2.
    let c1 = center(&mut s, 2, 0);
    pointer(&mut s, None, c1);
    beats(&mut s, 20);
    assert!(scrolled(&mut s).1 < 0.5, "still at the beginning");
    assert_eq!(range(&mut s), (2, 0, 2, 1), "C1:C2");
    pointer(&mut s, Some(false), c1);
    drop(s);

    // Along the frozen row to D: nothing scrolls.
    let mut s = book();
    let before = scrolled(&mut s);
    let (c2, d2) = (center(&mut s, 2, 1), center(&mut s, 3, 1));
    pointer(&mut s, Some(true), c2);
    pointer(&mut s, None, d2);
    beats(&mut s, 10);
    assert_eq!(scrolled(&mut s), before, "a move in the frozen row does not scroll");
    assert_eq!(range(&mut s), (2, 1, 3, 1), "C2:D2");
    pointer(&mut s, Some(false), d2);
    drop(s);

    // Past the bottom edge first: back onto the rows that scroll, no jump to their beginning.
    let mut s = frozen_book();
    let bottom = s.with(|e, _| {
        let ws = e.workspace_bounds.expect("laid out");
        f32::from(ws.origin.y + ws.size.height) - 4.
    });
    let c2 = center(&mut s, 2, 1);
    pointer(&mut s, Some(true), c2);
    pointer(&mut s, None, (c2.0, bottom));
    beats(&mut s, 30);
    let down = scrolled(&mut s).1;
    assert!(down > 300., "held below the edge: {down}");
    let middle = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().center().y));
    pointer(&mut s, None, (c2.0, middle));
    let after = scrolled(&mut s).1;
    assert!((after - down).abs() < 0.5, "back onto the rows that scroll after scrolling on: no jump ({down} then {after})");
    pointer(&mut s, Some(false), (c2.0, middle));
}

fn selected(s: &mut Scenario) -> (u32, u32, u32, u32) {
    let r = s.with(|e, _| e.selected_range()).expect("a selection");
    (r.first_column, r.first_row, r.last_column, r.last_row)
}

/// Some way past the cells' window, at its right and at its bottom: a few lines a beat.
fn far_edges(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let ws = e.workspace_bounds.expect("laid out");
        (f32::from(ws.origin.x + ws.size.width) + 60., f32::from(ws.origin.y + ws.size.height) + 60.)
    })
}

/// Held past the far edge for a moment: some rows or columns on (a screenful takes the scenario minutes to come back from).
fn out(s: &mut Scenario) {
    beats(s, 5);
}

/// Held over the frozen lines until the scrolling ends (a beat says so) or nothing moves for some beats (before #441 they went on at the
/// beginning; a right to left sheet is scrolled by its page's width, not by the offset, so the selection is looked at too).
fn back(s: &mut Scenario) {
    let mut still = 0;
    for _ in 0..200 {
        let before = (scrolled(s), selected(s));
        let mut more = false;
        s.update(|e, _, cx| more = e.drag_autoscroll_beat(cx));
        still = if (scrolled(s), selected(s)) == before { still + 1 } else { 0 };
        if !more || still == 4 {
            return;
        }
    }
}

/// T05 (#441, Excel 16.0.20625: three rows frozen, pressed in C2, held below the edge, brought back: on row 1 C1:C2, on row 3 C2:C3): once the lines
/// that scroll are back at their beginning, the drag takes the cell under the pointer, wherever in the line it is (it stayed at C2, the line counted
/// from the edge by the pointer's distance). Rows, columns and both; at 100 % and 150 %; while the pointer is held still, when it moves on, when the
/// button comes up; and past the edge again it goes on as the first time.
fn the_line_under_the_pointer() {
    let mut wrong = Vec::new();
    for zoom in [1.0f32, 1.5] {
        for (what, far) in [("rows", (false, true)), ("columns", (true, false)), ("both", (true, true))] {
            let mut s = frozen_book();
            s.update(move |e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.settle();
            s.update(|e, _, cx| {
                e.workspace_scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            });
            s.settle();
            let (right, bottom) = far_edges(&mut s);
            // B2 pressed: the second column and the second row.
            let at = center(&mut s, 1, 1);
            let size = (center(&mut s, 1, 1).0 - center(&mut s, 0, 1).0, center(&mut s, 1, 1).1 - center(&mut s, 1, 0).1);
            for line in 0..if far.1 { 3u32 } else { 2 } {
                // (At 150 % only the part where a count of lines from the edge is off by one.)
                for &part in if zoom == 1.0 { &[-0.4f32, 0., 0.4][..] } else { &[0.4][..] } {
                    let column = if far.0 { line.min(1) } else { 1 };
                    let row = if far.1 { line } else { 1 };
                    let middle = center(&mut s, column, row);
                    let to = (middle.0 + if far.0 { part * size.0 } else { 0. }, middle.1 + if far.1 { part * size.1 } else { 0. });
                    let expected = (column.min(1), row.min(1), column.max(1), row.max(1));
                    let case = format!("{what} at {zoom}, back on {:?} ({part})", (column, row));
                    pointer(&mut s, Some(true), at);
                    for time in ["first", "second"].into_iter().take(if part == 0.4 { 2 } else { 1 }) {
                        pointer(&mut s, None, (if far.0 { right } else { at.0 }, if far.1 { bottom } else { at.1 }));
                        out(&mut s);
                        let gone = scrolled(&mut s);
                        if (far.0 && gone.0 < 100.) || (far.1 && gone.1 < 100.) {
                            wrong.push(format!("{case}, {time}: held past the edge it scrolled only {gone:?}"));
                        }
                        pointer(&mut s, None, to);
                        back(&mut s);
                        let (now, range) = (scrolled(&mut s), selected(&mut s));
                        if now.0 > 0.5 || now.1 > 0.5 || range != expected {
                            wrong.push(format!("{case}, {time}: held still {range:?}, not {expected:?}; scrolled {now:?}"));
                        }
                        pointer(&mut s, None, (to.0 + 0.5, to.1 + 0.5));
                        beats(&mut s, 5);
                        let range = selected(&mut s);
                        if range != expected {
                            wrong.push(format!("{case}, {time}: moved on {range:?}, not {expected:?}"));
                        }
                    }
                    pointer(&mut s, Some(false), to);
                    s.settle();
                    let range = selected(&mut s);
                    if range != expected {
                        wrong.push(format!("{case}: the button up {range:?}, not {expected:?}"));
                    }
                }
            }
            // From the beginning on to the lines that scroll, inside the window: the cell there, and the view stays.
            let there = center(&mut s, if far.0 { 3 } else { 1 }, if far.1 { 6 } else { 1 });
            pointer(&mut s, Some(true), at);
            pointer(&mut s, None, (if far.0 { right } else { at.0 }, if far.1 { bottom } else { at.1 }));
            out(&mut s);
            let frozen = center(&mut s, if far.0 { 0 } else { 1 }, if far.1 { 0 } else { 1 });
            pointer(&mut s, None, frozen);
            back(&mut s);
            pointer(&mut s, None, there);
            beats(&mut s, 5);
            let expected = (1, 1, if far.0 { 3 } else { 1 }, if far.1 { 6 } else { 1 });
            let (now, range) = (scrolled(&mut s), selected(&mut s));
            if now.0 > 0.5 || now.1 > 0.5 || range != expected {
                wrong.push(format!("{what} at {zoom}: on to the lines that scroll {range:?}, not {expected:?}; scrolled {now:?}"));
            }
            pointer(&mut s, Some(false), there);
            drop(s);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T06 (#441): the same at the beginning for a drag along the row and the column headers (the line under the pointer, the first one when the pointer is
/// before it), for one that stretches a selection with Shift, and for the columns of a sheet that runs from right to left.
fn other_drags_back_at_the_beginning() {
    let mut wrong = Vec::new();
    for axis in [Axis::Rows, Axis::Columns] {
        let mut s = frozen_book();
        let (right, bottom) = far_edges(&mut s);
        let origin = s.with(|e, _| e.workspace_bounds.unwrap().origin);
        let place = |s: &mut Scenario, line: u32, part: f32| match axis {
            Axis::Rows => {
                let height = center(s, 0, 1).1 - center(s, 0, 0).1;
                (f32::from(origin.x) + 8., center(s, 0, line).1 + part * height)
            }
            Axis::Columns => {
                let width = center(s, 1, 0).0 - center(s, 0, 0).0;
                (center(s, line, 0).0 + part * width, f32::from(origin.y) + 8.)
            }
        };
        let from = place(&mut s, 1, 0.);
        let edge = if axis == Axis::Rows { (from.0, bottom) } else { (right, from.1) };
        let last = if axis == Axis::Rows { 2 } else { 1 };
        let mut backs: Vec<(u32, (f32, f32))> = Vec::new();
        for line in 0..=last {
            for part in [-0.4, 0., 0.4] {
                backs.push((line, place(&mut s, line, part)));
            }
        }
        // Before the first line: over the corner of the headers.
        backs.push((0, (f32::from(origin.x) + 8., f32::from(origin.y) + 8.)));
        for (line, to) in backs {
            pointer(&mut s, Some(true), from);
            pointer(&mut s, None, edge);
            out(&mut s);
            let gone = scrolled(&mut s);
            assert!(gone.0.max(gone.1) > 100., "{axis:?}: held past the edge the headers scroll: {gone:?}");
            pointer(&mut s, None, to);
            back(&mut s);
            let (now, r) = (scrolled(&mut s), selected(&mut s));
            let range = if axis == Axis::Rows { (r.1, r.3) } else { (r.0, r.2) };
            if now.0 > 0.5 || now.1 > 0.5 || range != (line.min(1), line.max(1)) {
                wrong.push(format!("{axis:?} headers back on line {line} {to:?}: {range:?}; scrolled {now:?}"));
            }
            pointer(&mut s, Some(false), to);
        }
        drop(s);
    }
    // With Shift: C2 is the selection, C3 pressed with Shift and dragged.
    let mut s = frozen_book();
    let bottom = far_edges(&mut s).1;
    let (c1, c2, c3) = (center(&mut s, 2, 0), center(&mut s, 2, 1), center(&mut s, 2, 2));
    pointer(&mut s, Some(true), c2);
    pointer(&mut s, Some(false), c2);
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: point(px(c3.0), px(c3.1)),
        click_count: 1,
        modifiers: gpui_kit::Modifiers { shift: true, ..Default::default() },
        ..Default::default()
    })]);
    assert_eq!(selected(&mut s), (2, 1, 2, 2), "Shift: C2:C3");
    for (to, expected) in [(c1, (2, 0, 2, 1)), (c3, (2, 1, 2, 2))] {
        pointer(&mut s, None, (c3.0, bottom));
        out(&mut s);
        assert!(scrolled(&mut s).1 > 100., "Shift: held below the edge");
        // (The lower part of the line.)
        pointer(&mut s, None, (to.0, to.1 + 0.4 * (c3.1 - c2.1)));
        back(&mut s);
        if scrolled(&mut s).1 > 0.5 || selected(&mut s) != expected {
            wrong.push(format!("Shift: {:?}, not {expected:?}; scrolled {:?}", selected(&mut s), scrolled(&mut s)));
        }
    }
    pointer(&mut s, Some(false), c3);
    drop(s);
    // From right to left: the frozen columns are at the right, the later ones at the left.
    let mut s = super::new_sheet();
    s.size(900., 700.);
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet, on: true }), Command::Sheet(SheetCommand::Freeze { sheet, frozen: Some((2, 3)) })], cx);
    });
    s.update(|e, _, _| e.start_right_to_left_sheet());
    s.draw_once();
    s.draw_once();
    // (Where a frozen column is shown: its header. How far the cells are scrolled: the page's right end from the window's.)
    let columns = s.with(|e, _| e.sheet_state().unwrap().header_geometry.borrow().columns.clone());
    let header = |column: u32| columns.iter().find(|c| c.0 == column).map(|c| (c.1 + c.2) / 2.).expect("a frozen column's header");
    let (b, left) = ((header(1), center(&mut s, 0, 4).1), s.with(|e, _| f32::from(e.workspace_bounds.unwrap().origin.x)) - 60.);
    let width = header(0) - b.0;
    assert!(width > 0., "column A is at the right");
    let from_right = |s: &mut Scenario| {
        s.with(|e, _| f32::from(e.workspace_scroll.offset().x + e.workspace_content().expect("laid out").size.width - e.workspace_bounds.unwrap().size.width))
    };
    let start = from_right(&mut s);
    for column in 0..2u32 {
        for part in [-0.4f32, 0., 0.4] {
            pointer(&mut s, Some(true), b);
            pointer(&mut s, None, (left, b.1));
            out(&mut s);
            let gone = from_right(&mut s);
            assert!((gone - start).abs() > 100., "right to left: held past the left edge: {start} then {gone}");
            let to = (b.0 + width * (1 - column) as f32 + part * width, b.1);
            pointer(&mut s, None, to);
            back(&mut s);
            let (now, r) = (from_right(&mut s), selected(&mut s));
            if (now - start).abs() > 0.5 || (r.0, r.2) != (column, 1) {
                wrong.push(format!("right to left, back on column {column} ({part}): {r:?}; scrolled {start} then {now}"));
            }
            pointer(&mut s, Some(false), to);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T07 (#441): the designs' T14 to T16, measured in Excel 16.0.20625, the button held through each: three rows frozen from C2; two columns frozen from
/// B2; both frozen from B2, where each axis goes back by itself. (How far the other axis has scrolled, and so which cell is under the pointer there,
/// is the window's: it is read from the screen.)
fn steps_measured_in_excel() {
    let book = |columns: u32, rows: u32| {
        let mut s = super::new_sheet();
        s.size(900., 700.);
        s.update(|e, _, cx| {
            let sheet = e.current_slide;
            e.run_sheet(vec![Command::Sheet(SheetCommand::Freeze { sheet, frozen: Some((columns, rows)) })], cx);
        });
        s.settle();
        s
    };
    fn go(s: &mut Scenario, to: (f32, f32)) {
        pointer(s, None, to);
        back(s);
    }
    /// The selection and whether the columns and the rows are away from their beginning.
    fn now(s: &mut Scenario) -> ((u32, u32, u32, u32), (bool, bool)) {
        let at = scrolled(s);
        (selected(s), (at.0 > 0.5, at.1 > 0.5))
    }
    let top = (false, false);

    // T14: rows.
    let mut s = book(0, 3);
    let far = far_edges(&mut s);
    let c = [0u32, 1, 2, 5].map(|row| center(&mut s, 2, row));
    pointer(&mut s, Some(true), c[1]);
    for round in 0..2 {
        pointer(&mut s, None, (c[1].0, far.1));
        out(&mut s);
        let (range, gone) = now(&mut s);
        assert!(gone.1 && (range.0, range.1, range.2) == (2, 1, 2) && range.3 > 20, "T14-3, round {round}: C2 and on down, {range:?} {gone:?}");
        go(&mut s, c[0]);
        assert_eq!(now(&mut s), ((2, 0, 2, 1), top), "T14-1, T14-4, round {round}: C1:C2");
    }
    for (at, last) in [(c[1], 1), (c[2], 2), (c[3], 5)] {
        go(&mut s, at);
        assert_eq!(now(&mut s), ((2, 1, 2, last), top), "T14-2: C2 to row {}", last + 1);
    }
    pointer(&mut s, Some(false), c[3]);
    drop(s);

    // T15: columns.
    let mut s = book(2, 0);
    let far = far_edges(&mut s);
    let r = [0u32, 1, 3].map(|column| center(&mut s, column, 1));
    pointer(&mut s, Some(true), r[1]);
    for round in 0..2 {
        pointer(&mut s, None, (far.0, r[1].1));
        out(&mut s);
        let (range, gone) = now(&mut s);
        assert!(gone.0 && (range.0, range.1, range.3) == (1, 1, 1) && range.2 > 8, "T15-3, round {round}: B2 and on to the right, {range:?} {gone:?}");
        go(&mut s, r[0]);
        assert_eq!(now(&mut s), ((0, 1, 1, 1), top), "T15-1, T15-4, round {round}: A2:B2");
    }
    for (at, last) in [(r[1], 1), (r[2], 3)] {
        go(&mut s, at);
        assert_eq!(now(&mut s), ((1, 1, last, 1), top), "T15-2: B2 to column {last}");
    }
    pointer(&mut s, Some(false), r[2]);
    drop(s);

    // T16: both.
    let mut s = book(2, 3);
    let far = far_edges(&mut s);
    let (a1, b2, b3, g12) = (center(&mut s, 0, 0), center(&mut s, 1, 1), center(&mut s, 1, 2), center(&mut s, 6, 11));
    let (right_of_it, below_it) = ((g12.0, a1.1), (a1.0, center(&mut s, 0, 7).1));
    pointer(&mut s, Some(true), b2);
    pointer(&mut s, None, far);
    out(&mut s);
    assert_eq!(now(&mut s).1, (true, true), "both scroll");
    go(&mut s, right_of_it);
    let under = s.with(|e, _| e.cell_under(point(px(right_of_it.0), px(right_of_it.1)))).expect("a cell");
    assert!(under.0 > 6, "the columns are scrolled: column {}", under.0);
    assert_eq!(now(&mut s), ((1, 0, under.0, 1), (true, false)), "T16-1: B1 to the pointer's column, row 2");
    go(&mut s, a1);
    assert_eq!(now(&mut s), ((0, 0, 1, 1), top), "T16-2: A1:B2");
    go(&mut s, b3);
    assert_eq!(now(&mut s), ((1, 1, 1, 2), top), "T16-3: B2:B3");
    go(&mut s, g12);
    assert_eq!(now(&mut s), ((1, 1, 6, 11), top), "T16-3: B2:G12");
    pointer(&mut s, None, far);
    out(&mut s);
    let (range, gone) = now(&mut s);
    assert!(gone == (true, true) && (range.0, range.1) == (1, 1) && range.2 > 8 && range.3 > 20, "T16-4: B2 and on, {range:?} {gone:?}");
    go(&mut s, below_it);
    let under = s.with(|e, _| e.cell_under(point(px(below_it.0), px(below_it.1)))).expect("a cell");
    assert!(under.1 > 7, "the rows are scrolled: row {}", under.1);
    assert_eq!(now(&mut s), ((0, 1, 1, under.1), (false, true)), "T16-5: A2 to B and the pointer's row");
    go(&mut s, a1);
    assert_eq!(now(&mut s), ((0, 0, 1, 1), top), "T16-6: A1:B2");
    pointer(&mut s, Some(false), a1);
}
