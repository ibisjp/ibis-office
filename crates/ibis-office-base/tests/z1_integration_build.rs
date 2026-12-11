// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0146 Z1/Z2 in the build of an integration test: the library is built without `cfg(test)` here, so only `IBIS_UNDER_TEST` (what `scripts/guard-user-data.sh` sets) and the features say "a test".
//! The home is made up (a temporary folder); the user's real settings folder is never named, read or written.

#![cfg(not(target_family = "wasm"))]

use std::path::PathBuf;

/// One test: it changes the process's environment.
#[test]
fn z1_z2_an_integration_build_never_reaches_the_users_settings() {
    let home = std::env::temp_dir().join(format!("ibis-z1-integration-{}", std::process::id())); // temp-ok: a made-up home
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    // SAFETY: the only test of this file.
    unsafe {
        std::env::set_var("HOME", &home);
        std::env::set_var("APPDATA", &home);
        std::env::remove_var("XDG_CONFIG_HOME");
        std::env::set_var("IBIS_UNDER_TEST", "1");
    }
    let made_up_real = if cfg!(target_os = "macos") { home.join("Library/Application Support/ibisOffice") } else if cfg!(windows) { home.join("ibisOffice") } else { home.join(".config/ibisOffice") };
    let temp = home.join("settings-for-the-test");
    for value in [None, Some(String::new()), Some(temp.to_string_lossy().into_owned()), Some(made_up_real.to_string_lossy().into_owned())] {
        unsafe {
            match &value {
                Some(v) => std::env::set_var("IBIS_SETTINGS_DIR", v),
                None => std::env::remove_var("IBIS_SETTINGS_DIR"),
            }
        }
        let got = std::panic::catch_unwind(ibis_office_base::settings::directory);
        match got {
            // Z2: stopped at the "real" folder (unset, empty or pointed at it); Z1: otherwise a folder that is not it.
            Err(_) => assert!(value.as_deref().is_none_or(|v| v.is_empty() || PathBuf::from(v) == made_up_real), "{value:?} must not be refused"),
            Ok(dir) => {
                let dir = dir.expect("a folder");
                assert!(!dir.starts_with(&made_up_real), "{value:?}: {} is the user's own folder", dir.display());
            }
        }
    }
    assert!(!made_up_real.exists(), "nothing was made in the made-up real folder");
    let _ = std::fs::remove_dir_all(&home);
}
