// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The sheet filter whose range is its heading row only (`<autoFilter ref="A2:S2"/>`), and the ▼ panel without OK and キャンセル while
//! リアルタイム更新 is on (tasks/doc/test-design/K0299-K0300.md). The books are made here (no one's data): a heading row, 10 rows of
//! data, a blank row, and 2 rows after it; with or without a title row above the heading; the filter made on the heading row only, saved and
//! opened again (the range is read from the file, as the user's book is).

use super::SheetSteps;
use crate::ext::*;
use crate::filter::LIVE_UPDATE_KEY;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe as buttons;
use ibis_doc_model::sheet_calc::sheet_of_slide;
use std::collections::BTreeSet;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::filter_header_only_g01_the_book_is_the_users_shape", g01_the_book_is_the_users_shape),
        ("xlsx::filter_header_only_g02_a_range_with_its_data_is_as_before", g02_a_range_with_its_data_is_as_before),
        ("xlsx::filter_header_only_g03_nothing_below_the_heading_changes_nothing", g03_nothing_below_the_heading_changes_nothing),
        ("xlsx::filter_header_only_g04_live_off_shows_ok_and_cancel", g04_live_off_shows_ok_and_cancel),
        ("xlsx::filter_header_only_g05_live_on_enter_keeps_escape_takes_back", g05_live_on_enter_keeps_escape_takes_back),
        ("xlsx::filter_header_only_h01_the_list_has_the_rows_under_the_heading", h01_the_list_has_the_rows_under_the_heading),
        ("xlsx::filter_header_only_h02_the_list_of_numbers_and_dates", h02_the_list_of_numbers_and_dates),
        ("xlsx::filter_header_only_h03_untick_then_ok_hides_those_rows_only", h03_untick_then_ok_hides_those_rows_only),
        ("xlsx::filter_header_only_h04_live_untick_shows_at_once", h04_live_untick_shows_at_once),
        ("xlsx::filter_header_only_h05_sort_ascending_sorts_the_data_rows", h05_sort_ascending_sorts_the_data_rows),
        ("xlsx::filter_header_only_h06_sort_descending_sorts_the_data_rows", h06_sort_descending_sorts_the_data_rows),
        ("xlsx::filter_header_only_h07_the_last_column_lists_its_values", h07_the_last_column_lists_its_values),
        ("xlsx::filter_header_only_h08_another_columns_filter_narrows_the_list", h08_another_columns_filter_narrows_the_list),
        ("xlsx::filter_header_only_h09_undo_and_redo", h09_undo_and_redo),
        ("xlsx::filter_header_only_h10_saved_and_opened_again", h10_saved_and_opened_again),
        ("xlsx::filter_header_only_h11_a_blank_cell_inside_the_data_is_listed", h11_a_blank_cell_inside_the_data_is_listed),
        ("xlsx::filter_header_only_h12_the_gap_filled_joins_the_rows_after", h12_the_gap_filled_joins_the_rows_after),
        ("xlsx::filter_header_only_l01_live_on_no_ok_or_cancel_on_every_kind_of_arrow", l01_live_on_no_ok_or_cancel_on_every_kind_of_arrow),
        ("xlsx::filter_header_only_l02_switching_live_while_open", l02_switching_live_while_open),
        ("xlsx::filter_header_only_l03_table_live_on_no_ok_or_cancel", l03_table_live_on_no_ok_or_cancel),
    ]
}

pub(super) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const NAMES: [&str; 4] = ["佐藤", "鈴木", "高橋", "田中"]; // i18n-ok (test data)
const AFTER: &str = "後続"; // i18n-ok (test data)
const COLUMNS: u32 = 19; // A:S, as the user's first sheet
const DATA: u32 = 10;

/// The shape of a book of the design (2.1).
#[derive(Clone, Copy)]
struct Shape {
    /// A title row above the heading (heading on row 2, as A2:S2).
    title: bool,
    /// The data rows (0: the heading only).
    data: u32,
    /// The 名前 of the 5th data row left blank (the other cells of that row filled).
    blank_name: bool,
}

const PLAIN: Shape = Shape { title: false, data: DATA, blank_name: false };
const TITLED: Shape = Shape { title: true, data: DATA, blank_name: false };

