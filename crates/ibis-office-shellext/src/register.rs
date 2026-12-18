// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The registration of the thumbnail and preview handlers in the user's own part of the registry (HKCU; no administrator needed).
//!
//! A handler is registered by the class (`Classes\CLSID\{...}\InprocServer32`, the DLL) and by each extension
//! (`Classes\.pptx\ShellEx\{thumbnail or preview interface id}`, the class). What another program had registered for an extension (Office's
//! own handlers) is kept in `ibisOffice\ShellExtBackup` before it is replaced and put back when ours is taken away.
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

/// The class of the thumbnail handler and of the preview handler.
pub const THUMBNAIL_CLSID: &str = "{5E3E8B8C-6D6F-4C06-9B7A-2A8E1B1D7A01}";
pub const PREVIEW_CLSID: &str = "{5E3E8B8C-6D6F-4C06-9B7A-2A8E1B1D7A02}";
/// The interface ids an extension's `ShellEx` key is named by: `IThumbnailProvider` and `IPreviewHandler`.
const SHELLEX_THUMBNAIL: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
const SHELLEX_PREVIEW: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";
/// The surrogate host the preview handlers run in (`prevhost.exe`, 64 bit).
const PREVIEW_APP_ID: &str = "{6d2b5079-2f0b-48dd-ab7f-97cec514d30b}";

/// Which of the two handlers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Thumbnail,
    Preview,
}

impl Kind {
    fn clsid(self) -> &'static str {
        match self {
            Kind::Thumbnail => THUMBNAIL_CLSID,
            Kind::Preview => PREVIEW_CLSID,
        }
    }
    fn shellex(self) -> &'static str {
        match self {
            Kind::Thumbnail => SHELLEX_THUMBNAIL,
            Kind::Preview => SHELLEX_PREVIEW,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Thumbnail => "thumbnail",
            Kind::Preview => "preview",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Kind::Thumbnail => "ibisOffice Thumbnail Handler",
            Kind::Preview => "ibisOffice Preview Handler",
        }
    }
}

/// What an extension has for one handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing is registered.
    None,
    /// Ours.
    Ours,
    /// Another program's (its class id).
    Other(String),
}

/// Where in the registry things go: the user's own (the real one), or a branch of it that a test uses and removes.
#[derive(Clone, Debug)]
pub struct Store {
    classes: String,
    backup: String,
    app: String,
    preview_list: Option<String>,
}

impl Store {
    /// The real places: `Software\Classes`, `Software\ibisOffice`, and the list of preview handlers.
    pub fn user() -> Self {
        Self { classes: "Software\\Classes".into(), backup: "Software\\ibisOffice\\ShellExtBackup".into(), app: "Software\\ibisOffice\\ShellExt".into(), preview_list: Some("Software\\Microsoft\\Windows\\CurrentVersion\\PreviewHandlers".into()) }
    }

    /// A branch for the tests (`Software\ibisOffice\ShellExtTest\<name>`), apart from every real key; [`Store::remove_test_branch`] takes it away.
    pub fn test(name: &str) -> Self {
        let root = format!("Software\\ibisOffice\\ShellExtTest\\{name}");
        Self { classes: format!("{root}\\Classes"), backup: format!("{root}\\Backup"), app: format!("{root}\\App"), preview_list: None }
    }

    /// Delete the test branch.
    pub fn remove_test_branch(name: &str) {
        let _ = delete_tree(&format!("Software\\ibisOffice\\ShellExtTest\\{name}"));
        // The branch's parents, when nothing else is in them (RegDeleteKey fails for a key that has subkeys).
        for parent in ["Software\\ibisOffice\\ShellExtTest", "Software\\ibisOffice"] {
            let path = wide(parent);
            let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) };
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create(path: &str) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    let path = wide(path);
    let status = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE | KEY_READ, None, &mut key, None) };
    if status == ERROR_SUCCESS { Ok(key) } else { Err(format!("registry {path:?}: {}", status.0)) }
}

