// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! When the logo laid over the native surface goes (K0133 item 20, and the black frames after it on the emulator).
//!
//! The native surface is black until the app has presented a frame. The logo (a `View` over the surface, `IbisActivity.hideSplash`) must stay until a frame
//! **with content** (a scene that is not empty) has been presented; it was taken off at the third turn of the main loop, which is not the third frame drawn (a turn draws nothing while the surface is
//! not active or no frame was asked for), and so the black showed. The condition is this one function; the loop only reports what each turn did.
//! (This module is outside the crate's Android-only part, so that its tests run on any machine.)

/// What the main loop knows of the frames so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplashState {
    /// Frames drawn while the surface was active.
    pub presented: u32,
    /// Frames with content (a scene that is not empty) that the GPU has finished: ready to be shown, not only submitted (the renderer says so, later than the draw).
    pub content_ready: u32,
    /// The logo has been told to go.
    pub released: bool,
}

impl SplashState {
    /// The state after one turn of the main loop: `surface_active`: the surface can be drawn on; `drew`: the turn drew a frame; `content_ready`: how many frames with content
    /// the GPU has finished so far (a number that only grows). A turn that drew nothing, or drew with no active surface, is not a frame.
    pub fn after_turn(self, surface_active: bool, drew: bool, content_ready: u32) -> Self {
        let presented = if surface_active && drew { self.presented.saturating_add(1) } else { self.presented };
        Self { presented, content_ready: self.content_ready.max(content_ready), released: self.released }
    }

    /// The state after the logo was told to go.
    pub fn released(self) -> Self {
        Self { released: true, ..self }
    }
}

/// Whether the logo may go now: a frame with content is finished on the GPU, and the logo has not gone already (it goes once).
pub fn splash_may_go(state: SplashState) -> bool {
    !state.released && state.content_ready >= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BS2: the logo goes only after a frame with content is ready, and once.
    #[test]
    fn bs2_the_logo_goes_only_after_a_presented_frame_with_content() {
        let mut s = SplashState::default();
        assert!(!splash_may_go(s), "nothing drawn");
        // Turns with no active surface, or that drew nothing, are not frames (a few of them, as the old counter of turns took for frames).
        for _ in 0..10 {
            s = s.after_turn(false, true, 0);
            s = s.after_turn(true, false, 0);
            s = s.after_turn(false, false, 0);
        }
        assert_eq!(s, SplashState::default());
        assert!(!splash_may_go(s), "turns that drew nothing do not count (the old condition went at the third turn)");
        // Frames are drawn and submitted, the GPU has finished none with content: the surface is still black, the logo stays however many are drawn.
        for _ in 0..30 {
            s = s.after_turn(true, true, 0);
        }
        assert_eq!(s.presented, 30);
        assert!(!splash_may_go(s), "frames that are drawn but not ready do not count, however many");
        // The GPU finishes one with content.
        s = s.after_turn(true, false, 1);
        assert!(splash_may_go(s), "a frame with content is ready");
        // Once.
        s = s.released();
        assert!(!splash_may_go(s), "it goes once");
        s = s.after_turn(true, true, 5);
        assert!(!splash_may_go(s), "and not again after more frames");
    }

    /// The count of ready frames only grows (a late, smaller report does not take it back).
    #[test]
    fn the_ready_count_does_not_go_back() {
        let s = SplashState::default().after_turn(true, true, 2).after_turn(true, true, 1);
        assert_eq!(s.content_ready, 2);
    }
}
