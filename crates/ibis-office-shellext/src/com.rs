// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The COM objects: the thumbnail provider, the preview handler, their class factories, and the DLL's entry points.
use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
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
use crate::render::{embedded_thumbnail, log, render_first_page, render_first_page_with_cancel, to_bitmap, CancelToken, RenderError};

/// How many COM objects and server locks are alive (`DllCanUnloadNow`).
static OBJECTS: AtomicU32 = AtomicU32::new(0);
/// How many background preview workers are still executing DLL code (`DllCanUnloadNow`, K0268 D5).
static ACTIVE_WORKERS: AtomicU32 = AtomicU32::new(0);
/// Monotonically increasing generation counter across all preview render requests (K0268 D4).
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Custom STA notification posted by a background preview worker when an RGBA image is ready in `WindowSlot` (K0268 D2).
/// `wparam` carries the request generation; no raw pointer is ever passed through the message queue.
const WM_PREVIEW_READY: u32 = WM_USER + 0x101;
/// Posted to a dedicated preview UI thread to apply `SetWindow`/`SetRect` on the HWND's owning thread (`K0268-WIN-1`).
const WM_PREVIEW_LAYOUT: u32 = WM_USER + 0x102;
/// Posted to a dedicated preview UI thread to call `DestroyWindow` on the HWND's owning thread (`K0268-WIN-1`).
const WM_PREVIEW_CLOSE: u32 = WM_USER + 0x103;

fn current_thread_id() -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    unsafe { GetCurrentThreadId() }
}

/// Keeps `ACTIVE_WORKERS` incremented for the full lifetime of a background preview worker (including unwind/panic).
struct WorkerGuard;

impl WorkerGuard {
    fn acquire() -> Self {
        ACTIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
    }
}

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

/// What the preview window draws: the picture (a bitmap), owned by the STA window.
struct Shown {
    bitmap: HBITMAP,
    size: (i32, i32),
}

impl Drop for Shown {
    fn drop(&mut self) {
        if !self.bitmap.0.is_null() {
            let _ = unsafe { DeleteObject(HGDIOBJ(self.bitmap.0)) };
            self.bitmap = HBITMAP::default();
        }
    }
}

/// Shared synchronization slot between the preview window (`GWLP_USERDATA`), `Preview`, and background workers (K0268 D2/D4).
/// Ownership of completed RGBA images lives here rather than in `PostMessageW`'s `lParam`, so even if `DestroyWindow` discards
/// unread `WM_PREVIEW_READY` messages, neither memory nor GDI `HBITMAP` handles can leak.
struct WindowSlotInner {
    generation: u64,
    alive: bool,
    hwnd: isize,
    dedicated_ui_thread: bool,
    pending: Option<(u64, image::RgbaImage)>,
    pending_layout: Option<(Option<isize>, RECT)>,
}

type WindowSlot = Arc<Mutex<WindowSlotInner>>;

/// Per-HWND state stored in `GWLP_USERDATA` and freed exactly once in `WM_DESTROY`.
struct WindowData {
    slot: WindowSlot,
    shown: Option<Shown>,
    dedicated_ui_thread: bool,
}

const PREVIEW_CLASS: windows::core::PCWSTR = windows::core::w!("IbisOfficePreviewWindow");

