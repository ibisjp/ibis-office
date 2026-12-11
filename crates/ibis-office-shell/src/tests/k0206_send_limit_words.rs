// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0206 (design `tasks/doc/test-design/K0206.md`): the words and the parts of the limit's field and of the panel's line that says a send was made shorter.
//! - B4: the field's label (a Japanese value with 「上限」 under a `shell.ai.…` key the AI page uses) and the panel's line (a Japanese value with 「短く」 under a `shell.ai.…` key the AI's code
//!   uses) are in every language's table, not empty;
//! - B6: the field is the common number row (`settings_number` with `settings-ai-send-limit`), as uiDesignRule.md asks.
use std::path::{Path, PathBuf};

fn shell() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Every language's `shell.tsv` (its folder's name and its lines).
fn tables() -> Vec<(String, String)> {
    let base = shell().join("../ibis-office-base/i18n");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&base)
        .unwrap()
        .flatten()
        .filter_map(|d| {
            let text = std::fs::read_to_string(d.path().join("shell.tsv")).ok()?;
            Some((d.file_name().to_string_lossy().into_owned(), text))
        })
        .collect();
    out.sort();
    out
}

fn ja_key(sources: &str, wanted: impl Fn(&str) -> bool) -> Option<String> {
    let tables = tables();
    let ja = &tables.iter().find(|(l, _)| l == "ja").expect("the Japanese table").1;
    ja.lines().filter_map(|l| l.split_once('\t')).find(|(k, v)| k.starts_with("shell.ai.") && wanted(v) && sources.contains(&format!("\"{k}\""))).map(|(k, _)| k.to_string())
}

fn in_every_language(key: &str) {
    let tables = tables();
    assert!(tables.len() >= 19, "the languages: {}", tables.len());
    for (lang, text) in &tables {
        assert!(text.lines().filter_map(|l| l.split_once('\t')).any(|(k, v)| k == key && !v.trim().is_empty()), "{lang} has {key}");
    }
}

/// B4 (R13, R5): the field's label and the panel's line are in the 19 languages.
#[test]
fn k0206_b4_the_words_are_in_every_language() {
    let page = std::fs::read_to_string(shell().join("src/ai/settings_page.rs")).unwrap();
    let label = ja_key(&page, |v| v.contains("上限")).expect("the AI page has a label with 「上限」 (the limit of a send)");
    in_every_language(&label);
    let ai: String = ["src/ai/chat_ui.rs", "src/ai/panel.rs", "src/ai/chat.rs", "src/ai/host_chat.rs"].iter().map(|p| std::fs::read_to_string(shell().join(p)).unwrap_or_default()).collect();
    let note = ja_key(&ai, |v| v.contains("短く")).expect("the panel has a line with 「短く」 (the send was made shorter)");
    in_every_language(&note);
}

/// B6 (R13): the limit's field is the settings' common number row.
#[test]
fn k0206_b6_the_field_is_the_common_number_row() {
    let page = std::fs::read_to_string(shell().join("src/ai/settings_page.rs")).unwrap();
    let at = page.find("\"settings-ai-send-limit\"").expect("the AI page has the field settings-ai-send-limit");
    let before = &page[..at];
    let call = before.rfind("settings_number(").expect("made by settings_number");
    assert!(at - call < 80, "the id is settings_number's own argument");
}
