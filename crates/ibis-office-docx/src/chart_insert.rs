// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 挿入 > グラフ in a document: an inline chart (DrawingML `c:chart` in a `w:drawing`) of a kind
//! the menu offers (the same kinds and sample data as a presentation's, `ibis_formats::NewChartKind`),
//! at the caret, 6 × 3.5 inches as Word makes it. It is drawn as the charts a file has are.
use gpui_kit::*;
use ibis_doc_model::{Chart, ChartType, Fill, Stroke, EmuSize, FlowCommand, FlowPos, FlowRunKind, Shape, ShapeId, ShapeKind, SlideId};
use ibis_formats::NewChartKind;

use crate::shell::chart_panel::{ChartPanel, ChartPreset, chart_with_preset, ChartPanelActions, chart_panel_sidebar};
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// Word's size for a new chart: 6 × 3.5 inches.
const CHART_SIZE: EmuSize = EmuSize::new(5_486_400, 3_200_400);

/// The items of 挿入 > グラフ of a document: every kind as a picture of a chart of fixed data over its name, in a grid
/// (`menu_tiles.rs`; the part the pictures are drawn with is the sheet's, `shell::chart_insert::chart_preview_view`).
pub(crate) fn chart_items() -> Vec<crate::shell::chrome::MenuEntry> {
    // Three tiles to a row, as on the other screens (K0032: `shell::chart_insert::CHART_TILE_COLUMNS`).
    crate::shell::chart_insert::chart_items_with_thumbs(BaseEditor::doc_insert_chart, Some(BaseEditor::doc_chart_kind_thumbnail))
}

#[ibis_office_macros::editor_ext(ChartInsert)]
impl BaseEditor {
    /// 挿入 > グラフ: a chart of `kind` at the caret (the selection replaced), selected.
    pub fn doc_insert_chart(&mut self, kind: NewChartKind, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else { return };
        let Some((_, caret)) = self.text_selection() else { return };
        let Some(flow) = self.flow().cloned() else { return };
        let id = ShapeId(flow.new_shape_id());
        let current = self.presentation().clone();
        let shape = match source.new_doc_chart(&current, caret, id, CHART_SIZE, kind) {
            Ok(shape) => shape,
            Err(err) => {
                log::warn!("Cannot insert chart: {err}");
                self.set_status(err.to_string(), cx);
                return;
            }
        };
        debug_assert!(matches!(shape.kind, ShapeKind::Chart(_)));
        if self.run_flow(vec![FlowCommand::InsertChart { at: caret, shape: Box::new(Shape { floating: None, ..shape }) }], cx) {
            self.set_caret(FlowPos::new(caret.para, caret.offset), false, cx);
            self.set_caret(FlowPos::new(caret.para, caret.offset + 1), true, cx);
        }
    }

    /// The 4:3 picture of the chart `kind` in the 挿入 > グラフ menu: a chart of the kind's fixed data
    /// (`shell::chart_insert::kind_thumbnail`, shared with the other screens, K0032).
    pub(crate) fn doc_chart_kind_thumbnail(&self, kind: NewChartKind, width: f32) -> AnyElement {
        crate::shell::chart_insert::kind_thumbnail(self, "docx", kind, width, || {
            let source = self.source.clone()?;
            let (_, caret) = self.text_selection()?;
            match source.new_doc_chart(self.presentation(), caret, ShapeId(u64::MAX), CHART_SIZE, kind).ok()?.kind {
                ShapeKind::Chart(chart) => Some(*chart),
                _ => None,
            }
        })
    }

    /// The chart selected (as the one selected shape—inline or floating—or as the one position of its paragraph
    /// the selection covers): where it is, its shape id and the chart. None when multiple objects are selected (K0235).
    pub(crate) fn selected_doc_chart(&self) -> Option<(FlowPos, ShapeId, Chart)> {
        if self.doc_state().is_some_and(|s| s.box_edit.is_some()) {
            return None;
        }
        let selected = self.selected_flow_shapes();
        if selected.len() > 1 {
            return None;
        }
        let at = if let [only] = selected.as_slice() {
            *only
        } else {
            let (a, b) = self.ordered_selection()?;
            if a.para != b.para || b.offset != a.offset + 1 {
                return None;
            }
            a
        };
        let p = self.paragraph_of(at.para)?;
        let mut offset = 0;
        for run in &p.runs {
            if offset == at.offset && let FlowRunKind::Shape(shape) = &run.kind && let ShapeKind::Chart(chart) = &shape.kind {
                return Some((at, shape.id, (**chart).clone()));
            }
            offset += run.len();
        }
        None
    }

    /// Whether データの編集… can open the selected chart (K0235): shared check with presentations
    /// (not chartEx, at least one series, and its workbook opens cleanly).
    pub(crate) fn can_edit_doc_chart(&self) -> bool {
        self.selected_doc_chart().is_some_and(|(_, id, chart)| self.can_open_chart_data(SlideId(0), id, &chart))
    }

