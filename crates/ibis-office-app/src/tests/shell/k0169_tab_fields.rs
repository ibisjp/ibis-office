// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0169 (`tasks/doc/test-design/K0169-tab-moves-between-fields.md` T1–T10 + DOCX body forms-protection Tab navigation):
//! - Single-line fields (`chrome::text_field`) and multi-line form fields (`chrome::text_area_field`, except code editors) move focus on
//!   `Tab` / `Shift+Tab` inside the active panel/dialog focus trap without inserting `\t`, select all on keyboard focus, commit on blur,
//!   insert `\t` on `Ctrl+Tab` in multi-line boxes, and leave `Tab` alone while composing with an IME.
//! - In DOCX body: non-protected Tab/Shift+Tab keeps existing body/table/list behaviour; `DocumentProtection::Forms` moves between
//!   enabled form fields and editable content controls in document order (skipping non-form table cells and wrapping around).
use std::cell::{Cell, RefCell};

use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::shell::scenario::{Scenario, button_probe as probe};
use crate::xlsx::ext::*;
use gpui_kit::{EntityInputHandler as _, Focusable as _};
use ibis_doc_model::{Block, Command, ControlInfo, DocumentProtection, FlowCommand, FlowPos, FlowRunKind, FormFieldData, FormFieldKind, flow_command};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0169_t01_t02_t10_form_fill_panel_tab_and_ctrl_tab", t01_t02_t10_form_fill_panel),
        ("shell::k0169_t03_t06_t07_t09_representative_commit_ime_and_wrap", t03_t06_t07_t09_representative),
        ("shell::k0169_t04_all_dialogs_and_panels_tab_audit", t04_all_dialogs_and_panels_audit),
        ("shell::k0169_t05_shared_component_tab_rule", t05_shared_component_rule),
        ("shell::k0169_t08_body_tab_regression_and_forms_protection", t08_body_and_forms_protection),
    ]
}

thread_local! {
    static AUDIT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static AUDIT_REPORT: RefCell<AuditReport> = RefCell::new(AuditReport::default());
}

#[derive(Default)]
struct AuditReport {
    containers: usize,
    with_single: usize,
    with_multi: usize,
    single_fields_checked: usize,
    multi_fields_checked: usize,
    moved_single: usize,
    moved_multi: usize,
    failures: Vec<String>,
    notes: Vec<String>,
}

pub(crate) fn active() -> bool {
    AUDIT_ACTIVE.with(Cell::get)
}

fn doc_has_focus(s: &mut Scenario) -> bool {
    s.update_without_settling(|e, w, cx| w.focused(cx).is_some_and(|h| h == e.focus_handle))
}

fn focused_handle(s: &mut Scenario) -> Option<gpui_kit::FocusHandle> {
    s.update_without_settling(|_, w, cx| w.focused(cx))
}

fn open_blank_docx() -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.update(|e, w, cx| {
        let bytes = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
        let opened = ibis_formats::open(bytes).expect("open blank docx");
        e.load(opened.presentation, "Untitled.docx".into(), w, cx);
    });
    s.settle();
    s
}

