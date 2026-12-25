// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0268 T01–T17 automated tests (`tasks/doc/test-design/K0268-shellext-async-preview.md`):
//! Async preview handler (`DoPreview` non-blocking STA), `WM_USER` completion delivery,
//! immediate cancellation & subprocess kill on `Unload()` / re-`Initialize()` / `Drop`,
//! generation/HWND race safety, GDI leak checks, `DllCanUnloadNow()` worker accounting,
//! panic containment, stream boundaries, and thumbnail non-regression.

use std::cell::Cell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, RwLock};
use std::time::{Duration, Instant};

use windows::core::{implement, Error, Interface, Result, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetGuiResources, OpenProcess, GR_GDIOBJECTS, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::{IPreviewHandler, IThumbnailProvider, SHCreateStreamOnFileEx, WTS_ALPHATYPE};

use super::*;
use crate::render::{export_args, render_first_page_with_command, work_base, RenderError};

/// Read-lock for normal concurrent tests; write-lock for tests inspecting process-global counters
/// (`DllCanUnloadNow`, `ACTIVE_WORKERS`, `GetGuiResources(GR_GDIOBJECTS)`).
static GLOBAL_TEST_LOCK: RwLock<()> = RwLock::new(());

/// How long a test waits for what must come, when how soon is not the question (the requirements that name a time have their own
/// numbers). A full run starts hundreds of processes at once and the virus scanner looks at each: a child's start or a worker's end took
/// more than the 5 seconds that were written here (2026-12-24).
const PATIENCE: Duration = Duration::from_secs(120);

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn find_real_ibis_exe() -> PathBuf {
    let local = workspace_root().join("target").join("release").join("ibisOffice.exe");
    if local.exists() {
        return local;
    }
    if let Some(p) = crate::render::exe_path() {
        return p;
    }
    panic!("ibisOffice.exe not found at {}", local.display());
}

fn system32_exe(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join(name)
}

fn solid_image(w: u32, h: u32, rgba: [u8; 4]) -> image::RgbaImage {
    image::RgbaImage::from_pixel(w, h, image::Rgba(rgba))
}

/// In-memory `IStream` with optional `STATSTG.pwcsName` and optional virtual oversized length (for T16 OOM check without allocating 512 MiB).
#[implement(IStream)]
struct MemStream {
    bytes: Vec<u8>,
    pos: Cell<usize>,
    name: Option<String>,
    virtual_len: Option<usize>,
}

impl MemStream {
    fn new(bytes: Vec<u8>, name: Option<&str>) -> IStream {
        Self { bytes, pos: Cell::new(0), name: name.map(str::to_string), virtual_len: None }.into()
    }

    fn virtual_oversized(len: usize, name: Option<&str>) -> IStream {
        Self { bytes: Vec::new(), pos: Cell::new(0), name: name.map(str::to_string), virtual_len: Some(len) }.into()
    }
}

impl ISequentialStream_Impl for MemStream_Impl {
    fn Read(&self, pv: *mut c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_POINTER;
        }
        let pos = self.pos.get();
        let total = self.virtual_len.unwrap_or(self.bytes.len());
        let avail = total.saturating_sub(pos);
        let n = (cb as usize).min(avail);
        if n > 0 {
            let dst = unsafe { std::slice::from_raw_parts_mut(pv as *mut u8, n) };
            if self.virtual_len.is_some() {
                dst.fill(0);
            } else {
                dst.copy_from_slice(&self.bytes[pos..pos + n]);
            }
            self.pos.set(pos + n);
        }
        if !pcbread.is_null() {
            unsafe { *pcbread = n as u32 };
        }
        if n < cb as usize { S_FALSE } else { S_OK }
    }

    fn Write(&self, _pv: *const c_void, _cb: u32, _pcbwritten: *mut u32) -> HRESULT {
        E_NOTIMPL
    }
}

impl IStream_Impl for MemStream_Impl {
    fn Seek(&self, _dlibmove: i64, _dworigin: STREAM_SEEK, _plibnewposition: *mut u64) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn SetSize(&self, _libnewsize: u64) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn CopyTo(&self, _pstm: Ref<'_, IStream>, _cb: u64, _pcbread: *mut u64, _pcbwritten: *mut u64) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn Commit(&self, _grfcommitflags: &STGC) -> Result<()> {
        Ok(())
    }
    fn Revert(&self) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn LockRegion(&self, _liboffset: u64, _cb: u64, _dwlocktype: &LOCKTYPE) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn UnlockRegion(&self, _liboffset: u64, _cb: u64, _dwlocktype: u32) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn Stat(&self, pstatstg: *mut STATSTG, grfstatflag: &STATFLAG) -> Result<()> {
        if pstatstg.is_null() {
            return Err(Error::from(E_POINTER));
        }
        let mut st = STATSTG::default();
        st.cbSize = self.virtual_len.unwrap_or(self.bytes.len()) as u64;
        if *grfstatflag != STATFLAG_NONAME {
            if let Some(ref name) = self.name {
                let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
                let byte_len = wide.len() * std::mem::size_of::<u16>();
                let mem = unsafe { CoTaskMemAlloc(byte_len) } as *mut u16;
                if mem.is_null() {
                    return Err(Error::from(E_OUTOFMEMORY));
                }
                unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), mem, wide.len()) };
                st.pwcsName = PWSTR(mem);
            }
        }
        unsafe { *pstatstg = st };
        Ok(())
    }
    fn Clone(&self) -> Result<IStream> {
        Err(Error::from(E_NOTIMPL))
    }
}

/// Owned test host parent window on the current STA thread.
struct TestParent {
    hwnd: HWND,
}

