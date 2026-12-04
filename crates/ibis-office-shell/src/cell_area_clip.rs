// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one place where what is drawn in the workspace is kept off the headers' bands (the worksheet's row and column headers).

use gpui_kit::*;

/// `child` (filling the workspace) drawn only in the workspace without what the headers take (`insets`: left, top, right), whatever it paints and in whatever order: the page and the pictures,
/// shapes and charts floating on it never show over the headers (a shape over the column headers on iOS, 2026-12-04). With no insets it is the child as it is.
pub fn cell_area_only(insets: (Pixels, Pixels, Pixels), child: impl IntoElement) -> AnyElement {
    let (left, top, right) = insets;
    if left <= Pixels::ZERO && top <= Pixels::ZERO && right <= Pixels::ZERO {
        return child.into_any_element();
    }
    div()
        .absolute()
        .left(left)
        .top(top)
        .right(right)
        .bottom_0()
        .overflow_hidden()
        .child(div().absolute().left(-left).top(-top).right(-right).bottom_0().child(child))
        .into_any_element()
}
