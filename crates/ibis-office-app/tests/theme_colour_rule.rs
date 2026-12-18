// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389 (a source rule, tasks/doc/test-design/issue-389.md T16): the colours of a new shape, of the shape styles and of the first row of the 図形の書式 pane's colour fields
//! are made from the file's theme by the functions of `ibis_doc_model::theme_color` (`new_shape_colors`, `shape_styles`) and by `field_theme_colors`, not written as the 2013 theme's
//! RGB (`THEME_10`, `4472C4` and its line `2F528F`, the style swatches' `ED7D31` …), which do not change with the colour scheme.
use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(crates().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text of the function `name` in `text` (from its `fn` to the line that closes it at the same indent).
fn function<'a>(text: &'a str, name: &str) -> &'a str {
    let start = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let indent = &text[line_start..start];
    let indent: String = indent.chars().take_while(|c| c.is_whitespace()).collect();
    let close = format!("\n{indent}}}");
    let end = text[start..].find(&close).map_or(text.len(), |i| start + i + close.len());
    &text[start..end]
}

fn code(text: &str) -> String {
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// The 2013 theme's colours that a shape's default, a style swatch or a field's table must not be written as.
const OLD: [&str; 12] = ["4472C4", "2F528F", "D9E2F3", "ED7D31", "AE5A21", "A5A5A5", "787878", "FFC000", "BC8C00", "70AD47", "507E32", "E7E6E6"];

fn has_old_rgb(text: &str) -> Vec<&'static str> {
    let upper = code(text).to_uppercase();
    OLD.iter().copied().filter(|c| upper.contains(c)).collect()
}

#[test]
fn shape_format_swatches_come_from_the_theme() {
    let mut found = Vec::new();
    // The pane's colour fields: no table of their own.
    let pane = read("ibis-office-shell/src/shape_format_pane.rs");
    if code(&pane).contains("THEME_10") {
        found.push("shape_format_pane.rs: THEME_10".to_string());
    }
    if has_old_rgb(function(&pane, "shape_color_field")).len() > 0 || !code(function(&pane, "field_theme_colors")).contains("theme_ten(") {
        found.push("shape_format_pane.rs: the fields' table is not the file's theme".to_string());
    }
    // The fields' tables are made when drawn, of `field_theme_colors`.
    let chrome = read("ibis-office-shell/src/chrome.rs");
    if !code(&chrome).contains("theme_rows(&editor.upgrade().map(|e|crate::shape_format_pane::field_theme_colors(") {
        found.push("chrome.rs: color_text_field does not make the rows of field_theme_colors".to_string());
    }
    // The document's shape styles and its inserted shape.
    let panel = read("ibis-office-docx/src/text_box_panel.rs");
    for name in ["shape_command", "shape_style_swatches", "apply_shape_style"] {
        let old = has_old_rgb(function(&panel, name));
        if !old.is_empty() {
            found.push(format!("text_box_panel.rs {name}: {old:?}"));
        }
    }
    if code(&panel).contains("SHAPE_STYLES: [(&str") {
        found.push("text_box_panel.rs: SHAPE_STYLES as RGB text".to_string());
    }
    if !code(function(&panel, "shape_style_swatches")).contains("shape_styles(") {
        found.push("text_box_panel.rs: shape_style_swatches does not take theme_color::shape_styles".to_string());
    }
    if !code(function(&panel, "shape_command")).contains("new_shape_colors(") {
        found.push("text_box_panel.rs: shape_command does not take theme_color::new_shape_colors".to_string());
    }
    // The shapes the workbook and the presentation insert, and the pictures of the shape galleries.
    let items = read("ibis-office-shell/src/shape_items.rs");
    for name in ["new_shape", "thumb_shape"] {
        let body = function(&items, name);
        let old = has_old_rgb(body);
        if !old.is_empty() {
            found.push(format!("shape_items.rs {name}: {old:?}"));
        }
        if !code(body).contains("new_shape_colors(") {
            found.push(format!("shape_items.rs {name}: does not take theme_color::new_shape_colors"));
        }
    }
    // The gallery's picture is the shape `thumb_shape` makes of the file's theme (#452 took it out of `shape_thumb`).
    if !code(function(&items, "shape_thumb")).contains("thumb_shape(&crate::format::theme_ten(editor)") {
        found.push("shape_items.rs shape_thumb: does not draw thumb_shape of the file's theme".to_string());
    }
    // The tool that inserts a document's shape with no colours given.
    let tool = read("ibis-doc-service/src/tools_docx_objects.rs");
    if !code(function(&tool, "insert_shape")).contains("new_shape_colors(") {
        found.push("tools_docx_objects.rs insert_shape: no new_shape_colors".to_string());
    }
    assert!(found.is_empty(), "made of the 2013 theme's RGB, not of the file's theme:\n{}", found.join("\n"));
}

#[test]
fn the_rule_sees_a_constant() {
    assert_eq!(has_old_rgb("let fill = Rgb(0x4472c4);"), vec!["4472C4"]);
    assert!(has_old_rgb("// 4472C4 was the 2013 colour\nlet c = new_shape_colors(&colors);").is_empty());
    assert_eq!(function("fn a() {\n    x\n}\nfn b() {\n}\n", "a"), "fn a() {\n    x\n}");
}
