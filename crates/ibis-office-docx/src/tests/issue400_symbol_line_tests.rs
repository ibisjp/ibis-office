// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192) T3: the line of a list label whose Symbol bullet is drawn by a stand-in (`symbol_stand_in_line`) takes Symbol's Windows ascent and
//! descent from the table of the typefaces Office ships (usWinAscent 2059, usWinDescent 450 of 2048) where they are larger than the stand-in's.

use crate::flow_layout::symbol_stand_in_line_for_test as line;

/// 12 pt Calibri's own line (usWinAscent 1950, usWinDescent 550 of 2048): Symbol's ascent, 12.064, over Calibri's descent, 3.223: 15.29 pt.
#[test]
fn issue400_t3_symbol_ascent_over_the_stand_ins_descent() {
    let (ascent, descent) = (1950.0 / 2048.0 * 12.0, 550.0 / 2048.0 * 12.0);
    let (a, l) = line(ascent, ascent + descent, "Symbol", 12.0);
    assert!((a - 2059.0 / 2048.0 * 12.0).abs() < 0.01, "Symbol's ascent: {a}");
    assert!((l - 15.29).abs() < 0.01, "Symbol's ascent and Calibri's descent: {l}");
}

/// A stand-in taller than Symbol both above and below keeps its own line.
#[test]
fn issue400_t3_a_taller_stand_in_keeps_its_line() {
    assert_eq!(line(20.0, 30.0, "Symbol", 12.0), (20.0, 30.0));
}

/// A typeface the table has no row of changes nothing.
#[test]
fn issue400_t3_no_row_no_change() {
    assert_eq!(line(11.0, 14.0, "Zzq Symbol", 12.0), (11.0, 14.0));
}