/// T1, T2, T10 (+ D1 option C: single-line `w:text` vs multi-line `w:text w:multiLine="1"` + number field).
fn t01_t02_t10_form_fill_panel() {
    let _probe = probe::Probe::new();

    // Part A: real form fixture (`elementary-school-template.docx` has 3 `w:multiLine="1"` fields; load definition so 3rd becomes `number`).
    {
        const DEFINITION: &str = r##"{
          "form": {"id": "elementary-school-record", "version": 1},
          "fields": {
            "pupil.name": {"type": "text"},
            "pupil.birthDate": {"type": "text"},
            "nextSchool": {"type": "number", "format": "#,##0"}
          }
        }"##;
        let mut s = Scenario::open("test/fixtures/docx-form/elementary-school-template.docx");
        s.menu("docx.show-form-fill");
        s.settle();
        s.update(|e, _, cx| {
            let _ = e.form_fill_load_definition_text(DEFINITION, cx).expect("load form definition");
            cx.notify();
        });
        s.settle();
        s.settle();

        let textareas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
        let mut inputs = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        assert!(textareas.len() >= 2, "T1 setup: expected >=2 multi-line text fields, got {}", textareas.len());
        assert!(!inputs.is_empty(), "T1 setup: expected >=1 single-line number/meta field, got {}", inputs.len());
        // Sort painted single-line fields by vertical position on screen so `inputs[0]` is the `nextSchool` number box (above `tag_id` / `form_id`).
        inputs.sort_by(|a, b| {
            let ya = s.update(|_, _, cx| f32::from(a.read(cx).input_bounds().origin.y));
            let yb = s.update(|_, _, cx| f32::from(b.read(cx).input_bounds().origin.y));
            ya.total_cmp(&yb)
        });

        let first = textareas[0].clone();
        let second = textareas[1].clone();
        let third_num = inputs[0].clone();

        // Focus 1st text field, clear and type "あいう", then press real Tab key (T1).
        s.update(|_, w, cx| {
            first.update(cx, |i, cx| {
                i.set_value(String::new(), w, cx);
                i.focus(w, cx);
            });
        });
        s.settle();
        s.type_text("あいう");
        s.settle();
        s.key("tab");
        s.settle();

        let v1 = s.update(|_, _, cx| first.read(cx).value().to_string());
        assert!(!v1.contains('\t'), "T1: Tab must not insert '\\t' into 1st form field (got {v1:?})");
        assert_eq!(v1, "あいう", "T1: 1st form field kept typed text");
        assert!(
            s.update(|_, w, cx| second.read(cx).focus_handle(cx).is_focused(w)),
            "T1: Tab moved focus from 1st multi-line field to 2nd field"
        );
        // R2: newly focused 2nd field selects all if non-empty.
        let v2_len = s.update(|_, _, cx| second.read(cx).value().len());
        if v2_len > 0 {
            let sel = s.update(|_, _, cx| second.read(cx).selected_range());
            assert_eq!(sel.len(), v2_len, "R2: Tab selected all text in 2nd field ({sel:?} vs len {v2_len})");
        }

        // Tab from 2nd multi-line field moves to 3rd (number single-line) field.
        s.key("tab");
        s.settle();
        let v2 = s.update(|_, _, cx| second.read(cx).value().to_string());
        assert!(!v2.contains('\t'), "T1: Tab must not insert '\\t' into 2nd field (got {v2:?})");
        assert!(
            s.update(|_, w, cx| third_num.read(cx).focus_handle(cx).is_focused(w)),
            "T1: Tab moved focus from 2nd text field to 3rd number field"
        );

        // T2: Shift+Tab returns to 2nd, then to 1st.
        s.key("shift-tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| second.read(cx).focus_handle(cx).is_focused(w)),
            "T2: Shift+Tab returned focus from 3rd to 2nd field"
        );
        s.key("shift-tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| first.read(cx).focus_handle(cx).is_focused(w)),
            "T2: Shift+Tab returned focus from 2nd to 1st field"
        );
        // R2: 1st field has "あいう" and is selected all upon Shift+Tab arrival.
        let sel1 = s.update(|_, _, cx| first.read(cx).selected_range());
        assert_eq!(sel1.len(), "あいう".len(), "R2: Shift+Tab selected all text in 1st field ({sel1:?})");

        // T10 (D1): Ctrl+Tab inserts a literal tab character into a multi-line box.
        s.update(|_, w, cx| first.update(cx, |i, cx| i.set_value("ab".to_string(), w, cx)));
        s.settle();
        s.key("ctrl-tab");
        s.settle();
        let v1_after_ctrl_tab = s.update(|_, _, cx| first.read(cx).value().to_string());
        assert!(
            v1_after_ctrl_tab.contains('\t'),
            "T10: Ctrl+Tab must insert '\\t' in multi-line form field (got {v1_after_ctrl_tab:?})"
        );
        assert!(
            s.update(|_, w, cx| first.read(cx).focus_handle(cx).is_focused(w)),
            "T10: Ctrl+Tab keeps focus in the multi-line field"
        );
    }

    // Part B (D1 option C): a plain-text control WITHOUT `w:multiLine="1"` renders as a single-line InputState,
    // while a control WITH `w:multiLine="1"` renders as a multi-line TextareaState; Tab moves smoothly across both.
    {
        let mut s = open_blank_docx();
        s.update(|e, _, cx| {
            let p_id = e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap();
            let cmds = vec![
                Command::Flow(FlowCommand::InsertField {
                    at: FlowPos::new(p_id, 0),
                    kind: FlowRunKind::PlainText { text: "単一行".into(), placeholder: false },
                }),
                Command::Flow(FlowCommand::SetControlInfo {
                    at: FlowPos::new(p_id, 0),
                    info: Some(Box::new(ControlInfo { title: "氏名".into(), tag: "ibis.form.single".into(), multi_line: false, ..Default::default() })),
                }),
                Command::Flow(FlowCommand::InsertField {
                    at: FlowPos::new(p_id, 3),
                    kind: FlowRunKind::PlainText { text: "複数行".into(), placeholder: false },
                }),
                Command::Flow(FlowCommand::SetControlInfo {
                    at: FlowPos::new(p_id, 3),
                    info: Some(Box::new(ControlInfo { title: "備考".into(), tag: "ibis.form.multi".into(), multi_line: true, ..Default::default() })),
                }),
            ];
            e.document.execute(cmds).unwrap();
            cx.notify();
        });
        s.menu("docx.show-form-fill");
        s.settle();
        s.settle();

        let inputs = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        let textareas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
        assert_eq!(textareas.len(), 1, "D1-C: only multi_line=true field uses TextareaState");
        let single = inputs.iter().find(|f| s.update(|_, _, cx| f.read(cx).value().as_ref() == "単一行")).expect("D1-C: multi_line=false field uses single-line InputState").clone();
        let multi = textareas[0].clone();

        s.update(|_, w, cx| single.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        s.key("tab");
        s.settle();
        assert!(!s.update(|_, _, cx| single.read(cx).value().contains('\t')), "D1-C: single-line field got no tab");
        assert!(s.update(|_, w, cx| multi.read(cx).focus_handle(cx).is_focused(w)), "D1-C: Tab moved from single-line field to multi-line field");
        s.key("shift-tab");
        s.settle();
        assert!(s.update(|_, w, cx| single.read(cx).focus_handle(cx).is_focused(w)), "D1-C: Shift+Tab returned from multi-line field to single-line field");
        // Verify single-line field does NOT hijack Ctrl+Tab (WindowList stays intact; no '\t' inserted).
        s.update(|_, w, cx| single.update(cx, |i, cx| { i.set_value("ab".to_string(), w, cx); i.focus(w, cx); }));
        s.settle();
        s.key("ctrl-tab");
        s.settle();
        let single_after_ctrl_tab = s.update(|_, _, cx| single.read(cx).value().to_string());
        assert_eq!(single_after_ctrl_tab, "ab", "Ctrl+Tab in single-line field must not insert '\\t'");
        assert!(
            s.with(|e, _| e.window_switcher_open()),
            "Ctrl+Tab in single-line field must still open WindowList (not hijacked by InsertLiteralTab)"
        );
        s.key("escape");
        s.settle();
    }
}

