// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The layout of a narrow window (K0061, K0077): under [`NARROW_LAYOUT_WIDTH`] **on a touch device** the fingers' home is the bottom of the
//! screen. A narrow window with a mouse (a desktop window dragged narrow) keeps the wide order, the bars on top, folding into ︙ and ▾
//! (the pointer is at the top; only the fingers' reach moves the bars). [`bars_at_bottom`] decides; [`is_narrow`] is the width alone.
//!
//! * The order of the window's parts when [`bars_at_bottom`] is title bar, document, status bar, menu bar, toolbar (otherwise: title bar,
//!   menu bar, toolbar, document, status bar). The window is laid out again as it is resized: nothing is kept between frames.
//! * The toolbar's ^ (which hides the menu bar and the title row) is not shown: the bars are at the bottom and stay.
//! * On a touch device the menu bar and the toolbar are not folded into a ︙ or a ▾: they scroll sideways by a swipe (no scroll
//!   bar), and a black shadow at each end that has more to scroll to ([`edge_shadows`]) says so. The toolbar's pill (its rounded
//!   ends included) scrolls with its buttons. With a mouse the bars fold as they did (the ︙ and the ▾).
//!
//! The scroll positions are in the window's editor (`BaseEditor::menu_bar_scroll`, `toolbar_scroll`). That a device is a touch
//! device is `BaseEditor::is_touch_device`: always on iOS and Android, and in the other systems (the Web version in a phone's
//! browser, a touch screen of a PC) from the first touch of the window (`TouchSessionEvent`, `gesture.rs`).

use gpui_kit::*;

use crate::editor::BaseEditor;

/// The window is narrow under this width (points, the viewport's).
pub const NARROW_LAYOUT_WIDTH: f32 = 720.0;
/// How wide the shadow at an end of a scrolling bar is: the width of the sheet tabs' shadows (xlsx `sheet_ui.rs`, 18 px), so the
/// bars at the bottom and the tabs look alike (user, 2026-11-26: 30 px was too wide).
pub(crate) const EDGE_SHADOW_WIDTH: f32 = 18.0;
/// How dark the shadow is at the very end (black in the light and the dark theme alike).
pub(crate) const EDGE_SHADOW_ALPHA: f32 = 0.30;

/// Whether the window is narrow, by its width alone (the sideways scroll of the bars of a touch device also uses it).
pub fn is_narrow(window: &Window) -> bool {
    f32::from(window.viewport_size().width) < NARROW_LAYOUT_WIDTH
}

/// Whether the menu bar and the toolbar (and the formula bar and the status bar with them) are at the bottom of the window: it is narrow **and the machine is one used by touch**
/// (K0131, the user's decision of 2026-12-01; #459, the user's decision of 2026-12-19). The machine, not what is in use now: a phone with a mouse or a precise stylus keeps its bars,
/// and a swipe or a hover cannot move them (the answer does not look at `touch_mode::now`, nor at the mouse or finger a window has seen). A machine used by touch is iOS and Android.
/// The desktop versions (Windows, macOS, Linux) never are, even with a touch screen or the setting `app.input.touch-mode` = `touch` (#459: "Windows と Mac、Linux ではタッチデバイスでも
/// タッチとみなさない"): a narrow desktop window keeps its bars on top. The browser is left as it was (K0131): `navigator.maxTouchPoints` (`touch_mode::device_has_touch`) or the
/// setting `touch`. `editor` is kept for the callers' sake.
pub fn bars_at_bottom(_editor: &BaseEditor, window: &Window) -> bool {
    is_narrow(window) && has_touch_input()
}

/// Whether the machine is one used by touch, for the bars (see [`bars_at_bottom`]).
fn has_touch_input() -> bool {
    crate::mobile_os::is_mobile_os()
        || (cfg!(target_arch = "wasm32") && (ibis_office_base::touch_mode::setting() == ibis_office_base::touch_mode::Setting::Touch || ibis_office_base::touch_mode::device_has_touch()))
}

/// The slide show's button when it is round (its play icon alone, no ▾): its height is its width (`title_buttons.rs` of the presentation).
pub const SLIDESHOW_ROUND_WIDTH: f32 = 30.0;
/// The width of the slide show's round button now (K0113 D).
pub fn slideshow_round_width() -> f32 {
    ibis_office_base::touch_mode::control_size(SLIDESHOW_ROUND_WIDTH)
}
/// The gap between the slide show's button and its neighbour in the title row.
pub const SLIDESHOW_GAP: f32 = 8.0;
/// What the pill of the slide show's button is wide before it has been drawn once (afterwards the width it was drawn with is used).
pub const SLIDESHOW_PILL_FIRST_WIDTH: f32 = 120.0;

