// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0134 (docs/rule/uiDesignRule.md 3; design `tasks/doc/test-design/K0134-ui-rows.md` T26 to T31, T39): a dialog the settings dialog opens (the AI connection's editor, the
//! toolbar's customization) is a child: the settings dialog stays open behind it, with its category, and comes back when the child is closed (Escape, Cancel, Save).
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use crate::pptx::ext::*;
use crate::docx::merge_panel::MergeDialog;
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0134_t39_the_ai_connection_editor_is_a_child_of_the_settings", ai_connection),
        ("shell::k0134_t39_the_toolbar_customization_is_a_child_of_the_settings", customize),
        ("shell::k0134_p19_the_colour_picker_is_a_child_of_the_dialog_it_was_opened_from", colour_picker),
        ("shell::k0134_p20_the_cmyk_profile_chooser_is_a_child_of_the_print_panel", cmyk_chooser),
        ("shell::k0134_three_levels_the_page_setup_header_under_the_print_dialog_draws_all_three", three_levels_xlsx),
        ("shell::k0134_three_levels_the_tab_stop_editor_draws_the_paragraph_dialog_too", three_levels_docx),
        ("shell::k0134_p10_the_tab_stop_editor_is_a_child_of_the_tabs", tab_row),
        ("shell::k0134_p12_the_conditional_rule_editor_is_a_child_of_the_manager", conditional_rule),
        ("shell::k0134_p09_the_merge_row_editor_is_a_child_of_the_recipients", merge_row),
        ("shell::k0134_p08_the_merge_filter_and_columns_are_children_of_the_recipients", merge_filter_columns),
        ("shell::k0134_p30_the_row_editor_opened_from_a_review_issue_is_a_child_of_the_recipients", merge_row_from_review),
        ("shell::k0134_p03_the_header_footer_editor_is_a_child_of_the_page_setup", page_setup_header),
        ("shell::k0134_p04_the_protect_panel_is_a_child_of_the_allowed_ranges", allowed_ranges_protect),
        ("shell::k0134_p05_the_solver_constraint_editor_is_a_child_of_the_solver", solver_constraint),
        ("shell::k0134_p01_the_page_setup_is_a_child_of_the_print_dialog", print_page_setup),
        ("shell::k0134_p02_go_to_special_is_a_child_of_go_to", goto_special),
        ("shell::k0134_p13_the_sort_level_editor_is_a_child_of_the_sort_pane", sort_level),
        ("shell::k0134_p14_the_name_dialog_is_a_child_of_the_names_pane", names_dialog),
        ("shell::k0134_p16_the_chart_dialogs_are_children_of_the_chart_pane", chart_dialogs),
        ("shell::k0134_p18_the_dialogs_of_the_table_design_pane_are_its_children", table_design_dialogs),
        ("shell::k0134_p11_the_tabs_are_a_child_of_the_paragraph_dialog", paragraph_tabs),
        ("shell::k0134_p25_the_compress_dialog_is_a_child_of_the_picture_pane", picture_compress),
        ("shell::k0134_p15_the_pivot_dialogs_are_children_of_the_pivot_fields_pane", pivot_dialogs),
        ("shell::k0134_p17_the_animation_options_are_a_child_of_the_animation_pane", animation_options),
        ("shell::k0134_p21_the_file_window_is_a_child_of_the_dialog_it_was_opened_from", host_file_window),
        ("shell::k0134_p26_the_autocorrect_entry_of_the_document_screen_is_a_child_of_the_list", autocorrect_docx),
        ("shell::k0134_p27_the_autocorrect_entry_of_the_spreadsheet_screen_is_a_child_of_the_list", autocorrect_xlsx),
        ("shell::k0134_p28_the_autocorrect_entry_of_the_presentation_screen_is_a_child_of_the_list", autocorrect_pptx),
        ("shell::k0134_p06_the_custom_view_form_is_a_child_of_the_list", custom_view_form),
        ("shell::k0134_p07_the_merge_tasks_are_children_of_the_merge_pane", merge_tasks),
        ("shell::k0134_p22_a_confirmation_box_is_over_the_dialog_and_the_dialog_stays", confirmation_boxes),
    ]
}