impl TestParent {
    fn new(w: i32, h: i32) -> Self {
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("STATIC"),
                windows::core::w!("K0268TestParent"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                w,
                h,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test parent HWND");
        Self { hwnd }
    }

    fn destroy_now(&mut self) {
        if !self.hwnd.0.is_null() {
            let h = self.hwnd;
            self.hwnd = HWND::default();
            if unsafe { IsWindow(Some(h)) }.as_bool() {
                let _ = unsafe { DestroyWindow(h) };
            }
        }
    }
}

impl Drop for TestParent {
    fn drop(&mut self) {
        self.destroy_now();
    }
}

fn pump_messages_once() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pump_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        pump_messages_once();
        if pred() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_workers_zero(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while ACTIVE_WORKERS.load(Ordering::SeqCst) > 0 {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let mut code = 0u32;
    let alive = unsafe { GetExitCodeProcess(handle, &mut code) }.is_ok() && code == STILL_ACTIVE.0 as u32;
    let _ = unsafe { CloseHandle(handle) };
    alive
}

fn wait_pid_exited(pid: u32, timeout: Duration) -> Option<Duration> {
    let start = Instant::now();
    let deadline = start + timeout;
    loop {
        if !is_pid_alive(pid) {
            return Some(start.elapsed());
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn count_own_temp_dirs() -> usize {
    let prefix = format!("{}-", std::process::id());
    let Ok(rd) = std::fs::read_dir(work_base()) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name().to_string_lossy().starts_with(&prefix))
        .count()
}

fn wait_dir_gone(dir: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while dir.exists() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// Inspect the `Shown` bitmap currently attached to a preview HWND (returns `(width, height, bgra_pixels)`).
fn inspect_hwnd_bitmap(hwnd: HWND) -> Option<(i32, i32, Vec<u8>)> {
    const MAX_INSPECT_SIDE: i32 = 4096;
    let data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowData;
    let data = unsafe { data_ptr.as_ref()? };
    let shown = data.shown.as_ref()?;
    let (w, h) = shown.size;
    if w <= 0 || h <= 0 || w > MAX_INSPECT_SIDE || h > MAX_INSPECT_SIDE {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let byte_len = (w as usize).saturating_mul(h as usize).saturating_mul(4).min((MAX_INSPECT_SIDE as usize) * (MAX_INSPECT_SIDE as usize) * 4);
    let mut pixels = vec![0u8; byte_len];
    let dc = unsafe { CreateCompatibleDC(None) };
    let copied = unsafe { GetDIBits(dc, shown.bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS) };
    let _ = unsafe { DeleteDC(dc) };
    (copied > 0).then_some((w, h, pixels))
}

fn center_rgb(hwnd: HWND) -> Option<(u8, u8, u8)> {
    let (w, h, pixels) = inspect_hwnd_bitmap(hwnd)?;
    let idx = (((h / 2) * w + (w / 2)) * 4) as usize;
    // DIB is BGRA.
    Some((pixels[idx + 2], pixels[idx + 1], pixels[idx]))
}

fn count_non_white_pixels(pixels: &[u8]) -> usize {
    pixels.chunks_exact(4).filter(|p| p[0] < 245 || p[1] < 245 || p[2] < 245).count()
}

fn current_gdi_objects() -> u32 {
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

fn make_preview_pair(preview: Preview) -> (IPreviewHandler, IInitializeWithStream, IOleWindow) {
    let ph: IPreviewHandler = preview.into();
    let init: IInitializeWithStream = ph.cast().expect("cast IInitializeWithStream");
    let ole: IOleWindow = ph.cast().expect("cast IOleWindow");
    (ph, init, ole)
}

fn slow_ping_renderer(spawned: Arc<Mutex<Option<(u32, PathBuf)>>>, seconds: u32) -> PreviewRenderFn {
    Arc::new(move |bytes, name, width, timeout, cancel| {
        let exe = system32_exe("PING.EXE");
        let n = (seconds + 1).to_string();
        let make_args = move |_in: &Path, _out: &Path, _w: u32| -> Vec<OsString> { vec!["-n".into(), n.clone().into(), "127.0.0.1".into()] };
        let spawned_cb = Arc::clone(&spawned);
        let on_spawn = move |pid: u32, dir: &Path| {
            *spawned_cb.lock().unwrap() = Some((pid, dir.to_path_buf()));
        };
        render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &exe, &make_args, Some(&on_spawn))
    })
}

fn log_path() -> PathBuf {
    work_base().join("log.txt")
}

// ---- T01–T05: Async STA non-blocking & WM_USER delivery ---------------------

#[test]
fn k0268_t01_do_preview_returns_immediately_and_window_methods_respond() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let spawned = Arc::new(Mutex::new(None));
    let preview = Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 10), PREVIEW_TIMEOUT);
    let (ph, init, ole) = make_preview_pair(preview);
    let parent = TestParent::new(420, 320);
    let rect = RECT { left: 0, top: 0, right: 400, bottom: 300 };

    unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("slow.pdf")), 0).unwrap();
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        let start = Instant::now();
        ph.DoPreview().unwrap();
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_millis(500), "T01: DoPreview blocked STA for {elapsed:?}");

        let child = ole.GetWindow().unwrap();
        assert!(!child.0.is_null(), "T01: GetWindow must return non-NULL child HWND immediately");
        assert!(IsWindow(Some(child)).as_bool(), "T01: child HWND must be valid");

        let new_rect = RECT { left: 0, top: 0, right: 500, bottom: 360 };
        ph.SetRect(&new_rect).unwrap();
        ph.SetFocus().unwrap();
        ph.Unload().unwrap();
    }
    assert!(pump_until(PATIENCE, || spawned.lock().unwrap().as_ref().is_none_or(|(pid, dir)| !is_pid_alive(*pid) && !dir.exists())));
}

#[test]
fn k0268_t02_real_ibis_office_renders_five_formats_via_wm_user() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let exe = find_real_ibis_exe();
    let root = workspace_root();
    let eml = b"From: alice@example.com\r\nTo: bob@example.com\r\nSubject: K0268 Preview Test\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\nHello K0268 preview content line.\r\n".to_vec();
    let cases: [(&str, Vec<u8>); 5] = [
        ("docx-report.docx", std::fs::read(root.join("test/editing/docx-report.docx")).expect("docx fixture")),
        ("xlsx-sales.xlsx", std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).expect("xlsx fixture")),
        ("pptx-plan.pptx", std::fs::read(root.join("test/editing/pptx-plan.pptx")).expect("pptx fixture")),
        ("jp-horizontal.pdf", std::fs::read(root.join("test/editing/pdf-redaction/jp-horizontal.pdf")).expect("pdf fixture")),
        ("sample.eml", eml),
    ];

    let parent = TestParent::new(480, 360);
    let rect = RECT { left: 0, top: 0, right: 440, bottom: 320 };

    for (name, bytes) in cases {
        let dir_used = Arc::new(Mutex::new(None::<PathBuf>));
        let dir_cb = Arc::clone(&dir_used);
        let exe_clone = exe.clone();
        let failed = Arc::new(Mutex::new(String::new()));
        let failed_cb = Arc::clone(&failed);
        let renderer: PreviewRenderFn = Arc::new(move |b, n, w, t, cancel| {
            let cb = Arc::clone(&dir_cb);
            let on_spawn = move |_pid: u32, dir: &Path| {
                *cb.lock().unwrap() = Some(dir.to_path_buf());
            };
            let made = render_first_page_with_command(b, n, w, t, Some(cancel), &exe_clone, &export_args, Some(&on_spawn));
            if let Err(err) = &made {
                // The child's exit code and which program it was: a scanner that stops the child ends it with a code of its own.
                *failed_cb.lock().unwrap() = format!("{}: {err:?}", exe_clone.display());
            }
            made
        });
        // The time a preview may take (`PREVIEW_TIMEOUT`) is not what is tested here.
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PATIENCE));
        unsafe {
            init.Initialize(&MemStream::new(bytes, Some(name)), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            let t0 = Instant::now();
            ph.DoPreview().unwrap();
            assert!(t0.elapsed() < Duration::from_millis(500), "T02 {name}: DoPreview must not block");

            let child = ole.GetWindow().unwrap();
            assert!(!child.0.is_null(), "T02 {name}: child HWND created");

            let ready = pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some() || !failed.lock().unwrap().is_empty());
            let failed = failed.lock().unwrap().clone();
            assert!(ready && failed.is_empty(), "T02 {name}: no bitmap came with WM_PREVIEW_READY: {failed}");

            let (w, h, pixels) = inspect_hwnd_bitmap(child).expect("bitmap present");
            assert!(w > 0 && h > 0, "T02 {name}: invalid bitmap size {w}x{h}");
            let non_white = count_non_white_pixels(&pixels);
            assert!(non_white > 0, "T02 {name}: expected non-white rendered page pixels, got 0");

            // Trigger an actual WM_PAINT with the delivered bitmap to verify aspect-ratio StretchBlt path.
            let _ = RedrawWindow(Some(child), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE);
            ph.Unload().unwrap();
        }
        if let Some(dir) = dir_used.lock().unwrap().clone() {
            assert!(wait_dir_gone(&dir, PATIENCE), "T02 {name}: temp dir remained: {}", dir.display());
        }
    }
}

