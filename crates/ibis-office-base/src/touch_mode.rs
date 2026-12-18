// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Whether the application is used with fingers (touch) or with a mouse (K0113): one value, decided in one place ([`is_touch`]); what uses it (the size of the buttons,
//! the bars of a narrow window, the keyboard's toolbar) looks at that value alone, never at the build's `cfg`, the width of the window or whether an event came.
//!
//! * **The first value** (no use to go by yet): iOS and Android are touch, the browser is touch when its main pointer is coarse (`matchMedia('(pointer: coarse)')`),
//!   Windows is touch in its tablet mode; macOS and Linux are mouse.
//! * **By use**: a mouse (a move, a press, the wheel) turns it to mouse, and a finger turns it to touch **once the finger is lifted** (the size of the buttons does not
//!   change under a finger). Every system's finger also sends the mouse's events with it, so the mouse events of a finger (while it is down, and a moment after) are not a
//!   mouse's: the window leaves them out.
//! * **By the setting** `app.input.touch-mode` (`auto`, `touch`, `mouse`): a value other than auto stands over all of it. A value that is not one of the three is auto.
//!
//! What a finger does when it first touches (the one-finger scroll, a tap) is by the kind of input and does not wait for this value.

use std::sync::atomic::{AtomicU8, Ordering};
#[cfg(target_family = "wasm")]
use wasm_bindgen::JsCast as _;

/// The key of the setting.
pub const SETTING_KEY: &str = "app.input.touch-mode";

/// What the setting says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Setting {
    /// By the machine and the use (the default).
    #[default]
    Auto,
    Touch,
    Mouse,
}

impl Setting {
    /// The setting's value as it is kept: `auto`, `touch` or `mouse`.
    pub fn value(self) -> &'static str {
        match self {
            Setting::Auto => "auto",
            Setting::Touch => "touch",
            Setting::Mouse => "mouse",
        }
    }

    /// The setting from what is kept: anything that is not `touch` or `mouse` (a missing key, an empty one, a value of another version) is auto.
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("touch") => Setting::Touch,
            Some("mouse") => Setting::Mouse,
            _ => Setting::Auto,
        }
    }
}

/// The system the application runs on, for the first value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Ios,
    Android,
    Web,
    Windows,
    Macos,
    Linux,
}

/// The system this build runs on.
pub const fn current_platform() -> Platform {
    if cfg!(target_family = "wasm") {
        Platform::Web
    } else if cfg!(target_os = "ios") {
        Platform::Ios
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::Macos
    } else {
        Platform::Linux
    }
}

/// What the use so far says: the last kind of input that came.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Evidence {
    /// Nothing yet: the first value stands.
    #[default]
    None,
    /// A finger (that has been lifted).
    Finger,
    /// A mouse.
    Mouse,
}

/// Everything the value is decided from.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    pub platform: Platform,
    /// The browser's main pointer is coarse (`pointer: coarse`); only the Web looks at it.
    pub web_coarse_pointer: bool,
    /// Windows is in its tablet mode (a convertible without its keyboard); only Windows looks at it.
    pub windows_tablet_mode: bool,
    pub setting: Setting,
    pub evidence: Evidence,
}

/// The first value: what the machine says before any use.
pub const fn initial(platform: Platform, web_coarse_pointer: bool, windows_tablet_mode: bool) -> bool {
    match platform {
        Platform::Ios | Platform::Android => true,
        Platform::Web => web_coarse_pointer,
        Platform::Windows => windows_tablet_mode,
        Platform::Macos | Platform::Linux => false,
    }
}

/// **The value**: whether the application is used with fingers. The setting first (touch or mouse stands over the rest), then the use (the last input that came), then the
/// first value of the machine.
pub const fn is_touch(inputs: Inputs) -> bool {
    match inputs.setting {
        Setting::Touch => true,
        Setting::Mouse => false,
        Setting::Auto => match inputs.evidence {
            Evidence::Finger => true,
            Evidence::Mouse => false,
            Evidence::None => initial(inputs.platform, inputs.web_coarse_pointer, inputs.windows_tablet_mode),
        },
    }
}

// What the platform layers say of the machine (set when they know it; read by `current`).
static WEB_COARSE_POINTER: AtomicU8 = AtomicU8::new(0);
static WINDOWS_TABLET_MODE: AtomicU8 = AtomicU8::new(0);

/// The browser says whether its main pointer is coarse.
pub fn set_web_coarse_pointer(coarse: bool) {
    WEB_COARSE_POINTER.store(coarse as u8, Ordering::Relaxed);
}

/// Windows says whether it is in its tablet mode.
pub fn set_windows_tablet_mode(tablet: bool) {
    WINDOWS_TABLET_MODE.store(tablet as u8, Ordering::Relaxed);
}

