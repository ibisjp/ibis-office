// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The `app_*` tools: documents of any kind (design 6.1).

use std::io::Write;

use sha2::{Digest, Sha256};

use ibis_doc_model::Document;
use ibis_formats::Kind;
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, boolean, document_id, object, string};
use crate::error::ToolError;
use std::path::PathBuf;

use ibis_formats::document_types::{self, PickerSubset};
use crate::paths;
use crate::service::{Args, Fingerprint, Open, RevisionInfo, Service, hex};

fn no_running_app() -> ToolError {
    ToolError::new("no_running_app", "no running ibisOffice is connected: start this server with --running-app, with ibisOffice open")
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "app_list_folder_files",
            description: "List the files of a folder (50 at a time): the allowed folder, or one under it (`folder`). `query` is a part of the path, or `type:<kind>` for the OKF knowledge items (Markdown with a frontmatter `type`) of that kind. `next` in the answer is the offset of the next page. Hidden files are left out.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[("folder", string("An allowed folder or one under it (default: the only allowed folder).")), ("query", string("A part of the path, or type:<kind>.")), ("offset", json!({ "type": "integer", "minimum": 0 }))], &[]),
            run: list_folder_files,
        },
        Tool {
            name: "app_get_folder_file",
            description: "Read a text file of an allowed folder (a path from the folder, or an absolute path under it). With `from` (a file of the folder), `path` may be a link relative to it, `/path` from the folder's root, or a Wiki link such as `[[name]]`. `offset` and `limit` page through a long file (characters). A binary file is not read; open a .docx, .xlsx or .pptx with app_open_document.",
            access: Access::Read,
            returns_content: true,
            schema: &|| {
                object(
                    &[
                        ("path", string("The file.")),
                        ("folder", string("An allowed folder or one under it (default: the only allowed folder).")),
                        ("from", string("A file of the folder the path is a link from.")),
                        ("offset", json!({ "type": "integer", "minimum": 0 })),
                        ("limit", json!({ "type": "integer", "minimum": 1 })),
                    ],
                    &["path"],
                )
            },
            run: get_folder_file,
        },
        Tool {
            name: "app_get_pdf_text",
            description: "The text of a PDF: the PDF's pages as text, in reading order (`offset` and `limit` page through it, in characters). `document_id` is a PDF open in a window of the running ibisOffice (app_list_window_documents), or give `path`, a .pdf under an allowed folder. A scanned page has no text.",
            access: Access::Read,
            returns_content: true,
            schema: &|| object(&[("document_id", string("A PDF open in a window (w and a number).")), ("path", string("A .pdf under an allowed folder.")), ("offset", json!({ "type": "integer", "minimum": 0 })), ("limit", json!({ "type": "integer", "minimum": 1 }))], &[]),
            run: get_pdf_text,
        },
        Tool { name: "app_get_version", description: "The version of ibisOffice this server runs.", access: Access::Read, returns_content: false, schema: &|| object(&[], &[]), run: get_version },
        Tool { name: "app_list_documents", description: "The documents that are open.", access: Access::Read, returns_content: false, schema: &|| object(&[], &[]), run: list_documents },
        Tool {
            name: "app_list_window_documents",
            description: "The documents open in the windows of the running ibisOffice (unsaved changes and all), with the document_id each is used by (w and a number): the docx_*, xlsx_* and pptx_* tools work on them where they are, and an edit shows in the window (and is undone with its Undo). Needs the server to be started with --running-app. app_close_document does not close a window's document; app_save_document writes a copy (another name) and leaves the window as it is.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[], &[]),
            run: |_, _| Err(ToolError::new("no_running_app", "no running ibisOffice is connected: start this server with --running-app, with ibisOffice open")),
        },
        Tool {
            name: "app_get_assistant_status",
            description: "The AI Assistant of the running ibisOffice (needs --running-app): the documents of its windows and the change proposals that wait for the user to apply or discard them (each with its run_id). Use it after a reconnect to see what is left.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[], &[]),
            run: |_, _| Err(no_running_app()),
        },
        Tool {
            name: "app_add_assistant_prompt",
            description: "Send an instruction to the AI Assistant of a window of the running ibisOffice (needs --running-app) and get a run_id at once; the Assistant works in the window. A change it proposes is applied or discarded by the user in the window, not here. Read the outcome with app_get_assistant_result, also after this server was restarted.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| object(&[("prompt", string("The instruction.")), ("document_id", string("The window's document (w and a number, from app_list_window_documents). Default: the front window."))], &["prompt"]),
            run: |_, _| Err(no_running_app()),
        },
        Tool {
            name: "app_get_assistant_result",
            description: "The events and the state of an Assistant run (needs --running-app): queued, running, proposed (waits for the user), applied, discarded, failed or stopped. `after` is the number of the last event already seen; the answer says the next one.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[("run_id", string("The run_id app_add_assistant_prompt gave.")), ("after", json!({ "type": "integer", "minimum": 0, "description": "Events up to this number are left out (default 0: all that are kept)." }))], &["run_id"]),
            run: |_, _| Err(no_running_app()),
        },
        Tool {
            name: "app_open_document",
            description: "Open a docx, xlsx or pptx file (under an allowed folder) and get its document_id. Nothing is run and nothing outside the file is fetched.",
            access: Access::Read,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("path", string("The file's path: absolute, or from `folder` (with only one folder allowed, from that). Not needed with revision.kind open_document.")),
                        ("folder", string("An allowed folder the path is from (needed for a relative path when several folders are allowed).")),
                        (
                            "revision",
                            json!({
                                "type": "object",
                                "description": "Which version to read (default: the file as it is on disk now). The result's `revision` says which version was read.",
                                "properties": {
                                    "kind": { "enum": ["working_tree", "git", "open_document"], "description": "working_tree: the file on disk now. git: the file in a commit (read only: it cannot be saved over its own path). open_document: a copy of a document this server has open, as it is now with its unsaved changes." },
                                    "commit": string("With git: the commit's SHA, 4 to 64 hexadecimal digits (not a branch or tag name). The result gives the full SHA."),
                                    "document_id": string("With open_document: the document to copy."),
                                },
                                "required": ["kind"],
                                "additionalProperties": false,
                            }),
                        ),
                        ("password", string("The password of an encrypted file.")),
                        ("ignore_read_only_recommended", boolean("A file set to \"Always open read-only\" (the result's read_only_recommended) is opened read-only: it is not saved over its own path, as Excel's and Word's Open do. true opens it to be saved in place (Excel's IgnoreReadOnlyRecommended); the setting stays in the file.")),
                    ],
                    &[],
                )
            },
            run: open_document,
        },
        Tool {
            name: "app_add_document",
            description: "Make a new, empty document of a kind (docx, xlsx, pptx or vsdx) and get its document_id. In the running ibisOffice it opens in a new window, as a new file (no path, nothing to save yet): write in it with the docx_*, xlsx_* and pptx_* tools by that document_id, and save it with app_save_document. A vsdx is a drawing: it is only made here.",
            access: Access::Create,
            returns_content: false,
            schema: &|| object(&[("kind", json!({ "type": "string", "enum": NEW_KINDS, "description": "The kind of the new document." }))], &["kind"]),
            run: add_document,
        },
        Tool { name: "app_get_document_info", description: "The kind, size, state (unsaved changes, signature, macros) and undo state of an open document.", access: Access::Read, returns_content: false, schema: &|| object(&[document_id()], &["document_id"]), run: get_document_info },
        Tool {
            name: "app_save_document",
            description: "Save an open document to `path` (or, when `path` is omitted, overwrite the opened file for writable formats, or write `<stem>.<ext>` beside it for unwritable imported formats). With an explicit `path`, writing over an existing file needs overwrite: true (\"force\" also when the file changed since it was opened).",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[document_id(), ("path", string("Where to save (optional for a file opened from disk).")), ("overwrite", json!({ "description": "true to replace an existing file; \"force\" to replace even one changed on disk since it was opened.", "enum": [true, false, "force"] })), ("allow_loss", boolean("A Marp deck saved as its Markdown (.md): write it even when the Markdown cannot keep some of its edits (a shape moved, a paragraph aligned, a shape added...); they are listed in warnings. Without it such a save is refused with code marp_edits_lost; a .pptx path keeps everything."))],
                    &["document_id"],
                )
            },
            run: save_document,
        },
        Tool {
            name: "app_close_document",
            description: "Close an open document. A document with unsaved changes is closed only with discard: true.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[document_id(), ("discard", boolean("Drop the unsaved changes."))], &["document_id"]),
            run: close_document,
        },
        Tool {
            name: "app_export_document",
            description: "Write an open document (as it is now, saved or not) as a PDF, or as PNG pictures (one a page: path name-01.png, name-02.png, ...). pdf-ua-1 writes a tagged PDF/UA-1 (ISO 14289-1) accessible PDF; pdfa-2a writes a combined PDF/A-2a + PDF/UA-1 tagged archival PDF; pdfa-2b and pdfa-3b write PDF/A for archiving (3b embeds the document as it is now, under its name). A document that cannot meet the standard's conditions is not written. Needs the ibisOffice program next to this server.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("format", json!({ "enum": EXPORT_FORMATS })),
                        ("path", string("Where to write (.pdf, or .png whose name gets -01, -02, ...).")),
                        ("range", string("The pages or slides, from 1: 1,3-5.")),
                        ("width", crate::catalog::integer("PNG width in pixels (16 to 8192). Without it the picture is the page's width at the resolution (`dpi`, or the one of the settings, 400 by default).")),
                        ("dpi", crate::catalog::integer("PNG resolution in dots per inch: the picture is the page's size in inches times it. `width` wins when both are given.")),
                        ("overwrite", boolean("Replace files that are there.")),
                        ("paper", string("The paper the pages are printed on, as `--print-paper`: a3, a4, a5, b4, b5, letter, legal, tabloid or <width>x<height>mm (a presentation's pages and handouts are put on it as PowerPoint prints). Default: the pages' own size.")),
                        ("fit_paper", boolean("With paper: scale the pages to fit it (default true); false puts them at 100 %.")),
                    ],
                    &["document_id", "format", "path"],
                )
            },
            run: export_document,
        },
        Tool {
            name: "app_export_markdown_comparison",
            description: "Compare two Markdown files (before and after) and write a .docx with native Word tracked changes (w:ins / w:del).",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("before_path", string("Path to the original Markdown file (.md / .markdown) inside an allowed folder.")),
                        ("after_path", string("Path to the revised Markdown file (.md / .markdown) inside an allowed folder.")),
                        ("output_path", string("Where to write the comparison .docx inside an allowed folder.")),
                        ("author", string("Tracked-changes author name (default Reviewer).")),
                        ("date", string("ISO-8601 UTC timestamp for tracked changes (default 2026-01-01T00:00:00Z).")),
                        ("overwrite", boolean("Replace an existing file at output_path (default false).")),
                    ],
                    &["before_path", "after_path", "output_path"],
                )
            },
            run: export_markdown_comparison,
        },
        Tool {
            name: "app_export_structured_markdown",
            description: "Export a .docx (by document_id or source_path) to structured Markdown with external image assets, tracked-changes mode (critic / accept / reject), and optional heading promotion.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("source_path", string("Path to a .docx/.docm/.dotx file inside an allowed folder (alternative to document_id).")),
                        ("output_path", string("Where to write the .md / .markdown file inside an allowed folder.")),
                        ("assets_dir", string("Relative subfolder under output_path's folder for extracted images (default assets).")),
                        ("track_changes", json!({ "enum": ["critic", "accept", "reject"], "description": "How tracked changes are exported (default critic)." })),
                        ("promote_headings", boolean("Promote standalone numbered/article bold paragraphs to Markdown headings (default false).")),
                        ("overwrite", boolean("Replace an existing file at output_path (default false).")),
                    ],
                    &["output_path"],
                )
            },
            run: export_structured_markdown_tool,
        },
        Tool { name: "app_undo_document", description: "Undo the last edits (one tool call is one step).", access: Access::Edit, returns_content: false, schema: &|| object(&[document_id(), ("count", crate::catalog::integer("How many steps (default 1)."))], &["document_id"]), run: undo_document },
        Tool { name: "app_redo_document", description: "Redo what was undone.", access: Access::Edit, returns_content: false, schema: &|| object(&[document_id(), ("count", crate::catalog::integer("How many steps (default 1)."))], &["document_id"]), run: redo_document },
    ]
}

