// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0168 scenarios (design: `tasks/doc/test-design/K0168-ime-complete-on-focus-move.md`, T3〜T6・T8):
//! - T3 (R3, R6): Every focus-moving entry across DOCX / XLSX / PPTX calls `PlatformWindow::complete_ime_composition`
//!   once before focus moves.
//! - T4 (R1, R4): When the fake OS layer returns a synchronous committed string (`"日本語"` distinct from composing
//!   `"にほんご"`), that OS-committed text is inserted once into the original target and never leaks to the new target.
//! - T5 (R4): When the fake OS layer returns `None` and delivers a late `ime_commit` on the next frame, the text appears
//!   once in the original target without duplicating or leaking into the new target.
//! - T6 (R5, D1 option A): When the fake OS layer returns `None` and never sends a commit (cancel-only IME), the fallback
//!   guard preserves the composing text once in the original target so typed text is never lost.
//! - T8 (R6, D2 option A): Pressing Escape during composition does not invoke `complete_ime_composition`.

use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::*;
use ibis_doc_model::{Block, FlowPos};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0168_t3_docx_all_entries_call_complete_once", t3_docx_entries),
        ("shell::k0168_t3_xlsx_all_entries_call_complete_once", t3_xlsx_entries),
        ("shell::k0168_t3_pptx_all_entries_call_complete_once", t3_pptx_entries),
        ("shell::k0168_t4_sync_os_commit_goes_to_original_target_once_all_screens", t4_sync_os_commit_all_screens),
        ("shell::k0168_t5_async_late_os_commit_does_not_duplicate_or_leak", t5_async_late_commit),
        ("shell::k0168_t6_cancel_only_os_keeps_composing_text_once", t6_cancel_only_fallback),
        ("shell::k0168_t8_escape_does_not_call_complete_ime_composition", t8_escape_no_complete),
        ("shell::k0168_t11_deactivate_then_first_key_deduplicates_late_ime_commit", t11_deactivate_first_key_dedup),
        ("shell::k0168_t12_empty_preedit_before_late_commit_does_not_duplicate", t12_empty_preedit_late_commit),
        ("shell::k0168_t12_popup_unmarked_os_ime_commits_to_original_target", t12_popup_unmarked_os_ime),
    ]
}

const COMPOSING: &str = "にほんご"; // i18n-ok: Japanese IME composition fixture (K0168).
const OS_COMMITTED: &str = "日本語"; // i18n-ok: Japanese IME OS-committed fixture distinct from COMPOSING (K0168 T4).

fn composing(s: &mut Scenario) -> bool {
    s.update(|e, window, cx| e.composing_for_scenario(window, cx))
}

fn paragraph_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        e.flow()
            .expect("a document")
            .body
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None })
            .collect()
    })
}

fn box_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut texts = Vec::new();
        for b in &doc.body {
            if let Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let ibis_doc_model::FlowRunKind::Shape(sh) = &r.kind
                        && let Some(body) = sh.text_body()
                    {
                        texts.push(body.paragraphs.iter().map(|q| q.text()).collect::<String>());
                    }
                }
            }
        }
        texts
    })
}

fn install_sync_responder(s: &mut Scenario, committed: &'static str) {
    s.set_ime_complete_responder(Some(Box::new(move || Some(committed.to_string()))));
}

fn begin_pptx_text_box(s: &mut Scenario) -> ibis_doc_model::ShapeId {
    let id = s.update(|e, window, cx| {
        let id = e.document.ids().new_shape_id();
        let frame = ibis_doc_model::EmuRect::new(914_400, 914_400, 3_657_600, 914_400);
        e.execute(
            vec![ibis_doc_model::Command::InsertShape {
                slide: e.current_slide,
                shapes: vec![(0, ibis_doc_model::Shape::text_box(id, frame, ""))],
            }],
            cx,
        );
        e.begin_text_edit(id, false, false, window, cx);
        id
    });
    s.settle();
    id
}

