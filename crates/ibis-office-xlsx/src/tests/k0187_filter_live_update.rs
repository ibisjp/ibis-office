// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0187 (tasks/doc/test-design/K0187-filter-live-update.md): the ▼ panel's リアルタイム更新. On, what the panel sets shows on the sheet at once and a
//! click outside it is OK; off, the sheet waits for OK and a click outside is キャンセル. The panel is driven by clicks on what it draws and by keys.

use super::SheetSteps;
use crate::ext::*;
use crate::filter::LIVE_UPDATE_KEY;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe as buttons;
use ibis_doc_model::sheet_calc::sheet_of_slide;

const NAMES: [&str; 8] = ["佐藤", "鈴木", "高橋", "田中", "伊藤", "渡辺", "山本", "中村"]; // i18n-ok (test data)

/// The CSV of B1: 20 rows of 名前 (8 names), 金額 (100 to 2,000), 日付 (2026/10/1 to 10/20), 区分 (2 kinds).
fn b1_csv() -> String {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let mut csv = String::from("名前,金額,日付,区分
"); // i18n-ok (test data)
    for i in 0..20u32 {
        let amount = 100 + (i * 7 % 20) * 100;
        csv.push_str(&format!("{},{amount},2026/10/{},{}
", NAMES[(i % 8) as usize], i + 1, if i % 3 == 0 { "A" } else { "B" }));
    }
    crate::shell::scenario::write_input(dir.join("k0187-b1.csv"), csv).unwrap();
    "target/scenario-input/k0187-b1.csv".into()
}

/// B1 of the design: the CSV with the sheet's filter on A1:D21.
fn book() -> Scenario {
    let mut s = Scenario::open(&b1_csv());
    s.click_cell("A1");
    s.menu("xlsx.filter");
    assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().auto_filter.is_some()));
    s
}

/// B1 in a tall window: the date panel with its conditions open (the periods, the months) is taller than the default window, and its OK under it.
fn tall_book() -> Scenario {
    let mut s = book();
    s.size(1280., 1700.);
    s.settle();
    s
}

/// B2 of the design: the same rows made a table by Ctrl+T, with its totals row (row 22); B3 (`saved`): B2 saved and opened again, a table read from a file.
fn table_book(saved: bool) -> Scenario {
    let mut s = Scenario::open(&b1_csv());
    s.size(1280., 1700.);
    s.click_cell("A2");
    s.key("cmd-t");
    s.key("enter");
    s.click_cell("A2");
    s.update(|e, _, cx| e.toggle_table_totals_row_at_selection(cx));
    assert!(s.with(|e, _| { let t = &sheet_of_slide(e.slide()).unwrap().tables[0]; t.filter.is_some() && t.totals_rows == 1 && t.range.last_row == 21 }), "B2: a table with its ▼ and a totals row");
    if !saved {
        return s;
    }
    let path = s.save_as("k0187-b3.xlsx");
    drop(s);
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1280., 1700.);
    assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().tables.first().is_some_and(|t| t.filter.is_some() && t.totals_rows == 1)), "B3: the table read back");
    s.click_cell("J1");
    s
}

/// B1 with colours: a fill on 金額 in the rows 1, 5, 9, 13 and 17 of the data, a red 名前 in the rows 1, 6, 11 and 16, and an icon set (3 arrows by percent) on 金額.
fn colored_book() -> Scenario {
    use ibis_doc_model::{CellRange, Command, Rgb, SheetCommand, StyleChange};
    let mut s = book();
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        let rows = |pick: fn(u32) -> bool, column: u32| (1..=20u32).filter(|r| pick(r - 1)).map(|r| CellRange { first_row: r, last_row: r, first_column: column, last_column: column }).collect::<Vec<_>>();
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::SetFormat { sheet: slide, ranges: rows(|i| i % 4 == 0, 1), change: StyleChange::Fill(Some(Rgb(0xFFFF00))) }),
                Command::Sheet(SheetCommand::SetFormat { sheet: slide, ranges: rows(|i| i % 5 == 0, 0), change: StyleChange::Color(Rgb(0xFF0000)) }),
            ],
            cx,
        );
        e.wb_mut().cells.insert(slide, (1, 1));
        e.wb_mut().cell_ends.insert(slide, (1, 20));
        let values = (0..3).map(|i| ibis_doc_model::CfValue { kind: "percent".into(), value: Some((i * 100 / 3).to_string()), gte: true }).collect();
        e.add_quick_rule(ibis_doc_model::CfKind::icon_set("3Arrows", values, false, true), None, cx);
    });
    s.click_cell("J1");
    s.settle();
    s
}

/// What the design compares (4.3): each row shown or not, the cells of A1:D22 in order (the totals row of B2 the last), the conditions of the sheet's
/// filter and of the tables', and the colours of each data row (a fill on 金額, a red 名前).
#[derive(Clone, Debug, PartialEq)]
struct State {
    shown: Vec<bool>,
    cells: Vec<String>,
    filter: String,
    marks: Vec<(bool, bool)>,
}

fn state(s: &mut Scenario) -> State {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let style = |r: u32, c: u32| sheet.cell(r, c).and_then(|x| sheet.styles.get(x.style as usize));
        State {
            shown: (1..=20u32).map(|r| sheet.rows.get(r as usize).is_some_and(|h| *h > 0)).collect(),
            cells: (0..=21u32).flat_map(|r| (0..4u32).map(move |c| (r, c))).map(|(r, c)| sheet.cell(r, c).map_or(String::new(), |x| x.text.clone())).collect(),
            filter: format!("{:?} {:?}", sheet.auto_filter.as_ref().map(|f| &f.columns), sheet.tables.iter().map(|t| t.filter.as_ref().map(|f| &f.columns)).collect::<Vec<_>>()),
            marks: (1..=20u32).map(|r| (style(r, 1).is_some_and(|x| x.fill.is_some()), style(r, 0).is_some_and(|x| x.color == ibis_doc_model::Rgb(0xFF0000)))).collect(),
        }
    })
}

fn amounts(st: &State) -> Vec<f64> {
    (1..=20).map(|r| st.cells[r * 4 + 1].parse::<f64>().unwrap()).collect()
}

fn shown_count(st: &State) -> usize {
    st.shown.iter().filter(|v| **v).count()
}

fn arrow(s: &mut Scenario, column: u32) {
    let corner = s.with(move |e, _| e.cell_corner(column, 0)).unwrap();
    s.click((f32::from(corner.x) - 6.0, f32::from(corner.y) - 6.0));
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "the ▼ of column {column} opens its panel");
}

/// The panel drawn again, so the buttons' places are what it shows now.
fn redraw(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(buttons::bounds("filter-live-update").is_some(), "the panel was drawn again");
}

fn click(s: &mut Scenario, id: &str) {
    s.settle();
    buttons::click(s, id);
    s.settle();
}

