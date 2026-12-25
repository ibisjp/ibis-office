// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0397: データ ▸ 並べ替え… opens the sort pane, chosen from the menu by the words the user sees. (The words stood on `xlsx.sort`, which sorts at once; the pane was 並べ替えの設定… two lines below.)
//! With nothing to sort, or on a protected sheet, the lines stay as they are and the window says why.
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::sort_range::{SortPlan, SortTarget};
use ibis_doc_model::{CellRange, ShapeKind};
use ibis_doc_model::sheet::CellValue;

/// The numbers are those of tasks/doc/test-design/K0397.md. (C09 and F04 are the rule tests `k0134`, `k0221_action_bar_rule` and the lints; E14 is `ibis-doc-service/tests/edits.rs`; G is seen on each system.)
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0397_a01_a02_ascending_and_descending_sort_at_once", at_once),
        ("xlsx::k0397_a03_d09_the_menu_opens_the_pane", the_menu_opens_the_pane),
        ("xlsx::k0397_a03_with_a_chart_selected", with_a_chart_selected),
        ("xlsx::k0397_a04_b09_b10_b13_e02_never_grey_and_say_why", never_grey_and_say_why),
        ("xlsx::k0397_a05_a09_every_way_in_does_the_same", every_way_in),
        ("xlsx::k0397_a06_a07_a08_the_words_in_every_language", the_words_in_every_language),
        ("xlsx::k0397_a10_e03_read_only_and_a_chart_sheet", nothing_where_nothing_can),
        ("xlsx::k0397_b01_b16_what_is_sorted_is_excels", what_is_sorted_is_excels),
        ("xlsx::k0397_b14_in_a_table", in_a_table),
        ("xlsx::k0397_b18_the_edges_of_the_sheet", the_edges_of_the_sheet),
        ("xlsx::k0397_b17_c01_c04_the_question_expands_or_not", the_question_expands_or_not),
        ("xlsx::k0397_b03_c05_c08_the_question_stands_before_every_sort_command", the_question_stands_before_every_command),
        ("xlsx::k0397_c06_c07_the_question_by_the_keys_and_again", the_question_by_the_keys),
        ("xlsx::k0397_d01_d02_d03_d05_d11_levels_are_copied_and_deleted_in_the_editor", levels_are_copied_and_deleted_in_the_editor),
        ("xlsx::k0397_d04_d06_d07_what_the_editors_buttons_leave", what_the_editors_buttons_leave),
        ("xlsx::k0397_d08_real_time_update_with_copy_and_delete", real_time_copy_and_delete),
        ("xlsx::k0397_d10_the_pane_waits_for_a_column", the_pane_waits_for_a_column),
        ("xlsx::k0397_d12_another_sheet_is_not_sorted", another_sheet_is_not_sorted),
        ("xlsx::k0397_e01_e09_undo_redo_and_a_cell_being_edited", undo_redo_and_editing),
        ("xlsx::k0397_e03_a_protected_sheet_is_told", a_protected_sheet_is_told),
        ("xlsx::k0397_e03_e04_protected_after_the_pane_opened", protected_after_the_pane_opened),
        ("xlsx::k0397_e05_merged_cells", merged_cells),
        ("xlsx::k0397_e04_e05_the_filters_own_sort", the_filters_own_sort),
        ("xlsx::k0397_e05_merged_two_rows_each", merged_two_rows_each),
        ("xlsx::k0397_e06_hidden_rows", hidden_rows),
        ("xlsx::k0397_e07_e08_e10_what_goes_with_the_row_and_what_stays", what_goes_with_the_row),
        ("xlsx::k0397_d09_c08_what_the_pane_opens_with", what_the_pane_opens_with),
        ("xlsx::k0397_d11_the_buttons_in_german_and_russian", the_buttons_in_long_languages),
        ("xlsx::k0397_e08_what_points_at_the_cells_stays", what_points_at_the_cells_stays),
        ("xlsx::k0397_e10_two_levels_saved", two_levels_saved),
        ("xlsx::k0397_e11_a_long_column_is_quick", a_long_column_is_quick),
        ("xlsx::k0397_e11_a_hundred_thousand_rows", a_hundred_thousand_rows),
        ("xlsx::k0397_e11_the_region_is_what_it_was", the_region_is_what_it_was),
        ("xlsx::k0397_e12_e13_the_order_of_kinds_and_of_equals", the_order_of_kinds),
        ("xlsx::k0397_e15_the_toast_again_and_away", the_toast_again_and_away),
        ("xlsx::k0397_f01_f02_f03_the_menus", the_menus),
        ("xlsx::k0397_f05_the_sidebars_list", the_sidebars_list),
        ("xlsx::k0397_p01_p22_pairs", pairs),
    ]
}

/// A new sheet with 点 / 3 / 1 / 2 in B2:B5.
fn sheet() -> Scenario {
    let mut s = super::new_sheet();
    for (at, text) in [("B2", "点"), ("B3", "3"), ("B4", "1"), ("B5", "2")] {
        s.click_cell(at);
        s.enter(text, "enter");
    }
    s
}

/// The line of データ that reads `words` on the screen (not looked for by its id: the words are what was wrong; a line's words are the menu layout's own when it has them, `menu.as.…`).
fn id_of(s: &mut Scenario, words: &str) -> &'static str {
    let lines = s.with(|e, _| {
        let mut menus = e.menus();
        ["xlsx.sort", "xlsx.sort-descending", "xlsx.sort-manage"].map(|id| (id, menus.find_mut(id).map(|i| i.label.to_string())))
    });
    lines.iter().find(|(_, label)| label.as_deref() == Some(words)).unwrap_or_else(|| panic!("no line reads {words}: {lines:?}")).0
}

fn choose(s: &mut Scenario, words: &str) {
    let id = id_of(s, words);
    s.menu(id);
    s.settle();
}

fn select(s: &mut Scenario, from: &str, to: &str) {
    s.click_cell(from);
    let cell = |at: &str| (at.as_bytes()[0] as u32 - b'A' as u32, at[1..].parse::<u32>().unwrap() - 1);
    let end = cell(to);
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        e.wb_mut().cell_ends.insert(slide, end);
        cx.notify();
    });
    s.settle();
}

/// The range in the pane, when the pane is on screen.
fn pane(s: &mut Scenario) -> Option<String> {
    s.update(|e, _, cx| {
        let p = e.wb().sort_edit.as_ref()?;
        (e.sidebar_open && p.ui.borrow().contains_key("range")).then(|| p.range.read(cx).value().to_string())
    })
}

fn told(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.active_toast().map(|t| t.to_string()))
}

fn the_menu_opens_the_pane() {
    // One cell of the data, an empty cell beside it (its region is the data), a range.
    for (cell, to) in [("B3", "B3"), ("B6", "B6"), ("B2", "B5")] {
        let mut s = sheet();
        select(&mut s, cell, to);
        // The sidebar was closed.
        s.update(|e, _, cx| {
            e.sidebar_open = false;
            cx.notify();
        });
        s.settle();
        choose(&mut s, "並べ替え…");
        let range = pane(&mut s).unwrap_or_else(|| panic!("{cell}: the pane is on screen"));
        assert!(range.starts_with("B2:B"), "{cell}: {range}");
        assert_eq!(s.value("B3"), CellValue::Number(3.0), "{cell}: nothing is sorted by opening it");
    }
}

fn with_a_chart_selected() {
    let mut s = Scenario::open("test/github-issue/367/sine_noise_LPF200Hz.xlsx");
    let chart = s.with(|e, _| e.slide().shapes.iter().position(|shape| matches!(shape.kind, ShapeKind::Chart(_)))).expect("the sheet has a chart");
    let at = s.shape_position(chart);
    s.click(at);
    assert!(s.with(|e, _| e.sheet_chart().is_some()), "the chart is selected");
    choose(&mut s, "並べ替え…");
    assert!(pane(&mut s).is_some() || told(&mut s).is_some(), "the pane, or why there is none");
}

const NO_DATA: &str = "データのあるセルを選んでください。";
const SEVERAL: &str = "その操作は複数の選択範囲に対しては実行できません";

/// The sheet measured in Excel: B2:D6 with a heading, numbers and texts, whose rows are told by D (r1..r4). F9 is a value alone, F12:F13 a heading and one row.
fn measured() -> Scenario {
    let mut s = super::new_sheet();
    let rows = [["点", "名", "印"], ["3", "b", "r1"], ["1", "d", "r2"], ["4", "a", "r3"], ["2", "c", "r4"]];
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            s.click_cell(&ibis_doc_model::cell_name(c as u32 + 1, r as u32 + 1));
            s.enter(text, "enter");
        }
    }
    for (at, text) in [("F9", "7"), ("F12", "head"), ("F13", "1")] {
        s.click_cell(at);
        s.enter(text, "enter");
    }
    s
}

fn range(text: &str) -> CellRange {
    let cell = |at: &str| (at.as_bytes()[0] as u32 - b'A' as u32, at[1..].parse::<u32>().unwrap() - 1);
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let ((first_column, first_row), (last_column, last_row)) = (cell(a), cell(b));
    CellRange { first_row, first_column, last_row, last_column }
}

/// The column's cells of rows 2 to 6.
fn column(s: &mut Scenario, letter: char) -> Vec<String> {
    (2..=6).map(|row| match s.value(&format!("{letter}{row}")) { CellValue::Text(t) => t.to_string(), CellValue::Number(n) => n.to_string(), other => format!("{other:?}") }).collect()
}

