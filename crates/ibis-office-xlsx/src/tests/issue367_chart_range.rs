// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #367 (3): the data range of a chart can be edited (Excel's 「データの選択」). The chart's panel (表示形式 > グラフの書式…) has the 「データの範囲」 field on its 全体 tab; 書式 > データの選択… and the chart's
//! right-click menu open the panel on that tab with the field focused. Typing a range makes the series again from it (the layout, series in columns or rows, as the chart has it), one Undo takes it back, and the
//! range is in the saved file (`c:f`). The poster's file (a scatter of 31,744 points: X in A, two series in B and C) is `test/github-issue/367/sine_noise_LPF200Hz.xlsx` (not in the public tree: skipped there).
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::Focusable;
use ibis_doc_model::{Chart, ShapeId, ShapeKind};

const FILE: &str = "test/github-issue/367/sine_noise_LPF200Hz.xlsx";

fn chart_of(s: &mut Scenario) -> (ShapeId, Chart) {
    s.with(|e, _| {
        e.slide().shapes.iter().find_map(|shape| if let ShapeKind::Chart(c) = &shape.kind { Some((shape.id, (**c).clone())) } else { None })
    })
    .expect("the sheet has a chart")
}

fn select_chart(s: &mut Scenario) {
    let index = s.with(|e, _| e.slide().shapes.iter().position(|shape| matches!(shape.kind, ShapeKind::Chart(_)))).expect("a chart");
    let at = s.shape_position(index);
    s.click(at);
}

/// The range the chart's series are made from, as the field of the panel shows it.
fn field(s: &mut Scenario) -> String {
    s.update(|e, _, cx| e.wb().chart_edit.as_ref().map(|p| p.range.read(cx).value().to_string())).expect("the panel is open")
}

/// The references (`c:f`) of the chart's series as the file would write them.
fn refs(s: &mut Scenario) -> Vec<String> {
    let (id, chart) = chart_of(s);
    s.with(|e, _| {
        let source = e.source.as_deref().expect("a source");
        source.sheet_chart_refs(id, &chart).unwrap_or_default().iter().flat_map(|r| [r.name.clone(), r.categories.clone(), r.values.clone()]).flatten().collect()
    })
}

fn type_range(s: &mut Scenario, text: &str) {
    let text = text.to_string();
    s.update(|e, w, cx| {
        let input = e.wb().chart_edit.as_ref().unwrap().range.clone();
        input.update(cx, |i, cx| i.set_value(text, w, cx));
        e.set_sheet_chart_data(false, w, cx);
    });
    s.settle();
}

fn series_count(chart: &Chart) -> usize {
    chart.groups.iter().map(|g| g.series.len()).sum()
}

/// T13 (the entries): 書式 > データの選択… (`xlsx.chart.select-data`) opens the panel on the 全体 tab with the range field focused; the right-click menu of the chart has it first.
pub(crate) fn select_data_opens_the_range_field() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    s.settle();
    assert_eq!(s.with(|e, _| e.wb().chart_edit.as_ref().map(|p| p.tab)), Some(2), "the panel is on its 全体 tab");
    let focused = s.update(|e, w, cx| e.wb().chart_edit.as_ref().unwrap().range.read(cx).focus_handle(cx).is_focused(w));
    assert!(focused, "the range field has the focus");
    assert_eq!(field(&mut s), "Sheet1!$A$1:$C$31745", "the range the poster's chart is made from");
}

/// T14, T15: a new range makes the series again (two series over A1:C31745; over A1:B15001 one series with 15,000 points), one Undo takes it back, Redo does it again.
pub(crate) fn range_edit_undo_redo() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    let before = chart_of(&mut s).1;
    assert_eq!(series_count(&before), 2, "two series (B and C against A)");
    let refs_before = refs(&mut s);
    type_range(&mut s, "Sheet1!$A$1:$B$15001");
    let after = chart_of(&mut s).1;
    assert_eq!(series_count(&after), 1, "one series from A1:B15001");
    let points = after.groups[0].series[0].x_values.len().max(after.groups[0].series[0].values.len());
    assert_eq!(points, 15000, "15,000 points");
    let refs_after = refs(&mut s);
    assert!(refs_after.iter().any(|r| r.contains("$B$2:$B$15001")) && refs_after.iter().any(|r| r.contains("$A$2:$A$15001")), "{refs_after:?}");
    assert_eq!(field(&mut s), "Sheet1!$A$1:$B$15001");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(chart_of(&mut s).1, before, "one Undo takes the whole edit back");
    assert_eq!(refs(&mut s), refs_before);
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    assert_eq!(series_count(&chart_of(&mut s).1), 1, "Redo does it again");
}

