// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Sheet paste placement, including repeated clipboard operations (K0232):
//! - If shapes copied/cut on this sheet are pasted while the active cell is unchanged, the first paste's
//!   top-left goes to the source bounding box's bottom-right corner, and each consecutive paste's top-left
//!   goes to the previous paste's bottom-right corner.
//! - If the active cell or sheet changed (or the shapes came from another window / external clipboard),
//!   the first paste's top-left goes to the active cell's top-left, and each consecutive paste shifts by
//!   `PASTE_OFFSET`.
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use ibis_doc_model::{EmuRect, Shape, SlideId};

const COPY_SEQ_KEY: &str = "clipboard.sheet-copy-seq";
const COPY_ORIGIN_KEY: &str = "clipboard.sheet-copy-origin";
const LAST_PASTE_KEY: &str = "clipboard.sheet-placement";

/// Where a sheet's shapes were copied or cut from, recorded once per copy/cut so paste placement
/// can tell unchanged-cell pastes (and re-copies of the same shape) from cell moves or external pastes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SheetCopyOrigin {
    pub(crate) stamp: u64,
    pub(crate) copy_seq: u64,
    pub(crate) slide: SlideId,
    pub(crate) cell: Option<(u32, u32)>,
    pub(crate) bounds: EmuRect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LastPaste {
    stamp: u64,
    copy_seq: Option<u64>,
    slide: SlideId,
    cell: Option<(u32, u32)>,
    undo_after: usize,
    same_cell_mode: bool,
    last_bounds: EmuRect,
}

/// Choose the top-left origin `(x, y)` (in EMU) and whether this paste belongs to an unchanged-cell chain.
fn next_paste_origin(
    copy_origin: Option<&SheetCopyOrigin>,
    previous: Option<&LastPaste>,
    slide: SlideId,
    cell: Option<(u32, u32)>,
    stamp: u64,
    undo_len: usize,
    fallback_origin: impl FnOnce() -> (i64, i64),
) -> ((i64, i64), bool, Option<u64>) {
    let matching_copy = copy_origin.filter(|o| o.stamp == stamp);
    let active_seq = matching_copy.map(|o| o.copy_seq);
    let same_cell_as_copy = matching_copy.is_some_and(|o| cell.is_some() && o.slide == slide && o.cell == cell);
    let active_chain = previous.filter(|p| {
        p.stamp == stamp
            && p.copy_seq == active_seq
            && p.slide == slide
            && p.cell == cell
            && p.undo_after == undo_len
    });
    if let Some(last) = active_chain {
        let origin = if last.same_cell_mode {
            (
                last.last_bounds.x.saturating_add(last.last_bounds.width),
                last.last_bounds.y.saturating_add(last.last_bounds.height),
            )
        } else {
            (
                last.last_bounds.x.saturating_add(crate::shell::shape_items::PASTE_OFFSET),
                last.last_bounds.y.saturating_add(crate::shell::shape_items::PASTE_OFFSET),
            )
        };
        (origin, last.same_cell_mode, active_seq)
    } else if same_cell_as_copy
        && let Some(origin_copy) = matching_copy
    {
        let origin = (
            origin_copy.bounds.x.saturating_add(origin_copy.bounds.width),
            origin_copy.bounds.y.saturating_add(origin_copy.bounds.height),
        );
        (origin, true, active_seq)
    } else {
        (fallback_origin(), false, active_seq)
    }
}

#[ibis_office_macros::editor_ext(PastePlacement)]
impl BaseEditor {
    /// Record the sheet, active cell, bounding box, and sequence number of shapes copied or cut on this sheet.
    pub(crate) fn note_sheet_shape_copy(&mut self, shapes: &[Shape], stamp: u64) {
        let Some(bounds) = ibis_formats::shape_clipboard::drawing_bounds(shapes) else {
            return;
        };
        let copy_seq = self.document_memory.get::<u64>(COPY_SEQ_KEY).unwrap_or(0).wrapping_add(1);
        self.document_memory.set(COPY_SEQ_KEY, copy_seq);
        self.document_memory.set(
            COPY_ORIGIN_KEY,
            Some(SheetCopyOrigin {
                stamp,
                copy_seq,
                slide: self.current_slide,
                cell: self.current_cell(),
                bounds,
            }),
        );
    }

    /// Clear any recorded sheet shape copy origin (called when cells are copied onto the clipboard).
    pub(crate) fn clear_sheet_shape_copy(&mut self) {
        self.document_memory.set::<Option<SheetCopyOrigin>>(COPY_ORIGIN_KEY, None);
    }