/// Whether the slide show's button is the round one (K0082). `room` is what the title row has for the button, the file name and the toolbar (the
/// window less the row's other buttons), `pill` the width of the pill, `toolbar` the natural width of all the toolbar's buttons when the toolbar
/// is in this row (`None`: it is in its own row), `name_min` the room the file name keeps. The pill goes while the toolbar fits whole with it;
/// when the toolbar is in its own row the file name is what gives way first, down to `name_min`, and then the pill. The file name itself may
/// have no room at all in the end.
pub fn slideshow_is_round(room: f32, pill: f32, toolbar: Option<f32>, name_min: f32) -> bool {
    let pill = pill + SLIDESHOW_GAP;
    match toolbar {
        Some(toolbar) => room < pill + toolbar,
        None => room < pill + name_min,
    }
}

/// Whether the slide list (the thumbnail pane) of a presentation is shown (K0083): the content beside it, `body` (the width of the screen's body,
/// the window less the right pane) less the list `pane` and its `divider`, keeps at least twice the list's width. Decided from the width of every
/// frame, so the list comes back when the window is widened. The user may hide the list or show it in a window too narrow for it (its button, #356):
/// `slide_list_shown` of the presentation's editor.
pub fn slide_list_fits(body: f32, pane: f32, divider: f32) -> bool {
    body - pane - divider >= 2.0 * pane
}

/// The widest the slide list can be in `body` and still be shown by `slide_list_fits` (#356: its divider stops there, and a list the user showed in a
/// narrow window is made this narrow): `slide_list_fits(body, w, divider)` is `w <= (body - divider) / 3`, in whole pixels (the third itself may miss the
/// rule by a rounding of the float).
pub fn slide_list_widest(body: f32, divider: f32) -> f32 {
    ((body - divider) / 3.0).floor()
}

#[cfg(test)]
mod slide_list_tests {
    /// `slide_list_widest` is the edge of `slide_list_fits`: the list fits at it and not a pixel wider (#356).
    #[test]
    fn the_widest_list_is_the_edge_of_the_rule() {
        for body in [380.0, 600.0, 652.0, 1000.0, 1444.0, 1470.0, 2000.0] {
            let w = super::slide_list_widest(body, 4.0);
            assert!(super::slide_list_fits(body, w, 4.0), "{body}: {w} fits");
            assert!(!super::slide_list_fits(body, w + 1.0, 4.0), "{body}: {} does not", w + 1.0);
        }
    }
}

impl BaseEditor {
    /// Whether the window is used with fingers (K0113): the one value, from the system, the setting and the use of this window (`ibis_office_base::touch_mode`).
    pub fn is_touch_device(&self) -> bool {
        ibis_office_base::touch_mode::now()
    }

    /// For the scenarios: a finger has been lifted on the window (`true`) or not (`false`): the window's record and the application's value.
    pub fn set_touch_seen(&mut self, seen: bool) {
        use ibis_office_base::touch_mode::{Evidence, note_evidence};
        self.touch_seen = seen;
        note_evidence(if seen { Evidence::Finger } else if self.mouse_seen { Evidence::Mouse } else { Evidence::None });
    }

    /// What the use of this window says: a mouse since the last finger, a finger lifted, or nothing yet.
    pub fn touch_evidence(&self) -> ibis_office_base::touch_mode::Evidence {
        use ibis_office_base::touch_mode::Evidence;
        if self.touch_seen {
            Evidence::Finger
        } else if self.mouse_seen {
            Evidence::Mouse
        } else {
            Evidence::None
        }
    }

    /// Whether the right click that comes now is a finger's long press (K0073: the window sends one for a finger held still), for what a long press does more than a right click
    /// (K0116: with nothing selected the word under the finger is selected, its handles with it). A finger is down, whatever `touch_mode` says: the first long press in a window comes before
    /// any finger was lifted, which is when `is_touch_device` turns to touch, and a long press after a mouse was used is a finger's too.
    pub fn right_click_is_a_finger(&self) -> bool {
        self.finger_press()
    }

    /// Whether a mouse event that comes now is a finger's: a finger is down, or was a moment ago (the half second after it: a touch screen's promoted mouse events).
    pub(crate) fn finger_press(&self) -> bool {
        const AFTER_A_FINGER: std::time::Duration = std::time::Duration::from_millis(500);
        self.touch_down || self.last_touch_at.is_some_and(|at| at.elapsed() < AFTER_A_FINGER)
    }

