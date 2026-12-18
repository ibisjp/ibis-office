// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #454 T25: every entry that starts the editor (the desktop, the browser, Android, iOS) makes the setting 地域の設定 the reading of the app
//! (`region_setting::apply`) before the application runs. The browser's did not, and a saved region was not used there after a reload.
//! An entry is found by the call that makes the application, so a new one without the call fails here.

const CALL: &str = "region_setting::apply();";

/// The places of `source` where a (not headless) application is made.
fn starts(source: &str) -> Vec<usize> {
    let mut at: Vec<usize> = Vec::new();
    for maker in ["gpui_kit::application()", "Application::with_platform(", "Application::new("] {
        at.extend(source.match_indices(maker).map(|(i, _)| i).filter(|&i| {
            let line = source[..i].rfind('\n').map_or(0, |n| n + 1);
            !source[line..i].trim_start().starts_with("//")
        }));
    }
    at.sort_unstable();
    at
}

/// The body, up to `at`, of the function `at` is in.
fn function_before(source: &str, at: usize) -> &str {
    let head = source[..at].match_indices("fn ").map(|(i, _)| i).filter(|&i| source[..i].ends_with([' ', '\n', '"']) || i == 0).last().unwrap_or(0);
    &source[head..at]
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a folder of sources").flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        if path.is_dir() {
            if name != "tests" && name != "target" && name != "examples" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn issue454_t25_every_entry_applies_the_region_setting() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let (mut entries, mut without) = (0, Vec::new());
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        for at in starts(&source) {
            entries += 1;
            let body = function_before(&source, at);
            if !body.lines().any(|l| !l.trim_start().starts_with("//") && l.contains(CALL)) {
                without.push(format!("{}:{}: {}", path.display(), source[..at].lines().count(), body.lines().next().unwrap_or("")));
            }
        }
    }
    assert!(entries >= 4, "the desktop's, the browser's, Android's and iOS's entries are found ({entries})");
    assert!(without.is_empty(), "these start the editor without `{CALL}`:\n{}", without.join("\n"));
}

#[test]
fn issue454_t25_the_rule_finds_an_entry_without_the_call() {
    let bad = "fn a() {\n    region_setting::apply();\n}\nfn b() {\n    // region_setting::apply();\n    let app = Application::with_platform(p);\n}\n";
    let at = starts(bad);
    assert_eq!(at.len(), 1);
    assert!(function_before(bad, at[0]).starts_with("fn b"));
    assert!(starts("    // Application::with_platform(p)\n").is_empty());
}
