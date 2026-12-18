// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Text input from the system (typing, the Japanese input method) handed to
//! the open document's format.
//!
//! An application can have one `EntityInputHandler` for `BaseEditor`, and
//! the three formats all take text (a document's paragraphs, a slide's text
//! boxes, a worksheet's cells). So the shell registers an input handler of
//! its own ([`FormatInput`]) over the document area, and it asks the
//! format through `FormatEditor`'s input hooks (`text_for_range`,
//! `replace_text_in_range`, …, all with defaults that take nothing). It is
//! registered only while `FormatEditor::wants_text_input` says so.
//!
//! Positions are in UTF-16 code units of the text the format shows the
//! input method (a paragraph, a cell), as the system's API has them.

use std::ops::Range;

use gpui_kit::*;

use crate::editor::BaseEditor;
use crate::format::with_format;

/// The shell's input handler: every call goes to the format's hooks.
pub(crate) struct FormatInput {
    // A weak handle: the platform window keeps the input handler of its last frame, and a strong one kept the editor (its document and every cache) alive after the window was closed.
    editor: WeakEntity<BaseEditor>,
    bounds: Bounds<Pixels>,
}

impl FormatInput {
    pub(crate) fn new(editor: WeakEntity<BaseEditor>, bounds: Bounds<Pixels>) -> Self {
        Self { editor, bounds }
    }

    /// What the editor answers, or the default of the answer (nothing) once the editor is gone.
    fn ed<R: Default>(&self, cx: &mut App, f: impl FnOnce(&mut BaseEditor, &mut Context<BaseEditor>) -> R) -> R {
        self.editor.update(cx, f).unwrap_or_default()
    }
}

