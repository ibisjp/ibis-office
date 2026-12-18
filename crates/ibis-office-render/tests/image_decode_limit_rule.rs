// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 T13: static rule ensuring every non-test image decode / GPUI raw-file fallback site
//! in `crates/ibis-office-render/src/` checks `image_limit::bytes_within` (or `image_limit::within`)
//! so oversized images (> MAX_SIDE = 16384 px) cannot bypass the limit.

use std::fs;
use std::path::Path;

const DECODE_PATTERNS: &[&str] = &[
    ".to_image_data(",
    ".to_releasable_image_data(",
    "load_from_memory(",
    "load_from_memory_with_format(",
    "body_picture::file(",
];

/// Strip `#[cfg(test)]` tail blocks (matching how sibling rule tests exclude unit test modules).
fn non_test_prefix(src: &str) -> &str {
    for marker in ["\n#[cfg(test)]\nmod tests", "\n#[cfg(test)]\nmod ", "\n#[cfg(all(test,"] {
        if let Some(pos) = src.find(marker) {
            return &src[..pos];
        }
    }
    src
}

/// Find the enclosing function body around `line_idx` (from the nearest preceding `fn ` line up to `line_idx`).
fn enclosing_fn_window(lines: &[&str], line_idx: usize) -> String {
    let mut start = line_idx;
    while start > 0 {
        let trimmed = lines[start].trim_start();
        if trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub(crate) fn ")
            || trimmed.starts_with("async fn ")
            || trimmed.starts_with("pub async fn ")
        {
            break;
        }
        start -= 1;
    }
    lines[start..=line_idx].join("\n")
}

#[test]
fn t13_render_decode_sites_guarded_by_image_limit() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked_sites = 0usize;
    let mut unguarded = Vec::new();

    for entry in fs::read_dir(&src_dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let raw = fs::read_to_string(&path).expect("read source");
        let body = non_test_prefix(&raw);
        let lines: Vec<&str> = body.lines().collect();

        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for pat in DECODE_PATTERNS {
                if line.contains(pat) {
                    checked_sites += 1;
                    let window = enclosing_fn_window(&lines, idx);
                    if !window.contains("image_limit::bytes_within") && !window.contains("image_limit::within") {
                        unguarded.push(format!("{name}:{} ({pat}): {}", idx + 1, trimmed));
                    }
                }
            }
        }
    }

    assert!(checked_sites >= 8, "expected to inspect at least 8 decode/fallback sites in ibis-office-render/src, found {checked_sites}");
    assert!(
        unguarded.is_empty(),
        "unguarded image decode / raw-file fallback sites in ibis-office-render/src (must check image_limit::bytes_within):\n{}",
        unguarded.join("\n")
    );
}
