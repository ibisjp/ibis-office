// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Per-user (`HKCU`) COM registration for `ibisOffice.Application` (no administrator privileges
//! required; GitHub issue #252 D7).
//!
//! All registration writes are abstracted over [`RegBackend`] so unit/integration tests verify
//! key layout, quoting, status, idempotency, and clean removal against [`InMemoryReg`] without
//! touching the real Windows registry.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

/// Version-independent COM ProgID for external automation clients (`CreateObject("ibisOffice.Application")`).
pub const PROG_ID: &str = "ibisOffice.Application";
/// Versioned COM ProgID.
pub const PROG_ID_VERSIONED: &str = "ibisOffice.Application.1";
/// Stable CLSID in ibisOffice's GUID namespace (following `ibis-office-shellext`'s `...7A01`/`7A02`).
pub const APP_CLSID_STR: &str = "{5E3E8B8C-6D6F-4C06-9B7A-2A8E1B1D7A20}";
/// Friendly display name registered under CLSID and ProgID.
pub const APP_DISPLAY_NAME: &str = "ibisOffice Application";

/// Structured registration status reported by `--status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegistrationStatus {
    pub prog_id: String,
    pub prog_id_versioned: String,
    pub clsid: String,
    pub registered: bool,
    pub local_server32: Option<String>,
    pub prog_id_clsid: Option<String>,
}

/// Abstract registry backend under `HKCU\Software\Classes` (or an in-memory mock for tests).
pub trait RegBackend {
    fn set_default_string(&mut self, subkey: &str, value: &str) -> Result<(), String>;
    fn get_default_string(&self, subkey: &str) -> Option<String>;
    fn delete_tree(&mut self, subkey: &str) -> Result<(), String>;
}

/// In-memory mock registry backend used by automated tests (zero OS registry writes).
#[derive(Clone, Debug, Default)]
pub struct InMemoryReg {
    values: BTreeMap<String, String>,
}

impl InMemoryReg {
    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.values
    }
}

impl RegBackend for InMemoryReg {
    fn set_default_string(&mut self, subkey: &str, value: &str) -> Result<(), String> {
        self.values.insert(subkey.to_owned(), value.to_owned());
        Ok(())
    }

    fn get_default_string(&self, subkey: &str) -> Option<String> {
        self.values.get(subkey).cloned()
    }

    fn delete_tree(&mut self, subkey: &str) -> Result<(), String> {
        let prefix = format!("{subkey}\\");
        let lower_key = subkey.to_ascii_lowercase();
        let lower_prefix = prefix.to_ascii_lowercase();
        self.values.retain(|k, _| {
            let kl = k.to_ascii_lowercase();
            kl != lower_key && !kl.starts_with(&lower_prefix)
        });
        Ok(())
    }
}

/// Format the `LocalServer32` command line (`"<exe>" -Embedding`), rejecting embedded quotes or control chars.
pub fn format_local_server_command(exe_path: &Path) -> Result<String, String> {
    let raw = exe_path
        .to_str()
        .ok_or_else(|| "executable path is not valid UTF-8".to_owned())?
        .trim();
    if raw.is_empty() {
        return Err("executable path is empty".to_owned());
    }
    if raw.contains('"') || raw.chars().any(|c| c.is_control()) {
        return Err("executable path contains invalid quote or control character".to_owned());
    }
    let cleaned = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    Ok(format!("\"{cleaned}\" -Embedding"))
}

fn clsid_root() -> String {
    format!("Software\\Classes\\CLSID\\{APP_CLSID_STR}")
}

fn prog_id_root() -> String {
    format!("Software\\Classes\\{PROG_ID}")
}

fn prog_id_versioned_root() -> String {
    format!("Software\\Classes\\{PROG_ID_VERSIONED}")
}

