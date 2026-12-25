// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Entry point for `ibis-office-com.exe` (Windows out-of-process COM Automation server for
//! `ibisOffice.Application`, GitHub issue #252 D7).

use std::process::ExitCode;

#[cfg(windows)]
fn run() -> Result<(), String> {
    use ibis_office_com::com_server;
    use ibis_office_com::registry::{
        APP_CLSID_STR, HkcuReg, PROG_ID, register_with, status_with, unregister_with,
    };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(|s| s.to_ascii_lowercase());

    match mode.as_deref() {
        Some("--help" | "-h" | "/?" | "/help") => {
            println!("ibis-office-com ({PROG_ID}, CLSID {APP_CLSID_STR})");
            println!("Usage:");
            println!("  ibis-office-com.exe --register    Register per-user HKCU COM server");
            println!("  ibis-office-com.exe --unregister  Remove per-user HKCU COM registration");
            println!("  ibis-office-com.exe --status      Print HKCU COM registration status JSON");
            println!("  ibis-office-com.exe -Embedding    Run local COM Automation server");
            println!("  ibis-office-com.exe --version     Print version and VBA ABI version");
            Ok(())
        }
        Some("--version" | "-v") => {
            println!(
                "ibis-office-com {} (ProgID={}, CLSID={}, vba_abi={})",
                env!("CARGO_PKG_VERSION"),
                PROG_ID,
                APP_CLSID_STR,
                ibis_office_com::automation::vba_abi_version()
            );
            Ok(())
        }
        Some("--register" | "/regserver" | "-regserver") => {
            let exe = std::env::current_exe()
                .map_err(|e| format!("failed to resolve current executable path: {e}"))?;
            let mut reg = HkcuReg;
            let status = register_with(&mut reg, &exe)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&status).unwrap_or_default()
            );
            Ok(())
        }
        Some("--unregister" | "/unregserver" | "-unregserver") => {
            let mut reg = HkcuReg;
            let status = unregister_with(&mut reg)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&status).unwrap_or_default()
            );
            Ok(())
        }
        Some("--status") => {
            let reg = HkcuReg;
            let status = status_with(&reg);
            println!(
                "{}",
                serde_json::to_string_pretty(&status).unwrap_or_default()
            );
            Ok(())
        }
        None | Some("-embedding" | "/embedding" | "--embedding") => {
            com_server::run_local_com_server()
        }
        Some(other) => Err(format!(
            "unknown argument `{other}` (use --help for usage)"
        )),
    }
}

#[cfg(not(windows))]
fn run() -> Result<(), String> {
    Err("ibis-office-com is only supported on Windows".to_owned())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ibis-office-com: {err}");
            ExitCode::FAILURE
        }
    }
}
