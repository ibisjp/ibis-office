// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! On-demand dynamic library loader for `ibis_vba` (`ibis_vba.dll` / `libibis_vba.dylib` /
//! `libibis_vba.so`, GitHub issue #252).
//!
//! This module depends **only** on `ibis-vba-abi` (zero external dependencies) and NEVER links
//! `ibis-vba` or `ibis-vba-runtime`. Neither app startup nor opening plain `.xlsx` / default
//! macro-disabled `.xlsm` files calls into this loader; the dynamic library is loaded only on an
//! explicit user VBA trigger.

use std::ffi::c_void;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ibis_vba_abi::{
    AbiVersionFn, FreeBufFn, IBIS_VBA_ABI_VERSION, IBIS_VBA_ERR_RUNTIME, IBIS_VBA_OK, IbisVbaBuf,
    IbisVbaHostVtable, IbisVbaSession, InvokeFn, OP_EVAL_EXPR, OP_INVOKE_PROC, OP_LOAD_MODULE,
    OP_LOAD_MODULES, OP_LOAD_VBA_PROJECT, OP_PING, OP_RESET_SESSION, OP_RUN_WORKBOOK_MACRO,
    OP_SET_SANDBOX_CONFIG, OP_VBE_COMPLETE, OP_VBE_DEBUG_EVAL, OP_VBE_DEBUG_START,
    OP_VBE_DEBUG_STEP, OP_VBE_DIAGNOSTICS, OP_VBE_LIST_MODULES, OP_VBE_RECORD_ACTIONS,
    OP_VBE_USERFORM_RUN, OP_VBE_WRITE_PROJECT_BIN, SYM_ABI_VERSION, SYM_FREE_BUF, SYM_INVOKE,
    SYM_SESSION_FREE, SYM_SESSION_NEW, SessionFreeFn, SessionNewFn, decode_fields, encode_fields,
};

/// Whether this binary was compiled as a distribution build.
/// Delegates to the single centralized check in `ibis-office-shell::settings_associations`.
/// Distribution builds strictly ignore `IBIS_VBA_DLL_PATH` to prevent DLL hijacking.
pub fn is_dist_build() -> bool {
    crate::shell::settings_associations::is_distributed_build()
}

/// Target platform category for VBA dynamic library path resolution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VbaPlatform {
    Windows,
    MacOs,
    Linux,
    Unsupported,
}

impl VbaPlatform {
    /// Platform compiled into this binary.
    pub const fn current() -> Self {
        #[cfg(windows)]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "linux")]
        {
            Self::Linux
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            Self::Unsupported
        }
    }

    /// Standard dynamic library filename for this platform.
    pub const fn library_file_name(self) -> Option<&'static str> {
        match self {
            Self::Windows => Some("ibis_vba.dll"),
            Self::MacOs => Some("libibis_vba.dylib"),
            Self::Linux => Some("libibis_vba.so"),
            Self::Unsupported => None,
        }
    }
}

/// Reason why the `ibis_vba` dynamic library could not be loaded or verified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VbaLoadError {
    UnsupportedPlatform,
    ExecutableDirUnavailable(String),
    Missing { path: PathBuf },
    OpenFailed { path: PathBuf, detail: String },
    MissingSymbol { symbol: &'static str },
    AbiMismatch { expected: u32, found: u32 },
}

impl fmt::Display for VbaLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform => write!(f, "VBA dynamic library is not supported on this platform"),
            Self::ExecutableDirUnavailable(msg) => write!(f, "failed to locate executable directory: {msg}"),
            Self::Missing { path } => write!(f, "VBA runtime library not found: {}", path.display()),
            Self::OpenFailed { path, detail } => {
                write!(f, "failed to load VBA runtime library {}: {detail}", path.display())
            }
            Self::MissingSymbol { symbol } => write!(f, "VBA runtime library missing symbol {symbol}"),
            Self::AbiMismatch { expected, found } => {
                write!(f, "VBA runtime ABI version mismatch (expected {expected}, found {found})")
            }
        }
    }
}