// Whether the machine has a touch input at all (K0131, the user's decision of 2026-12-01: the bars of a narrow window go to the bottom only on a device that has touch). Not the use now
// (`now`, `current`: a mouse or a finger in use turns that): a stylus or a mouse used on a tablet does not move the bars. 0: ask the system; 1 / 2: a scenario's answer (true / false).
static DEVICE_TOUCH_OVERRIDE: AtomicU8 = AtomicU8::new(0);

/// For the scenarios: the machine has touch (`Some(true)`), has none (`Some(false)`), or the system answers (`None`, as in the application). Returns what it was.
pub fn set_device_touch_override(answer: Option<bool>) -> Option<bool> {
    let before = DEVICE_TOUCH_OVERRIDE.swap(
        match answer {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        },
        Ordering::Relaxed,
    );
    match before {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// **Whether this machine has a touch input** (a touch screen; not what is used now): iOS and Android always (a phone or a tablet is a touch device whatever is in use); Windows by its
/// own answer (`GetSystemMetrics(SM_DIGITIZER)`: the bits of an integrated or an external touch digitizer, and the digitizer ready: `NID_INTEGRATED_TOUCH` 0x1, `NID_EXTERNAL_TOUCH` 0x2,
/// `NID_READY` 0x80); macOS never (a Mac has no touch screen; an iPad app is the iOS build); Linux by the input devices the kernel lists (`/sys/class/input`: a device with the direct property
/// `INPUT_PROP_DIRECT` that reports multi-touch positions, `ABS_MT_POSITION_X`: a touch screen, not a touchpad, which is not direct, nor a pen tablet, which has no multi-touch);
/// the browser by `navigator.maxTouchPoints > 0` (it is more than 0 on a phone, a tablet and a PC with a touch screen, and 0 with a mouse alone). Asked at most every 5 seconds where
/// it is not a constant, so that a screen plugged in comes into use.
pub fn device_has_touch() -> bool {
    match DEVICE_TOUCH_OVERRIDE.load(Ordering::Relaxed) {
        1 => return true,
        2 => return false,
        _ => {}
    }
    system_has_touch(current_platform())
}

fn system_has_touch(platform: Platform) -> bool {
    match platform {
        Platform::Ios | Platform::Android => true,
        Platform::Macos => false,
        Platform::Windows => windows_has_touch(),
        Platform::Linux => cached_for_a_while(&LINUX_TOUCH, linux_has_touch),
        Platform::Web => cached_for_a_while(&WEB_TOUCH, web_has_touch),
    }
}

/// A value asked of the system at most every 5 seconds: (when it was asked in milliseconds, the answer).
static LINUX_TOUCH: std::sync::Mutex<(u64, bool)> = std::sync::Mutex::new((0, false));
static WEB_TOUCH: std::sync::Mutex<(u64, bool)> = std::sync::Mutex::new((0, false));

fn cached_for_a_while(cell: &std::sync::Mutex<(u64, bool)>, ask: fn() -> bool) -> bool {
    let now = crate::clock::unix_millis();
    let mut cached = cell.lock().unwrap_or_else(|e| e.into_inner());
    if cached.0 == 0 || now.saturating_sub(cached.0) >= 5000 {
        *cached = (now.max(1), ask());
    }
    cached.1
}

#[cfg(windows)]
fn windows_has_touch() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_DIGITIZER: i32 = 94;
    // SAFETY: a plain query of a system metric.
    digitizer_has_touch(unsafe { GetSystemMetrics(SM_DIGITIZER) })
}

#[cfg(not(windows))]
fn windows_has_touch() -> bool {
    false
}

/// The bits `GetSystemMetrics(SM_DIGITIZER)` gives (winuser.h): a touch digitizer, integrated (0x1) or external (0x2), that is ready (0x80).
pub const fn digitizer_has_touch(bits: i32) -> bool {
    const NID_INTEGRATED_TOUCH: i32 = 0x1;
    const NID_EXTERNAL_TOUCH: i32 = 0x2;
    const NID_READY: i32 = 0x80;
    bits & NID_READY != 0 && bits & (NID_INTEGRATED_TOUCH | NID_EXTERNAL_TOUCH) != 0
}

/// Whether one Linux input device is a touch screen, from its `properties` and its `capabilities/abs` (the hex words `/sys/class/input/inputN/` has, the highest first): the direct
/// property (`INPUT_PROP_DIRECT`, bit 1: a screen, not a pad) and `ABS_MT_POSITION_X` (the 53rd absolute axis, 0x35).
pub fn linux_device_is_touch_screen(properties: &str, abs: &str) -> bool {
    const INPUT_PROP_DIRECT: u64 = 1 << 1;
    const ABS_MT_POSITION_X: usize = 0x35;
    let props = properties.split_whitespace().last().and_then(|w| u64::from_str_radix(w, 16).ok()).unwrap_or(0);
    // The words are space separated, the lowest bits last: bit `n` is in the word `n / 64` from the end.
    let words: Vec<u64> = abs.split_whitespace().map(|w| u64::from_str_radix(w, 16).unwrap_or(0)).collect();
    let from_end = ABS_MT_POSITION_X / 64;
    let has_multi_touch = words.len() > from_end && (words[words.len() - 1 - from_end] >> (ABS_MT_POSITION_X % 64)) & 1 == 1;
    props & INPUT_PROP_DIRECT != 0 && has_multi_touch
}

#[cfg(target_os = "linux")]
fn linux_has_touch() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/input") else { return false };
    entries.flatten().any(|entry| {
        let dir = entry.path();
        if !entry.file_name().to_string_lossy().starts_with("input") {
            return false;
        }
        let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap_or_default();
        linux_device_is_touch_screen(&read("properties"), &read("capabilities/abs"))
    })
}

