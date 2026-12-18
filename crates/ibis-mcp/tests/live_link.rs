// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #159, the link to the running ibisOffice (design `tasks/doc/design/159-gui-socket.md`): a stand-in for the windows (what the app is, in the app) is served on the
//! link, and a server that was started with --running-app reads and edits its documents, unsaved changes and all.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ibis_doc_model::Document;
use ibis_doc_service::{Limits, LiveDocument, LiveDocuments, LiveHost, LiveInfo, LivePolicy, Service, ToolError};
use ibis_formats::{Kind, Source};
use ibis_mcp::{Endpoint, LazyLink};
use serde_json::{Value, json};

fn sandbox(test: &str, files: &[&str]) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(f), dir.join(f)).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn endpoint(name: &str) -> Endpoint {
    #[cfg(windows)]
    {
        Endpoint(format!(r"\\.\pipe\ibisOffice-live-test-{}-{name}", std::process::id()))
    }
    #[cfg(not(windows))]
    {
        let dir = std::env::temp_dir().join(format!("ibis-live-it-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Endpoint(dir.join("live.sock").to_string_lossy().into_owned())
    }
}

/// The windows of the app, as the app has them: a document is taken out of its window for a call and put back.
#[derive(Default)]
struct Windows {
    documents: BTreeMap<String, Option<Document>>,
    sources: BTreeMap<String, Source>,
    paths: BTreeMap<String, PathBuf>,
    /// Each time a document was put back: its id and whether the call changed it (the window has to show it).
    given: Vec<(String, bool)>,
    /// The stand-in for the AI Assistant (#281): `None` is a build without one. Each run is its instruction, the window it was for and its events.
    assistant: Option<Vec<(String, Option<String>, Vec<String>)>>,
}

impl Windows {
    fn add(&mut self, id: &str, path: &Path) {
        let opened = ibis_odf::open(std::fs::read(path).unwrap()).unwrap();
        self.documents.insert(id.to_string(), Some(Document::new(opened.presentation)));
        self.sources.insert(id.to_string(), opened.source);
        self.paths.insert(id.to_string(), path.to_path_buf());
    }

    /// A window whose file was opened by a relative path (`ibisOffice file.docx` from a terminal): the path is as the window has it, relative to the folder the app runs in.
    fn add_relative(&mut self, id: &str, whole: &Path, relative: &Path) {
        self.add(id, whole);
        self.paths.insert(id.to_string(), relative.to_path_buf());
    }

    fn document(&mut self, id: &str) -> &mut Document {
        self.documents.get_mut(id).unwrap().as_mut().unwrap()
    }
}

impl LiveDocuments for Windows {
    fn list(&mut self) -> Vec<LiveInfo> {
        self.documents
            .iter()
            .map(|(id, document)| {
                let path = self.paths[id].clone();
                LiveInfo { id: id.clone(), name: path.file_name().unwrap().to_string_lossy().into_owned(), path: Some(path), kind: Kind::Document, dirty: document.as_ref().is_some_and(|d| d.is_dirty()), usable: true, window: format!("win-{id}"), active: true }
            })
            .collect()
    }

    fn take(&mut self, id: &str) -> Result<LiveDocument, ToolError> {
        let slot = self.documents.get_mut(id).ok_or_else(|| ToolError::new("no_such_document", format!("no window document {id}")))?;
        let document = slot.take().ok_or_else(|| ToolError::new("no_running_app", "the window is busy"))?;
        let path = self.paths[id].clone();
        Ok(LiveDocument { document, source: self.sources[id].clone(), name: path.file_name().unwrap().to_string_lossy().into_owned(), path: Some(path), kind: Kind::Document })
    }

    fn give_back(&mut self, id: &str, document: Document, changed: bool) {
        *self.documents.get_mut(id).unwrap() = Some(document);
        self.given.push((id.to_string(), changed));
    }

    fn assistant_status(&mut self) -> Result<Value, ToolError> {
        let runs = self.assistant.as_ref().ok_or_else(|| ToolError::new("assistant_unavailable", "none"))?;
        Ok(json!({ "documents": self.documents.keys().collect::<Vec<_>>(), "proposals": runs.iter().enumerate().map(|(i, _)| format!("r{i}")).collect::<Vec<_>>() }))
    }

    fn assistant_prompt(&mut self, document_id: Option<&str>, prompt: &str) -> Result<Value, ToolError> {
        let runs = self.assistant.as_mut().ok_or_else(|| ToolError::new("assistant_unavailable", "none"))?;
        runs.push((prompt.to_string(), document_id.map(str::to_string), vec!["started".into(), "proposed".into()]));
        Ok(json!({ "run_id": format!("r{}", runs.len() - 1), "state": "queued" }))
    }

    fn assistant_result(&mut self, run_id: &str, after: u64) -> Result<Value, ToolError> {
        let runs = self.assistant.as_ref().ok_or_else(|| ToolError::new("assistant_unavailable", "none"))?;
        let run = run_id.strip_prefix('r').and_then(|n| n.parse::<usize>().ok()).and_then(|n| runs.get(n)).ok_or_else(|| ToolError::new("no_such_run", format!("no run {run_id}")))?;
        Ok(json!({ "run_id": run_id, "state": "proposed", "events": run.2.iter().skip(after as usize).collect::<Vec<_>>(), "next": run.2.len() }))
    }
}

/// Serve the stand-in on a link; the windows are shared with the test (the user working in a window).
fn serve_windows(name: &str, windows: Arc<Mutex<Windows>>) -> Endpoint {
    let at = endpoint(name);
    let host = Mutex::new(LiveHost::new("test", None));
    let handler: Arc<ibis_mcp::LiveHandler> = Arc::new(move |policy: LivePolicy, name: &str, args: &Value| {
        let mut windows = windows.lock().unwrap();
        host.lock().unwrap().call(&mut *windows, policy, name, args)
    });
    ibis_mcp::serve_live_link(&at, handler).unwrap();
    at
}

/// A server started with `--running-app`: its own folders and limits, the link made when first needed.
fn client(at: &Endpoint, dir: &Path, read_only: bool) -> Service {
    let mut service = Service::new(&[dir.to_path_buf()], read_only, Limits::default());
    let (dirs, read_only, limits) = service.policy();
    service.set_remote(Some(Box::new(LazyLink::new(at.clone(), dirs, read_only, limits))));
    service
}

fn state_of(result: &Value) -> String {
    result["state"].as_str().unwrap().to_string()
}

#[test]
fn a_window_document_is_read_and_edited_with_its_unsaved_changes() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-a", &["autospace-letters.docx"]);
    let file = dir.join("autospace-letters.docx");
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add("w7", &file);
    let at = serve_windows("a", windows.clone());
    let mut service = client(&at, &dir, false);

    // The windows are listed; a document the user has not saved is told so.
    let list = service.call("app_list_window_documents", &json!({})).unwrap();
    assert_eq!(list["documents"][0]["document_id"], "w7");
    assert_eq!(list["documents"][0]["dirty"], false);
    assert_eq!(list["documents"][0]["kind"], "docx");

    // The user types in the window (a change the file on disk does not have): the tools read it.
    let before = service.call("docx_get_text", &json!({ "document_id": "w7", "format": "plain" })).unwrap();
    let first_state = state_of(&before);
    let info = service.call("app_get_document_info", &json!({ "document_id": "w7" })).unwrap();
    assert_eq!(info["revision"]["kind"], "window_document");
    assert_eq!(info["document_id"], "w7");
    let first_text = before["text"].as_str().unwrap().to_string();

    // An edit through the link is the window's: the document is put back changed.
    let edit = service.call("docx_insert_text", &json!({ "document_id": "w7", "at": { "paragraph": 0, "offset": 0 }, "text": "MCP ", "expected_revision": first_state })).unwrap();
    assert_eq!(edit["dirty"], true);
    let edited_state = state_of(&edit);
    assert_ne!(edited_state, first_state);
    {
        let mut windows = windows.lock().unwrap();
        assert_eq!(windows.given.last(), Some(&("w7".to_string(), true)));
        assert!(windows.document("w7").is_dirty(), "the window now has unsaved changes");
    }
    let after = service.call("docx_get_text", &json!({ "document_id": "w7", "format": "plain" })).unwrap();
    assert_eq!(after["text"].as_str().unwrap(), format!("MCP {first_text}"));
    assert_eq!(windows.lock().unwrap().given.last(), Some(&("w7".to_string(), false)), "a read changes nothing");

    // The window's own Undo takes the edit back (it is the window's history).
    assert!(windows.lock().unwrap().document("w7").undo());
    let undone = service.call("docx_get_text", &json!({ "document_id": "w7", "format": "plain" })).unwrap();
    assert_eq!(undone["text"].as_str().unwrap(), first_text);
    // ... and the state the edit made is not the document's any more: a change made on it is refused.
    let stale = service.call("docx_insert_text", &json!({ "document_id": "w7", "at": { "paragraph": 0, "offset": 0 }, "text": "x", "expected_revision": edited_state })).unwrap_err();
    assert_eq!(stale.code, "revision_mismatch", "{stale}");

    // A save writes a copy under another name and leaves the window as it is (still unsaved); its own file is the window's to write.
    service.call("docx_insert_text", &json!({ "document_id": "w7", "at": { "paragraph": 0, "offset": 0 }, "text": "B ", "expected_revision": state_of(&undone) })).unwrap();
    let copy = dir.join("copy.docx");
    let saved = service.call("app_save_document", &json!({ "document_id": "w7", "path": copy.to_string_lossy() })).unwrap();
    assert_eq!(saved["saved"], true);
    assert!(windows.lock().unwrap().document("w7").is_dirty(), "a copy is not the window's save");
    let own = service.call("app_save_document", &json!({ "document_id": "w7", "path": file.to_string_lossy(), "overwrite": true })).unwrap_err();
    assert_eq!(own.code, "read_only", "{own}");
    let copied = ibis_odf::open(std::fs::read(&copy).unwrap()).unwrap();
    assert!(format!("{:?}", copied.presentation.flow.as_ref().map(|f| f.body.len())).len() > 4);

    // A window's document is not opened or closed from here; one that is not there is not there.
    assert_eq!(service.call("app_close_document", &json!({ "document_id": "w7", "discard": true })).unwrap_err().code, "unsupported_operation");
    assert_eq!(service.call("docx_get_text", &json!({ "document_id": "w99" })).unwrap_err().code, "no_such_document");
}

#[test]
fn a_change_in_the_window_between_two_calls_is_told_by_the_state() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-b", &["autospace-letters.docx"]);
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add("w1", &dir.join("autospace-letters.docx"));
    let at = serve_windows("b", windows.clone());
    let mut service = client(&at, &dir, false);
    let state = state_of(&service.call("docx_get_text", &json!({ "document_id": "w1", "format": "plain" })).unwrap());
    // The user edits in the window: through the document's own commands, as the window does.
    {
        let mut windows = windows.lock().unwrap();
        let document = windows.document("w1");
        document.presentation_mut().view_zoom = Some(150);
    }
    let refused = service.call("docx_insert_text", &json!({ "document_id": "w1", "at": { "paragraph": 0, "offset": 0 }, "text": "x", "expected_revision": state })).unwrap_err();
    assert_eq!(refused.code, "revision_mismatch", "{refused}");
    // Read again, and the change made on that state goes through.
    let fresh = state_of(&service.call("docx_get_text", &json!({ "document_id": "w1", "format": "plain" })).unwrap());
    assert_ne!(fresh, state);
    service.call("docx_insert_text", &json!({ "document_id": "w1", "at": { "paragraph": 0, "offset": 0 }, "text": "x", "expected_revision": fresh })).unwrap();
}