/// Tick or untick `value` in the list: a click on its line.
fn tick(s: &mut Scenario, value: &str) {
    let at = s.with(|e, cx| {
        let p = e.wb().filter_panel.as_ref().unwrap();
        let list = p.shown(&p.search.read(cx).value());
        list.iter().position(|v| v == value).unwrap_or_else(|| panic!("{value:?} is not in the list {list:?} of column {} ({})", p.column, p.heading)) + 1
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Close {
    Ok,
    Cancel,
    Outside,
    Escape,
    Enter,
}

const CLOSES: [Close; 5] = [Close::Ok, Close::Cancel, Close::Outside, Close::Escape, Close::Enter];

/// K0300: with リアルタイム更新 on the panel has no OK and no キャンセル; there Enter is what OK was and Esc what キャンセル was (K0187 D1), so a
/// step written as OK or キャンセル while it is on closes by the key (tasks/doc/test-design/K0299-K0300.md 5; that the buttons are gone is
/// T1's and filter_header_only L01〜L03's).
fn close(s: &mut Scenario, how: Close) {
    let on = s.with(|e, _| e.wb().filter_panel.as_ref().is_some_and(|p| p.live));
    let how = match how {
        Close::Ok if on => Close::Enter,
        Close::Cancel if on => Close::Escape,
        _ => how,
    };
    match how {
        Close::Ok => click(s, "filter-ok"),
        Close::Cancel => click(s, "filter-cancel"),
        Close::Outside => {
            let at = s.with(|e, _| e.cell_center(9, 9)).unwrap();
            s.click((f32::from(at.x), f32::from(at.y)));
            s.settle();
        }
        Close::Escape => s.key("escape"),
        Close::Enter => s.key("enter"),
    }
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_none()), "{how:?} closes the panel");
}

/// The design's 4.3 run: `op` in the panel of `column`, with リアルタイム更新 on and off and each of the 5 ways to close it, each on a fresh book. While
/// open the sheet is what OK would make it (on) or as it was (off); after, OK, Enter and (on) a click outside keep it, the others put back the
/// sheet as it was. A click outside selects no cell (popup_guard). What OK makes is `want` (checked once against the state before).
fn each_way(column: u32, op: &dyn Fn(&mut Scenario), want: &dyn Fn(&State, &State) -> bool) {
    each_way_in(&book, column, op, want);
}

/// `each_way` on the book `make` makes (B1, B2, B3, B1 with colours).
fn each_way_in(make: &dyn Fn() -> Scenario, column: u32, op: &dyn Fn(&mut Scenario), want: &dyn Fn(&State, &State) -> bool) {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let (before, after_ok) = {
        let mut s = make();
        let before = state(&mut s);
        let _probe = buttons::Probe::new();
        arrow(&mut s, column);
        set_live(&mut s, false);
        op(&mut s);
        close(&mut s, Close::Ok);
        (before, state(&mut s))
    };
    assert!(want(&before, &after_ok), "what OK makes: {after_ok:?}");
    for on in [true, false] {
        // K0300: on, the panel closes by Enter, Esc and a click outside only (no OK, no キャンセル).
        for how in CLOSES.into_iter().filter(|how| !on || !matches!(how, Close::Ok | Close::Cancel)) {
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let mut s = make();
            let _probe = buttons::Probe::new();
            arrow(&mut s, column);
            assert_eq!(live(&mut s), on);
            op(&mut s);
            assert_eq!(state(&mut s), if on { after_ok.clone() } else { before.clone() }, "open, live {on}: the sheet");
            let selected = s.with(|e, _| e.current_cell());
            close(&mut s, how);
            let kept = matches!(how, Close::Ok | Close::Enter) || (how == Close::Outside && on);
            assert_eq!(state(&mut s), if kept { after_ok.clone() } else { before.clone() }, "live {on}, closed by {how:?}");
            if how == Close::Outside {
                assert_eq!(s.with(|e, _| e.current_cell()), selected, "the click outside selects no cell");
            }
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T1: the box is under the list, on the ▼ of a text, a number and a date column, ticked the first time (no setting yet); on, there is no OK
/// (K0300); off, the box is over OK.
pub(crate) fn t1_the_box_is_under_the_list_above_ok_on_every_kind_of_arrow() {
    crate::shell::settings::remove(LIVE_UPDATE_KEY);
    let mut s = book();
    let _probe = buttons::Probe::new();
    for column in 0..3 {
        arrow(&mut s, column);
        s.settle();
        let (list, live) = (buttons::bounds("filter-values-box").unwrap(), buttons::bounds("filter-live-update").unwrap());
        assert!(live.top() >= list.bottom(), "column {column}: the list {list:?}, the box {live:?}");
        assert_eq!(buttons::toggle_of("filter-live-update").map(|t| t.0), Some(true), "on by default");
        assert_eq!(buttons::bounds("filter-ok"), None, "column {column}: on, no OK");
        set_live(&mut s, false);
        redraw(&mut s);
        let (live, ok) = (buttons::bounds("filter-live-update").unwrap(), buttons::bounds("filter-ok").unwrap());
        assert!(live.bottom() <= ok.top(), "column {column}: off, the box {live:?} over OK {ok:?}");
        close(&mut s, Close::Cancel);
        crate::shell::settings::remove(LIVE_UPDATE_KEY);
    }
    s.screenshot("k0187-t1");
}

/// T10: no setting, `1` and a value it cannot read are on; `0` is off.
pub(crate) fn t10_default_is_on() {
    for (value, on) in [(None, true), (Some("1"), true), (Some("0"), false), (Some("x"), true)] {
        match value {
            Some(v) => crate::shell::settings::set(LIVE_UPDATE_KEY, v),
            None => crate::shell::settings::remove(LIVE_UPDATE_KEY),
        }
        let mut s = book();
        arrow(&mut s, 0);
        assert_eq!(live(&mut s), on, "{value:?}");
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T11 and T13: unticked and closed by キャンセル, it is `0` in the settings (D4) and the next panel, in a book opened again, has it off.
pub(crate) fn t11_the_choice_is_saved_when_clicked() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = book();
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0);
    set_live(&mut s, false);
    close(&mut s, Close::Cancel);
    assert_eq!(crate::shell::settings::get(LIVE_UPDATE_KEY).as_deref(), Some("0"));
    arrow(&mut s, 1);
    assert!(!live(&mut s));
    drop(s);
    let mut again = book();
    arrow(&mut again, 0);
    assert!(!live(&mut again), "kept for the next book");
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T20: 佐藤 unticked: its rows hidden.
pub(crate) fn t20_untick_one_value() {
    each_way(0, &|s| tick(s, "佐藤"), &|before, after| after.shown.iter().filter(|v| !**v).count() == 3 && before.shown.iter().all(|v| *v));
}

/// T21: (すべて選択) off, two names on: only their rows.
pub(crate) fn t21_select_all_off_then_two() {
    each_way(0, &|s| {
        click(s, "filter-value-0");
        tick(s, "鈴木");
        tick(s, "田中");
    }, &|_, after| after.shown.iter().filter(|v| **v).count() == 6);
}

/// T22: a name unticked, then (すべて選択) again: every row, and no condition left on the column.
pub(crate) fn t22_select_all_back_clears() {
    each_way(0, &|s| {
        tick(s, "佐藤");
        click(s, "filter-value-0");
    }, &|before, after| after == before);
}

/// T24 and T25: the amounts sorted smallest first, then largest first; the panel stays open (D1).
pub(crate) fn t24_sort_ascending() {
    each_way(1, &|s| {
        click(s, "filter-asc");
        assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "the panel stays open");
    }, &|_, after| amounts(after).windows(2).all(|w| w[0] <= w[1]));
    each_way(1, &|s| click(s, "filter-desc"), &|_, after| amounts(after).windows(2).all(|w| w[0] >= w[1]));
}

/// T28: 数値フィルター > 平均より上.
pub(crate) fn t28_number_average() {
    each_way(1, &|s| {
        click(s, "filter-conditions");
        click(s, "filter-above");
    }, &|_, after| after.filter.contains("AboveAverage(true)"));
}

/// T29: 数値フィルター > より大きい… 1000 in its dialog, the dialog's OK goes back to the panel (D2); the dialog's キャンセル leaves the panel as it was.
pub(crate) fn t29_number_conditions_through_the_dialogs() {
    each_way(1, &|s| {
        click(s, "filter-conditions");
        click(s, "filter-op-2");
        assert!(s.with(|e, _| e.wb().panels.filter_dialog.is_some() && e.wb().filter_panel.is_some()), "the dialog opens over the panel");
        s.type_text("1000");
        click(s, "filter-dialog-ok");
        assert!(s.with(|e, _| e.wb().panels.filter_dialog.is_none() && e.wb().filter_panel.is_some()), "back in the panel");
    }, &|_, after| after.shown.iter().filter(|v| **v).count() == 10);
}

/// T32: クリア of a column filtered to 佐藤 (made by OK before): all rows again; キャンセル brings 佐藤 only back.
pub(crate) fn t32_clear() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    for on in [true, false] {
        for how in CLOSES.into_iter().filter(|how| !on || !matches!(how, Close::Ok | Close::Cancel)) {
            crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
            let mut s = book();
            let _probe = buttons::Probe::new();
            arrow(&mut s, 0);
            click(&mut s, "filter-value-0");
            tick(&mut s, "佐藤");
            close(&mut s, Close::Ok);
            let sato = state(&mut s);
            assert_eq!(sato.shown.iter().filter(|v| **v).count(), 3);
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            arrow(&mut s, 0);
            click(&mut s, "filter-clear");
            assert_eq!(state(&mut s).shown.iter().all(|v| *v), on, "open, live {on}");
            close(&mut s, how);
            let kept = matches!(how, Close::Ok | Close::Enter) || (how == Close::Outside && on);
            let after = state(&mut s);
            assert_eq!(after.shown.iter().all(|v| *v), kept, "live {on}, {how:?}");
            if !kept {
                assert_eq!(after, sato);
            }
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T33: sorted, two names unticked, the average, one name ticked again: the last condition, still sorted; キャンセル puts back the order too.
pub(crate) fn t33_sort_and_filters_in_one_visit() {
    each_way(1, &|s| {
        click(s, "filter-asc");
        click(s, "filter-conditions");
        click(s, "filter-above");
        click(s, "filter-below");
    }, &|before, after| after.filter.contains("AboveAverage(false)") && after.cells != before.cells);
}

/// T36: on, a name unticked, then another column's ▼: the first is made final (one undo step), and the second lists what the first left.
pub(crate) fn t36_another_arrow_commits_first() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = book();
    let _probe = buttons::Probe::new();
    let steps = s.with(|e, _| e.document.undo_steps());
    arrow(&mut s, 0);
    click(&mut s, "filter-value-0");
    tick(&mut s, "佐藤");
    arrow(&mut s, 3);
    assert_eq!(s.with(|e, _| e.document.undo_steps()), steps + 1);
    let kinds = s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().values.as_ref().clone());
    assert_eq!(kinds, vec!["A".to_string(), "B".to_string()]);
    close(&mut s, Close::Cancel);
    assert_eq!(state(&mut s).shown.iter().filter(|v| **v).count(), 3);
}

/// T37: nothing ticked: OK cannot be pressed and the sheet stays as it last could be OK'ed (D6); Enter makes that final, キャンセル puts back.
pub(crate) fn t37_nothing_ticked() {
    for how in [Close::Enter, Close::Cancel] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
        let mut s = book();
        let before = state(&mut s);
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0);
        // Every name unticked one by one: the last one left is the last state OK could make.
        let mut last = before.clone();
        for name in NAMES {
            if s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().ticked.len()) == 1 {
                last = state(&mut s);
            }
            tick(&mut s, name);
        }
        assert!(s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().ticked.is_empty()));
        assert_eq!(last.shown.iter().filter(|v| **v).count(), 2, "only 中村's rows");
        assert_eq!(state(&mut s), last, "the last state OK could make");
        close(&mut s, how);
        assert_eq!(state(&mut s), if how == Close::Enter { last } else { before });
    }
}

