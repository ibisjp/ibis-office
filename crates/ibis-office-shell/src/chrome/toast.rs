// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared non-modal floating toast notification (`K0264`).
//!
//! Displayed near the bottom center above the status bar without taking focus or blocking
//! pointer/keyboard/scroll input. Auto-dismisses via GPUI's executor timer (never `std::time::Instant`,
//! compatible with `wasm32` and `clock` lint) with a monotonic generation counter so newer toasts
//! are never dismissed early by an older timer.
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::editor::BaseEditor;

/// Default visible duration of a shared toast notification (2.5 s).
pub const DEFAULT_TOAST_DURATION: Duration = Duration::from_millis(2_500);

/// Probe identifier recorded for the visible toast pill (`scenarios` / `web-test`).
pub const TOAST_PROBE_ID: &str = "shell-toast";

/// Distance above the bottom edge of the window (clears the 24 px status bar with breathing room).
const TOAST_BOTTOM_OFFSET: f32 = 36.0;

/// Maximum toast pill width on wide viewports (clamped narrower on compact/narrow windows).
const TOAST_MAX_WIDTH: f32 = 460.0;

/// Horizontal margin from window edges so the toast never overflows even at 500 px width.
const TOAST_EDGE_MARGIN: f32 = 16.0;

/// Per-window toast state owned by [`BaseEditor`].
#[derive(Default)]
pub(crate) struct ToastState {
    pub(crate) message: Option<SharedString>,
    pub(crate) generation: u64,
    pub(crate) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl BaseEditor {
    /// Show a non-modal floating toast with [`DEFAULT_TOAST_DURATION`] auto-dismiss (`K0264`).
    /// Does not modify document dirty state, Undo history, focus, or `self.status`.
    pub fn show_toast(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.show_toast_for(message, DEFAULT_TOAST_DURATION, cx);
    }

    /// Show a non-modal floating toast for `duration`, superseding any earlier toast timer via a generation counter.
    pub fn show_toast_for(&mut self, message: impl Into<SharedString>, duration: Duration, cx: &mut Context<Self>) {
        let msg: SharedString = message.into();
        if msg.is_empty() {
            return;
        }
        self.toast.generation = self.toast.generation.wrapping_add(1);
        let generation = self.toast.generation;
        self.toast.message = Some(msg);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(cx, |editor, cx| {
                if editor.toast.generation == generation {
                    editor.toast.message = None;
                    editor.toast.bounds.set(None);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Currently displayed toast message, if any.
    pub fn active_toast(&self) -> Option<&SharedString> {
        self.toast.message.as_ref()
    }

    /// Last painted bounds of the visible toast pill, if any.
    pub fn toast_bounds(&self) -> Option<Bounds<Pixels>> {
        self.toast.bounds.get()
    }

    /// Monotonic toast generation counter (incremented on every `show_toast` call).
    pub fn toast_generation(&self) -> u64 {
        self.toast.generation
    }

    /// Render the floating non-modal toast overlay, or `None` when inactive.
    /// Intentionally has no `.occlude()`, mouse handlers, or focus handle so input passes through untouched.
    pub(crate) fn render_toast(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let message = self.toast.message.clone()?;
        let theme = cx.theme();
        let viewport_w = f32::from(window.viewport_size().width);
        let max_w = (viewport_w - 2.0 * TOAST_EDGE_MARGIN).clamp(120.0, TOAST_MAX_WIDTH);
        // High-contrast snackbar surface in both light and dark themes.
        let bg = theme.foreground;
        let fg = theme.background;
        let bounds_slot = self.toast.bounds.clone();

        let pill = div()
            .relative()
            .flex()
            .items_center()
            .gap_1p5()
            .max_w(px(max_w))
            .overflow_hidden()
            .px_3()
            .py_1p5()
            .rounded_full()
            .bg(bg)
            .text_color(fg)
            .text_sm()
            .shadow_md()
            .child(super::icon("check", 16.0, fg))
            .child(div().min_w_0().truncate().child(message))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        bounds_slot.set(Some(bounds));
                        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                        crate::scenario::button_probe::record_bounds(TOAST_PROBE_ID, bounds);
                    },
                )
                .absolute()
                .inset_0(),
            );

        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(TOAST_BOTTOM_OFFSET))
                .flex()
                .justify_center()
                .px(px(TOAST_EDGE_MARGIN))
                .child(pill)
                .into_any_element(),
        )
    }
}