fn open(path: &str) -> Option<HKEY> {
    open_in(HKEY_CURRENT_USER, path)
}

fn open_in(root: HKEY, path: &str) -> Option<HKEY> {
    let mut key = HKEY::default();
    let path = wide(path);
    let status = unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) };
    (status == ERROR_SUCCESS).then_some(key)
}

/// Set the value `name` (empty: the key's default) of the key `path` (made when it is not there) to a string.
fn set(path: &str, name: &str, value: &str) -> Result<(), String> {
    let key = create(path)?;
    let (name, data) = (wide(name), wide(value));
    let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2) };
    let status = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) };
    unsafe { let _ = RegCloseKey(key); }
    if status == ERROR_SUCCESS { Ok(()) } else { Err(format!("registry {path}: {}", status.0)) }
}

/// Set a value `name` of no type (REG_NONE, with no data: what `OpenWithProgids` lists a program ID by).
fn set_none(path: &str, name: &str) -> Result<(), String> {
    let key = create(path)?;
    let name = wide(name);
    let status = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_NONE, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if status == ERROR_SUCCESS { Ok(()) } else { Err(format!("registry {path}: {}", status.0)) }
}

/// Whether the key `path` has a value `name`.
fn has_value(path: &str, name: &str) -> bool {
    let Some(key) = open(path) else { return false };
    let name = wide(name);
    let status = unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    status == ERROR_SUCCESS
}

/// Set the number value `name` of the key `path`.
fn set_dword(path: &str, name: &str, value: u32) -> Result<(), String> {
    let key = create(path)?;
    let name = wide(name);
    let status = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_DWORD, Some(&value.to_le_bytes())) };
    unsafe { let _ = RegCloseKey(key); }
    if status == ERROR_SUCCESS { Ok(()) } else { Err(format!("registry {path}: {}", status.0)) }
}

/// The string value `name` of the key `path`, if there is one.
fn get(path: &str, name: &str) -> Option<String> {
    get_in(HKEY_CURRENT_USER, path, name)
}

// limit-ok: the size is what the registry itself reported for the value just asked about (the size of a value of our own key)
fn get_in(root: HKEY, path: &str, name: &str) -> Option<String> {
    let key = open_in(root, path)?;
    let name = wide(name);
    let mut size = 0u32;
    let first = unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, None, Some(&mut size)) };
    let result = if first == ERROR_SUCCESS && size >= 2 {
        let mut buffer = vec![0u16; size as usize / 2 + 1];
        let mut size = (buffer.len() * 2) as u32;
        let second = unsafe { RegQueryValueExW(key, PCWSTR(name.as_ptr()), None, None, Some(buffer.as_mut_ptr() as *mut u8), Some(&mut size)) };
        (second == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).min(buffer.len())]).trim_end_matches('\0').to_string())
    } else {
        None
    };
    unsafe { let _ = RegCloseKey(key); }
    result
}

fn delete_tree(path: &str) -> bool {
    let path = wide(path);
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) };
    status == ERROR_SUCCESS
}

fn delete_value(path: &str, name: &str) {
    if let Some(key) = open_write(path) {
        let name = wide(name);
        unsafe {
            let _ = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            let _ = RegCloseKey(key);
        }
    }
}

fn open_write(path: &str) -> Option<HKEY> {
    let mut key = HKEY::default();
    let path = wide(path);
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, KEY_WRITE, &mut key) };
    (status == ERROR_SUCCESS).then_some(key)
}

fn ext_key(store: &Store, ext: &str, kind: Kind) -> String {
    format!("{}\\.{}\\ShellEx\\{}", store.classes, ext.trim_start_matches('.'), kind.shellex())
}

fn backup_key(store: &Store, ext: &str, kind: Kind) -> String {
    format!("{}\\.{}", store.backup, ext.trim_start_matches('.')).to_string() + "\\" + kind.name()
}

