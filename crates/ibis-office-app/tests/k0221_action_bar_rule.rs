// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0221 rule tests (`tasks/doc/test-design/k0221-action-bar-types.md` T07/T08/T14,
//! `tasks/doc/test-design/k0221-compress-ok-cancel.md` T12/T13/T14/T15).

use std::path::{Path, PathBuf};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

#[test]
fn t12_t13_t14_t15_compress_single_dialog_typed_action_bar_and_all_desktop_oses() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);

    let shared = "ibis-office-shell/src/compress.rs";
    let docx_compress = "ibis-office-docx/src/compress_panel.rs";
    let mut builders = Vec::new();
    let mut dialog_calls = 0usize;

    for file in &files {
        let rel = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
        let prod_lines = production(&text);
        let prod: String = prod_lines.iter().map(|(_, l)| *l).collect::<Vec<_>>().join("\n");

        if prod.contains("docx.compress.entire-file") || prod.contains("docx.compress.target") {
            builders.push(rel.clone());
        }
        dialog_calls += prod.matches("compress_dialog(").count();
        if rel == shared {
            dialog_calls -= prod.matches("fn compress_dialog(").count();
        }
        assert!(
            !prod.contains("compress-apply") && !prod.contains("compress.apply\""),
            "T14 {rel}: stale 適用 key for compress dialog found"
        );
        if rel == shared {
            assert!(prod.contains("ActionBar::ok_cancel("), "T13 {shared} must use typed ActionBar::ok_cancel");
            assert!(!prod.contains("ActionDefinition::new("), "T13 {shared} must not build ActionDefinition::new manually");
            assert!(!prod.contains("_shell.apply"), "T13 {shared} must not contain _shell.apply");
        }
        if rel == docx_compress {
            assert!(!prod.contains("ActionDefinition::new("), "T12/T13 {docx_compress} must not build ActionDefinition::new");
            assert!(!prod.contains("radio_button(") && !prod.contains("checkbox_row("), "T12 {docx_compress} must delegate UI to compress_dialog");
            assert!(!prod.contains("_shell.apply"), "T13 {docx_compress} must not contain _shell.apply");
            assert!(!prod.contains("target_os = \"macos\""), "K0221 {docx_compress} must not gate picture compression to macOS only");
        }
    }

    assert_eq!(builders, vec![shared.to_string()], "T12 compress dialog UI must live in {shared} only");
    assert_eq!(dialog_calls, 2, "T14 both docx and pptx must call compress_dialog");

    // T14: no duplicate `pptx.compress.*` or `docx.compress.apply` keys left in any of the 19 i18n languages.
    let i18n_root = crates.join("ibis-office-base/i18n");
    for lang in std::fs::read_dir(&i18n_root).unwrap().flatten() {
        if !lang.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(lang.path()).unwrap().flatten() {
            let text = std::fs::read_to_string(f.path()).unwrap_or_default();
            for line in text.lines() {
                assert!(
                    !line.starts_with("pptx.compress.") && !line.starts_with("docx.compress.apply\t"),
                    "T14 stale compress i18n key in {}: {line}",
                    f.path().display()
                );
            }
        }
    }

    // T15: `k0134_controls_press.rs` covers `ibis-office-shell/src/compress.rs` and does not keep stale `compress_panel.rs`.
    let press_src = std::fs::read_to_string(crates.join("ibis-office-app/src/tests/shell/k0134_controls_press.rs")).unwrap();
    assert!(press_src.contains("ibis-office-shell/src/compress.rs"), "T15 k0134_controls_press.rs must cover ibis-office-shell/src/compress.rs");
    assert!(!press_src.contains("ibis-office-docx/src/compress_panel.rs"), "T15 k0134_controls_press.rs must not list migrated compress_panel.rs in UNCLAIMED");
}