impl std::error::Error for VbaLoadError {}

/// Outcome of calling an operation inside the loaded VBA dynamic library.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VbaCallError {
    Status { code: i32, message: String },
    Runtime { number: i32, message: String },
    InvalidResponse(String),
}

impl fmt::Display for VbaCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status { code, message } => write!(f, "VBA FFI error {code}: {message}"),
            Self::Runtime { number, message } => write!(f, "VBA runtime error {number}: {message}"),
            Self::InvalidResponse(msg) => write!(f, "invalid response from VBA runtime: {msg}"),
        }
    }
}

impl std::error::Error for VbaCallError {}

/// Return value and `Debug.Print` lines produced by invoking a VBA procedure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VbaProcOutput {
    pub value_text: String,
    pub immediate_output: Vec<String>,
}

/// Resolve the path to the `ibis_vba` dynamic library without touching the filesystem.
///
/// When `is_dist_build` is true, `env_override` (`IBIS_VBA_DLL_PATH`) is unconditionally ignored
/// so distribution builds only ever load from their fixed installation path.
pub fn resolve_library_path_for(
    platform: VbaPlatform,
    exe_dir: &Path,
    env_override: Option<&str>,
    is_dist_build: bool,
) -> Result<PathBuf, VbaLoadError> {
    if platform == VbaPlatform::Unsupported {
        return Err(VbaLoadError::UnsupportedPlatform);
    }
    if !is_dist_build
        && let Some(override_path) = env_override.map(str::trim).filter(|s| !s.is_empty())
    {
        return Ok(PathBuf::from(override_path));
    }
    Ok(match platform {
        VbaPlatform::Windows => exe_dir.join("bin").join("ibis_vba.dll"),
        VbaPlatform::MacOs => exe_dir.join("..").join("Frameworks").join("libibis_vba.dylib"),
        VbaPlatform::Linux => exe_dir.join("..").join("lib").join("libibis_vba.so"),
        VbaPlatform::Unsupported => unreachable!(),
    })
}

/// Resolve the default library path for the current process.
pub fn resolve_default_library_path() -> Result<PathBuf, VbaLoadError> {
    let platform = VbaPlatform::current();
    if platform == VbaPlatform::Unsupported {
        return Err(VbaLoadError::UnsupportedPlatform);
    }
    let exe = std::env::current_exe()
        .map_err(|e| VbaLoadError::ExecutableDirUnavailable(e.to_string()))?;
    let exe_dir = exe
        .parent()
        .ok_or_else(|| VbaLoadError::ExecutableDirUnavailable("executable has no parent directory".into()))?;
    let is_dist = is_dist_build();
    let env_override = if is_dist {
        None
    } else {
        std::env::var("IBIS_VBA_DLL_PATH").ok()
    };
    let primary = resolve_library_path_for(platform, exe_dir, env_override.as_deref(), is_dist)?;
    // On non-distributed development builds, fall back to the library beside the executable
    // (`target/release/ibis_vba.{dll,dylib,so}`) when the packaged subdirectory path is absent.
    if !is_dist
        && env_override.is_none()
        && !primary.is_file()
        && let Some(lib_name) = platform.library_file_name()
    {
        let dev_sibling = exe_dir.join(lib_name);
        if dev_sibling.is_file() {
            return Ok(dev_sibling);
        }
    }
    Ok(primary)
}

/// Loaded `ibis_vba` dynamic library and its verified C ABI function table.
pub struct VbaRuntime {
    _handle: OsLibHandle,
    abi_version: u32,
    session_new: SessionNewFn,
    session_free: SessionFreeFn,
    invoke: InvokeFn,
    free_buf: FreeBufFn,
}

// SAFETY: OS dynamic library handle and resolved function pointers are safe to share across threads.
unsafe impl Send for VbaRuntime {}
unsafe impl Sync for VbaRuntime {}

impl VbaRuntime {
    /// ABI version reported by the loaded library.
    pub fn abi_version(&self) -> u32 {
        self.abi_version
    }

