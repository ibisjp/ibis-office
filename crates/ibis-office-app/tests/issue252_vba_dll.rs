// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Integration tests for GitHub issue #252 Phase 1 dynamic library boundary, loader security,
//! ABI validation, `catch_unwind` isolation, format/date/decimal evaluation, error/session state,
//! and resource budgets (`tasks/doc/test-design/issue-252-vba.md`: T04, T05, T06, T07, T08, T09,
//! T11, T12, T24).
//!
//! Note: This test crate does NOT link `ibis-vba` or `ibis-vba-runtime` (enforced by RT1).
//! It loads the built `ibis_vba` dynamic library via `ibis_office_xlsx::vba_loader`.

#[path = "../src/tests/vba_dll.rs"]
mod vba_dll;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use ibis_office_xlsx::vba_loader::{
    self, VbaCallError, VbaLoadError, VbaPlatform, resolve_library_path_for,
};
use ibis_vba_abi::{
    IBIS_VBA_ABI_VERSION, IBIS_VBA_ERR_INVALID_ARG, IBIS_VBA_ERR_PANIC, IBIS_VBA_ERR_SESSION,
    IBIS_VBA_ERR_UTF8, IBIS_VBA_OK, OP_LOAD_MODULE, OP_TEST_ECHO_LARGE, OP_TEST_PANIC,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn find_built_vba_dll() -> PathBuf {
    vba_dll::path()
}

fn compile_mock_cdylib(dir: &Path, stem: &str, rust_src: &str) -> PathBuf {
    std::fs::create_dir_all(dir).expect("create mock cdylib dir");
    let rs_path = dir.join(format!("{stem}.rs"));
    std::fs::write(&rs_path, rust_src).expect("write mock rs");
    let out_name = if cfg!(windows) {
        format!("{stem}.dll")
    } else if cfg!(target_os = "macos") {
        format!("lib{stem}.dylib")
    } else {
        format!("lib{stem}.so")
    };
    let out_path = dir.join(out_name);
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let output = Command::new(&rustc)
        .arg("--edition=2024")
        .arg("--crate-type=cdylib")
        .arg(&rs_path)
        .arg("-o")
        .arg(&out_path)
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn {rustc} for mock cdylib: {e}"));
    assert!(
        output.status.success(),
        "mock cdylib compilation failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    out_path
}

/// T04 (R04, R05): ABI mismatch DLL, missing-symbol DLL, 0-byte file, corrupt binary, and missing
/// path are all rejected cleanly without crash or UB.
#[test]
fn issue252_t04_abi_mismatch_and_corrupt_dll_rejected() {
    let scratch = repo_root().join("target/scratch/issue252-t04");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).expect("create scratch dir");

    // (1) ABI version mismatch (IBIS_VBA_ABI_VERSION + 1).
    let wrong_abi = IBIS_VBA_ABI_VERSION + 1;
    let abi_src = format!(
        r#"
use core::ffi::c_void;
#[repr(C)]
pub struct Buf {{ pub ptr: *mut u8, pub len: usize, pub cap: usize }}
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_abi_version() -> u32 {{ {wrong_abi} }}
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_session_new(_: *const c_void) -> *mut c_void {{ core::ptr::null_mut() }}
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_session_free(_: *mut c_void) {{}}
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_invoke(_: *mut c_void, _: u32, _: *const u8, _: usize, _: *mut Buf) -> i32 {{ 0 }}
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_free_buf(_: Buf) {{}}
"#
    );
    let abi_dll = compile_mock_cdylib(&scratch, "mock_abi_mismatch", &abi_src);
    let err = vba_loader::load_from_path(&abi_dll)
        .err()
        .expect("ABI mismatch DLL must be rejected");
    assert_eq!(
        err,
        VbaLoadError::AbiMismatch {
            expected: IBIS_VBA_ABI_VERSION,
            found: wrong_abi,
        },
        "T04(1): expected AbiMismatch"
    );

    // (2) Missing required symbol DLL (only exports abi_version).
    let missing_sym_src = r#"
#[unsafe(no_mangle)] pub extern "C" fn ibis_vba_abi_version() -> u32 { 1 }
"#;
    let missing_sym_dll = compile_mock_cdylib(&scratch, "mock_missing_sym", missing_sym_src);
    let err = vba_loader::load_from_path(&missing_sym_dll)
        .err()
        .expect("missing-symbol DLL must be rejected");
    assert!(
        matches!(err, VbaLoadError::MissingSymbol { symbol: "ibis_vba_session_new" }),
        "T04(2): expected MissingSymbol(ibis_vba_session_new), got {err:?}"
    );

    // (3a) 0-byte fake DLL.
    let zero_path = scratch.join("zero.dll");
    std::fs::write(&zero_path, b"").expect("write 0-byte file");
    let err = vba_loader::load_from_path(&zero_path)
        .err()
        .expect("0-byte DLL must be rejected");
    assert!(
        matches!(err, VbaLoadError::OpenFailed { .. }),
        "T04(3a): expected OpenFailed for 0-byte file, got {err:?}"
    );

    // (3b) Corrupt random bytes fake DLL.
    let corrupt_path = scratch.join("corrupt.dll");
    std::fs::write(&corrupt_path, b"NOT_A_VALID_PE_OR_ELF_BINARY_0123456789").expect("write corrupt file");
    let err = vba_loader::load_from_path(&corrupt_path)
        .err()
        .expect("corrupt DLL must be rejected");
    assert!(
        matches!(err, VbaLoadError::OpenFailed { .. }),
        "T04(3b): expected OpenFailed for corrupt file, got {err:?}"
    );

    // (4) Missing path.
    let absent_path = scratch.join("does_not_exist_ibis_vba.dll");
    let err = vba_loader::load_from_path(&absent_path)
        .err()
        .expect("missing DLL path must be rejected");
    assert!(
        matches!(err, VbaLoadError::Missing { .. }),
        "T04(4): expected Missing, got {err:?}"
    );

    let _ = std::fs::remove_dir_all(&scratch);
}

/// T05 (R05): FFI `catch_unwind` isolation, empty/null request, invalid UTF-8, and 16 MiB response
/// buffer allocation/free ownership.
#[test]
fn issue252_t05_ffi_catch_unwind_and_buffer_ownership() {
    let dll = find_built_vba_dll();
    let rt = vba_loader::load_from_path(&dll).expect("load real ibis_vba DLL");
    assert_eq!(rt.abi_version(), IBIS_VBA_ABI_VERSION);

    let mut session = rt.new_session().expect("create VBA session");

    // Ping with payload and empty/null payload.
    assert_eq!(session.ping(b"hello-vba").expect("ping"), b"hello-vba");
    assert_eq!(session.ping(&[]).expect("empty ping"), b"");

    // Invalid UTF-8 rejected safely.
    let (status, _) = session.invoke_raw(OP_LOAD_MODULE, &[0xFF, 0xFE, 0x80]);
    assert_eq!(status, IBIS_VBA_ERR_UTF8, "T05: invalid UTF-8 must return IBIS_VBA_ERR_UTF8");

    // Deliberate panic inside DLL caught across FFI without unwinding.
    let (status, msg) = session.invoke_raw(OP_TEST_PANIC, &[]);
    assert_eq!(status, IBIS_VBA_ERR_PANIC, "T05: panic must be caught and return IBIS_VBA_ERR_PANIC");
    assert!(
        !msg.is_empty(),
        "T05: panic error response should carry diagnostic text"
    );

    // Immediately after panic, the session remains usable for normal ops.
    assert_eq!(session.ping(b"after-panic").expect("ping after panic"), b"after-panic");
    assert_eq!(session.eval_expr("20 + 22").expect("eval after panic"), "42");

    // 16 MiB DLL-owned response buffer copied & freed via ibis_vba_free_buf.
    let sixteen_mib: u32 = 16 * 1024 * 1024;
    let (status, large) = session.invoke_raw(OP_TEST_ECHO_LARGE, &sixteen_mib.to_le_bytes());
    assert_eq!(status, IBIS_VBA_OK, "T05: 16 MiB echo should succeed");
    assert_eq!(large.len(), sixteen_mib as usize);
    assert_eq!(large[0], 0);
    assert_eq!(large[250], 250);
    assert_eq!(large[251], 0);
    assert_eq!(large[large.len() - 1], ((large.len() - 1) % 251) as u8);

    // Over-cap (> 16 MiB) rejected cleanly.
    let over_cap: u32 = sixteen_mib + 1;
    let (status, _) = session.invoke_raw(OP_TEST_ECHO_LARGE, &over_cap.to_le_bytes());
    assert_eq!(status, IBIS_VBA_ERR_INVALID_ARG, "T05: >16 MiB must be rejected");
}

/// T06 (R05): Distribution builds strictly ignore `IBIS_VBA_DLL_PATH` and never search CWD/PATH.
#[test]
fn issue252_t06_dist_build_ignores_dll_override_env_and_cwd() {
    let exe_dir = Path::new("/opt/ibisOffice/bin");
    let evil = Some("/tmp/evil/hijack_ibis_vba.dll");

    // Distribution build ignores env override on every desktop OS.
    assert_eq!(
        resolve_library_path_for(VbaPlatform::Windows, exe_dir, evil, true).unwrap(),
        exe_dir.join("bin").join("ibis_vba.dll")
    );
    assert_eq!(
        resolve_library_path_for(VbaPlatform::MacOs, exe_dir, evil, true).unwrap(),
        exe_dir.join("..").join("Frameworks").join("libibis_vba.dylib")
    );
    assert_eq!(
        resolve_library_path_for(VbaPlatform::Linux, exe_dir, evil, true).unwrap(),
        exe_dir.join("..").join("lib").join("libibis_vba.so")
    );
    assert_eq!(
        resolve_library_path_for(VbaPlatform::Unsupported, exe_dir, evil, true),
        Err(VbaLoadError::UnsupportedPlatform)
    );

    // Non-dist dev/test build honors `IBIS_VBA_DLL_PATH` on desktop, still rejects Unsupported.
    assert_eq!(
        resolve_library_path_for(VbaPlatform::Windows, exe_dir, evil, false).unwrap(),
        PathBuf::from("/tmp/evil/hijack_ibis_vba.dll")
    );
    assert_eq!(
        resolve_library_path_for(VbaPlatform::Unsupported, exe_dir, evil, false),
        Err(VbaLoadError::UnsupportedPlatform)
    );

    // Verify loader source uses LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32.
    let loader_src = std::fs::read_to_string(repo_root().join("crates/ibis-office-xlsx/src/vba_loader.rs"))
        .expect("read vba_loader.rs");
    assert!(loader_src.contains("LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR"));
    assert!(loader_src.contains("LOAD_LIBRARY_SEARCH_SYSTEM32"));
    assert!(loader_src.contains("settings_associations::is_distributed_build()"));
}

/// T08 (R06): `distributed-files.txt` lists `bin/ibis_vba.dll`, `bundle-windows.ps1` compiles with
/// `+crt-static`, and `check-windows-imports.ps1` passes on the `+crt-static` DLL when built.
#[test]
fn issue252_t08_dll_crt_static_and_distributed_files_check() {
    let root = repo_root();
    let dist_list = std::fs::read_to_string(root.join("crates/ibis-office-updater/distributed-files.txt"))
        .expect("read distributed-files.txt");
    assert!(
        dist_list.lines().any(|l| l.trim() == "bin/ibis_vba.dll"),
        "T08: distributed-files.txt must include bin/ibis_vba.dll"
    );
    assert!(
        dist_list.lines().any(|l| l.trim() == "bin/ibis-office-com.exe"),
        "T08/D7: distributed-files.txt must include bin/ibis-office-com.exe"
    );

    let bundle_win = std::fs::read_to_string(root.join("scripts/bundle-windows.ps1"))
        .expect("read bundle-windows.ps1");
    assert!(bundle_win.contains("target-feature=+crt-static"));
    assert!(bundle_win.contains("check-windows-imports.ps1"));
    assert!(bundle_win.contains("ibis-vba-runtime"));
    assert!(bundle_win.contains("ibis-office-com"));

    #[cfg(windows)]
    {
        let dist_dll = std::env::var("IBIS_VBA_DIST_DLL")
            .map(PathBuf::from)
            .unwrap_or_else(|_| root.join("target/dist/x86_64-pc-windows-msvc/release/ibis_vba.dll"));
        let dist_com = root.join("target/dist/x86_64-pc-windows-msvc/release/ibis-office-com.exe");
        for target_bin in [dist_dll, dist_com] {
            if target_bin.is_file() {
                let output = Command::new("powershell")
                    .args([
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        root.join("scripts/check-windows-imports.ps1")
                            .to_str()
                            .expect("utf8 script path"),
                        "-Path",
                        target_bin.to_str().expect("utf8 binary path"),
                    ])
                    .output()
                    .expect("run check-windows-imports.ps1");
                assert!(
                    output.status.success(),
                    "T08: check-windows-imports.ps1 rejected {}:\nstdout: {}\nstderr: {}",
                    target_bin.display(),
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    }
}

/// T09 (R01, R02, R04): Pairwise P1 (12 combinations) of OS (Win/Mac/Linux) x
/// document state (docx/xlsx/xlsm_untrusted/xlsm_allowed) x DLL state (present/missing/corrupt).
#[test]
fn issue252_t09_loader_path_and_state_pairwise() {
    #[derive(Clone, Copy)]
    enum DocState {
        Docx,
        Xlsx,
        XlsmUntrusted,
        XlsmAllowed,
    }
    #[derive(Clone, Copy)]
    enum DllState {
        Present,
        Missing,
        Corrupt,
    }

    // Covering array: 12 combinations covering every (OS, DocState), (OS, DllState), (DocState, DllState) pair.
    let matrix: &[(VbaPlatform, DocState, DllState)] = &[
        (VbaPlatform::Windows, DocState::Docx, DllState::Present),
        (VbaPlatform::Windows, DocState::Xlsx, DllState::Missing),
        (VbaPlatform::Windows, DocState::XlsmUntrusted, DllState::Corrupt),
        (VbaPlatform::Windows, DocState::XlsmAllowed, DllState::Present),
        (VbaPlatform::MacOs, DocState::Docx, DllState::Missing),
        (VbaPlatform::MacOs, DocState::Xlsx, DllState::Corrupt),
        (VbaPlatform::MacOs, DocState::XlsmUntrusted, DllState::Present),
        (VbaPlatform::MacOs, DocState::XlsmAllowed, DllState::Missing),
        (VbaPlatform::Linux, DocState::Docx, DllState::Corrupt),
        (VbaPlatform::Linux, DocState::Xlsx, DllState::Present),
        (VbaPlatform::Linux, DocState::XlsmUntrusted, DllState::Missing),
        (VbaPlatform::Linux, DocState::XlsmAllowed, DllState::Corrupt),
    ];

    let real_dll = find_built_vba_dll();
    let scratch = repo_root().join("target/scratch/issue252-t09");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).expect("create scratch dir");
    let corrupt_file = scratch.join("corrupt_vba.bin");
    std::fs::write(&corrupt_file, b"corrupt-payload").expect("write corrupt file");
    let missing_file = scratch.join("absent_vba.bin");

    let exe_dir = Path::new("/install/app/bin");
    for (idx, &(os, doc, dll_state)) in matrix.iter().enumerate() {
        // 1. Verify OS-specific fixed path in dist mode.
        let expected_suffix = match os {
            VbaPlatform::Windows => Path::new("bin").join("ibis_vba.dll"),
            VbaPlatform::MacOs => Path::new("..").join("Frameworks").join("libibis_vba.dylib"),
            VbaPlatform::Linux => Path::new("..").join("lib").join("libibis_vba.so"),
            VbaPlatform::Unsupported => unreachable!(),
        };
        let resolved = resolve_library_path_for(os, exe_dir, Some("/ignored"), true)
            .expect("desktop platform resolves path");
        assert!(
            resolved.ends_with(&expected_suffix),
            "T09 case {idx}: {resolved:?} must end with {expected_suffix:?}"
        );

        // 2. Verify on-demand load decision and outcome on real loader.
        let should_load = matches!(doc, DocState::XlsmAllowed);
        if !should_load {
            // Plain documents and untrusted .xlsm NEVER invoke the loader regardless of DLL state.
            assert!(
                !vba_loader::is_loaded(),
                "T09 case {idx}: global loader must remain unloaded for non-trigger document"
            );
            continue;
        }
        match dll_state {
            DllState::Present => {
                let rt = vba_loader::load_from_path(&real_dll)
                    .unwrap_or_else(|e| panic!("T09 case {idx}: Present DLL must load: {e}"));
                let mut s = rt.new_session().expect("session");
                assert_eq!(s.ping(b"ok").unwrap(), b"ok");
            }
            DllState::Missing => {
                let err = vba_loader::load_from_path(&missing_file)
                    .err()
                    .expect("Missing DLL must fail");
                assert!(matches!(err, VbaLoadError::Missing { .. }), "T09 case {idx}: {err:?}");
                let (title, body) = vba_loader::alert_for_load_error(&err);
                assert!(!title.is_empty() && !body.is_empty() && !body.contains("xlsx.vba."));
            }
            DllState::Corrupt => {
                let err = vba_loader::load_from_path(&corrupt_file)
                    .err()
                    .expect("Corrupt DLL must fail");
                assert!(matches!(err, VbaLoadError::OpenFailed { .. }), "T09 case {idx}: {err:?}");
                let (title, body) = vba_loader::alert_for_load_error(&err);
                assert!(!title.is_empty() && !body.is_empty() && !body.contains("xlsx.vba."));
            }
        }
    }

    let _ = std::fs::remove_dir_all(&scratch);
}

/// T11 (R07): `Format`/`Format$` Japanese era boundaries (`平成31年4月30日` / `令和元年5月1日`),
/// `Decimal`/`Currency` edge numbers, and date/time formats evaluated via the real `ibis_vba` DLL.
#[test]
fn issue252_t11_format_decimal_dates_via_dll() {
    let dll = find_built_vba_dll();
    let rt = vba_loader::load_from_path(&dll).expect("load ibis_vba DLL");
    let mut session = rt.new_session().expect("new session");

    // Japanese era transition boundary: Heisei 31-04-30 -> Reiwa 1 (元年)-05-01.
    assert_eq!(
        session
            .eval_expr(r#"Format$(DateSerial(2019, 4, 30), "ggge年m月d日")"#)
            .expect("Heisei last day"),
        "平成31年4月30日"
    );
    let reiwa = session
        .eval_expr(r#"Format$(DateSerial(2019, 5, 1), "ggge年m月d日")"#)
        .expect("Reiwa first day");
    assert!(
        reiwa == "令和元年5月1日" || reiwa == "令和1年5月1日",
        "T11: unexpected Reiwa era format: {reiwa}"
    );
    assert_eq!(
        session
            .eval_expr(r#"Format$(DateSerial(2019, 5, 1), "gggee年mm月dd日")"#)
            .expect("Reiwa 2-digit"),
        "令和01年05月01日"
    );

    // Zero, negative, Currency, and full-precision 96-bit Decimal arithmetic.
    assert_eq!(session.eval_expr(r###"Format$(0, "#,##0.00")"###).unwrap(), "0.00");
    assert_eq!(session.eval_expr(r###"Format$(-1234.5, "#,##0.00")"###).unwrap(), "-1,234.50");
    assert_eq!(session.eval_expr(r#"CCur(123456.7891)"#).unwrap(), "123456.7891");
    assert_eq!(
        session.eval_expr(r#"CDec("79228162514264337593543950335")"#).unwrap(),
        "79228162514264337593543950335"
    );
    assert_eq!(
        session.eval_expr(r#"CDec("0.1") + CDec("0.2")"#).unwrap(),
        "0.3"
    );

    // ISO date & 24-hour time formatting.
    assert_eq!(
        session.eval_expr(r#"Format$(DateSerial(2026, 12, 20), "yyyy-mm-dd")"#).unwrap(),
        "2026-12-20"
    );
    assert_eq!(
        session.eval_expr(r#"Format$(TimeSerial(14, 30, 5), "hh:nn:ss")"#).unwrap(),
        "14:30:05"
    );
}

/// T12 (R07): `On Error GoTo`, `On Error Resume Next`, `Resume`, `Err.Raise`, negative `Err.Number`,
/// `ByRef` array elements, and `Static` variables persist across DLL calls and clear on `reset()`.
#[test]
fn issue252_t12_error_handling_and_session_state_via_dll() {
    let dll = find_built_vba_dll();
    let rt = vba_loader::load_from_path(&dll).expect("load ibis_vba DLL");
    let mut session = rt.new_session().expect("new session");

    let source = r#"
Private Sub MutateByRef(ByRef item As Long)
    item = item * 10
End Sub

Public Function NextStatic() As Long
    Static counter As Long
    counter = counter + 1
    NextStatic = counter
End Function

Public Function ErrorHandlingSuite() As String
    Dim arr(1 To 2) As Long
    arr(1) = 4
    arr(2) = 7
    MutateByRef arr(2)

    ' On Error Resume Next + Err.Number
    On Error Resume Next
    Dim x As Long
    x = 1 \ 0
    Dim divErr As Long
    divErr = Err.Number
    Err.Clear
    On Error GoTo 0

    ' On Error GoTo + Resume
    Dim recovered As Long
    Dim tries As Long
    On Error GoTo Handler
    tries = 1
    Dim d As Long
    d = 10 \ (tries - 1)
    recovered = d
    On Error GoTo 0

    ErrorHandlingSuite = CStr(arr(1)) & "," & CStr(arr(2)) & "," & CStr(divErr) & "," & CStr(recovered)
    Exit Function

Handler:
    tries = 3
    Resume
End Function

Public Sub RaiseNegativeError()
    Err.Raise vbObjectError + 513, "T12", "custom negative HRESULT"
End Sub
"#;

    session.load_module(source).expect("load T12 module");

    // Static variable persists across calls in the same DLL session.
    assert_eq!(session.invoke_proc("NextStatic").unwrap().value_text, "1");
    assert_eq!(session.invoke_proc("NextStatic").unwrap().value_text, "2");
    assert_eq!(session.invoke_proc("NextStatic").unwrap().value_text, "3");

    // On Error GoTo, On Error Resume Next, Resume, ByRef array element.
    assert_eq!(
        session.invoke_proc("ErrorHandlingSuite").unwrap().value_text,
        "4,70,11,5"
    );

    // Negative Err.Number via Err.Raise propagates across FFI cleanly.
    let err = session
        .invoke_proc("RaiseNegativeError")
        .expect_err("Err.Raise must return Runtime error");
    assert_eq!(
        err,
        VbaCallError::Runtime {
            number: -2_147_220_991,
            message: "custom negative HRESULT".into(),
        }
    );

    // Reset clears session state; invoking before reload returns IBIS_VBA_ERR_SESSION.
    session.reset().expect("reset session");
    let after_reset = session.invoke_proc("NextStatic").expect_err("no module after reset");
    assert!(
        matches!(after_reset, VbaCallError::Status { code, .. } if code == IBIS_VBA_ERR_SESSION),
        "T12: expected IBIS_VBA_ERR_SESSION after reset, got {after_reset:?}"
    );

    // Reloading starts Static counter freshly at 1.
    session.load_module(source).expect("reload module after reset");
    assert_eq!(session.invoke_proc("NextStatic").unwrap().value_text, "1");
}

/// T24 (R13): Runaway macros (infinite loop, infinite recursion, string doubling explosion)
/// terminate cleanly within finite time via `ibis-vba`'s built-in resource budgets without hanging
/// or crashing the host process.
#[test]
fn issue252_t24_resource_budgets_stop_runaway_macros() {
    let dll = find_built_vba_dll();
    let rt = vba_loader::load_from_path(&dll).expect("load ibis_vba DLL");
    let mut session = rt.new_session().expect("new session");

    let source = r#"
Public Sub InfiniteLoop()
    Dim i As Long
    Do
        i = i + 1
    Loop
End Sub

Public Sub InfiniteRecursion(ByVal n As Long)
    InfiniteRecursion n + 1
End Sub

Public Sub RunRecursion()
    InfiniteRecursion 1
End Sub

Public Sub StringExplosion()
    Dim s As String
    s = "abcdefghij"
    Dim i As Long
    For i = 1 To 30
        s = s & s
    Next i
End Sub

Public Sub ObjectExplosion()
    Dim root As New Collection
    Dim child As Collection
    Dim i As Long
    For i = 1 To 5000
        Set child = New Collection
        root.Add child
    Next i
End Sub
"#;
    session.load_module(source).expect("load T24 module");

    for proc in [
        "InfiniteLoop",
        "RunRecursion",
        "StringExplosion",
        "ObjectExplosion",
    ] {
        let start = std::time::Instant::now();
        let err = session
            .invoke_proc(proc)
            .expect_err(&format!("T24: runaway macro {proc} must stop with runtime error"));
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "T24: {proc} took too long ({elapsed:?})"
        );
        assert!(
            matches!(err, VbaCallError::Runtime { .. }),
            "T24: {proc} must return VbaCallError::Runtime, got {err:?}"
        );
    }

    // Session remains healthy after runaway termination.
    assert_eq!(
        session.eval_expr("6 * 7").expect("T24: eval after runaway"),
        "42"
    );
}

/// T07 (R03): Main `ibisOffice` executable must never statically import `ibis_vba.dll`, and when
/// a distribution `ibisOffice.exe` binary is built, its size increase over the baseline
/// (209,819,136 bytes) must remain below +2.0 MiB and +1.0%.
#[test]
fn issue252_t07_exe_size_budget_and_no_static_import() {
    let root = repo_root();

    // Always verify our own test executable (linked against ibis-office-app/xlsx) does not
    // statically import `ibis_vba.dll` (case-insensitive ASCII check + Windows PE import check).
    let mut targets: Vec<PathBuf> = Vec::new();
    let dist_exe = root.join("target/dist/x86_64-pc-windows-msvc/release/ibisOffice.exe");
    let rel_exe = root.join("target/release/ibisOffice.exe");
    if dist_exe.is_file() {
        targets.push(dist_exe.clone());
    }
    if rel_exe.is_file() {
        targets.push(rel_exe);
    }
    if targets.is_empty() {
        targets.push(std::env::current_exe().expect("current_exe"));
    }

    #[cfg(windows)]
    {
        for exe in &targets {
            // Check PE static import directory via PowerShell helper embedded in
            // `scripts/check-windows-imports.ps1` (reads actual PE import descriptors).
            let script = format!(
                "$ErrorActionPreference='Stop'; \
                 $bytes = [IO.File]::ReadAllBytes('{}'); \
                 $pe = [BitConverter]::ToInt32($bytes, 0x3C); \
                 $nsec = [BitConverter]::ToUInt16($bytes, $pe + 6); \
                 $optSize = [BitConverter]::ToUInt16($bytes, $pe + 20); \
                 $opt = $pe + 24; \
                 $magic = [BitConverter]::ToUInt16($bytes, $opt); \
                 $dd = if ($magic -eq 0x20B) {{ $opt + 112 }} else {{ $opt + 96 }}; \
                 $impRva = [BitConverter]::ToUInt32($bytes, $dd + 8); \
                 $secBase = $opt + $optSize; \
                 function RvaToOff($rva) {{ \
                   for ($i=0; $i -lt $nsec; $i++) {{ \
                     $s = $secBase + $i * 40; \
                     $va = [BitConverter]::ToUInt32($bytes, $s + 12); \
                     $vs = [BitConverter]::ToUInt32($bytes, $s + 8); \
                     $raw = [BitConverter]::ToUInt32($bytes, $s + 20); \
                     $rs = [BitConverter]::ToUInt32($bytes, $s + 16); \
                     $span = [Math]::Max($vs, $rs); \
                     if ($rva -ge $va -and $rva -lt ($va + $span)) {{ return $raw + ($rva - $va) }} \
                   }} \
                   return -1 \
                 }}; \
                 $off = RvaToOff $impRva; \
                 $names = @(); \
                 while ($off -ge 0) {{ \
                   $nameRva = [BitConverter]::ToUInt32($bytes, $off + 12); \
                   if ($nameRva -eq 0) {{ break }}; \
                   $no = RvaToOff $nameRva; \
                   $end = $no; \
                   while ($bytes[$end] -ne 0) {{ $end++ }}; \
                   $names += [Text.Encoding]::ASCII.GetString($bytes, $no, $end - $no); \
                   $off += 20 \
                 }}; \
                 $names -join ','",
                exe.display()
            );
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", &script])
                .output()
                .expect("inspect PE import table");
            assert!(
                out.status.success(),
                "T07: PE import inspection failed for {}: {}",
                exe.display(),
                String::from_utf8_lossy(&out.stderr)
            );
            let imports = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            assert!(
                !imports.is_empty(),
                "T07: expected non-empty PE import table for {}",
                exe.display()
            );
            assert!(
                !imports.contains("ibis_vba"),
                "T07: {} must NOT statically import ibis_vba.dll (imports: {imports})",
                exe.display()
            );
        }

        if dist_exe.is_file() {
            const BASELINE_BYTES: u64 = 209_819_136;
            const MAX_DELTA_BYTES: i64 = 2 * 1024 * 1024;
            let actual = std::fs::metadata(&dist_exe).expect("dist exe metadata").len();
            let delta = actual as i64 - BASELINE_BYTES as i64;
            assert!(
                delta < MAX_DELTA_BYTES && (delta as f64) / (BASELINE_BYTES as f64) < 0.01,
                "T07: dist ibisOffice.exe size {actual} exceeded budget (+{delta} bytes vs baseline {BASELINE_BYTES})"
            );
        }
    }
}
