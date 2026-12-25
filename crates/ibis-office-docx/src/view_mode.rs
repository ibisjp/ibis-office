// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The document's views (表示 > 閲覧モード, 印刷レイアウト, Web レイアウト, アウトライン, 下書き), the way its pages
//! move (縦 / 左右) and the 閲覧・レビュー・編集 modes (DOCX-VIEW-001..008, 021). The view mode and the interaction
//! mode are kept in the document's model (`FlowDocument::view_mode`, `interaction_mode`); what the window shows of
//! them is in the document's state (`State::read_mode`, `State::page_movement_side_to_side`) and in a field of the
//! window (`outline_open`). The window's split into two panes (表示 > 分割, DOCX-VIEW-019) and フォーカス
//! (DOCX-VIEW-006) are here too, their state in the document's (`State::split`…, `State::focus_mode`). The code was
//! in `shell/editor.rs`.

use gpui_kit::*;

use crate::shell::editor::BaseEditor;
use crate::shell::settings::{
    self, WEB_LAYOUT_INNER_PADDING_PT, WEB_LAYOUT_OUTER_PADDING_PX, WebLayoutWidth,
};
use crate::ext::*;

/// Which edge of the continuous Web Layout sheet is being dragged (K0261 R16 / R17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WebResizeSide {
    Left,
    Right,
}

/// Active edge drag resizing the Web Layout page width (K0261 R16–R21).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WebWidthDrag {
    pub(crate) side: WebResizeSide,
    pub(crate) start_x: f32,
    pub(crate) start_width_pt: f32,
    pub(crate) current_width_pt: f32,
    pub(crate) moved: bool,
}

#[ibis_office_macros::editor_ext(ViewMode)]
impl BaseEditor {
    /// Word: ページの左右移動モードかどうか (DOCX-VIEW-008).
    pub(crate) fn is_page_movement_side_to_side(&self) -> bool {
        self.doc_state().is_some_and(|s| s.page_movement_side_to_side)
    }

    /// Word: ページの移動方向（縦／左右）を設定する (DOCX-VIEW-008).
    pub(crate) fn set_page_movement_side_to_side(&mut self, side_to_side: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_page_movement_side_to_side() == side_to_side {
            return;
        }
        let visible = self.visible_page();
        let Some(state) = self.doc_state_mut() else { return };
        state.page_movement_side_to_side = side_to_side;
        state.split_scroll.set_offset(Point::default());
        self.workspace_scroll.set_offset(Point::default());
        self.sync_hide_white_space();
        self.scroll_to_page(visible, cx);
        cx.notify();
        window.refresh();
    }

