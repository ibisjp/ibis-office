// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Static/structural rule tests for GitHub issue #252 Phase 1
//! (`tasks/doc/test-design/issue-252-vba.md`: RT1, RT2, RT6).

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// RT1 (R01, R03): `ibis-office-app`, `ibis-office-xlsx`, and `ibis-office-shell` must NEVER
/// link `ibis-vba` or `ibis-vba-runtime` (only `ibis-vba-abi` is permitted).
#[test]
fn rt1_app_crates_do_not_link_vba_runtime() {
    let root = repo_root();
    let manifests = [
        "crates/ibis-office-app/Cargo.toml",
        "crates/ibis-office-xlsx/Cargo.toml",
        "crates/ibis-office-shell/Cargo.toml",
        "crates/ibis-office-com/Cargo.toml",
    ];
    for rel in manifests {
        let content = std::fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
        for (line_no, raw_line) in content.lines().enumerate() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            for forbidden in ["ibis-vba-runtime", "ibis_vba_runtime"] {
                assert!(
                    !line.contains(forbidden),
                    "RT1 violation: {rel}:{} references forbidden crate `{forbidden}`: {raw_line}",
                    line_no + 1
                );
            }
            // Reject `ibis-office-com` from main app / format / shell crates (D7: standalone exe only).
            if rel != "crates/ibis-office-com/Cargo.toml" && line.contains("ibis-office-com") {
                panic!(
                    "RT1/D7 violation: {rel}:{} must not link standalone COM server `ibis-office-com`: {raw_line}",
                    line_no + 1
                );
            }
            // Reject `ibis-vba` unless it is specifically `ibis-vba-abi`.
            if line.contains("ibis-vba") && !line.contains("ibis-vba-abi") {
                panic!(
                    "RT1 violation: {rel}:{} directly depends on `ibis-vba` (only `ibis-vba-abi` is allowed): {raw_line}",
                    line_no + 1
                );
            }
        }
    }
    // Positive check: `ibis-office-xlsx` links `ibis-vba-abi`.
    let xlsx_toml = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/Cargo.toml"))
        .expect("read xlsx Cargo.toml");
    assert!(
        xlsx_toml.contains("ibis-vba-abi"),
        "RT1: ibis-office-xlsx must depend on ibis-vba-abi"
    );
}

/// RT2 (R05): every `extern "C"` export in `crates/ibis-vba-runtime/src/` must go through
/// `catch_unwind` so no Rust panic can unwind across the FFI boundary.
#[test]
fn rt2_all_ffi_exports_use_catch_unwind() {
    let root = repo_root();
    let src_dir = root.join("crates/ibis-vba-runtime/src");
    let mut rs_files = Vec::new();
    fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                collect_rs(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    collect_rs(&src_dir, &mut rs_files);
    assert!(!rs_files.is_empty(), "RT2: crates/ibis-vba-runtime/src must contain Rust files");

    let mut exported_fns = Vec::new();
    for path in rs_files {
        let src = std::fs::read_to_string(&path).expect("read runtime source");
        let lines: Vec<&str> = src.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            if line.contains("extern \"C\" fn ") && line.trim_start().starts_with("pub ") {
                let sig = line.trim();
                let fn_name = sig
                    .split("extern \"C\" fn ")
                    .nth(1)
                    .and_then(|s| s.split('(').next())
                    .unwrap_or("<unknown>")
                    .trim();
                // Extract the balanced-brace body of this function.
                let mut depth = 0i32;
                let mut started = false;
                let mut body = String::new();
                for &bline in &lines[idx..] {
                    body.push_str(bline);
                    body.push('\n');
                    for ch in bline.chars() {
                        if ch == '{' {
                            depth += 1;
                            started = true;
                        } else if ch == '}' {
                            depth -= 1;
                        }
                    }
                    if started && depth == 0 {
                        break;
                    }
                }
                assert!(
                    body.contains("catch_unwind"),
                    "RT2 violation: FFI export `{fn_name}` in {} does not use `catch_unwind`",
                    path.display()
                );
                exported_fns.push(fn_name.to_string());
            }
        }
    }

    for required in [
        "ibis_vba_abi_version",
        "ibis_vba_session_new",
        "ibis_vba_session_free",
        "ibis_vba_invoke",
        "ibis_vba_free_buf",
    ] {
        assert!(
            exported_fns.iter().any(|n| n == required),
            "RT2: missing required C ABI export `{required}` (found: {exported_fns:?})"
        );
    }
}

