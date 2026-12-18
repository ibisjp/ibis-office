// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The modifiers that add a press to the selection are asked of one place, `shell::selection_handles` (`additive`, `toggles_selection`): where the document screen looked at ⌘ itself,
//! Ctrl+click did nothing on Windows and Linux (#430 had the same on the sheets).

use std::path::Path;

/// The places that read ⌘ or Ctrl of a press themselves, and why.
const OWN: &[(&str, &str, &str)] = &[
    ("doc_ui.rs", "self.begin_table_border_drag(", "Ctrl chooses how the other columns follow the border, except on a Mac, where ⌃ is the right button's"),
    ("doc_ui.rs", "self.table_border_moved(", "the same, while it is dragged"),
];

#[test]
fn the_adding_modifiers_are_asked_of_one_place() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut used = vec![false; OWN.len()];
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the sources").flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rs")) {
        let name = entry.file_name().to_string_lossy().into_owned();
        for (i, line) in std::fs::read_to_string(entry.path()).expect("a source").lines().enumerate() {
            if !["modifiers.platform", "modifiers.control", "modifiers.secondary()"].iter().any(|m| line.contains(m)) || line.trim_start().starts_with("//") {
                continue;
            }
            match OWN.iter().position(|(file, what, _)| *file == name && line.contains(what)) {
                Some(at) => used[at] = true,
                None => wrong.push(format!("{name}:{}: {}", i + 1, line.trim())),
            }
        }
    }
    assert!(wrong.is_empty(), "crate::shell::selection_handles::toggles_selection / additive を使う: {wrong:#?}");
    assert!(used.iter().all(|u| *u), "a place of the list is gone: {used:?}");
}