/// The class registrations (the DLL's path for each handler, and the preview handler's entry in the list Explorer reads).
fn register_classes(store: &Store, dll: &Path) -> Result<(), String> {
    let dll = dll.to_string_lossy();
    for kind in [Kind::Thumbnail, Kind::Preview] {
        let key = format!("{}\\CLSID\\{}", store.classes, kind.clsid());
        set(&key, "", kind.title())?;
        if kind == Kind::Preview {
            set(&key, "AppID", PREVIEW_APP_ID)?;
            set(&key, "DisplayName", kind.title())?;
            // The handler writes the stream to a temporary file and starts ibisOffice.exe, which the low-integrity preview host may not do.
            set_dword(&key, "DisableLowILProcessIsolation", 1)?;
        }
        let server = format!("{key}\\InprocServer32");
        set(&server, "", &dll)?;
        set(&server, "ThreadingModel", "Apartment")?;
    }
    if let Some(list) = &store.preview_list {
        set(list, PREVIEW_CLSID, Kind::Preview.title())?;
    }
    Ok(())
}

/// Register the handlers `kinds` for the extensions `exts` (no dot): the classes with the DLL at `dll`, and the exe the DLL asks to draw.
/// What another program had for an extension is kept first (not over a backup already kept).
pub fn register_with(store: &Store, dll: &Path, exe: &Path, exts: &[&str], kinds: &[Kind]) -> Result<(), String> {
    register_classes(store, dll)?;
    set(&store.app, "Exe", &exe.to_string_lossy())?;
    for ext in exts {
        for &kind in kinds {
            let key = ext_key(store, ext, kind);
            if let Some(current) = get(&key, "").filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case(kind.clsid())) {
                let backup = backup_key(store, ext, kind);
                if get(&backup, "").is_none() {
                    set(&backup, "", &current)?;
                }
            }
            set(&key, "", kind.clsid())?;
        }
    }
    Ok(())
}

/// Take our handlers `kinds` away from the extensions `exts`, and put back what was there before (the backup).
pub fn unregister_with(store: &Store, exts: &[&str], kinds: &[Kind]) {
    for ext in exts {
        for &kind in kinds {
            let key = ext_key(store, ext, kind);
            if !get(&key, "").is_some_and(|c| c.eq_ignore_ascii_case(kind.clsid())) {
                continue;
            }
            let backup = backup_key(store, ext, kind);
            match get(&backup, "") {
                Some(old) => {
                    let _ = set(&key, "", &old);
                    delete_tree(&backup);
                }
                None => {
                    delete_tree(&key);
                }
            }
        }
    }
}

/// Take the classes away too (nothing of the DLL is left in the registry).
pub fn unregister_classes_with(store: &Store) {
    for kind in [Kind::Thumbnail, Kind::Preview] {
        delete_tree(&format!("{}\\CLSID\\{}", store.classes, kind.clsid()));
    }
    if let Some(list) = &store.preview_list {
        delete_value(list, PREVIEW_CLSID);
    }
    delete_tree(&store.app);
}

/// What `ext` has now for `kind`: this part of the user's registry (what the merged view of the classes shows over the machine's
/// is looked at for Office's own handlers).
pub fn status_with(store: &Store, ext: &str, kind: Kind) -> State {
    match get(&ext_key(store, ext, kind), "") {
        Some(c) if c.eq_ignore_ascii_case(kind.clsid()) => State::Ours,
        Some(c) if !c.is_empty() => State::Other(c),
        _ => State::None,
    }
}

/// What `ext` has now for `kind` as Windows sees it: the merged view of the classes (the user's over the machine's, so Office's own handlers
/// count). For a test branch, as [`status_with`].
pub fn status_merged(store: &Store, ext: &str, kind: Kind) -> State {
    if store.classes != Store::user().classes {
        return status_with(store, ext, kind);
    }
    let path = format!(".{}\\ShellEx\\{}", ext.trim_start_matches('.'), kind.shellex());
    match get_in(HKEY_CLASSES_ROOT, &path, "") {
        Some(c) if c.eq_ignore_ascii_case(kind.clsid()) => State::Ours,
        Some(c) if !c.is_empty() => State::Other(c),
        _ => State::None,
    }
}