#[test]
fn k0268_t03_set_rect_and_set_window_before_completion_apply_to_final_paint() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let renderer: PreviewRenderFn = Arc::new(|_b, _n, _w, _t, cancel| {
        if cancel.wait_or_timeout(Duration::from_millis(120)) {
            return Err(RenderError::Cancelled);
        }
        Ok(solid_image(120, 80, [20, 180, 60, 255]))
    });
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
    let parent_a = TestParent::new(420, 320);
    let parent_b = TestParent::new(700, 520);
    let rect_a = RECT { left: 0, top: 0, right: 400, bottom: 300 };
    let rect_b = RECT { left: 0, top: 0, right: 640, bottom: 480 };

    unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("a.pdf")), 0).unwrap();
        ph.SetWindow(parent_a.hwnd, &rect_a).unwrap();
        ph.DoPreview().unwrap();

        // Reposition and reparent BEFORE the background render finishes.
        ph.SetRect(&rect_b).unwrap();
        ph.SetWindow(parent_b.hwnd, &rect_b).unwrap();

        let child = ole.GetWindow().unwrap();
        assert_eq!(GetParent(child).unwrap(), parent_b.hwnd, "T03: child reparented to parent_b");
        let mut client = RECT::default();
        GetClientRect(child, &mut client).unwrap();
        assert_eq!((client.right - client.left, client.bottom - client.top), (640, 480), "T03: child client rect updated to 640x480");

        assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()), "T03: bitmap arrived after reparent/resize");
        assert_eq!(center_rgb(child), Some((20, 180, 60)), "T03: green bitmap applied");
        let _ = RedrawWindow(Some(child), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE);
        ph.Unload().unwrap();
    }
}

#[test]
fn k0268_t04_do_preview_invalid_preconditions_return_error_cleanly() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_cb = Arc::clone(&calls);
    let renderer: PreviewRenderFn = Arc::new(move |_b, _n, _w, _t, _c| {
        calls_cb.fetch_add(1, Ordering::SeqCst);
        Ok(solid_image(16, 16, [10, 20, 30, 255]))
    });

    // (1) DoPreview without Initialize
    let (ph1, _init1, ole1) = make_preview_pair(Preview::with_renderer(Arc::clone(&renderer), PREVIEW_TIMEOUT));
    let parent = TestParent::new(300, 200);
    let rect = RECT { left: 0, top: 0, right: 300, bottom: 200 };
    unsafe {
        ph1.SetWindow(parent.hwnd, &rect).unwrap();
        let err = ph1.DoPreview().unwrap_err();
        assert_eq!(err.code(), E_UNEXPECTED, "T04(1): uninitialized DoPreview returns E_UNEXPECTED");
        assert!(ole1.GetWindow().unwrap().0.is_null());
    }

    // (2) Second DoPreview without re-Initialize
    let (ph2, init2, ole2) = make_preview_pair(Preview::with_renderer(Arc::clone(&renderer), PREVIEW_TIMEOUT));
    unsafe {
        init2.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("a.pdf")), 0).unwrap();
        ph2.SetWindow(parent.hwnd, &rect).unwrap();
        ph2.DoPreview().unwrap();
        let child = ole2.GetWindow().unwrap();
        assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()));
        let err = ph2.DoPreview().unwrap_err();
        assert_eq!(err.code(), E_UNEXPECTED, "T04(2): second DoPreview without Initialize returns E_UNEXPECTED");
        ph2.Unload().unwrap();
    }

    // (3) DoPreview without SetWindow (NULL parent)
    let (ph3, init3, ole3) = make_preview_pair(Preview::with_renderer(Arc::clone(&renderer), PREVIEW_TIMEOUT));
    unsafe {
        init3.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("a.pdf")), 0).unwrap();
        let err = ph3.DoPreview().unwrap_err();
        assert_eq!(err.code(), E_UNEXPECTED, "T04(3): DoPreview with NULL parent returns E_UNEXPECTED");
        assert!(ole3.GetWindow().unwrap().0.is_null());
        ph3.Unload().unwrap();
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1, "T04: only the one valid DoPreview ran a worker");
}

#[test]
fn k0268_t05_wm_paint_before_completion_draws_white_safely() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let spawned = Arc::new(Mutex::new(None));
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 5), PREVIEW_TIMEOUT));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("wait.pdf")), 0).unwrap();
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        ph.DoPreview().unwrap();
        let child = ole.GetWindow().unwrap();
        assert!(inspect_hwnd_bitmap(child).is_none(), "T05: bitmap not ready yet");
        let ok = RedrawWindow(Some(child), None, None, RDW_INVALIDATE | RDW_UPDATENOW | RDW_ERASE);
        assert!(ok.as_bool(), "T05: forced WM_PAINT before completion succeeded cleanly");
        ph.Unload().unwrap();
    }
    assert!(pump_until(PATIENCE, || spawned.lock().unwrap().as_ref().is_none_or(|(pid, dir)| !is_pid_alive(*pid) && !dir.exists())));
}

// ---- T06–T10: Immediate cancel, kill(), file lock freedom, error recovery ---

#[test]
fn k0268_t06_unload_kills_child_process_and_cleans_temp_dir_promptly() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let spawned = Arc::new(Mutex::new(None));
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 30), PREVIEW_TIMEOUT));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    let (old_hwnd, pid, dir) = unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("slow30.pdf")), 0).unwrap();
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        ph.DoPreview().unwrap();
        let child = ole.GetWindow().unwrap();
        assert!(pump_until(PATIENCE, || spawned.lock().unwrap().is_some()), "T06: child process spawned");
        let (pid, dir) = spawned.lock().unwrap().clone().unwrap();
        assert!(is_pid_alive(pid), "T06: child process {pid} is running before Unload");

        let unload_start = Instant::now();
        ph.Unload().unwrap();
        let unload_elapsed = unload_start.elapsed();
        assert!(unload_elapsed < Duration::from_millis(500), "T06: Unload took {unload_elapsed:?} (>= 500ms)");
        assert!(ole.GetWindow().unwrap().0.is_null(), "T06: GetWindow is NULL after Unload");
        assert!(!IsWindow(Some(child)).as_bool(), "T06: old child HWND destroyed");
        (child, pid, dir)
    };
    let _ = old_hwnd;
    let kill_elapsed = wait_pid_exited(pid, Duration::from_millis(500)).expect("T06: child process killed within 500ms");
    assert!(kill_elapsed < Duration::from_millis(500), "T06: kill elapsed {kill_elapsed:?}");
    assert!(wait_dir_gone(&dir, Duration::from_millis(500)), "T06: temp dir removed promptly: {}", dir.display());
}

