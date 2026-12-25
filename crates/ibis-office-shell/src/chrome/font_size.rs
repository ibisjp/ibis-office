// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! One editable size control for all three document formats: the main toolbar's, and any other size field (the ruby dialog's, GitHub issue #380),
//! with its own candidates, its own field and what a size chosen does ([`FontSizeTarget`]). The pulldown's state (open, filter, highlighted row, scroll) is the
//! editor's, shared: one pulldown is open at a time, the one of `BaseEditor::font_size_menu_target`.
use super::*;
use std::cell::Cell;
use gpui_kit::component::input::{InputEvent, InputState};
use crate::editor::parse_font_size;

/// What a size control is for: the id of its elements, its candidates (`small`: 4 and 5 pt before the toolbar's), its field on the editor, and what a size
/// chosen or typed does. `in_dialog`: the field sits in a dialog (leaving it keeps what was typed, Enter and Escape leave the focus in the dialog).
#[derive(Clone, Copy)]
pub struct FontSizeTarget {
    pub id: &'static str,
    pub small: bool,
    pub edit: fn(&BaseEditor) -> Option<&FontSizeEdit>,
    pub set: fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>),
    pub in_dialog: bool,
}

/// The main toolbar's size (the selection's font size, in the three formats).
pub const TOOLBAR_FONT_SIZE: FontSizeTarget = FontSizeTarget { id: "font-size", small: false, edit: |e| Some(&e.font_size_edit), set: |e, pt, w, cx| e.set_toolbar_font_size(pt, w, cx), in_dialog: false };

impl FontSizeTarget {
    /// The sizes the pulldown lists: [`FONT_SIZE_CANDIDATES`], after 4 and 5 for a small target.
    pub fn candidates(&self) -> Vec<f32> {
        let small: &[f32] = if self.small { &[4.0, 5.0] } else { &[] };
        small.iter().chain(FONT_SIZE_CANDIDATES).copied().collect()
    }
    /// The candidates matching `query` while the user filters, all of them otherwise.
    pub fn matching(&self, query: &str, filtering: bool) -> Vec<f32> {
        font_size_candidates_matching(&self.candidates(), query, filtering)
    }
}

/// The candidates of `all` whose label holds `query` while filtering (all of them when it is empty or not filtering).
pub fn font_size_candidates_matching(all: &[f32], query: &str, filtering: bool) -> Vec<f32> {
    let q = super::half_width_number(query).to_lowercase();
    if !filtering || q.is_empty() {
        return all.to_vec();
    }
    all.iter().copied().filter(|&pt| super::half_width_number(&font_size_candidate_label(pt)).contains(&q)).collect()
}

/// A size control's field: the text typed in it, and whether it was typed in since it showed the value.
pub struct FontSizeEdit {
    pub input: Entity<InputState>,
    dirty: Rc<Cell<bool>>,
    _subscription: Subscription,
}

impl FontSizeEdit {
    /// The field of `target`: typing marks it, Enter applies it (and leaving it applies it too in a dialog; on the toolbar leaving it drops what was typed).
    pub fn new(target: FontSizeTarget, window: &mut Window, cx: &mut Context<BaseEditor>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let dirty = Rc::new(Cell::new(false));
        let marked = dirty.clone();
        let subscription = cx.subscribe_in(&input, window, move |e, input, event: &InputEvent, w, cx| match event {
            InputEvent::Change if input.read(cx).focus_handle(cx).is_focused(w) => marked.set(true),
            InputEvent::PressEnter { .. } => commit_font_size(e, target, w, cx),
            InputEvent::Blur => {
                if !crate::text_field_registry::was_just_blurred(input.entity_id(), cx) {
                    if target.in_dialog {
                        apply_typed_font_size(e, target, w, cx);
                    }
                    marked.set(false);
                    cx.notify();
                }
            }
            _ => {}
        });
        if target.in_dialog {
            let editor_weak = cx.weak_entity();
            let marked_sync = dirty.clone();
            crate::text_field_registry::register_commit(
                input.entity_id(),
                Rc::new(move |w, cx| {
                    let _ = editor_weak.update(cx, |e, cx| {
                        apply_typed_font_size(e, target, w, cx);
                        marked_sync.set(false);
                        cx.notify();
                    });
                }),
                cx,
            );
        }
        Self { input, dirty, _subscription: subscription }
    }
}

/// Apply the size typed in `target`'s field, if it was typed in and is a size.
fn apply_typed_font_size(e: &mut BaseEditor, target: FontSizeTarget, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some((input, dirty)) = (target.edit)(e).map(|f| (f.input.clone(), f.dirty.clone())) else { return };
    if dirty.get() && let Some(pt) = parse_font_size(input.read(cx).value().as_str()) {
        dirty.set(false);
        (target.set)(e, pt, window, cx);
    }
}