/// Register `ibisOffice.Application` for the current user (`HKCU\Software\Classes`).
pub fn register_with<B: RegBackend>(backend: &mut B, exe_path: &Path) -> Result<RegistrationStatus, String> {
    let cmd = format_local_server_command(exe_path)?;
    let clsid = clsid_root();
    let prog = prog_id_root();
    let prog_ver = prog_id_versioned_root();

    backend.set_default_string(&prog, APP_DISPLAY_NAME)?;
    backend.set_default_string(&format!("{prog}\\CLSID"), APP_CLSID_STR)?;
    backend.set_default_string(&format!("{prog}\\CurVer"), PROG_ID_VERSIONED)?;

    backend.set_default_string(&prog_ver, APP_DISPLAY_NAME)?;
    backend.set_default_string(&format!("{prog_ver}\\CLSID"), APP_CLSID_STR)?;

    backend.set_default_string(&clsid, APP_DISPLAY_NAME)?;
    backend.set_default_string(&format!("{clsid}\\LocalServer32"), &cmd)?;
    backend.set_default_string(&format!("{clsid}\\ProgID"), PROG_ID_VERSIONED)?;
    backend.set_default_string(&format!("{clsid}\\VersionIndependentProgID"), PROG_ID)?;

    Ok(status_with(backend))
}

/// Remove all `HKCU\Software\Classes` entries registered by [`register_with`].
pub fn unregister_with<B: RegBackend>(backend: &mut B) -> Result<RegistrationStatus, String> {
    backend.delete_tree(&prog_id_root())?;
    backend.delete_tree(&prog_id_versioned_root())?;
    backend.delete_tree(&clsid_root())?;
    Ok(status_with(backend))
}

/// Query current `HKCU\Software\Classes` registration state.
pub fn status_with<B: RegBackend>(backend: &B) -> RegistrationStatus {
    let local_server32 = backend.get_default_string(&format!("{}\\LocalServer32", clsid_root()));
    let prog_id_clsid = backend.get_default_string(&format!("{}\\CLSID", prog_id_root()));
    let registered = local_server32.as_deref().is_some_and(|s| !s.is_empty())
        && prog_id_clsid
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(APP_CLSID_STR));
    RegistrationStatus {
        prog_id: PROG_ID.to_owned(),
        prog_id_versioned: PROG_ID_VERSIONED.to_owned(),
        clsid: APP_CLSID_STR.to_owned(),
        registered,
        local_server32,
        prog_id_clsid,
    }
}

/// Real Windows `HKEY_CURRENT_USER` backend (never invoked by automated unit tests).
#[cfg(windows)]
pub struct HkcuReg;

#[cfg(windows)]
impl HkcuReg {
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(windows)]
impl RegBackend for HkcuReg {
    fn set_default_string(&mut self, subkey: &str, value: &str) -> Result<(), String> {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegSetValueExW,
        };
        use windows::core::PCWSTR;

        let path = Self::wide(subkey);
        let mut key = HKEY::default();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {}", rc.0));
        }

        let data_w = Self::wide(value);
        let byte_len = data_w.len() * std::mem::size_of::<u16>();
        let bytes = unsafe { std::slice::from_raw_parts(data_w.as_ptr().cast::<u8>(), byte_len) };
        let set_rc = unsafe { RegSetValueExW(key, PCWSTR::null(), None, REG_SZ, Some(bytes)) };
        let _ = unsafe { RegCloseKey(key) };
        if set_rc != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed: {}", set_rc.0));
        }
        Ok(())
    }

    fn get_default_string(&self, subkey: &str) -> Option<String> {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW,
        };
        use windows::core::PCWSTR;

        const MAX_REG_VALUE_BYTES: u32 = 65_536;
        let path = Self::wide(subkey);
        let mut byte_len: u32 = 0;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut byte_len),
            )
        };
        if rc != ERROR_SUCCESS || !(2..=MAX_REG_VALUE_BYTES).contains(&byte_len) {
            return None;
        }
        // limit-ok: bounded by MAX_REG_VALUE_BYTES (64 KiB HKCU string cap)
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let rc2 = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut byte_len),
            )
        };
        if rc2 != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    fn delete_tree(&mut self, subkey: &str) -> Result<(), String> {
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
        use windows::core::PCWSTR;

        let path = Self::wide(subkey);
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND || rc == ERROR_PATH_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("RegDeleteTreeW({subkey}) failed: {}", rc.0))
        }
    }
}