#[test]
fn the_client_keeps_to_its_own_folders_and_read_only() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-c", &["autospace-letters.docx"]);
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add("w1", &dir.join("autospace-letters.docx"));
    let at = serve_windows("c", windows.clone());
    // Read-only: the tools that change are refused, on the client's side and on the app's.
    let mut reader = client(&at, &dir, true);
    assert!(reader.call("docx_get_text", &json!({ "document_id": "w1", "format": "plain" })).is_ok());
    assert_eq!(reader.call("docx_insert_text", &json!({ "document_id": "w1", "at": { "paragraph": 0, "offset": 0 }, "text": "x" })).unwrap_err().code, "read_only");
    // Another client with no folder at all cannot save anywhere.
    let mut nowhere = Service::new(&[], false, Limits::default());
    let (dirs, read_only, limits) = nowhere.policy();
    nowhere.set_remote(Some(Box::new(LazyLink::new(at.clone(), dirs, read_only, limits))));
    let denied = nowhere.call("app_save_document", &json!({ "document_id": "w1", "path": dir.join("x.docx").to_string_lossy() })).unwrap_err();
    assert_eq!(denied.code, "not_allowed_path", "{denied}");
    assert!(!dir.join("x.docx").exists());
    // A call that is not on a window's document does not reach the app's service (an id of the server's own is the server's).
    assert_eq!(reader.call("docx_get_text", &json!({ "document_id": "dabc" })).unwrap_err().code, "no_such_document");
}

