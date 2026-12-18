// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #392: counters of what the window redraws and rebuilds, so that a report of a slow window ("the CPU stays high after typing") can be measured on the reporter's own machine.
//! With the environment variable `IBIS_FRAME_STATS=1` a line is written to the standard error once a second (the counts of that second: `frame`, the editor's draws; the other names are where a
//! draw's work was asked for); the counters only add one to a number when it is not set, and a test turns them on with `enable`.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_family = "wasm"))]
use std::sync::OnceLock;

static ENABLED: AtomicBool = AtomicBool::new(false);
static COUNTS: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());
#[cfg(not(target_family = "wasm"))]
static STARTED: OnceLock<()> = OnceLock::new();

/// Whether the counters count (`IBIS_FRAME_STATS` is set, or a test called `enable`).
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Turn the counters on (a test's), and start nothing else.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

/// Read the environment once (the application's start): with `IBIS_FRAME_STATS` set the counters count and a thread writes the counts of each second to the standard error.
#[cfg(not(target_family = "wasm"))]
pub fn start_from_environment() {
    if std::env::var_os("IBIS_FRAME_STATS").is_none() {
        return;
    }
    enable();
    STARTED.get_or_init(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let line = take();
            if !line.is_empty() {
                eprintln!("frame-stats {line}");
            }
        });
    });
}

#[cfg(target_family = "wasm")]
pub fn start_from_environment() {}

/// One more of `name` (nothing when the counters are off).
pub fn count(name: &'static str) {
    if enabled() {
        *COUNTS.lock().unwrap().entry(name).or_insert(0) += 1;
    }
}

/// The counts since the last call as `name=n name=n`, and back to zero.
pub fn take() -> String {
    let mut counts = COUNTS.lock().unwrap();
    let line = counts.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
    counts.clear();
    line
}

/// The count of `name` since the last `take` (for the tests).
pub fn get(name: &'static str) -> u64 {
    COUNTS.lock().unwrap().get(name).copied().unwrap_or(0)
}

/// A line to the standard error when the counters are on (what a measurement of the window needs to know of its own input: where a press landed).
pub fn note(line: impl FnOnce() -> String) {
    if enabled() {
        eprintln!("frame-stats note {}", line());
    }
}
