// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The text fields of the shared parts (`chrome::TextField`, `chrome::text_area_field`: the fields of dialogs and panels) that were drawn, so that:
//! - a press outside the focused field (mouse, touch tap, long press) takes the focus off it in one place (K0241, K0148 item 13), after committing any IME composition and notifying `Blur` before what was pressed acts;
//! - `keyboard_scroll::reveal_dialog_caret` sees only explicit edit/focus/view-shrink triggers and never undoes user scrolling (K0239).
use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{App, Bounds, Entity, EntityId, FocusHandle, Focusable as _, Global, Pixels, Point, ScrollHandle, WeakEntity, Window, WindowId};

#[derive(Clone)]
enum FieldRef {
    Input(WeakEntity<InputState>),
    Textarea(WeakEntity<TextareaState>),
}

impl FieldRef {
    fn entity_id(&self) -> EntityId {
        match self {
            Self::Input(w) => w.entity_id(),
            Self::Textarea(w) => w.entity_id(),
        }
    }

    fn is_alive(&self) -> bool {
        match self {
            Self::Input(w) => w.upgrade().is_some(),
            Self::Textarea(w) => w.upgrade().is_some(),
        }
    }
}

#[derive(Default)]
struct Registry(Vec<Field>);

struct Field {
    ref_: FieldRef,
    kind: crate::keyboard_kind::InputKind,
    /// The scrolling parts the field is in as it was last drawn, the innermost last (see [`scroll_scope`]).
    scrolls: Vec<ScrollHandle>,
    /// The `window` and frame generation in which this field was last drawn (so closed panels' fields are not treated as active).
    painted: (WindowId, u64),
}

impl Global for Registry {}

/// Monotonic frame counter per window, incremented in [`begin_frame`].
#[derive(Default)]
struct FrameGens(HashMap<WindowId, u64>);

impl Global for FrameGens {}

/// Bounds drawn in the current frame for each window whose press must keep the focus on the currently focused text field:
/// - `owner: Some(id)`: belongs to that specific field (its outer box with unit/clear/trailing/spinner buttons, K0241 RF6a) and only keeps focus when `id` itself is focused.
/// - `owner: None`: paired action buttons (search prev/next/replace, AI send/stop per K0241 Q1) and the soft keyboard toolbar (K0241 RF6d).
#[derive(Default)]
struct KeepFocusRegions(HashMap<WindowId, Vec<(Option<EntityId>, Bounds<Pixels>)>>);

impl Global for KeepFocusRegions {}

/// Fields whose `InputEvent::Blur` was already handled synchronously by [`blur_for_press_outside`] so that the deferred `InputBaseState::on_blur` in the next frame does not commit a second time.
/// Keyed with a monotonic token so an earlier blur's 2-frame cleanup cannot clear a rapid re-focus + re-blur on the same field.
#[derive(Default)]
struct JustBlurred {
    tokens: HashMap<EntityId, u64>,
    next_token: u64,
}

impl Global for JustBlurred {}

/// Synchronous commit callbacks registered by value-committing shared input parts (`number_field`, `slider`, `font_size`),
/// invoked immediately in [`blur_for_press_outside`] (Capture phase of MouseDown) so the field commits strictly BEFORE the pressed control's handler runs (K0241 RF4),
/// even when MouseDown and MouseUp are dispatched within the same update (touch tap, scenarios).
#[derive(Default)]
struct CommitHooks(HashMap<EntityId, std::rc::Rc<dyn Fn(&mut Window, &mut App)>>);

impl Global for CommitHooks {}

/// Per-window focus state tracked across render frames for [`is_focused_or_pending_blur`] (`#406` Layer 2).
/// Prevents GPUI's draw-before-blur order (`render()` running before `Window::draw()` fires `on_blur`) from
/// overwriting a field's typed text with stale document values when focus leaves via `focus_next`/`focus()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusTrackState {
    Focused,
    PendingBlur(u64),
    Blurred,
}

#[derive(Default)]
struct FocusSyncTracker(HashMap<(WindowId, EntityId), FocusTrackState>);

