// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229) stages 3 and 4, the panel's side of a send: the conversation the panel shows, the send (Shift+Enter or 送信), the answer
//! that comes a piece at a time, 停止 (the button and Esc), the error card (もう一度送る, 接続設定), the line that goes to the send log, and the
//! tools: what the AI reads is run at once and its result goes back; what it would change is shown as a 変更案 with 適用 and やめる (the setting
//! 「確認せず適用する」 applies it at once). What goes over the wire is `chat.rs`; the tools are `tools.rs`.
//!
//! A tool runs on the UI thread, in the window's own document (`live_access`), and never inside an update of the editor: the editor is taken
//! apart for the length of a call. So every round is made by a task that waits for the answer, then runs the tools in an update of the app.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::chat::{self, ChatMsg, Item, MAX_TOOL_ROUNDS, RESULT_CHARS_MAX, Role, Stream, Target, ToolCall};
use super::client::TestError;
use super::connection::{self, ApplyMode};

/// What a send goes through.
enum Via {
    Connection(connection::Connection),
    Host,
}
use super::send_log;
use super::tools::{self, ToolDef};
use crate::chrome::{TEXT_SECONDARY, action_button, primary_button};
use crate::editor::BaseEditor;
use crate::i18n::{format, text};
use crate::palette::rgb;

/// The answer being received.
pub struct Streaming {
    stream: Stream,
    text: String,
}

/// The changes the AI asked for that wait for the user's 適用: the calls of the round (the reads already ran; their results are in `results`,
/// a change has none yet).
pub struct Proposal {
    calls: Vec<ToolCall>,
    results: Vec<Option<ChatMsg>>,
    /// For each call: what is there now (read with a reading tool), when the change has one to read.
    current: Vec<Option<String>>,
}

impl Proposal {
    /// The changes that wait, as lines for the card.
    pub fn lines(&self) -> Vec<String> {
        (0..self.calls.len())
            .filter(|i| self.results[*i].is_none())
            .map(|i| {
                let call = &self.calls[i];
                // What the change does, in words (never the tool's name and its JSON: K0138).
                let line = super::tool_words::done(&call.name);
                match &self.current[i] {
                    Some(now) => format!("{line}
{}", format("shell.ai.proposal.now", &[("value", now)])),
                    None => line,
                }
            })
            .collect()
    }
}

/// The progress line of a piece of work: the calls made since the user's message (the first is 1, no total) and what the last of them is doing, in words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub n: usize,
    pub doing: String,
}

impl Progress {
    /// The next call: one more, and what it does.
    pub fn step(progress: &mut Option<Progress>, tool: &str) {
        let n = progress.as_ref().map_or(0, |p| p.n) + 1;
        *progress = Some(Progress { n, doing: super::tool_words::doing(tool) });
    }
}

/// The conversation of the panel (kept while the app runs, also when the panel is closed).
#[derive(Default)]
pub struct AiChat {
    pub messages: Vec<ChatMsg>,
    streaming: Option<Streaming>,
    /// The last send could not be had: what it said. The user's message stays in `messages`; もう一度送る sends the conversation again.
    error: Option<TestError>,
    /// Changes shown and waiting for 適用 (the answer waits too).
    proposal: Option<Proposal>,
    /// A tool is running (the round is between the answer and the next send).
    working: bool,
    /// How many times the AI called tools since the user's message.
    rounds: usize,
    /// While the AI works (it has called tools since the user's message): the one line that says so: how many calls so far and what the last one is doing (K0138). The lines of what it read or did are not kept.
    pub progress: Option<Progress>,
    /// The run of the link (#281) this conversation is working on, and the runs that wait for it (the run's id and the instruction).
    run: Option<String>,
    queue: Vec<(String, String)>,
    /// The conversation's scroll view, and the motion that takes it to its end (K0138: 「いちばん下へ」 and a send).
    pub scroll: ScrollHandle,
    pub glide: crate::scroll_glide::Glide,
}

impl AiChat {
    pub fn is_busy(&self) -> bool {
        self.streaming.is_some() || self.working
    }
    pub fn error(&self) -> Option<&TestError> {
        self.error.as_ref()
    }
    pub fn proposal(&self) -> Option<&Proposal> {
        self.proposal.as_ref()
    }
    /// The progress line now (for the scenarios).
    pub fn progress(&self) -> Option<&Progress> {
        self.progress.as_ref()
    }
    /// How many runs of the link wait.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }
}

