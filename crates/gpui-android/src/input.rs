// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Platform-independent Android pointer, hardware keyboard, cursor, DPI, and window state logic
//! for tablet & Chromebook support (GitHub issue #435 Stage 1a).
//!
//! Kept outside `#[cfg(target_os = "android")]` so every state transition and edge case is
//! unit-tested directly on desktop hosts as well as compiled for Android targets.

use gpui::{
    Bounds, CursorStyle, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels, PlatformInput, ScrollDelta,
    ScrollWheelEvent, Size, TouchPhase, WindowBounds, point, px,
};

/// Lines scrolled per Android `AXIS_VSCROLL` / `AXIS_HSCROLL` unit (matches Windows/Linux desktop 3 lines/notch).
pub const SCROLL_LINES_PER_UNIT: f32 = 3.0;
/// Maximum interval (ms) between clicks to increment `click_count`.
pub const DOUBLE_CLICK_INTERVAL_MS: i64 = 500;
/// Maximum pointer movement (logical px) between clicks to keep `click_count`.
pub const DOUBLE_CLICK_SLOP_PX: f32 = 8.0;
/// Default fallback activity title when an empty string is passed.
pub const DEFAULT_WINDOW_TITLE: &str = "ibisOffice";

// Android `PointerIcon` system type constants (API 24+, minSdkVersion is 26).
pub const POINTER_ICON_NULL: i32 = 0;
pub const POINTER_ICON_DEFAULT: i32 = 1000;
pub const POINTER_ICON_CONTEXT_MENU: i32 = 1001;
pub const POINTER_ICON_HAND: i32 = 1002;
pub const POINTER_ICON_CROSSHAIR: i32 = 1007;
pub const POINTER_ICON_TEXT: i32 = 1008;
pub const POINTER_ICON_VERTICAL_TEXT: i32 = 1009;
pub const POINTER_ICON_ALIAS: i32 = 1010;
pub const POINTER_ICON_COPY: i32 = 1011;
pub const POINTER_ICON_NO_DROP: i32 = 1012;
pub const POINTER_ICON_ALL_SCROLL: i32 = 1013;
pub const POINTER_ICON_HORIZONTAL_DOUBLE_ARROW: i32 = 1014;
pub const POINTER_ICON_VERTICAL_DOUBLE_ARROW: i32 = 1015;
pub const POINTER_ICON_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW: i32 = 1016;
pub const POINTER_ICON_TOP_LEFT_DIAGONAL_DOUBLE_ARROW: i32 = 1017;
pub const POINTER_ICON_GRAB: i32 = 1020;
pub const POINTER_ICON_GRABBING: i32 = 1021;

// Android `AKEYCODE_*` stable NDK ABI constants.
pub const AKEYCODE_0: u32 = 7;
pub const AKEYCODE_9: u32 = 16;
pub const AKEYCODE_DPAD_UP: u32 = 19;
pub const AKEYCODE_DPAD_DOWN: u32 = 20;
pub const AKEYCODE_DPAD_LEFT: u32 = 21;
pub const AKEYCODE_DPAD_RIGHT: u32 = 22;
pub const AKEYCODE_A: u32 = 29;
pub const AKEYCODE_Z: u32 = 54;
pub const AKEYCODE_COMMA: u32 = 55;
pub const AKEYCODE_PERIOD: u32 = 56;
pub const AKEYCODE_TAB: u32 = 61;
pub const AKEYCODE_SPACE: u32 = 62;
pub const AKEYCODE_ENTER: u32 = 66;
pub const AKEYCODE_DEL: u32 = 67;
pub const AKEYCODE_GRAVE: u32 = 68;
pub const AKEYCODE_MINUS: u32 = 69;
pub const AKEYCODE_EQUALS: u32 = 70;
pub const AKEYCODE_LEFT_BRACKET: u32 = 71;
pub const AKEYCODE_RIGHT_BRACKET: u32 = 72;
pub const AKEYCODE_BACKSLASH: u32 = 73;
pub const AKEYCODE_SEMICOLON: u32 = 74;
pub const AKEYCODE_APOSTROPHE: u32 = 75;
pub const AKEYCODE_SLASH: u32 = 76;
pub const AKEYCODE_AT: u32 = 77;
pub const AKEYCODE_PLUS: u32 = 81;
pub const AKEYCODE_PAGE_UP: u32 = 92;
pub const AKEYCODE_PAGE_DOWN: u32 = 93;
pub const AKEYCODE_ESCAPE: u32 = 111;
pub const AKEYCODE_FORWARD_DEL: u32 = 112;
pub const AKEYCODE_MOVE_HOME: u32 = 122;
pub const AKEYCODE_MOVE_END: u32 = 123;
pub const AKEYCODE_INSERT: u32 = 124;
pub const AKEYCODE_F1: u32 = 131;
pub const AKEYCODE_F12: u32 = 142;
pub const AKEYCODE_NUMPAD_0: u32 = 144;
pub const AKEYCODE_NUMPAD_9: u32 = 153;
pub const AKEYCODE_NUMPAD_DIVIDE: u32 = 154;
pub const AKEYCODE_NUMPAD_MULTIPLY: u32 = 155;
pub const AKEYCODE_NUMPAD_SUBTRACT: u32 = 156;
pub const AKEYCODE_NUMPAD_ADD: u32 = 157;
pub const AKEYCODE_NUMPAD_DOT: u32 = 158;
pub const AKEYCODE_NUMPAD_COMMA: u32 = 159;
pub const AKEYCODE_NUMPAD_ENTER: u32 = 160;
pub const AKEYCODE_NUMPAD_EQUALS: u32 = 161;
pub const AKEYCODE_NUMPAD_LEFT_PAREN: u32 = 162;
pub const AKEYCODE_NUMPAD_RIGHT_PAREN: u32 = 163;
pub const AKEYCODE_YEN: u32 = 216;
pub const AKEYCODE_RO: u32 = 217;

/// Android `MotionEvent` tool type abstraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidToolType {
    Unknown,
    Finger,
    Stylus,
    Mouse,
    Eraser,
    Palm,
}

/// Android `InputEvent` source abstraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidInputSource {
    Touchscreen,
    Mouse,
    MouseRelative,
    Touchpad,
    Stylus,
    BluetoothStylus,
    Other,
}

/// High-level pointer routing classification (G3-1 / R04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    /// Finger touch on a touchscreen: routed to GPUI's `TouchEvent` recognizer + pinch + soft keyboard tap check.
    Touch,
    /// Mouse or trackpad: routed to GPUI's `Mouse*` / `ScrollWheel` events; never arms soft keyboard.
    Mouse,
    /// Stylus / eraser: routed to GPUI's `Mouse*` events for precise selection/dragging; short tap without hardware keyboard may still arm soft keyboard.
    Stylus,
    /// Palm rejection: dropped without emitting events.
    Ignore,
}

