// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Windows out-of-process COM Automation server (`IClassFactory` + `IDispatch` +
//! `CoRegisterClassObject` + `RegisterActiveObject`) for `ibisOffice.Application`
//! (GitHub issue #252 D7).
//!
//! Every COM entry point wraps execution in `std::panic::catch_unwind` so no Rust panic can
//! unwind across the COM ABI boundary.

#![cfg(windows)]

use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, DISP_E_EXCEPTION, DISP_E_MEMBERNOTFOUND, DISP_E_UNKNOWNNAME,
    E_FAIL, E_NOTIMPL, E_POINTER, VARIANT_BOOL,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoInitializeEx, CoRegisterClassObject,
    CoRevokeClassObject, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
    DISPATCH_PROPERTYPUT, DISPATCH_PROPERTYPUTREF, DISPPARAMS, EXCEPINFO, IClassFactory,
    IClassFactory_Impl, IDispatch, IDispatch_Impl, ITypeInfo, REGCLS_MULTIPLEUSE,
};
use windows::Win32::System::Ole::{ACTIVEOBJECT_WEAK, RegisterActiveObject, RevokeActiveObject};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_BOOL, VT_BSTR, VT_BYREF, VT_DISPATCH, VT_EMPTY, VT_I2, VT_I4, VT_I8,
    VT_INT, VT_NULL, VT_R4, VT_R8, VT_UI2, VT_UI4, VT_VARIANT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostQuitMessage, TranslateMessage,
};
use windows::core::{BOOL, BSTR, Error, GUID, IUnknown, Interface, PCWSTR, Ref, Result, implement};

use crate::automation::{AutomationState, ComTarget, ComValue, InvokeKind};
use crate::registry::APP_CLSID_STR;

/// Parse `APP_CLSID_STR` into a Win32 [`GUID`].
pub fn app_clsid() -> GUID {
    GUID::try_from(APP_CLSID_STR.trim_matches(|c| c == '{' || c == '}')).unwrap_or_default()
}

struct ServerContext {
    state: Mutex<AutomationState>,
    post_quit_on_exit: AtomicBool,
    live_objects: AtomicU32,
}

impl ServerContext {
    fn new(post_quit_on_exit: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(AutomationState::new()),
            post_quit_on_exit: AtomicBool::new(post_quit_on_exit),
            live_objects: AtomicU32::new(0),
        })
    }

    fn maybe_post_quit(&self, quit_requested: bool) {
        if quit_requested && self.post_quit_on_exit.load(Ordering::SeqCst) {
            unsafe { PostQuitMessage(0) };
        }
    }
}

/// Real Win32 `IDispatch` COM object wrapping one [`ComTarget`] inside a shared [`ServerContext`].
#[implement(IDispatch)]
struct DispatchNode {
    ctx: Arc<ServerContext>,
    target: ComTarget,
}

impl DispatchNode {
    fn into_dispatch(ctx: Arc<ServerContext>, target: ComTarget) -> IDispatch {
        ctx.live_objects.fetch_add(1, Ordering::SeqCst);
        DispatchNode { ctx, target }.into()
    }
}

impl Drop for DispatchNode {
    fn drop(&mut self) {
        let prev = self.ctx.live_objects.fetch_sub(1, Ordering::SeqCst);
        if prev <= 1 && self.ctx.post_quit_on_exit.load(Ordering::SeqCst) {
            let quit = self
                .ctx
                .state
                .lock()
                .map(|st| st.quit_requested())
                .unwrap_or(false);
            if quit {
                unsafe { PostQuitMessage(0) };
            }
        }
    }
}

