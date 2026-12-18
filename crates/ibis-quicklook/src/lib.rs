// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The entry of ibisOffice's Quick Look extensions (K0068 iOS, K0069 Mac; the design is `tasks/doc/test-design/K0068-K0069.md`).
//!
//! An extension runs in a process of its own with a small memory limit (about 120 MB on iOS) and cannot start the app's executable (the sandbox refuses it), so the
//! extension links this static library and the first page of the file is drawn in its own process, as a PDF the OS shows (`QLPreviewReply` with a PDF; the thumbnail is
//! the same page made small). What this crate decides, and tests without the renderer:
//!
//! * the input is bounded: on iOS (120 MB extension cap, K0068) a text table or Markdown is read only as far as 1 MiB and a binary file over 20 MiB is not read at all;
//!   on macOS (K0253) the default bounds are raised to 4 MiB text and 256 MiB binary (larger binaries still show a card saying the file is large);
//! * nothing the renderer does may take the extension down: a panic is caught and becomes a status (a card for the user), as does a file that cannot be read;
//! * the remaining memory is looked at before drawing (`ibis_ql_memory_ok`, iOS' `os_proc_available_memory`);
//! * the downloaded fonts (the setup's, 26 MB each) are not read: the renderer is told so (`Request::read_downloaded_fonts` is false).
//!
//! The drawing itself is a function the extension's start registers (`set_renderer`): the one that lays a page out and writes the PDF is in the app's export code, which
//! is being moved out of the window's crate so that this library can link it without the editor.
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod big_blocks;
/// The process's big blocks go back to the system when freed (`big_blocks`): what a drawing's peak took does not stay in the footprint for the next request.
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[global_allocator]
static ALLOCATOR: big_blocks::BigBlocks = big_blocks::BigBlocks;

use std::ffi::{CStr, c_char};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

/// The bounds of the input, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// A text file (tsv, md...) is read as far as this.
    pub text: u64,
    /// A binary file (xlsb, ODF, xps, xdw...) over this is not read.
    pub binary: u64,
}

impl Limits {
    /// Default bounds on iOS (kept small for iOS's ~120 MiB Quick Look extension memory limit; K0068).
    pub const IOS: Self = Self { text: 1 << 20, binary: 20 << 20 };
    /// Default bounds on macOS (K0253: accepts large presentations such as 37 MB `.odp` while keeping finite bounds and truncating 11 MiB+ text).
    pub const MACOS: Self = Self { text: 4 << 20, binary: 256 << 20 };
}

impl Default for Limits {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MACOS
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::IOS
        }
    }
}

/// How the end of a file's name says it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputClass {
    /// Plain text: cut where the limit is.
    Text,
    /// A package or a binary format: whole or nothing.
    Binary,
}

/// The class of the file name `ext` (no dot, any case), from the single extension table (K0189 T21).
pub fn classify(ext: &str) -> InputClass {
    if ibis_doc_model::document_types::is_text_quicklook_extension(ext) {
        InputClass::Text
    } else {
        InputClass::Binary
    }
}

/// What to do with a file of `size` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Read it, up to `cut` bytes (all of it when `None`).
    Read { cut: Option<u64> },
    /// Too large to read at all.
    TooLarge,
}

pub fn judge(ext: &str, size: u64, limits: Limits) -> Verdict {
    match classify(ext) {
        InputClass::Text => Verdict::Read { cut: (size > limits.text).then_some(limits.text) },
        InputClass::Binary if size > limits.binary => Verdict::TooLarge,
        InputClass::Binary => Verdict::Read { cut: None },
    }
}

/// What came of a request: the number the C interface returns (the extension draws a card from it, with the format's name and the reason).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Status {
    Ok = 0,
    /// A binary file over the limit.
    TooLarge = 1,
    /// There is no renderer for the file, or the file is of no format ibisOffice reads.
    Unsupported = 2,
    /// The file could not be read or drawn (damaged, password...).
    Failed = 3,
    /// The system has too little memory left to draw it.
    LowMemory = 4,
    /// The drawing panicked (caught).
    Panicked = 5,
}

/// The bytes of a file as far as it is read, and whether the end was cut off.
#[derive(Debug)]
pub struct Input {
    pub bytes: Vec<u8>,
    pub cut: bool,
}