/// Enter (or Tab) in `target`'s field: the size typed is applied; on the toolbar the keyboard goes back to the document.
pub fn commit_font_size(e: &mut BaseEditor, target: FontSizeTarget, window: &mut Window, cx: &mut Context<BaseEditor>) {
    apply_typed_font_size(e, target, window, cx);
    if !target.in_dialog {
        e.focus_handle.focus(window, cx);
    }
    cx.notify();
}

/// A size chosen in `target`'s pulldown (or typed in its filter): applied, the pulldown closed, the keyboard back where the field is.
pub(crate) fn pick_font_size(e: &mut BaseEditor, target: FontSizeTarget, pt: f32, window: &mut Window, cx: &mut Context<BaseEditor>) {
    e.font_size_menu_open = false;
    e.font_size_filtering = false;
    e.font_size_selected = None;
    (target.set)(e, pt, window, cx);
    cx.notify();
}

/// The control of `target` with `value` shown, its − and + going to the next candidate down and up (a size field of a dialog; the toolbar's own − and + follow
/// Word's steps).
pub fn font_size_control(target: FontSizeTarget, value: Option<SharedString>, editor: WeakEntity<BaseEditor>) -> FontSizeControl {
    let current = value.as_ref().and_then(|v| parse_font_size(v.trim_end_matches('+')));
    let step = move |up: bool| -> Option<Handler> {
        let pt = current?;
        let all = target.candidates();
        let next = if up { all.iter().copied().find(|&c| c > pt + 1e-4) } else { all.iter().rev().copied().find(|&c| c < pt - 1e-4) }?;
        Some(Rc::new(move |e: &mut BaseEditor, w: &mut Window, cx: &mut Context<BaseEditor>| (target.set)(e, next, w, cx)))
    };
    FontSizeControl { value, search: false, smaller: step(false), larger: step(true), index: 0, editor, target, disabled: false }
}

