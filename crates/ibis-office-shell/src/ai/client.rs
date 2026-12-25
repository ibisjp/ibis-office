// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The talking to an AI service (#229): the test connection of the AI接続情報 dialog (this stage). Sending and answering come in the
//! next stages.
//!
//! The HTTP is done by the system's `curl` (as the updates and the font download are). **Nothing that must stay private is on its
//! command line:** the address, the headers (the API key) and the body go through curl's configuration on its standard input
//! (`--config -`), so the process list shows only `curl --config -`. Redirects are not followed (a service that sends the request on
//! to another host would carry the key there). The test connection sends no document: it asks the service for its models and sends one
//! short fixed question ("Reply with OK.").
//!
//! Based in part on `ai_client.rs` of masanork's fork (https://github.com/masanork/ibis-office; the contributor agreed to the CLA):
//! the Chat Completions request and the OpenAI-compatible way of talking. Rewritten here (curl configuration instead of arguments,
//! no redirects, the three services' own headers).

use std::io::Write as _;
use std::process::{Command, Stdio};

use super::connection::{Service, check_base_url};

/// How long one request may take. The dialog's wait is at most 15 seconds (the design); a test can ask for less.
pub const TEST_TIMEOUT_SECONDS: u32 = 15;

/// The question the test connection sends (the only text it sends).
const PING: &str = "Reply with OK.";

/// What a test connection found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestOk {
    /// The model that answered (the one asked for, or the service's first when none was named).
    pub model: String,
    pub millis: u64,
    /// The service's own list of models (for the dialog's model choices); empty when it did not give one.
    pub models: Vec<String>,
    /// The service gave a list of models and the model asked for is not in it, yet it answered (an alias, a model the list does not show): the dialog says so.
    pub unlisted: bool,
}

/// Why a test connection failed. `summary` is an id of the UI's words; `detail` is for the message box ("詳細：…"), without the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestError {
    /// The service's own list of models when the failure is that the model was not found (the dialog offers these in place of the built-in ones); empty otherwise.
    pub models: Vec<String>,
    pub summary: &'static str,
    pub detail: String,
}

impl TestError {
    /// The words of the failure for a message box: the summary, and "詳細：…" under it when there is a detail (a summary that says all, such as a key not set, has no empty "詳細：" line).
    pub fn message(&self) -> String {
        let summary = crate::i18n::text(self.summary);
        if self.detail.trim().is_empty() { summary.to_string() } else { format!("{summary}\n{}", crate::i18n::format("shell.ai.error.detail", &[("detail", &self.detail)])) }
    }
}

/// How many of the service's models the message of a model not found names.
const NAMED_MODELS: usize = 8;

/// The error of a model the service does not have (the chat answer was a 404 where the list of its models was read): says which models there are, and carries the list.
fn model_not_found(model: &str, models: Vec<String>) -> TestError {
    let detail = if models.is_empty() {
        model.to_string()
    } else {
        let named: Vec<&str> = models.iter().take(NAMED_MODELS).map(String::as_str).collect();
        crate::i18n::format("shell.ai.error.model-not-found-detail", &[("model", &model), ("models", &named.join(", "))])
    };
    TestError { models, summary: "shell.ai.error.model-not-found", detail }
}

/// The wire: one answer of `curl`.
#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: u32,
    pub(crate) body: String,
}

/// What a request needs (the address and the secrets never go on a command line).
#[derive(Clone)]
pub(crate) struct Request {
    pub(crate) method: &'static str,
    pub(crate) url: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<String>,
    pub(crate) max_seconds: u32,
    /// The answer is read as it comes (`no-buffer`), and the status goes to the error output so the body stays the stream's alone.
    pub(crate) stream: bool,
}

/// A value inside curl's configuration file: in double quotes, with `\` `"` and the control characters escaped.
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
fn config_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// curl's configuration for a request (what goes to its standard input).
pub(crate) fn curl_config(request: &Request) -> String {
    let mut config = String::new();
    config.push_str("silent\nshow-error\n");
    config.push_str(&format!("connect-timeout = {}\nmax-time = {}\n", request.max_seconds.clamp(1, 10), request.max_seconds));
    config.push_str("max-redirs = 0\nproto = \"=http,https\"\n");
    config.push_str(&format!("request = {}\n", config_quote(request.method)));
    config.push_str(&format!("url = {}\n", config_quote(&request.url)));
    for (name, value) in &request.headers {
        config.push_str(&format!("header = {}\n", config_quote(&format!("{name}: {value}"))));
    }
    if let Some(body) = &request.body {
        // No `Expect: 100-continue` (curl waits a second for the answer to it from a server that does not give one).
        config.push_str("header = \"Expect:\"\n");
        config.push_str(&format!("data-binary = {}\n", config_quote(body)));
    }
    // The last line of the output is the status; the body is what comes before it.
    if request.stream {
        config.push_str("no-buffer\nwrite-out = \"%{stderr}\\n%{http_code}\"\n");
    } else {
        config.push_str("write-out = \"\\n%{http_code}\"\n");
    }
    config
}

pub(crate) fn curl_command() -> Command {
    let mut curl = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        curl.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    // `-q` first: no `.curlrc` of the user's (a stray `--location` or a proxy there would change what is sent where).
    curl.args(["-q", "--config", "-"]);
    curl.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    curl
}

/// The error of curl itself (it could not get an answer): the id of the summary and the words for the detail.
pub(crate) fn curl_failure(code: Option<i32>, stderr: &str) -> TestError {
    let summary = match code {
        Some(6) | Some(7) => "shell.ai.error.unreachable",
        Some(28) => "shell.ai.error.timeout",
        Some(60) | Some(35) | Some(51) | Some(58) => "shell.ai.error.tls",
        _ => "shell.ai.error.network",
    };
    let line = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let detail = match code {
        Some(code) if line.is_empty() => format!("curl exit code {code}"),
        Some(code) => format!("{line} (curl exit code {code})"),
        None if line.is_empty() => "curl ended without an exit code".to_string(),
        None => line.to_string(),
    };
    TestError { models: Vec::new(), summary, detail }
}

/// Whether the address goes to this computer (`localhost`, `127.0.0.1`, `[::1]`), the only place a test may send to (the fake of `client::fake`).
#[cfg(test)]
pub(crate) fn goes_to_this_computer(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if let Some(inner) = authority.strip_prefix('[') { inner.split(']').next().unwrap_or("") } else { authority.split(':').next().unwrap_or("") };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

/// K0146 Z8: in a test build nothing is sent off this computer (a test with a real key in the environment must not reach a service): a request to another host stops the test.
/// Both places that start curl (`run`, `chat::run`) call this before they do.
pub(crate) fn refuse_remote_in_tests(request: &Request) {
    #[cfg(test)]
    assert!(goes_to_this_computer(&request.url), "a test sent a request to {}: only this computer (the fake) is allowed", request.url.split('?').next().unwrap_or(""));
    #[cfg(not(test))]
    let _ = request;
}

/// Do the request. A missing `curl` or an answer that never came is an `Err`; any HTTP status is an `Ok` (the caller decides).
pub(crate) fn run(request: &Request) -> Result<Answer, TestError> {
    refuse_remote_in_tests(request);
    let mut child = curl_command().spawn().map_err(|e| TestError { models: Vec::new(), summary: "shell.ai.error.network", detail: format!("curl: {e}") })?;
    if let Some(mut stdin) = child.stdin.take() {
        // The configuration is written and the pipe closed (dropped) so curl can start; a curl that died early only closes the pipe.
        let _ = stdin.write_all(curl_config(request).as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| TestError { models: Vec::new(), summary: "shell.ai.error.network", detail: format!("curl: {e}") })?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let Some((body, status)) = text.rsplit_once('\n') else {
        return Err(curl_failure(output.status.code(), &String::from_utf8_lossy(&output.stderr)));
    };
    match status.trim().parse::<u32>() {
        Ok(status) if status != 0 => Ok(Answer { status, body: body.to_string() }),
        _ => Err(curl_failure(output.status.code(), &String::from_utf8_lossy(&output.stderr))),
    }
}

/// Why a form post got no answer (the screen words it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostFailure {
    Unreachable,
    Timeout,
    Tls,
    Network,
}

/// One `application/x-www-form-urlencoded` POST of `body` to `url`, by the same curl as the AI requests (K0072, the verifiable credentials'
/// OpenID4VP `direct_post`): the address and the body go on curl's standard input, never on its command line (a vp_token is personal data);
/// redirects are not followed; `max_seconds` is the whole wait. Any HTTP status is an answer: `(status, body)`.
pub fn post_form(url: &str, body: &str, max_seconds: u32) -> Result<(u32, String), PostFailure> {
    let request = Request {
        method: "POST",
        url: url.to_string(),
        headers: vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string())],
        body: Some(body.to_string()),
        max_seconds,
        stream: false,
    };
    run(&request).map(|answer| (answer.status, answer.body)).map_err(|error| match error.summary {
        "shell.ai.error.unreachable" => PostFailure::Unreachable,
        "shell.ai.error.timeout" => PostFailure::Timeout,
        "shell.ai.error.tls" => PostFailure::Tls,
        _ => PostFailure::Network,
    })
}

