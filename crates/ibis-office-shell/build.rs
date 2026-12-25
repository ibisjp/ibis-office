// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Embeds the bundled icons (`icons/material/*.svg` and `icons/ibis/*.svg` of this crate, where the app's
//! resources are kept: tasks/doc/crate-split-plan.md, 12.4) into the shell, so it serves them from memory on every
//! platform (see `icons.rs`).
//!
//! It also gives the version the app shows (`IBIS_VERSION`, from build-version.txt) and sets `cfg(headless_export)` where the
//! export is built: with the `export` feature, on macOS, Windows and Linux, where GPUI draws without a window (the same
//! rule as ibis-office-app's and ibis-office-render's build.rs).
//!
//! And it makes the menu layout's Rust tables (`menu_layout_data.rs` in `OUT_DIR`) from `menu-layout/*.tsv`, the one place
//! that says where a menu line is (K0283): a mistake in a table (a kind it does not know, a path to a submenu that is not open) stops
//! the build.

use std::fmt::Write as _;
use std::path::Path;

#[path = "build_menu_layout.rs"]
mod menu_layout_gen;

fn main() {
    app_version();
    menu_layout();
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    let dir = resources.join("material");
    println!("cargo:rerun-if-changed={}", dir.display());
    // The icons drawn for ibisOffice itself (icons/ibis/*.svg: line samples for the border styles, the merge menu) are
    // named "ibis/<file>".
    let own = resources.join("ibis");
    println!("cargo:rerun-if-changed={}", own.display());
    let list = |dir: &Path, prefix: &str| -> Vec<(String, std::path::PathBuf)> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".svg")).map(str::to_string))
            .collect();
        names.sort();
        names.into_iter().map(|n| (format!("{prefix}{n}"), dir.join(format!("{n}.svg")))).collect()
    };
    let mut out = String::from("/// The bundled icons, by name (file name without `.svg`; the ones drawn for ibisOffice: `ibis/<file name>`).\npub(crate) static MATERIAL_ICONS: &[(&str, &[u8])] = &[\n");
    for (name, path) in list(&dir, "").into_iter().chain(list(&own, "ibis/")) {
        writeln!(out, "    ({name:?}, include_bytes!({:?})),", path.display().to_string()).unwrap();
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("material_icons.rs");
    std::fs::write(dest, out).unwrap();

    let target = |name: &str| std::env::var(name).unwrap_or_default();
    let os = target("CARGO_CFG_TARGET_OS");
    println!("cargo::rustc-check-cfg=cfg(headless_export)");
    if std::env::var_os("CARGO_FEATURE_EXPORT").is_some() && (os == "macos" || os == "windows" || os == "linux") {
        println!("cargo::rustc-cfg=headless_export");
    }
}

/// The version the app shows (`IBIS_VERSION`), the one build-version.txt (at the top of the repository: a platform, a tab and its
/// version, per line) gives the platform built for: Windows, macOS, Linux or wasm. The same as ibis-office-app's build.rs.
fn app_version() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build-version.txt");
    println!("cargo:rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let target = |name: &str| std::env::var(name).unwrap_or_default();
    let platform = match (target("CARGO_CFG_TARGET_OS").as_str(), target("CARGO_CFG_TARGET_FAMILY").as_str()) {
        ("windows", _) => "Windows",
        ("macos", _) => "macOS",
        ("linux", _) => "Linux",
        ("android", _) => "Android",
        ("ios", _) => "iOS",
        (_, "wasm") => "wasm",
        (os, _) => panic!("build-version.txt has no line for {os}"),
    };
    let version = text
        .lines()
        .filter_map(|line| line.trim_end_matches('\r').split_once('\t'))
        .find(|(name, _)| name.trim() == platform)
        .map(|(_, version)| version.trim().to_string())
        .unwrap_or_else(|| panic!("build-version.txt has no {platform} line"));
    println!("cargo:rustc-env=IBIS_VERSION={version}");
}

/// The files of the layout, in the order they are read (a `from` line names a file read before it).
// ext-list-ok: names of screens (`menu-layout/<name>.tsv`), not extensions of documents
const MENU_LAYOUT_FILES: [&str; 6] = ["doc", "sheet", "slide", "pdf", "vsdx", "contexts"];

/// `menu-layout/*.tsv` -> `OUT_DIR/menu_layout_data.rs` (K0283; how a table is written: `build_menu_layout.rs`).
fn menu_layout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("menu-layout");
    println!("cargo:rerun-if-changed={}", dir.display());
    let read = |path: &Path| {
        println!("cargo:rerun-if-changed={}", path.display());
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let menus = menu_layout_gen::enum_variants(&read(&root.join("src/chrome.rs")), "MenuId");
    let contexts = menu_layout_gen::enum_variants(&read(&root.join("src/menu_context.rs")), "ContextMenu");
    let menus: Vec<&str> = menus.iter().map(String::as_str).filter(|m| *m != "Commands").collect();
    let contexts: Vec<&str> = contexts.iter().map(String::as_str).collect();
    let texts: Vec<(String, String)> = MENU_LAYOUT_FILES
        .iter()
        .map(|f| {
            let path = dir.join(format!("{f}.tsv"));
            (format!("crates/ibis-office-shell/menu-layout/{f}.tsv"), read(&path))
        })
        .collect();
    let files: Vec<(&str, &str, &str)> = MENU_LAYOUT_FILES.iter().zip(&texts).map(|(f, (p, t))| (*f, p.as_str(), t.as_str())).collect();
    let names = menu_layout_gen::Names { menus: &menus, contexts: &contexts };
    let out = menu_layout_gen::generate(&files, &names).unwrap_or_else(|e| panic!("the menu layout (K0283): {e}"));
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("menu_layout_data.rs");
    std::fs::write(dest, out).unwrap();
}
