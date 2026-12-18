// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229) and the link of `ibisOffice --mcp --running-app` (#281; design `tasks/doc/design/281-assistant-link.md`): an instruction sent from outside goes into
//! a window's AIアシスタント as if it was typed there, and what happens is told back as numbered events with the run's state.
//!
//! * [`install`] registers the port ([`AiPort`]) with `assistant_access` (the app calls it once at start).
//! * A run is one instruction: `queued` until the window's AIアシスタント is free (it is busy, or a 変更案 waits for the user), `running`, then `proposed` (a 変更案 waits:
//!   it is applied or discarded in the window only, never from the link), and last `applied`, `discarded`, `answered` (it only talked), `failed` or `stopped`.
//! * The events and the state are kept in the app (not across a restart); a run keeps at most [`EVENTS_MAX`] events, the oldest dropped; a run that has ended is kept.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{App, Global};
use serde_json::{Value, json};

use crate::assistant_access::{AssistantPort, Refused};
use crate::editor::BaseEditor;
use crate::open_documents::OpenDocuments;

/// The most events a run keeps.
pub const EVENTS_MAX: usize = 500;

/// One run.
pub struct Run {
    pub id: String,
    pub document_id: String,
    pub state: &'static str,
    /// The events with their numbers (from 1).
    pub events: Vec<(u64, Value)>,
    next: u64,
    /// A change of this run was applied / discarded by the user.
    pub applied: bool,
    pub discarded: bool,
}

/// The runs of the app.
#[derive(Default)]
pub struct Runs {
    runs: Vec<Run>,
    counter: u64,
}

impl Runs {
    fn start(&mut self, document_id: &str) -> String {
        self.counter += 1;
        let id = format!("r{}", self.counter);
        self.runs.push(Run { id: id.clone(), document_id: document_id.to_string(), state: "queued", events: Vec::new(), next: 1, applied: false, discarded: false });
        id
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Run> {
        self.runs.iter_mut().find(|r| r.id == id)
    }
}

/// What the editors and the port share.
#[derive(Clone)]
pub struct RunsGlobal(pub Rc<RefCell<Runs>>);

impl Global for RunsGlobal {}

fn runs(cx: &App) -> Option<Rc<RefCell<Runs>>> {
    cx.try_global::<RunsGlobal>().map(|g| g.0.clone())
}

/// Add an event to the run `id` (the oldest is dropped past [`EVENTS_MAX`]).
pub(crate) fn record(cx: &App, id: &str, event: Value) {
    if let Some(runs) = runs(cx) {
        if let Some(run) = runs.borrow_mut().get_mut(id) {
            let number = run.next;
            run.next += 1;
            run.events.push((number, event));
            if run.events.len() > EVENTS_MAX {
                run.events.remove(0);
            }
        }
    }
}

/// Set the state of the run `id`.
pub(crate) fn set_state(cx: &App, id: &str, state: &'static str) {
    if let Some(runs) = runs(cx) {
        if let Some(run) = runs.borrow_mut().get_mut(id) {
            run.state = state;
        }
    }
}

/// Note that a change of the run was applied (`true`) or discarded (`false`).
pub(crate) fn note_decision(cx: &App, id: &str, applied: bool) {
    if let Some(runs) = runs(cx) {
        if let Some(run) = runs.borrow_mut().get_mut(id) {
            if applied {
                run.applied = true;
            } else {
                run.discarded = true;
            }
        }
    }
}

/// The state a run that has ended with an answer has.
pub(crate) fn final_state(cx: &App, id: &str) -> &'static str {
    runs(cx).and_then(|r| r.borrow().runs.iter().find(|run| run.id == id).map(|run| if run.applied { "applied" } else if run.discarded { "discarded" } else { "answered" })).unwrap_or("answered")
}

/// The port the link reaches the AIアシスタント by.
struct AiPort(Rc<RefCell<Runs>>);