    pub(crate) fn position_sheet_paste(&mut self, shapes: &mut [Shape], stamp: u64) {
        let Some(bounds) = ibis_formats::shape_clipboard::drawing_bounds(shapes) else {
            return;
        };
        let cell = self.current_cell();
        let slide = self.current_slide;
        let copy_origin = self
            .document_memory
            .get::<Option<SheetCopyOrigin>>(COPY_ORIGIN_KEY)
            .flatten();
        let previous = self.document_memory.get::<LastPaste>(LAST_PASTE_KEY);
        let undo_len = self.document.undo_len();
        let (origin, same_cell_mode, copy_seq) = next_paste_origin(
            copy_origin.as_ref(),
            previous.as_ref(),
            slide,
            cell,
            stamp,
            undo_len,
            || {
                if cell.is_some() {
                    self.sheet_insertion_origin()
                } else if let Some((view, layout)) = self.workspace_bounds.zip(self.slide_layout()) {
                    let center = layout.to_emu(view.center());
                    (
                        center.x.saturating_sub(bounds.width / 2),
                        center.y.saturating_sub(bounds.height / 2),
                    )
                } else {
                    (0, 0)
                }
            },
        );
        let dx = origin.0.saturating_sub(bounds.x);
        let dy = origin.1.saturating_sub(bounds.y);
        for shape in shapes.iter_mut() {
            shape.frame.x = shape.frame.x.saturating_add(dx);
            shape.frame.y = shape.frame.y.saturating_add(dy);
        }
        let last_bounds = ibis_formats::shape_clipboard::drawing_bounds(shapes)
            .unwrap_or_else(|| EmuRect::new(origin.0, origin.1, bounds.width, bounds.height));
        self.document_memory.set(
            LAST_PASTE_KEY,
            LastPaste {
                stamp,
                copy_seq,
                slide,
                cell,
                undo_after: undo_len.saturating_add(1),
                same_cell_mode,
                last_bounds,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFSET: i64 = crate::shell::shape_items::PASTE_OFFSET;

    #[test]
    fn same_cell_first_and_consecutive_pastes_step_by_bottom_right() {
        let slide = SlideId(1);
        let cell = Some((0, 0));
        let src = EmuRect::new(500_000, 300_000, 1_000_000, 600_000);
        let copy = SheetCopyOrigin { stamp: 42, copy_seq: 1, slide, cell, bounds: src };

        // First paste (R1): top-left at source bottom-right.
        let (o1, same1, seq1) = next_paste_origin(Some(&copy), None, slide, cell, 42, 10, || (0, 0));
        assert_eq!(o1, (1_500_000, 900_000));
        assert!(same1);
        assert_eq!(seq1, Some(1));

        // Second paste (R2): top-left at previous paste bottom-right.
        let last1 = LastPaste {
            stamp: 42,
            copy_seq: seq1,
            slide,
            cell,
            undo_after: 11,
            same_cell_mode: same1,
            last_bounds: EmuRect::new(o1.0, o1.1, src.width, src.height),
        };
        let (o2, same2, seq2) = next_paste_origin(Some(&copy), Some(&last1), slide, cell, 42, 11, || (0, 0));
        assert_eq!(o2, (2_500_000, 1_500_000));
        assert!(same2);
        assert_eq!(seq2, Some(1));
    }

    #[test]
    fn moved_cell_and_different_sheet_use_fallback_then_paste_offset() {
        let slide1 = SlideId(1);
        let slide2 = SlideId(2);
        let copy = SheetCopyOrigin {
            stamp: 42,
            copy_seq: 1,
            slide: slide1,
            cell: Some((0, 0)),
            bounds: EmuRect::new(500_000, 300_000, 1_000_000, 600_000),
        };

        // Moved cell G8 (R3)
        let g8 = (4_000_000, 2_000_000);
        let (o1, same1, seq1) = next_paste_origin(Some(&copy), None, slide1, Some((6, 7)), 42, 10, || g8);
        assert_eq!(o1, g8);
        assert!(!same1);

        // Consecutive paste at G8 (R4)
        let last1 = LastPaste {
            stamp: 42,
            copy_seq: seq1,
            slide: slide1,
            cell: Some((6, 7)),
            undo_after: 11,
            same_cell_mode: same1,
            last_bounds: EmuRect::new(o1.0, o1.1, 1_000_000, 600_000),
        };
        let (o2, same2, _) = next_paste_origin(Some(&copy), Some(&last1), slide1, Some((6, 7)), 42, 11, || g8);
        assert_eq!(o2, (g8.0 + OFFSET, g8.1 + OFFSET));
        assert!(!same2);

        // Different sheet with same cell A1 -> fallback (R3)
        let (os, same_s, _) = next_paste_origin(Some(&copy), None, slide2, Some((0, 0)), 42, 10, || (100, 200));
        assert_eq!(os, (100, 200));
        assert!(!same_s);
    }

    #[test]
    fn recopy_same_shape_breaks_chain_via_copy_seq() {
        let slide = SlideId(1);
        let cell = Some((0, 0));
        let src = EmuRect::new(500_000, 300_000, 1_000_000, 600_000);
        let last = LastPaste {
            stamp: 42,
            copy_seq: Some(1),
            slide,
            cell,
            undo_after: 11,
            same_cell_mode: true,
            last_bounds: EmuRect::new(1_500_000, 900_000, 1_000_000, 600_000),
        };
        // Re-copying the exact same shape yields the same stamp (42) but copy_seq = 2 (R9).
        let recopy = SheetCopyOrigin { stamp: 42, copy_seq: 2, slide, cell, bounds: src };
        let (origin, same, seq) = next_paste_origin(Some(&recopy), Some(&last), slide, cell, 42, 11, || (0, 0));
        assert_eq!(origin, (1_500_000, 900_000));
        assert!(same);
        assert_eq!(seq, Some(2));
    }

    #[test]
    fn none_cell_and_saturating_bounds_do_not_panic() {
        let slide = SlideId(1);
        let copy = SheetCopyOrigin {
            stamp: 42,
            copy_seq: 1,
            slide,
            cell: None,
            bounds: EmuRect::new(i64::MAX - 10, i64::MAX - 10, 100, 100),
        };
        // current_cell() == None falls back cleanly (R13).
        let (o_none, same_none, _) = next_paste_origin(Some(&copy), None, slide, None, 42, 0, || (777, 888));
        assert_eq!(o_none, (777, 888));
        assert!(!same_none);

        // Near i64::MAX saturates without overflow panic (Section 7).
        let copy_max = SheetCopyOrigin { cell: Some((0, 0)), ..copy };
        let (o_max, same_max, _) = next_paste_origin(Some(&copy_max), None, slide, Some((0, 0)), 42, 0, || (0, 0));
        assert_eq!(o_max, (i64::MAX, i64::MAX));
        assert!(same_max);
    }
}