    /// A mouse was used in this window (K0131: the hover, a move with no button pressed, or a right click; not the wheel): the value of `touch_mode` turns to mouse (the sizes of the
    /// controls). Not while a finger is down (`touch_down`: the mouse events a finger makes are its own, however long it is down: a slow flick made the window a mouse's under the finger),
    /// and not the half second after one (a touch screen's promoted mouse events, on the systems whose layer does not say they are a finger's). Where the bars are (the bottom of a narrow
    /// window) does not depend on this value: `bars_at_bottom` is the width alone.
    pub(crate) fn note_mouse_used(&mut self, cx: &mut Context<Self>) {
        if self.finger_press() {
            return;
        }
        if self.touch_seen || !self.mouse_seen {
            self.touch_seen = false;
            self.mouse_seen = true;
            ibis_office_base::touch_mode::note_evidence(ibis_office_base::touch_mode::Evidence::Mouse);
            cx.notify();
        }
    }

    /// Whether the menu bar and the toolbar scroll sideways in place of folding: a narrow window of a touch device, on a machine used by touch
    /// (`has_touch_input`). On Windows, macOS and Linux they fold into the ︙ and the ▾ (#459: the setting `touch` makes the buttons large there,
    /// and a bar that scrolled was cut at the window's right edge with nothing to swipe it by).
    pub(crate) fn bars_scroll(&self, window: &Window) -> bool {
        is_narrow(window) && self.is_touch_device() && has_touch_input()
    }
}

/// The least height the body is to have while the soft keyboard is up: under it the bars give theirs. A choice of this app (about five lines of a document's text at 100%; the slide keeps as much over
/// its notes): a phone on its side has some 200 points over the keyboard, and the bars alone take as many.
pub const LEAST_TYPING_ROOM: f32 = 120.0;

/// The height left for the body over a soft keyboard, and whether the bars are taken away for it. `over_keyboard` is what is left between the safe area's top and the keyboard's toolbar, `bars` the height of
/// the bars that would be shown.
pub fn typing_room(over_keyboard: f32, bars: f32) -> (f32, bool) {
    if over_keyboard - bars < LEAST_TYPING_ROOM && bars > 0.0 {
        (over_keyboard.max(0.0), true)
    } else {
        ((over_keyboard - bars).max(0.0), false)
    }
}

impl BaseEditor {
    /// Works out `typing_room` and `bars_away` for this frame. The bars stay while something of theirs is in use (a menu, a list, a field in them has the focus) and under a modal dialog, which is
    /// what is typed into then; nothing is kept of it once the keyboard is gone.
    pub(crate) fn settle_typing_room(&mut self, at_bottom: bool, compact: bool, hidden: bool, window: &Window, cx: &App) {
        use ibis_office_base::touch_mode;
        let covered = if self.keyboard_toolbar_shown() { self.soft_keyboard.covered() } else { 0.0 };
        // The toolbar's size of the font is not one of the registered fields. (Its list hangs from it: open, it is the field's still.)
        let size = self.font_size_edit.input.read(cx).focus_handle(cx).is_focused(window);
        let in_use = self.open_menu.is_some() || self.toolbar_search_open.is_some() || self.zoom_menu_open || (self.font_size_menu_open && !size) || self.dialog_is_modal();
        if covered <= 0.0 && self.typing_room.is_none() {
            // (Not in the frame the keyboard goes: the body's size read here is the frame's before.)
            self.fit_without_keyboard = self.workspace_bounds.filter(|_| self.zoom.is_none()).and_then(|b| Some((f32::from(b.size.width), self.workspace_content()?.scale)));
        }
        if covered <= 0.0 || in_use {
            self.typing_room = None;
            self.bars_away = false;
            self.toolbar_kept = false;
            return;
        }
        let safe = crate::safe_area::current();
        let title = if compact || hidden { 0.0 } else { crate::chrome::title_row_height() };
        let (mut menus, mut tools, mut status) = (0.0, 0.0, 0.0);
        if !at_bottom && !hidden {
            menus = if self.show_menu_bar && !compact { crate::menu_bar::menu_bar_height() } else { 0.0 };
            tools = if self.show_toolbar { crate::chrome::toolbar_row_height() } else { 0.0 };
            status = touch_mode::bar_height(crate::status_bar::STATUS_BAR_HEIGHT);
        }
        let over = f32::from(window.viewport_size().height) - safe[1] - safe[3] - covered - crate::keyboard_toolbar::keyboard_toolbar_height();
        let (room, away) = typing_room(over, title + menus + tools + status);
        // A field of the toolbar is typed in: the toolbar stays, alone (with the title row and the menu bar over it, it would be under the keyboard itself). While the bars are away no field that is
        // where they were can be theirs.
        let bars_bottom = safe[1] + title + menus + tools;
        let field = (!self.bars_away || self.toolbar_kept) && crate::text_field_registry::focused_input_bounds(window, cx).is_some_and(|b| f32::from(b.bottom()) <= bars_bottom + 0.5);
        self.toolbar_kept = away && tools > 0.0 && (size || field);
        self.bars_away = away;
        self.typing_room = Some(if self.toolbar_kept { (room - tools).max(0.0) } else { room });
    }

