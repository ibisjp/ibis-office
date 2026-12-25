// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0371: the runs without a window end in one way (`ibis_office_base::end`), never with `std::process::exit`, which waits for the graphics driver's own end.

#[test]
fn k0371_t04_the_runs_without_a_window_end_in_one_way() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in ["src/lib.rs", "src/bench_slideshow.rs", "tests/scenarios.rs", "../ibis-office-shell/src/scenario.rs"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let exits: Vec<_> = text.lines().enumerate().filter(|(_, l)| l.contains("process::exit(")).map(|(n, l)| format!("{file}:{}: {}", n + 1, l.trim())).collect();
        assert!(exits.is_empty(), "end the run with ibis_office_base::end instead:\n{}", exits.join("\n"));
        assert!(text.contains("end::"), "{file} ends a run");
    }
}
