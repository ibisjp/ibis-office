// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Zero-dependency C ABI contract between `ibisOffice` and `ibis-vba-runtime`
//! (`ibis_vba.dll` / `libibis_vba.dylib` / `libibis_vba.so`, GitHub issue #252).
//!
//! Both sides agree on:
//! - [`IBIS_VBA_ABI_VERSION`], checked immediately on dynamic load before any session call.
//! - Allocator ownership: any [`IbisVbaBuf`] returned by the dynamic library MUST be freed with
//!   `ibis_vba_free_buf`; any [`IbisVbaBuf`] returned by the host callback MUST be freed with
//!   `IbisVbaHostVtable::free_host_buf`.
//! - Panic isolation: no Rust unwind may ever cross the `extern "C"` boundary.

use core::ffi::c_void;

/// Current C ABI version. Any mismatch rejects the dynamic library before use.
pub const IBIS_VBA_ABI_VERSION: u32 = 1;

/// Maximum response payload length for [`OP_TEST_ECHO_LARGE`] (16 MiB) and wire decoding.
pub const MAX_WIRE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum number of length-prefixed fields in a single wire message.
pub const MAX_WIRE_FIELDS: usize = 4096;

/// Status codes returned across the C ABI boundary.
pub const IBIS_VBA_OK: i32 = 0;
pub const IBIS_VBA_ERR_INVALID_ARG: i32 = -1;
pub const IBIS_VBA_ERR_PARSE: i32 = -2;
pub const IBIS_VBA_ERR_RUNTIME: i32 = -3;
pub const IBIS_VBA_ERR_HOST: i32 = -4;
pub const IBIS_VBA_ERR_PANIC: i32 = -5;
pub const IBIS_VBA_ERR_UNSUPPORTED_OP: i32 = -6;
pub const IBIS_VBA_ERR_UTF8: i32 = -7;
pub const IBIS_VBA_ERR_SESSION: i32 = -8;

