// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Linux (glibc): a window opened and closed leaves little behind (a watch on a window's leak). The scenario opens and closes windows of the three screens and reads the process's resident size; it prints the
//! time too. (The allocator's arena settings were tried and left out: `MALLOC_ARENA_MAX=1` and the thresholds at 128 KB made no difference to this scenario, 0.38 to 0.39 MB each both ways, lan-linux 2026-12-03.)
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::linux_window_cycle_memory", window_cycle),
        ("shell::linux_window_open_speed", open_speed),
    ]
}

/// The process's resident set in MB (`/proc/self/statm`).
fn resident_mb() -> f64 {
    let text = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: f64 = text.split_whitespace().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / 1_048_576.0
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];

/// 40 windows (three screens in turn) opened and closed, after 6 to warm up: the process grows by less than a megabyte for each. The bound is 1.0 MB because the measured growth is 0.38 to 0.39 MB each (lan-linux,
/// 2026-12-03, four runs: 0.38, 0.39, 0.39, 0.39), so the bound is about two and a half times it: a growth of that size is a leak of a window's memory (a document's blocks, its fonts, its pictures), and the
/// run to run difference seen was 0.01 MB.
fn window_cycle() {
    let cycle = |n: usize| {
        for i in 0..n {
            let _s = Scenario::open(FILES[i % 3]);
        }
    };
    cycle(6);
    let (before, start) = (resident_mb(), std::time::Instant::now());
    cycle(40);
    let (after, seconds) = (resident_mb(), start.elapsed().as_secs_f64());
    let per_window = (after - before) / 40.0;
    eprintln!("linux window cycle: resident {before:.1} MB -> {after:.1} MB for 40 windows: {per_window:.2} MB each; {:.0} ms each", seconds * 1000.0 / 40.0);
    assert!(per_window < 1.0, "each window opened and closed leaves {per_window:.2} MB in the process");
}

/// Only measures: the time to open a big document and the ones of the three screens five times each (how long the work takes, to see a slowdown).
fn open_speed() {
    let start = std::time::Instant::now();
    for _ in 0..5 {
        for f in ["test/benchmark/securities-registration-statement.docx", FILES[1], FILES[2]] {
            let _s = Scenario::open(f);
        }
    }
    eprintln!("linux open speed: {:.0} ms for 15 windows (a big document, a sheet and a presentation, five times)", start.elapsed().as_secs_f64() * 1000.0);
}
