// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/247)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use crate::appearance::AppearanceTracker;
use crate::dispatcher::AndroidDispatcher;
use crate::display::{AndroidDisplay, AndroidDisplayState};
use crate::input::{
    AndroidButton, AndroidButtonMask, AndroidInputSource, AndroidToolType, PointerAction,
    PointerEventData, PointerKind, PointerOutput, PointerTracker,
};
use crate::jni_bridge::{self, ImeBridgeEvent};
use crate::window::{AndroidWindow, AndroidWindowInner};
use android_activity::input::{
    Axis, Button, ButtonState, InputEvent, KeyAction, KeyCharacterMap, KeyEvent, KeyMapChar,
    Keycode, MetaState, MotionAction, Source, ToolType,
};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use anyhow::Result;
use futures::channel::oneshot;
use gpui::{
    Action, AnyWindowHandle, AppLifecyclePhase, BackgroundExecutor, ClipboardItem, CursorStyle,
    DummyKeyboardMapper, ForegroundExecutor, KeyDownEvent, KeyUpEvent, Keymap, Keystroke, Menu,
    MenuItem, Modifiers, PathPromptOptions, PinchEvent, Platform, PlatformDisplay, PlatformInput,
    PlatformKeyboardLayout, PlatformKeyboardMapper, PlatformTextSystem, PlatformWindow,
    Task, ThermalState, TouchEvent, TouchId, TouchPhase, WindowAppearance,
    WindowParams, WindowVisibility, point, px,
};
use gpui_wgpu::{CosmicTextSystem, GpuContext};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const TAP_SLOP_PX: f32 = 8.0;

/// What the platform keeps of the touches, to know a tap (for the soft keyboard).
#[derive(Debug, Clone, Copy, Default)]
struct TapState {
    /// Fingers on the screen now.
    active: u32,
    start: (f32, f32),
    /// The only finger has not moved out of the slop since it went down.
    candidate: bool,
}

