// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a press of a menu line actually did, written down for a test (K0283, `tasks/doc/test-design/K0283-menu-layout.md` 7): the edits the
//! document executed (`Document::execute`, `amend_last`, `undo`, `redo`, with their commands), and what the shell asked of the system at its
//! one place for each (a "save as" path asked for). Off (one atomic load) unless a test turns it on; the recorder keeps the lines until taken.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Start or stop writing down (stopping drops what was not taken).
pub fn set_on(on: bool) {
    ON.store(on, Ordering::SeqCst);
    if !on {
        LINES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Whether a test is writing down.
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Write down `what` (made only when on).
pub fn record(what: impl FnOnce() -> String) {
    if is_on() {
        let line = what();
        LINES.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
}

/// What was written down since the last call, taken out.
pub fn take() -> Vec<String> {
    std::mem::take(&mut *LINES.lock().unwrap_or_else(|e| e.into_inner()))
}