/// Classify a motion event's pointer from its Android `ToolType` and `Source` (G3-1).
pub fn classify_pointer(tool: AndroidToolType, source: AndroidInputSource) -> PointerKind {
    match tool {
        AndroidToolType::Palm => PointerKind::Ignore,
        AndroidToolType::Mouse => PointerKind::Mouse,
        AndroidToolType::Stylus | AndroidToolType::Eraser => PointerKind::Stylus,
        AndroidToolType::Finger => match source {
            // ChromeOS trackpad click/drag may report SOURCE_MOUSE with TOOL_TYPE_FINGER.
            AndroidInputSource::Mouse | AndroidInputSource::MouseRelative => PointerKind::Mouse,
            _ => PointerKind::Touch,
        },
        AndroidToolType::Unknown => match source {
            AndroidInputSource::Mouse
            | AndroidInputSource::MouseRelative
            | AndroidInputSource::Touchpad => PointerKind::Mouse,
            AndroidInputSource::Stylus | AndroidInputSource::BluetoothStylus => PointerKind::Stylus,
            _ => PointerKind::Touch,
        },
    }
}

/// Android `MotionEvent` action button abstraction (G3-3 / R06).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidButton {
    Primary,
    Secondary,
    Tertiary,
    Back,
    Forward,
    StylusPrimary,
    StylusSecondary,
    Unknown,
}

/// Bitmask mirroring Android `AMOTION_EVENT_BUTTON_*`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AndroidButtonMask(pub u32);

impl AndroidButtonMask {
    pub const PRIMARY: u32 = 1 << 0;
    pub const SECONDARY: u32 = 1 << 1;
    pub const TERTIARY: u32 = 1 << 2;
    pub const BACK: u32 = 1 << 3;
    pub const FORWARD: u32 = 1 << 4;
    pub const STYLUS_PRIMARY: u32 = 1 << 5;
    pub const STYLUS_SECONDARY: u32 = 1 << 6;

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn to_gpui_buttons(self) -> Vec<MouseButton> {
        let mut out = Vec::new();
        if self.0 & Self::PRIMARY != 0 {
            out.push(MouseButton::Left);
        }
        if self.0 & (Self::SECONDARY | Self::STYLUS_PRIMARY) != 0 {
            out.push(MouseButton::Right);
        }
        if self.0 & (Self::TERTIARY | Self::STYLUS_SECONDARY) != 0 {
            out.push(MouseButton::Middle);
        }
        if self.0 & Self::BACK != 0 {
            out.push(MouseButton::Navigate(NavigationDirection::Back));
        }
        if self.0 & Self::FORWARD != 0 {
            out.push(MouseButton::Navigate(NavigationDirection::Forward));
        }
        out
    }
}

pub fn map_android_button(button: AndroidButton) -> Option<MouseButton> {
    match button {
        AndroidButton::Primary => Some(MouseButton::Left),
        AndroidButton::Secondary | AndroidButton::StylusPrimary => Some(MouseButton::Right),
        AndroidButton::Tertiary | AndroidButton::StylusSecondary => Some(MouseButton::Middle),
        AndroidButton::Back => Some(MouseButton::Navigate(NavigationDirection::Back)),
        AndroidButton::Forward => Some(MouseButton::Navigate(NavigationDirection::Forward)),
        AndroidButton::Unknown => None,
    }
}

/// Motion action relevant to mouse / trackpad / stylus pointer routing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerAction {
    Down,
    Move,
    Up,
    Cancel,
    HoverEnter,
    HoverMove,
    HoverExit,
    ButtonPress,
    ButtonRelease,
    Scroll,
}

/// Sanitized input payload for [`PointerTracker::handle`].
#[derive(Clone, Copy, Debug)]
pub struct PointerEventData {
    pub action: PointerAction,
    pub raw_x: f32,
    pub raw_y: f32,
    pub scale: f32,
    pub action_button: AndroidButton,
    pub button_mask: AndroidButtonMask,
    pub vscroll: f32,
    pub hscroll: f32,
    pub modifiers: Modifiers,
    pub event_time_ms: i64,
}

/// Output emitted by [`PointerTracker::handle`].
#[derive(Debug)]
pub enum PointerOutput {
    HoverChanged(bool),
    Input(PlatformInput),
}

fn button_bit(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => 1 << 0,
        MouseButton::Right => 1 << 1,
        MouseButton::Middle => 1 << 2,
        MouseButton::Navigate(NavigationDirection::Back) => 1 << 3,
        MouseButton::Navigate(NavigationDirection::Forward) => 1 << 4,
    }
}

const ORDERED_BUTTONS: [MouseButton; 5] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Navigate(NavigationDirection::Back),
    MouseButton::Navigate(NavigationDirection::Forward),
];

/// Stateful converter from Android mouse/trackpad/stylus `MotionEvent` streams into GPUI inputs.
///
/// Deduplicates Android API 23+ paired `ACTION_DOWN` + `ACTION_BUTTON_PRESS` and
/// `ACTION_BUTTON_RELEASE` + `ACTION_UP` sequences, tracks simultaneous multi-button presses
/// without missed releases, tracks hover state for `is_hovered()`, and computes `click_count`
/// from the OS event timestamp.
#[derive(Clone, Debug, Default)]
pub struct PointerTracker {
    hovered: bool,
    pressed_mask: u8,
    last_click: Option<(MouseButton, (f32, f32), i64, usize)>,
}

impl PointerTracker {
    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn pressed_button(&self) -> Option<MouseButton> {
        ORDERED_BUTTONS
            .into_iter()
            .find(|&b| self.pressed_mask & button_bit(b) != 0)
    }

    pub fn is_pressed(&self, button: MouseButton) -> bool {
        self.pressed_mask & button_bit(button) != 0
    }

    fn next_click_count(&mut self, button: MouseButton, pos: (f32, f32), time_ms: i64) -> usize {
        let count = match self.last_click {
            Some((prev_btn, prev_pos, prev_time, prev_count))
                if prev_btn == button
                    && time_ms >= prev_time
                    && time_ms - prev_time <= DOUBLE_CLICK_INTERVAL_MS
                    && ((pos.0 - prev_pos.0).powi(2) + (pos.1 - prev_pos.1).powi(2)).sqrt()
                        <= DOUBLE_CLICK_SLOP_PX =>
            {
                prev_count.saturating_add(1)
            }
            _ => 1,
        };
        self.last_click = Some((button, pos, time_ms, count));
        count
    }

    fn current_click_count(&self, button: MouseButton) -> usize {
        match self.last_click {
            Some((prev_btn, _, _, count)) if prev_btn == button => count,
            _ => 1,
        }
    }