impl IDispatch_Impl for DispatchNode_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _itinfo: u32, _lcid: u32) -> Result<ITypeInfo> {
        Err(Error::from(E_NOTIMPL))
    }

    fn GetIDsOfNames(
        &self,
        _riid: *const GUID,
        rgsznames: *const PCWSTR,
        cnames: u32,
        _lcid: u32,
        rgdispid: *mut i32,
    ) -> Result<()> {
        if rgsznames.is_null() || rgdispid.is_null() {
            return Err(Error::from(E_POINTER));
        }
        std::panic::catch_unwind(AssertUnwindSafe(|| {
            let count = (cnames as usize).min(64);
            let names = unsafe { std::slice::from_raw_parts(rgsznames, count) };
            let out = unsafe { std::slice::from_raw_parts_mut(rgdispid, count) };
            let guard = self.ctx.state.lock().map_err(|_| Error::from(E_FAIL))?;
            let mut unknown = false;
            for (i, wname) in names.iter().enumerate() {
                let name = unsafe { wname.to_string() }.unwrap_or_default();
                if i == 0 {
                    if let Some(id) = guard.resolve_dispid(&self.target, &name) {
                        out[i] = id;
                    } else {
                        out[i] = -1;
                        unknown = true;
                    }
                } else {
                    out[i] = -1;
                    unknown = true;
                }
            }
            if unknown {
                Err(Error::from(DISP_E_UNKNOWNNAME))
            } else {
                Ok(())
            }
        }))
        .unwrap_or_else(|_| Err(Error::from(E_FAIL)))
    }

    fn Invoke(
        &self,
        dispidmember: i32,
        _riid: *const GUID,
        _lcid: u32,
        wflags: DISPATCH_FLAGS,
        pdispparams: *const DISPPARAMS,
        pvarresult: *mut VARIANT,
        pexcepinfo: *mut EXCEPINFO,
        _puargerr: *mut u32,
    ) -> Result<()> {
        std::panic::catch_unwind(AssertUnwindSafe(|| {
            let kind = if (wflags & (DISPATCH_PROPERTYPUT | DISPATCH_PROPERTYPUTREF)).0 != 0 {
                InvokeKind::Put
            } else if (wflags & DISPATCH_METHOD).0 != 0 && (wflags & DISPATCH_PROPERTYGET).0 == 0 {
                InvokeKind::Method
            } else {
                InvokeKind::Get
            };

            let mut args: Vec<ComValue> = Vec::new();
            if !pdispparams.is_null() {
                let params = unsafe { &*pdispparams };
                let n = (params.cArgs as usize).min(32);
                if n > 0 && !params.rgvarg.is_null() {
                    let raw_slice = unsafe { std::slice::from_raw_parts(params.rgvarg, n) };
                    // COM passes DISPPARAMS::rgvarg in reverse (right-to-left) order.
                    for v in raw_slice.iter().rev() {
                        args.push(variant_to_com_value(v));
                    }
                }
            }

            let mut guard = self.ctx.state.lock().map_err(|_| Error::from(E_FAIL))?;
            match guard.invoke(&self.target, dispidmember, kind, &args) {
                Ok(result) => {
                    let quit = guard.quit_requested();
                    drop(guard);
                    if !pvarresult.is_null() {
                        let out_var = com_value_to_variant(&self.ctx, result);
                        unsafe { pvarresult.write(out_var) };
                    }
                    self.ctx.maybe_post_quit(quit);
                    Ok(())
                }
                Err(msg) => {
                    drop(guard);
                    if !pexcepinfo.is_null() {
                        let info = EXCEPINFO {
                            wCode: 1004,
                            bstrSource: std::mem::ManuallyDrop::new(BSTR::from(
                                "ibisOffice.Application",
                            )),
                            bstrDescription: std::mem::ManuallyDrop::new(BSTR::from(msg.as_str())),
                            scode: E_FAIL.0,
                            ..Default::default()
                        };
                        unsafe {
                            pexcepinfo.write(info);
                        }
                        return Err(Error::from(DISP_E_EXCEPTION));
                    }
                    if msg.contains("unsupported DISPID") {
                        Err(Error::from(DISP_E_MEMBERNOTFOUND))
                    } else {
                        Err(Error::from(E_FAIL))
                    }
                }
            }
        }))
        .unwrap_or_else(|_| Err(Error::from(E_FAIL)))
    }
}