/// The kinds `app_add_document` makes, as the tool's `kind` says them (the same words as `app_get_document_info`'s `kind`).
pub const NEW_KINDS: [&str; 4] = document_types::NEW_DOCUMENT_KINDS;

/// The kind a `kind` argument of `app_add_document` names (K0196).
pub fn new_kind_of(args: &Value) -> Result<Kind, ToolError> {
    match args.opt_str("kind")? {
        Some(other) => {
            if NEW_KINDS.iter().any(|k| k.eq_ignore_ascii_case(other))
                && let Some(kind) = Kind::from_own_extension(other)
            {
                return Ok(kind);
            }
            Err(ToolError::invalid(format!("kind {other:?} cannot be made: it is one of {}", NEW_KINDS.join(", "))))
        }
        None => Err(ToolError::invalid(format!("kind is needed: one of {}", NEW_KINDS.join(", ")))),
    }
}

/// A new, empty document of `kind` in this service (a server without windows: the document is the service's, saved with `app_save_document`).
fn add_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let kind = new_kind_of(args)?;
    if service.documents.len() >= service.limits.max_documents {
        return Err(ToolError::new("out_of_range", format!("{} documents are open already; close one first", service.documents.len())));
    }
    let bytes = ibis_formats::blank_file(kind).map_err(|e| ToolError::new("internal", e.to_string()))?;
    let opened = ibis_formats::open(bytes).map_err(|e| ToolError::new("internal", e.to_string()))?;
    let presentation = if kind == Kind::Diagram { ibis_formats::blank(kind) } else { opened.presentation };
    let mut document = Document::new(presentation);
    document.reset_history();
    let path = PathBuf::new();
    let fingerprint = Fingerprint { size: 0, modified: None, sha256: [0; 32] };
    let id = service.new_document_id();
    let states = vec![Open::first_state(&fingerprint)];
    let open = Open { kind, document, source: opened.source, path, fingerprint, signed: false, has_macros: false, revision: RevisionInfo { kind: "new", commit: None, path: None }, states, redo_states: Vec::new(), states_first: 0, pinned: false, live: false, seen_serial: 0 };
    let info = describe(&id, &open);
    service.documents.insert(id, open);
    Ok(info)
}

/// The word a kind is told by (`docx`, `xlsx`, `pptx`, `vsdx`, `pdf`).
pub fn kind_word(kind: Kind) -> &'static str {
    kind_name(kind)
}

