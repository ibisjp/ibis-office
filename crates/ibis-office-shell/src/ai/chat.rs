// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229, #231) stage 3: the sending of a message and the streaming of the answer.
//!
//! * The request of each service: OpenAI and OpenAI-compatible (Chat Completions, `stream: true`), Claude (Messages) and Gemini
//!   (`streamGenerateContent?alt=sse`); the secrets go the way `client.rs` sends them (curl's configuration on its standard input).
//! * [`SseParser`] cuts the stream into events whatever the chunks are (a line, a UTF-8 character or an event split across chunks;
//!   comments, empty lines and CRLF are fine); [`parse_event`] turns an event into text, the end, or an error.
//! * [`start`] runs curl on a thread and gives the answer piece by piece through a channel; [`Stream::cancel`] stops it (the connection is closed).
//! * What is sent is the user's words and the earlier turns of the conversation, and nothing else: no overview of the document is added
//!   (the AI reads the document through tools, stage 4). The total is limited ([`send_limit`]); over it nothing is sent.
//!
//! Based in part on `ai_client.rs` of masanork's fork (https://github.com/masanork/ibis-office; the contributor agreed to the CLA): the
//! Chat Completions request and the incremental reading of the answer, rewritten here.

use std::io::{Read as _, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use super::client::{TestError, auth_headers, refuse_remote_in_tests, curl_command, curl_config, curl_failure, http_failure, Request};
use super::connection::{Service, check_base_url};
use super::tools::ToolDef;

/// The settings key of the most characters one send may hold (the instruction and the turns before it).
pub(crate) const SEND_LIMIT_KEY: &str = "app.ai.send-limit";
/// What a send may hold when the setting says nothing.
pub const DEFAULT_SEND_LIMIT: usize = 80_000;
/// How long a whole answer may take.
pub const ANSWER_SECONDS: u32 = 300;

/// The least and the most the setting may say (K0206): a value outside is the nearest of them; a value that is no number is the default.
pub const SEND_LIMIT_MIN: usize = 1_000;
pub const SEND_LIMIT_MAX: usize = 1_000_000;

/// The most characters one send may hold.
pub fn send_limit() -> usize {
    crate::settings::get(SEND_LIMIT_KEY).and_then(|v| v.trim().parse::<usize>().ok()).map(|n| n.clamp(SEND_LIMIT_MIN, SEND_LIMIT_MAX)).unwrap_or(DEFAULT_SEND_LIMIT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    /// The result of a tool the AI called (what the AI read, or what its change did).
    Tool,
}

/// Maximum opaque Gemini `thoughtSignature` length kept (1 MiB: safely preserves 64 KiB+ base64 while bounding malformed inputs).
const MAX_THOUGHT_SIGNATURE_BYTES: usize = 1024 * 1024;
/// Maximum Gemini model parts accumulated in one turn (`lint-limits`).
const MAX_GEMINI_PARTS: usize = 2_048;

/// A tool the AI called: the id the service gave it, the tool's name and its arguments as the JSON text the AI wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: String,
    /// Gemini REST opaque `thoughtSignature` attached to this `functionCall` part, if any.
    pub thought_signature: Option<String>,
    /// Whether `id` was supplied by the service itself (false when synthesized locally as `call_N` for legacy Gemini models without `functionCall.id`).
    pub id_from_service: bool,
}

impl ToolCall {
    pub fn new(id: impl Into<String>, name: impl Into<String>, args: impl Into<String>) -> Self {
        let id = id.into();
        let id_from_service = !id.is_empty();
        Self { id, name: name.into(), args: args.into(), thought_signature: None, id_from_service }
    }
}

/// One turn of the conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMsg {
    pub role: Role,
    pub text: String,
    /// The tools an AI turn called.
    pub calls: Vec<ToolCall>,
    /// For a `Tool` turn: the call it answers.
    pub call_id: Option<String>,
    /// For a `Tool` turn: whether `call_id` came from the service (Gemini omits `functionResponse.id` for legacy models without `functionCall.id`).
    pub call_id_from_service: bool,
    /// For a `Tool` turn: the tool's name (Gemini names it in the answer).
    pub tool_name: Option<String>,
    /// For a Gemini `Assistant` (`model`) turn: exact normalized `parts` collected from SSE
    /// (`thought`, server-side `toolCall`/`toolResponse`, `executableCode`/`codeExecutionResult`, `functionCall`, `text`,
    /// preserving order and each part's `thoughtSignature`). Empty for non-Gemini services.
    pub gemini_parts: Vec<serde_json::Value>,
}

impl ChatMsg {
    pub fn user(text: impl Into<String>) -> Self {
        Self { role: Role::User, text: text.into(), calls: Vec::new(), call_id: None, call_id_from_service: false, tool_name: None, gemini_parts: Vec::new() }
    }
    pub fn assistant(text: impl Into<String>) -> Self {
        Self { role: Role::Assistant, text: text.into(), calls: Vec::new(), call_id: None, call_id_from_service: false, tool_name: None, gemini_parts: Vec::new() }
    }
    pub fn assistant_calls(text: impl Into<String>, calls: Vec<ToolCall>) -> Self {
        Self { role: Role::Assistant, text: text.into(), calls, call_id: None, call_id_from_service: false, tool_name: None, gemini_parts: Vec::new() }
    }
    pub fn with_gemini_parts(mut self, parts: Vec<serde_json::Value>) -> Self {
        self.gemini_parts = parts;
        self
    }
    pub fn tool_result(call: &ToolCall, text: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            text: text.into(),
            calls: Vec::new(),
            call_id: Some(call.id.clone()),
            call_id_from_service: call.id_from_service,
            tool_name: Some(call.name.clone()),
            gemini_parts: Vec::new(),
        }
    }
}

/// The most of one tool's result that goes to the AI (the rest is cut, with a note: the AI asks for a smaller range).
pub const RESULT_CHARS_MAX: usize = 20_000;

/// The settings key of the most rounds of tool calls allowed in one AI turn (K0248).
pub(crate) const TOOL_LIMIT_KEY: &str = "app.ai.tool-limit";
/// The most rounds of the AI calling tools in one answer when the setting says nothing (it is told it ran out, and stops).
pub const MAX_TOOL_ROUNDS: usize = 100;
/// The least and the most the tool-limit setting may say (K0248): a value outside is the nearest of them; a value that is no number is the default.
pub const TOOL_LIMIT_MIN: usize = 1;
pub const TOOL_LIMIT_MAX: usize = 1_000;

/// The most rounds of tool calls allowed in one AI turn (K0248).
pub fn tool_limit() -> usize {
    crate::settings::get(TOOL_LIMIT_KEY).and_then(|v| v.trim().parse::<usize>().ok()).map(|n| n.clamp(TOOL_LIMIT_MIN, TOOL_LIMIT_MAX)).unwrap_or(MAX_TOOL_ROUNDS)
}

/// The characters a send holds (the system's words and every turn, a tool's arguments and results too).
pub fn sent_characters(messages: &[ChatMsg]) -> usize {
    sent_characters_with(messages, "")
}

/// `sent_characters` of a send whose system words carry `guide`.
pub fn sent_characters_with(messages: &[ChatMsg], guide: &str) -> usize {
    system_prompt(guide).chars().count() + messages.iter().map(|m| m.text.chars().count() + m.calls.iter().map(|c| c.name.chars().count() + c.args.chars().count()).sum::<usize>()).sum::<usize>()
}

/// What replaces the rest of a turn that was made shorter (K0206): the AI is told the words go on, so that it asks again for what it needs.
const CUT_MARK: &str = "\n[...cut: the send was over its limit]";

/// A send made to fit its limit (K0206).
pub struct Fitted {
    pub messages: Vec<ChatMsg>,
    /// Some turn was made shorter.
    pub shortened: bool,
    /// What the send holds ([`sent_characters_with`] of `messages`).
    pub characters: usize,
}

/// The conversation as one send may hold it: when it is over `limit`, the old turns are made shorter (K0206). What stays as it is: the system words, the latest ask of the person (the last `User`
/// turn), the person's and the AI's words of the exchange just before it, and every call's name and arguments (no turn is taken out, so a call keeps its result). What may be made shorter is the
/// rest, a turn's words to their beginning and a note ([`CUT_MARK`]): the room left (the limit less what stays and the notes) is given to the newest turns first, so the oldest are cut first and
/// to the note alone. Nothing is taken from the conversation the panel shows (`messages` is not changed). When what stays is over the limit by itself nothing can be done: the error.
pub fn fit_to_limit(messages: &[ChatMsg], guide: &str, limit: usize) -> Result<Fitted, TestError> {
    let total = sent_characters_with(messages, guide);
    if total <= limit {
        return Ok(Fitted { messages: messages.to_vec(), shortened: false, characters: total });
    }
    let too_long = || TestError { models: Vec::new(), summary: "shell.ai.error.too-long", detail: crate::i18n::plural("shell.ai.error.too-long-detail", Some(total as u64), &[("characters", &total), ("limit", &limit)]) };
    let ask = messages.iter().rposition(|m| m.role == Role::User);
    let before = ask.and_then(|a| messages[..a].iter().rposition(|m| m.role == Role::User));
    let stays = |i: usize, m: &ChatMsg| Some(i) == ask || (m.role != Role::Tool && before.is_some_and(|b| i >= b) && ask.is_some_and(|a| i < a));
    let mark = CUT_MARK.chars().count();
    let own = |m: &ChatMsg| m.text.chars().count();
    let calls = |m: &ChatMsg| m.calls.iter().map(|c| c.name.chars().count() + c.args.chars().count()).sum::<usize>();
    // What cannot be less: the system words, the calls, what stays, and (of each turn that may be cut) the note.
    let floor: usize = system_prompt(guide).chars().count() + messages.iter().enumerate().map(|(i, m)| calls(m) + if stays(i, m) { own(m) } else { own(m).min(mark) }).sum::<usize>();
    if floor > limit {
        return Err(too_long());
    }
    let mut room = limit - floor;
    let mut out = messages.to_vec();
    for (i, m) in messages.iter().enumerate().rev() {
        let len = own(m);
        if stays(i, m) || len <= mark {
            continue;
        }
        let extra = (len - mark).min(room);
        room -= extra;
        if mark + extra < len {
            let mut text: String = m.text.chars().take(extra).collect();
            text.push_str(CUT_MARK);
            out[i].text = text;
        }
    }
    let characters = sent_characters_with(&out, guide);
    Ok(Fitted { messages: out, shortened: true, characters })
}

/// What the AI is told about its place (English: the services answer best to it; it names no file or person).
/// The system words of a send: [`SYSTEM_PROMPT`] and the guide to the screen's tools (the target's: the window's own screen).
pub fn system_prompt(guide: &str) -> String {
    if guide.is_empty() { SYSTEM_PROMPT.to_string() } else { format!("{SYSTEM_PROMPT}\n{guide}") }
}

/// What a past ask's exploration leaves in the conversation (K0194): the categories and the tools of a category as the tool results of the finders gave them (schemas and all) are cut to their names
/// when the next ask begins; the person's own words and every other result stay.
pub fn shrink_exploration(messages: &mut [ChatMsg]) {
    for m in messages.iter_mut().filter(|m| m.role == Role::Tool) {
        let name = m.tool_name.as_deref().unwrap_or_default();
        if name != "app_list_tool_categories" && name != "app_list_category_tools" {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&m.text) else { continue };
        let names = |key: &str, field: &str| -> Vec<String> { value[key].as_array().into_iter().flatten().filter_map(|t| t[field].as_str().map(str::to_string)).collect() };
        m.text = if name == "app_list_tool_categories" {
            serde_json::json!({ "categories": names("categories", "id") }).to_string()
        } else {
            serde_json::json!({ "category": value["category"], "tools": names("tools", "name") }).to_string()
        };
    }
}

pub const SYSTEM_PROMPT: &str = "You are the AI Assistant of ibisOffice, an office suite with a document screen, a spreadsheet screen and a presentation screen. Answer briefly, in the language of the user. All tools for the active screen (both reading and editing) and all app_* tools are already declared and can be called directly. To use tools of another screen format, call app_list_category_tools with one of the categories listed below (or call app_add_document / app_open_document for that format); its tools are automatically added to your available tools on the next turn. Omit document_id to act on the active window, or pass the optional document_id returned by app_add_document, app_open_document, or app_list_window_documents to act on another document.";

/// Maximum number of tool entries accepted by OpenAI Chat Completions / Responses APIs (K0263 R8).
pub const OPENAI_MAX_TOOLS: usize = 128;

const OPENAI_CORE_TOOLS: [&str; 7] = [
    "app_list_tool_categories",
    "app_list_category_tools",
    "app_add_document",
    "app_open_document",
    "app_save_document",
    "app_list_window_documents",
    "app_close_document",
];

