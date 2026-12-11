// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The box a shape on a sheet is anchored by (`xdr:twoCellAnchor`'s `from` and `to`): the one rule for the sheet's reader and writers. A shape turned nearer a quarter turn
//! than not (45° to 135°, 225° to 315°) is anchored by its box turned a quarter: its width and height swapped about the same middle (Excel 365 by COM, 2026-12-07: a 200 x 50 pt
//! rectangle turned 0°, 30°, 135° and 180° has the anchor B3:F6, turned 45°, 60°, 90°, 225° and 300° the anchor D1:E10; a text box at rot="16200000" with xfrm 1187537 × 218016
//! sits in an anchor 218016 wide). #365 T24e: the writers used the unturned box, and a shape turned 45° was read back narrow (by Excel too).

use ibis_doc_model::EmuRect;

/// Whether a shape turned `rotation` (60 000ths of a degree, clockwise) is anchored by its box turned a quarter.
pub(crate) fn quarter_turned(rotation: i64) -> bool {
    let d = rotation.rem_euclid(21_600_000);
    (2_700_000..8_100_000).contains(&d) || (13_500_000..18_900_000).contains(&d)
}

/// The anchor's box of a shape of `frame` turned `rotation`, and (the same swap again) the shape's frame of an anchor's box.
pub(crate) fn anchor_box(frame: EmuRect, rotation: i64) -> EmuRect {
    if !quarter_turned(rotation) {
        return frame;
    }
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    EmuRect::new(cx - frame.height / 2, cy - frame.width / 2, frame.height, frame.width)
}
