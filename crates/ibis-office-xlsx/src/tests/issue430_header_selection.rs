// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// touch: T16 holds a finger on the headers and the cells.
//! GitHub issue #430 (design: `tasks/doc/test-design/issue-430-header-right-click-selection.md`, the numbers T01... are that document's): a right click on a header keeps the rows or
//! columns selected, side by side or not, and the commands act on every one of them. What is expected is what Excel did (section 2 of the design), never what the product returns.
//!
//! The book has the cell's own name in every cell of A1:J12, so that a line that moved is told by what it holds. Each test goes through the columns and the rows: line `i` is column
//! B, C... or row 2, 3... (`name`), and `at` is the cell of line `i` at `k` along it.
use std::collections::BTreeSet;

use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::{Axis, StyleChange};
use ibis_doc_model::{CellRange, Command, ProtectionAllowed, SheetCommand, SheetProtection};

use super::SheetSteps;
use crate::ext::*;
use crate::shell::chrome::MenuEntry;
use crate::shell::i18n::text;
use crate::shell::scenario::Scenario;

const AXES: [Axis; 2] = [Axis::Columns, Axis::Rows];
/// B:B,D:E and 2:2,4:5.
const APART: [(u32, u32); 2] = [(1, 1), (3, 4)];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue430_t01_a_contiguous_selection_survives_a_right_click_on_its_headers", t01_contiguous as fn()),
        ("xlsx::issue430_t02_ctrl_selected_lines_survive_a_right_click_on_any_of_them", t02_apart as fn()),
        ("xlsx::issue430_t03_a_right_click_outside_selects_that_line_only", t03_outside as fn()),
        ("xlsx::issue430_t04_select_all_survives_and_the_corner_selects_all", t04_all as fn()),
        ("xlsx::issue430_t05_a_right_click_on_a_cell_inside_keeps_all_ranges", t05_cells as fn()),
        ("xlsx::issue430_t06_mixed_columns_and_rows", t06_mixed as fn()),
        ("xlsx::issue430_t07_insert_before_acts_on_each_range", t07_insert_before as fn()),
        ("xlsx::issue430_t08_insert_after_acts_on_each_range", t08_insert_after as fn()),
        ("xlsx::issue430_t09_delete_removes_every_selected_line", t09_delete as fn()),
        ("xlsx::issue430_t10_hide_and_unhide_act_on_every_range", t10_hide as fn()),
        ("xlsx::issue430_t11_the_size_panel_sets_every_selected_line", t11_size as fn()),
        ("xlsx::issue430_t12_autofit_fits_every_selected_line", t12_autofit as fn()),
        ("xlsx::issue430_t13_clear_format_and_copy_act_on_every_range", t13_clear_and_copy as fn()),
        ("xlsx::issue430_t14_what_excel_refuses_changes_nothing_and_says_so", t14_refused as fn()),
        ("xlsx::issue430_t15_every_entry_of_the_commands_agrees", t15_entries as fn()),
        ("xlsx::issue430_t16_a_long_press_keeps_the_selection", t16_long_press as fn()),
        ("xlsx::issue430_t17_nothing_else_changes", t17_nothing_else as fn()),
        ("xlsx::issue430_t18_edges_of_the_sheet", t18_edges as fn()),
        ("xlsx::issue430_t19_a_protected_sheet", t19_protected as fn()),
        ("xlsx::issue430_t20_saved_and_read_again", t20_saved as fn()),
        ("xlsx::issue430_t21_the_header_menu_closes_and_takes_keys", t21_menu as fn()),
        ("xlsx::issue430_t22_every_item_of_the_header_menu_is_classified", t22_classified as fn()),
        ("xlsx::issue430_t23_the_headers_of_every_range_are_lit", t23_lit as fn()),
    ]
}

// ---- the book and its lines ----

fn name(axis: Axis, i: u32) -> String {
    match axis {
        Axis::Columns => ibis_doc_model::cell_name(i, 0).trim_end_matches('1').to_string(),
        Axis::Rows => (i + 1).to_string(),
    }
}

fn at(axis: Axis, i: u32, k: u32) -> String {
    match axis {
        Axis::Columns => ibis_doc_model::cell_name(i, k),
        Axis::Rows => ibis_doc_model::cell_name(k, i),
    }
}

fn pick<T>(axis: Axis, column: T, row: T) -> T {
    if axis == Axis::Columns { column } else { row }
}

fn book() -> Scenario {
    book_of(10, 12)
}

fn book_of(columns: u32, rows: u32) -> Scenario {
    // Each process has its own, so that runs side by side do not write over one another's.
    let dir = crate::shell::scenario::repo_root().join(format!("target/test-out/issue430-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("book.csv");
    let csv: String = (0..rows).map(|r| (0..columns).map(|c| ibis_doc_model::cell_name(c, r)).collect::<Vec<_>>().join(",") + "\n").collect();
    std::fs::write(&path, csv).expect("the book");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1300., 900.);
    s.settle();
    s
}

/// A command of the model run on the sheet shown (what a test needs before it starts).
fn prepare(s: &mut Scenario, commands: impl FnOnce(ibis_doc_model::SlideId) -> Vec<SheetCommand> + 'static) {
    s.update(move |e, _, cx| {
        let commands = commands(e.current_slide).into_iter().map(Command::Sheet).collect();
        e.run_sheet(commands, cx);
    });
}

fn one(reference: &str) -> CellRange {
    let (column, row) = super::parse(reference);
    CellRange { first_row: row, last_row: row, first_column: column, last_column: column }
}

/// What the first `n` lines hold at `k` along them ("" for an empty line).
fn lines(s: &mut Scenario, axis: Axis, n: u32, k: u32) -> Vec<String> {
    (0..n).map(|i| s.shown(&at(axis, i, k))).collect()
}

/// The same written with the line's number in the book: `None` for an empty one.
fn told(axis: Axis, k: u32, want: &[Option<u32>]) -> Vec<String> {
    want.iter().map(|w| w.map(|i| at(axis, i, k)).unwrap_or_default()).collect()
}

/// The left button from `from` to `to` with `modifiers` held.
fn drag(s: &mut Scenario, from: (f32, f32), to: (f32, f32), modifiers: Modifiers) {
    let (a, b) = (point(px(from.0), px(from.1)), point(px(to.0), px(to.1)));
    let half = point((a.x + b.x) / 2., (a.y + b.y) / 2.);
    let moved = |position| PlatformInput::MouseMove(MouseMoveEvent { position, modifiers, pressed_button: Some(MouseButton::Left) });
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: a, modifiers, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: a, click_count: 1, modifiers, ..Default::default() }),
        moved(half),
        moved(b),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: b, click_count: 1, modifiers, ..Default::default() }),
    ]);
}

/// Selects lines `a..=b` by the headers: the first range by a click (a drag over several), the others with Ctrl (⌘ on a Mac) held.
fn select(s: &mut Scenario, axis: Axis, ranges: &[(u32, u32)]) {
    for (n, &(a, b)) in ranges.iter().enumerate() {
        let modifiers = if n == 0 { Modifiers::default() } else { Modifiers::secondary_key() };
        let (from, to) = (s.header(&name(axis, a)), s.header(&name(axis, b)));
        if a == b {
            s.dispatch_click_with(from, modifiers);
        } else {
            drag(s, from, to, modifiers);
        }
    }
    assert_eq!(whole(s, axis), joined(ranges), "the selection made on the headers");
}

