// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 設定 > 拡張子の関連付け on a Mac and on Android (K0111; the design is `tasks/doc/test-design/K0111.md`; Windows' is `settings_associations.rs`, K0106).
//!
//! * **Mac**: for each format the app declares (`scripts/bundle-macos.sh`'s `CFBundleDocumentTypes`), the page says which app opens it now and has a button that
//!   makes ibisOffice the default (`NSWorkspace`'s `setDefaultApplication(at:toOpenContentType:)`, which macOS asks the user to confirm) and, when ibisOffice
//!   is the default, one that puts the app back that was the default before (the OS has no "take the default away": it is remembered in the settings,
//!   `app.file-association.previous-default.<type>`, as ibisOffice takes the default over).
//! * **Android**: one button opens the system's "Open by default" screen of the app (API 31 and later; API 30 and before have the app's details screen), where a
//!   format ibisOffice was made the default of is undone.
//!
//! The OS is asked through [`DefaultAppOs`] and [`AndroidOs`], which the scenarios replace (`ForcedOs`) so that no scenario changes the user's own defaults.
use std::cell::RefCell;
use std::rc::Rc;

/// The Android package: the manifest's `package` (`apps/android/AndroidManifest.xml`; a test keeps them the same).
pub const ANDROID_PACKAGE: &str = "jp.ne.ibis.ibisOffice";
/// The bundle ID `scripts/bundle-macos.sh` gives the app (`CFBundleIdentifier`), used when the running program has none of its own.
pub const MAC_BUNDLE_ID: &str = "jp.ne.ibis.office";

/// The settings' key (`commandNamingRule.md`, D) of the app that was the default of a type before ibisOffice took it over: the type is appended.
pub const PREVIOUS_DEFAULT_KEY: &str = "app.file-association.previous-default.";

/// An OS the page is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Mac,
    Android,
    Linux,
    Ios,
    Web,
}

/// The OS this program runs on.
pub fn current_platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else if cfg!(target_os = "ios") {
        Platform::Ios
    } else if cfg!(target_family = "wasm") {
        Platform::Web
    } else {
        Platform::Linux
    }
}

/// Whether the page is offered on `platform`: Windows (K0106), Mac, Android (K0111), and Linux (K0114, K0238 RN11).
pub fn available_on(platform: Platform) -> bool {
    matches!(platform, Platform::Windows | Platform::Mac | Platform::Android | Platform::Linux)
}

ibis_tls::thread_local! {
    static FORCED_PLATFORM: std::cell::Cell<Option<Platform>> = const { std::cell::Cell::new(None) };
    static EXTRA_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FORCED_MAC: RefCell<Option<Rc<dyn DefaultAppOs>>> = const { RefCell::new(None) };
    static FORCED_ANDROID: RefCell<Option<Rc<dyn AndroidOs>>> = const { RefCell::new(None) };
}

/// The OS the page is drawn for: this one, or the one a scenario forced.
pub fn platform() -> Platform {
    FORCED_PLATFORM.with(std::cell::Cell::get).unwrap_or_else(current_platform)
}

/// For the scenarios: decoration rows drawn above the page's own, so that a button is found by its id and not by where it stands (T19).
pub fn extra_rows() -> usize {
    EXTRA_ROWS.with(std::cell::Cell::get)
}

/// For the scenarios: `n` decoration rows are added to the top of the page (0 again when the `ForcedOs` is dropped).
pub fn set_extra_rows(n: usize) {
    EXTRA_ROWS.with(|e| e.set(n));
}

/// For the scenarios: the page is drawn for `platform`, the OS is asked through these recorders, until the guard is dropped. The user's own defaults are never touched.
pub struct ForcedOs(());

impl ForcedOs {
    pub fn new(platform: Platform, mac: Option<Rc<dyn DefaultAppOs>>, android: Option<Rc<dyn AndroidOs>>) -> Self {
        FORCED_PLATFORM.with(|f| f.set(Some(platform)));
        FORCED_MAC.with(|f| *f.borrow_mut() = mac);
        FORCED_ANDROID.with(|f| *f.borrow_mut() = android);
        Self(())
    }
}

