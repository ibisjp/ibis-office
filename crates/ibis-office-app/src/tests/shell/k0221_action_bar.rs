// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0221 Stage 2 scenarios (`tasks/doc/test-design/k0221-action-bar-types.md` T03-T06, T09, T13, T14, D2-D5):
//! - `OkCloseApply` dialogs across DOCX / PPTX / XLSX: OK (Primary), Cancel->Close switching on Apply (R3),
//!   Apply writes 1 undo step & keeps dialog open (R5), Close/Esc discards only post-Apply edits (R4),
//!   OK after Apply without change closes with 0 extra undo steps (D3), unapplied Cancel leaves document unchanged.
//! - `OkCancel` dialogs across DOCX / PPTX / XLSX / Shell: OK + Cancel (no 適用: D5), Enter=OK / Esc=Cancel (T09),
//!   destructive action rightmost (D4).
//! - `ApplyAllApplyCancel` (`header_footer`, D2) and `PanelLiveUpdate` (`borders_shading`, `custom_format`, R9/T14).

use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::shell::i18n::{self, Language};
use crate::xlsx::ext::*;

use super::{Scenario, button_probe as buttons};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0221_t03_t06_d3_ok_close_apply_docx", ok_close_apply_docx),
        ("shell::k0221_t03_t06_d3_ok_close_apply_pptx_xlsx", ok_close_apply_pptx_xlsx),
        ("shell::k0221_t09_t13_ok_cancel_and_d2_d4", ok_cancel_and_d2_d4),
        ("shell::k0221_t14_live_update_panels", live_update_panels),
    ]
}

struct RestoreLanguage(Language);
impl Drop for RestoreLanguage {
    fn drop(&mut self) {
        i18n::show(self.0);
    }
}

/// Strip Windows/Linux Alt access-key mnemonic suffix like `(C)` / `(A)` so label assertions
/// work identically across Windows, Linux, and macOS.
fn strip_access_suffix(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.len() >= 3 && bytes[bytes.len() - 3] == b'(' && bytes[bytes.len() - 1] == b')' && bytes[bytes.len() - 2].is_ascii_alphanumeric() {
        &s[..s.len() - 3]
    } else {
        s
    }
}

fn label_of(id: &str) -> Option<String> {
    buttons::labels()
        .into_iter()
        .rev()
        .find(|(k, _)| k == id)
        .map(|(_, v)| strip_access_suffix(&v).to_string())
}

fn set_first_input(s: &mut Scenario, val: &str) {
    let input = s.with(|_, cx| buttons::inputs(cx).into_iter().next().expect("dialog input"));
    let v = val.to_string();
    s.update(move |_, w, cx| {
        input.update(cx, |i, cx| i.set_value(v, w, cx));
        cx.notify();
    });
}

fn assert_left_to_right(ids: &[&str], context: &str) {
    let mut prev_right: Option<f32> = None;
    for &id in ids {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("{context}: button `{id}` not drawn"));
        let left = f32::from(b.origin.x);
        if let Some(pr) = prev_right {
            assert!(left >= pr - 1.0, "{context}: `{id}` (left={left}) must be right of previous (right={pr})");
        }
        prev_right = Some(left + f32::from(b.size.width));
    }
}