#[cfg(not(target_os = "linux"))]
fn linux_has_touch() -> bool {
    false
}

#[cfg(target_family = "wasm")]
fn web_has_touch() -> bool {
    let global = js_sys::global();
    js_sys::Reflect::get(&global, &"navigator".into())
        .ok()
        .and_then(|navigator| js_sys::Reflect::get(&navigator, &"maxTouchPoints".into()).ok())
        .and_then(|points| points.as_f64())
        .is_some_and(|points| points > 0.0)
}

#[cfg(not(target_family = "wasm"))]
fn web_has_touch() -> bool {
    false
}

/// The setting as it is kept now.
pub fn setting() -> Setting {
    Setting::parse(crate::settings::get(SETTING_KEY).as_deref())
}

/// For the scenarios: the setting is `touch` while this lives and `auto` after (also when the scenario fails), so that a scenario that works the window with a mouse's
/// events (the harness has them for everything but a finger) can still be used with fingers: the setting stands over the use of the window.
pub struct ForcedTouch;

impl ForcedTouch {
    pub fn new() -> Self {
        crate::settings::set(SETTING_KEY, Setting::Touch.value());
        ForcedTouch
    }
}

impl Default for ForcedTouch {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ForcedTouch {
    fn drop(&mut self) {
        crate::settings::set(SETTING_KEY, Setting::Auto.value());
    }
}

/// Whether Windows is in its tablet mode now (a convertible folded back or without its keyboard: `GetSystemMetrics(SM_CONVERTIBLESLATEMODE)` is 0 in the slate mode, on a
/// machine that has a tablet's digitizer, `SM_TABLETPC`). Read each time (a cheap call), so that a change of the mode follows at once; elsewhere what `set_windows_tablet_mode`
/// says (the scenarios).
#[cfg(windows)]
fn windows_tablet_mode() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_TABLETPC: i32 = 0x56;
    const SM_CONVERTIBLESLATEMODE: i32 = 0x2003;
    WINDOWS_TABLET_MODE.load(Ordering::Relaxed) != 0 || unsafe { GetSystemMetrics(SM_TABLETPC) != 0 && GetSystemMetrics(SM_CONVERTIBLESLATEMODE) == 0 }
}

#[cfg(not(windows))]
fn windows_tablet_mode() -> bool {
    WINDOWS_TABLET_MODE.load(Ordering::Relaxed) != 0
}

/// Whether the browser's main pointer is coarse now (`matchMedia('(pointer: coarse)').matches`; it changes when a mouse or a trackpad is attached to a tablet). Asked at most
/// once a second.
#[cfg(target_family = "wasm")]
fn web_coarse_pointer() -> bool {
    static LAST_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now = crate::clock::unix_millis();
    if now.saturating_sub(LAST_ASKED.load(Ordering::Relaxed)) >= 1000 || LAST_ASKED.load(Ordering::Relaxed) == 0 {
        LAST_ASKED.store(now.max(1), Ordering::Relaxed);
        let asked = (|| -> Option<bool> {
            let global = js_sys::global();
            let match_media: js_sys::Function = js_sys::Reflect::get(&global, &"matchMedia".into()).ok()?.dyn_into().ok()?;
            let list = match_media.call1(&global, &"(pointer: coarse)".into()).ok()?;
            js_sys::Reflect::get(&list, &"matches".into()).ok()?.as_bool()
        })();
        if let Some(coarse) = asked {
            set_web_coarse_pointer(coarse);
        }
    }
    WEB_COARSE_POINTER.load(Ordering::Relaxed) != 0
}

#[cfg(not(target_family = "wasm"))]
fn web_coarse_pointer() -> bool {
    WEB_COARSE_POINTER.load(Ordering::Relaxed) != 0
}