#[test]
fn without_a_running_app_the_calls_say_so() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-d", &[]);
    let mut service = client(&endpoint("nobody"), &dir, false);
    assert_eq!(service.call("app_list_window_documents", &json!({})).unwrap_err().code, "no_running_app");
    assert_eq!(service.call("docx_get_text", &json!({ "document_id": "w1" })).unwrap_err().code, "no_running_app");
    // A server that was not asked for the link says how to ask.
    let mut plain = Service::new(&[], false, Limits::default());
    let error = plain.call("app_list_window_documents", &json!({})).unwrap_err();
    assert_eq!((error.code, error.message.contains("--running-app")), ("no_running_app", true));
}

#[test]
fn the_app_starting_after_the_server_is_found() {
    if !fixtures_present() { return; }
    // The AI app starts the server first, ibisOffice is opened later, and the link is made then.
    let dir = sandbox("live-e", &["autospace-letters.docx"]);
    let at = endpoint("late");
    let mut service = client(&at, &dir, false);
    assert!(service.call("app_list_window_documents", &json!({})).is_err());
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add("w3", &dir.join("autospace-letters.docx"));
    let host = Mutex::new(LiveHost::new("test", None));
    let w = windows.clone();
    ibis_mcp::serve_live_link(&at, Arc::new(move |policy: LivePolicy, name: &str, args: &Value| host.lock().unwrap().call(&mut *w.lock().unwrap(), policy, name, args))).unwrap();
    let list = service.call("app_list_window_documents", &json!({})).unwrap();
    assert_eq!(list["documents"][0]["document_id"], "w3");
}