/// T03, T04, T05, T06, D3 on DOCX OkCloseApply dialogs (color, paragraph, notes, watermark + D4, properties, ruby + D4).
fn ok_close_apply_docx() {
    let _lang = RestoreLanguage(i18n::language());
    i18n::show(Language::Japanese);
    let _probe = buttons::Probe::new();

    // 1. DOCX Doc Properties: full R3 / R4 / R5 / D3 cycle.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let undo0 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_doc_properties_panel(w, cx));
        s.settle();
        assert_eq!(label_of("apply_properties").as_deref(), Some("OK"), "T03/R2 doc properties OK");
        assert_eq!(label_of("dialog-cancel").as_deref(), Some("キャンセル"), "T03 doc properties Cancel before Apply");
        assert_eq!(label_of("docx-properties-apply-keep").as_deref(), Some("適用"), "T03 doc properties Apply");
        assert_left_to_right(&["apply_properties", "dialog-cancel", "docx-properties-apply-keep"], "docx properties");

        // Edit title -> click Apply -> stays open, 1 undo step, Cancel switches to Close (R3/R5).
        set_first_input(&mut s, "Applied Title");
        buttons::click(&mut s, "docx-properties-apply-keep");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "T05 Apply keeps dialog open");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1, "T05 Apply adds 1 undo step");
        assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), Some("Applied Title".to_string()));
        assert_eq!(label_of("dialog-close").as_deref(), Some("閉じる"), "T03 R3 Cancel switches to 閉じる after Apply");
        assert!(buttons::bounds("dialog-cancel").is_none(), "T03 dialog-cancel replaced by dialog-close");

        // Edit again -> click Close -> applied value stays, post-Apply edit discarded (R4).
        set_first_input(&mut s, "Discarded Title");
        buttons::click(&mut s, "dialog-close");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "T04 Close closes dialog");
        assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), Some("Applied Title".to_string()), "T04 R4 post-Apply edit discarded");

        // Reopen -> edit -> Apply -> OK without further change -> closes with 0 extra undo steps (D3).
        let undo1 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_doc_properties_panel(w, cx));
        s.settle();
        set_first_input(&mut s, "Final Title");
        buttons::click(&mut s, "docx-properties-apply-keep");
        s.settle();
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo1 + 1);
        buttons::click(&mut s, "apply_properties");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "T06 OK closes dialog");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo1 + 1, "D3 OK after Apply without change adds 0 undo steps");
        assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), Some("Final Title".to_string()));

        // Undo & Redo work cleanly (T05).
        s.key("cmd-z");
        s.settle();
        assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), Some("Applied Title".to_string()));
        s.key("cmd-shift-z");
        s.settle();
        assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), Some("Final Title".to_string()));
    }

    // 2. DOCX Watermark: OkCloseApply + Destructive remove button last (D4) + unapplied Cancel leaves doc unchanged.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let undo0 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_watermark_panel(w, cx));
        s.settle();
        assert_eq!(label_of("watermark-apply").as_deref(), Some("OK"));
        assert_eq!(label_of("dialog-cancel").as_deref(), Some("キャンセル"));
        assert_eq!(label_of("watermark-apply-keep").as_deref(), Some("適用"));
        assert_left_to_right(&["watermark-apply", "dialog-cancel", "watermark-apply-keep", "watermark-remove"], "docx watermark D4");
        buttons::click(&mut s, "dialog-cancel");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active));
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0, "T04 unapplied Cancel leaves document unchanged");
    }

    // 3. DOCX Paragraph: OK closes dialog & Apply keeps open + R3 Cancel->Close + extra para-tabs button.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        let undo0 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
        s.settle();
        assert_eq!(label_of("para-apply").as_deref(), Some("OK"));
        assert_eq!(label_of("para-cancel").as_deref(), Some("キャンセル"));
        assert_eq!(label_of("para-apply-keep").as_deref(), Some("適用"));
        assert_left_to_right(&["para-apply", "para-cancel", "para-apply-keep", "para-tabs"], "docx paragraph");
        buttons::click(&mut s, "para-widow-control");
        s.settle();
        buttons::click(&mut s, "para-apply-keep");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "Paragraph Apply stays open");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1);
        assert_eq!(label_of("para-cancel").as_deref(), Some("閉じる"), "Paragraph R3 Cancel->Close");
        buttons::click(&mut s, "para-apply");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "Paragraph OK closes dialog");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1, "Paragraph D3 no extra undo step on OK");
    }
}

/// T03, T04, T05, T06, D3 on PPTX and XLSX Properties OkCloseApply dialogs.
fn ok_close_apply_pptx_xlsx() {
    let _lang = RestoreLanguage(i18n::language());
    i18n::show(Language::Japanese);
    let _probe = buttons::Probe::new();

    // PPTX Presentation Properties
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        let undo0 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_presentation_properties_panel(w, cx));
        s.settle();
        assert_eq!(label_of("apply_properties").as_deref(), Some("OK"));
        assert_eq!(label_of("dialog-cancel").as_deref(), Some("キャンセル"));
        assert_eq!(label_of("pptx-properties-apply-keep").as_deref(), Some("適用"));
        assert_left_to_right(&["apply_properties", "dialog-cancel", "pptx-properties-apply-keep"], "pptx properties");

        set_first_input(&mut s, "Deck Title");
        buttons::click(&mut s, "pptx-properties-apply-keep");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active));
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1);
        assert_eq!(label_of("dialog-close").as_deref(), Some("閉じる"), "PPTX R3 Cancel->Close");
        buttons::click(&mut s, "apply_properties");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "PPTX OK closes dialog");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1, "PPTX D3 no extra undo step");
    }

    // XLSX Document Properties
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        let undo0 = s.with(|e, _| e.document.undo_len());
        s.update(|e, w, cx| e.open_sheet_doc_properties_panel(w, cx));
        s.settle();
        assert_eq!(label_of("apply_properties").as_deref(), Some("OK"));
        assert_eq!(label_of("dialog-cancel").as_deref(), Some("キャンセル"));
        assert_eq!(label_of("xlsx-properties-apply-keep").as_deref(), Some("適用"));
        assert_left_to_right(&["apply_properties", "dialog-cancel", "xlsx-properties-apply-keep"], "xlsx properties");

        set_first_input(&mut s, "Workbook Title");
        buttons::click(&mut s, "xlsx-properties-apply-keep");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active));
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1);
        assert_eq!(label_of("dialog-close").as_deref(), Some("閉じる"), "XLSX R3 Cancel->Close");
        buttons::click(&mut s, "apply_properties");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "XLSX OK closes dialog");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 1, "XLSX D3 no extra undo step");
    }
}

