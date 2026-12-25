// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Document import/export backend. Format choice lives in File > Export;
//! filenames are selected by the operating system, without a conversion dialog.
use std::path::Path;
use gpui_kit::*;
use ibis_formats::docx_convert::DocxConvertFormat;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;

/// `ibis_formats::docx_convert::export_docx_format`; `.odt` is written by `ibis-odf` (which sits above `ibis-formats`).
// save-bytes-ok: the conversion panel writes formats no save writes (txt, rtf, doc, html), chosen in the panel.
fn export_docx_format(presentation: &ibis_doc_model::Presentation, format: DocxConvertFormat) -> Result<Vec<u8>, ibis_formats::Error> {
    match format {
        DocxConvertFormat::Odt => ibis_odf::export_docx_to_odt(presentation),
        _ => ibis_formats::docx_convert::export_docx_format(presentation, format),
    }
}

/// `ibis_formats::docx_convert::import_docx_format`; `.odt` is read by `ibis-odf`.
fn import_docx_format(data: &[u8], format: DocxConvertFormat) -> Result<ibis_formats::Opened, ibis_formats::Error> {
    match format {
        DocxConvertFormat::Odt => ibis_odf::import_odt(data),
        _ => ibis_formats::docx_convert::import_docx_format_for_locale(data, format, crate::shell::i18n::language().code()),
    }
}

#[ibis_office_macros::editor_ext(ConvertPanel)]
impl BaseEditor {
    /// File > Export > a supported text-document format.
    pub(crate) fn export_docx_format_dialog(&mut self, format: DocxConvertFormat, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let (stem, _) = self.name_parts();
            let name = format!("{stem}.{}", format.extension());
            let directory = self.file_path().and_then(|p| p.parent().map(Path::to_path_buf))
                .or_else(|| std::env::var_os("HOME").map(Into::into)).unwrap_or_else(|| ".".into());
            let picked = crate::shell::save::prompt_new_path(cx, &directory, Some(&name), &[]);
            cx.spawn_in(window, async move |editor, cx| {
                let Ok(Ok(Some(path))) = picked.await else { return };
                if format == DocxConvertFormat::Html {
                    // The page with its charts and SmartArt as pictures: `--export html` of the document (#208), the way of the presentation and the workbook; without the program, the text page below.
                    let job = editor.update(cx, |editor, _| editor.write_html_with_pictures(path.clone(), None)).ok().and_then(Result::ok);
                    if let Some(job) = job {
                        let result = cx.background_executor().spawn(async move { job() }).await;
                        let _ = editor.update_in(cx, |editor, _, cx| {
                            match result {
                                Ok(written) => editor.set_status(format!("{}: {}", text("docx.convert.exported"), crate::shell::save::shown_path(&written)), cx),
                                Err(error) => editor.tell_save_failure(&error, cx),
                            }
                        });
                        return;
                    }
                }
                let _ = editor.update_in(cx, |editor, _, cx| {
                    if let Err(error) = editor.export_docx_to_file(format, &path, cx) { editor.tell_save_failure(&error, cx); }
                });
            }).detach();
        }
        #[cfg(target_family = "wasm")]
        {
            let (stem, _) = self.name_parts();
            let name = format!("{stem}.{}", format.extension());
            let mime = match format {
                DocxConvertFormat::Html => "text/html;charset=utf-8",
                DocxConvertFormat::Txt => "text/plain;charset=utf-8",
                DocxConvertFormat::Rtf => "application/rtf",
                DocxConvertFormat::Markdown => "text/markdown;charset=utf-8",
                _ => "application/octet-stream",
            };
            if format == DocxConvertFormat::Html && self.presentation().flow.is_some() {
                // The charts and SmartArt as pictures drawn in this window into textures (`shell::html_raster`, #208).
                let presentation = self.presentation().clone();
                self.html_with_pictures(
                    move |raster| ibis_formats::docx_convert::export_html_with(presentation.flow.as_ref().expect("a document"), raster),
                    move |this, html, window, cx| {
                        if !this.browser_export(name.clone(), mime, html.into_bytes(), window, cx) {
                            this.set_status(format!("{}: {name}", text("docx.convert.exported")), cx);
                        }
                    },
                    window,
                    cx,
                );
                return;
            }
            // save-bytes-ok: the conversion panel's preview (no file is written).
            match export_docx_format(&self.presentation().clone(), format) {
                Ok(bytes) => {
                    // A host that keeps the files takes the export in its file window; else it is downloaded.
                    if !self.browser_export(name.clone(), mime, bytes, window, cx) {
                        self.set_status(format!("{}: {name}", text("docx.convert.exported")), cx);
                    }
                }
                Err(error) => self.set_status(error.to_string(), cx),
            }
        }
    }

    /// Export the current DOCX document to the given format and file path.
    pub(crate) fn export_docx_to_file(
        &mut self,
        format: DocxConvertFormat,
        path: &Path,
        cx: &mut Context<Self>,
    ) -> Result<usize, String> {
        let pres = self.presentation().clone();
        // save-bytes-ok: the conversion panel writes formats no save writes (txt, rtf, doc, html), chosen in the panel.
        let bytes = export_docx_format(&pres, format).map_err(|e| e.to_string())?;
        let len = bytes.len();
        crate::shell::save::write_replacing(path, &bytes).map_err(|e| crate::shell::save::cannot_write(path, &e))?;
        self.set_status(
            format!("{}: {}", text("docx.convert.exported"), crate::shell::save::shown_path(path)),
            cx,
        );
        Ok(len)
    }

    /// Import an external document (`.doc`, `.rtf`, `.txt`, `.html`, `.odt`, `.pdf`) into the editor as a DOCX document.
    pub(crate) fn import_docx_from_file(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<DocxConvertFormat, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let format = DocxConvertFormat::from_path(path)
            .or_else(|| DocxConvertFormat::sniff(&bytes))
            .unwrap_or(DocxConvertFormat::Txt);
        let opened = import_docx_format(&bytes, format).map_err(|e| e.to_string())?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Imported".to_string());
        let doc_name: SharedString = format!("{stem}.docx").into();
        self.load(opened.presentation, doc_name, window, cx);
        self.source = Some(std::sync::Arc::new(opened.source));
        self.set_file_path(Some(path.with_extension(ibis_formats::document_types::EXT_DOCX)));
        self.set_status(
            format!("{}: {}", text("docx.convert.imported"), path.display()),
            cx,
        );
        Ok(format)
    }

}