#[derive(Debug, Clone, Copy)]
enum TouchState {
    Idle,
    Single {
        pointer_id: i32,
        last: (f32, f32),
    },
    Pinch {
        p1_id: i32,
        p1: (f32, f32),
        p2_id: i32,
        p2: (f32, f32),
        last_dist: f32,
    },
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn midpoint(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

struct AndroidKeyboardLayout;

impl PlatformKeyboardLayout for AndroidKeyboardLayout {
    fn id(&self) -> &str {
        "us"
    }

    fn name(&self) -> &str {
        "US"
    }
}

#[derive(Default)]
struct PlatformCallbacks {
    quit: Option<Box<dyn FnMut() -> bool>>,
    reopen: Option<Box<dyn FnMut()>>,
    app_lifecycle: Option<Box<dyn FnMut(AppLifecyclePhase)>>,
    memory_warning: Option<Box<dyn FnMut()>>,
    system_settings: Option<Box<dyn FnMut()>>,
    open_urls: Option<Box<dyn FnMut(Vec<String>)>>,
}

use crate::keyboard_check::{KeyboardAction, KeyboardCheck};

pub struct AndroidPlatform {
    app: AndroidApp,
    dispatcher: Arc<AndroidDispatcher>,
    text_system: Arc<CosmicTextSystem>,
    gpu_context: GpuContext,
    display_state: Arc<Mutex<AndroidDisplayState>>,
    window: RefCell<Option<Rc<AndroidWindowInner>>>,
    callbacks: RefCell<PlatformCallbacks>,
    /// The text the keyboard is composing now, as it last said.
    composing: RefCell<String>,
    quit_requested: Cell<bool>,
    touch_state: Cell<TouchState>,
    tap: Cell<TapState>,
    /// Mouse / trackpad / stylus pointer state machine (GitHub #435 G3).
    pointer_tracker: RefCell<PointerTracker>,
    /// Last stylus tap start for optional soft-keyboard tap arming when no hardware keyboard is present.
    stylus_tap: Cell<TapState>,
    /// Whether a mouse/trackpad cursor is currently visible (G3-5).
    cursor_visible: Cell<bool>,
    /// Last `PointerIcon` type sent to `IbisActivity.setPointerIcon` for JNI deduplication.
    last_cursor_icon: Cell<Option<i32>>,
    /// Cached Android `KeyCharacterMap` per input device id (cleared on `ConfigChanged`, G4-2).
    key_maps: RefCell<HashMap<i32, KeyCharacterMap>>,
    /// Pending dead-key combining accent for hardware keyboard composition (G4-2).
    dead_accent: Cell<Option<char>>,
    /// Post-tap soft keyboard check state (K0162 R8: evaluated strictly after `dispatch_frame()`).
    keyboard_check: Cell<KeyboardCheck>,
    /// The soft keyboard the window was last laid out with (K0064).
    keyboard_seen: Cell<jni_bridge::KeyboardInfo>,
    safe_area_seen: Cell<[f32; 4]>,
    density_seen: Cell<Option<f32>>,
    /// The last OS appearance delivered to the active window (K0152).
    appearance_seen: RefCell<AppearanceTracker>,
}

impl AndroidPlatform {
    /// `callback` runs when the system's settings (the language, the region...) were changed while the app runs.
    pub fn on_system_settings_changed(&self, callback: Box<dyn FnMut()>) {
        self.callbacks.borrow_mut().system_settings = Some(callback);
    }

    pub fn new(app: AndroidApp) -> Self {
        jni_bridge::init(&app);
        let waker = app.create_waker();
        let dispatcher = Arc::new(AndroidDispatcher::new(waker));
        let text_system = Arc::new(CosmicTextSystem::new("sans-serif"));
        let scale_factor = crate::input::resolve_scale_factor(
            jni_bridge::display_density(),
            app.config().density(),
            2.0,
        );
        let display_state = Arc::new(Mutex::new(AndroidDisplayState {
            physical_width: 1080,
            physical_height: 1920,
            scale_factor,
        }));

        Self {
            app,
            dispatcher,
            text_system,
            gpu_context: Rc::new(RefCell::new(None)),
            display_state,
            window: RefCell::new(None),
            composing: RefCell::default(),
            callbacks: RefCell::new(PlatformCallbacks::default()),
            quit_requested: Cell::new(false),
            touch_state: Cell::new(TouchState::Idle),
            tap: Cell::new(TapState::default()),
            pointer_tracker: RefCell::new(PointerTracker::default()),
            stylus_tap: Cell::new(TapState::default()),
            cursor_visible: Cell::new(false),
            last_cursor_icon: Cell::new(None),
            key_maps: RefCell::new(HashMap::new()),
            dead_accent: Cell::new(None),
            keyboard_check: Cell::new(KeyboardCheck::default()),
            keyboard_seen: Cell::new(jni_bridge::KeyboardInfo::HIDDEN),
            safe_area_seen: Cell::new([0.0; 4]),
            density_seen: Cell::new(jni_bridge::display_density()),
            appearance_seen: RefCell::new(AppearanceTracker::new(crate::appearance::current())),
        }
    }

    fn current_scale_factor(&self) -> f32 {
        let current = self.display_state.lock().scale_factor;
        crate::input::resolve_scale_factor(
            jni_bridge::display_density(),
            self.app.config().density(),
            current,
        )
    }

    fn update_display_from_window(&self) {
        if let Some(win) = self.app.native_window() {
            let w = (win.width().max(1)) as u32;
            let h = (win.height().max(1)) as u32;
            let scale = self.current_scale_factor();
            if let Some(window) = self.window.borrow().as_ref() {
                window.notify_resize(w, h, scale);
            } else {
                let mut state = self.display_state.lock();
                state.physical_width = w;
                state.physical_height = h;
                state.scale_factor = scale;
            }
        }
    }

    /// The OS appearance changed (light / dark, K0152): notify the window so `palette::watch` reapplies the theme and pressed token.
    fn handle_appearance(&self) {
        let Some(window) = self.window.borrow().clone() else {
            return;
        };
        let now = crate::appearance::current();
        let changed = self.appearance_seen.borrow_mut().sync_with(now, |_| {});
        if changed {
            window.notify_appearance_changed();
        }
    }

    /// The soft keyboard, safe area, or display density moved: lay out the window again (K0064 / #435 G5-1).
    fn handle_keyboard(&self) {
        let now = jni_bridge::keyboard();
        let area = jni_bridge::safe_area();
        let density = jni_bridge::display_density();
        if now == self.keyboard_seen.get()
            && area == self.safe_area_seen.get()
            && density == self.density_seen.get()
        {
            return;
        }
        self.keyboard_seen.set(now);
        self.safe_area_seen.set(area);
        self.density_seen.set(density);
        self.update_display_from_window();
    }

    /// One touch of the screen for gpui's touch recognizer (K0065).
    fn touch(window: &AndroidWindowInner, id: i32, phase: TouchPhase, at: (f32, f32)) {
        window.dispatch_input(PlatformInput::Touch(TouchEvent {
            id: TouchId(id as u64),
            phase,
            position: point(px(at.0), px(at.1)),
            predicted_position: None,
            force: None,
        }));
    }

    fn send_key(&self, window: &AndroidWindowInner, key: &str) {
        if let Ok(keystroke) = Keystroke::parse(key) {
            window.dispatch_input(PlatformInput::KeyDown(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            }));
            window.dispatch_input(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
            window.request_frame();
        }
    }

    fn handle_ime_events(&self) {
        let events = jni_bridge::drain_ime_events();
        if events.is_empty() {
            return;
        }
        let Some(window) = self.window.borrow().clone() else {
            return;
        };
        for event in events {
            match event {
                ImeBridgeEvent::Commit(text) => {
                    self.composing.borrow_mut().clear();
                    // The keyboard's Enter may come as text: "\n", or the letters and then "\n" ("あ\n"). The letters are committed and the Enter is the key
                    // (a cell's Enter commits it and goes down; a document's is a new paragraph), whichever way the keyboard sent it.
                    let letters = text.trim_end_matches(['\n', '\r']);
                    let enter = letters.len() < text.len() && !letters.contains(['\n', '\r']);
                    let commit = if enter { letters } else { text.as_str() };
                    if !commit.is_empty() {
                        window.with_input_handler(|handler| {
                            handler.replace_text_in_range(None, commit);
                        });
                    }
                    if enter {
                        log::info!("ibis-android: ime enter via commitText({:?})", text);
                        self.send_key(&window, "enter");
                    }
                    window.request_frame();
                }
                ImeBridgeEvent::FinishComposing => {
                    // "leaves the text as it is" (InputConnection.finishComposingText; the system asks it as the app goes to the background too): what is being composed is put in. A document's
                    // body keeps it beside the text until then, and unmarking alone took it away (K0305 A1).
                    let composed = std::mem::take(&mut *self.composing.borrow_mut());
                    window.with_input_handler(|handler| {
                        if !composed.is_empty() && handler.marked_text_range().is_some() {
                            handler.replace_text_in_range(None, &composed);
                        } else {
                            handler.unmark_text();
                        }
                    });
                    window.request_frame();
                }
                ImeBridgeEvent::Composing(text) => {
                    self.composing.replace(text.clone());
                    window.with_input_handler(|handler| {
                        handler.replace_and_mark_text_in_range(None, &text, None);
                    });
                    window.request_frame();
                }
                ImeBridgeEvent::Chord(chord) => self.send_key(&window, chord),
                ImeBridgeEvent::Backspace => self.send_key(&window, "backspace"),
                ImeBridgeEvent::Back => self.send_key(&window, "androidback"),
                ImeBridgeEvent::Enter => {
                    log::info!("ibis-android: ime enter via the Enter key event");
                    self.send_key(&window, "enter")
                }
            }
        }
    }

    fn modifiers_from_meta(meta: MetaState) -> Modifiers {
        Modifiers {
            control: meta.ctrl_on(),
            alt: meta.alt_on(),
            shift: meta.shift_on(),
            platform: false,
            function: false,
        }
    }

    fn map_tool_type(tool: ToolType) -> AndroidToolType {
        match tool {
            ToolType::Finger => AndroidToolType::Finger,
            ToolType::Stylus => AndroidToolType::Stylus,
            ToolType::Mouse => AndroidToolType::Mouse,
            ToolType::Eraser => AndroidToolType::Eraser,
            ToolType::Palm => AndroidToolType::Palm,
            _ => AndroidToolType::Unknown,
        }
    }

    fn map_source(source: Source) -> AndroidInputSource {
        match source {
            Source::Touchscreen => AndroidInputSource::Touchscreen,
            Source::Mouse => AndroidInputSource::Mouse,
            Source::MouseRelative => AndroidInputSource::MouseRelative,
            Source::Touchpad => AndroidInputSource::Touchpad,
            Source::Stylus => AndroidInputSource::Stylus,
            Source::BluetoothStylus => AndroidInputSource::BluetoothStylus,
            _ => AndroidInputSource::Other,
        }
    }

    fn map_button(button: Button) -> AndroidButton {
        match button {
            Button::Primary => AndroidButton::Primary,
            Button::Secondary => AndroidButton::Secondary,
            Button::Tertiary => AndroidButton::Tertiary,
            Button::Back => AndroidButton::Back,
            Button::Forward => AndroidButton::Forward,
            Button::StylusPrimary => AndroidButton::StylusPrimary,
            Button::StylusSecondary => AndroidButton::StylusSecondary,
            _ => AndroidButton::Unknown,
        }
    }

    fn map_button_state(state: ButtonState) -> AndroidButtonMask {
        let mut bits = 0u32;
        if state.primary() {
            bits |= AndroidButtonMask::PRIMARY;
        }
        if state.secondary() {
            bits |= AndroidButtonMask::SECONDARY;
        }
        if state.teriary() {
            bits |= AndroidButtonMask::TERTIARY;
        }
        if state.back() {
            bits |= AndroidButtonMask::BACK;
        }
        if state.forward() {
            bits |= AndroidButtonMask::FORWARD;
        }
        if state.stylus_primary() {
            bits |= AndroidButtonMask::STYLUS_PRIMARY;
        }
        if state.stylus_secondary() {
            bits |= AndroidButtonMask::STYLUS_SECONDARY;
        }
        AndroidButtonMask(bits)
    }

    fn resolve_unicode_char(&self, key_event: &KeyEvent) -> Option<char> {
        let device_id = key_event.device_id();
        let map = {
            let mut cache = self.key_maps.borrow_mut();
            if let Some(existing) = cache.get(&device_id) {
                existing.clone()
            } else if let Ok(loaded) = self.app.device_key_character_map(device_id) {
                cache.insert(device_id, loaded.clone());
                loaded
            } else {
                return None;
            }
        };
        let mapped = map.get(key_event.key_code(), key_event.meta_state()).ok()?;
        match mapped {
            KeyMapChar::None => None,
            KeyMapChar::CombiningAccent(accent) => {
                if key_event.action() == KeyAction::Down {
                    self.dead_accent.set(Some(accent));
                }
                None
            }
            KeyMapChar::Unicode(ch) => {
                if key_event.action() == KeyAction::Down
                    && let Some(accent) = self.dead_accent.take()
                {
                    return map.get_dead_char(accent, ch).ok().flatten().or(Some(ch));
                }
                Some(ch)
            }
        }
    }

    fn handle_hardware_key(&self, window: &AndroidWindowInner, key_event: &KeyEvent) -> InputStatus {
        let code = key_event.key_code();
        if code == Keycode::Back {
            // Back is the app's (K0133 item 12): what it does (close the menu or dialog, the keyboard, leave the document, the start window to the background) is `BaseEditor::handle_back`, asked for by the key
            // `androidback` as `ImeBridgeEvent::Back` is. Android 12 and before (the OPPO CPH2099 is 11) give this key event to the native input queue first: answering Handled with only the keyboard hidden left
            // `onBackPressed` (and so `nativeOnBack`) never reached, and Back did nothing but hide the keyboard. Android 13 and later with the callback do not give it here (the callback is the way), so it is one press, not two.
            // The release is taken too, so that the activity's own handling of it (`onBackPressed` after a tracked press) does not make it two.
            if key_event.action() == KeyAction::Down && key_event.repeat_count() == 0 {
                log::info!("ibis-android: Back key event (the native input queue) -> the app's Back");
                self.send_key(window, "androidback");
            }
            return InputStatus::Handled;
        }
        let meta = key_event.meta_state();
        let mut modifiers = Self::modifiers_from_meta(meta);
        window.modifiers.set(modifiers);
        if key_event.action() == KeyAction::Down {
            let mut kc = self.keyboard_check.get();
            kc.disarm();
            self.keyboard_check.set(kc);
            // What the keyboard app typed before this key is put in before it.
            self.handle_ime_events();
        }
        // The right Alt alone is AltGr where the layout has a character for it ("@" of a German keyboard): the key is that character then, and a chord where it has none.
        let alt_gr = crate::input::may_be_alt_gr(meta.ctrl_on(), meta.alt_left_on(), meta.alt_right_on(), meta.meta_on());
        let unicode_char = if modifiers.control || (modifiers.alt && !alt_gr) {
            None
        } else {
            self.resolve_unicode_char(key_event)
        };
        if alt_gr && unicode_char.is_some_and(|c| !c.is_control() && c != ' ') {
            modifiers.alt = false;
        }
        // A dead accent waits for its letter (`resolve_unicode_char`): the key itself types nothing.
        let dead = key_event.action() == KeyAction::Down && unicode_char.is_none() && self.dead_accent.get().is_some();
        let Some(keystroke) = crate::input::translate_hardware_key(
            u32::from(code),
            modifiers,
            unicode_char,
        ) else {
            return InputStatus::Unhandled;
        };
        match key_event.action() {
            KeyAction::Down => {
                let result = window.dispatch_input(PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: keystroke.clone(),
                    is_held: key_event.repeat_count() > 0,
                    prefer_character_input: false,
                }));
                // Nothing of the app took the key: it is typed, as the other systems' windows do (K0355).
                if let Some(text) = crate::input::text_of_key(&keystroke, !result.propagate, meta.meta_on(), dead) {
                    let composed = std::mem::take(&mut *self.composing.borrow_mut());
                    window.with_input_handler(|handler| {
                        if !composed.is_empty() && handler.marked_text_range().is_some() {
                            handler.replace_text_in_range(None, &composed);
                        }
                        handler.replace_text_in_range(None, text);
                    });
                }
                window.request_frame();
                InputStatus::Handled
            }
            KeyAction::Up => {
                window.dispatch_input(PlatformInput::KeyUp(KeyUpEvent { keystroke }));
                window.request_frame();
                InputStatus::Handled
            }
            _ => InputStatus::Unhandled,
        }
    }

