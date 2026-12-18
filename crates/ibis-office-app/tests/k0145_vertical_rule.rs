// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0145 R3, X3 (`tasks/doc/test-design/xlsx-vertical-row-height.md`): which characters stand and which lie in vertical text, and the
//! vertical glyphs, are one component (`ibis-office-render/src/vertical_text.rs`): the sheet's stacked cells (xlsx), the document's
//! vertical text and table cells (docx) and the text of shapes and table cells (pptx, through the shared `rich_text`) all ask it, and no
//! other source decides a character's orientation (UAX #50 is read there only).

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "tests" | ".git" | "node_modules") {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") {
            if let Ok(text) = std::fs::read_to_string(&path) {
                out.push((path, text));
            }
        }
    }
}

/// R3: UAX #50 (`unicode_vo`) and the functions that decide a character's orientation are in `vertical_text.rs` alone.
#[test]
fn r3_the_orientation_of_a_character_is_decided_in_one_place() {
    let mut files = Vec::new();
    sources(&root().join("crates"), &mut files);
    let component = Path::new("ibis-office-render").join("src").join("vertical_text.rs");
    let mut found = Vec::new();
    for (path, text) in &files {
        if path.ends_with(&component) {
            continue;
        }
        for needle in ["unicode_vo::", "fn upright(", "fn powerpoint_upright(", "fn word_turns(", "fn word_keeps_upright("] {
            if text.contains(needle) {
                found.push(format!("{}: {needle}", path.display()));
            }
        }
    }
    assert!(found.is_empty(), "the orientation is decided outside vertical_text.rs: {found:#?}");
}

/// R3, X3: each format's vertical text asks the component: the sheet's stacked cells, the document's flow (its vertical text and
/// table cells) and its pages, and the shared text of shapes and table cells that the presentation draws.
#[test]
fn r3_every_format_asks_the_vertical_component() {
    let crates = root().join("crates");
    for file in [
        "ibis-office-xlsx/src/sheet_view.rs",
        "ibis-office-docx/src/flow_layout.rs",
        "ibis-office-docx/src/page_view.rs",
        "ibis-office-render/src/rich_text.rs",
    ] {
        let text = std::fs::read_to_string(crates.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(text.contains("vertical_text::"), "{file} does not ask vertical_text");
    }
    // The presentation draws the text of its shapes and of its table cells with the shared rich text (no vertical text of its own).
    let mut pptx = Vec::new();
    sources(&crates.join("ibis-office-pptx").join("src"), &mut pptx);
    let own: Vec<String> = pptx.iter().filter(|(_, t)| t.contains("fn vertical_glyph(") || t.contains("fn upright(")).map(|(p, _)| p.display().to_string()).collect();
    assert!(own.is_empty(), "the presentation has its own vertical text: {own:?}");
}

/// K0237 T17: `vertical_text::font(` enables OpenType `vert`/`vrt2` and must only be called inside a per-character
/// predicate branch (`vertical_glyph`, `stacked_orientation`, or `vertical_form`), never unconditionally for an entire
/// cell or line (which lets `vrt2` turn half-width Latin letters and digits sideways).
#[test]
fn t17_vertical_font_is_scoped_by_predicate() {
    let mut files = Vec::new();
    sources(&root().join("crates"), &mut files);
    let component = Path::new("ibis-office-render").join("src").join("vertical_text.rs");
    let mut violations = Vec::new();
    for (path, text) in &files {
        if path.ends_with(&component) {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            if !line.contains("vertical_text::font(") {
                continue;
            }
            // Look at the enclosing few lines (up to 12 lines above) for the character-level predicate.
            let start = idx.saturating_sub(12);
            let window = lines[start..=idx].join("\n");
            let scoped = window.contains("vertical_glyph(")
                || window.contains("StackedOrientation::VerticalGlyph")
                || window.contains("cell.vertical_form");
            if !scoped {
                violations.push(format!("{}:{}: {}", path.display(), idx + 1, line.trim()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "vertical_text::font() must be scoped to per-character vertical-glyph predicates (K0237 T17): {violations:#?}"
    );
}