unsafe extern "system" fn preview_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A panic must never cross the WNDPROC FFI boundary into Explorer / prevhost.exe (K0268 D8).
    std::panic::catch_unwind(AssertUnwindSafe(|| match message {
        WM_PREVIEW_READY => {
            let data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowData;
            if let Some(data) = unsafe { data_ptr.as_mut() } {
                let expected_gen = wparam.0 as u64;
                let image = {
                    let mut guard = data.slot.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.alive && guard.generation == expected_gen {
                        match guard.pending.take() {
                            Some((g, img)) if g == expected_gen => Some(img),
                            _ => None,
                        }
                    } else {
                        None
                    }
                };
                if let Some(img) = image {
                    match to_bitmap(&img) {
                        Ok(bitmap) => {
                            // Replacing `data.shown` drops the previous `Shown`, calling `DeleteObject` once (no GDI leak).
                            data.shown = Some(Shown { bitmap, size: (img.width() as i32, img.height() as i32) });
                            let _ = unsafe { RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
                        }
                        Err(e) => log(&format!("preview: bitmap: {e}")),
                    }
                }
            }
            LRESULT(0)
        }
        WM_PREVIEW_LAYOUT => {
            let data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowData;
            if let Some(data) = unsafe { data_ptr.as_mut() } {
                let layout = {
                    let mut guard = data.slot.lock().unwrap_or_else(|e| e.into_inner());
                    guard.pending_layout.take()
                };
                if let Some((new_parent, rect)) = layout {
                    if let Some(parent_raw) = new_parent {
                        let _ = unsafe { SetParent(hwnd, Some(HWND(parent_raw as *mut c_void))) };
                    }
                    move_hwnd(hwnd, rect);
                    let _ = unsafe { RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
                }
            }
            LRESULT(0)
        }
        WM_PREVIEW_CLOSE => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(hwnd, &mut paint) };
            let mut client = RECT::default();
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            unsafe { FillRect(dc, &client, HBRUSH(GetStockObject(WHITE_BRUSH).0)) };
            let data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowData;
            if let Some(shown) = unsafe { data_ptr.as_ref() }.and_then(|d| d.shown.as_ref()) {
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
            let data_ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut WindowData;
            if !data_ptr.is_null() {
                let data = unsafe { Box::from_raw(data_ptr) };
                let post_quit = data.dedicated_ui_thread;
                {
                    let mut guard = data.slot.lock().unwrap_or_else(|e| e.into_inner());
                    guard.alive = false;
                    guard.hwnd = 0;
                    guard.pending = None;
                    guard.pending_layout = None;
                }
                // `data` drops here: `data.shown` deletes its `HBITMAP` exactly once.
                drop(data);
                if post_quit {
                    unsafe { PostQuitMessage(0) };
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }))
    .unwrap_or_else(|_| {
        log("preview: wndproc panic");
        LRESULT(0)
    })
}

fn register_preview_class() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let instance = HINSTANCE(crate::render::MODULE.load(Ordering::Relaxed) as *mut c_void);
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(preview_proc),
            hInstance: instance,
            lpszClassName: PREVIEW_CLASS,
            ..Default::default()
        };
        unsafe { RegisterClassExW(&class) };
    });
}

fn create_preview_window(parent: HWND, rect: RECT, slot: WindowSlot, dedicated_ui_thread: bool) -> Result<HWND> {
    register_preview_class();
    let instance = HINSTANCE(crate::render::MODULE.load(Ordering::Relaxed) as *mut c_void);
    let ex_style = if dedicated_ui_thread { WS_EX_NOPARENTNOTIFY } else { WINDOW_EX_STYLE(0) };
    let window = unsafe {
        CreateWindowExW(
            ex_style,
            PREVIEW_CLASS,
            windows::core::w!(""),
            WS_CHILD | WS_VISIBLE,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            Some(parent),
            None,
            Some(instance),
            None,
        )
    }?;
    {
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        guard.hwnd = window.0 as isize;
    }
    let window_data = Box::new(WindowData { slot, shown: None, dedicated_ui_thread });
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(window_data) as isize) };
    let _ = unsafe { RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
    Ok(window)
}

