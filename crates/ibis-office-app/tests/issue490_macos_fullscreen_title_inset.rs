// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #490 (`tasks/doc/test-design/issue-490.md`):
//! Cross-platform structural & contract tests verifying that:
//! - `chrome.rs::render_title_row` computes left padding dynamically from fullscreen + traffic-light
//!   visibility instead of hardcoding `.pl(px(TITLE_ROW_PADDING_LEFT))`.
//! - `forks/gpui-pre-macos` (and `gpui-pre`) observe and expose whether macOS fullscreen traffic
//!   lights / titlebar are currently revealed (e.g. top-edge mouse hover).
//! - `chrome.rs::toolbar_left_inset` also respects traffic-light visibility in fullscreen.

use std::path::Path;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

fn read_rel(rel: &str) -> String {
    let p = repo_root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

/// T08 (R5): `render_title_row` in `crates/ibis-office-shell/src/chrome.rs` must not hardcode
/// `.pl(px(TITLE_ROW_PADDING_LEFT))`; it must compute the left padding from window fullscreen /
/// traffic-light visibility state through a shared helper.
#[test]
fn t08_title_row_left_inset_uses_fullscreen_traffic_light_state() {
    let chrome = read_rel("crates/ibis-office-shell/src/chrome.rs");
    let start = chrome.find("pub(crate) fn render_title_row(").expect("render_title_row must exist");
    let body = &chrome[start..start + 1500.min(chrome.len() - start)];
    assert!(
        !body.contains(".pl(px(TITLE_ROW_PADDING_LEFT))"),
        "T08: render_title_row must not hardcode .pl(px(TITLE_ROW_PADDING_LEFT)); it must collapse left inset when macOS fullscreen hides traffic lights"
    );
    assert!(
        body.contains("fullscreen") || body.contains("traffic_light") || body.contains("title_row_padding_left") || body.contains("title_left_inset"),
        "T08: render_title_row must derive left inset from fullscreen / traffic-light visibility state"
    );
}

/// T09 (R2, R5): `forks/gpui-pre-macos/src/window.rs` and `forks/gpui-pre/src/window.rs` must
/// observe and expose macOS fullscreen traffic-light / titlebar reveal state (top-edge hover).
#[test]
fn t09_macos_layer_reports_fullscreen_traffic_light_visibility() {
    let gpui_win = read_rel("forks/gpui-pre/src/window.rs");
    let mac_win = read_rel("forks/gpui-pre-macos/src/window.rs");
    let has_gpui_api = gpui_win.contains("traffic_lights_visible")
        || gpui_win.contains("titlebar_visible")
        || gpui_win.contains("fullscreen_titlebar")
        || gpui_win.contains("traffic_light_visible");
    assert!(
        has_gpui_api,
        "T09: forks/gpui-pre/src/window.rs must expose fullscreen traffic-light / titlebar visibility query to the app"
    );
    let has_mac_impl = mac_win.contains("traffic_lights_visible")
        || mac_win.contains("titlebar_visible")
        || mac_win.contains("fullscreen_titlebar")
        || mac_win.contains("traffic_light_visible");
    assert!(
        has_mac_impl,
        "T09: forks/gpui-pre-macos/src/window.rs must implement fullscreen traffic-light / titlebar visibility detection"
    );
}

/// T10 (R2, R4): `toolbar_left_inset` in `chrome.rs` must also account for traffic lights being
/// revealed during macOS fullscreen (not only `!fullscreen`).
#[test]
fn t10_toolbar_left_inset_respects_traffic_light_visibility() {
    let chrome = read_rel("crates/ibis-office-shell/src/chrome.rs");
    let start = chrome.find("pub(crate) fn toolbar_left_inset(").expect("toolbar_left_inset must exist");
    let body = &chrome[start..start + 350.min(chrome.len() - start)];
    assert!(
        !body.contains("toolbar_left_inset(compact: bool, fullscreen: bool)"),
        "T10: toolbar_left_inset must accept traffic-light visibility (not only boolean fullscreen) so top-edge hover in fullscreen avoids traffic lights"
    );
}

/// T11 (R3 guard): Non-macOS `TITLE_ROW_PADDING_LEFT` remains 14.0.
#[test]
fn t11_non_macos_title_row_padding_guard() {
    let chrome = read_rel("crates/ibis-office-shell/src/chrome.rs");
    assert!(
        chrome.contains("#[cfg(not(target_os = \"macos\"))]\npub(crate) const TITLE_ROW_PADDING_LEFT: f32 = 14.0;")
            || chrome.contains("#[cfg(not(target_os = \"macos\"))]\r\npub(crate) const TITLE_ROW_PADDING_LEFT: f32 = 14.0;"),
        "T11: non-macOS TITLE_ROW_PADDING_LEFT must stay 14.0"
    );
}