fn kind_name(kind: Kind) -> &'static str {
    kind.own_extension()
}

fn get_version(service: &mut Service, _: &Value) -> Result<Value, ToolError> {
    Ok(json!({ "name": "ibisOffice", "version": service.version }))
}

fn describe(id: &str, open: &Open) -> Value {
    let presentation = open.document.presentation();
    let mut info = json!({
        "document_id": id,
        "kind": kind_name(open.kind),
        "path": paths::shown(&open.path),
        "dirty": open.document.is_dirty(),
        "signed": open.signed,
        "has_macros": open.has_macros,
        "can_undo": open.document.can_undo(),
        "can_redo": open.document.can_redo(),
        "revision": open.revision_json(),
        // Not written over its own path (a version read from a Git commit, a file set to 「常に読み取り専用で開く」: #460).
        "read_only": open.pinned,
        // The file is set to 「常に読み取り専用で開く」 (#460).
        "read_only_recommended": presentation.read_only_recommended || presentation.flow.as_ref().is_some_and(|f| f.read_only_recommended),
    });
    match open.kind {
        Kind::Document => {
            if let Some(flow) = presentation.flow.as_ref() {
                info["paragraphs"] = json!(flow.body.iter().filter(|b| matches!(b, ibis_doc_model::flow::Block::Paragraph(_))).count());
                info["tables"] = json!(flow.body.iter().filter(|b| matches!(b, ibis_doc_model::flow::Block::Table(_))).count());
                info["properties"] = crate::tools_xlsx_read::properties_json(&flow.properties);
                info["tracking_changes"] = json!(flow.track_changes);
            }
        }
        Kind::Workbook => {
            info["sheets"] = json!(presentation.slides.len());
            if let Some(w) = presentation.workbook.as_ref() {
                info["calculation"] = json!({ "mode": match w.calc_mode { ibis_doc_model::sheet::CalcMode::Manual => "manual", ibis_doc_model::sheet::CalcMode::AutoNoTable => "automatic_except_tables", _ => "automatic" }, "iterative": w.iterate, "max_iterations": w.max_iterations, "max_change": w.max_change.0 });
                info["properties"] = crate::tools_xlsx_read::properties_json(&w.properties);
            }
        }
        _ => {
            info["slides"] = json!(presentation.slides.len());
            info["slide_size"] = json!({ "width": presentation.slide_size.width as f64 / 12700.0, "height": presentation.slide_size.height as f64 / 12700.0 });
            info["properties"] = crate::tools_xlsx_read::properties_json(&presentation.properties);
            let m = &presentation.header_footer;
            info["header_footer"] = json!({ "date": m.date, "slide_number": m.number, "footer": m.footer, "hide_on_title": !m.on_title_slides });
        }
    }
    info
}

fn list_documents(service: &mut Service, _: &Value) -> Result<Value, ToolError> {
    let documents: Vec<Value> = service.documents.iter().map(|(id, open)| describe(id, open)).collect();
    Ok(json!({ "documents": documents }))
}

/// Which version a call asks for.
enum Version {
    WorkingTree,
    Git(String),
    OpenDocument(String),
}

fn parse_version(args: &Value) -> Result<Version, ToolError> {
    let revision = match args.get("revision") {
        None | Some(Value::Null) => return Ok(Version::WorkingTree),
        Some(r) if r.is_object() => r,
        Some(_) => return Err(ToolError::invalid("revision is an object: { \"kind\": \"working_tree\" | \"git\" | \"open_document\", ... }")),
    };
    if let Some(map) = revision.as_object()
        && let Some(key) = map.keys().find(|k| !["kind", "commit", "document_id"].contains(&k.as_str()))
    {
        return Err(ToolError::invalid(format!("revision.{key} is not an argument")));
    }
    match revision.str_arg("kind").map_err(|_| ToolError::invalid("revision.kind is working_tree, git or open_document"))? {
        "working_tree" => Ok(Version::WorkingTree),
        "git" => Ok(Version::Git(revision.opt_str("commit")?.ok_or_else(|| ToolError::invalid("revision.commit is required with git"))?.to_string())),
        "open_document" => Ok(Version::OpenDocument(revision.opt_str("document_id")?.ok_or_else(|| ToolError::invalid("revision.document_id is required with open_document"))?.to_string())),
        other => Err(ToolError::invalid(format!("revision.kind {other:?} is not working_tree, git or open_document"))),
    }
}

fn open_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let version = parse_version(args)?;
    if let Version::OpenDocument(from) = &version {
        // A copy of a document this server has open, as it is now (its unsaved changes too).
        if service.documents.len() >= service.limits.max_documents {
            return Err(ToolError::new("out_of_range", format!("{} documents are open already; close one first", service.documents.len())));
        }
        let Some(source) = service.documents.get(from) else {
            return Err(ToolError::new("unsupported_revision", format!("{from} is not a document this server has open (a document open in the ibisOffice window is another program's: it cannot be read from here yet)")));
        };
        let mut document = Document::new(source.document.presentation().clone());
        document.set_file(Some(paths::shown(&source.path)));
        if source.document.is_dirty() {
            document.mark_dirty();
        }
        let open = Open {
            kind: source.kind,
            document,
            source: source.source.clone(),
            path: source.path.clone(),
            fingerprint: source.fingerprint.clone(),
            signed: source.signed,
            has_macros: source.has_macros,
            revision: RevisionInfo { kind: "open_document", commit: source.revision.commit.clone(), path: source.revision.path.clone() },
            states: vec![source.state().to_string()],
            redo_states: Vec::new(),
            states_first: 0,
            pinned: source.pinned,
            live: false,
            seen_serial: 0,
        };
        let id = service.new_document_id();
        let info = describe(&id, &open);
        service.documents.insert(id, open);
        return Ok(info);
    }
    let git = matches!(version, Version::Git(_));
    // K0173 R11/R12 + K0189 T18: every editable format from the single table (excluding read-only PDF / fixed-layout / foreign viewers) opens via the single `open_policy`.
    let openable: Vec<&str> = document_types::mcp_openable_extensions()
        .into_iter()
        .filter(|ext| {
            let Some(kind) = ibis_formats::Kind::from_extension(ext) else { return false };
            let facts = ibis_formats::save_format::SaveFacts { kind, marp: false, law: false };
            ibis_formats::save_format::open_policy(facts, &format!("file.{ext}")) != ibis_formats::save_format::OpenPolicy::ReadOnly
        })
        .collect();
    let located = paths::locate(&service.allow_dirs, args.opt_str("folder")?, args.str_arg("path")?, &openable, !git)?;
    let path = located.real.clone();
    if service.documents.len() >= service.limits.max_documents {
        return Err(ToolError::new("out_of_range", format!("{} documents are open already; close one first", service.documents.len())));
    }
    let (data, commit) = if let Version::Git(commit) = &version {
        let file = crate::git_read::read_commit(&service.allow_dirs, &path, commit, service.limits.max_file_size)?;
        (file.data, Some(file.commit))
    } else {
        let size = std::fs::metadata(&path).map_err(|e| ToolError::new("file_not_found", e.to_string()))?.len();
        if size > service.limits.max_file_size {
            return Err(ToolError::new("file_too_large", format!("{size} bytes; the limit is {} (--max-file-size)", service.limits.max_file_size)));
        }
        (std::fs::read(&path).map_err(|e| ToolError::new("file_not_found", e.to_string()))?, None)
    };
    // A protected file (a password on an Office file, a Word, Excel or PowerPoint 97-2003 one): opened with the `password` given, else the answer is that it needs one (GitHub issue #347).
    let data = if ibis_formats::is_encrypted(&data) {
        let Some(password) = args.opt_str("password")? else {
            return Err(ToolError::new("needs_password", "the file is protected with a password; give it as `password`"));
        };
        ibis_formats::decrypt(&data, password).map_err(|e| {
            if e == ibis_formats::DecryptError::WrongPassword {
                ToolError::new("wrong_password", "the password is not the file's")
            } else {
                ToolError::new("unsupported_format", e.to_string())
            }
        })?
    } else {
        data
    };
    let revision = RevisionInfo { kind: if git { "git" } else { "working_tree" }, commit, path: Some(located.relative()) };
    let ignore_recommended = args.opt_bool("ignore_read_only_recommended")?.unwrap_or(false);
    let mut info = open_data(service, data, path, revision, git)?;
    // #460: a file set to 「常に読み取り専用で開く」 is opened read-only, without a question (no person answers here), as Excel's and Word's object
    // models open it (measured 2026-12-19): not written over its own path, a copy under another name is.
    if info["read_only_recommended"] == json!(true) && !ignore_recommended
        && let Some(open) = info["document_id"].as_str().and_then(|id| service.documents.get_mut(id))
    {
        open.pinned = true;
        info["read_only"] = json!(true);
    }
    Ok(info)
}

