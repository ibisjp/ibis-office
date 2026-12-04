// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The look of a selection handle of a touch screen (K0116), whichever way the text runs: a bar along the edge of the selection's start or end (a line of the text's thickness, level in
//! horizontal text, turned with a turned text, across a column in vertical text) and a knob hung off one end of it, in the direction away from the bar's middle. The documents' and the
//! shapes' handles are made of it: the text of a shape that is rotated has its handles slanted along the text, and vertical writing has them across its columns (the user's decision of
//! 2026-11-30: A, and vertical writing too).
use gpui_kit::*;

/// The diameter of a knob, in pixels.
pub const KNOB: f32 = 12.0;
/// The width of a bar, in pixels.
pub const BAR: f32 = 2.0;

/// A handle's bar, from `a` (the end its knob hangs from) to `b`, in the pixels of the box it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub a: (f32, f32),
    pub b: (f32, f32),
}

impl Bar {
    /// A bar of a level text: the selection's start has its knob above its bar (`a` is the top), the end's below it (`a` is the bottom).
    pub fn level(is_start: bool, x: f32, top: f32, bottom: f32) -> Self {
        if is_start { Self { a: (x, top), b: (x, bottom) } } else { Self { a: (x, bottom), b: (x, top) } }
    }

    /// The middle of the knob: past `a`, in the direction from `b` to `a`.
    pub fn knob(&self) -> (f32, f32) {
        let (dx, dy) = (self.a.0 - self.b.0, self.a.1 - self.b.1);
        let length = (dx * dx + dy * dy).sqrt().max(0.001);
        (self.a.0 + dx / length * KNOB / 2.0, self.a.1 + dy / length * KNOB / 2.0)
    }

    /// The middle of the bar: where the line the handle belongs to is (a drag is sent at it, the knob being held off the line).
    pub fn middle(&self) -> (f32, f32) {
        ((self.a.0 + self.b.0) / 2.0, (self.a.1 + self.b.1) / 2.0)
    }
}

/// The handle as an element: the bar and the knob, painted in the box that holds it (the box's own origin is the pixels' zero).
pub fn element(bar: Bar, colour: Hsla) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let at = |(x, y): (f32, f32)| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                    let mut stroke = PathBuilder::stroke(px(BAR));
                    stroke.move_to(at(bar.a));
                    stroke.line_to(at(bar.b));
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, colour);
                    }
                    // The knob: a disc of sixteen sides.
                    let (kx, ky) = bar.knob();
                    let mut disc = PathBuilder::fill();
                    for i in 0..16 {
                        let angle = i as f32 * std::f32::consts::TAU / 16.0;
                        let p = at((kx + angle.cos() * KNOB / 2.0, ky + angle.sin() * KNOB / 2.0));
                        if i == 0 {
                            disc.move_to(p);
                        } else {
                            disc.line_to(p);
                        }
                    }
                    disc.close();
                    if let Ok(path) = disc.build() {
                        window.paint_path(path, colour);
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
