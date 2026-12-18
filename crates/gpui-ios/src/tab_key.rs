// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Modifier bit flags and GPUI [`Keystroke`] conversion for iOS `Tab` key events (K0169).

use gpui::{Keystroke, Modifiers};

/// Shift modifier bit passed from `apps/ios/main.m` (`ibis_ios_ime_tab`).
pub const TAB_MOD_SHIFT: u32 = 1 << 0;
/// Control modifier bit passed from `apps/ios/main.m` (`ibis_ios_ime_tab`).
pub const TAB_MOD_CONTROL: u32 = 1 << 1;

/// Builds a GPUI [`Keystroke`] for a `Tab` press forwarded from UIKit.
///
/// Only Shift and Control bits are interpreted; unknown bits are ignored.
/// `key_char` is always `None` so GPUI dispatches focus navigation (`Tab` / `TabPrev`)
/// or `Ctrl+Tab` (`InsertLiteralTab`) instead of inserting a literal `\t`.
pub fn tab_keystroke(modifier_bits: u32) -> Keystroke {
    Keystroke {
        modifiers: Modifiers {
            shift: (modifier_bits & TAB_MOD_SHIFT) != 0,
            control: (modifier_bits & TAB_MOD_CONTROL) != 0,
            ..Default::default()
        },
        key: "tab".to_string(),
        key_char: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::KeybindingKeystroke;

    fn binding(spec: &str) -> KeybindingKeystroke {
        KeybindingKeystroke::from_keystroke(Keystroke::parse(spec).expect("valid keystroke spec"))
    }

    #[test]
    fn tab_plain_matches_tab_binding_only() {
        let ks = tab_keystroke(0);
        assert_eq!(ks.key, "tab");
        assert_eq!(ks.key_char, None);
        assert_eq!(ks.modifiers, Modifiers::default());
        assert!(ks.should_match(&binding("tab")));
        assert!(!ks.should_match(&binding("shift-tab")));
        assert!(!ks.should_match(&binding("ctrl-tab")));
    }

    #[test]
    fn tab_shift_matches_shift_tab_binding_only() {
        let ks = tab_keystroke(TAB_MOD_SHIFT);
        assert_eq!(ks.key, "tab");
        assert_eq!(ks.key_char, None);
        assert!(ks.modifiers.shift);
        assert!(!ks.modifiers.control);
        assert!(!ks.modifiers.alt);
        assert!(!ks.modifiers.platform);
        assert!(ks.should_match(&binding("shift-tab")));
        assert!(!ks.should_match(&binding("tab")));
        assert!(!ks.should_match(&binding("ctrl-tab")));
    }

    #[test]
    fn tab_control_matches_ctrl_tab_binding_only() {
        let ks = tab_keystroke(TAB_MOD_CONTROL);
        assert_eq!(ks.key, "tab");
        assert_eq!(ks.key_char, None);
        assert!(!ks.modifiers.shift);
        assert!(ks.modifiers.control);
        assert!(!ks.modifiers.alt);
        assert!(!ks.modifiers.platform);
        assert!(ks.should_match(&binding("ctrl-tab")));
        assert!(!ks.should_match(&binding("tab")));
        assert!(!ks.should_match(&binding("shift-tab")));
    }

    #[test]
    fn tab_combined_and_unknown_bits_are_handled_safely() {
        let ks = tab_keystroke(TAB_MOD_SHIFT | TAB_MOD_CONTROL | 0xFFFF_0000);
        assert_eq!(ks.key, "tab");
        assert_eq!(ks.key_char, None);
        assert!(ks.modifiers.shift);
        assert!(ks.modifiers.control);
        assert!(!ks.modifiers.alt);
        assert!(!ks.modifiers.platform);
        assert!(!ks.modifiers.function);
        assert!(ks.should_match(&binding("ctrl-shift-tab")));
    }
}