/// What each selection sorts, as measured in Excel (the numbers are those of tasks/doc/requests/K0397-excel-sort-selection.md). 7, 8: a whole column, a whole row.
fn what_is_sorted_is_excels() {
    let mut s = measured();
    let sort = |at: &str, column: u32, header: bool| SortPlan::Sort(SortTarget { range: range(at), column, header });
    let ask = |data: (&str, bool), selected: (&str, bool), column: u32| SortPlan::Ask {
        data: SortTarget { range: range(data.0), column, header: data.1 },
        selected: SortTarget { range: range(selected.0), column, header: selected.1 },
    };
    for (n, from, to, plan) in [
        (1, "B4", "B4", sort("B2:D6", 1, true)),
        (3, "B4", "C4", ask(("B2:D6", true), ("B4:C4", false), 1)),
        // (The heading above the selection is found: its rows are B3:B5 and it is named by B2.)
        (4, "B3", "B5", ask(("B2:D6", true), ("B2:B5", true), 1)),
        (5, "B2", "B6", ask(("B2:D6", true), ("B2:B6", true), 1)),
        (6, "B3", "C6", sort("B2:C6", 1, true)),
        (0, "B4", "C5", sort("B4:C5", 1, false)),
        (9, "H20", "H20", SortPlan::Refused("query.no-data")),
        (10, "H20", "H25", SortPlan::Refused("query.no-data")),
        (11, "F9", "F9", sort("F9", 5, false)),
        (12, "F13", "F13", sort("F12:F13", 5, true)),
        // 16: the active cell is not the first of the range.
        (16, "D3", "B6", sort("B2:D6", 3, true)),
        // The two of the document's 追加 beside B2:D6: an empty cell on the left, the heading.
        (0, "A4", "A4", sort("B2:D6", 1, true)),
        (0, "B2", "B2", sort("B2:D6", 1, true)),
        // All of the data, more than one line: as it is.
        (0, "B2", "D6", sort("B2:D6", 1, true)),
    ] {
        select(&mut s, from, to);
        assert_eq!(s.with(|e, _| e.sort_plan()), plan, "{n}: {from}:{to}");
    }
    // 2: an empty cell that touches the table.
    s.click_cell("B7");
    assert_eq!(s.with(|e, _| e.sort_plan()), sort("B2:D6", 1, true), "2");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r1", "r3"], "2");
    s.key("cmd-z");
    // 7 and 8.
    use ibis_doc_model::sheet_command::Axis;
    s.update(|e, _, cx| e.select_lines(Axis::Columns, 1, 1, cx));
    assert_eq!(s.with(|e, _| e.sort_plan()), ask(("B2:D6", true), ("B2:B6", false), 1), "7");
    // (選択した範囲だけを並べ替える: the heading is sorted too, and goes down.)
    choose(&mut s, "昇順で並べ替え");
    s.key("down");
    s.key("enter");
    s.settle();
    assert_eq!(column(&mut s, 'B'), ["1", "2", "3", "4", "点"], "7");
    assert_eq!(column(&mut s, 'D'), ["印", "r1", "r2", "r3", "r4"], "7");
    s.key("cmd-z");
    s.update(|e, _, cx| e.select_lines(Axis::Rows, 3, 3, cx));
    assert_eq!(s.with(|e, _| e.sort_plan()), ask(("B2:D6", true), ("B4:D4", false), 1), "8");
    // 13: two ranges.
    select(&mut s, "D3", "D4");
    s.update(|e, _, _| e.keep_with_selection(vec![range("B3:B4")]));
    assert_eq!(s.with(|e, _| e.sort_plan()), SortPlan::Refused("_xlsx.cannot-use-on-multiple-selections"), "13");
    // A column with nothing beside it is not asked about.
    select(&mut s, "F12", "F13");
    assert_eq!(s.with(|e, _| e.sort_plan()), sort("F12:F13", 5, true));
    drop(s);
    // 3, 8: 選択した範囲だけを並べ替える is one row: nothing changes, and nothing is said (measured).
    for whole_row in [false, true] {
        let mut s = measured();
        if whole_row {
            s.update(|e, _, cx| e.select_lines(Axis::Rows, 3, 3, cx));
        } else {
            select(&mut s, "B4", "C4");
        }
        let before = s.with(|e, _| (e.document.undo_len(), e.current_sheet().unwrap().1.cells.clone()));
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(question(&mut s), Some(true));
        s.key("down");
        s.key("enter");
        s.settle();
        assert_eq!((question(&mut s), told(&mut s)), (None, None), "whole row {whole_row}");
        assert_eq!(s.with(|e, _| (e.document.undo_len(), e.current_sheet().unwrap().1.cells.clone())), before, "whole row {whole_row}");
    }
    // 11, 12: nothing happens, and nothing is said.
    for cell in ["F9", "F13"] {
        let mut s = measured();
        s.click_cell(cell);
        let before = s.with(|e, _| e.document.undo_len());
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(told(&mut s), None, "{cell}");
        assert_eq!(s.with(|e, _| e.document.undo_len()), before, "{cell}: no step");
    }
    // 14: a table of texts only: its heading is known, though nothing tells it by the cells; the filter's range (15) likewise.
    for table in [true, false] {
        let mut s = super::new_sheet();
        for (at, text) in [("B2", "名"), ("B3", "b"), ("B4", "c"), ("B5", "a")] {
            s.click_cell(at);
            s.enter(text, "enter");
        }
        if table {
            s.update(|e, _, cx| {
                let _ = e.make_table(range("B2:B5"), true, cx);
            });
        } else {
            select(&mut s, "B2", "B5");
            s.menu("xlsx.filter");
        }
        s.click_cell("B4");
        assert_eq!(s.with(|e, _| e.sort_plan()), sort("B2:B5", 1, true), "table {table}");
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(["B2", "B3", "B4", "B5"].map(|at| s.value(at)), ["名", "a", "b", "c"].map(|t| CellValue::Text(t.into())), "table {table}");
    }
}

fn question(s: &mut Scenario) -> Option<bool> {
    s.with(|e, _| e.wb().panels.sort_ask.as_ref().map(|a| a.expand))
}

/// 並べ替える範囲の確認: 隣のデータも含めて並べ替える is chosen first and sorts the whole rows; 選択した範囲だけを並べ替える only the cells selected; キャンセル and Escape nothing. By the buttons and by the keys. The
/// selection is afterwards what it was.
fn the_question_expands_or_not() {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    let whole = (vec!["点", "1", "2", "3", "4"], vec!["印", "r2", "r4", "r1", "r3"]);
    // B3:B5 (3, 1, 4) alone: C and D keep their places.
    let part = (vec!["点", "1", "3", "4", "2"], vec!["印", "r1", "r2", "r3", "r4"]);
    let as_it_was = (vec!["点", "3", "1", "4", "2"], vec!["印", "r1", "r2", "r3", "r4"]);
    for width in [1200., 402.] {
        for (way, wanted) in [("ok", &whole), ("selection", &part), ("cancel", &as_it_was), ("enter", &whole), ("down enter", &part), ("escape", &as_it_was)] {
            let mut s = measured();
            select(&mut s, "B3", "B5");
            s.size(width, 800.);
            choose(&mut s, "昇順で並べ替え");
            assert_eq!(question(&mut s), Some(true), "{width} {way}: asked, with 隣のデータも含めて並べ替える chosen");
            assert!(s.with(|e, _| e.dialog_is_modal()), "{width} {way}: a dialog");
            buttons::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            if way == "ok" {
                s.screenshot(&format!("k0397-before-sorting-{width}"));
                for id in ["sort-ask-expand", "sort-ask-selection", "sort-ask-ok", "sort-ask-cancel"] {
                    let b = buttons::bounds(id).unwrap_or_else(|| panic!("{width}: {id} is drawn"));
                    assert!(f32::from(b.left()) >= 0. && f32::from(b.right()) <= width, "{width}: {id} is in the window: {b:?}");
                }
            }
            match way {
                "ok" => buttons::click(&mut s, "sort-ask-ok"),
                "selection" => {
                    buttons::click(&mut s, "sort-ask-selection");
                    assert_eq!(question(&mut s), Some(false));
                    buttons::click(&mut s, "sort-ask-ok");
                }
                "cancel" => buttons::click(&mut s, "sort-ask-cancel"),
                keys => {
                    for key in keys.split(' ') {
                        s.key(key);
                    }
                }
            }
            s.settle();
            assert_eq!(question(&mut s), None, "{width} {way}: closed");
            assert!(!s.with(|e, _| e.dialog_is_modal()), "{width} {way}: closed");
            assert_eq!((column(&mut s, 'B'), column(&mut s, 'D')), (wanted.0.iter().map(|t| t.to_string()).collect(), wanted.1.iter().map(|t| t.to_string()).collect()), "{width} {way}");
            assert_eq!(s.with(|e, _| e.selected_range()), Some(range("B3:B5")), "{width} {way}: the selection stays");
        }
    }
}

/// The other commands ask too, and go on with the choice: 降順, 並べ替え… (the pane has the range chosen) and the colours of the cell's menu.
fn the_question_stands_before_every_command() {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    for expand in [true, false] {
        for way in 0..4 {
            let mut s = measured();
            // B5 (4) filled: by its colour it goes to the top.
            s.update(|e, _, cx| {
                let slide = e.current_slide;
                e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetFormat { sheet: slide, ranges: vec![range("B5:D5")], change: ibis_doc_model::StyleChange::Fill(Some(ibis_doc_model::Rgb(0xFFFF00))) })], cx);
            });
            select(&mut s, "B5", "B3"); // (the active cell is the filled one)
            match way {
                0 => choose(&mut s, "降順で並べ替え"),
                1 => choose(&mut s, "並べ替え…"),
                2 => s.update(|e, _, cx| e.sort_by_selected_cell_color(cx)),
                _ => s.update(|e, w, cx| {
                    let entries = e.cell_menu();
                    let item = crate::shell::scenario::find_item(&entries, "xlsx.cell-sort-ascending").expect("the cell's menu has 昇順");
                    let handler = item.handler.clone().expect("a handler");
                    handler(e, w, cx);
                }),
            }
            s.settle();
            assert_eq!(question(&mut s), Some(true), "{way}");
            assert_eq!(pane(&mut s), None, "{way}: the pane is not open yet");
            buttons::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            if !expand {
                buttons::click(&mut s, "sort-ask-selection");
            }
            buttons::click(&mut s, "sort-ask-ok");
            s.settle();
            let sorted = column(&mut s, 'B');
            match (way, expand) {
                (0, true) => assert_eq!(sorted, ["点", "4", "3", "2", "1"]),
                (0, false) => assert_eq!(sorted, ["点", "4", "3", "1", "2"]),
                (1, _) => {
                    assert_eq!(sorted, ["点", "3", "1", "4", "2"], "the pane sorts nothing by opening");
                    assert_eq!(pane(&mut s).as_deref(), Some(if expand { "B2:D6" } else { "B2:B5" }));
                    assert!(s.with(|e, _| e.wb().sort_edit.as_ref().unwrap().header), "the heading is found, above the selection too");
                }
                (2, true) => assert_eq!(sorted, ["点", "4", "3", "1", "2"]),
                (2, false) => assert_eq!(sorted, ["点", "4", "3", "1", "2"]),
                (_, true) => assert_eq!(sorted, ["点", "1", "2", "3", "4"]),
                (_, false) => assert_eq!(sorted, ["点", "1", "3", "4", "2"]),
            }
        }
    }
}

/// 並べ替え… opens with no column chosen (Excel): the real-time update waits for one and says nothing, and then sorts; the button, with the real-time update off, says that a column is needed.
fn the_pane_waits_for_a_column() {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            crate::shell::settings::remove(crate::sort_edit::SORT_REALTIME_KEY);
        }
    }
    let _restore = Restore;
    crate::shell::settings::remove(crate::sort_edit::SORT_REALTIME_KEY); // the default: on
    let error = |s: &mut Scenario| s.with(|e, _| e.wb().sort_edit.as_ref().unwrap().error.clone());
    let mut s = measured();
    s.click_cell("B3");
    choose(&mut s, "並べ替え…");
    assert_eq!(s.with(|e, cx| e.wb().sort_edit.as_ref().unwrap().levels.iter().map(|(c, _)| c.read(cx).value().to_string()).collect::<Vec<_>>()), [""]);
    s.screenshot("k0397-pane-no-column");
    let before = s.with(|e, _| e.document.undo_len());
    super::sort_click_live(&mut s, "match-case");
    assert_eq!(error(&mut s), "", "waiting is no error");
    assert_eq!(s.with(|e, _| e.document.undo_len()), before, "nothing is sorted yet");
    super::sort_field_live(&mut s, "column-0", "B");
    assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r1", "r3"]);
    drop(s);
    // Off: the button.
    let mut s = measured();
    s.click_cell("B3");
    choose(&mut s, "並べ替え…");
    super::sort_click(&mut s, "apply");
    assert!(!error(&mut s).is_empty(), "the button says that a column is needed");
    assert_eq!(column(&mut s, 'D'), ["印", "r1", "r2", "r3", "r4"]);
}