/// The bytes of a file read as the version `revision` says, opened as a new document.
fn open_data(service: &mut Service, data: Vec<u8>, path: PathBuf, revision: RevisionInfo, pinned: bool) -> Result<Value, ToolError> {
    if let Some(expanded) = paths::expanded_size(&data)
        && expanded > (data.len() as u64).saturating_mul(service.limits.max_expansion).max(1 << 20)
    {
        return Err(ToolError::new("file_too_large", format!("the file would expand to {expanded} bytes (more than {} times its size)", service.limits.max_expansion)));
    }
    let fingerprint = Fingerprint::of_file(&path, &data);
    let ext = path.extension().and_then(|e| e.to_str());
    let has_macros = Kind::has_macros(ext.unwrap_or(""));
    let is_table = ext.is_some_and(ibis_formats::Kind::is_text_table_extension);
    let is_markdown = ext.is_some_and(document_types::is_markdown);
    let opened = (if let Some(hangul) = ibis_formats::hwp::Format::detect(ext, &data) {
        hangul.open(&data)
    } else if ibis_formats::wpd::detect(ext, &data) {
        ibis_formats::wpd::open(&data)
    } else if ibis_formats::eml::detect(ext, &data) {
        ibis_formats::eml::open(&data)
    } else if ext.is_some_and(ibis_formats::epub::is_extension) || ibis_formats::epub::is_epub(&data) {
        ibis_formats::open(data)
    } else if is_table {
        ibis_odf::open_progressive_table_with(data, usize::MAX, None).map(|(opened, _)| opened)
    } else if is_markdown {
        // Its pictures read from its folder, as the window reads them.
        ibis_formats::markdown::open_markdown_file(data, path.parent())
    } else if let Some(format) = ibis_formats::docx_convert::DocxConvertFormat::from_path(&path).and_then(|f| f.by_content(&data)) {
        if format == ibis_formats::docx_convert::DocxConvertFormat::Odt {
            ibis_odf::import_odt(&data)
        } else {
            ibis_formats::docx_convert::import_docx_format(&data, format)
        }
    } else {
        // The service has no UI language: it makes new files as `ibis_formats::blank_file` does (Japanese), and reads an ODP's theme for
        // the same language.
        ibis_odf::open_for_locale(data, "ja")
    })
    .map_err(|e| {
        let message = e.to_string();
        if message.contains("パスワード") || message.contains("暗号") || message.to_ascii_lowercase().contains("password") || message.to_ascii_lowercase().contains("encrypt") {
            ToolError::new("needs_password", "the file is encrypted")
        } else {
            ToolError::new("unsupported_format", message)
        }
    })?;
    let kind = Kind::of(&opened.presentation);
    if kind == Kind::Pdf {
        return Err(ToolError::new("unsupported_format", "a PDF is not an editable document"));
    }
    let signed = opened.source.has_signature();
    let mut document = Document::new(opened.presentation);
    document.set_file(Some(paths::shown(&path)));
    let id = service.new_document_id();
    let states = vec![Open::first_state(&fingerprint)];
    let open = Open { kind, document, source: opened.source, path, fingerprint, signed, has_macros, revision, states, redo_states: Vec::new(), states_first: 0, pinned, live: false, seen_serial: 0 };
    let info = describe(&id, &open);
    service.documents.insert(id, open);
    Ok(info)
}

fn get_document_info(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let open = service.open_document(id)?;
    Ok(describe(id, open))
}

fn close_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let discard = args.opt_bool("discard")?.unwrap_or(false);
    let open = service.open_document(id)?;
    if open.live {
        return Err(ToolError::new("unsupported_operation", "a window's document is closed in its window"));
    }
    if open.document.is_dirty() && !discard {
        return Err(ToolError::new("discard_required", "the document has unsaved changes: save it, or close it with discard: true"));
    }
    service.documents.remove(id);
    Ok(json!({ "closed": true }))
}

fn steps(args: &Value) -> Result<usize, ToolError> {
    Ok(args.opt_usize("count")?.unwrap_or(1).clamp(1, 1000))
}

fn undo_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let count = steps(args)?;
    let open = service.open_document(args.str_arg("document_id")?)?;
    let done = (0..count).take_while(|_| open.document.undo()).count();
    Ok(json!({ "undone": done, "dirty": open.document.is_dirty(), "can_undo": open.document.can_undo(), "can_redo": open.document.can_redo() }))
}

fn redo_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let count = steps(args)?;
    let open = service.open_document(args.str_arg("document_id")?)?;
    let done = (0..count).take_while(|_| open.document.redo()).count();
    Ok(json!({ "redone": done, "dirty": open.document.is_dirty(), "can_undo": open.document.can_undo(), "can_redo": open.document.can_redo() }))
}