/// Cap tool declarations to OpenAI's 128-tool limit while keeping essential app/finder tools and the most
/// recently promoted tools intact (preserves original relative order; no-op when already within limit).
fn cap_openai_tools(tools: &[ToolDef], reserve_web_search_slot: bool) -> Vec<&ToolDef> {
    let limit = OPENAI_MAX_TOOLS.saturating_sub(usize::from(reserve_web_search_slot));
    if tools.len() <= limit {
        return tools.iter().collect();
    }
    let mut keep = vec![false; tools.len()];
    let mut kept = 0usize;
    // 1) Always retain core discovery and document lifecycle tools.
    for (i, t) in tools.iter().enumerate() {
        if kept >= limit {
            break;
        }
        if OPENAI_CORE_TOOLS.contains(&t.name.as_str()) {
            keep[i] = true;
            kept += 1;
        }
    }
    // 2) Prioritize the tail (most recently promoted cross-format tools, up to 72 slots so any single
    //    promoted format fits in full without dropping its tools).
    let tail_budget = limit.saturating_sub(kept).min(72);
    let mut tail_kept = 0usize;
    for i in (0..tools.len()).rev() {
        if tail_kept >= tail_budget {
            break;
        }
        if !keep[i] {
            keep[i] = true;
            kept += 1;
            tail_kept += 1;
        }
    }
    // 3) Fill remaining slots from the front (active screen initial tools).
    for (i, slot) in keep.iter_mut().enumerate() {
        if kept >= limit {
            break;
        }
        if !*slot {
            *slot = true;
            kept += 1;
        }
        let _ = i;
    }
    tools.iter().enumerate().filter(|(i, _)| keep[*i]).map(|(_, t)| t).collect()
}

/// The arguments of a call as a JSON value (the AI's text; an empty or broken text is no arguments).
fn args_value(call: &ToolCall) -> serde_json::Value {
    serde_json::from_str(&call.args).ok().filter(|v: &serde_json::Value| v.is_object()).unwrap_or_else(|| serde_json::json!({}))
}

/// The address, headers and body of a streaming request of `service`.
/// The schema Gemini's `functionDeclarations[].parameters` takes: a subset of OpenAPI's Schema (`type`, `format`, `description`, `nullable`, `enum` of strings, `items`, `properties`, `required`,
/// `minItems`, `maxItems`, `minimum`, `maximum`, `minLength`, `maxLength`, `pattern`, `anyOf`, `propertyOrdering`, `default`, `example`, `title`, `minProperties`, `maxProperties`), where a tool's schema is JSON Schema. A key
/// it does not know (`additionalProperties`, `$schema`, `$defs`, `oneOf`, `const`, `not`, `if`...) is answered with a 400 (INVALID_ARGUMENT) for the whole send, so it is turned into what Gemini has or left out:
/// `oneOf` is `anyOf`, `const` is a one-value `enum`, a type that is a list (`["string","null"]`) is its first type with `nullable`, an `enum` of numbers is left to the description, a `format` Gemini
/// does not have is left out (K0141; the schema in `tasks/doc/design/229-ai-assistant.md`).
pub fn gemini_schema(schema: &serde_json::Value) -> serde_json::Value { // limit-ok: the schemas are the catalog's own (a few levels deep, fixed in the source), not a file's
    use serde_json::{Map, Value, json};
    const KEPT: [&str; 16] = [
        "description", "title", "minItems", "maxItems", "minimum", "maximum", "minLength", "maxLength", "pattern", "minProperties", "maxProperties", "default", "example", "propertyOrdering", "nullable", "required",
    ];
    let Value::Object(map) = schema else { return json!({"type": "object"}) };
    let mut out = Map::new();
    let mut nullable = false;
    let mut multi_types: Vec<String> = Vec::new();
    match map.get("type") {
        Some(Value::String(t)) => {
            let low = t.to_ascii_lowercase();
            if low == "null" {
                nullable = true;
            } else {
                out.insert("type".into(), json!(low));
            }
        }
        Some(Value::Array(types)) => {
            let names: Vec<String> = types.iter().filter_map(Value::as_str).map(str::to_ascii_lowercase).collect();
            nullable = names.iter().any(|n| n == "null");
            let mut non_null: Vec<String> = Vec::new();
            for n in names {
                if n != "null" && !non_null.contains(&n) {
                    non_null.push(n);
                }
            }
            if non_null.len() == 1 {
                out.insert("type".into(), json!(non_null[0]));
            } else if non_null.len() >= 2 {
                multi_types = non_null;
            }
        }
        _ => {}
    }
    for key in KEPT {
        if let Some(value) = map.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    if let Some(Value::String(format)) = map.get("format")
        && matches!(format.as_str(), "int32" | "int64" | "float" | "double" | "date-time" | "enum")
    {
        out.insert("format".into(), json!(format));
    }
    // The values the argument may take: Gemini takes a list of strings.
    let values: Option<Vec<Value>> = match (map.get("enum"), map.get("const")) {
        (Some(Value::Array(values)), _) => Some(values.clone()),
        (_, Some(one)) => Some(vec![one.clone()]),
        _ => None,
    };
    if let Some(values) = values
        && !values.is_empty()
        && values.iter().all(Value::is_string)
    {
        out.insert("enum".into(), Value::Array(values));
    } else if let Some(values) = map.get("enum").and_then(Value::as_array) {
        let listed: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        let note = format!("One of: {}", listed.join(", "));
        let described = out.get("description").and_then(Value::as_str).map_or(note.clone(), |d| format!("{d} {note}"));
        out.insert("description".into(), json!(described));
    }
    if let Some(Value::Object(properties)) = map.get("properties") {
        out.insert("properties".into(), Value::Object(properties.iter().map(|(k, v)| (k.clone(), gemini_schema(v))).collect()));
    }
    if let Some(items) = map.get("items") {
        out.insert("items".into(), gemini_schema(items));
    }
    let is_null_only_branch = |v: &Value| {
        v.as_object().is_some_and(|o| {
            o.get("type").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case("null"))
                && o.get("properties").is_none()
                && o.get("items").is_none()
                && o.get("anyOf").is_none()
                && o.get("oneOf").is_none()
        })
    };
    let any = map.get("anyOf").or_else(|| map.get("oneOf")).and_then(Value::as_array);
    if let Some(any) = any {
        let mut branches: Vec<Value> = Vec::new();
        for branch in any {
            if is_null_only_branch(branch) {
                nullable = true;
                continue;
            }
            let converted = gemini_schema(branch);
            // Flatten pure nested `anyOf` branches (e.g. `oneOf: [array, {type: ["string","number","boolean","null"]}]`).
            if let Some(obj) = converted.as_object()
                && let Some(Value::Array(inner)) = obj.get("anyOf")
                && obj.keys().all(|k| matches!(k.as_str(), "anyOf" | "nullable"))
            {
                if obj.get("nullable").and_then(Value::as_bool) == Some(true) {
                    nullable = true;
                }
                branches.extend(inner.iter().cloned());
            } else {
                branches.push(converted);
            }
        }
        if branches.len() == 1 {
            if let Value::Object(single) = branches.remove(0) {
                for (k, v) in single {
                    out.entry(k).or_insert(v);
                }
            }
        } else if !branches.is_empty() {
            out.remove("type");
            out.insert("anyOf".into(), Value::Array(branches));
        }
    } else if !multi_types.is_empty() {
        let branches: Vec<Value> = multi_types
            .into_iter()
            .map(|t| {
                if t == "array" {
                    json!({"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "number"}, {"type": "boolean"}]}})
                } else {
                    json!({"type": t})
                }
            })
            .collect();
        out.remove("type");
        out.insert("anyOf".into(), Value::Array(branches));
    }
    if nullable {
        if let Some(Value::Array(branches)) = out.get_mut("anyOf") {
            // Gemini's strict schema validator prefers `nullable: true` on a typed branch rather than alongside `anyOf`.
            if let Some(Value::Object(first)) = branches.iter_mut().find(|b| b.get("type").is_some()) {
                first.insert("nullable".into(), json!(true));
            }
            out.remove("nullable");
        } else {
            out.insert("nullable".into(), json!(true));
        }
    }
    // `required` only names properties that are there.
    if let (Some(Value::Array(required)), Some(Value::Object(properties))) = (out.get("required").cloned(), out.get("properties")) {
        let kept: Vec<Value> = required.into_iter().filter(|r| r.as_str().is_some_and(|n| properties.contains_key(n))).collect();
        if kept.is_empty() {
            out.remove("required");
        } else {
            out.insert("required".into(), Value::Array(kept));
        }
    }
    if out.get("type").is_none() && !out.contains_key("anyOf") {
        out.insert("type".into(), json!(if out.contains_key("properties") { "object" } else { "string" }));
    }
    // Gemini OpenAPI Schema strictly requires `items` on every `type: "array"` node (K0263 T22).
    if out.get("type").and_then(Value::as_str) == Some("array") && !out.contains_key("items") {
        out.insert("items".into(), json!({"anyOf": [{"type": "string"}, {"type": "number"}, {"type": "boolean"}]}));
    }
    Value::Object(out)
}

pub(crate) fn stream_request(service: Service, base: &str, model: &str, key: &str, messages: &[ChatMsg], tools: &[ToolDef], guide: &str, web_search: bool) -> Request {
    use serde_json::{Value, json};
    let (url, body) = match service {
        Service::Claude => {
            let mut turns: Vec<Value> = Vec::new();
            for m in messages {
                match m.role {
                    Role::User => turns.push(json!({"role": "user", "content": m.text})),
                    Role::Assistant => {
                        let mut blocks: Vec<Value> = Vec::new();
                        if !m.text.is_empty() {
                            blocks.push(json!({"type": "text", "text": m.text}));
                        }
                        for c in &m.calls {
                            blocks.push(json!({"type": "tool_use", "id": c.id, "name": c.name, "input": args_value(c)}));
                        }
                        turns.push(json!({"role": "assistant", "content": blocks}));
                    }
                    Role::Tool => {
                        let block = json!({"type": "tool_result", "tool_use_id": m.call_id, "content": m.text});
                        // The results of one round are one user turn.
                        match turns.last_mut() {
                            Some(last) if last["role"] == "user" && last["content"].is_array() => last["content"].as_array_mut().map(|a| a.push(block)).unwrap_or(()),
                            _ => turns.push(json!({"role": "user", "content": [block]})),
                        }
                    }
                }
            }
            let mut body = json!({"model": model, "max_tokens": 8192, "stream": true, "system": system_prompt(guide), "messages": turns});
            let mut all: Vec<Value> = tools.iter().map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.parameters})).collect();
            // K0195: the service's own web search and page reading (it runs them itself; nothing of ibisOffice's tools is involved).
            if web_search {
                all.push(json!({"type": "web_search_20250305", "name": "web_search"}));
                all.push(json!({"type": "web_fetch_20250910", "name": "web_fetch"}));
            }
            if !all.is_empty() {
                body["tools"] = Value::Array(all);
            }
            (format!("{base}/v1/messages"), body.to_string())
        }
        Service::Gemini => {
            let mut turns: Vec<Value> = Vec::new();
            for m in messages {
                match m.role {
                    Role::User => turns.push(json!({"role": "user", "parts": [{"text": m.text}]})),
                    Role::Assistant => {
                        let parts = gemini_model_parts(m);
                        turns.push(json!({"role": "model", "parts": parts}));
                    }
                    Role::Tool => {
                        let mut resp = json!({"name": m.tool_name, "response": {"result": m.text}});
                        if m.call_id_from_service
                            && let Some(id) = m.call_id.as_deref().filter(|s| !s.is_empty())
                        {
                            resp["id"] = json!(id);
                        }
                        let part = json!({"functionResponse": resp});
                        match turns.last_mut() {
                            Some(last) if last["role"] == "user" && last["parts"][0].get("functionResponse").is_some() => last["parts"].as_array_mut().map(|a| a.push(part)).unwrap_or(()),
                            _ => turns.push(json!({"role": "user", "parts": [part]})),
                        }
                    }
                }
            }
            let mut body = json!({"system_instruction": {"parts": [{"text": system_prompt(guide)}]}, "contents": turns});
            let mut all: Vec<Value> = Vec::new();
            // K0195: Google Search and the reading of a URL the person gives, the service's own.
            if web_search {
                all.push(json!({"google_search": {}}));
                all.push(json!({"url_context": {}}));
            }
            if !tools.is_empty() {
                all.push(json!({"functionDeclarations": tools.iter().map(|t| json!({"name": t.name, "description": t.description, "parameters": gemini_schema(&t.parameters)})).collect::<Vec<_>>()}));
            }
            if !all.is_empty() {
                body["tools"] = Value::Array(all);
            }
            // K0250: Gemini requires `tool_config.include_server_side_tool_invocations: true` when Built-in tools and Function calling are combined.
            if web_search && !tools.is_empty() {
                body["tool_config"] = json!({"include_server_side_tool_invocations": true});
            }
            (format!("{base}/v1beta/models/{model}:streamGenerateContent?alt=sse"), body.to_string())
        }
        Service::Bedrock => (String::new(), String::new()),
        _ => {
            let mut all = vec![json!({"role": "system", "content": system_prompt(guide)})];
            for m in messages {
                all.push(match m.role {
                    Role::User => json!({"role": "user", "content": m.text}),
                    Role::Assistant if m.calls.is_empty() => json!({"role": "assistant", "content": m.text}),
                    Role::Assistant => json!({
                        "role": "assistant",
                        "content": if m.text.is_empty() { Value::Null } else { json!(m.text) },
                        "tool_calls": m.calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args}})).collect::<Vec<_>>()
                    }),
                    Role::Tool => json!({"role": "tool", "tool_call_id": m.call_id, "content": m.text}),
                });
            }
            let mut body = json!({"model": model, "stream": true, "messages": all});
            let capped = cap_openai_tools(tools, false);
            if !capped.is_empty() {
                body["tools"] = capped.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.parameters}})).collect();
            }
            (format!("{base}/chat/completions"), body.to_string())
        }
    };
    let mut headers = auth_headers(service, key);
    if web_search && service == Service::Claude {
        headers.push(("anthropic-beta".into(), "web-fetch-2025-09-10".into()));
    }
    Request { method: "POST", url, headers, body: Some(body), max_seconds: ANSWER_SECONDS, stream: true }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The stream

