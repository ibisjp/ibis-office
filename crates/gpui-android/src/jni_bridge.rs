// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/247)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use android_activity::{AndroidApp, AndroidAppWaker};
use futures::channel::oneshot;
use jni::JNIEnv;
use jni::JavaVM;
use jni::NativeMethod;
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::jlong;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub enum ImeBridgeEvent {
    /// The system's Back (K0133 item 12): the activity's `onBackPressed` or its `OnBackInvokedCallback`.
    Back,
    Commit(String),
    Composing(String),
    Backspace,
    Enter,
    /// A shortcut taken before the keyboard app (`ime_key::chord_before_ime`).
    Chord(&'static str),
    /// The keyboard finished the composing text (`finishComposingText`): it stays, as the text, and stops being composed (not emptied).
    FinishComposing,
}

/// The soft keyboard now (K0064): how much of the window's bottom it covers (logical pixels, dp), and how long it takes to move (seconds).
/// On Android it is always across the window's bottom (`Docked`); a floating one is not told (it covers no edge, so it is shown no toolbar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardKind {
    Docked,
    DockedWithHideKey,
    Floating,
    Hardware,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyboardInfo {
    pub height: f32,
    pub kind: KeyboardKind,
    pub duration: f32,
}

impl KeyboardInfo {
    pub const HIDDEN: KeyboardInfo = KeyboardInfo { height: 0.0, kind: KeyboardKind::Docked, duration: 0.0 };
}

/// The soft keyboard as the activity last told (`WindowInsets`' ime in `IbisActivity.java`).
/// The window's safe area (left, top, right, bottom, dp): how far the app keeps its content in from each edge of the window (the system bars, the display cutout and the
/// gesture grip: `shell::safe_area::compute`). The window's surface is the whole screen (the activity draws to it directly, so a margin on its view does nothing),
/// and the app lays itself out inside this.
static SAFE_AREA_DP: Mutex<[f32; 4]> = Mutex::new([0.0; 4]);
static IN_MULTI_WINDOW: AtomicBool = AtomicBool::new(false);
static DISPLAY_DENSITY_BITS: AtomicU32 = AtomicU32::new(0);

pub fn safe_area() -> [f32; 4] {
    *SAFE_AREA_DP.lock()
}

pub fn in_multi_window() -> bool {
    IN_MULTI_WINDOW.load(Ordering::Relaxed)
}

/// Latest logical display density (`densityDpi / 160.0`) pushed by `IbisActivity.java` (GitHub #435 G5-1).
pub fn display_density() -> Option<f32> {
    let bits = DISPLAY_DENSITY_BITS.load(Ordering::Relaxed);
    if bits == 0 {
        return None;
    }
    let val = f32::from_bits(bits);
    (val.is_finite() && val > 0.0).then_some(val)
}

fn record_display_density(density: f32) -> bool {
    if !density.is_finite() || density <= 0.0 {
        return false;
    }
    let bits = density.to_bits();
    DISPLAY_DENSITY_BITS.swap(bits, Ordering::Relaxed) != bits
}

pub fn keyboard() -> KeyboardInfo {
    bridge().map_or(KeyboardInfo::HIDDEN, |state| *state.keyboard.lock())
}

pub fn has_hardware_keyboard() -> bool {
    keyboard().kind == KeyboardKind::Hardware
}

struct BridgeState {
    keyboard: Mutex<KeyboardInfo>,
    vm: JavaVM,
    activity: GlobalRef,
    waker: AndroidAppWaker,
    next_request_id: AtomicI64,
    open_waiters: Mutex<HashMap<i64, oneshot::Sender<anyhow::Result<Option<Vec<PathBuf>>>>>>,
    save_waiters: Mutex<HashMap<i64, oneshot::Sender<anyhow::Result<Option<PathBuf>>>>>,
    open_paths: Mutex<VecDeque<String>>,
    ime_queue: Mutex<VecDeque<ImeBridgeEvent>>,
}

/// The activity there is now. The system may destroy it and make another in the same process (one that was in the background, a file handed over by another app): the bridge is that one's, or its files
/// would wait for ever and its dialogs would be asked of an activity that is gone (K0305 A4).
static BRIDGE: RwLock<Option<Arc<BridgeState>>> = RwLock::new(None);

fn bridge() -> Option<Arc<BridgeState>> {
    BRIDGE.read().clone()
}

pub fn init(app: &AndroidApp) {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }
        .expect("Failed to wrap Android JavaVM");
    let activity_ref = {
        let mut env = vm.attach_current_thread().expect("attach_current_thread");
        let obj = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        if let Ok(class) = env.get_object_class(&obj) {
            let methods = [
                NativeMethod {
                    name: "nativeOnFilePicked".into(),
                    sig: "(JLjava/lang/String;)V".into(),
                    fn_ptr: native_on_file_picked as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnSavePathPicked".into(),
                    sig: "(JLjava/lang/String;)V".into(),
                    fn_ptr: native_on_save_path_picked as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnOpenPath".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: native_on_open_path as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeCommit".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: native_on_ime_commit as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeComposing".into(),
                    sig: "(Ljava/lang/String;)V".into(),
                    fn_ptr: native_on_ime_composing as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeFinishComposing".into(),
                    sig: "()V".into(),
                    fn_ptr: native_on_ime_finish_composing as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeSafeArea".into(),
                    sig: "([IF)[F".into(),
                    fn_ptr: native_safe_area as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeBackspace".into(),
                    sig: "()V".into(),
                    fn_ptr: native_on_ime_backspace as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnKeyboardChanged".into(),
                    sig: "(FIF)V".into(),
                    fn_ptr: native_on_keyboard_changed as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnBack".into(),
                    sig: "()V".into(),
                    fn_ptr: native_on_back as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeKey".into(),
                    sig: "(II)Z".into(),
                    fn_ptr: native_on_ime_key as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnKeyBeforeIme".into(),
                    sig: "(IZZZZZ)Z".into(),
                    fn_ptr: native_on_key_before_ime as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnImeEnter".into(),
                    sig: "()V".into(),
                    fn_ptr: native_on_ime_enter as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnAppearanceChanged".into(),
                    sig: "(Z)V".into(),
                    fn_ptr: native_on_appearance_changed as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnMultiWindowChanged".into(),
                    sig: "(Z)V".into(),
                    fn_ptr: native_on_multi_window_changed as *mut std::ffi::c_void,
                },
                NativeMethod {
                    name: "nativeOnDensityChanged".into(),
                    sig: "(F)V".into(),
                    fn_ptr: native_on_density_changed as *mut std::ffi::c_void,
                },
            ];
            if let Err(err) = env.register_native_methods(&class, &methods) {
                log::error!("Failed to register native JNI methods: {err}");
            }
        }
        let global = env.new_global_ref(&obj).expect("new_global_ref");
        std::mem::forget(obj);
        global
    };
    let state = Arc::new(BridgeState {
        keyboard: Mutex::new(KeyboardInfo::HIDDEN),
        vm,
        activity: activity_ref,
        waker: app.create_waker(),
        next_request_id: AtomicI64::new(1),
        open_waiters: Mutex::new(HashMap::new()),
        save_waiters: Mutex::new(HashMap::new()),
        // (A file the activity before did not get to open.)
        open_paths: Mutex::new(bridge().map(|before| std::mem::take(&mut *before.open_paths.lock())).unwrap_or_default()),
        ime_queue: Mutex::new(VecDeque::new()),
    });
    *BRIDGE.write() = Some(state);
    // The methods are registered and the queues exist: the activity may now hand over the files it copied while this thread was starting (K0135: it used to call nativeOnOpenPath too early).
    with_env(|env, activity| {
        env.call_method(activity, "onNativeReady", "()V", &[])?;
        Ok(())
    });
}

