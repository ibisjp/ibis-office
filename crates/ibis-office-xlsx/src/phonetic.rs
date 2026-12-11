// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ふりがな（ルビ）の編集と表示設定 (`XLSX-CELL-006`).
//!
//! セルのふりがな文字列を設定・編集するパネル (`PhoneticPanel`)、
//! およびふりがなの表示/非表示トグル (`toggle_show_phonetic`).

use gpui_kit::component::input::InputState;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ibis_doc_model::{Command, SheetCommand};

use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::ext::*;

pub struct PhoneticPanel {
    pub input: Entity<InputState>,
    pub(crate) target_cell: (u32, u32),
    pub(crate) cell_name: String,
}

#[ibis_office_macros::editor_ext(Phonetic)]
impl BaseEditor {
    /// ふりがな編集パネルを開く.
    pub fn open_phonetic_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some((col, row)) = self.current_cell() else { return };
        let slide_id = self.current_slide;
        let s = self.presentation().slide(slide_id);
        let sheet = s.and_then(ibis_doc_model::sheet_calc::sheet_of_slide);
        let existing = sheet
            .and_then(|sh| sh.cell(row, col))
            .and_then(|c| c.phonetic.as_deref())
            .unwrap_or("")
            .to_string();

        let state = cx.new(|cx| InputState::new(window, cx));
        state.update(cx, |i, cx| i.set_value(existing, window, cx));

        let cell_name = ibis_doc_model::cell_name(col, row);
        let panel = PhoneticPanel {
            input: state,
            target_cell: (row, col),
            cell_name,
        };

        self.begin_sheet_settings();
        let wb = self.wb_mut();
        wb.panels.phonetic = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    /// ふりがなを適用.
    pub fn apply_phonetic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.sheet_state().and_then(|s| s.panels.phonetic.as_ref()) else { return };
        let (row, column) = p.target_cell;
        let value = p.input.read(cx).value().trim().to_string();
        let phonetic = if value.is_empty() { None } else { Some(value) };
        let slide = self.current_slide;

        let cmd = SheetCommand::SetCellPhonetic {
            sheet: slide,
            row,
            column,
            phonetic,
        };
        let _ = self.document.execute(vec![Command::Sheet(cmd)]);
        self.fit_phonetic_rows(&[row], cx);
        self.wb_mut().panels.phonetic = None;
        self.close_dialog(window, cx);
    }

    /// The rows `rows` fitted again after furigana was set, taken off or shown or hidden, in the undo step of that change: a row gets or gives
    /// back its line for furigana (Excel's 行の高さの自動調整 does it on its own; a row whose height was set by hand is left, #307).
    pub(crate) fn fit_phonetic_rows(&mut self, rows: &[u32], cx: &mut Context<Self>) {
        let ts = cx.text_system().clone();
        let mut fit = Vec::new();
        let slide = self.current_slide;
        for &row in rows {
            let fixed = self.presentation().slide(slide).and_then(ibis_doc_model::sheet_calc::sheet_of_slide).is_none_or(|s| s.custom_rows.contains(&row));
            if !fixed {
                fit.extend(self.fit_rows_commands_for(slide, row, row, &ts));
            }
        }
        if !fit.is_empty()
            && let Err(err) = self.document.amend_last(fit)
        {
            log::warn!("fitting the rows of furigana rejected: {err}");
        }
    }

    /// ふりがなを解除.
    pub(crate) fn clear_phonetic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.sheet_state().and_then(|s| s.panels.phonetic.as_ref()) else { return };
        let (row, column) = p.target_cell;
        let slide = self.current_slide;

        let cmd = SheetCommand::SetCellPhonetic {
            sheet: slide,
            row,
            column,
            phonetic: None,
        };
        let _ = self.document.execute(vec![Command::Sheet(cmd)]);
        self.fit_phonetic_rows(&[row], cx);
        self.wb_mut().panels.phonetic = None;
        self.close_dialog(window, cx);
    }

    /// ふりがなの表示/非表示トグル.
    pub(crate) fn toggle_show_phonetic(&mut self, cx: &mut Context<Self>) {
        let slide_id = self.current_slide;
        let current_show = self
            .presentation()
            .slide(slide_id)
            .and_then(ibis_doc_model::sheet_calc::sheet_of_slide)
            .map(|s| s.show_phonetic)
            .unwrap_or(false);

        let cmd = SheetCommand::SetShowPhonetic {
            sheet: slide_id,
            show: !current_show,
        };
        let _ = self.document.execute(vec![Command::Sheet(cmd)]);
        let rows: Vec<u32> = self.presentation().slide(slide_id).and_then(ibis_doc_model::sheet_calc::sheet_of_slide).map(|s| s.cells.iter().filter(|c| c.phonetic.is_some()).map(|c| c.row).collect::<std::collections::BTreeSet<_>>().into_iter().collect()).unwrap_or_default();
        self.fit_phonetic_rows(&rows, cx);
        cx.notify();
    }

    /// ふりがな編集のサイドバーパネル描画.
    pub fn phonetic_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.sheet_state()?.panels.phonetic.as_ref()?;
        let cell_label = p.cell_name.clone();
        let body = v_flex()
            .gap_2()
            .px(px(18.))
            .py(px(8.))
            .p_0().child(
                div()
                    .text_sm()
                    .child(format!("{}: {}", text("fix.phonetic.cell"), cell_label)),
            )
            .child(crate::shell::chrome::text_field_row(text("fix.phonetic.furigana"), crate::shell::chrome::text_field(&p.input).full_width()))
            ;
        let panel_actions = crate::shell::chrome::action_bar()
                    .action(
                        crate::shell::chrome::ActionDefinition::new("phonetic-apply", "", crate::shell::chrome::ActionButtonKind::Primary)
                            .label(text("_shell.apply"))
                            .on_click(cx.listener(|this, _, window, cx| this.apply_phonetic(window, cx))),
                    )

            .action(crate::shell::chrome::dialog_cancel_definition(cx))
                    .action(
                        crate::shell::chrome::ActionDefinition::new("phonetic-clear", "", crate::shell::chrome::ActionButtonKind::Destructive)
                            .label(text("_shell.delete"))
                            .on_click(cx.listener(|this, _, window, cx| this.clear_phonetic(window, cx))),
                    );
        Some(SidebarPanel::with_footer(text("fix.phonetic.edit-furigana").to_string(), body.into_any_element(), panel_actions))
    }
}
