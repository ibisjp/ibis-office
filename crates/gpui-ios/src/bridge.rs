// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/247)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use futures::channel::oneshot;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};

unsafe extern "C" {
    fn ibis_ios_wake_main();
    fn ibis_ios_show_keyboard();
    fn ibis_ios_hide_keyboard();
    fn ibis_ios_set_keyboard_type(kind: i32);
    fn ibis_ios_set_edge_colors(top: u32, bottom: u32);
    fn ibis_ios_open_url(url: *const c_char);
    fn ibis_ios_get_clipboard_text() -> *mut c_char;
    fn ibis_ios_free_c_string(ptr: *mut c_char);
    fn ibis_ios_set_clipboard_text(text: *const c_char);
    fn ibis_ios_pick_file_for_open(request_id: i64);
    fn ibis_ios_pick_photo_for_open(request_id: i64);
    fn ibis_ios_pick_image_file_for_open(request_id: i64);
    fn ibis_ios_pick_path_for_save(request_id: i64, suggested_name: *const c_char);
    fn ibis_ios_sync_saved_file(path: *const c_char, from: *const c_char) -> i32;
    fn ibis_ios_has_original(path: *const c_char) -> bool;
    fn ibis_ios_original_place(path: *const c_char) -> *mut c_char;
    fn ibis_ios_refresh_from_original(path: *const c_char) -> i32;
    fn ibis_ios_release_working_copy(path: *const c_char);
}

#[derive(Debug)]
pub enum ImeBridgeEvent {
    Commit(String),
    Composing(String),
    Backspace,
    Enter,
    Tab { modifiers: u32 },
}

/// The kind of the soft keyboard on the screen (K0064): the OS tells it with its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardKind {
    /// At the bottom of the screen, across its width, with no key of its own to hide it (an iPhone's).
    Docked,
    /// The same on an iPad: its right-bottom key hides it.
    DockedWithHideKey,
    /// A small keyboard that floats (an iPad's), or one split in two: narrower than the screen or not at its bottom.
    Floating,
    /// A hardware keyboard is connected: only the small bar of suggestions (an iPad's shortcut bar) or nothing is shown.
    Hardware,
}

/// The soft keyboard now: how much of the bottom of the view it covers (points), its kind, and how long it takes to move (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyboardInfo {
    pub height: f32,
    pub kind: KeyboardKind,
    pub duration: f32,
}

impl KeyboardInfo {
    pub const HIDDEN: KeyboardInfo = KeyboardInfo { height: 0.0, kind: KeyboardKind::Docked, duration: 0.0 };
}

struct BridgeState {
    keyboard: Mutex<KeyboardInfo>,
    next_request_id: AtomicI64,
    open_waiters: Mutex<HashMap<i64, oneshot::Sender<anyhow::Result<Option<Vec<PathBuf>>>>>>,
    save_waiters: Mutex<HashMap<i64, oneshot::Sender<anyhow::Result<Option<PathBuf>>>>>,
    open_paths: Mutex<VecDeque<String>>,
    ime_queue: Mutex<VecDeque<ImeBridgeEvent>>,
}

static BRIDGE: OnceLock<Arc<BridgeState>> = OnceLock::new();

fn state() -> &'static Arc<BridgeState> {
    BRIDGE.get_or_init(|| {
        Arc::new(BridgeState {
            keyboard: Mutex::new(KeyboardInfo::HIDDEN),
            next_request_id: AtomicI64::new(1),
            open_waiters: Mutex::new(HashMap::new()),
            save_waiters: Mutex::new(HashMap::new()),
            open_paths: Mutex::new(VecDeque::new()),
            ime_queue: Mutex::new(VecDeque::new()),
        })
    })
}

