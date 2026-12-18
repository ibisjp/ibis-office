// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! P1 paragraph spacing, line height and indentation controls.
use crate::shell::chrome::TypedNumber as _;
use crate::shell::chrome::checkbox_button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ibis_doc_model::{LineHeight, ParaChange};
use crate::shell::{chrome::SidebarPanel, editor::BaseEditor};
use crate::ext::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineRule { Multiple, AtLeast, Exact }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IndentUnit { Pt, Chars }

pub struct ParagraphEditState {
    /// Before, after, left, right, first line (points/chars), line (multiple/points).
    pub(crate) fields: [Entity<InputState>; 6],
    pub(crate) rule: LineRule,
    pub(crate) rule_mixed: bool,
    pub(crate) indent_unit: IndentUnit,
    pub contextual_spacing: Option<bool>,
    pub widow_control: Option<bool>,
    pub suppress_line_numbers: Option<bool>,
    pub(crate) suppress_auto_hyphens: Option<bool>,
    target: (u32, u32),
    document: std::sync::Arc<ibis_doc_model::FlowDocument>,
    initial: ([String; 6], LineRule, IndentUnit, Option<bool>, Option<bool>, Option<bool>, Option<bool>),
    applied: bool,
    pub(super) error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

fn points(emu: i64) -> String { crate::shell::chrome::number_text(format!("{:.2}", emu as f64 / 12_700.)) }

fn char_unit_size(p: &ibis_doc_model::FlowParagraph) -> i64 {
    if p.mark.size > 0 { p.mark.size as i64 } else { 133_350 }
}

/// A number with no decimals when it is whole, else two, as the fields show it.
fn whole_or_hundredths(v: f64) -> String {
    crate::shell::chrome::number_text(if (v - v.round()).abs() < 0.001 { format!("{v:.0}") } else { format!("{v:.2}") })
}

fn indent_text(emu: i64, chars: Option<i32>, unit: IndentUnit, char_emu: i64) -> String {
    match unit {
        IndentUnit::Chars => {
            if let Some(c) = chars {
                let v = c as f64 / 100.0;
                whole_or_hundredths(v)
            } else {
                let v = emu as f64 / char_emu as f64;
                whole_or_hundredths(v)
            }
        }
        IndentUnit::Pt => points(emu),
    }
}

fn paragraph_values(p: &ibis_doc_model::FlowParagraph, indent_unit: IndentUnit, no_html_auto: bool) -> ([String; 6], LineRule) {
    let (rule, line) = match p.line {
        LineHeight::Auto(v) => (LineRule::Multiple, crate::shell::chrome::number_text(format!("{:.3}", v as f64 / 240.))),
        LineHeight::AtLeast(v) => (LineRule::AtLeast, points(v)),
        LineHeight::Exact(v) => (LineRule::Exact, points(v)),
    };
    let char_emu = char_unit_size(p);
    let left = indent_text(p.left, p.left_chars, indent_unit, char_emu);
    let right = indent_text(p.right, p.right_chars, indent_unit, char_emu);
    let first = indent_text(p.first_line, p.first_line_chars, indent_unit, char_emu);
    let values = [points(p.effective_space_before(no_html_auto)), points(p.effective_space_after(no_html_auto)), left, right, first, line];
    (values, rule)
}

fn parse_indent_value(raw: &str, current_unit: IndentUnit, char_emu: i64) -> Option<(i64, Option<i32>)> {
    let s = raw.trim();
    if s.is_empty() { return None; }
    let (num_str, is_chars) = if let Some(stripped) = s.strip_suffix("字") { // i18n-ok（入力の照合に使う語（文字数の単位「字」の接尾辞を読む））
        (stripped.trim(), true)
    } else if let Some(stripped) = s.strip_suffix("ch") {
        (stripped.trim(), true)
    } else if let Some(stripped) = s.strip_suffix("pt") {
        (stripped.trim(), false)
    } else if let Some(stripped) = s.strip_suffix("mm") {
        let val = stripped.parse_typed::<f64>().ok()?;
        let emu = (val * 36_000.0).round() as i64;
        return Some((emu, None));
    } else {
        (s, current_unit == IndentUnit::Chars)
    };
    let val = num_str.parse_typed::<f64>().ok().filter(|v| v.is_finite())?;
    if !(-1584.0..=1584.0).contains(&val) { return None; }
    if is_chars {
        let chars = (val * 100.0).round() as i32;
        let emu = (val * char_emu as f64).round() as i64;
        Some((emu, Some(chars)))
    } else {
        let emu = (val * 20.0).round() as i64 * 635;
        Some((emu, None))
    }
}

#[ibis_office_macros::editor_ext(ParagraphPanel)]
impl BaseEditor {
    pub fn open_paragraph_edit(&mut self, rule: Option<LineRule>, window: &mut Window, cx: &mut Context<Self>) {
        if self.genko_fixes_text_size() {
            return;
        }
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let Some(target) = self.selected_paragraphs() else { return };
        let Some(document) = self.flow().cloned() else { return };
        let Some(p) = self.paragraph_of(target.0) else { return };
        let initial_unit = if p.left_chars.is_some() || p.right_chars.is_some() || p.first_line_chars.is_some() {
            IndentUnit::Chars
        } else {
            IndentUnit::Pt
        };
        let no_html_auto = document.do_not_use_html_paragraph_auto_spacing;
        let (mut values, current_rule) = paragraph_values(p, initial_unit, no_html_auto);
        let mut rule_mixed = false;
        let mut contextual_spacing = Some(p.contextual_spacing);
        let mut widow_control = Some(p.widow_control);
        let mut suppress_line_numbers = Some(p.suppress_line_numbers);
        let mut suppress_auto_hyphens = Some(p.suppress_auto_hyphens);
        if let Some(doc) = self.flow() {
            use ibis_doc_model::flow_command;
            if let (Some((container, first)), Some((other, last))) = (flow_command::locate(doc, target.0), flow_command::locate(doc, target.1)) {
                if container == other && first <= last && let Some(blocks) = flow_command::blocks(doc, container) {
                    for paragraph in super::block_tree::paragraphs(&blocks[first..=last]) {
                        let (next, next_rule) = paragraph_values(paragraph, initial_unit, no_html_auto);
                        rule_mixed |= next_rule != current_rule;
                        for i in 0..6 {
                            if values[i] != next[i] || (i == 5 && next_rule != current_rule) { values[i].clear(); }
                        }
                        if contextual_spacing != Some(paragraph.contextual_spacing) {
                            contextual_spacing = None;
                        }
                        if widow_control != Some(paragraph.widow_control) {
                            widow_control = None;
                        }
                        if suppress_line_numbers != Some(paragraph.suppress_line_numbers) {
                            suppress_line_numbers = None;
                        }
                        if suppress_auto_hyphens != Some(paragraph.suppress_auto_hyphens) {
                            suppress_auto_hyphens = None;
                        }
                    }
                }
            }
        }
        let fields = values.clone().map(|value| cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(value, window, cx);
            state
        }));
        let subscriptions = fields.iter().map(|field| crate::shell::dialog::on_field_plain_enter(field, window, cx, |this, _, window, cx| this.apply_paragraph_edit(window, cx))).collect();
        if let Some(state) = self.doc_state_mut() {
            state.paragraph_edit = Some(ParagraphEditState { fields, rule: current_rule, rule_mixed, indent_unit: initial_unit, contextual_spacing, widow_control, suppress_line_numbers, suppress_auto_hyphens, target, document,
                initial: (values, current_rule, initial_unit, contextual_spacing, widow_control, suppress_line_numbers, suppress_auto_hyphens), applied: false, error: None, _subscriptions: subscriptions });
            state.font_edit=None; state.color_edit=None; state.picture_edit = None; state.table_size = None; state.style_edit = None; state.link = None; state.find = None; state.comments = None;
        }
        self.sidebar_open = true;
        if let Some(rule) = rule { self.choose_paragraph_line_rule(rule, window, cx); }
        cx.notify();
    }

    pub(crate) fn choose_paragraph_line_rule(&mut self, rule: LineRule, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) else { return };
        if rule != edit.rule || edit.rule_mixed {
            let field = edit.fields[5].clone();
            let switches_units = (rule == LineRule::Multiple) != (edit.rule == LineRule::Multiple);
            let mixed = edit.rule_mixed;
            edit.rule = rule;
            edit.rule_mixed = false;
            // Word's dialog (Microsoft 365, measured 2026-12-16) puts 3 for a multiple and 12 pt for an exact or a least height, whatever the size of the text
            // and the value before.
            if switches_units || mixed { field.update(cx, |i, cx| i.set_value(if rule == LineRule::Multiple { "3" } else { "12" }, window, cx)); }
        }
        cx.notify();
    }

    pub(crate) fn choose_paragraph_indent_unit(&mut self, unit: IndentUnit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.doc_state().and_then(|s| s.paragraph_edit.as_ref()) else { return };
        if unit == edit.indent_unit { return; }
        let (first, _) = edit.target;
        let char_emu = self.paragraph_of(first).map(char_unit_size).unwrap_or(133_350);
        let fields = edit.fields.clone();
        let Some(edit_mut) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) else { return };
        edit_mut.indent_unit = unit;
        for i in 2..=4 {
            let field = fields[i].clone();
            let current = field.read(cx).value().trim().to_string();
            if current.is_empty() { continue; }
            if let Some(val) = current.parse_typed::<f64>().ok() {
                let new_val = if unit == IndentUnit::Chars {
                    let emu = val * 12_700.0;
                    let chars = emu / char_emu as f64;
                    whole_or_hundredths(chars)
                } else {
                    let emu = val * char_emu as f64;
                    let pt = emu / 12_700.0;
                    whole_or_hundredths(pt)
                };
                field.update(cx, |inp, cx| inp.set_value(new_val, window, cx));
            }
        }
        cx.notify();
    }

    pub fn toggle_paragraph_contextual_spacing(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
            edit.contextual_spacing = Some(on);
            cx.notify();
        }
    }

    pub fn toggle_paragraph_widow_control(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
            edit.widow_control = Some(on);
            cx.notify();
        }
    }

    pub fn toggle_paragraph_suppress_line_numbers(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
            edit.suppress_line_numbers = Some(on);
            cx.notify();
        }
    }

    pub(crate) fn toggle_paragraph_suppress_auto_hyphens(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
            edit.suppress_auto_hyphens = Some(on);
            cx.notify();
        }
    }

    pub fn apply_paragraph_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.apply_paragraph_edit_impl(true, window, cx) {
            if let Some(state) = self.doc_state_mut() {
                state.paragraph_edit = None;
            }
            self.close_dialog(window, cx);
        }
    }

    pub(crate) fn apply_paragraph_edit_keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_paragraph_edit_impl(false, window, cx);
    }

    fn apply_paragraph_edit_impl(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.doc_state().and_then(|s| s.paragraph_edit.as_ref()) else { return false };
        if self.flow() != Some(&edit.document) {
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
                edit.error = Some(crate::shell::i18n::text("docx.paragraph-panel.document-has-changed-reopen").into());
            }
            cx.notify();
            return false;
        }
        let values = edit.fields.clone().map(|field| field.read(cx).value().trim().to_string());
        let (initial, old_rule, old_indent_unit, old_contextual, old_widow, old_suppress, old_suppress_hyphens) = edit.initial.clone();
        let rule = edit.rule;
        let indent_unit = edit.indent_unit;
        let (first, last) = edit.target;
        let char_emu = self.paragraph_of(first).map(char_unit_size).unwrap_or(133_350);
        let mut changes = Vec::new();
        let mut invalid = self.selected_paragraphs() != Some((first, last)) || (edit.rule_mixed && values[5] != initial[5]);
        for i in 0..6 {
            let changed = values[i] != initial[i] || (i == 5 && rule != old_rule) || ((2..=4).contains(&i) && indent_unit != old_indent_unit);
            if !changed { continue; }
            if (2..=4).contains(&i) {
                let Some((emu, chars)) = parse_indent_value(&values[i], indent_unit, char_emu) else {
                    invalid = true;
                    continue;
                };
                match i {
                    2 => {
                        changes.push(ParaChange::LeftIndent(emu));
                        changes.push(ParaChange::LeftIndentChars(chars));
                    }
                    3 => {
                        changes.push(ParaChange::RightIndent(emu));
                        changes.push(ParaChange::RightIndentChars(chars));
                    }
                    4 => {
                        changes.push(ParaChange::FirstLineIndent(emu));
                        changes.push(ParaChange::FirstLineIndentChars(chars));
                    }
                    _ => {}
                }
            } else {
                let value = values[i].parse_typed::<f64>().ok().filter(|v| v.is_finite());
                let lower = if i == 5 { 0.05 } else { 0. };
                let upper = if i == 5 && rule == LineRule::Multiple { 132. } else { 1584. };
                let Some(value) = value.filter(|v| (lower..=upper).contains(v)) else { invalid = true; continue };
                let emu = (value * 20.).round() as i64 * 635;
                changes.push(match i {
                    0 => ParaChange::SpaceBefore(emu),
                    1 => ParaChange::SpaceAfter(emu),
                    _ => ParaChange::LineSpacing(match rule {
                        LineRule::Multiple => LineHeight::Auto((value * 240.).round() as u32),
                        LineRule::AtLeast => LineHeight::AtLeast(emu),
                        LineRule::Exact => LineHeight::Exact(emu),
                    }),
                });
            }
        }
        if let Some(cs) = edit.contextual_spacing {
            if old_contextual != Some(cs) {
                changes.push(ParaChange::ContextualSpacing(cs));
            }
        }
        if let Some(wc) = edit.widow_control {
            if old_widow != Some(wc) {
                changes.push(ParaChange::WidowControl(wc));
            }
        }
        if let Some(sln) = edit.suppress_line_numbers {
            if old_suppress != Some(sln) {
                changes.push(ParaChange::SuppressLineNumbers(sln));
            }
        }
        if let Some(sah) = edit.suppress_auto_hyphens {
            if old_suppress_hyphens != Some(sah) {
                changes.push(ParaChange::SuppressAutoHyphens(sah));
            }
        }
        if invalid {
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
                edit.error = Some(crate::shell::i18n::text("docx.paragraph-panel.check-numbers-paragraph-selection").into());
            }
            cx.notify();
            return false;
        }
        let commands = changes.into_iter().flat_map(|change| self.paragraph_format_commands(first, last, change)).collect::<Vec<_>>();
        if commands.is_empty() {
            // D3: OK with no pending edits closes cleanly without adding an undo step.
            if close {
                return true;
            }
            // Nothing was edited: say so, so that the button is not silent (#261).
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
                edit.error = Some(crate::shell::i18n::text("docx.paragraph-panel.nothing-changed").into());
            }
            cx.notify();
            return false;
        }
        if crate::document_values::APPLY_PARAGRAPH_FORMAT.run(self, commands, cx) {
            let document = self.flow().unwrap().clone();
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.paragraph_edit.as_mut()) {
                edit.initial = (values, rule, indent_unit, edit.contextual_spacing, edit.widow_control, edit.suppress_line_numbers, edit.suppress_auto_hyphens);
                edit.document = document;
                edit.applied = true;
                edit.error = None;
            }
            if !close && !self.dialog_is_modal() { self.focus_handle.focus(window, cx); }
            cx.notify();
            return true;
        }
        cx.notify();
        false
    }

    pub fn paragraph_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let edit = self.doc_state()?.paragraph_edit.as_ref()?;
        let fields = edit.fields.clone();
        let rule = edit.rule;
        let mixed = edit.rule_mixed;
        let indent_unit = edit.indent_unit;
        let applied = edit.applied;
        let error = edit.error.clone();
        use crate::shell::chrome::SpinnerSpec;
        // ▲▼ as Word's: spacing before/after by 6 pt, indents by 0.5 character or 1 pt, line spacing by 0.5 line or 1 pt.
        let indent_spec = if indent_unit == IndentUnit::Chars { SpinnerSpec::new(0.5, 6) } else { SpinnerSpec::new(1.0, 6) };
        let line_spec = if rule == LineRule::Multiple { SpinnerSpec::new(0.5, 5).range(0.06, 132.0) } else { SpinnerSpec::new(1.0, 6).range(0.0, 1584.0) };
        let specs = [SpinnerSpec::new(6.0, 6).range(0.0, 1584.0), SpinnerSpec::new(6.0, 6).range(0.0, 1584.0), indent_spec, indent_spec, indent_spec, line_spec];
        let field_cx = &*cx;
        // The unit is the field's own: pt for the indents and for "at least" / "exactly", a multiple (×) for the "multiple" line spacing.
        let unit = |i: usize| -> Option<SharedString> { match i { 5 if mixed => None, 5 if rule == LineRule::Multiple => Some(crate::shell::i18n::text("docx.paragraph-panel.line-spacing-multiple-unit")), 2..=4 if indent_unit == IndentUnit::Chars => None, _ => Some("pt".into()) } };
        let row = |label: &'static str, i: usize| crate::shell::chrome::text_field_row(crate::shell::i18n::text(label), crate::shell::chrome::text_field(&fields[i])
                .when_unit(unit(i).is_some(), unit(i).unwrap_or_default(), px(20.))
                .spinner(format!("para-field-{i}"), specs[i], field_cx, |_, _, _, _| {}));
        let line_rule: crate::shell::chrome::Shown<LineRule> = if mixed { crate::shell::chrome::Shown::Mixed } else { crate::shell::chrome::Shown::One(rule) };
        let choice = |id: &'static str, label: &'static str, value: LineRule| crate::shell::chrome::radio_button_shown(id, &line_rule, &value, false, crate::shell::i18n::text(label),
            cx.listener(move |this, _, window, cx| this.choose_paragraph_line_rule(value, window, cx)));
        let indent_choice = |id: &'static str, label: &'static str, value: IndentUnit| crate::shell::chrome::radio_button(id, indent_unit == value, false, crate::shell::i18n::text(label),
            cx.listener(move |this, _, window, cx| this.choose_paragraph_indent_unit(value, window, cx)));
        let widow_control = edit.widow_control == Some(true);
        let suppress_line_numbers = edit.suppress_line_numbers == Some(true);
        let suppress_auto_hyphens = edit.suppress_auto_hyphens == Some(true);
        let contextual_spacing = edit.contextual_spacing == Some(true);
        let body = v_flex().gap_2().px(px(18.)).py(px(8.))
            .p_0().child(div().text_sm().child(crate::shell::i18n::text("docx.paragraph-panel.indent-units")))
            .child(crate::shell::chrome::radio_group_row("", vec![(indent_choice("indent-chars", "docx.paragraph-panel.characters", IndentUnit::Chars)).into_any_element(), (indent_choice("indent-pt", "pt", IndentUnit::Pt)).into_any_element()]))
            .child(div().text_sm().child(crate::shell::i18n::text("docx.paragraph-panel.spacing-indent-unit-pt-use")))
            .child(row("docx.paragraph-panel.before", 0)).child(row("docx.paragraph-panel.after", 1))
            .child(row("docx.paragraph-panel.left-indent", 2)).child(row("docx.paragraph-panel.right-indent", 3)).child(row("docx.paragraph-panel.first-line", 4))
            .child(div().text_sm().child(crate::shell::i18n::text("docx.paragraph-panel.line-type")))
            .child(crate::shell::chrome::radio_group_row("", vec![(choice("para-multiple", "_shell.multiple", LineRule::Multiple)).into_any_element(), (choice("para-atleast", "_shell.at-least", LineRule::AtLeast)).into_any_element(), (choice("para-exact", "docx.common.exactly", LineRule::Exact)).into_any_element()]))
            .child(row(if mixed { "docx.paragraph-panel.line-spacing-mixed" } else if rule == LineRule::Multiple { "docx.paragraph-panel.line-spacing-multiple" } else { "docx.paragraph-panel.line-spacing-pt" }, 5))
            .child(crate::shell::chrome::checkbox_row("", [checkbox_button("para-widow-control", crate::shell::i18n::text("docx.paragraph-panel.widow-orphan-control"), widow_control, false,
                cx.listener(move |this, _, _, cx| this.toggle_paragraph_widow_control(!widow_control, cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [checkbox_button("para-suppress-line-numbers", crate::shell::i18n::text("docx.paragraph-panel.suppress-line-numbers"), suppress_line_numbers, false,
                cx.listener(move |this, _, _, cx| this.toggle_paragraph_suppress_line_numbers(!suppress_line_numbers, cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [checkbox_button("para-suppress-auto-hyphens", crate::shell::i18n::text("docx.paragraph-panel.don-t-hyphenate"), suppress_auto_hyphens, false,
                cx.listener(move |this, _, _, cx| this.toggle_paragraph_suppress_auto_hyphens(!suppress_auto_hyphens, cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [checkbox_button("para-contextual-spacing", crate::shell::i18n::text("fix.toolbar.don-t-add-space-between"), contextual_spacing, false,
                cx.listener(move |this, _, _, cx| this.toggle_paragraph_contextual_spacing(!contextual_spacing, cx)))]))
            .children(error.map(|error| div().text_sm().child(error)))
            .child(div().text_sm().child(crate::shell::i18n::text("docx.paragraph-panel.blank-means-mixed-only-changed")));
        let footer = crate::shell::chrome::ActionBar::ok_close_apply(
            "para",
            applied,
            cx.listener(|this, _, window, cx| this.apply_paragraph_edit(window, cx)),
            cx.listener(|this, _, window, cx| {
                if let Some(state) = this.doc_state_mut() {
                    state.paragraph_edit = None;
                }
                this.close_dialog(window, cx);
            }),
            cx.listener(|this, _, window, cx| this.apply_paragraph_edit_keep(window, cx)),
        )
        .ok_id("para-apply")
        .apply_id("para-apply-keep")
        .with_extra("para-tabs", crate::shell::i18n::text("docx.paragraph-panel.tabs"), cx.listener(|this, _, window, cx| this.open_tab_edit_from_paragraph(window, cx)));
        Some(SidebarPanel::with_footer(crate::shell::i18n::text("docx.paragraph-panel.align-indent"), body.into_any_element(), footer))
    }
}