impl Shape {
    /// The heading's row (0-based).
    fn head(self) -> u32 {
        u32::from(self.title)
    }
    /// The data rows (0-based), under the heading.
    fn rows(self) -> std::ops::RangeInclusive<u32> {
        self.head() + 1..=self.head() + self.data
    }
    /// The 2 rows after the blank row.
    fn after(self) -> [u32; 2] {
        let gap = self.head() + self.data + 1;
        [gap + 1, gap + 2]
    }
}

fn name_of(i: u32, shape: Shape) -> String {
    if shape.blank_name && i == 4 { String::new() } else { NAMES[(i % 4) as usize].to_string() }
}

fn csv(shape: Shape) -> String {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let mut csv = String::new();
    if shape.title {
        csv.push_str("集計表\n"); // i18n-ok (test data)
    }
    let mut head = vec!["名前".to_string(), "金額".into(), "日付".into(), "区分".into()]; // i18n-ok (test data)
    head.extend((5..=COLUMNS).map(|c| format!("列{c}"))); // i18n-ok (test data)
    csv.push_str(&head.join(","));
    csv.push('\n');
    let row = |name: String, amount: u32, day: u32, kind: &str, i: u32| {
        let mut cells = vec![name, amount.to_string(), format!("2026/10/{day}"), kind.to_string()];
        cells.extend((5..=COLUMNS).map(|c| format!("v{c}-{}", i % 3)));
        cells.join(",") + "\n"
    };
    for i in 0..shape.data {
        // 金額: 10 different amounts, not in order (3 7 1 5 9 ... × 100).
        csv.push_str(&row(name_of(i, shape), ((i * 3 + 3) % 10 + 1) * 100, i + 1, if i % 3 == 0 { "A" } else { "B" }, i));
    }
    if shape.data > 0 {
        csv.push('\n');
        for i in 0..2 {
            csv.push_str(&row(AFTER.into(), 9000 + i, 28, "A", i));
        }
    }
    let name = format!("filter-header-only-{}-{}-{}.csv", shape.title, shape.data, shape.blank_name);
    crate::shell::scenario::write_input(dir.join(&name), csv).unwrap();
    format!("target/scenario-input/{name}")
}

/// The book of `shape`: the sheet's filter on the heading row only (A1:S1 or A2:S2), saved as xlsx and opened again.
fn book(shape: Shape) -> Scenario {
    use ibis_doc_model::{AutoFilter, CellRange, Command, SheetCommand};
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = Scenario::open(&csv(shape));
    let head = shape.head();
    s.update(move |e, _, cx| {
        let sheet = e.current_slide;
        let range = CellRange { first_row: head, last_row: head, first_column: 0, last_column: COLUMNS - 1 };
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetAutoFilter { sheet, filter: Some(AutoFilter { range, columns: Vec::new() }) })], cx);
    });
    let path = s.save_as(&format!("filter-header-only-{}-{}-{}.xlsx", shape.title, shape.data, shape.blank_name));
    drop(s);
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1900., 1000.);
    // A cell outside the filter's range that stays in view: T20 did on a Mac (72 px an inch at 100%), but on Windows (96, #431) column T lies past
    // 1900 px, so selecting it scrolled the sheet sideways and the ▼ of A and B left the window (G03 failed there only).
    s.click_cell("A20");
    s.settle();
    s
}

/// The sheet's filter range (first row, last row, last column).
fn range(s: &mut Scenario) -> Option<(u32, u32, u32)> {
    s.with(|e, _| sheet_of_slide(e.slide()).unwrap().auto_filter.as_ref().map(|f| (f.range.first_row, f.range.last_row, f.range.last_column)))
}

fn text(s: &mut Scenario, row: u32, column: u32) -> String {
    s.with(move |e, _| sheet_of_slide(e.slide()).unwrap().cell(row, column).map_or(String::new(), |c| c.text.clone()))
}

fn is_shown(s: &mut Scenario, row: u32) -> bool {
    s.with(move |e, _| sheet_of_slide(e.slide()).unwrap().rows.get(row as usize).is_none_or(|h| *h > 0))
}

/// Every cell of rows 0..=last, row by row.
fn cells(s: &mut Scenario, last: u32) -> Vec<Vec<String>> {
    (0..=last).map(|r| (0..COLUMNS).map(|c| text(s, r, c)).collect()).collect()
}