/// The program ID of the kind a file extension belongs to, the icon resource of the executable, and the name Explorer shows as the type: the one rule of
/// `ibis_formats::document_types::windows_kind` (K0185; the app's start asks it too). An extension the app does not open is a document.
pub fn progid_of(ext: &str) -> (&'static str, u32, &'static str) {
    let kind = ibis_formats::document_types::windows_kind(ext).unwrap_or(&ibis_formats::document_types::WINDOWS_KINDS[0]);
    (kind.progid, kind.icon, kind.name)
}

/// ibisOffice among the programs `ext` can be opened with: the kind's program ID (the type's name, its icon from the executable, how it
/// opens) and the extension's `OpenWithProgids` entry. The default program is not taken over (Windows keeps that for the user: the settings).
pub fn register_open_with(store: &Store, exe: &Path, ext: &str) -> Result<(), String> {
    add_open_with(store, exe, ext).map(|_| ())
}

/// [`register_open_with`], writing only what is not there yet or not what it should be, and the number of writes (K0185: a start of a newer version in the
/// same folder adds the kinds and extensions the older one did not have, and a start with nothing to change writes nothing). What other programs put in
/// the extension's `OpenWithProgids` stays; one of ibisOffice's own program IDs that is not the extension's kind (an older version's) is taken out of it.
pub fn add_open_with(store: &Store, exe: &Path, ext: &str) -> Result<usize, String> {
    let (progid, icon, name) = progid_of(ext);
    let exe = exe.to_string_lossy();
    let key = format!("{}\\{progid}", store.classes);
    let mut writes = 0;
    for (path, value) in [
        (key.clone(), name.to_string()),
        (format!("{key}\\DefaultIcon"), format!("\"{exe}\",-{icon}")),
        (format!("{key}\\shell\\open\\command"), format!("\"{exe}\" \"%1\"")),
    ] {
        if get(&path, "").as_deref() != Some(value.as_str()) {
            set(&path, "", &value)?;
            writes += 1;
        }
    }
    let list = format!("{}\\.{}\\OpenWithProgids", store.classes, ext.trim_start_matches('.'));
    for other in ibis_formats::document_types::WINDOWS_KINDS.iter().map(|k| k.progid).filter(|p| *p != progid) {
        if has_value(&list, other) {
            delete_value(&list, other);
            writes += 1;
        }
    }
    if !has_value(&list, progid) {
        set_none(&list, progid)?;
        writes += 1;
    }
    Ok(writes)
}

/// Take ibisOffice out of the programs `ext` opens with, by every program ID of its own (an older version's kind of the extension too; the program IDs' own keys
/// stay: the other extensions of the kind use them).
pub fn unregister_open_with(store: &Store, ext: &str) {
    let list = format!("{}\\.{}\\OpenWithProgids", store.classes, ext.trim_start_matches('.'));
    for kind in &ibis_formats::document_types::WINDOWS_KINDS {
        delete_value(&list, kind.progid);
    }
}

/// Whether the extension's `OpenWithProgids` lists `progid` (any program's).
pub fn open_with_lists(store: &Store, ext: &str, progid: &str) -> bool {
    has_value(&format!("{}\\.{}\\OpenWithProgids", store.classes, ext.trim_start_matches('.')), progid)
}

/// For the tests: `progid` in the extension's `OpenWithProgids` (what an older version or another program put there).
pub fn put_open_with_progid(store: &Store, ext: &str, progid: &str) -> Result<(), String> {
    set_none(&format!("{}\\.{}\\OpenWithProgids", store.classes, ext.trim_start_matches('.')), progid)
}

/// Whether `ext` lists ibisOffice among the programs it opens with.
pub fn open_with_registered(store: &Store, ext: &str) -> bool {
    let (progid, _, _) = progid_of(ext);
    has_value(&format!("{}\\.{}\\OpenWithProgids", store.classes, ext.trim_start_matches('.')), progid)
}