fn joined(ranges: &[(u32, u32)]) -> BTreeSet<u32> {
    ranges.iter().flat_map(|&(a, b)| a..=b).collect()
}

/// The lines of `axis` selected whole.
fn whole(s: &mut Scenario, axis: Axis) -> BTreeSet<u32> {
    s.with(move |e, _| {
        let (columns, rows) = e.sheet_extent(e.current_sheet().expect("a sheet").1);
        e.selected_ranges()
            .into_iter()
            .filter_map(|r| match axis {
                Axis::Columns => (r.first_row == 0 && r.last_row + 1 >= rows).then_some((r.first_column, r.last_column)),
                Axis::Rows => (r.first_column == 0 && r.last_column + 1 >= columns).then_some((r.first_row, r.last_row)),
            })
            .flat_map(|(a, b)| a..=b)
            .collect()
    })
}

/// Every range selected (first column, first row, last column, last row; in order), and the active cell.
type Selection = (Vec<(u32, u32, u32, u32)>, Option<(u32, u32)>);

fn selection(s: &mut Scenario) -> Selection {
    s.with(|e, _| {
        let mut ranges: Vec<_> = e.selected_ranges().iter().map(|r| (r.first_column, r.first_row, r.last_column, r.last_row)).collect();
        ranges.sort_unstable();
        (ranges, e.current_cell())
    })
}

fn menu_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.sheet_state().is_some_and(|s| s.header_popup.is_some()))
}

/// A right click at `p`, which opens a menu: what is selected while it is open and, closed with Esc, after it.
#[track_caller]
fn right_click(s: &mut Scenario, p: (f32, f32)) -> Selection {
    s.right_click(p);
    assert!(menu_open(s), "the menu opens at {p:?}");
    let open = selection(s);
    s.key("escape");
    assert!(!menu_open(s), "Esc closes the menu");
    assert_eq!(selection(s), open, "closing the menu changes no selection");
    open
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

/// One undo takes the command back and one redo does it again: `state` is the same as before it, and as after it.
fn undo_and_redo<T: PartialEq + std::fmt::Debug>(s: &mut Scenario, steps: usize, before: &T, state: impl Fn(&mut Scenario) -> T) {
    let after = state(s);
    assert_eq!(undo_len(s), steps + 1, "one step of undo");
    s.update(|e, window, cx| e.focus_handle.focus(window, cx));
    s.key("cmd-z");
    assert_eq!(&state(s), before, "undone");
    s.key("cmd-shift-z");
    assert_eq!(state(s), after, "redone");
    s.key("cmd-z");
    assert_eq!(&state(s), before, "undone again");
}

// ---- the selection ----

fn t01_contiguous() {
    for axis in AXES {
        for way in ["drag", "drag back", "shift-click", "keys"] {
            let mut s = book();
            let (first, last) = (s.header(&name(axis, 1)), s.header(&name(axis, 3)));
            match way {
                "drag" => drag(&mut s, first, last, Modifiers::default()),
                "drag back" => drag(&mut s, last, first, Modifiers::default()),
                "shift-click" => {
                    s.click(first);
                    s.shift_click(last);
                }
                _ => {
                    s.click_cell(&at(axis, 1, 2));
                    s.key(pick(axis, "ctrl-space", "shift-space"));
                    for _ in 0..2 {
                        s.key(pick(axis, "shift-right", "shift-down"));
                    }
                }
            }
            assert_eq!(whole(&mut s, axis), joined(&[(1, 3)]), "{axis:?} {way}");
            let before = selection(&mut s);
            for i in 1..=3 {
                let p = s.header(&name(axis, i));
                assert_eq!(right_click(&mut s, p), before, "{axis:?} {way}: a right click on {}", name(axis, i));
            }
        }
    }
}

fn t02_apart() {
    for axis in AXES {
        for ranges in [APART, [APART[1], APART[0]]] {
            let mut s = book();
            select(&mut s, axis, &ranges);
            let before = selection(&mut s);
            assert_eq!(before.0.len(), 2);
            for i in [1, 3, 4] {
                let p = s.header(&name(axis, i));
                assert_eq!(right_click(&mut s, p), before, "{axis:?} {ranges:?}: a right click on {}", name(axis, i));
            }
        }
    }
}

/// The headers of every range selected are green as Excel's are, whole lines and cells alike, and none between them; one range alone as before.
fn t23_lit() {
    let lit = |s: &mut Scenario, axis: Axis| -> BTreeSet<u32> {
        let image = image::open(s.screenshot("headers")).expect("the screen").to_rgba8();
        let scale = image.width() as f32 / 1300.;
        (0..7)
            .filter(|&i| {
                // Beside the label.
                let (x, y) = s.header(&name(axis, i));
                let (x, y) = pick(axis, (x - 20., y), (x, y - 7.));
                let p = image.get_pixel((x * scale) as u32, (y * scale) as u32);
                u32::from_be_bytes([0, p[0], p[1], p[2]]) == super::super::sheet_ui::HEADER_SELECTED
            })
            .collect()
    };
    for axis in AXES {
        for ranges in [&APART[..], &[APART[1], APART[0]], &[(1, 3)]] {
            let mut s = book();
            select(&mut s, axis, ranges);
            assert_eq!(lit(&mut s, axis), joined(ranges), "{axis:?} {ranges:?}");
        }
    }
    // Cells: B2 and, with Ctrl, D4:E5.
    let mut s = book();
    let (from, first, last) = (cell(&mut s, "B2"), cell(&mut s, "D4"), cell(&mut s, "E5"));
    s.click(from);
    drag(&mut s, first, last, Modifiers::secondary_key());
    for axis in AXES {
        assert_eq!(lit(&mut s, axis), joined(&APART), "{axis:?}: the cells' headers");
    }
}

fn t03_outside() {
    let only = |s: &mut Scenario, axis: Axis, i: u32, what: &str| {
        let p = s.header(&name(axis, i));
        let (ranges, cell) = right_click(s, p);
        assert_eq!(ranges.len(), 1, "{what}: one range");
        assert_eq!(whole(s, axis), joined(&[(i, i)]), "{what}");
        assert_eq!(cell, Some(pick(axis, (i, 0), (0, i))), "{what}: the active cell");
    };
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &[(1, 3)]);
        only(&mut s, axis, 5, "after the range");
        select(&mut s, axis, &APART);
        only(&mut s, axis, 2, "between the ranges");
        select(&mut s, pick(axis, Axis::Rows, Axis::Columns), &[(1, 3)]);
        only(&mut s, axis, 2, "the other way's lines selected");
        s.click_cell("B2");
        for key in ["shift-right", "shift-right", "shift-down", "shift-down"] {
            s.key(key);
        }
        only(&mut s, axis, 2, "cells selected");
    }
}

