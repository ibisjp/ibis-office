// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The running app's end of the link that `ibisOffice --mcp --running-app` and `--call` use to read and edit the documents of its windows, unsaved changes and all
//! (GitHub issue #159; design `tasks/doc/design/159-gui-socket.md`). The transport (a named pipe for the user alone, or a Unix socket in the user's own folder) is
//! `ibis_mcp::live_link`; a call comes in on a thread of its own and is made here, on the UI thread, in one update of the app (`ibisOffice_shell::live_access`).

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::App;
use crate::live_windows::AppWindows;
use ibis_doc_service::{LiveHost, LivePolicy, ToolError};
use serde_json::Value;

/// How long a client waits for the UI thread (a window that is busy loading or saving does not answer meanwhile).
const UI_WAIT: Duration = Duration::from_secs(120);

struct Call {
    policy: LivePolicy,
    name: String,
    args: Value,
    reply: std::sync::mpsc::Sender<Result<Value, ToolError>>,
}

/// Start answering the link (once, from the app's start). Another ibisOffice that already answers is left to it.
pub(crate) fn start(cx: &mut App) {
    let Some(endpoint) = ibis_mcp::Endpoint::of_user() else { return };
    let (sender, mut receiver) = futures::channel::mpsc::unbounded::<Call>();
    let sender = std::sync::Mutex::new(sender);
    let handler: Arc<ibis_mcp::LiveHandler> = Arc::new(move |policy, name, args| {
        let (reply, answer) = std::sync::mpsc::channel();
        let call = Call { policy, name: name.to_string(), args: args.clone(), reply };
        if sender.lock().map(|s| s.unbounded_send(call).is_err()).unwrap_or(true) {
            return Err(ToolError::new("no_running_app", "the app is closing"));
        }
        answer.recv_timeout(UI_WAIT).unwrap_or_else(|_| Err(ToolError::new("timeout", "the window did not answer in time (is it busy?)")))
    });
    match ibis_mcp::serve_live_link(&endpoint, handler) {
        Ok(()) => {
            let exporter = std::env::current_exe().ok();
            cx.spawn(async move |cx| {
                use futures::StreamExt;
                let mut host = LiveHost::new(ibis_mcp::VERSION, exporter);
                while let Some(call) = receiver.next().await {
                    // A copy of a window's document is written on another thread, the window showing the box of a save (K0200 D10); any other call is made in one update.
                    let result = match crate::live_windows::SavingWindow::of_call(&call.name, &call.args) {
                        Some((id, target)) => match cx.update(|cx| ibis_office_shell::live_access::begin_save(cx, &id, &target)) {
                            Ok(save) => {
                                let progress = save.progress.clone();
                                let mut docs = crate::live_windows::SavingWindow::new(&id, save);
                                let Call { policy, name, args, reply } = call;
                                let (back, result) = cx.background_executor().spawn(async move {
                                    let result = progress.run(|| host.call(&mut docs, policy, &name, &args));
                                    (host, result)
                                }).await;
                                host = back;
                                cx.update(|cx| ibis_office_shell::live_access::end_save(cx, &id));
                                reply.send(result).ok();
                                continue;
                            }
                            Err((code, message)) => Err(ToolError::new(code, message)),
                        },
                        None => cx.update(|cx| host.call(&mut AppWindows(cx), call.policy, &call.name, &call.args)),
                    };
                    call.reply.send(result).ok();
                }
            })
            .detach();
            cx.on_app_quit(move |_| {
                ibis_mcp::stop_live_link(&endpoint);
                async {}
            })
            .detach();
        }
        Err(error) => log::info!("the link for --running-app is served by another ibisOffice, or cannot be made: {error}"),
    }
}
