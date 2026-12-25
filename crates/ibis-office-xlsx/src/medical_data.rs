// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The medical parts of the spreadsheet screen (GitHub issue #246), each the door of its one implementation in `ibis_formats`:
//! - データ > レセプトのコードに名称を付ける（マスター）… (`xlsx.apply-medical-master`): a master CSV or TSV the user chooses (`code,name[,points]`,
//!   UTF-8 or Shift_JIS, read by `ibis_formats::uke::MedicalMasterIndex`) names the codes of an opened receipt (RECEIPTC.UKE) in the name column of
//!   its detail sheet, as one step to undo. The codes and the points stay the receipt's. The master is not kept: it is chosen each time (where a
//!   file of the app would be kept is the user's to decide). Disabled on a workbook that is no opened receipt.
//! - 校閲 > 医療データの品質チェック… (`xlsx.medical-data-check`): `ibis_formats::dpc::audit_medical_workbook` over every sheet, the hidden ones too
//!   (named as hidden): dates written in a Japanese era, and names written with variant characters. The findings are listed in a message box by
//!   their cells (`シート名!A2`); nothing is changed.
//!
//! Everything happens on this machine; nothing is sent.

use gpui_kit::*;
use ibis_doc_model::{CellEdit, CellInput, CellValue, Command, SheetCommand};

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::{format, text};

/// How many lines of findings the message box lists before 「ほか N 件」.
const LISTED: usize = 40;

/// The title of a message box of the line `id`: its words without the trailing "…".
fn title_of(id: &str) -> SharedString {
    text(id).trim_end_matches('…').trim_end_matches("...").to_string().into()
}

/// Format the audit findings into the message box body (separated for unit testing of the truncation boundary).
fn format_audit_message(audit: &ibis_formats::dpc::MedicalQualityAudit) -> String {
    if audit.is_clean() {
        return text("xlsx.medical-check.clean").to_string();
    }
    let place = |c: &ibis_formats::dpc::AuditCell| if c.hidden { format!("{}{}", c.reference(), text("xlsx.medical-check.hidden")) } else { c.reference() };
    let cells = audit.era_dates.len() + audit.variant_groups.iter().map(Vec::len).sum::<usize>();
    let total_entries = audit.era_dates.len() + audit.variant_groups.len();
    let mut remaining = LISTED;
    let mut lines: Vec<String> = Vec::new();
    if !audit.era_dates.is_empty() && remaining > 0 {
        let take = audit.era_dates.len().min(remaining);
        lines.push(text("xlsx.medical-check.era-heading").to_string());
        lines.extend(audit.era_dates.iter().take(take).map(|c| format!("• {}: {}", place(c), c.text.trim())));
        remaining -= take;
    }
    if !audit.variant_groups.is_empty() && remaining > 0 {
        let take = audit.variant_groups.len().min(remaining);
        lines.push(text("xlsx.medical-check.variant-heading").to_string());
        lines.extend(audit.variant_groups.iter().take(take).map(|group| format!("• {}", group.iter().map(|c| format!("{} ({})", c.text.trim(), place(c))).collect::<Vec<_>>().join(" / "))));
    }
    let more = total_entries.saturating_sub(LISTED);
    if more > 0 {
        lines.push(format("xlsx.medical-check.more", &[("count", &more)]).to_string());
    }
    format!("{}\n\n{}", format("xlsx.medical-check.found", &[("count", &cells)]), lines.join("\n"))
}

#[ibis_office_macros::editor_ext(MedicalDataExt)]
impl BaseEditor {
    /// Whether the workbook is an opened receipt (its detail sheet has the receipt's headings): the master line is enabled then.
    pub fn is_opened_receipt(&self) -> bool {
        ibis_formats::uke::receipt_detail_slide(self.presentation()).is_some()
    }