/// How many times a send that the service answered 503 (busy: Google's "The model is overloaded") is sent again, and the wait before each (1 s, then 2 s; a few milliseconds in the tests).
/// The one place the test connection and the chat share (`run_retrying`, `chat::run`): the answer's `Retry-After` is not read, a short wait of our own is.
pub(crate) const BUSY_RETRIES: usize = 2;

/// The wait before send number `attempt` (counted from 0) is sent again after a 503; `None`: not for this status, or the retries are spent.
pub(crate) fn busy_wait(status: u32, attempt: usize) -> Option<std::time::Duration> {
    if status != 503 || attempt >= BUSY_RETRIES {
        return None;
    }
    Some(std::time::Duration::from_millis(if cfg!(test) { 5 } else { 1000 << attempt }))
}

/// `run`, and again after a wait while the service says it is busy (503), a few times.
pub(crate) fn run_retrying(request: &Request) -> Result<Answer, TestError> {
    let mut attempt = 0;
    loop {
        let answer = run(request)?;
        match busy_wait(answer.status, attempt) {
            Some(wait) => {
                std::thread::sleep(wait);
                attempt += 1;
            }
            None => return Ok(answer),
        }
    }
}

/// The reason phrase of the statuses a service answers with.
fn reason(status: u32) -> &'static str {
    match status {
        300..=399 => "Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

/// The error code a service put in the body of an error (`{"error":{"code":"invalid_api_key"}}`, Claude's `error.type`, Gemini's
/// `error.status`), when there is one.
fn error_code(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    ["code", "type", "status"].iter().find_map(|k| error.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string))
}

/// The words a service put in the body of an error (`error.message`), when there are some: one line, at most `MESSAGE_CHARS` characters.
fn error_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let message = value.get("error")?.get("message")?.as_str()?.trim();
    (!message.is_empty()).then(|| message.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MESSAGE_CHARS).collect())
}

/// How much of a service's own words (or, with none, of the body) an error shows: the alert scrolls and copies, so it is not cut short (Google's 429 names the quota metric, its limit and the model; a proxy's HTML page is as long as it is).
const MESSAGE_CHARS: usize = 8000;

/// An error answer as the dialog tells it. The key is taken out of every word (a service may echo it).
pub(crate) fn http_failure(answer: &Answer, key: &str) -> TestError {
    let summary = match answer.status {
        401 | 403 => "shell.ai.error.key",
        404 => "shell.ai.error.not-found",
        429 => "shell.ai.error.rate-limit",
        503 => "shell.ai.error.busy",
        300..=399 => "shell.ai.error.redirect",
        500..=599 => "shell.ai.error.server",
        _ => "shell.ai.error.other",
    };
    let reason = reason(answer.status);
    let mut detail = format!("HTTP {}{}{}", answer.status, if reason.is_empty() { "" } else { " " }, reason);
    if let Some(code) = error_code(&answer.body) {
        detail.push_str(&crate::i18n::format("shell.ai.error.code", &[("code", &code)]));
    }
    // A service says why it refused in its own words (Google: "The model is overloaded. Please try again later.", the 400 of a schema it does not take): shown as it is, the key taken out.
    // Any other refusal with no words of its own shows the start of the body (one line, `MESSAGE_CHARS` characters), so the detail says what came back.
    if matches!(answer.status, 400 | 404 | 429 | 500..=599)
        && let Some(message) = error_message(&answer.body)
    {
        detail.push_str(" - ");
        detail.push_str(&message);
    } else if error_code(&answer.body).is_none() && error_message(&answer.body).is_none() {
        let head: String = answer.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MESSAGE_CHARS).collect();
        if !head.is_empty() {
            detail.push_str(" - ");
            detail.push_str(&head);
        }
    }
    TestError { models: Vec::new(), summary, detail: redact(&detail, key) }
}

/// The failure of one model told with the model first ("gemini-x: HTTP 429 ..."): a failure of one model is not the key's. The one place the test connection and a send say which model was asked.
pub(crate) fn naming_model(model: &str, mut error: TestError) -> TestError {
    if !model.trim().is_empty() {
        error.detail = format!("{}: {}", model.trim(), error.detail);
    }
    error
}

/// `text` without the secret.
pub(crate) fn redact(text: &str, key: &str) -> String {
    if key.len() >= 4 { text.replace(key, "***") } else { text.to_string() }
}

/// The models of a service's list (`{"data":[{"id":..}]}` for OpenAI and Claude, `{"models":[{"name":"models/.."}]}` for Gemini).
fn parse_models(service: Service, body: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let mut models: Vec<String> = match service {
        // Only the models that answer `generateContent` (the list holds embedding and other models the chat cannot use).
        Service::Gemini => value
            .get("models")
            .and_then(|m| m.as_array())
            .map(|a| {
                a.iter()
                    .filter(|m| m.get("supportedGenerationMethods").and_then(|s| s.as_array()).is_none_or(|s| s.iter().any(|x| x.as_str() == Some("generateContent"))))
                    .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                    .map(|n| n.trim_start_matches("models/").to_string())
                    .collect()
            })
            .unwrap_or_default(),
        _ => value.get("data").and_then(|d| d.as_array()).map(|a| a.iter().filter_map(|m| m.get("id").and_then(|n| n.as_str())).map(str::to_string).collect()).unwrap_or_default(),
    };
    models.sort();
    models.dedup();
    models.truncate(200);
    models
}

/// The 400 of a Gemini model that cannot be used for the chat: it only answers the Interactions API, or it only works with the Computer Use tool ("This model requires the use of the Computer Use tool", K0138).
/// One function for the test, the send and the panel: the model is remembered as unusable (`connection::remember_unusable`) and leaves the choices and the default.
pub(crate) fn is_interactions_only(body: &str) -> bool {
    let body = body.to_ascii_lowercase();
    body.contains("only supports interactions api") || body.contains("requires the use of the computer use tool")
}

