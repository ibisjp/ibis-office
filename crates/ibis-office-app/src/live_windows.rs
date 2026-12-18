// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The windows of this app as the catalog's tools reach them (`ibis_doc_service::LiveDocuments`): the link of `--running-app` (`live_link.rs`) and the AIアシスタント's tools
//! (`ai_backend.rs`, the browser's too: K0110) take a window's document, edit it and give it back through this.

use gpui_kit::App;
use ibis_doc_model::Document;
use ibis_doc_service::{LiveDocument, LiveDocuments, LiveInfo, ToolError};
use serde_json::Value;

/// The windows of this app, as `LiveHost` reaches them.
pub(crate) struct AppWindows<'a>(pub(crate) &'a mut App);

impl LiveDocuments for AppWindows<'_> {
    fn list(&mut self) -> Vec<LiveInfo> {
        ibis_office_shell::live_access::list(self.0)
            .into_iter()
            .map(|w| LiveInfo {
                id: w.id,
                name: w.name,
                path: w.path,
                kind: w.kind,
                dirty: w.dirty,
                usable: w.has_source,
                window: w.window,
                active: w.active,
            })
            .collect()
    }

    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError> {
        let taken = ibis_office_shell::live_access::take(self.0, id).map_err(|(code, message)| ToolError::new(code, message))?;
        Ok(LiveDocument { document: taken.document, source: taken.source, path: taken.path, name: taken.name, kind: taken.kind })
    }

    fn give_back(&mut self, id: &str, document: Document, changed: bool) {
        ibis_office_shell::live_access::give_back(self.0, id, document, changed);
    }

    fn add_document(&mut self, kind: ibis_formats::Kind) -> Result<String, ToolError> {
        ibis_office_shell::live_access::add(self.0, kind).map_err(|(code, message)| ToolError::new(code, message))
    }

    fn pdf_bytes(&mut self, id: &str) -> Result<Vec<u8>, ToolError> {
        ibis_office_shell::live_access::pdf_bytes(self.0, id).map_err(|(code, message)| ToolError::new(code, message))
    }

    fn assistant_status(&mut self) -> Result<Value, ToolError> {
        ibis_office_shell::assistant_access::status(self.0).map_err(|(code, message)| ToolError::new(code, message))
    }

    fn assistant_prompt(&mut self, document_id: Option<&str>, prompt: &str) -> Result<Value, ToolError> {
        ibis_office_shell::assistant_access::prompt(self.0, document_id, prompt).map_err(|(code, message)| ToolError::new(code, message))
    }

    fn assistant_result(&mut self, run_id: &str, after: u64) -> Result<Value, ToolError> {
        ibis_office_shell::assistant_access::result(self.0, run_id, after).map_err(|(code, message)| ToolError::new(code, message))
    }

    fn measure_slide_texts(&mut self, presentation: &ibis_doc_model::Presentation, slide_index: usize) -> Option<ibis_doc_service::SlideTextMeasurements> {
        use ibis_doc_service::TextFitStatus;
        use ibis_office_render::shape_view::{RenderedTextFit, Resources};
        let resources = Resources::new(presentation, self.0);
        let measured = resources.measure_slide_text_fit(presentation, slide_index);
        let mut map = ibis_doc_service::SlideTextMeasurements::new();
        for (id, fit) in measured {
            let status = match fit {
                RenderedTextFit::Checked {
                    available_width,
                    available_height,
                    measured_width,
                    measured_height,
                    overflow_x,
                    overflow_y,
                    overflows,
                } => TextFitStatus::Checked {
                    available_width,
                    available_height,
                    measured_width,
                    measured_height,
                    overflow_x,
                    overflow_y,
                    overflows,
                },
                RenderedTextFit::Unsupported(reason) => TextFitStatus::Unsupported { reason },
                RenderedTextFit::NoText => TextFitStatus::NoText,
            };
            map.insert(id, status);
        }
        Some(map)
    }

    fn render_slide_png(&mut self, presentation: &ibis_doc_model::Presentation, slide_number: usize, width_px: u32) -> Result<Option<Vec<u8>>, ToolError> {
        #[cfg(all(headless_export, not(target_os = "macos")))]
        {
            crate::export::export_single_slide_png(presentation.clone(), slide_number, width_px)
                .map(Some)
                .map_err(|e| ToolError::new("internal", e))
        }
        #[cfg(not(all(headless_export, not(target_os = "macos"))))]
        {
            let _ = (presentation, slide_number, width_px);
            Ok(None)
        }
    }
}

/// The document of a window the link saves a copy of (`app_save_document`, K0200 D10), handed to the call on another thread: the window keeps its own (a save does not change
/// it) and shows the box of a save meanwhile (`live_access::begin_save`).
pub(crate) struct SavingWindow {
    id: String,
    document: Option<LiveDocument>,
}

impl SavingWindow {
    /// The window whose document the call `name` with `args` saves a copy of, and the name of the file it writes: `None` for any other call.
    pub(crate) fn of_call(name: &str, args: &Value) -> Option<(String, String)> {
        if name != "app_save_document" {
            return None;
        }
        let id = args.get("document_id").and_then(Value::as_str).filter(|id| ibis_doc_service::is_window_document_id(id))?;
        let path = args.get("path").and_then(Value::as_str)?;
        let target = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Some((id.to_string(), target))
    }

    pub(crate) fn new(id: &str, save: ibis_office_shell::live_access::WindowSave) -> Self {
        let t = save.document;
        Self { id: id.to_string(), document: Some(LiveDocument { document: t.document, source: t.source, path: t.path, name: t.name, kind: t.kind }) }
    }
}

impl LiveDocuments for SavingWindow {
    fn list(&mut self) -> Vec<LiveInfo> {
        Vec::new()
    }

    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError> {
        if id != self.id {
            return Err(ToolError::new("no_such_document", format!("no window has the document {id}")));
        }
        self.document.take().ok_or_else(|| ToolError::new("no_such_document", format!("the window of {id} is closed")))
    }

    fn give_back(&mut self, _id: &str, _document: Document, _changed: bool) {}
}