impl Drop for ForcedOs {
    fn drop(&mut self) {
        FORCED_PLATFORM.with(|f| f.set(None));
        FORCED_MAC.with(|f| *f.borrow_mut() = None);
        FORCED_ANDROID.with(|f| *f.borrow_mut() = None);
        EXTRA_ROWS.with(|e| e.set(0));
    }
}

// ---- Android ----

/// What the activity is asked to start: an intent of `action` on `data_uri`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntentSpec {
    pub action: String,
    pub data_uri: String,
}

/// Whether `package` is an Android package name (letters, digits and underscores in parts separated by dots, a part starting with a letter): nothing is made of anything else.
pub fn valid_package(package: &str) -> bool {
    !package.is_empty()
        && package.split('.').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// The screen where the app's defaults are undone: from API 31 the app's "Open by default" (`ACTION_APP_OPEN_BY_DEFAULT_SETTINGS`), before it the app's details
/// (`ACTION_APPLICATION_DETAILS_SETTINGS`, where "Open by default" is a line); `None` for a package name that is none.
pub fn default_settings_intent(sdk_int: u32, package: &str) -> Option<IntentSpec> {
    if !valid_package(package) {
        return None;
    }
    let action = if sdk_int >= 31 { "android.settings.APP_OPEN_BY_DEFAULT_SETTINGS" } else { "android.settings.APPLICATION_DETAILS_SETTINGS" };
    Some(IntentSpec { action: action.to_string(), data_uri: format!("package:{package}") })
}

/// What Android is asked.
pub trait AndroidOs {
    fn sdk_int(&self) -> u32;
    /// Start the screen; `Err` when no app handles it or it cannot be started.
    fn start(&self, intent: &IntentSpec) -> Result<(), String>;
}

struct RealAndroid;

impl AndroidOs for RealAndroid {
    fn sdk_int(&self) -> u32 {
        #[cfg(target_os = "android")]
        {
            gpui_android::sdk_int()
        }
        #[cfg(not(target_os = "android"))]
        {
            0
        }
    }

    fn start(&self, _intent: &IntentSpec) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            gpui_android::open_settings_screen(&_intent.action, &_intent.data_uri)
        }
        #[cfg(not(target_os = "android"))]
        {
            Err("not on Android".to_string())
        }
    }
}

/// The Android OS the page asks: the scenario's or the real one.
pub fn android_os() -> Rc<dyn AndroidOs> {
    FORCED_ANDROID.with(|f| f.borrow().clone()).unwrap_or_else(|| Rc::new(RealAndroid))
}

/// The button of the Android page: the screen opens (`Err`: it could not).
pub fn open_android_default_settings() -> Result<(), String> {
    let os = android_os();
    let intent = default_settings_intent(os.sdk_int(), ANDROID_PACKAGE).ok_or("no package")?;
    os.start(&intent)
}

// ---- Mac: the system's Quick Look settings (K0183) ----

/// Where the button of the Mac page opens System Settings, in the order tried (the first the OS accepts): the Quick Look category of 機能拡張, the page of 機能拡張, then
/// ログイン項目. Read from the strings of `LoginItems.appex` and `DefaultExtensionEnablement.appex` of macOS 26 (not run: tasks/doc/test-design/K0183.md S06 checks it on a Mac).
pub const QUICK_LOOK_SETTINGS_URLS: [&str; 3] = [
    "x-apple.systempreferences:com.apple.ExtensionsPreferences?extensionPointIdentifier=com.apple.quicklook.preview",
    "x-apple.systempreferences:com.apple.ExtensionsPreferences",
    "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
];

/// Open System Settings at the Quick Look extensions: `open` is asked for each address in turn until one is accepted; the address that was, or `None` when none was
/// (the button stays as it is). The app changes no setting: it only opens a page.
pub fn open_quick_look_settings(open: &mut dyn FnMut(&str) -> bool) -> Option<&'static str> {
    QUICK_LOOK_SETTINGS_URLS.into_iter().find(|url| open(url))
}

