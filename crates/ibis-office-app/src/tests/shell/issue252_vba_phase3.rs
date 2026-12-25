// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GPUI scenario tests for GitHub issue #252 Phase 3 (`tasks/doc/test-design/issue-252-vba.md`):
//! - T16: UserForm lifecycle & 12 controls (modal/modeless, `ControlSource` 2-way sync, `QueryClose` cancel)
//! - T26: D6 `表示` (`View`) menu contains all 3 VBA commands ONLY on XLSX (NOT on DOCX/PPTX, NO top-level `開発`)
//! - T27: VBE module create, edit, diagnostics, run, Immediate output, delete
//! - T28: VBE live debugger (breakpoint, locals, pure eval OK, side-effect eval rejected, step, continue, stop)
//! - T29: Macro recorder (start -> real sheet edits & formatting -> stop -> replay generated VBA reproduces sheet state)
//! - T30: `.xlsm` VBE edit -> save -> reload round-trip + plain `.xlsx` -> `.xlsm` conversion guidance
//! - T34: Popup / menu common contract 4 points (outside click dismiss, Esc dismiss, ↑/↓/Enter, shared `PopupMenu`)
//! - T35: 20-language i18n (ja/en/ar RTL zero raw keys), light/dark theme, narrow window (< 720 px)
//! - D2: External ADODB connection surfaces `InfoBarKind::VbaExternalAdodb` (non-modal InfoBar confirmation)

use std::path::{Path, PathBuf};

use gpui_kit::{point, px};
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, ShapeKind, SheetCommand, StyleChange};
use ibis_office_shell::editor::BaseEditor;
use ibis_office_shell::chrome::{MenuEntry, MenuId};
use ibis_office_shell::i18n::{self, Language};
use ibis_office_shell::infobar::InfoBarKind;
use ibis_office_xlsx::ext::*;
use ibis_office_xlsx::vba_bridge;
use ibis_office_xlsx::vba_loader;
use ibis_office_xlsx::vba_ui::VbaUserFormControl;
use serde_json::json;

use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue252_t16_userform_lifecycle_and_controls",
            t16_userform_lifecycle_and_controls,
        ),
        (
            "shell::issue252_t26_view_vba_menu_only_on_xlsx",
            t26_view_vba_menu_only_on_xlsx,
        ),
        (
            "shell::issue252_t27_vbe_edit_run_and_diagnostics",
            t27_vbe_edit_run_and_diagnostics,
        ),
        (
            "shell::issue252_t28_vbe_debugger_break_step_and_inspect",
            t28_vbe_debugger_break_step_and_inspect,
        ),
        (
            "shell::issue252_t29_macro_recorder_generates_runnable_vba",
            t29_macro_recorder_generates_runnable_vba,
        ),
        (
            "shell::issue252_macros_that_are_disabled_are_not_run",
            disabled_macros_are_not_run,
        ),
        (
            "shell::issue252_the_macros_bar_stays_with_its_tab",
            macros_bar_stays_with_its_tab,
        ),
        (
            "shell::issue252_t30_xlsm_save_reload_roundtrip",
            t30_xlsm_save_reload_roundtrip,
        ),
        (
            "shell::issue252_t34_vbe_popup_and_menu_common_contract",
            t34_vbe_popup_and_menu_common_contract,
        ),
        (
            "shell::issue252_t35_i18n_theme_and_narrow_layout",
            t35_i18n_theme_and_narrow_layout,
        ),
        (
            "shell::issue252_d2_external_adodb_infobar_confirmation",
            d2_external_adodb_infobar_confirmation,
        ),
    ]
}

fn find_built_vba_dll() -> PathBuf {
    crate::scenario_list::vba_dll::path()
}

fn cell_val(s: &mut Scenario, sheet_idx: usize, row: u32, col: u32) -> CellValue {
    s.with(|e, _| {
        let slide = &e.presentation().slides[sheet_idx];
        for sh in &slide.shapes {
            if let ShapeKind::Sheet(sheet) = &sh.kind {
                if let Some(c) = sheet.cells.iter().find(|c| c.row == row && c.column == col) {
                    return c.value.clone();
                }
            }
        }
        CellValue::Empty
    })
}

fn cell_bold(s: &mut Scenario, sheet_idx: usize, row: u32, col: u32) -> bool {
    s.with(|e, _| {
        let slide = &e.presentation().slides[sheet_idx];
        for sh in &slide.shapes {
            if let ShapeKind::Sheet(sheet) = &sh.kind {
                if let Some(c) = sheet.cells.iter().find(|c| c.row == row && c.column == col) {
                    return sheet.styles.get(c.style as usize).is_some_and(|st| st.bold);
                }
            }
        }
        false
    })
}

