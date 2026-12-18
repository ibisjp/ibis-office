// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The documents of the windows of a running ibisOffice (GitHub issue #159, design `tasks/doc/design/159-gui-socket.md`): the tools work on them where they are,
//! with their unsaved changes, and an edit is the window's own (it is undone with the window's Undo).
//!
//! The program that has the windows implements [`LiveDocuments`] (it hands a window's document over for the length of one call and takes it back) and gives each request
//! that comes over the link to [`LiveHost::call`]. A window's document is used by `w` and its number (`w12`); nothing is opened, closed or kept by the link.

use std::path::PathBuf;

use ibis_doc_model::Document;
use ibis_formats::{Kind, Source};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::catalog::Access;
use crate::error::ToolError;
use crate::paths;
use crate::service::{Fingerprint, Limits, Open, RevisionInfo, Service, hex, is_window_document_id};

/// A window's document, as the list tells.
#[derive(Clone, Debug)]
pub struct LiveInfo {
    /// `w` and a number.
    pub id: String,
    /// The name the window shows.
    pub name: String,
    /// The file, when it has one.
    pub path: Option<PathBuf>,
    pub kind: Kind,
    /// Unsaved changes.
    pub dirty: bool,
    /// Whether the tools can use it (a new document that was never saved has no file to save from: not yet).
    pub usable: bool,
    /// Window identifier shared by tabs in the same window (K0214 D38).
    pub window: String,
    /// Whether this tab is the active tab of its window (K0214 D38).
    pub active: bool,
}

/// A window's document, handed over for one call.
pub struct LiveDocument {
    pub document: Document,
    pub source: Source,
    pub path: Option<PathBuf>,
    pub name: String,
    pub kind: Kind,
}

/// The windows, as the program that has them lets the link reach them.
pub trait LiveDocuments {
    fn list(&mut self) -> Vec<LiveInfo>;
    /// Take the document of the window `id` out of it (the window keeps nothing in its place until `give_back`).
    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError>;
    /// Put the document back. `changed`: the call changed it (the window has to show it).
    fn give_back(&mut self, id: &str, document: Document, changed: bool);

    /// Open a new, empty document of `kind` in a window of its own (K0196: `app_add_document`) and give its id (the id `list` gives it). A program without windows leaves this: the service then
    /// makes the document itself.
    fn add_document(&mut self, _kind: Kind) -> Result<String, ToolError> {
        Err(ToolError::new("unsupported_operation", "this program cannot open a new window"))
    }

    /// The file of the PDF that the window `id` shows (a PDF window has no document to take: it shows the file's pages).
    fn pdf_bytes(&mut self, _id: &str) -> Result<Vec<u8>, ToolError> {
        Err(ToolError::new("unsupported_operation", "this program cannot give the file of a PDF window"))
    }

    /// The window's AI Assistant (GitHub issue #281, design `tasks/doc/design/281-assistant-link.md`): which documents it has and which change proposals wait for the user.
    /// Answered by the program that has the Assistant; without one, `assistant_unavailable`.
    fn assistant_status(&mut self) -> Result<Value, ToolError> {
        Err(assistant_unavailable())
    }
    /// Send an instruction to the Assistant (of the window of `document_id`, or of the front one). Answers at once with a `run_id`; applying or discarding the proposal stays with the user in the window.
    fn assistant_prompt(&mut self, _document_id: Option<&str>, _prompt: &str) -> Result<Value, ToolError> {
        Err(assistant_unavailable())
    }
    /// The events and the state (`queued`, `running`, `proposed`, `applied`, `discarded`, `failed`, `stopped`) of a run, from event number `after` on.
    fn assistant_result(&mut self, _run_id: &str, _after: u64) -> Result<Value, ToolError> {
        Err(assistant_unavailable())
    }

    /// Measure rendered text fit for shapes on slide `slide_index` (0-based) using the host's
    /// real text layout engine (`ibis-office-render`). Returns `None` when no renderer is available (#390).
    fn measure_slide_texts(&mut self, _presentation: &ibis_doc_model::Presentation, _slide_index: usize) -> Option<crate::SlideTextMeasurements> {
        None
    }

    /// Render a single slide `slide_number` (1-based) to PNG bytes at `width_px` pixels wide using
    /// the host's renderer. Returns `Ok(None)` to fall back to the external `exporter` if configured (#390).
    fn render_slide_png(&mut self, _presentation: &ibis_doc_model::Presentation, _slide_number: usize, _width_px: u32) -> Result<Option<Vec<u8>>, ToolError> {
        Ok(None)
    }
}

