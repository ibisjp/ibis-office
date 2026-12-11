// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0145 H2-H6, H12, H16 (`tasks/doc/test-design/xlsx-vertical-row-height.md`): the rows of turned and stacked text Excel fits, case by case,
//! against this editor's, both as the file opens and after the autofit command. The cells are Excel's own file
//! (`test/fixtures/xlsx-truth/vertical-rows/vrow-cases.xlsx`) and the rows Excel fitted are `tasks/doc/vertical-row-cases.tsv` (R4: the
//! expectations are read, not written here), both made by `scripts/corpus/excel_vrow_cases_win.ps1`.

use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{EMU_PER_POINT, sheet_calc::sheet_of_slide};

/// The cases of the table: (id, test, row 0-based, Excel's row, Excel's next row for a case merged down two rows).
fn cases() -> Vec<(String, String, u32, f32, Option<f32>)> {
    let path = crate::shell::scenario::repo_root().join("tasks/doc/vertical-row-cases.tsv");
    let table = std::fs::read_to_string(path).expect("tasks/doc/vertical-row-cases.tsv");
    table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("id\t"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f[0].to_string(), f[1].to_string(), f[2].parse::<u32>().ok()? - 1, f[3].parse().ok()?, f.get(4).and_then(|v| v.parse().ok())))
        })
        .collect()
}

fn row_pt(s: &mut Scenario, row: u32) -> f32 {
    s.with(move |e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        sheet.rows.get(row as usize).copied().filter(|&h| h > 0).unwrap_or(sheet.default_row) as f32 / EMU_PER_POINT as f32
    })
}

/// Every case: the row as the file opens and after 行の高さの自動調整 is Excel's (within a hundredth of a point).
pub(super) fn rows_are_excels() {
    let cases = cases();
    assert!(cases.len() >= 40, "{} cases", cases.len());
    let mut s = Scenario::open("test/fixtures/xlsx-truth/vertical-rows/vrow-cases.xlsx");
    let opened: Vec<(f32, Option<f32>)> = cases.iter().map(|c| (row_pt(&mut s, c.2), c.4.map(|_| row_pt(&mut s, c.2 + 1)))).collect();
    let mut failed = Vec::new();
    for ((id, test, row, excel, next), (open, open_next)) in cases.iter().zip(opened) {
        let row = *row;
        s.update(move |e, w, cx| e.fit_rows(row, w, cx));
        let fit = row_pt(&mut s, row);
        let fit_next = next.map(|_| {
            s.update(move |e, w, cx| e.fit_rows(row + 1, w, cx));
            row_pt(&mut s, row + 1)
        });
        // A text turned between 0 and 90 degrees is within a pixel (0.75 pt) of Excel: the rounding of its turned box is H1's open part
        // (`row_fit::rotated_text_height_px`; its own test holds the count of exact rows). The rest is exact.
        let slack = if id.contains("-45-") { 0.76 } else { 0.01 };
        let same = |a: f32, b: f32| (a - b).abs() < slack;
        let ok = same(open, *excel) && same(fit, *excel) && next.zip(open_next).is_none_or(|(n, o)| same(o, n)) && next.zip(fit_next).is_none_or(|(n, f)| same(f, n));
        eprintln!("K0145 {test} {id}: Excel {excel} {next:?}, opened {open} {open_next:?}, fitted {fit} {fit_next:?}{}", if ok { "" } else { "  <-- differs" });
        if !ok {
            failed.push(format!("{test} {id}: Excel {excel}, opened {open}, fitted {fit}"));
        }
    }
    assert!(failed.is_empty(), "{} of {} cases differ from Excel: {failed:#?}", failed.len(), cases.len());
}

/// Whether row `row` is as 行の高さの自動調整 would make it (the fit has nothing to change: R1's one formula, `fitted_height_pt`).
fn fitted(s: &mut Scenario, row: u32) -> bool {
    s.update(move |e, window, _| {
        let ts = window.text_system().clone();
        e.fit_rows_commands(row, row, &ts).is_empty()
    })
}