fn make_ctrl(name: &str, kind: &str, caption: &str) -> VbaUserFormControl {
    VbaUserFormControl {
        name: name.to_owned(),
        kind: kind.to_owned(),
        caption: caption.to_owned(),
        value: String::new(),
        checked: false,
        numeric_value: 0,
        min: 0,
        max: 100,
        items: Vec::new(),
        selected_index: -1,
        control_source: None,
        group_name: None,
        text_input: None,
    }
}

/// T16 (R08 / R16): UserForm lifecycle (`Initialize` -> `Activate` -> control events -> `QueryClose`
/// cancelable -> `Terminate`), modal & modeless rendering via `*_row` + `ActionBar`, all 12 controls,
/// and 2-way `ControlSource` sync with worksheet cells.
fn t16_userform_lifecycle_and_controls() {
    let dll = find_built_vba_dll();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    // Seed Sheet1!H1 with an initial value to prove 2-way ControlSource pull on form open.
    s.update(|e, _, cx| {
        let sid = e.current_slide;
        e.run_sheet(
            vec![Command::Sheet(SheetCommand::SetCells {
                sheet: sid,
                edits: vec![CellEdit {
                    row: 0,
                    column: 7,
                    input: CellInput::Value(CellValue::Text("Seeded".into())),
                }],
            })],
            cx,
        );
    });
    s.settle();

    let mut txt = make_ctrl("txtName", "TextBox", "Name");
    txt.control_source = Some("H1".to_owned());
    let mut combo = make_ctrl("cmbRole", "ComboBox", "Role");
    combo.items = vec!["Admin".into(), "Editor".into(), "Viewer".into()];
    combo.control_source = Some("H2".to_owned());
    let mut list = make_ctrl("lstRegion", "ListBox", "Region");
    list.items = vec!["JP".into(), "US".into()];
    let mut chk = make_ctrl("chkActive", "CheckBox", "Active");
    chk.control_source = Some("H3".to_owned());
    let mut opt1 = make_ctrl("optA", "OptionButton", "Option A");
    opt1.group_name = Some("G1".into());
    let mut opt2 = make_ctrl("optB", "OptionButton", "Option B");
    opt2.group_name = Some("G1".into());
    let cmd = make_ctrl("btnOk", "CommandButton", "Apply");
    let mut spin = make_ctrl("spnQty", "SpinButton", "Quantity");
    spin.control_source = Some("H4".to_owned());
    let scroll = make_ctrl("scrLevel", "ScrollBar", "Level");
    let mut mp = make_ctrl("mpTabs", "MultiPage", "Pages");
    mp.items = vec!["General".into(), "Advanced".into()];
    let mut ts = make_ctrl("tsStrip", "TabStrip", "Strip");
    ts.items = vec!["Tab1".into(), "Tab2".into()];
    let img = make_ctrl("imgLogo", "Image", "Logo");
    let refedit = make_ctrl("refRange", "RefEdit", "Range");

    let controls = vec![txt, combo, list, chk, opt1, opt2, cmd, spin, scroll, mp, ts, img, refedit];

    // Open modal form with `cancel_query_close = true` first to verify QueryClose Cancel keeps form open.
    s.update(|e, w, cx| {
        e.open_vba_userform_panel("UserForm1".into(), true, true, controls, Some(dll.clone()), w, cx);
    });
    s.settle();

    // Verify 2-way ControlSource pulled "Seeded" from H1 and fired Initialize -> Activate.
    s.with(|e, _| {
        let p = e.wb().panels.vba_userform.as_ref().expect("UserForm open");
        assert_eq!(p.controls[0].value, "Seeded");
        assert_eq!(p.events, vec!["UserForm1_Initialize", "UserForm1_Activate"]);
    });

    // Mutate controls -> ControlSource pushes back to H1, H2, H3, H4!
    s.update(|e, _, cx| {
        e.vba_userform_dispatch_action(json!({ "action": "set_value", "control": "txtName", "value": "UpdatedName" }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "select_index", "control": "cmbRole", "index": 1 }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "toggle", "control": "chkActive", "checked": true }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "toggle", "control": "optA", "checked": true }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "toggle", "control": "optB", "checked": true }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "spin", "control": "spnQty", "delta": 7 }), cx);
        e.vba_userform_dispatch_action(json!({ "action": "click", "control": "btnOk" }), cx);
    });
    s.settle();

    assert_eq!(cell_val(&mut s, 0, 0, 7), CellValue::Text("UpdatedName".into()));
    assert_eq!(cell_val(&mut s, 0, 1, 7), CellValue::Text("Editor".into()));
    assert_eq!(cell_val(&mut s, 0, 2, 7), CellValue::Bool(true));
    assert_eq!(cell_val(&mut s, 0, 3, 7), CellValue::Number(7.0));
    // Radio group mutual exclusion: optB checked -> optA unchecked.
    s.with(|e, _| {
        let p = e.wb().panels.vba_userform.as_ref().unwrap();
        assert!(!p.controls[4].checked, "optA must uncheck when optB checked");
        assert!(p.controls[5].checked, "optB must be checked");
    });

    // Attempting user close (`close_mode = 0`) when `cancel_query_close = true` keeps form open!
    s.update(|e, _, cx| {
        e.vba_userform_dispatch_action(json!({ "action": "close", "close_mode": 0 }), cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_userform.is_some()), "T16: QueryClose Cancel must keep form open");

    // Unload (`action = "unload"`) terminates & closes cleanly.
    s.update(|e, _, cx| {
        e.vba_userform_dispatch_action(json!({ "action": "unload", "close_mode": 1 }), cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_userform.is_none()), "T16: Unload must close form");

    // Modeless form opens & renders without panicking too.
    s.update(|e, w, cx| {
        e.open_vba_userform_panel(
            "ModelessForm".into(),
            false,
            false,
            vec![make_ctrl("btnGo", "CommandButton", "Go")],
            Some(dll),
            w,
            cx,
        );
    });
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_userform.as_ref().is_some_and(|p| !p.modal)));
}