#[test]
fn t07_t08_t14_migrated_screens_zero_apply_action_bars_and_panel_rule() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);

    // Every migrated single-dialog / panel file (all 35 migrated files across shell, docx, pptx, xlsx)
    // must never regress to raw ActionDefinition::new or dialog_cancel_definition / dialog_close_definition.
    let migrated = [
        // Shell (11)
        "ibis-office-shell/src/compress.rs",
        "ibis-office-shell/src/crop_panel.rs",
        "ibis-office-shell/src/frame_panel.rs",
        "ibis-office-shell/src/glow_panel.rs",
        "ibis-office-shell/src/gradient_panel.rs",
        "ibis-office-shell/src/header_footer.rs",
        "ibis-office-shell/src/insets_panel.rs",
        "ibis-office-shell/src/paragraph_panel.rs",
        "ibis-office-shell/src/shadow_panel.rs",
        "ibis-office-shell/src/size_panel.rs",
        "ibis-office-shell/src/theme_colors.rs",
        // DOCX (10)
        "ibis-office-docx/src/borders_shading.rs",
        "ibis-office-docx/src/color_panel.rs",
        "ibis-office-docx/src/compress_panel.rs",
        "ibis-office-docx/src/control_panel.rs",
        "ibis-office-docx/src/font_panel.rs",
        "ibis-office-docx/src/link_panel.rs",
        "ibis-office-docx/src/paragraph_panel.rs",
        "ibis-office-docx/src/ruby_panel.rs",
        "ibis-office-docx/src/style_panel.rs",
        "ibis-office-docx/src/table_size_panel.rs",
        // PPTX (9)
        "ibis-office-pptx/src/animation_ui.rs",
        "ibis-office-pptx/src/cell_size_panel.rs",
        "ibis-office-pptx/src/grid_guides_panel.rs",
        "ibis-office-pptx/src/layout_panel.rs",
        "ibis-office-pptx/src/links.rs",
        "ibis-office-pptx/src/properties_panel.rs",
        "ibis-office-pptx/src/section_panel.rs",
        "ibis-office-pptx/src/show_panel.rs",
        "ibis-office-pptx/src/timing_panel.rs",
        // XLSX (5)
        "ibis-office-xlsx/src/custom_format.rs",
        "ibis-office-xlsx/src/goal_seek.rs",
        "ibis-office-xlsx/src/phonetic.rs",
        "ibis-office-xlsx/src/properties_panel.rs",
        "ibis-office-xlsx/src/sparkline_dialog.rs",
    ];

    // T14: right-pane LiveUpdate panels must never carry OK / Cancel / Close.
    let live_update_panels = [
        "ibis-office-docx/src/borders_shading.rs",
        "ibis-office-xlsx/src/custom_format.rs",
    ];

    let mut apply_button_hits = Vec::new();
    let mut seen_migrated = std::collections::BTreeSet::new();

    for file in &files {
        let rel = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "ibis-office-shell/src/chrome/action_bar.rs" {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned();
        let prod_lines = production(&text);
        let prod: String = prod_lines.iter().map(|(_, l)| *l).collect::<Vec<_>>().join("\n");

        if migrated.contains(&rel.as_str()) {
            seen_migrated.insert(rel.clone());
        }
        if live_update_panels.contains(&rel.as_str()) {
            assert!(
                prod.contains("LiveUpdate::apply_footer("),
                "T14 {rel}: right-pane LiveUpdate panel must use typed LiveUpdate::apply_footer"
            );
            for forbidden in [
                "ActionBar::ok(",
                "ActionBar::ok_cancel(",
                "ActionBar::ok_close_apply(",
                "ActionBar::close(",
                "dialog_cancel_definition(",
                "dialog_close_definition(",
            ] {
                assert!(
                    !prod.contains(forbidden),
                    "T14 {rel}: right-pane panel must not carry dialog action `{forbidden}`"
                );
            }
        }

        for (line_no, line) in prod_lines {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if migrated.contains(&rel.as_str()) {
                assert!(
                    !trimmed.contains("ActionDefinition::new("),
                    "T07 {rel}:{line_no}: migrated screen uses raw ActionDefinition::new"
                );
                assert!(
                    !trimmed.contains("dialog_cancel_definition(") && !trimmed.contains("dialog_close_definition("),
                    "T08 {rel}:{line_no}: migrated screen uses raw dialog_*_definition"
                );
            }
            if trimmed.contains("\"_shell.apply\"") && !trimmed.contains("MenuItem") && !trimmed.contains("menu") {
                apply_button_hits.push(format!("{rel}:{line_no}: {trimmed}"));
            }
        }
    }

    assert_eq!(seen_migrated.len(), migrated.len(), "every listed migrated file must exist");

    // T08: zero ActionBar `_shell.apply` buttons remain anywhere outside `chrome/action_bar.rs`.
    // The sole non-menu `_shell.apply` in production is an inline body row button inside `protection.rs` (`allow-ranges-add`).
    let unexpected: Vec<_> = apply_button_hits
        .iter()
        .filter(|h| !h.starts_with("ibis-office-xlsx/src/protection.rs:"))
        .collect();
    assert!(
        unexpected.is_empty(),
        "T08 violated: non-menu `_shell.apply` buttons remain outside action_bar.rs: {unexpected:?}"
    );
}