// What the use says, for the whole application (K0113, the design `tasks/doc/design/K0113-sizes.md`: one value for every window, so that the size of the buttons does not
// differ between windows): the last kind of input that came to any window. 0 nothing, 1 a finger (lifted), 2 a mouse.
static APP_EVIDENCE: AtomicU8 = AtomicU8::new(0);

#[cfg(not(target_family = "wasm"))]
fn touch_log_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("IBIS_TOUCH_LOG").is_some_and(|v| !v.is_empty() && v != "0"))
}

/// A window saw a finger lifted (`Finger`) or a mouse used (`Mouse`).
pub fn note_evidence(evidence: Evidence) {
    #[cfg(not(target_family = "wasm"))]
    let prev = if touch_log_enabled() { Some(app_evidence()) } else { None };
    APP_EVIDENCE.store(
        match evidence {
            Evidence::None => 0,
            Evidence::Finger => 1,
            Evidence::Mouse => 2,
        },
        Ordering::Relaxed,
    );
    #[cfg(not(target_family = "wasm"))]
    if let Some(prev) = prev {
        eprintln!(
            "[ibis-touch base] note_evidence {:?} -> {:?} setting={:?} now={}",
            prev,
            evidence,
            setting(),
            current(evidence),
        );
    }
}

/// What the use of the application says now.
pub fn app_evidence() -> Evidence {
    match APP_EVIDENCE.load(Ordering::Relaxed) {
        1 => Evidence::Finger,
        2 => Evidence::Mouse,
        _ => Evidence::None,
    }
}

/// **The value the application is drawn with**: the system, the setting and the use of the whole application.
pub fn now() -> bool {
    // Asked hundreds of times in a frame (every button's size), and what it reads (the setting: the settings file's path, its stamp) costs 10 microseconds or more: worked out once for a frame
    // (`begin_frame`), again when the use, or a setting this process changes, moves meanwhile. A change of the settings file by another process shows from the next frame.
    let evidence = APP_EVIDENCE.load(Ordering::Relaxed);
    let key = (FRAME.load(Ordering::Relaxed), crate::settings::changes(), evidence);
    let mut cached = NOW_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match *cached {
        Some((k, value)) if k == key => value,
        _ => {
            let value = current(app_evidence());
            *cached = Some((key, value));
            value
        }
    }
}

static FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
type NowKey = (u64, u64, u8);
static NOW_CACHE: std::sync::Mutex<Option<(NowKey, bool)>> = std::sync::Mutex::new(None);

/// A frame begins (the editor's render): `now` is worked out again for it.
pub fn begin_frame() {
    FRAME.fetch_add(1, Ordering::Relaxed);
}

/// For the scenarios (each starts as a new run): no use so far, the setting at its default, and the platform's word of the machine forgotten.
pub fn reset_for_test() {
    reset_evidence();
    WEB_COARSE_POINTER.store(0, Ordering::Relaxed);
    WINDOWS_TABLET_MODE.store(0, Ordering::Relaxed);
    crate::settings::remove(SETTING_KEY);
}

/// For the scenarios (a new window starts as a new run): no use so far.
pub fn reset_evidence() {
    note_evidence(Evidence::None);
}

/// **The table of the smallest size, in logical pixels (pt, dp, epx, CSS px), of what a finger presses, for each system (K0113 R1: the one place; nothing else writes 40, 44 or 48).**
/// Today every system has 40 (the user's decision of 2026-11-29: Apple's 44 pt is too large for this application, and Material's 48 dp is not taken either). The published values, for the day
/// the decision (board d-K0113-target-size) goes to them; to change the answer change the rows here and nothing else (`touch_reach` and every part below ask `min_target`):
///  - iOS, iPadOS: 44 pt default (28 pt minimum). Apple, Human Interface Guidelines, Accessibility, "Offer sufficiently sized controls".
///  - Android, Chrome OS: 48 dp. Android Developers, "Make apps more accessible" (touch target at least 48dp x 48dp; Material 3 the same).
///  - Windows: 7.5 mm square = 40 x 40 epx at 135 PPI and scale 1.0. Microsoft Learn, "Guidelines for targeting".
///  - macOS: 28 pt default (a pointer system; the row is for a "touch" setting on a Mac, K0113 R7). Linux: no published value (Windows's is taken). Web: follows the browser's system.
pub const fn default_target(platform: Platform) -> f32 {
    match platform {
        Platform::Ios => 40.0,
        Platform::Android => 40.0,
        Platform::Windows => 40.0,
        Platform::Macos => 40.0,
        Platform::Linux => 40.0,
        Platform::Web => 40.0,
    }
}

// The system the table is read for: this build's, or the one a scenario asked for (0: this build's; else the number of the platform + 1).
static PLATFORM_OVERRIDE: AtomicU8 = AtomicU8::new(0);

