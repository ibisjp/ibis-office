// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! One finger on the page scrolls it, as Word's and Excel's phone versions do (GitHub issue #330; it was "one finger selects and moves, two fingers scroll": K0065, whose
//! Q1 is rewritten).
//!
//! gpui's touch recognizer (`forks/gpui-pre/src/gestures.rs`) reads the raw touches of every platform alike: a tap, a pan (a scroll of one
//! finger with its coasting, `touch_fingers` 1), and two fingers moving together (a scroll with `touch_fingers` 2, with coasting too; the first
//! finger's gesture is taken back as #209 says). The window offers each touch as a *touch drag* before it is anything else (`TouchDragEvent`); the window's root
//! claims it only when the finger has a drag of its own to make (`page_drag_wanted_at`): a mode that draws or crops, a selected shape (its body and handles), a splitter, or the
//! second touch of a double or triple tap (held and dragged: it widens the word or paragraph the tap selected). A claimed touch gives the page the press, the moves and the release of the mouse at
//! the finger's places. Any other touch is not claimed: it is the recognizer's tap (the caret, the cell, the shape; double and triple taps count), its long press (the context menu, K0073) or its pan,
//! which scrolls the page with the inertia and the bounce of `UIScrollView`.
//!
//! A touch that began outside the page (a panel, a list, a bar) is not claimed: it scrolls, and coasts and stretches at the end as
//! `UIScrollView` does.

use gpui_kit::*;

use crate::editor::BaseEditor;

// The times and distances of the taps and the long press are the system's row of `touch_mode::gesture_for` (K0116 Q2: one table, with the published values in its comment).
fn multi_tap_slop() -> f32 {
    ibis_office_base::touch_mode::gesture().multi_tap_slop
}
fn multi_tap_interval() -> std::time::Duration {
    std::time::Duration::from_millis(ibis_office_base::touch_mode::gesture().multi_tap_interval_ms)
}
/// A finger that comes down within this of the last one (at the same place) is the next of a double or triple tap: the interval between the lifts and a tap's own time.
fn repeat_interval() -> std::time::Duration {
    std::time::Duration::from_millis(ibis_office_base::touch_mode::gesture().repeat_interval_ms)
}
/// A touch that moves less than this is a tap.
fn tap_slop() -> f32 {
    ibis_office_base::touch_mode::gesture().tap_slop
}
/// A finger held within [`tap_slop`] this long is the right click (K0073).
fn long_press() -> std::time::Duration {
    std::time::Duration::from_millis(ibis_office_base::touch_mode::gesture().long_press_ms)
}

/// How far outside a selected shape a finger still takes hold of it and its handles, and how far from a splitter's line (K0084): `touch_mode::touch_reach()`, half of the system's
/// target to each side, so a handle or a line is [`touch_mode::min_target`] across where the mouse has the line's own few points. One value, derived (K0113 R2).
fn grab_reach() -> f32 {
    ibis_office_base::touch_mode::touch_reach()
}