/// RT6 (R06): Windows, macOS, Linux packaging, signing, and updater files must all include the
/// `ibis_vba` dynamic library.
#[test]
fn rt6_packaging_and_signing_include_vba_lib() {
    let root = repo_root();
    let checks: &[(&str, &[&str])] = &[
        (
            "scripts/bundle-windows.ps1",
            &[
                "ibis-vba-runtime",
                "ibis_vba.dll",
                "ibis_vba.pdb",
                "$app\\bin\\ibis_vba.dll",
                "ibis-office-com",
                "ibis-office-com.exe",
                "ibis_office_com.pdb",
                "$app\\bin\\ibis-office-com.exe",
            ],
        ),
        (
            "crates/ibis-office-updater/distributed-files.txt",
            &["bin/ibis_vba.dll", "bin/ibis-office-com.exe"],
        ),
        (
            "scripts/bundle-macos.sh",
            &["ibis-vba-runtime", "Contents/Frameworks/libibis_vba.dylib", "libibis_vba.dylib.dSYM"],
        ),
        (
            "scripts/notarize-macos.sh",
            &["Contents/Frameworks/libibis_vba.dylib"],
        ),
        (
            "scripts/bundle-linux.sh",
            &["ibis-vba-runtime", "usr/lib/libibis_vba.so"],
        ),
        (
            "scripts/bundle-flatpak.sh",
            &["ibis-vba-runtime", "libibis_vba.so"],
        ),
        (
            "crates/ibis-office-app/linux/jp.ne.ibis.ibisOffice.yml",
            &["staged/lib/libibis_vba.so", "/app/lib/libibis_vba.so"],
        ),
    ];
    for (rel, needles) in checks {
        let content = std::fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("RT6: failed to read {rel}: {e}"));
        for needle in *needles {
            assert!(
                content.contains(needle),
                "RT6 violation: {rel} must reference `{needle}`"
            );
        }
    }
}

/// RT3 (R16): `crates/ibis-office-xlsx/src/vba_*` must NEVER hand-roll popups, timers, or
/// thread-locals (`deferred(`, `anchored(`, `POPUP_PRIORITY`, `Instant::now`, `SystemTime::now`,
/// `thread_local!`).
#[test]
fn rt3_vbe_ui_uses_shared_parts_and_clock() {
    let root = repo_root();
    let xlsx_src = root.join("crates/ibis-office-xlsx/src");
    let forbidden = [
        "deferred(",
        "anchored(",
        "POPUP_PRIORITY",
        "Instant::now",
        "SystemTime::now",
        "thread_local!",
    ];
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&xlsx_src).expect("read xlsx src") {
        let path = entry.expect("dir entry").path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with("vba_") || !fname.ends_with(".rs") {
            continue;
        }
        checked += 1;
        let src = std::fs::read_to_string(&path).expect("read vba_*.rs");
        for (line_no, raw_line) in src.lines().enumerate() {
            let trimmed = raw_line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for pat in forbidden {
                // (A call of that name, not of one that ends with it: `close_dialog_deferred(` is the shared way to close a dialog.)
                let called = trimmed.match_indices(pat).any(|(at, _)| !trimmed[..at].ends_with(|c: char| c == '_' || c.is_alphanumeric()));
                assert!(
                    !called,
                    "RT3 violation in {fname}:{}: forbidden pattern `{pat}`: {raw_line}",
                    line_no + 1
                );
            }
        }
    }
    assert!(
        checked >= 3,
        "RT3: expected vba_loader.rs, vba_bridge.rs, vba_ui.rs (checked {checked})"
    );
}

/// RT4 (R12, R14): VBA runtime & host code must NEVER contain process spawning
/// (`std::process::Command`, `ShellExecute`), `.NET CLR` (`mscoree.dll`, `CLRCreateInstance`), or
/// unguarded `ADODB` host access.
#[test]
fn rt4_no_forbidden_process_clr_or_adodb() {
    let root = repo_root();
    let dirs = [
        root.join("crates/ibis-vba/src"),
        root.join("crates/ibis-vba-abi/src"),
        root.join("crates/ibis-vba-runtime/src"),
    ];
    let forbidden = [
        "std::process::Command",
        "process::Command",
        "ShellExecute",
        "mscoree.dll",
        "CLRCreateInstance",
        "BindAsLegacyV2Runtime",
        "std::net::TcpStream",
        "std::net::UdpSocket",
    ];
    fn scan_dir(dir: &Path, forbidden: &[&str], count: &mut usize) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                scan_dir(&path, forbidden, count);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                *count += 1;
                let src = std::fs::read_to_string(&path).expect("read rs");
                for (line_no, raw_line) in src.lines().enumerate() {
                    let trimmed = raw_line.trim_start();
                    if trimmed.starts_with("//") {
                        continue;
                    }
                    for pat in forbidden {
                        assert!(
                            !trimmed.contains(pat),
                            "RT4 violation in {}:{}: forbidden `{pat}`: {raw_line}",
                            path.display(),
                            line_no + 1
                        );
                    }
                }
            }
        }
    }
    let mut count = 0usize;
    for d in &dirs {
        scan_dir(d, &forbidden, &mut count);
    }
    assert!(count >= 40, "RT4: scanned unexpectedly few VBA files ({count})");

    // Also verify `crates/ibis-office-xlsx/src/vba_*.rs` has zero forbidden patterns.
    let xlsx_src = root.join("crates/ibis-office-xlsx/src");
    for entry in std::fs::read_dir(&xlsx_src).expect("read xlsx src") {
        let path = entry.expect("entry").path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with("vba_") || !fname.ends_with(".rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read vba_*.rs");
        for (line_no, raw_line) in src.lines().enumerate() {
            let trimmed = raw_line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for pat in forbidden {
                assert!(
                    !trimmed.contains(pat),
                    "RT4 violation in {fname}:{}: forbidden `{pat}`: {raw_line}",
                    line_no + 1
                );
            }
        }
    }
}

