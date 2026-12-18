// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0156 rule test (`scroll_physics_rule`): enforces that all scroll physics constants and formulas
//! (rubber band, critically damped return spring, exponential deceleration, fling cap, stop speed)
//! live solely in `forks/gpui-pre/src/scroll_motion.rs` (K56-06, K56-U1, K56-U4, K56-U5).

use std::path::{Path, PathBuf};

const SCROLL_MOTION_HOME: &str = "forks/gpui-pre/src/scroll_motion.rs";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn walk_rs(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| matches!(n, "tests" | "examples" | "benches" | "target")) {
                continue;
            }
            walk_rs(root, &p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, p));
        }
    }
}

/// Strip `#[cfg(test)]` modules and line comments so only production code is scanned.
fn production_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_cfg_test = false;
    let mut brace_depth: isize = 0;

    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test") {
            in_cfg_test = true;
            brace_depth = 0;
            continue;
        }
        if in_cfg_test {
            for ch in line.chars() {
                if ch == '{' {
                    brace_depth += 1;
                } else if ch == '}' {
                    brace_depth -= 1;
                }
            }
            if brace_depth <= 0 && line.contains('}') {
                in_cfg_test = false;
            }
            continue;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        let code = match line.find("//") {
            Some(pos) => &line[..pos],
            None => line,
        };
        out.push((idx + 1, code.to_string()));
    }
    out
}

/// Scan a single file outside `scroll_motion.rs` for forbidden duplicate scroll-physics constants/formulas (K56-06, K56-U1, K56-U5).
fn scan_physics_duplicates(rel: &str, text: &str) -> Vec<(usize, String)> {
    if rel == SCROLL_MOTION_HOME {
        return Vec::new();
    }
    // Explicitly justified exceptions (K56-U1):
    // - `forks/gpui-base/src/motion.rs`: general UI widget transition `Spring` (toasts/popovers), not scroll bounce physics.
    // - `forks/gpui-pre/src/gestures.rs` `friction_spline` / `ScrollPhysics::FrictionSpline`: AOSP OverScroller spline model (separate OS physics).
    let allow_general_spring = rel == "forks/gpui-base/src/motion.rs";
    let allow_default_decay_sentinel = rel == "forks/gpui-pre/src/gestures.rs";

    const FORBIDDEN_LITERALS: &[(&str, &str)] = &[
        ("MOMENTUM_STOP_VELOCITY", "K56-06: use scroll_motion::STOP_SPEED"),
        ("const TRACKING", "K56-U1: rubber-band coefficient belongs in scroll_motion.rs"),
        ("const RESPONSE_SECONDS", "K56-U1: spring period belongs in scroll_motion.rs"),
        ("Duration::from_millis(524)", "K56-U1: spring period default belongs in scroll_motion.rs"),
        ("0.524", "K56-U1: legacy 0.524s spring period belongs in scroll_motion.rs"),
        ("0.996", "K56-U1: deceleration constant belongs in scroll_motion.rs"),
        ("0.998", "K56-U1: deceleration constant belongs in scroll_motion.rs"),
        ("powf(milliseconds)", "K56-U1: exponential coast formula belongs in scroll_motion.rs"),
        ("decay_per_ms.ln()", "K56-U1: exponential decay formula belongs in scroll_motion.rs"),
        ("tracking / (1.", "K56-U1: rubber-band formula belongs in scroll_motion.rs"),
        ("TRACKING / (1.", "K56-U1: rubber-band formula belongs in scroll_motion.rs"),
        ("MOTION_PARAMS", "K56-U5: MotionParams storage is private to scroll_motion.rs"),
    ];

    const FORBIDDEN_DIRECT_CONSTANTS: &[&str] = &[
        "RUBBER_BAND_COEFFICIENT",
        "SPRING_PERIOD",
        "SPRING_OMEGA",
        "FLING_V_HIGH",
        "FLING_CAP_TIME",
        "FLING_BOOST_RATIO",
        "FLING_BOOST_FACTOR",
        "RELEASE_LIMIT",
    ];

    let mut findings = Vec::new();
    for (line_no, code) in production_lines(text) {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            continue;
        }
        for &(needle, reason) in FORBIDDEN_LITERALS {
            if code.contains(needle) {
                findings.push((line_no, format!("{reason} (`{trimmed}`)")));
            }
        }
        if !allow_general_spring && code.contains("(-omega *") && code.contains(".exp()") {
            findings.push((line_no, format!("K56-U1: spring exponential belongs in scroll_motion.rs (`{trimmed}`)")));
        }
        if !allow_default_decay_sentinel && code.contains("DECELERATION_PER_MS") {
            findings.push((line_no, format!("K56-U5: read motion_params().deceleration_per_ms (`{trimmed}`)")));
        }
        for &direct in FORBIDDEN_DIRECT_CONSTANTS {
            if code.contains(direct) {
                findings.push((line_no, format!("K56-U5: do not use {direct} directly; read scroll_motion::motion_params() (`{trimmed}`)")));
            }
        }
    }
    findings
}

