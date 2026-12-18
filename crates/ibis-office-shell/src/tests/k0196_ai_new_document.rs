// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0196 (design `tasks/doc/test-design/K0196.md`; the numbers are that document's): the AI Assistant makes a new docx, xlsx, pptx or vsdx, which opens in a new window, and writes in it. A fake
//! AI on this computer calls the tools a real one would.
//! - A1: from a workbook's window, each of the four kinds: a new window of that kind, a new file (no path, nothing to save), the AI given its `document_id`, the first window as it was;
//! - A2, A3: 「新しい表を作って書いて」 from a document and 「新しい文書を作って書いて」 from a presentation: the words are in the new window, not in the first;
//! - A4: the new document is among the window documents, under the `document_id` the AI was given;
//! - A5: with 「確かめてから」 (the changes wait for 適用), the new document is made at once and what is written in it waits for 適用 (the commander's answer, 2026-12-08).
//!
//! The tool: `app_add_document` with `kind` (`docx`, `xlsx`, `pptx`, `vsdx`), whose result has `document_id` (section 3 of the design: the commander confirms the name). It needs K0194 (the AI
//! reaches every tool of the catalog and names the documents of other windows).
use super::Scenario;
use crate::ai::client::fake::{FakeAi, Recorded};
use ibis_formats::Kind;
use serde_json::{Value, json};
use std::sync::Arc;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0196_a1_each_kind_is_made_in_a_new_window", a1_each_kind),
        ("shell::k0196_a2_a_new_workbook_is_made_and_written_from_a_document", a2_workbook_from_a_document),
        ("shell::k0196_a3_a_new_document_is_made_and_written_from_a_presentation", a3_document_from_a_presentation),
        ("shell::k0196_a4_the_new_document_is_among_the_window_documents", a4_listed),
        ("shell::k0196_a5_asked_first_the_new_document_is_made_at_once_and_the_writing_waits", a5_ask_mode),
    ]
}

pub fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const WORD: &str = "K0196-UNIQUE-WORD-c41e";
const ADD: &str = "app_add_document";

/// What the fake AI does next, from the results of the tools since the user's last words: a tool to call, or `None` to answer in words.
type Brain = Arc<dyn Fn(&[String]) -> Option<(String, Value)> + Send + Sync>;