const ALL_PLATFORMS: [Platform; 6] = [Platform::Ios, Platform::Android, Platform::Web, Platform::Windows, Platform::Macos, Platform::Linux];

/// For the scenarios (K0113): read the size table as `platform` (`None`: as this build's own system, as in the application). Returns what it was. Like `set_device_touch_override`.
pub fn set_platform_override(platform: Option<Platform>) -> Option<Platform> {
    let new = platform.map_or(0, |p| ALL_PLATFORMS.iter().position(|x| *x == p).unwrap_or(0) as u8 + 1);
    match PLATFORM_OVERRIDE.swap(new, Ordering::Relaxed) {
        0 => None,
        n => ALL_PLATFORMS.get(n as usize - 1).copied(),
    }
}

/// For the scenarios: read the size table as `platform` until the guard is dropped (then as before).
pub struct PlatformOverride(Option<Platform>);

impl PlatformOverride {
    pub fn new(platform: Platform) -> Self {
        Self(set_platform_override(Some(platform)))
    }
}

impl Drop for PlatformOverride {
    fn drop(&mut self) {
        set_platform_override(self.0);
    }
}

/// The system whose row of the table is read: the override, else this build's.
pub fn size_platform() -> Platform {
    match PLATFORM_OVERRIDE.load(Ordering::Relaxed) {
        0 => current_platform(),
        n => ALL_PLATFORMS.get(n as usize - 1).copied().unwrap_or_else(current_platform),
    }
}

/// **Whether a hover (a move with no button pressed) turns the window to a mouse's on this system (K0131 K2(5), K9: the one decision; the user's answer to d-K0131-phone-hover changes this row and the
/// test's `HOVER` table together).** Today it does on every system (the 2026-11-30 decision: the hover or a right click is the mouse). Answer A is `false` for iOS and Android: a phone keeps the finger's
/// sizes however a stylus or a mouse hovers.
pub const fn hover_is_a_mouse(platform: Platform) -> bool {
    match platform {
        Platform::Ios | Platform::Android | Platform::Web | Platform::Windows | Platform::Macos | Platform::Linux => true,
    }
}

/// [`hover_is_a_mouse`] for the system whose row is read (this build's, or a scenario's `PlatformOverride`).
pub fn hover_makes_a_mouse() -> bool {
    hover_is_a_mouse(size_platform())
}

/// The times and distances that tell a tap, a double tap and a long press apart, for one system (K0116 Q2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    /// A second tap within this of the first (and within `multi_tap_slop` of it) is a double tap.
    pub multi_tap_interval_ms: u64,
    /// The third tap of a triple within this of the second.
    pub repeat_interval_ms: u64,
    /// How far (logical px) the second tap may be from the first.
    pub multi_tap_slop: f32,
    /// A finger that moves less than this is still (a tap or a long press); more is a drag.
    pub tap_slop: f32,
    /// A finger held still this long is the long press (the right click).
    pub long_press_ms: u64,
}

/// **The table of the gesture values for each system (K0116 Q2, the one place).** Today every system has what gpui's `GestureTuning` has had (500 ms long press, 400 ms double tap, 16 px, 8 px:
/// the decision B of d-K0116-touch-timing). The published values, for the day the decision goes to them (change the rows here and the test's `GESTURES` table together):
///  - iOS: long press 0.5 s, allowable movement 10 pt (Apple, `UILongPressGestureRecognizer.minimumPressDuration` and `allowableMovement`). The double tap's interval has no published value (measure it on a device).
///  - Android: long press 400 ms (`ViewConfiguration.DEFAULT_LONG_PRESS_TIMEOUT`), touch slop 8 dp (`TOUCH_SLOP`), double tap 300 ms (`DOUBLE_TAP_TIMEOUT`), second tap within 100 dp (`DOUBLE_TAP_SLOP`).
pub const fn gesture_for(platform: Platform) -> Gesture {
    let same = Gesture { multi_tap_interval_ms: 400, repeat_interval_ms: 650, multi_tap_slop: 16.0, tap_slop: 8.0, long_press_ms: 500 };
    match platform {
        Platform::Ios | Platform::Android | Platform::Web | Platform::Windows | Platform::Macos | Platform::Linux => same,
    }
}

/// The gesture values of the system whose row is read (this build's, or the scenario's `PlatformOverride`).
pub fn gesture() -> Gesture {
    gesture_for(size_platform())
}

/// The smallest size of what a finger presses (K0113 D): this system's row of [`default_target`].
pub fn min_target() -> f32 {
    default_target(size_platform())
}

/// How far a finger's press may lie from the edge of a thing that is smaller than a finger and still take hold of it (a selected shape and its handles, a splitter's line, a text
/// selection's handle): half the target to each side, so the whole is [`min_target`] across. Derived, never written as a number (K0113 R2).
pub fn touch_reach() -> f32 {
    min_target() / 2.0
}