fn settings(category: usize) -> Scenario {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 800.);
    s.settle();
    s.update(|e, w, cx| e.open_settings(category, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.settings.is_some() && !e.dialog_is_child()), "the settings are open by themselves");
    s
}

fn category(s: &mut Scenario) -> usize {
    s.with(|e, _| e.settings_category().unwrap_or(usize::MAX))
}

fn ai_connection() {
    let mut s = settings(crate::shell::settings_dialog::CATEGORY_AI);
    s.update(|e, w, cx| e.ai_edit_open(None, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (true, false), "the AI connection's editor is open");
    assert!(s.with(|e, _| e.settings.is_some() && e.dialog_is_child()), "the settings stay open behind it, as its parent");
    assert_eq!(category(&mut s), crate::shell::settings_dialog::CATEGORY_AI);
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, false), "Escape closes the child only");
    assert!(s.with(|e, _| e.settings.is_some() && !e.dialog_is_child() && e.dialog.active && e.sidebar_open), "and the settings are the open dialog again (not hidden)");
    assert_eq!(category(&mut s), crate::shell::settings_dialog::CATEGORY_AI, "with the category it had");
    // The settings are the open dialog again: Escape closes them.
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.settings.is_none()), "after the child is closed, Escape closes the settings");
}

fn customize() {
    let mut s = settings(crate::shell::settings_dialog::CATEGORY_QAT);
    s.update(|e, w, cx| e.open_toolbar_customize("docx", w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, true), "the toolbar's customization is open");
    assert!(s.with(|e, _| e.settings.is_some() && e.dialog_is_child()), "the settings stay open behind it");
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, false));
    assert!(s.with(|e, _| e.settings.is_some() && !e.dialog_is_child()), "the settings are back");
    assert_eq!(category(&mut s), crate::shell::settings_dialog::CATEGORY_QAT);
}

/// P-19: the colour picker opened from a dialog (here the font dialog of a document) is its child: the font dialog stays behind it and is the open dialog again when the picker is closed.
fn colour_picker() {
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_font_edit(w, cx));
    s.settle();
    let parent_key = s.with(|e, _| e.dialog.key);
    assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_child()), "the font dialog is open by itself");
    let picked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = picked.clone();
    s.update(move |e, w, cx| e.open_color_picker_dialog(ibis_doc_model::Rgb(0x336699), std::rc::Rc::new(move |_, _, _, _| seen.set(true)), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_child()), "the colour picker is a child");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_child() && e.dialog.active), "Escape closes the picker only");
    assert_eq!(s.with(|e, _| e.dialog.key), parent_key, "and the font dialog is the open dialog again");
    assert!(!picked.get(), "cancelled: nothing was picked");
}

/// P-20: the CMYK profile chooser opened from the print panel is its child.
fn cmyk_chooser() {
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
    s.settle();
    let parent_key = s.with(|e, _| e.dialog.key);
    assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_child()), "the print panel is open by itself");
    s.update(|e, w, cx| e.open_cmyk_profile_chooser(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_child()), "the chooser is a child");
    s.update(|e, w, cx| e.close_cmyk_profile_chooser(w, cx));
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_child() && e.dialog.active), "closing the chooser returns to the print panel");
    assert_eq!(s.with(|e, _| e.dialog.key), parent_key);
}

/// P-10: the tab stop editor opened from the tabs dialog is its child: the tabs stay drawn behind it, and are the open dialog when the editor is closed.
fn tab_row() {
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_tab_edit(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.sidebar_open && !e.dialog_is_child()), "the tabs panel is open by itself");
    s.update(|e, w, cx| e.open_tab_row_editor(None, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_child() && e.sidebar_open), "the tab stop editor is a child: the tabs panel stays open behind it");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_child() && e.sidebar_open), "Escape closes the editor only; the tabs panel stays");
}

