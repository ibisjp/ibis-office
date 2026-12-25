// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Allowlisted read-only native `Declare` procedures for the VBA runtime (T21 / R12).
//!
//! Only the 8 read-only `kernel32` query APIs are permitted. Any other `kernel32` symbol returns
//! VBA error 453 ("Specified DLL function not found"), and any other library returns VBA error 48
//! ("Error in loading DLL"). Process creation (`CreateProcessW`, `WinExec`, `Shell`) and file
//! mutation (`DeleteFileW`, etc.) are strictly blocked.

use ibis_vba::{HostError, Value};

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn GetTickCount() -> u32;
    fn GetTickCount64() -> u64;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentThreadId() -> u32;
    fn GetUserDefaultLCID() -> u32;
    fn GetSystemDefaultLCID() -> u32;
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
}

/// Invoke an allowlisted native `Declare` entry point, rejecting everything outside the 8
/// read-only `kernel32` query functions.
pub(crate) fn invoke(
    library: &str,
    entry: &str,
    arguments: &mut [Value],
    by_ref: &[bool],
) -> Result<(Value, i32), HostError> {
    if !library.eq_ignore_ascii_case("kernel32") && !library.eq_ignore_ascii_case("kernel32.dll") {
        return Err(HostError::new(
            48,
            format!("Native library '{library}' is not permitted by the VBA sandbox"),
        ));
    }

    let wrong_signature = || HostError::new(49, "Bad DLL calling convention");

    #[cfg(windows)]
    match entry {
        "GetTickCount"
        | "GetTickCount64"
        | "GetCurrentProcessId"
        | "GetCurrentThreadId"
        | "GetUserDefaultLCID"
        | "GetSystemDefaultLCID" => {
            if !arguments.is_empty() || !by_ref.is_empty() {
                return Err(wrong_signature());
            }
            // SAFETY: All 6 Win32 query functions take no arguments and only read system state.
            let value = unsafe {
                match entry {
                    "GetTickCount" => Value::Long(GetTickCount() as i32),
                    "GetTickCount64" => Value::LongLong(GetTickCount64() as i64),
                    "GetCurrentProcessId" => Value::Long(GetCurrentProcessId() as i32),
                    "GetCurrentThreadId" => Value::Long(GetCurrentThreadId() as i32),
                    "GetUserDefaultLCID" => Value::Long(GetUserDefaultLCID() as i32),
                    _ => Value::Long(GetSystemDefaultLCID() as i32),
                }
            };
            // SAFETY: `GetLastError` reads the calling thread's last error slot.
            let last_error = unsafe { GetLastError() } as i32;
            Ok((value, last_error))
        }
        "QueryPerformanceCounter" | "QueryPerformanceFrequency" => {
            let ([storage @ (Value::LongLong(_) | Value::Currency(_))], [true]) =
                (arguments, by_ref)
            else {
                return Err(wrong_signature());
            };
            let mut counter: i64 = 0;
            // SAFETY: `counter` is a valid aligned `i64` out-parameter.
            let ok = unsafe {
                if entry == "QueryPerformanceCounter" {
                    QueryPerformanceCounter(&mut counter)
                } else {
                    QueryPerformanceFrequency(&mut counter)
                }
            };
            // SAFETY: `GetLastError` reads the calling thread's last error slot.
            let last_error = unsafe { GetLastError() } as i32;
            if ok != 0 {
                *storage = if matches!(storage, Value::Currency(_)) {
                    Value::Currency(counter)
                } else {
                    Value::LongLong(counter)
                };
            }
            Ok((Value::Long(ok), last_error))
        }
        _ => Err(HostError::new(
            453,
            format!("Specified DLL function '{entry}' is not permitted by the VBA sandbox"),
        )),
    }

    #[cfg(not(windows))]
    {
        let _ = (arguments, by_ref, wrong_signature);
        match entry {
            "GetTickCount"
            | "GetTickCount64"
            | "GetCurrentProcessId"
            | "GetCurrentThreadId"
            | "GetUserDefaultLCID"
            | "GetSystemDefaultLCID"
            | "QueryPerformanceCounter"
            | "QueryPerformanceFrequency" => Err(HostError::new(
                48,
                "kernel32 native declarations are only available on Windows",
            )),
            _ => Err(HostError::new(
                453,
                format!("Specified DLL function '{entry}' is not permitted by the VBA sandbox"),
            )),
        }
    }
}