/// T38: on, 佐藤 unticked, turned off, 鈴木 unticked: the sheet has 佐藤's rows hidden only; OK both. Off, then on: shown at once (D3).
pub(crate) fn t38_switching_while_open() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = book();
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0);
    tick(&mut s, "佐藤");
    set_live(&mut s, false);
    tick(&mut s, "鈴木");
    assert_eq!(state(&mut s).shown.iter().filter(|v| !**v).count(), 3);
    set_live(&mut s, true);
    assert_eq!(state(&mut s).shown.iter().filter(|v| !**v).count(), 6, "turned on, it shows at once");
    close(&mut s, Close::Ok);
    assert_eq!(state(&mut s).shown.iter().filter(|v| !**v).count(), 6);
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T45 to T48: many changes then OK (or a click outside, on) are one undo step, undone at once and redone at once; キャンセル and Esc add none and
/// the next Undo takes back what was done before the panel; OK with nothing changed adds none.
pub(crate) fn t45_many_changes_then_ok_is_one_undo_step() {
    for (how, on) in [(Close::Ok, true), (Close::Outside, true), (Close::Ok, false)] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let mut s = book();
        let before = state(&mut s);
        let steps = s.with(|e, _| e.document.undo_steps());
        let _probe = buttons::Probe::new();
        arrow(&mut s, 1);
        click(&mut s, "filter-asc");
        tick(&mut s, "100");
        click(&mut s, "filter-conditions");
        click(&mut s, "filter-above");
        close(&mut s, how);
        let made = state(&mut s);
        assert_ne!(made, before);
        assert_eq!(s.with(|e, _| e.document.undo_steps()), steps + 1, "{how:?} live {on}: one step");
        s.key("cmd-z");
        assert_eq!(state(&mut s), before, "one Undo");
        s.key("cmd-shift-z");
        assert_eq!(state(&mut s), made, "one Redo");
    }
    for (how, on) in [(Close::Cancel, true), (Close::Escape, true), (Close::Cancel, false), (Close::Outside, false)] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let mut s = book();
        s.click_cell("J1");
        s.type_text("x");
        s.key("enter");
        let steps = s.with(|e, _| e.document.undo_steps());
        let _probe = buttons::Probe::new();
        arrow(&mut s, 1);
        click(&mut s, "filter-desc");
        tick(&mut s, "100");
        close(&mut s, how);
        assert_eq!(s.with(|e, _| e.document.undo_steps()), steps, "{how:?} live {on}: no step (T47)");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().cell(0, 9).map(|c| c.text.clone())), None, "the Undo after takes back J1 (T47)");
    }
    for how in [Close::Ok, Close::Enter, Close::Outside] {
        for on in [true, false] {
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let mut s = book();
            let steps = s.with(|e, _| e.document.undo_steps());
            let _probe = buttons::Probe::new();
            arrow(&mut s, 0);
            close(&mut s, how);
            assert_eq!(s.with(|e, _| e.document.undo_steps()), steps, "nothing changed, {how:?} live {on}: no step (T48)");
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T49: Undo while the panel is open does nothing (D7); a save while it shows a change writes the sheet as the panel found it.
pub(crate) fn t49_undo_and_save_while_open() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = book();
    s.click_cell("J1");
    s.type_text("x");
    s.key("enter");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0);
    tick(&mut s, "佐藤");
    let shown = state(&mut s);
    s.key("cmd-z");
    assert_eq!(state(&mut s), shown, "Undo does nothing while it is open");
    assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().cell(0, 9).is_some()));
    let path = s.save_as("k0187-t49.xlsx");
    let saved = ibis_formats::read(&std::fs::read(&path).unwrap()).unwrap();
    let sheet = saved.slides.iter().find_map(sheet_of_slide).unwrap();
    assert!(sheet.auto_filter.as_ref().is_some_and(|f| f.columns.is_empty()), "saved without the condition shown: {:?}", sheet.auto_filter);
    assert!((1..=20).all(|r| sheet.rows.get(r).is_some_and(|h| *h > 0)), "no row saved hidden");
    close(&mut s, Close::Ok);
    assert_eq!(state(&mut s), shown);
}

/// T50 and T51: キャンセル then a save writes the conditions the panel found; OK then a save writes the new ones.
pub(crate) fn t50_cancel_then_save_writes_the_conditions_at_opening() {
    for (how, kept) in [(Close::Cancel, false), (Close::Ok, true)] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
        let mut s = book();
        let _probe = buttons::Probe::new();
        arrow(&mut s, 1);
        click(&mut s, "filter-desc");
        click(&mut s, "filter-conditions");
        click(&mut s, "filter-above");
        close(&mut s, how);
        let path = s.save_as(&format!("k0187-t50-{kept}.xlsx"));
        let saved = ibis_formats::read(&std::fs::read(&path).unwrap()).unwrap();
        let sheet = saved.slides.iter().find_map(sheet_of_slide).unwrap();
        let columns = sheet.auto_filter.as_ref().map(|f| f.columns.len()).unwrap_or(0);
        assert_eq!(columns, usize::from(kept), "{how:?}: the saved conditions");
        let first = sheet.cell(1, 1).map(|c| c.text.clone()).unwrap();
        assert_eq!(first == "2000", kept, "{how:?}: the saved order ({first})");
    }
}

/// The search box gets the keyboard, as a click on it gives it (the scenario cannot click an input by an id, so it focuses the input the way the click does).
fn focus_search(s: &mut Scenario) {
    s.update(|e, w, cx| {
        let search = e.wb().filter_panel.as_ref().expect("the panel").search.clone();
        search.update(cx, |i, cx| i.focus(w, cx));
    });
}

/// T23: 「佐」 typed in the search box: only the names with 佐 (what OK keeps while searching: the ticked values it shows).
/// `each_way` presses リアルタイム更新 first (live off for OK's way), which since K0228 (f6484abba: a checkbox takes the keyboard focus when pressed, as on every
/// screen) leaves the focus on the check, where a typed letter is not text for the search box. This test used to type right after the press; it now clicks the
/// search box first, as a user does (the expectation "a letter typed after the press goes to the search box" is dropped: Space then toggles the check, as K0228 T22 wants).
/// `t23b_a_letter_typed_when_the_panel_opens_is_the_search` holds that the box has the keyboard when the panel opens.
pub(crate) fn t23_search() {
    each_way(0, &|s| { focus_search(s); s.type_text("佐") }, &|_, after| after.shown.iter().filter(|v| **v).count() == 3);
}

/// T23b: the panel just opened (リアルタイム更新 as it is, on), a letter typed goes to the search box (nothing was clicked) and the list shows what has it.
pub(crate) fn t23b_a_letter_typed_when_the_panel_opens_is_the_search() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = book();
    let _probe = buttons::Probe::new();
    arrow(&mut s, 0);
    s.type_text("佐");
    let typed = s.with(|e, cx| e.wb().filter_panel.as_ref().expect("the panel").search.read(cx).value().to_string());
    assert_eq!(typed, "佐", "the search box has the keyboard when the panel opens");
    assert_eq!(state(&mut s).shown.iter().filter(|v| **v).count(), 3, "live: only the names with 佐 stay");
}