fn save_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let overwrite = match args.get("overwrite") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => "no",
        Some(Value::Bool(true)) => "yes",
        Some(Value::String(s)) if s == "force" => "force",
        Some(_) => return Err(ToolError::invalid("overwrite is true, false or \"force\"")),
    };
    let allow_loss = args.opt_bool("allow_loss")?.unwrap_or(false);
    // What a document is saved as is chosen by the name, as every save chooses it (`ibis_formats::save_format`, `crate::save_bytes`): the extensions it is written as are taken (D6).
    let (facts, default_path, implicit_overwrite) = {
        let open = service.open_document(id)?;
        let name = open.path.file_name().map(|n| n.to_string_lossy().into_owned());
        let facts = ibis_formats::save_format::SaveFacts::of(open.document.presentation(), name.as_deref());
        let (default_path, implicit_overwrite) = if args.opt_str("path")?.is_none() {
            if open.path.as_os_str().is_empty() {
                return Err(ToolError::invalid("path is required for a new document"));
            }
            let orig_name = name.as_deref().unwrap_or("");
            // K0173 D9/R11/R12: follow the single `open_policy` when `path` is omitted.
            match ibis_formats::save_format::open_policy(facts, orig_name) {
                ibis_formats::save_format::OpenPolicy::ReadOnly => {
                    return Err(ToolError::new("read_only", format!("{} is read-only and cannot be saved in place", paths::shown(&open.path))));
                }
                ibis_formats::save_format::OpenPolicy::Overwrite => (Some(open.path.to_string_lossy().into_owned()), true),
                ibis_formats::save_format::OpenPolicy::AskSaveAs(_) | ibis_formats::save_format::OpenPolicy::NewFromTemplate => {
                    let proposed = ibis_formats::save_format::proposed_save_name(facts, orig_name);
                    (Some(open.path.with_file_name(proposed).to_string_lossy().into_owned()), false)
                }
            }
        } else {
            (None, false)
        };
        (facts, default_path, implicit_overwrite)
    };
    let path_arg = match args.opt_str("path")? {
        Some(p) => p.to_string(),
        None => default_path.ok_or_else(|| ToolError::invalid("path is required"))?,
    };
    let extensions = ibis_formats::save_format::writable_extensions(facts);
    let target = paths::resolve(&service.allow_dirs, &path_arg, &extensions, false)?;
    let has_exporter = service.exporter.is_some();
    let open = service.open_document(id)?;
    let same_file = target == open.path;
    if same_file && open.live {
        return Err(ToolError::new("read_only", "this is a document of an ibisOffice window: its own file is written from the window (save it under another name here, to write a copy)"));
    }
    if same_file && open.pinned {
        let why = if open.revision.kind == "git" { "a version read from a Git commit" } else { "a file set to open read-only (open it with ignore_read_only_recommended to write it)" };
        return Err(ToolError::new("read_only", format!("this is {why}: it is not written over its own path (save it under another name)")));
    }
    if target.exists() {
        // The file on disk must be the one the caller read (design 159, 3.3); `overwrite: "force"` does not skip it.
        if let Some(expected) = args.opt_str("expected_revision")? {
            let on_disk = std::fs::read(&target).map(|d| hex(&Sha256::digest(&d))).unwrap_or_default();
            if !on_disk.eq_ignore_ascii_case(expected) {
                return Err(ToolError::new("revision_mismatch", format!("the file on disk has file_sha256 {on_disk} but expected_revision is {expected}: read it again")));
            }
        }
        if overwrite == "no" && !implicit_overwrite {
            return Err(ToolError::new("not_allowed_path", format!("{} exists: pass overwrite: true to replace it", target.display())));
        }
        if same_file && overwrite != "force" && !open.fingerprint.still(&target) {
            return Err(ToolError::new("file_changed_on_disk", "the file changed on disk after it was opened: pass overwrite: \"force\" to replace it anyway"));
        }
    }
    // A Marp deck saved as a .pptx (whether unedited or edited through MCP): made by the program's `--export pptx` (`export_document`), which fits
    // its shrinking boxes by the drawing as the window does (this server draws no text), so the window, the command line and this server write one
    // fitted .pptx (GitHub #404 E7 / MCP post-edit fit).
    let fitted_deck = has_exporter && open.document.presentation().marp.is_some() && document_types::path_has_ext(&target, document_types::EXT_PPTX);
    if fitted_deck {
        export_document(service, &json!({ "document_id": id, "format": "pptx", "path": target.to_string_lossy(), "overwrite": true }))?;
        let bytes = std::fs::metadata(&target).map_err(|e| ToolError::new("internal", e.to_string()))?.len();
        return Ok(json!({ "saved": true, "path": paths::shown(&target), "bytes": bytes, "warnings": [] }));
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let model = open.document.presentation();
    // A Marp deck written as its Markdown: what the Markdown does not keep of the edits is not dropped without a word (K0284).
    let mut warnings = Vec::new();
    if model.marp.is_some() && ibis_formats::save_format::choose(facts, &name) == Ok(ibis_formats::save_format::SaveFormat::MarpMarkdown) {
        let losses = ibis_formats::marp::loss::losses(model, open.path.parent());
        if !losses.is_empty() {
            let list = ibis_formats::marp::loss::describe(&losses);
            if !allow_loss {
                return Err(ToolError::new("marp_edits_lost", format!("{} would lose edits its Markdown cannot say: {list}. Save it as a .pptx to keep them, or pass allow_loss: true to write the Markdown anyway", paths::shown(&target))));
            }
            warnings.push(json!({ "code": "marp_edits_lost", "message": format!("the Markdown does not keep these edits: {list}") }));
        }
    }
    let sheet = model.workbook.as_ref().map(|w| w.active_tab).unwrap_or(0);
    let request = crate::save_bytes::SaveRequest { model, source: Some(&open.source), name: &name, facts, sheet, copy: false };
    let bytes = match crate::save_bytes::bytes(&request) {
        Ok(saved) => saved.bytes,
        Err(refused @ crate::save_bytes::SaveError::Refused(_)) => return Err(ToolError::new("unsupported_format", format!("{}: {refused}", paths::shown(&target)))),
        Err(failed) => return Err(ToolError::new("internal", failed.to_string())),
    };
    // What Word refuses in a control for text only was put in one (K0433).
    for control in open.source.controls_made_rich() {
        warnings.push(json!({ "code": "content_control_made_rich", "message": format!("the content control \"{control}\" is for text only and Word does not open one that holds a link, a field, a picture or several paragraphs: it was saved as a rich text control, no longer bound to a document property") }));
    }
    write_replacing(&target, &bytes)?;
    if !open.live {
        open.document.mark_clean();
    }
    if same_file {
        open.fingerprint = Fingerprint::of_file(&target, &bytes);
    }
    if open.signed {
        warnings.push(json!({ "code": "signatures_removed", "message": "the file was digitally signed; a saved edit removes the signature" }));
    }
    Ok(json!({ "saved": true, "path": paths::shown(&target), "bytes": bytes.len(), "warnings": warnings }))
}

/// The file written whole next to `target` and put in its place by a rename: a failure leaves the old file as it was.
pub(crate) fn write_replacing(target: &std::path::Path, bytes: &[u8]) -> Result<(), ToolError> {
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("document");
    let temp = target.with_file_name(format!(".{name}.ibis-saving"));
    let write = || -> std::io::Result<()> {
        // What stands where the temporary file goes (a link, say) is taken away, not written through: `create_new` (O_EXCL) never follows a link, so a link placed there cannot carry the
        // write to a file outside the allowed folders (GitHub issue #334).
        if std::fs::symlink_metadata(&temp).is_ok() {
            std::fs::remove_file(&temp)?;
        }
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        // The second half of a window's save the link makes (K0200 D10): the bytes written, 1 MiB at a time (nothing is shown when no window's save is reported).
        let progress = ibis_formats::progress::of_this_thread();
        progress.bytes_begin(bytes.len() as u64);
        for piece in bytes.chunks(1 << 20) {
            file.write_all(piece)?;
            progress.bytes_written(piece.len() as u64);
        }
        if bytes.is_empty() {
            progress.bytes_written(1);
        }
        file.sync_all()?;
        std::fs::rename(&temp, target)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        ToolError::new("internal", format!("{}: {e}", target.display()))
    })
}

/// A paper name `--print-paper` takes (`<width>x<height>mm` is 10 to 5000 mm each, as the program takes it): letters, digits, `x` and `.` only, so nothing else is passed on.
fn valid_paper(text: &str) -> bool {
    matches!(text, "a3" | "a4" | "a5" | "b4" | "b5" | "letter" | "legal" | "tabloid")
        || text.strip_suffix("mm").and_then(|n| n.split_once('x')).is_some_and(|(w, h)| [w, h].iter().all(|v| !v.is_empty() && v.len() <= 7 && v.bytes().all(|b| b.is_ascii_digit() || b == b'.') && v.parse::<f32>().is_ok_and(|n| (10.0..=5000.0).contains(&n))))
}

