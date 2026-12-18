// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #433 (T01, T02, T10): verify Windows `ibisOfficeUpdater.exe` embeds an `asInvoker`
//! `RT_MANIFEST` alongside its `RT_VERSION` resource and spawns under standard user privileges
//! without `ERROR_ELEVATION_REQUIRED` (`os error 740`).

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;

fn u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(off..off + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?))
}

struct PeSection {
    virtual_address: u32,
    raw_offset: u32,
    raw_size: u32,
}

/// Extract a resource payload by numeric `(type_id, resource_id)` from a PE32/PE32+ image.
fn extract_pe_resource(pe: &[u8], target_type: u32, target_id: u32) -> Option<Vec<u8>> {
    if pe.get(0..2) != Some(b"MZ") {
        return None;
    }
    let pe_off = u32_le(pe, 0x3C)? as usize;
    if pe.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        return None;
    }
    let num_sections = u16_le(pe, pe_off + 6)? as usize;
    let opt_size = u16_le(pe, pe_off + 20)? as usize;
    let opt_off = pe_off + 24;
    let magic = u16_le(pe, opt_off)?;
    // DataDirectory[2] is the Resource Table (offset 96 in PE32, 112 in PE32+).
    let dd_off = match magic {
        0x10B => opt_off + 96,
        0x20B => opt_off + 112,
        _ => return None,
    };
    let rsrc_rva = u32_le(pe, dd_off + 2 * 8)?;
    let rsrc_size = u32_le(pe, dd_off + 2 * 8 + 4)?;
    if rsrc_rva == 0 || rsrc_size == 0 {
        return None;
    }

    let sec_base = opt_off + opt_size;
    let mut sections = Vec::with_capacity(num_sections);
    for i in 0..num_sections {
        let s = sec_base + i * 40;
        sections.push(PeSection {
            virtual_address: u32_le(pe, s + 12)?,
            raw_size: u32_le(pe, s + 16)?,
            raw_offset: u32_le(pe, s + 20)?,
        });
    }
    let rva_to_off = |rva: u32| -> Option<usize> {
        sections.iter().find_map(|s| {
            let end = s.virtual_address.checked_add(s.raw_size)?;
            (rva >= s.virtual_address && rva < end).then(|| (s.raw_offset + (rva - s.virtual_address)) as usize)
        })
    };
    let rsrc_off = rva_to_off(rsrc_rva)?;

    // Walk Type -> Name/ID -> Language (3 levels).
    let find_entry = |dir_off: usize, id: Option<u32>| -> Option<u32> {
        let named = u16_le(pe, dir_off + 12)? as usize;
        let ids = u16_le(pe, dir_off + 14)? as usize;
        let total = named + ids;
        let first = dir_off + 16;
        for i in 0..total {
            let e = first + i * 8;
            let name_or_id = u32_le(pe, e)?;
            let val = u32_le(pe, e + 4)?;
            match id {
                Some(wanted) => {
                    if (name_or_id & 0x8000_0000) == 0 && name_or_id == wanted {
                        return Some(val);
                    }
                }
                None => return Some(val),
            }
        }
        None
    };

    let type_val = find_entry(rsrc_off, Some(target_type))?;
    if (type_val & 0x8000_0000) == 0 {
        return None;
    }
    let id_dir = rsrc_off + (type_val & 0x7FFF_FFFF) as usize;
    let id_val = find_entry(id_dir, Some(target_id))?;
    if (id_val & 0x8000_0000) == 0 {
        return None;
    }
    let lang_dir = rsrc_off + (id_val & 0x7FFF_FFFF) as usize;
    let data_entry_rel = find_entry(lang_dir, None)?;
    if (data_entry_rel & 0x8000_0000) != 0 {
        return None;
    }
    let data_entry = rsrc_off + data_entry_rel as usize;
    let data_rva = u32_le(pe, data_entry)?;
    let data_len = u32_le(pe, data_entry + 4)? as usize;
    let data_off = rva_to_off(data_rva)?;
    Some(pe.get(data_off..data_off + data_len)?.to_vec())
}

fn contains_utf16le(haystack: &[u8], needle: &str) -> bool {
    let encoded: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    !encoded.is_empty() && haystack.windows(encoded.len()).any(|w| w == encoded.as_slice())
}

fn expected_windows_version() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build-version.txt");
    let text = std::fs::read_to_string(&path).expect("build-version.txt");
    text.lines()
        .filter_map(|l| l.trim_end_matches('\r').split_once('\t'))
        .find(|(k, _)| k.trim() == "Windows")
        .map(|(_, v)| v.trim().to_string())
        .expect("Windows version in build-version.txt")
}

const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;

