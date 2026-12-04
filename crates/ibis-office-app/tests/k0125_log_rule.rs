// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0125 T11 and T41 (`tasks/doc/test-design/K0125-updater-log.md`): the update log's line (`reveal_log`) never opens the folder in the file manager, makes no folder, and shows the
//! log in a window; its words exist in the 19 languages with their places kept.

use std::path::Path;

#[test]
fn update_log_never_opens_the_folder() {
    let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/update.rs")).unwrap();
    let start = source.find("pub fn reveal_log").expect("reveal_log");
    let body = &source[start..];
    let end = body.find("\n}\n").expect("the end of reveal_log");
    let body = &body[..end];
    for banned in ["create_dir_all", "open_with_system", "reveal_path", "create_dir("] {
        assert!(!body.contains(banned), "reveal_log calls {banned}");
    }
    assert!(body.contains("open_path_in_app"), "it shows the log in a window");
}

#[test]
fn new_messages_exist_in_19_languages_with_their_places() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-base/i18n");
    let languages = std::fs::read_to_string(dir.join("languages.tsv")).unwrap();
    let codes: Vec<&str> = languages.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).filter_map(|l| l.split('\t').next()).filter(|c| *c != "code").collect();
    assert!(codes.len() >= 19, "{codes:?}");
    for code in codes {
        let tsv = std::fs::read_to_string(dir.join(code).join("fix.tsv")).unwrap_or_else(|_| panic!("{code}"));
        let get = |key: &str| tsv.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('\t'))).unwrap_or_else(|| panic!("{code}: {key}")).to_string();
        assert!(!get("fix.update.log-none").trim().is_empty(), "{code}");
        assert!(get("fix.update.log-unreadable").contains("{reason}"), "{code}: the reason's place");
        assert!(get("fix.update.log-title").contains("{name}"), "{code}: the name's place");
        assert!(get("help.update-log").trim().len() > 1, "{code}: the menu line");
    }
}

/// T13: the Web version (wasm) has no update log line: each place that makes the line has `#[cfg(not(target_family = "wasm"))]` on it.
#[test]
fn web_has_no_update_log_line() {
    for file in ["chrome_defaults.rs", "start_menu.rs"] {
        let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src").join(file)).unwrap();
        let lines: Vec<&str> = source.lines().collect();
        let mut found = false;
        for (i, line) in lines.iter().enumerate() {
            if line.contains("item(\"help.update-log\"") {
                found = true;
                // The line is under a `cfg(not(wasm))` on it or a block that begins above it (within 12 lines).
                assert!(lines[i.saturating_sub(12)..i].iter().any(|l| l.contains("cfg(not(target_family = \"wasm\"))")), "{file}:{}: the line is not left out of the Web version", i + 1);
            }
        }
        assert!(found, "{file}: the line is made here");
    }
}