/// Spawn a dedicated Win32 message-pumping UI thread to own `IbisOfficePreviewWindow` when the COM host invokes
/// `IPreviewHandler` from a thread that does not own `parent` (Windows `prevhost.exe` calls COM methods on an
/// idle-parked thread while `parent` lives on `prevhost`'s separate UI thread; `K0268-WIN-1`).
fn spawn_preview_ui_thread(parent: HWND, rect: RECT, slot: WindowSlot) -> Result<(HWND, std::thread::JoinHandle<()>)> {
    let parent_raw = parent.0 as isize;
    let ready: Arc<(Mutex<Option<std::result::Result<isize, i32>>>, Condvar)> = Arc::new((Mutex::new(None), Condvar::new()));
    let ready_tx = Arc::clone(&ready);
    let slot_for_thread = Arc::clone(&slot);
    let worker_guard = WorkerGuard::acquire();
    let handle = std::thread::Builder::new()
        .name("ibis-shellext-ui".into())
        .spawn(move || {
            let _worker_guard = worker_guard;
            let ready_inner = Arc::clone(&ready_tx);
            let _ = std::panic::catch_unwind(AssertUnwindSafe(move || {
                let created = create_preview_window(HWND(parent_raw as *mut c_void), rect, Arc::clone(&slot_for_thread), true);
                let ok_hwnd = match created {
                    Ok(hwnd) => {
                        let still_wanted = {
                            let guard = slot_for_thread.lock().unwrap_or_else(|e| e.into_inner());
                            guard.alive
                        };
                        if !still_wanted {
                            // Caller timed out before window creation finished: tear down immediately so the thread exits.
                            let _ = unsafe { DestroyWindow(hwnd) };
                            None
                        } else {
                            let (lock, cvar) = &*ready_inner;
                            *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(hwnd.0 as isize));
                            cvar.notify_all();
                            Some(hwnd)
                        }
                    }
                    Err(e) => {
                        let (lock, cvar) = &*ready_inner;
                        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err(e.code().0));
                        cvar.notify_all();
                        None
                    }
                };
                if ok_hwnd.is_none() {
                    return;
                }
                let mut msg = MSG::default();
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    let _ = unsafe { TranslateMessage(&msg) };
                    unsafe { DispatchMessageW(&msg) };
                }
            }));
            // Guarantee the waiter never hangs even on unexpected panic.
            let (lock, cvar) = &*ready_tx;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_none() {
                *guard = Some(Err(E_FAIL.0));
                cvar.notify_all();
            }
        })
        .map_err(|_| Error::from(E_FAIL))?;

    let (lock, cvar) = &*ready;
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while guard.is_none() {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            s.alive = false;
            return Err(Error::from(E_FAIL));
        }
        let (next, _) = cvar.wait_timeout(guard, remaining).unwrap_or_else(|e| e.into_inner());
        guard = next;
    }
    match guard.take().unwrap_or(Err(E_FAIL.0)) {
        Ok(raw) => Ok((HWND(raw as *mut c_void), handle)),
        Err(hr) => {
            let _ = handle.join();
            Err(Error::from(HRESULT(hr)))
        }
    }
}

#[cfg(test)]
type PreviewRenderFn = Arc<dyn Fn(&[u8], Option<&str>, u32, Duration, &CancelToken) -> std::result::Result<image::RgbaImage, RenderError> + Send + Sync>;

#[derive(Default)]
struct PreviewState {
    source: Option<Source>,
    active_source: Option<Arc<Source>>,
    rendered_width: u32,
    parent: HWND,
    rect: RECT,
    window: HWND,
    window_slot: Option<WindowSlot>,
    ui_thread: Option<std::thread::JoinHandle<()>>,
    active_cancel: Option<CancelToken>,
    site: Option<IUnknown>,
}

#[implement(IPreviewHandler, IInitializeWithStream, IObjectWithSite, IOleWindow, IPreviewHandlerVisuals)]
struct Preview {
    state: RefCell<PreviewState>,
    #[cfg(test)]
    custom_renderer: Option<PreviewRenderFn>,
    #[cfg(test)]
    timeout: Duration,
}

