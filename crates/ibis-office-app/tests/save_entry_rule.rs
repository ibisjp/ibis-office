// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Every way to write a file under a name the user chose goes through the question of what the file does not keep (`BaseEditor::after_save_loss_confirmed`: a document saved as .odt asks
//! 続ける / キャンセル before anything is written), or says why it need not (`// save-entry-ok: <reason>` on the call or in the 14 lines before it). The entries are the calls of `save_to` and `save_to_then` (the save,
//! as ⌘S, 名前を付けて保存, save and close) and `copy_to` and `copy_to_then` (コピーを作成). The browser's and the host's saves (`host_bytes_named`) are not entries of this rule;
//! what every save writes under a name is chosen in one place (`save_format_rule.rs`). A plain search of the source, as `body_picture_decode_rule.rs` does.

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

fn is_entry(line: &str) -> bool {
    let code = line.trim_start();
    // K0200: a window's save and copy are `save_to_then` and `copy_to_then` (written on another thread, the box shown meanwhile).
    let calls = [".save_to(", ".copy_to(", ".save_to_then(", ".copy_to_then("];
    let definitions = ["fn save_to(", "fn copy_to(", "fn save_to_then(", "fn copy_to_then("];
    !code.starts_with("//") && !definitions.iter().any(|d| code.contains(d)) && calls.iter().any(|c| code.contains(c))
}

#[test]
fn every_way_to_write_a_file_asks_what_it_loses_first() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let (mut found, mut entries) = (Vec::new(), 0);
    for file in files {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        let lines = production(&text);
        for (n, (number, line)) in lines.iter().enumerate() {
            if is_entry(line) {
                entries += 1;
                let from = n.saturating_sub(14);
                let covered = lines[from..=n].iter().any(|(_, l)| l.contains("after_save_loss_confirmed(") || l.contains("after_save_loss_confirmed_then(") || l.contains("save-entry-ok"));
                if !covered {
                    found.push(format!("{}:{}: {}", file.display(), number, line.trim()));
                }
            }
        }
    }
    assert!(entries >= 6, "the search found only {entries} entries: it is looking at the wrong thing");
    assert!(found.is_empty(), "a file is written under a name the user chose without `after_save_loss_confirmed` (or `// save-entry-ok: <reason>`):\n{}", found.join("\n"));
}

#[test]
fn the_search_finds_them() {
    assert!(is_entry("    let result = this.save_to(path, window);"));
    assert!(is_entry("    this.copy_to(&path).map(|()| 1)"));
    assert!(is_entry("    this.save_to_then(path, window, cx, |this, result, _, cx| this.report_save(result, cx));"));
    assert!(is_entry("    this.copy_to_then(path, window, cx);"));
    assert!(!is_entry("    pub fn save_to_then(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>, then: F) {"));
    assert!(!is_entry("    pub fn save_to(&mut self, path: PathBuf, window: &mut Window) -> Result<(), String> {"));
    assert!(!is_entry("    // this.save_to(path, window)"));
}
