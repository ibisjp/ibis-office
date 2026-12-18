// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! H01, H03, H04 (the program itself): `ibisOffice -h`, `--help`, `-V`, `--version` print and end with exit code 0 and make no window: they come back at once, with no window server
//! (no `DISPLAY`, `WAYLAND_DISPLAY`: where there is one the start would have opened a window, or, in a sandbox that has none, aborted); an unknown option is an exit code 2 with the
//! words `unknown option`, and nothing of a window either.
#![cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]

mod first_start;

use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn run(arguments: &[&str]) -> (Output, Duration) {
    first_start::warm(env!("CARGO_BIN_EXE_ibisOffice"), "-V");
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(arguments)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        // The settings of this run are in a folder of its own: nothing of the user's is read or written.
        .env("IBIS_SETTINGS_DIR", std::env::temp_dir().join(format!("ibis-cli-help-{}", std::process::id())))
        .output()
        .expect("the program starts");
    let took = started.elapsed();
    eprintln!("{arguments:?}: {took:?}");
    (output, took)
}

#[test]
fn help_prints_the_usage_and_ends_with_0() {
    for flag in ["-h", "--help"] {
        let (output, took) = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "H01: {flag} ends with 0 ({:?})", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8_lossy(&output.stdout);
        for word in ["Usage:", "--export", "--mcp", "--version", "--read-only"] {
            assert!(text.contains(word), "H01/H02: the usage of {flag} says {word}: {text}");
        }
        assert!(took < Duration::from_secs(5), "H01: {flag} comes back at once ({took:?})");
    }
}

#[test]
fn version_prints_the_version_and_ends_with_0() {
    for flag in ["-V", "--version"] {
        let (output, took) = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "H03: {flag} ends with 0");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.starts_with("ibisOffice ") && text.trim().len() > "ibisOffice ".len(), "H03: the version line: {text}");
        assert!(took < Duration::from_secs(5), "H03: {flag} comes back at once ({took:?})");
    }
}

#[test]
fn an_unknown_option_is_an_error_and_makes_no_window() {
    for flag in ["-x", "-help"] {
        let (output, took) = run(&[flag]);
        assert_eq!(output.status.code(), Some(2), "H04: {flag} ends with 2");
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(text.contains("unknown option") && text.contains("--help"), "H04: {flag} says what is wrong and where to look: {text}");
        assert!(took < Duration::from_secs(5), "H04: {flag} comes back at once ({took:?})");
    }
}

/// H05: `--mcp --help` is the MCP server's own usage, as before.
#[test]
fn mcp_help_is_the_mcp_servers() {
    let (output, _) = run(&["--mcp", "--help"]);
    assert_eq!(output.status.code(), Some(0), "H05");
    let text = String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr);
    assert!(text.to_lowercase().contains("mcp"), "H05: {text}");
}

/// K0114 (2026-12-11): `-h`, `--help`, `-V`, `--version` never write file-association registry entries.
#[cfg(windows)]
#[test]
fn help_and_version_never_write_registry_associations() {
    let branch = format!("k0114-cli-help-{}", std::process::id());
    let key = format!(r"HKCU\Software\ibisOffice\ShellExtTest\{branch}");
    for flag in ["-h", "--help", "-V", "--version"] {
        let out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .arg(flag)
            .env("IBIS_SHELLEXT_TEST_BRANCH", &branch)
            .env("IBIS_SETTINGS_DIR", std::env::temp_dir().join(format!("ibis-cli-help-reg-{}", std::process::id())))
            .output()
            .expect("the program starts");
        assert_eq!(out.status.code(), Some(0), "{flag} exits 0");
    }
    let query = Command::new("reg").args(["query", &key]).output().expect("reg query");
    assert!(!query.status.success(), "K0114: {key} must not be created by --help/--version");
}