    fn handle_open_paths(&self) {
        // K0135: while the app has not registered what opens files (it does so as it starts), the paths stay in the queue: draining them to nobody lost the file of a cold start by VIEW.
        if self.callbacks.borrow().open_urls.is_none() {
            return;
        }
        let paths = jni_bridge::drain_open_paths();
        if paths.is_empty() {
            return;
        }
        let mut cb = self.callbacks.borrow_mut().open_urls.take();
        if let Some(ref mut callback) = cb {
            callback(paths);
        }
        let mut slot = self.callbacks.borrow_mut();
        if slot.open_urls.is_none() {
            slot.open_urls = cb;
        }
    }

    fn handle_input_events(&self) {
        let Ok(mut iter) = self.app.input_events_iter() else {
            return;
        };
        let Some(window) = self.window.borrow().clone() else {
            return;
        };
        let scale = self.current_scale_factor();

        while iter.next(|event| match event {
            InputEvent::KeyEvent(key_event) => self.handle_hardware_key(&window, key_event),
            InputEvent::MotionEvent(motion) => {
                if motion.pointer_count() == 0 {
                    return InputStatus::Unhandled;
                }
                let action = motion.action();
                let action_idx = motion.pointer_index().min(motion.pointer_count() - 1);
                let active_ptr = motion.pointer_at_index(action_idx);
                let kind = crate::input::classify_pointer(
                    Self::map_tool_type(active_ptr.tool_type()),
                    Self::map_source(motion.source()),
                );
                if kind == PointerKind::Ignore {
                    return InputStatus::Handled;
                }

                // Hover, scroll, and mouse button actions always go through the desktop pointer path
                // even when a peripheral reports `ToolType::Unknown` (G3-1..G3-4).
                let pointer_action = match action {
                    MotionAction::HoverEnter => Some(PointerAction::HoverEnter),
                    MotionAction::HoverMove => Some(PointerAction::HoverMove),
                    MotionAction::HoverExit => Some(PointerAction::HoverExit),
                    MotionAction::ButtonPress => Some(PointerAction::ButtonPress),
                    MotionAction::ButtonRelease => Some(PointerAction::ButtonRelease),
                    MotionAction::Scroll => Some(PointerAction::Scroll),
                    MotionAction::Down if kind != PointerKind::Touch => Some(PointerAction::Down),
                    MotionAction::Move if kind != PointerKind::Touch => Some(PointerAction::Move),
                    MotionAction::Up if kind != PointerKind::Touch => Some(PointerAction::Up),
                    MotionAction::Cancel if kind != PointerKind::Touch => Some(PointerAction::Cancel),
                    _ => None,
                };

                if let Some(pa) = pointer_action {
                    let modifiers = Self::modifiers_from_meta(motion.meta_state());
                    window.modifiers.set(modifiers);
                    let pos = (active_ptr.x() / scale, active_ptr.y() / scale);
                    if kind == PointerKind::Mouse
                        || matches!(
                            pa,
                            PointerAction::HoverEnter
                                | PointerAction::HoverMove
                                | PointerAction::ButtonPress
                                | PointerAction::Scroll
                        )
                    {
                        self.cursor_visible.set(true);
                        self.tap.set(TapState::default());
                        self.touch_state.set(TouchState::Idle);
                        let mut kc = self.keyboard_check.get();
                        kc.disarm();
                        self.keyboard_check.set(kc);
                    } else if kind == PointerKind::Stylus {
                        match pa {
                            PointerAction::Down => {
                                self.stylus_tap.set(TapState { active: 1, start: pos, candidate: true });
                            }
                            PointerAction::Move => {
                                let mut tap = self.stylus_tap.get();
                                if tap.candidate && distance(tap.start, pos) >= TAP_SLOP_PX {
                                    tap.candidate = false;
                                    self.stylus_tap.set(tap);
                                }
                            }
                            PointerAction::Up => {
                                let tap = self.stylus_tap.get();
                                if tap.candidate {
                                    let mut kc = self.keyboard_check.get();
                                    kc.arm_for_tap(false, jni_bridge::has_hardware_keyboard());
                                    self.keyboard_check.set(kc);
                                }
                                self.stylus_tap.set(TapState::default());
                            }
                            PointerAction::Cancel => {
                                self.stylus_tap.set(TapState::default());
                            }
                            _ => {}
                        }
                    }

                    let ev = PointerEventData {
                        action: pa,
                        raw_x: active_ptr.x(),
                        raw_y: active_ptr.y(),
                        scale,
                        action_button: Self::map_button(motion.action_button()),
                        button_mask: Self::map_button_state(motion.button_state()),
                        vscroll: active_ptr.axis_value(Axis::Vscroll),
                        hscroll: active_ptr.axis_value(Axis::Hscroll),
                        modifiers,
                        event_time_ms: motion.event_time() / 1_000_000,
                    };
                    let outputs = self.pointer_tracker.borrow_mut().handle(ev);
                    for out in outputs {
                        match out {
                            PointerOutput::HoverChanged(hovered) => window.set_hovered(hovered),
                            PointerOutput::Input(input) => {
                                window.dispatch_input(input);
                            }
                        }
                    }
                    window.request_frame();
                    return InputStatus::Handled;
                }

                // Finger touch on touchscreen: routed to GPUI's touch recognizer (K0065) as before.
                self.cursor_visible.set(false);
                let ptr_id = active_ptr.pointer_id();
                let pos = (active_ptr.x() / scale, active_ptr.y() / scale);

                match action {
                    MotionAction::Down => {
                        self.tap.set(TapState { active: 1, start: pos, candidate: true });
                        self.touch_state.set(TouchState::Single { pointer_id: ptr_id, last: pos });
                        Self::touch(&window, ptr_id, TouchPhase::Started, pos);
                        InputStatus::Handled
                    }
                    MotionAction::PointerDown => {
                        let mut tap = self.tap.get();
                        tap.active += 1;
                        tap.candidate = false;
                        self.tap.set(tap);
                        Self::touch(&window, ptr_id, TouchPhase::Started, pos);
                        if let TouchState::Single { pointer_id: p1_id, last: p1 } = self.touch_state.get()
                            && ptr_id != p1_id
                        {
                            let dist = distance(p1, pos).max(1.0);
                            let mid = midpoint(p1, pos);
                            self.touch_state.set(TouchState::Pinch { p1_id, p1, p2_id: ptr_id, p2: pos, last_dist: dist });
                            window.dispatch_input(PlatformInput::Pinch(PinchEvent {
                                position: point(px(mid.0), px(mid.1)),
                                delta: 0.0,
                                modifiers: Modifiers::default(),
                                phase: TouchPhase::Started,
                            }));
                        }
                        window.request_frame();
                        InputStatus::Handled
                    }
                    MotionAction::Move => {
                        let mut tap = self.tap.get();
                        let mut state = self.touch_state.get();
                        for p in motion.pointers() {
                            let id = p.pointer_id();
                            let pt = (p.x() / scale, p.y() / scale);
                            Self::touch(&window, id, TouchPhase::Moved, pt);
                            match &mut state {
                                TouchState::Single { pointer_id, last } if *pointer_id == id => {
                                    *last = pt;
                                    if tap.candidate && distance(tap.start, pt) >= TAP_SLOP_PX {
                                        tap.candidate = false;
                                    }
                                }
                                TouchState::Pinch { p1_id, p1, p2_id, p2, .. } => {
                                    if id == *p1_id {
                                        *p1 = pt;
                                    } else if id == *p2_id {
                                        *p2 = pt;
                                    }
                                }
                                _ => {}
                            }
                        }
                        self.tap.set(tap);
                        if let TouchState::Pinch { p1, p2, last_dist, p1_id, p2_id } = state {
                            let new_dist = distance(p1, p2).max(1.0);
                            let delta = (new_dist / last_dist.max(1.0)) - 1.0;
                            let mid = midpoint(p1, p2);
                            state = TouchState::Pinch { p1_id, p1, p2_id, p2, last_dist: new_dist };
                            window.dispatch_input(PlatformInput::Pinch(PinchEvent {
                                position: point(px(mid.0), px(mid.1)),
                                delta,
                                modifiers: Modifiers::default(),
                                phase: TouchPhase::Moved,
                            }));
                        }
                        self.touch_state.set(state);
                        window.request_frame();
                        InputStatus::Handled
                    }
                    MotionAction::PointerUp => {
                        Self::touch(&window, ptr_id, TouchPhase::Ended, pos);
                        let mut tap = self.tap.get();
                        tap.active = tap.active.saturating_sub(1);
                        tap.candidate = false;
                        self.tap.set(tap);
                        if let TouchState::Pinch { p1, p2, .. } = self.touch_state.get() {
                            let mid = midpoint(p1, p2);
                            window.dispatch_input(PlatformInput::Pinch(PinchEvent {
                                position: point(px(mid.0), px(mid.1)),
                                delta: 0.0,
                                modifiers: Modifiers::default(),
                                phase: TouchPhase::Ended,
                            }));
                            self.touch_state.set(TouchState::Idle);
                        }
                        window.request_frame();
                        InputStatus::Handled
                    }
                    MotionAction::Up | MotionAction::Cancel => {
                        let cancelled = motion.action() == MotionAction::Cancel;
                        if cancelled {
                            for p in motion.pointers() {
                                Self::touch(&window, p.pointer_id(), TouchPhase::Cancelled, (p.x() / scale, p.y() / scale));
                            }
                        } else {
                            Self::touch(&window, ptr_id, TouchPhase::Ended, pos);
                        }
                        let tap = self.tap.get();
                        if !cancelled && tap.candidate {
                            // A tap: whether the soft keyboard shows is decided after the post-tap frame is drawn (K0162 R8),
                            // and suppressed when a physical keyboard is attached (#435 G4-3).
                            let mut kc = self.keyboard_check.get();
                            kc.arm_for_tap(false, jni_bridge::has_hardware_keyboard());
                            self.keyboard_check.set(kc);
                        }
                        self.tap.set(TapState::default());
                        if let TouchState::Pinch { p1, p2, .. } = self.touch_state.get() {
                            let mid = midpoint(p1, p2);
                            window.dispatch_input(PlatformInput::Pinch(PinchEvent {
                                position: point(px(mid.0), px(mid.1)),
                                delta: 0.0,
                                modifiers: Modifiers::default(),
                                phase: TouchPhase::Ended,
                            }));
                        }
                        self.touch_state.set(TouchState::Idle);
                        window.request_frame();
                        InputStatus::Handled
                    }
                    _ => InputStatus::Unhandled,
                }
            }
            _ => InputStatus::Unhandled,
        }) {}
    }
}

