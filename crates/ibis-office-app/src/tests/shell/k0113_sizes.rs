// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0113 D (`tasks/doc/design/K0113-sizes.md`): the size of the buttons and rows is decided by the touch-or-mouse value alone. D01: with a mouse the bar's button, the menu bar's
//! button and a toolbar button are what they were; with fingers each is at least `touch_mode::min_target()`. D02: the size follows the value and nothing else: the window's width,
//! the OS (`ForcedMobileOs`) and the use of the window do not change it when the value is the same, and the value changes it when nothing else does. D03: the layout (where the bars are)
//! is the window's width's: a narrow window with fingers keeps the bars at the bottom, a wide one with fingers keeps them on top.
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use ibis_office_base::touch_mode::{self, Setting, min_target};
/// What a button's height is with fingers since K0148 item 1 (36; the finger's target `min_target` is 40 for widths and hit sizes).
const FINGER: f32 = touch_mode::TOUCH_CONTROL_HEIGHT;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0113_d01_d02_the_sizes_follow_the_value_alone", sizes_follow_the_value),
        ("shell::k0113_d03_the_layout_is_the_width_s_and_the_size_is_the_value_s", layout_and_size),
        ("shell::k0113_d01_every_control_is_a_finger_s_size_with_fingers", survey),
        ("shell::k0113_d04_d05_d08_a_narrow_window_with_fingers_still_reaches_the_main_buttons_and_the_icons_fit_their_boxes", narrow_and_fit),
        ("shell::k0113_window_buttons_stay_in_a_narrow_window_with_fingers", window_buttons_inside),
    ]
}

/// The setting is auto again when the scenario ends, also when an assertion fails (a failed scenario used to leave `touch` or `mouse` behind, and every scenario after it in the process failed: the Windows morning run).
struct RestoreAuto;
impl Drop for RestoreAuto {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// The heights of the menu bar's button and of a toolbar button, in a window of `width`.
fn heights(width: f32, setting: Setting, mobile_os: bool) -> (f32, f32) {
    let _restore = RestoreAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
    let _os = mobile_os.then(ForcedMobileOs::new);
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(width, 800.);
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let menu = buttons::bounds("menu-button-menu.file").or_else(|| buttons::bounds("menu-button-menu.edit")).expect("a menu button of the bar");
    let tool = buttons::bounds("undo").or_else(|| buttons::bounds("title-undo")).expect("a toolbar button");
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    (f32::from(menu.size.height), f32::from(tool.size.height))
}

fn sizes_follow_the_value() {
    // D01: the mouse's sizes are the ones the build has had (24 and 32: the quick access button of the title row); the touch ones are a finger's.
    let (menu_mouse, tool_mouse) = heights(1000., Setting::Mouse, false);
    assert_eq!((menu_mouse, tool_mouse), (24., 32.), "with a mouse the sizes are as they were");
    let (menu_touch, tool_touch) = heights(1000., Setting::Touch, false);
    assert!(menu_touch >= FINGER - 0.5, "the menu bar's button with fingers: {menu_touch}");
    assert!(tool_touch >= FINGER - 0.5, "a toolbar button with fingers: {tool_touch}");
    // D02: width, OS and the use of the window do not change a size when the value is the same; the value changes it when nothing else does.
    for width in [500., 1000.] {
        for mobile_os in [false, true] {
            assert_eq!(heights(width, Setting::Mouse, mobile_os), (menu_mouse, tool_mouse), "mouse at {width} px, mobile OS {mobile_os}");
            assert_eq!(heights(width, Setting::Touch, mobile_os), (menu_touch, tool_touch), "touch at {width} px, mobile OS {mobile_os}");
        }
    }
}

fn layout_and_size() {
    let _restore = RestoreAuto;
    // D03: the bars' place follows the window's width (K0131: the bars at the bottom of a narrow window, not the value), the size follows the value.
    for (width, setting) in [(500., Setting::Touch), (500., Setting::Mouse), (1000., Setting::Touch), (1000., Setting::Mouse)] {
        crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(width, 800.);
        s.settle();
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let (ws, tb) = s.with(|e, _| (e.workspace_bounds.unwrap(), e.toolbar_bounds.get()));
        let bars_at_the_bottom = f32::from(tb.top()) > f32::from(ws.top());
        // #459 (the user's decision of 2026-12-19): a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input or the value; only a phone or
        // a tablet (iOS, Android) moves them to the bottom of a narrow window. Before, this expected the bottom on every machine (K0131).
        let wanted = width < 720. && crate::shell::mobile_os::is_mobile_os();
        assert_eq!(bars_at_the_bottom, wanted, "{width} px, {setting:?}: the bars are at the bottom in a narrow window of a phone or tablet only, whatever the value (K0131, #459)");
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// D04: with fingers in a 360 px window the main buttons (the menus, the quick access: undo) are in the window or reached by the bars' sideways scroll; each is a finger's size. D05: the
/// icon of a toolbar button is smaller than its box, and a box keeps the icon in the middle (the box's size grows with the icon's). D08: the sizes are logical (they carry no scale of the
/// screen or of the document's zoom): the same value with the window drawn at another scale of the screen.
fn narrow_and_fit() {
    let _restore = RestoreAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(360., 800.);
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.is_touch_device()), "the window is used with fingers");
    for id in ["undo", "title-undo"] {
        if let Some(b) = buttons::bounds(id) {
            assert!(f32::from(b.size.height) >= FINGER - 0.5 && f32::from(b.size.width) >= FINGER - 0.5, "{id} is a finger's size: {:?}", b.size);
            assert!(f32::from(b.left()) >= 0.0 && f32::from(b.right()) <= 360.5, "{id} is in the 360 px window: {:?}", b);
        }
    }
    let menu = buttons::bounds("menu-button-menu.file").or_else(|| buttons::bounds("menu-button-menu.edit")).expect("a menu button of the bar");
    assert!(f32::from(menu.size.height) >= FINGER - 0.5, "the menu bar's button is a finger's size");
    // D05: the icon is inside the box.
    assert!(crate::shell::chrome::toolbar_icon_size() < crate::shell::chrome::button_height(), "the icon is smaller than its box");
    assert!(crate::shell::chrome::toolbar_icon_size() >= 20., "the icon is not shrunk in the larger box");
    // D08: logical sizes: the size of a control does not take a scale.
    assert_eq!(touch_mode::control_size(28.), min_target());
    assert_eq!(touch_mode::control_size(48.), 48., "a control that is larger already stays as it is (it is not made to 40 x scale)");
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
}

/// D01: every control the probe reads in a window of each kind with fingers is a finger's size, except the ones listed in [`NOT_YET`] (K0113 D, the rest of the design's table: the pieces of the
/// sheet tabs and the formula bar of the table (XLSX) screen, the zoom slider, the splitters and the logo, which are not buttons). The probe reads the box inside the padding of a button (3 or 4 each side
/// with an icon), so a box is a finger's when it is at least `min_target() - 8.5` on each side. With a mouse the toolbar's buttons and the status bar's zoom buttons are what they were (28 and 22).
const NOT_YET: &[&str] = &["editor-app-logo-image", "status-zoom-slider", "notes-divider", "pane-divider"];
/// Not controls (K0133): what the scenarios read the place of, with no press of their own: the page number of the status bar (a text: a presentation's ＜ ＞ beside it are the buttons, and are
/// a finger's size), and the rows' and parts' boxes of the bars.
const TEXTS: &[&str] = &["status-page", "menu-bar", "formula-bar", "dropdown-surface", "start-request", "start-request-body", "start-request-text", "start-recent", "start-new-row", "start-app-logo", "start-version"];

fn survey() {
    let _restore = RestoreAuto;
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let mut s = Scenario::new_document(kind);
        s.size(1000., 800.);
        s.settle();
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let all = buttons::all();
        assert!(all.len() > 30, "{kind:?}: the probe reads the controls ({})", all.len());
        let mut small = Vec::new();
        for id in &all {
            if NOT_YET.contains(&id.as_str()) || TEXTS.contains(&id.as_str()) {
                continue;
            }
            if let Some(b) = buttons::bounds(id) {
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                if w < FINGER - 8.5 || h < FINGER - 8.5 {
                    small.push(format!("{id} {w:.0}x{h:.0}"));
                }
            }
        }
        assert!(small.is_empty(), "{kind:?}: with fingers these are smaller than a finger's: {}", small.join(", "));
    }
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Mouse.value());
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1000., 800.);
    s.settle();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let bold = buttons::all().into_iter().find(|id| id.starts_with("bold-")).and_then(|id| buttons::bounds(&id)).expect("the bold button");
    assert_eq!(f32::from(bold.size.height), 28., "with a mouse a toolbar button is 28 high");
    let zoom_in = buttons::bounds("status-zoom-in").expect("the zoom button of the status bar");
    assert_eq!((f32::from(zoom_in.size.width), f32::from(zoom_in.size.height)), (22., 22.), "with a mouse the zoom button is 22");
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
}