/// Operation codes passed to `ibis_vba_invoke`.
/// Health check: echoes request bytes back into `resp_out`.
pub const OP_PING: u32 = 1;
/// Parse and load a VBA module into the session (req: UTF-8 source).
pub const OP_LOAD_MODULE: u32 = 2;
/// Invoke a parameterless procedure on the currently loaded module
/// (req: framed `[proc_name]`; resp on OK: framed `[return_value_text, immediate_lines...]`;
/// resp on `IBIS_VBA_ERR_RUNTIME`: framed `[err_number_decimal, err_message]`).
pub const OP_INVOKE_PROC: u32 = 3;
/// Evaluate a standalone VBA expression without mutating the loaded session
/// (req: UTF-8 expression; resp on OK: UTF-8 formatted value text).
pub const OP_EVAL_EXPR: u32 = 4;
/// Clear the loaded module and its `Static`/module-level variables in the session.
pub const OP_RESET_SESSION: u32 = 5;
/// Parse an MS-OVBA `vbaProject.bin` CFB container into the session (req: raw `vbaProject.bin` bytes;
/// resp on OK: JSON `ProjectSummary` listing modules and eligible `Workbook_Open`/`Auto_Open` hooks).
pub const OP_LOAD_VBA_PROJECT: u32 = 10;
/// Load one or more VBA modules directly into the session (req: JSON `LoadModulesRequest`;
/// resp on OK: JSON `ProjectSummary`).
pub const OP_LOAD_MODULES: u32 = 11;
/// Configure sandbox policy for the active workbook (req: JSON `SandboxConfig` with absolute
/// workbook path, read-only flag, and external-connection opt-in flag).
pub const OP_SET_SANDBOX_CONFIG: u32 = 12;
/// Execute a VBA procedure or auto-macros (`Workbook_Open`/`Auto_Open`) against a workbook
/// backed by `IbisVbaHostVtable` callbacks (req: JSON `RunMacroRequest`; resp on OK: JSON `RunMacroResult`).
pub const OP_RUN_WORKBOOK_MACRO: u32 = 13;
/// Parse and check syntax/diagnostics of one or more VBA modules (req: JSON `LoadModulesRequest`;
/// resp on OK: JSON `DiagnosticsResponse` with per-module line/column/message diagnostics).
pub const OP_VBE_DIAGNOSTICS: u32 = 20;
/// Compute VBE code completions including VBA keywords, Excel OM members, project symbols, and
/// D4 SQLite schema completions (req: JSON `CompletionRequest`; resp on OK: JSON `CompletionResponse`).
pub const OP_VBE_COMPLETE: u32 = 21;
/// Start a live debugging session with breakpoints (req: JSON `DebugStartRequest`;
/// resp on OK: JSON `DebugStateResponse`).
pub const OP_VBE_DEBUG_START: u32 = 22;
/// Advance or terminate an active debugging session (`step_in` / `step_over` / `continue` / `stop`,
/// req: JSON `DebugStepRequest`; resp on OK: JSON `DebugStateResponse`).
pub const OP_VBE_DEBUG_STEP: u32 = 23;
/// Evaluate a read-only watch/Immediate expression in the paused debugger frame (rejecting
/// side-effecting calls/assignments, req: JSON `DebugEvalRequest`; resp on OK: JSON `DebugEvalResponse`).
pub const OP_VBE_DEBUG_EVAL: u32 = 24;
/// Serialize the active VBA project modules into a valid MS-OVBA `vbaProject.bin` CFB container
/// for `.xlsm` save/reload round-trip (req: JSON `LoadModulesRequest` or empty to use loaded modules;
/// resp on OK: raw `vbaProject.bin` CFB bytes).
pub const OP_VBE_WRITE_PROJECT_BIN: u32 = 25;
/// Convert recorded spreadsheet actions into runnable VBA `Sub` source code (req: JSON
/// `RecordMacroRequest`; resp on OK: JSON `RecordMacroResponse`).
pub const OP_VBE_RECORD_ACTIONS: u32 = 26;
/// Execute a UserForm lifecycle (`Initialize` -> `Activate` -> control events / `ControlSource`
/// sync -> `QueryClose` -> `Terminate`, req: JSON `UserFormRunRequest`; resp on OK: JSON `UserFormRunResponse`).
pub const OP_VBE_USERFORM_RUN: u32 = 27;
/// Return the currently loaded project modules and their source code (req: empty;
/// resp on OK: JSON `ProjectModulesResponse`).
pub const OP_VBE_LIST_MODULES: u32 = 28;
/// Host callback op codes passed to [`IbisVbaHostVtable::host_call`].
/// Request the current workbook JSON snapshot (`WorkbookSnapshot`) from the host.
pub const HOST_OP_GET_WORKBOOK_SNAPSHOT: u32 = 100;
/// Ask the host's formula engine (`ibis-calc`) to evaluate a formula in the active workbook.
pub const HOST_OP_EVAL_FORMULA: u32 = 101;
/// Apply a batch of workbook mutations (`Vec<HostMutation>` JSON) as one atomic Undo transaction.
pub const HOST_OP_APPLY_BATCH: u32 = 102;
/// Notify the host that an external ADODB connection was attempted (D2 InfoBar confirmation gate).
pub const HOST_OP_REQUEST_EXTERNAL_ADODB: u32 = 103;
/// Measure texts in a font (`Range.Text`, GitHub #252: the DLL has no fonts). Request: `{"font", "size", "bold", "texts"}`; answer:
/// `{"widths", "padding"}`, the widths of the texts and the padding of a cell in its column, in pixels of a 96 dpi screen.
pub const HOST_OP_MEASURE_TEXT: u32 = 104;
/// Test-only op: deliberately panics inside the dynamic library to verify `catch_unwind` isolation (T05).
pub const OP_TEST_PANIC: u32 = 0x7FFF_0001;
/// Test-only op: allocates a deterministic buffer of `u32 LE` length (up to 16 MiB) to verify
/// cross-boundary buffer ownership and `ibis_vba_free_buf` (T05).
pub const OP_TEST_ECHO_LARGE: u32 = 0x7FFF_0002;

/// Exported C symbol names (NUL-terminated byte slices for `GetProcAddress` / `dlsym`).
pub const SYM_ABI_VERSION: &[u8] = b"ibis_vba_abi_version\0";
pub const SYM_SESSION_NEW: &[u8] = b"ibis_vba_session_new\0";
pub const SYM_SESSION_FREE: &[u8] = b"ibis_vba_session_free\0";
pub const SYM_INVOKE: &[u8] = b"ibis_vba_invoke\0";
pub const SYM_FREE_BUF: &[u8] = b"ibis_vba_free_buf\0";

/// Opaque session handle owned by `ibis-vba-runtime`.
#[repr(C)]
pub struct IbisVbaSession {
    _private: [u8; 0],
}

/// Owned byte buffer transferred across the FFI boundary.
///
/// Always freed by the allocator that created it (`ibis_vba_free_buf` or `free_host_buf`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct IbisVbaBuf {
    pub ptr: *mut u8,
    pub len: usize,
    pub cap: usize,
}

impl IbisVbaBuf {
    /// An empty buffer that owns no heap allocation.
    pub const fn empty() -> Self {
        Self {
            ptr: core::ptr::null_mut(),
            len: 0,
            cap: 0,
        }
    }

