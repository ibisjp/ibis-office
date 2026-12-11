// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #284: the drop-down of a list given by a formula, as Excel shows it (tasks/doc/requests/2026-11-28-284-array-list-excel-result.md): a formula that
//! gives a reference (TAKE, OFFSET, INDEX, a range) opens with the blank cells as blank items where they are; one that gives an array of values (SORT,
//! UNIQUE, FILTER, CHOOSECOLS) has the arrow but does not open. What the cell may hold is not changed by this.
use super::SheetSteps;
use crate::ext::*;
use ibis_doc_model::CellValue;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::issue284_a1_a_list_from_array_functions_does_not_open", a1)]
}

fn set_list(s: &mut crate::shell::scenario::Scenario, cell: &str, source: &str) {
    s.click_cell(cell);
    let source = source.to_string();
    s.update(move |e, window, cx| {
        e.open_validation_panel(window, cx);
        if let Some(p) = e.wb_mut().validation.as_mut() {
            p.kind = "list";
            p.items.update(cx, |i, cx| i.set_value(source.clone(), window, cx));
        }
        e.apply_validation_panel(Some(window), cx);
    });
}

fn a1() {
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    for (cell, v) in [("D1", "a"), ("D3", "c"), ("D4", "d")] {
        s.click_cell(cell);
        s.enter(v, "enter");
    }
    // D2 stays empty. The references open, the blank cell is an item in its place.
    for (i, formula) in ["TAKE($D$1:$D$4,4)", "OFFSET($D$1,0,0,4,1)", "INDEX($D$1:$D$4,0,1)", "$D$1:$D$4"].into_iter().enumerate() {
        let cell = format!("F{}", i + 1);
        set_list(&mut s, &cell, &format!("={formula}"));
        let items = s.with(|e, _| e.current_rule().map(|r| e.validation_dropdown_items_in_book(&r)));
        assert_eq!(items, Some(["a", "", "c", "d"].map(String::from).to_vec()), "{formula}");
    }
    // The arrays of values do not open, but the cell's own check still reads the list.
    for (i, formula) in ["SORT($D$1:$D$4)", "UNIQUE($D$1:$D$4)", "FILTER($D$1:$D$4,$D$1:$D$4<>\"\")", "CHOOSECOLS($D$1:$D$4,1)"].into_iter().enumerate() {
        let cell = format!("G{}", i + 1);
        set_list(&mut s, &cell, &format!("={formula}"));
        let (shown, held) = s.with(|e, _| {
            let rule = e.current_rule().unwrap();
            (e.validation_dropdown_items_in_book(&rule), e.validation_list_items_in_book(&rule))
        });
        assert!(shown.is_empty(), "{formula}: does not open");
        assert!(held.contains(&"c".to_string()), "{formula}: the check still reads the list");
    }
    let _ = CellValue::Empty;
}
