// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GPUI scenarios for GitHub issue #252 Phase 2 (`tasks/doc/test-design/issue-252-vba.md`:
//! T15, T17 [9-case pairwise], T18, T31, T32, T33).

use std::path::{Path, PathBuf};

use crate::shell::infobar::InfoBarKind;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellValue, Command, ShapeKind, SheetCommand, SheetProtection};
use ibis_office_xlsx::ext::*;
use ibis_office_xlsx::vba_bridge::{self, VbaRunError};
use ibis_office_xlsx::vba_loader::{self, VbaCallError};
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue252_t15_macro_execution_single_undo_and_untouched_invariants",
            t15_macro_execution_single_undo_and_untouched_invariants,
        ),
        (
            "shell::issue252_t17_execution_state_pairwise",
            t17_execution_state_pairwise,
        ),
        (
            "shell::issue252_t18_auto_macros_blocked_by_default_until_user_enables",
            t18_auto_macros_blocked_by_default_until_user_enables,
        ),
        (
            "shell::issue252_t31_export_without_macros_non_regression",
            t31_export_without_macros_non_regression,
        ),
        (
            "shell::issue252_t32_ime_pending_cell_edit_before_macro",
            t32_ime_pending_cell_edit_before_macro,
        ),
        (
            "shell::issue252_t33_edge_cases_empty_readonly_protected",
            t33_edge_cases_empty_readonly_protected,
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

fn sheet_count(s: &mut Scenario) -> usize {
    s.with(|e, _| e.presentation().slides.len())
}

fn col_widths(s: &mut Scenario, sheet_idx: usize) -> Vec<i64> {
    s.with(|e, _| {
        let slide = &e.presentation().slides[sheet_idx];
        for sh in &slide.shapes {
            if let ShapeKind::Sheet(sheet) = &sh.kind {
                return sheet.columns.clone();
            }
        }
        Vec::new()
    })
}

/// T15 (R09): One macro run mutating multiple cells, formatting, a formula, row insertion, and a
/// newly added sheet produces EXACTLY ONE Undo step. Undo restores every cell/sheet/format
/// identically; Redo reapplies everything; untouched cells and column widths remain unchanged.
fn t15_macro_execution_single_undo_and_untouched_invariants() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    // Record exact pre-macro baseline of cells, sheet count, untouched cell, and column widths.
    let before_sheets = sheet_count(&mut s);
    let before_a1 = cell_val(&mut s, 0, 0, 0);
    let before_z1 = cell_val(&mut s, 0, 0, 25);
    let before_widths = col_widths(&mut s, 0);
    let before_h5 = cell_val(&mut s, 0, 4, 7);

    let mods = json!({
        "modules": [{
            "name": "BatchMacro",
            "kind": "standard",
            "source": r#"
Public Sub MultiEdit()
    Dim ws As Object
    Set ws = Worksheets(1)
    ws.Range("F1").Value = 100
    ws.Range("F2").Value = 250
    ws.Range("F3").Formula = "=F1+F2"
    ws.Range("F1").Font.Bold = True
    ws.Rows(20).Insert
    Dim ws2 As Object
    Set ws2 = Worksheets.Add
    ws2.Name = "MacroOut"
    ws2.Range("A1").Value = "Done"
End Sub
"#
        }]
    });

    let outcome = s
        .update(|e, _, cx| {
            vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "MultiEdit", cx)
        })
        .expect("T15: MultiEdit must succeed");
    assert!(outcome.mutations_applied >= 5);
    s.settle();

    // Verify mutations took effect across both sheets and style + formula (the added sheet is before the active one, as in Excel).
    assert_eq!(cell_val(&mut s, 1, 0, 5), CellValue::Number(100.0));
    assert_eq!(cell_val(&mut s, 1, 1, 5), CellValue::Number(250.0));
    assert_eq!(cell_val(&mut s, 1, 2, 5), CellValue::Number(350.0));
    assert!(cell_bold(&mut s, 1, 0, 5));
    assert_eq!(sheet_count(&mut s), before_sheets + 1);
    assert_eq!(cell_val(&mut s, 0, 0, 0), CellValue::Text("Done".into()));

    // Untouched cells & column widths are invariant.
    assert_eq!(cell_val(&mut s, 1, 0, 0), before_a1);
    assert_eq!(cell_val(&mut s, 1, 0, 25), before_z1);
    assert_eq!(cell_val(&mut s, 1, 4, 7), before_h5);
    assert_eq!(col_widths(&mut s, 1), before_widths);

    // EXACTLY ONE Undo step reverts ALL mutations (both sheets, style, formula, row insert)!
    let undone = s.update(|e, _, cx| {
        let ok = e.document.undo();
        cx.notify();
        ok
    });
    assert!(undone, "T15: document.undo() must succeed");
    s.settle();

    assert_eq!(sheet_count(&mut s), before_sheets, "T15: 1 Undo must remove added sheet");
    assert_eq!(cell_val(&mut s, 0, 0, 5), CellValue::Empty, "T15: 1 Undo must clear F1");
    assert_eq!(cell_val(&mut s, 0, 2, 5), CellValue::Empty, "T15: 1 Undo must clear F3");
    assert!(!cell_bold(&mut s, 0, 0, 5), "T15: 1 Undo must revert F1 bold");
    assert!(
        !s.with(|e, _| e.document.can_undo()),
        "T15: entire macro execution must consume EXACTLY 1 Undo step"
    );

    // Redo restores all macro mutations cleanly.
    let redone = s.update(|e, _, cx| {
        let ok = e.document.redo();
        cx.notify();
        ok
    });
    assert!(redone, "T15: Redo must succeed");
    s.settle();
    assert_eq!(sheet_count(&mut s), before_sheets + 1);
    assert_eq!(cell_val(&mut s, 1, 2, 5), CellValue::Number(350.0));
    assert!(cell_bold(&mut s, 1, 0, 5));
    assert_eq!(cell_val(&mut s, 0, 0, 0), CellValue::Text("Done".into()));
}

