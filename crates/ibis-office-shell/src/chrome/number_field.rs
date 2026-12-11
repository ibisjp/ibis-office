// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A number in a dialog or a panel (K0134, docs/rule/uiDesignRule.md 2): typed in a [`TextField`] that has the ▲▼ spinner, not between - and + buttons. The part owns the input
//! (made on its first drawing, kept for the window), shows the value it is given when the field is not being typed in, and calls `changed` with the number typed or stepped.
//! The field's width is the part's (`spinner_field_width`: the digits of the widest value and the unit), not the screen's.
use super::*;
use gpui_kit::component::input::{InputEvent, InputState};

type Change = Rc<dyn Fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>)>;

#[derive(IntoElement)]
pub struct NumberField {
    id: SharedString,
    value: f32,
    spec: SpinnerSpec,
    unit: Option<SharedString>,
    disabled: bool,
    every_edit: bool,
    editor: WeakEntity<BaseEditor>,
    changed: Change,
}

/// A number field with the spinner `spec` (its step, range, decimals and the digits of its widest value).
pub fn number_field(
    id: impl Into<SharedString>,
    value: f32,
    spec: SpinnerSpec,
    cx: &Context<BaseEditor>,
    changed: impl Fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>) + 'static,
) -> NumberField {
    NumberField { id: id.into(), value, spec, unit: None, disabled: false, every_edit: false, editor: cx.weak_entity(), changed: Rc::new(changed) }
}

impl NumberField {
    /// The unit after the number, drawn inside the field's box.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }
    /// The number is also taken at every edit of the text, not only at Enter and when the field loses the focus: a window that is closed while the field still has the focus (the × of a
    /// dialog, the phone's Back) or a keyboard whose Enter sends no key would otherwise lose what was typed (the settings' scroll-feel numbers, batch 2).
    pub fn every_edit(mut self) -> Self {
        self.every_edit = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The text a value is shown as: rounded to the spec's decimals (up to 2 without them), no trailing zeros.
fn shown(value: f32, spec: &SpinnerSpec) -> String {
    let decimals = spec.decimals.map_or(2, usize::from);
    let text = format!("{value:.decimals$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// A number typed with full-width digits (a Japanese IME on: `２．５`) read as the half-width one (#406 V5).
pub fn half_width_number(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
            '．' => '.',
            '－' | '−' => '-',
            '＋' => '+',
            _ => c,
        })
        .collect()
}

/// Whether `typed` (possibly full-width or without trailing zeros, e.g. `"2."` or `"1"`)
/// represents the same finite number as `shown` (e.g. `"2"` or `"1.00"`).
pub fn same_numeric_text(typed: &str, shown: &str) -> bool {
    let norm = half_width_number(typed);
    if let (Ok(a), Ok(b)) = (norm.parse::<f64>(), shown.trim().parse::<f64>()) {
        a.is_finite() && b.is_finite() && (a - b).abs() < 1e-4
    } else {
        false
    }
}

/// Sync an `InputState` to `value`, keeping the user's in-progress text when the field is focused
/// and already represents the same finite number (e.g. `"2."` vs `"2"`, `"50"` vs `"50.00"`).
pub fn sync_numeric_input(field: &Entity<InputState>, value: String, window: &mut Window, cx: &mut App) {
    let cur = field.read(cx).value().to_string();
    if cur == value || (gpui_kit::Focusable::focus_handle(field.read(cx), cx).is_focused(window) && same_numeric_text(&cur, &value)) {
        return;
    }
    field.update(cx, |i, cx| i.set_value(value, window, cx));
}

fn typed(text: &str, spec: &SpinnerSpec) -> Option<f32> {
    let n = half_width_number(text).parse::<f32>().ok().filter(|v| v.is_finite())?;
    Some(n.clamp(spec.min.unwrap_or(f32::MIN), spec.max.unwrap_or(f32::MAX)))
}

#[cfg(feature = "scenarios")]
thread_local! {
    static INPUTS: std::cell::RefCell<Vec<(SharedString, WeakEntity<InputState>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// For the scenarios: the input of the number field `id`, as it was last drawn.
#[cfg(feature = "scenarios")]
pub fn input_of(id: &str) -> Option<Entity<InputState>> {
    INPUTS.with(|i| i.borrow().iter().find(|(k, _)| k.as_ref() == id).and_then(|(_, v)| v.upgrade()))
}

impl RenderOnce for NumberField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = shown(self.value, &self.spec);
        let initial = text.clone();
        let input = window
            .use_keyed_state(SharedString::from(format!("{}-input", self.id)), cx, move |w, cx| {
                let mut i = InputState::new(w, cx);
                i.set_value(initial, w, cx);
                i
            })
            .clone();
        #[cfg(feature = "scenarios")]
        INPUTS.with(|i| {
            let mut i = i.borrow_mut();
            i.retain(|(k, _)| *k != self.id);
            i.push((self.id.clone(), input.downgrade()));
        });
        let subscribed = input.clone();
        let (editor, changed, spec, every_edit) = (self.editor.clone(), self.changed.clone(), self.spec, self.every_edit);
        let _subscription = window.use_keyed_state(SharedString::from(format!("{}-subscription", self.id)), cx, move |w, cx| {
            editor
                .update(cx, |_, cx| {
                    cx.subscribe_in(&subscribed, w, move |e, input, event: &InputEvent, w, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) || (every_edit && matches!(event, InputEvent::Change)) {
                            if let Some(v) = typed(input.read(cx).value().as_ref(), &spec) {
                                changed(e, v, w, cx);
                                // What was taken is what the field shows (a number outside the range is shown as the nearest in it), when the person is done typing.
                                if !matches!(event, InputEvent::Change) {
                                    let taken = shown(v, &spec);
                                    if input.read(cx).value().as_ref() != taken {
                                        input.update(cx, |i, cx| i.set_value(taken, w, cx));
                                    }
                                }
                            }
                        }
                    })
                })
                .ok()
        });
        let _ = _subscription.read(cx).is_some();
        // What the document says is shown unless the field is being typed in; a value that changed since the last drawing (Undo, another way in) is
        // shown also in the field with the focus (the rule of `SyncedFields` for an input in progress: the document wins when it changed).
        let given = window.use_keyed_state(SharedString::from(format!("{}-given", self.id)), cx, |_, _| text.clone());
        let changed = *given.read(cx) != text;
        if changed {
            given.update(cx, |g, _| *g = text.clone());
        }
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        if (changed || !focused) && typed(input.read(cx).value().as_ref(), &self.spec).map_or(true, |t| shown(t, &self.spec) != text) {
            input.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
        }
        let mut field = transient_text_field(&input).disabled(self.disabled);
        field.spinner = Some(FieldSpinner { id: self.id.clone(), spec: self.spec, editor: self.editor.clone(), on_step: self.changed.clone() });
        if let Some(unit) = self.unit {
            field = field.unit(unit, px(20.));
        }
        field
    }
}