    /// Create a new VBA execution session inside the dynamic library (pure language, no host callbacks).
    pub fn new_session(&self) -> Result<VbaSession<'_>, VbaCallError> {
        self.new_session_with_host(IbisVbaHostVtable::none())
    }

    /// Create a new VBA execution session wired to a caller-supplied [`IbisVbaHostVtable`].
    pub fn new_session_with_host(&self, host: IbisVbaHostVtable) -> Result<VbaSession<'_>, VbaCallError> {
        // SAFETY: `session_new` was verified on load; `host` is copied by value inside `ibis_vba_session_new`.
        let raw = unsafe { (self.session_new)(&host) };
        if raw.is_null() {
            return Err(VbaCallError::Status {
                code: ibis_vba_abi::IBIS_VBA_ERR_SESSION,
                message: "ibis_vba_session_new returned null".into(),
            });
        }
        Ok(VbaSession { runtime: self, raw })
    }
}

struct OwnedDllBuf<'a> {
    free_buf: FreeBufFn,
    buf: IbisVbaBuf,
    _marker: std::marker::PhantomData<&'a VbaRuntime>,
}

impl Drop for OwnedDllBuf<'_> {
    fn drop(&mut self) {
        if !self.buf.ptr.is_null() && self.buf.cap > 0 {
            // SAFETY: `self.buf` was returned by `ibis_vba_invoke` from the same `VbaRuntime`.
            unsafe { (self.free_buf)(self.buf) };
        }
    }
}

/// Active session inside the loaded `ibis_vba` dynamic library.
pub struct VbaSession<'a> {
    runtime: &'a VbaRuntime,
    raw: *mut IbisVbaSession,
}

enum OwnedRuntimeRef {
    Static(&'static VbaRuntime),
    Owned(Box<VbaRuntime>),
}

impl OwnedRuntimeRef {
    fn as_ref(&self) -> &VbaRuntime {
        match self {
            Self::Static(r) => r,
            Self::Owned(b) => b,
        }
    }
}

/// `'static` VBA session owned by a UI panel (e.g., live debugger).
/// Frees the session handle BEFORE dropping any owned dynamic library handle.
pub struct OwnedVbaSession {
    raw: *mut IbisVbaSession,
    runtime: OwnedRuntimeRef,
}

impl OwnedVbaSession {
    pub fn from_static(rt: &'static VbaRuntime) -> Result<Self, VbaCallError> {
        let sess = rt.new_session()?;
        let raw = sess.raw;
        std::mem::forget(sess);
        Ok(Self {
            raw,
            runtime: OwnedRuntimeRef::Static(rt),
        })
    }

    pub fn from_owned(rt: VbaRuntime) -> Result<Self, VbaCallError> {
        let boxed = Box::new(rt);
        let sess = boxed.new_session()?;
        let raw = sess.raw;
        std::mem::forget(sess);
        Ok(Self {
            raw,
            runtime: OwnedRuntimeRef::Owned(boxed),
        })
    }

    fn as_session_mut<T>(&mut self, f: impl FnOnce(&mut VbaSession<'_>) -> T) -> T {
        let mut borrowed = VbaSession {
            runtime: self.runtime.as_ref(),
            raw: self.raw,
        };
        let res = f(&mut borrowed);
        std::mem::forget(borrowed);
        res
    }

    pub fn load_modules_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.as_session_mut(|s| s.load_modules_json(req))
    }

    pub fn vbe_debug_start_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.as_session_mut(|s| s.vbe_debug_start_json(req))
    }

    pub fn vbe_debug_step_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.as_session_mut(|s| s.vbe_debug_step_json(req))
    }

    pub fn vbe_debug_eval_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.as_session_mut(|s| s.vbe_debug_eval_json(req))
    }
}

impl Drop for OwnedVbaSession {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: `self.raw` was allocated by `self.runtime` and is freed before `self.runtime` drops.
            unsafe { (self.runtime.as_ref().session_free)(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

impl Drop for VbaSession<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: `self.raw` was created by `session_new` and is freed exactly once here.
            unsafe { (self.runtime.session_free)(self.raw) };
        }
    }
}

