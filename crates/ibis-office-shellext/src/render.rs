// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The first page of a file as a picture: the bytes go to a temporary file, `ibisOffice.exe` draws it, the PNG is read back.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Gdi::{CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

/// The extensions of the formats the exe draws (without the dot), for the type a stream's name gives.
pub const KNOWN: &[&str] = &["docx", "docm", "dotx", "xlsx", "xlsm", "xltx", "pptx", "pptm", "potx", "ppsx", "odt", "ods", "odp", "rtf", "md", "markdown", "txt", "csv", "pdf", "xps", "oxps", "ofd", "xdw"];

/// The extension (lower case, no dot) of a file name, when it is one the exe draws.
pub fn extension_of(name: &str) -> Option<String> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    KNOWN.contains(&ext.as_str()).then_some(ext)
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
fn work_base() -> PathBuf {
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

/// OOXML: the package's thumbnail relationship (`docProps/thumbnail.jpeg`).
fn ooxml_thumbnail(bytes: &[u8]) -> Option<image::RgbaImage> {
    let package = ibis_ooxml::package::Package::open(bytes.to_vec()).ok()?;
    let relationship = package.relationships("").ok()?.into_iter().find(|r| r.kind.ends_with("/metadata/thumbnail"))?;
    let part = relationship.target_part("")?;
    image::load_from_memory(&package.read(&part).ok()?).ok().map(|i| i.to_rgba8())
}

/// OpenDocument (odt, ods, odp): `Thumbnails/thumbnail.png` of the package (a ZIP; the format's fixed name).
fn odf_thumbnail(bytes: &[u8]) -> Option<image::RgbaImage> {
    let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(bytes)).ok()?;
    let entry = archive.entries().iter().find(|e| e.name == "Thumbnails/thumbnail.png")?;
    image::load_from_memory(&archive.read(entry).ok()?).ok().map(|i| i.to_rgba8())
}

/// The picture an Office Open XML or OpenDocument file carries of its first page (the package's thumbnail relationship: `docProps/thumbnail.jpeg`, which PowerPoint saves with "save
/// preview picture"), for a thumbnail of `width` pixels: it is used when its larger side is at least `width` (shrunk to `width`), else `None` and the page is drawn.
/// Office's own thumbnail provider hands this over (10 ms against the 0.3 s of the drawing, K0114 Y8).
pub fn embedded_thumbnail(bytes: &[u8], width: u32) -> Option<image::RgbaImage> {
    let picture = ooxml_thumbnail(bytes).or_else(|| odf_thumbnail(bytes))?;
    let longer = picture.width().max(picture.height());
    if width == 0 || longer < width {
        return None;
    }
    if longer == width {
        return Some(picture);
    }
    let (w, h) = ((picture.width() as u64 * width as u64 / longer as u64).max(1) as u32, (picture.height() as u64 * width as u64 / longer as u64).max(1) as u32);
    Some(image::imageops::resize(&picture, w, h, image::imageops::FilterType::Triangle))
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// The first page of the file `bytes` (named `name_hint`, when the stream says), drawn `width` pixels wide, within `timeout`. RGBA.
pub fn render_first_page(bytes: &[u8], name_hint: Option<&str>, width: u32, timeout: Duration) -> Result<image::RgbaImage, String> {
    let exe = exe_path().ok_or("ibisOffice.exe is not found")?;
    let ext = name_hint.and_then(extension_of).or_else(|| sniff_extension(bytes).map(str::to_string)).ok_or("the type of the file is not known")?;
    let dir = work_base().join(format!("{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        let input = dir.join(format!("input.{ext}"));
        std::fs::write(&input, bytes).map_err(|e| e.to_string())?;
        run_export(&exe, &input, &dir, width, timeout)?;
        let png = std::fs::read(dir.join("input-01.png")).map_err(|e| e.to_string())?;
        image::load_from_memory_with_format(&png, image::ImageFormat::Png).map(|i| i.to_rgba8()).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Run `exe --export png ...` and wait for it; past `timeout` the process is killed (and waited for, so none is left).
fn run_export(exe: &Path, input: &Path, out_dir: &Path, width: u32, timeout: Duration) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = std::process::Command::new(exe)
        .args(["--export", "png", "--range", "1", "--width", &width.to_string(), "--out-dir"])
        .arg(out_dir)
        .arg(input)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("ibisOffice.exe ended with {status}")),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ibisOffice.exe took too long".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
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
}
