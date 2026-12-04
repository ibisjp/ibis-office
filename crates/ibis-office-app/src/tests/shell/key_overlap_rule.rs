// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The key bindings of the whole app (docx, xlsx, pptx and the shell's, as registered on this OS): one key in one context is one action. Two bindings of the same keystroke in
//! the same context with different actions are a silent loser (the later wins: `Ctrl+→` was both 単語の移動 and 行末 on Windows, and the line end won). A key meant to be used
//! twice is bound in two contexts (the deeper one wins by design). The test runs on each OS (the bindings are registered by `cfg!(target_os)`, so a Mac and a Linux machine run
//! their own); `INTENDED` lists what was looked at and kept on purpose.
use super::Scenario;
use std::collections::BTreeMap;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::key_bindings_do_not_overlap", no_overlap)]
}

/// (context, keystroke, the two action names): bindings that overlap on purpose, with the reason.
const INTENDED: &[(&str, &str, &str, &str)] = &[
    // The dialog's own Enter (`dialog::init`, bound after the components') replaces the component library's Confirm on purpose.
    ("Identifier(\"Dialog\")", "enter", "ui::Confirm", "dialog::SubmitEnter"),
];

fn no_overlap() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    let found: Vec<String> = s.with_app(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let mut seen: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for b in keymap.bindings() {
            let name = b.action().name().to_string();
            if name.contains("NoAction") {
                continue;
            }
            let keys: Vec<String> = b.keystrokes().iter().map(|k| k.unparse()).collect();
            let context = b.predicate().map(|p| format!("{p:?}")).unwrap_or_else(|| "(global)".to_string());
            let actions = seen.entry((context, keys.join(" "))).or_default();
            if !actions.contains(&name) {
                actions.push(name);
            }
        }
        seen.into_iter()
            .filter(|(_, actions)| actions.len() > 1)
            .filter(|((context, keys), actions)| !INTENDED.iter().any(|(c, k, a, b)| *c == context && *k == keys && actions.contains(&a.to_string()) && actions.contains(&b.to_string())))
            .map(|((context, keys), actions)| format!("{keys}  [{context}]  {}", actions.join(" / ")))
            .collect()
    });
    assert!(found.is_empty(), "keys bound to two actions in one context ({}):\n{}", found.len(), found.join("\n"));
}