impl Global for FocusSyncTracker {}

/// Register a synchronous blur-commit callback for a registered field `entity_id` (K0241 RF4, #406 R1).
pub fn register_commit(entity_id: EntityId, commit: std::rc::Rc<dyn Fn(&mut Window, &mut App)>, cx: &mut App) {
    cx.default_global::<CommitHooks>().0.insert(entity_id, commit);
}

/// What changes when the user edits text, moves the caret, composes with an IME, or a multi-line field grows (K0239).
/// User scrolling (wheel, trackpad, touch, scrollbar) leaves every field here unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FieldEditKey {
    text_hash: u64,
    text_len: usize,
    cursor: usize,
    sel_start: usize,
    sel_end: usize,
    field_height: i32,
}

/// Snapshot of the focused registered field in a window, used by `keyboard_scroll::reveal_dialog_caret` (K0239).
pub(crate) struct FieldSnapshot {
    pub entity_id: EntityId,
    pub caret: Option<Bounds<Pixels>>,
    pub edit_key: FieldEditKey,
    pub scrolls: Vec<ScrollHandle>,
}

fn hash_str(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Called at the start of `BaseEditor::render` so that `painted_fields` only returns fields rendered in the latest frame.
pub(crate) fn begin_render_frame(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let frame_gen = cx.default_global::<FrameGens>().0.entry(id).or_insert(0);
    *frame_gen = frame_gen.wrapping_add(1);
}

/// Called at the start of painting a window so that `keep_focus` regions only reflect bounds painted in the current frame.
pub(crate) fn begin_paint_frame(window: &Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    cx.default_global::<KeepFocusRegions>().0.entry(id).or_default().clear();
}

fn current_frame_gen(window: &Window, cx: &App) -> u64 {
    let id = window.window_handle().window_id();
    cx.try_global::<FrameGens>().and_then(|g| g.0.get(&id).copied()).unwrap_or(0)
}

/// Record a region in `window` where a press must keep focus on the active dialog/panel text field (K0241 RF6a, RF6d, Q1).
/// Pass `owner = Some(entity_id)` for parts that belong to one specific field (its outer box and spinner), or `None` for paired buttons / the soft keyboard toolbar.
pub(crate) fn note_keep_focus(window: &Window, owner: Option<EntityId>, bounds: Bounds<Pixels>, cx: &mut App) {
    let id = window.window_handle().window_id();
    cx.default_global::<KeepFocusRegions>().0.entry(id).or_default().push((owner, bounds));
}

fn in_keep_focus(focused: EntityId, position: Point<Pixels>, window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<KeepFocusRegions>()
        .and_then(|r| r.0.get(&id))
        .is_some_and(|list| list.iter().any(|(owner, b)| (owner.is_none() || *owner == Some(focused)) && b.contains(&position)))
}

/// Whether `entity_id` already received a synchronous `InputEvent::Blur` from [`blur_for_press_outside`] for the current blur transition.
pub fn was_just_blurred(entity_id: EntityId, cx: &App) -> bool {
    cx.try_global::<JustBlurred>().is_some_and(|j| j.tokens.contains_key(&entity_id))
}

fn schedule_clear_just_blurred(entity_id: EntityId, token: u64, window: &mut Window) {
    window.on_next_frame(move |window, _cx| {
        window.on_next_frame(move |_, cx| {
            let jb = cx.default_global::<JustBlurred>();
            if jb.tokens.get(&entity_id) == Some(&token) {
                jb.tokens.remove(&entity_id);
            }
        });
    });
}

fn mark_just_blurred_now(entity_id: EntityId, window: &mut Window, cx: &mut App) {
    let jb = cx.default_global::<JustBlurred>();
    jb.next_token = jb.next_token.wrapping_add(1);
    let token = jb.next_token;
    jb.tokens.insert(entity_id, token);
    schedule_clear_just_blurred(entity_id, token, window);
}

fn mark_just_blurred_after_emit(entity_id: EntityId, window: &mut Window, cx: &mut App) {
    let jb = cx.default_global::<JustBlurred>();
    jb.next_token = jb.next_token.wrapping_add(1);
    let token = jb.next_token;
    // Queue insertion via `cx.defer` so it runs AFTER the synchronous `InputEvent::Blur` emitted just above has been delivered to subscribers (FIFO effect queue),
    // and BEFORE the next frame's `InputBaseState::on_blur` emits a second `InputEvent::Blur`.
    cx.defer(move |cx| {
        cx.default_global::<JustBlurred>().tokens.insert(entity_id, token);
    });
    schedule_clear_just_blurred(entity_id, token, window);
}

fn note_ref(ref_: FieldRef, kind: crate::keyboard_kind::InputKind, window: &Window, cx: &mut App) {
    let scrolls = cx.default_global::<Scopes>().0.clone();
    let painted = (window.window_handle().window_id(), current_frame_gen(window, cx));
    let id = ref_.entity_id();
    let is_focused_now = match &ref_ {
        FieldRef::Input(w) => w.upgrade().is_some_and(|e| e.read(cx).focus_handle(cx).is_focused(window)),
        FieldRef::Textarea(w) => w.upgrade().is_some_and(|e| e.read(cx).focus_handle(cx).is_focused(window)),
    };
    let mut dropped = Vec::new();
    let registry = cx.default_global::<Registry>();
    registry.0.retain(|f| {
        let alive = f.ref_.is_alive();
        if !alive {
            dropped.push(f.ref_.entity_id());
        }
        alive
    });
    match registry.0.iter_mut().find(|f| f.ref_.entity_id() == id) {
        Some(entry) => {
            entry.kind = kind;
            entry.scrolls = scrolls;
            entry.painted = painted;
        }
        None => registry.0.push(Field { ref_, kind, scrolls, painted }),
    }
    let window_id = window.window_handle().window_id();
    if is_focused_now {
        cx.default_global::<JustBlurred>().tokens.remove(&id);
        cx.default_global::<FocusSyncTracker>().0.insert((window_id, id), FocusTrackState::Focused);
    }
    if !dropped.is_empty() {
        let hooks = &mut cx.default_global::<CommitHooks>().0;
        for dead in &dropped {
            hooks.remove(dead);
        }
        let tracker = &mut cx.default_global::<FocusSyncTracker>().0;
        tracker.retain(|(_, eid), _| !dropped.contains(eid));
    }
}

/// Whether `entity_id` is currently focused OR just lost focus since the last render while GPUI's
/// end-of-frame `InputEvent::Blur` has not yet been delivered (`#406` Layer 2 draw-before-blur shield).
///
/// Idempotent within a single render frame (`current_frame_gen`). When transitioning `Focused -> !focused`
/// without `was_just_blurred`, keeps the field protected for the rest of the current draw pass and schedules
/// a next-frame refresh so invalid/discarded edits still revert cleanly after `on_blur` runs.
pub fn is_focused_or_pending_blur(entity_id: EntityId, is_focused_now: bool, window: &mut Window, cx: &mut App) -> bool {
    let win_id = window.window_handle().window_id();
    let key = (win_id, entity_id);
    if is_focused_now {
        cx.default_global::<JustBlurred>().tokens.remove(&entity_id);
        cx.default_global::<FocusSyncTracker>().0.insert(key, FocusTrackState::Focused);
        return true;
    }
    let frame_gen = current_frame_gen(window, cx);
    let prev = cx.try_global::<FocusSyncTracker>().and_then(|t| t.0.get(&key).copied());
    match prev {
        Some(FocusTrackState::Focused) => {
            if was_just_blurred(entity_id, cx) {
                cx.default_global::<FocusSyncTracker>().0.insert(key, FocusTrackState::Blurred);
                false
            } else {
                cx.default_global::<FocusSyncTracker>().0.insert(key, FocusTrackState::PendingBlur(frame_gen));
                window.on_next_frame(|window, _cx| {
                    window.refresh();
                });
                true
            }
        }
        Some(FocusTrackState::PendingBlur(pending_gen)) if pending_gen == frame_gen => true,
        _ => {
            cx.default_global::<FocusSyncTracker>().0.insert(key, FocusTrackState::Blurred);
            false
        }
    }
}

/// Sync a document-backed single-line `InputState` to `value` through the shared draw-before-blur shield (`#406`).
///
/// Overwrites the input when `document_changed` is true OR the field is neither focused nor awaiting an
/// undelivered end-of-frame `Blur`, and `should_overwrite(current_text, target_text)` is true.
/// Returns `true` if `set_value` was called.
pub fn sync_input_value_if<F>(
    input: &Entity<InputState>,
    value: impl Into<gpui_kit::SharedString>,
    document_changed: bool,
    should_overwrite: F,
    window: &mut Window,
    cx: &mut App,
) -> bool
where
    F: FnOnce(&str, &str) -> bool,
{
    let target: gpui_kit::SharedString = value.into();
    let focused_now = input.read(cx).focus_handle(cx).is_focused(window);
    let protected = is_focused_or_pending_blur(input.entity_id(), focused_now, window, cx);
    if !document_changed && protected {
        return false;
    }
    let current = input.read(cx).value().to_string();
    if !should_overwrite(&current, target.as_ref()) {
        return false;
    }
    input.update(cx, |i, cx| i.set_value(target, window, cx));
    true
}

/// Convenience wrapper for [`sync_input_value_if`] overwriting whenever the text differs from `value`.
pub fn sync_input_value(
    input: &Entity<InputState>,
    value: impl Into<gpui_kit::SharedString>,
    document_changed: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    sync_input_value_if(input, value, document_changed, |cur, target| cur != target, window, cx)
}

/// Sync a document-backed multi-line `TextareaState` to `value` through the shared draw-before-blur shield (`#406`).
/// Returns `true` if `set_value` was called.
pub fn sync_textarea_value(
    textarea: &Entity<TextareaState>,
    value: impl Into<gpui_kit::SharedString>,
    document_changed: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let target: gpui_kit::SharedString = value.into();
    let focused_now = textarea.read(cx).focus_handle(cx).is_focused(window);
    let protected = is_focused_or_pending_blur(textarea.entity_id(), focused_now, window, cx);
    if !document_changed && protected {
        return false;
    }
    if textarea.read(cx).value().as_ref() == target.as_ref() {
        return false;
    }
    textarea.update(cx, |s, cx| s.set_value(target, window, cx));
    true
}

/// A single-line field of `chrome::TextField` is drawn.
pub(crate) fn note(input: &Entity<InputState>, kind: crate::keyboard_kind::InputKind, window: &Window, cx: &mut App) {
    note_ref(FieldRef::Input(input.downgrade()), kind, window, cx);
}

/// A multi-line field of `chrome::text_area_field` is drawn.
pub(crate) fn note_textarea(input: &Entity<TextareaState>, window: &Window, cx: &mut App) {
    note_ref(FieldRef::Textarea(input.downgrade()), crate::keyboard_kind::InputKind::Text, window, cx);
}

enum LiveField {
    Input(Entity<InputState>),
    Textarea(Entity<TextareaState>),
}

impl LiveField {
    fn entity_id(&self) -> EntityId {
        match self {
            Self::Input(e) => e.entity_id(),
            Self::Textarea(e) => e.entity_id(),
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        match self {
            Self::Input(e) => e.read(cx).focus_handle(cx).is_focused(window),
            Self::Textarea(e) => e.read(cx).focus_handle(cx).is_focused(window),
        }
    }

    fn input_bounds(&self, cx: &App) -> Bounds<Pixels> {
        match self {
            Self::Input(e) => e.read(cx).input_bounds(),
            Self::Textarea(e) => e.read(cx).input_bounds(),
        }
    }

    fn cursor_bounds(&self, cx: &App) -> Option<Bounds<Pixels>> {
        match self {
            Self::Input(e) => e.read(cx).cursor_layout().map(|(b, _)| b),
            Self::Textarea(e) => e.read(cx).cursor_layout().map(|(b, _)| b),
        }
    }

    fn edit_key(&self, cx: &App) -> FieldEditKey {
        macro_rules! build {
            ($state:expr) => {{
                let val = $state.value();
                let sel = $state.selected_range();
                let ib = $state.input_bounds();
                FieldEditKey {
                    text_hash: hash_str(val.as_ref()),
                    text_len: val.len(),
                    cursor: $state.cursor(),
                    sel_start: sel.start,
                    sel_end: sel.end,
                    field_height: f32::from(ib.size.height).round() as i32,
                }
            }};
        }
        match self {
            Self::Input(e) => build!(e.read(cx)),
            Self::Textarea(e) => build!(e.read(cx)),
        }
    }

    fn enter_composition_only(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Input(e) => e.update(cx, |state, cx| state.enter_composition(window, cx)),
            Self::Textarea(e) => e.update(cx, |state, cx| state.enter_composition(window, cx)),
        }
    }

    fn commit_composition_and_blur(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Input(e) => e.update(cx, |state, cx| {
                state.enter_composition(window, cx);
                cx.emit(InputEvent::Blur);
            }),
            Self::Textarea(e) => e.update(cx, |state, cx| {
                state.enter_composition(window, cx);
                cx.emit(InputEvent::Blur);
            }),
        }
    }
}

