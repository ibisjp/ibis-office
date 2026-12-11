// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The COM objects: the thumbnail provider, the preview handler, their class factories, and the DLL's entry points.
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::time::Duration;

use windows::core::{implement, Error, Interface, Ref, Result, BOOL, GUID, HRESULT, IUnknown};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl, IOleWindow, IOleWindow_Impl};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::register::{Kind, PREVIEW_CLSID, THUMBNAIL_CLSID};
use crate::render::{embedded_thumbnail, log, render_first_page, to_bitmap};

/// How many objects are alive (`DllCanUnloadNow`).
static OBJECTS: AtomicU32 = AtomicU32::new(0);

/// The time the thumbnail and the preview may take to be drawn.
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(8);
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(15);

/// What Explorer hands over: the bytes of the file, and the name the stream has when it has one.
#[derive(Default)]
struct Source {
    bytes: Vec<u8>,
    name: Option<String>,
}

fn read_stream(stream: &IStream) -> Result<Source> {
    let mut source = Source::default();
    let mut stat = STATSTG::default();
    if unsafe { stream.Stat(&mut stat, STATFLAG_DEFAULT) }.is_ok() && !stat.pwcsName.is_null() {
        source.name = unsafe { stat.pwcsName.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(stat.pwcsName.0 as *const c_void)) };
    }
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        let result = unsafe { stream.Read(buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32, Some(&mut read)) };
        if result.is_err() {
            return Err(Error::from(result));
        }
        if read == 0 {
            break;
        }
        source.bytes.extend_from_slice(&buffer[..read as usize]);
        // A file that is too large is not drawn (a limit of what Explorer's streams are asked to give).
        if source.bytes.len() > 512 * 1024 * 1024 {
            return Err(Error::from(E_OUTOFMEMORY));
        }
    }
    Ok(source)
}

// ---- The thumbnail provider -------------------------------------------------

#[implement(IThumbnailProvider, IInitializeWithStream)]
struct Thumbnail {
    source: RefCell<Option<Source>>,
}

impl Thumbnail {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self { source: RefCell::new(None) }
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl IInitializeWithStream_Impl for Thumbnail_Impl {
    fn Initialize(&self, pstream: Ref<'_, IStream>, _mode: u32) -> Result<()> {
        let stream = pstream.ok()?;
        *self.source.borrow_mut() = Some(read_stream(stream)?);
        Ok(())
    }
}

impl IThumbnailProvider_Impl for Thumbnail_Impl {
    fn GetThumbnail(&self, cx: u32, phbmp: *mut HBITMAP, pdwalpha: *mut WTS_ALPHATYPE) -> Result<()> {
        let guard = self.source.borrow();
        let source = guard.as_ref().ok_or_else(|| Error::from(E_UNEXPECTED))?;
        // A panic must not reach Explorer.
        // The picture the file carries of its first page, when it is big enough (Office does the same); the page is drawn when there is none.
        let drawn = std::panic::catch_unwind(|| {
            let width = cx.clamp(16, 2048);
            match embedded_thumbnail(&source.bytes, width) {
                Some(picture) => Ok(picture),
                None => render_first_page(&source.bytes, source.name.as_deref(), width, THUMBNAIL_TIMEOUT),
            }
        });
        let image = drawn.map_err(|_| {
            log("thumbnail: panic");
            Error::from(E_FAIL)
        })?;
        let image = image.map_err(|e| {
            log(&format!("thumbnail: {e}"));
            Error::from(E_FAIL)
        })?;
        let bitmap = to_bitmap(&image).map_err(|_| Error::from(E_FAIL))?;
        unsafe {
            *phbmp = bitmap;
            *pdwalpha = WTSAT_ARGB;
        }
        Ok(())
    }
}

// ---- The preview handler ----------------------------------------------------

/// What the preview window draws: the picture (a bitmap), as drawn.
struct Shown {
    bitmap: HBITMAP,
    size: (i32, i32),
}

const PREVIEW_CLASS: windows::core::PCWSTR = windows::core::w!("IbisOfficePreviewWindow");

unsafe extern "system" fn preview_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(hwnd, &mut paint) };
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            unsafe { FillRect(dc, &client, HBRUSH(GetStockObject(WHITE_BRUSH).0)) };
            let shown = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Shown;
            if let Some(shown) = unsafe { shown.as_ref() } {
                let (cw, ch) = (client.right - client.left, client.bottom - client.top);
                // The picture fits the window, whole, and keeps its proportions.
                let scale = (cw as f64 / shown.size.0.max(1) as f64).min(ch as f64 / shown.size.1.max(1) as f64);
                let (w, h) = ((shown.size.0 as f64 * scale) as i32, (shown.size.1 as f64 * scale) as i32);
                let memory = unsafe { CreateCompatibleDC(Some(dc)) };
                let old = unsafe { SelectObject(memory, HGDIOBJ(shown.bitmap.0)) };
                unsafe {
                    SetStretchBltMode(dc, HALFTONE);
                    let _ = StretchBlt(dc, (cw - w) / 2, 0, w, h, Some(memory), 0, 0, shown.size.0, shown.size.1, SRCCOPY);
                    SelectObject(memory, old);
                    let _ = DeleteDC(memory);
                }
            }
            let _ = unsafe { EndPaint(hwnd, &paint) };
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DESTROY => {
            let shown = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Shown;
            if !shown.is_null() {
                let shown = unsafe { Box::from_raw(shown) };
                let _ = unsafe { DeleteObject(HGDIOBJ(shown.bitmap.0)) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn register_preview_class() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let instance = HINSTANCE(crate::render::MODULE.load(Ordering::Relaxed) as *mut c_void);
        let class = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(preview_proc), hInstance: instance, lpszClassName: PREVIEW_CLASS, ..Default::default() };
        unsafe { RegisterClassExW(&class) };
    });
}

