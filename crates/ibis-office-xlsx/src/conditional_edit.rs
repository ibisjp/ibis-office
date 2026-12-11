// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Conditional formatting: formula and cell-value rules on a captured selection. Other
//! imported rule types remain listed and keep their original XML.
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use ibis_doc_model::{CellRange, CfKind, CfRule, CfStyle, Command, ConditionalFormat, Rgb, SheetCommand, SlideId};
use crate::shell::chrome::{SidebarPanel, MenuEntry, MenuItem};
use crate::shell::editor::BaseEditor;
use crate::ext::*;

pub(crate) mod manager;
// The manager's methods for this file only (`pub(super)`): their trait is not in `ext.rs`.
use manager::ManagerSuper as _;

const OPERATORS: [(&str, &str); 8] = [
    ("lessThan", "_xlsx.less-than"), ("lessThanOrEqual", "_xlsx.less-than-or-equal-to"), ("equal", "_xlsx.equal-to"), ("notEqual", "_xlsx.not-equal-to"),
    ("greaterThanOrEqual", "_xlsx.greater-than-or-equal-to"), ("greaterThan", "_xlsx.greater-than"), ("between", "_xlsx.between"), ("notBetween", "_xlsx.not-between"),
];

pub(crate) struct ConditionalPanel {
    pub(crate) range: Entity<InputState>,
    pub(crate) manager:bool,
    /// The manager's table (scroll, column widths) and its row drag and drop.
    pub(crate) manager_table: manager::ManagerTable,
    /// The manager this rule editor was opened from; it stays open behind the editor (a parent dialog) and comes back when
    /// the editor closes.
    pub(crate) parent: Option<Box<ConditionalPanel>>,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
    pub(crate) formula: Entity<InputState>,
    pub(crate) formula2: Entity<InputState>,
    kind: Option<usize>,
    pub(crate) top10: Option<(bool, bool)>,
    pub(crate) fill: Entity<InputState>,
    pub(crate) text_color: Entity<InputState>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) filter_selection_only: bool,
    slide: SlideId,
    ranges: Vec<CellRange>,
    // A copy guards against undo, deletion or sheet changes while the panel is open.
    editing: Option<(usize, ConditionalFormat)>,
    pub(crate) stop: bool,
    error: String,
}