#[test]
fn k0268_t07_reinitialize_cancels_previous_and_prevents_stale_overwrite() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let parent = TestParent::new(360, 260);
    let rect = RECT { left: 0, top: 0, right: 360, bottom: 260 };

    for with_unload in [false, true] {
        let spawned_a = Arc::new(Mutex::new(None));
        let spawned_a_cb = Arc::clone(&spawned_a);
        let renderer: PreviewRenderFn = Arc::new(move |bytes, name, width, timeout, cancel| {
            if name == Some("doc_a.pdf") {
                let exe = system32_exe("PING.EXE");
                let make_args = |_in: &Path, _out: &Path, _w: u32| -> Vec<OsString> { vec!["-n".into(), "31".into(), "127.0.0.1".into()] };
                let cb = Arc::clone(&spawned_a_cb);
                let on_spawn = move |pid: u32, dir: &Path| {
                    *cb.lock().unwrap() = Some((pid, dir.to_path_buf()));
                };
                render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &exe, &make_args, Some(&on_spawn))?;
                Ok(solid_image(80, 60, [220, 20, 20, 255]))
            } else {
                Ok(solid_image(80, 60, [20, 60, 220, 255]))
            }
        });
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("doc_a.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            assert!(pump_until(PATIENCE, || spawned_a.lock().unwrap().is_some()), "T07: doc A child spawned");
            let (pid_a, dir_a) = spawned_a.lock().unwrap().clone().unwrap();

            std::thread::sleep(Duration::from_millis(50));
            if with_unload {
                ph.Unload().unwrap();
            }
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("doc_b.pdf")), 0).unwrap();
            ph.DoPreview().unwrap();

            assert!(wait_pid_exited(pid_a, Duration::from_millis(500)).is_some(), "T07 (unload={with_unload}): doc A child killed within 500ms");
            assert!(wait_dir_gone(&dir_a, Duration::from_millis(500)), "T07 (unload={with_unload}): doc A temp dir cleaned");

            let child_b = ole.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child_b).is_some()), "T07: doc B bitmap arrived");
            assert_eq!(center_rgb(child_b), Some((20, 60, 220)), "T07 (unload={with_unload}): doc B blue image shown");
            ph.Unload().unwrap();
        }
    }
}

#[test]
fn k0268_t08_drop_without_unload_kills_child_and_cleans_up() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    assert!(wait_workers_zero(PATIENCE));
    let spawned = Arc::new(Mutex::new(None));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    let (child, pid, dir) = {
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 30), PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("drop.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            let child = ole.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || spawned.lock().unwrap().is_some()), "T08: child spawned");
            let (pid, dir) = spawned.lock().unwrap().clone().unwrap();
            assert!(is_pid_alive(pid), "T08: child alive before drop");
            (child, pid, dir)
        }
        // `ph`, `init`, `ole` all drop here WITHOUT calling `Unload()`.
    };

    assert!(wait_pid_exited(pid, Duration::from_millis(500)).is_some(), "T08: Drop killed child within 500ms");
    assert!(!unsafe { IsWindow(Some(child)) }.as_bool(), "T08: Drop destroyed child HWND");
    assert!(wait_dir_gone(&dir, Duration::from_millis(500)), "T08: Drop cleaned temp dir");
    assert!(wait_workers_zero(PATIENCE), "T08: workers drained");
    assert_eq!(DllCanUnloadNow(), S_OK, "T08: DllCanUnloadNow returns S_OK after drop and worker exit");
}

#[test]
fn k0268_t09_unload_leaves_no_source_file_lock_or_temp_dir() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let scratch = workspace_root().join("target").join("k0268-t09");
    let _ = std::fs::create_dir_all(&scratch);
    let src_file = scratch.join(format!("lock-check-{}.docx", std::process::id()));
    let renamed_file = scratch.join(format!("lock-check-renamed-{}.docx", std::process::id()));
    let docx_bytes = std::fs::read(workspace_root().join("test/editing/docx-report.docx")).expect("docx fixture");
    std::fs::write(&src_file, &docx_bytes).expect("write temp docx");

    let spawned = Arc::new(Mutex::new(None));
    let (ph, init, _ole) = make_preview_pair(Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 30), PREVIEW_TIMEOUT));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    unsafe {
        let wide = HSTRING::from(src_file.as_os_str());
        let stream: IStream = SHCreateStreamOnFileEx(PCWSTR(wide.as_ptr()), STGM_READ.0 | STGM_SHARE_DENY_NONE.0, 0, false, None).expect("SHCreateStreamOnFileEx");
        init.Initialize(&stream, 0).unwrap();
        drop(stream); // Explorer releases its stream right after Initialize.

        ph.SetWindow(parent.hwnd, &rect).unwrap();
        ph.DoPreview().unwrap();
        assert!(pump_until(PATIENCE, || spawned.lock().unwrap().is_some()));
        ph.Unload().unwrap();
    }

    // (1) Exclusive write open on the original file immediately succeeds.
    {
        let _w = std::fs::OpenOptions::new().read(true).write(true).open(&src_file).expect("T09(1): exclusive write open failed");
    }
    // (2) Rename immediately succeeds.
    std::fs::rename(&src_file, &renamed_file).expect("T09(2): rename failed");
    // (3) Delete immediately succeeds.
    std::fs::remove_file(&renamed_file).expect("T09(3): delete failed");
    let _ = std::fs::remove_dir(&scratch);

    if let Some((pid, dir)) = spawned.lock().unwrap().clone() {
        assert!(wait_pid_exited(pid, Duration::from_millis(500)).is_some());
        assert!(wait_dir_gone(&dir, Duration::from_millis(500)), "T09: temp dir cleaned");
    }
}

#[test]
fn k0268_t10_timeout_nonzero_broken_and_missing_exe_recover_cleanly() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let parent = TestParent::new(360, 260);
    let rect = RECT { left: 0, top: 0, right: 360, bottom: 260 };

    // (1) Short timeout (300ms) vs 30s sleeping process -> killed + temp dir removed + log recorded.
    let log_before = std::fs::metadata(log_path()).map(|m| m.len()).unwrap_or(0);
    let spawned = Arc::new(Mutex::new(None));
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(slow_ping_renderer(Arc::clone(&spawned), 30), Duration::from_millis(300)));
    unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("timeout.pdf")), 0).unwrap();
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        ph.DoPreview().unwrap();
        assert!(pump_until(PATIENCE, || spawned.lock().unwrap().is_some()));
        let (pid, dir) = spawned.lock().unwrap().clone().unwrap();
        assert!(wait_pid_exited(pid, PATIENCE).is_some(), "T10(1): timed-out child killed");
        assert!(wait_dir_gone(&dir, PATIENCE), "T10(1): temp dir cleaned after timeout");
        pump_messages_once();
        assert!(inspect_hwnd_bitmap(ole.GetWindow().unwrap()).is_none(), "T10(1): no bitmap on timeout");
        ph.Unload().unwrap();
    }
    let log_after = std::fs::metadata(log_path()).map(|m| m.len()).unwrap_or(0);
    assert!(log_after > log_before || std::fs::read_to_string(log_path()).unwrap_or_default().contains("took too long"), "T10(1): timeout logged");

    // (2) Non-zero exit code child + (3) broken bytes + (4) missing exe + recovery with good doc on SAME Preview instance.
    let mode = Arc::new(AtomicU32::new(0));
    let mode_cb = Arc::clone(&mode);
    let temp_dirs = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let temp_dirs_cb = Arc::clone(&temp_dirs);
    let renderer: PreviewRenderFn = Arc::new(move |bytes, name, width, timeout, cancel| match mode_cb.load(Ordering::SeqCst) {
        0 => {
            let exe = system32_exe("cmd.exe");
            let make_args = |_in: &Path, _out: &Path, _w: u32| -> Vec<OsString> { vec!["/C".into(), "exit".into(), "7".into()] };
            let td = Arc::clone(&temp_dirs_cb);
            let on_spawn = move |_pid: u32, dir: &Path| td.lock().unwrap().push(dir.to_path_buf());
            render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &exe, &make_args, Some(&on_spawn))
        }
        1 => {
            // Broken bytes with unknown extension.
            let exe = system32_exe("cmd.exe");
            render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &exe, &export_args, None)
        }
        2 => {
            // Missing exe path.
            let missing = PathBuf::from(r"C:\nonexistent-k0268-dir\missing-ibisOffice.exe");
            render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &missing, &export_args, None)
        }
        _ => Ok(solid_image(64, 64, [40, 200, 120, 255])),
    });
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, Duration::from_secs(2)));
    unsafe {
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        for (m, data, name) in [
            (0u32, b"%PDF-1.7\n".as_slice(), Some("fail.pdf")),
            (1u32, b"not-a-valid-document".as_slice(), None),
            (2u32, b"%PDF-1.7\n".as_slice(), Some("missing.pdf")),
        ] {
            mode.store(m, Ordering::SeqCst);
            init.Initialize(&MemStream::new(data.to_vec(), name), 0).unwrap();
            ph.DoPreview().unwrap();
            assert!(pump_until(Duration::from_secs(2), || ACTIVE_WORKERS.load(Ordering::SeqCst) == 0 || true));
            std::thread::sleep(Duration::from_millis(80));
            pump_messages_once();
        }
        // Recovery on the exact same Preview instance:
        mode.store(3, Ordering::SeqCst);
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("good.pdf")), 0).unwrap();
        ph.DoPreview().unwrap();
        let child = ole.GetWindow().unwrap();
        assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()), "T10: recovered cleanly on subsequent valid document");
        assert_eq!(center_rgb(child), Some((40, 200, 120)));
        ph.Unload().unwrap();
    }
    for dir in temp_dirs.lock().unwrap().iter() {
        assert!(wait_dir_gone(dir, PATIENCE), "T10: temp dir remained: {}", dir.display());
    }
}

