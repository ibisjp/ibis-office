// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The probe of the browser tests (the `web-test` build, `scripts/build-web.sh --test-hooks`): the same calls the chrome makes for the scenarios' probe (`observe`, `observe_control`,
//! `record_bounds`, `probe_child`; `scenario::button_probe` on the desktop), recording the bounds each part was last drawn in, so that a browser test can read the height of every part
//! (`window.ibisOfficeControlHeights()`, K0148 B3-01-09). It records nothing until it is turned on (`enable`), so the build is as the distributed one but for the hooks.
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::collections::BTreeMap;

ibis_tls::thread_local! {
    static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BOUNDS: std::cell::RefCell<BTreeMap<String, Bounds<Pixels>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// Starts recording (the next frames draw the parts' bounds).
pub fn enable() {
    ENABLED.with(|e| e.set(true));
}

fn key_of(id: ElementId) -> String {
    match id {
        ElementId::Name(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

/// The bounds of every part drawn since the last `enable`, as (id, left, top, width, height) in window pixels.
pub fn drawn() -> Vec<(String, f32, f32, f32, f32)> {
    BOUNDS.with(|m| m.borrow().iter().map(|(k, b)| (k.clone(), f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))).collect())
}

/// A part drawn with bounds of its own (a canvas-based one).
pub fn record_bounds(id: &str, bounds: Bounds<Pixels>) {
    if ENABLED.with(|e| e.get()) {
        BOUNDS.with(|all| {
            all.borrow_mut().insert(id.to_owned(), bounds);
        });
    }
}

/// A button, with a canvas over it that records its bounds.
pub fn observe(button: Button, id: ElementId) -> Button {
    if !ENABLED.with(|e| e.get()) {
        return button;
    }
    let key = key_of(id);
    button.relative().child(canvas(|_, _, _| (), move |b, _, _, _| record_bounds(&key, b)).absolute().inset_0())
}

/// A control that is not a button, with a canvas over it that records its bounds.
pub fn observe_control(control: Stateful<Div>, id: ElementId) -> Stateful<Div> {
    if !ENABLED.with(|e| e.get()) {
        return control;
    }
    let key = key_of(id);
    control.relative().child(canvas(|_, _, _| (), move |b, _, _, _| record_bounds(&key, b)).absolute().inset_0())
}

/// A child that records the bounds of its (relative) parent under `id`.
pub fn probe_child(id: &'static str) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, _, _| record_bounds(id, b)).absolute().inset_0()
}

/// A radio or a check box was drawn (the scenarios' probe keeps them; the browser test has no use for them).
pub fn record_toggle(_id: &ElementId, _on: bool, _disabled: bool, _radio: bool) {}

/// A disabled control was drawn (the scenarios' probe keeps them; the browser test has no use for them).
pub fn record_disabled(_id: &ElementId) {}
pub fn record_checked(_id: &ElementId) {}
pub(crate) fn record_disabled_input(_input: &Entity<gpui_kit::component::input::InputState>) {}
pub fn record_label(_id: &ElementId, _label: &str) {}