fn pptx_shape_text(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> String {
    s.with(|e, _| {
        e.slide()
            .shapes
            .iter()
            .find(|sh| sh.id == id)
            .and_then(|sh| sh.text_body())
            .map(|b| b.paragraphs.iter().map(|p| p.text()).collect::<String>())
            .unwrap_or_default()
    })
}

/// T3 (DOCX): every R6 focus-moving entry invokes `complete_ime_composition` once before focus moves.
fn t3_docx_entries() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (p0, _) = s.paragraph(0);
    let (p1, _) = s.paragraph(1);

    // 1. Click another paragraph in the body.
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.click_text(FlowPos::new(p1, 0));
    assert_eq!(s.ime_complete_count(), 1, "DOCX body click must call complete_ime_composition once");
    assert!(!composing(&mut s));

    // 2. Open menu bar.
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.update(|e, window, cx| e.open_menu_at(1, window, cx));
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "DOCX menu open must call complete_ime_composition once");
    s.key("escape");

    // 3. Alt alone -> menu bar focus (Windows/Linux).
    if cfg!(not(target_os = "macos")) {
        s.click_text(FlowPos::new(p0, 0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.tap_alt();
        assert_eq!(s.ime_complete_count(), 1, "DOCX Alt menu bar must call complete_ime_composition once");
        s.key("escape");
    }

    // 4. Command shortcut (Ctrl/Cmd+S).
    let _saved = s.save_as("k0168-t3-docx.docx");
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.key("cmd-s");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "DOCX Ctrl/Cmd+S must call complete_ime_composition once");

    // 5. Window deactivation (focus moving to another window/app).
    s.simulate_window_active(true);
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.simulate_window_active(false);
    assert_eq!(s.ime_complete_count(), 1, "DOCX window deactivate must call complete_ime_composition once");
    s.simulate_window_active(true);

    // 6. Window close check (`window_should_close`).
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    let _ = s.simulate_window_should_close();
    assert_eq!(s.ime_complete_count(), 1, "DOCX window close must call complete_ime_composition once");
    // Dismiss save confirmation if opened.
    s.key("escape");

    // 7. Modal dialog opening.
    s.click_text(FlowPos::new(p0, 0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.menu("file.info");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "DOCX modal dialog open must call complete_ime_composition once");
    s.key("escape");

    // 8. Text box -> click body.
    s.click_text(FlowPos::new(p0, 0));
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.click_text(FlowPos::new(p1, 0));
    assert_eq!(s.ime_complete_count(), 1, "DOCX text box -> body click must call complete_ime_composition once");
}

/// T3 (XLSX): every R6 focus-moving entry invokes `complete_ime_composition` once before focus moves.
fn t3_xlsx_entries() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);

    // 1. Cell -> click another cell.
    s.click_cell("K20");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.click_cell("K22");
    assert_eq!(s.ime_complete_count(), 1, "XLSX cell -> cell click must call complete_ime_composition once");

    // 2. Formula bar -> click another cell.
    s.click_cell("K21");
    s.click((600.0, 123.0));
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.click_cell("K23");
    assert_eq!(s.ime_complete_count(), 1, "XLSX formula bar -> cell click must call complete_ime_composition once");

    // 3. Name box (InputState) -> blur / enter_composition.
    {
        let name_box = s.with(|e, _| crate::xlsx::Xlsx::sheet_state(e).map(|st| st.jump.name_box.clone())).expect("name box");
        s.update(|_, w, cx| {
            name_box.update(cx, |i, cx| {
                i.focus(w, cx);
                i.set_value("", w, cx);
                EntityInputHandler::replace_and_mark_text_in_range(i, None, COMPOSING, Some(4..4), w, cx);
            });
        });
        s.reset_ime_complete_count();
        s.update(|_, w, cx| name_box.update(cx, |i, cx| i.enter_composition(w, cx)));
        s.settle();
        assert_eq!(s.ime_complete_count(), 1, "XLSX name box blur must call complete_ime_composition once");
    }
    s.settle();

    // 4. Open menu bar.
    s.click_cell("K24");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.update(|e, window, cx| e.open_menu_at(1, window, cx));
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "XLSX menu open must call complete_ime_composition once");
    s.key("escape");

    // 5. Alt alone -> menu bar focus.
    if cfg!(not(target_os = "macos")) {
        s.click_cell("K25");
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.tap_alt();
        assert_eq!(s.ime_complete_count(), 1, "XLSX Alt menu bar must call complete_ime_composition once");
        s.key("escape");
    }

    // 6. Ctrl/Cmd+S save.
    let _saved = s.save_as("k0168-t3-xlsx.xlsx");
    s.click_cell("K26");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.key("cmd-s");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "XLSX Ctrl/Cmd+S must call complete_ime_composition once");

    // 7. Window deactivation.
    s.simulate_window_active(true);
    s.click_cell("K27");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.simulate_window_active(false);
    assert_eq!(s.ime_complete_count(), 1, "XLSX window deactivate must call complete_ime_composition once");
    s.simulate_window_active(true);

    // 8. Window close check.
    s.click_cell("K28");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    let _ = s.simulate_window_should_close();
    assert_eq!(s.ime_complete_count(), 1, "XLSX window close must call complete_ime_composition once");
    s.key("escape");

    // 9. Modal dialog opening.
    s.click_cell("K29");
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.menu("file.info");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "XLSX modal dialog open must call complete_ime_composition once");
    s.key("escape");
    s.settle();
}