#[derive(IntoElement)]
pub struct FontSizeControl {
    pub value: Option<SharedString>,
    pub search: bool,
    pub smaller: Option<Handler>,
    pub larger: Option<Handler>,
    pub index: usize,
    pub editor: WeakEntity<BaseEditor>,
    pub target: FontSizeTarget,
    /// Greyed with its value shown (no field, no list, no − +).
    pub disabled: bool,
}
impl RenderOnce for FontSizeControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let search=self.search;
        let value = &self.value;
        let smaller = &self.smaller;
        let larger = &self.larger;
        let index = self.index;
        let editor = &self.editor;
        let enabled = value.is_some() && !self.disabled;
        let current_text = value.clone().unwrap_or_default();
        let init_val = current_text.to_string();
        let target = self.target;
        let owner = editor.upgrade().expect("font size owner");
        let Some(input) = (target.edit)(owner.read(cx)).map(|f| f.input.clone()) else { return div().into_any_element() };
        let given = window.use_keyed_state(SharedString::from(format!("{}-given", target.id)), cx, |_, _| current_text.clone());
        let doc_changed = *given.read(cx) != current_text;
        if doc_changed {
            given.update(cx, |g, _| *g = current_text.clone());
        }
        if enabled && target.in_dialog {
            crate::text_field_registry::note(&input, crate::keyboard_kind::InputKind::Decimal, window, cx);
        }
        crate::text_field_registry::sync_input_value(&input, current_text.clone(), doc_changed, window, cx);
        let editor_click = editor.clone();
        let init_val_btn = init_val.clone();
        let popup: Option<StepperPopup> = enabled.then(|| {
            let editor_open = editor.clone();
            let editor_content = editor.clone();
            let is_open = owner.read(cx).font_size_menu_open && owner.read(cx).font_size_menu_target.id == target.id;
            let toggle: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |w, cx| {
                let _ = editor_click.update(cx, |e, cx| {
                    e.font_size_menu_open = !(e.font_size_menu_open && e.font_size_menu_target.id == target.id);
                    e.font_size_menu_target = target;
                    e.toolbar_search_open = None;
                    e.toolbar_search_submenu = None;
                    e.font_size_filtering = false;
                    e.font_size_selected = None;
                    e.font_size_scroll.set_offset(Point::default());
                    if e.font_size_menu_open {
                        e.font_size_input.update(cx, |i, cx| {
                            i.set_value(init_val_btn.trim_end_matches('+').to_string(), w, cx);
                            if search {i.focus(w, cx);}
                        });
                    }
                    cx.notify();
                });
            });
            let open_changed: Rc<dyn Fn(bool, &mut Window, &mut App)> = Rc::new(move |open: bool, window: &mut Window, cx: &mut App| {
                    let init_val = init_val.clone();
                    editor_open
                        .update(cx, |this, cx| {
                            if !open && this.font_size_menu_target.id != target.id {
                                return;
                            }
                            this.font_size_menu_open = open;
                            this.font_size_menu_target = target;
                            this.font_size_filtering = false;
                            this.font_size_selected = None;
                            if open {
                                this.toolbar_search_open = None;
                                this.toolbar_search_submenu = None;
                                this.font_size_scroll.set_offset(Point::default());
                                let clean = init_val.trim_end_matches('+').to_string();
                                this.font_size_input.update(cx, |input, cx| {
                                    input.set_value(clean, window, cx);
                                    if search {input.focus(window, cx);}
                                });
                            }
                            cx.notify();
                        })
                        .ok();
            });
            let current_shown = current_text.clone();
            let content: Rc<dyn Fn(&mut Window, &mut App) -> AnyElement> = Rc::new(move |window: &mut Window, cx: &mut App| {
                    let Some(ed) = editor_content.upgrade() else {
                        return div().into_any_element();
                    };
                    let (input, scroll_handle, selected_idx, filtering) = {
                        let r = ed.read(cx);
                        (
                            r.font_size_input.clone(),
                            r.font_size_scroll.clone(),
                            r.font_size_selected,
                            r.font_size_filtering,
                        )
                    };
                    let current_str = current_shown.to_string();
                    let query = if search {input.read(cx).value().to_string()} else {String::new()};
                    let candidates = target.matching(&query, filtering && search);
                    let total_candidates = candidates.len();
                    let row_h = 24.0;
                    let full_h = (target.candidates().len() as f32) * row_h;
                    let avail_h = (f32::from(window.viewport_size().height) - 160.0).max(144.0);
                    let list_h = full_h.min((avail_h / row_h).floor().max(4.0) * row_h);
                    let visible_rows = (list_h / row_h).round().max(1.0) as usize;
                    let current_clean = current_str.trim_end_matches('+');
                    let current_match_idx = candidates
                        .iter()
                        .position(|&pt| font_size_candidate_label(pt) == current_clean)
                        .or_else(|| (filtering && !candidates.is_empty()).then_some(0));
                    let editor_for_list = editor_content.clone();
                    let editor_for_keys = editor_content.clone();
                    let scroll_for_keys = scroll_handle.clone();
                    v_flex()
                        .w(px(108.))
                        .p(px(4.))
                        .gap(px(4.))
                        .on_mouse_down_stop()
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |_, _, window, _| {
                                    let ed_key = editor_for_keys.clone();
                                    let scroll_key = scroll_for_keys.clone();
                                    window.on_key_event(
                                        move |event: &KeyDownEvent, phase, window, cx| {
                                            if phase != DispatchPhase::Capture {
                                                return;
                                            }
                                            let key = event.keystroke.key.as_str();
                                            if key == "escape" {
                                                ed_key
                                                    .update(cx, |this, cx| {
                                                        this.font_size_menu_open = false;
                                                        this.font_size_filtering = false;
                                                        this.font_size_selected = None;
                                                        match (target.edit)(this).map(|f| f.input.clone()) {
                                                            Some(field) if target.in_dialog => field.update(cx, |i, cx| i.focus(window, cx)),
                                                            _ => this.focus_handle.focus(window, cx),
                                                        }
                                                        cx.notify();
                                                    })
                                                    .ok();
                                                window.refresh();
                                                cx.stop_propagation();
                                                return;
                                            }
                                            if total_candidates == 0 {
                                                return;
                                            }
                                            let page_step = visible_rows.saturating_sub(1).max(1);
                                            let next_idx = match key {
                                                "down" => {
                                                    Some(match selected_idx.or(current_match_idx) {
                                                        Some(i) => {
                                                            (i + 1).min(total_candidates - 1)
                                                        }
                                                        None => 0,
                                                    })
                                                }
                                                "pagedown" => {
                                                    Some(match selected_idx.or(current_match_idx) {
                                                        Some(i) => (i + page_step)
                                                            .min(total_candidates - 1),
                                                        None => page_step.min(total_candidates - 1),
                                                    })
                                                }
                                                "up" => selected_idx
                                                    .or(current_match_idx)
                                                    .map(|i| i.saturating_sub(1)),
                                                "pageup" => selected_idx
                                                    .or(current_match_idx)
                                                    .map(|i| i.saturating_sub(page_step)),
                                                _ => None,
                                            };
                                            if let Some(idx) = next_idx {
                                                scroll_row_into_view(
                                                    &scroll_key,
                                                    idx,
                                                    row_h,
                                                    list_h,
                                                );
                                                ed_key
                                                    .update(cx, |this, cx| {
                                                        this.font_size_selected = Some(idx);
                                                        cx.notify();
                                                    })
                                                    .ok();
                                                window.refresh();
                                                cx.stop_propagation();
                                            }
                                        },
                                    );
                                },
                            )
                            .absolute()
                            .size_0(),
                        )
                        .when(search,|d|d.child(text_field(&input).full_width()))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(list_h))
                                .child(
                                    dropdown_list::list("font-size-candidates", &scroll_handle)
                                        .children(if candidates.is_empty() {
                                            vec![
                                                div()
                                                    .w_full()
                                                    .h(px(24.))
                                                    .px(px(6.))
                                                    .flex()
                                                    .items_center()
                                                    .text_size(px(12.))
                                                    .text_color(rgb(TEXT_SECONDARY))
                                                    .child(crate::i18n::text(
                                                        "fix.menu.not-found",
                                                    ))
                                                    .into_any_element(),
                                            ]
                                        } else {
                                            candidates
                                                .into_iter()
                                                .enumerate()
                                                .map(|(idx, pt)| {
                                                    let label = font_size_candidate_label(pt);
                                                    let is_highlighted = match selected_idx {
                                                        Some(sel) => sel == idx,
                                                        None => current_match_idx == Some(idx),
                                                    };
                                                    let ed_click = editor_for_list.clone();
                                                    dropdown_list::option(
                                                        ("font-size-candidate", idx),
                                                        false,
                                                        is_highlighted,
                                                        true,
                                                    )
                                                    .h(px(24.))
                                                    .px(px(8.))
                                                    .justify_between()
                                                    .text_size(px(13.))
                                                    .text_color(rgb(TEXT))
                                                    .when(is_highlighted, |d| {
                                                        d.bg(crate::palette::shade(
                                                            0.0, 0.08,
                                                        ))
                                                        .font_weight(FontWeight::MEDIUM)
                                                    })
                                                    .hover(|s| {
                                                        s.bg(crate::palette::shade(
                                                            0.0, 0.08,
                                                        ))
                                                    })
                                                    .child(label)
                                                    .on_mouse_down_stop()
                                                    .on_click(move |_, window, cx| {
                                                        ed_click
                                                            .update(cx, |this, cx| pick_font_size(this, target, pt, window, cx))
                                                            .ok();
                                                    })
                                                    .into_any_element()
                                                })
                                                .collect()
                                        }),
                                )
                                .child(always_visible_scrollbar_overlay(
                                    "font-size-scrollbar",
                                    scroll_handle,
                                    Some((list_h, (total_candidates as f32) * row_h)),
                                )),
                        )
                        .into_any_element()
            });
            StepperPopup { open: is_open, toggle, open_changed, content }
        });
        let (minus, plus) = (smaller.clone(), larger.clone());
        let mut stepper = bound_number_stepper(target.id, &input, editor).disabled(!enabled)
            .value_width(px(48.))
            .aria_label(crate::i18n::text("toolbar.customize.font-size"))
            .tooltips(crate::i18n::text("_shell.decrease-font-size"), crate::i18n::text("_shell.increase-font-size"))
            .on_step(minus, plus);
        if let Some(popup) = popup { stepper = stepper.popup(popup); }
        let _ = index;
        if target.in_dialog || !enabled {
            return stepper.into_any_element();
        }
        commit_on_tab(stepper, target, &input, editor).into_any_element()
    }
}