    /// Borrow the initialized bytes of this buffer.
    ///
    /// # Safety
    /// `self.ptr` must either be null (when `self.len == 0`) or point to `self.len` readable bytes
    /// that remain valid for the returned slice lifetime.
    pub unsafe fn as_slice(&self) -> &[u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

/// Host callback table supplied when creating a session (extended in Phase 2 for Excel object model ops).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct IbisVbaHostVtable {
    pub user_data: *mut c_void,
    pub host_call: Option<
        extern "C" fn(
            user_data: *mut c_void,
            op: u32,
            req_ptr: *const u8,
            req_len: usize,
            resp_out: *mut IbisVbaBuf,
        ) -> i32,
    >,
    pub free_host_buf: Option<extern "C" fn(buf: IbisVbaBuf)>,
}

impl IbisVbaHostVtable {
    /// A null callback table for pure-language sessions without host callbacks.
    pub const fn none() -> Self {
        Self {
            user_data: core::ptr::null_mut(),
            host_call: None,
            free_host_buf: None,
        }
    }

    /// Invoke a host callback if wired, copying the host-owned response buffer and freeing it via
    /// `free_host_buf` before returning.
    pub fn invoke(&self, op: u32, req: &[u8]) -> Option<(i32, Vec<u8>)> {
        let host_call = self.host_call?;
        let req_ptr = if req.is_empty() {
            core::ptr::null()
        } else {
            req.as_ptr()
        };
        let mut resp = IbisVbaBuf::empty();
        let status = host_call(self.user_data, op, req_ptr, req.len(), &mut resp);
        // SAFETY: `resp` was written by `host_call` and remains valid until `free_host_buf`.
        let bytes = unsafe { resp.as_slice() }.to_vec();
        if !resp.ptr.is_null()
            && resp.cap > 0
            && let Some(free_fn) = self.free_host_buf
        {
            free_fn(resp);
        }
        Some((status, bytes))
    }
}

/// Exported function pointer signatures.
pub type AbiVersionFn = unsafe extern "C" fn() -> u32;
pub type SessionNewFn = unsafe extern "C" fn(host: *const IbisVbaHostVtable) -> *mut IbisVbaSession;
pub type SessionFreeFn = unsafe extern "C" fn(session: *mut IbisVbaSession);
pub type InvokeFn = unsafe extern "C" fn(
    session: *mut IbisVbaSession,
    op: u32,
    req_ptr: *const u8,
    req_len: usize,
    resp_out: *mut IbisVbaBuf,
) -> i32;
pub type FreeBufFn = unsafe extern "C" fn(buf: IbisVbaBuf);

/// Encode UTF-8 string fields into a compact length-prefixed wire buffer (`[count: u32 LE][len: u32 LE, bytes...]`).
pub fn encode_fields(fields: &[&str]) -> Vec<u8> {
    let total: usize = 4 + fields.iter().map(|s| 4 + s.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total.min(MAX_WIRE_BYTES));
    out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    for field in fields {
        out.extend_from_slice(&(field.len() as u32).to_le_bytes());
        out.extend_from_slice(field.as_bytes());
    }
    out
}

/// Decode a buffer produced by [`encode_fields`], enforcing strict bounds on field count and byte length.
pub fn decode_fields(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.len() < 4 || bytes.len() > MAX_WIRE_BYTES {
        return None;
    }
    let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if count > MAX_WIRE_FIELDS {
        return None;
    }
    let mut cursor = 4usize;
    let mut out = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let header_end = cursor.checked_add(4)?;
        if header_end > bytes.len() {
            return None;
        }
        let len = u32::from_le_bytes([
            bytes[cursor],
            bytes[cursor + 1],
            bytes[cursor + 2],
            bytes[cursor + 3],
        ]) as usize;
        cursor = header_end;
        let end = cursor.checked_add(len)?;
        if end > bytes.len() {
            return None;
        }
        let s = core::str::from_utf8(&bytes[cursor..end]).ok()?;
        out.push(s.to_owned());
        cursor = end;
    }
    if cursor != bytes.len() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip_and_bounds() {
        let encoded = encode_fields(&["hello", "令和元年\nline2", ""]);
        let decoded = decode_fields(&encoded).expect("valid wire frame");
        assert_eq!(decoded, vec!["hello", "令和元年\nline2", ""]);
        assert!(decode_fields(&[]).is_none());
        assert!(decode_fields(&[0xff, 0xff, 0xff, 0xff]).is_none());
        assert!(decode_fields(&encoded[..encoded.len() - 1]).is_none());
    }
}
