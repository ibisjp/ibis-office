// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0207 (design `tasks/doc/test-design/K0207.md`): the words and the icons of the AI panel's new buttons.
//! - U1: the new session's button, ＋ (attach), the model's icon and the gear have a tooltip (`.tooltip(text("…"))` next to their id), and its words are in every language's table;
//! - U2: the icons are Material Symbols taken from Google's own repository: `add.svg` and `neurology.svg` are in `icons/material/` and named in its README.md (AGENTS.md: 同梱する素材);
//!   the panel draws `add` (＋, attach and new session per K0249) and `neurology`, and the title's parts go through the common part (`title_actions`).
use std::path::{Path, PathBuf};

fn shell() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// The AI's sources and the common parts' (where the buttons may be made).
fn sources() -> String {
    let mut all = String::new();
    for dir in ["src/ai", "src"] {
        for entry in std::fs::read_dir(shell().join(dir)).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "rs") {
                all.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                all.push('\n');
            }
        }
    }
    all
}

fn tables() -> Vec<(String, String)> {
    let base = shell().join("../ibis-office-base/i18n");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&base)
        .unwrap()
        .flatten()
        .filter_map(|d| Some((d.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(d.path().join("shell.tsv")).ok()?)))
        .collect();
    out.sort();
    out
}

/// U1 (R14): each new button's tooltip is a key of the tables, in every language.
#[test]
fn k0207_u1_the_buttons_tooltips_are_in_every_language() {
    let all = sources();
    let tables = tables();
    assert!(tables.len() >= 19, "the languages: {}", tables.len());
    for id in ["ai-panel-new-session", "ai-panel-attach", "ai-panel-models", "ai-panel-ai-settings"] {
        let at = all.find(&format!("\"{id}\"")).unwrap_or_else(|| panic!("{id} is made"));
        let after: String = all[at..].chars().take(400).collect();
        let start = after.find(".tooltip(text(\"").unwrap_or_else(|| panic!("{id} has a tooltip from the tables: {after}")) + ".tooltip(text(\"".len();
        let key = &after[start..start + after[start..].find('"').unwrap()];
        for (lang, text) in &tables {
            assert!(text.lines().filter_map(|l| l.split_once('\t')).any(|(k, v)| k == key && !v.trim().is_empty()), "{lang} has {key} ({id})");
        }
    }
}

/// U2 (R15, R1, R4, R7; updated for K0249 where new-session uses `add`): the icons and where they come from.
#[test]
fn k0207_u2_the_icons_are_material_symbols_and_named() {
    let folder = shell().join("icons/material");
    let readme = std::fs::read_to_string(folder.join("README.md")).unwrap();
    for name in ["add", "neurology"] {
        assert!(folder.join(format!("{name}.svg")).exists(), "{name}.svg is in icons/material");
        assert!(readme.contains(name), "README.md names {name}");
    }
    let panel = std::fs::read_to_string(shell().join("src/ai/panel.rs")).unwrap();
    for name in ["add", "neurology"] {
        assert!(panel.contains(&format!("Material(\"{name}\")")), "the panel draws {name}");
    }
    assert!(panel.contains(".title_actions("), "the new session's button goes through the common part's title");
}
