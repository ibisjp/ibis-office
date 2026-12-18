// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first start of a program that was just built takes tens of seconds on Windows (32 s, then 0.03 s at every later start, 2026-12-16), and that is nothing of the program's own speed. The
//! tests that start a program and hold it to a time call `warm` before the first start they measure. Their own limits stay as they are.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Far over the 32 s measured: a program that has not ended by then hangs.
const LIMIT: Duration = Duration::from_secs(120);

/// Starts `program` once with `argument` (one that prints and ends) and waits for its end. Once for each test process: the other tests of it wait here, so no measured start runs beside it.
pub fn warm(program: &str, argument: &str) {
    static DONE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    DONE.get_or_init(|| {
        let started = Instant::now();
        let mut child = Command::new(program).arg(argument).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("the program starts");
        while child.try_wait().expect("the program's state").is_none() {
            if started.elapsed() > LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the first start of {program} {argument} has not ended in {LIMIT:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        eprintln!("the first start of {program} {argument}: {:?}", started.elapsed());
    });
}