/// The state of the touch drags of a window (`BaseEditor::touch_scroll`).
#[derive(Default)]
pub struct TouchScroll {
    /// A touch that began on the page is being given to it as the mouse.
    dragging: bool,
    /// The mouse's press has been sent for it (it moved out of the tap slop).
    pressed: bool,
    /// Where it began, how many clicks it is, and the last tap (when, where, how many clicks) for counting a double click.
    started_at: Point<Pixels>,
    clicks: usize,
    last_tap: Option<(crate::clock::Instant, Point<Pixels>, usize)>,
    /// The last touch that went down on the page (a scroll's too): when, where, and which of a double or triple tap it is.
    last_start: Option<(crate::clock::Instant, Point<Pixels>, usize)>,
    /// The wait for the long press (dropped when the finger moves out of the slop, lifts, or is taken back) and whether it has come:
    /// the right click was sent, and the rest of this touch (its moves and its lift) sends nothing, so that the lift does not click the menu away.
    long_press: Option<Task<()>>,
    long_pressed: bool,
    /// The touch took hold of a splitter (K0084): how far the finger's places are from the line's (the press, the moves and the release are sent at the line's
    /// places: the finger's plus this), so a finger beside the line, within [`reach`], moves it as one on it does.
    splitter: Option<Point<Pixels>>,
    /// The touch took hold of a handle of a text selection (GitHub issue #330): its mouse is sent with the shift key held, so that the press and the moves widen the selection from its
    /// other end (the anchor) and do not start a new one.
    extend: bool,
    /// While a handle is dragged (`extend`) the wait that scrolls the page on when the finger is held near its top or bottom edge, and where the finger is (K0116 H12).
    edge: Option<Task<()>>,
    finger: Point<Pixels>,
    /// A touch that began outside an open list (K0133 item 8): it closed the list and the rest of it (its moves and its lift) is nobody's: nothing is sent to the page.
    swallow: bool,
}

/// A handle or dragged row held within this many pixels of the top or bottom edge scrolls on (the nearer the edge, the faster).
pub(crate) const EDGE_ZONE: f32 = 40.;
/// The most the page scrolls in one tick of the held handle, in pixels (at the edge itself): a design choice of this app, about 1500 px a second at the edge, not measured on iOS.
const EDGE_STEP: f32 = 24.;
pub(crate) const EDGE_TICK: std::time::Duration = std::time::Duration::from_millis(16);

impl TouchScroll {
    /// The modifiers of the mouse a touch drag sends.
    fn modifiers(&self) -> Modifiers {
        Modifiers { shift: self.extend, ..Default::default() }
    }
}

impl BaseEditor {
    /// Whether a finger that goes down at `position` is the mouse for the page.
    fn finger_drags_at(&self, position: Point<Pixels>, cx: &App) -> bool {
        // A finger is a finger whatever the value of `touch_mode` says: the first finger on a computer in mouse mode drags the page as touch does (K0113 H8); the value turns
        // to touch when it is lifted.
        !self.dialog_is_modal() && self.workspace_bounds.is_some_and(|bounds| bounds.contains(&position)) && !self.popup_at(position, cx)
    }

    /// Whether a menu or a dropdown list that is open lies over `position`: a finger on it scrolls it (K0078), it is not the page's mouse. (A menu, its submenus and the menu
    /// search's list are the ones that lie over the page and scroll; the other popups keep what they did.)
    fn popup_at(&self, position: Point<Pixels>, cx: &App) -> bool {
        if let Some(open) = self.open_menu.as_ref() {
            let mut menu = Some(open.popup_entity().clone());
            while let Some(m) = menu {
                if m.read(cx).painted_bounds().contains(&position) {
                    return true;
                }
                menu = m.read(cx).shown_submenu();
            }
        }
        self.toolbar_search_open.and_then(|id| self.toolbar_search_scrolls.get(id)).is_some_and(|handle| handle.bounds().contains(&position))
    }

    /// Whether a finger that goes down at `position` on the page has a drag of its own to make (GitHub issue #330: one finger on the page scrolls, as Word's and Excel's phone
    /// versions do): a mode that the finger's drag draws or crops in, or a shape that is selected (its body and its handles: a finger's reach around it) that the drag moves or
    /// resizes. Anything else is a scroll; the finger's tap, long press and the like are the window's own gestures then.
    fn page_drag_wanted_at(&self, position: Point<Pixels>) -> bool {
        if !matches!(self.tool, crate::editor::Tool::Select) || self.crop_mode.is_some() {
            return true;
        }
        if !self.uses_shape_edit() {
            // A document's floating shape (and a workbook's drawings) are the format's own: it says whether the finger is on the selected one.
            return crate::format::with_format!(self, touch_hits_selection(self, position, grab_reach()));
        }
        let Some(layout) = self.slide_layout() else { return false };
        let reach = px(grab_reach());
        self.selected_shapes().iter().any(|shape| {
            let f = shape.frame;
            let (left, top) = (layout.origin.x + layout.to_px(f.x), layout.origin.y + layout.to_px(f.y));
            let (right, bottom) = (left + layout.to_px(f.width), top + layout.to_px(f.height));
            position.x >= left - reach && position.x <= right + reach && position.y >= top - reach && position.y <= bottom + reach
        })
    }