fn with_env<F, R>(f: F) -> Option<R>
where
    F: FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<R>,
{
    let state = bridge()?;
    let mut env = state.vm.attach_current_thread().ok()?;
    match f(&mut env, state.activity.as_obj()) {
        Ok(val) => Some(val),
        Err(err) => {
            log::warn!("JNI call failed: {err}");
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            None
        }
    }
}

/// The `EditorInfo.inputType` the activity's input view asks the keyboard for (K0148 item 16: the number pad for a field of numbers); the keyboard is started again on it.
pub fn set_input_type(input_type: i32) {
    with_env(|env, activity| {
        env.call_method(activity, "setInputType", "(I)V", &[input_type.into()])?;
        Ok(())
    });
}

pub fn show_keyboard() {
    with_env(|env, activity| {
        env.call_method(activity, "showKeyboard", "()V", &[])?;
        Ok(())
    });
}

/// Puts the task at the back (K0133 item 12: the Back of the start window goes to the home screen or the app before, and the process stays).
pub fn move_task_to_back() {
    with_env(|env, activity| {
        env.call_method(activity, "moveToBack", "()V", &[])?;
        Ok(())
    });
}

/// The colours (0xRRGGBB) of the system's bars above and below the window: the status bar's and the navigation bar's (K0133 item 11: the title row's colour reaches the top edge, the notch's sides).
pub fn set_edge_colors(top: u32, bottom: u32) {
    with_env(|env, activity| {
        env.call_method(activity, "setEdgeColors", "(II)V", &[(top as i32).into(), (bottom as i32).into()])?;
        Ok(())
    });
}