fn front_window_id(cx: &App) -> Option<String> {
    OpenDocuments::read(cx).into_iter().filter(|d| d.editor.upgrade().is_some()).max_by_key(|d| d.activated_seq).map(|d| crate::tab_document::format_document_id(d.document_id))
}

fn find_editor(cx: &App, document_id: &str) -> Option<(gpui_kit::AnyWindowHandle, gpui_kit::Entity<BaseEditor>)> {
    let found = OpenDocuments::read(cx).into_iter().find(|d| crate::tab_document::format_document_id(d.document_id) == document_id)?;
    Some((found.window, found.editor.upgrade()?))
}

impl AssistantPort for AiPort {
    fn status(&self, cx: &mut App) -> Result<Value, Refused> {
        let windows: Vec<Value> = OpenDocuments::read(cx)
            .into_iter()
            .filter_map(|d| {
                let editor = d.editor.upgrade()?;
                let editor = editor.read(cx);
                let proposal = editor.ai_chat.proposal().map(|p| json!({"run_id": editor.ai_chat_run_id(), "changes": p.lines()}));
                Some(json!({
                    "document_id": crate::tab_document::format_document_id(d.document_id),
                    "name": d.name.to_string(),
                    "panel_open": editor.ai_panel_is_open(),
                    "busy": editor.ai_chat.is_busy(),
                    "proposal": proposal,
                    "queued": editor.ai_chat.queued(),
                }))
            })
            .collect();
        let runs: Vec<Value> = self.0.borrow().runs.iter().map(|r| json!({"run_id": r.id, "document_id": r.document_id, "state": r.state})).collect();
        Ok(json!({"connections": crate::ai::connection::list().len(), "windows": windows, "runs": runs}))
    }

    fn prompt(&self, cx: &mut App, document_id: Option<&str>, prompt: &str) -> Result<Value, Refused> {
        if crate::ai::connection::selected().is_none() {
            return Err(("assistant_unavailable", "no AI connection is set: add one in Settings > AI".to_string()));
        }
        let id = match document_id {
            Some(id) => id.to_string(),
            None => front_window_id(cx).ok_or(("no_such_document", "no window is open".to_string()))?,
        };
        let (window, editor) = find_editor(cx, &id).ok_or(("no_such_document", format!("no window has the document {id}")))?;
        let run = self.0.borrow_mut().start(&id);
        record(cx, &run, json!({"type": "prompt", "text": prompt}));
        let (run_in, text) = (run.clone(), prompt.to_string());
        window
            .update(cx, |_, window, cx| editor.update(cx, |e, cx| e.ai_link_prompt(run_in, text, window, cx)))
            .map_err(|_| ("no_such_document", format!("the window of {id} is closed")))?;
        let state = self.0.borrow().runs.iter().find(|r| r.id == run).map(|r| r.state).unwrap_or("queued");
        Ok(json!({"run_id": run, "state": state}))
    }

    fn result(&self, _cx: &mut App, run_id: &str, after: u64) -> Result<Value, Refused> {
        let runs = self.0.borrow();
        let run = runs.runs.iter().find(|r| r.id == run_id).ok_or(("no_such_run", format!("no run {run_id}")))?;
        let events: Vec<Value> = run.events.iter().filter(|(n, _)| *n > after).map(|(n, e)| json!({"number": n, "event": e})).collect();
        let next = run.events.last().map(|(n, _)| *n).unwrap_or(after).max(after);
        Ok(json!({"run_id": run.id, "state": run.state, "events": events, "next": next}))
    }
}

/// Register the AIアシスタント with the link (once, when the app starts).
pub fn install(cx: &mut App) {
    let shared = Rc::new(RefCell::new(Runs::default()));
    cx.set_global(RunsGlobal(shared.clone()));
    crate::assistant_access::register(cx, Rc::new(AiPort(shared)));
    super::folder::install(cx);
}