/// The lines of データ and of the cell's menu can be chosen everywhere; where there is nothing to sort they open nothing, and a toast says why.
fn never_grey_and_say_why() {
    let mut s = measured();
    for (from, to) in [("B3", "B3"), ("H20", "H20"), ("H20", "H25"), ("F9", "F9"), ("F13", "F13"), ("B4", "C4")] {
        select(&mut s, from, to);
        for words in ["昇順で並べ替え", "降順で並べ替え", "並べ替え…"] {
            let id = id_of(&mut s, words);
            assert_eq!(s.menu_state(id).map(|m| m.0), Some(true), "{from}:{to} {words}");
        }
    }
    drop(s);
    // Each command, chosen: the three of データ by their words, those of the cell's menu by what they run.
    for (several, why) in [(false, NO_DATA), (true, SEVERAL)] {
        for way in 0..6 {
            // A new window each time: a toast of the way before must not pass for this one's.
            let mut s = measured();
            s.click_cell("H20");
            if several {
                select(&mut s, "D3", "D4");
                s.update(|e, _, _| e.keep_with_selection(vec![range("B3:B4")]));
            }
            let before = s.with(|e, _| e.document.undo_len());
            assert_eq!(told(&mut s), None);
            match way {
                0..=2 => choose(&mut s, ["昇順で並べ替え", "降順で並べ替え", "並べ替え…"][way]),
                _ => {
                    s.update(move |e, _, cx| match way {
                        3 => e.sort_by_selected_cell_color(cx),
                        4 => e.sort_by_selected_font_color(cx),
                        _ => e.sort_by_selected_icon(cx),
                    });
                    s.settle();
                }
            }
            assert_eq!(told(&mut s).as_deref(), Some(why), "{several} {way}");
            assert_eq!(pane(&mut s), None, "{several} {way}");
            assert_eq!(question(&mut s), None, "{several} {way}");
            assert_eq!(s.with(|e, _| e.document.undo_len()), before, "{several} {way}: no step");
        }
    }
}

/// The region as it was found before K0397 (every side looked at whole, each time it grows).
fn region_before(sheet: &ibis_doc_model::Sheet, column: u32, row: u32) -> CellRange {
    let filled = |r: u32, c: u32| sheet.cell(r, c).is_some_and(|x| !x.value.is_empty() || x.formula.is_some());
    let mut r = CellRange { first_row: row, first_column: column, last_row: row, last_column: column };
    loop {
        let mut grown = r;
        if r.first_row > 0 && (r.first_column..=r.last_column).any(|c| filled(r.first_row - 1, c)) {
            grown.first_row -= 1;
        }
        if (r.first_column..=r.last_column).any(|c| filled(r.last_row + 1, c)) {
            grown.last_row += 1;
        }
        if r.first_column > 0 && (r.first_row..=r.last_row).any(|x| filled(x, r.first_column - 1)) {
            grown.first_column -= 1;
        }
        if (r.first_row..=r.last_row).any(|x| filled(x, r.last_column + 1)) {
            grown.last_column += 1;
        }
        if grown == r {
            return r;
        }
        r = grown;
    }
}

/// The quicker way finds the same region, from every cell of sheets of many shapes: drawn ones (steps, a ring, an L, a comb, two blocks touching or not at a corner, the sheet's edges) and scattered ones, thin to full.
fn the_region_is_what_it_was() {
    const SIDE: u32 = 9;
    let drawn = [
        "#........\n#........\n##.......\n.##......\n..##.....\n...##....",
        ".........\n.#######.\n.#.....#.\n.#.....#.\n.#.....#.\n.#######.",
        "#........\n#........\n#........\n#........\n#####....",
        ".........\n#.#.#.#.#\n#.#.#.#.#\n#########",
        "###......\n###......\n###......\n...###...\n...###...",
        "###......\n###......\n.........\n....###..\n....###..",
        "###.###..\n###.###..\n###.###..",
        "........#\n.......#.\n......#..\n.....#...\n....#....\n...#.....",
        "#########\n#########\n#########",
        "",
    ];
    let mut shapes: Vec<Vec<(u32, u32)>> =
        drawn.iter().map(|d| d.lines().enumerate().flat_map(|(r, line)| line.bytes().enumerate().filter(|(_, b)| *b == b'#').map(move |(c, _)| (r as u32, c as u32))).collect()).collect();
    // Scattered: the same ones at every run.
    let mut state = 0x9e37_79b9_u32;
    for n in 0..60 {
        let share = 5 + n % 12 * 8;
        shapes.push(
            (0..SIDE * SIDE)
                .filter(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    state % 100 < share
                })
                .map(|i| (i / SIDE, i % SIDE))
                .collect(),
        );
    }
    let mut s = super::new_sheet();
    let mut sizes = std::collections::BTreeSet::new();
    for (n, shape) in shapes.iter().enumerate() {
        let shape = shape.clone();
        s.update(move |e, _, _| {
            let edits = (0..SIDE * SIDE)
                .map(|i| (i / SIDE, i % SIDE))
                .map(|(row, column)| {
                    // Every third filled cell is a formula.
                    let input = match shape.contains(&(row, column)) {
                        false => ibis_doc_model::CellInput::Clear,
                        true if (row + column) % 3 == 0 => ibis_doc_model::CellInput::Formula("1+1".into()),
                        true => ibis_doc_model::CellInput::Value(CellValue::Number(1.0)),
                    };
                    ibis_doc_model::CellEdit { row, column, input }
                })
                .collect();
            let sheet = e.current_slide;
            e.document.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetCells { sheet, edits })]).unwrap();
        });
        s.with(|e, _| {
            let (_, sheet) = e.current_sheet().unwrap();
            for row in 0..=SIDE {
                for column in 0..=SIDE {
                    let now = crate::sort_range::current_region(sheet, CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
                    assert_eq!(now, region_before(sheet, column, row), "shape {n}, from row {row} column {column}");
                    sizes.insert((now.last_row - now.first_row, now.last_column - now.first_column));
                }
            }
        });
    }
    assert!(sizes.len() > 20, "the shapes give regions of many sizes: {sizes:?}");
}

/// A long column: its region is found whole, and quickly.
fn a_long_column_is_quick() {
    let mut s = super::new_sheet();
    s.update(|e, _, cx| {
        let edits = (0..60_000).map(|row| ibis_doc_model::CellEdit { row, column: 0, input: ibis_doc_model::CellInput::Value(CellValue::Number(row as f64)) }).collect();
        let sheet = e.current_slide;
        e.document.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetCells { sheet, edits })]).unwrap();
        cx.notify();
    });
    s.click_cell("A3");
    let began = crate::clock::Instant::now();
    let plan = s.with(|e, _| e.sort_plan());
    let found = began.elapsed();
    let all = SortPlan::Sort(SortTarget { range: CellRange { first_row: 0, first_column: 0, last_row: 59_999, last_column: 0 }, column: 0, header: false });
    assert_eq!(plan, all);
    s.update(|e, _, cx| e.select_lines(ibis_doc_model::sheet_command::Axis::Columns, 0, 0, cx));
    let began = crate::clock::Instant::now();
    assert_eq!(s.with(|e, _| e.sort_plan()), all, "the whole column");
    let column = began.elapsed();
    eprintln!("k0397: the region of 60,000 rows {found:?}, the whole column {column:?}");
    assert!(found.as_millis() < 2000 && column.as_millis() < 2000, "the region took {found:?}, the whole column {column:?}");
}

fn in_a_table() {
    let mut s = sheet();
    s.update(|e, _, cx| {
        let _ = e.make_table(CellRange { first_column: 1, first_row: 1, last_column: 1, last_row: 4 }, true, cx);
    });
    s.click_cell("B4");
    choose(&mut s, "並べ替え…");
    assert!(pane(&mut s).is_some_and(|r| r.starts_with("B2:B")));
}

/// OK, キャンセル, 複製, 削除 at the foot of a level's editor; the list's rows have the edit button only.
fn levels_are_copied_and_deleted_in_the_editor() {
    use crate::shell::scenario::button_probe as buttons;
    let mut s = sheet();
    s.click_cell("C2");
    s.enter("x", "enter");
    s.click_cell("B3");
    choose(&mut s, "並べ替え…");
    // The column that the pane leaves to the user.
    s.update(|e, w, cx| {
        let column = e.wb().sort_edit.as_ref().unwrap().levels[0].0.clone();
        column.update(cx, |i, cx| i.set_value("B", w, cx));
    });
    s.settle();
    let _probe = buttons::Probe::new();
    let draw = |s: &mut Scenario| {
        buttons::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
    };
    let levels = |s: &mut Scenario| s.with(|e, cx| e.wb().sort_edit.as_ref().unwrap().levels.iter().map(|(c, _)| c.read(cx).value().to_string()).collect::<Vec<_>>());
    let open = |s: &mut Scenario, n: usize| {
        draw(s);
        let key = buttons::all().into_iter().find(|k| k.contains("sort-edit") && k.ends_with(&format!("-{n}"))).expect("the edit button");
        buttons::click(s, &key);
        draw(s);
    };
    draw(&mut s);
    assert!(!buttons::all().iter().any(|k| k.contains("sort-copy") || k.contains("sort-delete")), "the rows have no copy or delete button: {:?}", buttons::all());
    for width in [1200., 402., 360.] {
        s.size(width, 800.);
        open(&mut s, 0);
        let at: Vec<_> = ["sort-level-ok", "sort-level-cancel", "sort-level-copy", "sort-level-delete"].iter().map(|id| buttons::bounds(id).unwrap_or_else(|| panic!("{width}: {id}"))).collect();
        for w in at.windows(2) {
            assert!(w[0].right() <= w[1].left() && (f32::from(w[0].center().y) - f32::from(w[1].center().y)).abs() < 1., "{width}: in one row, in this order: {at:?}");
        }
        assert!(f32::from(at[0].left()) >= 0. && f32::from(at[3].right()) <= width, "{width}: inside the window: {at:?}");
        // The only level cannot be deleted.
        buttons::click(&mut s, "sort-level-delete");
        assert_eq!(levels(&mut s), ["B"]);
        s.screenshot(&format!("k0397-level-editor-{width}"));
        buttons::click(&mut s, "sort-level-cancel");
    }
    s.size(1200., 800.);
    // 複製 takes what is in the editor in, and puts the copy below it (the next column, as before).
    open(&mut s, 0);
    buttons::click(&mut s, "sort-level-copy");
    s.settle();
    assert_eq!(levels(&mut s), ["B", "C"]);
    assert!(s.with(|e, _| e.wb().sort_edit.as_ref().unwrap().editor.is_none()), "back to the list");
    open(&mut s, 0);
    buttons::click(&mut s, "sort-level-delete");
    s.settle();
    assert_eq!(levels(&mut s), ["C"]);
    // A level being added: neither 複製 nor 削除.
    draw(&mut s);
    buttons::click(&mut s, "sort-add");
    draw(&mut s);
    let added = levels(&mut s);
    buttons::click(&mut s, "sort-level-copy");
    buttons::click(&mut s, "sort-level-delete");
    assert_eq!(levels(&mut s), added);
    buttons::click(&mut s, "sort-level-cancel");
    s.settle();
    assert_eq!(levels(&mut s), ["C"]);
}

fn a_protected_sheet_is_told() {
    let mut s = sheet();
    s.menu("xlsx.protect-sheet");
    super::protect_click(&mut s, "apply");
    assert!(s.with(|e, _| e.sheet_protection().is_some()));
    s.click_cell("B3");
    choose(&mut s, "並べ替え…");
    assert_eq!(pane(&mut s), None);
    assert!(s.status_texts().iter().any(|t| t.contains("保護されているシート")), "{:?}", s.status_texts());
}

fn at_once() {
    let column = |s: &mut Scenario| ["B2", "B3", "B4", "B5"].map(|at| s.value(at));
    let n = CellValue::Number;
    let head = || CellValue::Text("点".into());
    let mut s = sheet();
    s.click_cell("B3");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s), [head(), n(1.0), n(2.0), n(3.0)]);
    choose(&mut s, "降順で並べ替え");
    assert_eq!(column(&mut s), [head(), n(3.0), n(2.0), n(1.0)]);
}

