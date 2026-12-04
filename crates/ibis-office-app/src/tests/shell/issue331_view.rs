// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #331 follow-up (2026-12-02): a change of the view only is not an undo step on any screen; whether it makes the file unsaved follows each application (document and slide: never; sheet: the grid lines, headings, formulas, zeros and
//! ruler do, zoom and the view modes do not, T2) (Word, Excel and PowerPoint measured: `scripts/corpus/k0331_office_view_recommend_win.ps1`). One rule: `ibis_doc_model::Command::is_view_only`
//! (applied in `Document::execute`). An edit afterwards still makes the file unsaved.

use crate::docx::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue331_view_t1_the_view_of_a_document_is_not_a_change", t1_docx),
        ("shell::issue331_view_t2_the_view_of_a_sheet_is_not_a_change", t2_xlsx),
        ("shell::issue331_view_t3_the_zoom_of_a_slide_is_not_a_change", t3_pptx),
        ("shell::issue331_view_t4_what_is_view_only_is_one_list", t4_rule),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn state(s: &mut Scenario) -> (bool, bool) {
    s.with(|e, _| (e.is_dirty(), e.document.can_undo()))
}

fn t1_docx() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    assert_eq!(state(&mut s), (false, false), "setup");
    for id in ["docx.view.read-mode", "docx.view.read-mode", "docx.interaction.viewing", "docx.interaction.editing", "view.zoom-200"] {
        s.menu(id);
        s.settle();
        let (im, tc) = s.with(|e, _| e.flow().map(|f| (format!("{:?}", f.interaction_mode), f.track_changes)).unwrap());
        assert_eq!(state(&mut s), (false, false), "{id}: a change of the view is not a change of the file (model: {im} tracking {tc})");
    }
}

/// T2: a sheet follows Excel (measured from a saved file, `tasks/scratch/k0331-view/view2.tsv`): zoom, page layout and page break preview leave the file saved; the grid lines, headings, formulas,
/// zeros and ruler make it unsaved; none of them is an undo step. Choosing a cell is not a change (Excel: Saved stays True; decided: a selection alone would nag, so it is left out).
fn t2_xlsx() {
    let mut s = Scenario::open("test/editing/active-tab-excel-style.xlsx");
    s.size(1200., 900.);
    assert_eq!(state(&mut s), (false, false), "setup");
    for id in ["view.zoom-200", "xlsx.page-break-preview", "xlsx.page-layout", "xlsx.normal-view"] {
        s.menu(id);
        s.settle();
        assert_eq!(state(&mut s), (false, false), "{id}: Excel leaves the file saved");
    }
    for id in ["xlsx.gridlines", "xlsx.headings", "xlsx.show-formulas", "xlsx.show-zeros"] {
        s.update(|e, _, _| e.document.mark_clean());
        assert_eq!(state(&mut s), (false, false), "{id}: clean before");
        s.menu(id);
        s.settle();
        assert_eq!(state(&mut s), (true, false), "{id}: Excel counts it as a change, and it is not an undo step");
    }
    s.update(|e, _, _| e.document.mark_clean());
    assert_eq!(state(&mut s), (false, false), "saving makes it clean again");
}

fn t3_pptx() {
    let mut s = Scenario::open("test/editing/pptx-menu-states.pptx");
    s.size(1200., 900.);
    assert_eq!(state(&mut s), (false, false), "setup");
    s.menu("view.zoom-200");
    s.settle();
    assert_eq!(state(&mut s), (false, false), "zoom is not a change of the file");
}

/// T4: the commands that only change the view are the one list `Command::is_view_only`; the three screens' read-only gates (a sheet's `run_sheet`, a document's `run_flow`) use it.
fn t4_rule() {
    use ibis_doc_model::{Command, FlowCommand, SheetCommand};
    use ibis_doc_model::flow::{DocumentInteractionMode, DocumentViewMode};
    assert!(Command::Flow(FlowCommand::SetViewMode(DocumentViewMode::Reading)).is_view_only());
    assert!(Command::Flow(FlowCommand::SetInteractionMode(DocumentInteractionMode::Viewing)).is_view_only());
    assert!(!Command::Flow(FlowCommand::SetInteractionMode(DocumentInteractionMode::Reviewing)).is_view_only(), "reviewing turns tracked changes on: the file's");
    let sheet = ibis_doc_model::SlideId(1);
    use ibis_doc_model::ViewChange::{Edit, Silent, Unsaved};
    // The table: what each view command does to the file, per format.
    for (command, want) in [
        (Command::Flow(FlowCommand::SetViewMode(DocumentViewMode::Reading)), Silent),
        (Command::Sheet(SheetCommand::SetZoom { sheet, zoom: Some(150) }), Silent),
        (Command::Sheet(SheetCommand::SetPageLayout { sheet, shown: true }), Silent),
        (Command::Sheet(SheetCommand::SetPageBreakPreview { sheet, shown: true }), Silent),
        (Command::Sheet(SheetCommand::SetGridLines { sheet, shown: false }), Unsaved),
        (Command::Sheet(SheetCommand::SetHeadings { sheet, shown: false }), Unsaved),
        (Command::Sheet(SheetCommand::SetShowRuler { sheet, shown: false }), Unsaved),
        (Command::Sheet(SheetCommand::SetShowFormulas { sheet, shown: true }), Unsaved),
        (Command::Sheet(SheetCommand::SetShowZeros { sheet, shown: false }), Unsaved),
        (Command::Sheet(SheetCommand::SetTabColor { sheet, color: None }), Edit),
    ] {
        assert_eq!(command.view_change(), want, "{command:?}");
    }
}