/// Click the ▼ of `column` on the heading row `head`.
fn arrow(s: &mut Scenario, column: u32, head: u32) {
    // A column past the window's right edge (S at 96 px an inch, Windows) is brought into view first, by selecting its cell under the rows used.
    let width = s.update(|_, window, _| f32::from(window.viewport_size().width));
    if s.with(move |e, _| e.cell_corner(column, head)).is_none_or(|c| f32::from(c.x) > width || f32::from(c.x) < 0.0) {
        s.click_cell(&format!("{}20", ibis_doc_model::cell_name(column, 0).trim_end_matches('1')));
        s.settle();
    }
    let corner = s.with(move |e, _| e.cell_corner(column, head)).unwrap();
    s.click((f32::from(corner.x) - 6.0, f32::from(corner.y) - 6.0));
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "the ▼ of column {column} on row {} opens its panel", head + 1);
}

fn click(s: &mut Scenario, id: &str) {
    s.settle();
    buttons::click(s, id);
    s.settle();
}

/// The values the open panel lists (without すべて選択).
fn listed(s: &mut Scenario) -> BTreeSet<String> {
    s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().values.iter().cloned().collect())
}

fn tick(s: &mut Scenario, value: &str) {
    let at = s.with(|e, cx| {
        let p = e.wb().filter_panel.as_ref().unwrap();
        let list = p.shown(&p.search.read(cx).value());
        list.iter().position(|v| v == value).unwrap_or_else(|| panic!("{value:?} is not in the list {list:?}")) + 1
    });
    click(s, &format!("filter-value-{at}"));
}

fn live(s: &mut Scenario) -> bool {
    s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().live)
}

fn set_live(s: &mut Scenario, on: bool) {
    if live(s) != on {
        click(s, "filter-live-update");
    }
    assert_eq!(live(s), on);
}

fn closed(s: &mut Scenario) {
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_none()), "the panel is closed");
}

/// The probes drawn in the next frame only (what the last frame drew is forgotten first).
fn redraw(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(buttons::bounds("filter-live-update").is_some(), "the panel was drawn again");
}

fn names_of(shape: Shape) -> BTreeSet<String> {
    (0..shape.data).map(|i| name_of(i, shape)).collect()
}

/// G01 (guard): the books are the user's shape: the range read back is the heading row only, the data under it, a blank row, 2 rows after it.
pub(crate) fn g01_the_book_is_the_users_shape() {
    for shape in [PLAIN, TITLED] {
        let mut s = book(shape);
        let head = shape.head();
        assert_eq!(range(&mut s), Some((head, head, COLUMNS - 1)), "the filter is the heading row only, read from the file");
        assert_eq!(text(&mut s, head, 0), "名前"); // i18n-ok (test data)
        assert_eq!(text(&mut s, *shape.rows().end(), 0), name_of(DATA - 1, shape));
        assert!((0..COLUMNS).all(|c| text(&mut s, *shape.rows().end() + 1, c).is_empty()), "the blank row");
        assert_eq!(text(&mut s, shape.after()[0], 0), AFTER);
    }
}

/// G02 (guard, 触っていない設定): a filter on the heading and its data (A1:S11) lists and sorts as before.
pub(crate) fn g02_a_range_with_its_data_is_as_before() {
    let mut s = Scenario::open(&csv(PLAIN));
    s.size(1900., 1000.);
    s.click_cell("A1");
    s.menu("xlsx.filter");
    assert_eq!(range(&mut s).map(|r| (r.0, r.1)), Some((0, DATA)), "the filter made from A1 covers the data up to the blank row");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    assert_eq!(listed(&mut s), names_of(PLAIN));
    s.key("escape");
    closed(&mut s);
}

/// G03 (guard, 端): the heading row with nothing under it: the panel lists nothing, a sort changes no cell, nothing fails.
pub(crate) fn g03_nothing_below_the_heading_changes_nothing() {
    let shape = Shape { title: false, data: 0, blank_name: false };
    let mut s = book(shape);
    let before = cells(&mut s, 3);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 1, 0);
    assert!(listed(&mut s).iter().all(|v| v.is_empty()), "nothing but (空白) at most");
    click(&mut s, "filter-asc");
    s.key("enter");
    closed(&mut s);
    assert_eq!(cells(&mut s, 3), before);
}

