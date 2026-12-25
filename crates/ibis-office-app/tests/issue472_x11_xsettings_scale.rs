// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #472 (`tasks/doc/test-design/issue-472.md`):
//! Linux X11 / XWayland (Ubuntu 26.04 Flatpak 等) で XSettings (`_XSETTINGS_S<screen>` / `_XSETTINGS_SETTINGS`)
//! の `Gdk/WindowScalingFactor`・`Gdk/UnscaledDPI`・`Xft/DPI` を用いてスケール倍率を決定することの契約・構造試験。
//!
//! 実装本体はサブモジュール `forks/gpui-pre-linux/src/linux/x11/`（`target_os = "linux"` 専用）にあるため、
//! 本ファイルは全 OS（macOS / Windows / Linux）で走る契約・優先順・異常系対策の検査を担い、
//! バイナリパーサー単体試験（T06〜T11）は `forks/gpui-pre-linux` 内の `#[cfg(test)]` として実装担当が追加・実行する。

use std::path::{Path, PathBuf};

fn x11_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forks/gpui-pre-linux/src/linux/x11")
}

fn read_x11_sources() -> String {
    let dir = x11_dir();
    let mut combined = String::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    entries.sort();
    for path in entries {
        let content = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        combined.push_str(&format!("\n// === FILE: {} ===\n", path.file_name().unwrap().to_string_lossy()));
        combined.push_str(&content);
    }
    combined
}

fn read_client_rs() -> String {
    let path = x11_dir().join("client.rs");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn get_scale_factor_body(client_src: &str) -> &str {
    let start = client_src.find("fn get_scale_factor(").expect("fn get_scale_factor must exist in client.rs");
    let rest = &client_src[start..];
    let end = rest.find("\nfn get_randr_scale_factor(").expect("fn get_randr_scale_factor follows get_scale_factor");
    &rest[..end]
}

/// T01 (R1): `get_scale_factor` must replace the `TODO: Use scale factor from XSettings here`
/// placeholder with an actual XSettings scale lookup placed between `GPUI_X11_SCALE_FACTOR_ENV` and `Xft.dpi`.
#[test]
fn t01_xsettings_todo_replaced_and_called_in_get_scale_factor() {
    let client = read_client_rs();
    let body = get_scale_factor_body(&client);
    assert!(
        !body.contains("TODO: Use scale factor from XSettings"),
        "T01: XSettings TODO placeholder must be replaced with real implementation"
    );
    let env_pos = body.find("DpiMode::NotSet").expect("GPUI_X11_SCALE_FACTOR match");
    let xft_pos = body.find("\"Xft.dpi\"").expect("Xft.dpi fallback");
    let between = &body[env_pos..xft_pos];
    let lower = between.to_ascii_lowercase();
    assert!(
        lower.contains("xsettings"),
        "T01: get_scale_factor must query XSettings between GPUI_X11_SCALE_FACTOR and Xft.dpi; got:\n{between}"
    );
}

/// T02 (R2, R3): `forks/gpui-pre-linux/src/linux/x11/` must query `_XSETTINGS_S{screen}` / `_XSETTINGS_SETTINGS`,
/// handle `Gdk/WindowScalingFactor` (and `Gdk/UnscaledDPI` or `Xft/DPI`), and support both little-endian (`b'l'` / `0x6c`)
/// and big-endian (`b'B'` / `0x42`) XSETTINGS byte orders.
#[test]
fn t02_xsettings_atoms_gdk_keys_and_endianness_supported() {
    let src = read_x11_sources();
    assert!(src.contains("_XSETTINGS_S"), "T02: must intern _XSETTINGS_S<screen_index> selection atom");
    assert!(src.contains("_XSETTINGS_SETTINGS"), "T02: must read _XSETTINGS_SETTINGS property");
    assert!(src.contains("Gdk/WindowScalingFactor"), "T02: must parse Gdk/WindowScalingFactor");
    assert!(
        src.contains("Gdk/UnscaledDPI") || src.contains("Xft/DPI"),
        "T02: must parse Gdk/UnscaledDPI or Xft/DPI for fractional/DPI XSettings"
    );
    let has_le = src.contains("b'l'") || src.contains("0x6c") || src.contains("0x6C") || src.contains("108");
    let has_be = src.contains("b'B'") || src.contains("0x42") || src.contains("66");
    assert!(has_le && has_be, "T02: XSettings parser must handle both LSBFirst ('l') and MSBFirst ('B') byte orders");
}

/// T03 (R4 guard): Untouched fallback priority order in `get_scale_factor` must remain intact:
/// `GPUI_X11_SCALE_FACTOR` env -> (XSettings) -> `Xft.dpi` -> `get_randr_scale_factor` -> `1.0`.
#[test]
fn t03_scale_factor_fallback_priority_guard() {
    let client = read_client_rs();
    let body = get_scale_factor_body(&client);
    let p_env = body.find("GPUI_X11_SCALE_FACTOR_ENV").expect("env check");
    let p_xft = body.find("\"Xft.dpi\"").expect("Xft.dpi check");
    let p_randr = body.rfind("get_randr_scale_factor(").expect("RandR fallback");
    let p_default = body.rfind("1.0").expect("default 1.0 fallback");
    assert!(p_env < p_xft && p_xft < p_randr && p_randr < p_default, "T03: fallback order must stay env -> XSettings -> Xft.dpi -> RandR -> 1.0");
}

/// T04 (R5): `forks/gpui-pre-linux/src/linux/x11/` must include `#[cfg(test)]` unit tests covering
/// XSettings binary parsing (Gdk/WindowScalingFactor, endianness, invalid/truncated blobs).
#[test]
fn t04_xsettings_parser_unit_tests_present_in_gpui_pre_linux() {
    let src = read_x11_sources();
    let test_idx = src.find("#[cfg(test)]").or_else(|| src.find("#[test]"));
    let Some(idx) = test_idx else {
        panic!("T04: forks/gpui-pre-linux/src/linux/x11/ must include #[cfg(test)] unit tests for the XSettings parser");
    };
    let tail = &src[idx..];
    assert!(
        tail.contains("Gdk/WindowScalingFactor"),
        "T04: XSettings unit tests must exercise Gdk/WindowScalingFactor"
    );
}

/// T05 (R6 guard): `valid_scale_factor` in `client.rs` must continue rejecting non-positive / NaN / infinite values.
#[test]
fn t05_valid_scale_factor_guard_present() {
    let client = read_client_rs();
    assert!(
        client.contains("fn valid_scale_factor(scale_factor: f32) -> bool"),
        "T05: valid_scale_factor helper must remain in client.rs"
    );
    assert!(
        client.contains("scale_factor.is_sign_positive() && scale_factor.is_normal()"),
        "T05: valid_scale_factor must reject <= 0.0, NaN, and infinity"
    );
}
