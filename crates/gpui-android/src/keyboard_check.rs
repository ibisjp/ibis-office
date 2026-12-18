// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! After-tap soft keyboard decision for Android (K0162 R8).
//!
//! A tap may close a dialog whose text field held focus in the previous frame; checking `query_accepts_text_input()` before `dispatch_frame()` reads that stale `InputState` and pops the soft
//! keyboard back up. This state machine advances only after a frame has actually been drawn (matching iOS and Web), so the platform always queries the post-tap frame's `InputHandler`.
//! (Lives outside the Android-only modules so its unit tests run on any host.)

/// Number of post-tap drawn frames to check before hiding the keyboard (a newly focused field registers its handler on the frame painted after the tap).
pub const KEYBOARD_CHECK_TURNS: u8 = 4;

/// What the Android platform loop should do after `dispatch_frame()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardAction {
    None,
    RequestFrame,
    Show,
    Hide,
}

/// Pending post-tap keyboard check state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyboardCheck {
    turns_left: u8,
}

impl KeyboardCheck {
    /// Start checking after a tap completed.
    pub fn arm(&mut self) {
        self.turns_left = KEYBOARD_CHECK_TURNS;
    }

    /// Arm only for touch/stylus taps when no hardware keyboard is attached (GitHub #435 G4-3 / R10).
    pub fn arm_for_tap(&mut self, from_mouse: bool, hardware_keyboard: bool) {
        if !from_mouse && !hardware_keyboard {
            self.arm();
        }
    }

    /// Cancel any pending soft keyboard check (e.g., when a mouse click or physical key arrives).
    pub fn disarm(&mut self) {
        self.turns_left = 0;
    }

    /// Whether a post-tap check is pending.
    pub fn is_pending(&self) -> bool {
        self.turns_left > 0
    }

    /// Advance after `dispatch_frame()`: `drew` is whether a frame was actually painted this turn, and `accepts_text` is the newly painted frame's `query_accepts_text_input()`.
    pub fn after_frame(&mut self, drew: bool, accepts_text: bool) -> KeyboardAction {
        self.after_frame_with_hardware(drew, accepts_text, false)
    }

    /// Advance after `dispatch_frame()`, suppressing `Show` while a physical keyboard is attached (#435 G4-3 / T06).
    pub fn after_frame_with_hardware(
        &mut self,
        drew: bool,
        accepts_text: bool,
        hardware_keyboard: bool,
    ) -> KeyboardAction {
        if self.turns_left == 0 {
            return KeyboardAction::None;
        }
        if !drew {
            return KeyboardAction::RequestFrame;
        }
        self.turns_left -= 1;
        if accepts_text {
            self.turns_left = 0;
            if hardware_keyboard {
                KeyboardAction::None
            } else {
                KeyboardAction::Show
            }
        } else if self.turns_left == 0 {
            KeyboardAction::Hide
        } else {
            KeyboardAction::RequestFrame
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T06 (#435 R10): hardware keyboard attachment and mouse clicks suppress soft keyboard activation.
    #[test]
    fn t06_hardware_keyboard_and_mouse_suppress_soft_keyboard() {
        let mut kc = KeyboardCheck::default();
        kc.arm_for_tap(true, false);
        assert!(!kc.is_pending(), "mouse click must not arm soft keyboard check");

        kc.arm_for_tap(false, true);
        assert!(!kc.is_pending(), "touch tap with hardware keyboard attached must not arm soft keyboard");

        // Even if armed before hardware keyboard attached, Show is suppressed once hardware_keyboard is true.
        kc.arm_for_tap(false, false);
        assert!(kc.is_pending());
        assert_eq!(kc.after_frame_with_hardware(true, true, true), KeyboardAction::None);
        assert!(!kc.is_pending());

        // Disarm clears pending check cleanly.
        kc.arm();
        kc.disarm();
        assert!(!kc.is_pending());
    }

    /// A15 (K0162 R8): after a tap, turns that did not draw a frame never query/show the keyboard;
    /// when every drawn frame answers `accepts_text == false`, `Show` is never emitted and `Hide` runs once the remaining turns expire.
    #[test]
    fn a15_keyboard_check_after_frame_does_not_show_when_false() {
        let mut kc = KeyboardCheck::default();
        assert!(!kc.is_pending());
        assert_eq!(kc.after_frame(true, true), KeyboardAction::None);

        kc.arm();
        assert!(kc.is_pending());
        // Undrawn turns (even if stale handler would say true) must wait for a drawn frame.
        assert_eq!(kc.after_frame(false, true), KeyboardAction::RequestFrame);
        assert!(kc.is_pending());

        // Drawn frames where the post-tap frame does not accept text never show, and hide on the last turn.
        for _ in 0..(KEYBOARD_CHECK_TURNS - 1) {
            assert_eq!(kc.after_frame(true, false), KeyboardAction::RequestFrame);
            assert!(kc.is_pending());
        }
        assert_eq!(kc.after_frame(true, false), KeyboardAction::Hide);
        assert!(!kc.is_pending());
        assert_eq!(kc.after_frame(true, false), KeyboardAction::None);

        // When a drawn frame accepts text, Show fires immediately and disarms further checks.
        kc.arm();
        assert_eq!(kc.after_frame(true, false), KeyboardAction::RequestFrame);
        assert_eq!(kc.after_frame(true, true), KeyboardAction::Show);
        assert!(!kc.is_pending());
    }
}