fn t04_all() {
    for way in ["corner", "cmd-a"] {
        let mut s = book();
        if way == "corner" {
            let p = s.header_corner();
            s.click(p);
        } else {
            s.click_cell("B2");
            for _ in 0..2 {
                s.key("cmd-a");
            }
        }
        let before = selection(&mut s);
        for axis in AXES {
            let extent = s.with(move |e, _| e.sheet_extent(e.current_sheet().unwrap().1));
            assert_eq!(whole(&mut s, axis).len() as u32, pick(axis, extent.0, extent.1), "{way}: every line");
            let p = s.header(&name(axis, 2));
            assert_eq!(right_click(&mut s, p), before, "{way}: {axis:?}");
        }
        let p = s.header_corner();
        assert_eq!(right_click(&mut s, p), before, "{way}: the corner");
    }
    let mut s = book();
    let p = s.header_corner();
    s.click(p);
    let everything = selection(&mut s);
    select(&mut s, Axis::Columns, &[(1, 3)]);
    assert_eq!(right_click(&mut s, p), everything, "the corner selects all");
}

fn cell(s: &mut Scenario, reference: &str) -> (f32, f32) {
    let (c, r) = super::parse(reference);
    let p = s.with(move |e, _| e.cell_center(c, r)).expect("the cell on screen");
    (f32::from(p.x), f32::from(p.y))
}

fn t05_cells() {
    let only = |s: &mut Scenario, reference: &str| {
        let p = cell(s, reference);
        let (c, r) = super::parse(reference);
        assert_eq!(right_click(s, p), (vec![(c, r, c, r)], Some((c, r))), "{reference} only");
    };
    let mut s = book();
    select(&mut s, Axis::Columns, &[(1, 3)]);
    let before = selection(&mut s);
    let p = cell(&mut s, "C3");
    assert_eq!(right_click(&mut s, p), before, "B:D and C3");
    select(&mut s, Axis::Columns, &APART);
    let before = selection(&mut s);
    let p = cell(&mut s, "D3");
    assert_eq!(right_click(&mut s, p), before, "B:B,D:E and D3");
    only(&mut s, "C3");
    // Two ranges of cells.
    let (a, b) = (cell(&mut s, "B2"), cell(&mut s, "C3"));
    drag(&mut s, a, b, Modifiers::default());
    let (a, b) = (cell(&mut s, "E5"), cell(&mut s, "F6"));
    drag(&mut s, a, b, Modifiers::secondary_key());
    let before = selection(&mut s);
    assert_eq!(before.0, vec![(1, 1, 2, 2), (4, 4, 5, 5)], "B2:C3,E5:F6");
    for reference in ["B2", "F6"] {
        let p = cell(&mut s, reference);
        assert_eq!(right_click(&mut s, p), before, "B2:C3,E5:F6 and {reference}");
    }
    only(&mut s, "H8");
    // A link, a merged cell and an error in the selection.
    prepare(&mut s, |sheet| {
        vec![
            SheetCommand::SetHyperlink { sheet, range: one("C3"), link: Some(ibis_doc_model::sheet::Hyperlink { range: one("C3"), target: Some("https://example.com/".into()), location: None, tooltip: None }) },
            SheetCommand::Merge { sheet, range: CellRange { first_row: 4, last_row: 5, first_column: 2, last_column: 3 }, center: false },
        ]
    });
    s.click_cell("C8");
    s.enter("=1/0", "enter");
    select(&mut s, Axis::Columns, &[(1, 4)]);
    let before = selection(&mut s);
    for (reference, what) in [("C3", "a link"), ("C5", "a merged cell"), ("C8", "an error")] {
        let p = cell(&mut s, reference);
        assert_eq!(right_click(&mut s, p), before, "{what}");
    }
}

/// Column B and row 4.
fn mixed(s: &mut Scenario) -> Selection {
    let (b, four) = (s.header("B"), s.header("4"));
    s.click(b);
    s.dispatch_click_with(four, Modifiers::secondary_key());
    let got = selection(s);
    assert_eq!(got.0.len(), 2, "B:B,4:4");
    got
}

fn t06_mixed() {
    let mut s = book();
    let before = mixed(&mut s);
    for header in ["B", "4"] {
        let p = s.header(header);
        assert_eq!(right_click(&mut s, p), before, "{header}");
    }
    let p = s.header("D");
    assert_eq!(right_click(&mut s, p).0.len(), 1);
    assert_eq!(whole(&mut s, Axis::Columns), joined(&[(3, 3)]));
}

// ---- the commands ----

/// Where a command is given.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Header,
    MenuBar,
    Keys,
    Cell,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    InsertBefore,
    InsertAfter,
    Delete,
    Hide,
    Unhide,
    Size,
    Fit,
}

/// Gives `act` by `entry` on the selection. `inside`: a line selected, whose header or cell is pressed.
fn run(s: &mut Scenario, axis: Axis, act: Act, entry: Entry, inside: u32) {
    let id = |c, r| pick(axis, c, r);
    let none = || -> ! { panic!("{entry:?} has no {act:?}") };
    match entry {
        Entry::Header => {
            let item = match act {
                Act::InsertBefore => id("xlsx.header-insert-left", "xlsx.header-insert-above"),
                Act::InsertAfter => id("xlsx.header-insert-right", "xlsx.header-insert-below"),
                Act::Delete => id("xlsx.header-delete-columns", "xlsx.header-delete-rows"),
                Act::Hide => id("xlsx.header-hide-columns", "xlsx.header-hide-rows"),
                Act::Unhide => id("xlsx.header-unhide-columns", "xlsx.header-unhide-rows"),
                Act::Size => id("xlsx.header-column-width", "xlsx.header-row-height"),
                Act::Fit => id("xlsx.header-fit-columns", "xlsx.header-fit-rows"),
            };
            s.header_menu(&name(axis, inside), item);
        }
        Entry::MenuBar => s.menu(match act {
            Act::InsertBefore => id("xlsx.insert-column-left", "xlsx.insert-row-above"),
            Act::InsertAfter => id("xlsx.insert-column-right", "xlsx.insert-row-below"),
            Act::Delete => id("xlsx.delete-column", "xlsx.delete-row"),
            Act::Hide => id("xlsx.hide-columns", "xlsx.hide-rows"),
            Act::Unhide => id("xlsx.unhide-columns", "xlsx.unhide-rows"),
            Act::Size => id("xlsx.column-width", "xlsx.row-height"),
            Act::Fit => id("xlsx.autofit-column-width", "xlsx.autofit-row-height"),
        }),
        Entry::Keys => s.key(match act {
            Act::InsertBefore => "cmd-+",
            Act::Delete => "cmd--",
            Act::Hide => id("ctrl-0", "ctrl-9"),
            _ => none(),
        }),
        Entry::Cell => {
            let item = match act {
                Act::InsertBefore => "xlsx.cell-insert",
                Act::Delete => "xlsx.cell-delete",
                _ => none(),
            };
            let p = cell(s, &at(axis, inside, 2));
            s.right_click(p);
            s.key("escape");
            let entries = s.with(|e, _| e.cell_menu());
            let handler = crate::shell::scenario::find_item(&entries, item).and_then(|i| i.handler.clone()).expect("the cell's menu item");
            s.update(|e, window, cx| handler(e, window, cx));
        }
    }
    s.settle();
}

