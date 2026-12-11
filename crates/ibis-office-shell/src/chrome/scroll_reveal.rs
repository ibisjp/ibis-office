// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Bringing a part of a box that scrolls across into view (K0211 R17-R19: the ruby dialog's preview): the least scroll that shows the part whole,
//! reached in [`REVEAL_MS`] by the clock (`crate::clock`, so that the scenarios move it by hand).
use super::*;

/// The room kept between the part and the box's edge (K0211 D9 B: a frame drawn around the part does not sit on the box's border).
pub const REVEAL_MARGIN: f32 = 4.0;
/// How long the scroll takes to get there (K0211 R18: 0.2 s).
pub const REVEAL_MS: f32 = 200.0;

/// The scroll across (the content's pixels left of the box) that shows the part from `left` to `right` (content pixels) whole in a box `view` wide,
/// moving least from `scroll`: the same when it is shown, its left at the box's left when it is wider than the box; within 0 and `max`.
pub fn reveal_scroll(scroll: f32, view: f32, max: f32, left: f32, right: f32) -> f32 {
    let (left, right) = (left - REVEAL_MARGIN, right + REVEAL_MARGIN);
    let to = if right - left >= view || left < scroll {
        left
    } else if right > scroll + view {
        right - view
    } else {
        scroll
    };
    to.clamp(0.0, max.max(0.0))
}

/// A move of a box's scroll across, from where it was to where the part is shown.
#[derive(Clone)]
struct Move {
    from: f32,
    to: f32,
    start: crate::clock::Instant,
}

/// What a box that scrolls across is asked to show: [`Reveal::request`] when its part changes (the next drawing finds where the part is), and
/// [`Reveal::paint`] in the drawing of its content, which moves the scroll a little each frame. Asked again while it moves, it moves on from where it is.
#[derive(Default)]
pub struct Reveal {
    pending: bool,
    moving: Option<Move>,
}

impl Reveal {
    /// Show the part when the content is drawn next.
    pub fn request(&mut self) {
        self.pending = true;
    }

    /// Whether the scroll is moving.
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    /// In the drawing of the content of the box `handle` scrolls: `part` is the part to show (from its left to its right, in the content's pixels:
    /// the content's left is 0). Starts the move when one was asked, and puts the scroll where the move is now (another frame is asked for while it moves).
    pub fn paint(&mut self, handle: &ScrollHandle, part: Option<(f32, f32)>, window: &mut Window) {
        if std::mem::take(&mut self.pending)
            && let Some((left, right)) = part
        {
            let scroll = -f32::from(handle.offset().x);
            let view = f32::from(handle.bounds().size.width);
            let max = f32::from(handle.max_offset().x);
            let to = reveal_scroll(scroll, view, max, left, right);
            self.moving = ((to - scroll).abs() > 0.5).then(|| Move { from: scroll, to, start: crate::clock::Instant::now() });
        }
        let Some(m) = self.moving.clone() else { return };
        let t = (m.start.elapsed().as_secs_f32() * 1000.0 / REVEAL_MS).clamp(0.0, 1.0);
        let x = m.from + (m.to - m.from) * t;
        handle.set_offset(point(px(-x), handle.offset().y));
        if t < 1.0 {
            window.request_animation_frame();
        } else {
            self.moving = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::reveal_scroll;

    #[test]
    fn the_least_scroll_shows_the_part() {
        // Shown: no move. Out on the right: its right (and the margin) at the box's right. Out on the left: its left at the box's left.
        assert_eq!(reveal_scroll(0.0, 100.0, 500.0, 10.0, 50.0), 0.0);
        assert_eq!(reveal_scroll(0.0, 100.0, 500.0, 150.0, 190.0), 194.0 - 100.0);
        assert_eq!(reveal_scroll(300.0, 100.0, 500.0, 150.0, 190.0), 146.0);
        // Wider than the box: its left. Never past the ends.
        assert_eq!(reveal_scroll(0.0, 100.0, 500.0, 200.0, 400.0), 196.0);
        assert_eq!(reveal_scroll(0.0, 100.0, 50.0, 200.0, 400.0), 50.0);
        assert_eq!(reveal_scroll(40.0, 100.0, 500.0, 2.0, 30.0), 0.0);
    }
}