/// T17 (R08 / R09): Pairwise P2 (9 combinations) of workbook kind (plain / xlsm / protected) ×
/// target (value / style / formula) × outcome (success / runtime error / budget exceeded).
/// On any error or budget overflow, ZERO partial mutations leak and Undo history stays intact.
fn t17_execution_state_pairwise() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load ibis_vba DLL");

    #[derive(Clone, Copy)]
    enum WbKind {
        Plain,
        Xlsm,
        Protected,
    }
    #[derive(Clone, Copy)]
    enum Target {
        Value,
        Style,
        Formula,
    }
    #[derive(Clone, Copy)]
    enum Outcome {
        Success,
        RuntimeError,
        BudgetExceeded,
    }

    // Covering array of 9 pairs spanning every (WbKind, Target), (WbKind, Outcome), (Target, Outcome).
    let pairs = [
        (WbKind::Plain, Target::Value, Outcome::Success),
        (WbKind::Plain, Target::Style, Outcome::RuntimeError),
        (WbKind::Plain, Target::Formula, Outcome::BudgetExceeded),
        (WbKind::Xlsm, Target::Value, Outcome::RuntimeError),
        (WbKind::Xlsm, Target::Style, Outcome::BudgetExceeded),
        (WbKind::Xlsm, Target::Formula, Outcome::Success),
        (WbKind::Protected, Target::Value, Outcome::BudgetExceeded),
        (WbKind::Protected, Target::Style, Outcome::Success),
        (WbKind::Protected, Target::Formula, Outcome::RuntimeError),
    ];

    for (idx, (wb_kind, target, outcome)) in pairs.into_iter().enumerate() {
        let fixture = match wb_kind {
            WbKind::Xlsm => "test/editing/xlsx-macro.xlsm",
            WbKind::Plain | WbKind::Protected => "test/editing/xlsx-sales.xlsx",
        };
        let mut s = Scenario::open(fixture);
        s.settle();

        // The workbook's own macros are enabled, as by the bar's button: a disabled one's are not run (#252).
        if matches!(wb_kind, WbKind::Xlsm) {
            let _ = s.update(|e, _, cx| vba_bridge::enable_workbook_macros(e, Some(&find_built_vba_dll()), cx));
            s.settle();
        }

        if matches!(wb_kind, WbKind::Protected) {
            s.update(|e, _, cx| {
                let sid = e.presentation().slides[0].id;
                e.document
                    .execute(vec![Command::Sheet(SheetCommand::SetProtection {
                        sheet: sid,
                        protection: Some(SheetProtection::default()),
                    })])
                    .expect("protect sheet");
                cx.notify();
            });
            s.settle();
        }

        let before_g1 = cell_val(&mut s, 0, 0, 6);
        let before_g1_bold = cell_bold(&mut s, 0, 0, 6);
        let before_can_undo = s.with(|e, _| e.document.can_undo());

        let mutation_stmt = match target {
            Target::Value => "Worksheets(1).Range(\"G1\").Value = 777",
            Target::Style => "Worksheets(1).Range(\"G1\").Font.Bold = True",
            Target::Formula => "Worksheets(1).Range(\"G1\").Formula = \"=40+2\"",
        };
        let tail_stmt = match outcome {
            Outcome::Success => "",
            Outcome::RuntimeError => "Err.Raise 11, , \"forced division by zero\"",
            Outcome::BudgetExceeded => "Dim k As Long\nDo\n    k = k + 1\nLoop",
        };
        let src = format!("Public Sub Pair()\n    {mutation_stmt}\n    {tail_stmt}\nEnd Sub\n");
        let mods = json!({
            "modules": [{ "name": "PairMod", "kind": "standard", "source": src }]
        });

        let res = s.update(|e, _, cx| {
            vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "Pair", cx)
        });

        // Protected sheet always rejects locked cell writes with Error 1004; RuntimeError and
        // BudgetExceeded always fail atomically with zero partial mutations leaked!
        let must_fail = matches!(wb_kind, WbKind::Protected)
            || matches!(outcome, Outcome::RuntimeError | Outcome::BudgetExceeded);

        if must_fail {
            assert!(
                res.is_err(),
                "T17 case {idx}: expected failure, got {res:?}"
            );
            assert_eq!(
                cell_val(&mut s, 0, 0, 6),
                before_g1,
                "T17 case {idx}: failed macro must NOT leak partial value writes"
            );
            assert_eq!(
                cell_bold(&mut s, 0, 0, 6),
                before_g1_bold,
                "T17 case {idx}: failed macro must NOT leak partial style writes"
            );
            assert_eq!(
                s.with(|e, _| e.document.can_undo()),
                before_can_undo,
                "T17 case {idx}: failed macro must NOT corrupt Undo stack"
            );
        } else {
            res.unwrap_or_else(|e| panic!("T17 case {idx}: expected success, got {e}"));
            match target {
                Target::Value => assert_eq!(cell_val(&mut s, 0, 0, 6), CellValue::Number(777.0)),
                Target::Style => assert!(cell_bold(&mut s, 0, 0, 6)),
                Target::Formula => assert_eq!(cell_val(&mut s, 0, 0, 6), CellValue::Number(42.0)),
            }
            assert!(s.with(|e, _| e.document.can_undo()));
        }
    }
}

