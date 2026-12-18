// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0248 (design `tasks/doc/test-design/K0248.md`): i18n, UI row construction (`uiDesignRule.md`),
//! setting key naming (`commandNamingRule.md`), and dynamic round limit usage checks for the AI
//! "1回のターンで呼ぶツールの上限" setting.
use std::path::{Path, PathBuf};

fn shell() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Every language's `shell.tsv` (its folder name and contents).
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

fn in_every_language(key: &str) {
    let tables = tables();
    assert!(tables.len() >= 19, "expected >= 19 languages, got {}", tables.len());
    for (lang, text) in &tables {
        assert!(
            text.lines().filter_map(|l| l.split_once('\t')).any(|(k, v)| k == key && !v.trim().is_empty()),
            "{lang} is missing or has empty value for {key}"
        );
    }
}

/// T7 (R6): The label for "1回のターンで呼ぶツールの上限" used on the AI settings page exists and is non-empty
/// in all 19+ language tables, and the existing tool-limit error messages remain intact across all languages.
#[test]
fn k0248_t7_label_and_error_words_in_every_language() {
    let page = std::fs::read_to_string(shell().join("src/ai/settings_page.rs")).unwrap();
    let tables = tables();
    let ja = &tables.iter().find(|(l, _)| l == "ja").expect("Japanese table").1;
    let label_key = ja
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(k, v)| k.starts_with("shell.ai.") && v.contains("ターン") && v.contains("ツール") && v.contains("上限") && page.contains(&format!("\"{k}\"")))
        .map(|(k, _)| k.to_string())
        .expect("AI settings page must reference a shell.ai.* key whose Japanese label names 「ターン」「ツール」「上限」");
    in_every_language(&label_key);
    in_every_language("shell.ai.error.tool-limit");
    // Check every CLDR integer plural form required for each language (`ibis-office-base/tests/plural.rs`: e.g. Russian uses #one/#few/#many without #other).
    for language in ibis_office_base::i18n::Language::ALL {
        let code = language.code();
        let (_, text) = tables.iter().find(|(l, _)| l == code).unwrap_or_else(|| panic!("missing shell.tsv for {code}"));
        for cat in ibis_office_base::i18n::plural_categories(language) {
            let key = format!("shell.ai.error.tool-limit-detail#{cat}");
            assert!(
                text.lines().filter_map(|l| l.split_once('\t')).any(|(k, v)| k == key && !v.trim().is_empty()),
                "{code} is missing or has empty value for {key}"
            );
        }
    }
}

/// T8 (R1, R5, R7): The field uses `settings_number` inside `control_row` (`uiDesignRule.md`), is placed right after
/// `send_limit_row` and before `apply`, uses the kebab-case key `app.ai.tool-limit` (`commandNamingRule.md` 4D),
/// and `ai_run_round` reads the configured limit rather than hardcoding `> MAX_TOOL_ROUNDS`.
#[test]
fn k0248_t8_uses_settings_number_row_and_naming_rule_without_hardcoded_limit() {
    let page = std::fs::read_to_string(shell().join("src/ai/settings_page.rs")).unwrap();
    let at = page.find("\"settings-ai-tool-limit\"").expect("AI settings page must have field id settings-ai-tool-limit");
    let before = &page[..at];
    let call = before.rfind("settings_number(").expect("settings-ai-tool-limit must be built with settings_number");
    assert!(at - call < 80, "settings-ai-tool-limit must be settings_number's id argument");
    let row = before.rfind("control_row(").expect("settings-ai-tool-limit must be wrapped in control_row");
    assert!(call - row < 200, "settings_number must be inside control_row");
    assert!(!page.contains("number_stepper"), "settings_page.rs must not use number_stepper (uiDesignRule.md)");

    // Placement in settings_ai: after send_limit_row and before apply.
    let ai_fn = page.split("fn settings_ai(").nth(1).expect("settings_ai function");
    let send_pos = ai_fn.find("send_limit_row(").expect("send_limit_row in settings_ai");
    let apply_pos = ai_fn.find(".child(apply)").expect("apply in settings_ai");
    let between = &ai_fn[send_pos..apply_pos];
    assert!(
        between.contains("tool_limit") || between.contains("settings-ai-tool-limit"),
        "tool-limit row must be placed between send_limit_row and apply in settings_ai"
    );

    // Setting key obeys commandNamingRule.md 4D (`app.ai.tool-limit`).
    let ai_sources: String = ["src/ai/chat.rs", "src/ai/connection.rs", "src/ai/settings_page.rs"]
        .iter()
        .map(|p| std::fs::read_to_string(shell().join(p)).unwrap_or_default())
        .collect();
    assert!(ai_sources.contains("\"app.ai.tool-limit\""), "setting key app.ai.tool-limit must be defined in shell/src/ai/");

    // ai_run_round must not compare directly against hardcoded `> MAX_TOOL_ROUNDS`.
    let chat_ui = std::fs::read_to_string(shell().join("src/ai/chat_ui.rs")).unwrap();
    let run_round = chat_ui.split("fn ai_run_round(").nth(1).and_then(|s| s.split("fn ").next()).expect("ai_run_round");
    assert!(
        !run_round.contains("> MAX_TOOL_ROUNDS"),
        "ai_run_round must read the configured tool-limit setting instead of hardcoding `> MAX_TOOL_ROUNDS`"
    );
}