/// The height of a button, a text field and a row of a list with fingers (K0148 item 1, the user's decision 2026-12-02: 36; the finger's target `min_target` stays 40 where it is a width or a hit
/// size, and the toolbar and the formula bar are `TOUCH_TOOLBAR_HEIGHT`). One place: the parts ask `control_height`, `bar_height` and `toolbar_height`, no part writes 36 or 40 itself.
pub const TOUCH_CONTROL_HEIGHT: f32 = 36.0;
/// The height of the menu bar, the status bar and the sheet tabs' row with fingers (K0148 items 2, 5, 6).
pub const TOUCH_BAR_HEIGHT: f32 = 36.0;
/// The height of the toolbar's row and of the formula bar with fingers (K0148 items 1, 7).
pub const TOUCH_TOOLBAR_HEIGHT: f32 = 40.0;
/// The height of the menu bar's row with fingers (K0153 item 2, the user's decision 2026-12-03: 40; K0148 item 2 had made it 36, K0133 had it 40). Its buttons fill the row.
pub const TOUCH_MENU_BAR_HEIGHT: f32 = 40.0;

/// The height of a button, a field or a row: `mouse` (not changed) or, with fingers, at least [`TOUCH_CONTROL_HEIGHT`].
pub fn control_height(mouse: f32) -> f32 {
    if now() { mouse.max(TOUCH_CONTROL_HEIGHT) } else { mouse }
}

/// The height of the menu bar's row: `mouse` (not changed) or, with fingers, at least [`TOUCH_MENU_BAR_HEIGHT`].
pub fn menu_bar_height(mouse: f32) -> f32 {
    if now() { mouse.max(TOUCH_MENU_BAR_HEIGHT) } else { mouse }
}

/// The height of a bar (the status bar, the sheet tabs): `mouse` or, with fingers, at least [`TOUCH_BAR_HEIGHT`].
pub fn bar_height(mouse: f32) -> f32 {
    if now() { mouse.max(TOUCH_BAR_HEIGHT) } else { mouse }
}

/// The height of the toolbar's row or the formula bar: `mouse` or, with fingers, at least [`TOUCH_TOOLBAR_HEIGHT`].
pub fn toolbar_height(mouse: f32) -> f32 {
    if now() { mouse.max(TOUCH_TOOLBAR_HEIGHT) } else { mouse }
}

/// The size of a control: `mouse` (what it is with a mouse; not changed) or, when the application is used with fingers, at least [`min_target`].
pub fn control_size(mouse: f32) -> f32 {
    if now() { mouse.max(min_target()) } else { mouse }
}