/// T3 (PPTX): every R6 focus-moving entry invokes `complete_ime_composition` once before focus moves.
fn t3_pptx_entries() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let id = begin_pptx_text_box(&mut s);

    // 1. Click outside shape text box.
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.click((40.0, 200.0));
    assert_eq!(s.ime_complete_count(), 1, "PPTX shape -> click outside must call complete_ime_composition once");

    // 2. Open menu bar.
    s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.update(|e, window, cx| e.open_menu_at(1, window, cx));
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "PPTX menu open must call complete_ime_composition once");
    s.key("escape");

    // 3. Alt alone -> menu bar focus.
    if cfg!(not(target_os = "macos")) {
        s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
        s.settle();
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.tap_alt();
        assert_eq!(s.ime_complete_count(), 1, "PPTX Alt menu bar must call complete_ime_composition once");
        s.key("escape");
    }

    // 4. Ctrl/Cmd+S save.
    let _saved = s.save_as("k0168-t3-pptx.pptx");
    s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.key("cmd-s");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "PPTX Ctrl/Cmd+S must call complete_ime_composition once");

    // 5. Window deactivation.
    s.simulate_window_active(true);
    s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.simulate_window_active(false);
    assert_eq!(s.ime_complete_count(), 1, "PPTX window deactivate must call complete_ime_composition once");
    s.simulate_window_active(true);

    // 6. Window close check.
    s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    let _ = s.simulate_window_should_close();
    assert_eq!(s.ime_complete_count(), 1, "PPTX window close must call complete_ime_composition once");
    s.key("escape");

    // 7. Modal dialog opening.
    s.update(|e, w, cx| e.begin_text_edit(id, false, false, w, cx));
    s.settle();
    s.reset_ime_complete_count();
    s.ime_compose(COMPOSING);
    s.menu("file.info");
    s.settle();
    assert_eq!(s.ime_complete_count(), 1, "PPTX modal dialog open must call complete_ime_composition once");
    s.key("escape");
    s.settle();

    // 8. Notes pane (InputState).
    {
        let notes = s.with(|e, _| e.notes_input()).expect("notes input");
        s.update(|_, w, cx| {
            notes.update(cx, |i, cx| {
                i.focus(w, cx);
                i.set_value("", w, cx);
                EntityInputHandler::replace_and_mark_text_in_range(i, None, COMPOSING, Some(4..4), w, cx);
            });
        });
        s.reset_ime_complete_count();
        s.update(|_, w, cx| notes.update(cx, |i, cx| i.enter_composition(w, cx)));
        s.settle();
        assert_eq!(s.ime_complete_count(), 1, "PPTX notes pane blur must call complete_ime_composition once");
    }
    // Move focus back off the notes textarea so TestWindow drops its PlatformInputHandler before teardown.
    s.click((40.0, 200.0));
    s.settle();
}