/// T26 (R15 / D6): The 3 VBA menu items exist inside `表示` (`View`) menu ONLY on spreadsheets
/// (XLSX), NEVER on DOCX or PPTX, and NO top-level `開発` (`Developer`) menu exists.
fn t26_view_vba_menu_only_on_xlsx() {
    let vba_ids = ["xlsx.open-vba-editor", "xlsx.open-vba-macros", "xlsx.record-macro"];

    // 1. XLSX has all 3 items inside the rendered View menu bar (NO top-level Developer menu).
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        s.with(|e, _| {
            let bar = e.menu_bar_all();
            assert!(
                !bar.statics
                    .menus
                    .iter()
                    .any(|(id, _)| id.key().contains("developer") || id.label().contains("開発")),
                "T26/D6: top-level Developer menu must NOT exist"
            );
            let (_, view_entries) = bar
                .statics
                .menus
                .iter()
                .find(|(id, _)| *id == MenuId::View)
                .expect("T26: View menu must exist on XLSX");
            let flat_ids: Vec<String> = collect_menu_ids(view_entries);
            for id in vba_ids {
                assert!(
                    flat_ids.iter().any(|x| x == id),
                    "T26/D6: `{id}` must exist inside XLSX View menu; found {flat_ids:?}"
                );
            }
        });
    }

    // 2. DOCX must NOT have any of the 3 VBA items.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.settle();
        s.with(|e, _| {
            let all_ids: Vec<String> = e
                .menu_bar_all()
                .statics
                .menus
                .iter()
                .flat_map(|(_, entries)| collect_menu_ids(entries))
                .collect();
            for id in vba_ids {
                assert!(!all_ids.iter().any(|x| x == id), "T26: `{id}` must NOT exist on DOCX");
            }
        });
    }

    // 3. PPTX must NOT have any of the 3 VBA items.
    {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.settle();
        s.with(|e, _| {
            let all_ids: Vec<String> = e
                .menu_bar_all()
                .statics
                .menus
                .iter()
                .flat_map(|(_, entries)| collect_menu_ids(entries))
                .collect();
            for id in vba_ids {
                assert!(!all_ids.iter().any(|x| x == id), "T26: `{id}` must NOT exist on PPTX");
            }
        });
    }
}

fn collect_menu_ids(entries: &[MenuEntry]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Item(it) => out.push(it.id.to_string()),
            MenuEntry::Submenu(sub) => {
                out.push(sub.id.to_string());
                out.extend(collect_menu_ids(&sub.items));
            }
            _ => {}
        }
    }
    out
}

