// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0443: Remove Duplicates from its panel: the formulas of the rows that move up are Excel's (`test/fixtures/k0443/excel.tsv`), undone, done again, saved and opened again. Design:
//! tasks/doc/test-design/K0443.md.
use super::*;

const PRICE: &str = "単価"; // i18n-ok (test data: a sheet's name that is not ASCII)

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0443_the_panel_keeps_references_to_other_sheets", panel)]
}

/// The formulas Excel has in the rows of the data (cell, formula without `=`; `None`: none there).
fn excel(when: &str) -> Vec<(String, Option<String>)> {
    let text = std::fs::read_to_string(crate::shell::scenario::repo_root().join("test/fixtures/k0443/excel.tsv")).unwrap();
    let out: Vec<_> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [case, w, sheet, row, column, formula, _] = f[..] else { return None };
            let (row, column) = (row.parse::<u32>().unwrap(), column.parse::<u32>().unwrap());
            ((case, w, sheet) == ("header", when, "T") && (2..=10).contains(&row) && column > 2).then(|| {
                let formula = formula.strip_prefix('=').map(|f| f.replace("P!", &format!("{PRICE}!")).replace("'P:", &format!("'{PRICE}:")));
                (ibis_doc_model::cell_name(column - 1, row - 1), formula)
            })
        })
        .collect();
    assert_eq!(out.len(), 9 * 45);
    out
}

#[track_caller]
fn same(s: &mut Scenario, when: &str, what: &str) {
    let wrong: Vec<String> = excel(when)
        .into_iter()
        .filter_map(|(cell, want)| {
            // (The measurement read `Range.Formula`, which has no `@` of an implicit intersection.)
            let now = s.formula(&cell).map(|f| f.trim_start_matches('@').to_string());
            (now != want).then(|| format!("{cell}: {now:?}, Excel {want:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{what}: {} formulas differ\n{}", wrong.len(), wrong.join("\n"));
}

fn panel() {
    let mut s = Scenario::open("test/fixtures/k0443/k0443.xlsx");
    same(&mut s, "before", "setup");
    s.click_cell("A3");
    s.menu("xlsx.remove-duplicates");
    let (range, header) = s.with(|e, cx| {
        let p = e.wb().panels.dedupe.as_ref().expect("the panel");
        (p.range.read(cx).value().to_string(), p.header)
    });
    assert_eq!((range.as_str(), header), ("A1:AU10", true));
    dedupe_click(&mut s, "none");
    dedupe_click(&mut s, "column-A");
    dedupe_click(&mut s, "apply");
    dedupe_click(&mut s, "close");
    assert_eq!(s.value("A7"), CellValue::Text("f".into()), "three rows went");
    assert_eq!(s.value("A8"), CellValue::Empty);
    same(&mut s, "after", "removed");
    s.click_cell("A20");
    s.key("cmd-z");
    same(&mut s, "before", "undone");
    s.key("cmd-shift-z");
    same(&mut s, "after", "done again");
    let path = s.save_as("k0443-out.xlsx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    same(&mut s, "reopened", "opened again");
}