fn run(s: &mut Scenario, change: impl FnOnce(ibis_doc_model::SlideId) -> ibis_doc_model::SheetCommand) {
    s.update(|e, _, cx| {
        let command = change(e.current_slide);
        e.run_sheet(vec![ibis_doc_model::Command::Sheet(command)], cx);
    });
    s.settle();
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

type Cells = Vec<ibis_doc_model::SheetCell>;

fn cells(s: &mut Scenario) -> Cells {
    s.with(|e, _| e.current_sheet().unwrap().1.cells.iter().cloned().collect())
}

/// A line of the cell's menu, run as a press of it.
fn cell_line(s: &mut Scenario, id: &'static str) {
    s.update(move |e, w, cx| {
        let entries = e.cell_menu();
        let item = crate::shell::scenario::find_item(&entries, id).unwrap_or_else(|| panic!("the cell's menu has {id}"));
        assert!(item.enabled(), "{id} can be chosen");
        let handler = item.handler.clone().expect("a handler");
        handler(e, w, cx);
    });
    s.settle();
}

/// The line that the command search shows, run; what it is called there.
fn searched(s: &mut Scenario, id: &'static str) -> String {
    let (label, handler) = s.with(|e, _| {
        let items = e.command_search_items();
        let item = items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("the command search has {id}"));
        (item.label.to_string(), item.handler.clone().expect("a handler"))
    });
    s.update(move |e, w, cx| handler(e, w, cx));
    s.settle();
    label
}

/// 昇順で並べ替え put in the quick access bar and pressed there.
fn by_the_bar(s: &mut Scenario) {
    use crate::shell::scenario::button_probe as buttons;
    crate::shell::qat::set(&["xlsx.sort".to_string()]);
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let key = buttons::all().into_iter().find(|k| k.contains("xlsx.sort"));
    crate::shell::qat::reset();
    let key = key.unwrap_or_else(|| panic!("the button is drawn: {:?}", buttons::all()));
    buttons::click(s, &key);
    s.settle();
}

/// A05, A09: the menu, the cell's menu, the command search and the quick access bar.
fn every_way_in() {
    let (up, down, as_it_was) = (["点", "1", "2", "3", "4"], ["点", "4", "3", "2", "1"], ["点", "3", "1", "4", "2"]);
    for way in 0..3 {
        for (n, wanted) in [(0, up), (1, down), (2, as_it_was)] {
            let mut s = measured();
            s.click_cell("B4");
            let before = undo_len(&mut s);
            match way {
                0 => choose(&mut s, ["昇順で並べ替え", "降順で並べ替え", "並べ替え…"][n]),
                1 => cell_line(&mut s, ["xlsx.cell-sort-ascending", "xlsx.cell-sort-descending", "xlsx.cell-sort-custom"][n]),
                _ => {
                    let label = searched(&mut s, ["xlsx.sort", "xlsx.sort-descending", "xlsx.sort-manage"][n]);
                    assert_eq!(label, ["昇順で並べ替え", "降順で並べ替え", "並べ替え…"][n], "the words are those of the menu");
                }
            }
            assert_eq!(column(&mut s, 'B'), wanted, "way {way}, command {n}");
            assert_eq!(pane(&mut s).is_some(), n == 2, "way {way}, command {n}: the pane");
            assert_eq!(undo_len(&mut s), before + usize::from(n < 2), "way {way}, command {n}: one step");
        }
    }
    let mut s = measured();
    s.click_cell("B4");
    by_the_bar(&mut s);
    assert_eq!(column(&mut s, 'B'), up, "the quick access bar");
}

/// A06 to A08. The table of the menu's own words (`menu.as.…`) and the command's own.
fn the_words_in_every_language() {
    use crate::shell::i18n::{Language, lookup_in};
    let mut wrong = Vec::new();
    let mut looked = 0;
    for language in Language::ALL {
        for (key, opens) in [("xlsx.sort", false), ("xlsx.sort-descending", false), ("menu.as.sheet.xlsx.sort-descending", false), ("_xlsx.ascending", false), ("_xlsx.descending", false), ("xlsx.sort-manage", true)] {
            looked += 1;
            let words = lookup_in(language, key).unwrap_or_default();
            let english = lookup_in(Language::English, key).unwrap_or_default();
            let dots = words.contains('…') || words.contains("...");
            if words.is_empty() || dots != opens || (opens && !(words.ends_with('…') || words.ends_with("..."))) || (language != Language::English && words == english) {
                wrong.push(format!("{language:?} {key}: {words:?}"));
            }
        }
        for key in [
            "query.no-data",
            "_xlsx.cannot-use-on-multiple-selections",
            "xlsx.sort-merged",
            "xlsx.sort-ask.title",
            "xlsx.sort-ask.message",
            "xlsx.sort-ask.expand",
            "xlsx.sort-ask.selection",
            "shell.action.ok",
            "shell.action.cancel",
            "edit.duplicate",
            "_shell.delete",
        ] {
            looked += 1;
            let words = lookup_in(language, key).unwrap_or_default();
            // (OK is OK in many languages.)
            let same = language != Language::English && key != "shell.action.ok" && lookup_in(Language::English, key) == Some(words);
            if words.is_empty() || words.contains('{') || same {
                wrong.push(format!("{language:?} {key}: {words:?}"));
            }
        }
    }
    assert!(looked >= 240, "{looked}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A10: a workbook that is read only sorts nothing, whichever command, and neither does the sheet that a chart was moved to. (A workbook has always a sheet.)
fn nothing_where_nothing_can() {
    let mut s = measured();
    s.click_cell("B4");
    let before = (column(&mut s, 'B'), undo_len(&mut s));
    s.update(|e, w, cx| {
        e.read_only = true;
        e.sort_by_selected_column(true, cx);
        e.sort_by_selected_column(false, cx);
        e.open_sort_panel(w, cx);
    });
    s.settle();
    assert_eq!((column(&mut s, 'B'), undo_len(&mut s)), before);
    assert_eq!((pane(&mut s), question(&mut s)), (None, None));
    drop(s);
    let mut s = measured();
    let shape = put_chart(&mut s);
    s.update(move |e, w, cx| {
        let from_slide = e.current_slide;
        let (slide, sheet_shape) = (e.document.ids().new_slide_id(), e.document.ids().new_shape_id());
        let target = ibis_doc_model::sheet_command::ChartMoveTarget::NewSheet { name: "図".into(), slide, sheet_shape };
        e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::MoveChart { from_slide, shape, target })], cx);
        e.select_slide(slide, w, cx);
    });
    s.settle();
    let before = undo_len(&mut s);
    s.update(|e, w, cx| {
        e.sort_by_selected_column(true, cx);
        e.open_sort_panel(w, cx);
    });
    s.settle();
    assert_eq!((undo_len(&mut s), pane(&mut s), question(&mut s)), (before, None, None), "the sheet of a chart");
}

/// A chart of B2:D6 on the sheet; its shape.
fn put_chart(s: &mut Scenario) -> ibis_doc_model::ShapeId {
    select(s, "B2", "D6");
    s.update(|e, w, cx| e.insert_sheet_chart(ibis_formats::NewChartKind::ClusteredColumn, w, cx));
    s.settle();
    let shape = s.with(|e, _| e.slide().shapes.iter().rev().find(|sh| matches!(sh.kind, ShapeKind::Chart(_))).map(|sh| sh.id)).expect("the chart");
    s.update(|e, _, cx| {
        e.selection = None;
        cx.notify();
    });
    shape
}

/// B18: data in the first cells, in the last ones, and one column alone.
fn the_edges_of_the_sheet() {
    let number = |row: u32, column: u32, n: f64| ibis_doc_model::CellEdit { row, column, input: ibis_doc_model::CellInput::Value(CellValue::Number(n)) };
    let (last_row, last_column) = (1_048_575_u32, 16_383_u32);
    for (row, first) in [(0, 0), (last_row - 2, last_column - 1)] {
        let mut s = super::new_sheet();
        let edits = [3., 1., 2.].iter().enumerate().flat_map(|(i, n)| [number(row + i as u32, first, *n), number(row + i as u32, first + 1, n * 10.)]).collect();
        run(&mut s, |sheet| ibis_doc_model::SheetCommand::SetCells { sheet, edits });
        s.update(move |e, _, cx| {
            let slide = e.current_slide;
            e.wb_mut().cells.insert(slide, (first, row + 1));
            e.wb_mut().cell_ends.insert(slide, (first, row + 1));
            e.sort_by_selected_column(true, cx);
        });
        s.settle();
        let held = s.with(|e, _| {
            let (_, sheet) = e.current_sheet().unwrap();
            (0..3).map(|i| [first, first + 1].map(|c| sheet.cell(row + i, c).map(|x| x.value.clone()))).collect::<Vec<_>>()
        });
        assert_eq!(held, [1., 2., 3.].map(|n| [Some(CellValue::Number(n)), Some(CellValue::Number(n * 10.))]), "from row {row}");
    }
    // One column: nothing beside it, so no question.
    let mut s = sheet();
    select(&mut s, "B3", "B5");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(question(&mut s), None);
    assert_eq!(["B2", "B3", "B4", "B5"].map(|at| s.value(at)), [CellValue::Text("点".into()), CellValue::Number(1.), CellValue::Number(2.), CellValue::Number(3.)]);
}

/// C06: both choices without the mouse, by Tab and Space too. C07: asked again, 隣のデータも含めて並べ替える is chosen again.
fn the_question_by_the_keys() {
    let mut s = measured();
    for (round, keys, wanted) in [(1, "down enter", ["点", "1", "3", "4", "2"]), (2, "enter", ["点", "1", "2", "3", "4"]), (3, "down up enter", ["点", "1", "2", "3", "4"])] {
        select(&mut s, "B3", "B5");
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(question(&mut s), Some(true), "round {round}: the first choice");
        for key in keys.split(' ') {
            s.key(key);
        }
        s.settle();
        assert_eq!(question(&mut s), None, "round {round}");
        assert_eq!(column(&mut s, 'B'), wanted, "round {round}: {keys}");
        s.key("cmd-z");
        assert_eq!(column(&mut s, 'B'), ["点", "3", "1", "4", "2"], "round {round}: one step");
    }
    // Tab reaches the second choice, and Space takes it (Space on what comes before it may close the question: asked again each time).
    let reached = (1..=6).any(|tabs| {
        select(&mut s, "B3", "B5");
        choose(&mut s, "昇順で並べ替え");
        for _ in 0..tabs {
            s.key("tab");
        }
        // (A control is pressed when Space is let go.)
        s.key("space");
        s.key_up("space");
        s.settle();
        let second = question(&mut s) == Some(false);
        if question(&mut s).is_some() {
            s.key("escape");
            s.settle();
        }
        second
    });
    assert!(reached, "Tab and Space choose 選択した範囲だけを並べ替える");
}

/// The levels as the pane has them: the column, whether ascending, the custom list.
fn levels(s: &mut Scenario) -> Vec<(String, bool, String)> {
    s.with(|e, cx| {
        let p = e.wb().sort_edit.as_ref().unwrap();
        p.levels.iter().zip(&p.custom_lists).map(|((c, up), list)| (c.read(cx).value().to_string(), *up, list.read(cx).value().to_string())).collect()
    })
}

fn level_button(s: &mut Scenario, id: &str) {
    use crate::shell::scenario::button_probe as buttons;
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::click(s, id);
    s.settle();
}

fn edit_level(s: &mut Scenario, n: usize) {
    use crate::shell::scenario::button_probe as buttons;
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let key = buttons::all().into_iter().find(|k| k.contains("sort-edit") && k.ends_with(&format!("-{n}"))).expect("the edit button");
    buttons::click(s, &key);
    s.settle();
}

fn set_column(s: &mut Scenario, n: usize, name: &'static str) {
    s.update(move |e, w, cx| {
        let column = e.wb().sort_edit.as_ref().unwrap().levels[n].0.clone();
        column.update(cx, |i, cx| i.set_value(name, w, cx));
    });
    s.settle();
}

