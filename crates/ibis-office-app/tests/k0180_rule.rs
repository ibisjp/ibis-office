// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0180 (a source rule, tasks/doc/test-design/k0180.md T11 T23 T24 T25): the picture's pane on the three screens is the shared 図形の書式 pane. Its
//! 図形／画像 tabs are made only by `shape_format_pane` (a screen gives the 画像 tab's rows), the document's entries to a picture's pane go through the
//! function that opens that pane, and the document's old picture panel (a sidebar of its own, 「画像のサイズ」) is not built any more.
use std::path::{Path, PathBuf};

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

fn sources(roots: &[&str]) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for root in roots {
        rust_files(&crates().join(root).join("src"), &mut files);
    }
    files
        .into_iter()
        .filter(|p| !p.components().any(|c| c.as_os_str() == "tests"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (p.strip_prefix(crates()).unwrap().to_string_lossy().replace('\\', "/"), text)
        })
        .collect()
}

const SCREENS: [&str; 3] = ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"];

fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")).map(|(n, l)| (n + 1, l))
}

/// T24: the tabs' words and the tab control of the 図形／画像 tabs are only in the shared pane.
#[test]
fn tabs_are_built_by_the_shared_pane() {
    let mut crates_: Vec<&str> = vec!["ibis-office-shell"];
    crates_.extend(SCREENS);
    let mut found = Vec::new();
    for (path, text) in sources(&crates_) {
        for (n, line) in code_lines(&text) {
            if line.contains("\"shape.kind.shape\"") || line.contains("\"shape.kind.picture\"") || line.contains("tab_control") && line.contains("shape.effects.basic") {
                found.push(format!("{path}:{n}"));
            }
        }
    }
    assert!(found.iter().all(|f| f.starts_with("ibis-office-shell/src/shape_format_pane.rs")), "the 図形／画像 tabs are made outside the shared pane: {found:?}");
    assert!(!found.is_empty(), "the shared pane makes the tabs");
}

/// T11 T25: the document's picture pane is the shared one: `picture_panel.rs` builds no sidebar of its own, and only the functions of the pane open it
/// (`open_picture_edit` is called by `open_doc_shape_format` and `open_picture_size` alone).
#[test]
fn the_document_opens_the_shared_pane_for_a_picture() {
    let files = sources(&["ibis-office-docx"]);
    let mut bad = Vec::new();
    for (path, text) in &files {
        for (n, line) in code_lines(text) {
            // The old panel's title, 「画像のサイズ」, on a sidebar of its own.
            if line.contains("SidebarPanel {") && line.contains("docx.picture-panel.picture-size") {
                bad.push(format!("{path}:{n}: a panel of its own: {}", line.trim()));
            }
            if line.contains("open_picture_edit(") && !line.contains("fn open_picture_edit") {
                bad.push(format!("{path}:{n}: {}", line.trim()));
            }
        }
    }
    // The two that may: the pane's 図形の書式設定… and 画像のサイズ….
    let allowed = |l: &String| l.contains("text_box_panel.rs") || (l.contains("picture_panel.rs") && l.contains("self.open_picture_edit(window, cx);"));
    let bad: Vec<_> = bad.into_iter().filter(|l| !allowed(l) || l.contains("a panel of its own")).collect();
    assert!(bad.is_empty(), "the document's picture pane is made or opened outside the shared pane:\n{}", bad.join("\n"));
}

/// T23: the tabs' words are in the 19 languages.
#[test]
fn tab_words_in_every_language() {
    let i18n = crates().join("ibis-office-base/i18n");
    let mut missing = Vec::new();
    let mut languages = 0;
    for language in std::fs::read_dir(&i18n).unwrap().flatten().filter(|l| l.path().is_dir()) {
        languages += 1;
        let text = std::fs::read_to_string(language.path().join("shell.tsv")).unwrap_or_default();
        for key in ["shape.kind.shape", "shape.kind.picture"] {
            if !text.lines().any(|l| l.split('\t').next() == Some(key) && l.split('\t').nth(1).is_some_and(|w| !w.trim().is_empty())) {
                missing.push(format!("{}: {key}", language.file_name().to_string_lossy()));
            }
        }
    }
    assert_eq!(languages, ibis_office_base::i18n::Language::ALL.len());
    assert!(missing.is_empty(), "{missing:?}");
}
