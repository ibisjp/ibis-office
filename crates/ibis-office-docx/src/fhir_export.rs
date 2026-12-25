// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ファイル > 書き出し > HL7 FHIR 文書（.json）… (`docx.export-fhir-json`, GitHub issue #246): the document written as an HL7 FHIR R4 Bundle of
//! type `document` by `ibis_formats::fhir::flow_to_fhir_bundle_json` (the one writer; a Bundle opened as a document is written back with what was
//! changed in it). The place is asked where every export asks it (`ask_path`: a signed file's warning, the format's refusal); a file that cannot
//! be written is told as every save tells it. The document is not changed. Everything happens on this machine; nothing is sent.

use gpui_kit::*;

use crate::shell::editor::BaseEditor;

#[ibis_office_macros::editor_ext(FhirExport)]
impl BaseEditor {
    /// Ask where, and write the document there as a FHIR Bundle (the browser version downloads it).
    pub fn export_fhir_json(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending_edit(window, cx);
        let (stem, _) = self.name_parts();
        let name = format!("{}.json", if stem.is_empty() { "document" } else { stem.as_str() });
        #[cfg(not(target_family = "wasm"))]
        self.ask_path(name, window, cx, |this, path, _, cx| {
            let result = ibis_formats::fhir::flow_to_fhir_bundle_json(this.presentation())
                .map_err(|e| e.to_string())
                .and_then(|json| {
                    crate::shell::save::write_replacing(&path, json.as_bytes())
                        .map_err(|e| crate::shell::save::cannot_write(&path, &e))
                })
                .map(|()| crate::shell::i18n::format("docx.fhir-exported", &[("path", &crate::shell::save::shown_path(&path))]).to_string());
            this.report_written(result, cx);
        });
        #[cfg(target_family = "wasm")]
        {
            if self.refuse_as(crate::shell::save::RefusedWay::Export, cx) {
                return;
            }
            if self.confirm_signature_loss(crate::shell::signature::SignatureWay::Export, window, cx, |this, window, cx| {
                this.export_fhir_json(window, cx);
            }) {
                return;
            }
            match ibis_formats::fhir::flow_to_fhir_bundle_json(self.presentation()) {
                Ok(json) => {
                    if !self.browser_export(name.clone(), "application/fhir+json", json.into_bytes(), window, cx) {
                        self.report(Ok(crate::shell::i18n::format("docx.fhir-exported", &[("path", &name)]).to_string()), cx);
                    }
                }
                Err(error) => self.report_written(Err(error.to_string()), cx),
            }
        }
    }
}