/// T3 (3-screen representative dialogs/panels), T6 (commit on Tab + select-all), T7 (IME composing Tab), T9 (focus-trap wrap without escaping to document).
fn t03_t06_t07_t09_representative() {
    let _probe = probe::Probe::new();

    // Helper: check Tab / Shift+Tab on first painted single-line field in the currently open container.
    let check_single_tab = |s: &mut Scenario, label: &str| {
        let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        assert!(!fields.is_empty(), "T3 {label}: expected at least 1 painted single-line field");
        let first = fields[0].clone();
        s.update(|_, w, cx| first.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        let before_h = focused_handle(s);
        let before_val = s.update(|_, _, cx| first.read(cx).value().to_string());
        s.key("tab");
        s.settle();
        let after_val = s.update(|_, _, cx| first.read(cx).value().to_string());
        let after_h = focused_handle(s);
        assert!(!after_val.contains('\t'), "T3 {label}: Tab inserted '\\t' ({before_val:?} -> {after_val:?})");
        assert_ne!(after_h, before_h, "T3 {label}: Tab did not move focus off the first field");
        assert!(!doc_has_focus(s), "T3 {label}: Tab escaped into document");
        s.key("shift-tab");
        s.settle();
        assert_eq!(focused_handle(s), before_h, "T3 {label}: Shift+Tab did not return to the first field");
    };

    // T3-1: DOCX paragraph dialog + T9 modal dialog focus-trap wrap.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
        s.settle();
        s.settle();
        check_single_tab(&mut s, "docx:paragraph");

        // T9 (modal dialog): walk Tab around the dialog; focus must wrap back to start and never reach document.
        let start = focused_handle(&mut s).expect("T9 dialog start focus");
        let mut wrapped = false;
        for step in 1..=80 {
            s.key("tab");
            s.settle();
            assert!(!doc_has_focus(&mut s), "T9 dialog: step {step} escaped to document");
            if focused_handle(&mut s) == Some(start.clone()) {
                wrapped = true;
                break;
            }
        }
        assert!(wrapped, "T9 dialog: Tab should wrap around inside modal dialog");
        // Shift+Tab from first element wraps to the last element inside the dialog (not document).
        s.key("shift-tab");
        s.settle();
        assert!(!doc_has_focus(&mut s), "T9 dialog: Shift+Tab from start escaped to document");
        assert_ne!(focused_handle(&mut s), Some(start.clone()), "T9 dialog: Shift+Tab wrapped to last element");
    }

    // T3-2 & T6 & T9 (pane): DOCX shape format panel (width -> 50 -> Tab -> width committed & height selected all; Tab wraps inside pane).
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        let first_para = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        s.update(|e, w, cx| {
            e.set_caret(FlowPos::new(first_para, 0), false, cx);
            e.doc_insert_text_box(w, cx);
            e.open_text_box(w, cx);
        });
        s.settle();
        s.settle();

        let (width_in, height_in) = s.with(|e, _| {
            let tb = e.doc_state().unwrap().text_box.as_ref().expect("text_box state");
            (tb.geometry[0].clone(), tb.geometry[1].clone())
        });
        // Focus width field, type 50, press Tab (T6).
        s.update(|_, w, cx| width_in.update(cx, |i, cx| { i.focus(w, cx); i.select_all(w, cx); }));
        s.settle();
        s.type_text("50");
        s.settle();
        s.key("tab");
        s.settle();

        let width_val = s.update(|_, _, cx| width_in.read(cx).value().to_string());
        assert!(!width_val.contains('\t'), "T6: width field got no '\\t' ({width_val:?})");
        let doc_width_pt = s.with(|e, _| {
            flow_command::all_paragraphs(e.flow().unwrap())
                .into_iter()
                .flat_map(|p| p.runs.iter())
                .find_map(|r| match &r.kind {
                    FlowRunKind::Shape(sh) => Some(sh.frame.width as f64 / 12_700.0),
                    _ => None,
                })
                .expect("shape width")
        });
        assert!((doc_width_pt - 50.0).abs() < 0.5, "T6: width 50pt committed on Tab (got {doc_width_pt:.2}pt)");
        assert!(
            s.update(|_, w, cx| height_in.read(cx).focus_handle(cx).is_focused(w)),
            "T6: Tab moved focus from width to height field"
        );
        let h_len = s.update(|_, _, cx| height_in.read(cx).value().len());
        let h_sel = s.update(|_, _, cx| height_in.read(cx).selected_range());
        assert_eq!(h_sel.len(), h_len, "T6/R2: height field selected all on Tab ({h_sel:?} vs len {h_len})");

        // T9 (right pane): walk Tab all the way around the sidebar pane; never escapes to document.
        let start = focused_handle(&mut s).expect("T9 pane start");
        let mut wrapped = false;
        for step in 1..=120 {
            s.key("tab");
            s.settle();
            assert!(!doc_has_focus(&mut s), "T9 pane: step {step} escaped to document");
            if focused_handle(&mut s) == Some(start.clone()) {
                wrapped = true;
                break;
            }
        }
        assert!(wrapped, "T9 pane: Tab wrapped around inside right pane");
    }

    // T3-3 & T6 (SyncedFields Commit::Enter): XLSX cell format dialog (custom_format font field commits on Tab).
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.update(|e, w, cx| {
            e.open_custom_format(w, cx);
            e.wb_mut().format_tab = 0;
        });
        s.settle();
        s.settle();
        check_single_tab(&mut s, "xlsx:cell_format");

        // D2: verify SyncedFields (`size` in custom_format tab 0) commits value and ends typing session on Tab/Blur.
        let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        let size_field = fields
            .iter()
            .find(|f| s.update(|_, _, cx| f.read(cx).value().parse::<f32>().is_ok_and(|n| (6.0..=72.0).contains(&n))))
            .expect("D2/R2: expected font-size SyncedField in custom_format tab 0")
            .clone();
        s.update(|_, w, cx| size_field.update(cx, |i, cx| { i.focus(w, cx); i.select_all(w, cx); }));
        s.settle();
        s.type_text("18");
        s.settle();
        s.key("tab");
        s.settle();
        let size_val = s.update(|_, _, cx| size_field.read(cx).value().to_string());
        assert!(!size_val.contains('\t'), "D2/R2: font-size field got no '\\t' ({size_val:?})");
        let applied_pt_x100 = s.with(|e, _| {
            let cell = e.sheet_state().and_then(|st| st.cells.get(&e.current_slide).copied()).unwrap_or((0, 0));
            e.current_sheet().and_then(|(_, sh)| {
                sh.cell(cell.1, cell.0)
                    .and_then(|c| sh.styles.get(c.style as usize))
                    .map(|st| st.font_size)
            })
        });
        assert_eq!(applied_pt_x100, Some(1800), "D2/R2: SyncedField font-size committed on Tab");
    }

    // T3-4: XLSX names manager dialog.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.update(|e, w, cx| e.open_names(w, cx));
        s.settle();
        s.settle();
        check_single_tab(&mut s, "xlsx:names");
    }

    // T3-5 & T3-6: PPTX animation options dialog & slide size dialog.
    {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.update(|e, _, cx| {
            let first_id = e.slide().shapes.first().map(|sh| sh.id).expect("slide 0 has a shape");
            let anim = crate::pptx::animation_ui::effect(
                first_id,
                ibis_doc_model::AnimationClass::Entrance,
                ibis_doc_model::AnimationLook::Fade,
            );
            let slide = e.current_slide;
            e.run(vec![Command::SetAnimations { slide, animations: vec![anim] }], cx);
            e.open_animation_options_panel(0, cx);
        });
        s.settle();
        s.settle();
        let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        assert!(!fields.is_empty(), "T3 pptx:animation_options expected at least 1 painted field");
        check_single_tab(&mut s, "pptx:animation_options");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
        s.update(|e, w, cx| e.open_slide_size_panel(w, cx));
        s.settle();
        s.settle();
        check_single_tab(&mut s, "pptx:slide_size");
    }

    // T3-7: Shared Settings dialog.
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.update(|e, w, cx| e.open_settings(0, w, cx));
        s.settle();
        s.settle();
        let mut checked = false;
        for page in 0..10 {
            s.update(|e, w, cx| e.open_settings(page, w, cx));
            s.settle();
            let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
            if !fields.is_empty() {
                check_single_tab(&mut s, &format!("shared:settings-page-{page}"));
                checked = true;
                break;
            }
        }
        assert!(checked, "T3: at least one settings page had a single-line field");
    }

    // T3-8 & T7 (IME composing Tab on both single-line and multi-line fields): Find & Replace + Form Fill.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.key(crate::shell::find::replace_key());
        s.settle();
        s.settle();
        check_single_tab(&mut s, "shared:find_replace");

        // T7a: IME composing in single-line field (Find) -> Tab & Shift+Tab must NOT move focus or clear composition.
        let fields = s.update(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
        let query = fields[0].clone();
        s.update(|_, w, cx| {
            query.update(cx, |i, cx| {
                i.set_value(String::new(), w, cx);
                i.focus(w, cx);
                i.replace_and_mark_text_in_range(None, "へんかん", None, w, cx);
            });
        });
        s.settle();
        s.key("tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| query.read(cx).focus_handle(cx).is_focused(w)),
            "T7a: Tab during IME composition must not move focus off single-line field"
        );
        let marked = s.update(|_, w, cx| query.update(cx, |i, cx| i.marked_text_range(w, cx)));
        assert!(marked.as_ref().is_some_and(|r| !r.is_empty()), "T7a: IME composition stayed after Tab ({marked:?})");
        assert!(!s.update(|_, _, cx| query.read(cx).value().contains('\t')), "T7a: no '\\t' inserted during IME");
        s.key("shift-tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| query.read(cx).focus_handle(cx).is_focused(w)),
            "T7a: Shift+Tab during IME composition must not move focus off single-line field"
        );
    }
    {
        // T7b: IME composing in multi-line field (Form Fill) -> Tab & Shift+Tab must NOT move focus or insert '\t'.
        let mut s = Scenario::open("test/fixtures/docx-form/elementary-school-template.docx");
        s.menu("docx.show-form-fill");
        s.settle();
        s.settle();
        let textareas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
        let first = textareas[0].clone();
        s.update(|_, w, cx| {
            first.update(cx, |i, cx| {
                i.set_value(String::new(), w, cx);
                i.focus(w, cx);
                i.replace_and_mark_text_in_range(None, "へんかん", None, w, cx);
            });
        });
        s.settle();
        s.key("tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| first.read(cx).focus_handle(cx).is_focused(w)),
            "T7b: Tab during IME composition must not move focus off multi-line field"
        );
        let marked = s.update(|_, w, cx| first.update(cx, |i, cx| i.marked_text_range(w, cx)));
        assert!(marked.as_ref().is_some_and(|r| !r.is_empty()), "T7b: IME composition stayed after Tab ({marked:?})");
        assert!(!s.update(|_, _, cx| first.read(cx).value().contains('\t')), "T7b: no '\\t' inserted during IME");
        s.key("shift-tab");
        s.settle();
        assert!(
            s.update(|_, w, cx| first.read(cx).focus_handle(cx).is_focused(w)),
            "T7b: Shift+Tab during IME composition must not move focus off multi-line field"
        );
    }
}