#[derive(Default)]
struct PreviewState {
    source: Option<Source>,
    parent: HWND,
    rect: RECT,
    window: HWND,
    site: Option<IUnknown>,
}

#[implement(IPreviewHandler, IInitializeWithStream, IObjectWithSite, IOleWindow, IPreviewHandlerVisuals)]
struct Preview {
    state: RefCell<PreviewState>,
}

impl Preview {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self { state: RefCell::new(PreviewState::default()) }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn move_window(state: &PreviewState) {
    if !state.window.0.is_null() {
        let r = state.rect;
        let _ = unsafe { MoveWindow(state.window, r.left, r.top, r.right - r.left, r.bottom - r.top, true) };
    }
}

impl IInitializeWithStream_Impl for Preview_Impl {
    fn Initialize(&self, pstream: Ref<'_, IStream>, _mode: u32) -> Result<()> {
        let stream = pstream.ok()?;
        let source = read_stream(stream).inspect_err(|e| log(&format!("preview: initialize: {e}")))?;
        self.state.borrow_mut().source = Some(source);
        Ok(())
    }
}

impl IObjectWithSite_Impl for Preview_Impl {
    fn SetSite(&self, punksite: Ref<'_, IUnknown>) -> Result<()> {
        self.state.borrow_mut().site = punksite.as_ref().cloned();
        Ok(())
    }
    fn GetSite(&self, riid: *const GUID, ppvsite: *mut *mut c_void) -> Result<()> {
        match self.state.borrow().site.as_ref() {
            Some(site) => unsafe { site.query(riid, ppvsite).ok() },
            None => Err(Error::from(E_FAIL)),
        }
    }
}

impl IOleWindow_Impl for Preview_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.state.borrow().window)
    }
    fn ContextSensitiveHelp(&self, _enter: BOOL) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
}

impl IPreviewHandlerVisuals_Impl for Preview_Impl {
    fn SetBackgroundColor(&self, _color: COLORREF) -> Result<()> {
        Ok(())
    }
    fn SetFont(&self, _font: *const LOGFONTW) -> Result<()> {
        Ok(())
    }
    fn SetTextColor(&self, _color: COLORREF) -> Result<()> {
        Ok(())
    }
}

impl IPreviewHandler_Impl for Preview_Impl {
    fn SetWindow(&self, hwnd: HWND, prc: *const RECT) -> Result<()> {
        let mut state = self.state.borrow_mut();
        state.parent = hwnd;
        if let Some(rect) = unsafe { prc.as_ref() } {
            state.rect = *rect;
        }
        if !state.window.0.is_null() {
            let _ = unsafe { SetParent(state.window, Some(hwnd)) };
            move_window(&state);
        }
        Ok(())
    }