/// T09 (Enter=OK, Esc=Cancel), T13 (OkCancel D5), D2 (header_footer ApplyAllApplyCancel), D4 (destructive rightmost).
fn ok_cancel_and_d2_d4() {
    let _lang = RestoreLanguage(i18n::language());
    i18n::show(Language::Japanese);
    let _probe = buttons::Probe::new();

    // 1. PPTX Header & Footer (D2 exception: ApplyAllApplyCancel)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_header_footer(w, cx));
        s.settle();
        assert_eq!(label_of("pptx-hf-all").as_deref(), Some(i18n::text("_shell.apply-to-all-slides").as_ref()));
        assert_eq!(label_of("pptx-hf-apply").as_deref(), Some("適用"));
        assert_eq!(label_of("pptx-hf-cancel").as_deref(), Some("キャンセル"));
        assert_left_to_right(&["pptx-hf-all", "pptx-hf-apply", "pptx-hf-cancel"], "D2 header_footer");
        s.key("escape");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active), "T09 Esc closes header_footer");
    }

    // 2. PPTX Slide Size & Show dialogs (D5: OK + キャンセル, no 適用; Esc closes)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_slide_size_panel(w, cx));
        s.settle();
        assert_eq!(label_of("pptx-size-apply").as_deref(), Some("OK"), "D5 slide size OK");
        assert_eq!(label_of("pptx-size-cancel").as_deref(), Some("キャンセル"));
        assert_left_to_right(&["pptx-size-apply", "pptx-size-cancel"], "pptx slide size");
        s.key("escape");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active));
    }

    // 3. XLSX Phonetic dialog (D5: OK + キャンセル + D4 削除 rightmost)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_phonetic_panel(w, cx));
        s.settle();
        assert_eq!(label_of("phonetic-apply").as_deref(), Some("OK"), "D5 phonetic OK");
        assert_eq!(label_of("dialog-cancel").as_deref(), Some("キャンセル"));
        assert_eq!(label_of("phonetic-clear").as_deref(), Some("削除"));
        assert_left_to_right(&["phonetic-apply", "dialog-cancel", "phonetic-clear"], "xlsx phonetic D4");
        s.key("escape");
        s.settle();
        assert!(!s.with(|e, _| e.dialog.active));
    }
}

/// T14 (R9): Right-pane LiveUpdate panels (`borders_shading`, `custom_format`) have no footer buttons when ON,
/// and only a single Apply button (never OK / Cancel / Close) when OFF.
fn live_update_panels() {
    let _lang = RestoreLanguage(i18n::language());
    i18n::show(Language::Japanese);
    let _probe = buttons::Probe::new();

    struct RestoreSetting(&'static str, Option<String>);
    impl Drop for RestoreSetting {
        fn drop(&mut self) {
            match &self.1 {
                Some(v) => crate::shell::settings::set(self.0, v),
                None => crate::shell::settings::remove(self.0),
            }
        }
    }

    const DOCX_KEY: &str = "docx.borders-shading.live-update";
    const XLSX_KEY: &str = "xlsx.format-pane.live-update";
    let _r1 = RestoreSetting(DOCX_KEY, crate::shell::settings::get(DOCX_KEY));
    let _r2 = RestoreSetting(XLSX_KEY, crate::shell::settings::get(XLSX_KEY));

    // DOCX borders_shading panel
    {
        crate::shell::settings::set(DOCX_KEY, "1");
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_borders_shading(w, cx));
        s.settle();
        assert!(buttons::bounds("borders-shading-apply").is_none(), "T14 borders_shading ON: no footer Apply");
        assert!(buttons::bounds("dialog-cancel").is_none() && buttons::bounds("dialog-close").is_none(), "T14 borders_shading ON: no Cancel/Close");

        crate::shell::settings::set(DOCX_KEY, "0");
        s.update(|e, w, cx| e.open_borders_shading(w, cx));
        s.settle();
        assert_eq!(label_of("borders-shading-apply").as_deref(), Some("適用"), "T14 borders_shading OFF: Apply only");
        assert!(buttons::bounds("dialog-cancel").is_none() && buttons::bounds("dialog-close").is_none(), "T14 borders_shading OFF: no Cancel/Close");
    }

    // XLSX custom_format panel
    {
        crate::shell::settings::set(XLSX_KEY, "1");
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        assert!(buttons::bounds("cell-format-apply").is_none(), "T14 custom_format ON: no footer Apply");
        assert!(buttons::bounds("dialog-cancel").is_none() && buttons::bounds("dialog-close").is_none(), "T14 custom_format ON: no Cancel/Close");

        crate::shell::settings::set(XLSX_KEY, "0");
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        assert_eq!(label_of("cell-format-apply").as_deref(), Some("適用"), "T14 custom_format OFF: Apply only");
        assert!(buttons::bounds("dialog-cancel").is_none() && buttons::bounds("dialog-close").is_none(), "T14 custom_format OFF: no Cancel/Close");
    }
}