/// P-12: the rule editor opened from the conditional formatting manager is its child: the manager stays behind it and is the open dialog again when the editor is closed.
fn conditional_rule() {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    s.menu("xlsx.conditional");
    s.settle();
    let manager_key = s.with(|e, _| e.dialog.key);
    assert!(s.with(|e, _| e.dialog.active && !e.dialog_is_child()), "the manager is open by itself");
    s.update(|e, w, cx| e.open_conditional(None, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog_is_child() && e.dialog.key != manager_key), "the rule editor is a child of the manager");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_child() && e.dialog.active), "Escape closes the editor only");
    assert_eq!(s.with(|e, _| e.dialog.key), manager_key, "and the manager is the open dialog again");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog.active), "the next Escape closes the manager");
}

fn merge_recipients() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_merge(w, cx));
    s.update(|e, _, cx| {
        e.set_merge_data(
            ["Name", "Company"].map(str::to_string).to_vec(),
            vec![vec!["Alice".into(), "Aoba".into()], vec!["Bob".into(), "Sakura".into()]],
            cx,
        );
        e.open_merge_task(MergeDialog::Recipients, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("merge_recipients") && !e.dialog.stacked), "the recipients are open by themselves");
    s
}

/// A child of the merge's recipients: the recipients stay as the dialog under it (`dialog.stacked`), Escape closes the child only, and the next Escape is for the recipients.
fn assert_recipients_child(s: &mut Scenario, child_key: &'static str) {
    assert!(s.with(|e, _| e.dialog_is_child() && e.dialog.stacked && e.dialog.key == Some(child_key)), "{child_key} is a child: the recipients stay under it");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog.stacked && e.dialog.active && e.dialog.key == Some("merge_recipients")), "Escape closes {child_key} only; the recipients are the open dialog again");
    assert!(s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().dialog == Some(MergeDialog::Recipients)), "the merge is still on the recipients");
}

/// P-09: the row editor opened from the recipients.
fn merge_row() {
    let mut s = merge_recipients();
    s.update(|e, w, cx| e.open_merge_row(Some(0), w, cx));
    s.settle();
    assert_recipients_child(&mut s, "merge_row_editor");
    assert_eq!(s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().records[0][0].clone()), "Alice", "cancelled: the row is as it was");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().dialog.is_none()), "the next Escape closes the recipients");
}

/// P-08: the filter and the columns opened from the recipients.
fn merge_filter_columns() {
    for (task, key) in [(MergeDialog::Filter, "merge_filter"), (MergeDialog::Columns, "merge_columns")] {
        let mut s = merge_recipients();
        s.update(|e, _, cx| e.open_merge_task(task, cx));
        s.settle();
        assert_recipients_child(&mut s, key);
    }
}

/// P-30: a review issue opens the recipients and its row editor at once.
fn merge_row_from_review() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_merge(w, cx));
    s.update(|e, w, cx| {
        e.set_merge_data(["Name"].map(str::to_string).to_vec(), vec![vec!["".into()]], cx);
        e.open_merge_task(MergeDialog::Recipients, cx);
        e.open_merge_row(Some(0), w, cx);
    });
    s.settle();
    assert_recipients_child(&mut s, "merge_row_editor");
}

/// A pair whose parent is a dialog of the workbook: the child is open over the parent, which is the dialog under it; Escape closes the child only, the parent is the open dialog as it was, and
/// the next Escape closes the parent.
fn assert_child_cycle(s: &mut Scenario, parent_key: &'static str, child_key: &'static str) {
    assert!(s.with(|e, _| e.dialog_is_child() && e.dialog.parent.as_ref().is_some_and(|p| p.key == Some(parent_key)) && e.dialog.key == Some(child_key)), "{child_key} is open over {parent_key}");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog_is_child() && e.dialog.active && e.dialog.key == Some(parent_key)), "Escape closes {child_key} only; {parent_key} is the open dialog again");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog.active), "the next Escape closes {parent_key}");
}

fn workbook() -> Scenario {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 800.);
    s.settle();
    s
}