impl VbaSession<'_> {
    /// Raw FFI invocation; always frees the DLL-owned response buffer before returning.
    /// Requires `&mut self` because `ibis_vba_invoke` mutably borrows the DLL-side session.
    pub fn invoke_raw(&mut self, op: u32, req: &[u8]) -> (i32, Vec<u8>) {
        let req_ptr = if req.is_empty() {
            std::ptr::null()
        } else {
            req.as_ptr()
        };
        let mut guard = OwnedDllBuf {
            free_buf: self.runtime.free_buf,
            buf: IbisVbaBuf::empty(),
            _marker: std::marker::PhantomData,
        };
        // SAFETY: `self.raw` is a live session, `req_ptr`/`req.len()` is a valid slice (or null+0),
        // and `&mut guard.buf` is a valid writable output slot.
        let status = unsafe { (self.runtime.invoke)(self.raw, op, req_ptr, req.len(), &mut guard.buf) };
        // SAFETY: `guard.buf` was initialized by `ibis_vba_invoke` and stays alive until `guard` drops.
        let copied = unsafe { guard.buf.as_slice() }.to_vec();
        (status, copied)
    }

    /// Health-check echo across the FFI boundary.
    pub fn ping(&mut self, payload: &[u8]) -> Result<Vec<u8>, VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_PING, payload);
        if status == IBIS_VBA_OK {
            Ok(bytes)
        } else {
            Err(decode_error(status, &bytes))
        }
    }

    /// Parse and load a VBA module into this session.
    pub fn load_module(&mut self, source: &str) -> Result<(), VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_LOAD_MODULE, source.as_bytes());
        if status == IBIS_VBA_OK {
            Ok(())
        } else {
            Err(decode_error(status, &bytes))
        }
    }

    /// Invoke a parameterless VBA procedure on the currently loaded module.
    pub fn invoke_proc(&mut self, name: &str) -> Result<VbaProcOutput, VbaCallError> {
        let req = encode_fields(&[name]);
        let (status, bytes) = self.invoke_raw(OP_INVOKE_PROC, &req);
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        let Some(mut fields) = decode_fields(&bytes) else {
            return Err(VbaCallError::InvalidResponse("malformed invoke response frame".into()));
        };
        if fields.is_empty() {
            return Err(VbaCallError::InvalidResponse("empty invoke response frame".into()));
        }
        let value_text = fields.remove(0);
        Ok(VbaProcOutput {
            value_text,
            immediate_output: fields,
        })
    }

    /// Evaluate a standalone VBA expression without altering the session's loaded module.
    pub fn eval_expr(&mut self, expr: &str) -> Result<String, VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_EVAL_EXPR, expr.as_bytes());
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        String::from_utf8(bytes)
            .map_err(|e| VbaCallError::InvalidResponse(format!("non-UTF-8 eval response: {e}")))
    }

    /// Clear the loaded module and all `Static` / module-level state in this session.
    pub fn reset(&mut self) -> Result<(), VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_RESET_SESSION, &[]);
        if status == IBIS_VBA_OK {
            Ok(())
        } else {
            Err(decode_error(status, &bytes))
        }
    }

    /// Parse an MS-OVBA `vbaProject.bin` CFB container inside the DLL and return JSON `ProjectSummary`.
    pub fn load_vba_project(&mut self, vba_project_bin: &[u8]) -> Result<serde_json::Value, VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_LOAD_VBA_PROJECT, vba_project_bin);
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| VbaCallError::InvalidResponse(format!("invalid ProjectSummary JSON: {e}")))
    }

    /// Load structured VBA modules (standard/class/workbook/worksheet) via JSON `LoadModulesRequest`.
    pub fn load_modules_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        let payload = serde_json::to_vec(req)
            .map_err(|e| VbaCallError::InvalidResponse(format!("serialize LoadModulesRequest: {e}")))?;
        let (status, bytes) = self.invoke_raw(OP_LOAD_MODULES, &payload);
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| VbaCallError::InvalidResponse(format!("invalid ProjectSummary JSON: {e}")))
    }

    /// Set the sandbox policy (`workbook_path`, `read_only`, `allow_external_adodb`) on this session.
    pub fn set_sandbox_config_json(&mut self, cfg: &serde_json::Value) -> Result<(), VbaCallError> {
        let payload = serde_json::to_vec(cfg)
            .map_err(|e| VbaCallError::InvalidResponse(format!("serialize SandboxConfig: {e}")))?;
        let (status, bytes) = self.invoke_raw(OP_SET_SANDBOX_CONFIG, &payload);
        if status == IBIS_VBA_OK {
            Ok(())
        } else {
            Err(decode_error(status, &bytes))
        }
    }

    /// Run a workbook macro (`mode = "proc"` or `"auto_open"`) through the Excel Object Model in the DLL.
    pub fn run_workbook_macro_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_RUN_WORKBOOK_MACRO, req, "RunMacroResult")
    }

    /// Check syntax diagnostics across VBA modules inside the DLL (`T27`).
    pub fn vbe_diagnostics_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_DIAGNOSTICS, req, "DiagnosticsResponse")
    }

    /// Compute VBE code completions including VBA keywords, Excel OM members, and D4 SQLite schema.
    pub fn vbe_complete_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_COMPLETE, req, "CompletionResponse")
    }

    /// Start a live VBA debugging session inside the DLL (`T28`).
    pub fn vbe_debug_start_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_DEBUG_START, req, "DebugStateResponse")
    }

    /// Step, continue, or stop an active VBA debugging session inside the DLL (`T28`).
    pub fn vbe_debug_step_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_DEBUG_STEP, req, "DebugStateResponse")
    }

    /// Evaluate a read-only expression in the paused debugger frame (`T28`).
    pub fn vbe_debug_eval_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_DEBUG_EVAL, req, "DebugEvalResponse")
    }

    /// Serialize project modules into valid MS-OVBA `vbaProject.bin` CFB bytes (`T30`).
    pub fn vbe_write_project_bin(&mut self, req: Option<&serde_json::Value>) -> Result<Vec<u8>, VbaCallError> {
        let payload = match req {
            Some(v) => serde_json::to_vec(v)
                .map_err(|e| VbaCallError::InvalidResponse(format!("serialize project modules: {e}")))?,
            None => Vec::new(),
        };
        let (status, bytes) = self.invoke_raw(OP_VBE_WRITE_PROJECT_BIN, &payload);
        if status == IBIS_VBA_OK {
            Ok(bytes)
        } else {
            Err(decode_error(status, &bytes))
        }
    }

    /// Convert recorded spreadsheet actions into runnable VBA source (`T29`).
    pub fn vbe_record_actions_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_RECORD_ACTIONS, req, "RecordMacroResponse")
    }

    /// Execute a UserForm lifecycle and return final control state + ordered events (`T16`).
    pub fn vbe_userform_run_json(&mut self, req: &serde_json::Value) -> Result<serde_json::Value, VbaCallError> {
        self.invoke_json(OP_VBE_USERFORM_RUN, req, "UserFormRunResponse")
    }

    /// List loaded modules and source code currently stored in this session.
    pub fn vbe_list_modules_json(&mut self) -> Result<serde_json::Value, VbaCallError> {
        let (status, bytes) = self.invoke_raw(OP_VBE_LIST_MODULES, &[]);
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| VbaCallError::InvalidResponse(format!("invalid ProjectModulesResponse JSON: {e}")))
    }

    fn invoke_json(
        &mut self,
        op: u32,
        req: &serde_json::Value,
        resp_label: &str,
    ) -> Result<serde_json::Value, VbaCallError> {
        let payload = serde_json::to_vec(req)
            .map_err(|e| VbaCallError::InvalidResponse(format!("serialize {resp_label} request: {e}")))?;
        let (status, bytes) = self.invoke_raw(op, &payload);
        if status != IBIS_VBA_OK {
            return Err(decode_error(status, &bytes));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| VbaCallError::InvalidResponse(format!("invalid {resp_label} JSON: {e}")))
    }
}