    fn set_hovered(&mut self, next: bool, out: &mut Vec<PointerOutput>) {
        if self.hovered != next {
            self.hovered = next;
            out.push(PointerOutput::HoverChanged(next));
        }
    }

    fn press_button(
        &mut self,
        button: MouseButton,
        pos: (f32, f32),
        modifiers: Modifiers,
        time_ms: i64,
        out: &mut Vec<PointerOutput>,
    ) {
        let bit = button_bit(button);
        if self.pressed_mask & bit != 0 {
            return;
        }
        self.pressed_mask |= bit;
        let click_count = self.next_click_count(button, pos, time_ms);
        out.push(PointerOutput::Input(PlatformInput::MouseDown(
            MouseDownEvent {
                button,
                position: point(px(pos.0), px(pos.1)),
                modifiers,
                click_count,
                first_mouse: false,
            },
        )));
    }

    fn release_button(
        &mut self,
        button: MouseButton,
        pos: (f32, f32),
        modifiers: Modifiers,
        out: &mut Vec<PointerOutput>,
    ) {
        let bit = button_bit(button);
        if self.pressed_mask & bit == 0 {
            return;
        }
        self.pressed_mask &= !bit;
        let click_count = self.current_click_count(button);
        out.push(PointerOutput::Input(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: point(px(pos.0), px(pos.1)),
            modifiers,
            click_count,
        })));
    }

    pub fn handle(&mut self, ev: PointerEventData) -> Vec<PointerOutput> {
        let mut out = Vec::new();
        if !ev.raw_x.is_finite() || !ev.raw_y.is_finite() {
            return out;
        }
        let scale = sanitize_scale_factor(ev.scale, 1.0);
        let pos = (ev.raw_x / scale, ev.raw_y / scale);
        if !pos.0.is_finite() || !pos.1.is_finite() {
            return out;
        }
        let position = point(px(pos.0), px(pos.1));

        match ev.action {
            PointerAction::HoverEnter | PointerAction::HoverMove => {
                self.set_hovered(true, &mut out);
                out.push(PointerOutput::Input(PlatformInput::MouseMove(
                    MouseMoveEvent {
                        position,
                        pressed_button: self.pressed_button(),
                        modifiers: ev.modifiers,
                    },
                )));
            }
            PointerAction::HoverExit => {
                self.set_hovered(false, &mut out);
                out.push(PointerOutput::Input(PlatformInput::MouseExited(
                    MouseExitEvent {
                        position,
                        pressed_button: self.pressed_button(),
                        modifiers: ev.modifiers,
                    },
                )));
            }
            PointerAction::Down => {
                self.set_hovered(true, &mut out);
                let buttons = ev.button_mask.to_gpui_buttons();
                if buttons.is_empty() {
                    self.press_button(
                        MouseButton::Left,
                        pos,
                        ev.modifiers,
                        ev.event_time_ms,
                        &mut out,
                    );
                } else {
                    for b in buttons {
                        self.press_button(b, pos, ev.modifiers, ev.event_time_ms, &mut out);
                    }
                }
            }
            PointerAction::ButtonPress => {
                self.set_hovered(true, &mut out);
                if let Some(button) = map_android_button(ev.action_button) {
                    self.press_button(button, pos, ev.modifiers, ev.event_time_ms, &mut out);
                } else {
                    for b in ev.button_mask.to_gpui_buttons() {
                        self.press_button(b, pos, ev.modifiers, ev.event_time_ms, &mut out);
                    }
                }
            }
            PointerAction::Move => {
                out.push(PointerOutput::Input(PlatformInput::MouseMove(
                    MouseMoveEvent {
                        position,
                        pressed_button: self.pressed_button(),
                        modifiers: ev.modifiers,
                    },
                )));
            }
            PointerAction::ButtonRelease => {
                if let Some(button) = map_android_button(ev.action_button) {
                    self.release_button(button, pos, ev.modifiers, &mut out);
                } else {
                    let still_down = ev.button_mask.to_gpui_buttons();
                    for b in ORDERED_BUTTONS {
                        if self.is_pressed(b) && !still_down.contains(&b) {
                            self.release_button(b, pos, ev.modifiers, &mut out);
                        }
                    }
                }
            }
            PointerAction::Up | PointerAction::Cancel => {
                for b in ORDERED_BUTTONS {
                    if self.is_pressed(b) {
                        self.release_button(b, pos, ev.modifiers, &mut out);
                    }
                }
            }
            PointerAction::Scroll => {
                let v = if ev.vscroll.is_finite() { ev.vscroll } else { 0.0 };
                let h = if ev.hscroll.is_finite() { ev.hscroll } else { 0.0 };
                if v == 0.0 && h == 0.0 {
                    return out;
                }
                // Android `AXIS_VSCROLL > 0` scrolls up (matches GPUI `delta.y > 0`);
                // Android `AXIS_HSCROLL > 0` scrolls right toward higher content X (matches Windows `WM_MOUSEHWHEEL`, negated into GPUI `delta.x < 0`).
                let dx_raw = -h * SCROLL_LINES_PER_UNIT;
                let dy_raw = v * SCROLL_LINES_PER_UNIT;
                let dx = if dx_raw == 0.0 { 0.0 } else { dx_raw };
                let dy = if dy_raw == 0.0 { 0.0 } else { dy_raw };
                out.push(PointerOutput::Input(PlatformInput::ScrollWheel(
                    ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Lines(point(dx, dy)),
                        modifiers: ev.modifiers,
                        touch_phase: TouchPhase::Moved,
                        touch_fingers: 0,
                    },
                )));
            }
        }
        out
    }
}

