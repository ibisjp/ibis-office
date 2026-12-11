// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one lock of the tests that set or read the settings folder (`IBIS_SETTINGS_DIR`).
//!
//! The variable is the process's, and the lib tests run on parallel threads: a test that sets (or removes) it while another reads settings makes the reader
//! stop in the guard of `ibis_office_base::settings` ("the user's own folder is refused under test"). Every place that sets the variable and every test
//! that reads settings (a send, a test of a connection, a limit) takes THIS lock through [`settings_folder`], and holds the guard to the end of the test;
//! the variable is set only while the guard lives and is removed when it is dropped, so a reader without the lock is found at once.
//! The lock is not re-entrant: a test holds one guard, and calls nothing that takes it again.

use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());

/// The folder of the tests' settings (inside `target/`, never the user's).
pub(crate) fn folder() -> std::path::PathBuf {
    std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-settings-262"))
}

/// The lock held, and the variable set to the tests' folder.
pub(crate) struct Folder {
    _guard: MutexGuard<'static, ()>,
}

/// Takes the lock and points `IBIS_SETTINGS_DIR` at the tests' folder; the settings are the tests' own while the guard lives.
pub(crate) fn settings_folder() -> Folder {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder();
    let _ = std::fs::create_dir_all(&dir);
    // SAFETY: every place that sets or removes this variable in the tests holds the lock above.
    unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
    Folder { _guard: guard }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: the lock is still held (the field is dropped after this).
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
    }
}
