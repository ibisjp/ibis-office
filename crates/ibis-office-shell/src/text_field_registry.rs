// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The text fields of the shared part (`chrome::TextField`: the fields of the dialogs and of the panels of the sidebar) that were drawn, so that a tap outside the field that has the focus
//! can take the focus off it and so put the soft keyboard away (K0148 item 13). A weak list in the application's globals; the window asks which of them has the focus.
use gpui_kit::{App, Focusable as _, Global, Pixels, Point, WeakEntity, Window};
use gpui_kit::component::input::InputState;

#[derive(Default)]
struct Registry(Vec<Field>);

struct Field {
    input: WeakEntity<InputState>,
    kind: crate::keyboard_kind::InputKind,
    /// The scrolling parts the field is in as it was last drawn, the innermost last (see [`scroll_scope`]).
    scrolls: Vec<gpui_kit::ScrollHandle>,
}

impl Global for Registry {}

/// A field of `chrome::TextField` is drawn.
pub(crate) fn note(input: &gpui_kit::Entity<InputState>, kind: crate::keyboard_kind::InputKind, cx: &mut App) {
    let scrolls = cx.default_global::<Scopes>().0.clone();
    let registry = cx.default_global::<Registry>();
    registry.0.retain(|f| f.input.upgrade().is_some());
    match registry.0.iter_mut().find(|f| f.input.entity_id() == input.entity_id()) {
        Some(entry) => {
            entry.kind = kind;
            entry.scrolls = scrolls;
        }
        None => registry.0.push(Field { input: input.downgrade(), kind, scrolls }),
    }
}

/// How far outside a field's text area a tap still counts as in the field (its padding, border and ✕): in pixels.
const FIELD_SLOP: f32 = 12.0;

/// The field of the registry that has the focus in `window`, with the place a tap at `position` is in it or not: `Some(true)` the tap is in the field, `Some(false)` it is outside, `None` no
/// registered field has the focus.
pub fn focused_field_has(position: Point<Pixels>, window: &Window, cx: &mut App) -> Option<bool> {
    let fields: Vec<gpui_kit::Entity<InputState>> = cx.try_global::<Registry>()?.0.iter().filter_map(|f| f.input.upgrade()).collect();
    for field in fields {
        let state = field.read(cx);
        if state.focus_handle(cx).is_focused(window) {
            let bounds = state.input_bounds();
            let outer = gpui_kit::Bounds::new(
                gpui_kit::point(bounds.origin.x - gpui_kit::px(FIELD_SLOP), bounds.origin.y - gpui_kit::px(FIELD_SLOP)),
                gpui_kit::size(bounds.size.width + gpui_kit::px(2.0 * FIELD_SLOP), bounds.size.height + gpui_kit::px(2.0 * FIELD_SLOP)),
            );
            return Some(outer.contains(&position));
        }
    }
    None
}

/// Where the caret of the registered field that has the focus is in `window` (its rectangle as last painted), `None` when no registered field has the focus or its caret was not painted.
/// Which field has the focus (its entity), when one of the registered fields does.
pub fn focused_field(window: &Window, cx: &mut App) -> Option<gpui_kit::EntityId> {
    let fields: Vec<gpui_kit::Entity<InputState>> = cx.try_global::<Registry>()?.0.iter().filter_map(|f| f.input.upgrade()).collect();
    fields.into_iter().find(|field| field.read(cx).focus_handle(cx).is_focused(window)).map(|field| field.entity_id())
}

pub fn focused_caret(window: &Window, cx: &mut App) -> Option<gpui_kit::Bounds<Pixels>> {
    let fields: Vec<gpui_kit::Entity<InputState>> = cx.try_global::<Registry>()?.0.iter().filter_map(|f| f.input.upgrade()).collect();
    for field in fields {
        let state = field.read(cx);
        if state.focus_handle(cx).is_focused(window) {
            return state.cursor_layout().map(|(bounds, _)| bounds);
        }
    }
    None
}

/// The kind of the registered field that has the focus in `window`: what the soft keyboard is to be for now (`Text` when no registered field has it).
pub fn focused_kind(window: &Window, cx: &mut App) -> crate::keyboard_kind::InputKind {
    let Some(registry) = cx.try_global::<Registry>() else { return Default::default() };
    let fields: Vec<(gpui_kit::Entity<InputState>, crate::keyboard_kind::InputKind)> = registry.0.iter().filter_map(|f| f.input.upgrade().map(|e| (e, f.kind))).collect();
    for (field, kind) in fields {
        if field.read(cx).focus_handle(cx).is_focused(window) {
            return kind;
        }
    }
    Default::default()
}

/// The registered fields (for the scenarios).
pub fn registered_fields(cx: &mut App) -> Vec<gpui_kit::Entity<InputState>> {
    cx.try_global::<Registry>().map(|r| r.0.iter().filter_map(|f| f.input.upgrade()).collect()).unwrap_or_default()
}


/// The scrolling parts that hold what is being drawn now, the innermost last: [`scroll_scope`] puts its handle here while its content is laid out, so that a field drawn inside it knows them.
#[derive(Default)]
struct Scopes(Vec<gpui_kit::ScrollHandle>);

impl Global for Scopes {}

/// `content` inside a part that scrolls by `handle`: the fields (`chrome::TextField`) drawn in it record that they are in it (structure, not places: the same in a dialog, a settings page and a
/// sidebar panel, however the part is laid out). It lays `content` out as it is.
pub fn scroll_scope(handle: gpui_kit::ScrollHandle, content: impl gpui_kit::IntoElement) -> ScrollScope {
    ScrollScope { handle, content: content.into_any_element() }
}

pub struct ScrollScope {
    handle: gpui_kit::ScrollHandle,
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
    fn prepaint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: gpui_kit::Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.prepaint(window, cx);
    }
    fn paint(&mut self, _: Option<&gpui_kit::GlobalElementId>, _: Option<&gpui_kit::InspectorElementId>, _: gpui_kit::Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.content.paint(window, cx);
    }
}

/// The scrolling parts of the field that has the focus in `window`, the innermost first.
pub fn focused_scrolls(window: &Window, cx: &mut App) -> Vec<gpui_kit::ScrollHandle> {
    let Some(registry) = cx.try_global::<Registry>() else { return Vec::new() };
    let fields: Vec<(gpui_kit::Entity<InputState>, Vec<gpui_kit::ScrollHandle>)> = registry.0.iter().filter_map(|f| f.input.upgrade().map(|e| (e, f.scrolls.clone()))).collect();
    for (field, scrolls) in fields {
        if field.read(cx).focus_handle(cx).is_focused(window) {
            return scrolls.into_iter().rev().collect();
        }
    }
    Vec::new()
}