/// Called by `panel_catalog::dump_all_right_panels()` for every dialog/right-pane container during T4.
pub(crate) fn audit(s: &mut Scenario, fmt: &str, name: &'static str) {
    let label = format!("{fmt}::{name}");
    s.settle();
    let singles = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::painted_fields(w, cx));
    let multis = s.update_without_settle(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
    let is_code_editor = matches!(name, "sql_query_panel" | "query_editor");

    AUDIT_REPORT.with(|r| {
        let mut r = r.borrow_mut();
        r.containers += 1;
        if !singles.is_empty() {
            r.with_single += 1;
        }
        if !multis.is_empty() && !is_code_editor {
            r.with_multi += 1;
        }
    });

    for (idx, field) in singles.into_iter().enumerate() {
        s.update_without_settle(|_, w, cx| field.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        if !s.update_without_settle(|_, w, cx| field.read(cx).focus_handle(cx).is_focused(w)) {
            continue;
        }
        let before_val = s.update_without_settle(|_, _, cx| field.read(cx).value().to_string());
        let before_tabs = before_val.matches('\t').count();
        let before_h = focused_handle(s);
        s.key("tab");
        let after_val = s.update_without_settle(|_, _, cx| field.read(cx).value().to_string());
        let after_tabs = after_val.matches('\t').count();
        let moved = focused_handle(s) != before_h;
        let escaped = doc_has_focus(s);
        AUDIT_REPORT.with(|r| {
            let mut r = r.borrow_mut();
            r.single_fields_checked += 1;
            if moved {
                r.moved_single += 1;
            }
            if after_tabs > before_tabs {
                r.failures.push(format!("{label}[single #{idx}]: Tab inserted '\\t' ({before_val:?} -> {after_val:?})"));
            }
            if escaped {
                r.failures.push(format!("{label}[single #{idx}]: Tab escaped focus into document"));
            }
        });
    }

    if !is_code_editor {
        for (idx, area) in multis.into_iter().enumerate() {
            s.update_without_settle(|_, w, cx| area.update(cx, |i, cx| i.focus(w, cx)));
            s.settle();
            if !s.update_without_settle(|_, w, cx| area.read(cx).focus_handle(cx).is_focused(w)) {
                continue;
            }
            let before_val = s.update_without_settle(|_, _, cx| area.read(cx).value().to_string());
            let before_tabs = before_val.matches('\t').count();
            let before_h = focused_handle(s);
            s.key("tab");
            let after_val = s.update_without_settle(|_, _, cx| area.read(cx).value().to_string());
            let after_tabs = after_val.matches('\t').count();
            let moved = focused_handle(s) != before_h;
            let escaped = doc_has_focus(s);
            AUDIT_REPORT.with(|r| {
                let mut r = r.borrow_mut();
                r.multi_fields_checked += 1;
                if moved {
                    r.moved_multi += 1;
                }
                if after_tabs > before_tabs {
                    r.failures.push(format!("{label}[multi #{idx}]: Tab inserted '\\t' ({before_val:?} -> {after_val:?})"));
                }
                if escaped {
                    r.failures.push(format!("{label}[multi #{idx}]: Tab escaped focus into document"));
                }
            });
        }
    }
    // Clear lingering text-box in-place edit state so subsequent `panel_catalog` setups (e.g. `doc_chart_panel`) start clean.
    if name == "text_box_panel" {
        s.update(|e, _, cx| {
            if let Some(d) = e.doc_state_mut() {
                d.box_edit = None;
            }
            cx.notify();
        });
        s.settle();
    }
}

/// T4: exhaustive rule audit across every dialog & panel in `panel_catalog` + all 10 Settings pages + AI panel + Comments panel.
fn t04_all_dialogs_and_panels_audit() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            AUDIT_ACTIVE.with(|a| a.set(false));
            crate::shell::chrome::FORCED_SIDEBAR.with(|c| c.set(None));
        }
    }
    let _reset = Reset;
    let _probe = probe::Probe::new();
    let _limited = super::k0239_focus::limited_grid();
    AUDIT_REPORT.with(|r| *r.borrow_mut() = AuditReport::default());
    AUDIT_ACTIVE.with(|a| a.set(true));
    super::panel_catalog::dump_all_right_panels();
    AUDIT_ACTIVE.with(|a| a.set(false));

    // All 10 Settings pages.
    {
        const SETTINGS_PAGES: [&str; 10] = [
            "page-0", "page-1", "page-2", "page-3", "page-4",
            "page-5", "page-6", "page-7", "page-8", "page-9",
        ];
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        for (page, label) in SETTINGS_PAGES.into_iter().enumerate() {
            s.update(|e, w, cx| {
                e.open_settings(page, w, cx);
                cx.notify();
            });
            s.settle();
            audit(&mut s, "settings", label);
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
        }
    }

    // AI panel & Comments panel (D1: explicitly record Tab behaviour on both multi-line boxes).
    {
        use ibis_office_shell::ai::connection::{self, Connection, Service, Status};
        connection::replace_vault_for_scenarios();
        connection::save(&Connection {
            id: "k169ai".into(),
            name: "k169ai".into(),
            service: Service::Compat,
            base_url: "http://127.0.0.1:9/v1".into(),
            env: None,
            status: Status::Untested,
            region: String::new(),
            api_format: Default::default(),
            reasoning: String::new(),
        });
        connection::select("k169ai");
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        s.settle();
        let areas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
        assert!(!areas.is_empty(), "T4 AI panel: expected painted textarea");
        let ai_in = areas[0].clone();
        s.update(|_, w, cx| ai_in.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        let before = focused_handle(&mut s);
        s.key("tab");
        s.settle();
        let moved = focused_handle(&mut s) != before;
        let val = s.update(|_, _, cx| ai_in.read(cx).value().to_string());
        assert!(!val.contains('\t'), "T4 AI panel: Tab inserted '\\t' ({val:?})");
        assert!(moved, "T4 AI panel: Tab moved focus off AI input");
        AUDIT_REPORT.with(|r| r.borrow_mut().notes.push(format!("ai_panel: moved={moved}, tab_inserted=false")));
    }
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        let first_para = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        s.update(|e, w, cx| {
            e.set_caret(FlowPos::new(first_para, 0), false, cx);
            e.set_caret(FlowPos::new(first_para, 1), true, cx);
            e.open_comments(w, cx);
        });
        s.settle();
        s.settle();
        let areas = s.update(|_, w, cx| crate::shell::text_field_registry::painted_textareas(w, cx));
        assert!(!areas.is_empty(), "T4 Comments panel: expected painted textarea");
        let comment_in = areas[0].clone();
        s.update(|_, w, cx| comment_in.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        let before = focused_handle(&mut s);
        s.key("tab");
        s.settle();
        let moved = focused_handle(&mut s) != before;
        let val = s.update(|_, _, cx| comment_in.read(cx).value().to_string());
        assert!(!val.contains('\t'), "T4 Comments panel: Tab inserted '\\t' ({val:?})");
        assert!(moved, "T4 Comments panel: Tab moved focus off comment input");
        AUDIT_REPORT.with(|r| r.borrow_mut().notes.push(format!("comments_panel: moved={moved}, tab_inserted=false")));
    }

    AUDIT_REPORT.with(|r| {
        let r = r.borrow();
        println!(
            "K0169 T4 audit: containers={}, with_single={}, with_multi={}, single_fields={} (moved={}), multi_fields={} (moved={}), notes={:?}",
            r.containers, r.with_single, r.with_multi, r.single_fields_checked, r.moved_single, r.multi_fields_checked, r.moved_multi, r.notes
        );
        assert!(r.containers >= 50, "T4: expected >=50 containers audited, got {}", r.containers);
        assert!(r.single_fields_checked >= 80, "T4: expected >=80 single-line fields audited, got {}", r.single_fields_checked);
        assert!(r.moved_single >= 70, "T4: expected Tab to move focus across single-line fields (moved={})", r.moved_single);
        assert!(r.failures.is_empty(), "K0169 T4 failures:\n{}", r.failures.join("\n"));
    });
}

