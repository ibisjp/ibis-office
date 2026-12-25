// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Whether this app runs on a phone or tablet OS (iOS, Android): a build decision (`cfg`), which a scenario on a Mac or a PC cannot take.
//! The scenarios of K0076 (`tasks/doc/test-design/K0076.md`) ask for the mobile menus with `force`, as `start_menu::force_bar` does for
//! the start window's bar. Nothing reads `is_mobile_os` yet: the fix of K0076 does (the menu's lines and the shortcuts shown).
//! Not the same as `BaseEditor::is_touch_device` (a finger on a computer's window also counts there): a computer with a touch screen
//! keeps its menus.

ibis_tls::thread_local! {
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCED_ANDROID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCED_SINGLE_WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the app runs on Android (or a scenario made it so with [`ForcedAndroidOs`]).
pub fn is_android_os() -> bool {
    FORCED_ANDROID.with(std::cell::Cell::get) || cfg!(target_os = "android")
}

/// Whether the app runs on iOS or Android (or a scenario made it so with `force`).
pub fn is_mobile_os() -> bool {
    FORCED.with(std::cell::Cell::get) || is_android_os() || cfg!(target_os = "ios")
}

/// The one place that says whether this edition has the features that talk to a server: the AIアシスタント, the download of fonts and the verifiable credentials. The first
/// Android edition has none of them (K0301, the user's decision of 2026-12-23); every other system has them as before. Every entry (the title row, the menus and their
/// search, the keys, the settings, the bar of a PDF, the start) and the call each of them ends in ask this.
pub fn has_online_features() -> bool {
    !is_android_os()
}

/// Pure decision of whether one window alternates between the start view and the open document (K0128):
/// true on mobile OSes (iOS, Android) and in the browser (WebAssembly); false on desktop OSes.
pub const fn single_window_for(mobile_os: bool, is_wasm: bool) -> bool {
    mobile_os || is_wasm
}

/// The single place deciding whether this app has only one window that switches between the start view
/// and the open document (iOS, Android, browser) rather than closing the window on `file.close` (K0128).
pub fn is_single_window() -> bool {
    FORCED_SINGLE_WINDOW.with(std::cell::Cell::get) || single_window_for(is_mobile_os(), cfg!(target_family = "wasm"))
}

/// Whether global window positioning is restricted by a Wayland compositor (K0214 D47 / Q38).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn is_wayland_compositor() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// For the scenarios: behave as on iOS and Android until the guard is dropped.
pub struct ForcedMobileOs(());

impl ForcedMobileOs {
    pub fn new() -> Self {
        FORCED.with(|f| f.set(true));
        Self(())
    }
}

impl Default for ForcedMobileOs {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ForcedMobileOs {
    fn drop(&mut self) {
        FORCED.with(|f| f.set(false));
    }
}

/// For the scenarios: behave as a single-window environment (such as the browser, where `is_mobile_os()` stays false)
/// until the guard is dropped.
pub struct ForcedSingleWindow(());

impl ForcedSingleWindow {
    pub fn new() -> Self {
        FORCED_SINGLE_WINDOW.with(|f| f.set(true));
        Self(())
    }
}

impl Default for ForcedSingleWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ForcedSingleWindow {
    fn drop(&mut self) {
        FORCED_SINGLE_WINDOW.with(|f| f.set(false));
    }
}

/// For the scenarios: behave as on Android (which is also a mobile OS) until the guard is dropped (#435 D4).
pub struct ForcedAndroidOs {
    prev_android: bool,
    prev_shortcut_ctx: (bool, f32),
}

impl ForcedAndroidOs {
    pub fn new() -> Self {
        let prev_android = FORCED_ANDROID.with(|f| f.replace(true));
        let prev_shortcut_ctx = crate::chrome::swap_shortcut_display_context(false, 0.0);
        Self { prev_android, prev_shortcut_ctx }
    }
}

impl Default for ForcedAndroidOs {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ForcedAndroidOs {
    fn drop(&mut self) {
        FORCED_ANDROID.with(|f| f.set(self.prev_android));
        crate::chrome::set_shortcut_display_context(self.prev_shortcut_ctx.0, self.prev_shortcut_ctx.1);
    }
}

#[cfg(test)]
mod tests {
    use super::{ForcedAndroidOs, ForcedMobileOs, is_android_os, is_mobile_os, single_window_for};

    /// K0128 C1 (`tasks/doc/test-design/k0128-close-file-single-window.md`): truth table over `mobile_os x is_wasm`.
    #[test]
    fn k0128_single_window_truth_table() {
        assert!(!single_window_for(false, false));
        assert!(single_window_for(true, false));
        assert!(single_window_for(false, true));
        assert!(single_window_for(true, true));
    }

    /// #435 D4: `ForcedAndroidOs` sets both `is_android_os()` and `is_mobile_os()`, while `ForcedMobileOs` keeps `is_android_os()` false on non-Android hosts.
    #[test]
    fn issue435_forced_android_guard_sets_and_restores() {
        let orig_android = is_android_os();
        let orig_mobile = is_mobile_os();
        {
            let _android = ForcedAndroidOs::new();
            assert!(is_android_os());
            assert!(is_mobile_os());
        }
        assert_eq!(is_android_os(), orig_android);
        assert_eq!(is_mobile_os(), orig_mobile);
        {
            let _mobile = ForcedMobileOs::new();
            assert!(is_mobile_os());
            assert_eq!(is_android_os(), cfg!(target_os = "android"));
        }
        assert_eq!(is_mobile_os(), orig_mobile);
    }
}
