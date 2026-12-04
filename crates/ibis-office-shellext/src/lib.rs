// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Explorer's thumbnail (`IThumbnailProvider`) and preview pane (`IPreviewHandler`) for ibisOffice's files (K0106; design:
//! `tasks/doc/design/K0106-explorer-preview.md`).
//!
//! The DLL is small on purpose: it holds the COM objects and the registration, and nothing of the renderer. The stream Explorer hands over
//! is written to a temporary file and `ibisOffice.exe --export png --range 1 --width <cx>` draws the first page (with a time limit, and the
//! process is always ended), so a drawing that fails or hangs stays out of Explorer. The DLL is registered per user (HKCU): [`register`]
//! (also used by the settings page of the app) and the standard `DllRegisterServer`.
#![cfg(windows)]
// Explorer's DLL: native only, never built for the web (the std clock is fine here).
#![allow(clippy::disallowed_methods)]

mod com;
pub mod register;
pub mod render;

pub use render::{extension_of, sniff_extension};