#[ibis_office_macros::editor_ext(ConditionalEdit)]
impl BaseEditor {
    pub fn open_conditional(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(range) = self.selected_range() else { return };
        let Some((_, sheet)) = self.current_sheet() else { return };
        let old = index.and_then(|i| sheet.conditional.get(i).cloned().map(|f| (i, f)));
        if index.is_some() && old.is_none() { return; }
        let mut top10 = None;
        let (text, second, kind, color, ranges) = match &old {
            Some((_, f)) if f.rules.len() == 1 => match &f.rules[0].kind {
                CfKind::Expression(text) | CfKind::TimePeriod { formula: text, .. } => (text.clone(), String::new(), None, f.rules[0].style.as_ref().and_then(|s| s.fill).unwrap_or(Rgb(0xFFC7CE)), f.ranges.clone()),
                CfKind::CellIs { operator, formulas } => {
                    let Some(kind) = OPERATORS.iter().position(|(name,_)| *name==operator) else { return; };
                    if formulas.len()!=if kind>=6 {2}else{1} { return; }
                    (formulas[0].clone(), formulas.get(1).cloned().unwrap_or_default(), Some(kind), f.rules[0].style.as_ref().and_then(|s| s.fill).unwrap_or(Rgb(0xFFC7CE)), f.ranges.clone())
                },
                CfKind::Top10 { rank, percent, bottom } => {
                    top10 = Some((*bottom, *percent));
                    (rank.to_string(), String::new(), None, f.rules[0].style.as_ref().and_then(|s| s.fill).unwrap_or(Rgb(0xFFC7CE)), f.ranges.clone())
                },
                _ => return,
            },
            Some(_) => return,
            None => (format!("{}>0", ibis_doc_model::cell_name(range.first_column, range.first_row)), String::new(), None, Rgb(0xFFC7CE), vec![range]),
        };
        let existing_style = old.as_ref().and_then(|(_, f)| f.rules.first()).and_then(|r| r.style.as_ref());
        let text_hex = existing_style
            .and_then(|s| s.color)
            .map(|c| format!("{:06X}", c.0))
            .unwrap_or_else(|| if old.is_none() { "9C0006".to_string() } else { String::new() });
        let bold = existing_style.and_then(|s| s.bold).unwrap_or(false);
        let italic = existing_style.and_then(|s| s.italic).unwrap_or(false);
        let range_input = cx.new(|cx| InputState::new(window, cx).placeholder("A1:B10"));
        range_input.update(cx, |i, cx| i.set_value(ranges.iter().map(|r| format!("{}:{}", ibis_doc_model::cell_name(r.first_column, r.first_row), ibis_doc_model::cell_name(r.last_column, r.last_row))).collect::<Vec<_>>().join(" "), window, cx));
        let formula = cx.new(|cx| InputState::new(window, cx).placeholder(crate::shell::i18n::text("_xlsx.comparison-value-or-formula-e-g-10-a1-0")));
        let formula2 = cx.new(|cx| InputState::new(window, cx).placeholder(crate::shell::i18n::text("_xlsx.second-comparison-value-or-formula")));
        formula2.update(cx, |i,cx| i.set_value(second,window,cx));
        let fill = cx.new(|cx| InputState::new(window, cx).placeholder("FFC7CE"));
        let text_color = cx.new(|cx| InputState::new(window, cx).placeholder("9C0006"));
        formula.update(cx, |i, cx| { i.set_value(text, window, cx); i.focus(window, cx); });
        fill.update(cx, |i, cx| i.set_value(format!("{:06X}", color.0), window, cx));
        text_color.update(cx, |i, cx| i.set_value(text_hex, window, cx));
        let stop = old.as_ref().is_some_and(|(_, f)| f.rules[0].stop);
        let panel = ConditionalPanel {
            manager:false,manager_table:Default::default(),parent:None,
            range: range_input,
            ui: Default::default(),
            formula,
            formula2,
            kind,
            top10,
            fill,
            text_color,
            bold,
            italic,
            filter_selection_only: false,
            slide: self.current_slide,
            ranges,
            editing: old,
            stop,
            error: String::new(),
        };
        // Opened from the manager: the manager stays (its dialog is kept behind the editor's).
        let mut panel = panel;
        panel.parent = self.wb_mut().conditional_edit.take().filter(|p| p.manager).map(Box::new);
        if panel.parent.is_some() {
            // The shared mechanism (`BaseEditor::open_child_dialog`) keeps the manager's dialog behind this one.
            self.open_child_dialog(|_| {});
        } else {
            self.clear_dialog_parent();
        }
        let state = self.wb_mut();
        state.custom_format = None;
        state.page_setup = false;
        state.names = None;
        state.validation = None;
        state.find = None;
        state.link = None;
        state.conditional_edit = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    pub(crate) fn apply_conditional_preset(&mut self, fill_hex: &str, text_hex: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.wb_mut().conditional_edit.as_mut() else { return };
        p.error.clear();
        let fill = p.fill.clone();
        let text_color = p.text_color.clone();
        let f_str = fill_hex.to_string();
        let t_str = text_hex.to_string();
        fill.update(cx, |i, cx| i.set_value(f_str, window, cx));
        text_color.update(cx, |i, cx| i.set_value(t_str, window, cx));
        cx.notify();
    }

    /// The open panel's comparison (an `OPERATORS` index; `None`: a
    /// formula) and, if given, its formula.
    pub(crate) fn set_conditional_choice(&mut self, kind: Option<usize>, formula: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.wb_mut().conditional_edit.as_mut() else { return };
        p.top10 = None;
        p.kind = kind;
        p.error.clear();
        let input = p.formula.clone();
        if let Some(f) = formula {
            input.update(cx, |i, cx| i.set_value(f, window, cx));
        } else if kind.is_some() {
            input.update(cx, |i, cx| i.set_value("", window, cx));
        }
        cx.notify();
    }

    pub(crate) fn apply_conditional(&mut self, cx: &mut Context<Self>) {
        self.apply_conditional_internal(false, cx);
    }

    pub(crate) fn apply_conditional_as_copy(&mut self, cx: &mut Context<Self>) {
        self.apply_conditional_internal(true, cx);
    }

    fn apply_conditional_internal(&mut self, as_copy: bool, cx: &mut Context<Self>) {
        let Some(p) = self.wb().conditional_edit.as_ref() else { return };
        let formula = p.formula.read(cx).value().trim().trim_start_matches('=').to_string();
        let second = p.formula2.read(cx).value().trim().trim_start_matches('=').to_string();
        let top10 = p.top10;
        let pair = top10.is_none() && p.kind.is_some_and(|kind| kind>=6);
        let hex = p.fill.read(cx).value().trim().trim_start_matches('#').to_string();
        let text_hex = p.text_color.read(cx).value().trim().trim_start_matches('#').to_string();
        let bold = p.bold;
        let italic = p.italic;
        let color = if hex.is_empty() {
            Some(None)
        } else {
            u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == 6).map(|c| Some(Rgb(c)))
        };
        let text_rgb = if text_hex.is_empty() {
            Some(None)
        } else {
            u32::from_str_radix(&text_hex, 16).ok().filter(|_| text_hex.len() == 6).map(|c| Some(Rgb(c)))
        };
        let has_any_format = color.is_some_and(|c| c.is_some()) || text_rgb.is_some_and(|c| c.is_some()) || bold || italic;
        let ranges = parse_ranges(&p.range.read(cx).value());
        let top10_rank = top10.and_then(|(_, percent)| formula.parse::<u32>().ok().filter(|&r| r >= 1 && r <= if percent { 100 } else { 1000 }));
        let valid = ranges.is_some() && color.is_some() && text_rgb.is_some() && has_any_format && if top10.is_some() {
            top10_rank.is_some()
        } else {
            !formula.is_empty() && ibis_calc::formula::parser::parse(&formula).is_ok() && (!pair || !second.is_empty() && ibis_calc::formula::parser::parse(&second).is_ok())
        };
        let unchanged = as_copy || (p.slide == self.current_slide && p.editing.as_ref().is_none_or(|(i, old)| self.current_sheet().is_some_and(|(_, s)| s.conditional.get(*i).is_some_and(|f|f==old && f.source_index==old.source_index))));
        if !valid || !unchanged {
            self.wb_mut().conditional_edit.as_mut().unwrap().error = if !unchanged { crate::shell::i18n::text("_xlsx.the-sheet-or-rule-has-changed-reopen-it") } else { crate::shell::i18n::text("_xlsx.enter-a-valid-range-or-formula-and-a-six-digit-f") }.into();
            cx.notify();
            return;
        }
        let mut format = if as_copy {
            ConditionalFormat {
                source_index: None,
                ranges: ranges.clone().unwrap(),
                rules: vec![CfRule { kind: CfKind::Expression(formula.clone()), priority: 1, stop: p.stop, style: None }],
            }
        } else {
            p.editing.as_ref().map(|(_, f)| f.clone()).unwrap_or(ConditionalFormat {
                source_index: None,
                ranges: p.ranges.clone(), rules: vec![CfRule { kind: CfKind::Expression(formula.clone()), priority: 1, stop: false, style: None }],
            })
        };
        format.ranges = ranges.unwrap();
        format.rules[0].stop = p.stop;
        format.rules[0].kind = match (top10, p.kind) {
            (Some((bottom, percent)), _) => CfKind::Top10 { rank: top10_rank.unwrap(), percent, bottom },
            (None, None) => CfKind::Expression(formula),
            (None, Some(kind)) => CfKind::CellIs { operator: OPERATORS[kind].0.into(), formulas: if pair {vec![formula, second]}else{vec![formula]} },
        };
        let style = format.rules[0].style.get_or_insert_with(CfStyle::default);
        style.fill = color.unwrap();
        style.color = text_rgb.unwrap();
        style.bold = if bold { Some(true) } else { style.bold.filter(|&b| !b) };
        style.italic = if italic { Some(true) } else { style.italic.filter(|&i| !i) };
        let command = if as_copy {
            SheetCommand::AddConditional { sheet: p.slide, format }
        } else {
            match &p.editing {
                Some((index, _)) => SheetCommand::UpdateConditional { sheet: p.slide, index: *index, format },
                None => SheetCommand::AddConditional { sheet: p.slide, format },
            }
        };
        if let Err(err) = self.document.execute(vec![Command::Sheet(command)]) {
            self.wb_mut().conditional_edit.as_mut().unwrap().error = err.to_string();
        } else {
            // Require reopening before applying again, so one click is one edit. The manager the editor was opened from comes back.
            self.finish_conditional_editor();
        }
        cx.notify();
    }