/// T4 (R1, R4): synchronous OS commit (`Some("日本語")`) replaces composing `"にほんご"` with `"日本語"`
/// once in the original target and never leaks into the destination across DOCX / XLSX / PPTX.
fn t4_sync_os_commit_all_screens() {
    // --- DOCX: body -> another paragraph, and text box -> body ---
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        install_sync_responder(&mut s, OS_COMMITTED);
        let (p0, _) = s.paragraph(0);
        let (p1, _) = s.paragraph(1);
        let before = paragraph_texts(&mut s);

        s.click_text(FlowPos::new(p0, 0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_text(FlowPos::new(p1, 0));
        assert_eq!(s.ime_complete_count(), 1);
        assert!(!composing(&mut s));
        let after = paragraph_texts(&mut s);
        assert_eq!(after[0], format!("{OS_COMMITTED}{}", before[0]), "DOCX body must hold OS-committed text once");
        assert_eq!(after[1], before[1], "DOCX destination paragraph must not receive committed text");

        // Text box -> body click.
        s.click_text(FlowPos::new(p0, 0));
        s.menu("insert.text-box");
        s.place_armed_here();
        s.settle();
        let body_before_box = paragraph_texts(&mut s);
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_text(FlowPos::new(p1, 0));
        assert_eq!(s.ime_complete_count(), 1);
        assert!(box_texts(&mut s).iter().any(|t| t == OS_COMMITTED), "DOCX text box must hold OS-committed text once: {:?}", box_texts(&mut s));
        assert_eq!(paragraph_texts(&mut s), body_before_box, "DOCX body must not receive text box's OS commit");
    }

    // --- XLSX: cell -> cell, and formula bar -> cell ---
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        install_sync_responder(&mut s, OS_COMMITTED);

        s.click_cell("K20");
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_cell("K22");
        assert_eq!(s.ime_complete_count(), 1);
        assert!(!composing(&mut s));
        assert_eq!(s.shown("K20"), OS_COMMITTED, "XLSX original cell must hold OS-committed text once");
        assert_eq!(s.shown("K22"), "", "XLSX destination cell must stay empty");

        // Formula bar -> another cell.
        s.click_cell("K21");
        s.click((600.0, 123.0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_cell("K23");
        assert_eq!(s.ime_complete_count(), 1);
        assert_eq!(s.shown("K21"), OS_COMMITTED, "XLSX formula bar cell must hold OS-committed text once");
        assert_eq!(s.shown("K23"), "", "XLSX destination cell must stay empty");
    }

    // --- PPTX: shape text -> outside click, and notes InputState -> blur ---
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        install_sync_responder(&mut s, OS_COMMITTED);
        let id = begin_pptx_text_box(&mut s);

        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click((40.0, 200.0));
        assert_eq!(s.ime_complete_count(), 1);
        assert!(!composing(&mut s));
        assert_eq!(pptx_shape_text(&mut s, id), OS_COMMITTED, "PPTX shape must hold OS-committed text once");

        // Notes InputState (`enter_composition`).
        let notes = s.with(|e, _| e.notes_input()).expect("notes input");
        s.update(|_, w, cx| {
            notes.update(cx, |i, cx| {
                i.focus(w, cx);
                i.set_value("", w, cx);
                EntityInputHandler::replace_and_mark_text_in_range(i, None, COMPOSING, Some(4..4), w, cx);
            });
        });
        s.reset_ime_complete_count();
        s.update(|_, w, cx| notes.update(cx, |i, cx| i.enter_composition(w, cx)));
        s.settle();
        assert_eq!(s.ime_complete_count(), 1);
        assert_eq!(s.update(|_, _, cx| notes.read(cx).value().to_string()), OS_COMMITTED, "PPTX notes InputState must hold OS-committed text once");
        assert_eq!(s.with(|e, _| e.slide().notes.clone()), OS_COMMITTED);
    }
}

/// T5 (R4): when the OS layer returns `None` and delivers a late `ime_commit` on the next frame,
/// the text is committed once in the original target and never duplicates or leaks into the destination.
fn t5_async_late_commit() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let (p0, _) = s.paragraph(0);
        let (p1, _) = s.paragraph(1);
        let before = paragraph_texts(&mut s);
        s.click_text(FlowPos::new(p0, 0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_text(FlowPos::new(p1, 0));
        assert_eq!(s.ime_complete_count(), 1);
        s.settle();
        // Next-frame late OS commit arrives after focus moved to p1.
        s.ime_commit(COMPOSING);
        let after = paragraph_texts(&mut s);
        assert_eq!(after[0], format!("{COMPOSING}{}", before[0]), "DOCX original paragraph holds text once");
        assert_eq!(after[1], before[1], "DOCX late commit must not leak into destination paragraph");
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("K20");
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_cell("K22");
        assert_eq!(s.ime_complete_count(), 1);
        s.settle();
        s.ime_commit(COMPOSING);
        assert_eq!(s.shown("K20"), COMPOSING, "XLSX original cell holds text once");
        assert_eq!(s.shown("K22"), "", "XLSX late commit must not leak into destination cell");
    }
    // PPTX InputState
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        let notes = s.with(|e, _| e.notes_input()).expect("notes input");
        s.update(|_, w, cx| {
            notes.update(cx, |i, cx| {
                i.focus(w, cx);
                i.set_value("", w, cx);
                EntityInputHandler::replace_and_mark_text_in_range(i, None, COMPOSING, Some(4..4), w, cx);
            });
        });
        s.reset_ime_complete_count();
        s.update(|_, w, cx| notes.update(cx, |i, cx| i.enter_composition(w, cx)));
        s.settle();
        assert_eq!(s.ime_complete_count(), 1);
        // Late duplicate commit on InputState.
        s.update(|_, w, cx| notes.update(cx, |i, cx| EntityInputHandler::replace_text_in_range(i, None, COMPOSING, w, cx)));
        s.settle();
        assert_eq!(s.update(|_, _, cx| notes.read(cx).value().to_string()), COMPOSING, "InputState late commit must not duplicate");
    }
}