fn live_entries(cx: &App) -> Vec<(LiveField, crate::keyboard_kind::InputKind, Vec<ScrollHandle>)> {
    let Some(registry) = cx.try_global::<Registry>() else { return Vec::new() };
    registry
        .0
        .iter()
        .filter_map(|f| {
            let live = match &f.ref_ {
                FieldRef::Input(w) => LiveField::Input(w.upgrade()?),
                FieldRef::Textarea(w) => LiveField::Textarea(w.upgrade()?),
            };
            Some((live, f.kind, f.scrolls.clone()))
        })
        .collect()
}

/// How far outside a field's text area a tap still counts as in the field (its padding, border and ✕) when no explicit `keep_focus` region wraps it: in pixels.
const FIELD_SLOP: f32 = 4.0;

/// The field of the registry that has the focus in `window`, with whether `position` is in it (or in a `keep_focus` region) or not:
/// `Some(true)` the press is in the field / keep-focus region, `Some(false)` it is outside, `None` no registered field has the focus.
pub fn focused_field_has(position: Point<Pixels>, window: &Window, cx: &mut App) -> Option<bool> {
    for (field, _, _) in live_entries(cx) {
        if field.is_focused(window, cx) {
            if in_keep_focus(field.entity_id(), position, window, cx) {
                return Some(true);
            }
            let bounds = field.input_bounds(cx);
            let outer = Bounds::new(
                gpui_kit::point(bounds.origin.x - gpui_kit::px(FIELD_SLOP), bounds.origin.y - gpui_kit::px(FIELD_SLOP)),
                gpui_kit::size(bounds.size.width + gpui_kit::px(2.0 * FIELD_SLOP), bounds.size.height + gpui_kit::px(2.0 * FIELD_SLOP)),
            );
            return Some(outer.contains(&position));
        }
    }
    None
}

