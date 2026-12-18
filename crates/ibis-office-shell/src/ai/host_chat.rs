// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A send through the host (K0110, design `tasks/doc/design/229-ai-assistant.md` 11): the browser's host (ibisWorks) stands in for the AI service. The desktop's curl is one way
//! of sending (`chat::start`); this is the other. What is shared is everything after it: the conversation, the tool round trips, the 変更案, the error card and the limit.
//!
//! The host gets a [`HostRequest`] (the conversation as the host's `aiStreamChat` takes it: `system`, `messages`, `tools`) and gives back [`HostEvent`]s (`text`, `tool_call`,
//! `done`, `error`) through a [`HostSink`]. Nothing here blocks or starts a thread: the host's own code (in the browser, a promise) sends the events whenever they come.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::Arc;

use serde_json::{Value, json};

use super::chat::{ChatMsg, Item, Role, Stream, ToolCall, send_limit};
use super::client::TestError;
use super::tools::ToolDef;

/// What the host's `aiStreamChat` is given.
#[derive(Clone, Debug)]
pub struct HostRequest {
    pub system: String,
    pub messages: Vec<ChatMsg>,
    pub tools: Vec<ToolDef>,
}

impl HostRequest {
    /// The request as the host's function takes it (`request` in the design's type).
    pub fn to_json(&self) -> Value {
        let messages: Vec<Value> = self
            .messages
            .iter()
            .map(|m| {
                let mut value = json!({"role": match m.role { Role::User => "user", Role::Assistant => "assistant", Role::Tool => "tool" }, "text": m.text});
                if !m.calls.is_empty() {
                    value["calls"] = m.calls.iter().map(|c| json!({"id": c.id, "name": c.name, "args": c.args})).collect();
                }
                if let Some(id) = &m.call_id {
                    value["callId"] = json!(id);
                }
                if let Some(name) = &m.tool_name {
                    value["toolName"] = json!(name);
                }
                value
            })
            .collect();
        let mut request = json!({"system": self.system, "messages": messages});
        if !self.tools.is_empty() {
            request["tools"] = self.tools.iter().map(|t| json!({"name": t.name, "description": t.description, "parameters": t.parameters})).collect();
        }
        request
    }
}

/// One event of the host's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostEvent {
    Text(String),
    /// A piece of a tool call: the same `index` is the same call; `id` and `name` come first, `args` is a piece of the JSON text.
    ToolCall { index: usize, id: Option<String>, name: Option<String>, args: String },
    Done,
    Error { code: String, message: String },
}

impl HostEvent {
    /// An event as the host gave it (`{ type: 'text', text }` …); one of a kind not known is `None` (it is left out).
    pub fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        match value.get("type").and_then(Value::as_str)? {
            "text" => Some(Self::Text(text("text")?)),
            "tool_call" => Some(Self::ToolCall { index: value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize, id: text("id"), name: text("name"), args: text("args").unwrap_or_default() }),
            "done" => Some(Self::Done),
            "error" => Some(Self::Error { code: text("code").unwrap_or_else(|| "other".into()), message: text("message").unwrap_or_default() }),
            _ => None,
        }
    }
}

/// How the host's refusals are told on the error card: the id of the summary and the host's own words as the detail.
fn error_of(code: &str, message: String) -> TestError {
    let summary = match code {
        "disabled" => "shell.ai.error.host-disabled",
        "limit" => "shell.ai.error.too-long",
        "unauthorized" => "shell.ai.error.host-unauthorized",
        "unavailable" => "shell.ai.error.server",
        _ => "shell.ai.error.service",
    };
    TestError { models: Vec::new(), summary, detail: message }
}

/// What stops a host's send (the host closes its connection).
pub type Abort = Box<dyn FnOnce()>;

/// The host's side of a send. `start` returns at once; the answer comes through `sink` (from another thread, or in the browser a promise's callbacks).
pub trait HostChat {
    fn start(&self, request: HostRequest, sink: HostSink) -> Abort;
}

/// Where the host puts the events: they become the panel's `Item`s, a tool call being put together from its pieces.
pub struct HostSink {
    tx: Sender<Item>,
    cancel: Arc<AtomicBool>,
    calls: Vec<ToolCall>,
    finished: bool,
}