/// A folder of this export's own under the app's temporary folder (`ibis_doc_model::app_temp`, not the shared system one): its name cannot be guessed and it is made new (it fails if the name is taken, and another is tried), with the owner alone
/// allowed in (unix), so that another user of a shared temporary folder cannot have it made beforehand or put another in its place (GitHub issue #335).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn make_work_dir(id: &str) -> std::io::Result<PathBuf> {
    ibis_doc_model::app_temp::new_work_dir(&format!("ibisoffice-export-{id}"))
}

/// (The browser has no exporter program and no folders: the export is not made there.)
#[cfg(target_family = "wasm")]
pub(crate) fn make_work_dir(_id: &str) -> std::io::Result<PathBuf> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "an export is not made in the browser"))
}

/// The formats `app_export_document` writes: those of the program's `--export` it runs (`cli_help::EXPORT_FORMATS` of ibis-office-app) that make a PDF or pictures.
/// `pptx`: a presentation as a .pptx (a Marp deck's boxes fitted by the drawing, as the window fits them: GitHub #404).
pub const EXPORT_FORMATS: [&str; 7] = document_types::MCP_EXPORT_FORMATS;

#[allow(clippy::disallowed_methods)] // runs the exporter program: never in the browser
fn export_document(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    use std::process::{Command, Stdio};

    let id = args.str_arg("document_id")?;
    let format = args.str_arg("format")?;
    if !EXPORT_FORMATS.contains(&format) {
        return Err(ToolError::invalid(format!("format is one of {}", EXPORT_FORMATS.join(", "))));
    }
    // A PDF/A is a PDF file (#378).
    let extension_of_output = match format {
        "png" => "png",
        f if f == document_types::EXT_PPTX => document_types::EXT_PPTX,
        _ => document_types::EXT_PDF,
    };
    let target = paths::resolve(&service.allow_dirs, args.str_arg("path")?, &[extension_of_output], false)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    let range = args.opt_str("range")?.map(str::to_string);
    if range.as_deref().is_some_and(|r| r.is_empty() || !r.bytes().all(|b| b.is_ascii_digit() || b == b',' || b == b'-')) {
        return Err(ToolError::invalid("range is pages from 1, like 1,3-5"));
    }
    let width = args.opt_usize("width")?;
    let dpi = args.opt_usize("dpi")?;
    if dpi.is_some_and(|d| d == 0) {
        return Err(ToolError::invalid("dpi is a number of dots per inch, 1 or more"));
    }
    if width.is_some_and(|w| !(16..=8192).contains(&w)) {
        return Err(ToolError::invalid("width is 16 to 8192 pixels"));
    }
    let paper = args.opt_str("paper")?.map(|p| p.trim().to_ascii_lowercase());
    if paper.as_deref().is_some_and(|p| !valid_paper(p)) {
        return Err(ToolError::invalid("paper is a3, a4, a5, b4, b5, letter, legal, tabloid or <width>x<height>mm"));
    }
    let fit_paper_given = args.opt_bool("fit_paper")?;
    let fit_paper = fit_paper_given.unwrap_or(true);
    if paper.is_some() && format == "png" {
        return Err(ToolError::invalid("paper is for pdf: a picture has no paper"));
    }
    if fit_paper_given.is_some() && paper.is_none() {
        return Err(ToolError::invalid("fit_paper needs paper"));
    }
    let exporter = service.exporter.clone().ok_or_else(|| ToolError::new("unsupported_operation", "this server has no ibisOffice program to export with"))?;
    let stem = target.file_stem().and_then(|s| s.to_str()).unwrap_or("document").to_string();
    let open = service.open_document(id)?;
    // A Marp deck (GitHub #404) is given to the exporter as its Markdown from its own folder while untouched (so relative pictures resolve);
    // once edited, it is passed as a temporary .pptx with `IBIS_FIT_TEXT_BOXES=1` so edits are kept and shrinking text boxes are refitted.
    let deck = open.document.presentation().marp.is_some();
    let (bytes, extension) = if deck && !open.document.is_dirty() && open.path.is_file() {
        (Vec::new(), document_types::EXT_MD.to_string())
    } else if deck {
        // save-bytes-ok: the document given to the exporter (a PDF, PNG or fitted .pptx is written, not this).
        (crate::save_bytes::package(&open.source, open.document.presentation()).map_err(|e| ToolError::new("internal", e.to_string()))?, document_types::EXT_PPTX.to_string())
    } else {
        let bytes = crate::save_bytes::package(&open.source, open.document.presentation()).map_err(|e| ToolError::new("internal", e.to_string()))?;
        (bytes, open.path.extension().and_then(|e| e.to_str()).unwrap_or(document_types::EXT_DOCX).to_string())
    };
    let original_deck = deck && extension == document_types::EXT_MD;
    let fit_edited_deck = deck && !original_deck;
    if paper.is_some() && !document_types::is_slide_deck_paper_extension(&extension) {
        return Err(ToolError::new("unsupported_operation", "paper is for a presentation: the page of a document or a sheet is its own page setup's"));
    }
    // The document as it is now is written to a folder of its own, drawn there, and what is drawn is moved to where it was asked.
    let work = make_work_dir(id.trim_start_matches('d')).map_err(|e| ToolError::new("internal", e.to_string()))?;
    let (input_dir, out_dir) = (work.join("in"), work.join("out"));
    let make = || -> std::io::Result<()> {
        std::fs::create_dir(&input_dir)?;
        std::fs::create_dir(&out_dir)
    };
    make().map_err(|e| ToolError::new("internal", e.to_string()))?;
    let result = (|| -> Result<Vec<PathBuf>, ToolError> {
        // Under the document's own name: a PDF/A-3b embeds the file as it is named (#378), not as the work's name.
        let own_name = open.path.file_name().filter(|n| std::path::Path::new(n).extension().and_then(|e| e.to_str()) == Some(extension.as_str()));
        let input = if original_deck {
            open.path.clone()
        } else {
            let input = own_name.map_or_else(|| input_dir.join(format!("export.{extension}")), |name| input_dir.join(name));
            std::fs::write(&input, &bytes).map_err(|e| ToolError::new("internal", e.to_string()))?;
            input
        };
        let mut command = Command::new(&exporter);
        command.arg("--export").arg(format).arg("--out-dir").arg(&out_dir);
        if fit_edited_deck {
            command.env("IBIS_FIT_TEXT_BOXES", "1");
        }
        if let Some(range) = &range {
            command.arg("--range").arg(range);
        }
        if let Some(paper) = &paper {
            command.arg("--print-paper").arg(paper);
            if !fit_paper {
                command.arg("--no-print-fit-paper");
            }
        }
        if let (Some(width), "png") = (width, format) {
            command.arg("--width").arg(width.to_string());
        }
        if let (Some(dpi), "png") = (dpi, format) {
            command.arg("--dpi").arg(dpi.to_string());
        }
        let mut child = command.arg(&input).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| ToolError::new("internal", format!("{}: {e}", exporter.display())))?;
        // Not more than 5 minutes.
        let started = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > std::time::Duration::from_secs(300) => {
                    let _ = child.kill();
                    return Err(ToolError::new("internal", "the export took more than 5 minutes"));
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
                Err(e) => return Err(ToolError::new("internal", e.to_string())),
            }
        };
        if !status.success() {
            let mut message = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut stderr, &mut message);
            }
            return Err(ToolError::new("internal", format!("the export failed: {}", message.trim())));
        }
        let mut made: Vec<PathBuf> = std::fs::read_dir(&out_dir).map_err(|e| ToolError::new("internal", e.to_string()))?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()) == Some(extension_of_output)).collect();
        made.sort();
        if made.is_empty() {
            return Err(ToolError::new("internal", "the export wrote nothing"));
        }
        // Where each goes: a PDF is the path; a picture is the path's name with -01, -02 (the number the export gave it).
        let dir = target.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let places: Vec<PathBuf> = made
            .iter()
            .map(|file| {
                if extension_of_output != "png" {
                    target.clone()
                } else {
                    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let number = name.rsplit('-').next().unwrap_or("01");
                    dir.join(format!("{stem}-{number}.png"))
                }
            })
            .collect();
        if !overwrite && let Some(there) = places.iter().find(|p| p.exists()) {
            return Err(ToolError::new("not_allowed_path", format!("{} exists: pass overwrite: true to replace it", there.display())));
        }
        for (file, place) in made.iter().zip(&places) {
            let data = std::fs::read(file).map_err(|e| ToolError::new("internal", e.to_string()))?;
            write_replacing(place, &data)?;
        }
        Ok(places)
    })();
    let _ = std::fs::remove_dir_all(&work);
    let places = result?;
    Ok(json!({ "exported": true, "files": places.iter().map(|p| paths::shown(p)).collect::<Vec<_>>() }))
}

