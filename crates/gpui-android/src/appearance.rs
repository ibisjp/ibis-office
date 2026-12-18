// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Appearance (light / dark) state and change tracking for Android (`K0152`).

use gpui::WindowAppearance;
use std::sync::atomic::{AtomicBool, Ordering};

/// Converts the Android night-mode flag (`Configuration.UI_MODE_NIGHT_YES`) to GPUI's [`WindowAppearance`].
pub fn appearance_from_dark(is_dark: bool) -> WindowAppearance {
    if is_dark {
        WindowAppearance::Dark
    } else {
        WindowAppearance::Light
    }
}

/// Tracks the last observed OS appearance and fires a callback only when it changes.
#[derive(Debug)]
pub struct AppearanceTracker {
    seen: WindowAppearance,
}

impl AppearanceTracker {
    pub fn new(initial: WindowAppearance) -> Self {
        Self { seen: initial }
    }

    pub fn current(&self) -> WindowAppearance {
        self.seen
    }

    /// Updates the tracked appearance and invokes `on_change` iff it differs from the last seen value.
    pub fn sync_with<F: FnOnce(WindowAppearance)>(
        &mut self,
        now: WindowAppearance,
        on_change: F,
    ) -> bool {
        if now == self.seen {
            return false;
        }
        self.seen = now;
        on_change(now);
        true
    }
}

/// Process-wide atomic backing store updated from `IbisActivity.java` (`nativeOnAppearanceChanged`).
static DARK: AtomicBool = AtomicBool::new(false);

/// Updates the shared Android appearance flag; returns `true` when the value actually changed.
pub fn set_dark(is_dark: bool) -> bool {
    DARK.swap(is_dark, Ordering::AcqRel) != is_dark
}

/// Reads the current Android appearance as a GPUI [`WindowAppearance`].
pub fn current() -> WindowAppearance {
    appearance_from_dark(DARK.load(Ordering::Acquire))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static SHARED_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn appearance_from_dark_maps_light_and_dark() {
        assert_eq!(appearance_from_dark(false), WindowAppearance::Light);
        assert_eq!(appearance_from_dark(true), WindowAppearance::Dark);
    }

    #[test]
    fn tracker_fires_callback_only_on_change() {
        let mut tracker = AppearanceTracker::new(WindowAppearance::Light);
        assert_eq!(tracker.current(), WindowAppearance::Light);

        let mut fired = Vec::new();
        assert!(!tracker.sync_with(WindowAppearance::Light, |a| fired.push(a)));
        assert!(fired.is_empty());

        assert!(tracker.sync_with(WindowAppearance::Dark, |a| fired.push(a)));
        assert_eq!(tracker.current(), WindowAppearance::Dark);
        assert_eq!(fired, vec![WindowAppearance::Dark]);

        assert!(!tracker.sync_with(WindowAppearance::Dark, |a| fired.push(a)));
        assert_eq!(fired.len(), 1);

        assert!(tracker.sync_with(WindowAppearance::Light, |a| fired.push(a)));
        assert_eq!(tracker.current(), WindowAppearance::Light);
        assert_eq!(fired, vec![WindowAppearance::Dark, WindowAppearance::Light]);
    }

    #[test]
    fn shared_dark_flag_roundtrip_and_dedup() {
        let _guard = SHARED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = current();
        set_dark(false);
        assert_eq!(current(), WindowAppearance::Light);
        assert!(!set_dark(false));

        assert!(set_dark(true));
        assert_eq!(current(), WindowAppearance::Dark);
        assert!(!set_dark(true));

        assert!(set_dark(false));
        assert_eq!(current(), WindowAppearance::Light);

        set_dark(prev == WindowAppearance::Dark);
    }
}
