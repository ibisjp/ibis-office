// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #435 D4 (`tasks/doc/test-design/issue-435-android-tablet-chromebook.md`, D4 / T07 / T08):
//! On Android, menu shortcuts (`Ctrl+C`, etc.) are shown when a physical keyboard is connected AND
//! the viewport width is `>= 720px` (`NARROW_LAYOUT_WIDTH`), and hidden when narrow (`< 720px`) or
//! without a physical keyboard. iOS (`ForcedMobileOs`) and Desktop keep their existing behavior.

use crate::shell::chrome::{MenuEntry, MenuItem, menu_width_for_entries, shown_shortcut};
use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
use crate::shell::mobile_os::{ForcedAndroidOs, ForcedMobileOs};
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue435_d4_android_wide_hardware_keyboard_shows_shortcuts",
            android_wide_hardware_keyboard_shows_shortcuts,
        ),
        (
            "shell::issue435_d4_android_dynamic_width_and_keyboard_transitions",
            android_dynamic_width_and_keyboard_transitions,
        ),
        (
            "shell::issue435_d4_ios_and_desktop_unaffected",
            ios_and_desktop_unaffected,
        ),
    ]
}

fn hw_keyboard() -> SoftKeyboard {
    SoftKeyboard { height: 0.0, kind: KeyboardKind::Hardware, duration: 0.0 }
}

fn sample_shortcut_entries() -> Vec<MenuEntry> {
    vec![
        MenuItem::new("edit.copy", "コピー").shortcut("⌘C").into(),
        MenuItem::new("file.save-as", "名前を付けて保存").shortcut("⌘⇧S").into(),
        MenuItem::new("edit.special", "書式設定のとても長いメニュー項目名テスト")
            .shortcut("⌥⇧⌘W")
            .into(),
    ]
}

/// #435 D4: Android wide (`>= 720px`) + `KeyboardKind::Hardware` shows `Ctrl+...` shortcuts across
/// all 3 document screens and the start view, and widens menu measurement accordingly.
fn android_wide_hardware_keyboard_shows_shortcuts() {
    let _android = ForcedAndroidOs::new();
    let entries = sample_shortcut_entries();

    for kind in KINDS {
        let mut s = Scenario::new_document(kind);
        s.size(1000.0, 700.0);
        s.update(|e, _, cx| {
            e.soft_keyboard = SoftKeyboard::HIDDEN;
            cx.notify();
        });
        s.settle();
        assert_eq!(shown_shortcut("⌘C"), None, "{kind:?}: soft/hidden keyboard hides shortcut");
        let w_without = menu_width_for_entries(&entries);

        s.update(|e, _, cx| {
            e.soft_keyboard = hw_keyboard();
            cx.notify();
        });
        s.settle();
        assert_eq!(
            shown_shortcut("⌘C").as_deref(),
            Some("Ctrl+C"),
            "{kind:?}: wide Android + hardware keyboard shows Ctrl+C"
        );
        assert_eq!(
            shown_shortcut("⌘⇧S").as_deref(),
            Some("Ctrl+Shift+S"),
            "{kind:?}: wide Android + hardware keyboard shows Ctrl+Shift+S"
        );
        let w_with = menu_width_for_entries(&entries);
        assert!(
            w_with > w_without,
            "{kind:?}: menu width should expand for shortcut column ({w_with} > {w_without})"
        );
        // Opening the File menu in this state renders cleanly with shortcuts enabled.
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_some()), "{kind:?}: File menu opened");
        s.key("escape");
        s.settle();
    }

    // Start view also syncs hardware keyboard and viewport width in `BaseEditor::render`.
    let mut start = Scenario::start_view();
    start.size(1000.0, 700.0);
    start.update(|e, _, cx| {
        e.soft_keyboard = hw_keyboard();
        cx.notify();
    });
    start.settle();
    assert_eq!(shown_shortcut("⌘O").as_deref(), Some("Ctrl+O"));
}