/// The ranges selected (in that order), and what the lines hold then.
type Case = (&'static [(u32, u32)], &'static [Option<u32>]);

const BEFORE: [Case; 4] = [
    (&[(1, 1), (3, 3)], &[Some(0), None, Some(1), Some(2), None, Some(3), Some(4)]),
    (&[(3, 3), (1, 1)], &[Some(0), None, Some(1), Some(2), None, Some(3), Some(4)]),
    (&[(1, 2), (5, 5)], &[Some(0), None, None, Some(1), Some(2), Some(3), Some(4), None, Some(5), Some(6)]),
    (&[(1, 1), (3, 4)], &[Some(0), None, Some(1), Some(2), None, None, Some(3), Some(4), Some(5)]),
];

const AFTER: [Case; 3] = [
    (&[(1, 1), (3, 3)], &[Some(0), Some(1), None, Some(2), Some(3), None, Some(4)]),
    (&[(3, 3), (1, 1)], &[Some(0), Some(1), None, Some(2), Some(3), None, Some(4)]),
    (&[(1, 1), (3, 4)], &[Some(0), Some(1), None, Some(2), Some(3), Some(4), None, None, Some(5)]),
];

const GONE: [Case; 4] = [
    (&[(1, 1), (3, 4)], &[Some(0), Some(2), Some(5), Some(6), Some(7), Some(8)]),
    (&[(3, 4), (1, 1)], &[Some(0), Some(2), Some(5), Some(6), Some(7), Some(8)]),
    (&[(1, 3)], &[Some(0), Some(4), Some(5), Some(6), Some(7), Some(8)]),
    (&[(0, 0), (2, 3), (6, 6)], &[Some(1), Some(4), Some(5), Some(7), Some(8)]),
];

/// Lines put in or taken out by `entry`: what the lines hold after it, the formulas that follow, one undo and one redo.
fn structure(entry: Entry, act: Act, cases: &[Case]) {
    for axis in AXES {
        for (ranges, want) in cases {
            let what = format!("{act:?} by {entry:?}, {axis:?} {ranges:?}");
            let mut s = book();
            // On a line before all of them (none of the cases inserts or deletes it, but for the one that takes out line 0): a formula on each line the cases move.
            let (kept, gone) = (want.iter().flatten().copied().max().unwrap(), ranges[0].0);
            for (k, i) in [(8, kept), (9, gone)] {
                s.click_cell(&at(axis, 9, k));
                s.enter(&format!("=LEN({})", at(axis, i, 0)), "enter");
            }
            select(&mut s, axis, ranges);
            let state = |s: &mut Scenario| (lines(s, axis, 12, 0), lines(s, axis, 12, 3));
            let (before, steps) = (state(&mut s), undo_len(&mut s));
            run(&mut s, axis, act, entry, ranges[0].0);
            assert_eq!(lines(&mut s, axis, want.len() as u32, 0), told(axis, 0, want), "{what}");
            assert_eq!(lines(&mut s, axis, want.len() as u32, 3), told(axis, 3, want), "{what}: along the line");
            let count: u32 = ranges.iter().map(|r| r.1 - r.0 + 1).sum();
            let last = if act == Act::Delete { 9 - count } else { 9 + count };
            let place = |i: u32| want.iter().position(|w| *w == Some(i)).map(|i| i as u32);
            let follows = s.formula(&at(axis, last, 8));
            assert_eq!(follows, Some(format!("LEN({})", at(axis, place(kept).unwrap(), 0))), "{what}: a reference follows its line");
            let follows = s.formula(&at(axis, last, 9));
            match place(gone) {
                Some(i) => assert_eq!(follows, Some(format!("LEN({})", at(axis, i, 0))), "{what}: a reference to a line selected"),
                None => assert!(follows.as_ref().is_some_and(|f| f.contains("#REF!")), "{what}: what it referred to is gone: {follows:?}"),
            }
            undo_and_redo(&mut s, steps, &before, state);
        }
    }
}

fn t07_insert_before() {
    structure(Entry::Header, Act::InsertBefore, &BEFORE);
}

fn t08_insert_after() {
    structure(Entry::Header, Act::InsertAfter, &AFTER);
}

fn t09_delete() {
    structure(Entry::Header, Act::Delete, &GONE);
    // The sizes, a format and a merged range of the lines taken out come back with one undo.
    for axis in AXES {
        let mut s = book();
        let (a, b) = (super::parse(&at(axis, 3, 5)), super::parse(&at(axis, 4, 6)));
        let bold = one(&at(axis, 1, 4));
        prepare(&mut s, move |sheet| {
            let mut out: Vec<SheetCommand> = [(1u32, 30.0), (3, 40.0), (5, 50.0)].map(|(i, size)| set_size(sheet, axis, i, size)).to_vec();
            out.push(SheetCommand::Merge { sheet, range: CellRange { first_row: a.1, last_row: b.1, first_column: a.0, last_column: b.0 }, center: false });
            out.push(SheetCommand::SetFormat { sheet, ranges: vec![bold], change: StyleChange::Bold(true) });
            out
        });
        select(&mut s, axis, &APART);
        let (before, steps) = (kept(&mut s), undo_len(&mut s));
        run(&mut s, axis, Act::Delete, Entry::Header, 3);
        assert_eq!(pt(sizes(&mut s, axis)[2]), 50.0, "{axis:?}: the size of a line that stays goes with it");
        assert_eq!(kept(&mut s).5, [], "{axis:?}: the merged range went with its lines");
        undo_and_redo(&mut s, steps, &before, kept);
    }
}

// ---- the sizes ----

fn sizes(s: &mut Scenario, axis: Axis) -> Vec<i64> {
    s.with(move |e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let (of, default) = pick(axis, (&sheet.columns, sheet.default_column), (&sheet.rows, sheet.default_row));
        (0..10).map(|i| of.get(i).copied().unwrap_or(default)).collect()
    })
}

fn pt(emu: i64) -> f64 {
    emu as f64 / ibis_doc_model::EMU_PER_POINT as f64
}

fn set_size(sheet: ibis_doc_model::SlideId, axis: Axis, i: u32, pt: f64) -> SheetCommand {
    SheetCommand::SetSize { sheet, axis, first: i, last: i, size: (pt * ibis_doc_model::EMU_PER_POINT as f64) as ibis_doc_model::Emu }
}

fn hidden(s: &mut Scenario, axis: Axis) -> Vec<u32> {
    sizes(s, axis).iter().enumerate().filter(|(_, v)| **v == 0).map(|(i, _)| i as u32).collect()
}

fn hide_by(entry: Entry) {
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        let (before, steps) = (sizes(&mut s, axis), undo_len(&mut s));
        run(&mut s, axis, Act::Hide, entry, 3);
        assert_eq!(hidden(&mut s, axis), [1, 3, 4], "hide by {entry:?}, {axis:?}");
        undo_and_redo(&mut s, steps, &before, |s| sizes(s, axis));
        if entry == Entry::Keys {
            continue;
        }
        // Lines 1 and 3 hidden; 0..=2 and 4..=6 selected: only 1 comes out.
        prepare(&mut s, move |sheet| [1, 3].map(|i| SheetCommand::SetHidden { sheet, axis, first: i, last: i, hidden: true }).to_vec());
        select(&mut s, axis, &[(0, 2), (4, 6)]);
        let (before, steps) = (sizes(&mut s, axis), undo_len(&mut s));
        run(&mut s, axis, Act::Unhide, entry, 4);
        assert_eq!(hidden(&mut s, axis), [3], "show by {entry:?}, {axis:?}: only what is in the selection");
        undo_and_redo(&mut s, steps, &before, |s| sizes(s, axis));
    }
}

