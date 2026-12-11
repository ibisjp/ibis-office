// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #395: a function named with `@` in parentheses, called (`=(@SUM)(1,2)`), typed into a cell of the sheet screen (T8) and
//! calculated again when what it refers to changes (T9) (tasks/doc/test-design/issue-395-at-function-call.md).
use crate::ext::*;
use super::SheetSteps;
use ibis_doc_model::CellValue;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue395_t8_typing_at_function_call_in_a_cell", typing_at_function_call_in_a_cell),
        ("xlsx::issue395_t9_called_function_recalculates", called_function_recalculates),
    ]
}

fn typing_at_function_call_in_a_cell() {
    let mut s = super::new_sheet();
    s.click_cell("C1");
    s.enter("=(@sum)(1,2)", "enter");
    assert_eq!(s.value("C1"), CellValue::Number(3.0));
    assert_eq!(s.shown("C1"), "3");
    assert_eq!(s.formula("C1").as_deref(), Some("(@SUM)(1,2)"), "the function's name in upper case, the @ and the parentheses kept");
    // The formula bar (the cell being edited) shows it as Excel does.
    s.click_cell("C1");
    s.key("f2");
    assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())).as_deref(), Some("=(@SUM)(1,2)"));
    s.key("escape");
    s.key("cmd-z");
    assert_eq!(s.formula("C1"), None);
    assert_eq!(s.value("C1"), CellValue::Empty);
    s.key("cmd-shift-z");
    assert_eq!(s.formula("C1").as_deref(), Some("(@SUM)(1,2)"));
    assert_eq!(s.value("C1"), CellValue::Number(3.0));
}

fn called_function_recalculates() {
    let mut s = super::new_sheet();
    for (cell, n) in [("A1", "1"), ("A2", "2"), ("A3", "3")] {
        s.click_cell(cell);
        s.enter(n, "enter");
    }
    s.click_cell("C1");
    s.enter("=(@SUM)(A1:A3)", "enter");
    assert_eq!(s.value("C1"), CellValue::Number(6.0));
    s.click_cell("A1");
    s.enter("10", "enter");
    assert_eq!(s.value("C1"), CellValue::Number(15.0), "A1 changed: calculated again");
}