    /// A touch drag offered by the window: claimed when it began on the page. Returns whether it is.
    ///
    /// Nothing is sent to the page when the finger goes down: a second finger that comes at once makes the two a scroll (and an IME's composition
    /// must not be broken by the first). The press is sent when the finger has moved out of the tap slop (a drag, at the place it began), or with the
    /// release (a tap).
    pub(crate) fn on_touch_drag(&mut self, event: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Every touch is a finger's: the wheel and the moves that come with a finger's scroll are not a mouse's while the fingers move (K0113: `note_mouse_used` leaves out what is within
        // half a second of a finger; with two fingers the window's touch session is taken back at the second one, so the first one's start is not enough).
        self.last_touch_at = Some(crate::clock::Instant::now());
        match event.phase {
            TouchPhase::Moved if self.touch_scroll.swallow => true,
            TouchPhase::Ended | TouchPhase::Cancelled if self.touch_scroll.swallow => {
                self.touch_scroll.swallow = false;
                true
            }
            TouchPhase::Started => {
                // K0133 item 8: a touch that begins outside an open list only closes it, whether it is a tap or a drag (a scroll of the page under it is not made).
                self.touch_scroll.swallow = false;
                if self.toolbar_search_open.is_some() && !self.dropdown_surface.get().is_some_and(|bounds| bounds.contains(&event.start_position)) {
                    self.dismiss_toolbar_dropdown(window, cx);
                    self.touch_scroll.swallow = true;
                    return true;
                }
                // A splitter's line within a finger's reach is taken first (also in a dialog, and outside the page).
                // A handle of the text selection within a finger's reach is taken first (a document's knobs at the selection's two ends): the drag widens the selection.
                let mut splitter = self.splitter_shift_at(event.start_position);
                self.touch_scroll.extend = false;
                if splitter.is_none() && self.finger_drags_at(event.start_position, cx) {
                    // The text being edited (a shape's, a cell's) has its handles here; a document's selection has its own (the format's).
                    let grabbed = match self.touch_grab_text_handle(event.start_position, grab_reach()) {
                        Some(shift) => Some(shift),
                        None => crate::format::with_format!(self, touch_grab_selection_handle(self, event.start_position, grab_reach())),
                    };
                    if let Some(shift) = grabbed {
                        splitter = Some(shift);
                        self.touch_scroll.extend = true;
                    }
                }
                let position = event.start_position;
                let on_page = self.finger_drags_at(position, cx);
                // A finger that comes down again where the last one did, soon after, is the next tap of a double or triple tap (the window counts the taps it makes itself; this
                // counts the touches, whether they were taps or not). Held and dragged, it is the page's mouse: the way of selecting by touch now that one finger scrolls (select the
                // word by the double tap's second touch and drag on to widen it by words, the triple tap's by paragraphs).
                let repeated = on_page.then(|| match &self.touch_scroll.last_start {
                    Some((at, last, count)) if at.elapsed() <= repeat_interval() && distance(*last, position) <= multi_tap_slop() => count % 3 + 1,
                    _ => 1,
                });
                if let Some(count) = repeated {
                    self.touch_scroll.last_start = Some((crate::clock::Instant::now(), position, count));
                }
                if splitter.is_none() && (!on_page || (!self.page_drag_wanted_at(position) && repeated.unwrap_or(1) < 2)) {
                    // Not the page's mouse (GitHub issue #330): the touch is a tap, a long press or a pan that scrolls the page, with its coasting and its bounce.
                    return false;
                }
                let clicks = match &self.touch_scroll.last_tap {
                    Some((at, last, count)) if at.elapsed() <= multi_tap_interval() && distance(*last, position) <= multi_tap_slop() => count % 3 + 1,
                    _ => repeated.unwrap_or(1),
                };
                self.touch_scroll.dragging = true;
                self.touch_scroll.pressed = false;
                self.touch_scroll.started_at = position;
                self.touch_scroll.clicks = clicks;
                self.touch_scroll.long_pressed = false;
                self.touch_scroll.splitter = splitter;
                // (A finger on a splitter has no right click.)
                self.touch_scroll.long_press = splitter.is_none().then(|| cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(long_press()).await;
                    this.update_in(cx, |this, window, cx| this.long_press_on_page(window, cx)).ok();
                }));
                true
            }
            TouchPhase::Moved if self.touch_scroll.dragging && self.touch_scroll.long_pressed => true,
            TouchPhase::Moved if self.touch_scroll.dragging => {
                let start = self.touch_scroll.started_at;
                let clicks = self.touch_scroll.clicks;
                let mut inputs = Vec::new();
                if !self.touch_scroll.pressed && distance(start, event.position) >= tap_slop() {
                    self.touch_scroll.pressed = true;
                    self.touch_scroll.long_press = None;
                    let at = self.at_line(start);
                    inputs.push(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers: self.touch_scroll.modifiers() }));
                    inputs.push(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: self.touch_scroll.modifiers(), click_count: clicks, first_mouse: false }));
                }
                if self.touch_scroll.pressed {
                    inputs.push(PlatformInput::MouseMove(MouseMoveEvent { position: self.at_line(event.position), pressed_button: Some(MouseButton::Left), modifiers: self.touch_scroll.modifiers() }));
                    self.send(inputs, window, cx);
                    // A handle held at the edge goes on scrolling (and widening) without the finger moving.
                    self.touch_scroll.finger = event.position;
                    if self.touch_scroll.extend && self.touch_scroll.edge.is_none() {
                        self.touch_scroll.edge = Some(cx.spawn_in(window, async move |this, cx| {
                            loop {
                                cx.background_executor().timer(EDGE_TICK).await;
                                if this.update_in(cx, |this, window, cx| this.edge_scroll_tick(window, cx)).is_err() {
                                    break;
                                }
                            }
                        }));
                    }
                }
                true
            }
            TouchPhase::Ended if self.touch_scroll.dragging && self.touch_scroll.long_pressed => {
                self.touch_scroll.edge = None;
                self.touch_scroll.dragging = false;
                self.touch_scroll.long_pressed = false;
                self.touch_scroll.last_tap = None;
                true
            }
            TouchPhase::Ended if self.touch_scroll.dragging => {
                self.touch_scroll.edge = None;
                self.touch_scroll.dragging = false;
                self.touch_scroll.long_press = None;
                let (clicks, position) = (self.touch_scroll.clicks, self.at_line(event.position));
                let mut inputs = Vec::new();
                if self.touch_scroll.splitter.is_some() && !self.touch_scroll.pressed {
                    // A tap on a splitter changes nothing.
                    self.touch_scroll.splitter = None;
                    return true;
                }
                if self.touch_scroll.pressed {
                    self.touch_scroll.last_tap = None;
                } else {
                    // A tap: the press and the release together, as a click.
                    self.touch_scroll.last_tap = Some((crate::clock::Instant::now(), position, clicks));
                    inputs.push(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: self.touch_scroll.modifiers() }));
                    inputs.push(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers: self.touch_scroll.modifiers(), click_count: clicks, first_mouse: false }));
                }
                self.touch_scroll.pressed = false;
                self.touch_scroll.splitter = None;
                inputs.push(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers: self.touch_scroll.modifiers(), click_count: clicks }));
                self.send(inputs, window, cx);
                true
            }
            // Taken back (a second finger came down, #209): the window ends the touch session as cancelled, and the page's changes since are undone.
            TouchPhase::Cancelled if self.touch_scroll.dragging => {
                // A splitter that was being moved goes back to where it was taken (the mouse back to the press and released there).
                if self.touch_scroll.splitter.is_some() && self.touch_scroll.pressed {
                    let at = self.at_line(self.touch_scroll.started_at);
                    self.send(
                        vec![
                            PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), modifiers: self.touch_scroll.modifiers() }),
                            PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: self.touch_scroll.modifiers(), click_count: 1 }),
                        ],
                        window,
                        cx,
                    );
                }
                self.touch_scroll.splitter = None;
                self.touch_scroll.extend = false;
                self.touch_scroll.edge = None;
                self.touch_scroll.dragging = false;
                self.touch_scroll.long_press = None;
                self.touch_scroll.long_pressed = false;
                self.touch_scroll.pressed = false;
                self.touch_scroll.last_tap = None;
                true
            }
            _ => false,
        }
    }

    /// One tick of a handle held near any edge of the workspace: the page scrolls on (vertically and/or horizontally),
    /// and the mouse is sent at the finger's place again so that the selection widens to the cell/text now under it.
    fn edge_scroll_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.touch_scroll.dragging || !self.touch_scroll.pressed || !self.touch_scroll.extend {
            self.touch_scroll.edge = None;
            return;
        }
        let Some(bounds) = self.workspace_bounds else { return };
        let (left, right, x) = (f32::from(bounds.left()), f32::from(bounds.right()), f32::from(self.touch_scroll.finger.x));
        let (top, bottom, y) = (f32::from(bounds.top()), f32::from(bounds.bottom()), f32::from(self.touch_scroll.finger.y));
        let depth_x = if x > right - EDGE_ZONE {
            -((x - (right - EDGE_ZONE)) / EDGE_ZONE).clamp(0., 1.)
        } else if x < left + EDGE_ZONE {
            ((left + EDGE_ZONE - x) / EDGE_ZONE).clamp(0., 1.)
        } else {
            0.
        };
        let depth_y = if y > bottom - EDGE_ZONE {
            -((y - (bottom - EDGE_ZONE)) / EDGE_ZONE).clamp(0., 1.)
        } else if y < top + EDGE_ZONE {
            ((top + EDGE_ZONE - y) / EDGE_ZONE).clamp(0., 1.)
        } else {
            0.
        };
        if depth_x == 0. && depth_y == 0. {
            return;
        }
        let mut offset = self.workspace_scroll.offset();
        offset.x += px(depth_x * EDGE_STEP);
        offset.y += px(depth_y * EDGE_STEP);
        self.workspace_scroll.set_offset(offset);
        self.clamp_workspace_scroll();
        let position = self.at_line(self.touch_scroll.finger);
        self.send(vec![PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers: self.touch_scroll.modifiers() })], window, cx);
        cx.notify();
    }

    /// The finger has been held on the page for [`long_press`] without leaving the slop: the right click at the place it went down (the menu opens as a
    /// right click's does, with the caret as #140 has it), while the finger is still down.
    fn long_press_on_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.touch_scroll.long_press = None;
        if !self.touch_scroll.dragging || self.touch_scroll.pressed || self.touch_scroll.long_pressed {
            return;
        }
        self.touch_scroll.long_pressed = true;
        // The finger is still down: the right click sent for it is the finger's, not a mouse's (K0113: `note_mouse_used` leaves out the mouse events within half a second of a finger,
        // and the long press is sent 500 ms after the finger went down: without this the long press turned the window to a mouse before the menu opened).
        self.last_touch_at = Some(crate::clock::Instant::now());
        let position = self.touch_scroll.started_at;
        self.send(
            vec![
                PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() }),
                PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }),
                PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Right, position, modifiers: Modifiers::default(), click_count: 1 }),
            ],
            window,
            cx,
        );
    }

    /// The page gets `inputs` after the touch event that asked for them is over (the page's own handlers are not run inside this one).
    fn send(&self, inputs: Vec<PlatformInput>, window: &mut Window, cx: &mut Context<Self>) {
        window.defer(cx, move |window, cx| {
            for input in inputs {
                window.dispatch_event(input, cx);
            }
        });
    }

    /// An element to put in a splitter's line (inside the positioned line itself): the line's place is kept (`splitter_lines`) so that a finger within
    /// [`reach`] of it takes hold of it (`on_touch_drag`). The lines are forgotten with each render and kept again as they are drawn.
    pub fn splitter_mark(&self) -> impl IntoElement {
        let lines = self.splitter_lines.clone();
        crate::editor::bounds_observer(move |bounds, _, _| lines.borrow_mut().push(bounds))
    }

    /// How far a finger that goes down at `position` is from the line of the splitter it can take hold of: the nearest line within [`reach`] across it and
    /// along it, a vertical one (taller than wide) is moved across, a horizontal one down.
    fn splitter_shift_at(&self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        let mut best: Option<(f32, Point<Pixels>)> = None;
        // With a modal dialog open, only its own splitters (the settings dialog's): one of the window under it (the sidebar's) is covered and is not
        // taken (K0216: a long press on the medical image dialog's picture over the sidebar's edge was taken as that splitter's drag; the sidebar's line runs
        // the window's height, past the dialog).
        let modal = self.dialog_is_modal().then_some(self.dialog.bounds);
        let within = |line: &Bounds<Pixels>, b: Bounds<Pixels>| line.left() >= b.left() && line.right() <= b.right() && line.top() >= b.top() && line.bottom() <= b.bottom();
        for line in self.splitter_lines.borrow().iter().filter(|line| modal.is_none_or(|bounds| bounds.is_some_and(|b| within(line, b)))) {
            let (left, top, right, bottom) = (f32::from(line.left()), f32::from(line.top()), f32::from(line.right()), f32::from(line.bottom()));
            let (across, shift, along_ok) = if (right - left) <= (bottom - top) {
                let middle = (left + right) / 2.0;
                ((x - middle).abs(), point(px(middle - x), px(0.)), y >= top && y <= bottom)
            } else {
                let middle = (top + bottom) / 2.0;
                ((y - middle).abs(), point(px(0.), px(middle - y)), x >= left && x <= right)
            };
            if along_ok && across <= grab_reach() && best.as_ref().is_none_or(|(d, _)| across < *d) {
                best = Some((across, shift));
            }
        }
        best.map(|(_, shift)| shift)
    }

    /// `position` as the page gets it: at the line of the splitter the finger holds (K0084), else as it is.
    fn at_line(&self, position: Point<Pixels>) -> Point<Pixels> {
        match self.touch_scroll.splitter {
            Some(shift) => point(position.x + shift.x, position.y + shift.y),
            None => position,
        }
    }

    /// How far the body is stretched past an end of its scroll now (x, y; pixels).
    pub fn touch_overscroll(&self) -> (f32, f32) {
        (self.overscroll_x.get(), self.overscroll_y.get())
    }

    /// For the scenarios: a touch is being given to the page as the mouse.
    #[cfg(feature = "scenarios")]
    pub fn touch_dragging_for_scenario(&self) -> bool {
        self.touch_scroll.dragging
    }
}

fn distance(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    ((f32::from(a.x) - f32::from(b.x)).powi(2) + (f32::from(a.y) - f32::from(b.y)).powi(2)).sqrt()
}

/// The element (put once in the window's root) that offers the window's touch drags to the editor.
pub fn touch_scroll_listener(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor = cx.entity().downgrade();
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let editor = editor.clone();
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && editor.update(cx, |this, cx| this.on_touch_drag(event, window, cx)).unwrap_or(false) && event.phase == TouchPhase::Started {
                    window.prevent_default();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