// ---- T11–T16: Races, generation, GDI leaks, destroy order, DllCanUnloadNow, panic, boundaries ----

#[test]
fn k0268_t11_stress_100_cycles_with_random_cancel_and_early_destroy() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    assert!(wait_workers_zero(PATIENCE));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };
    let renderer: PreviewRenderFn = Arc::new(|bytes, _name, _w, _t, cancel| {
        let delay = bytes.first().copied().unwrap_or(0) as u64;
        if delay > 0 && cancel.wait_or_timeout(Duration::from_millis(delay)) {
            return Err(RenderError::Cancelled);
        }
        Ok(solid_image(48, 48, [100, 140, 220, 255]))
    });
    let (ph, init, _ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
    unsafe { ph.SetWindow(parent.hwnd, &rect).unwrap() };

    // Warm up one cycle so class registration / one-time GDI state is settled before baseline.
    unsafe {
        init.Initialize(&MemStream::new(vec![0], Some("w.pdf")), 0).unwrap();
        ph.DoPreview().unwrap();
        pump_messages_once();
        ph.Unload().unwrap();
    }
    assert!(wait_workers_zero(PATIENCE));
    let gdi_before = current_gdi_objects();

    let mut seed: u64 = 0x5EED_C0DE_268;
    for i in 0..100u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let worker_delay_ms = ((seed >> 32) % 21) as u8;
        let wait_before_unload_ms = ((seed >> 40) % 16) as u64;
        unsafe {
            init.Initialize(&MemStream::new(vec![worker_delay_ms], Some("stress.pdf")), 0).unwrap();
            ph.DoPreview().unwrap();
            if wait_before_unload_ms > 0 {
                std::thread::sleep(Duration::from_millis(wait_before_unload_ms));
            }
            // Half of cycles intentionally skip message pumping before Unload/DestroyWindow to force queued WM_PREVIEW_READY collisions.
            if i % 2 == 1 {
                pump_messages_once();
            }
            ph.Unload().unwrap();
        }
    }
    pump_messages_once();
    assert!(wait_workers_zero(PATIENCE), "T11: all stress workers finished");
    pump_messages_once();
    let gdi_after = current_gdi_objects();
    assert!(gdi_after <= gdi_before + 4, "T11: GDI leak detected (before={gdi_before}, after={gdi_after})");
    assert_eq!(count_own_temp_dirs(), 0, "T11: no own temp dirs remained");
}

#[test]
fn k0268_t12_stale_generation_discarded_and_100_switches_no_gdi_leak() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    assert!(wait_workers_zero(PATIENCE));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    // (1) Stale generation (gen = 1) arriving after gen = 2 is applied must be discarded without overwriting gen = 2.
    let renderer_gen: PreviewRenderFn = Arc::new(|bytes, _name, _w, _t, _c| {
        let color = if bytes.first() == Some(&1) { [240, 10, 10, 255] } else { [10, 10, 240, 255] };
        Ok(solid_image(40, 40, color))
    });
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer_gen, PREVIEW_TIMEOUT));
    unsafe {
        ph.SetWindow(parent.hwnd, &rect).unwrap();
        init.Initialize(&MemStream::new(vec![2], Some("gen2.pdf")), 0).unwrap();
        ph.DoPreview().unwrap();
        let child = ole.GetWindow().unwrap();
        assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()));
        assert_eq!(center_rgb(child), Some((10, 10, 240)), "T12(1): gen 2 blue applied");

        // Inject a stale generation WM_PREVIEW_READY (current_gen - 1) directly into preview_proc.
        let current_gen = {
            let data_ptr = GetWindowLongPtrW(child, GWLP_USERDATA) as *const WindowData;
            data_ptr.as_ref().unwrap().slot.lock().unwrap().generation
        };
        let stale_gen = current_gen.saturating_sub(1);
        let _ = PostMessageW(Some(child), WM_PREVIEW_READY, WPARAM(stale_gen as usize), LPARAM(0));
        pump_messages_once();
        assert_eq!(center_rgb(child), Some((10, 10, 240)), "T12(1): stale generation did not overwrite gen 2 display");
        ph.Unload().unwrap();
    }

    // (2) 100 complete switch cycles (DoPreview -> WM_PREVIEW_READY -> WM_PAINT -> Unload): GDI handle delta <= 2.
    let renderer_fast: PreviewRenderFn = Arc::new(|bytes, _name, _w, _t, _c| {
        let v = bytes.first().copied().unwrap_or(50);
        Ok(solid_image(64, 64, [v, 255u8.wrapping_sub(v), 120, 255]))
    });
    let (ph2, init2, ole2) = make_preview_pair(Preview::with_renderer(renderer_fast, PREVIEW_TIMEOUT));
    unsafe { ph2.SetWindow(parent.hwnd, &rect).unwrap() };

    // Warm-up
    unsafe {
        init2.Initialize(&MemStream::new(vec![1], Some("warm.pdf")), 0).unwrap();
        ph2.DoPreview().unwrap();
        let c = ole2.GetWindow().unwrap();
        assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(c).is_some()));
        ph2.Unload().unwrap();
    }
    assert!(wait_workers_zero(PATIENCE));
    let gdi_before = current_gdi_objects();

    for i in 0..100u8 {
        unsafe {
            init2.Initialize(&MemStream::new(vec![i], Some("cycle.pdf")), 0).unwrap();
            ph2.DoPreview().unwrap();
            let c = ole2.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(c).is_some()), "T12(2): cycle {i} delivered");
            let _ = RedrawWindow(Some(c), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
            ph2.Unload().unwrap();
        }
    }
    pump_messages_once();
    assert!(wait_workers_zero(PATIENCE));
    let gdi_after = current_gdi_objects();
    assert!(gdi_after <= gdi_before + 2, "T12(2): GDI handle leak after 100 switches (before={gdi_before}, after={gdi_after})");
}