/// Scan the scroll-physics files for unexpected OS-specific `cfg(target_os` / `cfg(target_family` branches (K56-U4).
fn scan_os_branching(rel: &str, text: &str) -> Vec<(usize, String)> {
    let mut findings = Vec::new();
    for (line_no, code) in production_lines(text) {
        let trimmed = code.trim();
        let has_os_cfg = code.contains("target_os") || code.contains("target_family");
        if !has_os_cfg {
            continue;
        }
        // Allowed platform glue in `scroll_bounce.rs`: Instant import (std vs web_time) and default opt-in on iOS/Android.
        if rel == "forks/gpui-base/src/scroll_bounce.rs"
            && (trimmed.contains("target_family = \"wasm\"")
                || trimmed.contains("enabled: cfg!(any(target_os = \"ios\", target_os = \"android\"))"))
        {
            continue;
        }
        findings.push((line_no, format!("K56-U4: unexpected OS branch in scroll physics (`{trimmed}`)")));
    }
    findings
}

/// K56-06, K56-U1, K56-U5: no scroll physics constants or formulas exist outside `forks/gpui-pre/src/scroll_motion.rs`.
#[test]
fn k0156_u1_u5_no_duplicate_scroll_physics_outside_scroll_motion() {
    let root = repo_root();
    let mut files = Vec::new();
    for dir in ["forks/gpui-pre/src", "forks/gpui-base/src"] {
        let p = root.join(dir);
        assert!(p.is_dir(), "expected submodule directory {dir}");
        walk_rs(&root, &p, &mut files);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut violations = Vec::new();
    for (rel, path) in files {
        let text = std::fs::read_to_string(&path).unwrap();
        for (line_no, msg) in scan_physics_duplicates(&rel, &text) {
            violations.push(format!("{rel}:{line_no}: {msg}"));
        }
    }
    assert!(
        violations.is_empty(),
        "K0156 scroll_physics_rule found {} violation(s):\n{}",
        violations.len(),
        violations.join("\n")
    );
}

/// K56-U4: `scroll_motion.rs`, `div_bounce.rs`, and `scroll_bounce.rs` have no OS-specific physics branches.
#[test]
fn k0156_u4_no_os_branching_in_scroll_physics() {
    let root = repo_root();
    let targets = [
        "forks/gpui-pre/src/scroll_motion.rs",
        "forks/gpui-pre/src/elements/div_bounce.rs",
        "forks/gpui-base/src/scroll_bounce.rs",
    ];
    let mut violations = Vec::new();
    for rel in targets {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        for (line_no, msg) in scan_os_branching(rel, &text) {
            violations.push(format!("{rel}:{line_no}: {msg}"));
        }
    }
    assert!(
        violations.is_empty(),
        "K0156 K56-U4 OS branching violation(s):\n{}",
        violations.join("\n")
    );
}

/// Self-test: verifies `scan_physics_duplicates` and `scan_os_branching` catch every forbidden duplicate and ignore clean delegation.
#[test]
fn k0156_rule_self_test_catches_duplicates() {
    let must_catch = [
        ("forks/gpui-pre/src/elements/div_bounce.rs", "const TRACKING: f32 = 0.55;"),
        ("forks/gpui-pre/src/elements/div_bounce.rs", "const RESPONSE_SECONDS: f32 = 0.524;"),
        ("forks/gpui-base/src/scroll_bounce.rs", "response: Duration::from_millis(524),"),
        ("forks/gpui-pre/src/gestures.rs", "const MOMENTUM_STOP_VELOCITY: f32 = 10.;"),
        ("forks/gpui-pre/src/gestures.rs", "let d = decay_per_ms.powf(milliseconds);"),
        ("forks/gpui-pre/src/elements/div_bounce.rs", "let decay = (-omega * seconds).exp();"),
        ("forks/gpui-pre/src/elements/div_bounce.rs", "let c = scroll_motion::RUBBER_BAND_COEFFICIENT;"),
    ];
    for (rel, sample) in must_catch {
        let hits = scan_physics_duplicates(rel, sample);
        assert!(!hits.is_empty(), "self-test missed duplicate in {rel}: {sample}");
    }
    let clean = scan_physics_duplicates(
        "forks/gpui-pre/src/elements/div_bounce.rs",
        "scroll_motion::rubber_band_signed(self.position, self.extent);\nscroll_motion::spring_step(&mut self.position, &mut self.velocity, seconds);",
    );
    assert!(clean.is_empty(), "self-test false positive on clean delegation: {clean:?}");

    let os_hit = scan_os_branching(
        "forks/gpui-pre/src/scroll_motion.rs",
        "#[cfg(target_os = \"ios\")]\nfn f() {}",
    );
    assert!(!os_hit.is_empty(), "self-test missed OS branch in scroll_motion.rs");
}
