// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0113 D ("当たりだけ", `tasks/doc/design/K0113-sizes.md`): a press next to an outline button smaller than a finger is for it with fingers, not with a mouse.
use crate::outline_gutter::{OutlineAction, OutlineButton, button_at};
use ibis_doc_model::sheet_command::Axis;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0113_d06_a_finger_reaches_a_small_outline_button_it_misses", a_finger_reaches_a_small_button_it_misses as fn())]
}

fn a_finger_reaches_a_small_button_it_misses() {
    let level = |x: f32| OutlineButton { rect: (x, 100.0, 12.0, 12.0), action: OutlineAction::Level { axis: Axis::Rows, level: 1 } };
    let buttons = [level(10.0), level(40.0)];
    assert_eq!(button_at(&buttons, 16.0, 106.0, false), Some(&buttons[0]), "on it");
    assert_eq!(button_at(&buttons, 16.0, 106.0, true), Some(&buttons[0]), "on it with fingers");
    assert_eq!(button_at(&buttons, 30.0, 106.0, false), None, "a mouse beside it");
    assert_eq!(button_at(&buttons, 30.0, 126.0, false), None, "a mouse below it");
    assert_eq!(button_at(&buttons, 26.0, 124.0, true), Some(&buttons[0]), "a finger below and beside: the nearer is the first");
    assert_eq!(button_at(&buttons, 38.0, 124.0, true), Some(&buttons[1]), "and the second nearer to the second");
    assert_eq!(button_at(&buttons, 200.0, 106.0, true), None, "far off");
}