/// GitHub issue #432 (`tasks/doc/test-design/issue-432-win-save-icon-pos.md`, T07): the MCP save writes a file that is there over itself, through the shared overwrite. Ignored
/// until that is made; the one who makes it takes the `#[ignore]` away.
#[cfg(test)]
mod issue432_tests {
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/save-tests/issue432-mcp")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    #[ignore = "#432: waiting for the shared overwrite in place"]
    fn issue432_t07_the_mcp_save_writes_the_file_over_itself() {
        let dir = folder("t07");
        let path = dir.join("book.xlsx");
        std::fs::write(&path, b"old bytes").unwrap();
        #[cfg(unix)]
        let before = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&path).unwrap());
        // A hard link sees the new bytes only when the file itself was written (on every OS).
        let other = dir.join("same book.xlsx");
        std::fs::hard_link(&path, &other).unwrap();
        super::write_replacing(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read(&other).unwrap(), b"new", "the save put another file in the place of the one that was there");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&path).unwrap()), before);
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["book.xlsx", "same book.xlsx"], "nothing is left beside the file");
    }
}

#[cfg(test)]
mod work_dir_tests {
    /// #335: the export's folder is made new each time under a name nobody can guess (no fixed `ibisoffice-export-<id>` that another user could make first).
    #[test]
    fn the_export_folder_is_new_and_its_name_is_not_fixed() {
        let first = super::make_work_dir("1").unwrap();
        let second = super::make_work_dir("1").unwrap();
        assert_ne!(first, second);
        assert!(first.is_dir() && second.is_dir());
        assert_ne!(first.file_name().unwrap(), "ibisoffice-export-1", "not the fixed name of before");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&first).unwrap().permissions().mode() & 0o777, 0o700, "the owner alone");
        }
        let _ = std::fs::remove_dir_all(&first);
        let _ = std::fs::remove_dir_all(&second);
    }
}


/// The folder a folder tool works in: `folder` (real, under an allowed one), or the only allowed folder.
pub(crate) fn folder_root(service: &Service, args: &Value) -> Result<PathBuf, ToolError> {
    let allow = &service.allow_dirs;
    if allow.is_empty() {
        return Err(ToolError::new("not_allowed_path", "no folder is allowed: start the server with --allow-dir"));
    }
    match args.opt_str("folder")? {
        Some(f) => {
            let real = std::path::Path::new(f).canonicalize().map_err(|e| ToolError::new("not_allowed_path", format!("{f}: {e}")))?;
            if allow.iter().any(|dir| real.starts_with(dir)) { Ok(real) } else { Err(ToolError::new("not_allowed_path", format!("{f} is not an allowed folder"))) }
        }
        None => match allow.as_slice() {
            [only] => Ok(only.clone()),
            _ => Err(ToolError::new("ambiguous_folder", "several folders are allowed: say which with folder")),
        },
    }
}

pub(crate) fn refused((code, message): crate::folder::Refused) -> ToolError {
    ToolError::new(code, message)
}

fn count(args: &Value, key: &str, default: usize) -> usize {
    args.get(key).and_then(Value::as_u64).map_or(default, |n| n as usize)
}

fn list_folder_files(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let root = folder_root(service, args)?;
    crate::folder::list(&root, args.opt_str("query")?.unwrap_or(""), count(args, "offset", 0)).map_err(refused)
}

fn get_folder_file(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let root = folder_root(service, args)?;
    let path = args.str_arg("path")?;
    // An absolute path under the folder is the path from it.
    let given = std::path::Path::new(path);
    let relative = if given.is_absolute() { given.canonicalize().ok().and_then(|real| real.strip_prefix(&root).ok().map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))) } else { None };
    let path = relative.as_deref().unwrap_or(path);
    crate::folder::read(&root, path, args.opt_str("from")?, count(args, "offset", 0), count(args, "limit", crate::folder::READ_CHARS)).map_err(refused)
}

/// The text of a PDF's pages (reading order), a page after another with a form feed between.
pub fn pdf_text(bytes: &[u8]) -> Result<String, ToolError> {
    use ibis_pdf::text_layout::{TextLayout, page_text};
    let mut container = ibis_pdf::PdfContainer::from_bytes(bytes.to_vec()).map_err(|e| ToolError::new("unsupported_format", e.to_string()))?;
    let mut pages = Vec::new();
    ibis_pdf::interpret::visit_text_scenes(&mut container, |scene| {
        pages.push(page_text(&scene.text_index, TextLayout::Reading));
        Ok(())
    })
    .map_err(|e| ToolError::new("unsupported_format", e.to_string()))?;
    Ok(pages.join("\n\u{c}\n"))
}

/// A page of `text`: `{ text, offset, next, characters }`.
pub fn text_page(text: &str, offset: usize, limit: usize) -> Value {
    let total = text.chars().count();
    let shown: String = text.chars().skip(offset).take(limit.clamp(1, crate::folder::READ_CHARS)).collect();
    let end = offset + shown.chars().count();
    json!({ "text": shown, "offset": offset, "next": (end < total).then_some(end), "characters": total })
}

fn get_pdf_text(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    if args.get("document_id").is_some() {
        // A window's PDF is read in the program that has the window (the live host): there it is a file the person has open.
        return Err(ToolError::new("no_running_app", "a PDF of a window is read through the running ibisOffice (--running-app); give path for a file"));
    }
    let path = args.opt_str("path")?.ok_or_else(|| ToolError::invalid("give a document_id or a path"))?;
    let real = paths::resolve(&service.allow_dirs, path, &[document_types::EXT_PDF], true)?;
    pdf_text_of_file(service, &real, args)
}

/// The text of the PDF file `real` (the page of it `args` ask for).
pub(crate) fn pdf_text_of_file(service: &Service, real: &std::path::Path, args: &Value) -> Result<Value, ToolError> {
    let bytes = std::fs::read(real).map_err(|e| ToolError::new("file_not_found", format!("{}: {e}", real.display())))?;
    pdf_text_of_bytes(service, &bytes, args)
}