/// Hides the system's bars (a slide show), or shows them again (K0305 A5).
pub fn set_full_screen(on: bool) {
    with_env(|env, activity| {
        env.call_method(activity, "setFullScreen", "(Z)V", &[on.into()])?;
        Ok(())
    });
}

/// The first frame has been drawn: the logo the activity lays over the surface until then goes (K0133 item 20).
pub fn hide_splash() {
    with_env(|env, activity| {
        env.call_method(activity, "hideSplash", "()V", &[])?;
        Ok(())
    });
}

pub fn hide_keyboard() {
    with_env(|env, activity| {
        env.call_method(activity, "hideKeyboard", "()V", &[])?;
        Ok(())
    });
}

/// Update Android `PointerIcon` (API 24+, GitHub #435 G3-5).
pub fn set_pointer_icon(icon_type: i32) {
    with_env(|env, activity| {
        env.call_method(activity, "setPointerIcon", "(I)V", &[icon_type.into()])?;
        Ok(())
    });
}

/// Update Activity window title and task description (GitHub #435 G5-2).
pub fn set_window_title(title: &str) {
    with_env(|env, activity| {
        let jtitle = env.new_string(title)?;
        env.call_method(
            activity,
            "setWindowTitle",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jtitle)],
        )?;
        Ok(())
    });
}

pub fn open_url(url: &str) {
    with_env(|env, activity| {
        let jurl = env.new_string(url)?;
        env.call_method(
            activity,
            "openUrl",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jurl)],
        )?;
        Ok(())
    });
}

/// The device's API level (`android.os.Build.VERSION.SDK_INT`); 0 when it cannot be read.
pub fn sdk_int() -> u32 {
    with_env(|env, _| {
        let value = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
        Ok(value.max(0) as u32)
    })
    .unwrap_or(0)
}

/// Start the system screen `action` on `data_uri` (K0111: the app's "Open by default" settings). `Err` when it cannot be started.
pub fn open_settings_screen(action: &str, data_uri: &str) -> Result<(), String> {
    let started = with_env(|env, activity| {
        let jaction = env.new_string(action)?;
        let jdata = env.new_string(data_uri)?;
        env.call_method(activity, "openSettingsScreen", "(Ljava/lang/String;Ljava/lang/String;)Z", &[JValue::Object(&jaction), JValue::Object(&jdata)])?.z()
    });
    match started {
        Some(true) => Ok(()),
        _ => Err(format!("could not open {action}")),
    }
}

pub fn get_clipboard_text() -> Option<String> {
    with_env(|env, activity| {
        let res = env
            .call_method(activity, "getClipboardText", "()Ljava/lang/String;", &[])?
            .l()?;
        if res.is_null() {
            return Ok(None);
        }
        let jstr = JString::from(res);
        let text: String = env.get_string(&jstr)?.into();
        Ok(Some(text))
    })
    .flatten()
}

pub fn set_clipboard_text(text: &str) {
    with_env(|env, activity| {
        let jtext = env.new_string(text)?;
        env.call_method(
            activity,
            "setClipboardText",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jtext)],
        )?;
        Ok(())
    });
}