/// Real Win32 `IClassFactory` creating `ibisOffice.Application` `IDispatch` instances.
#[implement(IClassFactory)]
struct AppFactory {
    ctx: Arc<ServerContext>,
}

impl IClassFactory_Impl for AppFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        riid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(Error::from(CLASS_E_NOAGGREGATION));
        }
        if riid.is_null() || object.is_null() {
            return Err(Error::from(E_POINTER));
        }
        std::panic::catch_unwind(AssertUnwindSafe(|| {
            let disp = DispatchNode::into_dispatch(Arc::clone(&self.ctx), ComTarget::Application);
            let unk: IUnknown = disp.into();
            unsafe { unk.query(riid, object).ok() }
        }))
        .unwrap_or_else(|_| Err(Error::from(E_FAIL)))
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            self.ctx.live_objects.fetch_add(1, Ordering::SeqCst);
        } else {
            self.ctx.live_objects.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

fn variant_to_com_value(v: &VARIANT) -> ComValue {
    variant_to_com_value_depth(v, 0)
}

fn variant_to_com_value_depth(v: &VARIANT, depth: u8) -> ComValue {
    const MAX_VARIANT_BYREF_DEPTH: u8 = 4;
    if depth >= MAX_VARIANT_BYREF_DEPTH {
        return ComValue::Empty;
    }
    let vt = unsafe { v.Anonymous.Anonymous.vt };
    let is_byref = (vt.0 & VT_BYREF.0) != 0;
    let base_vt = VARENUM(vt.0 & !VT_BYREF.0);
    unsafe {
        if is_byref {
            if base_vt == VT_VARIANT {
                let ptr = v.Anonymous.Anonymous.Anonymous.pvarVal;
                return if ptr.is_null() {
                    ComValue::Empty
                } else {
                    variant_to_com_value_depth(&*ptr, depth + 1)
                };
            }
            if base_vt == VT_BSTR {
                let ptr = v.Anonymous.Anonymous.Anonymous.pbstrVal;
                return if ptr.is_null() {
                    ComValue::Empty
                } else {
                    ComValue::Str((*ptr).to_string())
                };
            }
            if base_vt == VT_BOOL {
                let ptr = v.Anonymous.Anonymous.Anonymous.pboolVal;
                return if ptr.is_null() {
                    ComValue::Empty
                } else {
                    ComValue::Bool((*ptr).as_bool())
                };
            }
            if base_vt == VT_I4 {
                let ptr = v.Anonymous.Anonymous.Anonymous.plVal;
                return if ptr.is_null() {
                    ComValue::Empty
                } else {
                    ComValue::Int(i64::from(*ptr))
                };
            }
            if base_vt == VT_R8 {
                let ptr = v.Anonymous.Anonymous.Anonymous.pdblVal;
                return if ptr.is_null() {
                    ComValue::Empty
                } else {
                    ComValue::Float(*ptr)
                };
            }
            return ComValue::Empty;
        }
        if base_vt == VT_EMPTY || base_vt == VT_NULL {
            ComValue::Empty
        } else if base_vt == VT_BOOL {
            ComValue::Bool(v.Anonymous.Anonymous.Anonymous.boolVal.as_bool())
        } else if base_vt == VT_I2 {
            ComValue::Int(i64::from(v.Anonymous.Anonymous.Anonymous.iVal))
        } else if base_vt == VT_I4 {
            ComValue::Int(i64::from(v.Anonymous.Anonymous.Anonymous.lVal))
        } else if base_vt == VT_I8 {
            ComValue::Int(v.Anonymous.Anonymous.Anonymous.llVal)
        } else if base_vt == VT_INT {
            ComValue::Int(i64::from(v.Anonymous.Anonymous.Anonymous.intVal))
        } else if base_vt == VT_UI2 {
            ComValue::Int(i64::from(v.Anonymous.Anonymous.Anonymous.uiVal))
        } else if base_vt == VT_UI4 {
            ComValue::Int(i64::from(v.Anonymous.Anonymous.Anonymous.ulVal))
        } else if base_vt == VT_R4 {
            ComValue::Float(f64::from(v.Anonymous.Anonymous.Anonymous.fltVal))
        } else if base_vt == VT_R8 {
            ComValue::Float(v.Anonymous.Anonymous.Anonymous.dblVal)
        } else if base_vt == VT_BSTR {
            ComValue::Str(v.Anonymous.Anonymous.Anonymous.bstrVal.to_string())
        } else {
            ComValue::Empty
        }
    }
}

fn com_value_to_variant(ctx: &Arc<ServerContext>, value: ComValue) -> VARIANT {
    match value {
        ComValue::Empty => VARIANT::default(),
        ComValue::Bool(b) => {
            let mut v = VARIANT::default();
            unsafe {
                let inner = &mut v.Anonymous.Anonymous;
                inner.vt = VT_BOOL;
                inner.Anonymous.boolVal = VARIANT_BOOL::from(b);
            }
            v
        }
        ComValue::Int(n) => {
            let mut v = VARIANT::default();
            unsafe {
                let inner = &mut v.Anonymous.Anonymous;
                if let Ok(i32_val) = i32::try_from(n) {
                    inner.vt = VT_I4;
                    inner.Anonymous.lVal = i32_val;
                } else {
                    inner.vt = VT_I8;
                    inner.Anonymous.llVal = n;
                }
            }
            v
        }
        ComValue::Float(f) => {
            let mut v = VARIANT::default();
            unsafe {
                let inner = &mut v.Anonymous.Anonymous;
                inner.vt = VT_R8;
                inner.Anonymous.dblVal = f;
            }
            v
        }
        ComValue::Str(s) => {
            let mut v = VARIANT::default();
            unsafe {
                let inner = &mut v.Anonymous.Anonymous;
                inner.vt = VT_BSTR;
                inner.Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s.as_str()));
            }
            v
        }
        ComValue::Object(target) => {
            let disp = DispatchNode::into_dispatch(Arc::clone(ctx), target);
            let mut v = VARIANT::default();
            unsafe {
                let inner = &mut v.Anonymous.Anonymous;
                inner.vt = VT_DISPATCH;
                inner.Anonymous.pdispVal = std::mem::ManuallyDrop::new(Some(disp));
            }
            v
        }
    }
}