fn assistant_unavailable() -> ToolError {
    ToolError::new("assistant_unavailable", "the running ibisOffice has no AI Assistant that can be reached (it is not set up, or this build has none)")
}

/// The longest instruction the link takes.
pub const MAX_ASSISTANT_PROMPT: usize = 100_000;

/// What a call keeps to: the client's folders, whether it only reads, and its limits.
pub struct LivePolicy {
    pub allow_dirs: Vec<PathBuf>,
    pub read_only: bool,
    pub limits: Limits,
}

/// The tools, for the documents of the windows.
pub struct LiveHost {
    service: Service,
}

/// A window's file path as a whole path (the canonical one when the file is there): a file opened by a relative path (`ibisOffice file.docx` from a terminal) is told from a copy by comparing
/// it with the path a call writes to, which is whole (found on the Mac check of #159: a relative path let `app_save_document` write over the window's own file).
fn whole(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).or_else(|_| std::path::absolute(&path)).unwrap_or(path)
}

fn states_for(id: &str, document: &Document) -> Vec<String> {
    let mut hash = Sha256::new();
    hash.update(id.as_bytes());
    hash.update([0]);
    hash.update(document.change_serial().to_le_bytes());
    let base = hex(&hash.finalize())[..16].to_string();
    // The steps kept (#350: the first ones may have gone for the history's budget).
    let last = document.undo_len();
    (last - document.undo_steps()..=last).map(|i| if i == last { base.clone() } else { format!("{base}-{i}") }).collect()
}

fn kind_name(kind: Kind) -> &'static str {
    kind.own_extension()
}

impl LiveHost {
    /// The `assistant_*` tools: checked here (the tool exists, the client may use it, the arguments fit) and then handed to the Assistant's port.
    fn assistant_call(&mut self, docs: &mut dyn LiveDocuments, name: &str, args: &Value) -> Result<Value, ToolError> {
        let tool = crate::catalog::catalog().iter().find(|t| t.name == name).ok_or_else(|| ToolError::new("unsupported_operation", format!("no tool {name}")))?;
        if self.service.is_read_only() && tool.access != Access::Read {
            return Err(ToolError::new("read_only", format!("{name} changes something and the server is read-only")));
        }
        let text = |key: &str| args.get(key).and_then(Value::as_str);
        match name {
            "app_get_assistant_status" => docs.assistant_status(),
            "app_add_assistant_prompt" => {
                let prompt = text("prompt").filter(|p| !p.trim().is_empty()).ok_or_else(|| ToolError::invalid("prompt is the instruction to send (not empty)"))?;
                if prompt.len() > MAX_ASSISTANT_PROMPT {
                    return Err(ToolError::invalid(format!("prompt is longer than {MAX_ASSISTANT_PROMPT} bytes")));
                }
                let document_id = text("document_id");
                if document_id.is_some_and(|id| !is_window_document_id(id)) {
                    return Err(ToolError::invalid("document_id is a window's document: w and a number (app_list_window_documents lists them)"));
                }
                docs.assistant_prompt(document_id, prompt)
            }
            "app_get_assistant_result" => {
                let run_id = text("run_id").filter(|r| !r.is_empty()).ok_or_else(|| ToolError::invalid("run_id is the id app_add_assistant_prompt gave"))?;
                let after = match args.get("after") {
                    None | Some(Value::Null) => 0,
                    Some(v) => v.as_u64().ok_or_else(|| ToolError::invalid("after is an event number (0 or more)"))?,
                };
                docs.assistant_result(run_id, after)
            }
            _ => Err(ToolError::new("unsupported_operation", format!("no tool {name}"))),
        }
    }

    pub fn new(version: &str, exporter: Option<PathBuf>) -> Self {
        let mut service = Service::new(&[], false, Limits::default());
        service.set_version(version);
        service.set_exporter(exporter);
        Self { service }
    }