/// The soft keyboard as the OS last told (`UIKeyboardWillChangeFrameNotification`, `apps/ios/main.m`).
pub fn keyboard() -> KeyboardInfo {
    *state().keyboard.lock()
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_keyboard_changed(height: f32, kind: i32, duration: f32) {
    let kind = match kind {
        1 => KeyboardKind::Floating,
        2 => KeyboardKind::Hardware,
        3 => KeyboardKind::DockedWithHideKey,
        _ => KeyboardKind::Docked,
    };
    *state().keyboard.lock() = KeyboardInfo { height: height.max(0.0), kind, duration: duration.max(0.0) };
    wake_main();
}

/// K0152: the OS appearance (light / dark) as reported by `UITraitCollection.userInterfaceStyle` (`apps/ios/main.m`).
#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_appearance_changed(is_dark: bool) {
    if crate::appearance::set_dark(is_dark) {
        wake_main();
    }
}

pub fn wake_main() {
    unsafe { ibis_ios_wake_main() };
}

pub fn show_keyboard() {
    unsafe { ibis_ios_show_keyboard() };
}

/// The colours (0xRRGGBB) of the bands of the screen above and below the safe area: the same as the last time is not sent again.
pub fn set_edge_colors(top: u32, bottom: u32) {
    static LAST: std::sync::Mutex<Option<(u32, u32)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != Some((top, bottom)) {
        *last = Some((top, bottom));
        unsafe { ibis_ios_set_edge_colors(top, bottom) };
    }
}

/// The `UIKeyboardType` the keyboard of the text view is to be (K0148 item 16): the same as the last time is not sent again.
pub fn set_keyboard_type(kind: i32) {
    static LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
    if LAST.swap(kind, std::sync::atomic::Ordering::Relaxed) != kind {
        unsafe { ibis_ios_set_keyboard_type(kind) };
    }
}

pub fn hide_keyboard() {
    unsafe { ibis_ios_hide_keyboard() };
}

pub fn open_url(url: &str) {
    if let Ok(c) = CString::new(url) {
        unsafe { ibis_ios_open_url(c.as_ptr()) };
    }
}

pub fn get_clipboard_text() -> Option<String> {
    let ptr = unsafe { ibis_ios_get_clipboard_text() };
    if ptr.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { ibis_ios_free_c_string(ptr) };
    Some(text)
}

pub fn set_clipboard_text(text: &str) {
    if let Ok(c) = CString::new(text) {
        unsafe { ibis_ios_set_clipboard_text(c.as_ptr()) };
    }
}

pub fn pick_file_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let req_id = state().next_request_id.fetch_add(1, Ordering::Relaxed);
    state().open_waiters.lock().insert(req_id, tx);
    unsafe { ibis_ios_pick_file_for_open(req_id) };
    rx
}

/// K0163: the system photo picker. The answer comes through `ibis_ios_on_file_picked`, like the file pick.
pub fn pick_photo_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let req_id = state().next_request_id.fetch_add(1, Ordering::Relaxed);
    state().open_waiters.lock().insert(req_id, tx);
    unsafe { ibis_ios_pick_photo_for_open(req_id) };
    rx
}

/// K0163: the file picker limited to pictures (HEIC / HEIF come back as JPEG).
pub fn pick_image_file_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let req_id = state().next_request_id.fetch_add(1, Ordering::Relaxed);
    state().open_waiters.lock().insert(req_id, tx);
    unsafe { ibis_ios_pick_image_file_for_open(req_id) };
    rx
}

pub fn pick_path_for_save(
    suggested_name: Option<&str>,
) -> oneshot::Receiver<anyhow::Result<Option<PathBuf>>> {
    let (tx, rx) = oneshot::channel();
    let req_id = state().next_request_id.fetch_add(1, Ordering::Relaxed);
    state().save_waiters.lock().insert(req_id, tx);
    let name = suggested_name.unwrap_or("document.docx");
    if let Ok(c) = CString::new(name) {
        unsafe { ibis_ios_pick_path_for_save(req_id, c.as_ptr()) };
    }
    rx
}

/// Give the file `from` to the original (the bookmark's file) of the working copy at `path`; the answer in the words of `ibis_office_shell::working_copy::Delivery::from_answer`. iOS writes a new
/// file and puts it in the original's place, so a failure leaves the original as it was (K0305 A12).
pub fn sync_saved_file(path: &std::path::Path, from: &std::path::Path) -> &'static str {
    let c = |path: &std::path::Path| path.to_str().and_then(|p| CString::new(p).ok());
    let (Some(path), Some(from)) = (c(path), c(from)) else { return "incomplete:untouched" };
    match unsafe { ibis_ios_sync_saved_file(path.as_ptr(), from.as_ptr()) } {
        0 => "",
        1 => "none",
        2 => "lost",
        3 => "missing:untouched",
        4 => "denied:untouched",
        5 => "full:untouched",
        7 => "incomplete:damaged",
        _ => "incomplete:untouched",
    }
}