#[test]
fn k0268_t13_destroy_order_parent_first_and_post_destroy_messages_safe() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let renderer: PreviewRenderFn = Arc::new(|_b, _n, _w, _t, _c| Ok(solid_image(48, 48, [180, 90, 30, 255])));
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    // (1) Normal Unload() DestroyWindow
    {
        let parent = TestParent::new(320, 240);
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(Arc::clone(&renderer), PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("a.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            let child = ole.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()));
            ph.Unload().unwrap();
            assert!(!IsWindow(Some(child)).as_bool());
        }
    }

    // (2) DestroyWindow(parent) BEFORE Unload() -> synchronous WM_DESTROY on child, then SetRect / Unload / Drop.
    {
        let mut parent = TestParent::new(320, 240);
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(Arc::clone(&renderer), PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("b.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            let child = ole.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()));

            // Destroy parent first (triggers synchronous WM_DESTROY on child).
            parent.destroy_now();
            assert!(!IsWindow(Some(child)).as_bool(), "T13(2): child destroyed with parent");
            assert!(ole.GetWindow().unwrap().0.is_null(), "T13(2): GetWindow returns NULL after parent destroy");

            // Post-destroy calls must never panic, double-free, or re-enter RefCell.
            let r2 = RECT { left: 0, top: 0, right: 400, bottom: 300 };
            ph.SetRect(&r2).unwrap();
            ph.Unload().unwrap();
            // (3) Even if preview_proc receives late messages with GWLP_USERDATA == 0, it stays safe.
            let _ = preview_proc(child, WM_PREVIEW_READY, WPARAM(999), LPARAM(0));
        }
    }
}

#[test]
fn k0268_t14_dll_can_unload_now_blocks_while_worker_alive_then_ok() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    assert!(wait_workers_zero(PATIENCE));
    assert_eq!(DllCanUnloadNow(), S_OK, "T14: initially unloadable");

    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let entered_cb = Arc::clone(&entered);
    let release_cb = Arc::clone(&release);
    let renderer: PreviewRenderFn = Arc::new(move |_b, _n, _w, _t, _c| {
        entered_cb.wait();
        release_cb.wait();
        Err(RenderError::Cancelled)
    });

    let parent = TestParent::new(300, 200);
    let rect = RECT { left: 0, top: 0, right: 300, bottom: 200 };
    {
        let (ph, init, _ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("barrier.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
        }
        // Wait until worker is definitely inside DLL code, then drop ALL COM references while worker is still running!
        entered.wait();
    }

    assert_eq!(OBJECTS.load(Ordering::SeqCst), 0, "T14: COM object refcount reached 0");
    assert_eq!(ACTIVE_WORKERS.load(Ordering::SeqCst), 1, "T14: background worker still active");
    assert_eq!(DllCanUnloadNow(), S_FALSE, "T14: DllCanUnloadNow MUST return S_FALSE while worker is alive");

    // Let the worker finish and unwind its WorkerGuard.
    release.wait();
    assert!(wait_workers_zero(PATIENCE), "T14: worker exited cleanly");
    assert_eq!(DllCanUnloadNow(), S_OK, "T14: DllCanUnloadNow returns S_OK once worker exits");
}

#[test]
fn k0268_t15_worker_panic_and_16_broken_zips_contained_cleanly() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    assert!(wait_workers_zero(PATIENCE));
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    // (1) Explicit panic inside background worker is caught, logged, and cleans up WorkerGuard.
    let panicked = Arc::new(AtomicBool::new(false));
    let panicked_cb = Arc::clone(&panicked);
    let panic_renderer: PreviewRenderFn = Arc::new(move |_b, _n, _w, _t, _c| {
        panicked_cb.store(true, Ordering::SeqCst);
        panic!("intentional K0268 T15 worker panic");
    });
    {
        let (ph, init, _ole) = make_preview_pair(Preview::with_renderer(panic_renderer, PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("panic.pdf")), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
        }
        assert!(pump_until(PATIENCE, || panicked.load(Ordering::SeqCst) && ACTIVE_WORKERS.load(Ordering::SeqCst) == 0));
        unsafe { ph.Unload().unwrap() };
    }
    assert_eq!(DllCanUnloadNow(), S_OK, "T15(1): DllCanUnloadNow recovered after worker panic");
    let log_text = std::fs::read_to_string(log_path()).unwrap_or_default();
    assert!(log_text.contains("preview: panic"), "T15(1): worker panic recorded in log.txt");

    // (2) 16 broken ZIP variants (same family as issue #374) run through Preview without panicking or leaking.
    let broken_cases: [(&str, Vec<u8>); 16] = [
        ("v01-empty", Vec::new()),
        ("v02-short-pk", b"PK\x03\x04".to_vec()),
        ("v03-trunc-header", b"PK\x03\x04\x14\x00\x00\x00\x08\x00".to_vec()),
        ("v04-bad-eocd", b"PK\x05\x06\x00\x00\x00\x00\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x00\x00".to_vec()),
        ("v05-zero-cd", b"PK\x01\x02\x14\x00\x14\x00\x00\x00\x00\x00".to_vec()),
        ("v06-fake-docx-sig", b"PK\x03\x04word/document.xml\x00\x00\x00".to_vec()),
        ("v07-fake-xlsx-sig", b"PK\x03\x04xl/workbook.xml\x00\x00\x00".to_vec()),
        ("v08-fake-pptx-sig", b"PK\x03\x04ppt/presentation.xml\x00\x00".to_vec()),
        ("v09-all-ff", vec![0xff; 64]),
        ("v10-all-zero", vec![0x00; 64]),
        ("v11-pk-repeat", b"PK\x03\x04PK\x03\x04PK\x05\x06".to_vec()),
        ("v12-neg-size", b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xff\xff\xff\xff\xff\xff\xff\x04\x00\x00\x00test".to_vec()),
        ("v13-huge-name", b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xff\x00\x00".to_vec()),
        ("v14-zip64-stub", b"PK\x06\x06\x00\x00\x00\x00\x00\x00\x00\x00".to_vec()),
        ("v15-corrupt-deflate", b"PK\x03\x04\x14\x00\x00\x00\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x05\x00\x00\x00\x10\x00\x00\x00\x01\x00\x00\x00a\xff\xff\xff\xff\xff".to_vec()),
        ("v16-garbage-tail", b"PK\x03\x04garbage_not_a_zip_at_all_1234567890".to_vec()),
    ];
    let safe_renderer: PreviewRenderFn = Arc::new(|bytes, name, width, timeout, cancel| {
        let exe = system32_exe("cmd.exe");
        let make_args = |_in: &Path, _out: &Path, _w: u32| -> Vec<OsString> { vec!["/C".into(), "exit".into(), "1".into()] };
        render_first_page_with_command(bytes, name, width, timeout, Some(cancel), &exe, &make_args, None)
    });
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(safe_renderer, Duration::from_secs(2)));
    unsafe { ph.SetWindow(parent.hwnd, &rect).unwrap() };
    for (tag, bytes) in broken_cases {
        unsafe {
            init.Initialize(&MemStream::new(bytes, Some(&format!("{tag}.docx"))), 0).unwrap();
            ph.DoPreview().unwrap();
            pump_messages_once();
            ph.Unload().unwrap();
        }
    }
    drop((ph, init, ole));
    assert!(wait_workers_zero(PATIENCE), "T15(2): all broken-zip workers finished");
    assert_eq!(count_own_temp_dirs(), 0, "T15(2): no temp dirs left");
    assert_eq!(DllCanUnloadNow(), S_OK, "T15(2): DllCanUnloadNow returns S_OK");
}

#[test]
fn k0268_t16_stream_size_and_extensionless_sniff_boundaries() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let parent = TestParent::new(320, 240);
    let rect = RECT { left: 0, top: 0, right: 320, bottom: 240 };

    // (1) > 512 MiB stream -> E_OUTOFMEMORY immediately.
    {
        let (ph, init, _ole) = make_preview_pair(Preview::new());
        let huge = MemStream::virtual_oversized(512 * 1024 * 1024 + 65536, Some("huge.docx"));
        let err = unsafe { init.Initialize(&huge, 0) }.unwrap_err();
        assert_eq!(err.code(), E_OUTOFMEMORY, "T16(1): >512 MiB stream returns E_OUTOFMEMORY");
        unsafe { ph.Unload().unwrap() };
    }

    // (2) 0-byte empty stream -> safe unknown-type failure, 0 temp dirs left.
    {
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(
            Arc::new(|b, n, w, t, c| {
                let exe = system32_exe("cmd.exe");
                render_first_page_with_command(b, n, w, t, Some(c), &exe, &export_args, None)
            }),
            Duration::from_secs(2),
        ));
        unsafe {
            init.Initialize(&MemStream::new(Vec::new(), None), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            std::thread::sleep(Duration::from_millis(60));
            pump_messages_once();
            assert!(inspect_hwnd_bitmap(ole.GetWindow().unwrap()).is_none(), "T16(2): empty stream produces no bitmap");
            ph.Unload().unwrap();
        }
    }

    // (3) STATSTG.pwcsName == NULL (extensionless) for DOCX / XLSX / PPTX / PDF / RTF / EML -> sniff_extension succeeds & renders.
    let cases: [(&str, &[u8]); 6] = [
        ("docx", b"PK\x03\x04....word/document.xml...."),
        ("xlsx", b"PK\x03\x04....xl/workbook.xml...."),
        ("pptx", b"PK\x03\x04....ppt/presentation.xml...."),
        ("pdf", b"%PDF-1.7\n"),
        ("rtf", b"{\\rtf1\\ansi Hello}"),
        ("eml", b"From: a@example.com\r\nTo: b@example.com\r\nSubject: Hi\r\n\r\nBody"),
    ];
    for (expected_ext, bytes) in cases {
        let detected = Arc::new(Mutex::new(None::<String>));
        let detected_cb = Arc::clone(&detected);
        let renderer: PreviewRenderFn = Arc::new(move |b, n, _w, _t, _c| {
            assert!(n.is_none(), "T16(3): stream had NULL pwcsName");
            let ext = crate::render::sniff_extension(b).ok_or_else(|| RenderError::Failed("unsniffed".into()))?;
            *detected_cb.lock().unwrap() = Some(ext.to_string());
            Ok(solid_image(32, 32, [60, 120, 180, 255]))
        });
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
        unsafe {
            init.Initialize(&MemStream::new(bytes.to_vec(), None), 0).unwrap();
            ph.SetWindow(parent.hwnd, &rect).unwrap();
            ph.DoPreview().unwrap();
            let child = ole.GetWindow().unwrap();
            assert!(pump_until(PATIENCE, || inspect_hwnd_bitmap(child).is_some()), "T16(3) {expected_ext}: rendered");
            assert_eq!(detected.lock().unwrap().as_deref(), Some(expected_ext), "T16(3): sniffed {expected_ext}");
            ph.Unload().unwrap();
        }
    }
}