/// T34: another column already filtered (佐藤 unticked in A, by OK): B's ▼ changed then キャンセル leaves A's filter, and B lists only the values A left.
pub(crate) fn t34_other_columns_filter_stays() {
    for on in [true, false] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
        let mut s = book();
        let _probe = buttons::Probe::new();
        arrow(&mut s, 0);
        tick(&mut s, "佐藤");
        close(&mut s, Close::Ok);
        let sato_off = state(&mut s);
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        arrow(&mut s, 1);
        assert_eq!(s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().values.len()), 17, "B lists the amounts of the 17 rows A leaves");
        click(&mut s, "filter-desc");
        click(&mut s, "filter-conditions");
        click(&mut s, "filter-above");
        close(&mut s, Close::Cancel);
        assert_eq!(state(&mut s), sato_off, "live {on}");
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T55: 3,000 rows, リアルタイム更新 on: a tick, (すべて選択), a typed letter, a sort and キャンセル each take a time the user does not wait for (as xsc24).
pub(crate) fn t55_three_thousand_rows_live() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let mut csv = String::from("名前,金額\n"); // i18n-ok (test data)
    for i in 0..3000usize {
        csv.push_str(&format!("{},{}\n", NAMES[i % 8], 1000 + i * 7));
    }
    crate::shell::scenario::write_input(dir.join("k0187-b4.csv"), csv).unwrap();
    let mut s = Scenario::open("target/scenario-input/k0187-b4.csv");
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let _probe = buttons::Probe::new();
    let limit = if std::env::var_os("IBIS_STRICT_TIMING").is_some() { 500 } else { 5_000 };
    let timed = |s: &mut Scenario, what: &str, f: &dyn Fn(&mut Scenario)| {
        let started = crate::clock::Instant::now();
        f(s);
        s.settle();
        let took = started.elapsed().as_millis();
        eprintln!("k0187_t55: {what} {took} ms");
        assert!(took < limit, "{what} took {took} ms (limit {limit} ms)");
    };
    arrow(&mut s, 0);
    timed(&mut s, "a tick", &|s| tick(s, "佐藤"));
    timed(&mut s, "(select all)", &|s| click(s, "filter-value-0"));
    timed(&mut s, "a typed letter", &|s| s.type_text("鈴"));
    timed(&mut s, "descending", &|s| click(s, "filter-desc"));
    timed(&mut s, "escape", &|s| close(s, Close::Escape)); // K0300: on, Esc is キャンセル
    assert!(s.with(|e, _| { let sh = sheet_of_slide(e.slide()).unwrap(); (1..=3000usize).all(|r| sh.rows[r] > 0) }));
}

/// The ▼ of a sheet turned right to left: at the left end of the heading cell (K0129).
fn rtl_arrow(s: &mut Scenario, column: u32) {
    let cell = s.with(move |e, _| e.validation_cell_bounds(column, 0)).expect("the heading on screen");
    let at = (f32::from(cell.origin.x) + 9.0, f32::from(cell.origin.y + cell.size.height) - 8.0);
    s.hover(at);
    s.draw_once();
    s.click(at);
    s.settle();
    assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "the ▼ of column {column} of the right-to-left sheet opens its panel");
}

/// Today the 7th of October 2026 for the date conditions (`None`: the machine's day again).
fn set_today(day: Option<u32>) {
    use ibis_calc::eval::convert::{serial_from_date, set_today};
    set_today(day.map_or(i64::MIN, |d| serial_from_date(2026, 10, i64::from(d), false) - 25569));
}

/// A comparison of the panel's テキスト / 数値 / 日付フィルター through its dialog: `op` (`filter-op-{n}`, `filter-custom`), `value` typed, the dialog's OK.
fn condition(s: &mut Scenario, op: &str, value: &str) {
    click(s, "filter-conditions");
    click(s, op);
    assert!(s.with(|e, _| e.wb().panels.filter_dialog.is_some() && e.wb().filter_panel.is_some()), "{op}: the dialog over the panel");
    s.type_text(value);
    click(s, "filter-dialog-ok");
    assert!(s.with(|e, _| e.wb().panels.filter_dialog.is_none() && e.wb().filter_panel.is_some()), "{op}: back in the panel");
}

/// T26: 色で並べ替え by the cell colour (金額), the font colour (名前) and the icon (金額): the rows of the colour, or the icon, first.
pub(crate) fn t26_sort_by_color() {
    each_way_in(&colored_book, 1, &|s| {
        click(s, "filter-sort-color");
        click(s, "filter-fill-true-0");
    }, &|_, after| after.marks.iter().take(5).all(|m| m.0) && after.marks.iter().filter(|m| m.0).count() == 5);
    each_way_in(&colored_book, 0, &|s| {
        click(s, "filter-sort-color");
        click(s, "filter-font-true-0");
    }, &|_, after| after.marks.iter().take(4).all(|m| m.1) && after.marks.iter().filter(|m| m.1).count() == 4);
    // The icon of the first row (100, the lowest third: 100 to 700 of 100 to 2,000 by percent) first.
    each_way_in(&colored_book, 1, &|s| {
        click(s, "filter-sort-color");
        click(s, "filter-icon-true-0");
    }, &|before, after| after.cells != before.cells && amounts(after).iter().take(7).all(|a| *a <= 700.0));
}

/// T27: 色フィルター by the cell colour, the font colour and the icon: only the rows of it.
pub(crate) fn t27_filter_by_color() {
    each_way_in(&colored_book, 1, &|s| {
        click(s, "filter-color");
        click(s, "filter-fill-false-0");
    }, &|_, after| shown_count(after) == 5 && after.shown.iter().zip(&after.marks).all(|(shown, m)| *shown == m.0));
    each_way_in(&colored_book, 0, &|s| {
        click(s, "filter-color");
        click(s, "filter-font-false-0");
    }, &|_, after| shown_count(after) == 4 && after.shown.iter().zip(&after.marks).all(|(shown, m)| *shown == m.1));
    each_way_in(&colored_book, 1, &|s| {
        click(s, "filter-color");
        click(s, "filter-icon-false-0");
    }, &|_, after| shown_count(after) == 7 && after.shown.iter().zip(amounts(after)).all(|(shown, a)| *shown == (a <= 700.0)));
}

/// T30: テキスト フィルター: を含む「藤」(佐藤, 伊藤), で始まる「高」(高橋), and ユーザー設定フィルター with two conditions joined by OR (= 佐藤 or = 鈴木;
/// the second comparison and OR are set on the dialog's state, its field typed).
pub(crate) fn t30_text_conditions() {
    let names = |st: &State| (1..=20).filter(|r| st.shown[r - 1]).map(|r| st.cells[r * 4].clone()).collect::<Vec<_>>();
    each_way(0, &|s| condition(s, "filter-op-10", "藤"), &|_, after| shown_count(after) == 5 && names(after).iter().all(|n| n.contains('藤')));
    each_way(0, &|s| condition(s, "filter-op-6", "高"), &|_, after| shown_count(after) == 3 && names(after).iter().all(|n| n.starts_with('高')));
    each_way(0, &|s| {
        click(s, "filter-conditions");
        click(s, "filter-custom");
        s.type_text("佐藤");
        s.update(|e, w, cx| {
            let second = match e.wb().panels.filter_dialog.as_ref().map(|p| &p.dialog) {
                Some(crate::filter::FilterDialog::Condition(d)) => d.values[1].clone(),
                _ => panic!("the condition dialog"),
            };
            second.update(cx, |i, cx| i.set_value("鈴木", w, cx));
            e.with_condition(cx, |d| {
                d.ops[1] = Some(0);
                d.and = false;
            });
        });
        click(s, "filter-dialog-ok");
    }, &|_, after| shown_count(after) == 6 && names(after).iter().all(|n| n == "佐藤" || n == "鈴木"));
}

/// T31: 日付フィルター, today the 7th of October 2026: 今日 (and the list ticks only what is left), 今月, 期間内の全日付 > 10 月 and 第 4 四半期, より前 10/5.
pub(crate) fn t31_date_conditions() {
    set_today(Some(7));
    each_way_in(&tall_book, 2, &|s| {
        click(s, "filter-conditions");
        click(s, "filter-period-today");
        assert_eq!(s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().ticked.len()), 1, "the list ticks the day left");
    }, &|_, after| after.shown.iter().enumerate().all(|(i, v)| *v == (i == 6)));
    each_way_in(&tall_book, 2, &|s| {
        click(s, "filter-conditions");
        click(s, "filter-period-thisMonth");
    }, &|_, after| shown_count(after) == 20 && after.filter.contains("thisMonth"));
    for (item, key) in [("filter-m10", "M10"), ("filter-q4", "Q4")] {
        each_way_in(&tall_book, 2, &|s| {
            click(s, "filter-conditions");
            click(s, "filter-all-dates");
            click(s, item);
        }, &|_, after| shown_count(after) == 20 && after.filter.contains(key));
    }
    each_way_in(&tall_book, 2, &|s| condition(s, "filter-op-14", "2026/10/5"), &|_, after| after.shown.iter().enumerate().all(|(i, v)| *v == (i < 4)));
    set_today(None);
}