/// K0145 H8: after every edit that changes what a row of turned or stacked text holds, the row is what 行の高さの自動調整 makes it
/// (`fitted_height_pt`), with no fit pressed: a text typed, deleted, the angle changed by the menu (up, stacked, 45 degrees, none),
/// wrapping turned on and off, the column made wider by its header's line, a paste, an undo and a redo.
pub(super) fn every_edit_fits_the_row() {
    use super::SheetSteps;
    let mut s = super::new_sheet();
    let a = "\u{3042}".repeat(12);
    let mut failed = Vec::new();
    let mut check = |s: &mut Scenario, what: &str| {
        let ok = fitted(s, 1);
        eprintln!("K0145 H8 {what}: row 2 is {} pt{}", row_pt(s, 1), if ok { "" } else { "  <-- not the fitted height" });
        if !ok {
            failed.push(what.to_string());
        }
    };
    s.click_cell("B2");
    s.menu("xlsx.rotate-up");
    check(&mut s, "turned up, empty");
    s.click_cell("B2");
    s.enter(&a, "enter");
    check(&mut s, "typed");
    s.click_cell("B2");
    s.key("delete");
    check(&mut s, "deleted");
    s.click_cell("B2");
    s.enter(&a, "enter");
    s.click_cell("B2");
    for (menu, what) in [("xlsx.rotate-vertical", "stacked"), ("xlsx.rotate-ccw", "45 degrees"), ("xlsx.rotate-none", "no angle"), ("xlsx.rotate-up", "up again")] {
        s.menu(menu);
        check(&mut s, what);
    }
    s.menu("xlsx.rotate-ccw");
    // The toolbar's 折り返して全体を表示する.
    s.update(|e, _, cx| e.format_cells(ibis_doc_model::StyleChange::WrapText(true), cx));
    check(&mut s, "45 degrees wrapped");
    let line = s.header_line("B");
    s.drag(line, (line.0 + 120., line.1));
    check(&mut s, "the column wider");
    s.update(|e, _, cx| e.format_cells(ibis_doc_model::StyleChange::WrapText(false), cx));
    check(&mut s, "not wrapped");
    s.click_cell("B2");
    s.menu("xlsx.rotate-up");
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("\u{3044}".repeat(20))));
    s.update(|e, _, cx| e.paste_cells(false, cx));
    check(&mut s, "pasted");
    s.key("cmd-z");
    check(&mut s, "undone");
    s.key("cmd-shift-z");
    check(&mut s, "redone");
    assert!(failed.is_empty(), "rows not fitted after: {failed:?}");
}

/// The rows of `tasks/doc/vertical-row-states.tsv` (R4): id → (row 0-based, Excel's height as saved, its height when shown or fitted).
fn states() -> std::collections::HashMap<String, (u32, f32, f32)> {
    let path = crate::shell::scenario::repo_root().join("tasks/doc/vertical-row-states.tsv");
    let table = std::fs::read_to_string(path).expect("tasks/doc/vertical-row-states.tsv");
    table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("id\t"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f[0].to_string(), (f[2].parse::<u32>().ok()? - 1, f[3].parse().ok()?, f[4].parse().ok()?)))
        })
        .collect()
}

/// A row's height as the sheet holds it (0 for a hidden row) and the height it is shown at again (`hidden_rows`).
fn raw_row_pt(s: &mut Scenario, row: u32) -> (f32, Option<f32>) {
    s.with(move |e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let shown = sheet.rows.get(row as usize).copied().unwrap_or(sheet.default_row);
        let shown = if shown == 0 && !sheet.hidden_rows.contains_key(&row) { sheet.default_row } else { shown };
        (shown as f32 / EMU_PER_POINT as f32, sheet.hidden_rows.get(&row).map(|&h| h as f32 / EMU_PER_POINT as f32))
    })
}

