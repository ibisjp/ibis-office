// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0249 (design `tasks/doc/test-design/K0249.md`): source, icon asset and i18n rules for the
//! AI Assistant panel's new-session button (`+` / `Material("add")`).
use std::path::{Path, PathBuf};

fn shell() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn tables() -> Vec<(String, String)> {
    let base = shell().join("../ibis-office-base/i18n");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&base)
        .unwrap()
        .flatten()
        .filter_map(|d| {
            Some((
                d.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(d.path().join("shell.tsv")).ok()?,
            ))
        })
        .collect();
    out.sort();
    out
}

/// U1 (R7, R8): `ai-panel-new-session` uses `Material("add")` (`+`) rather than `edit_square`,
/// keeps a localized tooltip in every language table, uses `icons/material/add.svg` documented in
/// `icons/material/README.md`, and is placed in the title row via `SidebarPanel::title_actions`.
#[test]
fn k0249_u1_new_session_button_uses_plus_icon_and_keeps_tooltip_and_title_actions() {
    let panel = std::fs::read_to_string(shell().join("src/ai/panel.rs")).expect("panel.rs");
    let at = panel.find("\"ai-panel-new-session\"").expect("ai-panel-new-session button exists");
    let snippet: String = panel[at..].chars().take(400).collect();

    assert!(
        snippet.contains("Material(\"add\")"),
        "ai-panel-new-session must use Material(\"add\") (+): {snippet}"
    );
    assert!(
        !snippet.contains("Material(\"edit_square\")"),
        "ai-panel-new-session must no longer use edit_square: {snippet}"
    );
    assert!(panel.contains(".title_actions("), "new-session button goes through SidebarPanel::title_actions");

    let start = snippet
        .find(".tooltip(text(\"")
        .unwrap_or_else(|| panic!("ai-panel-new-session keeps a tooltip from i18n: {snippet}"))
        + ".tooltip(text(\"".len();
    let key = &snippet[start..start + snippet[start..].find('"').unwrap()];
    let tables = tables();
    assert!(tables.len() >= 19, "at least 19 languages: {}", tables.len());
    for (lang, text) in &tables {
        assert!(
            text.lines().filter_map(|l| l.split_once('\t')).any(|(k, v)| k == key && !v.trim().is_empty()),
            "{lang} has tooltip key {key}"
        );
    }

    let icons = shell().join("icons/material");
    assert!(icons.join("add.svg").exists(), "icons/material/add.svg exists");
    let readme = std::fs::read_to_string(icons.join("README.md")).expect("icons README");
    assert!(readme.contains("add"), "icons/material/README.md lists add");
}
