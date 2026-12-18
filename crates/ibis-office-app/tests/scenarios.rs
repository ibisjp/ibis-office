// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The scenario tests (ibis-office-shell's `scenario.rs`, the list in `src/scenario_list.rs`): every registered scenario,
//! run in turn on the main thread.
//!
//!   cargo test --release -p ibis-office-app --test scenarios [-- <part of a name> | !<part of a name to leave out>]

// The allocator that counts the big allocations (k0068_font_memory): this program's own, so that the library declares none.
#[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))]
#[global_allocator]
static ALLOCATOR: ibis_office_app::ScenarioAllocator = ibis_office_app::ScenarioAllocator;

// `run_scenarios` exists only where the scenario driver is built (src/lib.rs):
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = ibis_office_app::run_scenarios(&args);
    // On Windows the process ends without the DLLs' detach: after a scenario that drew with the GPU (a screenshot, a PDF's page) the Intel graphics driver (igd10um64xe.dll, seen on
    // a development PC 2026-12-02) spins in its detach for minutes to an hour and the process stays at 100% CPU (and its exe cannot be linked again). The results are written; nothing is left to flush.
    #[cfg(windows)]
    {
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        // SAFETY: ends this process only.
        unsafe {
            let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), code as u32);
        }
    }
    std::process::exit(code);
}

// Elsewhere (Windows) there is no driver: the test target is empty (it has no harness, so
// it needs a `main`).
#[cfg(not(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
fn main() {}