fn t10_hide() {
    hide_by(Entry::Header);
}

/// The size panel's field: its text typed over, and Enter.
fn type_size(s: &mut Scenario, size: &str) {
    s.key("cmd-a");
    if size.is_empty() {
        s.key("backspace");
    } else {
        s.type_text(size);
    }
    s.key("enter");
}

fn size_by(entry: Entry) {
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        let (before, steps) = (sizes(&mut s, axis), undo_len(&mut s));
        run(&mut s, axis, Act::Size, entry, 1);
        type_size(&mut s, "20");
        let after = sizes(&mut s, axis);
        // A column's width is in characters of 6.4 pt, a row's height in points.
        for i in 0..10usize {
            if [1, 3, 4].contains(&i) {
                assert_eq!(pt(after[i]), pick(axis, 128.0, 20.0), "{entry:?} {axis:?}: line {i}");
            } else {
                assert_eq!(after[i], before[i], "{entry:?} {axis:?}: line {i} is as it was");
            }
        }
        s.key("escape");
        undo_and_redo(&mut s, steps, &before, |s| sizes(s, axis));
        // Of several sizes the field shows none, and Enter on it changes nothing.
        prepare(&mut s, move |sheet| vec![set_size(sheet, axis, 1, 64.0)]);
        select(&mut s, axis, &APART);
        let (before, steps) = (sizes(&mut s, axis), undo_len(&mut s));
        run(&mut s, axis, Act::Size, entry, 3);
        let shown = s.with(|e, cx| e.sheet_state().unwrap().panels.row_col_size.as_ref().expect("the panel").value.read(cx).value().to_string());
        assert_eq!(shown, "", "{entry:?} {axis:?}: sizes that differ");
        type_size(&mut s, "");
        assert_eq!((sizes(&mut s, axis), undo_len(&mut s)), (before, steps), "{entry:?} {axis:?}: nothing typed, nothing changed");
    }
}

fn t11_size() {
    size_by(Entry::Header);
}

fn fit_by(entry: Entry) {
    for axis in AXES {
        let mut s = book();
        // What each line is fitted to: the longer (the taller) the text, the larger.
        for (i, n) in [(1u32, 8u32), (2, 20), (3, 14), (4, 26)] {
            let reference = at(axis, i, 5);
            match axis {
                Axis::Columns => {
                    s.click_cell(&reference);
                    s.enter(&"W".repeat(n as usize), "enter");
                }
                Axis::Rows => prepare(&mut s, move |sheet| vec![SheetCommand::SetFormat { sheet, ranges: vec![one(&reference)], change: StyleChange::FontSize(1000 + n * 100) }]),
            }
        }
        prepare(&mut s, move |sheet| (1..=4).map(|i| set_size(sheet, axis, i, 22.0)).collect());
        // What each gets on its own is what it gets with the others.
        let mut alone = Vec::new();
        for i in [1u32, 3, 4] {
            select(&mut s, axis, &[(i, i)]);
            run(&mut s, axis, Act::Fit, Entry::MenuBar, i);
            alone.push(sizes(&mut s, axis)[i as usize]);
            s.key("cmd-z");
        }
        assert!(alone.iter().all(|v| pt(*v) != 22.0) && alone.iter().collect::<BTreeSet<_>>().len() == 3, "{axis:?}: each line its own size: {alone:?}");
        select(&mut s, axis, &APART);
        let (before, steps) = (sizes(&mut s, axis), undo_len(&mut s));
        run(&mut s, axis, Act::Fit, entry, 3);
        let after = sizes(&mut s, axis);
        assert_eq!(vec![after[1], after[3], after[4]], alone, "{entry:?} {axis:?}: each to its own contents");
        assert_eq!(after[2], before[2], "{entry:?} {axis:?}: the one between is as it was");
        undo_and_redo(&mut s, steps, &before, |s| sizes(s, axis));
    }
}

fn t12_autofit() {
    fit_by(Entry::Header);
}

// ---- clearing, the format, copying ----

fn bold(s: &mut Scenario, reference: &str) -> bool {
    let (column, row) = super::parse(reference);
    s.with(move |e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        sheet.cell(row, column).is_some_and(|c| sheet.styles[c.style as usize].bold)
    })
}

fn t13_clear_and_copy() {
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        let (before, steps) = (lines(&mut s, axis, 10, 2), undo_len(&mut s));
        s.header_menu(&name(axis, 1), "xlsx.header-clear");
        let want: Vec<Option<u32>> = (0..10).map(|i| (![1, 3, 4].contains(&i)).then_some(i)).collect();
        assert_eq!(lines(&mut s, axis, 10, 2), told(axis, 2, &want), "{axis:?}: cleared");
        undo_and_redo(&mut s, steps, &before, |s| lines(s, axis, 10, 2));

        prepare(&mut s, move |sheet| vec![SheetCommand::SetFormat { sheet, ranges: (0..6).map(|i| one(&at(axis, i, 2))).collect(), change: StyleChange::Bold(true) }]);
        let bolds = |s: &mut Scenario| (0..6).map(|i| bold(s, &at(axis, i, 2))).collect::<Vec<_>>();
        let (before, steps) = (bolds(&mut s), undo_len(&mut s));
        assert_eq!(before, [true; 6]);
        s.header_menu(&name(axis, 3), "xlsx.header-clear-formats");
        assert_eq!(bolds(&mut s), [true, false, true, false, false, true], "{axis:?}: the formats cleared");
        undo_and_redo(&mut s, steps, &before, bolds);

        // セルの書式設定 opened from the header's menu: a fill put on every range.
        s.header_menu(&name(axis, 4), pick(axis, "xlsx.header-format-columns", "xlsx.header-format-rows"));
        assert!(s.with(|e, _| e.wb().custom_format.is_some()), "{axis:?}: the dialog opens");
        s.update(|e, _, cx| {
            // リアルタイム更新 is a setting of the process: an earlier scenario may have turned it off.
            e.panel_set_live(true, cx);
            e.panel_change(StyleChange::Fill(Some(ibis_doc_model::Rgb::from_rgb(255, 255, 0))), cx);
        });
        let filled = s.with(move |e, _| {
            let sheet = sheet_of_slide(e.slide()).unwrap();
            (0..6)
                .map(|i| {
                    let (c, r) = super::parse(&at(axis, i, 2));
                    sheet.cell(r, c).is_some_and(|c| sheet.styles[c.style as usize].fill.is_some())
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(filled, [false, true, false, true, true, false], "{axis:?}: the fill is on every range");

        drop(s);
        // Copied, the lines stand side by side where they are pasted.
        let mut s = book();
        select(&mut s, axis, &APART);
        s.header_menu(&name(axis, 1), "xlsx.header-copy");
        s.click_cell(&at(axis, 13, 0));
        s.key("cmd-v");
        let pasted: Vec<String> = (13..17).map(|i| s.shown(&at(axis, i, 2))).collect();
        assert_eq!(pasted, told(axis, 2, &[Some(1), Some(3), Some(4), None]), "{axis:?}: pasted side by side");
    }
}

// ---- what is refused ----

type Everything = (Vec<(u32, u32, String, bool)>, Vec<i64>, Vec<i64>, Vec<(u32, u8)>, Vec<(u32, u8)>, Vec<CellRange>);

/// The sheet: its cells (with bold), its columns' and rows' sizes, their groups, and its merged ranges.
fn kept(s: &mut Scenario) -> Everything {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        (
            sheet.cells.iter().map(|c| (c.row, c.column, c.text.to_string(), sheet.styles[c.style as usize].bold)).filter(|c| !c.2.is_empty() || c.3).collect(),
            sheet.columns.iter().take(20).map(|v| *v as i64).collect(),
            sheet.rows.iter().take(20).map(|v| *v as i64).collect(),
            sheet.outline_columns.iter().map(|(a, b)| (*a, *b)).collect(),
            sheet.outline_rows.iter().map(|(a, b)| (*a, *b)).collect(),
            sheet.merges.clone(),
        )
    })
}

const SEVERAL: &str = "_xlsx.cannot-use-on-multiple-selections";
const OVERLAPPING: &str = "xlsx.selection.overlapping";

/// `item` of the header's menu on the selection: nothing changes, and the status bar says why (`why`, a text's id).
fn refused(s: &mut Scenario, header: &str, item: &str, why: &str) {
    s.update(|e, _, cx| {
        e.status = None;
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("kept".into()));
    });
    let (before, steps) = (kept(s), undo_len(s));
    s.header_menu(header, item);
    assert_eq!(s.with(|e, _| e.status.clone().map(|t| t.to_string())), Some(text(why).to_string()), "{item}: it says so");
    assert_eq!(kept(s), before, "{item}: the sheet is as it was");
    assert_eq!(undo_len(s), steps, "{item}: nothing to undo");
    let clipboard = s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(clipboard.as_deref(), Some("kept"), "{item}: the clipboard is as it was");
}