    /// The rule editor is done (applied or cancelled): the manager it was opened from, if any, is the open panel again
    /// with its own dialog; otherwise nothing is open.
    pub(crate) fn finish_conditional_editor(&mut self) {
        let parent = self.wb_mut().conditional_edit.as_mut().and_then(|p| p.parent.take());
        let had_parent = parent.is_some();
        self.wb_mut().conditional_edit = parent.map(|b| *b);
        if had_parent {
            self.close_child_dialog();
        }
    }

    pub(crate) fn clear_conditional_selection(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(range) = self.selected_range() else { return };
        let command = SheetCommand::ClearConditional { sheet: self.current_slide, ranges: vec![range] };
        if let Err(err) = self.document.execute(vec![Command::Sheet(command)]) {
            self.status = Some(crate::shell::i18n::format("_xlsx.there-are-no-rules-to-delete-err", &[("err", &err)]).into());
        }
        self.wb_mut().conditional_edit = None;
        cx.notify();
    }

    pub fn conditional_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        if self.wb().conditional_edit.as_ref().is_some_and(|p|p.manager){return self.conditional_manager_panel(cx);}
        let p = self.sheet_state()?.conditional_edit.as_ref()?;
        let range = p.ranges.iter().map(|r| format!("{}:{}", ibis_doc_model::cell_name(r.first_column, r.first_row), ibis_doc_model::cell_name(r.last_column, r.last_row))).collect::<Vec<_>>().join(" ");
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div().relative().child(child).child(canvas(|_, _, _| {}, move |bounds, _, _, _| { ui.borrow_mut().insert(id.clone(), bounds); }).absolute().top_0().left_0().size_full()).into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = p.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| { ui.borrow_mut().insert(id.clone(), bounds); })
        };
        let editor=cx.entity().downgrade();
        let mut choices:Vec<MenuEntry>=vec![MenuItem::tr("conditional.expression").checked(p.kind.is_none()&&p.top10.is_none()).on(|this,_,cx|{if let Some(p)=this.wb_mut().conditional_edit.as_mut(){p.top10=None;p.kind=None;p.error.clear();}cx.notify();}).into()];
        let choice_ids=["conditional.less-than","conditional.less-equal","conditional.equal","conditional.not-equal","conditional.greater-equal","conditional.greater-than","conditional.between","conditional.not-between"];
        for (kind,(_,label)) in OPERATORS.iter().enumerate() {
            choices.push(MenuItem::new(choice_ids[kind],crate::shell::i18n::format("_xlsx.cell-value-label", &[("label", &label)])).checked(p.kind==Some(kind)&&p.top10.is_none()).on(move|this,_,cx|{if let Some(p)=this.wb_mut().conditional_edit.as_mut(){p.top10=None;p.kind=Some(kind);p.error.clear();}cx.notify();}).into());
        }
        for (id, key, top10_val) in [
            ("conditional.top-items", "docx.conditional-quick.top-10-items", (false, false)),
            ("conditional.top-percent", "docx.conditional-quick.top-10-percent", (false, true)),
            ("conditional.bottom-items", "docx.conditional-quick.bottom-10-items", (true, false)),
            ("conditional.bottom-percent", "docx.conditional-quick.bottom-10-percent", (true, true)),
        ] {
            choices.push(MenuItem::new(id, crate::shell::i18n::text(key)).checked(p.top10 == Some(top10_val)).on(move |this, window, cx| {
                if let Some(p) = this.wb_mut().conditional_edit.as_mut() {
                    let was_top10 = p.top10.is_some();
                    p.kind = None;
                    p.top10 = Some(top10_val);
                    p.error.clear();
                    if !was_top10 {
                        let formula = p.formula.clone();
                        formula.update(cx, |i, cx| i.set_value("10", window, cx));
                    }
                }
                cx.notify();
            }).into());
        }
        let kind_label = match (p.top10, p.kind) {
            (Some((false, false)), _) => crate::shell::i18n::text("docx.conditional-quick.top-10-items").to_string(),
            (Some((false, true)), _) => crate::shell::i18n::text("docx.conditional-quick.top-10-percent").to_string(),
            (Some((true, false)), _) => crate::shell::i18n::text("docx.conditional-quick.bottom-10-items").to_string(),
            (Some((true, true)), _) => crate::shell::i18n::text("docx.conditional-quick.bottom-10-percent").to_string(),
            (None, None) => crate::shell::i18n::text("_xlsx.formula-is-true-2").to_string(),
            (None, Some(k)) => crate::shell::i18n::format("_xlsx.cell-value-label", &[("label", &OPERATORS[k].1)]),
        };
        let top10 = p.top10;
        let is_bold = p.bold;
        let is_italic = p.italic;
        // 上位/下位 N: the box is the rank, a count (1–1000 items, 1–100 percent) with ▲▼. The rule is made by OK, not on
        // Enter, so a step only changes the box. A value or a formula has none.
        let formula_field = crate::shell::chrome::text_field(&p.formula).full_width();
        let formula_field = match top10 {
            Some((_, percent)) => formula_field.spinner("conditional-top10-rank", crate::shell::chrome::SpinnerSpec::new(1.0, 4).range(1.0, if percent { 100.0 } else { 1000.0 }).integer_only(), cx, |_, _, _, _| {}),
            None => formula_field,
        };
        let body = v_flex().gap_2().px(px(18.)).py(px(8.))
            .p_0().child(div().text_sm().child(SharedString::from(crate::shell::i18n::format("_xlsx.applies-to-range", &[("range", &range)]))))
            .child(crate::shell::chrome::dropdown_row("", mark("kind", crate::shell::chrome::Dropdown::from_entries("conditional-kind",kind_label,choices,true,0,&editor).wide().into_any_element())))
            .child(mark("range", super::range_field::local_range_field(&p.range,"conditional_edit-p-range",false,cx).into_any_element()))
            // The kind above says what the boxes are: rows with no label of their own.
            .child(crate::shell::chrome::control_row(SharedString::default(), mark("formula", formula_field.into_any_element())))
            .when(top10.is_none() && p.kind.is_some_and(|k|k>=6), |d| d.child(crate::shell::chrome::control_row(SharedString::default(), mark("formula2",crate::shell::chrome::text_field(&p.formula2).full_width().into_any_element()))))
            .when_some(top10, |d, (bottom, percent)| {
                d.child(h_flex().gap_1()
                    .child(mark("top10-bottom", crate::shell::chrome::action_button("conditional-top10-bottom").small().label(if bottom { crate::shell::i18n::text("_xlsx.cf-bottom") } else { crate::shell::i18n::text("_xlsx.cf-top") }).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.wb_mut().conditional_edit.as_mut()
                            && let Some((b, pct)) = p.top10.as_mut()
                        {
                            *b = !*b;
                            let _ = pct;
                        }
                        cx.notify();
                    })).into_any_element()))
                    .child(mark("top10-percent", crate::shell::chrome::action_button("conditional-top10-percent").small().label(if percent { crate::shell::i18n::text("_xlsx.cf-percent") } else { crate::shell::i18n::text("_xlsx.cf-items") }).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.wb_mut().conditional_edit.as_mut()
                            && let Some((_, pct)) = p.top10.as_mut()
                        {
                            *pct = !*pct;
                        }
                        cx.notify();
                    })).into_any_element()))
                )
            })
            .child({
                let presets=[("xlsx.cf.preset-red","FFC7CE","9C0006"),("xlsx.cf.preset-yellow","FFEB9C","9C6500"),("xlsx.cf.preset-green","C6EFCE","006100"),("xlsx.cf.preset-red-text","","9C0006")];
                let selected=presets.iter().position(|(_,fill,color)|p.fill.read(cx).value().as_ref()==*fill&&p.text_color.read(cx).value().as_ref()==*color).unwrap_or(0);
                let choices=presets.into_iter().map(|(label,fill,color)|{
                    let bg=u32::from_str_radix(fill,16).unwrap_or(0xffffff);let fg=u32::from_str_radix(color,16).unwrap_or(0);
                    crate::shell::chrome::preview_dropdown::PreviewChoice{label:crate::shell::i18n::text(label),content:std::rc::Rc::new(move||div().px_2().w_full().bg(crate::shell::palette::rgb(bg)).text_color(crate::shell::palette::rgb(fg)).child("123,456").into_any_element()),choose:std::rc::Rc::new(move|e,w,cx|e.apply_conditional_preset(fill,color,w,cx))}
                }).collect();crate::shell::chrome::preview_dropdown::preview_dropdown("conditional-style-preview",choices,selected,cx)
            })
            .child(crate::shell::chrome::color_row(crate::shell::i18n::text("xlsx.cf.fill-color"), mark("fill", crate::shell::chrome::panel_color_field("conditional-fill",&p.fill,cx))))
            .child(crate::shell::chrome::color_row(crate::shell::i18n::text("xlsx.cf.text-color"), mark("text-color", crate::shell::chrome::panel_color_field("panel-color-xlsx-conditional-edit-1",&p.text_color,cx))))
            .child(mark("style", crate::shell::chrome::toolbar_row(crate::shell::i18n::text("_shell.style"), [
                crate::shell::chrome::ToolbarItem::icon("conditional-bold", "format_bold").on(is_bold).tooltip(crate::shell::i18n::text("_shell.bold"))
                    .on_click(cx.listener(|this, _, _, cx| { if let Some(p) = this.wb_mut().conditional_edit.as_mut() { p.bold = !p.bold; } cx.notify(); })),
                crate::shell::chrome::ToolbarItem::icon("conditional-italic", "format_italic").on(is_italic).tooltip(crate::shell::i18n::text("_shell.italic-i"))
                    .on_click(cx.listener(|this, _, _, cx| { if let Some(p) = this.wb_mut().conditional_edit.as_mut() { p.italic = !p.italic; } cx.notify(); })),
            ]).into_any_element()))
            .child(crate::shell::chrome::checkbox_row("", [mark("stop", crate::shell::chrome::checkbox_button("conditional-stop", crate::shell::i18n::text("xlsx.cf.stop-if-true"), p.stop, false, cx.listener(|this, _, _, cx| {
                if let Some(p) = this.wb_mut().conditional_edit.as_mut() { p.stop = !p.stop; }
                cx.notify();
            })).into_any_element())]))
            .child(div().text_sm().child(SharedString::from(p.error.clone())))