/// T14 (an input that is not a range), the layout kept: a text that is no range says so and changes nothing; the same range again changes nothing (one history step is not made for it).
pub(crate) fn range_edit_refuses_what_is_no_range() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    let before = chart_of(&mut s).1;
    type_range(&mut s, "not a range");
    assert!(s.with(|e, _| e.panel_message.is_some()), "a message tells the range cannot be read");
    assert_eq!(chart_of(&mut s).1, before, "the chart is as it was");
    s.update(|e, _, _| e.panel_message = None);
    type_range(&mut s, "Sheet1!$A$1:$C$31745");
    assert_eq!(chart_of(&mut s).1, before, "the same range changes nothing");
}

/// T17: the new range is in the saved file (`c:f`) and is what the panel shows when the file is opened again.
pub(crate) fn range_edit_is_saved() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    type_range(&mut s, "Sheet1!$A$1:$B$15001");
    let folder = crate::shell::scenario::repo_root().join("target/issue367");
    std::fs::create_dir_all(&folder).unwrap();
    let path = s.save_as(folder.join("range.xlsx").to_str().unwrap());
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "xl/charts/chart1.xml").expect("the chart part");
    assert!(xml.contains("Sheet1!$B$2:$B$15001") && xml.contains("Sheet1!$A$2:$A$15001"), "the references are in the file");
    assert!(!xml.contains("$31745"), "none of the old range is left");
    drop(s);
    let mut t = Scenario::open(path.to_str().unwrap());
    t.size(1200., 800.);
    select_chart(&mut t);
    t.menu("xlsx.chart-format");
    assert_eq!(field(&mut t), "Sheet1!$A$1:$B$15001", "the range is what the panel shows when the file is opened again");
    let _ = std::fs::remove_file(&path);
}

/// T15 (the layout): 行/列の切り替え after a new range makes the series of the rows of the range.
pub(crate) fn range_edit_then_switch_row_column() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    type_range(&mut s, "Sheet1!$A$1:$C$5");
    let by_columns = chart_of(&mut s).1;
    s.update(|e, w, cx| e.set_sheet_chart_data(true, w, cx));
    s.settle();
    let by_rows = chart_of(&mut s).1;
    assert_ne!(by_columns, by_rows, "the switch makes the series again from the same range");
}

/// V02 of K0332: the sheet written on both sides of the range (`Data!A1:Data!C5`, which Excel takes too) is the range of that sheet, in the panel, after the sheet has another name and in the file; two
/// sheets are no range. The file stays in `target/xlsx-edit/v02/` for Excel to open (`scripts/corpus/k0343_fixture_win.ps1 -Check`).
pub(crate) fn range_edit_with_the_sheet_on_both_sides() {
    let mut s = Scenario::open(FILE);
    s.size(1200., 800.);
    select_chart(&mut s);
    s.menu("xlsx.chart.select-data");
    let before = chart_of(&mut s).1;
    type_range(&mut s, "Sheet1!$A$1:Sheet9!$B$15001");
    assert!(s.with(|e, _| e.panel_message.is_some()), "a range over two sheets cannot be read");
    assert_eq!(chart_of(&mut s).1, before, "the chart is as it was");
    s.update(|e, _, _| e.panel_message = None);
    type_range(&mut s, "Sheet1!$A$1:Sheet1!$B$15001");
    assert_eq!(field(&mut s), "Sheet1!$A$1:$B$15001");
    assert_eq!(series_count(&chart_of(&mut s).1), 1, "one series from A1:B15001");
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.document.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::RenameSheet { sheet, name: "売上 2026".into() })]).unwrap();
        cx.notify();
    });
    let folder = crate::shell::scenario::repo_root().join("target/xlsx-edit/v02");
    std::fs::create_dir_all(&folder).unwrap();
    let path = s.save_as(folder.join("renamed.xlsx").to_str().unwrap());
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "xl/charts/chart1.xml").expect("the chart part");
    assert!(xml.contains("'売上 2026'!$B$2:$B$15001") && xml.contains("'売上 2026'!$A$2:$A$15001"), "the references are in the file");
    assert!(!xml.contains("Sheet1!"), "none of the old name is left");
}