pub fn pick_file_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let Some(state) = bridge() else {
        let _ = tx.send(Ok(None));
        return rx;
    };
    let req_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    state.open_waiters.lock().insert(req_id, tx);
    with_env(|env, activity| {
        env.call_method(activity, "pickFileForOpen", "(J)V", &[JValue::Long(req_id)])?;
        Ok(())
    });
    rx
}

/// K0163: the system photo picker. The answer comes through `nativeOnFilePicked`, like the file pick.
pub fn pick_photo_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let Some(state) = bridge() else {
        let _ = tx.send(Ok(None));
        return rx;
    };
    let req_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    state.open_waiters.lock().insert(req_id, tx);
    with_env(|env, activity| {
        env.call_method(activity, "pickPhotoForOpen", "(J)V", &[JValue::Long(req_id)])?;
        Ok(())
    });
    rx
}

/// K0163: the file picker limited to pictures (HEIC / HEIF come back as JPEG).
pub fn pick_image_file_for_open() -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (tx, rx) = oneshot::channel();
    let Some(state) = bridge() else {
        let _ = tx.send(Ok(None));
        return rx;
    };
    let req_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    state.open_waiters.lock().insert(req_id, tx);
    with_env(|env, activity| {
        env.call_method(activity, "pickImageFileForOpen", "(J)V", &[JValue::Long(req_id)])?;
        Ok(())
    });
    rx
}

pub fn pick_path_for_save(
    suggested_name: Option<&str>,
) -> oneshot::Receiver<anyhow::Result<Option<PathBuf>>> {
    let (tx, rx) = oneshot::channel();
    let Some(state) = bridge() else {
        let _ = tx.send(Ok(None));
        return rx;
    };
    let req_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    state.save_waiters.lock().insert(req_id, tx);
    let name = suggested_name.unwrap_or("document.docx");
    with_env(|env, activity| {
        let jname = env.new_string(name)?;
        env.call_method(
            activity,
            "pickPathForSave",
            "(JLjava/lang/String;)V",
            &[JValue::Long(req_id), JValue::Object(&jname)],
        )?;
        Ok(())
    });
    rx
}

/// Give the file `from` to the original (the content URI) of the working copy at `path`. The answer is `IbisActivity.syncSavedFile`'s: `""` when it is written, else what happened; a call that did
/// not come back is a failure whose original may be cut (K0305 A12).
pub fn sync_saved_file(path: &std::path::Path, from: &std::path::Path) -> String {
    const UNKNOWN: &str = "incomplete:damaged";
    let (Some(path), Some(from)) = (path.to_str(), from.to_str()) else { return UNKNOWN.into() };
    with_env(|env, activity| {
        let (jpath, jfrom) = (env.new_string(path)?, env.new_string(from)?);
        let value = env.call_method(activity, "syncSavedFile", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&jpath), JValue::Object(&jfrom)])?.l()?;
        let text: String = env.get_string(&jni::objects::JString::from(value))?.into();
        Ok(text)
    })
    .unwrap_or_else(|| UNKNOWN.into())
}

/// K0170: whether an original (a content URI) is known for the working copy at `path`.
pub fn has_original(path: &std::path::Path) -> bool {
    let Some(path_str) = path.to_str() else { return false };
    with_env(|env, activity| {
        let jpath = env.new_string(path_str)?;
        Ok(env.call_method(activity, "hasOriginal", "(Ljava/lang/String;)Z", &[JValue::Object(&jpath)])?.z()?)
    })
    .unwrap_or(false)
}

/// Where the original of the working copy at `path` is, in words (`IbisActivity.originalPlace`); empty when it is not known.
pub fn original_place(path: &std::path::Path) -> String {
    let Some(path) = path.to_str() else { return String::new() };
    with_env(|env, activity| {
        let jpath = env.new_string(path)?;
        let value = env.call_method(activity, "originalPlace", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&jpath)])?.l()?;
        let text: String = env.get_string(&jni::objects::JString::from(value))?.into();
        Ok(text)
    })
    .unwrap_or_default()
}