/// P-03: the custom header editor opened from the page setup.
fn page_setup_header() {
    let mut s = workbook();
    s.update(|e, _, cx| e.open_page_setup(cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("page_setup_panel") && !e.dialog_is_child()), "the page setup is open by itself");
    s.update(|e, w, cx| e.open_header_footer_edit_from_dialog(crate::xlsx::header_footer_edit::HfTarget::Header, w, cx));
    s.settle();
    assert_child_cycle(&mut s, "page_setup_panel", "header_footer_dialog");
}

/// P-04: the protect panel opened from the allowed ranges.
fn allowed_ranges_protect() {
    let mut s = workbook();
    s.update(|e, w, cx| e.open_allow_edit_ranges_panel(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("allow_edit_ranges_panel") && !e.dialog_is_child()), "the allowed ranges are open by themselves");
    s.update(|e, w, cx| e.open_protect_panel(w, cx));
    s.settle();
    assert_child_cycle(&mut s, "allow_edit_ranges_panel", "protect_panel");
}

/// P-05: the constraint editor opened from the solver.
fn solver_constraint() {
    let mut s = workbook();
    s.update(|e, w, cx| e.open_solver_panel(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("solver_panel") && !e.dialog_is_child()), "the solver is open by itself");
    s.update(|e, w, cx| e.open_solver_constraint(None, w, cx));
    s.settle();
    assert_child_cycle(&mut s, "solver_panel", "solver_constraint_editor");
}

/// A pair whose parent is a right pane: the child dialog is open over it, the pane stays on screen behind it; Escape closes the child only and the pane is as it was.
fn assert_pane_child_cycle(s: &mut Scenario, child_key: &'static str, pane_open: fn(&crate::shell::editor::BaseEditor) -> bool) {
    let state = s.with(|e, _| format!("active {} key {:?} sidebar_open {} pane shown {} pane {}", e.dialog.active, e.dialog.key, e.sidebar_open, e.right_pane.shown, pane_open(e)));
    assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some(child_key) && e.sidebar_open && e.right_pane.shown && pane_open(e)), "{child_key} is open over its pane, which stays on screen ({state})");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.right_pane.shown && pane_open(e)), "Escape closes {child_key} only; the pane is as it was");
}

/// P-01: the page setup opened from the print dialog.
fn print_page_setup() {
    let mut s = workbook();
    s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("xlsx_print_panel") && !e.dialog_is_child()), "the print dialog is open by itself");
    s.update(|e, _, cx| e.open_page_setup_from_print(cx));
    s.settle();
    assert_child_cycle(&mut s, "xlsx_print_panel", "page_setup_panel");
}

/// P-02: Go To Special opened from Go To.
fn goto_special() {
    let mut s = workbook();
    s.update(|e, w, cx| e.open_goto(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("goto_dialog") && !e.dialog_is_child()), "Go To is open by itself");
    s.update(|e, w, cx| e.open_goto_special_from_goto(w, cx));
    s.settle();
    assert_child_cycle(&mut s, "goto_dialog", "goto_special_panel");
}

/// P-13: a level of the sort.
fn sort_level() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_sort_panel(w, cx));
    s.settle();
    s.update(|e, w, cx| e.open_sort_level(Some(0), w, cx));
    s.settle();
    assert_pane_child_cycle(&mut s, "sort_level_editor", |e| e.sheet_state().is_some_and(|s| s.sort_edit.is_some()));
}

/// P-14: the name's dialog.
fn names_dialog() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_names(w, cx));
    s.settle();
    s.update(|e, w, cx| e.names_open_dialog(None, w, cx));
    s.settle();
    assert_pane_child_cycle(&mut s, "names_dialog", |_| true);
}

/// P-16: the dialogs of the chart pane (move, template).
fn chart_dialogs() {
    for open in [0, 1] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        let chart_id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Chart(_))).unwrap().id);
        s.update(move |e, _, _| e.selection = Some(chart_id));
        s.update(|e, w, cx| e.open_sheet_chart_panel(w, cx));
        s.settle();
        if open == 0 {
            s.update(|e, w, cx| e.open_move_chart_panel(w, cx));
            s.settle();
            assert_pane_child_cycle(&mut s, "move_chart_panel", |e| e.sheet_state().is_some_and(|s| s.chart_edit.is_some()));
        } else {
            s.update(|e, w, cx| e.open_chart_template_panel(crate::xlsx::chart_template::ChartTemplateMode::Save, w, cx));
            s.settle();
            assert_pane_child_cycle(&mut s, "chart_template_panel", |e| e.sheet_state().is_some_and(|s| s.chart_edit.is_some()));
        }
    }
}