/// G04 (guard): リアルタイム更新 off: OK and キャンセル are there, under the box.
pub(crate) fn g04_live_off_shows_ok_and_cancel() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
    let mut s = Scenario::open(&csv(PLAIN));
    s.size(1900., 1000.);
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let _probe = buttons::Probe::new();
    for column in 0..3 {
        arrow(&mut s, column, 0);
        assert!(!live(&mut s));
        redraw(&mut s);
        let (live_box, ok, cancel) = (buttons::bounds("filter-live-update").unwrap(), buttons::bounds("filter-ok"), buttons::bounds("filter-cancel"));
        assert!(ok.is_some_and(|b| b.top() >= live_box.bottom()) && cancel.is_some(), "column {column}: OK {ok:?} and キャンセル {cancel:?} under the box");
        click(&mut s, "filter-cancel");
        closed(&mut s);
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// G05 (guard): リアルタイム更新 on: Enter keeps what the panel shows, Esc takes it back (the keys stay when the buttons go).
pub(crate) fn g05_live_on_enter_keeps_escape_takes_back() {
    for (key, kept) in [("enter", true), ("escape", false)] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
        let mut s = Scenario::open(&csv(PLAIN));
        s.size(1900., 1000.);
        s.click_cell("A1");
        s.menu("xlsx.filter");
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0, 0);
        assert!(live(&mut s));
        tick(&mut s, NAMES[0]);
        assert!(!is_shown(&mut s, 1), "live: row 2 (佐藤) hidden at once");
        s.key(key);
        closed(&mut s);
        assert_eq!(!is_shown(&mut s, 1), kept, "{key}: the hidden row kept {kept}");
    }
}

/// H01: the ▼ lists the values of the rows under the heading, up to the blank row (not the rows after it); heading on row 1 and on row 2.
pub(crate) fn h01_the_list_has_the_rows_under_the_heading() {
    for shape in [PLAIN, TITLED] {
        let mut s = book(shape);
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0, shape.head());
        assert_eq!(listed(&mut s), names_of(shape), "title row {}: the names of the data rows, not {AFTER}", shape.title);
        s.key("escape");
        closed(&mut s);
        assert_eq!(range(&mut s).map(|r| r.0), Some(shape.head()), "the heading stays where it was");
    }
}

/// H02: a number column and a date column list their 10 values.
pub(crate) fn h02_the_list_of_numbers_and_dates() {
    let mut s = book(PLAIN);
    let _probe = buttons::Probe::new();
    for column in [1, 2] {
        arrow(&mut s, column, 0);
        let want: BTreeSet<String> = PLAIN.rows().map(|r| text(&mut s, r, column)).collect();
        assert_eq!(want.len(), DATA as usize);
        assert_eq!(listed(&mut s), want, "column {column}");
        s.key("escape");
        closed(&mut s);
    }
}

/// H03: 佐藤 unticked, OK (リアルタイム更新 off): the 佐藤 rows are hidden; the other data rows, the heading, the title and the rows after the
/// blank row still show; no cell moves.
pub(crate) fn h03_untick_then_ok_hides_those_rows_only() {
    for shape in [PLAIN, TITLED] {
        let mut s = book(shape);
        // (After `book`, which makes the book with the setting on.)
        crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
        let before = cells(&mut s, shape.after()[1]);
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0, shape.head());
        tick(&mut s, NAMES[0]);
        click(&mut s, "filter-ok");
        closed(&mut s);
        for r in 0..=shape.after()[1] {
            let hide = shape.rows().contains(&r) && text(&mut s, r, 0) == NAMES[0];
            assert_eq!(is_shown(&mut s, r), !hide, "title row {}: row {} shown", shape.title, r + 1);
        }
        assert_eq!(cells(&mut s, shape.after()[1]), before);
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    }
}

/// H04: リアルタイム更新 on: the 佐藤 rows hide as soon as 佐藤 is unticked; Enter keeps them hidden.
pub(crate) fn h04_live_untick_shows_at_once() {
    let mut s = book(PLAIN);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    set_live(&mut s, true);
    tick(&mut s, NAMES[0]);
    assert!(!is_shown(&mut s, 1), "row 2 (佐藤) hidden while open");
    s.key("enter");
    closed(&mut s);
    assert!(!is_shown(&mut s, 1) && is_shown(&mut s, 2), "kept after Enter");
}