fn decode_error(status: i32, bytes: &[u8]) -> VbaCallError {
    if status == IBIS_VBA_ERR_RUNTIME
        && let Some(fields) = decode_fields(bytes)
        && fields.len() >= 2
        && let Ok(number) = fields[0].parse::<i32>()
    {
        return VbaCallError::Runtime {
            number,
            message: fields[1].clone(),
        };
    }
    VbaCallError::Status {
        code: status,
        message: String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Load and verify an `ibis_vba` dynamic library from an explicit path.
///
/// The library is unloaded automatically when the returned [`VbaRuntime`] is dropped, or
/// immediately if any required symbol is missing or the ABI version mismatches.
pub fn load_from_path(path: &Path) -> Result<VbaRuntime, VbaLoadError> {
    if VbaPlatform::current() == VbaPlatform::Unsupported {
        return Err(VbaLoadError::UnsupportedPlatform);
    }
    if !path.is_file() {
        return Err(VbaLoadError::Missing { path: path.to_path_buf() });
    }
    let handle = OsLibHandle::open(path)?;
    // Resolve symbols; if any fails or ABI mismatches, `handle` drops and unloads immediately.
    let abi_fn: AbiVersionFn = resolve_sym(&handle, SYM_ABI_VERSION, "ibis_vba_abi_version")?;
    let session_new: SessionNewFn = resolve_sym(&handle, SYM_SESSION_NEW, "ibis_vba_session_new")?;
    let session_free: SessionFreeFn = resolve_sym(&handle, SYM_SESSION_FREE, "ibis_vba_session_free")?;
    let invoke: InvokeFn = resolve_sym(&handle, SYM_INVOKE, "ibis_vba_invoke")?;
    let free_buf: FreeBufFn = resolve_sym(&handle, SYM_FREE_BUF, "ibis_vba_free_buf")?;

    // SAFETY: `abi_fn` is a verified `extern "C" fn() -> u32` symbol in the opened library.
    let found = unsafe { abi_fn() };
    if found != IBIS_VBA_ABI_VERSION {
        return Err(VbaLoadError::AbiMismatch {
            expected: IBIS_VBA_ABI_VERSION,
            found,
        });
    }
    Ok(VbaRuntime {
        _handle: handle,
        abi_version: found,
        session_new,
        session_free,
        invoke,
        free_buf,
    })
}

unsafe fn resolve_sym_raw(handle: &OsLibHandle, sym_nul: &[u8]) -> Option<*const c_void> {
    handle.symbol(sym_nul)
}

fn resolve_sym<T: Copy>(
    handle: &OsLibHandle,
    sym_nul: &[u8],
    name: &'static str,
) -> Result<T, VbaLoadError> {
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*const c_void>());
    // SAFETY: `sym_nul` is NUL-terminated ASCII; returned pointer is converted to matching `extern "C" fn`.
    let ptr = unsafe { resolve_sym_raw(handle, sym_nul) }
        .ok_or(VbaLoadError::MissingSymbol { symbol: name })?;
    // SAFETY: `T` is a C function pointer matching the exported symbol signature.
    Ok(unsafe { std::mem::transmute_copy::<*const c_void, T>(&ptr) })
}

/// Isolated `OnceLock`-backed loader slot (used by the process-global loader and by tests).
#[derive(Default)]
pub struct VbaLoaderSlot {
    cell: OnceLock<Result<VbaRuntime, VbaLoadError>>,
}

impl VbaLoaderSlot {
    pub const fn new() -> Self {
        Self { cell: OnceLock::new() }
    }

    /// True once the library has been successfully loaded into this slot.
    pub fn is_loaded(&self) -> bool {
        self.cell.get().is_some_and(Result::is_ok)
    }

    /// Load once from `path` (reusing the cached result on subsequent calls).
    pub fn load_or_get(&self, path: impl FnOnce() -> Result<PathBuf, VbaLoadError>) -> Result<&VbaRuntime, VbaLoadError> {
        let res = self.cell.get_or_init(|| path().and_then(|p| load_from_path(&p)));
        res.as_ref().map_err(Clone::clone)
    }
}

static GLOBAL_LOADER: VbaLoaderSlot = VbaLoaderSlot::new();

/// True if the process-global `ibis_vba` dynamic library has been loaded.
pub fn is_loaded() -> bool {
    GLOBAL_LOADER.is_loaded()
}

/// Load the process-global `ibis_vba` dynamic library on demand (cached in a `OnceLock`).
pub fn load_default() -> Result<&'static VbaRuntime, VbaLoadError> {
    GLOBAL_LOADER.load_or_get(resolve_default_library_path)
}