/// Found on the Mac check of #159: a window whose file was opened by a relative path let `app_save_document` with `overwrite: true` write over the window's own file (the path of the call
/// is whole, the window's was not, so the two were taken for different files). The paths the app tells are whole, and its own file is refused as `read_only`.
#[test]
fn a_window_opened_by_a_relative_path_does_not_have_its_own_file_overwritten() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-rel", &["autospace-letters.docx"]);
    let file = dir.join("autospace-letters.docx");
    // The tests run in the crate's folder: the same file by a path from there.
    let relative = Path::new("../../target/mcp-tests/live-rel/autospace-letters.docx");
    assert!(relative.is_relative() && relative.exists(), "setup: the relative path reaches the file");
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add_relative("w3", &file, relative);
    let at = serve_windows("rel", windows.clone());
    let mut service = client(&at, &dir, false);
    let list = service.call("app_list_window_documents", &json!({})).unwrap();
    assert!(Path::new(list["documents"][0]["path"].as_str().unwrap()).is_absolute(), "the window's path is told whole: {list}");
    service.call("docx_insert_text", &json!({ "document_id": "w3", "at": { "paragraph": 0, "offset": 0 }, "text": "MCP " })).unwrap();
    let before = std::fs::read(&file).unwrap();
    let own = service.call("app_save_document", &json!({ "document_id": "w3", "path": file.to_string_lossy(), "overwrite": true })).unwrap_err();
    assert_eq!(own.code, "read_only", "{own}");
    assert_eq!(std::fs::read(&file).unwrap(), before, "the window's own file is as it was");
}

/// #281: an instruction goes to the window's Assistant, the server is restarted, and the run is read again with its events.
#[test]
fn the_assistant_is_reached_again_by_a_new_server() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-f", &["autospace-letters.docx"]);
    let windows = Arc::new(Mutex::new(Windows { assistant: Some(Vec::new()), ..Windows::default() }));
    windows.lock().unwrap().add("w1", &dir.join("autospace-letters.docx"));
    let at = serve_windows("f", windows.clone());
    let run_id = {
        let mut first = client(&at, &dir, false);
        let sent = first.call("app_add_assistant_prompt", &json!({ "prompt": "Fix the title", "document_id": "w1" })).unwrap();
        assert_eq!(sent["state"], "queued");
        sent["run_id"].as_str().unwrap().to_string()
    };
    // The first server is gone: a new one finds the same run and the same status.
    let mut second = client(&at, &dir, false);
    assert_eq!(second.call("app_get_assistant_status", &json!({})).unwrap()["proposals"][0], run_id.as_str());
    let all = second.call("app_get_assistant_result", &json!({ "run_id": run_id })).unwrap();
    assert_eq!((all["events"].as_array().unwrap().len(), all["next"].clone()), (2, json!(2)));
    let rest = second.call("app_get_assistant_result", &json!({ "run_id": run_id, "after": 1 })).unwrap();
    assert_eq!(rest["events"], json!(["proposed"]));
    assert_eq!(windows.lock().unwrap().assistant.as_ref().unwrap()[0].1.as_deref(), Some("w1"));
    assert_eq!(second.call("app_get_assistant_result", &json!({ "run_id": "r9" })).unwrap_err().code, "no_such_run");
}