/// Whether `position` is on any registered field painted in the latest frame of `window` (its text area, no slop): a press there is for that field, which takes the focus itself.
fn on_a_field(position: Point<Pixels>, window: &Window, cx: &App) -> bool {
    let target = (window.window_handle().window_id(), current_frame_gen(window, cx));
    let Some(registry) = cx.try_global::<Registry>() else { return false };
    registry.0.iter().any(|f| {
        if f.painted != target {
            return false;
        }
        match &f.ref_ {
            FieldRef::Input(w) => w.upgrade().is_some_and(|e| e.read(cx).input_bounds().contains(&position)),
            FieldRef::Textarea(w) => w.upgrade().is_some_and(|e| e.read(cx).input_bounds().contains(&position)),
        }
    })
}

/// Whether `position` is on an active scroll bar of a scrolling part the focused field is in (the bar takes its press and the field keeps the focus).
fn on_a_scroll_bar(position: Point<Pixels>, window: &Window, cx: &App) -> bool {
    let across = gpui_kit::px(ibis_office_base::touch_mode::control_size(crate::chrome::scrollbar::BAR_ACROSS));
    focused_scrolls(window, cx).iter().any(|s| {
        let b = s.bounds();
        let max = s.max_offset();
        let on_v = f32::from(max.y) > 0.5 && position.x >= b.right() - across;
        let on_h = f32::from(max.x) > 0.5 && position.y >= b.bottom() - across;
        b.contains(&position) && (on_v || on_h)
    })
}

