// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The motion of a selection that moves (the highlight of a segment control, the indicator of the tabs, K0215): one time and one curve for the app, so every
//! control that shows "this one is chosen now" moves the same way.

/// How long the selection takes to move to the item chosen: 180 ms.
pub const SELECTION_SECONDS: f32 = 0.18;

/// The ease-out cubic `1 - (1 - t)^3` of `t` (0..1): fast at first, slowing to a stop where the selection ends.
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// How far (0..1, eased) a selection that started moving `elapsed` seconds ago has gone, and whether it is still moving.
pub fn selection_progress(elapsed: f32) -> (f32, bool) {
    let t = (elapsed / SELECTION_SECONDS).min(1.);
    (ease_out_cubic(t), t < 1.)
}
