// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 1 structural rule tests (L4 / T17 / L8 / T25):
//! 1. Single severity enum (`AccessibilitySeverity`) and single rule table (`RULE_SPECS`) live only in
//!    `crates/ibis-formats/src/accessibility.rs`; none of the 3 screen crates (`ibis-office-docx`,
//!    `ibis-office-xlsx`, `ibis-office-pptx`) define their own `enum IssueCategory` / `enum IssueSeverity`
//!    or duplicate link-phrase / contrast-formula tables.
//! 2. Every rule key and severity key in `RULE_SPECS` exists in all 19 languages' `shell.tsv` and
//!    contains no third-party product names.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ibis_formats::accessibility::{AccessibilitySeverity, RULE_SPECS};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" && entry.file_name() != "target" {
                walk_rs(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn issue417_t17_one_rule_table_for_every_screen() {
    let root = repo_root();
    let forbidden_defs = [
        "enum IssueCategory",
        "enum IssueSeverity",
        "const VAGUE_PHRASES",
        "fn linear_srgb_component(",
    ];

    for screen in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        let mut files = Vec::new();
        walk_rs(&root.join("crates").join(screen).join("src"), &mut files);
        let mut uses_shared = false;
        for file in files {
            let src = std::fs::read_to_string(&file).expect("read rs");
            let code: String = src
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            if code.contains("ibis_formats::accessibility::") {
                uses_shared = true;
            }
            for pat in forbidden_defs {
                assert!(
                    !code.contains(pat),
                    "{}: forbidden per-screen accessibility definition `{pat}` (must live in ibis_formats::accessibility)",
                    file.display()
                );
            }
        }
        assert!(uses_shared, "{screen} must use the shared ibis_formats::accessibility engine");
    }

    // Rule IDs in RULE_SPECS are unique
    let mut ids = HashSet::new();
    for spec in RULE_SPECS {
        assert!(ids.insert(spec.id), "duplicate rule id in RULE_SPECS: {}", spec.id);
    }

    // All 19 languages have every rule title/desc key and severity key, with zero product names
    let i18n_root = root.join("crates/ibis-office-base/i18n");
    let mut lang_dirs: Vec<PathBuf> = std::fs::read_dir(&i18n_root)
        .expect("read i18n dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    lang_dirs.sort();
    assert!(
        lang_dirs.len() >= 20,
        "expected at least 20 i18n language directories (including pl), found {}",
        lang_dirs.len()
    );

    let mut required_keys: Vec<&'static str> = vec![
        AccessibilitySeverity::Error.i18n_key(),
        AccessibilitySeverity::Warning.i18n_key(),
        AccessibilitySeverity::Notice.i18n_key(),
        "a11y.truncated",
    ];
    for spec in RULE_SPECS {
        required_keys.push(spec.title_key);
        required_keys.push(spec.desc_key);
    }

    let forbidden_products = ["Microsoft Word", "Microsoft Excel", "PowerPoint"];
    for lang_dir in lang_dirs {
        let tsv_path = lang_dir.join("shell.tsv");
        let content = std::fs::read_to_string(&tsv_path).expect("read shell.tsv");
        let map: std::collections::HashMap<&str, &str> = content
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .collect();
        for key in &required_keys {
            let val = map
                .get(key)
                .unwrap_or_else(|| panic!("missing i18n key `{key}` in {}", tsv_path.display()));
            assert!(!val.trim().is_empty(), "empty i18n key `{key}` in {}", tsv_path.display());
            for prod in forbidden_products {
                assert!(
                    !val.contains(prod),
                    "product name `{prod}` forbidden in UI text `{key}` of {}",
                    tsv_path.display()
                );
            }
        }
    }
}

/// #417 T23 regression rule: shared chrome controls and all 3 accessibility panels must expose
/// AccessKit / Windows UIA roles and non-empty accessible labels.
#[test]
fn issue417_t23_shared_uia_roles_and_labels() {
    let root = repo_root();

    // 1. Shared navigable_panel_list sets Role::List in chrome/keyboard.rs.
    let kb = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/chrome/keyboard.rs")).expect("read keyboard.rs");
    assert!(kb.contains("Role::List"), "chrome/keyboard.rs must set Role::List for T23 UIA exposure");

    // 2. All 3 screens' accessibility panels expose Role::List, Role::ListItem, Role::Status, and aria_label.
    for rel in [
        "crates/ibis-office-docx/src/accessibility.rs",
        "crates/ibis-office-xlsx/src/accessibility_panel.rs",
        "crates/ibis-office-pptx/src/accessibility_panel.rs",
    ] {
        let src = std::fs::read_to_string(root.join(rel)).expect("read accessibility panel");
        for marker in ["navigable_panel_list(", "Role::List", "Role::ListItem", "Role::Status", ".aria_label("] {
            assert!(src.contains(marker), "{rel} must contain `{marker}` so issue cards appear as UIA ListItem with non-empty Name");
        }
    }

    // 3. Shared shell chrome surfaces and GPUI forks expose accessible labels (no silent empty Name on buttons/sliders/inputs).
    for (rel, markers) in [
        ("crates/ibis-office-shell/src/chrome/icon_button.rs", &["Role::Button", ".aria_label(aria_label)"][..]),
        ("crates/ibis-office-shell/src/chrome/panel.rs", &["Role::Button", ".aria_label(crate::i18n::text(\"_shell.close\"))"][..]),
        ("crates/ibis-office-shell/src/chrome/slider.rs", &[".accessibility_label(label)"][..]),
        ("crates/ibis-office-shell/src/chrome/control_row.rs", &["slider.aria_label("][..]),
        ("crates/ibis-office-shell/src/chrome/number_stepper.rs", &[".aria_label(label)", ".accessibility_label(label)"][..]),
        ("crates/ibis-office-shell/src/chrome/font_size.rs", &[".aria_label(crate::i18n::text(\"toolbar.customize.font-size\"))"][..]),
        ("crates/ibis-office-shell/src/chrome/tab_bar.rs", &["Role::Tab", "Role::Button", ".aria_label("][..]),
        ("crates/ibis-office-shell/src/menu_bar.rs", &[".accessibility_label(menu_label)", "Role::Button"][..]),
        ("crates/ibis-office-shell/src/status_bar.rs", &[".aria_label(crate::i18n::text(\"view.zoom\"))", "Role::Button"][..]),
        ("forks/gpui-component/src/button/button.rs", &["self.tooltip"][..]),
        ("forks/gpui-base/src/slider.rs", &["pub fn accessibility_label", "this.aria_label(label)"][..]),
        ("forks/gpui-component/src/slider.rs", &["pub fn accessibility_label", "this.accessibility_label(label)"][..]),
    ] {
        let src = std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        for m in markers {
            assert!(src.contains(m), "{rel} missing `{m}` required for T23 UIA Name/Role exposure");
        }
    }
}
