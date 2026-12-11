// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A whole number asked in a message box (K0171: how many columns or rows to add): the label and a [`TextField`](crate::chrome::TextField)
//! with the ▲▼ spinner on one row, the shared `text_field_row` (one line where it fits, the label over the field where it does not:
//! docs/rule/uiDesignRule.md 1, 2). It is not a kind of confirmation box (`ask` has no field): it has its own state and answer, and is
//! drawn on the same layer as the confirmations (`InteractionLayer::Ask`, over a dialog that stays open).
use crate::editor::BaseEditor;
use gpui_kit::*;
use std::rc::Rc;

/// What OK does with the number.
type OnCount = Rc<dyn Fn(&mut BaseEditor, u32, &mut Context<BaseEditor>)>;

/// The number being asked for (`BaseEditor::ask_count`).
pub struct CountQuestion {
    pub title: SharedString,
    /// The words before the field ("追加する列の数（1〜93）：").
    pub label: SharedString,
    pub(crate) input: crate::chrome::Field,
    pub min: u32,
    pub max: u32,
    pub(crate) on_count: OnCount,
    /// Whether the field has been given the keys (once, when the question is first drawn: `render_dialog_stack`).
    pub(crate) focused: std::cell::Cell<bool>,
}

impl CountQuestion {
    /// The spinner of the field: steps of 1 within the range, whole numbers, as wide as the largest.
    fn spec(&self) -> crate::chrome::SpinnerSpec {
        let digits = self.max.max(1).to_string().len() as u8;
        crate::chrome::SpinnerSpec::new(1.0, digits).range(self.min as f32, self.max as f32).integer_only().decimals(0)
    }
}

impl BaseEditor {
    /// Ask for a whole number (`initial`, within `min` to `max`) under `title`, `label` before the field; OK runs `on_count` with it. A typed
    /// number out of the range (0, a negative, an empty field, a larger one, not a whole number) keeps the question open.
    pub fn ask_count(&mut self, title: SharedString, label: SharedString, initial: u32, min: u32, max: u32, on_count: OnCount, window: &mut Window, cx: &mut Context<Self>) {
        let input = crate::chrome::ShownNumber::one(i64::from(initial), 1.0, crate::chrome::SpinnerSpec::new(1.0, 0)).input(window, cx);
        self.count_question = Some(CountQuestion { title, label, input, min, max, on_count, focused: std::cell::Cell::new(false) });
        self.dialog.drag = None;
        cx.notify();
    }

    /// The answer of `ask_count`: OK takes the number if it is one of the range, キャンセル (or Escape) drops the question.
    pub(crate) fn answer_count(&mut self, ok: bool, cx: &mut Context<Self>) {
        let Some(question) = self.count_question.as_ref() else { return };
        if !ok {
            self.count_question = None;
            cx.notify();
            return;
        }
        let typed = question.input.read(cx).value().to_string();
        let spec = crate::chrome::SpinnerSpec::new(1.0, 0);
        if let crate::chrome::Typed::Value(n) = crate::chrome::ShownNumber::one(0, 1.0, spec).resolve(&typed)
            && n >= f64::from(question.min)
            && n <= f64::from(question.max)
            && n.fract() == 0.0
        {
            let on_count = question.on_count.clone();
            self.count_question = None;
            on_count(self, n as u32, cx);
        }
        cx.notify();
    }

    /// The question on the confirmations' layer: the count's when one is open, else the confirmation box's.
    pub fn answer_question(&mut self, ok: bool, cx: &mut Context<Self>) {
        if self.count_question.is_some() {
            self.answer_count(ok, cx);
        } else {
            self.answer_ask(ok, cx);
        }
    }

    /// The field gets the keys and its 1 is selected, once, when the question is first drawn: typing the number replaces it (a question
    /// opened from a menu left the keys on the sheet behind it: a typed 3 went into A1, found on the real window, #273).
    pub(crate) fn focus_count_question(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(question) = self.count_question.as_ref()
            && !question.focused.replace(true)
        {
            let input = question.input.clone();
            input.update(cx, |state, cx| state.focus(window, cx));
            window.defer(cx, move |window, cx| input.update(cx, |state, cx| state.select_all(window, cx)));
        }
    }

    /// The message box: the title, the label and the field on one row (`text_field_row`), OK and キャンセル.
    pub(crate) fn render_count_question(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::chrome::{text_field, text_field_row};
        // OK and キャンセル: the confirmations' pair (`question_actions`), answered through `answer_question` (the count's while it is open).
        let actions = self.question_actions(crate::i18n::text("shell.action.ok"), crate::i18n::text("shell.action.cancel"), None, cx);
        let (title, row) = match self.count_question.as_ref() {
            Some(q) => {
                let field = text_field(&q.input).spinner("count-question-field", q.spec(), cx, |_, _, _, _| {});
                // The label column is as wide as every other row's (FIELD_WIDTH): a long label wraps inside it, and the row puts the field
                // under it where the box is too narrow for both (the row's own flex wrap).
                let row = text_field_row(q.label.clone(), field);
                // The scenarios read where the row is (K0171 T8: the label and the field on one line).
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let row = div().relative().child(row).child(canvas(|_, _, _| (), |b, _, _, _| crate::scenario::button_probe::record_bounds("count-question-row", b)).absolute().inset_0());
                (q.title.clone(), Some(row.into_any_element()))
            }
            None => (SharedString::default(), None),
        };
        crate::message_box::message_box_body("count-question", title, SharedString::default(), row, actions, &self.msgbox, false, None, cx)
    }

    /// For the scenarios: the text in the field of the count question (`None` when none is open).
    pub fn count_question_text(&self, cx: &App) -> Option<String> {
        self.count_question.as_ref().map(|q| q.input.read(cx).value().to_string())
    }

    /// For the scenarios: whether the field of the count question has the keys.
    pub fn count_question_focused(&self, window: &Window, cx: &App) -> bool {
        self.count_question.as_ref().is_some_and(|q| q.input.read(cx).focus_handle(cx).is_focused(window))
    }

    /// For the scenarios: put `text` in the field of the count question.
    pub fn set_count_question_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(q) = self.count_question.as_ref() {
            q.input.update(cx, |state, cx| state.set_value(text.to_string(), window, cx));
        }
    }

    /// Whether a count question is open.
    pub fn count_question_open(&self) -> bool {
        self.count_question.is_some()
    }
}