/// Map GPUI [`CursorStyle`] to an Android `PointerIcon.TYPE_*` constant (G3-5 / R08).
pub fn pointer_icon_type(style: CursorStyle) -> i32 {
    match style {
        CursorStyle::Arrow => POINTER_ICON_DEFAULT,
        CursorStyle::IBeam => POINTER_ICON_TEXT,
        CursorStyle::Crosshair => POINTER_ICON_CROSSHAIR,
        CursorStyle::ClosedHand => POINTER_ICON_GRABBING,
        CursorStyle::OpenHand => POINTER_ICON_GRAB,
        CursorStyle::PointingHand => POINTER_ICON_HAND,
        CursorStyle::ResizeLeft
        | CursorStyle::ResizeRight
        | CursorStyle::ResizeLeftRight
        | CursorStyle::ResizeColumn => POINTER_ICON_HORIZONTAL_DOUBLE_ARROW,
        CursorStyle::ResizeUp
        | CursorStyle::ResizeDown
        | CursorStyle::ResizeUpDown
        | CursorStyle::ResizeRow => POINTER_ICON_VERTICAL_DOUBLE_ARROW,
        // Up-left to down-right (NWSE) matches Android's TOP_LEFT_DIAGONAL_DOUBLE_ARROW.
        CursorStyle::ResizeUpLeftDownRight => POINTER_ICON_TOP_LEFT_DIAGONAL_DOUBLE_ARROW,
        // Up-right to down-left (NESW) matches Android's TOP_RIGHT_DIAGONAL_DOUBLE_ARROW.
        CursorStyle::ResizeUpRightDownLeft => POINTER_ICON_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW,
        CursorStyle::IBeamCursorForVerticalLayout => POINTER_ICON_VERTICAL_TEXT,
        CursorStyle::OperationNotAllowed => POINTER_ICON_NO_DROP,
        CursorStyle::DragLink => POINTER_ICON_ALIAS,
        CursorStyle::DragCopy => POINTER_ICON_COPY,
        CursorStyle::ContextualMenu => POINTER_ICON_CONTEXT_MENU,
        CursorStyle::Move => POINTER_ICON_ALL_SCROLL,
    }
}

fn non_printable_key_name(key_code: u32) -> Option<&'static str> {
    Some(match key_code {
        AKEYCODE_ENTER | AKEYCODE_NUMPAD_ENTER => "enter",
        AKEYCODE_DEL => "backspace",
        AKEYCODE_FORWARD_DEL => "delete",
        AKEYCODE_TAB => "tab",
        AKEYCODE_ESCAPE => "escape",
        AKEYCODE_INSERT => "insert",
        AKEYCODE_DPAD_UP => "up",
        AKEYCODE_DPAD_DOWN => "down",
        AKEYCODE_DPAD_LEFT => "left",
        AKEYCODE_DPAD_RIGHT => "right",
        AKEYCODE_MOVE_HOME => "home",
        AKEYCODE_MOVE_END => "end",
        AKEYCODE_PAGE_UP => "pageup",
        AKEYCODE_PAGE_DOWN => "pagedown",
        131 => "f1",
        132 => "f2",
        133 => "f3",
        134 => "f4",
        135 => "f5",
        136 => "f6",
        137 => "f7",
        138 => "f8",
        139 => "f9",
        140 => "f10",
        141 => "f11",
        142 => "f12",
        _ => return None,
    })
}

fn canonical_base_key(key_code: u32) -> Option<&'static str> {
    Some(match key_code {
        AKEYCODE_A..=AKEYCODE_Z => {
            const LETTERS: [&str; 26] = [
                "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
                "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
            ];
            LETTERS[(key_code - AKEYCODE_A) as usize]
        }
        AKEYCODE_0..=AKEYCODE_9 => {
            const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
            DIGITS[(key_code - AKEYCODE_0) as usize]
        }
        AKEYCODE_NUMPAD_0..=AKEYCODE_NUMPAD_9 => {
            const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
            DIGITS[(key_code - AKEYCODE_NUMPAD_0) as usize]
        }
        AKEYCODE_SPACE => "space",
        AKEYCODE_COMMA | AKEYCODE_NUMPAD_COMMA => ",",
        AKEYCODE_PERIOD | AKEYCODE_NUMPAD_DOT => ".",
        AKEYCODE_MINUS | AKEYCODE_NUMPAD_SUBTRACT => "-",
        AKEYCODE_EQUALS | AKEYCODE_NUMPAD_EQUALS => "=",
        AKEYCODE_SLASH | AKEYCODE_NUMPAD_DIVIDE => "/",
        AKEYCODE_NUMPAD_MULTIPLY => "*",
        AKEYCODE_PLUS | AKEYCODE_NUMPAD_ADD => "+",
        AKEYCODE_NUMPAD_LEFT_PAREN => "(",
        AKEYCODE_NUMPAD_RIGHT_PAREN => ")",
        AKEYCODE_SEMICOLON => ";",
        AKEYCODE_APOSTROPHE => "'",
        AKEYCODE_LEFT_BRACKET => "[",
        AKEYCODE_RIGHT_BRACKET => "]",
        AKEYCODE_BACKSLASH | AKEYCODE_RO => "\\",
        AKEYCODE_GRAVE => "`",
        AKEYCODE_AT => "@",
        AKEYCODE_YEN => "¥",
        _ => return None,
    })
}

fn is_printable(c: char) -> bool {
    !c.is_control()
}

/// Translate an Android hardware `KeyEvent` into a GPUI [`Keystroke`] (G4-1, G4-2 / R09).
///
/// `unicode_char` comes from Android's `KeyCharacterMap::get(key_code, meta_state)` so layout-dependent
/// symbols (e.g., JIS `Shift+2 -> '"'`, `@`, `:`, `(`, `)`) follow the OS keyboard layout instead of a
/// hardcoded US-QWERTY Shift table. When `Ctrl`/`Alt`/`Meta` is held, `key_char` is `None` and `key`
/// uses the canonical ASCII shortcut key name.
pub fn translate_hardware_key(
    key_code: u32,
    modifiers: Modifiers,
    unicode_char: Option<char>,
) -> Option<Keystroke> {
    if let Some(name) = non_printable_key_name(key_code) {
        return Some(Keystroke {
            modifiers,
            key: name.to_string(),
            key_char: None,
        });
    }

    let printable = unicode_char.filter(|&c| is_printable(c));

    // Shortcut chords (`Ctrl+C`, `Alt+F`, etc.) never emit text input; keep canonical key name.
    if modifiers.control || modifiers.alt || modifiers.platform {
        let key = canonical_base_key(key_code)
            .map(str::to_string)
            .or_else(|| printable.map(|c| c.to_lowercase().to_string()))?;
        return Some(Keystroke {
            modifiers,
            key,
            key_char: None,
        });
    }

    // Layout-resolved printable character from Android KeyCharacterMap is authoritative.
    if let Some(ch) = printable {
        let key = match key_code {
            AKEYCODE_SPACE => "space".to_string(),
            AKEYCODE_A..=AKEYCODE_Z
            | AKEYCODE_0..=AKEYCODE_9
            | AKEYCODE_NUMPAD_0..=AKEYCODE_NUMPAD_9 => canonical_base_key(key_code)
                .expect("letter/digit keycode mapped")
                .to_string(),
            _ => ch.to_lowercase().to_string(),
        };
        return Some(Keystroke {
            modifiers,
            key,
            key_char: Some(ch.to_string()),
        });
    }

    // Fallback when KeyCharacterMap returned no character (e.g., virtual/unmapped device).
    // Deliberately avoids a hardcoded US-QWERTY Shift symbol table for digit/punctuation keys.
    let base = canonical_base_key(key_code)?;
    let key_char = match key_code {
        AKEYCODE_A..=AKEYCODE_Z => Some(if modifiers.shift {
            base.to_ascii_uppercase()
        } else {
            base.to_string()
        }),
        AKEYCODE_SPACE => Some(" ".to_string()),
        AKEYCODE_NUMPAD_0..=AKEYCODE_NUMPAD_9
        | AKEYCODE_NUMPAD_DIVIDE
        | AKEYCODE_NUMPAD_MULTIPLY
        | AKEYCODE_NUMPAD_SUBTRACT
        | AKEYCODE_NUMPAD_ADD
        | AKEYCODE_NUMPAD_DOT
        | AKEYCODE_NUMPAD_COMMA
        | AKEYCODE_NUMPAD_EQUALS
        | AKEYCODE_NUMPAD_LEFT_PAREN
        | AKEYCODE_NUMPAD_RIGHT_PAREN => Some(base.to_string()),
        _ if !modifiers.shift => Some(base.to_string()),
        _ => None,
    };

    Some(Keystroke {
        modifiers,
        key: base.to_string(),
        key_char,
    })
}

