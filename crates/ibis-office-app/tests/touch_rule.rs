// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0113 E01: what the application does for fingers or for a mouse is decided by **one value** (`ibis_office_base::touch_mode::current`, `BaseEditor::is_touch_device`).
//! (The memory limits of the picture caches have their own `cfg!` of the OS: they are not about fingers, and the `cfg!` part of this rule reads the UI crates only.)
//! A source that uses it must not decide by itself: it does not read `touch_seen` (the use of the window, which only the value looks at), does not ask the browser
//! (`matchMedia`, `pointer: coarse`) and does not test the build's OS (`cfg!(target_os = "ios")`, `"android"`) to tell fingers from a mouse. The files that make the value, and the
//! few that have another reason to know the OS (the menus of a phone: `mobile_os.rs`; the OS keyboard; the default app page; the keyboard toolbar's height), are listed below,
//! and a line that must (with the reason) is marked `// touch-ok: <reason>`.
//! Rule: docs/rule/implimentationRule.md.

use std::path::{Path, PathBuf};

/// The files that make the value or have their own reason (a path from `crates/`).
const MAKES_THE_VALUE: &[&str] = &[
    "ibis-office-base/src/touch_mode.rs",
    "ibis-office-shell/src/narrow_layout.rs",
    "ibis-office-shell/src/gesture.rs",
    "ibis-office-shell/src/editor.rs",
    "ibis-office-shell/src/mobile_os.rs",
    "ibis-office-shell/src/default_app.rs",
    "ibis-office-shell/src/keyboard_toolbar.rs",
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" && name != "target" {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// Whether `line` (code, not a comment) decides fingers or mouse by itself.
fn decides_by_itself(line: &str, ui: bool) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") || code.contains("// touch-ok:") {
        return false;
    }
    code.contains("touch_seen") || code.contains("matchMedia") || code.contains("pointer: coarse") || (ui && code.contains("cfg!(") && (code.contains("target_os = \"ios\"") || code.contains("target_os = \"android\"")))
}

#[test]
fn nothing_decides_fingers_or_mouse_by_itself() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    sources(crates, &mut files);
    assert!(files.len() > 50, "found only {} files", files.len());
    let mut found = Vec::new();
    for file in files {
        let rel = file.strip_prefix(crates).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        if MAKES_THE_VALUE.contains(&rel.as_str()) || rel.contains("/tests/") || rel.ends_with("_tests.rs") || rel.contains("/scenario") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let production = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for (i, line) in production.lines().enumerate() {
            if decides_by_itself(line, rel.starts_with("ibis-office-shell/") || rel.starts_with("ibis-office-docx/") || rel.starts_with("ibis-office-xlsx/") || rel.starts_with("ibis-office-pptx/") || rel.starts_with("ibis-office-render/")) {
                found.push(format!("{rel}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "use `is_touch_device()` (or `ibis_office_base::touch_mode::current`) instead of deciding here (mark a reason with `// touch-ok: <reason>`):\n{}", found.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(decides_by_itself("    if self.touch_seen { a }", false));
    assert!(!decides_by_itself("let phone = cfg!(target_os = \"ios\");", false), "the OS tests of other crates are not about fingers");
    assert!(decides_by_itself("let phone = cfg!(any(target_os = \"ios\", target_os = \"android\"));", true));
    assert!(!decides_by_itself("    // self.touch_seen is only read by the value", true));
    assert!(!decides_by_itself("let phone = cfg!(target_os = \"ios\"); // touch-ok: the OS keyboard", true));
    assert!(!decides_by_itself("self.is_touch_device()", true));
}