fn sorted(ascending: bool) {
    for shape in [PLAIN, TITLED] {
        let mut s = book(shape);
        // (After `book`, which makes the book with the setting on.)
        crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
        let before = cells(&mut s, shape.after()[1]);
        let _probe = buttons::Probe::new();
        arrow(&mut s, 1, shape.head());
        click(&mut s, if ascending { "filter-asc" } else { "filter-desc" });
        click(&mut s, "filter-ok");
        closed(&mut s);
        let after = cells(&mut s, shape.after()[1]);
        let amounts: Vec<u32> = shape.rows().map(|r| after[r as usize][1].parse().unwrap()).collect();
        assert!(amounts.windows(2).all(|w| if ascending { w[0] <= w[1] } else { w[0] >= w[1] }), "title row {}: 金額 {amounts:?}", shape.title);
        for r in (0..=shape.head()).chain([shape.head() + DATA + 1]).chain(shape.after()) {
            assert_eq!(after[r as usize], before[r as usize], "row {} is not sorted with the data", r + 1);
        }
        // Each row moves whole: 金額 and 日付 stay together.
        let pairs = |c: &Vec<Vec<String>>| shape.rows().map(|r| (c[r as usize][1].clone(), c[r as usize][2].clone())).collect::<BTreeSet<_>>();
        assert_eq!(pairs(&after), pairs(&before));
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    }
}

/// H05: 昇順 on 金額 sorts the 10 data rows, whole rows, and nothing above or after them.
pub(crate) fn h05_sort_ascending_sorts_the_data_rows() {
    sorted(true);
}

/// H06: 降順, the same.
pub(crate) fn h06_sort_descending_sorts_the_data_rows() {
    sorted(false);
}

/// H07: the last column of the range (S, as the user's S2) lists its values.
pub(crate) fn h07_the_last_column_lists_its_values() {
    let mut s = book(TITLED);
    let _probe = buttons::Probe::new();
    arrow(&mut s, COLUMNS - 1, TITLED.head());
    let want: BTreeSet<String> = (0..3).map(|i| format!("v{COLUMNS}-{i}")).collect();
    assert_eq!(listed(&mut s), want);
    s.key("escape");
    closed(&mut s);
}

/// H08: 区分 B left out, then the 名前 list has only the names of the A rows.
pub(crate) fn h08_another_columns_filter_narrows_the_list() {
    let mut s = book(PLAIN);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 3, 0);
    tick(&mut s, "B");
    s.key("enter");
    closed(&mut s);
    arrow(&mut s, 0, 0);
    let want: BTreeSet<String> = PLAIN.rows().map(|r| (text(&mut s, r, 3), text(&mut s, r, 0))).filter(|(k, _)| k == "A").map(|(_, n)| n).collect();
    assert_eq!(listed(&mut s), want);
    s.key("escape");
    closed(&mut s);
}

/// H09: the filter and the sort are one undo step each; undo shows every row and puts the cells back, redo does them again.
pub(crate) fn h09_undo_and_redo() {
    let mut s = book(PLAIN);
    let start = cells(&mut s, PLAIN.after()[1]);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 1, 0);
    click(&mut s, "filter-asc");
    s.key("enter");
    closed(&mut s);
    let sorted = cells(&mut s, PLAIN.after()[1]);
    assert_ne!(sorted, start, "the sort moved the data rows");
    arrow(&mut s, 0, 0);
    tick(&mut s, NAMES[1]);
    s.key("enter");
    closed(&mut s);
    let hidden: Vec<bool> = (0..=PLAIN.after()[1]).map(|r| !is_shown(&mut s, r)).collect();
    assert!(hidden.iter().any(|h| *h));
    s.key("cmd-z");
    s.settle();
    assert!((0..=PLAIN.after()[1]).all(|r| is_shown(&mut s, r)), "undo: every row shows");
    assert_eq!(cells(&mut s, PLAIN.after()[1]), sorted);
    s.key("cmd-z");
    s.settle();
    assert_eq!(cells(&mut s, PLAIN.after()[1]), start, "undo: the cells back");
    s.key("cmd-shift-z");
    s.key("cmd-shift-z");
    s.settle();
    assert_eq!(cells(&mut s, PLAIN.after()[1]), sorted);
    assert_eq!((0..=PLAIN.after()[1]).map(|r| !is_shown(&mut s, r)).collect::<Vec<_>>(), hidden, "redo: the same rows hidden");
}