/// Whether the modifiers held can be AltGr's: the right Alt and no other but Shift.
pub fn may_be_alt_gr(ctrl: bool, alt_left: bool, alt_right: bool, meta: bool) -> bool {
    alt_right && !ctrl && !alt_left && !meta
}

/// The text a hardware key that came to the app itself types (K0355): a keyboard app that is not connected yet, or that leaves the keys alone, gives them to the app and nothing typed them. `None` for a
/// key something of the app took (`taken`: a shortcut), a chord (Ctrl, Alt, the Meta key), a dead accent waiting for its letter (`dead`) and a key without a character. A key the keyboard app
/// typed does not come here, so no key is typed twice.
pub fn text_of_key(keystroke: &Keystroke, taken: bool, meta: bool, dead: bool) -> Option<&str> {
    let m = &keystroke.modifiers;
    if taken || meta || dead || m.control || m.alt || m.platform || m.function {
        return None;
    }
    keystroke.key_char.as_deref().filter(|t| !t.is_empty() && t.chars().all(is_printable))
}

/// Sanitize a display scale factor, rejecting `0`, negative, `NaN`, and infinite values (G5-1 / T06).
pub fn sanitize_scale_factor(scale: f32, fallback: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.max(1.0)
    } else if fallback.is_finite() && fallback > 0.0 {
        fallback.max(1.0)
    } else {
        1.0
    }
}

/// Compute a validated scale factor from Android `Configuration::density()` (dpi), keeping `current`
/// when `density_dpi` is `None` or `0` (G5-1 / T06).
pub fn scale_factor_from_density(density_dpi: Option<u32>, current: f32) -> f32 {
    match density_dpi {
        Some(dpi) if dpi > 0 => sanitize_scale_factor(dpi as f32 / 160.0, current),
        _ => sanitize_scale_factor(current, 1.0),
    }
}

/// Resolve the active display scale factor, preferring the authoritative Java-side density pushed via
/// JNI (`IbisActivity.onConfigurationChanged` / `DisplayMetrics.density`) over `NativeActivity`'s
/// `AConfiguration_fromAssetManager` density which can stay stale after runtime DPI changes (G5-1 / R11).
pub fn resolve_scale_factor(
    jni_density: Option<f32>,
    config_density_dpi: Option<u32>,
    current: f32,
) -> f32 {
    if let Some(density) = jni_density
        && density.is_finite()
        && density > 0.0
    {
        return sanitize_scale_factor(density, current);
    }
    scale_factor_from_density(config_density_dpi, current)
}