/// The pane on `measured()` with real-time update off or on, and the levels B (ascending) and C (descending, with a list).
fn two_levels(live: bool) -> Scenario {
    let mut s = measured();
    s.update(move |e, _, cx| e.set_sort_realtime(live, cx));
    s.click_cell("B4");
    choose(&mut s, "並べ替え…");
    set_column(&mut s, 0, "B");
    level_button(&mut s, "sort-add");
    level_button(&mut s, "sort-level-ok");
    set_column(&mut s, 1, "C");
    s.update(|e, w, cx| {
        let p = e.wb_mut().sort_edit.as_mut().unwrap();
        p.levels[1].1 = false;
        let list = p.custom_lists[1].clone();
        list.update(cx, |i, cx| i.set_value("d,c", w, cx));
    });
    s.settle();
    s
}

struct RealTimeRestored;
impl Drop for RealTimeRestored {
    fn drop(&mut self) {
        crate::shell::settings::remove(crate::sort_edit::SORT_REALTIME_KEY);
    }
}

/// D04: 削除 takes the level that is open, and no other. D06: キャンセル puts the column back; 複製 takes the change in first. D07: a level being added leaves nothing behind when cancelled.
fn what_the_editors_buttons_leave() {
    let _restored = RealTimeRestored;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let second = ("C".to_string(), false, "d,c".to_string());
    let first = |column: &str| (column.to_string(), true, String::new());
    let mut s = two_levels(false);
    assert_eq!(levels(&mut s), [first("B"), second.clone()]);
    edit_level(&mut s, 0);
    set_column(&mut s, 0, "D");
    level_button(&mut s, "sort-level-cancel");
    assert_eq!(levels(&mut s), [first("B"), second.clone()], "キャンセル");
    edit_level(&mut s, 0);
    level_button(&mut s, "sort-level-delete");
    assert_eq!(levels(&mut s), [second.clone()], "削除");
    drop(s);
    let mut s = two_levels(false);
    level_button(&mut s, "sort-add");
    level_button(&mut s, "sort-level-cancel");
    assert_eq!(levels(&mut s), [first("B"), second.clone()], "a level being added, キャンセル");
    edit_level(&mut s, 0);
    set_column(&mut s, 0, "C");
    level_button(&mut s, "sort-level-copy");
    assert_eq!(levels(&mut s), [first("C"), first("D"), second], "複製 after a change: the change is in, and the copy is below it");
}

/// D08: real-time update on: 複製 and 削除 sort at once, and one undo takes the sort back; off: nothing moves before 並べ替える.
fn real_time_copy_and_delete() {
    let _restored = RealTimeRestored;
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let as_it_was = ["印", "r1", "r2", "r3", "r4"];
    let by_b = ["印", "r2", "r4", "r1", "r3"];
    for live in [true, false] {
        let mut s = two_levels(live);
        assert_eq!(column(&mut s, 'D'), if live { by_b } else { as_it_was }, "live {live}: two levels");
        edit_level(&mut s, 0);
        level_button(&mut s, "sort-level-delete");
        // By C alone: another order.
        let by_c = column(&mut s, 'D');
        if live {
            assert_ne!(by_c, by_b, "削除 sorts by what is left");
        } else {
            assert_eq!(by_c, as_it_was);
        }
        edit_level(&mut s, 0);
        level_button(&mut s, "sort-level-copy");
        assert_eq!(levels(&mut s).len(), 2, "live {live}");
        if live {
            s.update(|e, _, cx| {
                e.document.undo();
                cx.notify();
            });
        }
        assert_eq!(column(&mut s, 'D'), as_it_was, "live {live}: back in one step, or never moved");
    }
}

/// D12: the pane open on one sheet, another sheet chosen (or the pane's sheet gone): the other sheet's cells are not sorted.
fn another_sheet_is_not_sorted() {
    let _restored = RealTimeRestored;
    for gone in [false, true] {
        let mut s = measured();
        s.update(|e, _, cx| e.set_sort_realtime(false, cx));
        s.click_cell("B4");
        choose(&mut s, "並べ替え…");
        set_column(&mut s, 0, "B");
        let slide = s.with(|e, _| e.current_slide);
        if gone {
            s.menu("xlsx.delete-sheet");
            s.settle();
            if s.with(|e, _| e.presentation().slide(slide).is_some()) {
                s.key("enter");
                s.settle();
            }
        } else {
            super::select_sheet_at(&mut s, 0);
        }
        s.settle();
        assert_ne!(s.with(|e, _| e.current_slide), slide, "setup: another sheet is shown");
        let held = (undo_len(&mut s), cells(&mut s));
        s.update(|e, _, cx| {
            if e.wb().sort_edit.is_some() {
                e.apply_sort_panel(cx);
            }
        });
        s.settle();
        assert_eq!((undo_len(&mut s), cells(&mut s)), held, "gone {gone}");
    }
}

/// E01: values, formulas and formats go back and come again, and the selection stays. E09: what is being typed is entered first.
fn undo_redo_and_editing() {
    let mut s = measured();
    s.click_cell("E3");
    s.enter("=B3*2", "enter");
    run(&mut s, |sheet| ibis_doc_model::SheetCommand::SetFormat { sheet, ranges: vec![range("B3")], change: ibis_doc_model::StyleChange::Bold(true) });
    s.click_cell("C4");
    let before = cells(&mut s);
    choose(&mut s, "降順で並べ替え");
    let after = cells(&mut s);
    assert_ne!(before, after);
    s.key("cmd-z");
    assert_eq!(cells(&mut s), before);
    assert_eq!(s.with(|e, _| e.selected_range()), Some(range("C4")));
    s.key("cmd-shift-z");
    assert_eq!(cells(&mut s), after);
    drop(s);
    // Being typed.
    let mut s = measured();
    s.click_cell("B4");
    s.type_text("9");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s, 'B'), ["点", "2", "3", "4", "9"]);
}

fn protect(s: &mut Scenario, sort: bool) {
    run(s, |sheet| {
        let allowed = ibis_doc_model::ProtectionAllowed { sort, ..Default::default() };
        ibis_doc_model::SheetCommand::SetProtection { sheet, protection: Some(ibis_doc_model::SheetProtection { allowed, ..Default::default() }) }
    });
}

/// E03: the pane was open when the sheet was protected: neither the button nor the real-time update sorts, and the pane says why. E04: with 並べ替え allowed, unlocked cells are sorted; one locked cell in the rows that move, and
/// nothing is (the heading may be locked). By the menu it is told in a toast.
fn protected_after_the_pane_opened() {
    let _restored = RealTimeRestored;
    const SORTED: [&str; 5] = ["点", "1", "2", "3", "4"];
    const LEFT: [&str; 5] = ["点", "3", "1", "4", "2"];
    let unlocked = |ranges: &[&str]| {
        let mut s = measured();
        for r in ranges {
            let ranges = vec![range(r)];
            run(&mut s, move |sheet| ibis_doc_model::SheetCommand::SetFormat { sheet, ranges, change: ibis_doc_model::StyleChange::Locked(false) });
        }
        s
    };
    // The cells unlocked, sorting allowed, sorted. (The heading alone is locked in the second, C4 alone in the third: refused, as measured.)
    for (free, allowed, sorts) in [(&["B2:D6"][..], true, true), (&["B3:D6"][..], true, false), (&["B3:D3", "B4:B4", "D4:D4", "B5:D6"][..], true, false), (&[][..], true, false), (&["B2:D6"][..], false, false)] {
        let what = format!("unlocked {free:?}, allowed {allowed}");
        let wanted = if sorts { SORTED } else { LEFT };
        for live in [false, true] {
            let mut s = unlocked(free);
            s.update(move |e, _, cx| e.set_sort_realtime(live, cx));
            s.click_cell("B4");
            choose(&mut s, "並べ替え…");
            protect(&mut s, allowed);
            if live {
                // Typed: the real-time update follows what the user does.
                super::sort_field_live(&mut s, "column-0", "B");
            } else {
                set_column(&mut s, 0, "B");
                s.update(|e, _, cx| e.apply_sort_panel(cx));
                s.settle();
            }
            assert_eq!(column(&mut s, 'B'), wanted, "{what}, live {live}");
            let said = s.with(|e, _| e.wb().sort_edit.as_ref().map(|p| p.error.clone())).unwrap_or_default();
            assert_eq!(said.contains("保護されているシート"), !sorts, "{what}, live {live}: {said:?}");
        }
        if allowed {
            let mut s = unlocked(free);
            protect(&mut s, true);
            let held = (cells(&mut s), undo_len(&mut s));
            s.click_cell("B4");
            choose(&mut s, "昇順で並べ替え");
            assert_eq!(column(&mut s, 'B'), wanted, "{what}");
            if !sorts {
                assert_eq!((cells(&mut s), undo_len(&mut s)), held, "{what}: nothing changes");
                assert!(told(&mut s).is_some_and(|t| t.contains("保護されているシート")), "{what}: told");
            }
        }
    }
}

/// E05: rows merged differently are refused, and nothing is lost; rows merged alike (each in its own row) are sorted, and the merges stay.
fn merged_cells() {
    let _restored = RealTimeRestored;
    for (merges, sorts) in [(vec!["C4:D4"], false), (vec!["C3:C4"], false), (vec!["D4:E4"], false), (vec!["C3:D3", "C4:D4", "C5:D5", "C6:D6"], false), (vec!["B3:B4", "B5:B6"], false), (vec!["B3:D3", "B4:D4", "B5:D5", "B6:D6"], true), (vec!["B2:D2"], true)] {
        let mut s = measured();
        for m in &merges {
            let range = range(m);
            run(&mut s, move |sheet| ibis_doc_model::SheetCommand::Merge { sheet, range, center: false });
        }
        let merged = |s: &mut Scenario| s.with(|e, _| e.current_sheet().unwrap().1.merges.clone());
        let stay = merged(&mut s);
        let held = (cells(&mut s), undo_len(&mut s));
        s.click_cell("B5");
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(merged(&mut s), stay, "{merges:?}");
        if sorts {
            assert_eq!(told(&mut s), None, "{merges:?}");
            assert_eq!(column(&mut s, 'B')[1..], ["1", "2", "3", "4"], "{merges:?}");
            continue;
        }
        assert!(told(&mut s).is_some_and(|t| t.contains("結合")), "{merges:?}: told");
        assert_eq!((cells(&mut s), undo_len(&mut s)), held, "{merges:?}: nothing is lost");
        // The pane.
        s.update(|e, _, cx| e.set_sort_realtime(false, cx));
        choose(&mut s, "並べ替え…");
        set_column(&mut s, 0, "B");
        s.update(|e, _, cx| e.apply_sort_panel(cx));
        s.settle();
        assert!(s.with(|e, _| e.wb().sort_edit.as_ref().unwrap().error.contains("結合")), "{merges:?}: the pane says it");
        assert_eq!((cells(&mut s), undo_len(&mut s)), held, "{merges:?}");
    }
}

fn filter_out(s: &mut Scenario, at: &str, column: u32, keep: &[&str]) {
    let (range, keep) = (range(at), keep.iter().map(|k| k.to_string()).collect());
    run(s, move |sheet| ibis_doc_model::SheetCommand::SetAutoFilter { sheet, filter: Some(ibis_doc_model::sheet::AutoFilter { range, columns: vec![(column, ibis_doc_model::sheet::ColumnFilter::Values(keep))] }) });
}