/// T35: on, 佐藤 unticked, then a press outside the panel on a cell, another column's ▼, a column heading, the sheet tabs, a button of the
/// title bar and the formula bar: on keeps the change (OK), off drops it (キャンセル), wherever it is; the press does nothing else there
/// (popup_guard: no cell or column selected), and another ▼ opens its panel after.
pub(crate) fn t35_every_kind_of_outside_click() {
    for on in [true, false] {
        for target in ["cell", "arrow", "heading", "tabs", "title bar", "formula bar"] {
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let mut s = book();
            let _probe = buttons::Probe::new();
            arrow(&mut s, 0);
            tick(&mut s, "佐藤");
            s.settle();
            let selected = s.with(|e, _| (e.current_cell(), e.selected_range()));
            let center = |b: gpui_kit::Bounds<gpui_kit::Pixels>| (f32::from(b.center().x), f32::from(b.center().y));
            let at = match target {
                "cell" => center(s.with(|e, _| e.validation_cell_bounds(9, 9)).unwrap()),
                "arrow" => {
                    let corner = s.with(|e, _| e.cell_corner(3, 0)).unwrap();
                    (f32::from(corner.x) - 6.0, f32::from(corner.y) - 6.0)
                }
                "heading" => {
                    let b = s.with(|e, _| e.validation_cell_bounds(6, 0)).unwrap();
                    (f32::from(b.center().x), f32::from(b.origin.y) - 8.0)
                }
                "tabs" => center(buttons::bounds("sheet-tabs-left").expect("the sheet tabs' button")),
                "title bar" => center(buttons::bounds("title-draw").expect("a button of the title bar")),
                _ => center(buttons::bounds("formula-bar-field").expect("the formula bar")),
            };
            s.click(at);
            s.settle();
            let hidden = 20 - shown_count(&state(&mut s));
            assert_eq!(hidden, if on { 3 } else { 0 }, "live {on}, a press on the {target}");
            if target == "arrow" {
                assert_eq!(s.with(|e, _| e.wb().filter_panel.as_ref().map(|p| p.column)), Some(3), "the other ▼ opens its panel after");
                close(&mut s, Close::Cancel);
                assert_eq!(20 - shown_count(&state(&mut s)), hidden);
            } else {
                assert!(s.with(|e, _| e.wb().filter_panel.is_none()), "live {on}, a press on the {target} closes the panel");
                assert_eq!(s.with(|e, _| (e.current_cell(), e.selected_range())), selected, "live {on}: the press on the {target} selects nothing");
            }
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T39: on, 今日 with today the 7th, the day changed to the 8th before OK: OK works the condition out again, the 8th's row shows.
pub(crate) fn t39_ok_recomputes_the_conditions() {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    set_today(Some(7));
    let mut s = tall_book();
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    click(&mut s, "filter-conditions");
    click(&mut s, "filter-period-today");
    assert!(state(&mut s).shown.iter().enumerate().all(|(i, v)| *v == (i == 6)), "the 7th shows while open");
    set_today(Some(8));
    close(&mut s, Close::Ok);
    let after = state(&mut s);
    set_today(None);
    assert!(after.shown.iter().enumerate().all(|(i, v)| *v == (i == 7)), "OK on the 8th: the 8th's row ({:?})", after.shown);
}

/// T40: the table of B2 (made by Ctrl+T, with a totals row) and of B3 (read from a file) as the sheet's filter: T20, T24, T29, T31 and T33 on and
/// off and each way to close. The totals row stays where it is, and the sheet has no filter of its own.
pub(crate) fn t40_tables_behave_as_the_sheet_filter() {
    set_today(Some(7));
    for saved in [false, true] {
        let make = move || table_book(saved);
        let table = |after: &State| after.filter.starts_with("None [Some(");
        // The totals row stays the last (its SUBTOTALs count what shows).
        let totals = |before: &State, after: &State| before.cells[84] == "集計" && after.cells[84] == before.cells[84]; // i18n-ok (the totals row's label)
        each_way_in(&make, 0, &|s| tick(s, "佐藤"), &|b, a| table(a) && totals(b, a) && 20 - shown_count(a) == 3);
        each_way_in(&make, 1, &|s| click(s, "filter-asc"), &|b, a| table(a) && totals(b, a) && amounts(a).windows(2).all(|w| w[0] <= w[1]));
        each_way_in(&make, 1, &|s| condition(s, "filter-op-2", "1000"), &|b, a| table(a) && totals(b, a) && shown_count(a) == 10);
        each_way_in(&make, 2, &|s| {
            click(s, "filter-conditions");
            click(s, "filter-period-today");
        }, &|b, a| table(a) && totals(b, a) && shown_count(a) == 1);
        each_way_in(&make, 1, &|s| {
            click(s, "filter-asc");
            click(s, "filter-conditions");
            click(s, "filter-above");
            click(s, "filter-below");
        }, &|b, a| table(a) && totals(b, a) && a.filter.contains("AboveAverage(false)") && a.cells != b.cells);
    }
    set_today(None);
}

/// T41: the sheet's filter (A1:D21) and a table (H1:I5) side by side: a change of the table's ▼ undone by キャンセル or made by OK leaves the
/// sheet's filter as it is, and the other way round.
pub(crate) fn t41_sheet_filter_and_table_side_by_side() {
    use crate::filter::FilterTarget;
    let filters = |s: &mut Scenario| s.with(|e, _| { let sh = sheet_of_slide(e.slide()).unwrap(); (format!("{:?}", sh.auto_filter.as_ref().map(|f| &f.columns)), format!("{:?}", sh.tables[0].filter.as_ref().map(|f| &f.columns))) });
    for on in [true, false] {
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let mut s = book();
        for (row, values) in [["品", "数"], ["a", "1"], ["b", "5"], ["c", "3"], ["d", "7"]].into_iter().enumerate() { // i18n-ok (test data)
            for (col, value) in values.into_iter().enumerate() {
                s.click_cell(&ibis_doc_model::cell_name(7 + col as u32, row as u32));
                s.enter(value, "enter");
            }
        }
        s.click_cell("H2");
        s.key("cmd-t");
        s.key("enter");
        s.click_cell("J10");
        let _probe = buttons::Probe::new();
        let start = filters(&mut s);
        // The table's ▼ (H1): キャンセル, then OK.
        arrow(&mut s, 7);
        assert_eq!(s.with(|e, _| e.wb().filter_panel.as_ref().map(|p| p.target)), Some(FilterTarget::Table(0)));
        tick(&mut s, "a");
        close(&mut s, Close::Cancel);
        assert_eq!(filters(&mut s), start, "live {on}: the table's キャンセル");
        arrow(&mut s, 7);
        tick(&mut s, "a");
        close(&mut s, Close::Ok);
        let table_made = filters(&mut s);
        assert_eq!(table_made.0, start.0, "live {on}: the table's OK leaves the sheet's filter");
        assert_ne!(table_made.1, start.1);
        // The sheet's ▼ (A1): キャンセル, then OK.
        arrow(&mut s, 0);
        assert_eq!(s.with(|e, _| e.wb().filter_panel.as_ref().map(|p| p.target)), Some(FilterTarget::Sheet));
        tick(&mut s, "佐藤");
        close(&mut s, Close::Cancel);
        assert_eq!(filters(&mut s), table_made, "live {on}: the sheet's キャンセル");
        arrow(&mut s, 0);
        tick(&mut s, "佐藤");
        close(&mut s, Close::Ok);
        let both = filters(&mut s);
        assert_eq!(both.1, table_made.1, "live {on}: the sheet's OK leaves the table's filter");
        assert_ne!(both.0, table_made.0);
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// T42: a right-to-left sheet (K0129): T20 on and off, OK and キャンセル, by its ▼ at the left of the heading.
pub(crate) fn t42_right_to_left_sheet() {
    use ibis_doc_model::{Command, SheetCommand};
    for on in [true, false] {
        for how in [Close::Ok, Close::Cancel] {
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let mut s = book();
            let sheet = s.with(|e, _| e.slide().id);
            s.update(move |e, _, cx| e.execute(vec![Command::Sheet(SheetCommand::SetRightToLeft { sheet, on: true })], cx));
            s.update(|e, _, _| e.start_right_to_left_sheet());
            s.draw_once();
            let before = state(&mut s);
            let _probe = buttons::Probe::new();
            rtl_arrow(&mut s, 0);
            tick(&mut s, "佐藤");
            assert_eq!(20 - shown_count(&state(&mut s)), if on { 3 } else { 0 }, "open, live {on}");
            close(&mut s, how);
            let after = state(&mut s);
            if how == Close::Ok {
                assert_eq!(20 - shown_count(&after), 3, "live {on}, OK");
            } else {
                assert_eq!(after, before, "live {on}, キャンセル");
            }
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

// ---- K0187 追補 (tasks/doc/test-design/K0187-ok-reapply.md, issues K0209): OK works the filter out again from the cells as they are now. ----

const B5_NAMES: [&str; 4] = ["未", "済", "未", "保留"]; // i18n-ok (test data)
const B5_C: [&str; 12] = ["0", "1", "0", "", "0", "1", "0", "0", "", "1", "0", "0"];

/// The CSV of B5: 12 rows of 番号, 名前 (未・済・保留), 判断 (0, 1, two blanks), 金額.
fn b5_csv() -> String {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let mut csv = String::from("番号,名前,判断,金額\n"); // i18n-ok (test data)
    for i in 0..12usize {
        csv.push_str(&format!("{},{},{},{}\n", i + 1, B5_NAMES[i % 4], B5_C[i], (i + 1) * 100));
    }
    crate::shell::scenario::write_input(dir.join("k0187-b5.csv"), csv).unwrap();
    "target/scenario-input/k0187-b5.csv".into()
}

/// Type `text` into the cell `at` and Enter.
fn put(s: &mut Scenario, at: &str, text: &str) {
    s.click_cell(at);
    s.enter(text, "enter");
}

/// The panel of `column`: untick `value`, OK.
fn untick_ok(s: &mut Scenario, column: u32, value: &str) {
    arrow(s, column);
    tick(s, value);
    close(s, Close::Ok);
}

/// B5 of the design (the I column of issues.xlsx): E 判定 `=IF(Bn="済",1,0)`, G1 `=SUBTOTAL(109,D2:D13)`, the filter on A1:E13 with 判断 1, 名前 保留
/// and 判定 1 left out. Shown: the 未 rows with 判断 0 or blank (rows 2, 4, 6, 8, 10, 12).
fn b5() -> Scenario {
    b5_with(&|_| {})
}

/// B5 with `before` done before the sheet's filter is made (while every row shows).
fn b5_with(before: &dyn Fn(&mut Scenario)) -> Scenario {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = Scenario::open(&b5_csv());
    s.size(1280., 1400.);
    judged(&mut s);
    put(&mut s, "G1", "=SUBTOTAL(109,D2:D13)");
    before(&mut s);
    s.click_cell("A1");
    s.menu("xlsx.filter");
    let _probe = buttons::Probe::new();
    untick_ok(&mut s, 2, "1");
    untick_ok(&mut s, 1, "保留"); // i18n-ok (test data)
    judge_out(&mut s);
    s.click_cell("J1");
    assert_eq!(shown5(&mut s), [2, 4, 6, 8, 10, 12], "B5's rows shown");
    s
}

/// E of B5: 判定 and `=IF(Bn="済",1,0)` (by a command: the typed quotes and 済 depend on the keyboard).
fn judged(s: &mut Scenario) {
    s.update(|e, _, cx| {
        use ibis_doc_model::{CellInput, CellValue, Command, PutCell, SheetCommand};
        let slide = e.current_slide;
        let mut cells = vec![PutCell { row: 0, column: 4, input: CellInput::Value(CellValue::Text("判定".into())), style: None }]; // i18n-ok (test data)
        cells.extend((1..=12u32).map(|r| PutCell { row: r, column: 4, input: CellInput::Formula(format!("IF(B{}=\"済\",1,0)", r + 1)), style: None })); // i18n-ok (test data)
        e.run_sheet(vec![Command::Sheet(SheetCommand::PasteCells { sheet: slide, cells })], cx);
    });
    let e = s.with(|e, _| (1..=12u32).map(|r| sheet_of_slide(e.slide()).unwrap().cell(r, 4).map_or(String::new(), |c| c.text.clone())).collect::<Vec<_>>());
    assert_eq!(e.iter().filter(|v| *v == "1").count(), 3, "判定 {e:?}");
}

/// 判定 1 left out (by a command: the list of 判定's ▼ has no 1, its rows being hidden by 判断 already, as in Excel).
fn judge_out(s: &mut Scenario) {
    s.update(|e, _, cx| {
        let target = e.wb().filter_panel.as_ref().map(|p| p.target).unwrap_or_else(|| if sheet_of_slide(e.slide()).unwrap().auto_filter.is_some() { crate::filter::FilterTarget::Sheet } else { crate::filter::FilterTarget::Table(0) });
        e.filter_column_in(target, 4, Some(ibis_doc_model::ColumnFilter::Values(vec!["0".into()])), cx);
    });
}

/// The rows of B5 shown (1-based, of 2..=13).
fn shown5(s: &mut Scenario) -> Vec<u32> {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        (1..=12u32).filter(|r| sheet.rows.get(*r as usize).is_some_and(|h| *h > 0)).map(|r| r + 1).collect()
    })
}

/// What A5 compares: the rows shown, `filtered_rows`, the cells A1:G13, the conditions.
#[derive(Clone, Debug, PartialEq)]
struct State5 {
    shown: Vec<u32>,
    filtered: Vec<u32>,
    cells: Vec<String>,
    filter: String,
}

fn state5(s: &mut Scenario) -> State5 {
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        State5 {
            shown: (1..=12u32).filter(|r| sheet.rows.get(*r as usize).is_some_and(|h| *h > 0)).map(|r| r + 1).collect(),
            filtered: sheet.filtered_rows.iter().copied().collect(),
            cells: (0..=12u32).flat_map(|r| (0..7u32).map(move |c| (r, c))).map(|(r, c)| sheet.cell(r, c).map_or(String::new(), |x| x.text.clone())).collect(),
            filter: format!("{:?} {:?}", sheet.auto_filter.as_ref().map(|f| &f.columns), sheet.tables.iter().map(|t| t.filter.as_ref().map(|f| &f.columns)).collect::<Vec<_>>()),
        }
    })
}

fn g1(s: &mut Scenario) -> String {
    s.with(|e, _| sheet_of_slide(e.slide()).unwrap().cell(0, 6).map_or(String::new(), |c| c.text.clone()))
}

fn steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_steps())
}

/// (K0300: on, there is no OK; Enter is it.)
const OK_WAYS: [(Close, bool); 4] = [(Close::Enter, true), (Close::Outside, true), (Close::Ok, false), (Close::Enter, false)];

/// O1: C4 (判断, shown) made 1, then the ▼ of 判断 opened and closed by OK, Enter, the search box's Enter, a click outside (on) or another ▼ (on),
/// changing nothing: row 4 is hidden, the rest as they were, G1 less by row 4's 金額, the sheet as データ > 再適用 makes it.
pub(crate) fn o1_ok_without_changes_reapplies_every_way_of_ok() {
    let reapplied = {
        let mut s = b5();
        put(&mut s, "C4", "1");
        s.menu("xlsx.reapply-filter");
        state5(&mut s)
    };
    assert_eq!(reapplied.shown, [2, 6, 8, 10, 12], "データ > 再適用 hides row 4");
    for on in [true, false] {
        for way in ["ok", "enter", "search-enter", "outside", "another-arrow"] {
            if !on && matches!(way, "outside" | "another-arrow") {
                continue;
            }
            let mut s = b5();
            put(&mut s, "C4", "1");
            let total = g1(&mut s);
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let _probe = buttons::Probe::new();
            arrow(&mut s, 2);
            match way {
                "ok" => close(&mut s, Close::Ok),
                "enter" => close(&mut s, Close::Enter),
                "search-enter" => {
                    let search = s.with(|e, _| e.wb().filter_panel.as_ref().unwrap().search.clone());
                    s.update(|_, window, cx| search.update(cx, |i, cx| i.focus(window, cx)));
                    close(&mut s, Close::Enter);
                }
                "outside" => close(&mut s, Close::Outside),
                _ => {
                    arrow(&mut s, 1);
                    close(&mut s, Close::Cancel);
                }
            }
            assert_eq!(state5(&mut s), reapplied, "live {on}, {way}: as 再適用");
            let less = total.parse::<f64>().unwrap() - g1(&mut s).parse::<f64>().unwrap();
            assert_eq!(less, 300.0, "live {on}, {way}: G1 less by row 4's 金額");
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O2: closed by キャンセル, Esc, a click outside (off) or another ▼ (off): row 4 stays shown, the sheet and the undo steps as before.
pub(crate) fn o2_cancel_does_not_reapply() {
    for (how, on) in [(Close::Cancel, true), (Close::Escape, true), (Close::Cancel, false), (Close::Escape, false), (Close::Outside, false)] {
        let mut s = b5();
        put(&mut s, "C4", "1");
        let (before, n) = (state5(&mut s), steps(&mut s));
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let _probe = buttons::Probe::new();
        arrow(&mut s, 2);
        close(&mut s, how);
        assert_eq!((state5(&mut s), steps(&mut s)), (before, n), "{how:?} live {on}");
    }
    let mut s = b5();
    put(&mut s, "C4", "1");
    let before = state5(&mut s);
    crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    arrow(&mut s, 1);
    close(&mut s, Close::Cancel);
    assert_eq!(state5(&mut s), before, "another ▼, live off");
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O3: a row made 保留 (名前), a row made 済 (判定 1 by its formula) and a row made 判断 1: OK on any column's ▼ (名前, 判定, 番号, 金額) hides all three.
pub(crate) fn o3_ok_on_any_column_reapplies_the_whole_filter() {
    for column in [1, 4, 0, 3] {
        for on in [true, false] {
            let mut s = b5();
            put(&mut s, "B6", "保留"); // i18n-ok (test data)
            put(&mut s, "B8", "済"); // i18n-ok (test data)
            put(&mut s, "C10", "1");
            assert_eq!(shown5(&mut s), [2, 4, 6, 8, 10, 12]);
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let _probe = buttons::Probe::new();
            arrow(&mut s, column);
            close(&mut s, Close::Ok);
            assert_eq!(shown5(&mut s), [2, 4, 12], "column {column} live {on}");
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O4: (1) 判断's blank left out too, a shown 0 cleared: OK hides it. (2) 判定 made `=IF($K$1="x",0,…)` and K1 x: OK on 判定 shows the 済 rows.
pub(crate) fn o4_blank_values_and_rows_that_come_back() {
    let mut s = b5();
    let _probe = buttons::Probe::new();
    untick_ok(&mut s, 2, "");
    assert_eq!(shown5(&mut s), [2, 4, 6, 8, 12]);
    s.click_cell("C4");
    s.key("delete");
    arrow(&mut s, 2);
    close(&mut s, Close::Ok);
    assert_eq!(shown5(&mut s), [2, 6, 8, 12], "(1) the cleared 判断 is hidden");
    drop(_probe);
    drop(s);
    let mut s = b5();
    // 判定 of every row reads K1, and row 3 (hidden) made 未 with 判断 0 and 判定 1 until K1 is x: hidden only by 判定 (hidden rows are not
    // typed into, so by a command).
    s.update(|e, _, cx| {
        use ibis_doc_model::{CellInput, CellValue, Command, PutCell, SheetCommand};
        let slide = e.current_slide;
        let mut cells: Vec<PutCell> = (1..=12u32).map(|r| PutCell { row: r, column: 4, input: CellInput::Formula(format!("IF($K$1=\"x\",0,IF(B{}=\"済\",1,0))", r + 1)), style: None }).collect(); // i18n-ok (test data)
        cells.retain(|c| c.row != 2);
        cells.push(PutCell { row: 2, column: 4, input: CellInput::Formula("IF($K$1=\"x\",0,1)".into()), style: None });
        cells.push(PutCell { row: 2, column: 1, input: CellInput::Value(CellValue::Text("未".into())), style: None }); // i18n-ok (test data)
        cells.push(PutCell { row: 2, column: 2, input: CellInput::Value(CellValue::Number(0.0)), style: None });
        e.run_sheet(vec![Command::Sheet(SheetCommand::PasteCells { sheet: slide, cells })], cx);
    });
    assert_eq!(shown5(&mut s), [2, 4, 6, 8, 10, 12]);
    put(&mut s, "K1", "x");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 4);
    close(&mut s, Close::Ok);
    let dump = s.with(|e, _| { let sh = sheet_of_slide(e.slide()).unwrap(); format!("{:?} {:?} {:?}", (0..14u32).map(|r| (1..5u32).map(|c| sh.cell(r, c).map_or(String::new(), |x| format!("{}{}", x.text, x.formula.as_deref().unwrap_or("")))).collect::<Vec<_>>()).collect::<Vec<_>>(), sh.cell(0, 10).map(|c| c.text.clone()), sh.filtered_rows) });
    assert_eq!(shown5(&mut s), [2, 3, 4, 6, 8, 10, 12], "(2) row 3 comes back (判定 0): {dump}");
}

/// O5 (E1: shown at opening): on, opening the ▼ of 判断 after C4 was made 1 hides row 4 at once; キャンセル and Esc show it again, OK keeps it
/// hidden. Off, the sheet stays as it was while open.
pub(crate) fn o5_live_shows_the_reapply_when_the_panel_opens() {
    for how in [Close::Cancel, Close::Escape, Close::Ok] {
        let mut s = b5();
        put(&mut s, "C4", "1");
        let before = state5(&mut s);
        crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
        let _probe = buttons::Probe::new();
        arrow(&mut s, 2);
        assert_eq!(shown5(&mut s), [2, 6, 8, 10, 12], "on: hidden at opening");
        close(&mut s, how);
        if how == Close::Ok {
            assert_eq!(shown5(&mut s), [2, 6, 8, 10, 12]);
        } else {
            assert_eq!(state5(&mut s), before, "{how:?} shows it again");
        }
    }
    let mut s = b5();
    put(&mut s, "C4", "1");
    crate::shell::settings::set(LIVE_UPDATE_KEY, "0");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    assert_eq!(shown5(&mut s), [2, 4, 6, 8, 10, 12], "off: as it was while open");
    close(&mut s, Close::Cancel);
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O6: 0 unticked and ticked again (no change in the end): on, row 4 hidden while open; off, as it was; OK hides it either way.
pub(crate) fn o6_untick_and_tick_again_then_ok() {
    for on in [true, false] {
        let mut s = b5();
        put(&mut s, "C4", "1");
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let _probe = buttons::Probe::new();
        arrow(&mut s, 2);
        tick(&mut s, "0");
        tick(&mut s, "0");
        assert_eq!(shown5(&mut s), if on { vec![2, 6, 8, 10, 12] } else { vec![2, 4, 6, 8, 10, 12] }, "live {on} while open");
        close(&mut s, Close::Ok);
        assert_eq!(shown5(&mut s), [2, 6, 8, 10, 12], "live {on}: OK");
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O7: sorted only (金額 ascending, then OK): the shown rows in order and the row made 判断 1 hidden, one undo step.
pub(crate) fn o7_sort_only_then_ok_also_reapplies() {
    for on in [true, false] {
        let mut s = b5();
        put(&mut s, "C4", "1");
        let n = steps(&mut s);
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let _probe = buttons::Probe::new();
        arrow(&mut s, 3);
        click(&mut s, "filter-asc");
        close(&mut s, Close::Ok);
        let st = state5(&mut s);
        let shown_amounts: Vec<f64> = st.shown.iter().map(|r| st.cells[(*r as usize - 1) * 7 + 3].parse().unwrap()).collect();
        assert!(shown_amounts.windows(2).all(|w| w[0] <= w[1]), "live {on}: sorted {shown_amounts:?}");
        assert!(!shown_amounts.contains(&300.0) && shown_amounts.len() == 5, "live {on}: the 判断 1 row hidden {shown_amounts:?}");
        assert_eq!(steps(&mut s), n + 1, "live {on}: one step");
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O8: the condition changed (the blank left out too): row 4, made 1, is hidden as well.
pub(crate) fn o8_ok_with_changes_still_reapplies() {
    let mut s = b5();
    put(&mut s, "C4", "1");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    tick(&mut s, "");
    close(&mut s, Close::Ok);
    assert_eq!(shown5(&mut s), [2, 6, 8, 12]);
}

/// B5 made a table by Ctrl+T (B5T), its three conditions set by the table's ▼.
fn b5t() -> Scenario {
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let mut s = Scenario::open(&b5_csv());
    s.size(1280., 1400.);
    judged(&mut s);
    s.click_cell("A2");
    s.key("cmd-t");
    s.key("enter");
    assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().tables.first().is_some_and(|t| t.filter.is_some())), "B5T: a table");
    let _probe = buttons::Probe::new();
    untick_ok(&mut s, 2, "1");
    untick_ok(&mut s, 1, "保留"); // i18n-ok (test data)
    judge_out(&mut s);
    s.click_cell("J1");
    assert_eq!(shown5(&mut s), [2, 4, 6, 8, 10, 12], "B5T's rows shown");
    s
}

/// O9: O1 by the table's ▼: row 4 hidden, the sheet has no filter of its own.
pub(crate) fn o9_table_ok_without_changes_reapplies() {
    for (how, on) in OK_WAYS {
        let mut s = b5t();
        put(&mut s, "C4", "1");
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let _probe = buttons::Probe::new();
        arrow(&mut s, 2);
        close(&mut s, how);
        assert_eq!(shown5(&mut s), [2, 6, 8, 10, 12], "{how:?} live {on}");
        assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().auto_filter.is_none()));
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O10: the sheet's filter (A1:E13) and a table (L1:M8; G1 holds the SUBTOTAL) side by side: OK on one ▼ works out only its own filter.
pub(crate) fn o10_only_the_arrows_own_filter_is_reapplied() {
    // B5S: a table L1:M8 (品, 数) made while every row shows, then B5's filter.
    let mut s = b5_with(&|s| {
        s.size(1400., 900.);
        for (row, values) in [["品", "数"], ["a", "1"], ["b", "5"], ["c", "3"], ["d", "7"], ["e", "2"], ["f", "4"], ["g", "6"]].into_iter().enumerate() { // i18n-ok (test data)
            for (col, value) in values.into_iter().enumerate() {
                put(s, &ibis_doc_model::cell_name(11 + col as u32, row as u32), value);
            }
        }
        s.click_cell("L2");
        s.key("cmd-t");
        s.key("enter");
        assert!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().tables.first().is_some_and(|t| t.range.first_column == 11 && t.range.last_row == 7)), "B5S: the table L1:M8");
    });
    let _probe = buttons::Probe::new();
    // The table leaves out e (row 6, which B5 shows).
    untick_ok(&mut s, 11, "e");
    s.click_cell("J20");
    assert!(!shown5(&mut s).contains(&6), "the table hides e's row (row 6)");
    // Row 4: 判断 made 1 (the sheet's filter); row 2: the table's a made e (the table's filter).
    put(&mut s, "C4", "1");
    put(&mut s, "L2", "e");
    arrow(&mut s, 11);
    close(&mut s, Close::Ok);
    assert!(!shown5(&mut s).contains(&2), "the table's OK hides its row 2 (e)");
    assert!(shown5(&mut s).contains(&4), "the sheet's row 4 stays shown");
    arrow(&mut s, 2);
    close(&mut s, Close::Ok);
    assert!(!shown5(&mut s).contains(&4), "the sheet's OK hides row 4");
    assert!(!shown5(&mut s).contains(&6), "the table's row 6 (e) stays hidden");
}

/// O11: rows inserted in the range (6 above, 判断 1 and 0): OK on 判断 hides the 1 and shows the 0.
pub(crate) fn o11_inserted_rows_are_filtered_by_ok() {
    let mut s = b5();
    // Row 7 (番号 6, hidden by 判断 1) gets two rows above it, under the shown row 6.
    s.click_cell("A6");
    s.key("down");
    s.menu("xlsx.insert-row-above");
    let at = s.with(|e, _| e.current_cell().unwrap().1 + 1);
    put(&mut s, &format!("A{at}"), "13");
    put(&mut s, &format!("B{at}"), "未"); // i18n-ok (test data)
    put(&mut s, &format!("C{at}"), "1");
    put(&mut s, &format!("E{at}"), "0");
    s.click_cell(&format!("A{at}"));
    s.menu("xlsx.insert-row-above");
    put(&mut s, &format!("A{at}"), "14");
    put(&mut s, &format!("B{at}"), "未"); // i18n-ok (test data)
    put(&mut s, &format!("C{at}"), "0");
    put(&mut s, &format!("E{at}"), "0");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    close(&mut s, Close::Ok);
    let shown = s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        (1..=14u32).filter(|r| sheet.rows.get(*r as usize).is_some_and(|h| *h > 0)).map(|r| sheet.cell(r, 0).map_or(String::new(), |c| c.text.clone())).collect::<Vec<_>>()
    });
    let dump = s.with(|e, _| { let sh = sheet_of_slide(e.slide()).unwrap(); format!("{:?} {:?} {:?}", (0..16u32).map(|r| sh.rows.get(r as usize).copied()).collect::<Vec<_>>(), sh.filtered_rows, (0..16u32).map(|r| sh.cell(r, 0).map_or(String::new(), |c| c.text.clone())).collect::<Vec<_>>()) });
    assert!(shown.contains(&"14".to_string()) && !shown.contains(&"13".to_string()), "{shown:?} {dump}");
}

/// O12 (E2: the range as it is decided now): a row written just under the range is not in it, OK leaves it shown.
pub(crate) fn o12_rows_written_below_the_range() {
    let mut s = b5();
    let range = s.with(|e, _| sheet_of_slide(e.slide()).unwrap().auto_filter.as_ref().unwrap().range);
    put(&mut s, "A14", "13");
    put(&mut s, "C14", "1");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    close(&mut s, Close::Ok);
    let (range_after, shown14) = s.with(|e, _| { let sh = sheet_of_slide(e.slide()).unwrap(); (sh.auto_filter.as_ref().unwrap().range, sh.rows.get(13).is_some_and(|h| *h > 0)) });
    assert_eq!(range_after, range);
    assert!(shown14, "row 14 is outside the range: shown");
}

/// O13: a value the list did not have (名前 却下, 金額 99999 with 金額 filtered by values): unticked in the list, and hidden by OK.
pub(crate) fn o13_new_values_are_not_in_the_kept_list() {
    let mut s = b5();
    put(&mut s, "B4", "却下"); // i18n-ok (test data)
    let _probe = buttons::Probe::new();
    arrow(&mut s, 1);
    let ticked = s.with(|e, _| { let p = e.wb().filter_panel.as_ref().unwrap(); (p.values.contains(&"却下".to_string()), p.ticked.contains("却下")) }); // i18n-ok (test data)
    assert_eq!(ticked, (true, false), "却下 is in the list, unticked");
    close(&mut s, Close::Ok);
    assert!(!shown5(&mut s).contains(&4), "却下's row hidden"); // i18n-ok (test data)
    drop(_probe);
    drop(s);
    let mut s = b5();
    let _probe = buttons::Probe::new();
    untick_ok(&mut s, 3, "1100");
    put(&mut s, "D4", "99999");
    arrow(&mut s, 3);
    close(&mut s, Close::Ok);
    assert!(!shown5(&mut s).contains(&4), "99999's row hidden");
}

/// O14: 判断 0 made 1 and back to 0: OK changes nothing and adds no step.
pub(crate) fn o14_value_changed_back_adds_nothing() {
    let mut s = b5();
    put(&mut s, "C4", "1");
    put(&mut s, "C4", "0");
    let (before, n) = (state5(&mut s), steps(&mut s));
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    close(&mut s, Close::Ok);
    assert_eq!((state5(&mut s), steps(&mut s)), (before, n));
}

/// O15: the OK that hides row 4 is one step: Undo shows row 4 (C4 still 1), Undo again C4 0; Redo C4 1 shown, Redo again hidden.
pub(crate) fn o15_reapply_by_ok_is_one_undo_step() {
    for (how, on) in OK_WAYS {
        let mut s = b5();
        put(&mut s, "C4", "1");
        let n = steps(&mut s);
        crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
        let _probe = buttons::Probe::new();
        arrow(&mut s, 2);
        close(&mut s, how);
        assert_eq!(steps(&mut s), n + 1, "{how:?} live {on}: one step");
        let c4 = |s: &mut Scenario| s.with(|e, _| sheet_of_slide(e.slide()).unwrap().cell(3, 2).map_or(String::new(), |c| c.text.clone()));
        s.key("cmd-z");
        assert!(shown5(&mut s).contains(&4) && c4(&mut s) == "1", "{how:?} live {on}: one Undo shows row 4");
        s.key("cmd-z");
        assert_eq!(c4(&mut s), "0");
        s.key("cmd-shift-z");
        assert!(shown5(&mut s).contains(&4) && c4(&mut s) == "1");
        s.key("cmd-shift-z");
        assert!(!shown5(&mut s).contains(&4), "{how:?} live {on}: Redo hides it again");
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O16: nothing changed: OK on 名前, 判断 and 判定 changes nothing, adds no step, and leaves the document as saved; Undo takes back J1.
pub(crate) fn o16_ok_with_nothing_changed_changes_nothing() {
    for (how, on) in OK_WAYS {
        for column in [1, 2, 4] {
            let mut s = b5();
            put(&mut s, "J1", "x");
            let (before, n, dirty) = (state5(&mut s), steps(&mut s), s.with(|e, _| e.document.is_dirty()));
            crate::shell::settings::set(LIVE_UPDATE_KEY, if on { "1" } else { "0" });
            let _probe = buttons::Probe::new();
            arrow(&mut s, column);
            close(&mut s, how);
            assert_eq!((state5(&mut s), steps(&mut s), s.with(|e, _| e.document.is_dirty())), (before, n, dirty), "{how:?} live {on} column {column}");
            s.key("cmd-z");
            assert_eq!(s.with(|e, _| sheet_of_slide(e.slide()).unwrap().cell(0, 9).map(|c| c.text.clone())), None, "Undo takes back J1");
        }
    }
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
}

/// O17: on, row 4 made 1, then a value unticked and ticked again and OK: one step, and one Undo gives the sheet before the panel.
pub(crate) fn o17_live_changes_and_reapply_are_one_step() {
    let mut s = b5();
    put(&mut s, "C4", "1");
    let (before, n) = (state5(&mut s), steps(&mut s));
    crate::shell::settings::set(LIVE_UPDATE_KEY, "1");
    let _probe = buttons::Probe::new();
    arrow(&mut s, 2);
    tick(&mut s, "0");
    tick(&mut s, "0");
    close(&mut s, Close::Ok);
    assert_eq!(steps(&mut s), n + 1);
    s.key("cmd-z");
    assert_eq!(state5(&mut s), before);
}