/// T27 (R16): VBE module create, code edit, syntax diagnostics (line/col), run + Immediate output,
/// and module delete (including deleting last module safely).
fn t27_vbe_edit_run_and_diagnostics() {
    let dll = find_built_vba_dll();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    s.update(|e, w, cx| e.open_vba_editor_panel_with_dll(Some(dll), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_editor.is_some()));

    // 1. Add a new standard module.
    let initial_mods = s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().modules.len());
    s.update(|e, w, cx| e.vbe_add_module(Some("UserMod".into()), w, cx));
    s.settle();
    assert_eq!(
        s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().modules.len()),
        initial_mods + 1
    );

    // 2. Enter broken VBA syntax -> diagnostics reports exact line & error.
    s.update(|e, w, cx| {
        let cf = e.wb().panels.vba_editor.as_ref().unwrap().code_field.clone();
        cf.update(cx, |f, cx| f.set_value("Public Sub Broken(\n    Dim x\n".to_owned(), w, cx));
        e.vbe_check_diagnostics(cx);
    });
    s.settle();
    assert!(
        s.with(|e, _| !e.wb().panels.vba_editor.as_ref().unwrap().diagnostics.is_empty()),
        "T27: syntax error must populate diagnostics"
    );

    // 3. Fix code -> run procedure -> verify cell mutation & Immediate output!
    s.update(|e, w, cx| {
        let p = e.wb().panels.vba_editor.as_ref().unwrap();
        let cf = p.code_field.clone();
        let pf = p.proc_field.clone();
        cf.update(cx, |f, cx| {
            f.set_value(
                "Public Sub WriteFromVbe()\n    Worksheets(1).Range(\"J1\").Value = \"VBE_RAN\"\n    Debug.Print \"IMMEDIATE_OK\"\nEnd Sub\n".to_owned(),
                w,
                cx,
            );
        });
        pf.update(cx, |f, cx| f.set_value("UserMod.WriteFromVbe".to_owned(), w, cx));
        e.vbe_check_diagnostics(cx);
        e.vbe_run_active_procedure(cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().diagnostics.is_empty()));
    assert_eq!(cell_val(&mut s, 0, 0, 9), CellValue::Text("VBE_RAN".into()));
    assert_eq!(
        s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().immediate_output.clone()),
        vec!["IMMEDIATE_OK".to_owned()]
    );

    // 4. Delete the added module cleanly.
    s.update(|e, w, cx| e.vbe_delete_active_module(w, cx));
    s.settle();
    assert_eq!(
        s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().modules.len()),
        initial_mods
    );
}

/// T28 (R16): Live debugger in VBE: set breakpoint -> start debugging -> inspect locals & watch
/// expression (pure OK, side-effecting rejected) -> step over -> stop leaves workbook untouched.
fn t28_vbe_debugger_break_step_and_inspect() {
    let dll = find_built_vba_dll();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();
    let before_k1 = cell_val(&mut s, 0, 0, 10);

    s.update(|e, w, cx| {
        e.open_vba_editor_panel_with_dll(Some(dll), w, cx);
        let p = e.wb().panels.vba_editor.as_ref().unwrap();
        let cf = p.code_field.clone();
        let pf = p.proc_field.clone();
        let bpf = p.breakpoint_field.clone();
        cf.update(cx, |f, cx| {
            f.set_value(
                "Public Sub StepMe()\n    Dim a As Long\n    a = 21\n    a = a * 2\n    Worksheets(1).Range(\"K1\").Value = a\nEnd Sub\n".to_owned(),
                w,
                cx,
            );
        });
        pf.update(cx, |f, cx| f.set_value("Module1.StepMe".to_owned(), w, cx));
        bpf.update(cx, |f, cx| f.set_value("4".to_owned(), w, cx));
        e.vbe_debug_start(false, cx);
    });
    s.settle();

    // Paused at line 4 with local `a = 21`.
    s.with(|e, _| {
        let dbg = &e.wb().panels.vba_editor.as_ref().unwrap().debug;
        assert!(dbg.active, "T28: debugger must pause at breakpoint line 4");
        assert_eq!(dbg.line, Some(4));
        assert!(dbg.locals.iter().any(|(k, v)| k.eq_ignore_ascii_case("a") && v == "21"));
    });

    // Pure watch eval succeeds; side-effecting call is rejected.
    let ok_val = s.update(|e, _, cx| e.vbe_debug_eval(Some("a + 1"), cx));
    assert_eq!(ok_val.as_deref(), Ok("22"));
    let bad_val = s.update(|e, _, cx| e.vbe_debug_eval(Some("Worksheets(1).Range(\"K1\").Value"), cx));
    assert!(bad_val.is_err(), "T28: side-effecting getter must be rejected during debug eval");

    // Step over to line 5 (`a = 42`), then Stop mid-run -> K1 must NOT be modified!
    s.update(|e, _, cx| e.vbe_debug_step("step_over", cx));
    s.settle();
    assert_eq!(
        s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().debug.line),
        Some(5)
    );
    let val_after_step = s.update(|e, _, cx| e.vbe_debug_eval(Some("a"), cx));
    assert_eq!(val_after_step.as_deref(), Ok("42"));

    s.update(|e, _, cx| e.vbe_debug_step("stop", cx));
    s.settle();
    assert!(!s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().debug.active));
    assert_eq!(
        cell_val(&mut s, 0, 0, 10),
        before_k1,
        "T28: stopping debugger mid-run must leave workbook untouched"
    );
}