/// T5: code rule check — Tab handling for dialog/panel fields lives only in `crates/ibis-office-shell/src/chrome.rs`
/// and screen crates have not added panel-level `"tab"` key handlers.
fn t05_shared_component_rule() {
    let root = crate::shell::scenario::repo_root();
    let chrome = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome.rs")).unwrap();
    assert!(chrome.contains("fn advance_tab_focus("), "T5: advance_tab_focus must live in shell chrome.rs");
    assert!(chrome.contains("fn attach_single_line_ime_guards"), "T5: single-line IME Tab guard must live in shell chrome.rs");
    assert!(chrome.contains("pub struct TextAreaField"), "T5: TextAreaField must live in shell chrome.rs");

    // Screen crates must not add new `"tab"` or `"shift-tab"` key handlers in panel/dialog UI code.
    let allowed = [
        ("crates/ibis-office-docx/src/editing.rs", 3usize),       // body/table/box InsertTab & OutdentList bindings
        ("crates/ibis-office-xlsx/src/lib.rs", 1usize),           // sheet CellTab binding
        ("crates/ibis-office-xlsx/src/validation.rs", 1usize),    // cell data-validation dropdown commit
        ("crates/ibis-office-pptx/src/outline_edit.rs", 1usize),  // outline indent
    ];
    let screen_dirs = [
        "crates/ibis-office-docx/src",
        "crates/ibis-office-xlsx/src",
        "crates/ibis-office-pptx/src",
        "crates/ibis-office-vsdx/src",
        "crates/ibis-office-pdf/src",
    ];
    let mut violations = Vec::new();
    fn walk(dir: &std::path::Path, root: &std::path::Path, allowed: &[(&str, usize)], out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&p, root, allowed, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if rel.contains("/tests/") || rel.ends_with("scenarios.rs") || rel.contains("scenario_") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap();
                let count = src.lines().filter(|l| {
                    let t = l.trim();
                    !t.starts_with("//") && (t.contains("\"tab\"") || t.contains("\"shift-tab\""))
                }).count();
                let max = allowed.iter().find(|(k, _)| *k == rel).map_or(0, |(_, m)| *m);
                if count > max {
                    out.push(format!("{rel}: found {count} occurrences of \"tab\"/\"shift-tab\" (allowed {max})"));
                }
            }
        }
    }
    for dir in screen_dirs {
        let p = root.join(dir);
        if p.exists() {
            walk(&p, &root, &allowed, &mut violations);
        }
    }
    assert!(violations.is_empty(), "T5: screen-side \"tab\" handlers added:\n{}", violations.join("\n"));
}

