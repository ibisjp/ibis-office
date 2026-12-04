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
        ibis_office_shell::live_access::list(self.0).into_iter().map(|w| LiveInfo { id: w.id, name: w.name, path: w.path, kind: w.kind, dirty: w.dirty, usable: w.has_source }).collect()
    }

    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError> {
        let taken = ibis_office_shell::live_access::take(self.0, id).map_err(|(code, message)| ToolError::new(code, message))?;
        Ok(LiveDocument { document: taken.document, source: taken.source, path: taken.path, name: taken.name, kind: taken.kind })
    }

    fn give_back(&mut self, id: &str, document: Document, changed: bool) {
        ibis_office_shell::live_access::give_back(self.0, id, document, changed);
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
}