impl HostSink {
    /// One event. After the end (a `done` or an error) or a stop, nothing more is taken.
    pub fn event(&mut self, event: HostEvent) {
        if self.finished || self.cancel.load(Ordering::SeqCst) {
            return;
        }
        match event {
            HostEvent::Text(text) => {
                let _ = self.tx.send(Item::Text(text));
            }
            HostEvent::ToolCall { index, id, name, args } => {
                while self.calls.len() <= index.min(64) {
                    self.calls.push(ToolCall::new(String::new(), String::new(), String::new()));
                }
                let call = &mut self.calls[index.min(64)];
                if let Some(id) = id {
                    call.id = id;
                    call.id_from_service = !call.id.is_empty();
                }
                if let Some(name) = name {
                    call.name = name;
                }
                call.args.push_str(&args);
            }
            HostEvent::Done => {
                self.finished = true;
                let mut calls = std::mem::take(&mut self.calls);
                calls.retain(|c| !c.name.is_empty());
                // A call the host gave no id (it should) still has one to be answered by.
                for (i, call) in calls.iter_mut().enumerate() {
                    if call.id.is_empty() {
                        call.id = format!("call_{i}");
                    }
                    if call.args.trim().is_empty() {
                        call.args = "{}".to_string();
                    }
                }
                let _ = self.tx.send(Item::Done(calls));
            }
            HostEvent::Error { code, message } => {
                self.finished = true;
                let _ = self.tx.send(Item::Error(error_of(&code, message)));
            }
        }
    }
}

/// The limit of a send: the host's `maxChars`, else the user's `app.ai.send-limit`.
pub fn check_limit(max_chars: Option<usize>, messages: &[ChatMsg]) -> Result<(), TestError> {
    check_limit_with(max_chars, messages, "")
}

/// `check_limit` of a send whose system words carry `guide`.
pub fn check_limit_with(max_chars: Option<usize>, messages: &[ChatMsg], guide: &str) -> Result<(), TestError> {
    super::chat::fit_to_limit(messages, guide, max_chars.unwrap_or_else(send_limit)).map(|_| ())
}

/// Send the conversation through the host. A send over the limit (`max_chars` from the host's `aiGetStatus`, else the user's `app.ai.send-limit`) is an `Err`
/// and nothing is handed to the host.
pub fn start(host: &dyn HostChat, max_chars: Option<usize>, messages: &[ChatMsg], tools: &[ToolDef]) -> Result<Stream, TestError> {
    start_with(host, max_chars, messages, tools, "")
}

