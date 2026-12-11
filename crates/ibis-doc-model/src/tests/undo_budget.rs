// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350, the undo history at a small budget (`TEST_HISTORY_BUDGET`, this crate's tests only): the boundary, amended and merged steps, and the marks callers keep
//! (`undo_len`) when old steps go. Design: `tasks/doc/test-design/issue-350-undo.md`.

use super::*;
use crate::geometry::EmuRect;

/// A document with a text box, and the budget of this thread's history set to `budget` (put back when the guard goes).
struct Budget;

impl Budget {
    fn set(budget: usize) -> Self {
        TEST_HISTORY_BUDGET.with(|b| b.set(Some(budget)));
        Budget
    }
}

impl Drop for Budget {
    fn drop(&mut self) {
        TEST_HISTORY_BUDGET.with(|b| b.set(None));
    }
}

fn doc_with_box() -> (Document, SlideId, ShapeId) {
    let mut doc = Document::new(Presentation::new());
    let slide = doc.presentation().slides[0].id;
    let shape = doc.ids().new_shape_id();
    doc.execute(vec![Command::InsertShape { slide, shapes: vec![(0, Shape::text_box(shape, EmuRect::new(0, 0, 100, 50), "start"))] }]).unwrap();
    (doc, slide, shape)
}

fn set_text(doc: &mut Document, slide: SlideId, shape: ShapeId, text: &str) {
    doc.execute(vec![Command::SetText { slide, shape, text: text.into() }]).unwrap();
}

fn text(doc: &Document, slide: SlideId, shape: ShapeId) -> String {
    doc.presentation().slide(slide).unwrap().shape(shape).unwrap().text_body().map(|b| b.text()).unwrap_or_default()
}

/// T12 (U3): steps of the same size: a history of exactly the budget keeps them all; one byte less lets exactly the oldest go (not all of them).
#[test]
fn issue350_budget_boundary() {
    let texts: Vec<String> = (0..4).map(|i| format!("T{i}{}", "x".repeat(1000))).collect();
    // The steps' sizes, as the history counts them without a budget: the insert, then each text set from the one before.
    let (mut probe, slide, shape) = doc_with_box();
    let mut sizes = vec![probe.history_bytes()];
    for t in &texts {
        let before = probe.history_bytes();
        set_text(&mut probe, slide, shape, t);
        sizes.push(probe.history_bytes() - before);
    }
    let total: usize = sizes.iter().sum();
    for (budget, kept) in [(total, 5), (total - 1, 4), (total + 1, 5)] {
        let _budget = Budget::set(budget);
        let (mut doc, slide, shape) = doc_with_box();
        for t in &texts {
            set_text(&mut doc, slide, shape, t);
        }
        assert_eq!(doc.undo_steps(), kept, "T12: budget {budget} of a history of {total} keeps {kept} steps");
        assert!(doc.history_bytes() <= budget);
        assert_eq!(doc.undo_len(), 5, "U7: the step number does not move when old steps go");
    }
}

/// T13 (U3): a step that is amended past the budget stays; the older steps go.
#[test]
fn issue350_amend_last_over_budget() {
    let _budget = Budget::set(20_000);
    let (mut doc, slide, shape) = doc_with_box();
    for i in 0..5 {
        set_text(&mut doc, slide, shape, &format!("{i}{}", "y".repeat(2000)));
    }
    let id = doc.ids().new_shape_id();
    doc.execute(vec![Command::InsertShape { slide, shapes: vec![(1, Shape::text_box(id, EmuRect::new(0, 0, 10, 10), ""))] }]).unwrap();
    for i in 0..8 {
        doc.amend_last(vec![Command::SetText { slide, shape: id, text: format!("{i}{}", "z".repeat(3000)) }]).unwrap();
        assert!(doc.history_bytes() <= 20_000 || doc.undo_steps() == 1, "T13: within the budget");
    }
    assert!(doc.undo(), "T13: the amended step is kept");
    assert!(doc.presentation().slide(slide).unwrap().shape(id).is_none(), "T13: one undo takes back the box and all typed into it");
}

/// T14 (U3) and T26 (U7): steps merged since a mark are counted as one; old steps that went meanwhile do not move the mark, and no step from before the mark is merged.
#[test]
fn issue350_merge_since_mark_survives_eviction() {
    let _budget = Budget::set(30_000);
    let (mut doc, slide, shape) = doc_with_box();
    set_text(&mut doc, slide, shape, "before the answer");
    let mark = doc.undo_len();
    // The answer: steps that make old ones go.
    for i in 0..20 {
        set_text(&mut doc, slide, shape, &format!("answer {i} {}", "w".repeat(2000)));
    }
    assert!(doc.undo_len() - doc.undo_steps() > 0, "old steps went");
    doc.merge_undo_since(mark);
    assert!(doc.history_bytes() <= 30_000 || doc.undo_steps() == 1, "T14: the merged step is counted");
    assert!(doc.undo(), "T26: the answer undoes at once");
    let back = text(&doc, slide, shape);
    assert!(!back.starts_with("answer 19"), "T26: the merged step took back the answer's steps that were kept");
    assert_ne!(back, "start", "T26: no step from before the mark was merged");
}