fn commit_live_field(field: &LiveField, window: &mut Window, cx: &mut App) {
    let entity_id = field.entity_id();
    // Clear any leftover guard from an earlier blur before committing this blur.
    cx.default_global::<JustBlurred>().tokens.remove(&entity_id);
    // If the field's shared part registered a synchronous commit hook (`number_field`, `slider`, `font_size`, `synced_field`, ...),
    // run it right now so the value is committed STRICTLY BEFORE any pressed control's handler or next render runs (K0241 RF4, #406 R1),
    // and mark `JustBlurred` immediately so the deferred `on_blur` skips a duplicate commit.
    let hook = cx.try_global::<CommitHooks>().and_then(|h| h.0.get(&entity_id).cloned());
    if let Some(commit) = hook {
        field.enter_composition_only(window, cx);
        commit(window, cx);
        mark_just_blurred_now(entity_id, window, cx);
    } else {
        field.commit_composition_and_blur(window, cx);
        mark_just_blurred_after_emit(entity_id, window, cx);
    }
}

/// Synchronously commit the registered field `before` if focus actually moved away from it (`before != after`),
/// and clear any stale `JustBlurred` token on the newly focused field (`#406` Layer 1).
/// When a single-field focus trap wraps back onto the same field (`before == after`), nothing is committed or reset.
pub fn commit_if_focus_left(before: Option<EntityId>, window: &mut Window, cx: &mut App) -> bool {
    let after = focused_field(window, cx);
    if let Some(after_id) = after {
        cx.default_global::<JustBlurred>().tokens.remove(&after_id);
        let key = (window.window_handle().window_id(), after_id);
        cx.default_global::<FocusSyncTracker>().0.insert(key, FocusTrackState::Focused);
    }
    let Some(before_id) = before else {
        return false;
    };
    if after == Some(before_id) {
        return false;
    }
    let Some((field, _, _)) = live_entries(cx).into_iter().find(|(f, _, _)| f.entity_id() == before_id) else {
        return false;
    };
    commit_live_field(&field, window, cx);
    true
}