/// What a reading tool found, as a person reads it: the text of the cells or of the shape (the values of `rows`, `text`, `value`), never the JSON of the answer (K0138); what has none of these is said by its text leaves.
fn plain_now(value: &serde_json::Value) -> String {
    // The depth of a tool's answer that is read for words (a result is a few levels of rows and cells) and the most words taken (the card shows 200 characters).
    const MAX_DEPTH: usize = 8;
    const MAX_WORDS: usize = 400;
    fn leaves(value: &serde_json::Value, out: &mut Vec<String>, depth: usize) {
        if depth > MAX_DEPTH || out.len() >= MAX_WORDS {
            return;
        }
        match value {
            serde_json::Value::String(t) if !t.is_empty() => out.push(t.clone()),
            serde_json::Value::Number(n) => out.push(n.to_string()),
            serde_json::Value::Bool(b) => out.push(b.to_string()),
            serde_json::Value::Array(items) => items.iter().for_each(|v| leaves(v, out, depth + 1)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let serde_json::Value::Object(map) = value {
        for key in ["rows", "text", "value", "values", "paragraphs"] {
            if let Some(found) = map.get(key) {
                leaves(found, &mut out, 0);
            }
        }
        if out.is_empty() {
            for (key, found) in map {
                if !matches!(key.as_str(), "document_id" | "state" | "sheet" | "range" | "kind" | "first_row" | "first_column" | "slide" | "shape") {
                    leaves(found, &mut out, 0);
                }
            }
        }
    } else {
        leaves(value, &mut out, 0);
    }
    out.join(", ")
}

/// The reading tool that says what a change would replace, and its arguments: a range's cells, a shape's text.
fn current_value_call(name: &str, args: &serde_json::Value) -> Option<(&'static str, serde_json::Value)> {
    let pick = |keys: &[&str]| {
        let mut out = serde_json::Map::new();
        for key in keys {
            out.insert((*key).to_string(), args.get(*key)?.clone());
        }
        Some(serde_json::Value::Object(out))
    };
    match name {
        "xlsx_set_cells" | "xlsx_clear_cells" | "xlsx_set_format" => Some(("xlsx_get_cells", pick(&["sheet", "range"])?)),
        "pptx_set_shape_text" => Some(("pptx_get_shape_text", pick(&["slide", "shape"])?)),
        _ => None,
    }
}

/// A result as it goes to the AI: cut at [`RESULT_CHARS_MAX`], with a note when it was.
fn shown_to_ai(result: Result<serde_json::Value, String>) -> String {
    let text = match result {
        Ok(value) => value.to_string(),
        Err(error) => format!("error: {error}"),
    };
    if text.chars().count() > RESULT_CHARS_MAX {
        text.chars().take(RESULT_CHARS_MAX).collect::<String>() + "\n[the result was cut: ask for a smaller range]"
    } else {
        text
    }
}

impl BaseEditor {
    /// The id the tools name this window's document by.
    pub(crate) fn ai_window_id(&self, cx: &Context<Self>) -> String {
        format!("w{}", cx.entity_id().as_u64())
    }

    /// The tools this screen gives the AI.
    fn ai_tool_defs(&self) -> Vec<ToolDef> {
        tools::screen_of(self.kind()).map(tools::definitions).unwrap_or_default()
    }

    /// What a send needs of a connection; a variable that is not set is the error (nothing is sent).
    fn ai_target(&self, connection: &connection::Connection) -> Result<Target, TestError> {
        let credentials = connection::credentials_of(connection).map_err(|name| TestError { models: Vec::new(), summary: "shell.ai.error.no-variable", detail: name })?;
        if connection.env.is_none() && credentials.key.is_empty() && connection::key_place(&connection.id) == connection::KeyPlace::Lost {
            // A key was saved and cannot be opened (the seal file is gone or changed): nothing is sent, the person is told to type it again.
            return Err(TestError { models: Vec::new(), summary: "shell.ai.error.key-lost", detail: String::new() });
        }
        if connection.env.is_none() && credentials.key.is_empty() && !matches!(connection.service, connection::Service::Compat | connection::Service::Bedrock) {
            // No key (an older version kept it in the operating system's vault, and a key is not moved from there: K0146): nothing is sent, the person is told to type it.
            return Err(TestError { models: Vec::new(), summary: "shell.ai.error.key-unset", detail: String::new() });
        }
        Ok(Target { service: connection.service, base_url: connection.base_url.clone(), model: super::models::model_in_use(connection, &credentials.model), key: credentials.key, tools: self.ai_tool_defs(),
            region: connection.region.clone(),
            openai: super::chat::OpenAiOptions { responses: connection::uses_responses(connection), auto: connection.api_format == connection::ApiFormat::Auto, reasoning: connection.reasoning.clone(), connection_id: Some(connection.id.clone()) },
            host: None,
        })
    }

    /// What a send goes through: the host (the browser's, when it stands in for the AI), else the connection chosen.
    fn ai_via(&self) -> Option<Via> {
        if super::host_ai::available() { Some(Via::Host) } else { connection::selected().map(Via::Connection) }
    }

    fn ai_target_via(&self, via: &Via) -> Result<Target, TestError> {
        match via {
            Via::Connection(connection) => self.ai_target(connection),
            Via::Host => Ok(Target {
                service: super::connection::Service::Compat,
                base_url: String::new(),
                model: String::new(),
                key: String::new(),
                tools: self.ai_tool_defs(),
                region: String::new(),
                openai: Default::default(),
                host: Some(super::chat::HostTarget { max_chars: super::host_ai::max_chars() }),
            }),
        }
    }

    /// The run of the link that is being worked on (the one a waiting 変更案 belongs to).
    pub fn ai_chat_run_id(&self) -> Option<String> {
        self.ai_chat.run.clone()
    }

    /// An event of the run being worked on, for the link.
    fn ai_link_event(&self, cx: &App, event: serde_json::Value) {
        if let Some(run) = &self.ai_chat.run {
            super::link::record(cx, run, event);
        }
    }

    /// The link's instruction: it goes in as if typed in the panel (the panel is opened), after the ones that came before it.
    pub(crate) fn ai_link_prompt(&mut self, run: String, words: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_panel.is_none() {
            self.toggle_ai_panel(window, cx);
        }
        self.ai_chat.queue.push((run, words));
        self.ai_run_queue(cx);
    }

    /// Begin the next run of the link when the panel is free (not answering, no 変更案 waiting, no run on).
    fn ai_run_queue(&mut self, cx: &mut Context<Self>) {
        if self.ai_chat.is_busy() || self.ai_chat.proposal.is_some() || self.ai_chat.run.is_some() || self.ai_chat.queue.is_empty() {
            return;
        }
        let (run, words) = self.ai_chat.queue.remove(0);
        self.ai_chat.run = Some(run.clone());
        super::link::set_state(cx, &run, "running");
        let Some(via) = self.ai_via() else {
            self.ai_link_event(cx, serde_json::json!({"type": "error", "summary": "no_connection"}));
            self.ai_end_run("failed", cx);
            return;
        };
        let mut messages = self.ai_chat.messages.clone();
        messages.push(ChatMsg::user(words.clone()));
        let target = match self.ai_target_via(&via) {
            Ok(target) => target,
            Err(error) => {
                self.ai_link_event(cx, serde_json::json!({"type": "error", "summary": error.summary, "detail": error.detail}));
                self.ai_chat.error = Some(error);
                self.ai_end_run("failed", cx);
                return;
            }
        };
        if let Err(error) = chat::check_send(&target, &messages) {
            self.ai_link_event(cx, serde_json::json!({"type": "error", "summary": error.summary, "detail": error.detail}));
            self.ai_chat.error = Some(error);
            self.ai_end_run("failed", cx);
            return;
        }
        self.ai_chat.messages.push(ChatMsg::user(words));
        self.ai_chat.rounds = 0;
        self.ai_chat.progress = None;
        self.ai_start(target, "instruction", cx);
    }

    /// The run on ends: its state is set, and the next waiting one begins.
    fn ai_end_run(&mut self, state: &'static str, cx: &mut Context<Self>) {
        // The work is over (answered, stopped, failed): the progress line goes, and nothing of what it said stays in the conversation.
        self.ai_chat.progress = None;
        if let Some(run) = self.ai_chat.run.take() {
            let state = if state == "answered" { super::link::final_state(cx, &run) } else { state };
            super::link::set_state(cx, &run, state);
        }
        self.ai_run_queue(cx);
    }

    /// 送信 (and Shift+Enter): send what is in the input.
    pub(crate) fn ai_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_chat.is_busy() || self.ai_chat.proposal.is_some() {
            return;
        }
        let Some(input) = self.ai_panel.as_ref().map(|p| p.input()) else { return };
        let words = input.read(cx).value().trim().to_string();
        if words.is_empty() {
            return;
        }
        let Some(via) = self.ai_via() else { return };
        let mut messages = self.ai_chat.messages.clone();
        messages.push(ChatMsg::user(words.clone()));
        let target = match self.ai_target_via(&via) {
            Ok(target) => target,
            Err(error) => {
                self.ai_chat.error = Some(error);
                cx.notify();
                return;
            }
        };
        // A send that cannot go (over the limit, an address refused) leaves the input as it was.
        if let Err(error) = chat::check_send(&target, &messages) {
            self.ai_chat.error = Some(error);
            cx.notify();
            return;
        }
        input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            // The text is sent: the field is as short as it began (it did not shrink while the text was being made).
            state.reset_height(cx);
        });
        self.ai_chat.messages.push(ChatMsg::user(words));
        self.ai_chat.rounds = 0;
        self.ai_chat.progress = None;
        self.ai_start(target, "instruction", cx);
        // Every way to send (the button, Shift+Enter, the keys) comes here: the conversation goes to its end, as 「いちばん下へ」 does (K0138 S11).
        self.ai_scroll_to_bottom(window, cx);
    }

    /// もう一度送る: the conversation as it is (it ends with the user's message or a tool's result) goes again.
    pub(crate) fn ai_retry(&mut self, cx: &mut Context<Self>) {
        if self.ai_chat.is_busy() || self.ai_chat.messages.last().is_none_or(|m| m.role == Role::Assistant) {
            return;
        }
        let Some(via) = self.ai_via() else { return };
        match self.ai_target_via(&via) {
            Ok(target) => self.ai_start(target, "instruction", cx),
            Err(error) => self.ai_chat.error = Some(error),
        }
        cx.notify();
    }

    fn ai_start(&mut self, target: Target, range: &str, cx: &mut Context<Self>) {
        self.ai_chat.error = None;
        // The folder the folder tools read is the one of this window's file.
        #[cfg(not(target_family = "wasm"))]
        super::folder::set_root(cx, self.file_path());
        match chat::start(&target, &self.ai_chat.messages) {
            Err(error) => self.ai_chat.error = Some(error),
            Ok(stream) => {
                // The send log is of the desktop's connections; a send through the host is the host's to record.
                if target.host.is_none() {
                    let host = connection::selected().map(|c| c.host()).unwrap_or_default();
                    send_log::record(&send_log::Entry { host, characters: chat::sent_characters(&self.ai_chat.messages), range: range.to_string() });
                }
                self.ai_chat.streaming = Some(Streaming { stream, text: String::new() });
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(40)).await;
                        let more = this.update(cx, |this, cx| this.ai_poll(cx)).unwrap_or(false);
                        if !more {
                            break;
                        }
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// Take what has come. Whether the answer is still coming.
    fn ai_poll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(current) = self.ai_chat.streaming.as_mut() else { return false };
        let mut ended: Option<Result<Vec<ToolCall>, TestError>> = None;
        while let Ok(item) = current.stream.rx.try_recv() {
            match item {
                Item::Text(piece) => current.text.push_str(&piece),
                Item::Done(calls) => ended = Some(Ok(calls)),
                Item::Error(error) => ended = Some(Err(error)),
            }
            if ended.is_some() {
                break;
            }
        }
        let Some(result) = ended else {
            cx.notify();
            return true;
        };
        let words = self.ai_chat.streaming.take().map(|s| s.text).unwrap_or_default();
        match result {
            Err(error) => {
                if !words.is_empty() {
                    self.ai_link_event(cx, serde_json::json!({"type": "assistant", "text": words}));
                    self.ai_chat.messages.push(ChatMsg::assistant(words));
                }
                self.ai_link_event(cx, serde_json::json!({"type": "error", "summary": error.summary, "detail": error.detail}));
                self.ai_chat.error = Some(error);
                self.ai_end_run("failed", cx);
            }
            Ok(calls) if calls.is_empty() => {
                if !words.is_empty() {
                    self.ai_link_event(cx, serde_json::json!({"type": "assistant", "text": words}));
                    self.ai_chat.messages.push(ChatMsg::assistant(words));
                }
                self.ai_end_run("answered", cx);
            }
            Ok(calls) => {
                if !words.is_empty() {
                    self.ai_link_event(cx, serde_json::json!({"type": "assistant", "text": words}));
                }
                self.ai_chat.messages.push(ChatMsg::assistant_calls(words, calls.clone()));
                self.ai_run_round(calls, cx);
            }
        }
        cx.notify();
        false
    }

    /// The AI called tools: what it reads is run, what it changes is run or shown, by the setting.
    fn ai_run_round(&mut self, calls: Vec<ToolCall>, cx: &mut Context<Self>) {
        self.ai_chat.rounds += 1;
        if self.ai_chat.rounds > MAX_TOOL_ROUNDS {
            // The AI is not given another round: each call is answered (the conversation stays well formed) and it stops here.
            for call in &calls {
                self.ai_chat.messages.push(ChatMsg::tool_result(call, "error: too many rounds of tools"));
            }
            let error = TestError { models: Vec::new(), summary: "shell.ai.error.tool-limit", detail: format("shell.ai.error.tool-limit-detail", &[("rounds", &MAX_TOOL_ROUNDS)]) };
            self.ai_link_event(cx, serde_json::json!({"type": "error", "summary": error.summary, "detail": error.detail}));
            self.ai_chat.error = Some(error);
            self.ai_end_run("failed", cx);
            return;
        }
        // The progress line: one more call for each, and what the last does.
        for call in &calls {
            Progress::step(&mut self.ai_chat.progress, &call.name);
        }
        let defs = self.ai_tool_defs();
        let edit_names: Vec<String> = defs.iter().filter(|d| d.edits).map(|d| d.name.clone()).collect();
        let auto = connection::apply_mode() == ApplyMode::Auto;
        let window_id = self.ai_window_id(cx);
        let results: Vec<Option<ChatMsg>> = vec![None; calls.len()];
        let waiting: Vec<usize> = calls.iter().enumerate().filter(|(_, c)| edit_names.contains(&c.name) && !auto).map(|(i, _)| i).collect();
        self.ai_chat.working = true;
        cx.spawn(async move |this, cx| {
            let to_run: Vec<usize> = (0..calls.len()).filter(|i| !waiting.contains(i)).collect();
            let (results, notes, applied) = run_calls(cx, &window_id, &calls, results, &edit_names, &to_run);
            // What is there now, for the change that waits (read with the reading tool; the AI is not told).
            let mut current: Vec<Option<String>> = vec![None; calls.len()];
            for &i in &waiting {
                let args: serde_json::Value = serde_json::from_str(&calls[i].args).unwrap_or_else(|_| serde_json::json!({}));
                if let Some((read, read_args)) = current_value_call(&calls[i].name, &args) {
                    if let Ok(value) = cx.update(|app| tools::call(app, &window_id, read, &read_args)) {
                        let mut shown = plain_now(&value);
                        if shown.chars().count() > 200 {
                            shown = shown.chars().take(200).collect::<String>() + "…";
                        }
                        current[i] = Some(shown);
                    }
                }
            }
            this.update(cx, |this, cx| {
                this.ai_chat.working = false;
                for n in &notes {
                    this.ai_link_event(cx, serde_json::json!({"type": "tool", "text": n}));
                }
                if applied > 0 {
                    if let Some(run) = &this.ai_chat.run {
                        super::link::note_decision(cx, run, true);
                    }
                }
                if waiting.is_empty() {
                    this.ai_continue(results.into_iter().flatten().collect(), cx);
                } else {
                    let proposal = Proposal { calls, results, current };
                    this.ai_link_event(cx, serde_json::json!({"type": "proposal", "changes": proposal.lines()}));
                    if let Some(run) = &this.ai_chat.run {
                        super::link::set_state(cx, run, "proposed");
                    }
                    this.ai_chat.proposal = Some(proposal);
                    // The AI waits for the person's decision, not for work: no progress line.
                    this.ai_chat.progress = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The results of a round go back to the AI, which goes on.
    fn ai_continue(&mut self, results: Vec<ChatMsg>, cx: &mut Context<Self>) {
        self.ai_chat.messages.extend(results);
        let Some(via) = self.ai_via() else { return };
        match self.ai_target_via(&via) {
            Ok(target) => self.ai_start(target, "tool-results", cx),
            Err(error) => {
                self.ai_chat.error = Some(error);
                self.ai_end_run("failed", cx);
            }
        }
        cx.notify();
    }

    /// 適用: the changes that wait are made (in the window's document, one Undo step each), and the AI is told.
    pub(crate) fn ai_apply_proposal(&mut self, cx: &mut Context<Self>) {
        let Some(proposal) = self.ai_chat.proposal.take() else { return };
        let window_id = self.ai_window_id(cx);
        let edit_names: Vec<String> = self.ai_tool_defs().into_iter().filter(|d| d.edits).map(|d| d.name).collect();
        self.ai_chat.working = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let Proposal { calls, results, .. } = proposal;
            // Only the calls that wait are run now (the others ran and have their results).
            let pending: Vec<usize> = (0..calls.len()).filter(|i| results[*i].is_none()).collect();
            let (results, notes, applied) = run_calls(cx, &window_id, &calls, results, &edit_names, &pending);
            this.update(cx, |this, cx| {
                this.ai_chat.working = false;
                if let Some(run) = this.ai_chat.run.clone() {
                    if applied > 0 {
                        super::link::note_decision(cx, &run, true);
                    }
                    super::link::set_state(cx, &run, "running");
                    for n in &notes {
                        super::link::record(cx, &run, serde_json::json!({"type": "tool", "text": n}));
                    }
                }
                this.ai_continue(results.into_iter().flatten().collect(), cx);
            })
            .ok();
        })
        .detach();
    }

    /// やめる: the changes are not made; the AI is told so, and answers.
    pub(crate) fn ai_reject_proposal(&mut self, cx: &mut Context<Self>) {
        let Some(Proposal { calls, results, .. }) = self.ai_chat.proposal.take() else { return };
        if let Some(run) = self.ai_chat.run.clone() {
            super::link::note_decision(cx, &run, false);
            super::link::set_state(cx, &run, "running");
            super::link::record(cx, &run, serde_json::json!({"type": "discarded"}));
        }
        let done: Vec<ChatMsg> = calls.iter().zip(results).map(|(c, r)| r.unwrap_or_else(|| ChatMsg::tool_result(c, "error: the user did not apply this change"))).collect();
        self.ai_continue(done, cx);
    }

    /// 停止 (the button and Esc): the connection is closed, what came stays as the AI's answer.
    pub(crate) fn ai_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(done) = self.ai_chat.streaming.take() {
            done.stream.cancel();
            if !done.text.is_empty() {
                self.ai_chat.messages.push(ChatMsg::assistant(done.text));
            }
            self.ai_end_run("stopped", cx);
            cx.notify();
        }
    }

    /// The conversation as the panel draws it: the turns, the answer coming, the lines of what the AI read, the 変更案, the error card.
    pub(crate) fn ai_conversation(&self, cx: &mut Context<Self>) -> AnyElement {
        // The accent of the theme (light and dark): the colour of the turning mark.
        let accent: Hsla = cx.theme().primary;
        // The rules of a table and the box of a code block in a reply: the theme's border colour (it shows in the dark too).
        let border: Hsla = cx.theme().border;
        // The AI's words are Markdown (headings, strong text, lists, tables, code, links: GitHub issue-less K0138), drawn by the shared Markdown part from the one reader's blocks; the user's own words
        // and the lines of what the AI read are plain text.
        let bubble = |role: Role, words: String, id: String| {
            let user = role == Role::User;
            div()
                .max_w(relative(0.88))
                .px_2()
                .py_1()
                .rounded(px(8.))
                .text_sm()
                .bg(rgb(if user { 0xe3ecfb } else { 0xf1f2f4 }))
                .when(user, |d| d.self_end())
                .child(if user { div().child(words).into_any_element() } else { crate::markdown_view::markdown_view(&words, &id, 14., border) })
        };
        let note = |words: String| div().text_xs().text_color(rgb(TEXT_SECONDARY)).child(words);
        let mut log = v_flex().id("ai-panel-log").size_full().gap_2().overflow_y_scroll().track_scroll(&self.ai_chat.scroll).role(gpui_kit::Role::Log);
        // A reply that is coming while the view is at its end keeps it at the end (the next layout puts the view at the end of what has come: K0138 S7).
        if self.ai_chat.streaming.is_some() && !self.ai_can_scroll_down() {
            self.ai_chat.scroll.scroll_to_bottom();
        }
        if self.ai_chat.messages.is_empty() && !self.ai_chat.is_busy() && self.ai_chat.error.is_none() {
            log = log.child(div().text_sm().text_color(rgb(TEXT_SECONDARY)).child(text("shell.ai.panel.empty-chat")));
        }
        for (index, message) in self.ai_chat.messages.iter().enumerate() {
            if message.role == Role::Tool || (message.role == Role::Assistant && message.text.is_empty()) {
                continue;
            }
            log = log.child(bubble(message.role, message.text.clone(), format!("ai-reply-{index}")));
        }
        // The progress line is not in the scrolling conversation (it would be below the fold whenever the view is not at its end): it stands under the conversation, in view whatever the scroll (K0138).
        match (&self.ai_chat.streaming, &self.ai_chat.progress) {
            // The words coming (the answer so far).
            (Some(current), _) if !current.text.is_empty() => log = log.child(bubble(Role::Assistant, current.text.clone(), "ai-reply-now".to_string())),
            (_, Some(_)) => {}
            // Just after a send: the same turning mark in the AI's colour of bubble, until the first words come (K0138 W2).
            (Some(_), None) => log = log.child(div().id("ai-panel-waiting").px_2().py_1().rounded(px(8.)).bg(rgb(0xf1f2f4)).self_start().child(crate::busy_mark::busy_mark(14., accent))),
            (None, None) if self.ai_chat.working => log = log.child(note(text("shell.ai.note.working").to_string())),
            _ => {}
        }
        if let Some(proposal) = &self.ai_chat.proposal {
            let lines = proposal.lines();
            let mut card = v_flex().id("ai-panel-proposal").gap_1().p_2().rounded(px(8.)).border_1().border_color(rgb(0x7c4dff)).text_sm().child(div().font_weight(FontWeight::MEDIUM).child(format("shell.ai.proposal.title", &[("count", &lines.len())])));
            for line in lines {
                card = card.child(div().text_xs().text_color(rgb(TEXT_SECONDARY)).child(line));
            }
            card = card.child(div().text_xs().text_color(rgb(TEXT_SECONDARY)).child(text("shell.ai.proposal.undo-note"))).child(
                h_flex()
                    .gap_2()
                    .child(primary_button("ai-panel-apply").label(text("shell.ai.proposal.apply")).on_click(cx.listener(|e, _, _, cx| e.ai_apply_proposal(cx))))
                    .child(action_button("ai-panel-reject").label(text("shell.ai.proposal.reject")).on_click(cx.listener(|e, _, _, cx| e.ai_reject_proposal(cx)))),
            );
            log = log.child(card);
        }
        if let Some(error) = &self.ai_chat.error {
            let retry = action_button("ai-panel-retry").label(text("shell.ai.panel.retry")).on_click(cx.listener(|e, _, _, cx| e.ai_retry(cx)));
            let settings = action_button("ai-panel-error-settings").label(text("shell.ai.panel.connect")).on_click(|_, _, cx| crate::settings_dialog::open_at(crate::settings_dialog::CATEGORY_AI, cx));
            log = log.child(
                v_flex()
                    .gap_1()
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(0xc5221f))
                    .text_sm()
                    .child(div().font_weight(FontWeight::MEDIUM).child(text(error.summary)))
                    .when(!error.detail.trim().is_empty(), |d| d.child(div().text_color(rgb(TEXT_SECONDARY)).child(format("shell.ai.error.detail", &[("detail", &error.detail)]))))
                    .child(h_flex().gap_2().child(retry).child(settings)),
            );
        }
        // The conversation and, over its lower edge at the right, the button that takes it to the end (it stays where it is in the view when the conversation scrolls; it shows only when the view can scroll down).
        let theme = cx.theme();
        let to_bottom = div()
            .id("ai-panel-to-bottom")
            .absolute()
            .bottom_2()
            .right_3()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .cursor_pointer()
            .hover(|d| d.bg(theme.secondary))
            .active(|d| d.bg(theme.secondary_active))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(text("shell.ai.panel.to-bottom")).build(window, cx))
            .child(crate::chrome::icon("arrow_downward", 20., theme.foreground))
            .on_click(cx.listener(|e, _, window, cx| e.ai_scroll_to_bottom(window, cx)));
        let conversation = div()
            .id("ai-panel-conversation")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
            .child(log)
            .when(self.ai_can_scroll_down(), |d| d.child(to_bottom));
        // The conversation, and under it the one line of progress while the AI works: ONE line whatever the number of calls (the turning mark, how many calls so far, what the last is doing; it does not wrap, and
        // what does not fit ends in 「…」).
        v_flex().size_full().gap_1().child(conversation).when_some(self.ai_chat.progress.as_ref(), |d, progress| d.child(progress_row(progress, accent))).into_any_element()
    }

    /// Whether the conversation has more below what the view shows (more than a pixel of it).
    pub fn ai_can_scroll_down(&self) -> bool {
        let scroll = &self.ai_chat.scroll;
        scroll.max_offset().y > px(1.) && -scroll.offset().y < scroll.max_offset().y - px(1.)
    }

    /// 「いちばん下へ」, and a send: the conversation goes to its end with the accelerating motion of `scroll_glide` (the one place of it).
    pub fn ai_scroll_to_bottom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let scroll = self.ai_chat.scroll.clone();
        self.ai_chat.glide.to_end(&scroll, window, cx, move |_, app| {
            weak.update(app, |_, cx| cx.notify()).ok();
        });
    }
}

/// The one line of progress: the turning mark, 「処理中 n…」, and what is being done in grey. A line that does not fit is cut at the right with 「…」 (`truncate`), never wrapped.
fn progress_row(progress: &Progress, accent: Hsla) -> AnyElement {
    h_flex()
        .id("ai-panel-progress")
        .w_full()
        .h(px(20.))
        // A flex item that hides its overflow may shrink to nothing when the column is full (the minimum height of such an item is 0): this one does not shrink.
        .flex_none()
        .gap_2()
        .items_center()
        .overflow_hidden()
        .text_xs()
        .child(crate::busy_mark::busy_mark(14., accent))
        .child(div().flex_none().whitespace_nowrap().child(format("shell.ai.progress.n", &[("n", &progress.n)])))
        .child(div().flex_1().min_w_0().truncate().text_color(rgb(TEXT_SECONDARY)).child(progress.doing.clone()))
        .into_any_element()
}

/// Run the calls `run` names, each in an update of the app (where a window's document can be taken). The results are put in place; the lines say
/// what was read or done.
fn run_calls(cx: &mut AsyncApp, window_id: &str, calls: &[ToolCall], mut results: Vec<Option<ChatMsg>>, edit_names: &[String], run: &[usize]) -> (Vec<Option<ChatMsg>>, Vec<String>, usize) {
    let mut notes = Vec::new();
    // What this answer changes is one Undo step.
    let from = cx.update(|app| crate::live_access::undo_len(app, window_id));
    let mut changes = 0;
    let mut applied = 0;
    for &i in run {
        let call = &calls[i];
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_else(|_| serde_json::json!({}));
        let result = cx.update(|app| tools::call(app, window_id, &call.name, &args));
        let changed = edit_names.contains(&call.name) && result.is_ok();
        changes += usize::from(changed);
        applied += usize::from(changed);
        notes.push(if changed { super::tool_words::done(&call.name) } else { format("shell.ai.note.read", &[("what", &tools::summary(&call.name, &args))]) });
        results[i] = Some(ChatMsg::tool_result(call, shown_to_ai(result)));
    }
    if let (Some(from), true) = (from, changes > 1) {
        cx.update(|app| crate::live_access::merge_undo_since(app, window_id, from));
    }
    (results, notes, applied)
}