impl Platform for AndroidPlatform {
    fn background_executor(&self) -> BackgroundExecutor {
        BackgroundExecutor::new(Arc::clone(&self.dispatcher) as Arc<dyn gpui::PlatformDispatcher>)
    }

    fn foreground_executor(&self) -> ForegroundExecutor {
        ForegroundExecutor::new(Arc::clone(&self.dispatcher) as Arc<dyn gpui::PlatformDispatcher>)
    }

    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        Arc::clone(&self.text_system) as Arc<dyn PlatformTextSystem>
    }

    fn run(&self, on_finish_launching: Box<dyn 'static + FnOnce()>) {
        let mut launch_cb = Some(on_finish_launching);
        let mut splash = crate::splash::SplashState::default();

        while !self.quit_requested.get() {
            let frame = self.window.borrow().as_ref().is_some_and(|w| *w.frame_requested.lock());
            let timeout = Some(self.dispatcher.main_queue().may_sleep(frame));

            let mut should_break = false;
            self.app.poll_events(timeout, |event| match event {
                PollEvent::Main(main_event) => match main_event {
                    MainEvent::InitWindow { .. } => {
                        self.update_display_from_window();
                        if let Some(cb) = launch_cb.take() {
                            cb();
                        } else if let Some(win) = self.app.native_window() {
                            if let Some(window) = self.window.borrow().as_ref() {
                                window.set_native_window(Some(win));
                            }
                        }
                    }
                    MainEvent::WindowResized { .. } | MainEvent::ContentRectChanged { .. } => {
                        self.update_display_from_window();
                    }
                    MainEvent::ConfigChanged { .. } => {
                        self.key_maps.borrow_mut().clear();
                        self.dead_accent.set(None);
                        self.update_display_from_window();
                        if let Some(cb) = self.callbacks.borrow_mut().system_settings.as_mut() {
                            cb();
                        }
                    }
                    MainEvent::TerminateWindow { .. } => {
                        if let Some(window) = self.window.borrow().as_ref() {
                            window.set_native_window(None);
                        }
                    }
                    MainEvent::GainedFocus => {
                        if let Some(window) = self.window.borrow().as_ref() {
                            window.is_active.set(true);
                            window.visibility.set(WindowVisibility::Visible);
                            if let Some(cb) =
                                window.callbacks.borrow_mut().active_status_change.as_mut()
                            {
                                cb(true);
                            }
                            window.request_frame();
                        }
                        if let Some(cb) = self.callbacks.borrow_mut().app_lifecycle.as_mut() {
                            cb(AppLifecyclePhase::Active);
                        }
                    }
                    MainEvent::LostFocus => {
                        if let Some(window) = self.window.borrow().as_ref() {
                            window.is_active.set(false);
                            if let Some(cb) =
                                window.callbacks.borrow_mut().active_status_change.as_mut()
                            {
                                cb(false);
                            }
                        }
                        if let Some(cb) = self.callbacks.borrow_mut().app_lifecycle.as_mut() {
                            cb(AppLifecyclePhase::Inactive);
                        }
                    }
                    // Not at the pause: a window beside this one (split screen, a dialog of the system) pauses the activity, which is still on the screen. The system waits for this thread at
                    // SaveState (`onSaveInstanceState`, after `onStop` from API 28, before it on the older ones), and may end the process only after it: what the callback writes is on the
                    // disk by then (K0305 A1).
                    MainEvent::Stop | MainEvent::SaveState { .. } => {
                        if let Some(cb) = self.callbacks.borrow_mut().app_lifecycle.as_mut() {
                            cb(AppLifecyclePhase::Background);
                        }
                    }
                    MainEvent::Resume { .. } => {
                        if let Some(cb) = self.callbacks.borrow_mut().app_lifecycle.as_mut() {
                            cb(AppLifecyclePhase::Foreground);
                        }
                    }
                    MainEvent::LowMemory => {
                        gpui::gpu_memory::warn_low_memory();
                        if let Some(cb) = self.callbacks.borrow_mut().memory_warning.as_mut() {
                            cb();
                        }
                    }
                    MainEvent::Destroy => {
                        should_break = true;
                    }
                    _ => {}
                },
                PollEvent::Wake => {}
                _ => {}
            });

            if should_break {
                break;
            }

            self.handle_appearance();
            self.handle_input_events();
            self.handle_keyboard();
            self.handle_ime_events();
            self.handle_open_paths();
            self.dispatcher.main_queue().run_turn(|runnable| {
                runnable.run();
            });

            if let Some(window) = self.window.borrow().clone() {
                let active = window.is_surface_active();
                let drew = window.dispatch_frame();
                // K0162 R8: evaluate `query_accepts_text_input()` strictly AFTER `dispatch_frame()` (matching iOS and Web),
                // so closing a dialog whose field held focus never reads the stale pre-tap InputState and pops the keyboard.
                let mut kc = self.keyboard_check.get();
                if kc.is_pending() {
                    let accepts_text = drew
                        && window
                            .with_input_handler(|h| h.query_accepts_text_input())
                            .unwrap_or(false);
                    let hw_kb = jni_bridge::has_hardware_keyboard();
                    log::debug!("keyboard check after frame (drew={drew}, hw_kb={hw_kb}): accepts_text_input={accepts_text}");
                    match kc.after_frame_with_hardware(drew, accepts_text, hw_kb) {
                        KeyboardAction::Show => jni_bridge::show_keyboard(),
                        KeyboardAction::Hide => jni_bridge::hide_keyboard(),
                        KeyboardAction::RequestFrame => window.request_frame(),
                        KeyboardAction::None => {}
                    }
                    self.keyboard_check.set(kc);
                }
                // K0133 item 20: the logo over the surface goes when a frame with content is finished on the GPU, not after a number of turns of this loop
                // (the surface is black until then): the one condition is `splash::splash_may_go`.
                splash = splash.after_turn(active, drew, window.content_frames());
                if crate::splash::splash_may_go(splash) {
                    log::info!("splash: the logo goes (frames drawn {}, with content ready {})", splash.presented, splash.content_ready);
                    jni_bridge::hide_splash();
                    splash = splash.released();
                }
            }
        }
    }

    fn quit(&self) {
        self.quit_requested.set(true);
    }

    fn restart(&self, _binary_path: Option<PathBuf>, _arguments: Vec<OsString>) {}

    fn activate(&self, _ignoring_other_apps: bool) {}

    fn hide(&self) {}

    fn hide_other_apps(&self) {}

    fn unhide_other_apps(&self) {}

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        vec![Rc::new(AndroidDisplay::new(Arc::clone(&self.display_state)))]
    }

    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(Rc::new(AndroidDisplay::new(Arc::clone(&self.display_state))))
    }

    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.window.borrow().as_ref().map(|w| w.handle)
    }

    fn open_window(
        &self,
        handle: AnyWindowHandle,
        _options: WindowParams,
    ) -> anyhow::Result<Box<dyn PlatformWindow>> {
        let native_window = self.app.native_window();
        let inner = AndroidWindowInner::new(
            handle,
            Arc::clone(&self.display_state),
            native_window,
            Rc::clone(&self.gpu_context),
            self.app.create_waker(),
        )?;
        *self.window.borrow_mut() = Some(Rc::clone(&inner));
        self.appearance_seen
            .borrow_mut()
            .sync_with(crate::appearance::current(), |_| {});
        Ok(Box::new(AndroidWindow { inner }))
    }

    fn window_appearance(&self) -> WindowAppearance {
        crate::appearance::current()
    }

    fn open_url(&self, url: &str) {
        jni_bridge::open_url(url);
    }

    fn on_open_urls(&self, callback: Box<dyn FnMut(Vec<String>)>) {
        self.callbacks.borrow_mut().open_urls = Some(callback);
    }

    fn register_url_scheme(&self, _url: &str) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    fn prompt_for_paths(
        &self,
        _options: PathPromptOptions,
    ) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>> {
        jni_bridge::pick_file_for_open()
    }

    fn prompt_for_new_path(
        &self,
        _directory: &Path,
        suggested_name: Option<&str>,
    ) -> oneshot::Receiver<Result<Option<PathBuf>>> {
        jni_bridge::pick_path_for_save(suggested_name)
    }

    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }

    fn reveal_path(&self, _path: &Path) {}

    fn open_with_system(&self, _path: &Path) {}

    fn on_quit(&self, callback: Box<dyn FnMut() -> bool>) {
        self.callbacks.borrow_mut().quit = Some(callback);
    }

    fn on_reopen(&self, callback: Box<dyn FnMut()>) {
        self.callbacks.borrow_mut().reopen = Some(callback);
    }

    fn on_system_sleep(&self, _callback: Box<dyn FnMut()>) {}

    fn on_system_wake(&self, _callback: Box<dyn FnMut()>) {}

    fn on_app_lifecycle(&self, callback: Box<dyn FnMut(AppLifecyclePhase)>) {
        self.callbacks.borrow_mut().app_lifecycle = Some(callback);
    }

    fn on_memory_warning(&self, callback: Box<dyn FnMut()>) {
        self.callbacks.borrow_mut().memory_warning = Some(callback);
    }

    fn set_menus(&self, _menus: Vec<Menu>, _keymap: &Keymap) {}

    fn set_dock_menu(&self, _menu: Vec<MenuItem>, _keymap: &Keymap) {}

    fn on_app_menu_action(&self, _callback: Box<dyn FnMut(&dyn Action)>) {}

    fn on_will_open_app_menu(&self, _callback: Box<dyn FnMut()>) {}

    fn on_validate_app_menu_command(&self, _callback: Box<dyn FnMut(&dyn Action) -> bool>) {}

    fn thermal_state(&self) -> ThermalState {
        ThermalState::Nominal
    }

    fn on_thermal_state_change(&self, _callback: Box<dyn FnMut()>) {}

    fn prevent_idle_sleep(&self, _reason: &str) -> Task<Result<gpui::ActivityGuard>> {
        Task::ready(Ok(gpui::ActivityGuard::noop()))
    }

    fn app_path(&self) -> Result<PathBuf> {
        Ok(PathBuf::from("/"))
    }

    fn path_for_auxiliary_executable(&self, _name: &str) -> Result<PathBuf> {
        anyhow::bail!("auxiliary executables are not supported on Android")
    }

    fn set_cursor_style(&self, style: CursorStyle) {
        let icon = crate::input::pointer_icon_type(style);
        if self.last_cursor_icon.replace(Some(icon)) != Some(icon) {
            jni_bridge::set_pointer_icon(icon);
        }
    }

    fn hide_cursor_until_mouse_moves(&self) {
        self.cursor_visible.set(false);
        let hidden = crate::input::POINTER_ICON_NULL;
        if self.last_cursor_icon.replace(Some(hidden)) != Some(hidden) {
            jni_bridge::set_pointer_icon(hidden);
        }
    }

    fn is_cursor_visible(&self) -> bool {
        self.cursor_visible.get()
    }

    fn should_auto_hide_scrollbars(&self) -> bool {
        true
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        jni_bridge::get_clipboard_text().map(ClipboardItem::new_string)
    }

    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(text) = item.text() {
            jni_bridge::set_clipboard_text(&text);
        }
    }

    fn write_credentials(&self, _url: &str, _username: &str, _password: &[u8]) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    fn read_credentials(&self, _url: &str) -> Task<Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Ok(None))
    }

    fn delete_credentials(&self, _url: &str) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(AndroidKeyboardLayout)
    }

    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }

    fn on_keyboard_layout_change(&self, _callback: Box<dyn FnMut()>) {}
}