impl Preview {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self {
            state: RefCell::new(PreviewState::default()),
            #[cfg(test)]
            custom_renderer: None,
            #[cfg(test)]
            timeout: PREVIEW_TIMEOUT,
        }
    }

    #[cfg(test)]
    fn with_renderer(renderer: PreviewRenderFn, timeout: Duration) -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self {
            state: RefCell::new(PreviewState::default()),
            custom_renderer: Some(renderer),
            timeout,
        }
    }

    fn preview_timeout(&self) -> Duration {
        #[cfg(test)]
        {
            self.timeout
        }
        #[cfg(not(test))]
        {
            PREVIEW_TIMEOUT
        }
    }

    /// Return the preview child HWND only if it is still alive (not yet destroyed by `Unload()` or parent destruction).
    fn live_window(&self) -> Option<HWND> {
        let state = self.state.borrow();
        let slot = state.window_slot.as_ref()?;
        let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        (guard.alive && guard.hwnd != 0).then(|| HWND(guard.hwnd as *mut c_void))
    }

    /// Single cancellation and cleanup path called by `Unload()`, `Initialize()`, `DoPreview()`, and `Drop` (K0268 D3/D4).
    /// Releases the `RefCell` borrow BEFORE signalling cancellation or destroying the window so synchronous `WM_DESTROY`
    /// can never re-enter `self.state`.
    fn cancel_active(&self, destroy_window: bool, clear_source: bool) {
        let (cancel, hwnd_to_destroy, dedicated_ui, ui_thread) = {
            let mut state = self.state.borrow_mut();
            let cancel = state.active_cancel.take();
            if clear_source {
                state.source = None;
                state.active_source = None;
                state.rendered_width = 0;
            }
            let mut hwnd_to_destroy = None;
            let mut dedicated_ui = false;
            if let Some(slot) = state.window_slot.as_ref() {
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                guard.generation = guard.generation.wrapping_add(1);
                guard.pending = None;
                guard.pending_layout = None;
                if destroy_window {
                    dedicated_ui = guard.dedicated_ui_thread;
                    if guard.alive && guard.hwnd != 0 {
                        hwnd_to_destroy = Some(HWND(guard.hwnd as *mut c_void));
                    }
                    guard.alive = false;
                    guard.hwnd = 0;
                }
            }
            let ui_thread = if destroy_window {
                state.window = HWND::default();
                state.window_slot = None;
                state.active_source = None;
                state.rendered_width = 0;
                state.ui_thread.take()
            } else {
                None
            };
            (cancel, hwnd_to_destroy, dedicated_ui, ui_thread)
        };
        if let Some(cancel) = cancel {
            cancel.cancel();
        }
        if let Some(hwnd) = hwnd_to_destroy {
            if dedicated_ui {
                let _ = unsafe { PostMessageW(Some(hwnd), WM_PREVIEW_CLOSE, WPARAM(0), LPARAM(0)) };
            } else {
                let _ = unsafe { DestroyWindow(hwnd) };
            }
        }
        if let Some(handle) = ui_thread {
            let _ = handle.join();
        }
    }

    /// Apply parent/rect update either directly (same-thread STA host) or via `WM_PREVIEW_LAYOUT` (dedicated UI thread).
    fn apply_layout(&self, new_parent: Option<HWND>, rect: RECT) {
        let target = {
            let state = self.state.borrow();
            state.window_slot.as_ref().and_then(|slot| {
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.alive || guard.hwnd == 0 {
                    return None;
                }
                let hwnd = HWND(guard.hwnd as *mut c_void);
                if guard.dedicated_ui_thread {
                    guard.pending_layout = Some((new_parent.map(|h| h.0 as isize), rect));
                    Some((hwnd, true))
                } else {
                    Some((hwnd, false))
                }
            })
        };
        if let Some((hwnd, dedicated_ui)) = target {
            if dedicated_ui {
                let _ = unsafe { PostMessageW(Some(hwnd), WM_PREVIEW_LAYOUT, WPARAM(0), LPARAM(0)) };
            } else {
                if let Some(parent) = new_parent {
                    let _ = unsafe { SetParent(hwnd, Some(parent)) };
                }
                move_hwnd(hwnd, rect);
                if new_parent.is_none() {
                    let _ = unsafe { RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE | RDW_FRAME) };
                }
            }
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = std::panic::catch_unwind(AssertUnwindSafe(|| self.cancel_active(true, true)));
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Spawn the background preview rendering worker. Acquires `WorkerGuard` before spawning so `DllCanUnloadNow()`
/// stays `S_FALSE` for the entire worker lifetime (including panic unwinding).
fn spawn_preview_worker(
    source: Arc<Source>,
    width: u32,
    timeout: Duration,
    generation: u64,
    slot: WindowSlot,
    cancel: CancelToken,
    #[cfg(test)] custom_renderer: Option<PreviewRenderFn>,
) -> std::result::Result<(), String> {
    let worker_guard = WorkerGuard::acquire();
    std::thread::Builder::new()
        .name("ibis-shellext-preview".into())
        .spawn(move || {
            let _worker_guard = worker_guard;
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                #[cfg(test)]
                if let Some(ref f) = custom_renderer {
                    return f(&source.bytes, source.name.as_deref(), width, timeout, &cancel);
                }
                render_first_page_with_cancel(&source.bytes, source.name.as_deref(), width, timeout, Some(&cancel))
            }));
            match outcome {
                Ok(Ok(image)) => {
                    // Hold `slot` across `PostMessageW` (non-blocking enqueue) so `DestroyWindow` cannot race
                    // and leave us posting to a destroyed or OS-reused HWND (K0268 D4).
                    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.alive && guard.generation == generation && !cancel.is_cancelled() && guard.hwnd != 0 {
                        let hwnd = HWND(guard.hwnd as *mut c_void);
                        guard.pending = Some((generation, image));
                        let _ = unsafe { PostMessageW(Some(hwnd), WM_PREVIEW_READY, WPARAM(generation as usize), LPARAM(0)) };
                    }
                }
                Ok(Err(RenderError::Cancelled)) => {}
                Ok(Err(RenderError::Failed(e))) => log(&format!("preview: {e}")),
                Err(_) => log("preview: panic"),
            }
        })
        .map(|_| ())
        .map_err(|e| format!("spawn worker: {e}"))
}