;
        let footer=crate::shell::chrome::action_bar()
            .action(mark_action("apply", crate::shell::chrome::ActionDefinition::new("conditional-apply", "", crate::shell::chrome::ActionButtonKind::Primary).label("OK").on_click(cx.listener(|e,_,_,cx|e.apply_conditional(cx)))))
            .action(crate::shell::chrome::dialog_cancel_definition(cx))
            .when(p.editing.is_some(),|bar|bar.action(mark_action("duplicate-apply", crate::shell::chrome::ActionDefinition::new("conditional-copy-add", "", crate::shell::chrome::ActionButtonKind::Normal).label(crate::shell::i18n::text("_xlsx.add-as-copy")).on_click(cx.listener(|e,_,_,cx|e.apply_conditional_as_copy(cx))))));
        Some(SidebarPanel::with_footer(crate::shell::i18n::text("xlsx.cf.edit-title"),body.into_any_element(),footer))
    }
}

fn parse_ranges(text: &str) -> Option<Vec<CellRange>> {
    let ranges: Option<Vec<_>> = text.split_whitespace().map(|word| {
        let mut ends = word.split(':');
        let a = ibis_calc::formula::parser::parse_cell(ends.next()?)?;
        let b = match ends.next() { Some(s) => ibis_calc::formula::parser::parse_cell(s)?, None => a.clone() };
        if ends.next().is_some() || a.row > b.row || a.column > b.column || b.row >= 1_048_576 || b.column >= 16_384 { return None; }
        Some(CellRange { first_row: a.row, first_column: a.column, last_row: b.row, last_column: b.column })
    }).collect();
    ranges.filter(|r| !r.is_empty())
}