/// Convert physical surface dimensions into safe logical pixels, preventing zero/NaN dimensions (T08).
pub fn logical_window_size(
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> Size<Pixels> {
    let scale = sanitize_scale_factor(scale_factor, 1.0);
    Size {
        width: px(physical_width.max(1) as f32 / scale),
        height: px(physical_height.max(1) as f32 / scale),
    }
}

/// Compute `(WindowBounds, is_maximized, is_fullscreen)` from multi-window / freeform state (G5-2).
pub fn window_bounds_for_mode(
    bounds: Bounds<Pixels>,
    in_multi_window: bool,
) -> (WindowBounds, bool, bool) {
    if in_multi_window {
        (WindowBounds::Windowed(bounds), false, false)
    } else {
        (WindowBounds::Maximized(bounds), true, false)
    }
}

/// Deduplicates Activity title updates and normalizes empty titles to [`DEFAULT_WINDOW_TITLE`] (G5-2 / T06 / T08).
#[derive(Clone, Debug, Default)]
pub struct TitleTracker {
    last: Option<String>,
}

impl TitleTracker {
    /// Returns `Some(resolved_title)` only when the normalized title differs from the last propagated one.
    pub fn update(&mut self, title: &str) -> Option<String> {
        let resolved = if title.is_empty() {
            DEFAULT_WINDOW_TITLE
        } else {
            title
        };
        if self.last.as_deref() == Some(resolved) {
            return None;
        }
        let owned = resolved.to_string();
        self.last = Some(owned.clone());
        Some(owned)
    }

    pub fn current(&self) -> &str {
        self.last.as_deref().unwrap_or(DEFAULT_WINDOW_TITLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Point;

    fn mouse_ev(action: PointerAction, x: f32, y: f32) -> PointerEventData {
        PointerEventData {
            action,
            raw_x: x,
            raw_y: y,
            scale: 2.0,
            action_button: AndroidButton::Unknown,
            button_mask: AndroidButtonMask(0),
            vscroll: 0.0,
            hscroll: 0.0,
            modifiers: Modifiers::default(),
            event_time_ms: 1000,
        }
    }

    /// T02 (R04, R05): ToolType / Source classification + Mouse press/drag/release + HoverEnter/HoverMove/HoverExit.
    #[test]
    fn t02_pointer_classification_and_hover_state() {
        assert_eq!(
            classify_pointer(AndroidToolType::Mouse, AndroidInputSource::Mouse),
            PointerKind::Mouse
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Finger, AndroidInputSource::Mouse),
            PointerKind::Mouse
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Unknown, AndroidInputSource::Touchpad),
            PointerKind::Mouse
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Stylus, AndroidInputSource::Stylus),
            PointerKind::Stylus
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Eraser, AndroidInputSource::Touchscreen),
            PointerKind::Stylus
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Finger, AndroidInputSource::Touchscreen),
            PointerKind::Touch
        );
        assert_eq!(
            classify_pointer(AndroidToolType::Palm, AndroidInputSource::Touchscreen),
            PointerKind::Ignore
        );

        let mut tracker = PointerTracker::default();
        assert!(!tracker.is_hovered());

        let enter = tracker.handle(mouse_ev(PointerAction::HoverEnter, 200.0, 100.0));
        assert!(tracker.is_hovered());
        assert!(matches!(enter[0], PointerOutput::HoverChanged(true)));
        assert!(matches!(
            enter[1],
            PointerOutput::Input(PlatformInput::MouseMove(ref m))
                if m.position == point(px(100.0), px(50.0)) && m.pressed_button.is_none()
        ));

        // Second HoverMove must not re-emit HoverChanged(true).
        let move_ev = tracker.handle(mouse_ev(PointerAction::HoverMove, 220.0, 110.0));
        assert_eq!(move_ev.len(), 1);
        assert!(matches!(move_ev[0], PointerOutput::Input(PlatformInput::MouseMove(_))));

        // Mouse drag: Down + paired ButtonPress -> single MouseDown, Move -> dragging, ButtonRelease + Up -> single MouseUp.
        let mut down = mouse_ev(PointerAction::Down, 220.0, 110.0);
        down.button_mask = AndroidButtonMask(AndroidButtonMask::PRIMARY);
        let d_out = tracker.handle(down);
        assert_eq!(d_out.len(), 1);
        assert!(matches!(
            d_out[0],
            PointerOutput::Input(PlatformInput::MouseDown(ref e)) if e.button == MouseButton::Left && e.click_count == 1
        ));

        let mut bp = mouse_ev(PointerAction::ButtonPress, 220.0, 110.0);
        bp.action_button = AndroidButton::Primary;
        bp.button_mask = AndroidButtonMask(AndroidButtonMask::PRIMARY);
        assert!(tracker.handle(bp).is_empty(), "paired ButtonPress must not double-fire MouseDown");

        let drag = tracker.handle(mouse_ev(PointerAction::Move, 300.0, 150.0));
        assert!(matches!(
            drag[0],
            PointerOutput::Input(PlatformInput::MouseMove(ref m)) if m.dragging()
        ));

        let mut br = mouse_ev(PointerAction::ButtonRelease, 300.0, 150.0);
        br.action_button = AndroidButton::Primary;
        let br_out = tracker.handle(br);
        assert_eq!(br_out.len(), 1);
        assert!(matches!(
            br_out[0],
            PointerOutput::Input(PlatformInput::MouseUp(ref e)) if e.button == MouseButton::Left
        ));
        assert!(tracker.handle(mouse_ev(PointerAction::Up, 300.0, 150.0)).is_empty());

        let exit = tracker.handle(mouse_ev(PointerAction::HoverExit, 300.0, 150.0));
        assert!(!tracker.is_hovered());
        assert!(matches!(exit[0], PointerOutput::HoverChanged(false)));
        assert!(matches!(exit[1], PointerOutput::Input(PlatformInput::MouseExited(_))));
    }

    /// T03 (R06): Right click (BUTTON_SECONDARY), middle click (BUTTON_TERTIARY), simultaneous multi-button press/release.
    #[test]
    fn t03_right_middle_and_multi_button_transitions() {
        let mut tracker = PointerTracker::default();

        // Secondary press + release -> 1-to-1 MouseButton::Right.
        let mut r_down = mouse_ev(PointerAction::Down, 100.0, 100.0);
        r_down.button_mask = AndroidButtonMask(AndroidButtonMask::SECONDARY);
        let out = tracker.handle(r_down);
        assert!(out.iter().any(|o| matches!(
            o,
            PointerOutput::Input(PlatformInput::MouseDown(e)) if e.button == MouseButton::Right
        )));

        let mut r_bp = mouse_ev(PointerAction::ButtonPress, 100.0, 100.0);
        r_bp.action_button = AndroidButton::Secondary;
        r_bp.button_mask = AndroidButtonMask(AndroidButtonMask::SECONDARY);
        assert!(tracker.handle(r_bp).is_empty());

        let mut r_br = mouse_ev(PointerAction::ButtonRelease, 100.0, 100.0);
        r_br.action_button = AndroidButton::Secondary;
        let out = tracker.handle(r_br);
        assert_eq!(out.len(), 1);
        assert!(matches!(
            out[0],
            PointerOutput::Input(PlatformInput::MouseUp(ref e)) if e.button == MouseButton::Right
        ));
        assert!(tracker.handle(mouse_ev(PointerAction::Up, 100.0, 100.0)).is_empty());

        // Middle click via ButtonPress/ButtonRelease alone -> 1-to-1 MouseButton::Middle.
        let mut m_bp = mouse_ev(PointerAction::ButtonPress, 120.0, 80.0);
        m_bp.action_button = AndroidButton::Tertiary;
        m_bp.button_mask = AndroidButtonMask(AndroidButtonMask::TERTIARY);
        let out = tracker.handle(m_bp);
        assert_eq!(out.len(), 1);
        assert!(matches!(
            out[0],
            PointerOutput::Input(PlatformInput::MouseDown(ref e)) if e.button == MouseButton::Middle
        ));
        let mut m_br = mouse_ev(PointerAction::ButtonRelease, 120.0, 80.0);
        m_br.action_button = AndroidButton::Tertiary;
        let out = tracker.handle(m_br);
        assert_eq!(out.len(), 1);
        assert!(matches!(
            out[0],
            PointerOutput::Input(PlatformInput::MouseUp(ref e)) if e.button == MouseButton::Middle
        ));

        // Simultaneous Left + Right press, then Cancel releases both without leak.
        let mut l_down = mouse_ev(PointerAction::Down, 40.0, 40.0);
        l_down.button_mask = AndroidButtonMask(AndroidButtonMask::PRIMARY);
        tracker.handle(l_down);
        let mut r_chord = mouse_ev(PointerAction::ButtonPress, 40.0, 40.0);
        r_chord.action_button = AndroidButton::Secondary;
        r_chord.button_mask = AndroidButtonMask(AndroidButtonMask::PRIMARY | AndroidButtonMask::SECONDARY);
        let chord_out = tracker.handle(r_chord);
        assert_eq!(chord_out.len(), 1);
        assert!(matches!(
            chord_out[0],
            PointerOutput::Input(PlatformInput::MouseDown(ref e)) if e.button == MouseButton::Right
        ));
        assert!(tracker.is_pressed(MouseButton::Left) && tracker.is_pressed(MouseButton::Right));

        let cancel_out = tracker.handle(mouse_ev(PointerAction::Cancel, 40.0, 40.0));
        assert_eq!(cancel_out.len(), 2);
        assert!(tracker.pressed_button().is_none());
    }

    /// T04 (R07): Scroll wheel / trackpad AXIS_VSCROLL & AXIS_HSCROLL signs, diagonal, Ctrl+Wheel zoom, and zero-delta filter.
    #[test]
    fn t04_scroll_wheel_and_ctrl_zoom() {
        let mut tracker = PointerTracker::default();

        // Zero delta emits nothing.
        let zero = mouse_ev(PointerAction::Scroll, 100.0, 100.0);
        assert!(tracker.handle(zero).is_empty());

        // Diagonal scroll with Ctrl held (zoom / scroll).
        let mut ev = mouse_ev(PointerAction::Scroll, 200.0, 300.0);
        ev.vscroll = 1.5;
        ev.hscroll = 0.5;
        ev.modifiers.control = true;
        let out = tracker.handle(ev);
        assert_eq!(out.len(), 1);
        match &out[0] {
            PointerOutput::Input(PlatformInput::ScrollWheel(sw)) => {
                assert_eq!(sw.position, point(px(100.0), px(150.0)));
                assert_eq!(sw.touch_fingers, 0);
                assert!(sw.modifiers.control);
                match sw.delta {
                    ScrollDelta::Lines(d) => {
                        assert!((d.x - (-1.5)).abs() < 1e-5, "hscroll>0 must yield negative delta.x, got {}", d.x);
                        assert!((d.y - 4.5).abs() < 1e-5, "vscroll>0 must yield positive delta.y, got {}", d.y);
                    }
                    other => panic!("expected ScrollDelta::Lines, got {other:?}"),
                }
            }
            other => panic!("expected ScrollWheel, got {other:?}"),
        }

        // Negative vertical scroll (wheel down) yields negative delta.y.
        let mut down = mouse_ev(PointerAction::Scroll, 200.0, 300.0);
        down.vscroll = -1.0;
        let out = tracker.handle(down);
        match &out[0] {
            PointerOutput::Input(PlatformInput::ScrollWheel(sw)) => match sw.delta {
                ScrollDelta::Lines(d) => {
                    assert_eq!(d.x, 0.0);
                    assert!((d.y - (-3.0)).abs() < 1e-5);
                }
                other => panic!("expected Lines, got {other:?}"),
            },
            other => panic!("expected ScrollWheel, got {other:?}"),
        }
    }

    /// T05 (R09): F1..F12, Numpad, Ctrl/Alt/Shift shortcuts, and JIS layout Unicode characters via KeyCharacterMap.
    #[test]
    fn t05_hardware_keyboard_fkeys_numpad_shortcuts_and_jis_unicode() {
        let none = Modifiers::default();
        let shift = Modifiers { shift: true, ..Default::default() };
        let ctrl = Modifiers { control: true, ..Default::default() };
        let ctrl_shift = Modifiers { control: true, shift: true, ..Default::default() };

        // F1..F12 map to "f1".."f12" with no key_char.
        for n in 1u32..=12 {
            let ks = translate_hardware_key(AKEYCODE_F1 + n - 1, none, None).expect("F-key");
            assert_eq!(ks.key, format!("f{n}"));
            assert_eq!(ks.key_char, None);
        }

        // Numpad digits & arithmetic operators.
        for d in 0u32..=9 {
            let ch = char::from_digit(d, 10).unwrap();
            let ks = translate_hardware_key(AKEYCODE_NUMPAD_0 + d, none, Some(ch)).expect("numpad digit");
            assert_eq!(ks.key, ch.to_string());
            assert_eq!(ks.key_char.as_deref(), Some(ch.to_string().as_str()));
        }
        assert_eq!(
            translate_hardware_key(AKEYCODE_NUMPAD_ADD, none, Some('+')).unwrap().key_char.as_deref(),
            Some("+")
        );
        assert_eq!(
            translate_hardware_key(AKEYCODE_NUMPAD_MULTIPLY, none, None).unwrap().key_char.as_deref(),
            Some("*")
        );
        assert_eq!(
            translate_hardware_key(AKEYCODE_NUMPAD_ENTER, none, Some('\n')).unwrap().key,
            "enter"
        );

        // JIS physical keyboard: Shift+2 produces '"' (NOT US '@'), At produces '@', Colon produces ':'.
        let jis_quote = translate_hardware_key(AKEYCODE_0 + 2, shift, Some('"')).unwrap();
        assert_eq!(jis_quote.key, "2");
        assert_eq!(jis_quote.key_char.as_deref(), Some("\""));

        let jis_lparen = translate_hardware_key(AKEYCODE_0 + 8, shift, Some('(')).unwrap();
        assert_eq!(jis_lparen.key_char.as_deref(), Some("("));

        let jis_colon = translate_hardware_key(AKEYCODE_APOSTROPHE, none, Some(':')).unwrap();
        assert_eq!(jis_colon.key, ":");
        assert_eq!(jis_colon.key_char.as_deref(), Some(":"));

        let jis_yen = translate_hardware_key(AKEYCODE_YEN, none, Some('¥')).unwrap();
        assert_eq!(jis_yen.key_char.as_deref(), Some("¥"));

        // Ctrl shortcuts produce canonical ASCII key and NO key_char even if KeyCharacterMap returns a control char.
        for (offset, expected) in [(2, "c"), (21, "v"), (23, "x"), (18, "s"), (25, "z"), (24, "y"), (0, "a"), (5, "f"), (22, "w")] {
            let ks = translate_hardware_key(AKEYCODE_A + offset, ctrl, Some('\x03')).unwrap();
            assert_eq!(ks.key, expected);
            assert!(ks.modifiers.control);
            assert_eq!(ks.key_char, None);
        }

        // K0355: what the key types when it came to the app itself.
        let typed = |code, modifiers, c| text_of_key(&translate_hardware_key(code, modifiers, c).unwrap(), false, false, false).map(str::to_string);
        assert_eq!(typed(AKEYCODE_0 + 7, none, Some('7')).as_deref(), Some("7"));
        assert_eq!(typed(AKEYCODE_A, shift, Some('A')).as_deref(), Some("A"));
        assert_eq!(typed(AKEYCODE_0 + 2, shift, Some('"')).as_deref(), Some("\""), "Shift+2 of a Japanese keyboard");
        assert_eq!(typed(AKEYCODE_0 + 2, shift, Some('@')).as_deref(), Some("@"), "Shift+2 of an English keyboard");
        assert_eq!(typed(AKEYCODE_SPACE, none, Some(' ')).as_deref(), Some(" "));
        assert_eq!(typed(AKEYCODE_NUMPAD_ADD, none, None).as_deref(), Some("+"));
        for (code, modifiers, c) in [(AKEYCODE_A, ctrl, Some('\x01')), (AKEYCODE_A, Modifiers { alt: true, ..none }, Some('a')), (AKEYCODE_TAB, none, Some('\t')), (AKEYCODE_NUMPAD_ENTER, none, Some('\n')), (AKEYCODE_F1, none, None)] {
            assert_eq!(typed(code, modifiers, c), None, "key {code} types nothing");
        }
        let a = translate_hardware_key(AKEYCODE_A, none, Some('a')).unwrap();
        assert_eq!(text_of_key(&a, true, false, false), None, "a key the app took");
        assert_eq!(text_of_key(&a, false, true, false), None, "with the Meta key held");
        assert_eq!(text_of_key(&a, false, false, true), None, "a dead accent");
        assert!(may_be_alt_gr(false, false, true, false), "the right Alt alone");
        for (ctrl, left, right, meta) in [(false, true, false, false), (false, true, true, false), (true, false, true, false), (false, false, true, true), (false, false, false, false)] {
            assert!(!may_be_alt_gr(ctrl, left, right, meta), "ctrl {ctrl} left {left} right {right} meta {meta}");
        }

        let shift_tab = translate_hardware_key(AKEYCODE_TAB, ctrl_shift, Some('\t')).unwrap();
        assert_eq!(shift_tab.key, "tab");
        assert!(shift_tab.modifiers.control && shift_tab.modifiers.shift);
        assert_eq!(shift_tab.key_char, None);
    }

    /// T06 & T08 (R08, R11): DPI scale_factor validation (rejects 0/NaN), 0x0 size, title dedup & non-ASCII,
    /// negative/NaN pointer coordinates, multi-window bounds, and cursor PointerIcon mapping.
    #[test]
    fn t06_t08_dpi_title_cursor_and_edge_cases() {
        // DPI scale_factor: updates cleanly and rejects 0 / NaN / Inf / negative.
        assert_eq!(scale_factor_from_density(Some(320), 1.0), 2.0);
        assert_eq!(scale_factor_from_density(Some(240), 2.0), 1.5);
        assert_eq!(scale_factor_from_density(Some(0), 2.0), 2.0);
        assert_eq!(scale_factor_from_density(None, 2.5), 2.5);
        assert_eq!(sanitize_scale_factor(f32::NAN, 1.5), 1.5);
        assert_eq!(sanitize_scale_factor(0.0, f32::INFINITY), 1.0);
        assert_eq!(sanitize_scale_factor(-2.0, 2.0), 2.0);
        // JNI-reported Java density overrides stale AConfiguration density after dynamic DPI changes (R11).
        assert_eq!(resolve_scale_factor(Some(2.625), Some(240), 1.5), 2.625);
        assert_eq!(resolve_scale_factor(Some(1.5), Some(420), 2.625), 1.5);
        assert_eq!(resolve_scale_factor(None, Some(320), 1.5), 2.0);
        assert_eq!(resolve_scale_factor(Some(0.0), Some(320), 1.5), 2.0);
        assert_eq!(resolve_scale_factor(Some(f32::NAN), Some(320), 1.5), 2.0);
        assert_eq!(resolve_scale_factor(Some(-1.0), None, 2.0), 2.0);

        // 0x0 and 719/720 boundary logical sizes never panic or produce NaN/zero.
        let zero = logical_window_size(0, 0, f32::NAN);
        assert_eq!(zero.width, px(1.0));
        assert_eq!(zero.height, px(1.0));
        let narrow = logical_window_size(1438, 1600, 2.0);
        let wide = logical_window_size(1440, 1600, 2.0);
        assert_eq!(narrow.width, px(719.0));
        assert_eq!(wide.width, px(720.0));

        // Window mode reflects multi-window/freeform vs maximized accurately.
        let b = Bounds::new(Point::default(), wide);
        let (wb_mw, max_mw, fs_mw) = window_bounds_for_mode(b, true);
        assert_eq!(wb_mw, WindowBounds::Windowed(b));
        assert!(!max_mw && !fs_mw);
        let (wb_full, max_full, fs_full) = window_bounds_for_mode(b, false);
        assert_eq!(wb_full, WindowBounds::Maximized(b));
        assert!(max_full && !fs_full);

        // Title deduplication, empty title fallback, and non-ASCII filenames.
        let mut title = TitleTracker::default();
        assert_eq!(title.update("企画書_2026.docx").as_deref(), Some("企画書_2026.docx"));
        assert_eq!(title.update("企画書_2026.docx"), None, "duplicate title must be suppressed");
        assert_eq!(title.update("").as_deref(), Some(DEFAULT_WINDOW_TITLE));
        assert_eq!(title.update("ibisOffice"), None);

        // PointerTracker safely handles NaN and negative/off-window coordinates.
        let mut tracker = PointerTracker::default();
        assert!(tracker.handle(mouse_ev(PointerAction::HoverMove, f32::NAN, 10.0)).is_empty());
        let neg = tracker.handle(mouse_ev(PointerAction::HoverMove, -20.0, -40.0));
        assert!(matches!(
            neg[1],
            PointerOutput::Input(PlatformInput::MouseMove(ref m)) if m.position == point(px(-10.0), px(-20.0))
        ));

        // PointerIcon mapping sanity check.
        assert_eq!(pointer_icon_type(CursorStyle::Arrow), POINTER_ICON_DEFAULT);
        assert_eq!(pointer_icon_type(CursorStyle::IBeam), POINTER_ICON_TEXT);
        assert_eq!(pointer_icon_type(CursorStyle::PointingHand), POINTER_ICON_HAND);
        assert_eq!(pointer_icon_type(CursorStyle::ResizeColumn), POINTER_ICON_HORIZONTAL_DOUBLE_ARROW);
        assert_eq!(pointer_icon_type(CursorStyle::ResizeRow), POINTER_ICON_VERTICAL_DOUBLE_ARROW);
        assert_eq!(pointer_icon_type(CursorStyle::ResizeUpLeftDownRight), POINTER_ICON_TOP_LEFT_DIAGONAL_DOUBLE_ARROW);
        assert_eq!(pointer_icon_type(CursorStyle::ResizeUpRightDownLeft), POINTER_ICON_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW);

        // Double/triple click counting with deterministic event timestamps and reset after slop/timeout.
        let mut dc = PointerTracker::default();
        for (time_ms, x, expected_clicks) in [(1000, 100.0, 1), (1200, 104.0, 2), (1400, 106.0, 3), (2500, 106.0, 1)] {
            let mut d = mouse_ev(PointerAction::Down, x, 100.0);
            d.button_mask = AndroidButtonMask(AndroidButtonMask::PRIMARY);
            d.event_time_ms = time_ms;
            let out = dc.handle(d);
            assert!(out.iter().any(|o| matches!(
                o,
                PointerOutput::Input(PlatformInput::MouseDown(e)) if e.click_count == expected_clicks
            )));
            let mut u = mouse_ev(PointerAction::Up, x, 100.0);
            u.event_time_ms = time_ms + 20;
            dc.handle(u);
        }
    }
}