/// K0170: make the working copy again from the original. `Ok(false)`: no original for this path; `Ok(true)`: made; `Err(())`: the original cannot be read (the old copy is gone).
pub fn refresh_from_original(path: &std::path::Path) -> Result<bool, ()> {
    let Some(path_str) = path.to_str() else { return Ok(false) };
    let answer = with_env(|env, activity| {
        let jpath = env.new_string(path_str)?;
        let value = env.call_method(activity, "refreshFromOriginal", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&jpath)])?.l()?;
        let text: String = env.get_string(&jni::objects::JString::from(value))?.into();
        Ok(text)
    });
    match answer.as_deref() {
        Some("") => Ok(true),
        Some("none") => Ok(false),
        _ => Err(()),
    }
}

/// K0170: the document is closed: delete the working copy.
pub fn release_working_copy(path: &std::path::Path) {
    let Some(path_str) = path.to_str() else { return };
    let _ = with_env(|env, activity| {
        let jpath = env.new_string(path_str)?;
        env.call_method(activity, "releaseWorkingCopy", "(Ljava/lang/String;)V", &[JValue::Object(&jpath)])?;
        Ok(())
    });
}

pub fn drain_ime_events() -> Vec<ImeBridgeEvent> {
    let Some(state) = bridge() else {
        return Vec::new();
    };
    let mut queue = state.ime_queue.lock();
    queue.drain(..).collect()
}

pub fn drain_open_paths() -> Vec<String> {
    let Some(state) = bridge() else {
        return Vec::new();
    };
    let mut queue = state.open_paths.lock();
    queue.drain(..).collect()
}

fn jstring_to_option(env: &mut JNIEnv<'_>, s: JString<'_>) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(&s).ok().map(Into::into)
}

extern "system" fn native_on_file_picked(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    request_id: jlong,
    path: JString<'_>,
) {
    let picked = jstring_to_option(&mut env, path).map(|p| vec![PathBuf::from(p)]);
    if let Some(state) = bridge() {
        if let Some(tx) = state.open_waiters.lock().remove(&request_id) {
            let _ = tx.send(Ok(picked));
        }
        state.waker.wake();
    }
}

extern "system" fn native_on_save_path_picked(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    request_id: jlong,
    path: JString<'_>,
) {
    let picked = jstring_to_option(&mut env, path).map(PathBuf::from);
    if let Some(state) = bridge() {
        if let Some(tx) = state.save_waiters.lock().remove(&request_id) {
            let _ = tx.send(Ok(picked));
        }
        state.waker.wake();
    }
}

extern "system" fn native_on_open_path(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) {
    if let Some(p) = jstring_to_option(&mut env, path) {
        if let Some(state) = bridge() {
            state.open_paths.lock().push_back(format!("file://{p}"));
            state.waker.wake();
        }
    }
}

extern "system" fn native_on_ime_commit(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
) {
    let text = jstring_to_option(&mut env, text).unwrap_or_default();
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::Commit(text));
        state.waker.wake();
    }
}

extern "system" fn native_on_ime_composing(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
) {
    let text = jstring_to_option(&mut env, text).unwrap_or_default();
    if let Some(state) = bridge() {
        state
            .ime_queue
            .lock()
            .push_back(ImeBridgeEvent::Composing(text));
        state.waker.wake();
    }
}

/// A key event of the soft keyboard's input connection that is not Backspace or Enter (the number pad's digits come this way): its text is committed. `true`: it was taken.
extern "system" fn native_on_ime_key(_env: JNIEnv<'_>, _class: JClass<'_>, key_code: i32, unicode: i32) -> jni::sys::jboolean {
    let Some(text) = crate::ime_key::text_for_key(key_code, unicode) else {
        return 0;
    };
    log::info!("ibis-android: ime key event {key_code} -> commit {text:?}");
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::Commit(text));
        state.waker.wake();
    }
    1
}

/// The press of a key before the keyboard app is given it. `true`: the app took it.
#[allow(clippy::too_many_arguments)]
extern "system" fn native_on_key_before_ime(_env: JNIEnv<'_>, _class: JClass<'_>, key_code: i32, ctrl: jni::sys::jboolean, shift: jni::sys::jboolean, alt: jni::sys::jboolean, meta: jni::sys::jboolean, composing: jni::sys::jboolean) -> jni::sys::jboolean {
    let (Some(chord), Some(state)) = (crate::ime_key::chord_before_ime(key_code, ctrl != 0, shift != 0, alt != 0, meta != 0, composing != 0), bridge()) else {
        return 0;
    };
    state.ime_queue.lock().push_back(ImeBridgeEvent::Chord(chord));
    state.waker.wake();
    1
}

