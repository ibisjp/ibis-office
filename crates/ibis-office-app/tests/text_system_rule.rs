// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A font number (`FontId`) means a font only in the text system that gave it. Two rules keep the numbers of one from being used in another (the panic in DirectWrite's `font_metrics`
//! after a copy of shapes, the whole run of 2026-12-15):
//! 1. a platform, and with it a new text system, is made only by `export.rs` (`headless_app`, which tells the caches with `text_system_replaced`) and the scenarios' harness; code that draws
//!    beside the window's app takes the text system of that app (`TextSystem::platform_text_system`). A line with another reason says so with `// text-system-ok: <reason>`;
//! 2. a `thread_local!` cache that holds shaped lines or font numbers is keyed by the text system and `fonts_generation`: it is in `CACHES` with how.

mod production_source;

use std::path::{Path, PathBuf};

fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !["tests", "target", "examples"].iter().any(|n| entry.file_name() == *n) {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    walk(crates, &mut files);
    assert!(files.len() > 200, "found only {} files under {}", files.len(), crates.display());
    files
        .into_iter()
        .map(|f| (f.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&f).unwrap_or_default()))
        .collect()
}

fn makes_a_platform(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//") && !line.contains("text-system-ok:") && code.contains("platform::current_platform(")
}

#[test]
fn only_the_export_and_the_scenarios_make_a_text_system() {
    let allowed = ["ibis-office-app/src/export.rs", "ibis-office-shell/src/scenario.rs"];
    let mut found = Vec::new();
    for (file, text) in sources() {
        if allowed.contains(&file.as_str()) {
            continue;
        }
        found.extend(production_source::production(&text).into_iter().filter(|(_, l)| makes_a_platform(l)).map(|(n, l)| format!("{file}:{n}: {}", l.trim())));
    }
    assert!(found.is_empty(), "a text system beside the app's (use `cx.text_system().platform_text_system()`, or say why with `// text-system-ok: <reason>`):\n{}", found.join("\n"));
}

/// (file, static, how it is kept to one text system)
const CACHES: &[(&str, &str, &str)] = &[
    ("ibis-office-render/src/rich_text.rs", "LINE_SHAPES", "the text system's address and fonts_generation are in the key"),
    ("ibis-office-render/src/shape_view.rs", "PAIR_KERNING", "own_font_caches empties it when either changes"),
    ("ibis-office-render/src/shape_view.rs", "SHAPER_DATA", "own_font_caches empties it when either changes"),
    ("ibis-office-docx/src/page_view.rs", "CLUSTER_SHAPES", "ts_gen (both) is in the key"),
    ("ibis-office-xlsx/src/sheet_view.rs", "SHAPED_TEXTS", "ts_key (both) is in the key"),
    ("ibis-office-xlsx/src/sheet_ui.rs", "HEADER_SHAPES", "ts_gen (both) is in the key"),
];

#[test]
fn caches_of_shaped_text_are_kept_to_one_text_system() {
    let mut found = Vec::new();
    for (file, text) in sources() {
        for (n, line) in production_source::production(&text) {
            let code = line.trim_start();
            let Some(name) = code.strip_prefix("pub ").unwrap_or(code).strip_prefix("static ").and_then(|s| s.split(':').next()) else { continue };
            if (code.contains("ShapedLine") || code.contains("FontId") || code.contains("LineLayout")) && !CACHES.iter().any(|(f, s, _)| *f == file && *s == name) {
                found.push(format!("{file}:{n}: {name}"));
            }
        }
    }
    assert!(found.is_empty(), "a cache of font numbers with no word on whose they are (key it by the text system and `fonts_generation`, and add it to CACHES):\n{}", found.join("\n"));
}

#[test]
fn the_list_has_no_old_names() {
    let sources = sources();
    for (file, name, _) in CACHES {
        assert!(sources.iter().any(|(f, text)| f == file && text.contains(&format!("static {name}:"))), "{file}: no static {name}");
    }
}

#[test]
fn the_search_finds_a_platform() {
    assert!(makes_a_platform("    let platform = gpui_kit::platform::current_platform(false);"));
    assert!(!makes_a_platform("    // gpui_kit::platform::current_platform(false)"));
    assert!(!makes_a_platform("    let system = gpui_kit::platform::current_platform(false); // text-system-ok: the pasteboard only"));
}
