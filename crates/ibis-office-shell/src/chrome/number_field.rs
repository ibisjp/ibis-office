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
    number_text(if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text })
}

/// Whether `typed` (possibly full-width or without trailing zeros, e.g. `"2."` or `"1"`)
/// represents the same finite number as `shown` (e.g. `"2"` or `"1.00"`).
pub fn same_numeric_text(typed: &str, shown: &str) -> bool {
    if let (Ok(a), Ok(b)) = (typed.parse_typed::<f64>(), shown.parse_typed::<f64>()) {
        a.is_finite() && b.is_finite() && (a - b).abs() < 1e-4
    } else {
        false
    }
}

/// Sync an `InputState` to `value`, keeping the user's in-progress text when the field is focused
/// (or awaiting an undelivered end-of-frame `Blur`, `#406`) and already represents the same finite number
/// (e.g. `"2."` vs `"2"`, `"50"` vs `"50.00"`).
pub fn sync_numeric_input(field: &Entity<InputState>, value: String, window: &mut Window, cx: &mut App) {
    let focused = crate::text_field_registry::is_focused_or_pending_blur(
        field.entity_id(),
        gpui_kit::Focusable::focus_handle(field.read(cx), cx).is_focused(window),
        window,
        cx,
    );
    let cur = field.read(cx).value().to_string();
    if cur == value || (focused && same_numeric_text(&cur, &value)) {
        return;
    }
    field.update(cx, |i, cx| i.set_value(value, window, cx));
}

/// The number in `input` written with the region's decimal separator and half-width digits (`10.5` typed on the number pad in de-DE is `10,5`). What is no number stays.
fn write_in_region(input: &Entity<InputState>, grouped: bool, window: &mut Window, cx: &mut App) {
    let cur = input.read(cx).value().to_string();
    let Some(text) = in_region(&cur, grouped) else { return };
    if text != cur {
        input.update(cx, |i, cx| i.set_value(text, window, cx));
    }
}

/// The text of the number `typed` in the region's form; `grouped`: it may have groups of three digits, which are read as the field's owner reads them and not written again.
fn in_region(typed: &str, grouped: bool) -> Option<String> {
    if grouped {
        return ibis_calc::ui_number::parse_grouped(typed).ok().map(|v| number_text(ibis_calc::number_to_xml(v)));
    }
    typed.parse_typed::<f64>().ok().map(|_| number_text(half_width_number(typed)))
}

/// The decimal separator each number field was last drawn with: a field that is not drawn while another region is chosen (a pane behind the settings) has its
/// text in the form of the region before, where `1,234` is not what it is now.
#[derive(Default)]
struct DrawnWith(std::collections::HashMap<EntityId, (WeakEntity<InputState>, char)>);
impl Global for DrawnWith {}

fn follow_region(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let now = ibis_calc::region::current().decimal;
    let drawn = &mut cx.default_global::<DrawnWith>().0;
    match drawn.get_mut(&input.entity_id()) {
        Some((_, was)) if *was == now => {}
        Some((_, was)) => {
            let from = std::mem::replace(was, now);
            let cur = input.read(cx).value().to_string();
            let text = ibis_calc::ui_number::reshown(&cur, from);
            if text != cur && text.parse_typed::<f64>().is_ok() {
                input.update(cx, |i, cx| i.set_value(text, window, cx));
            }
        }
        None => {
            drawn.retain(|_, (field, _)| field.upgrade().is_some());
            drawn.insert(input.entity_id(), (input.downgrade(), now));
        }
    }
}

/// A number field between two edits.
struct Kept {
    /// The text and the undo step before the typing began.
    before: String,
    since: usize,
    /// The text typed last is a wrong number ([`ibis_calc::ui_number::is_broken`]).
    broken: bool,
    _subscription: Option<Subscription>,
}

impl Kept {
    fn start(&mut self, input: &Entity<InputState>, editor: Option<&WeakEntity<BaseEditor>>, cx: &App) {
        self.before = input.read(cx).value().to_string();
        self.since = editor.and_then(|e| e.upgrade()).map_or(0, |e| e.read(cx).typing_starts_at());
    }

    /// The typing ended (Enter, the field left): a wrong number gives the value before it back, whatever its first characters wrote; a number gets the region's form.
    fn end(&mut self, input: &Entity<InputState>, grouped: bool, editor: Option<&WeakEntity<BaseEditor>>, window: &mut Window, cx: &mut App) {
        if std::mem::take(&mut self.broken) {
            let since = self.since;
            let back = editor.and_then(|e| e.update(cx, |e, cx| e.take_back_typed(since, window, cx) || !e.dialog.active).ok()).unwrap_or(false);
            // (A dialog says by itself what is wrong with a text when its button is pressed.)
            if back && input.read(cx).value().as_ref() != self.before {
                let before = self.before.clone();
                input.update(cx, |i, cx| i.set_value(before, window, cx));
            }
        }
        write_in_region(input, grouped, window, cx);
        self.start(input, editor, cx);
    }
}

