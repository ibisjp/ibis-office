// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How a run without a window ends (`--export`, `--check`, `--mcp`, the scenario tests): K0371.
//!
//! On Windows the process ends without the DLLs' detach. After a run that drew with the GPU (a page of a PDF, a screenshot) the Intel graphics driver (igd10um64xe.dll) can spin in its
//! detach: a scenario run stayed at 100% of a processor for 6 hours after its last line (2026-12), and its exe could not be linked again. When a run ends its files are written and closed;
//! the detach has nothing of ours to do.

use std::io::Write as _;

/// Ends the process with `code`, what was printed written out first.
pub fn now(code: i32) -> ! {
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(process: isize, code: u32) -> i32;
        }
        // SAFETY: ends this process only.
        unsafe {
            TerminateProcess(GetCurrentProcess(), code as u32);
        }
    }
    std::process::exit(code)
}

/// Runs `work` and ends the process with the code it gives; when it panics (the message is printed by then), with 101, the code Rust ends with.
pub fn after(work: impl FnOnce() -> i32) -> ! {
    now(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(101))
}
