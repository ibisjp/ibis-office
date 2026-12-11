// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The way in to the open folder's files for the AI Assistant's `app_list_folder_files` and `app_get_folder_file` (GitHub issue #283; design `tasks/doc/design/283-okf-folder.md`).
//!
//! This module is only the socket, in the same form as `assistant_access`: the Assistant (`ai/`, #229) implements [`FolderPort`] and registers it once with [`register`];
//! whoever lists or reads the open folder goes through [`list`] and [`read`] on the UI thread. Without a registered port, every call answers `folder_unavailable`.
//! What the port does with OKF (knowledge items by `type`, links by a file or the folder's root, Wiki links) is in `ibis_formats::okf`.

use std::rc::Rc;

use gpui_kit::{App, Global};
use serde_json::Value;

/// Why the folder cannot be listed or read: a code (`folder_unavailable`, `no_such_file`, `not_allowed_path`, `ambiguous_link`, `invalid_argument`) and a message.
pub type Refused = (&'static str, String);

/// What the Assistant's folder tools give. Every method runs on the UI thread.
pub trait FolderPort {
    /// `app_list_folder_files`: the files of the open folder whose path contains `query` (or, for `type:<kind>`, whose OKF knowledge item has that type), 50 from `offset`.
    /// Answers `{"files": [...], "next": <offset or null>}`.
    fn list(&self, cx: &mut App, query: &str, offset: usize) -> Result<Value, Refused>;
    /// `app_get_folder_file`: the file `path` of the open folder. With `from` (a file of the folder), `path` is an OKF URI reference (relative to `from`, or `/…` from the folder's root)
    /// or a Wiki link (`[[name]]`, `[[folder/name]]`), resolved by `ibis_formats::okf::reference_path`; it never leaves the folder.
    fn read(&self, cx: &mut App, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused>;
}

struct Registered(Rc<dyn FolderPort>);

impl Global for Registered {}

/// The Assistant registers its port (once, when it is set up; a second call replaces the first).
pub fn register(cx: &mut App, port: Rc<dyn FolderPort>) {
    cx.set_global(Registered(port));
}

fn port(cx: &App) -> Result<Rc<dyn FolderPort>, Refused> {
    cx.try_global::<Registered>().map(|r| r.0.clone()).ok_or(("folder_unavailable", "the open folder cannot be reached from the AI Assistant".to_string()))
}

pub fn list(cx: &mut App, query: &str, offset: usize) -> Result<Value, Refused> {
    port(cx)?.list(cx, query, offset)
}

pub fn read(cx: &mut App, path: &str, from: Option<&str>, offset: usize, limit: usize) -> Result<Value, Refused> {
    port(cx)?.read(cx, path, from, offset, limit)
}
