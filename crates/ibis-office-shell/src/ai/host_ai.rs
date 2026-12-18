// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The AIアシスタント through the host (K0110, design `tasks/doc/design/229-ai-assistant.md` 11). In the browser the host (ibisWorks) stands in for the AI service: it says whether this
//! user may use it (`aiGetStatus`), and takes the conversation (`aiStreamChat`). The user chooses no connection and the browser holds no key.

use std::rc::Rc;

use gpui_kit::Context;

use crate::editor::BaseEditor;
use crate::host::{self, HostBridge};

use super::chat::{ChatMsg, Stream};
use super::client::TestError;
use super::host_chat::{self, Abort, HostChat, HostRequest, HostSink};
use super::tools::ToolDef;

/// The host gave the two functions and says this user may use the AIアシスタント.
pub fn available() -> bool {
    let caps = host::capabilities();
    host::is_connected() && caps.ai_get_status && caps.ai_stream_chat && host::ai_status().is_some_and(|s| s.enabled)
}

/// The name the panel shows (the host's `label`).
pub fn label() -> Option<String> {
    host::ai_status().and_then(|s| s.label)
}

/// Where the conversation goes, as the panel tells it (the host's `destination`).
pub fn destination() -> Option<String> {
    host::ai_status().and_then(|s| s.destination)
}

/// The most characters of one send the host allows.
pub fn max_chars() -> Option<usize> {
    host::ai_status().and_then(|s| s.max_chars)
}

fn bridge() -> Option<Rc<dyn HostBridge>> {
    host::bridge_with(|c| c.ai_stream_chat)
}

struct Via(Rc<dyn HostBridge>);

impl HostChat for Via {
    fn start(&self, request: HostRequest, sink: HostSink) -> Abort {
        self.0.ai_stream_chat(request, sink)
    }
}

/// Send the conversation through the host.
pub fn start(messages: &[ChatMsg], tools: &[ToolDef], guide: &str) -> Result<Stream, TestError> {
    let Some(bridge) = bridge() else {
        return Err(TestError { models: Vec::new(), summary: "shell.ai.error.host-disabled", detail: String::new() });
    };
    host_chat::start_with(&Via(bridge), max_chars(), messages, tools, guide)
}

impl BaseEditor {
    /// For the browser tests (`scripts/test-web-browser.mjs`, the `web-test` build): drive the AIアシスタント's panel without clicking on the canvas. `op` is `open` (the panel is shown),
    /// `send` (`arg` is what is typed; it is sent), `stop`, `apply` / `reject` (the 変更案), or `state` (JSON of what the panel holds). Answers the state after the operation.
    #[doc(hidden)]
    pub fn ai_test_op(&mut self, op: &str, arg: &str, window: &mut gpui_kit::Window, cx: &mut Context<Self>) -> String {
        match op {
            "open" => {
                if self.ai_panel.is_none() || !self.sidebar_open {
                    self.toggle_ai_panel(window, cx);
                }
            }
            "send" => {
                if let Some(panel) = self.ai_panel.as_ref() {
                    let words = arg.to_string();
                    panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
                    self.ai_send(window, cx);
                }
            }
            "stop" => self.ai_stop(cx),
            "apply" => self.ai_apply_proposal(cx),
            "reject" => self.ai_reject_proposal(cx),
            "apply_mode" => {
                let mode = if arg == "auto" { super::connection::ApplyMode::Auto } else { super::connection::ApplyMode::Ask };
                super::connection::set_apply_mode(mode);
            }
            _ => {}
        }
        let messages: Vec<serde_json::Value> = self.ai_chat.messages.iter().map(|m| serde_json::json!({"role": format!("{:?}", m.role).to_lowercase(), "text": m.text, "calls": m.calls.iter().map(|c| c.name.clone()).collect::<Vec<_>>()})).collect();
        serde_json::json!({
            "available": available(),
            "open": self.ai_panel.is_some(),
            "busy": self.ai_chat.is_busy(),
            "messages": messages,
            "error": self.ai_chat.error().map(|e| e.summary),
            "proposal": self.ai_chat.proposal().map(|p| p.lines()),
            "hostNotice": self.ai_chat.host_notice,
        })
        .to_string()
    }

    /// Ask the host whether the AIアシスタント is for this user (when a document is loaded, and the panel's entries follow the answer). A host without the functions is not asked.
    pub fn host_refresh_ai(&mut self, cx: &mut Context<Self>) {
        let caps = host::capabilities();
        if !host::is_connected() || !(caps.ai_get_status && caps.ai_stream_chat) {
            return;
        }
        let Some(bridge) = host::bridge_with(|c| c.ai_get_status) else { return };
        cx.spawn(async move |this, cx| {
            let status = bridge.ai_get_status().await.ok();
            host::set_ai_status(status);
            this.update(cx, |this, cx| {
                if !available() {
                    this.ai_panel = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
