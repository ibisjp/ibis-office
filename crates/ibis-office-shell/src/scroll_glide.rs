// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A scroll view moved to its end with a motion that speeds up (K0138, the AI conversation's 「いちばん下へ」 button and a send): the ONE place of this motion. A [`Glide`] belongs to a scroll view (its
//! [`ScrollHandle`]); `to_end` starts the motion, frames of 15 ms, 0.3 seconds in all (K0138). The distance covered after a fraction `t` of the time is `t * t` of it (slow at first, then faster: `eased`). The end is read at every frame
//! (a reply that is still coming makes the view longer), and the last frame is the end itself. A motion stops where the person moves the view themselves (the wheel, a drag, a key: the offset is not
//! what the motion left it at) and when another motion starts.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;

/// The time between two frames.
pub const FRAME_MS: u64 = 15;

/// The fraction of the distance covered after the fraction `t` (0 to 1) of the time: it speeds up.
pub fn eased(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t
}

/// How long a motion takes, whatever the distance (K0138: 0.3 seconds): the one constant of its time.
pub const DURATION_MS: u64 = 300;

/// The frames of a motion.
pub fn frames() -> u32 {
    (DURATION_MS / FRAME_MS) as u32
}

/// The scroll view's motion: what a new one cancels (`generation`).
#[derive(Clone, Default)]
pub struct Glide {
    generation: Rc<Cell<u64>>,
}

impl Glide {
    /// Stop a motion that is running.
    pub fn cancel(&self) {
        self.generation.set(self.generation.get() + 1);
    }

    /// Move `scroll` to its end, speeding up. `on_frame` runs after each frame (a view that shows something by the position says it changed).
    pub fn to_end(&self, scroll: &ScrollHandle, window: &mut Window, cx: &mut App, on_frame: impl Fn(&mut Window, &mut App) + 'static) {
        self.cancel();
        let generation = self.generation.get();
        let token = self.generation.clone();
        let scroll = scroll.clone();
        let start = scroll.offset();
        let frames = frames();
        window
            .spawn(cx, async move |cx| {
                let mut last = start.y;
                for frame in 1..=frames {
                    cx.background_executor().timer(Duration::from_millis(FRAME_MS)).await;
                    // Another motion started, or the person moved the view: theirs wins.
                    if token.get() != generation || (scroll.offset().y - last).abs() > px(0.5) {
                        return;
                    }
                    let end = -scroll.max_offset().y;
                    let y = if frame == frames { end } else { start.y + (end - start.y) * eased(frame as f32 / frames as f32) };
                    scroll.set_offset(point(start.x, y));
                    last = y;
                    let _ = cx.update(|window, app| {
                        window.refresh();
                        on_frame(window, app);
                    });
                }
            })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{DURATION_MS, FRAME_MS, eased, frames};

    /// S4: the motion speeds up (the step of each frame is larger than the one before) and ends at the end.
    #[test]
    fn the_motion_speeds_up_and_ends_at_the_end() {
        // R7: 0.3 seconds, whatever the distance (a constant of this part alone).
        assert_eq!(DURATION_MS, 300);
        let frames = frames();
        assert_eq!(frames as u64 * FRAME_MS, DURATION_MS);
        let mut last = 0.;
        let mut last_step = 0.;
        for f in 1..=frames {
            let at = eased(f as f32 / frames as f32);
            let step = at - last;
            assert!(step >= last_step - 1e-6, "frame {f} is not slower than the one before");
            last = at;
            last_step = step;
        }
        assert_eq!(eased(1.), 1.);
        assert_eq!(eased(0.), 0.);
    }
}