/// Check the OS process module table to confirm whether `ibis_vba` is currently mapped in memory.
pub fn os_module_loaded() -> bool {
    os_impl::is_module_mapped()
}

/// Localized alert title and body for a missing/mismatched/unsupported VBA runtime (20 languages).
pub fn alert_for_load_error(err: &VbaLoadError) -> (String, String) {
    let title = crate::shell::i18n::text("xlsx.vba.runtime-unavailable-title").to_string();
    let msg = crate::shell::i18n::text("xlsx.vba.runtime-unavailable");
    let body = match err {
        VbaLoadError::UnsupportedPlatform => msg.to_string(),
        _ => format!("{msg}\n\n({err})"),
    };
    (title, body)
}

/// Attempt to load the VBA runtime on an explicit user trigger, showing a localized alert on error
/// instead of crashing (graceful degradation for T03).
pub fn load_for_editor_or_alert(
    editor: &mut crate::shell::editor::BaseEditor,
    path_override: Option<&Path>,
    cx: &mut gpui_kit::gpui::Context<crate::shell::editor::BaseEditor>,
) -> Result<Option<VbaRuntime>, VbaLoadError> {
    let result = match path_override {
        Some(path) => load_from_path(path).map(Some),
        None => load_default().map(|_| None),
    };
    if let Err(err) = &result {
        let (title, body) = alert_for_load_error(err);
        editor.show_alert(title.into(), body.into(), cx);
    }
    result
}