/// K0170: whether an original (a bookmark) is known for the working copy at `path`.
pub fn has_original(path: &std::path::Path) -> bool {
    let Some(c) = path.to_str().and_then(|p| CString::new(p).ok()) else { return false };
    unsafe { ibis_ios_has_original(c.as_ptr()) }
}

/// Where the file of `path` is, in words (the folder of the original, or this app's own folder in Files); empty when it is not known.
pub fn original_place(path: &std::path::Path) -> String {
    let Some(c) = path.to_str().and_then(|p| CString::new(p).ok()) else { return String::new() };
    let words = unsafe { ibis_ios_original_place(c.as_ptr()) };
    if words.is_null() {
        return String::new();
    }
    let place = unsafe { std::ffi::CStr::from_ptr(words) }.to_string_lossy().into_owned();
    unsafe { ibis_ios_free_c_string(words) };
    place
}

/// K0170: make the working copy again from the original. `Ok(false)`: no original for this path; `Ok(true)`: made; `Err(())`: the original cannot be read (the old copy is gone).
pub fn refresh_from_original(path: &std::path::Path) -> Result<bool, ()> {
    let Some(c) = path.to_str().and_then(|p| CString::new(p).ok()) else { return Ok(false) };
    match unsafe { ibis_ios_refresh_from_original(c.as_ptr()) } {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(()),
    }
}

/// K0170: the document is closed: delete the working copy.
pub fn release_working_copy(path: &std::path::Path) {
    if let Some(c) = path.to_str().and_then(|p| CString::new(p).ok()) {
        unsafe { ibis_ios_release_working_copy(c.as_ptr()) }
    }
}

pub fn drain_ime_events() -> Vec<ImeBridgeEvent> {
    state().ime_queue.lock().drain(..).collect()
}

pub fn drain_open_paths() -> Vec<String> {
    state().open_paths.lock().drain(..).collect()
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_on_file_picked(request_id: i64, path: *const c_char) {
    let picked = if path.is_null() {
        None
    } else {
        let s = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
        Some(vec![PathBuf::from(s)])
    };
    if let Some(tx) = state().open_waiters.lock().remove(&request_id) {
        let _ = tx.send(Ok(picked));
    }
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_on_save_path_picked(request_id: i64, path: *const c_char) {
    let picked = if path.is_null() {
        None
    } else {
        let s = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
        Some(PathBuf::from(s))
    };
    if let Some(tx) = state().save_waiters.lock().remove(&request_id) {
        let _ = tx.send(Ok(picked));
    }
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_on_open_path(path: *const c_char) {
    if path.is_null() {
        return;
    }
    let s = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
    state().open_paths.lock().push_back(format!("file://{s}"));
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_ime_commit(text: *const c_char) {
    let s = if text.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    };
    state().ime_queue.lock().push_back(ImeBridgeEvent::Commit(s));
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_ime_composing(text: *const c_char) {
    let s = if text.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    };
    state()
        .ime_queue
        .lock()
        .push_back(ImeBridgeEvent::Composing(s));
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_ime_backspace() {
    state().ime_queue.lock().push_back(ImeBridgeEvent::Backspace);
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_ime_enter() {
    state().ime_queue.lock().push_back(ImeBridgeEvent::Enter);
    wake_main();
}

#[unsafe(no_mangle)]
pub extern "C" fn ibis_ios_ime_tab(modifiers: u32) {
    state()
        .ime_queue
        .lock()
        .push_back(ImeBridgeEvent::Tab { modifiers });
    wake_main();
}

pub fn make_non_null_view(ptr: *mut c_void) -> Option<std::ptr::NonNull<c_void>> {
    std::ptr::NonNull::new(ptr)
}
