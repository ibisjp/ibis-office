// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0152 (design: `tasks/doc/test-design/K0152-rest-pressed-colour.md`, K52-U1/U2/U4):
//! The pressed-state colour of buttons, menu rows, sheet tabs, status bar controls and panel close buttons is computed in ONE place
//! (`crates/ibis-office-shell/src/palette.rs`) with NO OS branch, written to ONE theme token (`theme.tokens.button_active`), and read
//! everywhere from that token rather than from `palette::pressed()`, `theme.button_active`, or literal colours in `.active(...)`.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == "tests" || name == "target" {
            continue;
        }
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Strip `#[cfg(test)]` tail of a file so production rules scan production code only.
fn production_slice(src: &str) -> &str {
    match src.find("#[cfg(test)]") {
        Some(pos) => &src[..pos],
        None => src,
    }
}

/// K52-U1 & K52-U4: single formula in `palette.rs`, single token `theme.tokens.button_active`, no `palette::pressed()` alias,
/// no `theme.button_active` legacy field usage, and no OS-specific branching in the pressed colour computation.
#[test]
fn k52_u1_u4_single_pressed_token_and_formula() {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    files.sort();

    let mut palette_pressed_calls = Vec::new();
    let mut legacy_theme_field = Vec::new();
    let mut token_writers = Vec::new();

    for path in &files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel.contains("/tests/") || rel.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        let prod = production_slice(&text);
        for (idx, line) in prod.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("palette::pressed") {
                palette_pressed_calls.push(format!("{rel}:{}: {trimmed}", idx + 1));
            }
            // Match `.button_active` that is NOT `.tokens.button_active` and NOT `button_active_color`.
            if trimmed.contains(".button_active") && !trimmed.contains(".tokens.button_active") {
                legacy_theme_field.push(format!("{rel}:{}: {trimmed}", idx + 1));
            }
            if trimmed.contains("tokens.button_active") && trimmed.contains('=') && !trimmed.contains("==") {
                // Distinguish a write (`theme.tokens.button_active = ...`) from a read (`let pressed = ...tokens.button_active;`).
                if let Some((lhs, _)) = trimmed.split_once('=')
                    && lhs.contains("tokens.button_active")
                {
                    token_writers.push(format!("{rel}:{}: {trimmed}", idx + 1));
                }
            }
        }
    }

    assert!(palette_pressed_calls.is_empty(), "K52-U1: palette::pressed() must be removed in favour of theme.tokens.button_active: {palette_pressed_calls:#?}");
    assert!(legacy_theme_field.is_empty(), "K52-U1: use theme.tokens.button_active instead of theme.button_active: {legacy_theme_field:#?}");
    assert_eq!(token_writers.len(), 1, "K52-U1: theme.tokens.button_active must be assigned in exactly one place (palette.rs), found: {token_writers:#?}");
    assert!(token_writers[0].starts_with("crates/ibis-office-shell/src/palette.rs:"), "K52-U1: writer must be in palette.rs: {}", token_writers[0]);

    // K52-U4: `button_active_color` in `palette.rs` must have no OS / target_family cfg branch.
    let palette = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/palette.rs")).unwrap();
    let start = palette.find("fn button_active_color()").expect("button_active_color in palette.rs");
    let end = start + palette[start..].find("\n}\n").expect("end of button_active_color") + 3;
    let body = &palette[start..end];
    assert!(body.contains("PRESSED_LAYER_ALPHA"), "button_active_color must use PRESSED_LAYER_ALPHA");
    assert!(!body.contains("cfg(") && !body.contains("target_os") && !body.contains("target_family"), "K52-U4: button_active_color must not branch by OS: {body}");
}

/// Extract the balanced argument list `(...)` starting at the `(` of `.active(` or `.group_active(`.
fn extract_call_args(haystack: &str, open_paren: usize) -> &str {
    let mut depth = 0usize;
    for (off, ch) in haystack[open_paren..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &haystack[open_paren..=open_paren + off];
                }
            }
            _ => {}
        }
    }
    &haystack[open_paren..]
}

/// K52-U1 & K52-U2: every UI `.active(...)` / `.group_active(...)` style call under `crates/` uses the theme token
/// (`button_active` / `pressed`), never a hardcoded colour or a different token like `secondary_active`.
#[test]
fn k52_u2_every_active_style_uses_single_token() {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    files.sort();

    let mut bad = Vec::new();
    let mut checked = 0usize;

    for path in &files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel.contains("/tests/") || rel.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        let prod = production_slice(&text);
        let lines: Vec<&str> = prod.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            let marker = if let Some(pos) = line.find(".group_active(") {
                Some(pos + ".group_active".len())
            } else if let Some(pos) = line.find(".active(") {
                let after = &line[pos + ".active(".len()..];
                let is_ui = after.starts_with('|') || after.starts_with("move |") || line.contains("ButtonCustomVariant") || after.contains("button_active");
                is_ui.then_some(pos + ".active".len())
            } else {
                None
            };
            let Some(paren_in_line) = marker else { continue };
            checked += 1;
            let tail: String = std::iter::once(&line[paren_in_line..]).chain(lines[i + 1..(i + 5).min(lines.len())].iter().copied()).collect::<Vec<_>>().join(" ");
            let args = extract_call_args(&tail, 0);
            let uses_token = args.contains("button_active") || args.contains("pressed");
            let uses_forbidden = args.contains("hsla(") || args.contains("rgb(") || args.contains("rgba(") || args.contains("secondary_active") || args.contains("palette::pressed");
            if !uses_token || uses_forbidden {
                bad.push(format!("{rel}:{}: {args}", i + 1));
            }
        }
    }

    assert!(checked >= 8, "expected to inspect at least 8 UI .active() sites across shell/xlsx, got {checked}");
    assert!(bad.is_empty(), "K52-U2: UI .active()/.group_active() sites must use theme.tokens.button_active: {bad:#?}");
}