/// The window's own buttons (minimize, maximize, close) are inside a 400 px window with the setting `touch` on every screen with a title row (the 3 formats,
/// the start window, a PDF), with and without the compact bars: the buttons before them are cut or left out, never these (2026-12-23: the close button ran
/// past the right edge).
fn window_buttons_inside() {
    let _restore = RestoreAuto;
    let _controls = crate::shell::chrome::scenario_client_window_controls();
    crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
    let screens: Vec<(&str, fn() -> Scenario)> = vec![
        ("document", || Scenario::new_document(ibis_formats::Kind::Document)),
        ("workbook", || Scenario::new_document(ibis_formats::Kind::Workbook)),
        ("presentation", || Scenario::new_document(ibis_formats::Kind::Presentation)),
        ("start", Scenario::start_view),
        ("pdf", || Scenario::open("test/editing/mac-office-shape.pdf")),
    ];
    for (name, make) in screens {
        for compact in [false, true] {
            let mut s = make();
            s.size(400., 800.);
            s.update(|e, _, cx| {
                e.chrome_compact = compact;
                cx.notify();
            });
            s.settle();
            let _probe = buttons::Probe::new();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            for id in ["window-control-minimize", "window-control-maximize", "window-control-close"] {
                let b = buttons::bounds(id).unwrap_or_else(|| panic!("{name}, compact={compact}: {id} is drawn"));
                assert!(f32::from(b.left()) >= -0.5 && f32::from(b.right()) <= 400.5 && f32::from(b.size.width) > 20., "{name}, compact={compact}: {id} is inside the 400 px window: {b:?}");
            }
        }
    }
}