/// #435 D4 / T08: Crossing the 719px / 720px boundary and switching keyboard kinds dynamically
/// updates `shown_shortcut` without state leakage after dropping `ForcedAndroidOs`.
fn android_dynamic_width_and_keyboard_transitions() {
    {
        let _android = ForcedAndroidOs::new();
        let mut s = Scenario::new_document(Kind::Document);

        // 1. Wide (1000px) + Docked soft keyboard -> hidden.
        s.size(1000.0, 700.0);
        s.update(|e, _, cx| {
            e.soft_keyboard = SoftKeyboard { height: 280.0, kind: KeyboardKind::Docked, duration: 0.0 };
            cx.notify();
        });
        s.settle();
        assert_eq!(shown_shortcut("⌘C"), None);

        // 2. Connect physical keyboard at 1000px -> shown (`Ctrl+C`).
        s.update(|e, _, cx| {
            e.soft_keyboard = hw_keyboard();
            cx.notify();
        });
        s.settle();
        assert_eq!(shown_shortcut("⌘C").as_deref(), Some("Ctrl+C"));

        // 3. Resize to 719px (just below 720px) with physical keyboard -> hidden.
        s.size(719.0, 700.0);
        s.settle();
        assert_eq!(shown_shortcut("⌘C"), None, "719px must hide shortcuts even with hardware keyboard");

        // 4. Resize to 720px (exact boundary) with physical keyboard -> shown.
        s.size(720.0, 700.0);
        s.settle();
        assert_eq!(shown_shortcut("⌘C").as_deref(), Some("Ctrl+C"), "720px must show shortcuts");

        // 5. Resize down to extreme narrow freeform width (320px) -> hidden, no panic.
        s.size(320.0, 700.0);
        s.settle();
        assert_eq!(shown_shortcut("⌘C"), None);

        // 6. Return to 720px -> shown again; switching to Floating / DockedWithHideKey / Docked hides it.
        s.size(720.0, 700.0);
        s.settle();
        assert_eq!(shown_shortcut("⌘C").as_deref(), Some("Ctrl+C"));

        for kind in [KeyboardKind::Floating, KeyboardKind::DockedWithHideKey, KeyboardKind::Docked] {
            s.update(|e, _, cx| {
                e.soft_keyboard = SoftKeyboard { height: 0.0, kind, duration: 0.0 };
                cx.notify();
            });
            s.settle();
            assert_eq!(shown_shortcut("⌘C"), None, "{kind:?} must hide shortcuts");
        }
    }

    // After dropping `ForcedAndroidOs`, desktop behavior is completely restored.
    let expected = if cfg!(target_os = "macos") { "⌘C" } else { "Ctrl+C" };
    assert_eq!(shown_shortcut("⌘C").as_deref(), Some(expected));
}

/// #435 D4 non-regression: iOS (`ForcedMobileOs`) stays hidden even with hardware keyboard at wide
/// viewport, while Desktop keeps showing shortcuts even at narrow viewport (`< 720px`).
fn ios_and_desktop_unaffected() {
    {
        let _ios = ForcedMobileOs::new();
        let mut s = Scenario::new_document(Kind::Document);
        s.size(1024.0, 768.0);
        s.update(|e, _, cx| {
            e.soft_keyboard = hw_keyboard();
            cx.notify();
        });
        s.settle();
        assert_eq!(shown_shortcut("⌘C"), None, "iOS must keep hiding menu shortcuts (K0076)");
    }

    // Desktop at narrow width (< 720px) with no hardware keyboard state still shows shortcuts.
    let mut s = Scenario::new_document(Kind::Document);
    s.size(400.0, 700.0);
    s.settle();
    let expected = if cfg!(target_os = "macos") { "⌘C" } else { "Ctrl+C" };
    assert_eq!(shown_shortcut("⌘C").as_deref(), Some(expected));
}