fn move_hwnd(window: HWND, rect: RECT) {
    let _ = unsafe { MoveWindow(window, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, true) };
}

fn com_guard<T>(label: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        log(&format!("preview: {label}: panic"));
        Err(Error::from(E_FAIL))
    })
}

impl IInitializeWithStream_Impl for Preview_Impl {
    fn Initialize(&self, pstream: Ref<'_, IStream>, _mode: u32) -> Result<()> {
        com_guard("initialize", || {
            // Cancel any in-flight preview and discard the previous document before loading the next stream (K0268 D3).
            self.cancel_active(true, true);
            let stream = pstream.ok()?;
            let source = read_stream(stream).inspect_err(|e| log(&format!("preview: initialize: {e}")))?;
            self.state.borrow_mut().source = Some(source);
            Ok(())
        })
    }
}

impl IObjectWithSite_Impl for Preview_Impl {
    fn SetSite(&self, punksite: Ref<'_, IUnknown>) -> Result<()> {
        com_guard("set_site", || {
            self.state.borrow_mut().site = punksite.as_ref().cloned();
            Ok(())
        })
    }
    fn GetSite(&self, riid: *const GUID, ppvsite: *mut *mut c_void) -> Result<()> {
        com_guard("get_site", || match self.state.borrow().site.as_ref() {
            Some(site) => unsafe { site.query(riid, ppvsite).ok() },
            None => Err(Error::from(E_FAIL)),
        })
    }
}