/// The value for this machine, the setting as kept and the `evidence` of the use of the window asking.
pub fn current(evidence: Evidence) -> bool {
    is_touch(Inputs {
        platform: current_platform(),
        web_coarse_pointer: web_coarse_pointer(),
        windows_tablet_mode: windows_tablet_mode(),
        setting: setting(),
        evidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The device answer of each system (K0131, 2026-12-01): phones always, a Mac never; the others by their own answers (`digitizer_has_touch`, `linux_device_is_touch_screen`).
    #[test]
    fn the_device_answer_by_system() {
        assert!(system_has_touch(Platform::Ios));
        assert!(system_has_touch(Platform::Android));
        assert!(!system_has_touch(Platform::Macos));
        // The override stands over the system (the scenarios), and goes back.
        let before = set_device_touch_override(Some(true));
        assert!(device_has_touch());
        set_device_touch_override(Some(false));
        assert!(!device_has_touch());
        set_device_touch_override(before);
    }

    /// The Windows digitizer bits: a touch digitizer that is ready (not a pen alone, not one that is not ready).
    #[test]
    fn the_windows_digitizer_bits_say_touch() {
        assert!(digitizer_has_touch(0x1 | 0x80));
        assert!(digitizer_has_touch(0x2 | 0x80 | 0x40));
        assert!(!digitizer_has_touch(0x4 | 0x80), "a pen alone");
        assert!(!digitizer_has_touch(0x1), "touch but not ready");
        assert!(!digitizer_has_touch(0));
    }

    /// A Linux touch screen (the direct property and multi-touch positions) and what is not one: a touchpad (not direct), a pen tablet (direct, no multi-touch), a mouse.
    #[test]
    fn a_linux_touch_screen_is_direct_and_multitouch() {
        let abs = |bits: &[u32]| format!("{:x}", bits.iter().fold(0u64, |all, b| all | 1 << b));
        let multi_touch = abs(&[0, 1, 0x2f, 0x35, 0x36, 0x39]);
        let pen = abs(&[0, 1, 0x18]);
        assert!(linux_device_is_touch_screen("2", &multi_touch), "a touch screen");
        assert!(linux_device_is_touch_screen("2", &format!("0 {multi_touch}")), "the same with a higher word of zeros");
        assert!(!linux_device_is_touch_screen("5", &multi_touch), "a touchpad (pointer, buttonpad: not direct)");
        assert!(!linux_device_is_touch_screen("2", &pen), "a pen tablet: direct, no multi-touch");
        assert!(!linux_device_is_touch_screen("0", ""), "a mouse");
    }

    const PLATFORMS: [Platform; 6] = [Platform::Ios, Platform::Android, Platform::Web, Platform::Windows, Platform::Macos, Platform::Linux];

    /// K0113 A01: the value for every combination of the system, the browser's pointer, Windows' tablet mode, the setting and the use: a table.
    #[test]
    fn the_value_for_every_combination() {
        for platform in PLATFORMS {
            for coarse in [false, true] {
                for tablet in [false, true] {
                    for setting in [Setting::Auto, Setting::Touch, Setting::Mouse] {
                        for evidence in [Evidence::None, Evidence::Finger, Evidence::Mouse] {
                            let got = is_touch(Inputs { platform, web_coarse_pointer: coarse, windows_tablet_mode: tablet, setting, evidence });
                            let first = match platform {
                                Platform::Ios | Platform::Android => true,
                                Platform::Web => coarse,
                                Platform::Windows => tablet,
                                Platform::Macos | Platform::Linux => false,
                            };
                            let want = match (setting, evidence) {
                                (Setting::Touch, _) => true,
                                (Setting::Mouse, _) => false,
                                (Setting::Auto, Evidence::Finger) => true,
                                (Setting::Auto, Evidence::Mouse) => false,
                                (Setting::Auto, Evidence::None) => first,
                            };
                            assert_eq!(got, want, "{platform:?} coarse={coarse} tablet={tablet} {setting:?} {evidence:?}");
                        }
                    }
                }
            }
        }
    }

    /// K0113 A02, A05: the first values: the phones are touch, the computers (macOS, Linux) are mouse, before any use.
    #[test]
    fn the_first_value_of_each_system() {
        let first = |platform| is_touch(Inputs { platform, web_coarse_pointer: false, windows_tablet_mode: false, setting: Setting::Auto, evidence: Evidence::None });
        assert!(first(Platform::Ios) && first(Platform::Android));
        assert!(!first(Platform::Macos) && !first(Platform::Linux) && !first(Platform::Web) && !first(Platform::Windows));
        assert!(initial(Platform::Web, true, false) && initial(Platform::Windows, false, true));
    }

    /// K0113 C07: a value that is missing, empty, or not one of the three is auto; the three are read as they are written.
    #[test]
    fn a_setting_that_is_not_known_is_auto() {
        assert_eq!(Setting::parse(None), Setting::Auto);
        assert_eq!(Setting::parse(Some("")), Setting::Auto);
        assert_eq!(Setting::parse(Some("foo")), Setting::Auto);
        assert_eq!(Setting::parse(Some("TOUCH")), Setting::Auto, "the values are as written: lower case");
        assert_eq!(Setting::parse(Some("touch")), Setting::Touch);
        assert_eq!(Setting::parse(Some(" mouse ")), Setting::Mouse);
        assert_eq!(Setting::parse(Some("auto")), Setting::Auto);
        for setting in [Setting::Auto, Setting::Touch, Setting::Mouse] {
            assert_eq!(Setting::parse(Some(setting.value())), setting);
        }
    }

    /// K0113 C06: the key follows the naming rule: `{scope}.{area}.{name}`, each part in kebab-case.
    #[test]
    fn the_key_follows_the_naming_rule() {
        let parts: Vec<&str> = SETTING_KEY.split('.').collect();
        assert_eq!(parts.len(), 3, "{SETTING_KEY}");
        assert!(parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c == '-')), "{SETTING_KEY}");
    }

    /// Every system, with the decided value (today the user's 40 everywhere, 2026-11-29) and the published one (the sources are in `default_target`'s comment).
    const TABLE: [(Platform, f32, f32); 6] = [
        (Platform::Ios, 40.0, 44.0),
        (Platform::Android, 40.0, 48.0),
        (Platform::Windows, 40.0, 40.0),
        (Platform::Macos, 40.0, 28.0),
        (Platform::Linux, 40.0, 40.0),
        (Platform::Web, 40.0, 40.0),
    ];

    fn platform_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// K0113 S1: each system's row of the table is the value that was decided for it (the one place; the answer to d-K0113-target-size changes these rows and this test's table together).
    #[test]
    fn k0113_s1_the_default_target_of_each_os_is_the_decided_value() {
        for (platform, decided, _) in TABLE {
            assert_eq!(default_target(platform), decided, "{platform:?}");
        }
    }

    /// K0113 S1 for answer A: the rows are the published values (iOS 44, Android 48, Windows 40; macOS and Linux and Web as `default_target` says). Fails while the answer is B.
    #[test]
    #[ignore = "K0113: only when the decision d-K0113-target-size is A (the published values)"]
    fn k0113_s1_the_default_target_of_each_os_is_the_published_value() {
        for (platform, _, published) in TABLE {
            if matches!(platform, Platform::Ios | Platform::Android | Platform::Windows) {
                assert_eq!(default_target(platform), published, "{platform:?}");
            }
        }
    }

    const fn g(t: u64, r: u64, ms: f32, ts: f32, lp: u64) -> Gesture {
        Gesture { multi_tap_interval_ms: t, repeat_interval_ms: r, multi_tap_slop: ms, tap_slop: ts, long_press_ms: lp }
    }

    const GESTURES: [(Platform, Gesture, Gesture); 6] = {
        // (system, decided, published: only the fields that have a published value are compared; the others are copied from the decided)
        [
            (Platform::Ios, g(400, 650, 16.0, 8.0, 500), g(400, 650, 16.0, 10.0, 500)),
            (Platform::Android, g(400, 650, 16.0, 8.0, 500), g(300, 650, 100.0, 8.0, 400)),
            (Platform::Windows, g(400, 650, 16.0, 8.0, 500), g(400, 650, 16.0, 8.0, 500)),
            (Platform::Macos, g(400, 650, 16.0, 8.0, 500), g(400, 650, 16.0, 8.0, 500)),
            (Platform::Linux, g(400, 650, 16.0, 8.0, 500), g(400, 650, 16.0, 8.0, 500)),
            (Platform::Web, g(400, 650, 16.0, 8.0, 500), g(400, 650, 16.0, 8.0, 500)),
        ]
    };

    /// K0116 J11: each system's gesture row is the value decided for it (B: what it has been).
    #[test]
    fn k0116_j11_the_gesture_values_of_each_os_are_the_decided_ones() {
        for (platform, decided, _) in GESTURES {
            assert_eq!(gesture_for(platform), decided, "{platform:?}");
        }
    }

    /// K0116 J11 for answer A: the published values (Android 400 ms / 300 ms / 100 dp, iOS 10 pt). Fails while the answer is B.
    #[test]
    #[ignore = "K0116: only when the decision d-K0116-touch-timing is A (the published values)"]
    fn k0116_j11_the_gesture_values_of_each_os_are_the_published_ones() {
        for (platform, _, published) in GESTURES {
            if matches!(platform, Platform::Ios | Platform::Android) {
                assert_eq!(gesture_for(platform), published, "{platform:?}");
            }
        }
    }

    /// K0113 S2: `min_target()` reads the row of the system it is asked for (the override), and the derived reach is half of it; the override goes back when its guard is dropped.
    #[test]
    fn k0113_s2_min_target_follows_the_platform() {
        let _lock = platform_lock();
        assert_eq!(size_platform(), current_platform());
        assert_eq!(min_target(), default_target(current_platform()));
        for (platform, ..) in TABLE {
            let _forced = PlatformOverride::new(platform);
            assert_eq!(size_platform(), platform);
            assert_eq!(min_target(), default_target(platform), "{platform:?}");
            assert_eq!(touch_reach(), default_target(platform) / 2.0, "{platform:?}");
        }
        assert_eq!(set_platform_override(Some(Platform::Android)), None);
        assert_eq!(set_platform_override(None), Some(Platform::Android));
        assert_eq!(size_platform(), current_platform());
    }

    /// K0131 decision table: (system, decided, answer A).
    const HOVER: [(Platform, bool, bool); 6] = [
        (Platform::Ios, true, false),
        (Platform::Android, true, false),
        (Platform::Windows, true, true),
        (Platform::Macos, true, true),
        (Platform::Linux, true, true),
        (Platform::Web, true, true),
    ];

    /// K0131 K9 (the decided answer): every system's hover is a mouse's.
    #[test]
    fn k0131_hover_is_a_mouse_on_every_system_as_decided() {
        for (platform, decided, _) in HOVER {
            assert_eq!(hover_is_a_mouse(platform), decided, "{platform:?}");
        }
    }

    /// K0131 K9 for answer A: a phone's hover is not a mouse. Fails while the answer is the decided one.
    #[test]
    #[ignore = "K0131: only when the decision d-K0131-phone-hover is A (a phone keeps the finger's sizes)"]
    fn k0131_hover_is_not_a_mouse_on_a_phone_for_answer_a() {
        for (platform, _, a) in HOVER {
            assert_eq!(hover_is_a_mouse(platform), a, "{platform:?}");
        }
    }
}