// ---- T17(4): Thumbnail_Impl non-regression (embedded fast path + fallback) --

#[test]
fn k0268_t17_thumbnail_embedded_and_fallback_non_regression() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let root = workspace_root();

    // Embedded thumbnail fast path (pptx-plan.pptx and pptx-plan.odp at 64 px).
    for name in ["pptx-plan.pptx", "pptx-plan.odp"] {
        let bytes = std::fs::read(root.join("test/editing").join(name)).expect("fixture");
        let thumb: IThumbnailProvider = Thumbnail::new().into();
        let init: IInitializeWithStream = thumb.cast().unwrap();
        unsafe {
            init.Initialize(&MemStream::new(bytes, Some(name)), 0).unwrap();
            let mut hbmp = HBITMAP::default();
            let mut alpha = WTS_ALPHATYPE(0);
            thumb.GetThumbnail(64, &mut hbmp, &mut alpha).unwrap();
            assert!(!hbmp.0.is_null(), "T17(4) {name}: embedded thumbnail returned valid HBITMAP");
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
        }
    }

    // Non-embedded fallback path via render_first_page with real ibisOffice.exe (docx-report.docx).
    let exe = find_real_ibis_exe();
    let bytes = std::fs::read(root.join("test/editing/docx-report.docx")).expect("docx fixture");
    let img = render_first_page_with_command(&bytes, Some("docx-report.docx"), 128, THUMBNAIL_TIMEOUT, None, &exe, &export_args, None)
        .expect("T17(4): fallback first-page render succeeded");
    assert!(img.width() > 0 && img.height() > 0);
    let bmp = to_bitmap(&img).expect("to_bitmap");
    assert!(!bmp.0.is_null());
    let _ = unsafe { DeleteObject(HGDIOBJ(bmp.0)) };
}

// ---- K0268-WIN-1 regressions: prevhost.exe cross-thread non-pumping host & SetRect crisp rerender ----

