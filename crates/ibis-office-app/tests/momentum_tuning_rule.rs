// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0153 B4-04-05 (a source rule): the code that shows the settings window's 「スクロール感」 section is inside the cfg of the feature `momentum-tuning` and nowhere else, so that the default build has no such
//! section, and what a tuning build saved is not read without it (`momentum_settings::from_settings`). The sources are read with a plain search, as `binding_item17_rule.rs` does.
use std::path::{Path, PathBuf};

const CFG: &str = "#[cfg(feature = \"momentum-tuning\")]";

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name != "target" && name != "tests" && name != "node_modules" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The names that make the section: its function and its ids.
const MARKERS: &[&str] = &["settings_momentum", "settings-momentum"];

/// B4-04-05: every place of the sources (but the tests) that names the section is after the feature's cfg (within the 30 lines above it: the cfg of the call, or of the function the line is in).
#[test]
fn the_scroll_feel_section_is_only_in_the_features_cfg() {
    let mut files = Vec::new();
    for root in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-pdf", "ibis-office-app"] {
        rust_files(&crates().join(root).join("src"), &mut files);
    }
    let mut seen = 0;
    let mut loose = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || !MARKERS.iter().any(|m| line.contains(m)) {
                continue;
            }
            seen += 1;
            let from = i.saturating_sub(30);
            if !lines[from..i].iter().any(|l| l.trim() == CFG) {
                loose.push(format!("{}:{}: {}", path.strip_prefix(crates()).unwrap().display(), i + 1, code));
            }
        }
    }
    assert!(seen >= 3, "setup: the call, the function and its ids were found ({seen})");
    assert!(loose.is_empty(), "B4-04-05: the scroll feel's section is named outside the cfg of `momentum-tuning`: {loose:#?}");
}

/// The values a tuning build saved are read only with the feature: the default build's `from_settings` gives the defaults.
#[test]
fn saved_values_are_read_only_with_the_feature() {
    let text = std::fs::read_to_string(crates().join("ibis-office-shell/src/momentum_settings.rs")).unwrap();
    let from_settings = text.split("pub fn from_settings").nth(1).expect("from_settings");
    let body = &from_settings[..from_settings.find("\n}\n").unwrap()];
    assert!(body.contains("#[cfg(not(feature = \"momentum-tuning\"))]") && body.contains("return MotionParams::DEFAULT;"), "the default build gives the defaults");
    assert!(body.contains("#[cfg(feature = \"momentum-tuning\")]") && body.contains("from_saved()"), "a tuning build reads what was saved");
    let reader = text.split("fn from_saved").next().unwrap().rsplit('\n').take(3).collect::<Vec<_>>().join("\n");
    assert!(reader.contains(CFG), "the reader of the saved values is behind the cfg:\n{reader}");
}
