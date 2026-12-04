// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ツール > オートコレクトのオプション… (XLSX-OPTIONS-005): the workbook's side of the AutoCorrect that
//! `shell::autocorrect` holds (the settings, the corrections and the panel).

use gpui_kit::*;

use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
#[cfg(feature = "scenarios")]
// Used by the scenarios only, which Windows does not build: unused there.
#[allow(unused_imports)]
pub use crate::shell::autocorrect::AutoCorrect;
pub use crate::shell::autocorrect::{AutoCorrectPanel, correct_typed};
use crate::shell::autocorrect::{PanelAccess, render_panel, set_settings};
use crate::ext::*;

#[ibis_office_macros::editor_ext(Autocorrect)]
impl BaseEditor {
    pub fn open_autocorrect_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let panel = AutoCorrectPanel::new(window, cx);
        let state = self.wb_mut();
        state.close_settings();
        state.panels.autocorrect = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    pub(crate) fn apply_autocorrect_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.autocorrect.take() {
            set_settings(p.working);
        }
        cx.notify();
    }

    pub fn autocorrect_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.sheet_state()?.panels.autocorrect.as_ref()?;
        render_panel(self, Self::autocorrect_access(), cx)
    }

    /// The autocorrect list as it is behind the form of an entry (K0134 P-27).
    pub(crate) fn autocorrect_list_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.sheet_state()?.panels.autocorrect.as_ref()?;
        crate::shell::autocorrect::render_list_panel(self, Self::autocorrect_access(), cx)
    }

    fn autocorrect_access() -> PanelAccess {
        PanelAccess { get: |e| e.wb_mut().panels.autocorrect.as_mut(), apply: |e, cx| e.apply_autocorrect_panel(cx) }
    }
}