/// T18 (R10): Opening `.xlsm` keeps macros disabled by default, shows `InfoBarKind::VbaMacrosDisabled`,
/// leaves `ibis_vba.dll` unloaded, and does NOT execute `Workbook_Open` / `Auto_Open`. Only an
/// explicit user trigger enables macros, loads the DLL, clears the InfoBar, and runs auto-macros ONCE.
fn t18_auto_macros_blocked_by_default_until_user_enables() {
    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();

    // 1. Default open state: InfoBar shown, macros disabled, DLL NOT loaded!
    assert_eq!(
        s.with(|e, _| e.infobar_kind()),
        Some(InfoBarKind::VbaMacrosDisabled),
        "T18: opening .xlsm must show VbaMacrosDisabled InfoBar"
    );
    assert!(
        !s.with(|e, _| e.wb().vba_macros_enabled),
        "T18: macros must be disabled by default on open"
    );
    assert!(
        !vba_loader::is_loaded(),
        "T18: opening .xlsm must NOT load global ibis_vba.dll"
    );

    // 2. Explicit user action ("Enable Macros") loads DLL, clears InfoBar, enables session.
    let dll = find_built_vba_dll();
    let _enable_res = s.update(|e, _, cx| {
        vba_bridge::enable_workbook_macros(e, Some(&dll), cx)
    });
    s.settle();

    assert!(
        s.with(|e, _| e.wb().vba_macros_enabled),
        "T18: clicking Enable Macros must enable workbook macros"
    );
    assert_ne!(
        s.with(|e, _| e.infobar_kind()),
        Some(InfoBarKind::VbaMacrosDisabled),
        "T18: VbaMacrosDisabled InfoBar must disappear once enabled"
    );

    // 3. Also verify `mode = "auto_open"` runs both `Workbook_Open` AND `Auto_Open` exactly once.
    let rt = vba_loader::load_from_path(&dll).expect("load DLL");
    let auto_mods = json!({
        "modules": [
            {
                "name": "ThisWorkbook",
                "kind": "workbook",
                "source": "Private Sub Workbook_Open()\n    Worksheets(1).Range(\"H1\").Value = \"WB_OPEN\"\nEnd Sub\n"
            },
            {
                "name": "Module1",
                "kind": "standard",
                "source": "Public Sub Auto_Open()\n    Worksheets(1).Range(\"H2\").Value = \"AUTO_OPEN\"\nEnd Sub\n"
            }
        ]
    });
    let outcome = s
        .update(|e, _, cx| {
            vba_bridge::run_macro_in_editor(e, &rt, None, Some(&auto_mods), "auto_open", "", cx)
        })
        .expect("T18: auto_open run");
    assert_eq!(
        outcome.auto_macros_run,
        vec!["Workbook_Open".to_owned(), "Module1.Auto_Open".to_owned()]
    );
    assert_eq!(cell_val(&mut s, 0, 0, 7), CellValue::Text("WB_OPEN".into()));
    assert_eq!(cell_val(&mut s, 0, 1, 7), CellValue::Text("AUTO_OPEN".into()));
}