/// The toolbar's field under Tab and Shift+Tab: the size typed is applied, as with Enter, and the keyboard goes back to the document. (A dialog's field is committed by
/// the shared Tab handling when the focus moves on, `text_field_registry::commit_if_focus_left`; the toolbar's drops what was typed when it is left by a press
/// elsewhere, so it has no such hook, and #406 had made Tab drop it too.)
fn commit_on_tab(stepper: impl IntoElement, target: FontSizeTarget, input: &Entity<InputState>, editor: &WeakEntity<BaseEditor>) -> impl IntoElement {
    let commit = {
        let (input, editor) = (input.clone(), editor.clone());
        move |w: &mut Window, cx: &mut App| {
            if !super::is_input_composing(&input, w, cx) {
                let _ = editor.update(cx, |e, cx| commit_font_size(e, target, w, cx));
            }
            cx.stop_propagation();
        }
    };
    let (indent, outdent, key) = (commit.clone(), commit.clone(), commit);
    div()
        .flex_none()
        .capture_action(move |_: &gpui_kit::component::input::IndentInline, w, cx| indent(w, cx))
        .capture_action(move |_: &gpui_kit::component::input::OutdentInline, w, cx| outdent(w, cx))
        .capture_key_down({
            let input = input.clone();
            move |event: &KeyDownEvent, w, cx| {
                let m = &event.keystroke.modifiers;
                // (The list of sizes and the − + are inside too: only the field's own Tab.)
                if event.keystroke.key == "tab" && !m.control && !m.alt && !m.platform && input.read(cx).focus_handle(cx).is_focused(w) {
                    key(w, cx);
                    w.prevent_default();
                }
            }
        })
        .child(stepper)
}