fn pe_machine(pe: &[u8]) -> Option<u16> {
    if pe.len() < 0x40 || &pe[0..2] != b"MZ" {
        return None;
    }
    let pe_off = u32_le(pe, 0x3C)? as usize;
    if pe.get(pe_off..pe_off + 4)? != b"PE\0\0" {
        return None;
    }
    u16_le(pe, pe_off + 4)
}

fn assert_updater_pe_resources(exe: &Path, expected_machine: u16) {
    let pe = std::fs::read(exe).unwrap_or_else(|e| panic!("read {}: {e}", exe.display()));
    assert_eq!(pe_machine(&pe), Some(expected_machine), "{}: unexpected PE machine", exe.display());
    let manifest_bytes = extract_pe_resource(&pe, RT_MANIFEST, 1)
        .unwrap_or_else(|| panic!("{}: missing RT_MANIFEST (Type 24, ID 1)", exe.display()));
    let manifest = std::str::from_utf8(&manifest_bytes).expect("RT_MANIFEST is valid UTF-8");
    assert!(manifest.contains("<requestedExecutionLevel"), "manifest declares requestedExecutionLevel: {manifest}");
    assert!(manifest.contains(r#"level="asInvoker""#), "manifest sets level=\"asInvoker\": {manifest}");
    assert!(manifest.contains(r#"uiAccess="false""#), "manifest sets uiAccess=\"false\": {manifest}");
    assert!(!manifest.contains("requireAdministrator"), "manifest must not request requireAdministrator: {manifest}");
    assert!(!manifest.contains("highestAvailable"), "manifest must not request highestAvailable: {manifest}");

    let version_bytes = extract_pe_resource(&pe, RT_VERSION, 1)
        .unwrap_or_else(|| panic!("{}: missing RT_VERSION (Type 16, ID 1)", exe.display()));
    let win_ver = expected_windows_version();
    assert!(contains_utf16le(&version_bytes, "ibisOffice Updater"), "RT_VERSION keeps FileDescription");
    assert!(contains_utf16le(&version_bytes, "ibisOfficeUpdater.exe"), "RT_VERSION keeps OriginalFilename");
    assert!(contains_utf16le(&version_bytes, &win_ver), "RT_VERSION keeps ProductVersion {win_ver}");
}

fn updater_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ibisOfficeUpdater"))
}

/// T01: built Windows `ibisOfficeUpdater.exe` embeds an `asInvoker` `RT_MANIFEST` and keeps `RT_VERSION`.
#[test]
fn issue433_t01_updater_embeds_as_invoker_manifest_and_keeps_version() {
    let expected_machine = if cfg!(target_arch = "aarch64") { IMAGE_FILE_MACHINE_ARM64 } else { IMAGE_FILE_MACHINE_AMD64 };
    assert_updater_pe_resources(&updater_bin(), expected_machine);
}

/// T02: spawning `ibisOfficeUpdater.exe` from a standard-user process in a writable install folder
/// (`target/ibis-test-run/issue433-t02/`, Virus Buster exception tree) succeeds via `CreateProcessW`
/// without `ERROR_ELEVATION_REQUIRED` (`os error 740`).
#[test]
fn issue433_t02_standard_user_spawn_succeeds_without_error_740() {
    let target_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ibis-test-run");
    let dir = target_root.join(format!("issue433-t02-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create writable temp dir");
    let copied = dir.join("ibisOfficeUpdater.exe");
    std::fs::copy(updater_bin(), &copied).expect("copy ibisOfficeUpdater.exe");

    let spawn_result = Command::new(&copied)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let child = match spawn_result {
        Ok(child) => child,
        Err(err) => {
            let _ = std::fs::remove_dir_all(&dir);
            panic!("CreateProcessW failed for {}: {err} (raw_os_error={:?})", copied.display(), err.raw_os_error());
        }
    };
    let output = child.wait_with_output().expect("wait for ibisOfficeUpdater.exe");
    let _ = std::fs::remove_dir_all(&dir);
    // Invoked with no arguments, ibisOfficeUpdater prints usage and exits with code 2 (proving it actually ran).
    assert_eq!(output.status.code(), Some(2), "expected usage exit code 2, stderr={}", String::from_utf8_lossy(&output.stderr));
}

/// T10: when the Windows ARM64 cross-build binary is present, verify it embeds the identical
/// `asInvoker` `RT_MANIFEST` and `RT_VERSION` resources.
#[test]
fn issue433_t10_arm64_updater_embeds_as_invoker_manifest_and_keeps_version() {
    let arm64_exe = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/aarch64-pc-windows-msvc/release/ibisOfficeUpdater.exe");
    if !arm64_exe.is_file() {
        eprintln!("skipped T10 ARM64 check: {} not built in this run", arm64_exe.display());
        return;
    }
    assert_updater_pe_resources(&arm64_exe, IMAGE_FILE_MACHINE_ARM64);
}