/// T31 (R18): Exporting `.xlsm` without macros (`.xlsx`) strips `vbaProject.bin` completely;
/// reopening the `.xlsx` shows NO macro InfoBar and reports `has_vba_project() == false`.
fn t31_export_without_macros_non_regression() {
    let mut s = Scenario::open("test/editing/xlsx-macro.xlsm");
    s.settle();
    assert!(s.with(|e, _| e.source.as_deref().is_some_and(|src| src.has_vba_project())));

    let stripped_bytes = s.with(|e, _| {
        e.source
            .as_deref()
            .expect("source")
            .save_without_macros(e.presentation(), ibis_formats::SaveOptions::default())
            .expect("T31: save_without_macros")
    });
    assert!(
        !stripped_bytes
            .windows(b"vbaProject.bin".len())
            .any(|w| w == b"vbaProject.bin"),
        "T31: exported .xlsx must NOT contain vbaProject.bin"
    );

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .join("target")
        .join("ibis-test-tmp");
    std::fs::create_dir_all(&out_dir).expect("create temp dir");
    let out_path = out_dir.join(format!("issue252-t31-{}.xlsx", std::process::id()));
    std::fs::write(&out_path, &stripped_bytes).expect("write stripped xlsx");
    drop(s);

    let mut reopened = Scenario::open(&out_path.to_string_lossy());
    reopened.settle();
    assert!(
        !reopened.with(|e, _| e.source.as_deref().is_some_and(|src| src.has_vba_project())),
        "T31: reopened stripped .xlsx must have has_vba_project() == false"
    );
    assert_ne!(
        reopened.with(|e, _| e.infobar_kind()),
        Some(InfoBarKind::VbaMacrosDisabled),
        "T31: reopened stripped .xlsx must NOT show VbaMacrosDisabled InfoBar"
    );
    drop(reopened);
    let _ = std::fs::remove_file(&out_path);
}

/// T32 (R17): Running a macro while a cell has an active pending IME edit commits the pending text
/// cleanly before running the macro (zero text loss, zero crash).
fn t32_ime_pending_cell_edit_before_macro() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.settle();

    // Select cell H1 (row 0, col 7) and start an active cell edit with pending Japanese text.
    s.update(|e, _, cx| {
        let sid = e.current_slide;
        e.wb_mut().cells.insert(sid, (7, 0));
        e.begin_cell_edit(ibis_office_xlsx::cell_edit::EditMode::Edit, false, cx);
        if let Some(ce) = e.wb_mut().cell_edit.as_mut() {
            ce.text = "日本語テスト".to_owned();
            ce.caret = "日本語テスト".encode_utf16().count();
        }
        cx.notify();
    });
    assert!(s.with(|e, _| e.wb().cell_edit.is_some()));

    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load DLL");
    let mods = json!({
        "modules": [{
            "name": "ImeCheck",
            "kind": "standard",
            "source": "Public Sub CopyIme()\n    Worksheets(1).Range(\"I1\").Value = Worksheets(1).Range(\"H1\").Value & \"_OK\"\nEnd Sub\n"
        }]
    });

    s.update(|e, _, cx| {
        vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "CopyIme", cx)
    })
    .expect("T32: macro with pending IME edit must succeed");
    s.settle();

    assert!(
        s.with(|e, _| e.wb().cell_edit.is_none()),
        "T32: pending cell edit must be committed before macro runs"
    );
    assert_eq!(cell_val(&mut s, 0, 0, 7), CellValue::Text("日本語テスト".into()));
    assert_eq!(cell_val(&mut s, 0, 0, 8), CellValue::Text("日本語テスト_OK".into()));
}