/// `start` with the guide to the screen's tools in the system words.
pub fn start_with(host: &dyn HostChat, max_chars: Option<usize>, messages: &[ChatMsg], tools: &[ToolDef], guide: &str) -> Result<Stream, TestError> {
    // K0206: a conversation over the limit is handed to the host shorter.
    let fitted = super::chat::fit_to_limit(messages, guide, max_chars.unwrap_or_else(send_limit))?;
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let sink = HostSink { tx, cancel: cancel.clone(), calls: Vec::new(), finished: false };
    let abort = host.start(HostRequest { system: super::chat::system_prompt(guide), messages: fitted.messages, tools: tools.to_vec() }, sink);
    Ok(Stream::hosted(rx, cancel, abort, (fitted.shortened, fitted.characters)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    /// A host that answers from a script of events (on another thread, as a promise would).
    struct Scripted {
        script: Arc<dyn Fn(&HostRequest) -> Vec<HostEvent> + Send + Sync>,
        seen: Arc<Mutex<Vec<Value>>>,
        aborted: Arc<AtomicBool>,
    }

    impl HostChat for Scripted {
        fn start(&self, request: HostRequest, mut sink: HostSink) -> Abort {
            self.seen.lock().unwrap().push(request.to_json());
            let events = (self.script)(&request);
            std::thread::spawn(move || {
                for event in events {
                    std::thread::sleep(Duration::from_millis(2));
                    sink.event(event);
                }
            });
            let aborted = self.aborted.clone();
            Box::new(move || aborted.store(true, Ordering::SeqCst))
        }
    }

    fn scripted(script: impl Fn(&HostRequest) -> Vec<HostEvent> + Send + Sync + 'static) -> Scripted {
        Scripted { script: Arc::new(script), seen: Arc::new(Mutex::new(Vec::new())), aborted: Arc::new(AtomicBool::new(false)) }
    }

    fn drain(stream: &Stream) -> (String, Vec<ToolCall>, Option<TestError>) {
        let (mut text, mut calls, mut error) = (String::new(), Vec::new(), None);
        while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(10)) {
            match item {
                Item::Text(t) => text.push_str(&t),
                Item::Done(c) => {
                    calls = c;
                    break;
                }
                Item::Error(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        (text, calls, error)
    }

    fn tool(name: &str) -> ToolDef {
        ToolDef { name: name.into(), description: "d".into(), parameters: json!({"type": "object"}), edits: false }
    }

    /// K0110: the request is the design's type; text pieces come out in order; the pieces of a tool call are put together by `index`; the history with a tool's result goes back in.
    #[test]
    fn k0110_request_events_and_tool_round_trip() {
        let _env = crate::test_env::settings_folder();
        let host = scripted(|request| {
            if request.messages.last().is_some_and(|m| m.role == Role::Tool) {
                vec![HostEvent::Text("読みました".into()), HostEvent::Done]
            } else {
                vec![
                    HostEvent::Text("見ます".into()),
                    HostEvent::ToolCall { index: 0, id: Some("c1".into()), name: Some("xlsx_get_cells".into()), args: "{\"sheet\":".into() },
                    HostEvent::ToolCall { index: 0, id: None, name: None, args: "\"S1\"}".into() },
                    HostEvent::Done,
                ]
            }
        });
        let tools = vec![tool("xlsx_get_cells")];
        let (text, calls, error) = drain(&start(&host, None, &[ChatMsg::user("読んで")], &tools).unwrap());
        assert!(error.is_none() && text == "見ます", "{error:?} {text}");
        assert_eq!(calls, vec![ToolCall::new("c1", "xlsx_get_cells", "{\"sheet\":\"S1\"}")]);
        let history = vec![ChatMsg::user("読んで"), ChatMsg::assistant_calls("", calls.clone()), ChatMsg::tool_result(&calls[0], "{\"cells\":1}")];
        let (text, calls2, error) = drain(&start(&host, None, &history, &tools).unwrap());
        assert!(error.is_none() && calls2.is_empty() && text == "読みました");
        let seen = host.seen.lock().unwrap();
        let first = &seen[0];
        assert!(first["system"].is_string() && first["messages"][0] == json!({"role": "user", "text": "読んで"}), "{first}");
        assert_eq!(first["tools"][0]["name"], "xlsx_get_cells");
        let second = &seen[1];
        assert_eq!(second["messages"][1]["calls"][0], json!({"id": "c1", "name": "xlsx_get_cells", "args": "{\"sheet\":\"S1\"}"}));
        assert_eq!((second["messages"][2]["role"].as_str(), second["messages"][2]["callId"].as_str(), second["messages"][2]["text"].as_str()), (Some("tool"), Some("c1"), Some("{\"cells\":1}")));
    }

    /// The host's refusals become the error card's summaries; nothing is taken after the error.
    #[test]
    fn k0110_host_errors_are_told_and_end_the_answer() {
        let _env = crate::test_env::settings_folder();
        for (code, summary) in [("disabled", "shell.ai.error.host-disabled"), ("limit", "shell.ai.error.too-long"), ("unauthorized", "shell.ai.error.host-unauthorized"), ("unavailable", "shell.ai.error.server"), ("other", "shell.ai.error.service"), ("strange", "shell.ai.error.service")] {
            let host = scripted(move |_| vec![HostEvent::Error { code: code.into(), message: "m".into() }, HostEvent::Text("after".into()), HostEvent::Done]);
            let stream = start(&host, None, &[ChatMsg::user("x")], &[]).unwrap();
            let (_, _, error) = drain(&stream);
            let error = error.unwrap_or_else(|| panic!("{code}: no error"));
            assert_eq!((error.summary, error.detail.as_str()), (summary, "m"), "{code}");
            assert!(stream.rx.recv_timeout(Duration::from_millis(100)).is_err(), "{code}: nothing after the error");
        }
    }

    /// A send over the host's `maxChars` is not handed to the host; stop calls the host's abort and nothing more is given.
    #[test]
    fn k0110_limit_and_stop() {
        let _env = crate::test_env::settings_folder();
        let host = scripted(|_| vec![HostEvent::Done]);
        let error = start(&host, Some(5), &[ChatMsg::user("0123456789")], &[]).err().expect("over the limit");
        assert_eq!(error.summary, "shell.ai.error.too-long");
        assert!(host.seen.lock().unwrap().is_empty(), "nothing was handed to the host");
        let host = scripted(|_| vec![HostEvent::Text("a".into()), HostEvent::Text("b".into()), HostEvent::Done]);
        let stream = start(&host, None, &[ChatMsg::user("x")], &[]).unwrap();
        stream.cancel();
        assert!(host.aborted.load(Ordering::SeqCst), "the host was told to stop");
        assert!(stream.rx.recv_timeout(Duration::from_millis(200)).is_err(), "nothing after the stop");
    }

    #[test]
    fn k0110_events_from_the_hosts_json() {
        let _env = crate::test_env::settings_folder();
        assert_eq!(HostEvent::from_json(&json!({"type": "text", "text": "a"})), Some(HostEvent::Text("a".into())));
        assert_eq!(HostEvent::from_json(&json!({"type": "tool_call", "index": 2, "id": "i", "name": "n", "args": "{}"})), Some(HostEvent::ToolCall { index: 2, id: Some("i".into()), name: Some("n".into()), args: "{}".into() }));
        assert_eq!(HostEvent::from_json(&json!({"type": "done"})), Some(HostEvent::Done));
        assert_eq!(HostEvent::from_json(&json!({"type": "error", "code": "limit", "message": "m"})), Some(HostEvent::Error { code: "limit".into(), message: "m".into() }));
        assert_eq!(HostEvent::from_json(&json!({"type": "error"})), Some(HostEvent::Error { code: "other".into(), message: String::new() }));
        assert_eq!(HostEvent::from_json(&json!({"type": "ping"})), None);
        assert_eq!(HostEvent::from_json(&json!({"text": "a"})), None);
    }
}
