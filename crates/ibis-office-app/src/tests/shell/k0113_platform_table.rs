// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: the presses here are a finger's (`finger_tap`: raw touch events), and the sizes are read for each system's row of the table (`PlatformOverride`).
//! K0113 (design: `tasks/doc/test-design/K0113-touch-size-default.md`; the numbers S.. are that document's): S6 with a mouse every system has the sizes it had; S8 a "touch" setting on a
//! machine that has no touch reads the table's row; S10 a raw finger press presses a button.
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_office_base::touch_mode::{self, Platform, PlatformOverride, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0113_s6_with_a_mouse_every_os_has_the_same_sizes", s6_mouse_same_everywhere),
        ("shell::k0113_s8_the_touch_setting_on_a_machine_without_touch_uses_the_table", s8_touch_setting_uses_the_table),
        ("shell::k0113_s10_a_raw_finger_press_presses_a_button", s10_raw_finger_press),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const PLATFORMS: [Platform; 6] = [Platform::Ios, Platform::Android, Platform::Windows, Platform::Macos, Platform::Linux, Platform::Web];

/// The setting is auto again when the scenario ends, also when an assertion fails.
struct RestoreAuto;
impl Drop for RestoreAuto {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// The height of the menu bar's button and of a toolbar button in a window with `setting`.
fn heights(setting: Setting) -> (f32, f32) {
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1000., 800.);
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let menu = buttons::bounds("menu-button-menu.file").or_else(|| buttons::bounds("menu-button-menu.edit")).expect("a menu button of the bar");
    let tool = buttons::bounds("undo").or_else(|| buttons::bounds("title-undo")).expect("a toolbar button");
    (f32::from(menu.size.height), f32::from(tool.size.height))
}

/// S6 (R4): with a mouse the sizes do not depend on the system's row.
fn s6_mouse_same_everywhere() {
    let _restore = RestoreAuto;
    let base = heights(Setting::Mouse);
    assert_eq!(base, (24., 32.), "with a mouse the sizes are as they were");
    for platform in PLATFORMS {
        let _table = PlatformOverride::new(platform);
        assert_eq!(heights(Setting::Mouse), base, "{platform:?}");
        assert_eq!(touch_mode::control_size(28.), 28., "{platform:?}: no finger, no change");
    }
}

/// S8 (R7): the "touch" setting makes a size of at least the row of the system, on every system (a Mac and a Linux PC have no touch of their own); back to auto, back to the mouse's.
fn s8_touch_setting_uses_the_table() {
    let _restore = RestoreAuto;
    for platform in PLATFORMS {
        let _table = PlatformOverride::new(platform);
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
        assert!(touch_mode::now(), "{platform:?}: the touch setting is touch");
        assert_eq!(touch_mode::control_size(28.), touch_mode::default_target(platform), "{platform:?}");
        let (menu, tool) = heights(Setting::Touch);
        assert!(menu >= touch_mode::TOUCH_MENU_BAR_HEIGHT - 0.5 && tool >= touch_mode::TOUCH_TOOLBAR_HEIGHT - 0.5, "{platform:?}: {menu} {tool}");
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
        assert_eq!(touch_mode::control_size(28.), 28., "{platform:?}: the mouse's again");
    }
}

/// S10 (R8): a raw finger press (Started, then Ended: no mouse event) presses a button: the File menu opens, and `tap` (the mouse events) gives the same.
fn s10_raw_finger_press() {
    let _restore = RestoreAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    for finger in [true, false] {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1000., 800.);
        s.settle();
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let b = buttons::bounds("menu-button-menu.file").expect("the File button");
        let at = (f32::from(b.center().x), f32::from(b.center().y));
        let before = buttons::all().len();
        if finger { s.finger_tap(at) } else { s.tap(at) }
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_ne!(buttons::all().len(), before, "a {} press on the File button opens its menu", if finger { "raw finger" } else { "mouse-event" });
    }
}
