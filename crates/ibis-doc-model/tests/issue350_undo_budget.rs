// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350, the undo history (design: `tasks/doc/test-design/issue-350-undo.md`; the commander's decision of 2026-12-05): the history of a document is held to a fixed
//! number of bytes (64 MiB, undo and redo together), whatever the format; over it the oldest steps go first; a step that is over it alone is kept alone; the marks that callers keep
//! (`undo_len`) are step numbers that do not move when old steps go. These tests use the real budget (steps of 1 MB); the boundary and the marks at a small budget are in
//! `src/tests/undo_budget.rs`.

use ibis_doc_model::command::UNDO_HISTORY_BYTES;
use ibis_doc_model::geometry::EmuRect;
use ibis_doc_model::{Command, Document, Presentation, Shape, ShapeId, SlideId};

const MB: usize = 1 << 20;

fn doc_with_box() -> (Document, SlideId, ShapeId) {
    let mut doc = Document::new(Presentation::new());
    let slide = doc.presentation().slides[0].id;
    let shape = doc.ids().new_shape_id();
    doc.execute(vec![Command::InsertShape { slide, shapes: vec![(0, Shape::text_box(shape, EmuRect::new(0, 0, 100, 50), "start"))] }]).unwrap();
    (doc, slide, shape)
}

/// Step `n`: the box's text becomes `size` bytes that start with `S{n}:` (the inverse keeps the text before: a step of about `size` bytes).
fn big_step(doc: &mut Document, slide: SlideId, shape: ShapeId, n: usize, size: usize) {
    let head = format!("S{n}:");
    let text = head.clone() + &"x".repeat(size - head.len());
    doc.execute(vec![Command::SetText { slide, shape, text }]).unwrap();
}

fn text_head(doc: &Document, slide: SlideId, shape: ShapeId) -> String {
    let text = doc.presentation().slide(slide).unwrap().shape(shape).unwrap().text_body().map(|b| b.text()).unwrap_or_default();
    text.split(':').next().unwrap_or_default().to_string()
}

/// T10 (U3): steps of 1 MB to three times the budget: undo as far as it goes ends at the state before the oldest step kept (not at the start), the newest steps come back in order,
/// and the history is within the budget after every step.
#[test]
fn issue350_oldest_steps_go_first() {
    let (mut doc, slide, shape) = doc_with_box();
    let n = 3 * UNDO_HISTORY_BYTES / MB;
    for i in 1..=n {
        big_step(&mut doc, slide, shape, i, MB);
        assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES, "T10: within the budget after step {i}: {}", doc.history_bytes());
    }
    let mut k = 0;
    while doc.undo() {
        k += 1;
        assert_eq!(text_head(&doc, slide, shape), format!("S{}", n - k), "T10: undo {k} takes back step {}", n - k + 1);
    }
    assert!(k < n / 2 && k > 0, "T10: only the newest steps can be undone ({k} of {n})");
    assert_ne!(text_head(&doc, slide, shape), "start", "T10: the start is not reached: its steps went");
    // T11: redo all comes back to the last state.
    for _ in 0..k {
        assert!(doc.redo());
    }
    assert_eq!(text_head(&doc, slide, shape), format!("S{n}"), "T11: redo all is the last state");
    assert!(!doc.redo());
}

/// T08, T09 (U2): small steps are not counted away: many edits of one text, together under half the budget, all undo and redo, and no number of steps
/// limits them. How many fit under half the budget is measured from the first edit's step (a step of a short text is counted as the text body it puts
/// back: about 6.7 KB in 2026-12, 4.4 KB when the test was written, as the model's text gains fields), so the test does not fail when a step grows; at
/// least 1 000 steps are made, up to 5 000.
#[test]
fn issue350_small_steps_are_not_counted_away() {
    let (mut doc, slide, shape) = doc_with_box();
    let before = doc.history_bytes();
    doc.execute(vec![Command::SetText { slide, shape, text: "S1:".into() }]).unwrap();
    let step = (doc.history_bytes() - before).max(1);
    // A tenth over the first step for the longer texts after it ("S4999:" puts back "S4998:").
    let n = (UNDO_HISTORY_BYTES / 2 / (step + step / 10)).min(5_000);
    assert!(n >= 1_000, "T08: a step of a short text is {step} bytes: fewer than 1 000 fit under half the budget");
    for i in 2..=n {
        doc.execute(vec![Command::SetText { slide, shape, text: format!("S{i}:") }]).unwrap();
    }
    let mut k = 0;
    while doc.undo() {
        k += 1;
    }
    assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES / 2, "T08: {} bytes for {k} steps ({step} a step)", doc.history_bytes());
    assert_eq!(k, n + 1, "T08: every step (the insert and {n} edits) undoes");
    for _ in 0..k {
        assert!(doc.redo());
    }
    assert_eq!(text_head(&doc, slide, shape), format!("S{n}"));
}

/// T24 (U6): saved, then steps over three times the budget: undo as far as it goes does not reach the saved state, and the document is unsaved there.
#[test]
fn issue350_clean_mark_lost_when_evicted() {
    let (mut doc, slide, shape) = doc_with_box();
    doc.mark_clean();
    let n = 3 * UNDO_HISTORY_BYTES / MB;
    for i in 1..=n {
        big_step(&mut doc, slide, shape, i, MB);
    }
    while doc.undo() {
        assert!(doc.is_dirty(), "T24: never clean on the way back");
    }
    assert!(doc.is_dirty(), "T24: the saved state is gone: unsaved");
}