/// T33 (R17): Edge cases — (1) empty project (0 modules), (2) read-only workbook rejects editing
/// macros with Error 1004, (3) protected sheet rejects locked cell write with Error 1004 while
/// keeping unlocked cells intact.
fn t33_edge_cases_empty_readonly_protected() {
    let rt = vba_loader::load_from_path(&find_built_vba_dll()).expect("load DLL");

    // (1) Empty workbook with 0 modules reports NoVbaProject / Session error cleanly without crash.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        let empty_mods = json!({ "modules": [] });
        let err = s
            .update(|e, _, cx| {
                vba_bridge::run_macro_in_editor(e, &rt, None, Some(&empty_mods), "proc", "Missing", cx)
            })
            .expect_err("T33(1): 0-module project must error cleanly");
        assert!(matches!(err, VbaRunError::Call(_)));
    }

    // (2) Read-only workbook rejects editing macros with Error 1004.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        let before = cell_val(&mut s, 0, 0, 0);
        s.update(|e, _, _| e.read_only = true);
        let mods = json!({
            "modules": [{
                "name": "Mod1",
                "kind": "standard",
                "source": "Public Sub WriteRO()\n    Worksheets(1).Range(\"A1\").Value = \"HACK\"\nEnd Sub\n"
            }]
        });
        let err = s
            .update(|e, _, cx| {
                vba_bridge::run_macro_in_editor(e, &rt, None, Some(&mods), "proc", "WriteRO", cx)
            })
            .expect_err("T33(2): read-only workbook must reject writes");
        assert!(
            matches!(err, VbaRunError::Call(VbaCallError::Runtime { number: 1004, .. })),
            "T33(2): expected Error 1004, got {err:?}"
        );
        assert_eq!(cell_val(&mut s, 0, 0, 0), before);
    }

    // (3) Protected sheet rejects locked cell write (Error 1004) while unlocked cell stays editable.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.settle();
        s.update(|e, _, cx| {
            let sid = e.presentation().slides[0].id;
            e.document
                .execute(vec![
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![ibis_doc_model::CellRange {
                            first_row: 0,
                            first_column: 8,
                            last_row: 0,
                            last_column: 8,
                        }], // I1 unlocked
                        change: ibis_doc_model::StyleChange::Locked(false),
                    }),
                    Command::Sheet(SheetCommand::SetProtection {
                        sheet: sid,
                        protection: Some(SheetProtection::default()),
                    }),
                ])
                .expect("protect with unlocked I1");
            cx.notify();
        });
        s.settle();

        // Locked cell A1 fails with Error 1004.
        let locked_mod = json!({
            "modules": [{
                "name": "Mod1",
                "kind": "standard",
                "source": "Public Sub HitLocked()\n    Worksheets(1).Range(\"A1\").Value = \"NO\"\nEnd Sub\n"
            }]
        });
        let err = s
            .update(|e, _, cx| {
                vba_bridge::run_macro_in_editor(e, &rt, None, Some(&locked_mod), "proc", "HitLocked", cx)
            })
            .expect_err("T33(3): locked cell write must fail");
        assert!(matches!(
            err,
            VbaRunError::Call(VbaCallError::Runtime { number: 1004, .. })
        ));

        // Unlocked cell I1 succeeds!
        let unlocked_mod = json!({
            "modules": [{
                "name": "Mod1",
                "kind": "standard",
                "source": "Public Sub HitUnlocked()\n    Worksheets(1).Range(\"I1\").Value = \"OK_UNLOCKED\"\nEnd Sub\n"
            }]
        });
        s.update(|e, _, cx| {
            vba_bridge::run_macro_in_editor(e, &rt, None, Some(&unlocked_mod), "proc", "HitUnlocked", cx)
        })
        .expect("T33(3): unlocked cell on protected sheet must succeed");
        assert_eq!(cell_val(&mut s, 0, 0, 8), CellValue::Text("OK_UNLOCKED".into()));
    }
}