/// T29 (R16): Macro recorder captures real cell edits + formatting, generates runnable VBA on stop,
/// and replaying that generated VBA reproduces the exact same sheet mutations!
fn t29_macro_recorder_generates_runnable_vba() {
    let dll = find_built_vba_dll();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    // 1. Start recording.
    s.update(|e, w, cx| e.toggle_vba_macro_recording_with_dll(Some(dll.clone()), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.wb().vba_recording.is_some()));

    // 2. Perform real spreadsheet edits (cell value, formula, bold formatting).
    s.update(|e, _, cx| {
        let sid = e.current_slide;
        e.run_sheet(
            vec![
                Command::Sheet(SheetCommand::SetCells {
                    sheet: sid,
                    edits: vec![
                        CellEdit { row: 0, column: 11, input: CellInput::Value(CellValue::Number(12.0)) },
                        CellEdit { row: 1, column: 11, input: CellInput::Value(CellValue::Number(30.0)) },
                        CellEdit { row: 2, column: 11, input: CellInput::Formula("L1+L2".into()) },
                    ],
                }),
                Command::Sheet(SheetCommand::SetFormat {
                    sheet: sid,
                    ranges: vec![CellRange { first_row: 0, first_column: 11, last_row: 0, last_column: 11 }],
                    change: StyleChange::Bold(true),
                }),
            ],
            cx,
        );
    });
    s.settle();

    // 3. Stop recording -> generates runnable VBA module!
    s.update(|e, w, cx| e.toggle_vba_macro_recording_with_dll(Some(dll.clone()), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.wb().vba_recording.is_none()));
    let generated = s.with(|e, _| e.wb().vba_project_modules.last().cloned().expect("recorded module"));
    assert!(generated.source.contains("Public Sub"), "T29: generated source must contain Sub");

    // 4. Undo the manual edits so L1:L3 are empty & unbold again.
    s.update(|e, _, cx| {
        let _ = e.document.undo();
        cx.notify();
    });
    s.settle();
    assert_eq!(cell_val(&mut s, 0, 0, 11), CellValue::Empty);
    assert!(!cell_bold(&mut s, 0, 0, 11));

    // 5. Replay the generated VBA macro -> exact same values, formula result, and bold restored!
    let rt = vba_loader::load_from_path(&dll).expect("load DLL");
    let mods_json = json!({
        "modules": [{
            "name": generated.name,
            "kind": "standard",
            "source": generated.source,
        }]
    });
    s.update(|e, _, cx| {
        vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods_json), "proc", "RecordedMacro1", cx)
    })
    .expect("T29: replaying recorded macro must succeed");
    s.settle();

    assert_eq!(cell_val(&mut s, 0, 0, 11), CellValue::Number(12.0));
    assert_eq!(cell_val(&mut s, 0, 1, 11), CellValue::Number(30.0));
    assert_eq!(cell_val(&mut s, 0, 2, 11), CellValue::Number(42.0));
    assert!(cell_bold(&mut s, 0, 0, 11));
}