/// K0241: the one place a press (mouse left click, touch tap, touch long press, pen) outside the field that has the focus takes the focus off it,
/// committing any IME composition and emitting `InputEvent::Blur` before what was pressed acts.
/// Keeps focus when:
/// - a popup/context menu is open (`popup_open`, RF6f),
/// - the press is inside the focused field or a `keep_focus` region (its spinner/clear/trailing parts, paired search/AI buttons, or the soft keyboard toolbar: RF6a, RF6d, Q1),
/// - the press is on another registered field (it takes focus itself: RF2),
/// - the press is on a scrollbar of a scrolling container holding the field (RF6b).
/// When `container_focus` is given (e.g. an active dialog's `FocusHandle`), focus moves to the dialog container so Esc/Enter/Tab stay in the dialog (RF7); otherwise `window.blur(cx)` is called.
pub fn blur_for_press_outside(
    position: Point<Pixels>,
    container_focus: Option<&FocusHandle>,
    popup_open: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if popup_open {
        return false;
    }
    if focused_field_has(position, window, cx) != Some(false) || on_a_scroll_bar(position, window, cx) {
        return false;
    }
    let Some((field, _, _)) = live_entries(cx).into_iter().find(|(f, _, _)| f.is_focused(window, cx)) else {
        return false;
    };
    commit_live_field(&field, window, cx);
    if on_a_field(position, window, cx) {
        // Another registered field was pressed: it takes focus itself in its own mouse-down handler (do not close the soft keyboard by blurring to nothing in between, RF2).
        return false;
    }
    match container_focus {
        Some(focus) => focus.focus(window, cx),
        None => window.blur(cx),
    }
    true
}

