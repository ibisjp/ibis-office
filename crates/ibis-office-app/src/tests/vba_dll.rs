// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The ibis_vba library the VBA tests load (GitHub #252). `cargo test` does not build a cdylib a test only loads, so a tree that never ran
//! `cargo build -p ibis-vba-runtime` had none (the scenarios panicked on main, 12-23) and a tree that built it once kept an old one. The
//! tests build it here, once a run, into a target folder of its own (`target/vba-dll`: the cargo that runs the tests may still hold the
//! lock of `target`), so the library is always the source's. `IBIS_VBA_DLL_PATH` names another one instead.
//! Shared by the scenarios (`src/tests/shell/`) and the integration tests (`tests/`) by `#[path]`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The path of the ibis_vba library, built from this tree's source on the first call.
pub fn path() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            if let Some(p) = std::env::var_os("IBIS_VBA_DLL_PATH").map(PathBuf::from).filter(|p| p.is_file()) {
                return p;
            }
            let name = if cfg!(windows) {
                "ibis_vba.dll"
            } else if cfg!(target_os = "macos") {
                "libibis_vba.dylib"
            } else {
                "libibis_vba.so"
            };
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let target = root.join("target/vba-dll");
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let status = std::process::Command::new(cargo)
                .current_dir(&root)
                .args(["build", "--release", "-j", "2", "-p", "ibis-vba-runtime", "--target-dir"])
                .arg(&target)
                .status()
                .expect("run cargo to build ibis_vba");
            assert!(status.success(), "cargo build --release -p ibis-vba-runtime --target-dir target/vba-dll failed");
            let p = target.join("release").join(name);
            assert!(p.is_file(), "{} was not built", p.display());
            p
        })
        .clone()
}