    /// Whether the body has fewer lines over the soft keyboard than it should, even with the bars away: what is not typed into (the rulers, the sheet tabs, the notices) is left out too.
    pub fn typing_room_is_low(&self) -> bool {
        self.typing_room.is_some_and(|room| self.bars_away || room < LEAST_TYPING_ROOM)
    }
}

/// Which ends of a sideways scroll have more to show: `(left, right)`.
pub fn more_to_scroll(handle: &ScrollHandle) -> (bool, bool) {
    let offset = f32::from(handle.offset().x);
    let max = f32::from(handle.max_offset().x);
    (offset < -0.5, max > 0.5 && -offset < max - 0.5)
}

/// The shadows at the ends of a bar that scrolls sideways, drawn over its whole area (put it last in a `relative` parent of the
/// bar's size). It reads the scroll at paint time, so it follows the scroll without the bar being built again.
pub(crate) fn edge_shadows(handle: &ScrollHandle) -> impl IntoElement {
    let handle = handle.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (left, right) = more_to_scroll(&handle);
            let dark: Hsla = Hsla { h: 0., s: 0., l: 0., a: EDGE_SHADOW_ALPHA };
            let clear: Hsla = Hsla { h: 0., s: 0., l: 0., a: 0. };
            let width = px(EDGE_SHADOW_WIDTH).min(bounds.size.width / 2.);
            if left {
                let shadow = Bounds { origin: bounds.origin, size: size(width, bounds.size.height) };
                window.paint_quad(fill(shadow, linear_gradient(90., linear_color_stop(dark, 0.), linear_color_stop(clear, 1.))));
            }
            if right {
                let shadow = Bounds { origin: point(bounds.right() - width, bounds.origin.y), size: size(width, bounds.size.height) };
                window.paint_quad(fill(shadow, linear_gradient(90., linear_color_stop(clear, 0.), linear_color_stop(dark, 1.))));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod k0131_k10_tests {
    /// K0131 K10: where the bars are is the width's and the machine's (`bars_at_bottom`, `has_touch_input`), never the input in use or a time: the two bodies do not read `touch_mode::current`/`now`,
    /// `is_touch_device`, `touch_seen`, `mouse_seen`, `finger_press` or a clock. (This is what shut the way the first fix of K0131 was about: a mouse event that moved the bars.)
    #[test]
    fn k10_the_bars_do_not_read_the_input_history() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/narrow_layout.rs")).unwrap();
        let body = |name: &str| {
            let at = text.find(name).unwrap_or_else(|| panic!("{name}"));
            let rest = &text[at..];
            let end = rest.find("\n}\n").expect("the end of the function");
            rest[..end].to_string()
        };
        for name in ["pub fn bars_at_bottom(", "fn has_touch_input("] {
            let code: String = body(name).lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            for word in ["touch_mode::current", "touch_mode::now", "is_touch_device", "touch_seen", "mouse_seen", "finger_press", "Instant", "clock::"] {
                assert!(!code.contains(word), "{name} reads {word}: the bars' place must not depend on the input in use");
            }
        }
    }
}

#[cfg(test)]
mod typing_room_tests {
    use super::{LEAST_TYPING_ROOM, typing_room};

    #[test]
    fn the_bars_give_their_height_only_when_the_body_is_low() {
        // Upright: they stay. On its side: they go, and all of the height is the body's. No bar shown: nothing goes.
        assert_eq!(typing_room(500., 152.), (348., false));
        assert_eq!(typing_room(152. + LEAST_TYPING_ROOM, 152.), (LEAST_TYPING_ROOM, false));
        assert_eq!(typing_room(81., 152.), (81., true));
        assert_eq!(typing_room(81., 0.), (81., false));
        assert_eq!(typing_room(-5., 36.), (0., true));
    }
}