fn t14_refused() {
    for axis in AXES {
        let item = |c, r| pick(axis, c, r);
        let mut s = book();
        select(&mut s, axis, &APART);
        let header = name(axis, 3);
        refused(&mut s, &header, "xlsx.header-cut", SEVERAL);
        refused(&mut s, &header, "xlsx.copy-as-picture", SEVERAL);
        refused(&mut s, &header, item("xlsx.header-group-columns", "xlsx.header-group-rows"), SEVERAL);
        prepare(&mut s, move |sheet| vec![SheetCommand::Group { sheet, axis, first: 1, last: 4 }]);
        select(&mut s, axis, &APART);
        refused(&mut s, &header, item("xlsx.header-ungroup-columns", "xlsx.header-ungroup-rows"), SEVERAL);
        drop(s);
        // One range is grouped as before.
        let mut s = book();
        select(&mut s, axis, &[(1, 3)]);
        s.header_menu(&name(axis, 2), item("xlsx.header-group-columns", "xlsx.header-group-rows"));
        let levels = kept(&mut s);
        assert_eq!(pick(axis, levels.3, levels.4), [(1, 1), (2, 1), (3, 1)], "{axis:?}: one range is grouped");

        drop(s);
        // Lines of both ways, and ranges that share a line.
        let mut s = book();
        mixed(&mut s);
        let header = item("B", "4");
        for it in [item("xlsx.header-insert-left", "xlsx.header-insert-above"), item("xlsx.header-insert-right", "xlsx.header-insert-below"), item("xlsx.header-delete-columns", "xlsx.header-delete-rows")] {
            refused(&mut s, header, it, OVERLAPPING);
        }
        refused(&mut s, header, "xlsx.header-copy", SEVERAL);
        s.update(move |e, _, cx| {
            let end = e.sheet_extent(e.current_sheet().unwrap().1);
            let range = |a, b| match axis {
                Axis::Columns => CellRange { first_row: 0, last_row: end.1 - 1, first_column: a, last_column: b },
                Axis::Rows => CellRange { first_row: a, last_row: b, first_column: 0, last_column: end.0 - 1 },
            };
            e.set_selected_ranges(&[range(1, 2), range(2, 3)]);
            cx.notify();
        });
        for it in [item("xlsx.header-insert-left", "xlsx.header-insert-above"), item("xlsx.header-delete-columns", "xlsx.header-delete-rows")] {
            refused(&mut s, &name(axis, 2), it, OVERLAPPING);
        }
        // Hiding does each line once, as Excel does.
        s.header_menu(&name(axis, 2), item("xlsx.header-hide-columns", "xlsx.header-hide-rows"));
        assert_eq!(hidden(&mut s, axis), [1, 2, 3], "{axis:?}: hidden once each");
    }
}

fn t15_entries() {
    for entry in [Entry::MenuBar, Entry::Keys, Entry::Cell] {
        structure(entry, Act::InsertBefore, &BEFORE);
        structure(entry, Act::Delete, &GONE);
    }
    structure(Entry::MenuBar, Act::InsertAfter, &AFTER);
    hide_by(Entry::MenuBar);
    hide_by(Entry::Keys);
    size_by(Entry::MenuBar);
    fit_by(Entry::MenuBar);
    // The line after a header dragged: every selected line gets the size, as in Excel.
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        let before = sizes(&mut s, axis);
        let from = s.header_line(&name(axis, 3));
        s.drag(from, pick(axis, (from.0 + 30., from.1), (from.0, from.1 + 30.)));
        let after = sizes(&mut s, axis);
        assert!(after[3] > before[3] && after[1] == after[3] && after[4] == after[3], "{axis:?}: every selected line is dragged: {after:?}");
        assert_eq!((after[0], after[2], after[5]), (before[0], before[2], before[5]), "{axis:?}: no other line");
    }
}

// ---- the finger ----

fn t16_long_press() {
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        let before = selection(&mut s);
        for i in [1, 3] {
            let p = s.header(&name(axis, i));
            s.finger_long_press(p, 600);
            assert!(menu_open(&mut s), "{axis:?}: the menu opens");
            assert_eq!(selection(&mut s), before, "{axis:?}: held on {}", name(axis, i));
            s.key("escape");
            assert_eq!(selection(&mut s), before, "{axis:?}: and after the menu");
        }
        let p = cell(&mut s, &at(axis, 3, 3));
        s.finger_long_press(p, 600);
        assert!(menu_open(&mut s), "{axis:?}: the cell's menu opens");
        assert_eq!(selection(&mut s), before, "{axis:?}: held on a cell of the selection");
        s.key("escape");
        let p = s.header(&name(axis, 2));
        s.finger_long_press(p, 600);
        assert!(menu_open(&mut s));
        assert_eq!(whole(&mut s, axis), joined(&[(2, 2)]), "{axis:?}: held outside");
        assert_eq!(selection(&mut s).0.len(), 1);
    }
}

// ---- nothing else, the edges ----