/// K0168: if a registered text field currently has focus in `window`, ask the OS IME to complete its active composition.
pub fn commit_focused_composition(window: &mut Window, cx: &mut App) {
    if let Some((field, _, _)) = live_entries(cx).into_iter().find(|(f, _, _)| f.is_focused(window, cx)) {
        field.enter_composition_only(window, cx);
    }
}

/// Snapshot of the focused registered field in `window` (for `keyboard_scroll::reveal_dialog_caret`).
pub(crate) fn focused_snapshot(window: &Window, cx: &App) -> Option<FieldSnapshot> {
    for (field, _, scrolls) in live_entries(cx) {
        if field.is_focused(window, cx) {
            return Some(FieldSnapshot {
                entity_id: field.entity_id(),
                caret: field.cursor_bounds(cx),
                edit_key: field.edit_key(cx),
                scrolls: scrolls.into_iter().rev().collect(),
            });
        }
    }
    None
}

/// Which field has the focus (its entity), when one of the registered fields does.
pub fn focused_field(window: &Window, cx: &App) -> Option<EntityId> {
    live_entries(cx).into_iter().find(|(f, _, _)| f.is_focused(window, cx)).map(|(f, _, _)| f.entity_id())
}

/// Where the caret of the registered field that has the focus is in `window` (its rectangle as last painted), `None` when no registered field has the focus or its caret was not painted.
pub fn focused_caret(window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
    for (field, _, _) in live_entries(cx) {
        if field.is_focused(window, cx) {
            return field.cursor_bounds(cx);
        }
    }
    None
}

/// Where the registered field that has the focus was painted last, `None` when no registered field has it.
pub(crate) fn focused_input_bounds(window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
    live_entries(cx).into_iter().find(|(f, _, _)| f.is_focused(window, cx)).map(|(f, _, _)| f.input_bounds(cx))
}

/// The kind of the registered field that has the focus in `window`: what the soft keyboard is to be for now (`Text` when no registered field has it).
pub fn focused_kind(window: &Window, cx: &App) -> crate::keyboard_kind::InputKind {
    for (field, kind, _) in live_entries(cx) {
        if field.is_focused(window, cx) {
            return kind;
        }
    }
    Default::default()
}

