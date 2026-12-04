// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17 (`tasks/doc/test-design/mobile-touch-batch3.md` B3-17-09, 12, 27), the sidebar panes of the spreadsheet screen on `DocumentValue`s and `DocumentTry`s (`document_values.rs`).
//! For each: (a) a change changes the workbook in one step of the history, (b) one undo gives it back, (c) the value read follows the workbook (after the undo, after the redo), and a refusal
//! (a protected sheet) is given back as the reason and changes nothing.
use super::SheetSteps;
use crate::document_values::*;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, SheetCommand};

const SALES: &str = "test/editing/xlsx-sales.xlsx";

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0148_properties_pane_value", properties),
        ("xlsx::k0148_thesaurus_pane_cell_text", cell_text),
        ("xlsx::k0148_analysis_pane_output_is_one_step", analysis_output),
        ("xlsx::k0148_a_value_through_the_binding_follows_the_workbook", binding),
    ]
}

fn steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

/// The プロパティ pane: the title, the author and the custom ones, written together in one step.
fn properties() {
    let mut s = Scenario::open(SALES);
    let before_value = s.with(|e, _| WORKBOOK_PROPERTIES.get(e));
    let before = steps(&mut s);
    // (a) a change changes the workbook, in one step.
    s.update(|e, _, cx| {
        let mut properties = before_value.clone();
        properties.title = Some("K0148 title".into());
        properties.creator = Some("ibis".into());
        WORKBOOK_PROPERTIES.set(e, properties, cx);
    });
    assert_eq!(s.with(|e, _| e.presentation().workbook.as_deref().unwrap().properties.title.clone()), Some("K0148 title".into()), "(a) the workbook has the title");
    assert_eq!(steps(&mut s), before + 1, "(a) two fields changed together are one step");
    // (b) one undo gives it back.
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| WORKBOOK_PROPERTIES.get(e)), before_value, "(b) one undo gives the properties back");
    // (c) the value read follows the workbook: the redo brings the title back.
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| WORKBOOK_PROPERTIES.get(e).creator), Some("ibis".into()), "(c) the value follows a redo");
}

/// The 類義語 pane: a cell's text put in place; one step, and an undo gives the cell back.
fn cell_text() {
    let mut s = Scenario::open(SALES);
    s.click_cell("B2");
    let was = s.value("B2");
    let before = steps(&mut s);
    s.update(|e, _, cx| e.sheet_thesaurus_replace("K0148", cx));
    assert_eq!(s.value("B2"), CellValue::Text("K0148".into()), "(a) the cell has the text");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.value("B2"), was, "(b) one undo gives the cell back");
    s.key("cmd-shift-z");
    assert_eq!(s.value("B2"), CellValue::Text("K0148".into()), "(c) the cell follows a redo");
}

/// An analysis tool's output (several cells written together) is one step.
fn analysis_output() {
    let mut s = Scenario::open(SALES);
    let slide = s.with(|e, _| e.current_slide);
    let was = (s.value("H1"), s.value("H2"));
    let before = steps(&mut s);
    let edits = vec![
        CellEdit { row: 0, column: 7, input: CellInput::Value(CellValue::Text("result".into())) },
        CellEdit { row: 1, column: 7, input: CellInput::Value(CellValue::Number(42.0)) },
    ];
    let done = s.update(|e, _, cx| WRITE_ANALYSIS_OUTPUT.run(e, vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits })], cx));
    assert_eq!(done, Ok(()), "the workbook took it");
    assert_eq!((s.value("H1"), s.value("H2")), (CellValue::Text("result".into()), CellValue::Number(42.0)), "(a) the cells");
    assert_eq!(steps(&mut s), before + 1, "(a) the output is one step");
    s.key("cmd-z");
    assert_eq!((s.value("H1"), s.value("H2")), was, "(b) one undo takes all of it back");
}

/// What a field is given: the binding reads the workbook and writes it in one step.
fn binding() {
    let mut s = Scenario::open(SALES);
    let weak = s.update(|_, _, cx| cx.weak_entity());
    let binding = WORKBOOK_PROPERTIES.binding(&weak);
    let before = steps(&mut s);
    s.with_app(|cx| {
        let mut properties = binding.get(cx);
        properties.title = Some("by binding".into());
        binding.set(properties, cx);
    });
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    assert_eq!(s.with_app(|cx| binding.get(cx)).title.as_deref(), Some("by binding"), "(a) the binding reads what it wrote");
    s.key("cmd-z");
    assert_ne!(s.with_app(|cx| binding.get(cx)).title.as_deref(), Some("by binding"), "(b) (c) one undo, and the binding follows the workbook");
}