/// The real places, for the app's settings page and the DLL's own registration.
pub fn register(dll: &Path, exe: &Path, exts: &[&str], kinds: &[Kind]) -> Result<(), String> {
    register_with(&Store::user(), dll, exe, exts, kinds)?;
    notify_changed();
    Ok(())
}

pub fn unregister(exts: &[&str], kinds: &[Kind]) {
    unregister_with(&Store::user(), exts, kinds);
    notify_changed();
}

/// Take the classes away (nothing of the DLL is left in the user's registry).
pub fn unregister_classes() {
    unregister_classes_with(&Store::user());
    notify_changed();
}

pub fn status(ext: &str, kind: Kind) -> State {
    status_with(&Store::user(), ext, kind)
}

/// Explorer is told the associations changed (it then asks the handlers again).
pub fn notify_changed() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// For the tests: another program's handler `clsid` for `ext` in the store (what Office registers), so that taking it over and giving it back can be tried.
pub fn set_other_handler(store: &Store, ext: &str, kind: Kind, clsid: &str) -> Result<(), String> {
    set(&ext_key(store, ext, kind), "", clsid)
}

/// The exe the registration says the DLL asks to draw.
pub fn registered_exe() -> Option<PathBuf> {
    get(&Store::user().app, "Exe").map(PathBuf::from)
}