/// The file at `path`, bounded by `limits` (a file over the limit is never read whole: only `limit` bytes are asked of the system).
pub fn read_input(path: &Path, limits: Limits) -> Result<Input, Status> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let file = std::fs::File::open(path).map_err(|_| Status::Failed)?;
    let size = file.metadata().map_err(|_| Status::Failed)?.len();
    match judge(ext, size, limits) {
        Verdict::TooLarge => Err(Status::TooLarge),
        Verdict::Read { cut } => {
            let take = cut.unwrap_or(size);
            let mut bytes = Vec::with_capacity(take.min(64 << 20) as usize);
            file.take(take).read_to_end(&mut bytes).map_err(|_| Status::Failed)?;
            Ok(Input { cut: cut.is_some(), bytes })
        }
    }
}

/// What the renderer is asked.
pub struct Request<'a> {
    /// The file's name (its end tells the format).
    pub name: &'a str,
    pub input: &'a Input,
    /// Where the PDF goes.
    pub out: &'a Path,
    /// How many pages from the first are drawn: 0 is every page (the preview), 1 the first only (the thumbnail), N a cap (the preview on an iPhone, which has little memory).
    pub max_pages: u32,
    /// Always false in an extension: the downloaded fonts are not read.
    pub read_downloaded_fonts: bool,
}

pub type Renderer = fn(&Request) -> Status;

static RENDERER: OnceLock<Renderer> = OnceLock::new();

/// The extension's start registers the function that draws (once).
pub fn set_renderer(renderer: Renderer) -> bool {
    RENDERER.set(renderer).is_ok()
}

/// Run `f`; a panic is a status (the extension must not go down).
pub fn guarded(f: impl FnOnce() -> Status + std::panic::UnwindSafe) -> Status {
    std::panic::catch_unwind(f).unwrap_or(Status::Panicked)
}

/// Draw with the registered renderer (`Unsupported` when there is none).
pub fn render_with(request: &Request) -> Status {
    match RENDERER.get() {
        Some(renderer) => renderer(request),
        None => Status::Unsupported,
    }
}

/// The file at `path` as a PDF at `out` (the first `max_pages` pages, 0 for all of them), within `limits`.
pub fn render_pdf(path: &Path, out: &Path, limits: Limits, max_pages: u32) -> Status {
    guarded(|| {
        let input = match read_input(path, limits) {
            Ok(input) => input,
            Err(status) => return status,
        };
        let Some(renderer) = RENDERER.get() else { return Status::Unsupported };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        renderer(&Request { name, input: &input, out, max_pages, read_downloaded_fonts: false })
    })
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn os_proc_available_memory() -> usize;
}

/// Whether at least `needed` bytes of memory are left for the extension (iOS: `os_proc_available_memory`; elsewhere the system does not bound it so: true).
pub fn memory_ok(needed: u64) -> bool {
    #[cfg(target_os = "ios")]
    {
        // The simulator gives 0 (it does not count): taken as not known, so that it can be tried there; a device gives what is left.
        let left = unsafe { os_proc_available_memory() } as u64;
        left == 0 || left >= needed
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = needed;
        true
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
unsafe extern "C" {
    fn mach_task_self() -> u32;
    fn task_info(task: u32, flavor: u32, info: *mut u32, count: *mut u32) -> i32;
}

/// The process's physical footprint in bytes (`phys_footprint` of `TASK_VM_INFO`: the dirty and compressed memory, what the limit of an extension counts); 0 where it is not known.
pub fn footprint() -> u64 {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        const TASK_VM_INFO: u32 = 22;
        // `task_vm_info_data_t`: `phys_footprint` is the 19th 8-byte field (byte 144): virtual_size, region_count + page_size, then 16 counters.
        let mut info = [0u64; 64];
        let mut count = (info.len() * 2) as u32;
        let rc = unsafe { task_info(mach_task_self(), TASK_VM_INFO, info.as_mut_ptr() as *mut u32, &mut count) };
        if rc == 0 && count as usize * 4 >= 152 { info[18] } else { 0 }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        0
    }
}

/// The memory an extension may use in all (iOS: about 120 MB, the design's figure Q6; the system gives the exact remainder on a device, `os_proc_available_memory`).
pub const EXTENSION_LIMIT: u64 = 120 << 20;

static LIMIT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn left_now() -> u64 {
    #[cfg(target_os = "ios")]
    {
        // A device says what is left; the simulator says 0 (it does not count): the limit less the footprint stands in for it.
        let left = unsafe { os_proc_available_memory() } as u64;
        if left > 0 {
            return left.saturating_sub(given_back());
        }
    }
    LIMIT.load(std::sync::atomic::Ordering::Relaxed).saturating_sub(footprint() + given_back())
}

/// What the process used since the guard last gave memory back and has given back to the system already (`big_blocks`): counted as used, as the system allocator's
/// footprint counted it, so that the guard sees a part's peak and not only what the part kept.
fn given_back() -> u64 {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        big_blocks::given_back_since_mark()
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        0
    }
}

