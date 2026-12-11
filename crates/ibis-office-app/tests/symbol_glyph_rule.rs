// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #385 T2: a bullet of a symbol typeface asks the one question whether the typeface here has its glyph
//! (`Resources::symbol_bullet`, `ibis_office_render::symbol_glyph`), not whether a typeface of the name is installed: macOS's Symbol is
//! installed and has no U+F0B7. A plain search of the source for a symbol bullet decided by the name alone (`has_typeface`,
//! `installed.contains` on the line that takes a bullet's `symbol`).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Whether `line` (not a comment) decides a bullet's symbol typeface by its name alone.
fn by_name_alone(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//") && code.contains("symbol") && (code.contains("has_typeface(") || code.contains("installed.contains("))
}

#[test]
fn bullets_ask_the_one_glyph_check() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(files.len() > 50, "found only {} files under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in files.iter().filter(|f| !f.ends_with("symbol_glyph_rule.rs")) {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            if by_name_alone(line) {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "記号の書体の箇条書きを名前だけで決めている（字があるかは Resources::symbol_bullet に聞く、#385）:\n{}", found.join("\n"));
}

#[test]
fn the_rule_sees_a_check_by_name() {
    assert!(by_name_alone(".filter(|(f, _)| self.res.has_typeface(f)) // symbol"));
    assert!(by_name_alone("let symbol = b.symbol.as_ref().filter(|s| res.fonts.installed.contains(s.font.as_str()));"));
    assert!(!by_name_alone("// symbol has_typeface("));
    assert!(!by_name_alone("let symbol = b.symbol.as_ref().filter(|s| res.own_symbol(s).is_some());"));
}