/// The single-line fields painted in the latest frame of `window` (for scenarios that audit the currently open dialog/panel).
pub fn painted_fields(window: &Window, cx: &App) -> Vec<Entity<InputState>> {
    let target = (window.window_handle().window_id(), current_frame_gen(window, cx));
    cx.try_global::<Registry>()
        .map(|r| {
            r.0.iter()
                .filter(|f| f.painted == target)
                .filter_map(|f| match &f.ref_ {
                    FieldRef::Input(w) => w.upgrade(),
                    FieldRef::Textarea(_) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The multi-line fields (`chrome::text_area_field`) painted in the latest frame of `window` (for scenarios that audit the currently open dialog/panel).
pub fn painted_textareas(window: &Window, cx: &App) -> Vec<Entity<TextareaState>> {
    let target = (window.window_handle().window_id(), current_frame_gen(window, cx));
    cx.try_global::<Registry>()
        .map(|r| {
            r.0.iter()
                .filter(|f| f.painted == target)
                .filter_map(|f| match &f.ref_ {
                    FieldRef::Textarea(w) => w.upgrade(),
                    FieldRef::Input(_) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The registered single-line fields (for the scenarios).
pub fn registered_fields(cx: &App) -> Vec<Entity<InputState>> {
    cx.try_global::<Registry>()
        .map(|r| {
            r.0.iter()
                .filter_map(|f| match &f.ref_ {
                    FieldRef::Input(w) => w.upgrade(),
                    FieldRef::Textarea(_) => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The registered focus handles (both single-line `InputState` and multi-line `TextareaState`, for scenarios).
pub fn registered_focus_count(cx: &App) -> usize {
    live_entries(cx).len()
}

/// The scrolling parts that hold what is being drawn now, the innermost last: [`scroll_scope`] puts its handle here while its content is laid out, so that a field drawn inside it knows them.
#[derive(Default)]
struct Scopes(Vec<ScrollHandle>);

impl Global for Scopes {}

/// `content` inside a part that scrolls by `handle`: the fields (`chrome::TextField`, `chrome::text_area_field`) drawn in it record that they are in it (structure, not places: the same in a dialog, a settings page and a
/// sidebar panel, however the part is laid out). It lays `content` out as it is.
pub fn scroll_scope(handle: ScrollHandle, content: impl gpui_kit::IntoElement) -> ScrollScope {
    ScrollScope { handle, content: content.into_any_element() }
}

pub struct ScrollScope {
    handle: ScrollHandle,
    content: gpui_kit::AnyElement,
}

impl gpui_kit::IntoElement for ScrollScope {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui_kit::Element for ScrollScope {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, window: &mut Window, cx: &mut App) -> (gpui_kit::LayoutId, ()) {
        cx.default_global::<Scopes>().0.push(self.handle.clone());
        let layout = self.content.request_layout(window, cx);
        cx.default_global::<Scopes>().0.pop();
        (layout, ())
    }
    fn prepaint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.prepaint(window, cx);
    }
    fn paint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.paint(window, cx);
    }
}

/// Wrap `content` without affecting its layout so that pressing anywhere inside its painted bounds keeps focus on the currently focused dialog/panel text field (K0241 RF6d, Q1).
pub fn keep_field_focus(content: impl gpui_kit::IntoElement) -> KeepFieldFocus {
    keep_field_focus_for(None, content)
}

/// Same as [`keep_field_focus`], scoped to one specific field (`owner = Some(id)`): pressing inside keeps focus only when `id` itself is focused (K0241 RF6a: the field's own box, unit, trailing button and ▲▼ spinner).
pub fn keep_field_focus_for(owner: Option<EntityId>, content: impl gpui_kit::IntoElement) -> KeepFieldFocus {
    KeepFieldFocus { owner, content: content.into_any_element() }
}

pub struct KeepFieldFocus {
    owner: Option<EntityId>,
    content: gpui_kit::AnyElement,
}

impl gpui_kit::IntoElement for KeepFieldFocus {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui_kit::Element for KeepFieldFocus {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, window: &mut Window, cx: &mut App) -> (gpui_kit::LayoutId, ()) {
        (self.content.request_layout(window, cx), ())
    }
    fn prepaint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.prepaint(window, cx);
    }
    fn paint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        note_keep_focus(window, self.owner, bounds, cx);
        self.content.paint(window, cx);
    }
}

/// Wrap a multi-line `Textarea` element without affecting its layout so it registers with `text_field_registry` (inside any active [`scroll_scope`]) and keeps focus when pressed inside its own box.
pub fn registered_textarea(state: Entity<TextareaState>, content: impl gpui_kit::IntoElement) -> RegisteredTextarea {
    RegisteredTextarea { state, content: content.into_any_element() }
}

pub struct RegisteredTextarea {
    state: Entity<TextareaState>,
    content: gpui_kit::AnyElement,
}

impl gpui_kit::IntoElement for RegisteredTextarea {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui_kit::Element for RegisteredTextarea {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, window: &mut Window, cx: &mut App) -> (gpui_kit::LayoutId, ()) {
        note_textarea(&self.state, window, cx);
        (self.content.request_layout(window, cx), ())
    }
    fn prepaint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.prepaint(window, cx);
    }
    fn paint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        note_keep_focus(window, Some(self.state.entity_id()), bounds, cx);
        self.content.paint(window, cx);
    }
}

/// The scrolling parts of the field that has the focus in `window`, the innermost first.
pub fn focused_scrolls(window: &Window, cx: &App) -> Vec<ScrollHandle> {
    for (field, _, scrolls) in live_entries(cx) {
        if field.is_focused(window, cx) {
            return scrolls.into_iter().rev().collect();
        }
    }
    Vec::new()
}