/// T6 (R5, D1 option A): when the OS layer returns `None` and never sends any commit (cancel-only IME),
/// the fallback guard keeps the composing text once in the original target so nothing is lost.
fn t6_cancel_only_fallback() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let (p0, _) = s.paragraph(0);
        let (p1, _) = s.paragraph(1);
        let before = paragraph_texts(&mut s);
        s.click_text(FlowPos::new(p0, 0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_text(FlowPos::new(p1, 0));
        assert_eq!(s.ime_complete_count(), 1);
        assert_eq!(paragraph_texts(&mut s)[0], format!("{COMPOSING}{}", before[0]), "DOCX fallback must keep composing text once");
        assert_eq!(paragraph_texts(&mut s)[1], before[1]);
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("K20");
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click_cell("K22");
        assert_eq!(s.ime_complete_count(), 1);
        assert_eq!(s.shown("K20"), COMPOSING, "XLSX fallback must keep composing text once");
        assert_eq!(s.shown("K22"), "");
    }
    // PPTX
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        let id = begin_pptx_text_box(&mut s);
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.click((40.0, 200.0));
        assert_eq!(s.ime_complete_count(), 1);
        assert_eq!(pptx_shape_text(&mut s, id), COMPOSING, "PPTX fallback must keep composing text once");
    }
}

/// T8 (R6, D2 option A): pressing Escape while composing does not call `complete_ime_composition`.
fn t8_escape_no_complete() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let (p0, _) = s.paragraph(0);
        s.click_text(FlowPos::new(p0, 0));
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.key("escape");
        s.settle();
        assert_eq!(s.ime_complete_count(), 0, "DOCX Escape must not invoke complete_ime_composition");
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("K20");
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.key("escape");
        s.settle();
        assert_eq!(s.ime_complete_count(), 0, "XLSX Escape must not invoke complete_ime_composition");
    }
    // PPTX
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
        s.size(1200., 900.);
        let _id = begin_pptx_text_box(&mut s);
        s.reset_ime_complete_count();
        s.ime_compose(COMPOSING);
        s.key("escape");
        s.settle();
        assert_eq!(s.ime_complete_count(), 0, "PPTX Escape must not invoke complete_ime_composition");
    }
}

/// T11 regression (macOS app-switch): after window deactivation commits via fallback (`os_committed=None`),
/// the first keystroke upon reactivation must keep `ime_entered` alive long enough for IMK's late
/// `insertText:` inside `handleEvent:` to be deduplicated, producing `"日本語あい"` instead of `"日本語日本語あい"`.
fn t11_deactivate_first_key_dedup() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (p0, _) = s.paragraph(0);
    s.click_text(FlowPos::new(p0, 0));
    let before = paragraph_texts(&mut s);

    s.simulate_window_active(true);
    s.reset_ime_complete_count();
    s.ime_compose(OS_COMMITTED);
    s.simulate_window_active(false);
    assert_eq!(s.ime_complete_count(), 1);
    assert_eq!(
        paragraph_texts(&mut s)[0],
        format!("{OS_COMMITTED}{}", before[0]),
        "deactivation must commit composing text once via fallback"
    );

    // Return to app, dispatch KeyDown('a') without auto-inserting literal ASCII (matching macOS where
    // KeyDown runs intercept_keystrokes before NSTextInputContext::handleEvent:), then IMK flushes
    // the stale `"日本語"` commit followed by `"あい"`.
    s.simulate_window_active(true);
    s.dispatch_key_down("a");
    s.ime_commit(OS_COMMITTED);
    s.ime_commit("あい"); // i18n-ok: Japanese IME test fixture (K0168).
    assert_eq!(
        paragraph_texts(&mut s)[0],
        format!("{OS_COMMITTED}あい{}", before[0]),
        "reactivation + first keystroke must deduplicate stale IMK commit without doubling"
    );
}

