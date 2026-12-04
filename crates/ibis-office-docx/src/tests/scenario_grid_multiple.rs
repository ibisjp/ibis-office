// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 (ODT line-multiple-h-grid-probe) and Word's PDF of the docx: on an 18 pt line grid a multiple of lines (1, 1.15, 1.5, 2, 3) of 18 pt text takes 36 / 36 / 36 / 36 / 54 pt, the
//! text centred in its grid line, so the first baselines of two paragraphs are the first one's line plus the half of both lines' heights apart.

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::grid_multiple_18pt_text_is_centred_in_its_grid_line_at_every_multiple", centred)]
}

fn centred() {
    let mut s = Scenario::open("test/corpus-report/docx/line-multiple-h-grid-probe.docx");
    s.size(1200.0, 900.0);
    s.settle();
    let lines = s.with(|e, _| e.flow_lines());
    // Paragraphs 6 to 10 are 18 pt text at 1 / 1.15 / 1.5 / 2 / 3 lines: the line is the larger of the two grids of the single line and the grid times the multiple, and the baseline is the
    // same distance from the middle of it (the room is split evenly above and below the text; a line whose multiple is under the grids of the single line has no extra, `line_height_parts`
    // gives a negative one at 2 and 3 lines).
    let page: Vec<_> = lines.iter().filter(|l| l.page == 0 && (6..=10).contains(&l.para)).collect();
    assert_eq!(page.len(), 10);
    let heights = [36.0, 36.0, 36.0, 36.0, 54.0];
    for (n, pair) in page.chunks(2).enumerate() {
        for l in pair {
            assert!((l.h - heights[n]).abs() < 0.01, "paragraph {} is {} pt high", l.para, l.h);
            let from_middle = l.base - l.h / 2.0;
            assert!((from_middle - (24.47 - 18.0)).abs() < 0.05, "paragraph {}: the baseline is {from_middle} pt from the middle of its line (6.47 expected)", l.para);
        }
    }
}
