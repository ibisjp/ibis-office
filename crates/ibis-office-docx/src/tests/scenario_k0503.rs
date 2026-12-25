// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0503: half the average width of a typeface's characters, Word's space after a Latin letter, is the typeface's own whether the PC has it or only one that stands in for it.

use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0503_the_average_width_is_the_typefaces_own", own)]
}

fn own() {
    let mut s = Scenario::open("test/fixtures/issue400-yu/yu.docx");
    let wrong = s.with(|e, _| {
        // Word's space in ems (`scripts/corpus/issue164_lines/gen_gap.py`).
        [("Times New Roman", 0.200), ("Georgia", 0.221), ("Arial", 0.222), ("Century", 0.233), ("Verdana", 0.255), ("Calibri", 0.261), ("Segoe UI", 0.270), ("Courier New", 0.300)]
            .into_iter()
            .map(|(name, word)| (name, word, e.resources.average_width_metrics(name, false, false).and_then(|m| m.half_avg_char_width_em())))
            .filter(|(_, word, ours)| ours.is_none_or(|ours: f32| (ours - word).abs() > 0.002))
            .collect::<Vec<_>>()
    });
    assert!(wrong.is_empty(), "name, Word's, ours: {wrong:?}");
}
