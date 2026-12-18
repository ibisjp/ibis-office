// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0243 R-T1 / R-T3 (`tasks/doc/test-design/K0243-mdoc-csprng.md`):
//! 1. Production code in `crates/ibis-vc/src/` must never use `ibis_calc::random`, non-cryptographic PRNGs
//!    (`SplitMix`, `splitmix`, `xorshift`, SplitMix64 constants), or clock-seeded randomness (`SystemTime::now`, `Instant::now`).
//!    `sd_jwt_mdoc.rs` must generate item randoms through the unified `crate::sd_jwt::random_bytes` CSPRNG helper.
//! 2. Across the workspace `crates/`, no production source outside `crates/ibis-calc/` may call `ibis_calc::random`.

use std::path::{Path, PathBuf};

fn prod_source(source: &str) -> &str {
    source.split("#[cfg(test)]").next().unwrap_or(source)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | "tests" | "examples") {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// R-T1: `crates/ibis-vc/src/` production code uses only CSPRNG (`random_bytes`) and never `ibis_calc::random` or non-crypto PRNGs.
#[test]
fn k0243_vc_uses_only_csprng_and_never_calc_random() {
    let vc_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&vc_src, &mut files);
    assert!(!files.is_empty(), "expected Rust sources under {}", vc_src.display());

    const FORBIDDEN: &[&str] = &[
        "ibis_calc::random",
        "SplitMix",
        "splitmix",
        "xorshift",
        "0x9e3779b97f4a7c15",
        "0xbf58476d1ce4e5b9",
        "SystemTime::now",
        "Instant::now",
    ];
    let mut hits = Vec::new();
    for path in &files {
        let src = std::fs::read_to_string(path).unwrap();
        let prod = prod_source(&src);
        for (line_no, line) in prod.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            for &pat in FORBIDDEN {
                if trimmed.contains(pat) {
                    hits.push(format!("{}:{}: forbidden `{pat}` in `{trimmed}`", path.display(), line_no + 1));
                }
            }
        }
    }
    assert!(hits.is_empty(), "K0243 R-T1 violation in ibis-vc production sources:\n{}", hits.join("\n"));

    let mdoc_src = std::fs::read_to_string(vc_src.join("sd_jwt_mdoc.rs")).unwrap();
    let mdoc_prod = prod_source(&mdoc_src);
    assert!(
        mdoc_prod.contains("crate::sd_jwt::random_bytes::<16>()") || mdoc_prod.contains("random_bytes::<16>()"),
        "K0243 R-T1: sd_jwt_mdoc.rs must obtain 16-byte item randoms via crate::sd_jwt::random_bytes::<16>()"
    );
    assert!(
        !mdoc_prod.contains("fn item_random_bytes("),
        "K0243 R-T1: legacy item_random_bytes wrapper must be removed in favour of crate::sd_jwt::random_bytes::<16>()"
    );
}

/// R-T3: No production source anywhere in `crates/` outside `crates/ibis-calc/` calls `ibis_calc::random`.
#[test]
fn k0243_no_calc_random_outside_spreadsheet_eval() {
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("crates dir");
    let mut files = Vec::new();
    collect_rs_files(crates_dir, &mut files);
    assert!(files.len() > 20, "expected workspace crates under {}", crates_dir.display());

    let mut hits = Vec::new();
    for path in &files {
        let rel = path.strip_prefix(crates_dir).unwrap().to_string_lossy().replace('\\', "/");
        if rel.starts_with("ibis-calc/") {
            continue;
        }
        let src = std::fs::read_to_string(path).unwrap();
        let prod = prod_source(&src);
        for (line_no, line) in prod.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("ibis_calc::random") {
                hits.push(format!("{rel}:{}: `{trimmed}`", line_no + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "K0243 R-T3 violation: `ibis_calc::random` must not be called in production code outside ibis-calc:\n{}",
        hits.join("\n")
    );
}
