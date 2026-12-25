// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0328 on the screen: a formula through a name (D1 = SUM(Counts), Counts = B2:B13 holding 1..12) has the right value right after
//! rows or cells are taken out by the row's header, the cells deleted up or left, cut cells put in, and after Ctrl+Z and Ctrl+Y.

use super::*;

const FILE: &str = "test/fixtures/k0328-names/counts.xlsx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0328_s01_a_row_deleted_by_its_header", s01 as fn()),
        ("xlsx::k0328_s02_a_cell_deleted_up", s02),
        ("xlsx::k0328_s03_a_cell_deleted_left", s03),
        ("xlsx::k0328_s04_cut_cells_put_in", s04),
        ("xlsx::k0328_s05_what_is_shown_follows_the_names", s05),
    ]
}

fn d1(s: &mut Scenario) -> CellValue {
    s.value("D1")
}

/// After the change: `want`; Ctrl+Z gives 78 again, Ctrl+Y `want` again.
fn undo_redo(s: &mut Scenario, want: f64, what: &str) {
    assert_eq!(d1(s), CellValue::Number(want), "{what}: right after");
    s.key("cmd-z");
    assert_eq!(d1(s), CellValue::Number(78.0), "{what}: undone");
    s.key("cmd-shift-z");
    assert_eq!(d1(s), CellValue::Number(want), "{what}: done again");
}

fn s01() {
    let mut s = Scenario::open(FILE);
    assert_eq!(d1(&mut s), CellValue::Number(78.0));
    s.header_menu("5", "xlsx.header-delete-rows");
    undo_redo(&mut s, 74.0, "row 5 (4) deleted");
}

fn s02() {
    let mut s = Scenario::open(FILE);
    s.click_cell("B5");
    s.menu("xlsx.delete-cells");
    undo_redo(&mut s, 74.0, "B5 (4) deleted up");
}

fn s03() {
    let mut s = Scenario::open(FILE);
    s.click_cell("B5");
    s.menu("xlsx.delete-cells-left");
    undo_redo(&mut s, 74.0, "B5 (4) deleted left");
}

fn s04() {
    let mut s = Scenario::open(FILE);
    // B2 (1) cut and put in at B20: the value right after is the one a calculation of every formula gives (F9), and Ctrl+Z gives 78.
    s.click_cell("B2");
    s.menu("edit.cut");
    s.click_cell("B20");
    s.menu("xlsx.insert-cells");
    let after = d1(&mut s);
    s.menu("xlsx.calculate-now");
    assert_eq!(d1(&mut s), after, "right after, and calculated again");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(d1(&mut s), CellValue::Number(78.0), "undone");
}

/// What the sheet shows through names: the list of F1 (Labels), whether F1 ("i12") and G1 ("i4") are marked as not in their list, whether
/// H1 (76) has the fill of `H1>SUM(Counts)`, and the values and categories of the charts of `[0]!Counts` and `[0]!Off` (OFFSET).
#[derive(Debug, PartialEq)]
struct Shown {
    list: Vec<String>,
    marked: [bool; 2],
    filled: bool,
    charts: Vec<(Vec<f64>, Vec<String>)>,
}

fn shown(s: &mut Scenario) -> Shown {
    use ibis_doc_model::ShapeKind;
    use ibis_doc_model::error_check::{ErrorKind, errors_at};
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let rule = sheet.validations.iter().find(|v| v.kind == "list").unwrap();
        let marked = [5, 6].map(|c| errors_at(sheet, 0, c).contains(&ErrorKind::ListDataValidation));
        let filled = crate::conditional::apply(sheet).is_some_and(|(sh, _)| sh.cell(0, 7).is_some_and(|c| sh.styles[c.style as usize].fill == Some(ibis_doc_model::Rgb(0xFFC7CE))));
        let charts = e.slide().shapes.iter().filter_map(|sh| match &sh.kind {
            ShapeKind::Chart(c) => c.groups[0].series.first().map(|x| (x.values.iter().map(|v| v.as_ref().map_or(f64::NAN, |v| v.0)).collect(), x.categories.clone())),
            _ => None,
        });
        Shown { list: e.validation_list_items_at(rule, 0, 5), marked, filled, charts: charts.collect() }
    })
}

fn s05() {
    let mut s = Scenario::open("test/fixtures/k0328-names/shown.xlsx");
    let want = |taken: &[u32], filled: bool| {
        let left: Vec<u32> = (1..=12).filter(|v| !taken.contains(v)).collect();
        let labels: Vec<String> = left.iter().map(|v| format!("i{v}")).collect();
        let values: Vec<f64> = left.iter().map(|v| f64::from(*v)).collect();
        Shown { list: labels.clone(), marked: [false, taken.contains(&4)], filled, charts: vec![(values.clone(), labels.clone()), (values, labels)] }
    };
    assert_eq!(shown(&mut s), want(&[], false), "as opened");
    s.header_menu("5", "xlsx.header-delete-rows");
    assert_eq!(shown(&mut s), want(&[4], true), "row 5 deleted");
    s.key("cmd-z");
    assert_eq!(shown(&mut s), want(&[], false), "undone");
    s.key("cmd-shift-z");
    assert_eq!(shown(&mut s), want(&[4], true), "done again");
    // A value the names see, changed: the charts follow it.
    s.click_cell("B2");
    s.enter("100", "enter");
    let after = shown(&mut s);
    assert!(after.charts.iter().all(|(v, _)| v[0] == 100.0), "{after:?}");
    assert!(!after.filled);
}