/// Gives back to the system what the process has freed and the allocator still holds (it counts in the footprint, which is what the limit of an extension is held against).
fn relieve() {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
        // What the big blocks gave back is the system's again from here.
        big_blocks::mark();
    }
}

/// Bound the process to `limit` bytes of footprint: the readers refuse the parts that do not fit, the parsers stop a tree that would not, and the layout stops when what is left is what
/// the drawing of the pages asked for needs (`ibis_ooxml::memory_guard`); the request ends as `Status::LowMemory` or with the pages laid out so far, instead of the system killing the extension.
pub fn bound_memory(limit: u64) {
    LIMIT.store(limit, std::sync::atomic::Ordering::Relaxed);
    ibis_ooxml::memory_guard::install(left_now, relieve);
}

fn path_of(p: *const c_char) -> Option<std::path::PathBuf> {
    if p.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(p) }.to_str().ok()?;
    Some(std::path::PathBuf::from(s))
}

/// C: the file `path` as a PDF at `out_path` (the first `max_pages` pages; 0 is every page); the `Status` as an integer. A limit of 0 uses the platform default (`Limits::default()`: 4 MiB text / 256 MiB binary on macOS, 1 MiB text / 20 MiB binary on iOS).
///
/// # Safety
/// `path` and `out_path` are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ibis_ql_render_pdf(path: *const c_char, out_path: *const c_char, text_limit: u64, binary_limit: u64, max_pages: u32) -> i32 {
    let (Some(path), Some(out)) = (path_of(path), path_of(out_path)) else { return Status::Failed as i32 };
    let defaults = Limits::default();
    let limits = Limits { text: if text_limit == 0 { defaults.text } else { text_limit }, binary: if binary_limit == 0 { defaults.binary } else { binary_limit } };
    render_pdf(&path, &out, limits, max_pages) as i32
}

/// C: make what the drawing needs of the main thread (macOS: GPUI's platform). Call it on the main thread, once, before the first `ibis_ql_render_pdf`; the drawing then runs on the caller's own
/// thread and does not hold the main queue (K0068 Q07).
#[unsafe(no_mangle)]
pub extern "C" fn ibis_ql_prepare() {
    #[cfg(any(target_os = "macos", windows, target_os = "linux", target_os = "ios"))]
    ibis_office_app::quicklook_prepare();
}

/// C: whether `needed` bytes of memory are left (1) or not (0).
#[unsafe(no_mangle)]
pub extern "C" fn ibis_ql_memory_ok(needed: u64) -> i32 {
    memory_ok(needed) as i32
}

#[cfg(any(target_os = "macos", windows, target_os = "linux", target_os = "ios"))]
fn app_renderer(request: &Request) -> Status {
    match ibis_office_app::quicklook_pdf_of(request.name, &request.input.bytes, request.input.cut, request.out, request.max_pages, request.read_downloaded_fonts) {
        Ok(()) => Status::Ok,
        Err(message) => {
            eprintln!("ibisQL: {}: {message}", request.name);
            if message.contains(ibis_ooxml::memory_guard::LOW_MEMORY) { Status::LowMemory } else { Status::Failed }
        }
    }
}

/// Register the app's export as the renderer (the extension calls it once at its start). false where the app is not linked.
pub fn use_app_renderer() -> bool {
    #[cfg(any(target_os = "macos", windows, target_os = "linux", target_os = "ios"))]
    {
        // An extension has no console: what a panic says goes to a file in its temporary folder (and to the log through `eprintln`), for the one who looks into it.
        std::panic::set_hook(Box::new(|info| {
            let text = format!("ibisQL panic: {info}\n{}", std::backtrace::Backtrace::force_capture());
            eprintln!("{text}");
            let _ = std::fs::write(std::env::temp_dir().join("ibisql-panic.txt"), text);
        }));
        set_renderer(app_renderer);
        true
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux", target_os = "ios")))]
    {
        false
    }
}

/// C: register the renderer (1) or say there is none on this system (0).
#[unsafe(no_mangle)]
pub extern "C" fn ibis_ql_init() -> i32 {
    // An extension on iOS is killed at about 120 MB: bounded, the readers and the layout answer to what is left.
    #[cfg(target_os = "ios")]
    bound_memory(EXTENSION_LIMIT);
    use_app_renderer() as i32
}
