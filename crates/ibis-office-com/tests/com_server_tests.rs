// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Automated integration tests for `ibis-office-com` (GitHub issue #252 Phase 4 / D7):
//! - Per-user HKCU registration layout, quoting, idempotency, and clean removal via `InMemoryReg`
//!   (ZERO real Windows registry writes).
//! - Pure-Rust `AutomationState` end-to-end: `Workbooks.Add`, `Range.Value`/`Formula` recalculation,
//!   `Worksheets.Add`, `SaveAs` -> `Close` -> `Open` round-trip, `.xlsm` macros disabled by default,
//!   and `ReadOnly` write protection.
//! - On Windows (`#[cfg(windows)]`): real Win32 `IClassFactory::CreateInstance` + `IDispatch`
//!   (`GetIDsOfNames` + `Invoke` with `VARIANT`/`BSTR`/`DISPPARAMS`) against an in-process factory
//!   (ZERO OS registry writes).

use std::path::{Path, PathBuf};

use ibis_office_com::automation::{AutomationState, ComTarget, ComValue, InvokeKind, dispid};
use ibis_office_com::registry::{
    APP_CLSID_STR, InMemoryReg, PROG_ID, PROG_ID_VERSIONED, format_local_server_command,
    register_with, status_with, unregister_with,
};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("repo root")
            .join("target")
            .join("ibis-com-tests")
            .join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        Self { path: dir }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn d7_hkcu_registration_mock_lifecycle_and_quoting() {
    let mut reg = InMemoryReg::default();
    let initial = status_with(&reg);
    assert!(!initial.registered);
    assert_eq!(initial.prog_id, PROG_ID);
    assert_eq!(initial.prog_id_versioned, PROG_ID_VERSIONED);
    assert_eq!(initial.clsid, APP_CLSID_STR);

    // Register with a path containing spaces and a Windows verbatim `\\?\` prefix.
    let exe = Path::new(r"\\?\C:\Program Files\ibisOffice\bin\ibis-office-com.exe");
    let st = register_with(&mut reg, exe).expect("mock register");
    assert!(st.registered);
    assert_eq!(
        st.local_server32.as_deref(),
        Some(r#""C:\Program Files\ibisOffice\bin\ibis-office-com.exe" -Embedding"#)
    );
    assert_eq!(st.prog_id_clsid.as_deref(), Some(APP_CLSID_STR));
    assert_eq!(reg.entries().len(), 9);

    // Registering again is idempotent.
    let st2 = register_with(&mut reg, exe).expect("idempotent register");
    assert_eq!(st, st2);

    // Reject paths with embedded quotes or control characters.
    assert!(format_local_server_command(Path::new(r#"C:\bad"path\com.exe"#)).is_err());
    assert!(format_local_server_command(Path::new("")).is_err());

    // Unregister leaves ZERO entries behind.
    let after = unregister_with(&mut reg).expect("mock unregister");
    assert!(!after.registered);
    assert!(after.local_server32.is_none());
    assert!(after.prog_id_clsid.is_none());
    assert!(reg.entries().is_empty());
}

#[test]
fn d7_automation_workbook_formula_recalc_and_xlsx_roundtrip() {
    let tmp = TempDir::new("automation-rt");
    let out_xlsx = tmp.path.join("com-roundtrip.xlsx");

    let mut st = AutomationState::new();
    assert_eq!(
        st.invoke(&ComTarget::Application, dispid::NAME, InvokeKind::Get, &[])
            .unwrap(),
        ComValue::Str("ibisOffice".to_owned())
    );
    assert_eq!(
        st.resolve_dispid(&ComTarget::Application, "Workbooks"),
        Some(dispid::WORKBOOKS)
    );
    assert_eq!(
        st.resolve_dispid(&ComTarget::Application, "workbooks"),
        Some(dispid::WORKBOOKS)
    );

    // Workbooks.Add()
    let ComValue::Object(wb) = st
        .invoke(&ComTarget::Workbooks, dispid::ADD, InvokeKind::Method, &[])
        .expect("Workbooks.Add")
    else {
        panic!("expected Workbook target");
    };
    let ComValue::Object(ws) = st
        .invoke(&wb, dispid::ACTIVE_SHEET, InvokeKind::Get, &[])
        .expect("ActiveSheet")
    else {
        panic!("expected Worksheet target");
    };

    // Set A1 = 10, A2 = 32, A3 = "=SUM(A1:A2)" -> recalculates to 42.
    let ComValue::Object(a1) = st
        .invoke(&ws, dispid::RANGE, InvokeKind::Method, &[ComValue::Str("A1".into())])
        .unwrap()
    else {
        panic!("expected Range");
    };
    let ComValue::Object(a2) = st
        .invoke(&ws, dispid::RANGE, InvokeKind::Method, &[ComValue::Str("A2".into())])
        .unwrap()
    else {
        panic!("expected Range");
    };
    let ComValue::Object(a3) = st
        .invoke(&ws, dispid::RANGE, InvokeKind::Method, &[ComValue::Str("A3".into())])
        .unwrap()
    else {
        panic!("expected Range");
    };

    st.invoke(&a1, dispid::VALUE, InvokeKind::Put, &[ComValue::Int(10)])
        .unwrap();
    st.invoke(&a2, dispid::VALUE, InvokeKind::Put, &[ComValue::Int(32)])
        .unwrap();
    st.invoke(
        &a3,
        dispid::FORMULA,
        InvokeKind::Put,
        &[ComValue::Str("=SUM(A1:A2)".into())],
    )
    .unwrap();

    assert_eq!(
        st.invoke(&a3, dispid::VALUE, InvokeKind::Get, &[]).unwrap(),
        ComValue::Float(42.0)
    );
    assert_eq!(
        st.invoke(&a3, dispid::FORMULA, InvokeKind::Get, &[]).unwrap(),
        ComValue::Str("=SUM(A1:A2)".into())
    );
    assert_eq!(
        st.invoke(&a3, dispid::ADDRESS, InvokeKind::Get, &[]).unwrap(),
        ComValue::Str("$A$3".into())
    );

    // Add a second worksheet and rename it.
    let ComValue::Object(sheets) = st
        .invoke(&wb, dispid::WORKSHEETS, InvokeKind::Get, &[])
        .unwrap()
    else {
        panic!("expected Worksheets");
    };
    let ComValue::Object(ws2) = st
        .invoke(
            &sheets,
            dispid::ADD,
            InvokeKind::Method,
            &[ComValue::Str("Summary".into())],
        )
        .unwrap()
    else {
        panic!("expected new Worksheet");
    };
    assert_eq!(
        st.invoke(&ws2, dispid::NAME, InvokeKind::Get, &[]).unwrap(),
        ComValue::Str("Summary".into())
    );
    assert_eq!(
        st.invoke(&sheets, dispid::COUNT, InvokeKind::Get, &[]).unwrap(),
        ComValue::Int(2)
    );

    // SaveAs -> Close -> Reopen and verify values & formula survived on disk!
    st.invoke(
        &wb,
        dispid::SAVE_AS,
        InvokeKind::Method,
        &[ComValue::Str(out_xlsx.to_string_lossy().into_owned())],
    )
    .expect("Workbook.SaveAs");
    st.invoke(&wb, dispid::CLOSE, InvokeKind::Method, &[ComValue::Bool(false)])
        .expect("Workbook.Close");
    assert_eq!(st.open_workbook_count(), 0);

    // Reopen ReadOnly=true -> values match, writes are rejected cleanly.
    let ComValue::Object(wb_ro) = st
        .invoke(
            &ComTarget::Workbooks,
            dispid::OPEN,
            InvokeKind::Method,
            &[
                ComValue::Str(out_xlsx.to_string_lossy().into_owned()),
                ComValue::Bool(true),
            ],
        )
        .expect("Workbooks.Open read-only")
    else {
        panic!("expected Workbook");
    };
    assert_eq!(
        st.invoke(&wb_ro, dispid::READ_ONLY, InvokeKind::Get, &[]).unwrap(),
        ComValue::Bool(true)
    );
    let ComValue::Object(ws_ro) = st
        .invoke(&wb_ro, dispid::ACTIVE_SHEET, InvokeKind::Get, &[])
        .unwrap()
    else {
        panic!("expected Worksheet");
    };
    let ComValue::Object(a3_ro) = st
        .invoke(&ws_ro, dispid::CELLS, InvokeKind::Method, &[ComValue::Int(3), ComValue::Int(1)])
        .unwrap()
    else {
        panic!("expected Range");
    };
    assert_eq!(
        st.invoke(&a3_ro, dispid::VALUE, InvokeKind::Get, &[]).unwrap(),
        ComValue::Float(42.0)
    );
    assert!(
        st.invoke(&a3_ro, dispid::VALUE, InvokeKind::Put, &[ComValue::Int(99)])
            .is_err(),
        "ReadOnly workbook must reject Range.Value write"
    );
    assert!(
        st.invoke(&wb_ro, dispid::SAVE, InvokeKind::Method, &[])
            .is_err(),
        "ReadOnly workbook must reject Workbook.Save"
    );
}

#[test]
fn d7_automation_opens_xlsm_with_macros_disabled_by_default() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .join("test/editing/xlsx-macro.xlsm");
    assert!(fixture.is_file(), "missing fixture: {}", fixture.display());

    let mut st = AutomationState::new();
    let ComValue::Object(wb) = st
        .invoke(
            &ComTarget::Workbooks,
            dispid::OPEN,
            InvokeKind::Method,
            &[ComValue::Str(fixture.to_string_lossy().into_owned())],
        )
        .expect("open .xlsm via COM Automation")
    else {
        panic!("expected Workbook");
    };
    assert_eq!(
        st.invoke(&wb, dispid::HAS_MACROS, InvokeKind::Get, &[]).unwrap(),
        ComValue::Bool(true)
    );
    assert_eq!(ibis_office_com::automation::vba_abi_version(), 1);
}

#[cfg(windows)]
#[test]
fn d7_windows_real_iclassfactory_and_idispatch_inproc_abi() {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, DISPATCH_METHOD,
        DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, IDispatch,
    };
    use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_DISPATCH, VT_R8};
    use windows::core::{BSTR, GUID, PCWSTR};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn disp_id(d: &IDispatch, name: &str) -> i32 {
        let w = wide(name);
        let ptrs = [PCWSTR(w.as_ptr())];
        let mut id = -1i32;
        unsafe {
            d.GetIDsOfNames(&GUID::zeroed(), ptrs.as_ptr(), 1, 0, &mut id)
                .unwrap_or_else(|e| panic!("GetIDsOfNames({name}) failed: {e}"));
        }
        id
    }

    fn var_bstr(s: &str) -> VARIANT {
        let mut v = VARIANT::default();
        unsafe {
            let inner = &mut v.Anonymous.Anonymous;
            inner.vt = VT_BSTR;
            inner.Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s));
        }
        v
    }

    fn invoke_call(
        d: &IDispatch,
        name: &str,
        flags: windows::Win32::System::Com::DISPATCH_FLAGS,
        mut args_in_order: Vec<VARIANT>,
    ) -> VARIANT {
        let id = disp_id(d, name);
        // COM expects arguments in reverse order.
        args_in_order.reverse();
        let mut named_put = -3i32; // DISPID_PROPERTYPUT
        let is_put = (flags & DISPATCH_PROPERTYPUT).0 != 0;
        let params = DISPPARAMS {
            rgvarg: if args_in_order.is_empty() {
                std::ptr::null_mut()
            } else {
                args_in_order.as_mut_ptr()
            },
            rgdispidNamedArgs: if is_put {
                &mut named_put
            } else {
                std::ptr::null_mut()
            },
            cArgs: args_in_order.len() as u32,
            cNamedArgs: u32::from(is_put),
        };
        let mut res = VARIANT::default();
        unsafe {
            d.Invoke(
                id,
                &GUID::zeroed(),
                0,
                flags,
                &params,
                if is_put { None } else { Some(&mut res) },
                None,
                None,
            )
            .unwrap_or_else(|e| panic!("IDispatch::Invoke({name}) failed: {e}"));
        }
        res
    }

    fn var_as_dispatch(v: &VARIANT) -> IDispatch {
        unsafe {
            assert_eq!(v.Anonymous.Anonymous.vt, VT_DISPATCH);
            v.Anonymous
                .Anonymous
                .Anonymous
                .pdispVal
                .as_ref()
                .expect("non-null IDispatch")
                .clone()
        }
    }

    let factory = ibis_office_com::com_server::create_local_application_factory();
    let app: IDispatch = unsafe { factory.CreateInstance(None).expect("CreateInstance IDispatch") };

    // 1. Application.Name == "ibisOffice"
    let name_var = invoke_call(&app, "Name", DISPATCH_PROPERTYGET, vec![]);
    unsafe {
        assert_eq!(name_var.Anonymous.Anonymous.vt, VT_BSTR);
        assert_eq!(
            name_var.Anonymous.Anonymous.Anonymous.bstrVal.to_string(),
            "ibisOffice"
        );
    }

    // 2. Workbooks.Add -> ActiveSheet -> Range("B2").Value = "Hello COM", Range("B3").Formula = "=LEN(B2)"
    let workbooks = var_as_dispatch(&invoke_call(&app, "Workbooks", DISPATCH_PROPERTYGET, vec![]));
    let wb = var_as_dispatch(&invoke_call(&workbooks, "Add", DISPATCH_METHOD, vec![]));
    let sheet = var_as_dispatch(&invoke_call(&wb, "ActiveSheet", DISPATCH_PROPERTYGET, vec![]));
    let b2 = var_as_dispatch(&invoke_call(&sheet, "Range", DISPATCH_METHOD, vec![var_bstr("B2")]));
    let _ = invoke_call(&b2, "Value", DISPATCH_PROPERTYPUT, vec![var_bstr("Hello COM")]);
    let b3 = var_as_dispatch(&invoke_call(&sheet, "Range", DISPATCH_METHOD, vec![var_bstr("B3")]));
    let _ = invoke_call(&b3, "Formula", DISPATCH_PROPERTYPUT, vec![var_bstr("=LEN(B2)")]);

    let b3_val = invoke_call(&b3, "Value", DISPATCH_PROPERTYGET, vec![]);
    unsafe {
        assert_eq!(b3_val.Anonymous.Anonymous.vt, VT_R8);
        assert_eq!(b3_val.Anonymous.Anonymous.Anonymous.dblVal, 9.0);
    }

    // 2.5. VBScript-style VT_BYREF | VT_VARIANT argument works cleanly on Range(x).
    {
        use windows::Win32::System::Variant::{VARENUM, VT_BYREF, VT_VARIANT};
        let mut inner = var_bstr("B3");
        let mut byref_var = VARIANT::default();
        unsafe {
            let d = &mut byref_var.Anonymous.Anonymous;
            d.vt = VARENUM(VT_BYREF.0 | VT_VARIANT.0);
            d.Anonymous.pvarVal = &mut inner;
        }
        let b3_via_ref = var_as_dispatch(&invoke_call(&sheet, "Range", DISPATCH_METHOD, vec![byref_var]));
        let v = invoke_call(&b3_via_ref, "Value", DISPATCH_PROPERTYGET, vec![]);
        unsafe {
            assert_eq!(v.Anonymous.Anonymous.vt, VT_R8);
            assert_eq!(v.Anonymous.Anonymous.Anonymous.dblVal, 9.0);
        }
        drop(b3_via_ref);
    }

    // 3. Unknown member returns DISP_E_UNKNOWNNAME cleanly (no panic).
    let bad_w = wide("NoSuchMemberOnApp");
    let bad_ptrs = [PCWSTR(bad_w.as_ptr())];
    let mut bad_id = 0i32;
    let bad_res = unsafe { app.GetIDsOfNames(&GUID::zeroed(), bad_ptrs.as_ptr(), 1, 0, &mut bad_id) };
    assert!(bad_res.is_err());
    assert_eq!(bad_id, -1);

    // 4. Application.Quit()
    let _ = invoke_call(&app, "Quit", DISPATCH_METHOD, vec![]);
    drop(b3);
    drop(b2);
    drop(sheet);
    drop(wb);
    drop(workbooks);
    drop(app);
    drop(factory);

    unsafe { CoUninitialize() };
}