/// The 429 of a quota that is zero for this model and key (Gemini's free tier gives no request at all to some models: the details say `limit: 0`): it does not pass by waiting,
/// so the model is not asked again. A per-minute quota above 0 (`limit: 5`) is not this: it passes in a minute.
pub(crate) fn is_quota_zero(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let Some(error) = value.get("error") else { return false };
    if error.get("status").and_then(|s| s.as_str()) != Some("RESOURCE_EXHAUSTED") {
        return false;
    }
    // The details' QuotaFailure: each violation has the metric, the model in `quotaDimensions` and `quotaValue` (a string or a number).
    let violations: Vec<&serde_json::Value> = error
        .get("details")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
        .filter(|d| d.get("@type").and_then(|t| t.as_str()).is_some_and(|t| t.ends_with("QuotaFailure")))
        .flat_map(|d| d.get("violations").and_then(|v| v.as_array()).into_iter().flatten())
        .collect();
    if !violations.is_empty() {
        return violations.iter().any(|v| match v.get("quotaValue") {
            Some(serde_json::Value::String(s)) => s.trim() == "0",
            Some(serde_json::Value::Number(n)) => n.as_u64() == Some(0),
            _ => false,
        });
    }
    // No details: the words say it ("... Quota exceeded for metric: ..., limit: 0, model: ...").
    let message = error.get("message").and_then(|m| m.as_str()).unwrap_or_default();
    message.match_indices("limit: 0").any(|(at, found)| !message[at + found.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// The order Gemini's models are tried in when none was chosen: those that have a free tier first. Read 2026-12-03 from Google's pricing page
/// (https://ai.google.dev/gemini-api/docs/pricing, now https://aistudio.google.com/docs/pricing): the Flash and Flash-Lite models are "Free of charge" on the Standard tier, the Pro models
/// ("Gemini 3.1 Pro Preview") and the image models are "Not available". Models that are not for a text chat (image, speech, live, embedding) come last. The list's own order is kept inside a group.
fn gemini_free_first(models: &mut [String]) {
    fn rank(name: &str) -> u8 {
        let n = name.to_ascii_lowercase();
        if ["image", "tts", "live", "audio", "transcribe", "embed", "omni", "genie", "robotics", "computer-use", "deep-research", "veo", "imagen"].iter().any(|w| n.contains(w)) {
            3
        } else if n.contains("flash") {
            0
        } else if n.contains("pro") {
            2
        } else {
            1
        }
    }
    models.sort_by_key(|m| rank(m));
}

/// The models of a service in the order they are tried and offered: the ones this connection was told it cannot use are left out, and for Gemini the ones with a free tier come first.
/// The one place that decides which model a test, the panel and a send ask when none was chosen (`test_connection`, `models::choices`, `models::model_in_use`).
pub(crate) fn ordered_models(service: Service, mut models: Vec<String>, unusable: &[String]) -> Vec<String> {
    models.retain(|m| !unusable.contains(m));
    if service == Service::Gemini {
        gemini_free_first(&mut models);
    }
    models
}

/// The model a test, the panel and a send ask, decided here and nowhere else (K0138): the one the connection last used (`chosen`: what the person chose or typed, or what answered last) whenever it is not one the connection was
/// told it cannot use, WHATEVER the list says (an Azure deployment is in no list; a list that is read later does not take it back: "it answered yesterday, and today the start moved it": M3); only when there is none, the default the
/// credentials give while the list is not read (a variable's `ANTHROPIC_MODEL`), else the first of `list` in the order of `ordered_models`. Empty when there is none.
pub(crate) fn model_to_ask(service: Service, chosen: &str, list: &[String], ready: bool, unusable: &[String], default: &str) -> String {
    let chosen = chosen.trim();
    if !chosen.is_empty() && !unusable.iter().any(|m| m == chosen) {
        return chosen.to_string();
    }
    if !default.is_empty() && !ready {
        return default.to_string();
    }
    ordered_models(service, list.to_vec(), unusable).into_iter().next().unwrap_or_default()
}

/// The headers that carry the key, per service (never in the address: an address is kept in histories and logs).
pub(crate) fn auth_headers(service: Service, key: &str) -> Vec<(String, String)> {
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    match service {
        Service::OpenAi | Service::Compat => {
            if !key.is_empty() {
                headers.push(("Authorization".into(), format!("Bearer {key}")));
            }
        }
        Service::Claude => {
            headers.push(("x-api-key".into(), key.to_string()));
            headers.push(("anthropic-version".into(), "2023-06-01".into()));
        }
        Service::Gemini => headers.push(("x-goog-api-key".into(), key.to_string())),
        // Bedrock is signed with the AWS credentials (`aws.rs`), not given a key.
        Service::Bedrock => {}
    }
    headers
}

/// What the test connection needs about a connection (a copy: it runs on another thread).
#[derive(Clone, Debug)]
pub struct TestTarget {
    pub service: Service,
    pub base_url: String,
    pub model: String,
    pub key: String,
    /// Bedrock's region.
    pub region: String,
    /// How an OpenAI-compatible connection talks (Responses is tried when it is chosen, or when left to itself and the service says the model needs it).
    pub format: super::connection::ApiFormat,
    /// The connection (it remembers that the service wanted Responses).
    pub connection_id: Option<String>,
    pub max_seconds: u32,
}

fn models_url(service: Service, base: &str) -> String {
    match service {
        Service::Claude => format!("{base}/v1/models"),
        Service::Gemini => format!("{base}/v1beta/models"),
        _ => format!("{base}/models"),
    }
}

fn chat_request(target: &TestTarget, model: &str, base: &str) -> Request {
    let (url, body) = match target.service {
        Service::Claude => (
            format!("{base}/v1/messages"),
            serde_json::json!({"model": model, "max_tokens": 16, "messages": [{"role": "user", "content": PING}]}).to_string(),
        ),
        Service::Gemini => (
            format!("{base}/v1beta/models/{model}:generateContent"),
            serde_json::json!({"contents": [{"role": "user", "parts": [{"text": PING}]}]}).to_string(),
        ),
        _ => (format!("{base}/chat/completions"), serde_json::json!({"model": model, "messages": [{"role": "user", "content": PING}]}).to_string()),
    };
    Request { method: "POST", url, headers: auth_headers(target.service, &target.key), body: Some(body), max_seconds: target.max_seconds, stream: false }
}

/// Read the service's list of models: the answer of its list address (a 401, 403, 429, a redirect or a server error is the error) and the models in it (Gemini by pages, only those that answer `generateContent`).
fn read_list(target: &TestTarget, base: &str) -> Result<(Answer, Vec<String>), TestError> {
    let list = Request { method: "GET", url: models_url(target.service, base), headers: auth_headers(target.service, &target.key), body: None, max_seconds: target.max_seconds, stream: false };
    let answer = run_retrying(&list)?;
    let mut models = Vec::new();
    if (200..300).contains(&answer.status) {
        models = parse_models(target.service, &answer.body);
        // Gemini gives its models by pages: the rest are read too (a page at most 1000 models, ten pages at most).
        if target.service == Service::Gemini {
            let mut token = serde_json::from_str::<serde_json::Value>(&answer.body).ok().and_then(|v| v.get("nextPageToken").and_then(|t| t.as_str()).map(str::to_string));
            for _ in 0..10 {
                let Some(next) = token.take().filter(|t| !t.is_empty()) else { break };
                let page = Request { url: format!("{}?pageSize=1000&pageToken={next}", models_url(target.service, base)), ..Request { method: "GET", url: String::new(), headers: auth_headers(target.service, &target.key), body: None, max_seconds: target.max_seconds, stream: false } };
                let Ok(page) = run(&page) else { break };
                if !(200..300).contains(&page.status) {
                    break;
                }
                models.extend(parse_models(target.service, &page.body));
                token = serde_json::from_str::<serde_json::Value>(&page.body).ok().and_then(|v| v.get("nextPageToken").and_then(|t| t.as_str()).map(str::to_string));
            }
            models.sort();
            models.dedup();
        }
    } else if matches!(answer.status, 401 | 403 | 429) || answer.status >= 500 || (300..400).contains(&answer.status) {
        return Err(http_failure(&answer, &target.key));
    }
    Ok((answer, models))
}

/// The models the service has, for the panel's dropdown (K0138): `Err` when the list cannot be read (the address, the key, the network); a service that has no list gives an empty one (Bedrock has none read here).
pub fn list_models(target: &TestTarget) -> Result<Vec<String>, TestError> {
    let checked = check_base_url(&target.base_url).map_err(|_| TestError { models: Vec::new(), summary: "shell.ai.error.address", detail: target.base_url.clone() })?;
    if target.service == Service::Bedrock {
        return Ok(Vec::new());
    }
    let (answer, models) = read_list(target, checked.url.as_str())?;
    if (200..300).contains(&answer.status) { Ok(models) } else { Err(http_failure(&answer, &target.key)) }
}

/// Test a connection: the address is checked again (the settings file can be edited by hand), the service's models are asked for: a list that is read is the test (K0138: no model is asked); a service with no list is
/// tested by one short question of the model the connection is used with. Blocking: call it off the UI thread.
pub fn test_connection(target: &TestTarget) -> Result<TestOk, TestError> {
    let started = crate::clock::Instant::now();
    let checked = check_base_url(&target.base_url).map_err(|_| TestError { models: Vec::new(), summary: "shell.ai.error.address", detail: target.base_url.clone() })?;
    if target.service == Service::Bedrock {
        return test_bedrock(target, &checked, started);
    }
    let base = checked.url.as_str();
    // The list of models (also what the panel offers as choices).
    let (answer, models) = read_list(target, base)?;
    // A service with no list (or one that refuses it) can still answer: the question decides.
    let mut models = models;
    // What an earlier answer showed the connection cannot use (Interactions API only) is not offered, and not the model to ask.
    let unusable = target.connection_id.as_deref().map(super::connection::unusable_models).unwrap_or_default();
    models.retain(|m| !unusable.contains(m));
    // No model chosen: the first the service lists, for Gemini the first of those that have a free tier (`gemini_free_first`).
    let mut ordered = ordered_models(target.service, models.clone(), &unusable);
    // K0138 (the user's decision, Azure OpenAI v1): a list that was read is the test. The address and the key are right, and NO model is asked (not the first of the list, not the one chosen): on Azure the list is the catalog of
    // models, not the deployments, and the first of it (`ada`) is a 404. Only a service whose list cannot be read (none, or refused as not found) is tested by the question, of the model the connection is used with.
    if (200..300).contains(&answer.status) && !ordered.is_empty() {
        return Ok(TestOk { model: String::new(), millis: started.elapsed().as_millis() as u64, models, unlisted: false });
    }
    // (A model the person typed is asked even when the list lacks it: the answer says so.)
    let mut model = model_to_ask(target.service, &target.model, &models, false, &unusable, "");
    if model.is_empty() {
        return if (200..300).contains(&answer.status) { Ok(TestOk { model, millis: started.elapsed().as_millis() as u64, models, unlisted: false }) } else { Err(http_failure(&answer, &target.key)) };
    }
    let responses_request = |model: &str| Request {
        method: "POST",
        url: format!("{base}/responses"),
        headers: auth_headers(target.service, &target.key),
        body: Some(serde_json::json!({"model": model, "input": PING}).to_string()),
        max_seconds: target.max_seconds,
        stream: false,
    };
    let open_ai = matches!(target.service, Service::OpenAi | Service::Compat);
    let mut asked = model.clone();
    let mut answer = if open_ai && target.format == super::connection::ApiFormat::Responses { run_retrying(&responses_request(&model))? } else { run_retrying(&chat_request(target, &model, base))? };
    // Gemini's list names some models (Interactions API only: deep research, video) as answering `generateContent`, and the question is refused with a 400.
    // The key is right (the list was read): the model is dropped from the choices and the next one is asked (at most 5 tries).
    // A 429 of a quota that is zero for the model (the free tier has none for it) is the same: the model cannot be used with this key today (remembered until the day ends), and the next one is asked,
    // once, after a short wait (the per-minute limit of a free key is small). A 429 of a limit above 0 is not asked again: the reason is shown.
    let mut quota_retried = false;
    for _ in 0..5 {
        if target.service != Service::Gemini {
            break;
        }
        let interactions = answer.status == 400 && is_interactions_only(&answer.body);
        let zero = answer.status == 429 && is_quota_zero(&answer.body);
        if !(interactions || (zero && !quota_retried)) {
            break;
        }
        models.retain(|m| *m != model);
        ordered.retain(|m| *m != model);
        if let Some(id) = &target.connection_id {
            if zero {
                super::connection::remember_quota_zero(id, &model);
            } else {
                super::connection::remember_unusable(id, &model);
            }
        }
        match ordered.first().cloned() {
            Some(next) => {
                if zero {
                    quota_retried = true;
                    std::thread::sleep(std::time::Duration::from_millis(if cfg!(test) { 5 } else { 2000 }));
                }
                asked = next.clone();
                model = next;
                answer = run_retrying(&chat_request(target, &model, base))?;
            }
            None => break,
        }
    }
    // Left to itself, a model that only answers on Responses is told so by a 400; the question is asked there, and the connection remembers it.
    if open_ai && target.format == super::connection::ApiFormat::Auto && (answer.status == 400 || answer.status == 404) {
        let lower = answer.body.to_ascii_lowercase();
        if lower.contains("v1/responses") || lower.contains("responses api") || lower.contains("/responses") {
            answer = run(&responses_request(&model))?;
            if (200..300).contains(&answer.status) {
                if let Some(id) = &target.connection_id {
                    super::connection::remember_responses(id);
                }
            }
        }
    }
    if answer.status == 404 && !models.is_empty() {
        // The list was read and the question was answered "not found": the address is right, the model is not the service's.
        return Err(model_not_found(&model, models));
    }
    if !(200..300).contains(&answer.status) {
        // The list that was read is the dialog's choices whatever the failure was.
        // Which model was asked is said first (a failure of one model is not the key's).
        let error = naming_model(&asked, http_failure(&answer, &target.key));
        return Err(TestError { models, ..error });
    }
    let unlisted = !models.is_empty() && !models.iter().any(|m| *m == model);
    Ok(TestOk { model, millis: started.elapsed().as_millis() as u64, models, unlisted })
}

/// The test connection of Bedrock: one short question through `converse`, signed with the AWS credentials of the environment, the profile or its SSO login (read now).
fn test_bedrock(target: &TestTarget, checked: &super::connection::CheckedUrl, started: crate::clock::Instant) -> Result<TestOk, TestError> {
    use super::aws::{self, CredentialsError, SystemSource};
    // A connection has no model of its own (K0138): the test asks the first model the service is known by.
    let model = if target.model.trim().is_empty() { Service::Bedrock.builtin_models().first().copied().unwrap_or_default() } else { target.model.trim() };
    if model.is_empty() {
        return Err(TestError { models: Vec::new(), summary: "shell.ai.error.no-model", detail: String::new() });
    }
    let body = serde_json::json!({"messages": [{"role": "user", "content": [{"text": PING}]}], "inferenceConfig": {"maxTokens": 16}}).to_string();
    let now = crate::clock::unix_millis() / 1000;
    let region = aws::region_or_default(&target.region, &SystemSource);
    let request = aws::bedrock_request(checked, model, "converse", &region, body, false, now, &SystemSource).map_err(|e| match e {
        CredentialsError::NotFound(profile) => TestError { models: Vec::new(), summary: "shell.ai.error.aws-credentials", detail: profile },
        CredentialsError::SsoLoginNeeded(profile) => TestError { models: Vec::new(), summary: "shell.ai.error.aws-sso-login", detail: profile },
        CredentialsError::Network(why) => TestError { models: Vec::new(), summary: "shell.ai.error.network", detail: why },
    })?;
    let answer = run(&request)?;
    if !(200..300).contains(&answer.status) {
        return Err(naming_model(model, http_failure(&answer, "")));
    }
    Ok(TestOk { model: model.to_string(), millis: started.elapsed().as_millis() as u64, models: Vec::new(), unlisted: false })
}

#[cfg(any(test, feature = "scenarios"))]
#[allow(dead_code)]
pub mod fake {
    //! 127.0.0.1 の試験用のスタブ (a fake service): records what it is sent and answers from a script. Nothing leaves this computer.
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Debug)]
    pub struct Recorded {
        pub method: String,
        pub path: String,
        pub headers: Vec<(String, String)>,
        pub body: String,
    }

    /// What the fake answers for a path: status and body.
    pub type Script = Arc<dyn Fn(&Recorded) -> (u16, String, Vec<(String, String)>) + Send + Sync>;
    /// The same with a body of bytes (Bedrock's answer is binary).
    pub type BytesScript = Arc<dyn Fn(&Recorded) -> (u16, Vec<u8>, Vec<(String, String)>) + Send + Sync>;

    pub struct FakeAi {
        pub port: u16,
        pub requests: Arc<Mutex<Vec<Recorded>>>,
    }

    impl FakeAi {
        pub fn start(script: Script) -> Self {
            Self::start_bytes(Arc::new(move |r: &Recorded| {
                let (status, body, headers) = script(r);
                (status, body.into_bytes(), headers)
            }))
        }

        pub fn start_bytes(script: BytesScript) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            let port = listener.local_addr().expect("addr").port();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let log = requests.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let (script, log) = (script.clone(), log.clone());
                    std::thread::spawn(move || serve(stream, script, log));
                }
            });
            Self { port, requests }
        }

        pub fn url(&self) -> String {
            format!("http://127.0.0.1:{}", self.port)
        }

        pub fn count(&self) -> usize {
            self.requests.lock().unwrap().len()
        }

        pub fn all(&self) -> Vec<Recorded> {
            self.requests.lock().unwrap().clone()
        }
    }

    fn serve(mut stream: TcpStream, script: BytesScript, log: Arc<Mutex<Vec<Recorded>>>) {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        let head_end = loop {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            }
            if let Some(at) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
        };
        let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
        let mut lines = head.lines();
        let first = lines.next().unwrap_or("");
        let (method, path) = {
            let mut parts = first.split_whitespace();
            (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string())
        };
        let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
        let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0);
        while buffer.len() < head_end + length {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            }
        }
        let body = String::from_utf8_lossy(&buffer[head_end..]).into_owned();
        let recorded = Recorded { method, path, headers, body };
        log.lock().unwrap().push(recorded.clone());
        let (status, body, extra) = script(&recorded);
        let mut response = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
        for (k, v) in extra {
            response.push_str(&format!("{k}: {v}\r\n"));
        }
        response.push_str("\r\n");
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.write_all(&body);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::fake::*;
    use super::*;

    fn target(service: Service, url: &str, model: &str, key: &str) -> TestTarget {
        TestTarget { service, base_url: url.to_string(), model: model.to_string(), key: key.to_string(), region: String::new(), format: Default::default(), connection_id: None, max_seconds: 8 }
    }

    fn ok_script() -> Script {
        Arc::new(|r: &Recorded| {
            if r.path.contains("models") && r.method == "GET" {
                (200, r#"{"data":[{"id":"fake-b"},{"id":"fake-a"}]}"#.to_string(), vec![])
            } else {
                (200, r#"{"choices":[{"message":{"content":"OK"}}]}"#.to_string(), vec![])
            }
        })
    }

    /// K0146 Z8: a test sends only to this computer (the address check, and the stop for any other host).
    #[test]
    fn z8_ai_tests_never_leave_the_machine() {
        let _env = crate::test_env::settings_folder();
        for url in ["http://127.0.0.1:8080/v1", "http://localhost/v1/models", "http://[::1]:11434/x", "http://LOCALHOST:1/"] {
            assert!(goes_to_this_computer(url), "{url}");
        }
        for url in ["https://api.openai.com/v1", "http://127.0.0.1.evil.example/", "http://localhost@evil.example/", "http://evil.example/127.0.0.1", "http://10.0.0.1/", "localhost", ""] {
            assert!(!goes_to_this_computer(url), "{url}");
        }
        let stopped = std::panic::catch_unwind(|| refuse_remote_in_tests(&Request { method: "GET", url: "https://api.anthropic.com/v1/models".into(), headers: vec![], body: None, max_seconds: 1, stream: false }));
        assert!(stopped.is_err(), "a request to a service is stopped in a test");
        refuse_remote_in_tests(&Request { method: "GET", url: "http://127.0.0.1:1/".into(), headers: vec![], body: None, max_seconds: 1, stream: false });
        // Both places that start curl call it first.
        let chat = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ai/chat.rs")).unwrap();
        assert!(chat.contains("refuse_remote_in_tests(&request)"), "chat::run");
    }

    /// The config text puts address, key and body inside quotes with escapes (a quote or a line break in a value cannot add a setting).
    #[test]
    fn the_curl_configuration_cannot_be_broken_out_of_by_a_value() {
        let _env = crate::test_env::settings_folder();
        let request = Request { method: "POST", url: "http://x/a\"b".into(), headers: vec![("X".into(), "a\nurl = \"http://evil\"".into())], body: Some("{\"a\":\"\\n\"}".into()), max_seconds: 5, stream: false };
        let config = curl_config(&request);
        assert!(!config.lines().any(|l| l.starts_with("url = \"http://evil")), "{config}");
        assert_eq!(config.lines().filter(|l| l.starts_with("url = ")).count(), 1);
        assert!(config.contains("max-redirs = 0"));
    }

    /// C7 / K0138 A1 (the user's decision, Azure OpenAI v1): a list that is read is the test: the connection is told good with the list, and NO model is asked (not the first, not the one chosen: on Azure the list is the catalog,
    /// its first, `ada`, is no deployment, a 404). The key goes in the header the service wants (K6) and the list is the only request.
    #[test]
    fn a_read_list_is_the_test_and_no_model_is_asked() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.method == "GET" { (200, r#"{"data":[{"id":"ada"},{"id":"babbage"}]}"#.to_string(), vec![]) } else { (404, r#"{"error":{"code":"DeploymentNotFound","message":"The API deployment for this resource does not exist."}}"#.to_string(), vec![]) }
        }));
        for chosen in ["", "my-deployment", "ada"] {
            let before = fake.count();
            let ok = test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), chosen, "sk-test-AZ1")).unwrap_or_else(|e| panic!("A1 (chosen {chosen:?}): {e:?}"));
            assert_eq!(ok.models, ["ada", "babbage"], "C6: the choices come from the service's list");
            assert!(ok.model.is_empty(), "no model was asked");
            let requests = fake.all()[before..].to_vec();
            assert_eq!(requests.len(), 1, "chosen {chosen:?}: only the list was read: {requests:?}");
            assert_eq!((requests[0].method.as_str(), requests[0].path.as_str()), ("GET", "/v1/models"));
            assert!(requests[0].headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer sk-test-AZ1"), "K6");
        }
        // No key, no Authorization.
        let fake = FakeAi::start(ok_script());
        test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), "", "")).unwrap();
        assert!(!fake.all()[0].headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")), "no key, no Authorization");
    }

    /// K0138 A2: a service whose list cannot be read (none: a 404) is tested the old way, by one question to the model the connection is used with; a 404 for the question is the address's; with no model chosen there is nothing to test with.
    #[test]
    fn a_service_with_no_list_is_tested_by_the_question() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.method == "GET" { (404, "{}".to_string(), vec![]) } else if r.body.contains("my-deployment") { (200, r#"{"choices":[{"message":{"content":"OK"}}]}"#.to_string(), vec![]) } else { (404, "{}".to_string(), vec![]) }
        }));
        let url = format!("{}/v1", fake.url());
        let ok = test_connection(&target(Service::Compat, &url, "my-deployment", "sk-test-AZ2")).expect("asked");
        assert_eq!(ok.model, "my-deployment");
        assert!(ok.models.is_empty());
        assert_eq!(fake.all().iter().filter(|r| r.method == "POST").count(), 1, "one question");
        assert!(test_connection(&target(Service::Compat, &url, "other", "sk-test-AZ2")).is_err());
        assert!(test_connection(&target(Service::Compat, &url, "", "sk-test-AZ2")).is_err(), "no list and no model: nothing to test with");
    }

    /// A6: the settings page's test goes through `client::test_connection` (the only place that decides what a test asks), once, and hands over the model of the connection; nothing else of the AI has a test of its own.
    #[test]
    fn a_connection_is_tested_in_one_place() {
        let _env = crate::test_env::settings_folder();
        let page = include_str!("settings_page.rs");
        assert_eq!(page.matches("client::test_connection(").count(), 1, "the settings page tests once, through the client");
        assert!(page.contains("model: connection::last_model(&connection.id)"), "the page hands over the model of the connection");
        for (name, source) in [("panel", include_str!("panel.rs")), ("chat_ui", include_str!("chat_ui.rs")), ("models", include_str!("models.rs"))] {
            assert!(!source.contains("test_connection("), "{name}: no test of its own");
        }
    }

    /// K6: each service's header for the key; Gemini's is not in the address.
    #[test]
    fn ai229_auth_header_per_service() {
        let _env = crate::test_env::settings_folder();
        for (service, header, value_has) in [(Service::Claude, "x-api-key", "k-1"), (Service::Gemini, "x-goog-api-key", "k-1")] {
            let fake = FakeAi::start(Arc::new(|r: &Recorded| {
                if r.method == "GET" { (200, r#"{"data":[{"id":"m"}],"models":[{"name":"models/m"}]}"#.to_string(), vec![]) } else { (200, "{}".to_string(), vec![]) }
            }));
            // The fake is plain http on 127.0.0.1, which a Claude or Gemini address is not; the header is checked through the compat
            // address by the helper that makes them.
            let headers = auth_headers(service, "k-1");
            assert!(headers.iter().any(|(k, v)| k == header && v.contains(value_has)), "{service:?}");
            if service == Service::Claude {
                assert!(headers.iter().any(|(k, _)| k == "anthropic-version"));
            }
            assert!(!models_url(service, "https://h").contains("key="), "the key is never in an address");
            drop(fake);
        }
        let bearer = auth_headers(Service::OpenAi, "k-1");
        assert!(bearer.iter().any(|(k, v)| k == "Authorization" && v == "Bearer k-1"));
    }

    /// C8: 401 is told with the status and the service's code, and the key (even echoed by the service) is not in it.
    #[test]
    fn ai229_test_connection_401_message_box() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|_| (401, r#"{"error":{"message":"Incorrect API key provided: sk-test-SECRET99","code":"invalid_api_key"}}"#.to_string(), vec![])));
        let error = test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), "m", "sk-test-SECRET99")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.key");
        assert_eq!(error.detail, format!("HTTP 401 Unauthorized{}", crate::i18n::format("shell.ai.error.code", &[("code", &"invalid_api_key")])));
        assert!(!error.detail.contains("SECRET99"));
    }

    /// C9: the failures that are not 401 are told, none hangs.
    #[test]
    fn ai229_test_connection_failure_matrix() {
        let _env = crate::test_env::settings_folder();
        for (status, summary) in [(429, "shell.ai.error.rate-limit"), (500, "shell.ai.error.server"), (404, "shell.ai.error.not-found")] {
            let fake = FakeAi::start(Arc::new(move |_| (status, "{\"error\":{\"type\":\"x\"}}".to_string(), vec![])));
            let error = test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), "m", "k")).unwrap_err();
            assert_eq!(error.summary, summary, "{status}");
            assert!(error.detail.contains(&format!("HTTP {status}")), "{}", error.detail);
        }
        // A broken body with 200 is not an error of the list (no models), and the question decides.
        let fake = FakeAi::start(Arc::new(|r: &Recorded| (200, if r.method == "GET" { "not json".to_string() } else { "{}".to_string() }, vec![])));
        assert!(test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), "m", "k")).is_ok());
        // A closed port.
        let closed = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().port() };
        let error = test_connection(&target(Service::Compat, &format!("http://127.0.0.1:{closed}/v1"), "m", "k")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.unreachable", "{error:?}");
    }

    /// C9: a service that never answers is cut off at the time asked for.
    #[test]
    fn a_silent_service_times_out() {
        let _env = crate::test_env::settings_folder();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hold = std::thread::spawn(move || { let streams: Vec<_> = listener.incoming().take(1).flatten().collect(); std::thread::sleep(std::time::Duration::from_secs(4)); drop(streams); });
        let mut t = target(Service::Compat, &format!("http://127.0.0.1:{port}/v1"), "m", "k");
        t.max_seconds = 1;
        let started = crate::clock::Instant::now();
        let error = test_connection(&t).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.timeout", "{error:?}");
        assert!(started.elapsed().as_secs() < 4);
        let _ = hold.join();
    }

    /// D2: a 302 to another host is not followed (the trap saw no request).
    #[test]
    fn ai229_redirect_not_followed() {
        let _env = crate::test_env::settings_folder();
        let trap = FakeAi::start(Arc::new(|_| (200, "{}".to_string(), vec![])));
        let trap_url = format!("{}/stolen", trap.url());
        let fake = FakeAi::start(Arc::new(move |_| (302, String::new(), vec![("Location".to_string(), trap_url.clone())])));
        let error = test_connection(&target(Service::Compat, &format!("{}/v1", fake.url()), "m", "sk-test-R")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.redirect");
        assert_eq!(trap.count(), 0, "the key did not go to the other host");
    }

    /// D10: an address refused now is refused before anything is sent, also when the settings file holds it.
    #[test]
    fn ai229_url_rechecked_before_send() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(ok_script());
        for bad in ["http://example.com/v1", "https://user:pw@example.com", "ftp://x", ""] {
            let error = test_connection(&target(Service::Compat, bad, "m", "k")).unwrap_err();
            assert_eq!(error.summary, "shell.ai.error.address", "{bad}");
        }
        assert_eq!(fake.count(), 0);
    }

    /// K5: the key is not on curl's command line (the command made for a request has only `-q --config -`).
    #[test]
    fn ai229_key_not_in_process_args() {
        let _env = crate::test_env::settings_folder();
        let command = curl_command();
        let args: Vec<String> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-q", "--config", "-"]);
        assert_eq!(command.get_envs().count(), 0, "no variable is added to curl's environment");
    }

    /// K4: the redaction takes the key out of any text.
    #[test]
    fn ai229_error_text_never_has_key() {
        let _env = crate::test_env::settings_folder();
        assert_eq!(redact("bad key sk-test-ZZ9 given", "sk-test-ZZ9"), "bad key *** given");
        assert_eq!(redact("short", ""), "short");
    }

    #[test]
    fn the_models_of_each_service_are_read() {
        let _env = crate::test_env::settings_folder();
        assert_eq!(parse_models(Service::Gemini, r#"{"models":[{"name":"models/gemini-x"},{"name":"models/gemini-a"}]}"#), ["gemini-a", "gemini-x"]);
        assert_eq!(parse_models(Service::Claude, r#"{"data":[{"id":"claude-b"},{"id":"claude-a"},{"id":"claude-a"}]}"#), ["claude-a", "claude-b"]);
        assert!(parse_models(Service::OpenAi, "[]").is_empty());
    }

    /// The models list of each service by its own shape, for the fake: OpenAI and Claude `{"data":[{"id"}]}`, Gemini `{"models":[{"name":"models/x"}]}` (an embedding model that cannot chat among them).
    fn list_body(service: Service) -> String {
        match service {
            Service::Gemini => r#"{"models":[{"name":"models/gemini-new","supportedGenerationMethods":["generateContent"]},{"name":"models/embedding-x","supportedGenerationMethods":["embedContent"]},{"name":"models/gemini-other","supportedGenerationMethods":["generateContent","countTokens"]}]}"#.to_string(),
            _ => r#"{"data":[{"id":"new-model"},{"id":"other-model"}]}"#.to_string(),
        }
    }

    /// Gemini's list names a model that only answers the Interactions API: the test passes on the list (K0138: nothing is asked, so both stay among the choices; the chat's own 400 teaches `unusable_models`, AM2).
    #[test]
    fn gemini_interactions_only_models_are_left_out_and_the_test_passes() {
        let _env = crate::test_env::settings_folder();
        let list = r#"{"models":[{"name":"models/zz-agent-preview","supportedGenerationMethods":["generateContent","countTokens"]},{"name":"models/gemini-ok","supportedGenerationMethods":["generateContent"]}]}"#;
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, list.to_string(), vec![]) } else { (400, r#"{"error":{"code":400,"message":"This model only supports Interactions API.","status":"INVALID_ARGUMENT"}}"#.to_string(), vec![]) }));
        for remembered in ["", "zz-agent-preview"] {
            let ok = test_connection(&target(Service::Gemini, &fake.url(), remembered, "sk-test-IA1")).expect("passes");
            assert!(ok.model.is_empty(), "remembered {remembered:?}");
            assert_eq!(ok.models, ["gemini-ok", "zz-agent-preview"], "remembered {remembered:?}");
        }
        assert!(fake.all().iter().all(|r| r.method == "GET"), "no question");
    }

    /// K0138: a model the list does not have (an old name, an Azure deployment) does not fail the test: the list was read and nothing is asked; the choices are the service's list (Gemini's only the models that answer generateContent).
    #[test]
    fn a_name_the_list_does_not_have_does_not_fail_the_test() {
        let _env = crate::test_env::settings_folder();
        for service in [Service::OpenAi, Service::Claude, Service::Gemini, Service::Compat] {
            let body = list_body(service);
            let fake = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, body.clone(), vec![]) } else { (404, r#"{"error":{"message":"model not found","status":"NOT_FOUND"}}"#.to_string(), vec![]) }));
            let ok = test_connection(&target(service, &fake.url(), "old-model", "sk-test-NF1")).unwrap_or_else(|e| panic!("{service:?}: {e:?}"));
            let expected: Vec<&str> = if service == Service::Gemini { vec!["gemini-new", "gemini-other"] } else { vec!["new-model", "other-model"] };
            assert_eq!(ok.models, expected, "{service:?}");
            assert!(fake.all().iter().all(|r| r.method == "GET"), "{service:?}: nothing was asked");
        }
    }

    /// A failure of the question where there is no list (the key refused, a busy service) is the failure; a 404 when the list itself was not found is the address's. A list that is read is never contradicted by a question (K0138).
    #[test]
    fn a_failure_of_the_question_is_told_and_a_missing_list_is_the_address() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| if r.method == "GET" { (404, "{}".to_string(), vec![]) } else { (429, "{}".to_string(), vec![]) }));
        let error = test_connection(&target(Service::Compat, &fake.url(), "new-model", "")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.rate-limit");
        let gone = FakeAi::start(Arc::new(|_: &Recorded| (404, "{}".to_string(), vec![])));
        let error = test_connection(&target(Service::Compat, &gone.url(), "x", "")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.not-found");
        assert!(error.models.is_empty());
        let listed = FakeAi::start(Arc::new(|r: &Recorded| if r.method == "GET" { (200, list_body(Service::Claude), vec![]) } else { (429, "{}".to_string(), vec![]) }));
        assert!(test_connection(&target(Service::Compat, &listed.url(), "new-model", "")).is_ok(), "the list was read: good, whatever the question would say");
    }

    /// The "詳細" of a failed test is never empty: for every service and every kind of failure (no key, 401, 404, 503, 500 with no words, a server that is not there) the detail names the status, the code, the body's start or curl's
    /// reason, and a failure that says all in its summary (the key not set) has no empty "詳細：" line in the message.
    #[test]
    fn the_detail_of_a_failed_test_is_never_empty() {
        let _env = crate::test_env::settings_folder();
        let bodies = ["", "{}", "plain words from a proxy", r#"{"error":{"message":"nope","code":"c1"}}"#];
        for service in [Service::OpenAi, Service::Claude, Service::Gemini, Service::Compat] {
            for status in [401u16, 403, 404, 429, 500, 503] {
                for body in bodies {
                    for key in ["", "sk-test-DT1"] {
                        let fake = FakeAi::start(Arc::new(move |_: &Recorded| (status, body.to_string(), vec![])));
                        let error = test_connection(&target(service, &fake.url(), "m", key)).unwrap_err();
                        assert!(error.detail.contains(&format!("HTTP {status}")), "{service:?} {status} {body:?}: {}", error.detail);
                        assert!(!error.message().trim_end().ends_with("詳細：") && !error.message().trim_end().ends_with("Details:"), "{}", error.message());
                    }
                }
            }
            // A server that is not there: curl's own reason.
            let error = test_connection(&target(service, "http://127.0.0.1:1/v1", "m", "sk-test-DT1")).unwrap_err();
            assert!(!error.detail.trim().is_empty(), "{service:?}: {error:?}");
        }
        // The key not set (told before any request) says all in its summary: no empty detail line.
        let unset = TestError { models: Vec::new(), summary: "shell.ai.error.key-unset", detail: String::new() };
        assert_eq!(unset.message(), crate::i18n::text("shell.ai.error.key-unset").to_string());
    }

    /// A busy service (503, Google's "The model is overloaded") is asked again a few times: 503 then 200 is a connection; 503 every time is told as busy, in the service's own words, after the retries and no more.
    #[test]
    fn a_busy_service_is_asked_again_and_then_told() {
        let _env = crate::test_env::settings_folder();
        let asked = Arc::new(std::sync::Mutex::new(0usize));
        let counter = asked.clone();
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
            if r.method == "GET" {
                return (404, "{}".to_string(), vec![]);
            }
            let mut n = counter.lock().unwrap();
            *n += 1;
            if *n <= 1 { (503, r#"{"error":{"code":503,"message":"The model is overloaded.
 Please try again later.","status":"UNAVAILABLE"}}"#.to_string(), vec![]) } else { (200, r#"{"choices":[{"message":{"content":"OK"}}]}"#.to_string(), vec![]) }
        }));
        let ok = test_connection(&target(Service::Compat, &fake.url(), "new-model", "sk-test-BUSY1")).expect("the second send is answered");
        assert_eq!(ok.model, "new-model");
        assert_eq!(*asked.lock().unwrap(), 2, "asked again once");

        let always = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.method == "GET" { (404, "{}".to_string(), vec![]) } else { (503, r#"{"error":{"message":"The model is overloaded. sk-test-BUSY2","status":"UNAVAILABLE"}}"#.to_string(), vec![]) }
        }));
        let error = test_connection(&target(Service::Compat, &always.url(), "new-model", "sk-test-BUSY2")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.busy");
        assert!(error.detail.contains("HTTP 503") && error.detail.contains("The model is overloaded."), "{}", error.detail);
        assert!(!error.detail.contains("sk-test-BUSY2"), "the key is taken out: {}", error.detail);
        let sends = always.all().iter().filter(|r| r.method == "POST").count();
        assert_eq!(sends, 1 + BUSY_RETRIES, "the retries are few: {sends}");
        // 429 is not asked again, and its words are shown too.
        let limited = FakeAi::start(Arc::new(|r: &Recorded| if r.method == "GET" { (200, "{}".to_string(), vec![]) } else { (429, r#"{"error":{"message":"Quota exceeded"}}"#.to_string(), vec![]) }));
        let error = test_connection(&target(Service::Compat, &limited.url(), "m", "")).unwrap_err();
        assert_eq!(error.summary, "shell.ai.error.rate-limit");
        assert!(error.detail.contains("Quota exceeded"));
        assert_eq!(limited.all().iter().filter(|r| r.method == "POST").count(), 1);
    }

    /// A refusal that is the request's (400, 429, 503) says why in the service's own words, the key taken out (a 401 or 403 is not told: such a message may echo the key's start) (a 400 INVALID_ARGUMENT said only its code before: "Invalid JSON payload received. Unknown name additionalProperties").
    #[test]
    fn a_refusal_shows_the_services_own_words() {
        let _env = crate::test_env::settings_folder();
        for status in [400u32, 429, 503] {
            let answer = Answer { status, body: r#"{"error":{"code":400,"message":"Invalid JSON payload received. Unknown name \"additionalProperties\" at 'tools[0]'. sk-test-WORDS1","status":"INVALID_ARGUMENT"}}"#.to_string() };
            let error = http_failure(&answer, "sk-test-WORDS1");
            assert!(error.detail.contains("Unknown name \"additionalProperties\""), "{status}: {}", error.detail);
            assert!(error.detail.contains("INVALID_ARGUMENT") && !error.detail.contains("sk-test-WORDS1"), "{status}: {}", error.detail);
        }
    }

    /// Gemini gives its models by pages: all are read (the list is the test: nothing is asked).
    #[test]
    fn gemini_models_are_read_page_by_page() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.method == "GET" && r.path.contains("pageToken=p2") {
                (200, r#"{"models":[{"name":"models/gemini-b","supportedGenerationMethods":["generateContent"]}]}"#.to_string(), vec![])
            } else if r.method == "GET" {
                (200, r#"{"models":[{"name":"models/gemini-a","supportedGenerationMethods":["generateContent"]}],"nextPageToken":"p2"}"#.to_string(), vec![])
            } else {
                (404, "{}".to_string(), vec![])
            }
        }));
        let ok = test_connection(&target(Service::Gemini, &fake.url(), "gemini-old", "")).expect("the list is the test");
        assert_eq!(ok.models, ["gemini-a", "gemini-b"]);
    }

    /// The test connection of an OpenAI connection left to itself: a 400 that names Responses is asked again there, and the connection remembers it; chosen as Responses, it asks there at once.
    #[test]
    fn ai229_test_connection_falls_back_to_responses() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| {
            if r.path.ends_with("/chat/completions") {
                (400, r#"{"error":{"message":"only supported in v1/responses"}}"#.to_string(), vec![])
            } else if r.method == "GET" {
                (404, "{}".to_string(), vec![])
            } else {
                (200, r#"{"output":[]}"#.to_string(), vec![])
            }
        }));
        let mut t = target(Service::OpenAi, &format!("{}/v1", fake.url()), "m", "k");
        let ok = test_connection(&t).expect("falls back");
        assert_eq!(ok.model, "m");
        let paths: Vec<String> = fake.all().iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, ["/v1/models", "/v1/chat/completions", "/v1/responses"]);
        t.format = crate::ai::connection::ApiFormat::Responses;
        let before = fake.count();
        test_connection(&t).expect("responses");
        let paths: Vec<String> = fake.all()[before..].iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, ["/v1/models", "/v1/responses"]);
        // Chosen as Chat Completions, the 400 is the error.
        t.format = crate::ai::connection::ApiFormat::Chat;
        assert!(test_connection(&t).is_err());
    }

    /// Timing: a test connection against a server on this machine is fast. The steps are printed (`--nocapture`) so a slow machine shows where the time goes:
    /// one GET, one POST with a body, then the whole test connection (the list: a GET).
    #[test]
    fn ai229_test_connection_to_localhost_waits_for_nothing() {
        let _env = crate::test_env::settings_folder();
        let fake = FakeAi::start(Arc::new(|r: &Recorded| if r.method == "GET" { (200, r#"{"data":[{"id":"m"}]}"#.to_string(), vec![]) } else { (200, r#"{"choices":[]}"#.to_string(), vec![]) }));
        let t = target(Service::Compat, &format!("{}/v1", fake.url()), "m", "k");
        let timed = |request: Request| {
            let at = crate::clock::Instant::now();
            run(&request).unwrap();
            at.elapsed().as_millis()
        };
        let get = timed(Request { method: "GET", url: format!("{}/v1/models", fake.url()), headers: vec![], body: None, max_seconds: 8, stream: false });
        let post = timed(Request { method: "POST", url: format!("{}/v1/chat/completions", fake.url()), headers: vec![], body: Some("{\"a\":1}".into()), max_seconds: 8, stream: false });
        let all = test_connection(&t).unwrap().millis;
        eprintln!("TIMING get {get} ms; post {post} ms; test connection {all} ms");
        // Not a wall-clock limit (a loaded machine runs curl slowly, and a 1 s stall cannot be told from that by a time): what made a request wait is checked directly.
        // curl waits a second for the answer to `Expect: 100-continue` from a server that gives none, so a body goes with `Expect:` emptied and no request carries the header.
        let config = curl_config(&Request { method: "POST", url: format!("{}/v1/chat/completions", fake.url()), headers: vec![], body: Some("{\"a\":1}".into()), max_seconds: 8, stream: false });
        assert!(config.contains("header = \"Expect:\"\n"), "{config}");
        let sent = fake.requests.lock().unwrap().clone();
        assert!(sent.len() >= 3, "{} requests", sent.len());
        assert!(sent.iter().all(|r| !r.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("expect"))), "{sent:?}");
    }

    const ZERO_429: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota, please check your plan and billing details. * Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 0, model: gemini-aaa-flash","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaMetric":"generativelanguage.googleapis.com/generate_content_free_tier_requests","quotaId":"GenerateRequestsPerDayPerProjectPerModel-FreeTier","quotaDimensions":{"model":"gemini-aaa-flash"},"quotaValue":"0"}]}]}}"#;
    const MINUTE_429: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota. * Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 5, model: gemini-aaa-flash","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaId":"GenerateRequestsPerMinutePerProjectPerModel-FreeTier","quotaValue":"5"}]}]}}"#;

    /// (AM3, K0138) A zero-quota 429 is not met by the test any more: the list is read, nothing is asked, the test passes and every model stays among the choices (the send meets the 429 and goes on, am3/am4 of the send).
    #[test]
    fn gemini_zero_quota_429_does_not_fail_a_test_that_asks_no_model() {
        let _env = crate::test_env::settings_folder();
        assert!(is_quota_zero(ZERO_429) && !is_quota_zero(MINUTE_429));
        assert!(is_quota_zero(r#"{"error":{"message":"... limit: 0, model: x","status":"RESOURCE_EXHAUSTED"}}"#) && !is_quota_zero(r#"{"error":{"message":"... limit: 05, model: x","status":"RESOURCE_EXHAUSTED"}}"#));
        let list = r#"{"models":[{"name":"models/gemini-aaa-flash","supportedGenerationMethods":["generateContent"]},{"name":"models/gemini-bbb-flash","supportedGenerationMethods":["generateContent"]}]}"#;
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, list.to_string(), vec![]) } else { (429, ZERO_429.to_string(), vec![]) }));
        let ok = test_connection(&target(Service::Gemini, &fake.url(), "", "sk-test-Q0")).expect("the list is the test");
        assert_eq!(ok.models, ["gemini-aaa-flash", "gemini-bbb-flash"]);
        assert!(fake.all().iter().all(|r| r.method == "GET"), "nothing was asked");
    }

    /// (AM4, K0138) A per-minute 429 is not met by the test either (nothing is asked); the send says which model was asked (am3_am4 of the send).
    #[test]
    fn gemini_per_minute_429_does_not_fail_a_test_that_asks_no_model() {
        let _env = crate::test_env::settings_folder();
        let list = r#"{"models":[{"name":"models/gemini-aaa-flash","supportedGenerationMethods":["generateContent"]}]}"#;
        let fake = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, list.to_string(), vec![]) } else { (429, MINUTE_429.to_string(), vec![]) }));
        assert!(test_connection(&target(Service::Gemini, &fake.url(), "", "sk-test-Q5")).is_ok());
        assert_eq!(fake.all().iter().filter(|r| r.method == "POST").count(), 0);
    }

    /// K0138: a Gemini model that works only with the Computer Use tool is told by its 400 like the Interactions-only ones (the same function, so the test, the send and the panel learn it), and the models named for it are last in the default order.
    #[test]
    fn a_computer_use_only_gemini_model_is_one_that_cannot_be_used_for_the_chat() {
        let _env = crate::test_env::settings_folder();
        assert!(is_interactions_only(r#"{"error":{"code":400,"message":"This model requires the use of the Computer Use tool.","status":"INVALID_ARGUMENT"}}"#));
        assert!(is_interactions_only(r#"{"error":{"code":400,"message":"This model only supports Interactions API.","status":"INVALID_ARGUMENT"}}"#));
        assert!(!is_interactions_only(r#"{"error":{"code":400,"message":"Invalid JSON payload received.","status":"INVALID_ARGUMENT"}}"#));
        let ordered = ordered_models(Service::Gemini, vec!["gemini-2.5-computer-use-preview".into(), "gemini-3-flash".into()], &[]);
        assert_eq!(ordered.first().map(String::as_str), Some("gemini-3-flash"), "not the default");
        assert_eq!(model_to_ask(Service::Gemini, "", &["gemini-2.5-computer-use-preview".to_string(), "gemini-3-flash".to_string()], true, &[], ""), "gemini-3-flash");
    }

    /// (AM1, default) With no model chosen, Gemini's models with a free tier are asked first (Flash before Pro, image and speech models last), whatever the list's order.
    #[test]
    fn gemini_asks_a_free_tier_model_first() {
        let _env = crate::test_env::settings_folder();
        let mut list: Vec<String> = ["gemini-3.1-pro-preview", "gemini-3.1-flash-image", "gemini-3.5-flash-lite", "gemini-x-tts", "gemini-3.8-flash"].map(String::from).to_vec();
        assert_eq!(ordered_models(Service::Gemini, list.clone(), &["gemini-3.5-flash-lite".to_string()]).first().map(String::as_str), Some("gemini-3.8-flash"));
        list = ordered_models(Service::Gemini, list, &[]);
        assert_eq!(list, ["gemini-3.5-flash-lite", "gemini-3.8-flash", "gemini-3.1-pro-preview", "gemini-3.1-flash-image", "gemini-x-tts"]);
        assert_eq!(ordered_models(Service::OpenAi, vec!["b".into(), "a".into()], &[]), ["b", "a"], "the others keep the service's order");
    }

    /// (R4) The model asked is decided in one function (`ordered_models`), by the test connection and by the panel and the send (`models::choices`).
    #[test]
    fn one_function_orders_the_models() {
        let _env = crate::test_env::settings_folder();
        let (client, models) = (include_str!("client.rs").split("#[cfg(test)]\nmod tests").next().unwrap(), include_str!("models.rs"));
        assert_eq!(client.matches("gemini_free_first(").count(), 2, "its definition and the one call in ordered_models");
        assert!(client.contains("ordered_models(target.service") && models.contains("client::ordered_models("));
        assert!(!models.contains("gemini_free_first"));
        // The choice of the model (the chosen, else the variable's, else the first of the order) is one function too, for the test and for the panel and the send.
        assert_eq!(client.matches("model_to_ask(").count(), 2, "its definition and the test connection's use");
        assert!(models.contains("client::model_to_ask(") && !models.contains(".first()") && !models.contains("list.first"), "the panel and the send take it from there");
    }

    /// (R1, R3) The key field is made in one place (`key_field`), and every way to open the editor goes through `ai_edit_open`, which builds the field's start with `key_field_start`.
    #[test]
    fn the_key_field_is_made_in_one_place_and_every_entry_opens_the_same_editor() {
        let _env = crate::test_env::settings_folder();
        let page = include_str!("settings_page.rs");
        assert_eq!(page.matches("set_masked(").count(), 2, "both in key_field: a secret from the start (K0401), then dots or the text");
        assert_eq!(page.matches("AiEdit {").count(), 2, "its definition and the one place it is made");
        assert_eq!(page.matches("KEY_PLACEHOLDER.to_string()").count(), 2, "the dots: key_field_start and the eye");
        assert_eq!(page.matches("key_field_start(").count(), 2, "its definition and the one use in ai_edit_open");
        assert_eq!(page.matches("key_place_again(").count(), 1, "what is saved is read in one place, for the field's start");
        for entry in ["settings-ai-add-empty", "enter"] {
            assert!(page.contains(entry));
        }
        assert!(!page.contains("fn ai_edit_open_") && !page.contains("ai_edit_open_row"), "no other opener");
    }

    /// (R2) The dots that stand for a saved key are one constant of twelve bullets; no other bullet text for a key is written in the AI sources.
    #[test]
    fn the_dots_are_one_constant() {
        let _env = crate::test_env::settings_folder();
        use super::super::settings_page::KEY_PLACEHOLDER;
        assert_eq!(KEY_PLACEHOLDER.chars().count(), 12);
        assert!(KEY_PLACEHOLDER.chars().all(|c| c == '\u{2022}'));
        for (name, text) in [("settings_page.rs", include_str!("settings_page.rs")), ("panel.rs", include_str!("panel.rs")), ("connection.rs", include_str!("connection.rs"))] {
            assert!(!text.contains('\u{25cf}'), "{name}: another kind of dot");
            assert!(text.matches("\u{2022}\u{2022}").count() <= 1, "{name}: the bullets are written once");
        }
    }

    /// (R5) What says a Gemini model cannot be used for the chat (a 400 that names the Interactions API) is one function, `is_interactions_only`; the other files call it and do not repeat its words.
    #[test]
    fn the_interactions_only_rule_is_one_function() {
        let _env = crate::test_env::settings_folder();
        for (name, text) in [("chat.rs", include_str!("chat.rs")), ("panel.rs", include_str!("panel.rs")), ("models.rs", include_str!("models.rs")), ("connection.rs", include_str!("connection.rs"))] {
            assert!(!text.to_ascii_lowercase().contains("only supports interactions"), "{name} repeats the words");
        }
        assert!(include_str!("chat.rs").contains("client::is_interactions_only("));
    }

    /// (AM11) Every failure status of every service that is asked over HTTP has its own message (none falls to the unknown one), and the detail says the status.
    #[test]
    fn every_failure_status_of_every_service_has_its_own_message() {
        let _env = crate::test_env::settings_folder();
        for service in [Service::OpenAi, Service::Claude, Service::Gemini, Service::Compat] {
            for (status, summary) in [(401u16, "shell.ai.error.key"), (403, "shell.ai.error.key"), (404, "shell.ai.error.not-found"), (429, "shell.ai.error.rate-limit"), (500, "shell.ai.error.server"), (503, "shell.ai.error.busy")] {
                let fake = FakeAi::start(Arc::new(move |_: &Recorded| (status, "{}".to_string(), vec![])));
                let error = test_connection(&target(service, &fake.url(), "m", "sk-test-AM11")).unwrap_err();
                assert_eq!(error.summary, summary, "{service:?} {status}");
                assert!(error.detail.contains(&format!("HTTP {status}")), "{service:?} {status}: {}", error.detail);
            }
        }
    }
}