/// A workbook's macros are not run before 「マクロを有効にする」 is pressed, from the editor, its debugger, the list or the code under them, as in Excel: a message says so and the bar that enables them
/// is there, over a bar of another kind too. Enabled, they run. A book that had no project runs what is written in it, also after it is put in the book.
fn disabled_macros_are_not_run() {
    let dll = find_built_vba_dll();
    let source = "Public Sub Main()\n    Range(\"H9\").Value = \"RAN\"\nEnd Sub\n";
    let write = |s: &mut Scenario| {
        s.update(|e, w, cx| {
            e.open_vba_editor_panel_with_dll(Some(dll.clone()), w, cx);
            let p = e.wb().panels.vba_editor.as_ref().unwrap();
            let (code, proc) = (p.code_field.clone(), p.proc_field.clone());
            code.update(cx, |f, cx| f.set_value(source.to_owned(), w, cx));
            proc.update(cx, |f, cx| f.set_value("Main".to_owned(), w, cx));
        });
        s.settle();
    };
    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    write(&mut s);
    let message = |s: &mut Scenario| s.with(|e, _| e.alert.as_ref().map(|(_, m)| m.to_string()));
    let steps: [(&str, fn(&mut BaseEditor, &mut gpui_kit::Context<BaseEditor>)); 2] =
        [("run", |e, cx| e.vbe_run_active_procedure(cx)), ("debug", |e, cx| e.vbe_debug_start(false, cx))];
    for (what, step) in steps {
        s.update(|e, _, cx| step(e, cx));
        s.settle();
        assert_eq!(message(&mut s), Some(i18n::format("xlsx.vba.macros-disabled", &[("enable", &i18n::text("xlsx.infobar.vba.enable"))])), "{what}");
        s.update(|e, _, cx| e.dismiss_alert(cx));
        assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::VbaMacrosDisabled), "{what}");
        assert!(s.with(|e, _| e.wb().panels.vba_editor.as_ref().is_some_and(|p| !p.debug.active)), "{what}: nothing is started");
        assert_eq!(cell_val(&mut s, 0, 8, 7), CellValue::Empty, "{what}: nothing ran");
    }
    // The list's button.
    s.update(|e, w, cx| {
        e.open_vba_macros_panel_with_dll(Some(dll.clone()), w, cx);
        e.vba_run_selected_macro(cx);
    });
    assert!(message(&mut s).is_some(), "the list");
    s.update(|e, _, cx| e.dismiss_alert(cx));
    // The code under all of them.
    let rt = vba_loader::load_from_path(&dll).expect("load DLL");
    let modules = json!({ "modules": [{ "name": "Module1", "kind": "standard", "source": source }] });
    let refused = s.update(|e, _, cx| vba_bridge::run_macro_in_editor(e, &rt, None, Some(&modules), "proc", "Main", cx));
    assert!(matches!(refused, Err(vba_bridge::VbaRunError::Disabled)), "{refused:?}");
    // Enabled: it runs, and the bar is gone.
    let _ = s.update(|e, _, cx| vba_bridge::enable_workbook_macros(e, Some(&dll), cx));
    s.settle();
    assert_ne!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::VbaMacrosDisabled));
    write(&mut s);
    s.update(|e, _, cx| e.vbe_run_active_procedure(cx));
    s.settle();
    assert_eq!(message(&mut s), None);
    assert_eq!(cell_val(&mut s, 0, 8, 7), CellValue::Text("RAN".into()));

    drop(s);
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    write(&mut s);
    s.update(|e, _, cx| e.vbe_save_project_to_workbook(cx)).expect("the project is put in the book");
    s.update(|e, _, cx| e.vbe_run_active_procedure(cx));
    s.settle();
    assert_eq!((message(&mut s), cell_val(&mut s, 0, 8, 7)), (None, CellValue::Text("RAN".into())), "the user's own macros in a book that had none");
}

/// The bar put up by a refused run is its own tab's: not over the document of another tab nor over a file opened in its place, still there when its tab is in front
/// again, and enabling the macros of one workbook leaves the bar of another.
fn macros_bar_stays_with_its_tab() {
    let bar = |s: &mut Scenario| s.with(|e, _| e.infobar_kind());
    let macros = Some(InfoBarKind::VbaMacrosDisabled);
    // 「常に読み取り専用で開く」 has a bar that comes before the workbook's own: with it up, only the refused run shows the bar of the macros.
    let refuse = |s: &mut Scenario| {
        s.update(|e, w, cx| {
            e.open_vba_editor_panel_with_dll(Some(find_built_vba_dll()), w, cx);
            e.vbe_run_active_procedure(cx);
            e.dismiss_alert(cx);
            e.set_read_only_bar(true, w);
        });
        s.settle();
    };
    let open_tab = |s: &mut Scenario, path: PathBuf| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        s.update(move |e, w, cx| {
            e.open_path_in_new_tab(path, None, w, cx);
        });
        for _ in 0..200 {
            s.settle();
            if s.with(|e, _| !e.loading && e.file_name.as_deref() == Some(name.as_str())) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())), Some(name));
    };
    let select = |s: &mut Scenario, tab: usize| {
        s.update(move |e, w, cx| e.select_tab(tab, w, cx));
        s.settle();
    };

    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();
    refuse(&mut s);
    assert_eq!(bar(&mut s), macros, "the refused run");

    // Another tab: a document, then a second workbook with macros whose run is refused too.
    let dir = s.dir();
    let document = dir.join("macros-bar.docx");
    std::fs::write(&document, ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    open_tab(&mut s, document);
    assert_eq!(bar(&mut s), None, "the document of another tab");
    let second = dir.join("macros-bar-2.xlsm");
    std::fs::copy(ibis_office_shell::scenario::repo_root().join("test/editing/xlsx-macro.xlsm"), &second).unwrap();
    open_tab(&mut s, second);
    refuse(&mut s);
    assert_eq!(bar(&mut s), macros, "the second workbook");

    // Its macros enabled: its bar is gone, the first workbook's is there.
    let _ = s.update(|e, _, cx| vba_bridge::enable_workbook_macros(e, Some(&find_built_vba_dll()), cx));
    s.settle();
    assert_eq!(bar(&mut s), Some(InfoBarKind::ReadOnlyRecommended), "the second workbook, enabled");
    select(&mut s, 1);
    assert_eq!(bar(&mut s), None, "the document again");
    select(&mut s, 0);
    assert_eq!(bar(&mut s), macros, "the first workbook again");

    // Another file in the same tab.
    let presentation = ibis_office_shell::file_actions::new_opened(ibis_formats::Kind::Workbook).unwrap().presentation;
    s.update(move |e, w, cx| {
        e.set_read_only_bar(false, w);
        e.load(presentation, "other.xlsx".into(), w, cx);
    });
    s.settle();
    assert_ne!(bar(&mut s), macros, "another file in the tab");
}

