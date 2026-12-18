// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0227 T16 (tasks/doc/test-design/k0227-xlsx-anchor-zero-ext.md): a text box whose `a:xfrm` has an `ext` of 0 x 0 (the file of the report) is as large as its
//! anchor's box on the screen: a click on it selects it, and a move, the undo and the redo of it work. The file is written by
//! `crates/ibis-formats/tests/xlsx_anchor_extent.rs` (`test/editing/xlsx-anchor-zero-ext.xlsx`).
use crate::shell::scenario::Scenario;
use ibis_doc_model::ShapeKind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0227_t16_a_text_box_with_an_ext_of_zero_is_selected_moved_and_undone", t16)]
}

fn t16() {
    let mut s = Scenario::open("test/editing/xlsx-anchor-zero-ext.xlsx");
    let (index, frame) = s.with(|e, _| {
        let (index, shape) = e.slide().shapes.iter().enumerate().find(|(_, sh)| !matches!(sh.kind, ShapeKind::Sheet(_))).expect("the text box");
        (index, shape.frame)
    });
    assert!(frame.width > 0 && frame.height > 0, "the box of its anchor: {frame:?}");
    // A click on its middle selects it (the drawn frame is the box).
    s.select_shape(index);
    assert_eq!(s.with(|e, _| e.selected_ids().len()), 1, "selected");
    // Moved by an arrow key, undone, done again.
    let moved = |s: &mut Scenario| s.with(|e, _| e.slide().shapes[index].frame);
    let before = moved(&mut s);
    s.key("right");
    let after = moved(&mut s);
    assert!(after.x > before.x && after.width == before.width && after.height == before.height, "moved: {before:?} to {after:?}");
    s.key("cmd-z");
    assert_eq!(moved(&mut s), before, "undone");
    s.key("cmd-shift-z");
    assert_eq!(moved(&mut s), after, "done again");
}