/// The filter's ▼ sorts too: it is refused as the commands are, and says why.
fn the_filters_own_sort() {
    use ibis_doc_model::sheet_command::SortBy;
    for (case, why) in [("merged", "結合"), ("locked", "保護されているシート"), ("free", "")] {
        let mut s = measured();
        filter_out(&mut s, "B2:D6", 2, &["a", "b", "c", "d"]);
        if case == "merged" {
            run(&mut s, |sheet| ibis_doc_model::SheetCommand::Merge { sheet, range: range("C4:D4"), center: false });
        }
        if case == "locked" {
            protect(&mut s, true);
        }
        let before = column(&mut s, 'B');
        // The ▼ of B2.
        let corner = s.with(|e, _| e.cell_corner(1, 1)).unwrap();
        s.click((f32::from(corner.x) - 6., f32::from(corner.y) - 6.));
        assert!(s.with(|e, _| e.wb().filter_panel.is_some()), "{case}: the ▼ is open");
        s.update(|e, _, cx| {
            e.filter_panel_sort(SortBy::Value(true), cx);
            e.filter_panel_ok(cx);
        });
        s.settle();
        if why.is_empty() {
            assert_ne!(column(&mut s, 'B'), before, "{case}");
        } else {
            assert_eq!(column(&mut s, 'B'), before, "{case}");
            assert!(told(&mut s).is_some_and(|t| t.contains(why)), "{case}: told");
        }
    }
}

/// E05: every cell of the range merged to one size of two rows (measured): the merges stay, and what they hold is sorted, with one undo.
fn merged_two_rows_each() {
    let mut s = measured();
    for m in ["B3:B4", "C3:C4", "D3:D4", "B5:B6", "C5:C6", "D5:D6"] {
        let range = range(m);
        run(&mut s, move |sheet| ibis_doc_model::SheetCommand::Merge { sheet, range, center: false });
    }
    let merged = |s: &mut Scenario| s.with(|e, _| e.current_sheet().unwrap().1.merges.clone());
    let (stay, held) = (merged(&mut s), cells(&mut s));
    s.click_cell("C5");
    choose(&mut s, "降順で並べ替え");
    // C was b (rows 3 and 4) and a (5 and 6).
    assert_eq!((told(&mut s), question(&mut s)), (None, None));
    assert_eq!(s.with(|e, _| e.sort_plan()), SortPlan::Sort(SortTarget { range: range("B2:D6"), column: 2, header: true }));
    assert_eq!(cells(&mut s), held, "b and a are in descending order already");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!((told(&mut s), question(&mut s)), (None, None));
    assert_eq!(["D3", "D5"].map(|at| s.value(at)), ["r3", "r1"].map(|t| CellValue::Text(t.into())));
    assert_eq!(merged(&mut s), stay);
    s.key("cmd-z");
    assert_eq!(cells(&mut s), held, "one undo");
}

/// E06: a row that the filter hides stays where it is, and the filter stays; so does a row hidden by hand (measured).
fn hidden_rows() {
    let mut s = measured();
    // C holds b, d, a, c: a (row 5) is hidden.
    filter_out(&mut s, "B2:D6", 2, &["b", "c", "d"]);
    let hidden = |s: &mut Scenario| s.with(|e, _| e.current_sheet().unwrap().1.filtered_rows.iter().copied().collect::<Vec<_>>());
    assert_eq!(hidden(&mut s), [4], "setup: row 5 is hidden");
    s.click_cell("B4");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r3", "r1"]);
    assert_eq!(hidden(&mut s), [4]);
    assert!(s.with(|e, _| e.current_sheet().unwrap().1.auto_filter.is_some()));
    drop(s);
    let mut s = measured();
    run(&mut s, |sheet| ibis_doc_model::SheetCommand::SetHidden { sheet, axis: ibis_doc_model::sheet_command::Axis::Rows, first: 4, last: 4, hidden: true });
    s.click_cell("B4");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r3", "r1"], "hidden by hand: it stays, and the rows on screen are sorted");
}

/// E07: a formula of the row goes with it, one outside keeps its place. E08: a note, a link and a fill go with their row; sizes and a rule for the input stay. E10: the same after the file is saved and opened again.
fn what_goes_with_the_row() {
    use ibis_doc_model::SheetCommand as C;
    use ibis_doc_model::sheet_command::Axis;
    let mut s = measured();
    for (at, text) in [("E2", "倍"), ("E3", "=B3*2"), ("E4", "=B4*2"), ("E5", "=B5+$B$3"), ("E6", "=B6*2"), ("H1", "=B3")] {
        s.click_cell(at);
        s.enter(text, "enter");
    }
    run(&mut s, |sheet| C::SetSize { sheet, axis: Axis::Rows, first: 2, last: 2, size: 500_000 });
    run(&mut s, |sheet| C::SetSize { sheet, axis: Axis::Columns, first: 3, last: 3, size: 1_500_000 });
    run(&mut s, |sheet| C::SetFormat { sheet, ranges: vec![range("D3")], change: ibis_doc_model::StyleChange::Fill(Some(ibis_doc_model::Rgb(0xFFFF00))) });
    run(&mut s, |sheet| C::SetComment { sheet, row: 2, column: 3, comment: Some(ibis_doc_model::sheet::SheetComment { row: 2, column: 3, author: "a".into(), text: "note".into(), ..Default::default() }) });
    run(&mut s, |sheet| C::SetHyperlink { sheet, range: range("D4"), link: Some(ibis_doc_model::sheet::Hyperlink { range: range("D4"), target: None, location: Some("A1".into()), tooltip: None }) });
    run(&mut s, |sheet| C::SetValidation {
        sheet,
        ranges: vec![range("B3:B4")],
        rule: Some(ibis_doc_model::sheet::Validation { ranges: vec![range("B3:B4")], kind: "whole".into(), operator: "greaterThan".into(), formula1: Some("0".into()), allow_blank: true, ..Default::default() }),
    });
    let sizes = |s: &mut Scenario| {
        s.with(|e, _| {
            let sheet = e.current_sheet().unwrap().1;
            (sheet.row_offsets()[..8].to_vec(), sheet.column_offsets()[..8].to_vec())
        })
    };
    let before = sizes(&mut s);
    s.click_cell("B4");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r1", "r3"]);
    assert_eq!(sizes(&mut s), before);
    let check = |sheet: &ibis_doc_model::Sheet, when: &str| {
        // r1 went from row 3 to 5, r2 from 4 to 3.
        let cell = |at: &str| sheet.cell(range(at).first_row, range(at).first_column);
        assert_eq!(["E3", "E4", "E5", "E6", "H1"].map(|at| cell(at).and_then(|c| c.formula.clone()).unwrap_or_default()), ["B3*2", "B4*2", "B5*2", "B6+$B$3", "B3"], "{when}");
        assert_eq!(["E3", "E4", "E5", "E6", "H1"].map(|at| cell(at).map(|c| c.value.clone())), [2., 4., 6., 5., 1.].map(|n| Some(CellValue::Number(n))), "{when}");
        let fill = |at: &str| cell(at).and_then(|c| sheet.styles[c.style as usize].fill);
        assert_eq!((fill("D5"), fill("D3")), (Some(ibis_doc_model::Rgb(0xFFFF00)), None), "{when}: the fill");
        assert_eq!(sheet.comments.iter().map(|c| (c.row, c.column)).collect::<Vec<_>>(), [(4, 3)], "{when}: the note");
        assert_eq!(sheet.hyperlinks.iter().map(|h| h.range).collect::<Vec<_>>(), [range("D3")], "{when}: the link");
        assert_eq!(sheet.validations.iter().map(|v| v.ranges.clone()).collect::<Vec<_>>(), [vec![range("B3:B4")]], "{when}: the rule");
    };
    s.with(|e, _| check(e.current_sheet().unwrap().1, "on the screen"));
    s.save_as("k0397.xlsx");
    let saved = s.reopen();
    check(ibis_doc_model::sheet_calc::sheet_of_slide(&saved.slides[1]).unwrap(), "saved and opened again");
}

/// E12: numbers, texts, FALSE and TRUE, errors, and blanks last whichever way. E13: equal rows keep their order both ways.
fn the_order_of_kinds() {
    let mut s = super::new_sheet();
    let values = [
        CellValue::Bool(true),
        CellValue::Empty,
        CellValue::Text("b".into()),
        CellValue::Number(2.),
        CellValue::Error(ibis_doc_model::CellError::NA),
        CellValue::Number(-1.),
        CellValue::Bool(false),
        CellValue::Text("A".into()),
        CellValue::Number(2.),
    ];
    let edits = values
        .iter()
        .enumerate()
        .flat_map(|(i, v)| [(1, v.clone()), (2, CellValue::Number(i as f64))].map(|(column, v)| ibis_doc_model::CellEdit { row: i as u32, column, input: if v.is_empty() { ibis_doc_model::CellInput::Clear } else { ibis_doc_model::CellInput::Value(v) } }))
        .collect();
    run(&mut s, |sheet| ibis_doc_model::SheetCommand::SetCells { sheet, edits });
    let marks = |s: &mut Scenario| {
        (1..=9)
            .map(|r| match s.value(&format!("C{r}")) {
                CellValue::Number(n) => n as u32,
                _ => 99,
            })
            .collect::<Vec<_>>()
    };
    s.click_cell("B1");
    choose(&mut s, "昇順で並べ替え");
    assert_eq!(marks(&mut s), [5, 3, 8, 7, 2, 6, 0, 4, 1]);
    s.key("cmd-z");
    choose(&mut s, "降順で並べ替え");
    assert_eq!(marks(&mut s), [4, 0, 6, 2, 7, 3, 8, 5, 1]);
}

/// E15: pressed three times: one toast, which goes away by itself; the keys are the sheet's meanwhile.
fn the_toast_again_and_away() {
    let mut s = measured();
    s.click_cell("H20");
    for _ in 0..3 {
        choose(&mut s, "昇順で並べ替え");
        assert_eq!(told(&mut s).as_deref(), Some(NO_DATA));
    }
    s.type_text("5");
    s.key("enter");
    assert_eq!(s.value("H20"), CellValue::Number(5.), "typed while it is shown");
    s.wait(3000);
    assert_eq!(told(&mut s), None, "gone");
}