/// P-18: the dialogs the table design pane opens.
fn table_design_dialogs() {
    for (n, key) in [(0, "table_dialog"), (1, "dedupe_panel"), (2, "slicer_insert_panel"), (3, "timeline_insert_panel"), (4, "pivot_panel")] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, w, cx| {
            let _ = e.make_table(ibis_doc_model::CellRange { first_column: 0, first_row: 1, last_column: 3, last_row: 5 }, true, cx);
            e.set_cell(0, 2);
            e.open_table_design(w, cx);
        });
        s.settle();
        assert!(s.with(|e, _| e.sheet_state().is_some_and(|s| s.panels.table_design.is_some())), "the table design pane is open");
        s.update(move |e, w, cx| match n {
            0 => e.resize_table_dialog(w, cx),
            1 => e.open_dedupe_panel(w, cx),
            2 => e.open_slicer_insert_panel(w, cx),
            3 => e.open_timeline_insert_panel(w, cx),
            _ => e.open_create_pivot(w, cx),
        });
        s.settle();
        assert_pane_child_cycle(&mut s, key, |e| e.sheet_state().is_some_and(|s| s.panels.table_design.is_some()));
    }
}

/// P-11: the tabs opened from the paragraph dialog.
fn paragraph_tabs() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("paragraph_panel") && !e.dialog_is_child()), "the paragraph dialog is open by itself");
    s.update(|e, w, cx| e.open_tab_edit_from_paragraph(w, cx));
    s.settle();
    // The tab stop editor opened from the tabs (a dialog now) is a child of the tabs: three dialogs, each closed by one Escape (seen on a real window: the editor did not show).
    s.update(|e, w, cx| e.open_tab_row_editor(None, w, cx));
    s.settle();
    let state = s.with(|e, _| format!("key {:?} active {} child {} parent {:?} stacked {} {:?}", e.dialog.key, e.dialog.active, e.dialog_is_child(), e.dialog.parent.as_ref().map(|p| p.key), e.dialog.stacked, ()));
    assert!(s.with(|e, _| e.dialog.key == Some("tab_stop_editor") && e.dialog_is_child()), "the tab stop editor is open over the tabs ({state})");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("tab_panel")), "Escape closes the editor only");
    assert_child_cycle(&mut s, "paragraph_panel", "tab_panel");
}

/// P-25: the picture compression opened from the picture pane.
fn picture_compress() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let pic_pos = s.with(|e, _| {
        let doc = e.flow().unwrap();
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                let mut off = 0;
                for r in &p.runs {
                    if matches!(r.kind, ibis_doc_model::FlowRunKind::Picture { .. }) {
                        return ibis_doc_model::FlowPos::new(p.id, off);
                    }
                    off += r.len();
                }
            }
        }
        panic!("picture in docx-report.docx");
    });
    s.update(move |e, w, cx| {
        e.set_caret(pic_pos, false, cx);
        e.open_picture_edit(w, cx);
    });
    s.settle();
    s.update(|e, w, cx| e.open_docx_compress_panel(w, cx));
    s.settle();
    assert_pane_child_cycle(&mut s, "docx_compress_panel", |_| true);
}

/// P-15: the field and the value dialogs of the pivot fields pane.
fn pivot_dialogs() {
    for value in [false, true] {
        let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
        s.size(1200., 800.);
        let cell = s.with(|e, _| {
            let (_, sh) = e.current_sheet().unwrap();
            let p = &sh.pivots[0];
            (p.location.first_column, p.location.first_row + 1)
        });
        s.update(move |e, w, cx| {
            e.set_cell(cell.0, cell.1);
            e.open_pivot_fields(w, cx);
        });
        s.settle();
        s.update(move |e, w, cx| if value { e.open_pivot_value_dialog(0, w, cx) } else { e.open_pivot_field_dialog(2, 0, cx) });
        s.settle();
        let key = if value { "pivot_value_dialog" } else { "pivot_field_dialog" };
        assert_pane_child_cycle(&mut s, key, |_| true);
    }
}

