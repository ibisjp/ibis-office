// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #365 T6, T17 (a source rule): the transparency of a fill, an outline and a picture is made in ONE place. The percentage and the alpha are turned into each other only in
//! `ibis-doc-model/src/transparency.rs`; the row is built only by `shape_format_pane::transparency_row` (the three screens give it their inputs); the screens' sources do not hold a second row, a second
//! conversion or a word of the row of their own. Read with a plain search, as `momentum_tuning_rule.rs` does.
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

/// The arithmetic (`(100 - percent) * 255 / 100` and back) is defined once, in the model.
#[test]
fn the_alpha_of_a_percentage_is_defined_once() {
    let all = sources(&["ibis-doc-model", "ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-app", "ibis-doc-service", "ibis-formats"]);
    for name in ["fn alpha_of_percent", "fn percent_of_alpha", "fn opacity_of_percent", "fn percent_of_opacity", "fn shape_with_percent"] {
        let found: Vec<&str> = all.iter().filter(|(_, t)| t.contains(name)).map(|(p, _)| p.as_str()).collect();
        assert_eq!(found, ["ibis-doc-model/src/transparency.rs"], "{name} is defined in the model only");
    }
}

/// T6: the three screens do not build a transparency row of their own: the row is `transparency_row` of the shared pane (called with the screen's input), the words of the row are in the pane and the
/// document's picture panel (the one other caller), and no screen turns a percentage into an alpha by itself (`255.0` beside a `transparen`).
#[test]
fn the_screens_do_not_make_a_transparency_row_or_its_arithmetic_of_their_own() {
    let mut calls = Vec::new();
    let mut loose = Vec::new();
    for (path, text) in sources(&SCREENS) {
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            if code.contains("transparency_row(") {
                calls.push(path.clone());
            }
            let lower = line.to_lowercase();
            if lower.contains("transparen") && (line.contains("* 255") || line.contains("/ 255") || line.contains("255.0 *") || line.contains("255.0 /")) {
                // The one place a screen's source has `255` beside the word is the MCP's schema text in `ibis-doc-service` (not a screen); none here.
                loose.push(format!("{path}:{}: {}", n + 1, line.trim()));
            }
            for word in ["shape.fill-transparency", "shape.line-transparency", "shape.picture-transparency", "docx.picture-panel.transparency"] {
                if line.contains(word) && path != "ibis-office-docx/src/picture_panel.rs" {
                    loose.push(format!("{path}:{}: the row's word {word} is the pane's", n + 1));
                }
            }
        }
    }
    assert_eq!(calls, ["ibis-office-docx/src/picture_panel.rs"], "only the document's picture panel (which is not the shared pane) calls transparency_row itself");
    assert!(loose.is_empty(), "a screen has a transparency of its own:\n{}", loose.join("\n"));
}

/// The pane builds the three rows with the same function, and the screens' panes give the inputs through the pane's fields (the way the fill's colour does).
#[test]
fn the_shared_pane_makes_the_three_rows_and_every_screen_gives_it_inputs() {
    let all = sources(&["ibis-office-shell"]);
    let pane = &all.iter().find(|(p, _)| p.ends_with("shape_format_pane.rs")).expect("the shared pane").1;
    for field in ["fill_transparency", "line_transparency", "picture_transparency"] {
        assert!(pane.contains(&format!("pub {field}: Option<Entity<InputState>>")), "{field} is a field of the pane");
    }
    assert_eq!(pane.matches("transparency_row(\"shape.").count(), 3, "the three rows are made by the one function");
    for screen in SCREENS {
        let given = sources(&[screen]).into_iter().filter(|(_, t)| t.contains("fill_transparency:") && t.contains("line_transparency:")).count();
        assert!(given >= 1, "{screen} gives the shared pane its transparency inputs");
    }
}