/// K0145 H7, H9, H11 against Excel (`scripts/corpus/excel_vrow_states_win.ps1`): a row fixed by hand keeps its height when the file opens
/// and when a turned text is typed into it, and only 行の高さの自動調整 changes it (to Excel's fitted height); a row Excel fitted opens at
/// Excel's height, a written height that is not fixed by hand is fitted again as Excel does (h9-written-60), and the height survives a
/// save; a hidden row, a row a filter hides and a row of a collapsed group stay hidden and are shown again at Excel's height.
pub(super) fn the_states_of_a_row_are_excels() {
    use super::SheetSteps;
    let t = states();
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    let mut s = Scenario::open("test/fixtures/xlsx-truth/vertical-rows/vrow-states.xlsx");
    // H7.
    let (row, kept, fit) = t["h7-custom"];
    assert!(same(raw_row_pt(&mut s, row).0, kept), "H7: the row fixed by hand opens at {kept}: {:?}", raw_row_pt(&mut s, row));
    s.click_cell("A3");
    s.click_cell(&format!("A{}", row + 1));
    s.enter(&"\u{3044}".repeat(20), "enter");
    assert!(same(raw_row_pt(&mut s, row).0, kept), "H7: a text typed keeps it at {kept}: {:?}", raw_row_pt(&mut s, row));
    s.key("cmd-z");
    s.update(move |e, w, cx| e.fit_rows(row, w, cx));
    assert!(same(raw_row_pt(&mut s, row).0, fit), "H7: the fit makes it Excel's {fit}: {:?}", raw_row_pt(&mut s, row));
    // H9.
    let (row, excel, _) = t["h9-fitted"];
    assert!(same(raw_row_pt(&mut s, row).0, excel), "H9: the fitted row opens at Excel's {excel}: {:?}", raw_row_pt(&mut s, row));
    // H11: hidden, filtered, collapsed: hidden as the file opens, with Excel's height to show them at.
    for id in ["h11-hidden", "h11-filtered", "h11-collapsed"] {
        let (row, hidden, shown) = t[id];
        let (now, again) = raw_row_pt(&mut s, row);
        assert!(same(now, hidden), "{id}: hidden as it opens: {now}");
        assert!(again.is_some_and(|h| same(h, shown)), "{id}: shown again at Excel's {shown}: {again:?}");
    }
    // Shown again by the commands: 再表示, フィルターのクリア, 詳細を表示.
    let (row, _, shown) = t["h11-hidden"];
    s.click_cell(&format!("A{row}"));
    s.key("shift-down");
    s.key("shift-down");
    s.update(|e, _, cx| e.hide_lines(ibis_doc_model::sheet_command::Axis::Rows, false, cx));
    assert!(same(raw_row_pt(&mut s, row).0, shown), "h11-hidden: unhidden at {shown}: {:?}", raw_row_pt(&mut s, row));
    let (row, _, shown) = t["h11-filtered"];
    s.click_cell("B9");
    s.update(|e, _, cx| e.clear_auto_filter(cx));
    assert!(same(raw_row_pt(&mut s, row).0, shown), "h11-filtered: the filter cleared shows it at {shown}: {:?}", raw_row_pt(&mut s, row));
    let (row, _, shown) = t["h11-collapsed"];
    // 詳細を表示 with the summary row (under the group) selected, as in Excel.
    s.click_cell(&format!("A{}", row + 2));
    s.update(|e, _, cx| e.collapse_group(false, cx));
    assert!(same(raw_row_pt(&mut s, row).0, shown), "h11-collapsed: expanded at {shown}: {:?}", raw_row_pt(&mut s, row));
    // H9: saved and read again, the heights are the same.
    let before: Vec<(f32, Option<f32>)> = (0..14).map(|r| raw_row_pt(&mut s, r)).collect();
    s.save_as("k0145-states.xlsx");
    s.reload_saved();
    let after: Vec<(f32, Option<f32>)> = (0..14).map(|r| raw_row_pt(&mut s, r)).collect();
    assert_eq!(before, after, "H9: the rows after a save and a reading");
    // H9: a height written without customHeight is fitted again, as Excel does.
    let (row, excel, _) = t["h9-written-60"];
    drop(s);
    let mut s = Scenario::open("test/fixtures/xlsx-truth/vertical-rows/vrow-states-ht.xlsx");
    assert!(same(raw_row_pt(&mut s, row).0, excel), "h9-written-60: Excel's {excel}: {:?}", raw_row_pt(&mut s, row));
}