impl InputHandler for FormatInput {
    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn selected_text_range(&mut self, ignore_disabled_input: bool, window: &mut Window, cx: &mut App) -> Option<UTF16Selection> {
        self.ed(cx, |e, cx| with_format!(e, selected_text_range(e, ignore_disabled_input, window, cx)))
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn marked_text_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.ed(cx, |e, cx| with_format!(e, marked_text_range(e, window, cx)))
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn text_for_range(&mut self, range_utf16: Range<usize>, adjusted_range: &mut Option<Range<usize>>, window: &mut Window, cx: &mut App) -> Option<String> {
        self.ed(cx, |e, cx| with_format!(e, text_for_range(e, range_utf16, adjusted_range, window, cx)))
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn replace_text_in_range(&mut self, replacement_range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut App) {
        crate::frame_stats::count("text_input");
        self.ed(cx, |e, cx| e.ime_replace_text(replacement_range, text, window, cx))
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn replace_and_mark_text_in_range(&mut self, range_utf16: Option<Range<usize>>, new_text: &str, new_selected_range: Option<Range<usize>>, window: &mut Window, cx: &mut App) {
        self.ed(cx, |e, cx| e.ime_replace_and_mark(range_utf16, new_text, new_selected_range, window, cx))
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn set_ime_clauses(&mut self, clauses: Vec<ImeClause>, window: &mut Window, cx: &mut App) {
        self.ed(cx, |e, cx| { if !e.dialog_is_modal() { with_format!(e, set_ime_clauses(e, clauses, window, cx)); } })
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.ed(cx, |e, cx| with_format!(e, unmark_text(e, window, cx)))
    }

    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.ed(cx, |e, cx| e.accepts_text_now(window, cx))
    }

    fn text_input_configuration(&mut self, window: &mut Window, cx: &mut App) -> TextInputConfiguration {
        let vertical = self.ed(cx, |e, cx| with_format!(e, text_vertical(e, window, cx)));
        TextInputConfiguration { vertical, ..Default::default() }
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn bounds_for_range(&mut self, range_utf16: Range<usize>, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let bounds = self.bounds;
        self.ed(cx, |e, cx| with_format!(e, bounds_for_range(e, range_utf16, bounds, window, cx)))
    }

    /// The document area. The Web version asks for it when a touch tap ends, to decide whether the tap was on a text input and so
    /// whether to bring up the soft keyboard (the default, `None`, never brings it up, #267).
    fn element_bounds(&mut self, _: &mut Window, _: &mut App) -> Option<Bounds<Pixels>> {
        Some(self.bounds)
    }

    // limit-ok: not a call of itself: the macro hands the call to the open document's format (a different function of the same name)
    fn character_index_for_point(&mut self, point: Point<Pixels>, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.ed(cx, |e, cx| with_format!(e, character_index_for_point(e, point, window, cx)))
    }
}

/// K0241: forward a press (mouse left click, touch tap, pen, touch long press) to `text_field_registry::blur_for_press_outside`.
fn blur_focused_field_at(editor: &Entity<BaseEditor>, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let (container_focus, popup_open) = {
        let e = editor.read(cx);
        let in_dialog = e.dialog.active
            && (e.dialog_is_modal() || e.dialog.lifted.or(e.dialog.bounds).is_some_and(|b| b.contains(&position)));
        let container_focus = in_dialog.then(|| e.dialog.focus.clone()).flatten();
        let popup_open = e.popup_takes_escape(window, cx) || e.font_size_menu_open || e.zoom_menu_open || e.toolbar_search_open.is_some();
        (container_focus, popup_open)
    };
    if crate::text_field_registry::blur_for_press_outside(position, container_focus.as_ref(), popup_open, window, cx) {
        editor.update(cx, |_, cx| cx.notify());
    }
}

/// An element over the document area that, while the format wants text,
/// registers [`FormatInput`] for the editor's focus when painted.
pub(crate) fn input_region(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor = cx.entity();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let (wants, focus) = editor.update(cx, |e, cx| {
                // The soft keyboard took part of the body (or what is typed into moved): what is typed into is brought into the part that is left.
                e.reveal_input_over_keyboard(window, cx);
                // (K0148 items 14, 15: and the caret of a dialog's field, in the dialog's scrolling part.)
                e.reveal_dialog_caret(window, cx);
                // (K0148 item 16: the soft keyboard is the number pad while a number field has the focus, the ordinary one otherwise.)
                crate::keyboard_kind::tell_platform(crate::text_field_registry::focused_kind(window, cx));
                // K0162 R3/R9: register `FormatInput` even when `keyboard_closed` is true so hardware keyboard typing reaches the body,
                // while `FormatInput::accepts_text_input` (`accepts_text_now`) returns false to keep the soft keyboard hidden.
                let register = !e.dialog_is_modal()
                    && !e.interaction_layer().is_confirmation()
                    && with_format!(e, wants_text_input(e, window, cx));
                (register, e.focus_handle.clone())
            });
            // K0241: the one place a press outside the focused field of a dialog or a panel (mouse left click, touch tap, pen, or touch long press) takes the focus off it,
            // captured before the pressed control runs so the field commits any IME composition and emits `Blur` first. Touch scrolls/flings send only ScrollWheelEvent and never hit this.
            let editor_for_press = editor.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    blur_focused_field_at(&editor_for_press, e.position, window, cx);
                }
            });
            let editor_for_long_press = editor.clone();
            window.on_mouse_event(move |e: &LongPressEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && e.phase == TouchPhase::Started {
                    blur_focused_field_at(&editor_for_long_press, e.start_position, window, cx);
                }
            });
            if wants {
                window.handle_input(&focus, FormatInput::new(editor.downgrade(), bounds), cx);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl BaseEditor {
    /// The input method's commit (`FormatInput` and the scenarios' `ime_commit`: the one path). K0140: when the app has itself ended the composition (`end_ime_session`: the focus went to another place) the
    /// input method may still send its own commit of the same text (the Windows input method does for a click): that one commit, when nothing is being composed, is not entered again.
    pub(crate) fn ime_replace_text(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_is_modal() {
            return;
        }
        let entered = self.ime_entered.take();
        self.ime_entered_from_deactivate = false;
        ime_log(&format!("replace_text range={range:?} text={text:?} entered={entered:?}"));
        if entered.as_deref() == Some(text) && range.is_none() && with_format!(self, marked_text_range(self, window, cx)).is_none() {
            return;
        }
        with_format!(self, replace_text_in_range(self, range, text, window, cx));
    }

    /// The input method shows text being composed (`FormatInput` and the scenarios' `ime_compose`): a new composition ends the memory of what `end_ime_session` entered.
    pub(crate) fn ime_replace_and_mark(&mut self, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_is_modal() {
            return;
        }
        ime_log(&format!("replace_and_mark range={range:?} text={text:?}"));
        // K0168: only a non-empty new composition ends `ime_entered`. An empty `replace_and_mark("")`
        // (such as XIM `PreeditDraw("")` arriving asynchronously right before `Commit` after `ResetIc`)
        // must not erase the duplicate-commit guard before the matching commit arrives.
        if !text.is_empty() {
            self.ime_entered = None;
            self.ime_entered_from_deactivate = false;
        }
        with_format!(self, replace_and_mark_text_in_range(self, range, text, selected, window, cx));
        // The input method asked for the place of the composing text once, when the composition began, before the text was painted: the place is asked again after the next frame (K0140 D8: a text on a shape of a document had
        // none at that moment and the candidates opened at the shape's top-left corner). The one place every screen's composition goes through (the document's body asked for it by itself before).
        window.invalidate_character_coordinates();
    }

    /// Ends the OS input method's composition session from call sites that do not hold `&mut Window` (e.g.
    /// `commit_cell_edit`, `end_composing`) via `Window::complete_ime_composition` (K0168, K0140, #202).
    /// What was entered is kept as a minimal guard against an asynchronous duplicate commit (`ime_replace_text`).
    pub fn end_ime_session(&mut self, entered: Option<String>, cx: &mut Context<Self>) {
        ime_log(&format!("end_ime_session entered={entered:?}"));
        // (A screen that does not know the text — `None` — leaves what the one that took it in kept.)
        if let Some(text) = entered.filter(|t| !t.is_empty()) {
            self.ime_entered = Some(text);
            self.ime_entered_from_deactivate = false;
        }
        cx.defer(move |cx| {
            if let Some(handle) = cx.active_window() {
                handle.update(cx, |_, window, _| { let _ = window.complete_ime_composition(); }).ok();
            }
        });
    }

    /// For the scenarios: the text kept for the input method's late commit (`end_ime_session`).
    #[cfg(feature = "scenarios")]
    pub fn ime_entered_for_scenario(&self) -> Option<String> {
        self.ime_entered.clone()
    }

    /// Whether the window takes typed text now: what `input_region` registers the text input for, and so what the platform's check after a tap asks
    /// (iOS `gpui-ios` `tick`, Android `platform.rs`: it shows the soft keyboard when this is true and hides it when not). For the scenarios of
    /// `tasks/doc/test-design/K-kbd-close.md` too.
    pub fn accepts_text_now(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        !self.keyboard_closed
            && !self.dialog_is_modal()
            && !self.interaction_layer().is_confirmation()
            && with_format!(self, wants_text_input(self, window, cx))
    }
}

/// A record of what the input method sends and when the app ends a session (the file named by the environment variable `IBIS_IME_LOG`).
pub(crate) fn ime_log(line: &str) {
    #[cfg(not(target_family = "wasm"))]
    if let Some(path) = std::env::var_os("IBIS_IME_LOG") {
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = line;
}