/// The same for a store (the user's or a test branch).
pub fn registered_exe_with(store: &Store) -> Option<PathBuf> {
    get(&store.app, "Exe").map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test's branch goes away when the test ends, also when an assertion fails on the way.
    struct Gone(String);

    impl Drop for Gone {
        fn drop(&mut self) {
            Store::remove_test_branch(&self.0);
        }
    }

    /// Taking one extension out of "Open with" leaves the program ID's own keys (the type's name, icon, command) and the other extensions of its
    /// kind as they are; what the app itself registered at start (the same keys) is treated the same.
    #[test]
    fn unregistering_one_extension_keeps_the_program_id_and_the_others() {
        let name = format!("k{}", std::process::id());
        let store = Store::test(&name);
        let _gone = Gone(name.clone());
        let exe = Path::new("C:\\x\\ibisOffice.exe");
        register_open_with(&store, exe, "pptx").unwrap();
        register_open_with(&store, exe, "odp").unwrap();
        unregister_open_with(&store, "pptx");
        assert!(!open_with_registered(&store, "pptx"));
        assert!(open_with_registered(&store, "odp"), "the other extension of the kind stays");
        let command = format!("{}\\ibisOffice.Presentation\\shell\\open\\command", store.classes);
        assert!(get(&command, "").is_some(), "the program ID is still there");
        unregister_open_with(&store, "odp");
        assert!(get(&command, "").is_some(), "the program ID is not taken away with the last extension either (the app's own start registers it)");
        Store::remove_test_branch(&name);
    }

    /// K0185: a newer version adds what an older one did not write. `.pdf` listed by an older version as a document becomes a viewer, another program's entry in
    /// the extension's list stays, and a second time nothing is written.
    #[test]
    fn a_newer_version_adds_what_is_missing_and_keeps_other_programs() {
        let name = format!("a{}", std::process::id());
        let store = Store::test(&name);
        let _gone = Gone(name.clone());
        let exe = Path::new("C:\\x\\ibisOffice.exe");
        let list = format!("{}\\.pdf\\OpenWithProgids", store.classes);
        set_none(&list, "ibisOffice.Document").unwrap();
        set_none(&list, "Other.Reader").unwrap();
        assert!(add_open_with(&store, exe, "pdf").unwrap() > 0);
        assert!(has_value(&list, "ibisOffice.Viewer"), "the viewer kind");
        assert!(!has_value(&list, "ibisOffice.Document"), "the older version's kind of .pdf is taken out");
        assert!(has_value(&list, "Other.Reader"), "another program's entry stays");
        assert_eq!(get(&format!("{}\\ibisOffice.Viewer\\DefaultIcon", store.classes), "").as_deref(), Some("\"C:\\x\\ibisOffice.exe\",-2"));
        assert_eq!(add_open_with(&store, exe, "pdf").unwrap(), 0, "nothing to change, nothing written");
        unregister_open_with(&store, "pdf");
        assert!(has_value(&list, "Other.Reader") && !has_value(&list, "ibisOffice.Viewer"));
        Store::remove_test_branch(&name);
    }

    /// The "open with" registration: the program ID and the extension's entry are written, and taken away again.
    #[test]
    fn open_with_registers_and_unregisters() {
        let name = format!("o{}", std::process::id());
        let store = Store::test(&name);
        let _gone = Gone(name.clone());
        let exe = Path::new("C:\\x\\ibisOffice.exe");
        assert!(!open_with_registered(&store, "pptx"));
        register_open_with(&store, exe, "pptx").unwrap();
        assert!(open_with_registered(&store, "pptx"));
        assert!(!open_with_registered(&store, "docx"), "another extension is not listed");
        assert_eq!(get(&format!("{}\\ibisOffice.Presentation\\shell\\open\\command", store.classes), "").as_deref(), Some("\"C:\\x\\ibisOffice.exe\" \"%1\""));
        assert_eq!(get(&format!("{}\\ibisOffice.Presentation\\DefaultIcon", store.classes), "").as_deref(), Some("\"C:\\x\\ibisOffice.exe\",-4"));
        unregister_open_with(&store, "pptx");
        assert!(!open_with_registered(&store, "pptx"));
        assert_eq!(progid_of("md").0, "ibisOffice.Document");
        assert_eq!(progid_of(".xlsx").0, "ibisOffice.Spreadsheet");
        // K0185: every openable extension is registered under the kind of its group (`ibis_formats::document_types::windows_kinds`), the converted texts as documents.
        for (progid, extensions) in ibis_formats::document_types::windows_kinds() {
            for ext in extensions {
                assert_eq!(progid_of(&ext).0, progid, "{ext}");
            }
        }
        for ext in ibis_formats::Kind::OPENABLE_EXTENSIONS {
            assert!(ibis_formats::document_types::windows_kinds().iter().any(|(p, e)| *p == progid_of(ext).0 && e.contains(&format!(".{ext}"))), "{ext}");
        }
        Store::remove_test_branch(&name);
    }

    /// The registration writes the class and the extension's keys (under a test branch of HKCU, never HKLM), puts back what was there, and
    /// leaves nothing.
    #[test]
    fn registers_backs_up_and_restores() {
        let name = format!("t{}", std::process::id());
        let store = Store::test(&name);
        let _gone = Gone(name.clone());
        let (dll, exe) = (Path::new("C:\\x\\ibis_office_shellext.dll"), Path::new("C:\\x\\ibisOffice.exe"));
        // Another program's thumbnail handler is there already.
        set(&ext_key(&store, "pptx", Kind::Thumbnail), "", "{AAAAAAAA-0000-0000-0000-000000000000}").unwrap();
        assert_eq!(status_with(&store, "pptx", Kind::Thumbnail), State::Other("{AAAAAAAA-0000-0000-0000-000000000000}".into()));
        register_with(&store, dll, exe, &["pptx", "docx"], &[Kind::Thumbnail, Kind::Preview]).unwrap();
        for ext in ["pptx", "docx"] {
            assert_eq!(status_with(&store, ext, Kind::Thumbnail), State::Ours, "{ext}");
            assert_eq!(status_with(&store, ext, Kind::Preview), State::Ours, "{ext}");
        }
        assert_eq!(get(&format!("{}\\CLSID\\{}\\InprocServer32", store.classes, THUMBNAIL_CLSID), "").as_deref(), Some("C:\\x\\ibis_office_shellext.dll"));
        assert_eq!(get(&format!("{}\\CLSID\\{}\\InprocServer32", store.classes, PREVIEW_CLSID), "ThreadingModel").as_deref(), Some("Apartment"));
        assert_eq!(get(&format!("{}\\CLSID\\{}", store.classes, PREVIEW_CLSID), "AppID").as_deref(), Some(PREVIEW_APP_ID));
        assert_eq!(get(&store.app, "Exe").as_deref(), Some("C:\\x\\ibisOffice.exe"));
        // Registering again keeps the first backup (the other program's), not ours.
        register_with(&store, dll, exe, &["pptx"], &[Kind::Thumbnail]).unwrap();
        // Taking ours away puts the other's back; where nothing was before, nothing is left.
        unregister_with(&store, &["pptx", "docx"], &[Kind::Thumbnail, Kind::Preview]);
        assert_eq!(status_with(&store, "pptx", Kind::Thumbnail), State::Other("{AAAAAAAA-0000-0000-0000-000000000000}".into()));
        assert_eq!(status_with(&store, "pptx", Kind::Preview), State::None);
        assert_eq!(status_with(&store, "docx", Kind::Thumbnail), State::None);
        unregister_classes_with(&store);
        assert!(get(&format!("{}\\CLSID\\{}\\InprocServer32", store.classes, THUMBNAIL_CLSID), "").is_none());
        Store::remove_test_branch(&name);
        assert!(open(&format!("Software\\ibisOffice\\ShellExtTest\\{name}")).is_none(), "nothing is left");
    }

    /// K0260 T20: `.eml` is included in `drawn_extensions()`, backs up an existing Outlook CLSID into
    /// `ShellExtBackup`, restores the exact Outlook CLSID on unregister, and leaves `.docx` untouched.
    #[test]
    fn eml_t20_shellext_register_backup_restore_preserves_outlook() {
        let drawn = ibis_formats::document_types::drawn_extensions();
        assert!(drawn.contains(&ibis_formats::document_types::EXT_EML), "drawn_extensions must include eml");

        let name = format!("k0260_t20_{}", std::process::id());
        let store = Store::test(&name);
        let _gone = Gone(name.clone());
        let (dll, exe) = (Path::new("C:\\x\\ibis_office_shellext.dll"), Path::new("C:\\x\\ibisOffice.exe"));

        // Existing Outlook handlers on `.eml` and another handler on `.docx`.
        let outlook_preview = "{B9815375-5D7F-4CE2-9245-C9D4DA436934}";
        let outlook_thumb = "{E357FCCD-A995-4576-B01F-234630154E96}";
        let word_preview = "{84F66100-FF7C-4FB4-B0C0-02CD7FB668FE}";
        set(&ext_key(&store, "eml", Kind::Preview), "", outlook_preview).unwrap();
        set(&ext_key(&store, "eml", Kind::Thumbnail), "", outlook_thumb).unwrap();
        set(&ext_key(&store, "docx", Kind::Preview), "", word_preview).unwrap();

        // Register `.eml` only -> swaps `.eml` to Ours, backs up Outlook CLSIDs, does not touch `.docx`.
        register_with(&store, dll, exe, &["eml"], &[Kind::Thumbnail, Kind::Preview]).unwrap();
        assert_eq!(status_with(&store, "eml", Kind::Preview), State::Ours);
        assert_eq!(status_with(&store, "eml", Kind::Thumbnail), State::Ours);
        assert_eq!(status_with(&store, "docx", Kind::Preview), State::Other(word_preview.into()));

        // Re-registering must keep the original Outlook backup, not overwrite it with Ours.
        register_with(&store, dll, exe, &["eml"], &[Kind::Thumbnail, Kind::Preview]).unwrap();

        // Unregister `.eml` -> restores Outlook CLSIDs identically and still leaves `.docx` untouched.
        unregister_with(&store, &["eml"], &[Kind::Thumbnail, Kind::Preview]);
        assert_eq!(status_with(&store, "eml", Kind::Preview), State::Other(outlook_preview.into()));
        assert_eq!(status_with(&store, "eml", Kind::Thumbnail), State::Other(outlook_thumb.into()));
        assert_eq!(status_with(&store, "docx", Kind::Preview), State::Other(word_preview.into()));

        unregister_classes_with(&store);
        Store::remove_test_branch(&name);
    }
}
