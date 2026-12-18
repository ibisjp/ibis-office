// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! On Windows, gives ibisOfficeUpdater.exe its version (the 詳細 tab of the
//! file's properties), as ibisOffice.exe's (ibis-office-app/windows/resource.rs).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../ibis-office-app/windows/resource.rs");
    #[cfg(windows)]
    {
        let target = |name: &str| std::env::var(name).unwrap_or_default();
        if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
            let mut res = Vec::new();
            // An empty resource first marks the file as 32-bit.
            push_resource(&mut res, 0, 0, &[]);
            push_version_resource(&mut res, &windows_version(), "ibisOffice Updater", "ibisOfficeUpdater.exe");
            // Declare `asInvoker` so Windows UAC Installer Detection does not reject `*Updater.exe` with os error 740 (#433).
            push_as_invoker_manifest_resource(&mut res, "ibis.ibisOfficeUpdater", "ibisOffice Updater");
            let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("version.res");
            std::fs::write(&out, res).unwrap();
            println!("cargo:rustc-link-arg-bin=ibisOfficeUpdater={}", out.display());
            // Keep our embedded RT_MANIFEST as the sole manifest in the binary.
            println!("cargo:rustc-link-arg-bin=ibisOfficeUpdater=/MANIFEST:NO");
        }
    }
}

#[cfg(windows)]
include!("../ibis-office-app/windows/resource.rs");