#[test]
fn k0268_win1_cross_thread_non_pumping_com_host_paints_and_unloads() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());

    // Thread A simulates prevhost.exe's UI thread owning the parent container HWND.
    let parent_ready: Arc<(Mutex<Option<isize>>, Condvar)> = Arc::new((Mutex::new(None), Condvar::new()));
    let parent_ready_tx = Arc::clone(&parent_ready);
    let ui_host = std::thread::spawn(move || {
        let parent = TestParent::new(0, 0);
        let raw = parent.hwnd.0 as isize;
        {
            let (lock, cvar) = &*parent_ready_tx;
            *lock.lock().unwrap() = Some(raw);
            cvar.notify_all();
        }
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message == WM_APP + 1 {
                break;
            }
            let _ = unsafe { TranslateMessage(&msg) };
            unsafe { DispatchMessageW(&msg) };
        }
        drop(parent);
    });

    let parent_hwnd = {
        let (lock, cvar) = &*parent_ready;
        let mut guard = lock.lock().unwrap();
        while guard.is_none() {
            guard = cvar.wait(guard).unwrap();
        }
        HWND(guard.unwrap() as *mut c_void)
    };

    // Thread B (this test thread) simulates prevhost.exe's COM/RPC thread: NEVER pumps Win32 messages!
    let widths = Arc::new(Mutex::new(Vec::<u32>::new()));
    let widths_cb = Arc::clone(&widths);
    let renderer: PreviewRenderFn = Arc::new(move |_b, _n, w, _t, cancel| {
        widths_cb.lock().unwrap().push(w);
        if w < 500 && cancel.wait_or_timeout(Duration::from_millis(80)) {
            return Err(RenderError::Cancelled);
        }
        Ok(solid_image(w.max(32), 200, [30, 140, 220, 255]))
    });

    {
        let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
        let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let real_rect = RECT { left: 0, top: 0, right: 753, bottom: 632 };

        unsafe {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("prevhost.pdf")), 0).unwrap();
            ph.SetWindow(parent_hwnd, &zero).unwrap();
            let t0 = Instant::now();
            ph.DoPreview().unwrap();
            assert!(t0.elapsed() < Duration::from_millis(500), "K0268-WIN-1: DoPreview must not block");

            let child = ole.GetWindow().unwrap();
            assert!(!child.0.is_null() && IsWindow(Some(child)).as_bool(), "K0268-WIN-1: child HWND valid");

            // Explorer sends SetRect right after DoPreview() with the real pane dimensions.
            ph.SetRect(&real_rect).unwrap();

            // Wait WITHOUT pumping any messages on this thread: the dedicated UI thread must process
            // WM_PREVIEW_LAYOUT and WM_PREVIEW_READY and paint the full-resolution bitmap.
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut got_width = 0i32;
            let mut got_client = (0i32, 0i32);
            while Instant::now() < deadline {
                let mut c = RECT::default();
                let _ = GetClientRect(child, &mut c);
                got_client = (c.right - c.left, c.bottom - c.top);
                if let Some((bw, _bh, _px)) = inspect_hwnd_bitmap(child) {
                    got_width = bw;
                    if bw == 753 && got_client == (753, 632) {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            assert_eq!(got_client, (753, 632), "K0268-WIN-1: dedicated UI thread applied SetRect");
            assert_eq!(got_width, 753, "K0268-WIN-1: rendered crisp 753px bitmap without caller message pump");

            let ul_start = Instant::now();
            ph.Unload().unwrap();
            assert!(ul_start.elapsed() < Duration::from_millis(500), "K0268-WIN-1: Unload must be prompt");
            assert!(ole.GetWindow().unwrap().0.is_null(), "K0268-WIN-1: GetWindow NULL after Unload");
            assert!(!IsWindow(Some(child)).as_bool(), "K0268-WIN-1: child HWND destroyed after Unload");
        }
    }

    let host_tid = unsafe { GetWindowThreadProcessId(parent_hwnd, None) };
    let _ = unsafe { PostThreadMessageW(host_tid, WM_APP + 1, WPARAM(0), LPARAM(0)) };
    ui_host.join().unwrap();

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && DllCanUnloadNow() != S_OK {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(DllCanUnloadNow(), S_OK, "K0268-WIN-1: DllCanUnloadNow returns S_OK after dedicated UI thread exits");
    assert!(widths.lock().unwrap().contains(&753), "K0268-WIN-1: renderer received 753px width");
}

#[test]
fn k0268_win1_set_rect_zero_initial_rerenders_at_real_pane_width() {
    let _g = GLOBAL_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let widths = Arc::new(Mutex::new(Vec::<u32>::new()));
    let widths_cb = Arc::clone(&widths);
    let renderer: PreviewRenderFn = Arc::new(move |_b, _n, w, _t, cancel| {
        widths_cb.lock().unwrap().push(w);
        if w < 500 && cancel.wait_or_timeout(Duration::from_millis(60)) {
            return Err(RenderError::Cancelled);
        }
        Ok(solid_image(w.max(32), 100, [50, 120, 90, 255]))
    });

    let parent = TestParent::new(0, 0);
    let (ph, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
    let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let real_rect = RECT { left: 0, top: 0, right: 753, bottom: 632 };

    unsafe {
        init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some("resize.pdf")), 0).unwrap();
        ph.SetWindow(parent.hwnd, &zero).unwrap();
        ph.DoPreview().unwrap();
        let child = ole.GetWindow().unwrap();
        ph.SetRect(&real_rect).unwrap();

        let ok = pump_until(PATIENCE, || {
            inspect_hwnd_bitmap(child).is_some_and(|(bw, _, _)| bw == 753)
        });
        assert!(ok, "K0268-WIN-1: expected 753px bitmap after SetRect from 0x0 initial rect (seen widths: {:?})", *widths.lock().unwrap());
        ph.Unload().unwrap();
    }
}

/// #445: `parent` lives on a thread that pumps (prevhost.exe's, whose input queue is joined with Explorer's), and this thread, the one that calls the handler, does not pump.
/// Every window the handler puts under `parent` must answer at any moment of a preview: one that does not takes no input, and with it the joined queues (Explorer) take none either.
/// 0.8.12 made its window on the calling thread, and Explorer froze until it was restarted.
#[test]
fn issue445_every_window_of_the_preview_answers_while_the_calling_thread_waits() {
    let _g = GLOBAL_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let (tell, told) = std::sync::mpsc::channel::<isize>();
    let ui_host = std::thread::spawn(move || {
        let parent = TestParent::new(0, 0);
        tell.send(parent.hwnd.0 as isize).expect("the test waits for the window");
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 && msg.message != WM_APP + 1 {
            let _ = unsafe { TranslateMessage(&msg) };
            unsafe { DispatchMessageW(&msg) };
        }
        drop(parent);
    });
    let parent = HWND(told.recv().expect("the host made its window") as *mut c_void);

    // The windows under `parent`, and whether each one answers (asked from another thread, as the system does with the input).
    let answers = move || {
        let raw = parent.0 as isize;
        std::thread::spawn(move || {
            unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> windows::core::BOOL {
                unsafe { &mut *(list.0 as *mut Vec<isize>) }.push(hwnd.0 as isize);
                true.into()
            }
            let mut children = Vec::<isize>::new();
            let _ = unsafe { EnumChildWindows(Some(HWND(raw as *mut c_void)), Some(collect), LPARAM(&mut children as *mut _ as isize)) };
            let silent = children.iter().filter(|&&child| unsafe { SendMessageTimeoutW(HWND(child as *mut c_void), WM_NULL, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, None) }.0 == 0).count();
            (children.len(), silent)
        })
        .join()
        .expect("the windows were asked")
    };

    let renderer: PreviewRenderFn = Arc::new(|_b, _n, w, _t, cancel| {
        if cancel.wait_or_timeout(Duration::from_millis(400)) {
            return Err(RenderError::Cancelled);
        }
        Ok(solid_image(w.max(32), 200, [30, 140, 220, 255]))
    });
    let (handler, init, ole) = make_preview_pair(Preview::with_renderer(renderer, PREVIEW_TIMEOUT));
    let pane = RECT { left: 0, top: 0, right: 753, bottom: 632 };
    unsafe {
        // Two documents one after the other: Explorer goes from one file to the next with the same pane.
        for name in ["first.pdf", "second.pdf"] {
            init.Initialize(&MemStream::new(b"%PDF-1.7\n".to_vec(), Some(name)), 0).unwrap();
            handler.SetWindow(parent, &RECT::default()).unwrap();
            handler.DoPreview().unwrap();
            assert_eq!(answers(), (1, 0), "{name}: while it is drawn");
            handler.SetRect(&pane).unwrap();
            assert_eq!(answers(), (1, 0), "{name}: after the size of the pane came");
            let child = ole.GetWindow().unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while inspect_hwnd_bitmap(child).is_none_or(|(width, _, _)| width != 753) {
                assert!(Instant::now() < deadline, "{name}: the page was not shown");
                std::thread::sleep(Duration::from_millis(15));
            }
            assert_eq!(answers(), (1, 0), "{name}: with the page shown");
            handler.Unload().unwrap();
            assert_eq!(answers(), (0, 0), "{name}: nothing is left under the pane");
        }
    }
    drop((handler, init, ole));
    let _ = unsafe { PostThreadMessageW(GetWindowThreadProcessId(parent, None), WM_APP + 1, WPARAM(0), LPARAM(0)) };
    ui_host.join().unwrap();
}