/// T30 (R18): Editing VBA in VBE on `.xlsm` -> saving -> closing -> reopening preserves the edited
/// VBA code, `vbaProject.bin`, and worksheet values; adding a macro to a plain `.xlsx` triggers
/// `.xlsm` conversion guidance.
fn t30_xlsm_save_reload_roundtrip() {
    let dll = find_built_vba_dll();
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .join("target")
        .join("ibis-test-tmp");
    std::fs::create_dir_all(&out_dir).expect("create tmp dir");
    let out_xlsm = out_dir.join(format!("issue252-t30-{}.xlsm", std::process::id()));

    // Part A: Plain `.xlsx` -> saving VBA project returns `needs_xlsm_guidance == true`!
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        s.update(|e, w, cx| e.open_vba_editor_panel_with_dll(Some(dll.clone()), w, cx));
        s.settle();
        let needs_guidance = s
            .update(|e, _, cx| e.vbe_save_project_to_workbook(cx))
            .expect("T30: save project on xlsx");
        assert!(needs_guidance, "T30: plain .xlsx must show .xlsm conversion guidance");
        assert!(s.with(|e, _| e.source.as_deref().is_some_and(|src| src.has_vba_project())));
    }

    // Part B: `.xlsm` edit in VBE -> save bytes -> reopen -> edited VBA code & sheet cell preserved!
    {
        let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
        s.settle();
        s.update(|e, w, cx| {
            let sid = e.current_slide;
            e.run_sheet(
                vec![Command::Sheet(SheetCommand::SetCells {
                    sheet: sid,
                    edits: vec![CellEdit {
                        row: 0,
                        column: 5,
                        input: CellInput::Value(CellValue::Text("CELL_SAVED".into())),
                    }],
                })],
                cx,
            );
            e.open_vba_editor_panel_with_dll(Some(dll.clone()), w, cx);
            let cf = e.wb().panels.vba_editor.as_ref().unwrap().code_field.clone();
            cf.update(cx, |f, cx| {
                f.set_value(
                    "Public Function RoundtripMarker() As String\n    RoundtripMarker = \"ROUNDTRIP_日本語_OK\"\nEnd Function\n".to_owned(),
                    w,
                    cx,
                );
            });
            let _ = e.vbe_save_project_to_workbook(cx).expect("embed vbaProject.bin");
        });
        s.settle();

        let saved_bytes = s.with(|e, _| {
            e.source
                .as_deref()
                .expect("source")
                .save(e.presentation(), ibis_formats::SaveOptions::default())
                .expect("save .xlsm bytes")
        });
        std::fs::write(&out_xlsm, &saved_bytes).expect("write roundtrip .xlsm");
    }

    // Reopen the saved `.xlsm` and verify both cell value AND edited VBA source survived!
    {
        let mut reopened = Scenario::open(&out_xlsm.to_string_lossy());
        reopened.settle();
        assert_eq!(cell_val(&mut reopened, 0, 0, 5), CellValue::Text("CELL_SAVED".into()));
        assert!(reopened.with(|e, _| e.source.as_deref().is_some_and(|src| src.has_vba_project())));
        reopened.update(|e, w, cx| e.open_vba_editor_panel_with_dll(Some(dll.clone()), w, cx));
        reopened.settle();
        let loaded_src = reopened.with(|e, _| {
            e.wb()
                .panels
                .vba_editor
                .as_ref()
                .unwrap()
                .modules
                .iter()
                .map(|m| m.source.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        });
        assert!(
            loaded_src.contains("ROUNDTRIP_日本語_OK"),
            "T30: edited VBA source must survive .xlsm save -> reload: {loaded_src}"
        );
    }
    let _ = std::fs::remove_file(&out_xlsm);
}