/// Keeps the number of a field in the region's form whenever it is not being typed: at Enter, when the field is left, and when another region is chosen, and gives the value before
/// back when what was typed is a wrong number (#454). It is called by the field's own drawing, so no pane or dialog does this by itself.
pub(super) fn keep_in_region(input: &Entity<InputState>, grouped: bool, editor: Option<WeakEntity<BaseEditor>>, window: &mut Window, cx: &mut App) {
    follow_region(input, window, cx);
    let kept = window.use_keyed_state(SharedString::from(format!("number-in-region-{}", input.entity_id())), cx, |_, _| Kept {
        before: String::new(),
        since: 0,
        broken: false,
        _subscription: None,
    });
    if kept.read(cx)._subscription.is_none() {
        let (field, editor) = (input.clone(), editor.clone());
        kept.update(cx, |k, cx| {
            k.start(&field, editor.as_ref(), cx);
            k._subscription = Some(cx.subscribe_in(&field, window, move |k, input, event: &InputEvent, w, cx| match event {
                InputEvent::Change => k.broken = !grouped && ibis_calc::ui_number::is_broken(input.read(cx).value().as_ref()),
                InputEvent::Focus => k.start(input, editor.as_ref(), cx),
                InputEvent::Blur | InputEvent::PressEnter { .. } => k.end(input, grouped, editor.as_ref(), w, cx),
            }));
        });
    }
    let focused = crate::text_field_registry::is_focused_or_pending_blur(input.entity_id(), input.read(cx).focus_handle(cx).is_focused(window), window, cx);
    if !focused {
        kept.update(cx, |k, cx| k.end(input, grouped, editor.as_ref(), window, cx));
    }
}

fn typed(text: &str, spec: &SpinnerSpec) -> Option<f32> {
    let n = text.parse_typed::<f32>().ok().filter(|v| v.is_finite())?;
    Some(n.clamp(spec.min.unwrap_or(f32::MIN), spec.max.unwrap_or(f32::MAX)))
}