/// F01 to F03: データ in the bar and 並べ替え of the cell's menu, by the keys and closed.
fn the_menus() {
    use crate::shell::chrome::{MenuEntry, MenuId};
    fn id(entry: &MenuEntry) -> Option<&'static str> {
        match entry {
            MenuEntry::Item(i) if i.enabled() => Some(i.id),
            MenuEntry::Submenu(sub) => Some(sub.id),
            _ => None,
        }
    }
    fn place(entries: &[MenuEntry], wanted: &str) -> usize {
        entries.iter().filter_map(id).position(|i| i == wanted).unwrap_or_else(|| panic!("{wanted} is in the menu"))
    }
    let bar_open = |s: &mut Scenario| s.with(|e, _| e.open_menu.is_some());
    let cell_open = |s: &mut Scenario| s.with(|e, _| e.wb().header_popup.is_some());
    let open_data = |s: &mut Scenario| {
        let index = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Data).expect("データ is in the bar"));
        s.hover((0., 0.));
        s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
        s.settle();
    };
    let open_cell_menu = |s: &mut Scenario| {
        let at = s.with(|e, _| e.cell_center(1, 3).unwrap());
        s.right_click((at.x.into(), at.y.into()));
        let sub = s.with(|e, _| place(&e.cell_menu(), "xlsx.cell-sort"));
        for _ in 0..=sub {
            s.key("down");
        }
        s.key("right");
        s.settle();
    };
    let as_it_was = ["点", "3", "1", "4", "2"];
    for (n, wanted) in [(0, ["点", "1", "2", "3", "4"]), (1, ["点", "4", "3", "2", "1"]), (2, as_it_was)] {
        let mut s = measured();
        s.click_cell("B4");
        let at = s.with(|e, _| {
            let menus = e.menu_bar_menus();
            let data = &menus.menus.iter().find(|(m, _)| *m == MenuId::Data).unwrap().1;
            place(data, ["xlsx.sort", "xlsx.sort-descending", "xlsx.sort-manage"][n])
        });
        open_data(&mut s);
        assert!(bar_open(&mut s));
        for _ in 0..=at {
            s.key("down");
        }
        s.key("enter");
        s.settle();
        assert!(!bar_open(&mut s), "{n}: Enter closes it");
        assert_eq!(column(&mut s, 'B'), wanted, "データ {n}");
        assert_eq!(pane(&mut s).is_some(), n == 2, "データ {n}");
        drop(s);
        // The cell's menu.
        let mut s = measured();
        s.click_cell("B4");
        let line = s.with(|e, _| {
            let menu = e.cell_menu();
            let items = menu.iter().find_map(|m| match m {
                MenuEntry::Submenu(sub) if sub.id == "xlsx.cell-sort" => Some(&sub.items),
                _ => None,
            });
            place(items.expect("並べ替え"), ["xlsx.cell-sort-ascending", "xlsx.cell-sort-descending", "xlsx.cell-sort-custom"][n])
        });
        open_cell_menu(&mut s);
        for _ in 0..line {
            s.key("down");
        }
        s.key("enter");
        s.settle();
        assert_eq!(column(&mut s, 'B'), wanted, "the cell's menu {n}");
        assert_eq!(pane(&mut s).is_some(), n == 2, "the cell's menu {n}");
    }
    // Closed by a press elsewhere and by Escape, a level at a time; nothing is sorted.
    let mut s = measured();
    s.click_cell("B4");
    let before = undo_len(&mut s);
    let cell = s.with(|e, _| e.cell_center(7, 12).unwrap());
    let data = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Data).expect("データ is in the bar"));
    for at in [(f32::from(cell.x), f32::from(cell.y)), (1150., 60.), (900., 12.)] {
        open_data(&mut s);
        s.click(at);
        s.settle();
        // (The press on the toolbar is on ⋮, which opens its own menu instead.)
        assert_ne!(s.with(|e, _| e.open_menu.as_ref().map(|m| m.index())), Some(data), "a press at {at:?} closes データ");
        s.key("escape");
        s.settle();
    }
    s.click_cell("B4");
    open_cell_menu(&mut s);
    s.key("escape");
    assert!(cell_open(&mut s), "the first Escape closes 並べ替え only");
    s.key("escape");
    assert!(!cell_open(&mut s), "the second closes the menu");
    assert_eq!(undo_len(&mut s), before);
    assert_eq!(column(&mut s, 'B'), as_it_was);
}

/// F05: ウィンドウ > サイドバー lists 並べ替え of a workbook, as the other panes (the user's decision, 2026-12-24): it opens the pane, or asks and says why there is none as 並べ替え… of データ does; × closes it.
fn the_sidebars_list() {
    use crate::shell::chrome::{MenuEntry, MenuId, MenuItem, PANEL_CLOSE_ID};
    use crate::shell::scenario::button_probe as buttons;
    fn find(entries: &[MenuEntry], id: &str) -> Option<MenuItem> {
        entries.iter().find_map(|entry| match entry {
            MenuEntry::Item(item) if item.id == id => Some(item.clone()),
            MenuEntry::Submenu(sub) => find(&sub.items, id),
            _ => None,
        })
    }
    let line = |s: &mut Scenario, id: &str| s.with(|e, _| e.menu_bar_menus().menus.iter().find(|(m, _)| *m == MenuId::Window).and_then(|(_, entries)| find(entries, id)));
    let press = |s: &mut Scenario| {
        let handler = line(s, "sidebar.sort").expect("the list has 並べ替え").handler.expect("it opens the pane");
        s.update(|e, w, cx| handler(e, w, cx));
        s.settle();
    };
    let _probe = buttons::Probe::new();
    // What cannot be sorted: as 並べ替え… says it.
    for (from, to) in [("H20", "H20"), ("B3", "B5"), ("B3", "B3")] {
        let mut came = Vec::new();
        for by_the_list in [false, true] {
            // A new window each time: a toast of the way before must not pass for this one's.
            let mut s = measured();
            select(&mut s, from, to);
            if by_the_list { press(&mut s) } else { choose(&mut s, "並べ替え…") }
            came.push((pane(&mut s), question(&mut s), told(&mut s)));
        }
        assert_eq!(came[0], came[1], "{from}:{to}");
        assert_ne!(came[0], (None, None, None), "{from}:{to}: something comes");
    }
    let mut s = measured();
    s.click_cell("B3");
    press(&mut s);
    assert!(pane(&mut s).is_some());
    let (sort, names) = (line(&mut s, "sidebar.sort").unwrap(), line(&mut s, "sidebar.names").unwrap());
    assert_eq!((sort.label.as_ref(), sort.checked, sort.disabled), ("並べ替え", names.checked, false), "named and marked as the other panes that a command opens");
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::click(&mut s, PANEL_CLOSE_ID);
    s.settle();
    assert_eq!(pane(&mut s), None, "× closes it");
    press(&mut s);
    assert!(pane(&mut s).is_some(), "and it opens again");
    drop(s);
    for other in ["test/editing/docx-report.docx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(other);
        assert!(line(&mut s, "sidebar.sort").is_none(), "{other}: only a workbook sorts");
    }
}

/// P01 to P22: the way in, what is selected, the kind of table, the kind of values. The rows stay whole, a heading and a filtered row stay in place, blanks are last, and one undo brings everything back.
fn pairs() {
    // Ways: 0 menu up, 1 menu down, 2 cell's menu up, 3 cell's menu down, 4 quick access bar up. Selections: 0 a cell, 1 an empty cell that touches, 2 with the heading, 3 from below it. Tables: 0 plain, 1 no heading, 2 table, 3 filtered.
    // Values: 0 numbers, 1 texts, 2 mixed.
    const ROWS: [[u8; 4]; 22] = [
        [0, 0, 0, 0],
        [0, 1, 1, 1],
        [0, 1, 3, 0],
        [0, 2, 2, 2],
        [0, 3, 2, 0],
        [1, 0, 1, 2],
        [1, 1, 2, 0],
        [1, 2, 0, 1],
        [1, 3, 3, 0],
        [2, 0, 2, 1],
        [2, 1, 0, 2],
        [2, 2, 3, 0],
        [2, 3, 1, 0],
        [3, 0, 3, 2],
        [3, 1, 0, 1],
        [3, 2, 2, 0],
        [3, 3, 1, 0],
        [4, 0, 1, 0],
        [4, 1, 2, 0],
        [4, 2, 0, 0],
        [4, 3, 0, 2],
        [4, 3, 3, 1],
    ];
    for (n, [way, selection, table, values]) in ROWS.into_iter().enumerate() {
        let what = format!("P{:02}", n + 1);
        let mut s = super::new_sheet();
        let keys: [&str; 5] = match values {
            0 => ["3", "1", "5", "2", "4"],
            1 => ["c", "a", "e", "b", "d"],
            _ => ["3", "x", "", "1", "b"],
        };
        let headed = table != 1;
        let first = if headed { 3 } else { 2 };
        if headed {
            for (at, text) in [("B2", "見出し"), ("C2", "印")] {
                s.click_cell(at);
                s.enter(text, "enter");
            }
            run(&mut s, |sheet| ibis_doc_model::SheetCommand::SetFormat { sheet, ranges: vec![range("B2:C2")], change: ibis_doc_model::StyleChange::Bold(true) });
        }
        for (i, key) in keys.iter().enumerate() {
            let mark = format!("m{i}");
            for (column, text) in [("B", *key), ("C", mark.as_str())] {
                if !text.is_empty() {
                    s.click_cell(&format!("{column}{}", first + i));
                    s.enter(text, "enter");
                }
            }
        }
        let last = first + 4;
        let all = format!("B2:C{last}");
        // The third row is hidden by the filter.
        let hidden = (table == 3).then_some(2);
        if table == 2 {
            let range = range(&all);
            s.update(move |e, _, cx| {
                let _ = e.make_table(range, true, cx);
            });
        } else if table == 3 {
            filter_out(&mut s, &all, 2, &["m0", "m1", "m3", "m4"]);
        }
        s.settle();
        let (from, to) = match selection {
            0 => ("B4".to_string(), "B4".to_string()),
            1 => (format!("B{}", last + 1), format!("B{}", last + 1)),
            2 => ("B2".to_string(), format!("C{last}")),
            _ => (format!("B{first}"), format!("C{last}")),
        };
        select(&mut s, &from, &to);
        let before = cells(&mut s);
        let descending = way == 1 || way == 3;
        match way {
            0 => choose(&mut s, "昇順で並べ替え"),
            1 => choose(&mut s, "降順で並べ替え"),
            2 => cell_line(&mut s, "xlsx.cell-sort-ascending"),
            3 => cell_line(&mut s, "xlsx.cell-sort-descending"),
            _ => by_the_bar(&mut s),
        }
        assert_eq!((question(&mut s), told(&mut s)), (None, None), "{what}: neither asked nor refused");
        // Numbers, then texts; the other way round when descending; blanks last.
        let mut order: Vec<usize> = (0..5).filter(|i| Some(*i) != hidden).collect();
        order.sort_by(|a, b| {
            let key = |i: usize| (keys[i].parse::<f64>().is_err(), keys[i]);
            match (keys[*a].is_empty(), keys[*b].is_empty()) {
                (false, false) if descending => key(*b).cmp(&key(*a)),
                (false, false) => key(*a).cmp(&key(*b)),
                (x, y) => x.cmp(&y),
            }
        });
        if let Some(h) = hidden {
            order.insert(h, h);
        }
        let shown = |s: &mut Scenario, at: String| match s.value(&at) {
            CellValue::Text(t) => t.to_string(),
            CellValue::Number(n) => n.to_string(),
            CellValue::Empty => String::new(),
            other => format!("{other:?}"),
        };
        let rows: Vec<_> = (first..=last).map(|row| (shown(&mut s, format!("B{row}")), shown(&mut s, format!("C{row}")))).collect();
        assert_eq!(rows, order.iter().map(|&i| (keys[i].to_string(), format!("m{i}"))).collect::<Vec<_>>(), "{what}");
        if headed {
            assert_eq!([s.value("B2"), s.value("C2")], ["見出し", "印"].map(|t| CellValue::Text(t.into())), "{what}: the heading");
        }
        s.key("cmd-z");
        assert_eq!(cells(&mut s), before, "{what}: undone");
    }
}

/// D09, C08: the range, the heading and the key that the pane opens with, for each way to select (Excel's own, but for the range, which holds the heading's row here). The sheet's selection stays what it was.
fn what_the_pane_opens_with() {
    let _restored = RealTimeRestored;
    for (from, to, asked, range_shown, header, key) in [
        ("B4", "B4", false, "B2:D6", true, ""),
        ("B7", "B7", false, "B2:D6", true, ""),
        ("B4", "C4", true, "B2:D6", true, ""),
        ("B3", "B5", true, "B2:D6", true, ""),
        ("B3", "C6", false, "B2:C6", true, ""),
        ("B2", "D6", false, "B2:D6", true, ""),
        ("D3", "B6", false, "B2:D6", true, ""),
        ("F9", "F9", false, "F9:F9", false, "F"),
        ("F13", "F13", false, "F12:F13", true, ""),
    ] {
        let mut s = measured();
        select(&mut s, from, to);
        let selected = s.with(|e, _| (e.selected_range(), e.current_cell()));
        choose(&mut s, "並べ替え…");
        assert_eq!(question(&mut s).is_some(), asked, "{from}:{to}: asked first");
        if asked {
            s.key("enter");
            s.settle();
        }
        assert_eq!(pane(&mut s).as_deref(), Some(range_shown), "{from}:{to}");
        assert_eq!(s.with(|e, _| e.wb().sort_edit.as_ref().unwrap().header), header, "{from}:{to}: the heading");
        assert_eq!(levels(&mut s), [(key.to_string(), true, String::new())], "{from}:{to}: one level, ascending");
        assert_eq!(s.with(|e, _| (e.selected_range(), e.current_cell())), selected, "{from}:{to}: the selection");
    }
}