/// T25 (U6): saved after some steps; old steps go but the saved state is still in the history: undoing to it is clean, and the marks follow the steps that went.
#[test]
fn issue350_clean_mark_shifts_with_eviction() {
    let (mut doc, slide, shape) = doc_with_box();
    let half = UNDO_HISTORY_BYTES / MB / 2;
    for i in 1..=half {
        big_step(&mut doc, slide, shape, i, MB);
    }
    doc.mark_clean();
    let saved = doc.undo_len();
    // Old steps go (the history is over the budget), the saved state stays reachable (fewer steps since than the budget holds).
    for i in half + 1..=half + half + 4 {
        big_step(&mut doc, slide, shape, i, MB);
    }
    while doc.undo_len() > saved {
        assert!(doc.is_dirty());
        assert!(doc.undo(), "T25: the saved state is within reach");
    }
    assert!(!doc.is_dirty(), "T25: back at the saved state: clean");
    assert_eq!(text_head(&doc, slide, shape), format!("S{half}"));
}

/// T37, T38 (U9): one step over the budget alone (setting a text back from one larger than the budget: the step keeps the large text): it is kept alone (the steps before it go),
/// one undo takes it back, and the steps after it let it go.
#[test]
fn issue350_huge_step_kept_alone() {
    let (mut doc, slide, shape) = doc_with_box();
    for i in 1..=3 {
        big_step(&mut doc, slide, shape, i, MB);
    }
    big_step(&mut doc, slide, shape, 4, UNDO_HISTORY_BYTES + MB);
    let dropped = doc.history_dropped();
    let steps = doc.undo_steps();
    // Step 5 puts back the text of step 4: a step over the budget alone.
    big_step(&mut doc, slide, shape, 5, MB);
    assert_eq!(text_head(&doc, slide, shape), "S5");
    assert_eq!(doc.undo_steps(), 1, "T37: only the huge step is kept (of {})", steps + 1);
    assert_eq!(doc.history_dropped(), dropped + steps as u64, "T37: the steps that went are told");
    assert!(doc.undo(), "T38: the huge step undoes");
    assert_eq!(text_head(&doc, slide, shape), "S4", "T38: back to before it");
    assert_eq!(doc.presentation().slide(slide).unwrap().shape(shape).unwrap().text_body().unwrap().text().len(), UNDO_HISTORY_BYTES + MB, "T37: the document is whole");
    assert!(!doc.can_undo(), "T37: the steps before it went (undoing them would not fit the document)");
    assert!(doc.redo());
    big_step(&mut doc, slide, shape, 6, MB);
    assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES, "T38: the next step lets the huge one go");
    assert!(doc.undo());
    assert_eq!(text_head(&doc, slide, shape), "S5");
    assert!(!doc.can_undo(), "T38: the huge step went");
}

/// T20 (U5): undo and redo together are within the budget: everything undone (moved to the redo list) is still counted, and it stays within.
#[test]
fn issue350_undo_plus_redo_within_budget() {
    let (mut doc, slide, shape) = doc_with_box();
    let n = UNDO_HISTORY_BYTES / MB - 8;
    for i in 1..=n {
        big_step(&mut doc, slide, shape, i, MB);
    }
    while doc.undo() {
        assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES, "T20: undo + redo within the budget");
    }
    while doc.redo() {
        assert!(doc.history_bytes() <= UNDO_HISTORY_BYTES, "T20: within the budget on the way forward");
    }
    // T21: back and forth does not grow it.
    let at = doc.history_bytes();
    for _ in 0..50 {
        doc.undo();
        doc.redo();
    }
    assert!(doc.history_bytes() <= at + MB, "T21: undo and redo back and forth does not grow the history");
}

/// A picture of 20 MB (put in the presentation's pictures and on the slide) and an embedded font of 20 MB replaced (the step keeps the font before): the steps before them are
/// kept. A byte array is counted by its length, not by its `Debug` text (which made a picture alone a step over the budget and let all the history go).
#[test]
fn issue350_a_picture_of_20_mb_keeps_the_steps_before_it() {
    let (mut doc, slide, shape) = doc_with_box();
    for i in 1..=5 {
        big_step(&mut doc, slide, shape, i, MB);
    }
    let steps = doc.undo_steps();
    let media = doc.ids().add_media(ibis_doc_model::MediaFormat::Png, vec![7u8; 20 * MB]);
    let id = doc.ids().new_shape_id();
    let picture = Shape::new(id, EmuRect::new(0, 0, 100, 100), ibis_doc_model::ShapeKind::Picture(ibis_doc_model::Picture::new(media)));
    doc.execute(vec![Command::InsertShape { slide, shapes: vec![(1, picture)] }]).unwrap();
    for n in 0..2u8 {
        let font = ibis_doc_model::EmbeddedFont { typeface: format!("F{n}"), bold: false, italic: false, data: std::sync::Arc::from(vec![n; 20 * MB]) };
        doc.execute(vec![Command::SetEmbeddedFonts { fonts: vec![font] }]).unwrap();
    }
    assert_eq!(doc.undo_steps(), steps + 3, "the steps before the picture and the fonts are kept");
    assert!(doc.history_bytes() < 30 * MB, "the font of 20 MB is counted as about 20 MB: {}", doc.history_bytes());
    assert!(doc.history_bytes() > 20 * MB, "and not less: {}", doc.history_bytes());
    for _ in 0..3 {
        assert!(doc.undo());
    }
    assert_eq!(text_head(&doc, slide, shape), "S5", "the steps before them still undo");
}
