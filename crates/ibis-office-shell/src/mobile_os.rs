// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Whether this app runs on a phone or tablet OS (iOS, Android): a build decision (`cfg`), which a scenario on a Mac or a PC cannot take.
//! The scenarios of K0076 (`tasks/doc/test-design/K0076.md`) ask for the mobile menus with `force`, as `start_menu::force_bar` does for
//! the start window's bar. Nothing reads `is_mobile_os` yet: the fix of K0076 does (the menu's lines and the shortcuts shown).
//! Not the same as `BaseEditor::is_touch_device` (a finger on a computer's window also counts there): a computer with a touch screen
//! keeps its menus.

thread_local! {
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCED_SINGLE_WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the app runs on iOS or Android (or a scenario made it so with `force`).
pub fn is_mobile_os() -> bool {
    FORCED.with(std::cell::Cell::get) || cfg!(any(target_os = "ios", target_os = "android"))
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

#[cfg(test)]
mod tests {
    use super::single_window_for;

    /// K0128 C1 (`tasks/doc/test-design/k0128-close-file-single-window.md`): truth table over `mobile_os x is_wasm`.
    #[test]
    fn k0128_single_window_truth_table() {
        assert!(!single_window_for(false, false));
        assert!(single_window_for(true, false));
        assert!(single_window_for(false, true));
        assert!(single_window_for(true, true));
    }
}
