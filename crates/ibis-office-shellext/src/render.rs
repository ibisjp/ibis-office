// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first page of a file as a picture: the bytes go to a temporary file, `ibisOffice.exe` draws it, the PNG is read back.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Gdi::{CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

/// The extension (lower case, no dot) of a file name, when it is one the exe draws (`ibis_formats::document_types::draws_first_page`, K0185).
pub fn extension_of(name: &str) -> Option<String> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    ibis_formats::document_types::draws_first_page(&ext).then_some(ext)
}

/// The type of an Office Open XML package without a name: the folder its parts are in.
pub fn sniff_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 4 {
        return None;
    }
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    if bytes.starts_with(b"%PDF") {
        Some("pdf")
    } else if bytes.starts_with(b"{\\rtf") {
        Some("rtf")
    } else if bytes.starts_with(b"PK") {
        if has(b"ppt/presentation.xml") {
            Some("pptx")
        } else if has(b"xl/workbook.xml") {
            Some("xlsx")
        } else if has(b"word/document.xml") {
            Some("docx")
        } else {
            None
        }
    } else if ibis_formats::eml::sniff(bytes) {
        Some(ibis_formats::document_types::EXT_EML)
    } else {
        None
    }
}

/// Where the DLL is (set when it is loaded).
pub(crate) static MODULE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The path of the DLL itself.
pub fn dll_path() -> Option<PathBuf> {
    let module = HMODULE(MODULE.load(Ordering::Relaxed) as *mut _);
    let mut buffer = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    (n > 0 && n < buffer.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..n])))
}

/// `ibisOffice.exe`: where the registration says (`HKCU\Software\ibisOffice\ShellExt`, `Exe`), else next to the DLL, else in its folder above.
pub fn exe_path() -> Option<PathBuf> {
    if let Some(path) = crate::register::registered_exe().filter(|p| p.exists()) {
        return Some(path);
    }
    let dll = dll_path()?;
    let dir = dll.parent()?;
    [dir.join("ibisOffice.exe"), dir.parent()?.join("ibisOffice.exe")].into_iter().find(|p| p.exists())
}

/// `%USERPROFILE%\AppData\LocalLow\ibisOffice-shellext`: the one place a low-integrity process (the preview host) may write, so the work files
/// and the log are here (a thumbnail host writes here too).
pub(crate) fn work_base() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).and_then(|p| Some(p.parent()?.join("LocalLow"))).unwrap_or_else(std::env::temp_dir);
    base.join("ibisOffice-shellext")
}

/// Append a line to `%LOCALAPPDATA%Low\ibisOffice-shellext\log.txt` (under LocalLow; what failed, for the one who looks into a blank thumbnail or preview; it is cut at 256 KB).
pub fn log(message: &str) {
    use std::io::Write;
    let dir = work_base();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("log.txt");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {message}", std::process::id());
    }
}

/// The bytes of the picture an Office Open XML package carries of its first page (`docProps/thumbnail.jpeg`, the package's thumbnail relationship).
fn ooxml_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let package = ibis_ooxml::package::Package::open(bytes.to_vec()).ok()?;
    let relationship = package.relationships("").ok()?.into_iter().find(|r| r.kind.ends_with("/metadata/thumbnail"))?;
    let part = relationship.target_part("")?;
    package.read(&part).ok()
}

/// OpenDocument (odt, ods, odp): `Thumbnails/thumbnail.png` of the package (a ZIP; the format's fixed name).
fn odf_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(bytes)).ok()?;
    let entry = archive.entries().iter().find(|e| e.name == "Thumbnails/thumbnail.png")?;
    archive.read(entry).ok()
}

