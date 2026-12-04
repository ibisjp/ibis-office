// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229, #231) stage 4: the tools the AI reads and writes the open document with.
//!
//! The tools are the ones of `ibis-doc-service`'s catalog (the MCP server's): the same names, arguments and results, so the AI and a
//! MCP client do the same thing in the same words. The shell does not depend on that crate (it is not for the browser build): the
//! app hands over a [`Backend`] when it starts (`ibis_office_app::ai_backend`), made of
//! * [`Backend::definitions`]: the tools for a screen (`docx`, `xlsx`, `pptx`): a chosen core of the catalog, without `document_id` and
//!   `expected_revision` (the AI never names a document: it works on the window it is in), and
//! * [`Backend::call`]: run a tool on the window's document, in the window (an edit is the window's own: Undo takes it back).
//!
//! What is read goes to the AI as the tool's result; a tool that changes something is not run at once by default: it is shown as a
//! 変更案 and runs when the user presses 適用 (the setting 「確認せず適用する」 runs it at once).

use std::sync::OnceLock;

use gpui_kit::App;
use serde_json::Value;

/// One tool as the AI is told about it.
#[derive(Clone, Debug)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    /// The arguments' JSON Schema.
    pub parameters: Value,
    /// It changes the document.
    pub edits: bool,
}

/// What the app hands over.
pub struct Backend {
    /// The tools for a screen: `"docx"`, `"xlsx"` or `"pptx"`.
    pub definitions: fn(&str) -> Vec<ToolDef>,
    /// Run the tool `name` with `args` on the document of the window `window_id` (`w` and a number). The error is the words for the AI.
    pub call: fn(&mut App, &str, &str, &Value) -> Result<Value, String>,
}

static BACKEND: OnceLock<Backend> = OnceLock::new();

/// Hand over the tools (the app, once; a later call is ignored).
pub fn register(backend: Backend) {
    let _ = BACKEND.set(backend);
}

/// The tools for a screen (none until the app has registered).
pub fn definitions(screen: &str) -> Vec<ToolDef> {
    #[allow(unused_mut)]
    let mut all = BACKEND.get().map(|b| (b.definitions)(screen)).unwrap_or_default();
    // The tools for the folder the document is in (#283; the desktop only).
    #[cfg(not(target_family = "wasm"))]
    if !all.is_empty() {
        all.extend(super::folder::definitions());
    }
    all
}

/// Run a tool on a window's document.
pub fn call(cx: &mut App, window_id: &str, name: &str, args: &Value) -> Result<Value, String> {
    #[cfg(not(target_family = "wasm"))]
    if let Some(result) = super::folder::call(cx, name, args) {
        return result;
    }
    match BACKEND.get() {
        Some(backend) => (backend.call)(cx, window_id, name, args),
        None => Err("the tools are not available".to_string()),
    }
}

/// The screen's name in the tool names (`docx`, `xlsx`, `pptx`).
pub fn screen_of(kind: ibis_formats::Kind) -> Option<&'static str> {
    match kind {
        ibis_formats::Kind::Document => Some("docx"),
        ibis_formats::Kind::Workbook => Some("xlsx"),
        ibis_formats::Kind::Presentation => Some("pptx"),
        ibis_formats::Kind::Pdf | ibis_formats::Kind::Diagram => None,
    }
}

/// How a call is told to the user in a 変更案: the tool's name and its arguments, short.
pub fn summary(name: &str, args: &Value) -> String {
    let mut text = args.to_string();
    if text.chars().count() > 160 {
        text = text.chars().take(160).collect::<String>() + "…";
    }
    format!("{name} {text}")
}