/// `open <url>` of the Mac (its exit code is whether the address was understood).
#[cfg(target_os = "macos")]
pub fn open_url_with_system(url: &str) -> bool {
    std::process::Command::new("/usr/bin/open").arg(url).status().is_ok_and(|s| s.success())
}

#[cfg(not(target_os = "macos"))]
pub fn open_url_with_system(_url: &str) -> bool {
    false
}

// ---- Mac ----

/// A row of the Mac page: the key of the format's name, the settings' id, and the types it covers.
pub type MacFormat = (&'static str, &'static str, &'static [&'static str]);

/// The formats of the Mac page: the rows of the settings page's table (`settings_associations::FORMATS`, the one Windows and Linux use), each with the types of its extensions
/// as the app declares them (`ibis_formats::document_types::GROUPS`, which `scripts/bundle-macos.sh` writes into `CFBundleDocumentTypes`): the identifier of the entry's uniform
/// type, or the extension itself where the entry has none (a type with no dot is a file name extension, which the Mac turns into the type its installed programs declare:
/// `UTType(filenameExtension:)`; vsdx, OFD, Hangul and Ichitaro have no identifier of their own). A row none of whose extensions the app opens (rtf, txt) is not here.
/// The table is not typed a second time: a new openable extension is in a row as soon as it is in `FORMATS` (a test says every openable extension is).
pub fn mac_formats() -> &'static [MacFormat] {
    static ROWS: std::sync::OnceLock<Vec<MacFormat>> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows: Vec<MacFormat> = Vec::new();
        for (key, extensions) in crate::settings_associations::FORMATS {
            let mut types: Vec<&'static str> = Vec::new();
            for extension in *extensions {
                let Some(group) = ibis_formats::document_types::group_of(extension) else { continue };
                let entry = group.entries.iter().find(|e| e.extension.eq_ignore_ascii_case(extension)).expect("group_of found the entry");
                let t = entry.uti.unwrap_or(entry.extension);
                if !types.contains(&t) {
                    types.push(t);
                }
            }
            if types.is_empty() {
                continue;
            }
            let id = key.strip_prefix("settings.assoc.").unwrap_or(key);
            rows.push((key, id, Box::leak(types.into_boxed_slice())));
        }
        rows
    })
}

/// An app as the OS says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultApp {
    pub bundle_id: String,
    pub name: String,
}

/// What came of asking the OS to make an app the default of a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetOutcome {
    /// The OS has been asked and said yes (the user confirmed, or there was nothing to confirm).
    Done,
    /// The user said no to the OS's question.
    Denied,
    /// The OS could not (the message).
    Failed(String),
}

/// What macOS is asked.
pub trait DefaultAppOs {
    /// Whether this macOS can set a default at all (12 and later).
    fn can_set(&self) -> bool;
    /// This program's bundle ID.
    fn own_bundle_id(&self) -> String;
    /// The app that opens `type_id` now, if the OS has one (it only reads).
    fn current(&self, type_id: &str) -> Option<DefaultApp>;
    /// Make the app `bundle_id` the default of `type_id` (the OS asks the user).
    fn set(&self, type_id: &str, bundle_id: &str) -> SetOutcome;
}

/// The Mac OS the page asks: the scenario's or the real one.
pub fn mac_os() -> Rc<dyn DefaultAppOs> {
    FORCED_MAC.with(|f| f.borrow().clone()).unwrap_or_else(|| Rc::new(RealMac))
}

struct RealMac;

#[cfg(target_os = "macos")]
impl DefaultAppOs for RealMac {
    fn can_set(&self) -> bool {
        mac_real::can_set()
    }
    fn own_bundle_id(&self) -> String {
        mac_real::own_bundle_id().unwrap_or_else(|| MAC_BUNDLE_ID.to_string())
    }
    fn current(&self, type_id: &str) -> Option<DefaultApp> {
        mac_real::current(type_id)
    }
    fn set(&self, type_id: &str, bundle_id: &str) -> SetOutcome {
        mac_real::set(type_id, bundle_id)
    }
}