/// The picture an Office Open XML or OpenDocument file carries of its first page (the package's thumbnail relationship: `docProps/thumbnail.jpeg`, which PowerPoint saves with "save
/// preview picture"), for a thumbnail of `width` pixels: it is used when its larger side is at least `width`, else `None` and the page is drawn. It is read at the size of the thumbnail (the
/// app's one way to read a picture: shrunk while it is read, `ibis_pixels::read_at`), after its declared size is inside the one limit. Office's own thumbnail provider hands this over (10 ms
/// against the 0.3 s of the drawing, K0114 Y8).
pub fn embedded_thumbnail(bytes: &[u8], width: u32) -> Option<image::RgbaImage> {
    let picture = ooxml_thumbnail(bytes).or_else(|| odf_thumbnail(bytes))?;
    // The one gate (K0298: one over the limit that its data can fill is read shrunk, `read_at`).
    let (w, h) = ibis_ooxml::image_limit::readable_size(&picture)?;
    let longer = w.max(h);
    if width == 0 || longer < width {
        return None;
    }
    if longer == width {
        return ibis_pixels::read_at(&picture, None).ok();
    }
    // The longer side becomes `width`, the shape is kept.
    let target = ((w as u64 * width as u64 / longer as u64).max(1) as u32, (h as u64 * width as u64 / longer as u64).max(1) as u32);
    ibis_pixels::read_at(&picture, Some(target)).ok()
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Cooperative cancellation signal shared between the STA preview handler and a background render worker (K0268 D3).
/// Waking via `Condvar` lets the worker terminate the child process within milliseconds of `Unload()` / `Initialize()` / `Drop`.
#[derive(Clone, Default)]
pub(crate) struct CancelToken {
    inner: Arc<(Mutex<bool>, Condvar)>,
}

impl CancelToken {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn cancel(&self) {
        let (lock, cvar) = &*self.inner;
        let mut cancelled = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !*cancelled {
            *cancelled = true;
            cvar.notify_all();
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        let (lock, _) = &*self.inner;
        *lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wait up to `duration` or return immediately as soon as `cancel()` is called.
    pub(crate) fn wait_or_timeout(&self, duration: Duration) -> bool {
        let (lock, cvar) = &*self.inner;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *guard {
            return true;
        }
        let (guard, _) = cvar.wait_timeout(guard, duration).unwrap_or_else(|e| e.into_inner());
        *guard
    }
}

/// Failure kind for a first-page render request: cancellation is expected on tab/file switches and is not logged as an error.
#[derive(Debug)]
pub(crate) enum RenderError {
    Cancelled,
    Failed(String),
}

/// RAII temporary work directory guard: always removes the directory on normal return, error, cancellation, or panic (K0268 D6/D8).
/// Always declare `TempDirGuard` BEFORE `ChildGuard` so Rust drops `ChildGuard` (`kill()` + `wait()`) before `remove_dir_all`.
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// RAII child process guard: ensures `kill()` + `wait()` always complete before `TempDirGuard` removes the work directory (K0268 D6/D8).
struct ChildGuard {
    child: Option<std::process::Child>,
}

impl ChildGuard {
    fn new(child: std::process::Child) -> Self {
        Self { child: Some(child) }
    }

    fn as_mut(&mut self) -> &mut std::process::Child {
        self.child.as_mut().expect("child present until finished or dropped")
    }

    fn mark_exited(&mut self) {
        self.child = None;
    }

    fn kill_and_wait(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_and_wait();
    }
}

/// The first page of the file `bytes` (named `name_hint`, when the stream says), drawn `width` pixels wide, within `timeout`. RGBA.
pub fn render_first_page(bytes: &[u8], name_hint: Option<&str>, width: u32, timeout: Duration) -> Result<image::RgbaImage, String> {
    match render_first_page_with_cancel(bytes, name_hint, width, timeout, None) {
        Ok(image) => Ok(image),
        Err(RenderError::Cancelled) => Err("cancelled".into()),
        Err(RenderError::Failed(msg)) => Err(msg),
    }
}

/// Cancellable first-page rendering shared by the thumbnail provider (`cancel = None`) and the async preview worker (`cancel = Some(...)`).
pub(crate) fn render_first_page_with_cancel(
    bytes: &[u8],
    name_hint: Option<&str>,
    width: u32,
    timeout: Duration,
    cancel: Option<&CancelToken>,
) -> Result<image::RgbaImage, RenderError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    let exe = exe_path().ok_or_else(|| RenderError::Failed("ibisOffice.exe is not found".into()))?;
    render_first_page_with_command(bytes, name_hint, width, timeout, cancel, &exe, &export_args, None)
}

/// Single implementation of temporary directory creation, subprocess execution, cancellation/timeout termination, PNG read-back, and guaranteed cleanup.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_first_page_with_command(
    bytes: &[u8],
    name_hint: Option<&str>,
    width: u32,
    timeout: Duration,
    cancel: Option<&CancelToken>,
    exe: &Path,
    make_args: &dyn Fn(&Path, &Path, u32) -> Vec<OsString>,
    on_spawn_pid: Option<&dyn Fn(u32, &Path)>,
) -> Result<image::RgbaImage, RenderError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    let ext = name_hint
        .and_then(extension_of)
        .or_else(|| sniff_extension(bytes).map(str::to_string))
        .ok_or_else(|| RenderError::Failed("the type of the file is not known".into()))?;
    let dir = work_base().join(format!("{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).map_err(|e| RenderError::Failed(e.to_string()))?;
    let _dir_guard = TempDirGuard(dir.clone());

    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    let input = dir.join(format!("input.{ext}"));
    std::fs::write(&input, bytes).map_err(|e| RenderError::Failed(e.to_string()))?;
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    let args = make_args(&input, &dir, width);
    run_export_with_cancel(exe, &args, &dir, timeout, cancel, on_spawn_pid)?;
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    let png = std::fs::read(dir.join("input-01.png")).map_err(|e| RenderError::Failed(e.to_string()))?;
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(RenderError::Cancelled);
    }
    image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .map_err(|e| RenderError::Failed(e.to_string()))
}

/// Command-line arguments handed to `ibisOffice.exe` for offline first-page PNG rendering (K0260 T21).
/// Never passes any flag that enables external network fetching.
pub fn export_args(input: &Path, out_dir: &Path, width: u32) -> Vec<OsString> {
    vec![
        "--export".into(),
        "png".into(),
        "--range".into(),
        "1".into(),
        "--width".into(),
        width.to_string().into(),
        "--out-dir".into(),
        out_dir.as_os_str().to_os_string(),
        input.as_os_str().to_os_string(),
    ]
}

/// Run `exe` with `args` and wait for it; on cancellation or `timeout`, the process is immediately killed and waited for
/// before returning (and before `TempDirGuard` removes `out_dir`, preventing Windows sharing violations).
fn run_export_with_cancel(
    exe: &Path,
    args: &[OsString],
    out_dir: &Path,
    timeout: Duration,
    cancel: Option<&CancelToken>,
    on_spawn_pid: Option<&dyn Fn(u32, &Path)>,
) -> Result<(), RenderError> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    // Keep the child's working directory on the executable's own folder (never a transient LocalLow work dir).
    if let Some(exe_dir) = exe.parent().filter(|p| !p.as_os_str().is_empty() && p.is_dir()) {
        cmd.current_dir(exe_dir);
    }
    let child = cmd
        .spawn()
        .map_err(|e| RenderError::Failed(format!("{}: {e}", exe.display())))?;
    let pid = child.id();
    let mut guard = ChildGuard::new(child);
    if let Some(cb) = on_spawn_pid {
        cb(pid, out_dir);
    }
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            guard.kill_and_wait();
            return Err(RenderError::Cancelled);
        }
        match guard.as_mut().try_wait() {
            Ok(Some(status)) => {
                guard.mark_exited();
                return if status.success() {
                    Ok(())
                } else {
                    Err(RenderError::Failed(format!("ibisOffice.exe ended with {status}")))
                };
            }
            Ok(None) if Instant::now() >= deadline => {
                guard.kill_and_wait();
                return Err(RenderError::Failed("ibisOffice.exe took too long".into()));
            }
            Ok(None) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let step = remaining.min(Duration::from_millis(15));
                if let Some(token) = cancel {
                    if token.wait_or_timeout(step) {
                        guard.kill_and_wait();
                        return Err(RenderError::Cancelled);
                    }
                } else {
                    std::thread::sleep(step);
                }
            }
            Err(e) => {
                guard.kill_and_wait();
                return Err(RenderError::Failed(e.to_string()));
            }
        }
    }
}