    /// Word: ページの移動方向（縦／左右）を切り替える (DOCX-VIEW-008).
    #[allow(dead_code)]
    pub(crate) fn toggle_page_movement_side_to_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.is_page_movement_side_to_side();
        self.set_page_movement_side_to_side(next, window, cx);
    }

    /// Word: 文書のビューモードを取得する (DOCX-VIEW-001..005).
    pub(crate) fn document_view_mode(&self) -> ibis_doc_model::DocumentViewMode {
        if let Some(flow) = self.presentation().flow.as_ref() {
            flow.view_mode
        } else if self.is_read_mode() {
            ibis_doc_model::DocumentViewMode::Reading
        } else {
            ibis_doc_model::DocumentViewMode::Print
        }
    }

    /// Word: 文書のビューモードを設定する (DOCX-VIEW-001..005).
    pub(crate) fn set_document_view_mode(&mut self, mode: ibis_doc_model::DocumentViewMode, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_read_mode(mode == ibis_doc_model::DocumentViewMode::Reading);
        if mode == ibis_doc_model::DocumentViewMode::Outline {
            self.outline_open = true;
        }
        if mode != ibis_doc_model::DocumentViewMode::Web
            && let Some(state) = self.doc_state_mut()
        {
            state.web_width_drag = None;
        }
        if self.is_document() {
            self.run_flow(vec![ibis_doc_model::FlowCommand::SetViewMode(mode)], cx);
            self.sync_web_layout_width();
            self.sync_hide_white_space();
            self.relayout_now(cx);
        }
        cx.notify();
        window.refresh();
    }

    /// Available body width in points inside the current workspace viewport for Web Layout (K0261 R5 / R6 / D1).
    pub(crate) fn web_layout_available_text_width_pt(&self) -> f32 {
        let px_per_pt = self.web_layout_px_per_pt();
        let Some(ws) = self.workspace_bounds else {
            return settings::WEB_LAYOUT_MAX_WIDTH_PT;
        };
        let view_w = f32::from(ws.size.width);
        if view_w <= 1.0 {
            return settings::WEB_LAYOUT_MAX_WIDTH_PT;
        }
        let avail_sheet_pt = (view_w - 2.0 * WEB_LAYOUT_OUTER_PADDING_PX).max(80.0) / px_per_pt;
        (avail_sheet_pt - 2.0 * WEB_LAYOUT_INNER_PADDING_PT).max(80.0)
    }

    /// Current pixels-per-point scale used for Web Layout coordinate math (K0261 R7 / D7).
    pub(crate) fn web_layout_px_per_pt(&self) -> f32 {
        let zoom = self.zoom.unwrap_or(1.0);
        crate::shell::editor::zoom_scale(zoom) * ibis_doc_model::EMU_PER_POINT as f32
    }

    /// Current effective Web Layout body width in points (live drag value when dragging, else clamped stored preference, K0261 R5 / R6 / R21).
    pub(crate) fn web_layout_effective_text_width_pt(&self) -> f32 {
        let avail = self.web_layout_available_text_width_pt();
        if let Some(drag) = self.doc_state().and_then(|s| s.web_width_drag) {
            WebLayoutWidth::Custom(drag.current_width_pt).effective_text_width_pt(avail)
        } else {
            settings::web_layout_width().effective_text_width_pt(avail)
        }
    }

    /// Synchronize `resources.web_layout_width_pt` with the current viewport, zoom, and stored/dragged width.
    /// Returns `true` if the effective width changed and pages were expanded.
    pub(crate) fn sync_web_layout_width(&mut self) -> bool {
        if !self.is_document() {
            return false;
        }
        let target = if self.is_web_layout_mode() {
            Some(self.web_layout_effective_text_width_pt())
        } else {
            None
        };
        let changed = match (self.resources.web_layout_width_pt, target) {
            (Some(a), Some(b)) => (a - b).abs() > 0.25,
            (None, None) => false,
            _ => true,
        };
        if !changed {
            return false;
        }
        self.resources.web_layout_width_pt = target;
        let tab = self.active_tab_mut();
        let resources = &tab.resources;
        crate::flow_layout::expand_pages(tab.document.ids(), resources, None);
        if self.presentation().slide(self.current_slide).is_none()
            && let Some(first) = self.presentation().slides.first()
        {
            self.current_slide = first.id;
        }
        true
    }

    /// Apply and persist a Web Layout width preset (`Standard` / `Wide` / `Window`) from the View menu or edge double-click (K0261 R8 / R18 / R20 / D8 / D9).
    pub(crate) fn set_web_layout_width_preset(&mut self, width: WebLayoutWidth, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.web_width_drag = None;
        }
        settings::set_web_layout_width(width);
        if self.is_document() && self.is_web_layout_mode() {
            self.sync_web_layout_width();
            self.relayout_now(cx);
        }
        cx.notify();
        window.refresh();
    }

    /// Start dragging the left or right edge of the continuous Web Layout sheet (K0261 R16 / R17).
    pub(crate) fn begin_web_width_drag(&mut self, side: WebResizeSide, start_x: f32, cx: &mut Context<Self>) {
        if !self.is_web_layout_mode() {
            return;
        }
        let start_width_pt = self.web_layout_effective_text_width_pt();
        if let Some(state) = self.doc_state_mut() {
            state.web_width_drag = Some(WebWidthDrag {
                side,
                start_x,
                start_width_pt,
                current_width_pt: start_width_pt,
                moved: false,
            });
        }
        cx.notify();
    }

    /// Update the live width during an active Web Layout edge drag without writing to the settings file yet (K0261 R17 / R18 / R20 / D7).
    pub(crate) fn update_web_width_drag(&mut self, pointer_x: f32, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.doc_state().and_then(|s| s.web_width_drag) else {
            return false;
        };
        if !self.is_web_layout_mode() {
            if let Some(state) = self.doc_state_mut() {
                state.web_width_drag = None;
            }
            return false;
        }
        let dx = pointer_x - drag.start_x;
        let px_per_pt = self.web_layout_px_per_pt();
        let avail = self.web_layout_available_text_width_pt();
        let next = WebLayoutWidth::drag_width_pt(drag.start_width_pt, dx, drag.side == WebResizeSide::Right, px_per_pt, avail);
        let moved = drag.moved || dx.abs() >= 1.0 || (next - drag.start_width_pt).abs() >= 0.25;
        if let Some(state) = self.doc_state_mut()
            && let Some(active) = state.web_width_drag.as_mut()
        {
            active.current_width_pt = next;
            active.moved = moved;
        }
        if self.sync_web_layout_width() {
            cx.notify();
        }
        true
    }

    /// Finish an active Web Layout edge drag and persist the custom width once to the global settings file (K0261 R20 / R21).
    pub(crate) fn end_web_width_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.doc_state_mut().and_then(|s| s.web_width_drag.take()) else {
            return false;
        };
        if drag.moved {
            settings::set_web_layout_width(WebLayoutWidth::Custom(drag.current_width_pt));
        }
        self.sync_web_layout_width();
        cx.notify();
        true
    }

    /// Currently active Web Layout width preference (for menu checkmarks and tests, K0261 R8 / T28).
    pub(crate) fn current_web_layout_width_setting(&self) -> WebLayoutWidth {
        settings::web_layout_width()
    }

    /// Word: 閲覧モードかどうか (DOCX-VIEW-005).
    pub(crate) fn is_read_mode(&self) -> bool {
        self.doc_state().is_some_and(|s| s.read_mode)
    }

    /// The window is, or is not, in 閲覧モード from now (the model's view mode is the caller's to change).
    fn keep_read_mode(&mut self, read: bool) {
        if let Some(state) = self.doc_state_mut() {
            state.read_mode = read;
        }
    }

    /// Word: 閲覧モードを設定する (DOCX-VIEW-005).
    pub(crate) fn set_read_mode(&mut self, read: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mode = if read { ibis_doc_model::DocumentViewMode::Reading } else { ibis_doc_model::DocumentViewMode::Print };
        self.set_document_view_mode(mode, window, cx);
        if !read && self.flow().is_some_and(|d| d.interaction_mode == ibis_doc_model::DocumentInteractionMode::Viewing) {
            self.run_flow(vec![ibis_doc_model::FlowCommand::SetInteractionMode(ibis_doc_model::DocumentInteractionMode::Editing)], cx);
        }
    }

    /// Word: 閲覧モードを切り替える (DOCX-VIEW-005).
    #[allow(dead_code)]
    pub(crate) fn toggle_read_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.is_read_mode();
        self.set_read_mode(next, window, cx);
    }

    /// Word: 閲覧・レビュー・編集モードを取得する (DOCX-VIEW-021).
    pub(crate) fn interaction_mode(&self) -> ibis_doc_model::DocumentInteractionMode {
        if let Some(doc) = self.flow() {
            if self.is_read_only() || self.is_read_mode() || doc.interaction_mode == ibis_doc_model::DocumentInteractionMode::Viewing || self.is_protection_read_only() {
                ibis_doc_model::DocumentInteractionMode::Viewing
            } else if doc.interaction_mode == ibis_doc_model::DocumentInteractionMode::Reviewing || doc.track_changes {
                ibis_doc_model::DocumentInteractionMode::Reviewing
            } else {
                ibis_doc_model::DocumentInteractionMode::Editing
            }
        } else {
            ibis_doc_model::DocumentInteractionMode::Editing
        }
    }

    /// Word: 編集モードかどうか (DOCX-VIEW-021).
    pub(crate) fn is_editing_mode(&self) -> bool {
        self.interaction_mode() == ibis_doc_model::DocumentInteractionMode::Editing
    }

    /// Word: レビューモードかどうか (DOCX-VIEW-021).
    pub(crate) fn is_reviewing_mode(&self) -> bool {
        self.interaction_mode() == ibis_doc_model::DocumentInteractionMode::Reviewing
    }

    /// Word: 閲覧モードかどうか (DOCX-VIEW-021).
    pub fn is_viewing_mode(&self) -> bool {
        self.interaction_mode() == ibis_doc_model::DocumentInteractionMode::Viewing
    }

    /// Word: 閲覧・レビュー・編集モードを設定する (DOCX-VIEW-021).
    pub(crate) fn set_interaction_mode(&mut self, mode: ibis_doc_model::DocumentInteractionMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.interaction_mode() == mode {
            return;
        }
        if mode == ibis_doc_model::DocumentInteractionMode::Editing && self.is_track_changes_locked() {
            self.status = Some(crate::shell::i18n::text("docx.interaction.locked-warning").into());
            cx.notify();
            return;
        }
        if mode != ibis_doc_model::DocumentInteractionMode::Viewing && self.is_read_mode() {
            self.keep_read_mode(false);
        }
        if self.is_document() {
            self.run_flow(vec![ibis_doc_model::FlowCommand::SetInteractionMode(mode)], cx);
        }
        cx.notify();
        window.refresh();
    }

    /// Word: 印刷レイアウト表示かどうか (DOCX-VIEW-001).
    pub(crate) fn is_print_layout_mode(&self) -> bool {
        self.document_view_mode() == ibis_doc_model::DocumentViewMode::Print
    }

    /// Word: Web レイアウト表示かどうか (DOCX-VIEW-002).
    pub(crate) fn is_web_layout_mode(&self) -> bool {
        self.document_view_mode() == ibis_doc_model::DocumentViewMode::Web
    }

    /// Word: 下書き表示かどうか (DOCX-VIEW-003).
    pub(crate) fn is_draft_mode(&self) -> bool {
        self.document_view_mode() == ibis_doc_model::DocumentViewMode::Draft
    }

    /// Word: アウトライン表示かどうか (DOCX-VIEW-004).
    pub(crate) fn is_outline_mode(&self) -> bool {
        self.document_view_mode() == ibis_doc_model::DocumentViewMode::Outline
    }

    /// The view mode the file keeps has changed under the window (an undo, a redo, another window of the same
    /// document): the window's reading mode and outline follow it.
    pub(crate) fn sync_document_view_mode(&mut self) {
        if self.is_document() {
            if let Some(view_mode) = self.flow().map(|f| f.view_mode) {
                self.keep_read_mode(view_mode == ibis_doc_model::DocumentViewMode::Reading);
                if view_mode == ibis_doc_model::DocumentViewMode::Outline && !self.outline_open {
                    self.outline_open = true;
                }
            }
        }
    }

    /// Word: ウィンドウの分割状態 (DOCX-VIEW-019).
    pub(crate) fn is_document_split(&self) -> bool {
        self.doc_split().is_some()
    }

    /// The split's ratio: the part of the workspace's height the top pane takes (DOCX-VIEW-019).
    pub(crate) fn doc_split(&self) -> Option<f32> {
        self.doc_state().and_then(|s| s.split)
    }

    /// The top pane was the one pressed last (DOCX-VIEW-019).
    pub(crate) fn doc_split_active(&self) -> bool {
        self.doc_state().is_some_and(|s| s.split_active)
    }

    pub(crate) fn set_doc_split_active(&mut self, top: bool) {
        if let Some(state) = self.doc_state_mut() {
            state.split_active = top;
        }
    }

    /// The scrolling of the pane the keys and the wheel move: the top pane's while the window is split and that pane
    /// was the one pressed last, the workspace's otherwise. (The handle is shared, so the copy scrolls the pane.)
    pub(crate) fn doc_pane_scroll(&self) -> ScrollHandle {
        match self.doc_state() {
            Some(state) if state.split_active && state.split.is_some() => state.split_scroll.clone(),
            _ => self.workspace_scroll.clone(),
        }
    }

    /// Word: ウィンドウの分割を切り替える (表示 > ウィンドウ > 分割 / 分割の解除, ⌥⌘S, DOCX-VIEW-019).
    pub(crate) fn toggle_document_split(&mut self, cx: &mut Context<Self>) {
        let offset = self.workspace_scroll.offset();
        if let Some(state) = self.doc_state_mut() {
            if state.split.is_some() {
                state.split = None;
                state.split_dragging = false;
                state.split_active = false;
            } else {
                state.split = Some(0.5);
                state.split_scroll.set_offset(offset);
                state.split_active = false;
            }
        }
        cx.notify();
    }

    /// Word: ウィンドウの分割比率を設定する (DOCX-VIEW-019).
    pub(crate) fn set_document_split(&mut self, split: Option<f32>, cx: &mut Context<Self>) {
        let offset = self.workspace_scroll.offset();
        if let Some(state) = self.doc_state_mut() {
            state.split = split;
            if split.is_some() {
                state.split_scroll.set_offset(offset);
            } else {
                state.split_dragging = false;
                state.split_active = false;
            }
        }
        cx.notify();
    }

    /// Word: フォーカス表示モードかどうか (DOCX-VIEW-006).
    pub(crate) fn is_focus_mode(&self) -> bool {
        self.doc_state().is_some_and(|s| s.focus_mode)
    }

    /// Word: フォーカス表示モードを設定する (DOCX-VIEW-006).
    pub(crate) fn set_focus_mode(&mut self, focus: bool, _window: &mut Window, cx: &mut Context<Self>) {
        if self.is_focus_mode() == focus {
            return;
        }
        if let Some(state) = self.doc_state_mut() {
            state.focus_mode = focus;
        }
        cx.notify();
    }

    /// Word: フォーカス表示モードを切り替える (DOCX-VIEW-006).
    pub(crate) fn toggle_focus_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.is_focus_mode();
        self.set_focus_mode(next, window, cx);
    }
}