/// Cuts a stream of bytes into the data of its server-sent events.
#[derive(Default)]
pub struct SseParser {
    pending: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    /// Give the next bytes; the data of each event that is now complete comes back.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(at) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=at).collect();
            // A line is whole here, so its UTF-8 is too (a character cut between two chunks was waited for).
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push(self.data.join("\n"));
                    self.data.clear();
                }
            } else if let Some(value) = line.strip_prefix("data:") {
                self.data.push(value.strip_prefix(' ').unwrap_or(value).to_string());
            }
            // `:` comments, `event:`, `id:` and `retry:` lines carry nothing this reads.
        }
        out
    }

    /// The stream ended: an event left without its empty line is still an event.
    pub fn finish(&mut self) -> Vec<String> {
        let mut out = self.feed(b"\n");
        if !self.data.is_empty() {
            out.push(self.data.join("\n"));
            self.data.clear();
        }
        out
    }
}

/// What an event says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// A piece of a tool call: `index` says which call; the id and the name come with the first piece, the arguments in fragments (Gemini
    /// gives a whole call at once, optionally with a `thoughtSignature`).
    Call { index: usize, id: Option<String>, name: Option<String>, args: String, thought_signature: Option<String> },
    Done,
    /// The service said it could not go on (its own words, without the key).
    Failed(String),
}

/// An event's data as pieces of the answer, for the service's way of talking (none for an event that carries nothing this reads).
pub fn parse_event(service: Service, data: &str) -> Vec<Piece> {
    if data.trim() == "[DONE]" {
        return vec![Piece::Done];
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else { return Vec::new() };
    if let Some(error) = value.get("error") {
        let message = error.get("message").and_then(|m| m.as_str()).or_else(|| error.as_str()).unwrap_or("error");
        return vec![Piece::Failed(message.to_string())];
    }
    let mut out = Vec::new();
    match service {
        Service::Claude => match value.get("type").and_then(|t| t.as_str()) {
            Some("content_block_delta") => {
                let index = value.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                if let Some(text) = value.pointer("/delta/text").and_then(|t| t.as_str()).filter(|t| !t.is_empty()) {
                    out.push(Piece::Text(text.to_string()));
                }
                if let Some(json) = value.pointer("/delta/partial_json").and_then(|t| t.as_str()) {
                    out.push(Piece::Call { index, id: None, name: None, args: json.to_string(), thought_signature: None });
                }
            }
            Some("content_block_start") => {
                let index = value.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                if value.pointer("/content_block/type").and_then(|t| t.as_str()) == Some("tool_use") {
                    let id = value.pointer("/content_block/id").and_then(|t| t.as_str()).map(str::to_string);
                    let name = value.pointer("/content_block/name").and_then(|t| t.as_str()).map(str::to_string);
                    out.push(Piece::Call { index, id, name, args: String::new(), thought_signature: None });
                }
            }
            Some("message_stop") => out.push(Piece::Done),
            Some("error") => out.push(Piece::Failed(value.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("error").to_string())),
            _ => {}
        },
        Service::Gemini => {
            if let Some(parts) = value.pointer("/candidates/0/content/parts").and_then(|p| p.as_array()) {
                // K0262 R2: exclude internal thinking parts (`thought: true`) from user-facing display text.
                let text: String = parts
                    .iter()
                    .filter(|p| p.get("thought").and_then(serde_json::Value::as_bool) != Some(true))
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect();
                if !text.is_empty() {
                    out.push(Piece::Text(text));
                }
                // K0262 R1/R3/R4: only client `functionCall` parts (never server-side `toolCall`/`toolResponse`);
                // preserve `functionCall.id` and opaque `thoughtSignature`/`thought_signature`.
                for (n, part) in parts.iter().filter(|p| p.get("functionCall").is_some()).enumerate() {
                    let id = part.pointer("/functionCall/id").and_then(|t| t.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
                    let name = part.pointer("/functionCall/name").and_then(|t| t.as_str()).map(str::to_string);
                    let args = part.pointer("/functionCall/args").map(|a| a.to_string()).unwrap_or_else(|| "{}".to_string());
                    let thought_signature = extract_thought_signature(part);
                    // A whole call: its index is its place among the calls of this event (run_once numbers across events).
                    out.push(Piece::Call { index: n, id, name, args, thought_signature });
                }
            }
        }
        _ => {
            if let Some(text) = value.pointer("/choices/0/delta/content").and_then(|t| t.as_str()).filter(|t| !t.is_empty()) {
                out.push(Piece::Text(text.to_string()));
            }
            if let Some(calls) = value.pointer("/choices/0/delta/tool_calls").and_then(|c| c.as_array()) {
                for call in calls {
                    let index = call.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                    let id = call.get("id").and_then(|t| t.as_str()).map(str::to_string);
                    let name = call.pointer("/function/name").and_then(|t| t.as_str()).map(str::to_string);
                    let args = call.pointer("/function/arguments").and_then(|t| t.as_str()).unwrap_or("").to_string();
                    out.push(Piece::Call { index, id, name, args, thought_signature: None });
                }
            }
        }
    }
    out
}

/// What the stream gives the screen.
#[derive(Debug)]
pub enum Item {
    Text(String),
    /// The answer is complete; the tools it called, when it called any (an answer that calls tools is not over: their results go back).
    Done(Vec<ToolCall>),
    /// It could not be had (nothing more comes).
    Error(TestError),
}

/// A send in progress.
pub struct Stream {
    pub rx: Receiver<Item>,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<std::process::Child>>>,
    /// A send through the host (K0110): what tells the host to stop.
    abort: std::cell::RefCell<Option<super::host_chat::Abort>>,
    /// K0262: collected Gemini `model` turn parts (`thought`, server-side `toolCall`/`toolResponse`,
    /// `functionCall`, `text`, with `thoughtSignature`) populated before `Item::Done` is sent.
    gemini_parts: Arc<Mutex<Vec<serde_json::Value>>>,
    /// K0206: the send was made shorter to fit the limit.
    pub shortened: bool,
    /// What the send holds (after it was made shorter).
    pub characters: usize,
}

impl Stream {
    /// A send the host answers (`host_chat::start`).
    pub(crate) fn hosted(rx: Receiver<Item>, cancel: Arc<AtomicBool>, abort: super::host_chat::Abort, fitted: (bool, usize)) -> Self {
        Self { rx, cancel, child: Arc::new(Mutex::new(None)), abort: std::cell::RefCell::new(Some(abort)), gemini_parts: Arc::new(Mutex::new(Vec::new())), shortened: fitted.0, characters: fitted.1 }
    }

    /// Take the exact Gemini `model` turn parts recorded for this completed stream (empty for non-Gemini services).
    pub fn take_gemini_parts(&self) -> Vec<serde_json::Value> {
        std::mem::take(&mut *self.gemini_parts.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Stop: the connection is closed (curl is ended, or the host told to stop), and nothing more is given.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(abort) = self.abort.borrow_mut().take() {
            abort();
        }
        if let Some(child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = child.kill();
        }
    }
}

/// What a send needs of a connection (a copy: it runs on another thread).
#[derive(Clone, Debug)]
pub struct Target {
    pub service: Service,
    pub base_url: String,
    pub model: String,
    pub key: String,
    /// The tools the AI may call (none: it only talks).
    pub tools: Vec<ToolDef>,
    /// The lines that tell the AI the tools of the window's screen it was not given with their arguments (they go with the system words; K0194): the window's own, made for the send.
    pub guide: String,
    /// K0195: ask the service for its own web search and page reading (OpenAI, Claude and Gemini; an OpenAI-compatible address and Bedrock are not asked, whatever this says).
    pub web_search: bool,
    /// Bedrock's region (what its signature names).
    pub region: String,
    /// What an OpenAI-compatible connection is told (Responses or Chat Completions, the reasoning effort).
    pub openai: OpenAiOptions,
    /// K0110: the host stands in for the AI (the browser's): nothing else of the target is used.
    pub host: Option<HostTarget>,
}

/// A send through the host.
#[derive(Clone, Debug, Default)]
pub struct HostTarget {
    /// The most characters of one send the host allows (else the user's `app.ai.send-limit`).
    pub max_chars: Option<usize>,
}

/// How a send to an OpenAI-compatible service is made.
#[derive(Clone, Debug, Default)]
pub struct OpenAiOptions {
    /// Responses (`/responses`) rather than Chat Completions.
    pub responses: bool,
    /// Left to the service's answer: a 400 that says the model needs Responses switches to it (once, and it is remembered for the connection).
    pub auto: bool,
    /// The reasoning effort asked for, or empty.
    pub reasoning: String,
    /// The connection, to remember what was learned.
    pub connection_id: Option<String>,
}

/// Why a send cannot start (nothing was sent).
pub fn check_send(target: &Target, messages: &[ChatMsg]) -> Result<(), TestError> {
    if let Some(host) = &target.host {
        return super::host_chat::check_limit_with(host.max_chars, messages, &target.guide);
    }
    if check_base_url(&target.base_url).is_err() {
        return Err(TestError { models: Vec::new(), summary: "shell.ai.error.address", detail: target.base_url.clone() });
    }
    fit_to_limit(messages, &target.guide, send_limit()).map(|_| ())
}

/// Send the conversation and start receiving the answer. The address is checked again here; a refused address or a send over the limit
/// is an `Err` and nothing leaves the computer.
pub fn start(target: &Target, messages: &[ChatMsg]) -> Result<Stream, TestError> {
    check_send(target, messages)?;
    if target.host.is_some() {
        return super::host_ai::start(messages, &target.tools, &target.guide);
    }
    // K0206: a conversation over the limit is sent shorter (the panel's own is not changed).
    let fitted = fit_to_limit(messages, &target.guide, send_limit())?;
    let (shortened, characters) = (fitted.shortened, fitted.characters);
    let messages = &fitted.messages[..];
    let checked = check_base_url(&target.base_url).map_err(|_| TestError { models: Vec::new(), summary: "shell.ai.error.address", detail: target.base_url.clone() })?;
    // Bedrock's request is signed with credentials that may need the network (an SSO login): it is made on the thread that sends it.
    // K0195: the built-in web search is asked of the three services that have one; an OpenAI-compatible address (what it takes is not known) and Bedrock are not asked.
    let web = target.web_search && matches!(target.service, Service::OpenAi | Service::Claude | Service::Gemini);
    let plan = if matches!(target.service, Service::OpenAi | Service::Compat) {
        let mut options = target.openai.clone();
        // OpenAI's `web_search` is a tool of the Responses API: with the search on, the official service is asked there.
        if web && target.service == Service::OpenAi {
            options.responses = true;
        }
        Plan::OpenAi(OpenAiSpec { base: checked.url.clone(), model: target.model.clone(), key: target.key.clone(), messages: messages.to_vec(), tools: target.tools.clone(), options, switched: false, dropped_reasoning: false, guide: target.guide.clone(), web_search: web })
    } else if target.service == Service::Bedrock {
        Plan::Bedrock { base: checked, model: target.model.clone(), region: target.region.clone(), body: bedrock_body(messages, &target.tools, &target.guide) }
    } else {
        Plan::Ready(stream_request(target.service, &checked.url, &target.model, &target.key, messages, &target.tools, &target.guide, web))
    };
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let child = Arc::new(Mutex::new(None));
    let gemini_parts = Arc::new(Mutex::new(Vec::new()));
    let (service, key, flag, shared, parts_slot) = (target.service, target.key.clone(), cancel.clone(), child.clone(), gemini_parts.clone());
    let learn = target.openai.connection_id.clone().map(|id| (id, target.model.clone()));
    let asked = target.model.clone();
    std::thread::spawn(move || run(service, &asked, &key, plan, tx, flag, shared, parts_slot, learn));
    Ok(Stream { rx, cancel, child, abort: std::cell::RefCell::new(None), gemini_parts, shortened, characters })
}

/// What the thread sends.
enum Plan {
    Ready(Request),
    /// An OpenAI-compatible send: the request is made from this each time (it is made again when the service's answer says what to change).
    OpenAi(OpenAiSpec),
    Bedrock { base: super::connection::CheckedUrl, model: String, region: String, body: String },
}

/// An OpenAI-compatible send.
#[derive(Clone)]
struct OpenAiSpec {
    base: String,
    model: String,
    key: String,
    messages: Vec<ChatMsg>,
    tools: Vec<ToolDef>,
    options: OpenAiOptions,
    /// What has been changed after an answer (each is done once).
    switched: bool,
    dropped_reasoning: bool,
    /// The guide to the screen's tools that goes with the system words.
    guide: String,
    /// Ask for OpenAI's `web_search` (a tool of the Responses API).
    web_search: bool,
}

/// The request of an OpenAI-compatible send: Chat Completions (`reasoning_effort`) or Responses (`instructions`, `input`, `reasoning.effort`).
fn openai_request(spec: &OpenAiSpec) -> Request {
    use serde_json::{Value, json};
    let effort = spec.options.reasoning.trim();
    let (url, body) = if spec.options.responses {
        let mut input: Vec<Value> = Vec::new();
        for m in &spec.messages {
            match m.role {
                Role::User => input.push(json!({"role": "user", "content": m.text})),
                Role::Assistant => {
                    if !m.text.is_empty() {
                        input.push(json!({"role": "assistant", "content": m.text}));
                    }
                    for c in &m.calls {
                        input.push(json!({"type": "function_call", "call_id": c.id, "name": c.name, "arguments": c.args}));
                    }
                }
                Role::Tool => input.push(json!({"type": "function_call_output", "call_id": m.call_id, "output": m.text})),
            }
        }
        // `store: false` and `strict: false` as the fork's request (cceedef2): nothing is kept at OpenAI, and the tools' schemas are not held to strict mode (which refuses a schema without `additionalProperties: false` and every property required).
        let mut body = json!({"model": spec.model, "stream": true, "store": false, "instructions": system_prompt(&spec.guide), "input": input});
        let capped = cap_openai_tools(&spec.tools, spec.web_search);
        let mut all: Vec<Value> = capped.iter().map(|t| json!({"type": "function", "name": t.name, "description": t.description, "parameters": t.parameters, "strict": false})).collect();
        if spec.web_search {
            all.push(json!({"type": "web_search"}));
        }
        if !all.is_empty() {
            body["tools"] = Value::Array(all);
        }
        if !effort.is_empty() {
            body["reasoning"] = json!({"effort": effort});
        }
        (format!("{}/responses", spec.base), body.to_string())
    } else {
        let mut all = vec![json!({"role": "system", "content": system_prompt(&spec.guide)})];
        for m in &spec.messages {
            all.push(match m.role {
                Role::User => json!({"role": "user", "content": m.text}),
                Role::Assistant if m.calls.is_empty() => json!({"role": "assistant", "content": m.text}),
                Role::Assistant => json!({
                    "role": "assistant",
                    "content": if m.text.is_empty() { Value::Null } else { json!(m.text) },
                    "tool_calls": m.calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args}})).collect::<Vec<_>>()
                }),
                Role::Tool => json!({"role": "tool", "tool_call_id": m.call_id, "content": m.text}),
            });
        }
        let mut body = json!({"model": spec.model, "stream": true, "messages": all});
        let capped = cap_openai_tools(&spec.tools, false);
        if !capped.is_empty() {
            body["tools"] = capped.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.parameters}})).collect();
        }
        if !effort.is_empty() {
            body["reasoning_effort"] = json!(effort);
        }
        (format!("{}/chat/completions", spec.base), body.to_string())
    };
    Request { method: "POST", url, headers: auth_headers(Service::OpenAi, &spec.key), body: Some(body), max_seconds: ANSWER_SECONDS, stream: true }
}