#[test]
fn the_assistant_tools_keep_to_read_only_and_check_their_arguments() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-g", &[]);
    let windows = Arc::new(Mutex::new(Windows { assistant: Some(Vec::new()), ..Windows::default() }));
    let at = serve_windows("g", windows.clone());
    let mut reader = client(&at, &dir, true);
    assert!(reader.tools().iter().all(|t| t.name != "app_add_assistant_prompt"), "a read-only server does not offer the sending tool");
    assert!(reader.tools().iter().any(|t| t.name == "app_get_assistant_status") && reader.tools().iter().any(|t| t.name == "app_get_assistant_result"));
    assert_eq!(reader.call("app_add_assistant_prompt", &json!({ "prompt": "x" })).unwrap_err().code, "read_only");
    assert!(reader.call("app_get_assistant_status", &json!({})).is_ok());
    // The app refuses too, for a client that does not keep to it: a hello with read_only comes from the client, so ask the host directly.
    let mut writer = client(&at, &dir, false);
    for bad in [json!({}), json!({ "prompt": "  " }), json!({ "prompt": "x", "document_id": "d1" }), json!({ "prompt": "x".repeat(ibis_doc_service::MAX_ASSISTANT_PROMPT + 1) })] {
        assert_eq!(writer.call("app_add_assistant_prompt", &bad).unwrap_err().code, "invalid_argument");
    }
    assert_eq!(writer.call("app_get_assistant_result", &json!({})).unwrap_err().code, "invalid_argument");
    assert_eq!(writer.call("app_get_assistant_result", &json!({ "run_id": "r0", "after": -1 })).unwrap_err().code, "invalid_argument");
    assert!(windows.lock().unwrap().assistant.as_ref().unwrap().is_empty(), "nothing reached the Assistant");
}

#[test]
fn without_an_assistant_or_an_app_the_assistant_tools_say_so() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-h", &[]);
    let windows = Arc::new(Mutex::new(Windows::default()));
    let at = serve_windows("h", windows);
    let mut service = client(&at, &dir, false);
    assert_eq!(service.call("app_get_assistant_status", &json!({})).unwrap_err().code, "assistant_unavailable");
    assert_eq!(service.call("app_add_assistant_prompt", &json!({ "prompt": "x" })).unwrap_err().code, "assistant_unavailable");
    let mut nobody = client(&endpoint("nobody-h"), &dir, false);
    assert_eq!(nobody.call("app_get_assistant_status", &json!({})).unwrap_err().code, "no_running_app");
    let mut plain = Service::new(&[], false, Limits::default());
    assert_eq!(plain.call("app_get_assistant_result", &json!({ "run_id": "r0" })).unwrap_err().code, "no_running_app");
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}

/// GitHub issue #371, T13 (the link to the app): a server started with `--running-app` answers 2026-07-28's `tools/list` and `tools/call` on a window's document
/// with the fields of that version, and 2025-11-25's as before (the answers are made by `protocol.rs` whatever the tools reach).
#[test]
fn the_link_answers_both_versions_in_their_forms() {
    if !fixtures_present() { return; }
    let dir = sandbox("live-371", &["autospace-letters.docx"]);
    let windows = Arc::new(Mutex::new(Windows::default()));
    windows.lock().unwrap().add("w7", &dir.join("autospace-letters.docx"));
    let at = serve_windows("371", windows.clone());
    let meta = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
    let rpc = |id: u64, method: &str, params: Value| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
    let lines = [
        rpc(1, "tools/list", json!({ "_meta": meta })),
        rpc(2, "tools/call", json!({ "_meta": meta, "name": "docx_get_text", "arguments": { "document_id": "w7", "format": "plain" } })),
        rpc(3, "tools/list", json!({})),
        rpc(4, "tools/call", json!({ "name": "docx_get_text", "arguments": { "document_id": "w7", "format": "plain" } })),
    ];
    let mut output = Vec::new();
    ibis_mcp::serve(client(&at, &dir, false), std::io::Cursor::new((lines.join("\n") + "\n").into_bytes()), &mut output).unwrap();
    let answers: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers[0]["result"]["resultType"], "complete");
    assert!(answers[0]["result"]["ttlMs"].is_u64() && answers[0]["result"]["cacheScope"].is_string());
    assert_eq!(answers[1]["result"]["isError"], false, "{}", answers[1]);
    assert_eq!(answers[1]["result"]["resultType"], "complete");
    for a in &answers[2..] {
        assert!(a["result"].get("resultType").is_none() && a["result"].get("ttlMs").is_none(), "2025-11-25 as before: {a}");
    }
    assert_eq!(answers[3]["result"]["isError"], false);
}
