// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! An XML file opened as a read-only list of its fields: one line a field, literal and selectable (GitHub issue #293; design `tasks/doc/design/293-xml-view.md`).
//! A display definition (`*.view.json`: next to the file, or in the shared folder) picks and names the fields.
//!
//! Adapted from the XML parts of masanork's `structured_preview.rs` (the fork's structured data preview), kept with their author.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::{Block, FlowParagraph, FlowRun, FlowRunKind, FlowRunStyle};
use ibis_formats::xml_preview::{Preview, xml_view};
use ibis_formats::{Kind, Opened};

/// What `open` says when several shared definitions fit the file: the message follows it (the open failure shows the folder button).
pub(crate) const XML_VIEW_CONFLICT: &str = "\u{1}xml-view-conflict:";

/// The folder of the shared definitions (`<app data>/ibisOffice/xml-views`).
pub(crate) fn shared_directory() -> Option<std::path::PathBuf> {
    Some(ibis_office_base::app_data::base()?.join("ibisOffice").join("xml-views"))
}

/// Open the shared definitions folder in the system's file manager (made when it is not there yet).
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
pub(crate) fn open_shared_directory(cx: &gpui_kit::App) -> Result<(), String> {
    let path = shared_directory().ok_or_else(|| crate::i18n::text("settings.xml-views.unavailable").to_string())?;
    fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    crate::external::open_with_system(&path, cx);
    Ok(())
}

/// The XML `data` as a read-only document. `definition` is the file next to the XML (`<name>.view.json`); a definition that is there is used, else the shared folder's.
pub fn open(data: &[u8], definition: Option<&Path>) -> Result<Opened, String> {
    let shared = shared_directory();
    open_with(data, definition, shared.as_deref())
}

pub(crate) fn open_with(data: &[u8], definition: Option<&Path>, shared: Option<&Path>) -> Result<Opened, String> {
    let preview = read_preview(data, definition, shared)?;
    let bytes = ibis_formats::blank_file_for_locale(Kind::Document, crate::i18n::language().code()).map_err(|e| e.to_string())?;
    let mut opened = ibis_formats::open_blank_for_import(bytes).map_err(|e| e.to_string())?;
    let flow = opened.presentation.flow.as_mut().ok_or("Cannot create the XML preview")?;
    let mut body = Vec::new();
    let mut line = |label: &str, value: &str, path: Option<&str>| {
        let mut runs = vec![FlowRun::new(FlowRunKind::Text(literal(label)), FlowRunStyle { bold: true, ..Default::default() })];
        if !value.is_empty() {
            runs.push(FlowRun::new(FlowRunKind::Text(format!("  {}", literal(value))), FlowRunStyle::default()));
        }
        if let Some(path) = path.filter(|path| *path != label) {
            runs.push(FlowRun::new(
                FlowRunKind::Text(format!("  ·  {}", literal(path))),
                FlowRunStyle { size: 900, color: ibis_doc_model::Rgb(0x595959), ..Default::default() },
            ));
        }
        body.push(Block::Paragraph(FlowParagraph { id: body.len() as u32 + 1, runs, ..Default::default() }));
    };
    let t = crate::i18n::text;
    line(&t("xml-preview.title"), preview.format, None);
    line(&t("xml-preview.read-only"), "", None);
    for field in preview.fields {
        line(&field.name, &field.value, (!field.path.is_empty()).then_some(&field.path));
    }
    Arc::make_mut(flow).body = body;
    Ok(opened)
}

fn read_preview(data: &[u8], definition: Option<&Path>, shared: Option<&Path>) -> Result<Preview, String> {
    if let Some(path) = definition {
        match read_definition(path) {
            Ok(bytes) => return xml_view::read(data, &bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    if let Some(directory) = shared {
        match fs::read_dir(directory) {
            Ok(entries) => {
                let definitions = entries.flatten().filter_map(|entry| {
                    let name = entry.file_name().into_string().ok()?;
                    if !name.ends_with(".view.json") || !entry.file_type().ok()?.is_file() {
                        return None;
                    }
                    let path = entry.path();
                    match read_definition(&path) {
                        Ok(bytes) => Some((name, bytes)),
                        Err(error) => {
                            log::warn!("{}: {error}", path.display());
                            None
                        }
                    }
                });
                let selected = xml_view::select_shared(data, definitions).map_err(|error| match error {
                    xml_view::SharedError::Invalid(message) => message,
                    xml_view::SharedError::Conflict(names) => {
                        let files = names.iter().map(|name| literal(name)).collect::<Vec<_>>().join(", ");
                        let message = crate::i18n::format("xml-preview.definition-conflict", &[("files", &files)]);
                        format!("{XML_VIEW_CONFLICT}{message}")
                    }
                })?;
                if let Some(preview) = selected {
                    return Ok(preview);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    ibis_formats::xml_preview::read(data)
}

fn read_definition(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(xml_view::MAX_DEFINITION_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Show controls visibly, including bidi controls that can disguise a field's name.
fn literal(text: &str) -> String {
    let mut result = String::new();
    let mut chars = text.chars();
    for ch in chars.by_ref().take(4_096) {
        if ch.is_control() || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            result.extend(ch.escape_default());
        } else {
            result.push(ch);
        }
    }
    if chars.next().is_some() {
        result.push_str(" …");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_preview_rebased_save_keeps_fields() {
        let opened = open_with(b"<invoice><total>12345</total></invoice>", None, None).unwrap();
        assert!(opened.source.preserves_blank_baseline());
        let rebased = Arc::new(opened.source).rebased(&opened.presentation);
        let docx = rebased.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
        let again = ibis_formats::open(docx).unwrap();
        let text: String = again
            .presentation
            .flow
            .as_ref()
            .unwrap()
            .body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("12345"), "rebased XML preview lost fields on save: {text:?}");
    }
}
