// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The mark that says something is being waited for (K0138: the AI panel's progress line and the wait after a send): a ring whose arc fades from a dark head to a faint tail, turning once a second, in the
//! accent colour it is given (the theme's, light and dark). It is drawn, not a Material icon: Material Symbols' `progress_activity` is one even colour and has no fade. It asks for the next frame only while it
//! is drawn, so a screen that stops showing it stops being redrawn for it. The ONE part of this mark.

use std::f32::consts::{PI, TAU};

use gpui_kit::*;

/// How many pieces the arc is drawn in (each its own strength).
pub const SEGMENTS: usize = 24;
/// How much of the circle the arc covers: three quarters.
const SWEEP: f32 = 1.5 * PI;
/// The time of a turn, in nanoseconds.
const TURN_NS: u64 = 1_000_000_000;

/// The pieces of the arc: for each, where it starts and ends (radians, clockwise from the top turned by `angle`) and how strong it is (0 to 1): the tail is faint, the head is full.
pub fn ring_segments(angle: f32) -> Vec<(f32, f32, f32)> {
    (0..SEGMENTS)
        .map(|i| {
            let (from, to) = (i as f32 / SEGMENTS as f32, (i + 1) as f32 / SEGMENTS as f32);
            // A little overlap so that no thin gap shows between two pieces.
            (angle + SWEEP * from, angle + SWEEP * to + 0.02, to.powf(1.6))
        })
        .collect()
}

/// The turning ring, `size` pixels, in `color` (its strength is the head's).
pub fn busy_mark(size: f32, color: Hsla) -> impl IntoElement {
    div().flex_none().size(px(size)).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                // The next frame is asked for only because this is being drawn.
                window.request_animation_frame();
                let now = ibis_calc::clock::monotonic_nanos().unwrap_or(0);
                let angle = TAU * (now % TURN_NS) as f32 / TURN_NS as f32 - PI / 2.;
                let width = (size / 8.).max(1.5);
                let radius = (size - width) / 2.;
                let center = bounds.center();
                let at = |a: f32| point(center.x + px(radius * a.cos()), center.y + px(radius * a.sin()));
                for (from, to, strength) in ring_segments(angle) {
                    let mut path = PathBuilder::stroke(px(width));
                    path.move_to(at(from));
                    path.line_to(at(to));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color.opacity(strength));
                    }
                }
            },
        )
        .size_full(),
    )
}

#[cfg(test)]
mod tests {
    use super::{SEGMENTS, ring_segments};

    /// W1: the arc fades: each piece is stronger than the one before it (the tail is faint, the head is full), the pieces follow one another round a part of the circle, and turning moves all of them.
    #[test]
    fn the_arc_is_dark_at_its_head_and_fades_to_its_tail() {
        let pieces = ring_segments(0.);
        assert_eq!(pieces.len(), SEGMENTS);
        assert!(pieces.windows(2).all(|w| w[1].2 > w[0].2), "stronger towards the head: {:?}", pieces.iter().map(|p| p.2).collect::<Vec<_>>());
        assert!(pieces[0].2 < 0.15 && (pieces[SEGMENTS - 1].2 - 1.).abs() < 1e-6, "a faint tail and a full head");
        assert!(pieces.windows(2).all(|w| w[1].0 < w[0].1 + 1e-3), "no gap between two pieces");
        let turned = ring_segments(1.0);
        assert!(pieces.iter().zip(&turned).all(|(a, b)| (b.0 - a.0 - 1.0).abs() < 1e-5), "turning moves every piece by the same angle");
        let sweep = pieces[SEGMENTS - 1].1 - pieces[0].0;
        assert!((sweep - 1.5 * std::f32::consts::PI).abs() < 0.05, "three quarters of the circle: {sweep}");
    }
}