/// H10: filtered, saved, opened again: the same rows hidden, the condition kept, and the range written as Excel writes it (the heading and the
/// data rows: A1:S11; design 3, M3).
pub(crate) fn h10_saved_and_opened_again() {
    let mut s = book(PLAIN);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    tick(&mut s, NAMES[0]);
    s.key("enter");
    closed(&mut s);
    let hidden: Vec<bool> = (0..=PLAIN.after()[1]).map(|r| !is_shown(&mut s, r)).collect();
    let path = s.save_as("filter-header-only-h10.xlsx");
    drop(s);
    let mut s = Scenario::open(&path.to_string_lossy());
    assert_eq!(range(&mut s), Some((0, DATA, COLUMNS - 1)), "the range saved");
    assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().auto_filter.as_ref().unwrap().columns.iter().any(|(c, _)| *c == 0)), "the condition on 名前");
    assert_eq!((0..=PLAIN.after()[1]).map(|r| !is_shown(&mut s, r)).collect::<Vec<_>>(), hidden);
}

/// H11 (端): a blank 名前 inside the data (the other cells of its row filled) does not end the rows: (空白) is listed with the names, and the rows
/// after it are in.
pub(crate) fn h11_a_blank_cell_inside_the_data_is_listed() {
    let shape = Shape { title: false, data: DATA, blank_name: true };
    let mut s = book(shape);
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    let got = listed(&mut s);
    assert!(got.contains(""), "(空白) listed: {got:?}");
    assert_eq!(got, names_of(shape));
    s.key("escape");
    closed(&mut s);
}

/// H12: a value typed in the blank row joins the rows after it: the next ▼ lists 後続 too (Excel takes the rows under the heading as they are
/// when the ▼ is clicked; design 3, M4).
pub(crate) fn h12_the_gap_filled_joins_the_rows_after() {
    let mut s = book(PLAIN);
    let gap = PLAIN.head() + DATA + 1;
    s.click_cell(&format!("A{}", gap + 1));
    s.enter("追加", "enter"); // i18n-ok (test data)
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    let mut want = names_of(PLAIN);
    want.insert("追加".into()); // i18n-ok (test data)
    want.insert(AFTER.into());
    assert_eq!(listed(&mut s), want);
    s.key("escape");
    closed(&mut s);
}

/// L01: リアルタイム更新 on: no OK and no キャンセル (nothing drawn for them) on a text, a number and a date column; the box is still there.
pub(crate) fn l01_live_on_no_ok_or_cancel_on_every_kind_of_arrow() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = Scenario::open(&csv(PLAIN));
    s.size(1900., 1000.);
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let _probe = buttons::Probe::new();
    for column in 0..3 {
        arrow(&mut s, column, 0);
        assert!(live(&mut s));
        redraw(&mut s);
        assert_eq!((buttons::bounds("filter-ok"), buttons::bounds("filter-cancel")), (None, None), "column {column}: no OK, no キャンセル");
        assert_eq!(buttons::toggle_of("filter-live-update").map(|t| t.0), Some(true));
        s.key("escape");
        closed(&mut s);
    }
}

/// L02: switched off while open, OK and キャンセル come; switched on again, they go.
pub(crate) fn l02_switching_live_while_open() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = Scenario::open(&csv(PLAIN));
    s.size(1900., 1000.);
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0, 0);
    for on in [false, true, false, true] {
        set_live(&mut s, on);
        redraw(&mut s);
        assert_eq!(buttons::bounds("filter-ok").is_some(), !on, "live {on}: OK");
        assert_eq!(buttons::bounds("filter-cancel").is_some(), !on, "live {on}: キャンセル");
    }
    s.key("escape");
    closed(&mut s);
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// L03: a table's ▼ (Ctrl+T) behaves as the sheet filter's: on, no OK and no キャンセル; off, both.
pub(crate) fn l03_table_live_on_no_ok_or_cancel() {
    for on in [true, false] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let mut s = Scenario::open(&csv(PLAIN));
        s.size(1900., 1000.);
        s.click_cell("A2");
        s.key("cmd-t");
        s.key("enter");
        s.settle();
        assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().tables.first().is_some_and(|t| t.filter.is_some())), "a table with its ▼");
        s.click_cell("A20"); // (in view on Windows too: see `book`)
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0, 0);
        assert_eq!(live(&mut s), on);
        redraw(&mut s);
        assert_eq!(buttons::bounds("filter-ok").is_some(), !on, "live {on}: OK");
        assert_eq!(buttons::bounds("filter-cancel").is_some(), !on, "live {on}: キャンセル");
        s.key("escape");
        closed(&mut s);
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}