fn t17_nothing_else() {
    for axis in AXES {
        for act in [Act::InsertBefore, Act::Delete, Act::Hide, Act::Size] {
            let mut s = book();
            let marked = one(&at(axis, 2, 3));
            prepare(&mut s, move |sheet| {
                vec![
                    SheetCommand::Freeze { sheet, frozen: Some((1, 1)) },
                    set_size(sheet, axis, 0, 33.0),
                    set_size(sheet, axis, 2, 44.0),
                    set_size(sheet, axis, 5, 55.0),
                    SheetCommand::Group { sheet, axis, first: 6, last: 7 },
                    SheetCommand::SetHidden { sheet, axis, first: 8, last: 8, hidden: true },
                    SheetCommand::SetFormat { sheet, ranges: vec![marked], change: StyleChange::Bold(true) },
                ]
            });
            let frozen = |s: &mut Scenario| s.with(|e, _| sheet_of_slide(e.slide()).unwrap().frozen);
            let before = (kept(&mut s), frozen(&mut s));
            select(&mut s, axis, &APART);
            run(&mut s, axis, act, Entry::Header, 3);
            if act == Act::Size {
                type_size(&mut s, "25");
            }
            let after = (kept(&mut s), frozen(&mut s));
            assert_eq!(after.1, before.1, "{act:?} {axis:?}: the frozen panes");
            // Where line `i` of the book stands now.
            let place = |i: u32| match act {
                Act::InsertBefore => i + APART.iter().filter(|r| r.0 <= i).map(|r| r.1 - r.0 + 1).sum::<u32>(),
                Act::Delete => i - APART.iter().filter(|r| r.1 < i).map(|r| r.1 - r.0 + 1).sum::<u32>(),
                _ => i,
            };
            // The sizes and the groups of the lines, and the sizes of the other way.
            let of = |k: &Everything| pick(axis, (k.1.clone(), k.3.clone(), k.2.clone()), (k.2.clone(), k.4.clone(), k.1.clone()));
            let (was, now) = (of(&before.0), of(&after.0));
            let level = |g: &[(u32, u8)], i: u32| g.iter().find(|l| l.0 == i).map(|l| l.1);
            for i in [0u32, 2, 5, 6, 7, 8, 9] {
                let to = place(i);
                assert_eq!(now.0[to as usize], was.0[i as usize], "{act:?} {axis:?}: the size of line {i}");
                assert_eq!(level(&now.1, to), level(&was.1, i), "{act:?} {axis:?}: the group of line {i}");
                assert_eq!(s.shown(&at(axis, to, 1)), at(axis, i, 1), "{act:?} {axis:?}: line {i}");
            }
            assert!(bold(&mut s, &at(axis, place(2), 3)), "{act:?} {axis:?}: the format of a line not selected");
            assert_eq!(now.2, was.2, "{act:?} {axis:?}: the sizes of the other way");
        }
    }
}

fn t18_edges() {
    // A sheet of one cell, and an empty one: lines past the data.
    for cells in [1, 0] {
        for axis in AXES {
            let mut s = if cells == 0 { Scenario::new_document(ibis_formats::Kind::Workbook) } else { book_of(1, 1) };
            s.size(1200., 800.);
            select(&mut s, axis, &APART);
            let before = selection(&mut s);
            let p = s.header(&name(axis, 3));
            assert_eq!(right_click(&mut s, p), before, "{cells} cell, {axis:?}");
            run(&mut s, axis, Act::Hide, Entry::Header, 3);
            assert_eq!(hidden(&mut s, axis), [1, 3, 4], "{cells} cell, {axis:?}");
        }
    }
    for axis in AXES {
        // The last line Excel has.
        let mut s = book();
        let last = pick(axis, "XFD1", "A1048576");
        s.update(move |e, window, cx| e.go_to_reference(last, window, cx));
        s.settle();
        let i = pick(axis, 16_383, 1_048_575);
        let p = s.header(&name(axis, i));
        assert_eq!(right_click(&mut s, p).1, Some(pick(axis, (i, 0), (0, i))), "{axis:?}: the last line");
        run(&mut s, axis, Act::Delete, Entry::Header, i);
        assert_eq!(lines(&mut s, axis, 5, 0), told(axis, 0, &[Some(0), Some(1), Some(2), Some(3), Some(4)]), "{axis:?}: the last line deleted");

        drop(s);
        // Across a hidden line: it goes with its range.
        let mut s = book();
        prepare(&mut s, move |sheet| vec![SheetCommand::SetHidden { sheet, axis, first: 2, last: 2, hidden: true }]);
        select(&mut s, axis, &[(1, 3), (5, 5)]);
        let before = selection(&mut s);
        let p = s.header(&name(axis, 3));
        assert_eq!(right_click(&mut s, p), before, "{axis:?}: across a hidden line");
        run(&mut s, axis, Act::Delete, Entry::Header, 3);
        assert_eq!(lines(&mut s, axis, 4, 0), told(axis, 0, &[Some(0), Some(4), Some(6), Some(7)]), "{axis:?}: across a hidden line, deleted");

        drop(s);
        // The headers of the frozen panes.
        let mut s = book();
        prepare(&mut s, |sheet| vec![SheetCommand::Freeze { sheet, frozen: Some((2, 2)) }]);
        select(&mut s, axis, &APART);
        let before = selection(&mut s);
        for i in [1, 4] {
            let p = s.header(&name(axis, i));
            assert_eq!(right_click(&mut s, p), before, "{axis:?}: frozen panes");
        }

        drop(s);
        // The limited grid (#273): lines put in and taken out for two ranges move its edge by all of them.
        limited(true);
        let mut s = super::new_sheet();
        let caps = |s: &mut Scenario| s.with(|e, _| e.grid_caps());
        let was = caps(&mut s);
        select(&mut s, axis, &APART);
        let before = selection(&mut s);
        let p = s.header(&name(axis, 3));
        assert_eq!(right_click(&mut s, p), before, "{axis:?}: the limited grid");
        run(&mut s, axis, Act::InsertBefore, Entry::Header, 3);
        assert_eq!(caps(&mut s), pick(axis, (was.0 + 3, was.1), (was.0, was.1 + 3)), "{axis:?}: three lines more");
        s.key("cmd-z");
        assert_eq!(caps(&mut s), was, "{axis:?}: undone");
        limited(false);
    }
    // Right to left.
    let mut s = book();
    prepare(&mut s, |sheet| vec![SheetCommand::SetRightToLeft { sheet, on: true }]);
    select(&mut s, Axis::Columns, &APART);
    let before = selection(&mut s);
    for i in [1, 3, 4] {
        let p = s.header(&name(Axis::Columns, i));
        assert_eq!(right_click(&mut s, p), before, "right to left");
    }
    run(&mut s, Axis::Columns, Act::Delete, Entry::Header, 4);
    assert_eq!(lines(&mut s, Axis::Columns, 3, 0), told(Axis::Columns, 0, &[Some(0), Some(2), Some(5)]), "right to left");
}