/// The text of a PDF (its file's bytes; the page of it `args` ask for).
pub(crate) fn pdf_text_of_bytes(service: &Service, bytes: &[u8], args: &Value) -> Result<Value, ToolError> {
    if bytes.len() as u64 > service.limits.max_file_size {
        return Err(ToolError::invalid("the PDF is too large to read"));
    }
    Ok(text_page(&pdf_text(bytes)?, count(args, "offset", 0), count(args, "limit", crate::folder::READ_CHARS)))
}

fn validate_relative_assets_dir(raw: &str) -> Result<String, ToolError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.contains('\\') || trimmed.starts_with('/') || trimmed.contains(':') {
        return Err(ToolError::invalid("assets_dir must be a safe relative subfolder name"));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.chars().any(char::is_control) {
            return Err(ToolError::invalid("assets_dir must not contain '.', '..', empty segments, or control characters"));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

const ASSET_EXTENSIONS: &[&str] = &["png", "jpg", "gif", "bmp", "svg", "webp", "tif", "emf", "wmf", "bin"];

pub(crate) fn read_bounded_file(path: &std::path::Path, limits: &crate::Limits, check_zip_expansion: bool) -> Result<Vec<u8>, ToolError> {
    let size = std::fs::metadata(path)
        .map_err(|e| ToolError::new("file_not_found", format!("{}: {e}", path.display())))?
        .len();
    if size > limits.max_file_size {
        return Err(ToolError::new("file_too_large", format!("{size} bytes; the limit is {} (--max-file-size)", limits.max_file_size)));
    }
    let data = std::fs::read(path).map_err(|e| ToolError::new("file_not_found", format!("{}: {e}", path.display())))?;
    if data.len() as u64 > limits.max_file_size {
        return Err(ToolError::new("file_too_large", format!("{} bytes; the limit is {} (--max-file-size)", data.len(), limits.max_file_size)));
    }
    if check_zip_expansion
        && let Some(expanded) = paths::expanded_size(&data)
        && expanded > (data.len() as u64).saturating_mul(limits.max_expansion).max(1 << 20)
    {
        return Err(ToolError::new("file_too_large", format!("the file would expand to {expanded} bytes (more than {} times its size)", limits.max_expansion)));
    }
    Ok(data)
}

fn export_markdown_comparison(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let md_exts = document_types::subset_extensions(PickerSubset::Markdown);
    let before_path = paths::resolve(&service.allow_dirs, args.str_arg("before_path")?, md_exts, true)?;
    let after_path = paths::resolve(&service.allow_dirs, args.str_arg("after_path")?, md_exts, true)?;
    let output_path = paths::resolve(&service.allow_dirs, args.str_arg("output_path")?, &[document_types::EXT_DOCX], false)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if output_path.exists() && !overwrite {
        return Err(ToolError::new("file_exists", format!("{} already exists (give overwrite: true)", output_path.display())));
    }

    let before_bytes = read_bounded_file(&before_path, &service.limits, false)?;
    let after_bytes = read_bounded_file(&after_path, &service.limits, false)?;
    let before_md = std::str::from_utf8(&before_bytes).map_err(|_| ToolError::invalid("before_path is not valid UTF-8"))?;
    let after_md = std::str::from_utf8(&after_bytes).map_err(|_| ToolError::invalid("after_path is not valid UTF-8"))?;

    let mut options = ibis_formats::markdown::MarkdownCompareOptions::default();
    if let Some(author) = args.opt_str("author")?.filter(|s| !s.is_empty()) {
        options.author = author.to_string();
    }
    if let Some(date) = args.opt_str("date")?.filter(|s| !s.is_empty()) {
        options.date = date.to_string();
    }

    let docx_bytes = ibis_formats::markdown::compare_markdown_to_docx(
        before_md,
        after_md,
        before_path.parent(),
        after_path.parent(),
        &options,
    )
    .map_err(|e| ToolError::new("internal", e.to_string()))?;

    std::fs::write(&output_path, &docx_bytes).map_err(|e| ToolError::new("internal", format!("{}: {e}", output_path.display())))?;
    Ok(json!({
        "path": paths::shown(&output_path),
        "bytes": docx_bytes.len(),
    }))
}

fn export_structured_markdown_tool(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let output_path = paths::resolve(&service.allow_dirs, args.str_arg("output_path")?, document_types::subset_extensions(PickerSubset::Markdown), false)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if output_path.exists() && !overwrite {
        return Err(ToolError::new("file_exists", format!("{} already exists (give overwrite: true)", output_path.display())));
    }

    let assets_dir = match args.opt_str("assets_dir")? {
        Some(raw) => validate_relative_assets_dir(raw)?,
        None => "assets".to_string(),
    };
    let track_changes = match args.opt_str("track_changes")?.unwrap_or("critic") {
        "critic" => ibis_formats::markdown::TrackChangesMode::Critic,
        "accept" => ibis_formats::markdown::TrackChangesMode::Accept,
        "reject" => ibis_formats::markdown::TrackChangesMode::Reject,
        other => return Err(ToolError::invalid(format!("track_changes must be critic, accept, or reject (got {other})"))),
    };
    let promote_headings = args.opt_bool("promote_headings")?.unwrap_or(false);

    let presentation = match (args.opt_str("document_id")?, args.opt_str("source_path")?) {
        (Some(id), None) => service.open_document(id)?.document.presentation().clone(),
        (None, Some(src)) => {
            let real = paths::resolve(&service.allow_dirs, src, document_types::subset_extensions(PickerSubset::McpDocxSources), true)?;
            let data = read_bounded_file(&real, &service.limits, true)?;
            ibis_formats::open(data).map_err(|e| ToolError::new("unsupported_format", e.to_string()))?.presentation
        }
        (Some(_), Some(_)) => return Err(ToolError::invalid("give either document_id or source_path, not both")),
        (None, None) => return Err(ToolError::invalid("give document_id or source_path")),
    };

    let options = ibis_formats::markdown::StructuredMarkdownOptions {
        track_changes,
        promote_headings,
        assets_dir,
    };
    let exported = ibis_formats::markdown::export_structured_markdown(&presentation, &options)
        .map_err(|e| ToolError::new("internal", e.to_string()))?;

    let out_dir = output_path
        .parent()
        .ok_or_else(|| ToolError::new("not_allowed_path", "output_path has no parent folder"))?;
    let mut written_assets = Vec::with_capacity(exported.assets.len());
    for asset in &exported.assets {
        let dest = out_dir.join(&asset.relative_path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ToolError::new("internal", format!("{}: {e}", parent.display())))?;
        }
        let dest_str = dest.to_str().ok_or_else(|| ToolError::new("not_allowed_path", "asset path is not valid UTF-8"))?;
        let checked_dest = paths::resolve(&service.allow_dirs, dest_str, ASSET_EXTENSIONS, false)?;
        std::fs::write(&checked_dest, &asset.data).map_err(|e| ToolError::new("internal", format!("{}: {e}", checked_dest.display())))?;
        written_assets.push(asset.relative_path.clone());
    }
    std::fs::write(&output_path, exported.markdown.as_bytes())
        .map_err(|e| ToolError::new("internal", format!("{}: {e}", output_path.display())))?;

    Ok(json!({
        "path": paths::shown(&output_path),
        "bytes": exported.markdown.len(),
        "assets": written_assets,
    }))
}