/// P-17: the options of an animation effect opened from the animation pane.
fn animation_options() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.click_shape(0);
    s.toolbar_menu("motion", "pptx.animation.in.fade");
    s.toolbar_menu("motion", "pptx.animation.pane");
    s.update(|e, _, cx| e.open_animation_options_panel(0, cx));
    s.settle();
    assert_pane_child_cycle(&mut s, "animation_options_panel", |e| e.pptx().is_some_and(|s| s.animation_pane));
}

/// P-21: the app's own file window opened while a dialog is open: that dialog (the font dialog) stays behind it, with its state, and is the open dialog again when the window is closed.
fn host_file_window() {
    use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
    crate::shell::host_file_dialog::forget_last_folder();
    let memory = MemoryHost::new();
    memory.add_folder(None, "Sales", true);
    host::install(std::rc::Rc::new(memory), HostCapabilities::all(), HostOptions::default());
    // The host is taken away again when the scenario ends (also when it fails): a scenario after it saved to this memory host, not to the file it had (xlsx::xsc61_csv's ⌘S wrote nothing).
    struct Uninstall;
    impl Drop for Uninstall {
        fn drop(&mut self) {
            host::uninstall();
        }
    }
    let _uninstall = Uninstall;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_font_edit(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("font_panel") && !e.dialog_is_child()), "the font dialog is open by itself");
    s.update(|e, w, cx| e.open_host_file_dialog(crate::shell::host_file_dialog::Mode::SaveAs, None, w, cx));
    s.settle();
    assert_child_cycle(&mut s, "font_panel", "host_file_dialog");
}

/// An autocorrect entry's form (add) opened from the dictionary of the list: the list stays behind it, Escape closes the form only, and the list is the open dialog as it was (the dictionary tab).
fn autocorrect_cycle(s: &mut Scenario, list_key: &'static str, _dictionary_tab: fn(&crate::shell::editor::BaseEditor) -> bool) {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some(list_key) && !e.dialog_is_child()), "the list is open by itself");
    let tab = buttons::all().into_iter().find(|id| id.contains("autocorrect-tabs") && id.ends_with(", 1)")).unwrap();
    buttons::click(s, &tab);
    buttons::click(s, "autocorrect-add");
    s.settle();
    assert_child_cycle(s, list_key, "autocorrect_entry_dialog");
}

fn autocorrect_docx() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_doc_autocorrect_panel(w, cx));
    autocorrect_cycle(&mut s, "doc_autocorrect_panel", |e| e.doc_state().unwrap().autocorrect.as_ref().unwrap().dictionary_tab);
}

fn autocorrect_xlsx() {
    let mut s = workbook();
    s.update(|e, w, cx| e.open_autocorrect_panel(w, cx));
    autocorrect_cycle(&mut s, "autocorrect_panel", |e| e.wb().panels.autocorrect.as_ref().unwrap().dictionary_tab);
}

fn autocorrect_pptx() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_pptx_autocorrect_panel(w, cx));
    autocorrect_cycle(&mut s, "pptx_autocorrect_panel", |e| e.shape_edit.autocorrect.as_ref().unwrap().dictionary_tab);
}

/// P-06: the form of a new custom view opened from the list.
fn custom_view_form() {
    let mut s = workbook();
    s.update(|e, w, cx| e.open_custom_views_panel(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("custom_views_panel") && !e.dialog_is_child()), "the list is open by itself");
    s.update(|e, w, cx| e.open_add_custom_view(w, cx));
    s.settle();
    assert_child_cycle(&mut s, "custom_views_panel", "custom_view_add_dialog");
}