/// T25, T27 (U6, U7): at a full history (each new step lets one go: the number of steps stays) the step number still grows, so a mark taken before an edit is not the mark after it.
#[test]
fn issue350_marks_when_history_is_full() {
    let _budget = Budget::set(12_000);
    let (mut doc, slide, shape) = doc_with_box();
    for i in 0..30 {
        set_text(&mut doc, slide, shape, &format!("{i}{}", "v".repeat(1500)));
    }
    let steps = doc.undo_steps();
    let mark = doc.undo_len();
    set_text(&mut doc, slide, shape, &format!("next{}", "v".repeat(1500)));
    assert_eq!(doc.undo_steps(), steps, "the history is full: one in, one out");
    assert_eq!(doc.undo_len(), mark + 1, "T27: the mark moves on");
    // The saved state at a full history: one step later it is unsaved, one undo back it is clean.
    doc.mark_clean();
    set_text(&mut doc, slide, shape, &format!("after{}", "v".repeat(1500)));
    assert!(doc.is_dirty());
    assert!(doc.undo());
    assert!(!doc.is_dirty(), "T25: the saved state is found by its step number after old steps went");
}

/// T28 (U7): a gesture whose own steps are over the budget: the steps before it go, its own do not, and rolling it back puts the document as it was before it.
#[test]
fn issue350_gesture_survives_eviction() {
    let _budget = Budget::set(15_000);
    let (mut doc, slide, shape) = doc_with_box();
    for i in 0..4 {
        set_text(&mut doc, slide, shape, &format!("{i}{}", "u".repeat(2000)));
    }
    let before = text(&doc, slide, shape);
    let mark = doc.begin_gesture();
    for i in 0..10 {
        set_text(&mut doc, slide, shape, &format!("gesture {i}{}", "u".repeat(2000)));
    }
    assert!(doc.rollback_gesture(mark), "T28: the gesture is still open");
    assert_eq!(text(&doc, slide, shape), before, "T28: the document is as before the gesture");
    assert!(doc.history_bytes() <= 15_000, "T28: within the budget once the gesture ended");
    // Committed instead: one step.
    let mark = doc.begin_gesture();
    for i in 0..10 {
        set_text(&mut doc, slide, shape, &format!("gesture {i}{}", "u".repeat(2000)));
    }
    doc.commit_gesture(mark);
    assert!(doc.undo());
    assert_eq!(text(&doc, slide, shape), before, "T28: a committed gesture is one step");
}

/// T17 (U4): near-empty steps by the hundred thousand: each is counted with its own size, so the history stops at the budget, not at a number of steps.
#[test]
fn issue350_per_step_overhead_is_counted() {
    let _budget = Budget::set(1 << 20);
    let (mut doc, slide, shape) = doc_with_box();
    for i in 0..100_000 {
        set_text(&mut doc, slide, shape, if i % 2 == 0 { "a" } else { "b" });
    }
    assert!(doc.history_bytes() <= 1 << 20);
    let per_step = std::mem::size_of::<Step>() + std::mem::size_of::<Command>();
    assert!(doc.undo_steps() <= (1 << 20) / per_step, "T17: at most the budget over a step's own size ({} steps)", doc.undo_steps());
    assert!(doc.undo_steps() > 100, "U2: small steps are many ({} steps of {per_step} bytes and more)", doc.undo_steps());
}

/// T09 (U2): no number of steps is a limit: with a budget that holds them, 100, 1 000, 10 000 and 50 000 steps (frames moved) all undo and redo.
#[test]
fn issue350_no_step_count_limit() {
    let _budget = Budget::set(usize::MAX / 2);
    for n in [100usize, 1_000, 10_000, 50_000] {
        let (mut doc, slide, shape) = doc_with_box();
        for i in 0..n {
            doc.execute(vec![Command::SetFrame { slide, frames: vec![(shape, EmuRect::new(i as i64, 0, 100, 50))], with_attached: true }]).unwrap();
        }
        assert_eq!(doc.undo_steps(), n + 1, "T09: {n} steps and the insert are all kept");
        let mut k = 0;
        while doc.undo() {
            k += 1;
        }
        assert_eq!(k, n + 1, "T09: all of them undo");
        while doc.redo() {}
        assert_eq!(doc.presentation().slide(slide).unwrap().shape(shape).unwrap().frame.x, n as i64 - 1, "T09: and redo");
    }
}

