// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0417: a running total typed as `=SUM($A$1:$A1)` keeps its second corner without the `$`, so the cells it is filled or copied to have the totals so far, in the file too.
use super::*;

const TOTALS: [f64; 4] = [1.0, 3.0, 6.0, 10.0];

fn totals(s: &mut Scenario, column: &str, what: &str) {
    for (i, total) in TOTALS.into_iter().enumerate() {
        let cell = format!("{column}{}", i + 1);
        assert_eq!(s.formula(&cell), Some(format!("SUM($A$1:$A{})", i + 1)), "{what}: {cell}");
        assert_eq!(s.value(&cell), CellValue::Number(total), "{what}: {cell}");
    }
}

pub(super) fn typed_filled_copied_and_saved() {
    let mut s = super::new_sheet();
    crate::native_shape_clipboard::simulate_html(None);
    crate::native_shape_clipboard::simulate_embed_source(None);
    for i in 1..=4 {
        s.click_cell(&format!("A{i}"));
        s.enter(&i.to_string(), "enter");
    }
    for column in ["B", "C"] {
        s.click_cell(&format!("{column}1"));
        s.enter("=sum($a$1:$a1)", "enter");
        assert_eq!(s.formula(&format!("{column}1")).as_deref(), Some("SUM($A$1:$A1)"), "typed");
    }
    // Entered again as it is (F2 and Enter).
    s.click_cell("B1");
    s.key("f2");
    s.key("enter");
    // B by the fill handle, C by copy and paste.
    s.click_cell("B1");
    s.drag_fill("B1", "B4");
    totals(&mut s, "B", "filled");
    s.key("cmd-z");
    assert_eq!((s.formula("B1").as_deref(), s.formula("B2")), (Some("SUM($A$1:$A1)"), None), "undone");
    s.key("cmd-shift-z");
    totals(&mut s, "B", "done again");
    s.click_cell("C1");
    s.key("cmd-c");
    s.click_cell("C2");
    s.key("shift-down");
    s.key("shift-down");
    s.key("cmd-v");
    totals(&mut s, "C", "copied");
    let path = s.save_as("k0417-running-total.xlsx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    totals(&mut s, "B", "opened again");
    totals(&mut s, "C", "opened again");
}