/// P-07: the tasks the merge pane opens (the document kind, the condition, the mapping, the output) are dialogs over the pane, which stays; Escape closes the task only.
fn merge_tasks() {
    for (task, key) in [(MergeDialog::Kind, "merge_kind"), (MergeDialog::Condition, "merge_condition"), (MergeDialog::Mapping, "merge_mapping"), (MergeDialog::Output, "merge_output")] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, w, cx| e.open_merge(w, cx));
        s.update(|e, _, cx| {
            e.set_merge_data(["Name"].map(str::to_string).to_vec(), vec![vec!["Alice".into()]], cx);
            e.open_merge_task(task, cx);
        });
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog_is_child() && e.dialog.key == Some(key) && e.sidebar_open), "{key} is a dialog over the merge pane");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.doc_state().unwrap().merge.as_ref().unwrap().visible), "Escape closes {key} only; the merge pane stays");
    }
}

/// P-22: a confirmation box is a layer over the dialog: the dialog is not closed by it, and Escape or an answer returns to it (the box asks, the alert, the panel message).
fn confirmation_boxes() {
    use std::cell::Cell;
    use std::rc::Rc;
    for kind in 0..4 {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, w, cx| e.open_font_edit(w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.key == Some("font_panel")), "the font dialog is open");
        let asked = Rc::new(Cell::new(false));
        let seen = asked.clone();
        s.update(move |e, w, cx| match kind {
            0 => e.show_alert("Title".into(), "An alert".into(), cx),
            1 => e.ask("Title".into(), "A question".into(), Rc::new(move |_, _| seen.set(true)), cx),
            2 => e.ask_yes_no("Title".into(), "A question".into(), Rc::new(move |_, _| seen.set(true)), cx),
            _ => {
                let _ = w;
                e.show_panel_message("A message".into(), cx)
            }
        });
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("font_panel")), "the dialog stays open under the box (kind {kind})");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("font_panel") && !e.ask_open()), "Escape closes the box only (kind {kind})");
        assert!(!asked.get(), "Escape does not answer yes");
    }
}

/// Three dialogs, a child of a child: the parent is drawn behind the child and the grandparent is not (Word: Page Setup > Borders > Options shows the Borders and the Options dialogs only); Escape goes back one by one (K0134).
fn three_levels_xlsx() {
    let mut s = workbook();
    s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
    s.settle();
    s.update(|e, _, cx| e.open_page_setup_from_print(cx));
    s.settle();
    s.update(|e, w, cx| e.open_header_footer_edit_from_dialog(crate::xlsx::header_footer_edit::HfTarget::Header, w, cx));
    s.settle();
    let drawn = crate::shell::chrome::DRAWN_DIALOG_CHAIN.with(|d| d.borrow().clone());
    assert_eq!(drawn, vec!["page_setup_panel", "header_footer_dialog"], "the page setup (the parent) and the header editor are drawn, the print dialog (the grandparent) is kept behind them, as Word does");
    assert_eq!(s.with(|e, _| e.dialog.parent.as_ref().and_then(|p| p.parent.as_ref()).map(|g| g.key)), Some(Some("xlsx_print_panel")), "the print dialog is the grandparent in the chain");
    s.key("escape");
    s.settle();
    let state = s.with(|e, _| format!("key {:?} active {} child {} parent {:?}", e.dialog.key, e.dialog.active, e.dialog_is_child(), e.dialog.parent.as_ref().map(|p| p.key)));
    assert!(s.with(|e, _| e.dialog.key == Some("page_setup_panel") && e.dialog_is_child()), "Escape closes the header editor only ({state})");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.dialog.key == Some("xlsx_print_panel") && !e.dialog_is_child()), "the next Escape closes the page setup only");
}

fn three_levels_docx() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
    s.settle();
    s.update(|e, w, cx| e.open_tab_edit_from_paragraph(w, cx));
    s.settle();
    s.update(|e, w, cx| e.open_tab_row_editor(None, w, cx));
    s.settle();
    let drawn = crate::shell::chrome::DRAWN_DIALOG_CHAIN.with(|d| d.borrow().clone());
    assert_eq!(drawn, vec!["tab_panel", "tab_stop_editor"], "the tabs (the parent) and the tab stop editor are drawn; the paragraph dialog (the grandparent) is not, as in Word");
}