impl IOleWindow_Impl for Preview_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        com_guard("get_window", || Ok(self.live_window().unwrap_or_default()))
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
        com_guard("set_window", || {
            let rect = {
                let mut state = self.state.borrow_mut();
                state.parent = hwnd;
                if let Some(r) = unsafe { prc.as_ref() } {
                    state.rect = *r;
                }
                state.rect
            };
            self.apply_layout(Some(hwnd), rect);
            Ok(())
        })
    }

    fn SetRect(&self, prc: *const RECT) -> Result<()> {
        com_guard("set_rect", || {
            let rect = {
                let mut state = self.state.borrow_mut();
                if let Some(r) = unsafe { prc.as_ref() } {
                    state.rect = *r;
                }
                state.rect
            };
            self.apply_layout(None, rect);

            // Windows Explorer often delivers an empty initial rectangle before DoPreview and sends the
            // actual pane dimensions immediately afterward. When the first real width arrives (or grows >= 2x),
            // cancel the low-res draft and re-render crisply (`K0268-WIN-1`).
            let raw_w = rect.right - rect.left;
            if raw_w >= 200 {
                let new_width = (raw_w as u32).min(2400);
                let rerender = {
                    let mut state = self.state.borrow_mut();
                    let needs = state.rendered_width == 0 || new_width >= state.rendered_width.saturating_mul(2);
                    if needs {
                        if let (Some(source), Some(slot)) = (state.active_source.clone(), state.window_slot.clone()) {
                            let generation = NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
                            let alive = {
                                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                                if guard.alive && guard.hwnd != 0 {
                                    guard.generation = generation;
                                    guard.pending = None;
                                    true
                                } else {
                                    false
                                }
                            };
                            if alive {
                                let prev_cancel = state.active_cancel.replace(CancelToken::new());
                                let new_cancel = state.active_cancel.clone().expect("just set");
                                state.rendered_width = new_width;
                                Some((prev_cancel, source, slot, generation, new_cancel))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some((prev_cancel, source, slot, generation, new_cancel)) = rerender {
                    if let Some(prev) = prev_cancel {
                        prev.cancel();
                    }
                    if let Err(e) = spawn_preview_worker(
                        source,
                        new_width,
                        self.preview_timeout(),
                        generation,
                        slot,
                        new_cancel,
                        #[cfg(test)]
                        self.custom_renderer.clone(),
                    ) {
                        log(&format!("preview: {e}"));
                    }
                }
            }
            Ok(())
        })
    }

    fn DoPreview(&self) -> Result<()> {
        com_guard("do_preview", || {
            // Validate preconditions before cancelling or spawning (K0268 T04).
            let (source, parent, mut rect) = {
                let mut state = self.state.borrow_mut();
                if state.parent.0.is_null() {
                    return Err(Error::from(E_UNEXPECTED));
                }
                let source = state.source.take().ok_or_else(|| Error::from(E_UNEXPECTED))?;
                (Arc::new(source), state.parent, state.rect)
            };
            // Cancel any previous in-flight preview and destroy its child window before starting the new one (K0268 D3).
            self.cancel_active(true, false);

            // The area Explorer gave (SetWindow, SetRect); the parent's whole client area when it gave none yet.
            if rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0 {
                let mut client = RECT::default();
                let _ = unsafe { GetClientRect(parent, &mut client) };
                rect = client;
                self.state.borrow_mut().rect = rect;
            }
            let effective_w = rect.right - rect.left;
            let width = (effective_w.max(200) as u32).min(2400);
            let initial_rendered_width = if effective_w > 0 { width } else { 0 };

            let generation = NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
            let parent_tid = unsafe { GetWindowThreadProcessId(parent, None) };
            let dedicated_ui = parent_tid != 0 && parent_tid != current_thread_id();
            let slot: WindowSlot = Arc::new(Mutex::new(WindowSlotInner {
                generation,
                alive: true,
                hwnd: 0,
                dedicated_ui_thread: dedicated_ui,
                pending: None,
                pending_layout: None,
            }));

            let (window, ui_thread) = if dedicated_ui {
                let (hwnd, handle) = spawn_preview_ui_thread(parent, rect, Arc::clone(&slot))?;
                (hwnd, Some(handle))
            } else {
                let hwnd = create_preview_window(parent, rect, Arc::clone(&slot), false)?;
                (hwnd, None)
            };

            let cancel = CancelToken::new();
            {
                let mut state = self.state.borrow_mut();
                state.window = window;
                state.window_slot = Some(Arc::clone(&slot));
                state.ui_thread = ui_thread;
                state.active_source = Some(Arc::clone(&source));
                state.rendered_width = initial_rendered_width;
                state.active_cancel = Some(cancel.clone());
            }

            if let Err(e) = spawn_preview_worker(
                source,
                width,
                self.preview_timeout(),
                generation,
                slot,
                cancel,
                #[cfg(test)]
                self.custom_renderer.clone(),
            ) {
                log(&format!("preview: {e}"));
                self.cancel_active(true, false);
                return Err(Error::from(E_FAIL));
            }
            Ok(())
        })
    }

    fn Unload(&self) -> Result<()> {
        com_guard("unload", || {
            self.cancel_active(true, true);
            Ok(())
        })
    }

    fn SetFocus(&self) -> Result<()> {
        com_guard("set_focus", || {
            if let Some(window) = self.live_window() {
                let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(window)) };
            }
            Ok(())
        })
    }

    fn QueryFocus(&self) -> Result<HWND> {
        com_guard("query_focus", || Ok(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() }))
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
    if OBJECTS.load(Ordering::SeqCst) == 0 && ACTIVE_WORKERS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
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

#[cfg(test)]
#[path = "k0268_tests.rs"]
mod k0268_tests;
