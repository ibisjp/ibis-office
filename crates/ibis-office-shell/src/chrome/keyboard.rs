// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How a part of a pane or a dialog takes the keyboard (K0228, `tasks/doc/test-design/k0228-panel-keyboard.md`): ONE place.
//! A press gives the part the focus (GPUI's own: a focusable element takes it on a left press), Tab and Shift+Tab go round the parts of the pane
//! (`chrome.rs`' pane and `dialog.rs`' dialog are focus traps), Space presses it (GPUI turns the key up of Space and Enter on a focused element into its click), and the part wears
//! a ring in the selection colour while the keyboard is on it (as the action bar's button does). A screen says nothing of this: it makes the part with the shared function.
//!
//! The part's focus is kept by its id in the window, not by the place the part has in the tree (GPUI's own `focusable()` keeps it with the element's state, which is gone when a
//! panel changes its layout, a bar comes or goes above it: the part that was pressed lost the keys, K0228).
use super::*;
use std::collections::HashMap;

/// The focus of the parts, by window and id.
#[derive(Default)]
struct PartFocus(HashMap<(WindowId, ElementId), FocusHandle>);
impl Global for PartFocus {}

/// The most parts whose focus is kept: past it the ones that have not the keys are let go (a list that makes an id for each of its rows).
const MOST_PARTS: usize = 4000;

pub(crate) fn handle_of(id: &ElementId, window: &Window, cx: &mut App) -> FocusHandle {
    let key = (window.window_handle().window_id(), id.clone());
    if let Some(handle) = cx.default_global::<PartFocus>().0.get(&key) {
        return handle.clone();
    }
    let handle = cx.focus_handle();
    let kept = cx.default_global::<PartFocus>();
    if kept.0.len() >= MOST_PARTS {
        kept.0.retain(|_, h| h.is_focused(window));
    }
    kept.0.insert(key, handle.clone());
    handle
}

/// A part that takes the keyboard (a `Stateful<Div>` with the id given): focusable, a tab stop, the ring while the keyboard is on it. A disabled part is none of these.
/// It is a `Stateful<Div>` for the screen in everything but its type: it has the same builder methods and goes into `.child(..)` as the div does.
#[derive(IntoElement)]
pub struct KeyboardPart {
    inner: Stateful<Div>,
    id: ElementId,
    disabled: bool,
    tab_stop: bool,
}

impl KeyboardPart {
    /// Control whether this part is a Tab stop (used for roving tabindex inside radio groups).
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }
}

pub(crate) fn keyboard_part(control: Stateful<Div>, id: impl Into<ElementId>, disabled: bool) -> KeyboardPart {
    KeyboardPart { inner: control, id: id.into(), disabled, tab_stop: true }
}

impl RenderOnce for KeyboardPart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.disabled {
            // Swallow pointer-down on disabled controls so clicking them does not drop the previous focus (K0228 T28/T30).
            return self.inner
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_mouse_down(MouseButton::Right, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                });
        }
        let handle = handle_of(&self.id, window, cx);
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        {
            let key = match &self.id {
                ElementId::Name(n) => n.to_string(),
                other => format!("{other:?}"),
            };
            super::super::scenario::button_probe::record_focus(&key, handle.clone());
        }
        self.inner.track_focus(&handle.tab_stop(self.tab_stop)).focus_visible(|s| s.border_2().border_color(rgb(PRIMARY_BUTTON_BG)))
    }
}

impl Styled for KeyboardPart {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}
impl InteractiveElement for KeyboardPart {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.inner.interactivity()
    }
}
impl StatefulInteractiveElement for KeyboardPart {}
impl ParentElement for KeyboardPart {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.inner.extend(elements);
    }
}

/// The click of a check box or a radio button: the pointer's and Space's. Enter does not turn one (Windows' and Office's check boxes: Enter is the default button's).
pub(crate) fn pressed_by_space<F>(on_click: F) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    move |event, window, cx| {
        if let ClickEvent::Keyboard(key) = event {
            if key.button == KeyboardButton::Enter {
                return;
            }
        }
        on_click(event, window, cx)
    }
}