/// 12-07: a sheet's cells, which every edit of a sheet keeps whole (`RestoreAll`), count themselves by their heap and are remembered by their content (the `Debug` text of
/// 840 000 cells took seconds per edit: a filter 3 to 12 s, `issue37_49`), still not under the heap the cells hold; a change of a cell counts them again.
#[test]
fn a_sheets_cells_are_counted_by_their_heap_and_remembered() {
    use crate::sheet::{CellKind, CellValue, Cells, Sheet, SheetCell};
    let cell = |i: u32, text: &str| SheetCell { row: i / 20, column: i % 20, value: CellValue::Text(text.into()), text: text.into(), kind: CellKind::Text, formula: None, style: 0, phonetic: None, runs: None };
    let n = 100_000;
    let text = "a cell's text";
    let sheet = Sheet { cells: Cells::from((0..n).map(|i| cell(i, text)).collect::<Vec<_>>()), ..Default::default() };
    let step = |sheet: &Sheet| vec![Command::Sheet(crate::sheet_command::SheetCommand::InsertSheetFrom { index: 0, name: "S".into(), sheet: SlideId(1), shape: ShapeId(1), content: std::sync::Arc::new(sheet.clone()) })];
    let bytes = step_bytes(&step(&sheet));
    assert_eq!(step_bytes(&step(&sheet)), bytes, "the same cells count the same");
    let heap = n as usize * (std::mem::size_of::<SheetCell>() + 2 * text.len());
    assert!(bytes >= heap, "not under the cells' heap: {bytes} < {heap}");
    assert!(bytes < 4 * heap, "nor four times over: {bytes} / {heap}");
    // A change of a cell is counted anew.
    let mut changed = sheet.clone();
    changed.cells[0].text = "a much longer text than the cell had before".into();
    assert!(step_bytes(&step(&changed)) > bytes, "the changed cells are counted again");
    // Not while a step is counted, the cells write themselves as derived.
    let small = Cells::from(vec![cell(0, "x")]);
    assert!(format!("{small:?}").starts_with("Cells([SheetCell {"), "{small:?}");
}

/// 12-07: a step that keeps the whole document (`RestoreAll`) counts each sheet once while it stays the same (`sheet_bytes`): the same count again, the sheet
/// counted with its cells, and a changed sheet counted anew.
#[test]
fn a_kept_documents_sheets_are_counted_once_while_the_same() {
    use crate::sheet::{CellKind, CellValue, Cells, Sheet, SheetCell};
    let cell = |i: u32| SheetCell { row: i, column: 0, value: CellValue::Number(f64::from(i)), text: i.to_string(), kind: CellKind::Number, formula: None, style: 0, phonetic: None, runs: None };
    let mut presentation = Presentation::new();
    let sheet = std::sync::Arc::new(Sheet { cells: Cells::from((0..1000).map(cell).collect::<Vec<_>>()), ..Default::default() });
    presentation.slides[0].shapes.push(Shape { kind: ShapeKind::Sheet(sheet.clone()), ..Shape::text_box(ShapeId(7), EmuRect::new(0, 0, 100, 50), "") });
    let kept = |p: &Presentation| vec![Command::Sheet(crate::sheet_command::SheetCommand::RestoreAll { slides: p.slides.clone(), workbook: p.workbook.clone() })];
    let bytes = step_bytes(&kept(&presentation));
    assert_eq!(step_bytes(&kept(&presentation)), bytes, "the same sheets count the same");
    let without = step_bytes(&kept(&Presentation::new()));
    let cells = 1000 * std::mem::size_of::<SheetCell>();
    assert!(bytes > without + cells, "the sheet and its cells are counted: {bytes} / {without} and {cells}");
    let ShapeKind::Sheet(s) = &mut presentation.slides[0].shapes.last_mut().unwrap().kind else { unreachable!() };
    std::sync::Arc::make_mut(s).styles.extend((0..200).map(|_| Default::default()));
    assert!(step_bytes(&kept(&presentation)) > bytes, "a changed sheet is counted again");
}

/// 12-07: a step that keeps the whole document inside a batch is counted as the same step outside it (its sheets remembered, `command_bytes`), and a sheet's lists of
/// numbers per row (a million rows) count by their length, not under it.
#[test]
fn a_kept_document_in_a_batch_and_a_sheets_rows_are_counted_without_writing_them_out() {
    use crate::sheet::Sheet;
    let rows = 1 << 20;
    let mut presentation = Presentation::new();
    let sheet = std::sync::Arc::new(Sheet { rows: vec![190_500; rows], ..Default::default() });
    presentation.slides[0].shapes.push(Shape { kind: ShapeKind::Sheet(sheet), ..Shape::text_box(ShapeId(7), EmuRect::new(0, 0, 100, 50), "") });
    let kept = Command::Sheet(crate::sheet_command::SheetCommand::RestoreAll { slides: presentation.slides.clone(), workbook: presentation.workbook.clone() });
    let alone = step_bytes(std::slice::from_ref(&kept));
    assert!(alone >= rows * std::mem::size_of::<crate::Emu>(), "the rows are counted: {alone}");
    let batched = step_bytes(&[Command::Batch(vec![kept])]);
    // Not twice: within a thousandth (the batch's own few bytes and the sheet's small parts counted again).
    assert!(batched >= alone && batched < alone + alone / 1000, "a batch counts what it holds as itself: {batched} / {alone}");
}