fn fake_with(brain: Brain) -> FakeAi {
    FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        let results = results_in(&r.body);
        let chunk = match brain(&results) {
            Some((name, args)) => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":format!("c{}", results.len()),"function":{"name": name, "arguments": args.to_string()}}]}}]}),
            None => json!({"choices":[{"delta":{"content": "作りました"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }))
}

/// The tools' results in a question, since the user's last words.
fn results_in(body: &str) -> Vec<String> {
    let body: Value = serde_json::from_str(body).unwrap_or_default();
    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
    messages[last_user..].iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().map(str::to_string).unwrap_or_else(|| m["content"].to_string())).collect()
}

fn last_results(fake: &FakeAi) -> Vec<String> {
    fake.all().into_iter().filter(|r| r.method == "POST").last().map(|r| results_in(&r.body)).unwrap_or_default()
}

/// The `document_id` of a result (`app_add_document`'s).
fn id_in(result: &str) -> Value {
    serde_json::from_str::<Value>(result).unwrap_or_default()["document_id"].clone()
}

fn open_with(fake: &FakeAi, path: &str) -> Scenario {
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    // K0214 D43 / Q25: existing K0196 scenarios assert one new window per `app_add_document`,
    // so explicitly select separate-window mode (tab mode is verified separately in K0214 Q16).
    crate::settings::set_multiple_files_mode(crate::settings::MultipleFilesMode::Window);
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k196".into(), name: "k196".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k196");
    connection::set_apply_mode(ApplyMode::Auto);
    let mut s = Scenario::open(path);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn send(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..300 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            s.wait(300);
            s.settle();
            return;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the work did not end");
}

/// What the first window is: its kind, its path, whether it has changes.
fn state(s: &mut Scenario) -> (Kind, Option<std::path::PathBuf>, bool) {
    s.with(|e, _| (e.kind(), e.file_path(), e.is_dirty()))
}

fn tool(s: &mut Scenario, name: &str, args: Value) -> String {
    let id = s.update(|e, _, cx| e.ai_window_id(cx));
    let name = name.to_string();
    s.with_app(move |app| crate::ai::tools::call(app, &id, &name, &args).map(|v| v.to_string()).unwrap_or_else(|e| format!("error: {e}")))
}

/// Drive the new window (of `kind`, a new file: no path) from now on.
fn go_to_new(s: &mut Scenario, kind: Kind) {
    assert!(s.use_window_showing(move |e| e.kind() == kind && e.file_path().is_none()), "a new {kind:?} window");
}

/// A1 (R1, R2, R3): from a workbook's window, asked for each kind in turn, the AI calls `app_add_document`: one more window each time, of that kind, a new file (no path, no changes); the result
/// has a `document_id`; the workbook's window is as it was (its path, no changes, still a workbook).
fn a1_each_kind() {
    let kinds = [("docx", Kind::Document), ("xlsx", Kind::Workbook), ("pptx", Kind::Presentation), ("vsdx", Kind::Diagram)];
    // The kind asked for in each send (one kind a send, in order).
    let asked = Arc::new(std::sync::Mutex::new(String::new()));
    let a = asked.clone();
    let fake = fake_with(Arc::new(move |results| results.is_empty().then(|| (ADD.to_string(), json!({ "kind": a.lock().unwrap().clone() })))));
    let mut s = open_with(&fake, "test/editing/xlsx-sales.xlsx");
    let first = state(&mut s);
    for (n, (name, kind)) in kinds.into_iter().enumerate() {
        *asked.lock().unwrap() = name.to_string();
        send(&mut s, &format!("新しい{name}を作って"));
        let results = last_results(&fake);
        assert_eq!(results.len(), 1, "{name}: {results:?}");
        assert!(!results[0].starts_with("error:") && id_in(&results[0]).is_string(), "{name}: the AI is given the document_id: {}", results[0]);
        assert_eq!(s.window_count(), n + 2, "{name}: a new window");
        assert_eq!(state(&mut s), first, "{name}: the workbook's window is as it was");
        let found = s.with_app(move |app| {
            let editors: Vec<_> = app.windows().into_iter().filter_map(|h| h.downcast::<gpui_kit::component::Root>()).filter_map(|root| root.update(app, |root, _, _| root.view().clone().downcast::<crate::editor::BaseEditor>().ok()).ok().flatten()).collect();
            editors.iter().any(|e| {
                let e = e.read(app);
                e.kind() == kind && e.file_path().is_none() && !e.is_dirty()
            })
        });
        assert!(found, "{name}: a new {kind:?} file (no path, nothing to save) is in a window");
    }
}

/// A2 (R1, R4): from a document's window, 「新しい表を作って A1 に書いて」: a new workbook (`app_add_document`), its sheets (`xlsx_list_sheets` with the new `document_id`), the word in A1
/// (`xlsx_set_cells`): the new window's A1 has it; the document's window has not changed.
fn a2_workbook_from_a_document() {
    let fake = fake_with(Arc::new(|results| match results.len() {
        0 => Some((ADD.to_string(), json!({ "kind": "xlsx" }))),
        1 => Some(("xlsx_list_sheets".to_string(), json!({ "document_id": id_in(&results[0]) }))),
        2 => {
            let sheets: Value = serde_json::from_str(&results[1]).unwrap_or_default();
            let first = sheets["sheets"][0]["name"].clone();
            Some(("xlsx_set_cells".to_string(), json!({ "document_id": id_in(&results[0]), "sheet": first, "range": "A1", "values": WORD })))
        }
        _ => None,
    }));
    let mut s = open_with(&fake, "test/editing/docx-report.docx");
    let first = state(&mut s);
    send(&mut s, "新しい表を作って A1 に書いて");
    let results = last_results(&fake);
    assert_eq!(results.len(), 3, "{results:?}");
    assert!(results.iter().all(|r| !r.starts_with("error:")), "{results:?}");
    assert_eq!(state(&mut s), first, "the document's window has not changed");
    assert!(!tool(&mut s, "docx_get_text", json!({})).contains(WORD), "nothing was written in the document");
    go_to_new(&mut s, Kind::Workbook);
    let sheets: Value = serde_json::from_str(&tool(&mut s, "xlsx_list_sheets", json!({}))).unwrap_or_default();
    let sheet = sheets["sheets"][0]["name"].as_str().unwrap_or_default().to_string();
    assert!(tool(&mut s, "xlsx_get_cells", json!({ "sheet": sheet, "range": "A1" })).contains(WORD), "the new workbook's A1 has the word");
}

/// A3 (R1, R4): from a presentation's window, 「新しい文書を作って書いて」: a new document (`app_add_document`) and a paragraph (`docx_insert_paragraph` with its `document_id`): the new window's
/// text has the word; the presentation's window has not changed.
fn a3_document_from_a_presentation() {
    let fake = fake_with(Arc::new(|results| match results.len() {
        0 => Some((ADD.to_string(), json!({ "kind": "docx" }))),
        1 => Some(("docx_insert_paragraph".to_string(), json!({ "document_id": id_in(&results[0]), "paragraph": 0, "position": "before", "text": WORD }))),
        _ => None,
    }));
    let mut s = open_with(&fake, "test/editing/pptx-plan.pptx");
    let first = state(&mut s);
    send(&mut s, "新しい文書を作って書いて");
    let results = last_results(&fake);
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(results.iter().all(|r| !r.starts_with("error:")), "{results:?}");
    assert_eq!(state(&mut s), first, "the presentation's window has not changed");
    go_to_new(&mut s, Kind::Document);
    assert!(tool(&mut s, "docx_get_text", json!({})).contains(WORD), "the new document has the word");
}

/// A4 (R4): after `app_add_document`, `app_list_window_documents` lists the new document under the `document_id` the AI was given.
fn a4_listed() {
    let fake = fake_with(Arc::new(|results| match results.len() {
        0 => Some((ADD.to_string(), json!({ "kind": "pptx" }))),
        1 => Some(("app_list_window_documents".to_string(), json!({}))),
        _ => None,
    }));
    let mut s = open_with(&fake, "test/editing/xlsx-sales.xlsx");
    send(&mut s, "新しいプレゼンテーションを作って");
    let results = last_results(&fake);
    assert_eq!(results.len(), 2, "{results:?}");
    let id = id_in(&results[0]);
    assert!(id.is_string(), "{}", results[0]);
    let listed: Value = serde_json::from_str(&results[1]).unwrap_or_default();
    let docs = listed.get("documents").or(listed.get("windows")).and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(docs.iter().any(|d| d["document_id"] == id), "the new document is listed under its id: {listed}");
    assert_eq!(docs.len(), 2, "the workbook and the new presentation: {listed}");
}

/// A5 (R6, the commander's answer 1, 2026-12-08): with the changes asked about first (`ApplyMode::Ask`), `app_add_document` is not a change that waits: the new window is there at once; the
/// paragraph written in it (`docx_insert_paragraph`) is a 変更案 and is not in the new document until 適用, after which it is.
fn a5_ask_mode() {
    use crate::ai::connection::{self, ApplyMode};
    let fake = fake_with(Arc::new(|results| match results.len() {
        0 => Some((ADD.to_string(), json!({ "kind": "docx" }))),
        1 => Some(("docx_insert_paragraph".to_string(), json!({ "document_id": id_in(&results[0]), "paragraph": 0, "position": "before", "text": WORD }))),
        _ => None,
    }));
    let mut s = open_with(&fake, "test/editing/pptx-plan.pptx");
    connection::set_apply_mode(ApplyMode::Ask);
    send(&mut s, "新しい文書を作って書いて");
    assert_eq!(s.window_count(), 2, "the new document is made at once, without 適用");
    let made = fake.all().into_iter().filter(|r| r.method == "POST").find_map(|r| results_in(&r.body).first().cloned()).expect("the AI was given the result of app_add_document");
    let id = id_in(&made);
    assert!(id.is_string(), "{made}");
    assert!(s.with(|e, _| e.ai_chat.proposal().is_some()), "the writing waits for 適用");
    let text = |s: &mut Scenario| tool(s, "docx_get_text", json!({ "document_id": id.clone() }));
    assert!(!text(&mut s).starts_with("error:") && !text(&mut s).contains(WORD), "not written before 適用: {}", text(&mut s));
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    s.wait(300);
    s.settle();
    assert!(text(&mut s).contains(WORD), "written after 適用: {}", text(&mut s));
}