#[cfg(not(target_os = "macos"))]
impl DefaultAppOs for RealMac {
    fn can_set(&self) -> bool {
        false
    }
    fn own_bundle_id(&self) -> String {
        MAC_BUNDLE_ID.to_string()
    }
    fn current(&self, _: &str) -> Option<DefaultApp> {
        None
    }
    fn set(&self, _: &str, _: &str) -> SetOutcome {
        SetOutcome::Failed("not on a Mac".to_string())
    }
}

/// The remembered default of `type_id` from before ibisOffice's.
pub fn previous_default(type_id: &str) -> Option<String> {
    crate::settings::get(&format!("{PREVIOUS_DEFAULT_KEY}{type_id}")).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn remember_previous(type_id: &str, bundle_id: &str) {
    crate::settings::set(&format!("{PREVIOUS_DEFAULT_KEY}{type_id}"), bundle_id);
}

fn forget_previous(type_id: &str) {
    crate::settings::remove(&format!("{PREVIOUS_DEFAULT_KEY}{type_id}"));
}

/// A row's state for the page: who opens it now (by its first type), whether that is ibisOffice, and whether something is remembered to put back.
pub struct RowState {
    pub current: Option<DefaultApp>,
    pub is_own: bool,
    pub can_restore: bool,
}

pub fn row_state(types: &[&str]) -> RowState {
    let os = mac_os();
    let own = os.own_bundle_id();
    let current = types.first().and_then(|t| os.current(t));
    let is_own = current.as_ref().is_some_and(|c| c.bundle_id == own);
    let can_restore = is_own && types.iter().any(|t| previous_default(t).is_some());
    RowState { current, is_own, can_restore }
}

/// The button 既定にする of a row: every type of the row, one call each. The app that is the default now is remembered (unless it is ibisOffice or none) so that it can be put back.
/// The result is the worst of the outcomes: a failure over a denial over done.
pub fn set_row_default(types: &[&str]) -> SetOutcome {
    let os = mac_os();
    let own = os.own_bundle_id();
    let mut worst = SetOutcome::Done;
    for t in types {
        if let Some(current) = os.current(t)
            && current.bundle_id != own
        {
            remember_previous(t, &current.bundle_id);
        }
        match os.set(t, &own) {
            SetOutcome::Done => {}
            SetOutcome::Denied => {
                if worst == SetOutcome::Done {
                    worst = SetOutcome::Denied;
                }
            }
            failed @ SetOutcome::Failed(_) => worst = failed,
        }
    }
    worst
}

/// The button 元に戻す of a row: each type that has a remembered app is given back to it; the memory of a type goes when its call is done.
pub fn restore_row_default(types: &[&str]) -> SetOutcome {
    let os = mac_os();
    let mut worst = SetOutcome::Done;
    for t in types {
        let Some(previous) = previous_default(t) else { continue };
        match os.set(t, &previous) {
            SetOutcome::Done => forget_previous(t),
            SetOutcome::Denied => {
                if worst == SetOutcome::Done {
                    worst = SetOutcome::Denied;
                }
            }
            failed @ SetOutcome::Failed(_) => worst = failed,
        }
    }
    worst
}

#[cfg(target_os = "macos")]
mod mac_real {
    //! `NSWorkspace` through the Objective-C runtime (`objc`): macOS 12's `URLForApplicationToOpenContentType:` and
    //! `setDefaultApplicationAtURL:toOpenContentType:completionHandler:` (which shows macOS's own confirmation). A type with no dot is a file name extension.
    use super::{DefaultApp, SetOutcome};
    use objc::runtime::{BOOL, Object, YES};
    use objc::{class, msg_send, sel, sel_impl};
    use std::ffi::{CStr, CString};

    #[link(name = "UniformTypeIdentifiers", kind = "framework")]
    unsafe extern "C" {}

    unsafe fn ns_string(s: &str) -> *mut Object {
        let c = CString::new(s).unwrap_or_default();
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    unsafe fn rust_string(ns: *mut Object) -> Option<String> {
        if ns.is_null() {
            return None;
        }
        let utf8: *const std::os::raw::c_char = unsafe { msg_send![ns, UTF8String] };
        if utf8.is_null() {
            return None;
        }
        Some(unsafe { CStr::from_ptr(utf8) }.to_string_lossy().into_owned())
    }

    unsafe fn content_type(type_id: &str) -> *mut Object {
        let ns = unsafe { ns_string(type_id) };
        if type_id.contains('.') {
            unsafe { msg_send![class!(UTType), typeWithIdentifier: ns] }
        } else {
            unsafe { msg_send![class!(UTType), typeWithFilenameExtension: ns] }
        }
    }

    pub fn can_set() -> bool {
        unsafe {
            let yes: BOOL = msg_send![class!(NSWorkspace), instancesRespondToSelector: sel!(setDefaultApplicationAtURL:toOpenContentType:completionHandler:)];
            yes == YES
        }
    }

    pub fn own_bundle_id() -> Option<String> {
        unsafe {
            let bundle: *mut Object = msg_send![class!(NSBundle), mainBundle];
            let id: *mut Object = msg_send![bundle, bundleIdentifier];
            rust_string(id)
        }
    }

    pub fn current(type_id: &str) -> Option<DefaultApp> {
        if !can_set() {
            return None;
        }
        unsafe {
            let ty = content_type(type_id);
            if ty.is_null() {
                return None;
            }
            let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
            let url: *mut Object = msg_send![workspace, URLForApplicationToOpenContentType: ty];
            if url.is_null() {
                return None;
            }
            let bundle: *mut Object = msg_send![class!(NSBundle), bundleWithURL: url];
            let id = rust_string(msg_send![bundle, bundleIdentifier])?;
            let path: *mut Object = msg_send![url, path];
            let manager: *mut Object = msg_send![class!(NSFileManager), defaultManager];
            let name: *mut Object = msg_send![manager, displayNameAtPath: path];
            let name = rust_string(name).map(|n| n.trim_end_matches(".app").to_string()).unwrap_or_else(|| id.clone());
            Some(DefaultApp { bundle_id: id, name })
        }
    }

    pub fn set(type_id: &str, bundle_id: &str) -> SetOutcome {
        unsafe {
            let ty = content_type(type_id);
            if ty.is_null() {
                return SetOutcome::Failed(format!("{type_id}: no such type"));
            }
            let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
            // The app is the running one when it is ibisOffice's own bundle (a build run from its .app); another app is found by its ID.
            let own = own_bundle_id().as_deref() == Some(bundle_id);
            let url: *mut Object = if own {
                let bundle: *mut Object = msg_send![class!(NSBundle), mainBundle];
                msg_send![bundle, bundleURL]
            } else {
                let id = ns_string(bundle_id);
                msg_send![workspace, URLForApplicationWithBundleIdentifier: id]
            };
            if url.is_null() {
                return SetOutcome::Failed(format!("{bundle_id}: the app was not found"));
            }
            // The completion handler is not used: what the user answered is read back from the OS when the page is drawn again (`current`).
            let no_handler: *mut Object = std::ptr::null_mut();
            let _: () = msg_send![workspace, setDefaultApplicationAtURL: url toOpenContentType: ty completionHandler: no_handler];
            SetOutcome::Done
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0238 T14 (RN11): Linux offers 設定 > 拡張子の関連付け alongside Windows, Mac, and Android; iOS and Web stay hidden.
    #[test]
    fn k0238_t14_linux_is_available() {
        for (platform, expected) in [
            (Platform::Windows, true),
            (Platform::Mac, true),
            (Platform::Android, true),
            (Platform::Linux, true),
            (Platform::Ios, false),
            (Platform::Web, false),
        ] {
            assert_eq!(available_on(platform), expected, "{platform:?}");
        }
    }
}

#[cfg(test)]
mod quick_look_settings_tests {
    use super::*;

    fn source(file: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file)).unwrap()
    }

    /// K0183 S04/S05: the first address is asked first; each refusal goes on to the next; every refusal is no failure and nothing is opened twice.
    #[test]
    fn s04_s05_the_addresses_are_tried_in_order() {
        let mut asked = Vec::new();
        assert_eq!(open_quick_look_settings(&mut |u| { asked.push(u.to_string()); true }), Some(QUICK_LOOK_SETTINGS_URLS[0]));
        assert_eq!(asked, vec![QUICK_LOOK_SETTINGS_URLS[0]]);
        let mut asked = Vec::new();
        assert_eq!(open_quick_look_settings(&mut |u| { asked.push(u.to_string()); u == QUICK_LOOK_SETTINGS_URLS[2] }), Some(QUICK_LOOK_SETTINGS_URLS[2]));
        assert_eq!(asked.len(), 3);
        assert_eq!(open_quick_look_settings(&mut |_| false), None, "all refused: no panic, no address");
        assert!(QUICK_LOOK_SETTINGS_URLS[0].contains("extensionPointIdentifier=com.apple.quicklook.preview"));
    }

    /// K0183 S03: the button only opens addresses: no call that changes a setting is in the code of the button or of this opening.
    #[test]
    fn s03_the_button_changes_no_setting() {
        for file in ["default_app.rs", "settings_associations.rs"] {
            let text = source(file);
            let code: String = text.lines().take_while(|l| !l.starts_with("#[cfg(test)]")).collect::<Vec<_>>().join("\n");
            for forbidden in ["pluginkit", "systemextensionsctl", "defaults write", "\"defaults\""] {
                assert!(!code.contains(forbidden), "{file}: {forbidden}");
            }
        }
    }

    /// K0183 S01: the button is made in the Mac's page only (not in the Windows, Linux or Android pages), and the opener is the Mac's.
    #[test]
    fn s01_the_button_is_on_the_mac_page_only() {
        let text = source("settings_associations.rs");
        assert_eq!(text.matches("settings-assoc-open-quicklook").count(), 1);
        let at = text.find("settings-assoc-open-quicklook").unwrap();
        let start = text.rfind("fn ").map(|_| text[..at].rfind("    fn ").unwrap()).unwrap();
        assert!(text[start..at].starts_with("    fn mac_associations"), "the button is inside mac_associations");
        assert!(source("default_app.rs").contains("#[cfg(target_os = \"macos\")]\npub fn open_url_with_system"));
    }

    /// K0185 T4 (R5): `default_app::mac_formats()` covers every openable extension without empty rows or duplicate types.
    #[test]
    fn mac_formats_cover_openable_extensions() {
        let rows = mac_formats();
        assert!(!rows.is_empty());
        let mut all_types: Vec<&str> = Vec::new();
        for (key, id, types) in rows {
            assert!(!key.is_empty() && !id.is_empty());
            assert!(!types.is_empty(), "K0185 T4: {key} has empty type slice");
            let mut seen = std::collections::HashSet::new();
            for &t in *types {
                assert!(seen.insert(t), "K0185 T4: duplicate type {t} in {key}");
                all_types.push(t);
            }
        }
        for ext in ibis_formats::Kind::OPENABLE_EXTENSIONS {
            let group = ibis_formats::document_types::group_of(ext).unwrap_or_else(|| panic!("group_of({ext})"));
            let entry = group.entries.iter().find(|e| e.extension == *ext).unwrap();
            let want = entry.uti.unwrap_or(entry.extension);
            assert!(
                all_types.contains(&want),
                "K0185 T4: openable extension `.{ext}` (type `{want}`) missing from default_app::mac_formats()"
            );
        }
    }
}