fn limited(on: bool) {
    use crate::shell::settings_dialog::{LIMITED_GRID_KEY, note_limited_grid_changed};
    if on {
        crate::shell::settings::set(LIMITED_GRID_KEY, "1");
    } else {
        crate::shell::settings::remove(LIMITED_GRID_KEY);
    }
    note_limited_grid_changed();
}

fn t19_protected() {
    for axis in AXES {
        for act in [Act::InsertBefore, Act::InsertAfter, Act::Delete, Act::Hide, Act::Unhide, Act::Fit, Act::Size] {
            let mut s = book();
            prepare(&mut s, |sheet| {
                let protection = SheetProtection { allowed: ProtectionAllowed { select_locked: true, select_unlocked: true, ..Default::default() }, ..Default::default() };
                vec![SheetCommand::SetProtection { sheet, protection: Some(protection) }]
            });
            select(&mut s, axis, &APART);
            let selected = selection(&mut s);
            let p = s.header(&name(axis, 3));
            assert_eq!(right_click(&mut s, p), selected, "{axis:?}: the selection stays");
            let (before, steps) = (kept(&mut s), undo_len(&mut s));
            run(&mut s, axis, act, Entry::Header, 3);
            if act == Act::Size && s.with(|e, _| e.sheet_state().unwrap().panels.row_col_size.is_some()) {
                type_size(&mut s, "25");
            }
            assert_eq!((kept(&mut s), undo_len(&mut s)), (before, steps), "{act:?} {axis:?}");
        }
    }
}

fn t20_saved() {
    for axis in AXES {
        let mut s = book();
        select(&mut s, axis, &APART);
        run(&mut s, axis, Act::Delete, Entry::Header, 3);
        select(&mut s, axis, &[(0, 0), (2, 2)]);
        run(&mut s, axis, Act::Size, Entry::Header, 2);
        // 21 pt are 28 pixels: a file's row height is read to the pixel.
        type_size(&mut s, "21");
        s.key("escape");
        select(&mut s, axis, &[(1, 1), (4, 5)]);
        run(&mut s, axis, Act::Hide, Entry::Header, 4);
        let (cells, size) = (lines(&mut s, axis, 8, 0), sizes(&mut s, axis));
        s.save_as("saved.xlsx");
        s.reload_saved();
        assert_eq!(lines(&mut s, axis, 8, 0), cells, "{axis:?}: the lines");
        assert_eq!(hidden(&mut s, axis), [1, 4, 5], "{axis:?}: hidden");
        let again = sizes(&mut s, axis);
        // A width is written in 1/256 of a digit.
        for i in [0usize, 2] {
            assert!((pt(again[i]) - pt(size[i])).abs() < 0.5, "{axis:?}: the size of line {i}: {} {}", pt(size[i]), pt(again[i]));
        }
    }
}

fn t21_menu() {
    for axis in AXES {
        // A press on the tool bar, the sheet's tabs' row and the sheet closes the menu; the first two leave the selection.
        for (what, p) in [("the tool bar", Some((1250., 60.))), ("the foot of the window", Some((900., 890.))), ("the sheet", None)] {
            let mut s = book();
            select(&mut s, axis, &APART);
            let before = selection(&mut s);
            let header = s.header(&name(axis, 3));
            s.right_click(header);
            assert!(menu_open(&mut s), "{what}");
            let at_sheet = p.is_none();
            let p = p.unwrap_or_else(|| cell(&mut s, "H8"));
            s.click(p);
            assert!(!menu_open(&mut s), "{axis:?}: a click on {what} closes it");
            if !at_sheet {
                assert_eq!(selection(&mut s), before, "{axis:?}: {what}");
            }
        }
        // The keys: down to Delete (its place among the items that can be chosen) and Enter.
        let mut s = book();
        select(&mut s, axis, &APART);
        let place = s.with(move |e, _| {
            let want = pick(axis, "xlsx.header-delete-columns", "xlsx.header-delete-rows");
            e.header_menu(axis)
                .iter()
                .filter(|m| match m {
                    MenuEntry::Item(i) => i.enabled(),
                    MenuEntry::Submenu(_) => true,
                    _ => false,
                })
                .position(|m| matches!(m, MenuEntry::Item(i) if i.id == want))
                .expect("Delete is in the menu")
        });
        let header = s.header(&name(axis, 3));
        s.right_click(header);
        for _ in 0..=place {
            s.key("down");
        }
        s.key("enter");
        assert!(!menu_open(&mut s), "{axis:?}: Enter closes it");
        assert_eq!(lines(&mut s, axis, 3, 0), told(axis, 0, &[Some(0), Some(2), Some(5)]), "{axis:?}: chosen by the keys");
    }
}

/// What an item of the header's menu does to a selection of several ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// All of them.
    Every,
    /// Refused, and it says so.
    Refused,
    /// The active cell only.
    Active,
}

/// T22: every item is in this table; one added later has to be put in it (and what it does to several ranges thought of, and tested above).
fn t22_classified() {
    let table = |id: &str| {
        Some(match id {
            "xlsx.header-copy" | "xlsx.header-clear" | "xlsx.header-clear-formats" => Reach::Every,
            "xlsx.header-insert-left" | "xlsx.header-insert-above" | "xlsx.header-insert-right" | "xlsx.header-insert-below" => Reach::Every,
            "xlsx.header-delete-columns" | "xlsx.header-delete-rows" | "xlsx.header-format-columns" | "xlsx.header-format-rows" => Reach::Every,
            "xlsx.header-column-width" | "xlsx.header-row-height" | "xlsx.header-fit-columns" | "xlsx.header-fit-rows" => Reach::Every,
            "xlsx.header-hide-columns" | "xlsx.header-hide-rows" | "xlsx.header-unhide-columns" | "xlsx.header-unhide-rows" => Reach::Every,
            "xlsx.header-cut" | "xlsx.copy-as-picture" => Reach::Refused,
            "xlsx.header-group-columns" | "xlsx.header-group-rows" | "xlsx.header-ungroup-columns" | "xlsx.header-ungroup-rows" => Reach::Refused,
            // How many lines is asked for one place (#273): one number cannot be the count of several ranges.
            "xlsx.header-insert-left-n" | "xlsx.header-insert-above-n" | "xlsx.header-insert-right-n" | "xlsx.header-insert-below-n" => Reach::Refused,
            "xlsx.header-paste" | "xlsx.paste-special" | "xlsx.header-page-break" => Reach::Active,
            _ => return None,
        })
    };
    limited(true);
    for axis in AXES {
        let mut s = super::new_sheet();
        select(&mut s, axis, &APART);
        let entries: Vec<&'static str> = s.with(move |e, _| {
            e.header_menu(axis)
                .iter()
                .filter_map(|m| match m {
                    MenuEntry::Item(i) => Some(i.id),
                    MenuEntry::Submenu(x) => Some(x.id),
                    _ => None,
                })
                .collect()
        });
        assert!(entries.len() >= 18, "{entries:?}");
        let unknown: Vec<_> = entries.iter().filter(|id| table(id).is_none()).collect();
        assert!(unknown.is_empty(), "{axis:?}: not classified: {unknown:?}");
        for id in entries.iter().filter(|id| table(id) == Some(Reach::Refused)) {
            refused(&mut s, &name(axis, 3), id, SEVERAL);
        }
    }
    limited(false);
}
