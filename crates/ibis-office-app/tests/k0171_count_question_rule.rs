// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0171 (tasks/doc/test-design/K0171-ask-number-rows.md T1, T2, T5, T6): the confirmation box with a bare number field is gone, and a number is
//! asked in one place, the count question (`shell/count_question.rs`), whose field is a TextField with ▲▼ in the shared `text_field_row`.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | ".git" | "node_modules") {
                walk(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs" || e == "py" || e == "tsv" || e == "sh" || e == "ps1") {
            out.push(path);
        }
    }
}

/// T1: the name of the old question (and its type) is in no source, script or table of crates/ and scripts/.
#[test]
fn k0171_ask_number_is_gone() {
    let needles = [concat!("ask", "_number"), concat!("Number", "Ask")];
    let mut files = Vec::new();
    walk(&root().join("crates"), &mut files);
    walk(&root().join("scripts"), &mut files);
    let me = Path::new(file!()).file_name().unwrap().to_owned();
    let mut found = Vec::new();
    for file in files {
        if file.file_name() == Some(me.as_os_str()) {
            continue;
        }
        // The lint looks for the old name to keep it from coming back, and its tests write it: they name it on purpose.
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        if name == "lint-ui-rows.py" || name == "test_lint_ui_rows.py" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        for needle in needles {
            if text.contains(needle) {
                found.push(format!("{}: {needle}", file.display()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// The body of `fn name` (or of `struct name`) in `text`, to its closing brace at the same depth.
fn body_of<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text.find(head).unwrap_or_else(|| panic!("{head} not found"));
    let open = start + text[start..].find('{').unwrap();
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &text[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    &text[open..]
}

/// T2: the confirmation box has no number: `PendingAsk` holds no field, range or number, and `answer_ask` has no branch for one.
#[test]
fn k0171_the_confirmation_box_has_no_number_branch() {
    let dialog = std::fs::read_to_string(root().join("crates/ibis-office-shell/src/dialog.rs")).unwrap();
    let pending = body_of(&dialog, "pub struct PendingAsk");
    for word in ["number", "Field", "min", "max", "input"] {
        assert!(!pending.contains(word), "PendingAsk has {word}: {pending}");
    }
    let answer = body_of(&dialog, "pub fn answer_ask(");
    for word in ["number", "Typed", "resolve", "min", "max"] {
        assert!(!answer.contains(word), "answer_ask has {word}: {answer}");
    }
}

/// T5, T6: every number asked goes through `ask_count`, whose field is a TextField with ▲▼ handed to the shared `text_field_row`; nothing
/// else in the crates builds a question of a number in a message box; the parts table says so.
#[test]
fn k0171_every_number_question_uses_the_shared_spinner_row() {
    let mut files = Vec::new();
    walk(&root().join("crates"), &mut files);
    let mut callers = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(root().join("crates")).unwrap().to_string_lossy().replace('\\', "/");
        if rel.contains("/tests/") || !rel.ends_with(".rs") {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        let calls = text.matches(".ask_count(").count();
        if calls > 0 {
            callers.push(format!("{rel} {calls}"));
        }
        // A message box with a body is the count question's alone.
        if rel != "ibis-office-shell/src/count_question.rs" && rel != "ibis-office-shell/src/message_box.rs" {
            for (at, _) in text.match_indices("message_box_body(") {
                let call = &text[at..text[at..].find(';').map_or(text.len(), |e| at + e)];
                let args: Vec<&str> = call.splitn(5, ',').collect();
                assert!(args.get(3).is_none_or(|a| a.trim() == "None"), "{rel}: a message box with a body of its own: {call}");
            }
        }
    }
    callers.sort();
    assert_eq!(callers, vec!["ibis-office-xlsx/src/limited_grid_edit.rs 2"], "the places that ask for a number");
    let question = std::fs::read_to_string(root().join("crates/ibis-office-shell/src/count_question.rs")).unwrap();
    let render = body_of(&question, "pub(crate) fn render_count_question(");
    assert!(render.contains("text_field_row(") && render.contains(".spinner("), "the field is a TextField with ▲▼ in text_field_row: {render}");
    for word in ["h_flex", "v_flex", "number_stepper"] {
        assert!(!render.contains(word), "render_count_question builds its own row ({word})");
    }
    let rule = std::fs::read_to_string(root().join("docs/rule/implimentationRule.md")).unwrap();
    assert!(rule.contains("count_question.rs") && rule.contains("ask_count"), "the parts table names the count question");
}