/// T8 (non-protected body/table/cell/bullet regression) + DOCX forms-protection (`DocumentProtection::Forms`) Tab/Shift+Tab navigation.
fn t08_body_and_forms_protection() {
    // T8a: DOCX non-protected body Tab inserts '\t'.
    {
        let mut s = open_blank_docx();
        let p_id = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        s.update(|e, w, cx| {
            e.focus_handle.focus(w, cx);
            e.set_caret(FlowPos::new(p_id, 0), false, cx);
        });
        s.settle();
        s.type_text("A");
        s.key("tab");
        s.type_text("B");
        s.settle();
        let has_tab = s.with(|e, _| {
            let p = flow_command::paragraph(e.flow().unwrap(), p_id).unwrap();
            p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Tab))
        });
        assert!(has_tab, "T8a: DOCX body Tab inserts a tab run");
    }

    // T8b: DOCX non-protected table cell Tab moves to next cell, Shift+Tab to previous cell.
    {
        let mut s = open_blank_docx();
        let p_id = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        s.update(|e, w, cx| {
            e.focus_handle.focus(w, cx);
            e.set_caret(FlowPos::new(p_id, 0), false, cx);
            e.document.execute(vec![Command::Flow(FlowCommand::InsertTable {
                at: FlowPos::new(p_id, 0),
                rows: 1,
                columns: 2,
                width: 9_144_000,
            })]).unwrap();
            cx.notify();
        });
        let (c0, c1) = s.with(|e, _| {
            let doc = e.flow().unwrap();
            let t = doc.body.iter().find_map(|b| match b { Block::Table(t) => Some(t), _ => None }).unwrap();
            let p0 = t.rows[0].cells[0].blocks.iter().find_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).unwrap();
            let p1 = t.rows[0].cells[1].blocks.iter().find_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).unwrap();
            (p0, p1)
        });
        s.update(|e, w, cx| {
            e.focus_handle.focus(w, cx);
            e.set_caret(FlowPos::new(c0, 0), false, cx);
        });
        s.settle();
        s.key("tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(c1), "T8b: table Tab moves to next cell");
        s.key("shift-tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(c0), "T8b: table Shift+Tab moves to previous cell");
    }

    // T8c: XLSX cell Tab moves to the cell on the right (A1 -> B1).
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
        s.update(|e, w, cx| e.focus_handle.focus(w, cx));
        s.settle();
        let before = s.with(|e, _| e.sheet_state().and_then(|st| st.cells.get(&e.current_slide).copied()).unwrap_or((0, 0)));
        s.key("tab");
        s.settle();
        let after = s.with(|e, _| e.sheet_state().and_then(|st| st.cells.get(&e.current_slide).copied()).unwrap_or((0, 0)));
        assert_eq!(after, (before.0 + 1, before.1), "T8c: XLSX Tab moves right ({before:?} -> {after:?})");
    }

    // T8d: DOCX bullet list Tab demotes level (0 -> 1) and Shift+Tab promotes back (1 -> 0);
    // PPTX table cell Tab moves right and shape Tab cycles shapes.
    {
        let mut s = open_blank_docx();
        let p_id = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        s.update(|e, w, cx| {
            e.focus_handle.focus(w, cx);
            e.set_caret(FlowPos::new(p_id, 0), false, cx);
        });
        s.settle();
        s.toolbar("bullets");
        s.settle();
        s.key("tab");
        s.settle();
        assert_eq!(
            s.with(|e, _| flow_command::paragraph(e.flow().unwrap(), p_id).and_then(|p| p.list).map(|l| l.level)),
            Some(1),
            "T8d: DOCX bullet Tab demotes list level (0 -> 1)"
        );
        s.key("shift-tab");
        s.settle();
        assert_eq!(
            s.with(|e, _| flow_command::paragraph(e.flow().unwrap(), p_id).and_then(|p| p.list).map(|l| l.level)),
            Some(0),
            "T8d: DOCX bullet Shift+Tab promotes list level (1 -> 0)"
        );
    }
    {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.menu("table.new.3x4");
        s.settle();
        assert_eq!(s.with(|e, _| e.text_editing().and_then(|t| t.cell)), Some((0, 0)), "T8d: PPTX table edit starts at (0,0)");
        s.key("tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.text_editing().and_then(|t| t.cell)), Some((0, 1)), "T8d: PPTX table Tab moves to (0,1)");
        s.key("shift-tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.text_editing().and_then(|t| t.cell)), Some((0, 0)), "T8d: PPTX table Shift+Tab returns to (0,0)");
    }

    // T8e (K0169 DOCX body forms protection): Tab / Shift+Tab jumps across body & table form fields,
    // skips non-form table cells and disabled form fields, selects text fields, and wraps end-to-start.
    {
        let mut s = open_blank_docx();
        let p_first = s.with(|e, _| {
            e.flow().unwrap().body.iter().find_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).unwrap()
        });
        // Build: [p_first: TextInput "Alice"] -> [Table 2x2: (0,0) plain text "Label", (0,1) CheckBox, (1,0) DropDown, (1,1) disabled TextInput] -> [p_last: PlainText SDT "Note"]
        s.update(|e, _, cx| {
            let text_ff = FormFieldData {
                name: "Name1".into(),
                enabled: true,
                calc_on_exit: false,
                kind: FormFieldKind::TextInput { value: "Alice".into(), default: String::new(), max_length: 0, empty_result: false },
            };
            e.document.execute(vec![
                Command::Flow(FlowCommand::InsertField { at: FlowPos::new(p_first, 0), kind: FlowRunKind::FormField(text_ff) }),
                Command::Flow(FlowCommand::InsertText { at: FlowPos::new(p_first, 5), text: "\n".into(), format: None }),
            ]).unwrap();
            let p_mid = e.flow().unwrap().body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).last().unwrap();
            e.document.execute(vec![
                Command::Flow(FlowCommand::InsertTable { at: FlowPos::new(p_mid, 0), rows: 2, columns: 2, width: 9_144_000 }),
            ]).unwrap();
            let (c00, c01, c10, c11, p_last) = {
                let doc = e.flow().unwrap();
                let t = doc.body.iter().find_map(|b| match b { Block::Table(t) => Some(t), _ => None }).unwrap();
                let cell_p = |r: usize, c: usize| t.rows[r].cells[c].blocks.iter().find_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).unwrap();
                let last_p = doc.body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).last().unwrap();
                (cell_p(0, 0), cell_p(0, 1), cell_p(1, 0), cell_p(1, 1), last_p)
            };
            let chk_ff = FormFieldData {
                name: "Agree".into(),
                enabled: true,
                calc_on_exit: false,
                kind: FormFieldKind::CheckBox { checked: false, default: false, size_auto: true, size: None },
            };
            let dd_ff = FormFieldData {
                name: "Plan".into(),
                enabled: true,
                calc_on_exit: false,
                kind: FormFieldKind::DropDown { items: vec!["A".into(), "B".into()], selected: 0, default: 0 },
            };
            let disabled_ff = FormFieldData {
                name: "Disabled".into(),
                enabled: false,
                calc_on_exit: false,
                kind: FormFieldKind::TextInput { value: "Skip".into(), default: String::new(), max_length: 0, empty_result: false },
            };
            e.document.execute(vec![
                Command::Flow(FlowCommand::InsertText { at: FlowPos::new(c00, 0), text: "Label".into(), format: None }),
                Command::Flow(FlowCommand::InsertField { at: FlowPos::new(c01, 0), kind: FlowRunKind::FormField(chk_ff) }),
                Command::Flow(FlowCommand::InsertField { at: FlowPos::new(c10, 0), kind: FlowRunKind::FormField(dd_ff) }),
                Command::Flow(FlowCommand::InsertField { at: FlowPos::new(c11, 0), kind: FlowRunKind::FormField(disabled_ff) }),
                Command::Flow(FlowCommand::InsertField { at: FlowPos::new(p_last, 0), kind: FlowRunKind::PlainText { text: "Note".into(), placeholder: false } }),
                Command::Flow(FlowCommand::SetDocumentProtection(DocumentProtection::Forms)),
            ]).unwrap();
            cx.notify();
        });
        let (c00, c01, c10, c11, p_last) = s.with(|e, _| {
            let doc = e.flow().unwrap();
            let t = doc.body.iter().find_map(|b| match b { Block::Table(t) => Some(t), _ => None }).unwrap();
            let cell_p = |r: usize, c: usize| t.rows[r].cells[c].blocks.iter().find_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).unwrap();
            let last_p = doc.body.iter().filter_map(|b| match b { Block::Paragraph(p) => Some(p.id), _ => None }).last().unwrap();
            (cell_p(0, 0), cell_p(0, 1), cell_p(1, 0), cell_p(1, 1), last_p)
        });
        // Start inside p_first (TextInput "Alice").
        s.update(|e, w, cx| {
            e.focus_handle.focus(w, cx);
            e.set_caret(FlowPos::new(p_first, 0), false, cx);
        });
        s.settle();

        // Tab 1: skips non-form table cell c00 -> lands on c01 (CheckBox).
        s.key("tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(c01), "Forms Tab 1: skipped non-form cell {c00} to checkbox {c01}");

        // Tab 2: moves to c10 (DropDown).
        s.key("tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(c10), "Forms Tab 2: moved to dropdown {c10}");

        // Tab 3: skips disabled form field in c11 -> lands on p_last (PlainText SDT, selected all).
        s.key("tab");
        s.settle();
        let sel_last = s.with(|e, _| e.ordered_selection());
        assert_eq!(sel_last, Some((FlowPos::new(p_last, 0), FlowPos::new(p_last, 4))), "Forms Tab 3: skipped disabled {c11} to PlainText SDT {p_last} (selected)");

        // Tab 4: wraps around from last field back to p_first (TextInput "Alice", selected all).
        s.key("tab");
        s.settle();
        let sel_first = s.with(|e, _| e.ordered_selection());
        assert_eq!(sel_first, Some((FlowPos::new(p_first, 0), FlowPos::new(p_first, 5))), "Forms Tab 4: wrapped to first field {p_first} (selected)");

        // Shift+Tab 1: wraps backward from first field to last field p_last.
        s.key("shift-tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(p_last), "Forms Shift+Tab 1: wrapped back to {p_last}");

        // Shift+Tab 2: skips disabled c11 back to c10.
        s.key("shift-tab");
        s.settle();
        assert_eq!(s.with(|e, _| e.ordered_selection().map(|(a, _)| a.para)), Some(c10), "Forms Shift+Tab 2: back to {c10}");

        // Verify no '\t' was ever inserted into the non-form cell c00.
        let c00_text = s.with(|e, _| flow_command::paragraph(e.flow().unwrap(), c00).unwrap().text());
        assert_eq!(c00_text, "Label", "Forms protection: non-form cell untouched");
    }
}