/// An error answer that the request can be changed for: the service says the model needs Responses (when left to itself), or does not take the reasoning effort.
/// Each change is made once; the changed send is `Some`.
fn retry_for(spec: &OpenAiSpec, status: u32, body: &str) -> Option<OpenAiSpec> {
    if status != 400 && status != 404 {
        return None;
    }
    let lower = body.to_ascii_lowercase();
    let mut next = spec.clone();
    if spec.options.auto && !spec.options.responses && !spec.switched && (lower.contains("v1/responses") || lower.contains("responses api") || lower.contains("/responses")) {
        next.options.responses = true;
        next.switched = true;
        if let Some(id) = &spec.options.connection_id {
            super::connection::remember_responses(id);
        }
        return Some(next);
    }
    if !spec.options.reasoning.trim().is_empty() && !spec.dropped_reasoning && lower.contains("reasoning") {
        next.options.reasoning = String::new();
        next.dropped_reasoning = true;
        return Some(next);
    }
    None
}

/// What the events of OpenAI's Responses say.
pub fn parse_responses_event(data: &str) -> Vec<Piece> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else { return Vec::new() };
    let index = value.get("output_index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
    match value.get("type").and_then(|t| t.as_str()) {
        Some("response.output_text.delta") => value.get("delta").and_then(|d| d.as_str()).filter(|d| !d.is_empty()).map(|d| vec![Piece::Text(d.to_string())]).unwrap_or_default(),
        Some("response.output_item.added") if value.pointer("/item/type").and_then(|t| t.as_str()) == Some("function_call") => vec![Piece::Call {
            index,
            id: value.pointer("/item/call_id").and_then(|t| t.as_str()).map(str::to_string),
            name: value.pointer("/item/name").and_then(|t| t.as_str()).map(str::to_string),
            args: String::new(),
            thought_signature: None,
        }],
        Some("response.function_call_arguments.delta") => vec![Piece::Call { index, id: None, name: None, args: value.get("delta").and_then(|d| d.as_str()).unwrap_or("").to_string(), thought_signature: None }],
        Some("response.completed") | Some("response.incomplete") => vec![Piece::Done],
        Some("response.failed") => vec![Piece::Failed(value.pointer("/response/error/message").and_then(|m| m.as_str()).unwrap_or("the response failed").to_string())],
        Some("error") => vec![Piece::Failed(value.get("message").and_then(|m| m.as_str()).or_else(|| value.pointer("/error/message").and_then(|m| m.as_str())).unwrap_or("error").to_string())],
        _ => Vec::new(),
    }
}

/// The body of Bedrock's `converse-stream`: the system words, the turns (a tool's call and result in Bedrock's shape), the tools.
fn bedrock_body(messages: &[ChatMsg], tools: &[ToolDef], guide: &str) -> String {
    use serde_json::{Value, json};
    let mut turns: Vec<Value> = Vec::new();
    for m in messages {
        match m.role {
            Role::User => turns.push(json!({"role": "user", "content": [{"text": m.text}]})),
            Role::Assistant => {
                let mut blocks: Vec<Value> = Vec::new();
                if !m.text.is_empty() {
                    blocks.push(json!({"text": m.text}));
                }
                for c in &m.calls {
                    blocks.push(json!({"toolUse": {"toolUseId": c.id, "name": c.name, "input": args_value(c)}}));
                }
                turns.push(json!({"role": "assistant", "content": blocks}));
            }
            Role::Tool => {
                let block = json!({"toolResult": {"toolUseId": m.call_id, "content": [{"text": m.text}]}});
                match turns.last_mut() {
                    Some(last) if last["role"] == "user" && last["content"][0].get("toolResult").is_some() => last["content"].as_array_mut().map(|a| a.push(block)).unwrap_or(()),
                    _ => turns.push(json!({"role": "user", "content": [block]})),
                }
            }
        }
    }
    let mut body = json!({"system": [{"text": system_prompt(guide)}], "messages": turns});
    if !tools.is_empty() {
        body["toolConfig"] = json!({"tools": tools.iter().map(|t| json!({"toolSpec": {"name": t.name, "description": t.description, "inputSchema": {"json": t.parameters}}})).collect::<Vec<_>>()});
    }
    body.to_string()
}

/// Wire JSON body produced by [`stream_request`] for a provider (used by MCP/AI wire parity contract tests, K0263).
pub fn wire_stream_request_body(service: Service, messages: &[ChatMsg], tools: &[ToolDef], guide: &str, web_search: bool) -> String {
    stream_request(service, "http://127.0.0.1:9", "m", "k", messages, tools, guide, web_search).body.unwrap_or_default()
}

/// Wire JSON body produced by [`openai_request`] in Responses API mode (K0263).
pub fn wire_openai_responses_body(messages: &[ChatMsg], tools: &[ToolDef], guide: &str, web_search: bool) -> String {
    let spec = OpenAiSpec {
        base: "http://127.0.0.1:9".into(),
        model: "m".into(),
        key: "k".into(),
        messages: messages.to_vec(),
        tools: tools.to_vec(),
        guide: guide.to_string(),
        web_search,
        options: OpenAiOptions { responses: true, auto: false, reasoning: String::new(), connection_id: None },
        switched: false,
        dropped_reasoning: false,
    };
    openai_request(&spec).body.unwrap_or_default()
}

/// Wire JSON body produced by [`bedrock_body`] (K0263).
pub fn wire_bedrock_request_body(messages: &[ChatMsg], tools: &[ToolDef], guide: &str) -> String {
    bedrock_body(messages, tools, guide)
}

/// Extract a valid opaque `thoughtSignature` (camelCase preferred, `thought_signature` fallback) from a Gemini part.
/// Malformed values (empty string, null, numbers, objects, arrays, or oversized strings) are safely ignored (`None`).
fn extract_thought_signature(part: &serde_json::Value) -> Option<String> {
    let raw = part.get("thoughtSignature").or_else(|| part.get("thought_signature"))?;
    let s = raw.as_str()?;
    (!s.is_empty() && s.len() <= MAX_THOUGHT_SIGNATURE_BYTES).then(|| s.to_string())
}

/// Normalize one Gemini response part for multi-turn replay:
/// - accepts `thoughtSignature` or `thought_signature`, normalizing to a single `"thoughtSignature"` key (never duplicate keys),
/// - strips empty/malformed signature keys without panicking,
/// - returns `None` for non-object or empty no-op text parts without a signature.
fn normalize_gemini_part(part: &serde_json::Value) -> Option<serde_json::Value> {
    let obj = part.as_object()?;
    let sig = extract_thought_signature(part);
    let mut out = obj.clone();
    out.remove("thoughtSignature");
    out.remove("thought_signature");
    if let Some(s) = sig {
        out.insert("thoughtSignature".into(), serde_json::Value::String(s));
    }
    let has_sig = out.contains_key("thoughtSignature");
    let is_plain_text = out.contains_key("text")
        && out.get("thought").and_then(serde_json::Value::as_bool) != Some(true)
        && out.get("functionCall").is_none()
        && out.get("toolCall").is_none()
        && out.get("toolResponse").is_none()
        && out.get("executableCode").is_none()
        && out.get("codeExecutionResult").is_none();
    if is_plain_text && !has_sig && out.get("text").and_then(serde_json::Value::as_str).is_some_and(str::is_empty) {
        return None;
    }
    (!out.is_empty()).then_some(serde_json::Value::Object(out))
}

fn is_mergeable_gemini_text_part(part: &serde_json::Value) -> Option<bool> {
    let obj = part.as_object()?;
    if obj.get("text").and_then(serde_json::Value::as_str).is_none() {
        return None;
    }
    for (k, _) in obj {
        if !matches!(k.as_str(), "text" | "thought" | "thoughtSignature") {
            return None;
        }
    }
    Some(obj.get("thought").and_then(serde_json::Value::as_bool) == Some(true))
}

/// Collects a complete Gemini `model` turn (`parts`) across streaming SSE chunks (K0262 R1–R4),
/// preserving thought parts, server-side `toolCall`/`toolResponse`, `executableCode`/`codeExecutionResult`,
/// client `functionCall` parts, and each part's `thoughtSignature` in exact order.
#[derive(Default)]
struct GeminiTurn {
    parts: Vec<serde_json::Value>,
}

impl GeminiTurn {
    fn feed_value(&mut self, value: &serde_json::Value) {
        let Some(parts) = value.pointer("/candidates/0/content/parts").and_then(serde_json::Value::as_array) else {
            return;
        };
        for raw in parts {
            if self.parts.len() >= MAX_GEMINI_PARTS {
                break;
            }
            let Some(norm) = normalize_gemini_part(raw) else { continue };
            // Merge adjacent streaming text/thought deltas when the previous part has no signature yet
            // (Gemini attaches `thoughtSignature` on the final chunk of a streamed thought/text part).
            if let Some(is_thought) = is_mergeable_gemini_text_part(&norm)
                && let Some(prev) = self.parts.last_mut()
                && is_mergeable_gemini_text_part(prev) == Some(is_thought)
                && prev.get("thoughtSignature").is_none()
            {
                let mut combined = prev.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                combined.push_str(norm.get("text").and_then(serde_json::Value::as_str).unwrap_or(""));
                prev["text"] = serde_json::Value::String(combined);
                if let Some(sig) = norm.get("thoughtSignature").cloned() {
                    prev["thoughtSignature"] = sig;
                }
                continue;
            }
            self.parts.push(norm);
        }
    }