/// Create an in-process `IClassFactory` + `IDispatch` for `ibisOffice.Application` without
/// touching the Windows registry (used by automated COM ABI tests).
pub fn create_local_application_factory() -> IClassFactory {
    let ctx = ServerContext::new(false);
    AppFactory { ctx }.into()
}

/// Run the out-of-process COM server message loop (`ibis-office-com.exe -Embedding`).
pub fn run_local_com_server() -> std::result::Result<(), String> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| format!("CoInitializeEx failed: {e}"))?;
    }
    let result = (|| -> std::result::Result<(), String> {
        let clsid = app_clsid();
        let ctx = ServerContext::new(true);
        let factory: IClassFactory = AppFactory {
            ctx: Arc::clone(&ctx),
        }
        .into();
        let factory_unk: IUnknown = factory.into();
        let reg_cookie = unsafe {
            CoRegisterClassObject(
                &clsid,
                &factory_unk,
                CLSCTX_LOCAL_SERVER,
                REGCLS_MULTIPLEUSE,
            )
            .map_err(|e| format!("CoRegisterClassObject failed: {e}"))?
        };

        let active_app: IUnknown =
            DispatchNode::into_dispatch(Arc::clone(&ctx), ComTarget::Application).into();
        let mut rot_cookie: u32 = 0;
        let rot_ok = unsafe {
            RegisterActiveObject(&active_app, &clsid, ACTIVEOBJECT_WEAK, &mut rot_cookie).is_ok()
        };

        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if rot_ok {
            let _ = unsafe { RevokeActiveObject(rot_cookie, None) };
        }
        let _ = unsafe { CoRevokeClassObject(reg_cookie) };
        Ok(())
    })();

    unsafe { CoUninitialize() };
    result
}
