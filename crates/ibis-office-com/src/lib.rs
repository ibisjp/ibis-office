// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Standalone Windows local COM Automation server (`ibis-office-com.exe`, ProgID
//! `ibisOffice.Application`; GitHub issue #252 D7).
//!
//! Separated into its own binary crate so `ibisOffice.exe` never links COM server code (0-byte
//! main executable overhead, strict RT1/RT2 isolation). Non-Windows targets compile cleanly with
//! only the platform-neutral `automation` and `registry` modules.

pub mod automation;
#[cfg(windows)]
pub mod com_server;
pub mod registry;