    fn into_parts(self) -> Vec<serde_json::Value> {
        self.parts
    }
}

/// Build the `parts` array of a Gemini `model` turn from a `ChatMsg` (K0262 R1–R5).
/// When `m.gemini_parts` was recorded from SSE, replay it verbatim (preserving thought, server-side tool parts,
/// `functionCall` order, `id`, and `thoughtSignature`), applying `fit_to_limit` truncation only to plain unsigned
/// text parts if `m.text` was shortened. Otherwise synthesize from `m.text` + `m.calls`.
fn gemini_model_parts(m: &ChatMsg) -> Vec<serde_json::Value> {
    use serde_json::{Value, json};
    if !m.gemini_parts.is_empty() {
        let recorded_plain: String = m
            .gemini_parts
            .iter()
            .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect();
        if m.text == recorded_plain || !m.text.ends_with(CUT_MARK) {
            return m.gemini_parts.clone();
        }
        // `fit_to_limit` shortened this turn's visible text: preserve every signed/thought/tool/functionCall part
        // intact and replace only plain unsigned non-thought text parts with the shortened `m.text`.
        let mut out = Vec::with_capacity(m.gemini_parts.len()); // limit-ok: bounded by MAX_GEMINI_PARTS
        let mut replaced_plain = false;
        for part in &m.gemini_parts {
            let plain_unsigned = is_mergeable_gemini_text_part(part) == Some(false) && part.get("thoughtSignature").is_none();
            if plain_unsigned {
                if !replaced_plain && !m.text.is_empty() {
                    out.push(json!({"text": m.text}));
                    replaced_plain = true;
                }
            } else {
                out.push(part.clone());
            }
        }
        return out;
    }
    let mut parts: Vec<Value> = Vec::new();
    if !m.text.is_empty() {
        parts.push(json!({"text": m.text}));
    }
    for c in &m.calls {
        let mut fc = json!({"name": c.name, "args": args_value(c)});
        if c.id_from_service && !c.id.is_empty() {
            fc["id"] = json!(c.id);
        }
        let mut part = json!({"functionCall": fc});
        if let Some(sig) = c.thought_signature.as_deref().filter(|s| !s.is_empty() && s.len() <= MAX_THOUGHT_SIGNATURE_BYTES) {
            part["thoughtSignature"] = json!(sig);
        }
        parts.push(part);
    }
    parts
}

/// Claude's answer as blocks (K0195): what it said, its own searches (`server_tool_use` and their results) and the calls of ibisOffice's tools, so that an answer that ends with `pause_turn` can be
/// given back to the service as the assistant's turn and go on.
#[derive(Default)]
struct ClaudeTurn {
    /// The index of the block, the block and (for a tool's input) the JSON that came in pieces.
    blocks: Vec<(usize, serde_json::Value, String)>,
    paused: bool,
}

impl ClaudeTurn {
    fn feed(&mut self, data: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else { return };
        let index = v.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
        match v.get("type").and_then(|t| t.as_str()) {
            Some("content_block_start") => {
                if let Some(block) = v.get("content_block") {
                    self.blocks.push((index, block.clone(), String::new()));
                }
            }
            Some("content_block_delta") => {
                let Some((_, block, partial)) = self.blocks.iter_mut().rev().find(|(i, _, _)| *i == index) else { return };
                if let Some(text) = v.pointer("/delta/text").and_then(|t| t.as_str()) {
                    let now = block.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string() + text;
                    block["text"] = serde_json::Value::String(now);
                }
                if let Some(json) = v.pointer("/delta/partial_json").and_then(|t| t.as_str()) {
                    partial.push_str(json);
                }
            }
            Some("message_delta") => self.paused = v.pointer("/delta/stop_reason").and_then(|r| r.as_str()) == Some("pause_turn"),
            _ => {}
        }
    }

    /// The blocks, whole: a tool's input is the JSON that came; a text block with no words is left out.
    fn content(&self) -> Vec<serde_json::Value> {
        self.blocks
            .iter()
            .filter_map(|(_, block, partial)| {
                let mut block = block.clone();
                if !partial.is_empty() {
                    block["input"] = serde_json::from_str(partial).unwrap_or_else(|_| serde_json::json!({}));
                }
                (block.get("type").and_then(|t| t.as_str()) != Some("text") || block.get("text").and_then(|t| t.as_str()).is_some_and(|t| !t.is_empty())).then_some(block)
            })
            .collect()
    }
}

/// The request again with the assistant's turn so far at the end of its messages (the service asked for it with `pause_turn`).
fn continued(request: &Request, content: Vec<serde_json::Value>) -> Request {
    let mut next = request.clone();
    if let Some(mut body) = request.body.as_deref().and_then(|b| serde_json::from_str::<serde_json::Value>(b).ok()) {
        if let Some(messages) = body.get_mut("messages").and_then(|m| m.as_array_mut()) {
            messages.push(serde_json::json!({"role": "assistant", "content": content}));
        }
        next.body = Some(body.to_string());
    }
    next
}

/// How many times a paused answer is asked to go on.
const MAX_PAUSES: usize = 5;

/// What one request came to.
enum Attempt {
    /// Claude stopped a long search with `pause_turn`: the request to make next (the answer is not over).
    Paused(Request),
    /// The answer was given to the screen (or the send was stopped, or failed in a way that was told).
    Done,
    /// The answer came (a 2xx and the answer was given to the screen): the model asked is known to work.
    Answered,
    /// The service refused it with this status and body, before any of the answer: the caller may change the request.
    Http { status: u32, body: String },
}

