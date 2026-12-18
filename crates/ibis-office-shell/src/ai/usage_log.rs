// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Opt-in AI API usage metering log (K0262 R7): appends one JSONL line per AI HTTP request
//! when `IBIS_AI_USAGE_LOG=<path>` is set. Records ONLY model name, HTTP status, outcome,
//! token usage counts (`usageMetadata`), and Google Search execution counts — NEVER API keys,
//! prompt text, document content, tool arguments, query strings, or `thoughtSignature` values.

#![cfg_attr(target_family = "wasm", allow(dead_code))]

use std::collections::BTreeSet;
use serde_json::Value;

use super::connection::Service;

/// Environment variable that enables opt-in usage metering (unset/empty = disabled, no file created).
pub const USAGE_LOG_ENV: &str = "IBIS_AI_USAGE_LOG";

/// Accumulated token usage and server-side search counts for one streaming request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsageSnapshot {
    pub prompt_token_count: u64,
    pub candidates_token_count: u64,
    pub thoughts_token_count: u64,
    pub cached_content_token_count: u64,
    pub tool_use_prompt_token_count: u64,
    pub total_token_count: u64,
    pub grounding_search_queries: usize,
    pub server_search_calls: usize,
    seen_queries: BTreeSet<String>,
}

impl UsageSnapshot {
    /// Inspect one SSE JSON event and update token counts and search counts (no text/queries retained in output).
    pub fn feed_event(&mut self, service: Service, value: &Value) {
        match service {
            Service::Gemini => self.feed_gemini(value),
            Service::OpenAi | Service::Compat => self.feed_openai(value),
            Service::Claude => self.feed_claude(value),
            Service::Bedrock => {}
        }
    }

    fn feed_gemini(&mut self, value: &Value) {
        if let Some(u) = value.get("usageMetadata") {
            let take = |k: &str, dst: &mut u64| {
                if let Some(n) = u.get(k).and_then(Value::as_u64) {
                    *dst = (*dst).max(n);
                }
            };
            take("promptTokenCount", &mut self.prompt_token_count);
            take("candidatesTokenCount", &mut self.candidates_token_count);
            take("thoughtsTokenCount", &mut self.thoughts_token_count);
            take("cachedContentTokenCount", &mut self.cached_content_token_count);
            take("toolUsePromptTokenCount", &mut self.tool_use_prompt_token_count);
            take("totalTokenCount", &mut self.total_token_count);
        }
        if let Some(queries) = value.pointer("/candidates/0/groundingMetadata/webSearchQueries").and_then(Value::as_array) {
            for q in queries.iter().filter_map(Value::as_str) {
                if !q.is_empty() && self.seen_queries.len() < 1_024 {
                    self.seen_queries.insert(q.to_string());
                }
            }
            self.grounding_search_queries = self.seen_queries.len();
        }
        if let Some(parts) = value.pointer("/candidates/0/content/parts").and_then(Value::as_array) {
            for part in parts {
                if let Some(tc) = part.get("toolCall").and_then(Value::as_object) {
                    let is_search = tc
                        .get("toolType")
                        .or_else(|| tc.get("name"))
                        .and_then(Value::as_str)
                        .is_some_and(|s| s.to_ascii_lowercase().contains("search"));
                    if is_search {
                        let batch = tc
                            .get("args")
                            .and_then(|a| a.get("queries"))
                            .and_then(Value::as_array)
                            .map(|a| a.len().max(1))
                            .unwrap_or(1);
                        self.server_search_calls = self.server_search_calls.saturating_add(batch);
                    }
                }
            }
        }
    }

