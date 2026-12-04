// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The way in to a window's AI Assistant for the link that `ibisOffice --mcp --running-app` uses (GitHub issue #281; design `tasks/doc/design/281-assistant-link.md`).
//!
//! This module is only the socket: the Assistant (`ai/`, #229) implements [`AssistantPort`] and registers it once with [`register`]; the link (`ibis-office-app`'s `live_link`)
//! reaches it through [`status`], [`prompt`] and [`result`] on the UI thread. Without a registered port, every call answers `assistant_unavailable`.

use std::rc::Rc;

use gpui_kit::{App, Global};
use serde_json::Value;

/// Why the Assistant cannot do what was asked: a code (`assistant_unavailable`, `no_such_run`, `no_such_document`, `invalid_argument`, `app_busy`) and a message.
pub type Refused = (&'static str, String);

/// What the Assistant gives the link. Every method runs on the UI thread.
pub trait AssistantPort {
    /// The windows' documents and the change proposals that wait for the user (each with its `run_id`).
    fn status(&self, cx: &mut App) -> Result<Value, Refused>;
    /// Queue an instruction for the Assistant of the window of `document_id` (`w…`; `None`: the front window). Answers at once with `{"run_id", "state"}`.
    /// A proposal it makes is applied or discarded by the user in the window only.
    fn prompt(&self, cx: &mut App, document_id: Option<&str>, prompt: &str) -> Result<Value, Refused>;
    /// The events after event number `after` and the state of the run `run_id`: `{"run_id", "state", "events": [...], "next"}`.
    fn result(&self, cx: &mut App, run_id: &str, after: u64) -> Result<Value, Refused>;
}

struct Registered(Rc<dyn AssistantPort>);

impl Global for Registered {}

/// The Assistant registers its port (once, when it is set up; a second call replaces the first).
pub fn register(cx: &mut App, port: Rc<dyn AssistantPort>) {
    cx.set_global(Registered(port));
}

fn port(cx: &App) -> Result<Rc<dyn AssistantPort>, Refused> {
    cx.try_global::<Registered>().map(|r| r.0.clone()).ok_or(("assistant_unavailable", "the AI Assistant of this ibisOffice cannot be reached".to_string()))
}

pub fn status(cx: &mut App) -> Result<Value, Refused> {
    port(cx)?.status(cx)
}

pub fn prompt(cx: &mut App, document_id: Option<&str>, prompt: &str) -> Result<Value, Refused> {
    port(cx)?.prompt(cx, document_id, prompt)
}

pub fn result(cx: &mut App, run_id: &str, after: u64) -> Result<Value, Refused> {
    port(cx)?.result(cx, run_id, after)
}