/// RT5 (R15 / D6): All VBA View-menu and VBE i18n keys must exist in ALL 20 language TSVs, and
/// dialog-opening menu items (`xlsx.open-vba-editor`, `xlsx.open-vba-macros`) must end with `…`.
#[test]
fn rt5_all_vba_i18n_keys_in_20_languages() {
    let root = repo_root();
    let i18n_dir = root.join("crates/ibis-office-base/i18n");
    let langs = [
        "ar", "de", "en", "es", "fr", "he", "hi", "id", "it", "ja",
        "ko", "nl", "pl", "pt", "ru", "th", "tr", "vi", "zh-Hans", "zh-Hant",
    ];
    let dialog_menu_keys = ["xlsx.open-vba-editor", "xlsx.open-vba-macros"];
    let required_keys = [
        "xlsx.open-vba-editor",
        "xlsx.open-vba-macros",
        "xlsx.record-macro",
        "xlsx.stop-recording-macro",
        "xlsx.vba.runtime-unavailable-title",
        "xlsx.vba.runtime-unavailable",
        "xlsx.infobar.vba.title",
        "xlsx.infobar.vba.message",
        "xlsx.infobar.vba.enable",
        "xlsx.infobar.vba-adodb.title",
        "xlsx.infobar.vba-adodb.message",
        "xlsx.infobar.vba-adodb.allow",
        "xlsx.vba.editor-title",
        "xlsx.vba.macros-title",
        "xlsx.vba.module",
        "xlsx.vba.code",
        "xlsx.vba.procedure",
        "xlsx.vba.run",
        "xlsx.vba.save-project",
        "xlsx.vba.add-module",
        "xlsx.vba.delete-module",
        "xlsx.vba.complete",
        "xlsx.vba.module-actions",
        "xlsx.vba.immediate",
        "xlsx.vba.diagnostics",
        "xlsx.vba.no-errors",
        "xlsx.vba.debug-start",
        "xlsx.vba.debug-step-in",
        "xlsx.vba.debug-step-over",
        "xlsx.vba.debug-continue",
        "xlsx.vba.debug-stop",
        "xlsx.vba.debug-breakpoint",
        "xlsx.vba.debug-watch",
        "xlsx.vba.debug-eval",
        "xlsx.vba.debug-locals",
        "xlsx.vba.sqlite-db",
        "xlsx.vba.record-started",
        "xlsx.vba.record-stopped",
        "xlsx.vba.save-as-xlsm-notice",
        "xlsx.vba.project-saved",
        "xlsx.vba.read-only-blocked",
        "xlsx.vba.no-macros",
        "xlsx.vba.userform-title",
    ];

    for lang in langs {
        let tsv_path = i18n_dir.join(lang).join("xlsx.tsv");
        let text = std::fs::read_to_string(&tsv_path)
            .unwrap_or_else(|e| panic!("RT5: failed to read {}: {e}", tsv_path.display()));
        let mut map = std::collections::HashMap::new();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                map.insert(k.to_owned(), v.to_owned());
            }
        }
        for key in required_keys {
            let val = map
                .get(key)
                .unwrap_or_else(|| panic!("RT5: missing key `{key}` in {lang}/xlsx.tsv"));
            assert!(
                !val.trim().is_empty(),
                "RT5: empty translation for `{key}` in {lang}/xlsx.tsv"
            );
            if dialog_menu_keys.contains(&key) {
                assert!(
                    val.ends_with('…'),
                    "RT5: dialog-opening menu item `{key}` in {lang}/xlsx.tsv must end with `…`, got `{val}`"
                );
            }
        }
    }

    // D6: Verify View menu placement ONLY in `sheet.tsv` (NEVER top-level `Developer` / `開発`,
    // and NEVER in `doc.tsv` or `slide.tsv`).
    let sheet_tsv = std::fs::read_to_string(root.join("crates/ibis-office-shell/menu-layout/sheet.tsv"))
        .expect("read sheet.tsv");
    for cmd in ["xlsx.open-vba-editor", "xlsx.open-vba-macros", "xlsx.record-macro"] {
        assert!(
            sheet_tsv.lines().any(|l| l.starts_with("View\t") && l.contains(cmd)),
            "RT5/D6: `{cmd}` must be inside `View` menu in sheet.tsv"
        );
    }
    assert!(
        !sheet_tsv.lines().any(|l| l.starts_with("Developer\t")),
        "RT5/D6: top-level `Developer` menu must NOT exist in sheet.tsv"
    );
    for other in ["doc.tsv", "slide.tsv"] {
        let content = std::fs::read_to_string(
            root.join("crates/ibis-office-shell/menu-layout").join(other),
        )
        .expect("read other menu tsv");
        for cmd in ["xlsx.open-vba-editor", "xlsx.open-vba-macros", "xlsx.record-macro"] {
            assert!(
                !content.contains(cmd),
                "RT5/D6: `{cmd}` must NOT appear in {other}"
            );
        }
    }
}