extern "system" fn native_on_ime_backspace(_env: JNIEnv<'_>, _class: JClass<'_>) {
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::Backspace);
        state.waker.wake();
    }
}

extern "system" fn native_on_ime_finish_composing(_env: JNIEnv<'_>, _class: JClass<'_>) {
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::FinishComposing);
        state.waker.wake();
    }
}

/// The app's way to work out the safe area (`ibis_office_shell::safe_area::compute`): the raw insets (13 pixels) and the density in, the margins (left, top, right, bottom, pixels)
/// and the keyboard's height (dp) out. Set once at the start (`set_safe_area_fn`).
pub type SafeAreaFn = fn(&[i32; 13], f32) -> [f32; 5];
static SAFE_AREA: OnceLock<SafeAreaFn> = OnceLock::new();

pub fn set_safe_area_fn(f: SafeAreaFn) {
    let _ = SAFE_AREA.set(f);
}

extern "system" fn native_safe_area<'a>(env: JNIEnv<'a>, _class: JClass<'a>, raw: jni::objects::JIntArray<'a>, density: f32) -> jni::sys::jfloatArray {
    let mut buffer = [0i32; 13];
    if !matches!(env.get_array_length(&raw), Ok(13)) || env.get_int_array_region(&raw, 0, &mut buffer).is_err() {
        return std::ptr::null_mut();
    }
    let Some(compute) = SAFE_AREA.get() else { return std::ptr::null_mut() };
    let _ = record_display_density(density);
    let out = compute(&buffer, density);
    let density = if density > 0.0 { density } else { 1.0 };
    *SAFE_AREA_DP.lock() = [out[0] / density, out[1] / density, out[2] / density, out[3] / density];
    if let Some(state) = bridge() {
        state.waker.wake();
    }
    match env.new_float_array(5) {
        Ok(array) => {
            if env.set_float_array_region(&array, 0, &out).is_err() {
                return std::ptr::null_mut();
            }
            array.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

extern "system" fn native_on_back(_env: JNIEnv<'_>, _class: JClass<'_>) {
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::Back);
        state.waker.wake();
    }
}

extern "system" fn native_on_ime_enter(_env: JNIEnv<'_>, _class: JClass<'_>) {
    if let Some(state) = bridge() {
        state.ime_queue.lock().push_back(ImeBridgeEvent::Enter);
        state.waker.wake();
    }
}

extern "system" fn native_on_keyboard_changed(_env: JNIEnv<'_>, _class: JClass<'_>, height_dp: f32, kind: i32, duration: f32) {
    if let Some(state) = bridge() {
        let kind = match kind {
            1 => KeyboardKind::Floating,
            2 => KeyboardKind::Hardware,
            3 => KeyboardKind::DockedWithHideKey,
            _ => KeyboardKind::Docked,
        };
        *state.keyboard.lock() = KeyboardInfo { height: height_dp.max(0.0), kind, duration: duration.max(0.0) };
        state.waker.wake();
    }
}

/// K0152: Android night-mode state (`Configuration.UI_MODE_NIGHT_YES`) reported from `IbisActivity.java`.
extern "system" fn native_on_appearance_changed(_env: JNIEnv<'_>, _class: JClass<'_>, is_dark: jni::sys::jboolean) {
    if crate::appearance::set_dark(is_dark != 0)
        && let Some(state) = bridge()
    {
        state.waker.wake();
    }
}

/// GitHub #435 G5-2: Android multi-window / freeform state (`Activity.isInMultiWindowMode()`).
extern "system" fn native_on_multi_window_changed(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    in_multi_window: jni::sys::jboolean,
) {
    let next = in_multi_window != 0;
    if IN_MULTI_WINDOW.swap(next, Ordering::Relaxed) != next
        && let Some(state) = bridge()
    {
        state.waker.wake();
    }
}

/// GitHub #435 G5-1: latest logical display density reported by `IbisActivity.java` on config changes.
extern "system" fn native_on_density_changed(_env: JNIEnv<'_>, _class: JClass<'_>, density: f32) {
    if record_display_density(density)
        && let Some(state) = bridge()
    {
        state.waker.wake();
    }
}