    fn SetRect(&self, prc: *const RECT) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if let Some(rect) = unsafe { prc.as_ref() } {
            state.rect = *rect;
        }
        move_window(&state);
        if !state.window.0.is_null() {
            let _ = unsafe { RedrawWindow(Some(state.window), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
        }
        Ok(())
    }

    fn DoPreview(&self) -> Result<()> {
        let mut state = self.state.borrow_mut();
        let source = state.source.take().ok_or_else(|| Error::from(E_UNEXPECTED))?;
        // The area Explorer gave (SetWindow, SetRect); the parent's whole client area when it gave none yet.
        if state.rect.right - state.rect.left <= 0 || state.rect.bottom - state.rect.top <= 0 {
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(state.parent, &mut client) };
            state.rect = client;
        }
        let width = ((state.rect.right - state.rect.left).max(200) as u32).min(2400);
        let drawn = std::panic::catch_unwind(|| render_first_page(&source.bytes, source.name.as_deref(), width, PREVIEW_TIMEOUT));
        let image = drawn.map_err(|_| {
            log("preview: panic");
            Error::from(E_FAIL)
        })?;
        let image = image.map_err(|e| {
            log(&format!("preview: {e}"));
            Error::from(E_FAIL)
        })?;
        let bitmap = to_bitmap(&image).map_err(|_| Error::from(E_FAIL))?;
        register_preview_class();
        let instance = HINSTANCE(crate::render::MODULE.load(Ordering::Relaxed) as *mut c_void);
        let r = state.rect;
        let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), PREVIEW_CLASS, windows::core::w!(""), WS_CHILD | WS_VISIBLE, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(state.parent), None, Some(instance), None) }?;
        let shown = Box::new(Shown { bitmap, size: (image.width() as i32, image.height() as i32) });
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(shown) as isize) };
        let _ = unsafe { RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
        state.window = window;
        Ok(())
    }

    fn Unload(&self) -> Result<()> {
        let mut state = self.state.borrow_mut();
        if !state.window.0.is_null() {
            let _ = unsafe { DestroyWindow(state.window) };
            state.window = HWND::default();
        }
        state.source = None;
        Ok(())
    }

    fn SetFocus(&self) -> Result<()> {
        let state = self.state.borrow();
        if !state.window.0.is_null() {
            let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(state.window)) };
        }
        Ok(())
    }

    fn QueryFocus(&self) -> Result<HWND> {
        Ok(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() })
    }

    fn TranslateAccelerator(&self, _msg: *const MSG) -> Result<()> {
        Err(Error::from(S_FALSE))
    }
}

// ---- The class factories and the entry points --------------------------------

#[implement(IClassFactory)]
struct Factory(Kind);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<'_, IUnknown>, riid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if outer.is_some() {
            return Err(Error::from(CLASS_E_NOAGGREGATION));
        }
        let unknown: IUnknown = match self.0 {
            Kind::Thumbnail => Thumbnail::new().into(),
            Kind::Preview => Preview::new().into(),
        };
        unsafe { unknown.query(riid, object).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            OBJECTS.fetch_add(1, Ordering::SeqCst);
        } else {
            OBJECTS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

fn clsid(text: &str) -> GUID {
    GUID::try_from(text.trim_matches(|c| c == '{' || c == '}')).unwrap_or_default()
}

/// The loader tells where the DLL is (the exe is looked for next to it).
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(instance: HINSTANCE, _reason: u32, _reserved: *mut c_void) -> BOOL {
    static SET: AtomicIsize = AtomicIsize::new(0);
    if SET.swap(instance.0 as isize, Ordering::Relaxed) == 0 {
        crate::render::MODULE.store(instance.0 as isize, Ordering::Relaxed);
    }
    BOOL(1)
}

/// # Safety
/// The pointers are the caller's (COM).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    // A panic must not cross into the host (it would end Explorer's process).
    std::panic::catch_unwind(|| {
        let wanted = unsafe { *rclsid };
        let kind = if wanted == clsid(THUMBNAIL_CLSID) {
            Kind::Thumbnail
        } else if wanted == clsid(PREVIEW_CLSID) {
            Kind::Preview
        } else {
            return CLASS_E_CLASSNOTAVAILABLE;
        };
        let factory: IClassFactory = Factory(kind).into();
        unsafe { factory.query(riid, ppv) }
    })
    .unwrap_or(E_FAIL)
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
}

/// `regsvr32 /n /i` style: every extension the exe draws, both handlers, in HKCU.
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    let (Some(dll), Some(exe)) = (crate::render::dll_path(), crate::render::exe_path()) else { return E_FAIL };
    let exts: Vec<&str> = ibis_formats::document_types::drawn_extensions();
    match crate::register::register(&dll, &exe, &exts, &[Kind::Thumbnail, Kind::Preview]) {
        Ok(()) => S_OK,
        Err(_) => E_FAIL,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    let exts: Vec<&str> = ibis_formats::document_types::drawn_extensions();
    crate::register::unregister(&exts, &[Kind::Thumbnail, Kind::Preview]);
    crate::register::unregister_classes();
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_ids_parse() {
        assert_ne!(clsid(THUMBNAIL_CLSID), GUID::zeroed());
        assert_ne!(clsid(PREVIEW_CLSID), GUID::zeroed());
        assert_ne!(clsid(THUMBNAIL_CLSID), clsid(PREVIEW_CLSID));
    }
}