    /// グラフの種類の変更: the selected chart made `preset` (one step of undo).
    pub(crate) fn set_doc_chart_type(&mut self, preset: ChartPreset, cx: &mut Context<Self>) {
        let Some((at, _, old)) = self.selected_doc_chart().filter(|(_, _, c)| c.ex.is_none()) else { return };
        match chart_with_preset(old.clone(), preset) {
            Ok(mut chart) => {
                // What the file reads back as: a bar's or area's fill is a line's colour, and back.
                let line = |c: &Chart| c.groups.first().is_some_and(|g| matches!(g.kind, ChartType::Line));
                match (line(&old), line(&chart)) {
                    (false, true) => {
                        for series in chart.groups.iter_mut().flat_map(|g| g.series.iter_mut()) {
                            if let Fill::Solid(color) = series.fill {
                                series.stroke = Some(Stroke::solid(color, 28_575));
                            }
                            series.fill = Fill::None;
                        }
                    }
                    (true, false) => {
                        for series in chart.groups.iter_mut().flat_map(|g| g.series.iter_mut()) {
                            if let Some(stroke) = series.stroke.take() {
                                series.fill = Fill::Solid(stroke.color);
                            }
                        }
                    }
                    _ => {}
                }
                self.run_flow(vec![FlowCommand::SetChart { at, chart: Box::new(chart) }], cx);
            }
            Err(key) => self.set_status(crate::shell::i18n::text(key).to_string(), cx),
        }
    }

    /// The 書式 menu's グラフの種類 for the selected chart.
    pub(crate) fn doc_chart_type_entry(&self) -> crate::shell::chrome::MenuEntry {
        use crate::shell::chrome::{MenuItem, Submenu};
        let label = crate::shell::i18n::text("pptx.chrome.change-chart-type");
        let Some((_, _, chart)) = self.selected_doc_chart().filter(|(_, _, c)| c.ex.is_none()) else {
            return MenuItem::new("docx.chart.type-none", label).icon("bar_chart").disabled(true).into();
        };
        let items = crate::shell::chart_panel::chart_type_items_for(Some(&chart), Self::set_doc_chart_type);
        Submenu::new("docx.chart.type", "bar_chart", label, items).into()
    }

    /// データの編集: the panel for the selected chart.
    pub fn open_doc_chart_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        if !self.can_edit_doc_chart() {
            return;
        }
        let Some((at, id, chart)) = self.selected_doc_chart() else { return };
        let mut panel = ChartPanel::new(&chart, (SlideId(0), id), window, cx);
        if let Some(s) = self.doc_state_mut() {
            s.helper.chart_data = None;
        }
        // The data is the workbook's: its grid (the spreadsheet screen's editor, grid only) is shown in the panel.
        panel.grid = self.chart_data_grid(SlideId(0), id, window, cx);
        let data_window = self.doc_state_mut().and_then(|s| s.helper.chart_data.take());
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = super::help_panels::HelpPanels::default();
            s.helper.chart = Some((panel, at));
            s.helper.chart_data = data_window;
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// 適用: the chart as typed in the panel, in one step of undo.
    pub(crate) fn apply_doc_chart_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((panel, at)) = self.doc_state().and_then(|s| s.helper.chart.as_ref()) else { return };
        let at = *at;
        let Some((_, _, chart)) = self.selected_doc_chart().filter(|(a, ..)| *a == at) else { return };
        match panel.apply_to(chart.clone(), cx) {
            Ok(new) => {
                if new != chart {
                    self.run_flow(vec![FlowCommand::SetChart { at, chart: Box::new(new) }], cx);
                }
                cx.notify();
            }
            Err(error) => {
                if let Some((p, _)) = self.doc_state_mut().and_then(|s| s.helper.chart.as_mut()) {
                    p.set_error(error);
                }
                cx.notify();
            }
        }
    }

    /// The chart with shape id `id` of the document: where it is and the chart.
    fn doc_chart_by_id(&self, id: ShapeId) -> Option<(FlowPos, Chart)> {
        // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
        fn find(blocks: &[ibis_doc_model::Block], id: ShapeId) -> Option<(FlowPos, Chart)> {
            for block in blocks {
                match block {
                    ibis_doc_model::Block::Paragraph(p) => {
                        let mut at = 0;
                        for run in &p.runs {
                            if let FlowRunKind::Shape(shape) = &run.kind && shape.id == id && let ShapeKind::Chart(chart) = &shape.kind {
                                return Some((FlowPos::new(p.id, at), (**chart).clone()));
                            }
                            at += run.len();
                        }
                    }
                    ibis_doc_model::Block::Table(t) => {
                        if let Some(found) = t.rows.iter().flat_map(|r| &r.cells).find_map(|c| find(&c.blocks, id)) {
                            return Some(found);
                        }
                    }
                }
            }
            None
        }
        find(&self.flow()?.body, id)
    }

    /// The data grid of chart `shape` changed (`book` its workbook's model, `data` the workbook as saved and the
    /// ranges): the chart made anew from it, in one step of undo, and the workbook kept for saving.
    pub(crate) fn apply_doc_chart_data(&mut self, shape: ShapeId, book: &ibis_doc_model::Presentation, data: ibis_formats::ChartData, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else { return };
        let Some((at, chart)) = self.doc_chart_by_id(shape) else { return };
        let target = ibis_formats::chart_from_data(&chart, book, &data.series);
        source.set_chart_data(shape, target.clone(), data);
        if target != chart {
            self.run_flow(vec![FlowCommand::SetChart { at, chart: Box::new(target) }], cx);
        }
    }

    pub fn doc_chart_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let (p, _) = self.doc_state()?.helper.chart.as_ref()?;
        let actions = ChartPanelActions {
            reversed: |e, cx| {
                if let Some((p, _)) = e.doc_state_mut().and_then(|s| s.helper.chart.as_mut()) {
                    p.toggle_reversed();
                    cx.notify();
                }
            },
            log: |e, cx| {
                if let Some((p, _)) = e.doc_state_mut().and_then(|s| s.helper.chart.as_mut()) {
                    p.toggle_log_scale();
                    cx.notify();
                }
            },
            apply: Self::apply_doc_chart_panel,
        };
        Some(chart_panel_sidebar(p, actions, cx))
    }
}