/// T12 regression (Linux X11 IBus+Mozc): an async `PreeditDraw("")` arriving before `Commit("日本語")`
/// after focus moves must not erase `ime_entered` and cause `"日本語"` to leak into the destination.
fn t12_empty_preedit_late_commit() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let (p0, _) = s.paragraph(0);
        let (p1, _) = s.paragraph(1);
        s.click_text(FlowPos::new(p0, 0));
        let before = paragraph_texts(&mut s);

        s.ime_compose(OS_COMMITTED);
        s.click_text(FlowPos::new(p1, 0));
        // Async XIM reply sequence: PreeditDraw("") then Commit("日本語"), followed by next typing "あい".
        s.ime_compose("");
        s.ime_commit(OS_COMMITTED);
        s.ime_commit("あい"); // i18n-ok: Japanese IME test fixture (K0168).
        let after = paragraph_texts(&mut s);
        assert_eq!(after[0], format!("{OS_COMMITTED}{}", before[0]), "DOCX P0 must keep text once");
        assert_eq!(after[1], format!("あい{}", before[1]), "DOCX P1 must not receive duplicate stale commit");
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("K20");
        s.ime_compose(OS_COMMITTED);
        s.click_cell("K22");
        s.ime_compose("");
        s.ime_commit(OS_COMMITTED);
        s.ime_commit("あい"); // i18n-ok: Japanese IME test fixture (K0168).
        s.key("enter");
        assert_eq!(s.shown("K20"), OS_COMMITTED, "XLSX K20 must keep text once");
        assert_eq!(s.shown("K22"), "あい", "XLSX K22 must not receive duplicate stale commit");
    }
}

/// T12 regression (Linux X11 Fcitx5+Mozc popup/over-the-spot XIM): even when `marked_text_range` is `None`,
/// `has_os_ime_composition() == true` triggers `complete_ime_composition` before focus moves and inserts
/// the OS-committed text into the original target (DOCX paragraph / XLSX cell / Ctrl+S).
fn t12_popup_unmarked_os_ime() {
    // DOCX body click
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let (p0, _) = s.paragraph(0);
        let (p1, _) = s.paragraph(1);
        s.click_text(FlowPos::new(p0, 0));
        let before = paragraph_texts(&mut s);

        install_sync_responder(&mut s, OS_COMMITTED);
        s.reset_ime_complete_count();
        s.set_has_os_ime_composition(true);
        assert!(!composing(&mut s), "popup XIM leaves marked_text_range as None");
        s.click_text(FlowPos::new(p1, 0));
        s.ime_commit("あい"); // i18n-ok: Japanese IME test fixture (K0168).

        assert_eq!(s.ime_complete_count(), 1, "DOCX click must call complete_ime_composition once for popup XIM");
        let after = paragraph_texts(&mut s);
        assert_eq!(after[0], format!("{OS_COMMITTED}{}", before[0]), "DOCX P0 must receive popup XIM commit");
        assert_eq!(after[1], format!("あい{}", before[1]), "DOCX P1 must only receive new typing");
    }
    // XLSX cell click
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("K20");
        install_sync_responder(&mut s, OS_COMMITTED);
        s.reset_ime_complete_count();
        s.set_has_os_ime_composition(true);
        s.click_cell("K22");
        s.ime_commit("あい"); // i18n-ok: Japanese IME test fixture (K0168).
        s.key("enter");

        assert_eq!(s.ime_complete_count(), 1, "XLSX cell click must call complete_ime_composition once for popup XIM");
        assert_eq!(s.shown("K20"), OS_COMMITTED, "XLSX K20 must receive popup XIM commit");
        assert_eq!(s.shown("K22"), "あい", "XLSX K22 must only receive new typing");
    }
}