/// `learn`: the connection and the model, to remember that the service refused the model (Gemini's Interactions API only).
#[allow(clippy::too_many_arguments)]
fn run(service: Service, model: &str, key: &str, plan: Plan, tx: Sender<Item>, cancel: Arc<AtomicBool>, shared: Arc<Mutex<Option<std::process::Child>>>, gemini_parts: Arc<Mutex<Vec<serde_json::Value>>>, learn: Option<(String, String)>) {
    let mut plan = plan;
    let mut busy = 0;
    let mut pauses = 0;
    for _ in 0..3 + super::client::BUSY_RETRIES + MAX_PAUSES {
        let responses = matches!(&plan, Plan::OpenAi(spec) if spec.options.responses);
        match run_once(service, model, key, &plan, responses, &tx, &cancel, &shared, &gemini_parts) {
            Attempt::Done => return,
            Attempt::Paused(next) => {
                pauses += 1;
                if pauses > MAX_PAUSES {
                    let _ = tx.send(Item::Done(Vec::new()));
                    return;
                }
                plan = Plan::Ready(next);
                continue;
            }
            Attempt::Answered => {
                // K0138 M2: the model that answered is the one the connection is used with next (a start again does not move it: `model_to_ask` looks at it first).
                if let Some((id, asked)) = &learn {
                    if !asked.is_empty() && super::connection::last_model(id) != *asked {
                        super::connection::set_last_model(id, asked);
                    }
                }
                return;
            }
            Attempt::Http { status, body } => {
                // The service is busy (503): the same send again after a short wait, a few times; the wait ends at once when the send is stopped.
                if let Some(wait) = super::client::busy_wait(status, busy) {
                    busy += 1;
                    let mut left = wait;
                    while !left.is_zero() && !cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        let step = left.min(std::time::Duration::from_millis(50));
                        std::thread::sleep(step);
                        left -= step;
                    }
                    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    continue;
                }
                if let Plan::OpenAi(spec) = &plan {
                    if let Some(next) = retry_for(spec, status, &body) {
                        plan = Plan::OpenAi(next);
                        continue;
                    }
                }
                if service == Service::Gemini && status == 400 && super::client::is_interactions_only(&body) {
                    if let Some((id, model)) = &learn {
                        super::connection::remember_unusable(id, model);
                    }
                    let _ = tx.send(Item::Error(TestError { models: Vec::new(), summary: "shell.ai.error.model-unusable", detail: String::new() }));
                    return;
                }
                let _ = tx.send(Item::Error(http_failure_for(status, &body, key, model)));
                return;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_once(service: Service, model: &str, key: &str, plan: &Plan, responses: bool, tx: &Sender<Item>, cancel: &Arc<AtomicBool>, shared: &Arc<Mutex<Option<std::process::Child>>>, gemini_parts: &Arc<Mutex<Vec<serde_json::Value>>>) -> Attempt {
    let request = match plan {
        Plan::Ready(request) => request.clone(),
        Plan::OpenAi(spec) => openai_request(spec),
        Plan::Bedrock { base, model, region, body } => {
            use super::aws::{self, CredentialsError, SystemSource};
            let region = aws::region_or_default(region, &SystemSource);
            match aws::bedrock_request(base, model, "converse-stream", &region, body.clone(), true, crate::clock::unix_millis() / 1000, &SystemSource) {
                Ok(request) => request,
                Err(error) => {
                    let (summary, detail) = match error {
                        CredentialsError::NotFound(profile) => ("shell.ai.error.aws-credentials", profile),
                        CredentialsError::SsoLoginNeeded(profile) => ("shell.ai.error.aws-sso-login", profile),
                        CredentialsError::Network(why) => ("shell.ai.error.network", why),
                    };
                    let _ = tx.send(Item::Error(TestError { models: Vec::new(), summary, detail }));
                    return Attempt::Done;
                }
            }
        }
    };
    refuse_remote_in_tests(&request);
    let mut child = match curl_command().spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = tx.send(Item::Error(TestError { models: Vec::new(), summary: "shell.ai.error.network", detail: format!("curl: {error}") }));
            return Attempt::Done;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(curl_config(&request).as_bytes());
    }
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    *shared.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    let mut parser = SseParser::default();
    let mut raw: Vec<u8> = Vec::new();
    let mut finished = false;
    let mut chunk = [0u8; 4096];
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut gemini_calls = 0usize;
    let mut emitted = false;
    let mut stream_failed = false;
    let mut turn = ClaudeTurn::default();
    let mut gemini_turn = GeminiTurn::default();
    let mut usage = super::usage_log::UsageSnapshot::default();
    let mut handle = |pieces: Vec<Piece>, finished: &mut bool| {
        for piece in pieces {
            match piece {
                Piece::Text(text) => {
                    emitted = true;
                    let _ = tx.send(Item::Text(text));
                }
                Piece::Call { index, id, name, args, thought_signature } => {
                    emitted = true;
                    // Gemini gives whole calls, each event numbering its own: they are numbered here, one after another.
                    let index = if service == Service::Gemini {
                        gemini_calls += 1;
                        gemini_calls - 1
                    } else {
                        index
                    };
                    while calls.len() <= index {
                        calls.push(ToolCall::new(String::new(), String::new(), String::new()));
                    }
                    let call = &mut calls[index];
                    if let Some(id) = id {
                        call.id = id;
                        call.id_from_service = !call.id.is_empty();
                    }
                    if let Some(name) = name {
                        call.name = name;
                    }
                    if let Some(sig) = thought_signature {
                        call.thought_signature = Some(sig);
                    }
                    call.args.push_str(&args);
                }
                Piece::Done => *finished = true,
                Piece::Failed(message) => {
                    stream_failed = true;
                    let _ = tx.send(Item::Error(TestError { models: Vec::new(), summary: "shell.ai.error.service", detail: super::client::redact(&message, key) }));
                    *finished = true;
                }
            }
        }
    };
    let mut frames: Vec<u8> = Vec::new();
    if let Some(out) = stdout.as_mut() {
        loop {
            match out.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if raw.len() < 65_536 {
                        raw.extend_from_slice(&chunk[..n]);
                    }
                    if service == Service::Bedrock {
                        frames.extend_from_slice(&chunk[..n]);
                        let pieces: Vec<Piece> = super::aws::take_frames(&mut frames).iter().flat_map(super::aws::converse_pieces).collect();
                        handle(pieces, &mut finished);
                    } else {
                        let datas = parser.feed(&chunk[..n]);
                        for d in &datas {
                            if service == Service::Claude {
                                turn.feed(d);
                            }
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(d) {
                                if service == Service::Gemini {
                                    gemini_turn.feed_value(&val);
                                }
                                usage.feed_event(service, &val);
                            }
                        }
                        let pieces: Vec<Piece> = datas.into_iter().flat_map(|data| if responses { parse_responses_event(&data) } else { parse_event(service, &data) }).collect();
                        handle(pieces, &mut finished);
                    }
                }
            }
        }
    }
    let rest_datas = parser.finish();
    for d in &rest_datas {
        if service == Service::Claude {
            turn.feed(d);
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(d) {
            if service == Service::Gemini {
                gemini_turn.feed_value(&val);
            }
            usage.feed_event(service, &val);
        }
    }
    let rest: Vec<Piece> = rest_datas.into_iter().flat_map(|data| if responses { parse_responses_event(&data) } else { parse_event(service, &data) }).collect();
    handle(rest, &mut finished);
    let mut status_text = String::new();
    if let Some(err) = stderr.as_mut() {
        let _ = err.read_to_string(&mut status_text);
    }
    let code = shared.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(|mut c| c.wait().ok()).and_then(|s| s.code());
    if cancel.load(Ordering::SeqCst) {
        super::usage_log::record(service, model, 0, "cancelled", &usage);
        return Attempt::Done;
    }
    let status = status_text.lines().rev().find_map(|l| l.trim().parse::<u32>().ok()).unwrap_or(0);
    if status == 0 {
        super::usage_log::record(service, model, 0, "curl_error", &usage);
        let _ = tx.send(Item::Error(curl_failure(code, &status_text)));
    } else if !(200..300).contains(&status) {
        super::usage_log::record(service, model, status, "http_error", &usage);
        let body = String::from_utf8_lossy(&raw).into_owned();
        if !emitted {
            return Attempt::Http { status, body };
        }
        let _ = tx.send(Item::Error(http_failure_for(status, &body, key, model)));
    } else if stream_failed {
        super::usage_log::record(service, model, status, "stream_error", &usage);
    } else if turn.paused {
        super::usage_log::record(service, model, status, "paused", &usage);
        // The service stopped a long search: the answer goes on in another request (its turn so far goes back).
        return Attempt::Paused(continued(&request, turn.content()));
    } else {
        super::usage_log::record(service, model, status, "ok", &usage);
        for (n, call) in calls.iter_mut().enumerate() {
            if call.id.is_empty() {
                call.id = format!("call_{n}");
                call.id_from_service = false;
            }
        }
        calls.retain(|c| !c.name.is_empty());
        if service == Service::Gemini {
            *gemini_parts.lock().unwrap_or_else(|e| e.into_inner()) = gemini_turn.into_parts();
        }
        let _ = tx.send(Item::Done(calls));
        return Attempt::Answered;
    }
    Attempt::Done
}

/// The failure of an answer of the service, naming the model that was asked first (the same words as the test connection's: `client::naming_model`).
fn http_failure_for(status: u32, body: &str, key: &str, model: &str) -> TestError {
    super::client::naming_model(model, http_failure(&super::client::Answer { status, body: body.to_string() }, key))
}

#[cfg(test)]
mod tests {
    /// K0194: a past ask's exploration is cut to names; other results stay.
    #[test]
    fn exploration_is_cut_to_names_when_the_next_ask_begins() {
        let _env = crate::test_env::settings_folder();
        let call = |name: &str| ToolCall::new("c", name, "{}");
        let big = serde_json::json!({ "category": "xlsx-objects", "tools": [{ "name": "xlsx_insert_chart", "description": "x".repeat(500), "inputSchema": { "type": "object" } }] }).to_string();
        let mut messages = vec![ChatMsg::user("q"), ChatMsg::tool_result(&call("app_list_category_tools"), big), ChatMsg::tool_result(&call("xlsx_get_cells"), "cells {}")];
        shrink_exploration(&mut messages);
        assert_eq!(messages[1].text, r#"{"category":"xlsx-objects","tools":["xlsx_insert_chart"]}"#);
        assert_eq!(messages[2].text, "cells {}");
        assert_eq!(messages[0].text, "q");
    }

    use std::sync::Arc;
    use std::time::Duration;

    use super::super::client::fake::{FakeAi, Recorded, Script};
    use super::super::connection::{self, Service};
    use super::*;

    fn target(service: Service, url: &str) -> Target {
        Target { service, base_url: url.to_string(), model: "m".into(), key: "sk-test-STREAM".into(), tools: Vec::new(), guide: String::new(), web_search: false, region: String::new(), openai: Default::default(), host: None }
    }

    fn collect(stream: &Stream) -> (String, Option<TestError>, bool) {
        let (mut text, mut error, mut done) = (String::new(), None, false);
        while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
            match item {
                Item::Text(t) => text.push_str(&t),
                Item::Done(_) => {
                    done = true;
                    break;
                }
                Item::Error(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        (text, error, done)
    }

    fn sse(chunks: &[&str]) -> String {
        chunks.iter().map(|c| format!("data: {c}\n\n")).collect::<String>() + "data: [DONE]\n\n"
    }

    /// D4: events come out whole whatever the chunks are: lines, a character of UTF-8, CRLF, comments and empty lines in the middle.
    #[test]
    fn ai229_sse_parser_edge_cases() {
        let _env = crate::test_env::settings_folder();
        let text = ": comment\r\nevent: x\r\ndata: {\"a\":\"日本語\"}\r\n\r\n\r\n:ping\n\ndata: one\ndata: two\n\ndata: [DONE]\n\n";
        for size in [1usize, 2, 3, 5, 7, 64] {
            let mut parser = SseParser::default();
            let mut events = Vec::new();
            for chunk in text.as_bytes().chunks(size) {
                events.extend(parser.feed(chunk));
            }
            events.extend(parser.finish());
            assert_eq!(events, ["{\"a\":\"日本語\"}", "one\ntwo", "[DONE]"], "chunks of {size} bytes");
        }
        // An event with no empty line at the end of the stream still counts.
        let mut parser = SseParser::default();
        assert!(parser.feed(b"data: last").is_empty());
        assert_eq!(parser.finish(), ["last"]);
        // A very long line (1 MB) is fine.
        let long = "x".repeat(1_000_000);
        let mut parser = SseParser::default();
        let events = parser.feed(format!("data: {long}\n\n").as_bytes());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].len(), 1_000_000);
    }

    #[test]
    fn each_service_event_is_read() {
        let _env = crate::test_env::settings_folder();
        let text = |s: &str| vec![Piece::Text(s.to_string())];
        assert_eq!(parse_event(Service::OpenAi, r#"{"choices":[{"delta":{"content":"こん"}}]}"#), text("こん"));
        assert!(parse_event(Service::OpenAi, r#"{"choices":[{"delta":{"role":"assistant"}}]}"#).is_empty());
        assert_eq!(parse_event(Service::OpenAi, "[DONE]"), vec![Piece::Done]);
        assert!(parse_event(Service::OpenAi, "not json").is_empty());
        assert_eq!(parse_event(Service::OpenAi, r#"{"error":{"message":"overloaded"}}"#), vec![Piece::Failed("overloaded".into())]);
        assert_eq!(parse_event(Service::Claude, r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}"#), text("Hi"));
        assert_eq!(parse_event(Service::Claude, r#"{"type":"message_stop"}"#), vec![Piece::Done]);
        assert!(parse_event(Service::Claude, r#"{"type":"ping"}"#).is_empty());
        assert_eq!(parse_event(Service::Gemini, r#"{"candidates":[{"content":{"parts":[{"text":"A"},{"text":"B"}]}}]}"#), text("AB"));
        // Tool calls, each service's way: OpenAI in fragments, Claude as a block with its input in fragments, Gemini whole.
        assert_eq!(
            parse_event(Service::OpenAi, r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"xlsx_get_cells","arguments":"{\"sh"}}]}}]}"#),
            vec![Piece::Call { index: 0, id: Some("c1".into()), name: Some("xlsx_get_cells".into()), args: "{\"sh".into(), thought_signature: None }]
        );
        assert_eq!(
            parse_event(Service::Claude, r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"tu1","name":"xlsx_get_cells"}}"#),
            vec![Piece::Call { index: 1, id: Some("tu1".into()), name: Some("xlsx_get_cells".into()), args: String::new(), thought_signature: None }]
        );
        assert_eq!(
            parse_event(Service::Claude, r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"a\":1}"}}"#),
            vec![Piece::Call { index: 1, id: None, name: None, args: "{\"a\":1}".into(), thought_signature: None }]
        );
        assert_eq!(
            parse_event(Service::Gemini, r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"xlsx_get_cells","args":{"sheet":"S"}}}]}}]}"#),
            vec![Piece::Call { index: 0, id: None, name: Some("xlsx_get_cells".into()), args: r#"{"sheet":"S"}"#.into(), thought_signature: None }]
        );
    }

    /// D1: the request is `POST <base>/chat/completions` with `stream: true`, the model and the messages; the text comes a piece at a time.
    #[test]
    fn ai229_openai_compat_stream_to_localhost() {
        let _env = crate::test_env::settings_folder();
        let script: Script = Arc::new(|_: &Recorded| (200, sse(&[r#"{"choices":[{"delta":{"content":"こん"}}]}"#, r#"{"choices":[{"delta":{"content":"にちは"}}]}"#]), vec![]));
        let fake = FakeAi::start(script);
        let stream = start(&target(Service::Compat, &format!("{}/v1", fake.url())), &[ChatMsg::user("こんにちは")]).expect("starts");
        let (text, error, done) = collect(&stream);
        assert!(error.is_none() && done, "{error:?}");
        assert_eq!(text, "こんにちは");
        let request = &fake.all()[0];
        assert_eq!((request.method.as_str(), request.path.as_str()), ("POST", "/v1/chat/completions"));
        let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
        assert_eq!(body["stream"], true);
        assert_eq!(body["model"], "m");
        assert_eq!(body["messages"].as_array().unwrap().len(), 2, "the system words and the user's");
        assert_eq!(body["messages"][1]["content"], "こんにちは");
        // The key is in the header and nowhere else.
        assert!(request.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer sk-test-STREAM"));
        assert!(!request.body.contains("sk-test-STREAM"));
    }

    /// S1: what is sent is the system words and the conversation: no file name, no path, nothing of a document.
    #[test]
    fn ai229_nothing_sent_but_instruction() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, sse(&[]), vec![])));
        let stream = start(&target(Service::Compat, &format!("{}/v1", fake.url())), &[ChatMsg::user("hello"), ChatMsg::assistant("hi"), ChatMsg::user("again")]).unwrap();
        collect(&stream);
        let body = &fake.all()[0].body;
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let contents: Vec<&str> = value["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap()).collect();
        assert_eq!(contents, [SYSTEM_PROMPT, "hello", "hi", "again"]);
    }

    /// The Claude and Gemini ways of talking (D5, D6, the text part): the request and the stream.
    #[test]
    fn claude_and_gemini_requests_and_streams() {
        let _env = crate::test_env::settings_folder();
        let calls = Arc::new(Mutex::new(Vec::new()));
        for (service, path_part, answer) in [
            (Service::Claude, "/v1/messages", "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\n\ndata: {\"type\":\"message_stop\"}\n\n".to_string()),
            (Service::Gemini, "streamGenerateContent", "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hi\"}]}}]}\n\n".to_string()),
        ] {
            let fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, answer.clone(), vec![])));
            // The fake is plain http on this computer, which a Claude or Gemini address is not: the request is made for the address given.
            let request = stream_request(service, &fake.url(), "m", "k-1", &[ChatMsg::user("x")], &[], "", false);
            assert!(request.url.contains(path_part), "{}", request.url);
            assert!(!request.url.contains("k-1"), "the key is never in the address");
            calls.lock().unwrap().push(request.url.clone());
        }
        assert_eq!(calls.lock().unwrap().len(), 2);
    }

    /// D9: the errors are told; nothing hangs.
    #[test]
    fn ai229_error_card_statuses() {
        let _env = crate::test_env::settings_folder();
        for (status, summary) in [(401, "shell.ai.error.key"), (429, "shell.ai.error.rate-limit"), (500, "shell.ai.error.server")] {
            let fake = FakeAi::start(Arc::new(move |_: &Recorded| (status, r#"{"error":{"message":"Incorrect key sk-test-STREAM","code":"x"}}"#.to_string(), vec![])));
            let stream = start(&target(Service::Compat, &format!("{}/v1", fake.url())), &[ChatMsg::user("x")]).unwrap();
            let (_, error, done) = collect(&stream);
            let error = error.unwrap_or_else(|| panic!("{status}: no error"));
            assert!(!done);
            assert_eq!(error.summary, summary);
            assert!(!error.detail.contains("sk-test-STREAM"));
        }
        // An error the service sends inside the stream.
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, "data: {\"error\":{\"message\":\"overloaded\"}}\n\n".to_string(), vec![])));
        let stream = start(&target(Service::Compat, &format!("{}/v1", fake.url())), &[ChatMsg::user("x")]).unwrap();
        let (_, error, _) = collect(&stream);
        assert_eq!(error.unwrap().detail, "overloaded");
        // A closed port.
        let closed = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().port() };
        let stream = start(&target(Service::Compat, &format!("http://127.0.0.1:{closed}/v1")), &[ChatMsg::user("x")]).unwrap();
        assert_eq!(collect(&stream).1.unwrap().summary, "shell.ai.error.unreachable");
    }

    /// D7: stopping closes the connection (the fake sees it closed), what came is kept by the caller, and nothing more is given.
    #[test]
    fn ai229_stop_cancels_request() {
        let _env = crate::test_env::settings_folder();
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let mut seen = Vec::new();
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") || !String::from_utf8_lossy(&seen).contains("stream") {
                let n = stream.read(&mut buffer).unwrap_or(0);
                if n == 0 { break; }
                seen.extend_from_slice(&buffer[..n]);
            }
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n");
            let _ = stream.flush();
            // Keep going slowly until the other side hangs up.
            for _ in 0..100 {
                std::thread::sleep(Duration::from_millis(100));
                if stream.write_all(b": keep-alive\n\n").is_err() {
                    let _ = closed_tx.send(true);
                    return;
                }
            }
            let _ = closed_tx.send(false);
        });
        let stream = start(&target(Service::Compat, &format!("http://127.0.0.1:{port}/v1")), &[ChatMsg::user("x")]).unwrap();
        match stream.rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            Item::Text(t) => assert_eq!(t, "first"),
            other => panic!("{other:?}"),
        }
        stream.cancel();
        assert_eq!(closed_rx.recv_timeout(Duration::from_secs(20)), Ok(true), "the connection was closed");
    }

    /// The limit: over it nothing is sent (the fake sees no request); under it the send goes.
    #[test]
    fn ai229_send_over_the_limit_sends_nothing() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, sse(&[]), vec![])));
        let t = target(Service::Compat, &format!("{}/v1", fake.url()));
        let big = ChatMsg::user("あ".repeat(DEFAULT_SEND_LIMIT + 1));
        let error = start(&t, &[big]).err().expect("refused");
        assert_eq!(error.summary, "shell.ai.error.too-long");
        assert_eq!(fake.count(), 0);
        assert!(check_send(&t, &[ChatMsg::user("short")]).is_ok());
        // The address is checked again before a send.
        let bad = target(Service::Compat, "http://example.com/v1");
        assert_eq!(start(&bad, &[ChatMsg::user("x")]).err().unwrap().summary, "shell.ai.error.address");
        let _ = connection::list();
    }

    fn demo_tools() -> Vec<ToolDef> {
        vec![ToolDef { name: "xlsx_get_cells".into(), description: "cells".into(), parameters: serde_json::json!({"type": "object", "properties": {"sheet": {"type": "string"}}, "required": ["sheet"]}), edits: false }]
    }

    fn calls_of(stream: &Stream) -> Vec<ToolCall> {
        while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
            match item {
                Item::Done(calls) => return calls,
                Item::Error(error) => panic!("{error:?}"),
                Item::Text(_) => {}
            }
        }
        panic!("no end");
    }

    /// D5, D6, T: a tool call goes round the way each service talks (the fake is on this computer; its address is the plain http one that is allowed for it): the
    /// call is read from the stream, and the next request carries the call and its result in the service's own shape.
    #[test]
    fn ai229_tool_round_trip_each_service() {
        let _env = crate::test_env::settings_folder();
        let streams = [
            (Service::Compat, format!("data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"xlsx_get_cells","arguments":"{\"sheet\":"}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"S1\"}"}}]}}]}"#)),
            (Service::Claude, format!("data: {}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\n",
                r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"tu1","name":"xlsx_get_cells"}}"#,
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"sheet\":"}}"#,
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"\"S1\"}"}}"#,
                r#"{"type":"message_stop"}"#)),
            (Service::Gemini, format!("data: {}\n\n", r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"xlsx_get_cells","args":{"sheet":"S1"}}}]}}]}"#)),
        ];
        for (service, answer) in streams {
            let fake = FakeAi::start(Arc::new(move |_: &Recorded| (200, answer.clone(), vec![])));
            let mut t = target(service, &fake.url());
            t.tools = demo_tools();
            let first = start(&t, &[ChatMsg::user("read")]).unwrap();
            let calls = calls_of(&first);
            assert_eq!(calls.len(), 1, "{service:?}");
            assert_eq!((calls[0].name.as_str(), serde_json::from_str::<serde_json::Value>(&calls[0].args).unwrap()["sheet"].as_str()), ("xlsx_get_cells", Some("S1")), "{service:?}");
            assert!(!calls[0].id.is_empty());
            let history = vec![ChatMsg::user("read"), ChatMsg::assistant_calls("", calls.clone()), ChatMsg::tool_result(&calls[0], "{\"cells\":1}")];
            let second = start(&t, &history).unwrap();
            let _ = calls_of(&second);
            let requests = fake.all();
            assert_eq!(requests.len(), 2);
            // The tools go as they are given; the optional `document_id` is told of in the system words only (K0263 T20).
            let first_body: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
            let tools_sent = first_body["tools"].to_string();
            assert!(tools_sent.contains("xlsx_get_cells") && !tools_sent.contains("document_id"), "{service:?}");
            assert!(requests[0].body.contains(&serde_json::to_string(SYSTEM_PROMPT).unwrap()), "{service:?}");
            let body: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
            match service {
                Service::Compat => {
                    let all = body["messages"].as_array().unwrap();
                    assert_eq!(all[2]["tool_calls"][0]["function"]["name"], "xlsx_get_cells");
                    assert_eq!((all[3]["role"].as_str(), all[3]["tool_call_id"].as_str(), all[3]["content"].as_str()), (Some("tool"), Some("c1"), Some("{\"cells\":1}")));
                }
                Service::Claude => {
                    assert!(requests[0].headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-api-key") && v == "sk-test-STREAM"));
                    let turns = body["messages"].as_array().unwrap();
                    assert_eq!(turns[1]["content"][0]["type"], "tool_use");
                    assert_eq!(turns[2]["content"][0]["type"], "tool_result");
                    assert_eq!(turns[2]["content"][0]["tool_use_id"], "tu1");
                }
                _ => {
                    assert!(requests[0].headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("x-goog-api-key")));
                    assert!(!requests[0].path.contains("key="), "the key is not in the address");
                    let turns = body["contents"].as_array().unwrap();
                    assert!(turns[1]["parts"][0].get("functionCall").is_some());
                    assert_eq!(turns[2]["parts"][0]["functionResponse"]["name"], "xlsx_get_cells");
                }
            }
        }
    }

    /// The requests the fork of masanork (sorane-dev/docs, tried with real keys on OpenAI, Claude and Bedrock; its Gemini goes through Google's OpenAI-compatible address) sends,
    /// against a fake server: the address, the headers and the shape of the body, per service. Gemini is the native API here (`tasks/doc/reports/2026-12-03-ai-fork-compare.md`).
    #[test]
    fn the_requests_of_each_service_are_the_ones_the_fork_sends() {
        let _env = crate::test_env::settings_folder();
        let ok = |body: &'static str| FakeAi::start(Arc::new(move |_: &Recorded| (200, body.to_string(), vec![])));
        let header = |r: &Recorded, name: &str| r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
        let send = |t: &Target| {
            let _ = drain(&start(t, &[ChatMsg::user("read")]).unwrap());
        };
        // OpenAI (and compatible): `POST <base>/chat/completions`, `Authorization: Bearer`, model, messages (system first), stream.
        let fake = ok("data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]\n\n");
        let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()));
        t.tools = demo_tools();
        send(&t);
        let r = &fake.all()[0];
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/v1/chat/completions"));
        assert_eq!(header(r, "authorization").as_deref(), Some("Bearer sk-test-STREAM"));
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!((body["model"].as_str(), body["stream"].as_bool(), body["messages"][0]["role"].as_str(), body["messages"][1]["content"].as_str()), (Some("m"), Some(true), Some("system"), Some("read")));
        assert_eq!(body["tools"][0]["type"], "function");
        assert!(body["tools"][0]["function"]["parameters"].is_object());
        // OpenAI Responses: `POST <base>/responses`, nothing stored, the tools not in strict mode.
        let fake = ok("data: {\"type\":\"response.completed\",\"response\":{}}\n\n");
        let mut t = responses_target(&format!("{}/v1", fake.url()));
        t.tools = demo_tools();
        send(&t);
        let r = &fake.all()[0];
        assert_eq!(r.path, "/v1/responses");
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!((body["store"].as_bool(), body["tools"][0]["strict"].as_bool(), body["tools"][0]["type"].as_str(), body["stream"].as_bool()), (Some(false), Some(false), Some("function"), Some(true)));
        // Claude: `POST <base>/v1/messages`, `x-api-key` and `anthropic-version: 2023-06-01`, `max_tokens` 8192, the system words apart, `input_schema` tools.
        let fake = ok("data: {\"type\":\"message_stop\"}\n\n");
        let mut t = target(Service::Claude, &fake.url());
        t.tools = demo_tools();
        send(&t);
        let r = &fake.all()[0];
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/v1/messages"));
        assert_eq!((header(r, "x-api-key").as_deref(), header(r, "anthropic-version").as_deref()), (Some("sk-test-STREAM"), Some("2023-06-01")));
        assert!(header(r, "authorization").is_none());
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!((body["max_tokens"].as_u64(), body["stream"].as_bool(), body["messages"][0]["role"].as_str()), (Some(8192), Some(true), Some("user")));
        assert!(body["system"].is_string() && body["tools"][0]["input_schema"].is_object());
        // Gemini (the native API, where the fork asks Google's OpenAI-compatible address): the key in `x-goog-api-key` and not in the address, `contents`, `functionDeclarations`.
        let fake = ok("data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"x\"}]}}]}\n\n");
        let mut t = target(Service::Gemini, &fake.url());
        t.tools = demo_tools();
        send(&t);
        let r = &fake.all()[0];
        assert!(r.path.starts_with("/v1beta/models/m:streamGenerateContent") && r.path.contains("alt=sse") && !r.path.contains("key="), "{}", r.path);
        assert_eq!(header(r, "x-goog-api-key").as_deref(), Some("sk-test-STREAM"));
        assert!(header(r, "authorization").is_none());
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!((body["contents"][0]["role"].as_str(), body["contents"][0]["parts"][0]["text"].as_str()), (Some("user"), Some("read")));
        assert!(body["system_instruction"]["parts"][0]["text"].is_string() && body["tools"][0]["functionDeclarations"][0]["name"] == "xlsx_get_cells");
    }

    fn responses_sse(events: &[&str]) -> String {
        events.iter().map(|e| format!("data: {e}\n\n")).collect()
    }

    fn drain(stream: &Stream) -> (String, Vec<ToolCall>, Option<TestError>) {
        let (mut text, mut calls, mut error) = (String::new(), Vec::new(), None);
        while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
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

    fn responses_target(url: &str) -> Target {
        let mut t = target(Service::OpenAi, url);
        t.openai = OpenAiOptions { responses: true, ..Default::default() };
        t
    }

    #[test]
    fn the_events_of_responses_are_read() {
        let _env = crate::test_env::settings_folder();
        assert_eq!(parse_responses_event(r#"{"type":"response.output_text.delta","delta":"こん"}"#), vec![Piece::Text("こん".into())]);
        assert_eq!(
            parse_responses_event(r#"{"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"c9","name":"xlsx_get_cells"}}"#),
            vec![Piece::Call { index: 1, id: Some("c9".into()), name: Some("xlsx_get_cells".into()), args: String::new(), thought_signature: None }]
        );
        assert_eq!(parse_responses_event(r#"{"type":"response.function_call_arguments.delta","output_index":1,"delta":"{\"a\""}"#), vec![Piece::Call { index: 1, id: None, name: None, args: "{\"a\"".into(), thought_signature: None }]);
        assert_eq!(parse_responses_event(r#"{"type":"response.completed","response":{}}"#), vec![Piece::Done]);
        assert_eq!(parse_responses_event(r#"{"type":"response.failed","response":{"error":{"message":"boom"}}}"#), vec![Piece::Failed("boom".into())]);
        assert_eq!(parse_responses_event(r#"{"type":"error","message":"bad"}"#), vec![Piece::Failed("bad".into())]);
        assert!(parse_responses_event(r#"{"type":"response.created"}"#).is_empty());
        assert!(parse_responses_event("not json").is_empty());
    }

    /// Responses: the request is `POST <base>/responses` with `instructions` and `input` (a tool's call and result as `function_call` and `function_call_output`), the text and the
    /// call come out of the stream, and the key is in the header only.
    #[test]
    fn ai229_responses_stream_and_tool_round_trip() {
        let _env = crate::test_env::settings_folder();
        let answer = responses_sse(&[
            r#"{"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","call_id":"call_1","name":"xlsx_get_cells"}}"#,
            r#"{"type":"response.function_call_arguments.delta","output_index":0,"delta":"{\"sheet\":"}"#,
            r#"{"type":"response.function_call_arguments.delta","output_index":0,"delta":"\"S1\"}"}"#,
            r#"{"type":"response.completed","response":{}}"#,
        ]);
        let text_answer = responses_sse(&[r#"{"type":"response.output_text.delta","delta":"こんにちは"}"#, r#"{"type":"response.completed","response":{}}"#]);
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| (200, if r.body.contains("function_call_output") { text_answer.clone() } else { answer.clone() }, vec![])));
        let mut t = responses_target(&format!("{}/v1", fake.url()));
        t.tools = demo_tools();
        let (_, calls, error) = drain(&start(&t, &[ChatMsg::user("read")]).unwrap());
        assert!(error.is_none(), "{error:?}");
        assert_eq!((calls.len(), calls[0].id.as_str(), calls[0].name.as_str(), calls[0].args.as_str()), (1, "call_1", "xlsx_get_cells", r#"{"sheet":"S1"}"#));
        let history = vec![ChatMsg::user("read"), ChatMsg::assistant_calls("", calls.clone()), ChatMsg::tool_result(&calls[0], "{\"cells\":1}")];
        let (text, _, error) = drain(&start(&t, &history).unwrap());
        assert!(error.is_none() && text == "こんにちは", "{error:?} {text}");
        let requests = fake.all();
        assert_eq!(requests[0].path, "/v1/responses");
        let first: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(first["stream"], true);
        assert!(first.get("messages").is_none() && first["instructions"].is_string() && first["input"][0]["role"] == "user", "{first}");
        assert_eq!(first["tools"][0]["name"], "xlsx_get_cells");
        let second: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
        assert_eq!((second["input"][1]["type"].as_str(), second["input"][1]["call_id"].as_str()), (Some("function_call"), Some("call_1")));
        assert_eq!((second["input"][2]["type"].as_str(), second["input"][2]["output"].as_str()), (Some("function_call_output"), Some("{\"cells\":1}")));
        assert!(requests[0].headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer sk-test-STREAM"));
        assert!(!requests[0].body.contains("sk-test-STREAM"));
    }

    /// 自動: Chat Completions first; a 400 that says the model needs Responses switches to it, once (two requests, the second on `/responses`); not left to itself, the 400 is the error.
    #[test]
    fn ai229_auto_switches_to_responses_on_a_400() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.path.ends_with("/chat/completions") {
                (400, r#"{"error":{"message":"This model is only supported in v1/responses and not in v1/chat/completions."}}"#.to_string(), vec![])
            } else {
                (200, responses_sse(&[r#"{"type":"response.output_text.delta","delta":"ok"}"#, r#"{"type":"response.completed","response":{}}"#]), vec![])
            }
        }));
        let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()));
        t.openai = OpenAiOptions { auto: true, ..Default::default() };
        let (text, _, error) = drain(&start(&t, &[ChatMsg::user("x")]).unwrap());
        assert!(error.is_none() && text == "ok", "{error:?}");
        let paths: Vec<String> = fake.all().iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, ["/v1/chat/completions", "/v1/responses"]);
        // Not left to itself: the 400 is told.
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (400, r#"{"error":{"message":"use v1/responses"}}"#.to_string(), vec![])));
        let (_, _, error) = drain(&start(&target(Service::OpenAi, &format!("{}/v1", fake.url())), &[ChatMsg::user("x")]).unwrap());
        assert_eq!(error.map(|e| e.summary), Some("shell.ai.error.other"));
        assert_eq!(fake.count(), 1);
    }

    /// The reasoning effort: asked for in each API's own way; a service that refuses it has it taken off and the send is tried once more (and only once).
    #[test]
    fn ai229_reasoning_effort_is_dropped_once_when_refused() {
        let _env = crate::test_env::settings_folder();
        for responses in [false, true] {
            let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
                if r.body.contains("reasoning") {
                    (400, r#"{"error":{"message":"Unsupported parameter: reasoning is not supported with this model."}}"#.to_string(), vec![])
                } else if r.path.ends_with("/responses") {
                    (200, responses_sse(&[r#"{"type":"response.output_text.delta","delta":"ok"}"#, r#"{"type":"response.completed","response":{}}"#]), vec![])
                } else {
                    (200, sse(&[r#"{"choices":[{"delta":{"content":"ok"}}]}"#]), vec![])
                }
            }));
            let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()));
            t.openai = OpenAiOptions { responses, reasoning: "high".into(), ..Default::default() };
            let (text, _, error) = drain(&start(&t, &[ChatMsg::user("x")]).unwrap());
            assert!(error.is_none() && text == "ok", "responses {responses}: {error:?}");
            let bodies: Vec<String> = fake.all().iter().map(|r| r.body.clone()).collect();
            assert_eq!(bodies.len(), 2, "tried once more");
            assert!(bodies[0].contains(if responses { "\"effort\":\"high\"" } else { "\"reasoning_effort\":\"high\"" }), "{}", bodies[0]);
            assert!(!bodies[1].contains("reasoning"), "taken off: {}", bodies[1]);
        }
        // A service that refuses everything is asked twice, not for ever.
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (400, r#"{"error":{"message":"bad reasoning thing"}}"#.to_string(), vec![])));
        let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()));
        t.openai = OpenAiOptions { reasoning: "low".into(), ..Default::default() };
        let (_, _, error) = drain(&start(&t, &[ChatMsg::user("x")]).unwrap());
        assert!(error.is_some());
        assert_eq!(fake.count(), 2);
    }

    fn synth_tool(name: &str) -> ToolDef {
        ToolDef {
            name: name.to_string(),
            description: format!("Tool {name}"),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "document_id": { "type": "string", "description": "Optional target document id" },
                    "value": { "type": "string" }
                },
                "required": ["value"]
            }),
            edits: false,
        }
    }

    /// K0263 T13: Gemini simultaneous send with ~154 tools (96 initial + 58 promoted) + web_search
    /// keeps google_search, url_context, tool_config.include_server_side_tool_invocations=true,
    /// zero duplicate names, and strictly valid Gemini schema keys on all declarations.
    #[test]
    fn k0263_t13_gemini_full_tools_with_web_search_schema_valid() {
        const GEMINI_KEYS: [&str; 24] = [
            "type", "format", "description", "nullable", "enum", "items", "properties", "required",
            "minItems", "maxItems", "minimum", "maximum", "minLength", "maxLength", "pattern",
            "anyOf", "propertyOrdering", "default", "example", "title", "minProperties",
            "maxProperties", "min", "max",
        ];
        fn check_schema_keys(v: &serde_json::Value) {
            let map = v.as_object().expect("schema object");
            for (k, val) in map {
                assert!(GEMINI_KEYS.contains(&k.as_str()), "forbidden Gemini key: {k}");
                if k == "properties" {
                    for (_, child) in val.as_object().unwrap() {
                        check_schema_keys(child);
                    }
                } else if k == "items" {
                    check_schema_keys(val);
                } else if k == "anyOf" {
                    for child in val.as_array().unwrap() {
                        check_schema_keys(child);
                    }
                }
            }
        }
        let mut tools: Vec<ToolDef> = (0..70).map(|i| synth_tool(&format!("xlsx_tool_{i:02}"))).collect();
        tools.extend((0..26).map(|i| synth_tool(&format!("app_tool_{i:02}"))));
        tools.extend((0..58).map(|i| synth_tool(&format!("docx_tool_{i:02}"))));
        assert_eq!(tools.len(), 154);

        let body_str = wire_stream_request_body(Service::Gemini, &[ChatMsg::user("go")], &tools, "", true);
        let body: serde_json::Value = serde_json::from_str(&body_str).unwrap();
        assert_eq!(body.pointer("/tool_config/include_server_side_tool_invocations"), Some(&serde_json::json!(true)));
        let tools_arr = body["tools"].as_array().unwrap();
        assert!(tools_arr.iter().any(|t| t.get("google_search").is_some()), "google_search present");
        assert!(tools_arr.iter().any(|t| t.get("url_context").is_some()), "url_context present");
        let decls = tools_arr.iter().find_map(|t| t.get("functionDeclarations").and_then(|d| d.as_array())).expect("functionDeclarations");
        assert_eq!(decls.len(), 154, "Gemini sends all 154 tools without 128 truncation");
        let mut names = std::collections::BTreeSet::new();
        for d in decls {
            let n = d["name"].as_str().unwrap();
            assert!(names.insert(n.to_string()), "duplicate tool {n}");
            check_schema_keys(&d["parameters"]);
        }
    }

    /// K0263 T14: OpenAI Chat Completions & Responses cap at <= 128 tools while preserving core app/finder
    /// tools and most recently promoted tools; Gemini (limit 512) sends all 154.
    #[test]
    fn k0263_t14_openai_128_cap_guard_and_initial_count_check() {
        let mut tools: Vec<ToolDef> = (0..70).map(|i| synth_tool(&format!("xlsx_tool_{i:02}"))).collect();
        for core in OPENAI_CORE_TOOLS {
            tools.push(synth_tool(core));
        }
        tools.extend((0..19).map(|i| synth_tool(&format!("app_extra_{i:02}"))));
        // Initial count = 96 <= 128
        assert!(tools.len() <= OPENAI_MAX_TOOLS);
        // Promote 58 cross-format docx tools -> 154 total (> 128)
        let promoted_names: Vec<String> = (0..58).map(|i| format!("docx_promoted_{i:02}")).collect();
        tools.extend(promoted_names.iter().map(|n| synth_tool(n)));
        assert_eq!(tools.len(), 154);

        // OpenAI Chat Completions
        let chat_body: serde_json::Value = serde_json::from_str(&wire_stream_request_body(Service::OpenAi, &[ChatMsg::user("hi")], &tools, "", false)).unwrap();
        let chat_tools = chat_body["tools"].as_array().unwrap();
        assert!(chat_tools.len() <= OPENAI_MAX_TOOLS, "Chat Completions <= 128, got {}", chat_tools.len());
        let chat_names: std::collections::BTreeSet<&str> = chat_tools.iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
        assert_eq!(chat_names.len(), chat_tools.len(), "no duplicates");
        for must in ["app_list_tool_categories", "app_list_category_tools", "app_add_document", "docx_promoted_00", "docx_promoted_57"] {
            assert!(chat_names.contains(must), "Chat Completions must preserve {must}");
        }

        // OpenAI Responses API with web_search=true (127 functions + 1 web_search = 128)
        let resp_body: serde_json::Value = serde_json::from_str(&wire_openai_responses_body(&[ChatMsg::user("hi")], &tools, "", true)).unwrap();
        let resp_tools = resp_body["tools"].as_array().unwrap();
        assert!(resp_tools.len() <= OPENAI_MAX_TOOLS, "Responses + web_search <= 128, got {}", resp_tools.len());
        let resp_fn_names: std::collections::BTreeSet<&str> = resp_tools.iter().filter(|t| t["type"] == "function").map(|t| t["name"].as_str().unwrap()).collect();
        for must in ["app_list_tool_categories", "app_list_category_tools", "app_add_document", "docx_promoted_00", "docx_promoted_57"] {
            assert!(resp_fn_names.contains(must), "Responses must preserve {must}");
        }
        assert!(resp_tools.iter().any(|t| t["type"] == "web_search"), "web_search preserved");

        // Gemini sends all 154
        let gem_body: serde_json::Value = serde_json::from_str(&wire_stream_request_body(Service::Gemini, &[ChatMsg::user("hi")], &tools, "", false)).unwrap();
        let gem_decls = gem_body["tools"][0]["functionDeclarations"].as_array().unwrap();
        assert_eq!(gem_decls.len(), 154, "Gemini sends all 154 tools");
    }

    /// K0263 T17: `fit_to_limit` works cleanly with the trimmed guide (no redundant initial screen/app listings).
    #[test]
    fn k0263_t17_k0206_fit_to_limit_with_trimmed_guide() {
        let old_verbose_guide = (0..80).map(|i| format!("[xlsx-cells] xlsx_edit_{i}: Edit cell property {i} on the sheet")).collect::<Vec<_>>().join("\n");
        let trimmed_guide = "[docx-layout] Document page layout: Page setup\n[docx-text] Document text: Read and write text\n[pptx-slides] Presentation slides: Slides";
        assert!(trimmed_guide.chars().count() < old_verbose_guide.chars().count() / 5);
        let msgs = vec![ChatMsg::user("hello")];
        let new_chars = sent_characters_with(&msgs, trimmed_guide);
        let old_chars = sent_characters_with(&msgs, &old_verbose_guide);
        assert!(new_chars < old_chars, "trimmed guide reduces system prompt size ({new_chars} < {old_chars})");
        // Tight limit that would fail with verbose guide succeeds cleanly with trimmed guide.
        let tight = new_chars + 100;
        assert!(tight < old_chars);
        assert!(fit_to_limit(&msgs, &old_verbose_guide, tight).is_err());
        let fitted = fit_to_limit(&msgs, trimmed_guide, tight).expect("trimmed guide fits without too-long error");
        assert!(!fitted.shortened);
    }

    /// K0263 T20: `SYSTEM_PROMPT` accurately describes unified initial tools, dynamic promotion, and optional `document_id`.
    #[test]
    fn k0263_t20_system_prompt_matches_unified_tools() {
        assert!(SYSTEM_PROMPT.contains("app_*"), "mentions app_* tools");
        assert!(SYSTEM_PROMPT.contains("app_list_category_tools"), "mentions app_list_category_tools");
        assert!(SYSTEM_PROMPT.contains("app_add_document"), "mentions app_add_document");
        assert!(SYSTEM_PROMPT.contains("app_open_document"), "mentions app_open_document");
        assert!(SYSTEM_PROMPT.contains("document_id"), "mentions optional document_id");
        assert!(!SYSTEM_PROMPT.contains("The other tools of this screen are listed below"), "old screen-split phrasing removed");
    }
}