/// D11: the four buttons of a level's editor and the question, on a window as narrow as a phone, in the languages with long words.
fn the_buttons_in_long_languages() {
    use crate::shell::i18n::{self, Language, LanguageSetting};
    use crate::shell::scenario::button_probe as buttons;
    struct Japanese;
    impl Drop for Japanese {
        fn drop(&mut self) {
            i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
        }
    }
    let _japanese = Japanese;
    let _probe = buttons::Probe::new();
    for language in [Language::German, Language::Russian] {
        i18n::set_setting(LanguageSetting::Fixed(language));
        let mut s = measured();
        select(&mut s, "B3", "B5");
        s.size(360., 740.);
        s.menu("xlsx.sort-manage");
        s.settle();
        let inside = |s: &mut Scenario, ids: &[&str]| {
            buttons::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let places: Vec<_> = ids.iter().map(|id| buttons::bounds(id).unwrap_or_else(|| panic!("{language:?}: {id} is drawn"))).collect();
            for (id, b) in ids.iter().zip(&places) {
                assert!(f32::from(b.left()) >= 0. && f32::from(b.right()) <= 360. && f32::from(b.top()) >= 0. && f32::from(b.bottom()) <= 740., "{language:?}: {id} is in the window: {b:?}");
            }
            // In the order they are read: on the same line to the right, or on a line below.
            for (w, two) in places.windows(2).zip(ids.windows(2)) {
                assert!(w[0].right() <= w[1].left() || w[0].bottom() <= w[1].top(), "{language:?}: {two:?} in this order, not over each other: {w:?}");
            }
        };
        inside(&mut s, &["sort-ask-expand", "sort-ask-selection"]);
        inside(&mut s, &["sort-ask-ok", "sort-ask-cancel"]);
        s.screenshot(&format!("k0397-question-{language:?}"));
        s.key("enter");
        s.settle();
        edit_level(&mut s, 0);
        inside(&mut s, &["sort-level-ok", "sort-level-cancel", "sort-level-copy", "sort-level-delete"]);
        s.screenshot(&format!("k0397-level-{language:?}"));
    }
}

/// E08: conditional formatting, a name, the print area, the filter, the chart's ranges, column widths and the sheet beside it are what they were after a sort by the menu and by the pane, on the screen and after the file is
/// saved and opened again; one undo brings the cells back and leaves them so too.
fn what_points_at_the_cells_stays() {
    use ibis_doc_model::SheetCommand as C;
    let _restored = RealTimeRestored;
    // What points at the cells, as text to compare. (`source_index` and the like tell where the file had it: not compared.)
    fn pointing(p: &ibis_doc_model::Presentation, slide: usize) -> Vec<String> {
        let slide = &p.slides[slide];
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(slide).unwrap();
        let mut found = vec![
            format!("print area {:?}", sheet.print_area),
            format!("filter {:?}", sheet.auto_filter),
            format!("hidden {:?}", sheet.filtered_rows),
            format!("merges {:?}", sheet.merges),
        ];
        found.extend(sheet.conditional.iter().map(|c| format!("conditional {:?} {:?}", c.ranges, c.rules.iter().map(|r| &r.kind).collect::<Vec<_>>())));
        found.extend(p.workbook.as_ref().unwrap().names.iter().filter(|n| n.name == "点の列").map(|n| format!("name {} {}", n.name, n.formula.replace('\'', ""))));
        for shape in &slide.shapes {
            if let ShapeKind::Chart(chart) = &shape.kind {
                found.push(format!("chart {:?}", chart.cell_refs.iter().map(|r| (r.name.clone(), r.categories.clone(), r.values.clone())).collect::<Vec<_>>()));
            }
        }
        found
    }
    for by_pane in [false, true] {
        let mut s = measured();
        put_chart(&mut s);
        let name = s.with(|e, _| e.slide().name.clone().unwrap());
        let formula = format!("'{name}'!$B$3:$B$6");
        s.update(move |e, _, cx| e.run_sheet(vec![ibis_doc_model::Command::Sheet(C::SetName { name: "点の列".into(), sheet: None, formula: Some(formula) })], cx));
        let print = s.with(|e, _| e.current_sheet().unwrap().1.print.clone());
        run(&mut s, |sheet| C::SetPrint { sheet, print, area: Some(Some(range("B2:D6"))) });
        run(&mut s, |sheet| C::AddConditional {
            sheet,
            format: ibis_doc_model::sheet::ConditionalFormat {
                source_index: None,
                ranges: vec![range("B3:B6")],
                rules: vec![ibis_doc_model::sheet::CfRule { kind: ibis_doc_model::sheet::CfKind::CellIs { operator: "greaterThan".into(), formulas: vec!["$B$3".into()] }, priority: 1, stop: false, style: None }],
            },
        });
        filter_out(&mut s, "B2:D6", 2, &["b", "c", "d"]);
        // A formula of another sheet that points at the cells.
        let slide = s.with(|e, _| e.presentation().slides.iter().position(|x| x.id == e.current_slide).unwrap());
        let other = |s: &mut Scenario| s.with(|e, _| ibis_doc_model::sheet_calc::sheet_of_slide(&e.presentation().slides[0]).unwrap().cells.iter().cloned().collect::<Cells>());
        let (before, beside) = (s.with(|e, _| pointing(e.presentation(), slide)), other(&mut s));
        assert_eq!(before.len(), 7, "setup: all of them are there: {before:?}");
        let held = cells(&mut s);
        s.click_cell("B4");
        if by_pane {
            s.update(|e, _, cx| e.set_sort_realtime(false, cx));
            choose(&mut s, "並べ替え…");
            set_column(&mut s, 0, "B");
            s.update(|e, _, cx| e.apply_sort_panel(cx));
            s.settle();
        } else {
            choose(&mut s, "昇順で並べ替え");
        }
        assert_eq!(column(&mut s, 'D'), ["印", "r2", "r4", "r3", "r1"], "by the pane {by_pane}: sorted, the hidden row in its place");
        assert_eq!(s.with(|e, _| pointing(e.presentation(), slide)), before, "by the pane {by_pane}");
        assert_eq!(other(&mut s), beside, "by the pane {by_pane}: the sheet beside");
        s.save_as("k0397-pointing.xlsx");
        assert_eq!(pointing(&s.reopen(), slide), before, "by the pane {by_pane}: opened again");
        s.update(|e, _, cx| {
            e.document.undo();
            cx.notify();
        });
        s.settle();
        assert_eq!(cells(&mut s), held, "by the pane {by_pane}: undone");
        assert_eq!(s.with(|e, _| pointing(e.presentation(), slide)), before, "by the pane {by_pane}: undone");
    }
}

/// E10: sorted by two levels, in a table, saved and opened again.
fn two_levels_saved() {
    let _restored = RealTimeRestored;
    let mut s = super::new_sheet();
    for (at, text) in [("B2", "組"), ("C2", "点"), ("B3", "b"), ("C3", "1"), ("B4", "a"), ("C4", "2"), ("B5", "b"), ("C5", "3"), ("B6", "a"), ("C6", "4")] {
        s.click_cell(at);
        s.enter(text, "enter");
    }
    s.update(|e, _, cx| {
        let _ = e.make_table(range("B2:C6"), true, cx);
        e.set_sort_realtime(false, cx);
    });
    s.click_cell("B3");
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    choose(&mut s, "並べ替え…");
    set_column(&mut s, 0, "B");
    level_button(&mut s, "sort-add");
    level_button(&mut s, "sort-level-ok");
    set_column(&mut s, 1, "C");
    s.update(|e, _, cx| {
        e.wb_mut().sort_edit.as_mut().unwrap().levels[1].1 = false;
        e.apply_sort_panel(cx);
    });
    s.settle();
    let rows = |sheet: &ibis_doc_model::Sheet| (2..=5).map(|r| [1, 2].map(|c| sheet.cell(r, c).map(|x| x.value.clone()).unwrap_or_default())).collect::<Vec<_>>();
    let wanted: Vec<_> = [("a", 4.), ("a", 2.), ("b", 3.), ("b", 1.)].map(|(t, n)| [CellValue::Text(t.into()), CellValue::Number(n)]).to_vec();
    assert_eq!(s.with(|e, _| rows(e.current_sheet().unwrap().1)), wanted);
    let at = s.with(|e, _| e.presentation().slides.iter().position(|x| x.id == e.current_slide).unwrap());
    s.save_as("k0397-two-levels.xlsx");
    let saved = s.reopen();
    let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&saved.slides[at]).unwrap();
    assert_eq!(rows(sheet), wanted);
    assert_eq!(sheet.tables.iter().map(|t| t.range).collect::<Vec<_>>(), [range("B2:C6")]);
}

/// E11: 100,000 rows of three columns, by the command and by the pane with real-time update: the first, the last and every row in between are right. The way the region was found before is timed beside the new one on 3,000 rows (it
/// grew with the square of the rows).
fn a_hundred_thousand_rows() {
    let _restored = RealTimeRestored;
    const ROWS: u32 = 100_000;
    // 7 has no common divisor with the rows: every number once.
    let fill = |s: &mut Scenario, rows: u32| {
        run(s, |sheet| {
            let cell = |row: u32, column: u32, n: u32| ibis_doc_model::CellEdit { row, column, input: ibis_doc_model::CellInput::Value(CellValue::Number(n as f64)) };
            ibis_doc_model::SheetCommand::SetCells { sheet, edits: (0..rows).flat_map(|r| { let n = (r as u64 * 7 % rows as u64) as u32; [cell(r, 0, n), cell(r, 1, n * 2), cell(r, 2, n % 10)] }).collect() }
        })
    };
    let mut s = super::new_sheet();
    fill(&mut s, 3_000);
    s.with(|e, _| {
        let (_, sheet) = e.current_sheet().unwrap();
        let from = CellRange { first_row: 1, first_column: 1, last_row: 1, last_column: 1 };
        let began = crate::clock::Instant::now();
        let now = crate::sort_range::current_region(sheet, from);
        let new = began.elapsed();
        let began = crate::clock::Instant::now();
        assert_eq!(region_before(sheet, 1, 1), now);
        let old = began.elapsed();
        eprintln!("k0397: the region of 3,000 rows: before {old:?}, now {new:?}");
        assert!(new <= old, "before {old:?}, now {new:?}");
    });
    drop(s);
    let mut s = super::new_sheet();
    fill(&mut s, ROWS);
    s.click_cell("A3");
    let began = crate::clock::Instant::now();
    choose(&mut s, "昇順で並べ替え");
    eprintln!("k0397: 昇順 of {ROWS} rows {:?}", began.elapsed());
    let check = |s: &mut Scenario, what: &str, n_of: &dyn Fn(u32) -> u32| {
        s.with(|e, _| {
            let (_, sheet) = e.current_sheet().unwrap();
            for r in 0..ROWS {
                let n = n_of(r);
                let held = [0, 1, 2].map(|c| sheet.cell(r, c).map(|x| x.value.clone()));
                assert_eq!(held, [n, n * 2, n % 10].map(|n| Some(CellValue::Number(n as f64))), "{what}: row {r}");
            }
        })
    };
    check(&mut s, "昇順", &|r| r);
    choose(&mut s, "並べ替え…");
    let began = crate::clock::Instant::now();
    super::sort_field_live(&mut s, "column-0", "C");
    eprintln!("k0397: the pane's real-time update of {ROWS} rows {:?}", began.elapsed());
    // By C: 0, 10, 20, … then 1, 11, … (equal rows keep their order).
    check(&mut s, "the pane", &|r| r % (ROWS / 10) * 10 + r / (ROWS / 10));
}