/// A 32-bit bitmap of the picture (premultiplied; the pages are opaque), for the thumbnail and the preview to hand over.
pub fn to_bitmap(image: &image::RgbaImage) -> Result<HBITMAP, String> {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.map_err(|e| e.to_string())?;
    if bits.is_null() {
        return Err("no bitmap memory".into());
    }
    let target = unsafe { std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize) };
    for (to, from) in target.chunks_exact_mut(4).zip(image.pixels()) {
        let a = from.0[3] as u32;
        let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        to.copy_from_slice(&[pm(from.0[2]), pm(from.0[1]), pm(from.0[0]), from.0[3]]);
    }
    Ok(bitmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_follows_the_name() {
        assert_eq!(extension_of("C:\\a\\Report.PPTX").as_deref(), Some("pptx"));
        assert_eq!(extension_of("notes.md").as_deref(), Some("md"));
        assert_eq!(extension_of("archive.zip"), None);
        assert_eq!(extension_of("noext"), None);
    }

    #[test]
    fn sniff_reads_the_package() {
        assert_eq!(sniff_extension(b"PK\x03\x04....ppt/presentation.xml...."), Some("pptx"));
        assert_eq!(sniff_extension(b"PK\x03\x04....word/document.xml"), Some("docx"));
        assert_eq!(sniff_extension(b"PK\x03\x04....xl/workbook.xml"), Some("xlsx"));
        assert_eq!(sniff_extension(b"%PDF-1.7"), Some("pdf"));
        assert_eq!(sniff_extension(b"plain text"), None);
    }

    #[test]
    fn a_file_without_a_picture_of_its_page_has_none_to_hand_over() {
        assert!(embedded_thumbnail(b"not a package", 256).is_none());
        assert!(embedded_thumbnail(&[], 256).is_none());
    }

    #[test]
    fn the_pictures_the_files_carry_are_handed_over_when_big_enough() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
        // A presentation of each family: OOXML (docProps/thumbnail.jpeg) and OpenDocument (Thumbnails/thumbnail.png).
        for name in ["pptx-plan.pptx", "pptx-plan.odp"] {
            let bytes = std::fs::read(root.join(name)).expect("a test file");
            let small = embedded_thumbnail(&bytes, 64).unwrap_or_else(|| panic!("{name}: a picture for 64 px"));
            assert_eq!(small.width().max(small.height()), 64, "{name}: shrunk to the width asked");
            assert!(embedded_thumbnail(&bytes, 4096).is_none(), "{name}: too small for 4096 px: the page is drawn");
        }
    }

    #[test]
    fn bitmap_is_made_from_the_picture() {
        let mut image = image::RgbaImage::new(3, 2);
        for p in image.pixels_mut() {
            *p = image::Rgba([10, 20, 30, 255]);
        }
        assert!(to_bitmap(&image).is_ok());
    }

    /// K0260 T21: `extension_of` recognizes `.eml`/`.EML`, `sniff_extension` detects extensionless
    /// RFC 5322 streams, and `export_args` runs offline `--export png --range 1` without enabling network fetches.
    #[test]
    fn eml_t21_shellext_render_extension_and_offline_flag() {
        assert_eq!(extension_of("mail.eml").as_deref(), Some("eml"));
        assert_eq!(extension_of("C:\\inbox\\MAIL.EML").as_deref(), Some("eml"));
        let rfc5322 = b"From: alice@example.com\r\nTo: bob@example.com\r\nSubject: Hello\r\n\r\nBody";
        assert_eq!(sniff_extension(rfc5322), Some("eml"));

        let args: Vec<String> = export_args(Path::new("C:\\work\\input.eml"), Path::new("C:\\work"), 256)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, vec!["--export", "png", "--range", "1", "--width", "256", "--out-dir", "C:\\work", "C:\\work\\input.eml"]);
        assert!(!args.iter().any(|a| a.contains("external") || a.contains("network") || a.contains("fetch")));
    }
}