// ============================================================================
// Platform-specific dynamic library handles (Windows / macOS / Linux / other)
// ============================================================================

#[cfg(windows)]
mod os_impl {
    use super::{VbaLoadError, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    /// Search only the DLL's own directory and `%SystemRoot%\System32` (blocks CWD & PATH hijacking).
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(lp_lib_file_name: *const u16, h_file: *mut c_void, dw_flags: u32) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    pub(super) struct OsLibHandle(*mut c_void);

    impl OsLibHandle {
        pub(super) fn open(path: &Path) -> Result<Self, VbaLoadError> {
            // `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR` requires an absolute path on Windows.
            let abs = if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
            };
            let wide: Vec<u16> = abs.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            // SAFETY: `wide` is NUL-terminated UTF-16; `h_file` is reserved and must be null.
            let handle = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), flags) };
            if handle.is_null() {
                // SAFETY: `GetLastError` is always safe to call after a failed Win32 API call.
                let code = unsafe { GetLastError() };
                return Err(VbaLoadError::OpenFailed {
                    path: abs,
                    detail: format!("Win32 LoadLibraryExW failed (error {code})"),
                });
            }
            Ok(Self(handle))
        }

        pub(super) fn symbol(&self, sym_nul: &[u8]) -> Option<*const c_void> {
            // SAFETY: `self.0` is a live HMODULE and `sym_nul` is NUL-terminated ASCII.
            let ptr = unsafe { GetProcAddress(self.0, sym_nul.as_ptr()) };
            if ptr.is_null() { None } else { Some(ptr) }
        }
    }

    impl Drop for OsLibHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was returned by `LoadLibraryExW` and is freed once here.
                let _ = unsafe { FreeLibrary(self.0) };
            }
        }
    }

    pub(super) fn is_module_mapped() -> bool {
        let name: Vec<u16> = "ibis_vba.dll\0".encode_utf16().collect();
        // SAFETY: `name` is NUL-terminated UTF-16; `GetModuleHandleW` does not increment refcount.
        !unsafe { GetModuleHandleW(name.as_ptr()) }.is_null()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod os_impl {
    use super::{VbaLoadError, c_void};
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const RTLD_NOW: i32 = 0x2;
    #[cfg(target_os = "macos")]
    const RTLD_LOCAL: i32 = 0x4;
    #[cfg(target_os = "linux")]
    const RTLD_LOCAL: i32 = 0x0;

    unsafe extern "C" {
        fn dlopen(filename: *const core::ffi::c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const core::ffi::c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> i32;
        fn dlerror() -> *const core::ffi::c_char;
    }

    pub(super) struct OsLibHandle(*mut c_void);

    impl OsLibHandle {
        pub(super) fn open(path: &Path) -> Result<Self, VbaLoadError> {
            let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
                VbaLoadError::OpenFailed {
                    path: path.to_path_buf(),
                    detail: "library path contains interior NUL byte".into(),
                }
            })?;
            // SAFETY: `c_path` is NUL-terminated.
            let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
            if handle.is_null() {
                // SAFETY: `dlerror` returns either null or a NUL-terminated diagnostic string.
                let err_ptr = unsafe { dlerror() };
                let detail = if err_ptr.is_null() {
                    "dlopen failed".into()
                } else {
                    unsafe { CStr::from_ptr(err_ptr) }.to_string_lossy().into_owned()
                };
                return Err(VbaLoadError::OpenFailed {
                    path: path.to_path_buf(),
                    detail,
                });
            }
            Ok(Self(handle))
        }

        pub(super) fn symbol(&self, sym_nul: &[u8]) -> Option<*const c_void> {
            // SAFETY: `self.0` is a live dlopen handle and `sym_nul` is NUL-terminated ASCII.
            let ptr = unsafe { dlsym(self.0, sym_nul.as_ptr() as *const core::ffi::c_char) };
            if ptr.is_null() { None } else { Some(ptr as *const c_void) }
        }
    }

    impl Drop for OsLibHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was returned by `dlopen` and is closed once here.
                let _ = unsafe { dlclose(self.0) };
            }
        }
    }

    pub(super) fn is_module_mapped() -> bool {
        #[cfg(target_os = "linux")]
        {
            std::fs::read_to_string("/proc/self/maps")
                .map(|m| m.contains("libibis_vba.so"))
                .unwrap_or(false)
        }
        #[cfg(target_os = "macos")]
        {
            unsafe extern "C" {
                fn _dyld_image_count() -> u32;
                fn _dyld_get_image_name(image_index: u32) -> *const core::ffi::c_char;
            }
            // SAFETY: dyld image enumeration functions are always safe to call on macOS;
            // `_dyld_get_image_name` returns null or a NUL-terminated path string.
            let count = unsafe { _dyld_image_count() };
            for i in 0..count {
                let ptr = unsafe { _dyld_get_image_name(i) };
                if !ptr.is_null() {
                    let name = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
                    if name.ends_with("/libibis_vba.dylib") || name == "libibis_vba.dylib" {
                        return true;
                    }
                }
            }
            false
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod os_impl {
    use super::{VbaLoadError, c_void};
    use std::path::Path;

    pub(super) struct OsLibHandle;

    impl OsLibHandle {
        pub(super) fn open(_path: &Path) -> Result<Self, VbaLoadError> {
            Err(VbaLoadError::UnsupportedPlatform)
        }

        pub(super) fn symbol(&self, _sym_nul: &[u8]) -> Option<*const c_void> {
            None
        }
    }

    pub(super) fn is_module_mapped() -> bool {
        false
    }
}

use os_impl::OsLibHandle;