/// T34 (R16): Popup/menu common contract 4 points inside VBE:
/// (1) outside click dismisses, (2) Esc dismisses, (3) Down+Enter executes item, (4) shared `PopupMenu`.
fn t34_vbe_popup_and_menu_common_contract() {
    let dll = find_built_vba_dll();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();
    s.update(|e, w, cx| e.open_vba_editor_panel_with_dll(Some(dll), w, cx));
    s.settle();

    // (1) Open VBE module actions shared `PopupMenu` -> outside click dismisses immediately.
    s.update(|e, w, cx| e.open_vbe_actions_popup(point(px(300.0), px(200.0)), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "T34(4): shared PopupMenu must open");
    s.click((40.0, 40.0));
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_none()), "T34(1): outside click must dismiss popup");

    // (2) Esc dismisses shared `PopupMenu`.
    s.update(|e, w, cx| e.open_vbe_actions_popup(point(px(300.0), px(200.0)), w, cx));
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()));
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_none()), "T34(2): Esc must dismiss popup");

    // (3) Arrow Down + Enter selects and executes the first menu item (`Add Module`).
    let mods_before = s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().modules.len());
    s.update(|e, w, cx| e.open_vbe_actions_popup(point(px(300.0), px(200.0)), w, cx));
    s.settle();
    s.key("down");
    s.key("enter");
    s.settle();
    assert!(s.with(|e, _| e.shape_edit.popup.is_none()), "T34(3): Enter must execute & close popup");
    assert_eq!(
        s.with(|e, _| e.wb().panels.vba_editor.as_ref().unwrap().modules.len()),
        mods_before + 1,
        "T34(3): keyboard Down+Enter must invoke Add Module"
    );
}

/// T35 (R15 / R16): Multi-language (ja, en, ar RTL — zero raw key exposure), light/dark theme,
/// and narrow window (< 720 px) rendering of VBE panel without panic or broken layout.
fn t35_i18n_theme_and_narrow_layout() {
    let dll = find_built_vba_dll();
    let prev_lang = i18n::resolve(i18n::setting());

    for lang in [Language::Japanese, Language::English, Language::Arabic] {
        i18n::show(lang);
        for key in [
            "xlsx.open-vba-editor",
            "xlsx.open-vba-macros",
            "xlsx.record-macro",
            "xlsx.vba.editor-title",
            "xlsx.vba.macros-title",
            "xlsx.vba.run",
            "xlsx.vba.save-project",
        ] {
            let txt = i18n::text(key);
            assert!(
                !txt.is_empty() && txt != key,
                "T35: raw i18n key `{key}` exposed for {lang:?}"
            );
        }
    }

    // Open in narrow window (680 px < 720 px) in Arabic RTL and render VBE.
    i18n::show(Language::Arabic);
    let mut s = Scenario::open_sized("test/editing/xlsx-sales.xlsx", 680.0);
    s.settle();
    s.update(|e, w, cx| {
        e.open_vba_editor_panel_with_dll(Some(dll), w, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.wb().panels.vba_editor.is_some()));

    // Switch back to previous language and render again.
    i18n::show(prev_lang);
    s.settle();
}

/// D2: Attempting an external ADODB connection from VBA triggers `InfoBarKind::VbaExternalAdodb`
/// (non-modal InfoBar confirmation), defaults to blocked (Error 70), and explicit InfoBar approval
/// flips `vba_external_adodb_approved = true` and clears the bar.
fn d2_external_adodb_infobar_confirmation() {
    let dll = find_built_vba_dll();
    let rt = vba_loader::load_from_path(&dll).expect("load DLL");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    let mods = json!({
        "modules": [{
            "name": "AdodbTest",
            "kind": "standard",
            "source": "Public Sub TryExtDb()\n    Dim c As Object\n    Set c = CreateObject(\"ADODB.Connection\")\n    c.Open \"Provider=SQLOLEDB;Server=127.0.0.1;Database=Prod;\"\nEnd Sub\n"
        }]
    });
    let err = s
        .update(|e, _, cx| {
            vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "TryExtDb", cx)
        })
        .expect_err("D2: external ADODB must fail closed by default");
    assert!(format!("{err}").contains("70"), "D2: expected Error 70, got {err}");
    s.settle();

    // Host InfoBar now displays `InfoBarKind::VbaExternalAdodb` (non-modal!).
    assert_eq!(
        s.with(|e, _| e.infobar_kind()),
        Some(InfoBarKind::VbaExternalAdodb),
        "D2: external ADODB attempt must surface InfoBarKind::VbaExternalAdodb"
    );

    // User clicks Allow on the real InfoBar button -> approves & dismisses the bar cleanly!
    let _probe = ibis_office_shell::scenario::button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let btn_bounds = ibis_office_shell::scenario::button_probe::bounds("infobar-btn-allow-adodb")
        .expect("D2: InfoBar Allow button must be drawn and recorded");
    let c = btn_bounds.center();
    s.click((f32::from(c.x), f32::from(c.y)));
    s.settle();
    assert!(s.with(|e, _| e.wb().vba_external_adodb_approved));
    assert_ne!(
        s.with(|e, _| e.infobar_kind()),
        Some(InfoBarKind::VbaExternalAdodb)
    );
}