    fn feed_openai(&mut self, value: &Value) {
        let u = value.get("usage").or_else(|| value.pointer("/response/usage"));
        if let Some(u) = u {
            if let Some(n) = u.get("prompt_tokens").or_else(|| u.get("input_tokens")).and_then(Value::as_u64) {
                self.prompt_token_count = self.prompt_token_count.max(n);
            }
            if let Some(n) = u.get("completion_tokens").or_else(|| u.get("output_tokens")).and_then(Value::as_u64) {
                self.candidates_token_count = self.candidates_token_count.max(n);
            }
            if let Some(n) = u.pointer("/completion_tokens_details/reasoning_tokens").or_else(|| u.pointer("/output_tokens_details/reasoning_tokens")).and_then(Value::as_u64) {
                self.thoughts_token_count = self.thoughts_token_count.max(n);
            }
            if let Some(n) = u.pointer("/prompt_tokens_details/cached_tokens").or_else(|| u.pointer("/input_tokens_details/cached_tokens")).and_then(Value::as_u64) {
                self.cached_content_token_count = self.cached_content_token_count.max(n);
            }
            if let Some(n) = u.get("total_tokens").and_then(Value::as_u64) {
                self.total_token_count = self.total_token_count.max(n);
            }
        }
    }

    fn feed_claude(&mut self, value: &Value) {
        let u = value.get("usage").or_else(|| value.pointer("/message/usage"));
        if let Some(u) = u {
            if let Some(n) = u.get("input_tokens").and_then(Value::as_u64) {
                self.prompt_token_count = self.prompt_token_count.max(n);
            }
            if let Some(n) = u.get("output_tokens").and_then(Value::as_u64) {
                self.candidates_token_count = self.candidates_token_count.max(n);
            }
            if let Some(n) = u.get("cache_read_input_tokens").and_then(Value::as_u64) {
                self.cached_content_token_count = self.cached_content_token_count.max(n);
            }
            self.total_token_count = self.prompt_token_count.saturating_add(self.candidates_token_count);
        }
    }

    /// Effective Google Search execution count (max of grounding queries and server-side search calls).
    pub fn google_search_count(&self) -> usize {
        self.grounding_search_queries.max(self.server_search_calls)
    }

    /// Serialize one privacy-safe JSONL record (no API keys, prompt text, tool args, queries, or signatures).
    pub fn to_jsonl(&self, time: &str, service: Service, model: &str, status: u32, outcome: &str) -> String {
        let svc = match service {
            Service::OpenAi => "openai",
            Service::Claude => "claude",
            Service::Gemini => "gemini",
            Service::Bedrock => "bedrock",
            Service::Compat => "compat",
        };
        serde_json::json!({
            "timestamp": time,
            "service": svc,
            "model": model,
            "status": status,
            "outcome": outcome,
            "promptTokenCount": self.prompt_token_count,
            "candidatesTokenCount": self.candidates_token_count,
            "thoughtsTokenCount": self.thoughts_token_count,
            "cachedContentTokenCount": self.cached_content_token_count,
            "toolUsePromptTokenCount": self.tool_use_prompt_token_count,
            "totalTokenCount": self.total_token_count,
            "googleSearchCount": self.google_search_count(),
            "groundingSearchQueries": self.grounding_search_queries,
            "serverSearchCalls": self.server_search_calls,
        })
        .to_string()
    }
}

/// Append one usage JSONL line to `IBIS_AI_USAGE_LOG` when set (opt-in; no-op when unset or on wasm).
#[cfg(not(target_family = "wasm"))]
pub fn record(service: Service, model: &str, status: u32, outcome: &str, snapshot: &UsageSnapshot) {
    let Some(path) = std::env::var_os(USAGE_LOG_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    let path = std::path::PathBuf::from(path);
    let now = crate::clock::local_now();
    let time = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", now.year, now.month, now.day, now.hour, now.minute, now.second);
    let line = snapshot.to_jsonl(&time, service, model, status, outcome);
    if let Err(err) = append_line(&path, &line) {
        log::warn!("failed to write AI usage log: {err}");
    }
}

#[cfg(target_family = "wasm")]
pub fn record(_service: Service, _model: &str, _status: u32, _outcome: &str, _snapshot: &UsageSnapshot) {}

#[cfg(not(target_family = "wasm"))]
fn append_line(path: &std::path::Path, line: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}