    /// Make the call `name` with `args` on the window document `args.document_id` (or list the windows).
    pub fn call(&mut self, docs: &mut dyn LiveDocuments, policy: LivePolicy, name: &str, args: &Value) -> Result<Value, ToolError> {
        self.service.set_policy(policy.allow_dirs, policy.read_only, policy.limits);
        if name == "app_list_window_documents" {
            let windows: Vec<Value> = docs
                .list()
                .into_iter()
                .map(|w| {
                    json!({
                        "document_id": w.id,
                        "name": w.name,
                        "path": w.path.map(whole).as_deref().map(paths::shown),
                        "kind": kind_name(w.kind),
                        "dirty": w.dirty,
                        "usable": w.usable,
                        "window": w.window,
                        "active": w.active,
                    })
                })
                .collect();
            return Ok(json!({ "documents": windows }));
        }
        if name == "app_get_version" {
            return self.service.call(name, args);
        }
        if name.ends_with("_assistant_status") || name.ends_with("_assistant_prompt") || name.ends_with("_assistant_result") {
            return self.assistant_call(docs, name, args);
        }
        // A new document: in a window of its own where the program has windows, else the service's (K0196).
        if name == "app_add_document" {
            if self.service.is_read_only() {
                return Err(ToolError::new("read_only", "app_add_document makes a document and the server is read-only"));
            }
            let kind = crate::tools_app::new_kind_of(args)?;
            return match docs.add_document(kind) {
                Ok(id) => {
                    let window = docs.list().into_iter().find(|w| w.id == id);
                    Ok(json!({ "document_id": id, "kind": crate::tools_app::kind_word(kind), "name": window.map(|w| w.name), "path": null, "dirty": false }))
                }
                Err(e) if e.code == "unsupported_operation" => self.service.call(name, args),
                Err(e) => Err(e),
            };
        }
        // A tool that takes no document (the ones that find tools, a PDF by its path, the folder's files) does not need a window's.
        if name == "app_open_document" || crate::catalog::catalog().iter().find(|t| t.name == name).is_some_and(|t| (t.schema)()["properties"].get("document_id").is_none()) {
            return self.service.call(name, args);
        }
        // The text / redaction of a PDF that a window has open: read from its file (a PDF is not changed by a tool, so no document is taken out of the window).
        if matches!(name, "app_get_pdf_text" | "app_get_pdf_ua_report" | "app_list_pdf_redaction_candidates" | "app_export_redacted_pdf") {
            if let Some(id) = args.get("document_id").and_then(Value::as_str) {
                let info = docs.list().into_iter().find(|w| w.id == id).ok_or_else(|| ToolError::new("no_such_document", format!("no window has the document {id}")))?;
                if info.kind != Kind::Pdf {
                    return Err(ToolError::invalid(format!("{id} is not a PDF")));
                }
                if name == "app_export_redacted_pdf" && self.service.is_read_only() {
                    return Err(ToolError::new("read_only", "app_export_redacted_pdf writes a file and the server is read-only"));
                }
                let bytes = docs.pdf_bytes(id)?;
                return match name {
                    "app_get_pdf_text" => crate::tools_app::pdf_text_of_bytes(&self.service, &bytes, args),
                    "app_get_pdf_ua_report" => crate::tools_accessibility::pdf_ua_report_of_bytes(&self.service, &bytes),
                    "app_list_pdf_redaction_candidates" => crate::tools_pdf_redaction::list_candidates_of_bytes(&self.service, &bytes, args),
                    _ => crate::tools_pdf_redaction::export_redacted_pdf_of_bytes(&self.service, info.path.as_deref(), &bytes, args),
                };
            }
        }
        // A document this host opened itself (a file by its path, K0194) is used where it is, not through a window.
        if args.get("document_id").and_then(Value::as_str).is_some_and(|id| !is_window_document_id(id) && self.service.documents.contains_key(id)) {
            return self.service.call(name, args);
        }
        let id = args
            .get("document_id")
            .and_then(Value::as_str)
            .filter(|id| is_window_document_id(id))
            .ok_or_else(|| ToolError::invalid("document_id is a window's document: w and a number (app_list_window_documents lists them)"))?
            .to_string();
        if name == "app_open_document" {
            return Err(ToolError::new("unsupported_operation", "a window's document is already open: use its document_id"));
        }
        // The tool must exist and be allowed before a window's document is touched.
        let tool = crate::catalog::catalog().iter().find(|t| t.name == name).ok_or_else(|| ToolError::new("unsupported_operation", format!("no tool {name}")))?;
        if self.service.is_read_only() && tool.access != Access::Read {
            return Err(ToolError::new("read_only", format!("{name} changes something and the server is read-only")));
        }
        let mut taken = docs.take(&id)?;
        taken.path = taken.path.map(whole);
        let serial_in = taken.document.change_serial();
        match self.service.documents.get_mut(&id) {
            Some(open) => {
                let external = serial_in != open.seen_serial;
                open.kind = taken.kind;
                open.source = taken.source;
                open.path = taken.path.unwrap_or_else(|| PathBuf::from(&taken.name));
                open.document = taken.document;
                if external {
                    open.states = states_for(&id, &open.document);
                    open.states_first = open.document.undo_len() - open.document.undo_steps();
                    open.redo_states.clear();
                }
            }
            None => {
                let path = taken.path.unwrap_or_else(|| PathBuf::from(&taken.name));
                let fingerprint = match std::fs::read(&path) {
                    Ok(data) => Fingerprint::of_file(&path, &data),
                    Err(_) => Fingerprint { size: 0, modified: None, sha256: [0; 32] },
                };
                let states = states_for(&id, &taken.document);
                let taken_first = taken.document.undo_len() - taken.document.undo_steps();
                let signed = taken.source.has_signature();
                let has_macros = Kind::has_macros(path.extension().and_then(|e| e.to_str()).unwrap_or(""));
                let open = Open {
                    kind: taken.kind,
                    document: taken.document,
                    source: taken.source,
                    path,
                    fingerprint,
                    signed,
                    has_macros,
                    revision: RevisionInfo { kind: "window_document", commit: None, path: None },
                    states,
                    redo_states: Vec::new(),
                    states_first: taken_first,
                    pinned: false,
                    live: true,
                    seen_serial: serial_in,
                };
                self.service.documents.insert(id.clone(), open);
            }
        }
        let result = if name == "pptx_get_slide_layout" {
            (|| -> Result<Value, ToolError> {
                let number = crate::tools_pptx_layout::validate_layout_args(args)?;
                let open = self.service.open_document(&id)?;
                let presentation = crate::tools_pptx::presentation_of(open)?;
                let _ = crate::tools_pptx::slide_at(presentation, number)?;
                let measured = docs.measure_slide_texts(presentation, number - 1);
                let mut value = crate::tools_pptx_layout::slide_layout_json(presentation, number, measured.as_ref())?;
                if let Some(map) = value.as_object_mut() {
                    map.entry("document_id").or_insert_with(|| Value::String(id.clone()));
                    map.entry("state").or_insert_with(|| Value::String(open.state().to_string()));
                }
                Ok(value)
            })()
        } else if name == "pptx_get_slide_image" {
            (|| -> Result<Value, ToolError> {
                let (number, width) = crate::tools_pptx_layout::validate_image_args(args)?;
                let exporter = self.service.exporter.clone();
                let limits = self.service.limits.clone();
                let open = self.service.open_document(&id)?;
                let presentation = crate::tools_pptx::presentation_of(open)?;
                let _ = crate::tools_pptx::slide_at(presentation, number)?;
                let rendered = docs.render_slide_png(presentation, number, width)?;
                let mut value = crate::tools_pptx_layout::slide_image_json(open, &id, number, width, exporter.as_deref(), rendered, &limits)?;
                if let Some(map) = value.as_object_mut() {
                    map.entry("document_id").or_insert_with(|| Value::String(id.clone()));
                    map.entry("state").or_insert_with(|| Value::String(open.state().to_string()));
                }
                Ok(value)
            })()
        } else if name == "pptx_export_handout" {
            (|| -> Result<Value, ToolError> {
                let allow_dirs = self.service.allow_dirs.clone();
                let exporter = self.service.exporter.clone();
                let open = self.service.open_document(&id)?;
                let presentation = crate::tools_pptx::presentation_of(open)?;
                let parsed = crate::tools_pptx_layout::validate_handout_args(args, presentation.slides.len())?;
                let mut thumbnails = Vec::new();
                if parsed.include_thumbnails {
                    let slide_numbers: Vec<usize> = match &parsed.slides {
                        Some(list) => list.clone(),
                        None => (1..=presentation.slides.len()).collect(),
                    };
                    for n in slide_numbers {
                        if let Some(png) = docs.render_slide_png(presentation, n, 640)? {
                            thumbnails.push((n, png));
                        }
                    }
                }
                let mut value = crate::tools_pptx_layout::export_handout_with_thumbnails(&allow_dirs, exporter.as_deref(), open, &id, &parsed, thumbnails)?;
                if let Some(map) = value.as_object_mut() {
                    map.entry("document_id").or_insert_with(|| Value::String(id.clone()));
                    map.entry("state").or_insert_with(|| Value::String(open.state().to_string()));
                }
                Ok(value)
            })()
        } else {
            self.service.call(name, args)
        };
        let (document, changed) = match self.service.documents.get_mut(&id) {
            Some(open) => {
                let document = std::mem::take(&mut open.document);
                let now = document.change_serial();
                open.seen_serial = now;
                (document, now != serial_in)
            }
            None => return result,
        };
        docs.give_back(&id, document, changed);
        result
    }
}