#[cfg(feature = "scenarios")]
ibis_tls::thread_local! {
    static INPUTS: std::cell::RefCell<Vec<(SharedString, WeakEntity<InputState>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// For the scenarios: the input of the number field `id`, as it was last drawn.
#[cfg(feature = "scenarios")]
pub fn input_of(id: &str) -> Option<Entity<InputState>> {
    INPUTS.with(|i| i.borrow().iter().find(|(k, _)| k.as_ref() == id).and_then(|(_, v)| v.upgrade()))
}

/// Commit the current text of a [`NumberField`] (shared by `CommitHooks` and `PressEnter`/`Blur`, `#406`).
fn apply_number_field_commit(
    e: &mut BaseEditor,
    input: &Entity<InputState>,
    cur_given: &str,
    cur_spec: &SpinnerSpec,
    changed: &Change,
    start: Option<f32>,
    w: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    let cur = input.read(cx).value().to_string();
    if let Some(v) = typed(&cur, cur_spec) {
        let taken = shown(v, cur_spec);
        if taken != cur_given {
            changed(e, v, w, cx);
        }
        if input.read(cx).value().as_ref() != taken {
            input.update(cx, |i, cx| i.set_value(taken, w, cx));
        }
    } else if let Some(v) = start.filter(|_| ibis_calc::ui_number::is_broken(&cur)) {
        // The first characters of a wrong number were taken at each key: the value before them comes back (#454).
        changed(e, v, w, cx);
        input.update(cx, |i, cx| i.set_value(shown(v, cur_spec), w, cx));
    } else if cur != cur_given {
        input.update(cx, |i, cx| i.set_value(cur_given.to_string(), w, cx));
    }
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
        // What the document says is shown unless the field is being typed in; a value that changed since the last drawing (Undo, another way in) is
        // shown also in the field with the focus (the rule of `SyncedFields` for an input in progress: the document wins when it changed).
        let given = window.use_keyed_state(SharedString::from(format!("{}-given", self.id)), cx, |_, _| text.clone());
        let doc_changed = *given.read(cx) != text;
        if doc_changed {
            given.update(cx, |g, _| *g = text.clone());
        }
        let spec_state = window.use_keyed_state(SharedString::from(format!("{}-spec", self.id)), cx, |_, _| self.spec);
        spec_state.update(cx, |s, _| *s = self.spec);
        // The value before the typing, for a field that is taken at every edit.
        let start = window.use_keyed_state(SharedString::from(format!("{}-start", self.id)), cx, |_, _| self.value);
        if !crate::text_field_registry::is_focused_or_pending_blur(input.entity_id(), input.read(cx).focus_handle(cx).is_focused(window), window, cx) {
            start.update(cx, |s, _| *s = self.value);
        }
        let subscribed = input.clone();
        let (editor, changed, every_edit) = (self.editor.clone(), self.changed.clone(), self.every_edit);
        let commit_now: Rc<dyn Fn(&mut Window, &mut App)> = {
            let input_weak = subscribed.downgrade();
            let editor = editor.clone();
            let changed = changed.clone();
            let given = given.clone();
            let spec_state = spec_state.clone();
            let start = start.clone();
            Rc::new(move |w: &mut Window, cx: &mut App| {
                let Some(input) = input_weak.upgrade() else { return };
                let cur_given = given.read(cx).clone();
                let cur_spec = *spec_state.read(cx);
                let before = every_edit.then(|| *start.read(cx));
                let _ = editor.update(cx, |e, cx| apply_number_field_commit(e, &input, &cur_given, &cur_spec, &changed, before, w, cx));
            })
        };
        crate::text_field_registry::register_commit(subscribed.entity_id(), commit_now, cx);
        let given_sub = given.clone();
        let spec_sub = spec_state.clone();
        let _subscription = window.use_keyed_state(SharedString::from(format!("{}-subscription", self.id)), cx, move |w, cx| {
            editor
                .update(cx, |_, cx| {
                    cx.subscribe_in(&subscribed, w, move |e, input, event: &InputEvent, w, cx| {
                        let blur = matches!(event, InputEvent::Blur) && !crate::text_field_registry::was_just_blurred(input.entity_id(), cx);
                        if matches!(event, InputEvent::PressEnter { .. }) || blur {
                            let cur_given = given_sub.read(cx).clone();
                            let cur_spec = *spec_sub.read(cx);
                            let before = every_edit.then(|| *start.read(cx));
                            apply_number_field_commit(e, &input, &cur_given, &cur_spec, &changed, before, w, cx);
                        } else if every_edit && matches!(event, InputEvent::Change) {
                            let cur_spec = *spec_sub.read(cx);
                            if let Some(v) = typed(input.read(cx).value().as_ref(), &cur_spec) {
                                changed(e, v, w, cx);
                            }
                        }
                    })
                })
                .ok()
        });
        let _ = _subscription.read(cx).is_some();
        crate::text_field_registry::sync_input_value_if(
            &input,
            text.clone(),
            doc_changed,
            |cur, target| typed(cur, &self.spec).map_or(true, |t| shown(t, &self.spec) != target),
            window,
            cx,
        );
        let mut field = transient_text_field(&input).disabled(self.disabled);
        field.spinner = Some(FieldSpinner { id: self.id.clone(), spec: self.spec, editor: self.editor.clone(), on_step: self.changed.clone() });
        if let Some(unit) = self.unit {
            field = field.unit(unit, px(20.));
        }
        field
    }
}

#[cfg(test)]
mod tests {
    use super::{in_region, same_numeric_text};
    use ibis_calc::region::{with_region, Region};

    /// The number of a field that was left is in the region's form and is the number that was read (#454).
    #[test]
    fn issue454_a_field_that_is_left_has_the_number_in_the_regions_form() {
        for (region, grouped, typed, text) in [
            ("de-DE", false, "8.5", "8,5"),
            ("de-DE", false, "\u{ff18}\u{ff0c}\u{ff15}", "8,5"),
            ("de-DE", true, "1.234.567,5", "1234567,5"),
            ("de-DE", true, "1.234", "1,234"),
            ("en-US", false, "8.50", "8.50"),
            ("en-US", false, "1,000", "1000"),
            ("en-US", true, "1,234", "1234"),
        ] {
            with_region(Region::named(region).unwrap(), || {
                assert_eq!(in_region(typed, grouped).as_deref(), Some(text), "{region} {typed}");
                assert_eq!(in_region(text, grouped).as_deref(), Some(text), "{region} {text} again");
            });
        }
        for grouped in [false, true] {
            for typed in ["", "abc", "10,,5", "-", "12+"] {
                assert_eq!(in_region(typed, grouped), None, "{typed}");
            }
        }
    }

    /// T05 (#454): a number in the middle of being typed is the number shown, whichever separator it has.
    #[test]
    fn issue454_same_numeric_text_handles_trailing_comma_and_dot() {
        for region in ["de-DE", "en-US"] {
            with_region(Region::named(region).unwrap(), || {
                let comma = [("2,", "2"), ("2.", "2"), ("10,50", "10,5"), ("10.5", "10,5"), ("\u{ff12}\u{ff0c}", "2")];
                let point = [("2.", "2"), ("10.50", "10.5"), ("1,000", "1000"), ("\u{ff12}\u{ff0e}", "2")];
                for &(typed, shown) in if region == "de-DE" { &comma[..] } else { &point } {
                    assert!(same_numeric_text(typed, shown), "{region}: {typed} is {shown}");
                }
                for (typed, shown) in [("10,5", "105"), ("10,5", "10"), ("", "0"), (",", "0"), ("2,,", "2"), ("abc", "2")] {
                    assert!(!same_numeric_text(typed, shown), "{region}: {typed:?} is not {shown}");
                }
            });
        }
    }
}