    /// データ > レセプトのコードに名称を付ける（マスター）…: choose the master (CSV, TSV), then name the codes with it.
    pub fn apply_medical_master(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        if !self.is_opened_receipt() {
            self.show_alert(title_of("xlsx.apply-medical-master"), text("xlsx.medical-master.not-receipt").to_string().into(), cx);
            return;
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let filters = crate::shell::open_filters::subset_filters("file.open-filter.subset.delimited-text", ibis_formats::document_types::PickerSubset::DelimitedText);
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters, multiple: false, prompt: None });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                let bytes = std::fs::read(&path).map_err(|e| e.to_string());
                this.update(cx, |this, cx| this.apply_medical_master_bytes(bytes, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        cx.spawn_in(window, async move |this, cx| {
            let picked = crate::shell::web::pick_files(&ibis_formats::document_types::web_accept_for_subset(ibis_formats::document_types::PickerSubset::DelimitedText)).await;
            this.update(cx, |this, cx| match picked {
                Ok(files) => {
                    if let Some((_, bytes)) = files.into_iter().next() {
                        this.apply_medical_master_bytes(Ok(bytes), cx);
                    }
                }
                Err(error) => this.apply_medical_master_bytes(Err(error), cx),
            })
            .ok();
        })
        .detach();
    }

    /// The master in `bytes` names the receipt's codes (one undo step); an unreadable file, a master without names, or one that names none of
    /// the receipt's codes is told, and nothing changes.
    pub fn apply_medical_master_bytes(&mut self, bytes: Result<Vec<u8>, String>, cx: &mut Context<Self>) {
        let title = title_of("xlsx.apply-medical-master");
        let master = match bytes.and_then(|b| ibis_formats::uke::MedicalMasterIndex::from_csv_bytes(&b).map_err(|e| e.to_string())) {
            Ok(master) => master,
            Err(error) => return self.show_alert(title, format("xlsx.medical-master.read-failed", &[("error", &error)]).into(), cx),
        };
        if master.names.is_empty() {
            return self.show_alert(title, text("xlsx.medical-master.no-names").to_string().into(), cx);
        }
        let Some(found) = ibis_formats::uke::receipt_master_names(self.presentation(), &master) else {
            return self.show_alert(title, text("xlsx.medical-master.not-receipt").to_string().into(), cx);
        };
        if found.names.is_empty() {
            return self.show_alert(title, text("xlsx.medical-master.no-match").to_string().into(), cx);
        }
        let sheet = self.presentation().slides[found.slide].id;
        let count = found.names.len();
        let edits = found
            .names
            .into_iter()
            .map(|(row, name)| CellEdit { row, column: ibis_formats::uke::DETAIL_NAME_COLUMN, input: CellInput::Value(CellValue::Text(name)) })
            .collect();
        self.run_sheet(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })], cx);
        self.set_status(format("xlsx.medical-master.applied", &[("count", &count)]).to_string(), cx);
    }

    /// The words of the message box of the medical data check.
    pub fn medical_data_check_message(&self) -> String {
        format_audit_message(&ibis_formats::dpc::audit_medical_workbook(self.presentation()))
    }

    /// 校閲 > 医療データの品質チェック…: what is being typed in a cell is entered first, then the workbook is checked; the result is a message box.
    pub fn medical_data_check(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let message = self.medical_data_check_message();
        self.show_alert(title_of("xlsx.medical-data-check"), message.into(), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{LISTED, format_audit_message};
    use crate::shell::i18n::{format, text};
    use ibis_formats::dpc::{AuditCell, MedicalQualityAudit};

    fn sample_cell(row: u32, text: &str) -> AuditCell {
        AuditCell { sheet: 0, sheet_name: "Sheet1".into(), hidden: false, row, column: 0, text: text.into() }
    }

    /// When `era_dates` fills all `LISTED` slots, the variant heading is not emitted empty, and `more` counts only omitted finding entries.
    #[test]
    fn truncation_counts_entries_not_headings() {
        let audit = MedicalQualityAudit {
            era_dates: (0..LISTED as u32).map(|r| sample_cell(r, "令和6年4月1日")).collect(),
            variant_groups: vec![vec![sample_cell(100, "髙橋"), sample_cell(101, "高橋")]],
        };
        let msg = format_audit_message(&audit);
        assert!(!msg.contains(&*text("xlsx.medical-check.variant-heading")), "must not emit an empty variant heading:\n{msg}");
        assert!(msg.contains(&*format("xlsx.medical-check.more", &[("count", &1usize)])), "must report exactly 1 omitted entry:\n{msg}");
    }
}
