// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The menu at the file name in the title bar (the document, spreadsheet and presentation screens alike): a small ▾ right of the
//! name opens ファイル名をコピー / ファイルパスをコピー / ファイル名を変更….
//!
//! 変更 renames the file ON DISK at once (`std::fs::rename`, inside its folder; the extension stays, and is not editable). It never
//! overwrites a file. A failure is told in the common message box (`show_alert`) and the dialog stays, so the name can be corrected.
//! A rename leaves the window's content alone (an unsaved document stays unsaved, with its changes); the window title, the recent
//! files, the watching for other apps' changes and the path the next save writes to all follow the new name.
//!
//! The browser version has no file path: its ▾ is there only when a host gave `renameFile` or `getFileLocation` (`host.rs`), and the
//! rename is the host's (`HostRename` below; the checks of the name are the same for both). 「パスの取得」 asks the host for the place.

use std::path::PathBuf;
#[cfg(not(target_family = "wasm"))]
use std::path::Path;

use gpui_kit::component::input::InputState;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::chrome::{ActionButtonKind, ActionDefinition, MenuEntry, MenuItem, SidebarPanel};
use crate::editor::BaseEditor;
use crate::palette::rgb;
use crate::i18n::{format, text};

/// A file name's longest length in bytes (what the common file systems allow).
const NAME_MAX_BYTES: usize = 255;

/// The dialog's state: the name without its extension, as it is being edited, and the extension that stays.
pub struct RenameFileState {
    pub input: Entity<InputState>,
    /// With its dot (`.docx`), as the file has it; empty for a file with none.
    pub extension: String,
}

/// Why a file cannot be renamed.
#[derive(Debug, PartialEq, Eq)]
pub enum RenameError {
    Empty,
    BadChar(char),
    BadEnd,
    Reserved(String),
    TooLong,
    Missing(PathBuf),
    Exists(String),
    Permission(PathBuf),
    ReadOnly(PathBuf),
    /// Another app has the file open (Windows' sharing violation).
    #[cfg_attr(not(windows), allow(dead_code))]
    InUse(PathBuf),
    Other(String),
}

impl RenameError {
    /// The message of the message box, in the UI's language.
    pub fn message(&self) -> String {
        match self {
            Self::Empty => text("shell.rename-file.error-empty").to_string(),
            Self::BadChar(c) => format("shell.rename-file.error-char", &[("char", &c)]),
            Self::BadEnd => text("shell.rename-file.error-end").to_string(),
            Self::Reserved(name) => format("shell.rename-file.error-reserved", &[("name", name)]),
            Self::TooLong => text("shell.rename-file.error-long").to_string(),
            Self::Missing(path) => format("shell.rename-file.error-missing", &[("path", &path.display())]),
            Self::Exists(name) => format("shell.rename-file.error-exists", &[("name", name)]),
            Self::Permission(path) => format("shell.rename-file.error-permission", &[("path", &path.display())]),
            Self::ReadOnly(path) => format("shell.rename-file.error-readonly", &[("path", &path.display())]),
            Self::InUse(path) => format("shell.rename-file.error-in-use", &[("path", &path.display())]),
            Self::Other(error) => format("shell.rename-file.error-other", &[("error", error)]),
        }
    }
}

/// Whether `name` (without the extension) is one the system reserves (Windows only: CON, NUL, COM1…).
fn is_reserved(name: &str) -> bool {
    if !cfg!(target_os = "windows") {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0')
}

/// The name `typed` (without the extension; the extension is stripped if it was typed too) checked for a file whose extension is `ext`
/// (with its dot): the whole new name. The checks of a name are the same for the desktop (the file system) and the host.
pub(crate) fn check_name(typed: &str, ext: &str) -> Result<String, RenameError> {
    let mut stem = typed.trim();
    if !ext.is_empty() && stem.len() > ext.len() && stem.is_char_boundary(stem.len() - ext.len()) && stem[stem.len() - ext.len()..].eq_ignore_ascii_case(ext) {
        stem = stem[..stem.len() - ext.len()].trim_end();
    }
    if stem.is_empty() {
        return Err(RenameError::Empty);
    }
    if let Some(c) = stem.chars().find(|c| c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err(RenameError::BadChar(c));
    }
    if stem.ends_with('.') || stem.ends_with(' ') {
        return Err(RenameError::BadEnd);
    }
    if is_reserved(stem) {
        return Err(RenameError::Reserved(stem.to_string()));
    }
    let name = format!("{stem}{ext}");
    if name.len() > NAME_MAX_BYTES {
        return Err(RenameError::TooLong);
    }
    Ok(name)
}

/// [`check_name`], and the new name as a path next to `old`: `None` when it is the file's own name.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn rename_target(old: &Path, typed: &str, ext: &str) -> Result<Option<PathBuf>, RenameError> {
    let name = check_name(typed, ext)?;
    let new = old.with_file_name(&name);
    if new == old {
        return Ok(None);
    }
    if std::fs::symlink_metadata(old).is_err() {
        return Err(RenameError::Missing(old.to_path_buf()));
    }
    // A name that differs only in case is the same file on a case-insensitive file system: it is a rename, not a clash.
    if std::fs::symlink_metadata(&new).is_ok() {
        let same = matches!((std::fs::canonicalize(old), std::fs::canonicalize(&new)), (Ok(a), Ok(b)) if a == b);
        if !same {
            return Err(RenameError::Exists(name));
        }
    }
    Ok(Some(new))
}

/// The error of `std::fs::rename` as the message box tells it.
#[cfg(not(target_family = "wasm"))]
fn io_error(old: &Path, error: &std::io::Error) -> RenameError {
    use std::io::ErrorKind;
    #[cfg(unix)]
    const EROFS: i32 = 30;
    #[cfg(windows)]
    const ERROR_SHARING_VIOLATION: i32 = 32;
    match error.kind() {
        ErrorKind::NotFound => return RenameError::Missing(old.to_path_buf()),
        ErrorKind::AlreadyExists => return RenameError::Exists(String::new()),
        _ => {}
    }
    #[cfg(unix)]
    if error.raw_os_error() == Some(EROFS) {
        return RenameError::ReadOnly(old.to_path_buf());
    }
    #[cfg(windows)]
    if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION) {
        return RenameError::InUse(old.to_path_buf());
    }
    if error.kind() == ErrorKind::PermissionDenied {
        return RenameError::Permission(old.to_path_buf());
    }
    RenameError::Other(error.to_string())
}

/// Rename `old` to the name `typed` (see [`rename_target`]) on disk. `Ok(None)` when the name is the file's own (nothing done).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn rename_on_disk(old: &Path, typed: &str, ext: &str) -> Result<Option<PathBuf>, RenameError> {
    let Some(new) = rename_target(old, typed, ext)? else { return Ok(None) };
    match std::fs::rename(old, &new) {
        Ok(()) => Ok(Some(new)),
        Err(error) => Err(match io_error(old, &error) {
            RenameError::Exists(_) => RenameError::Exists(new.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            other => other,
        }),
    }
}

/// Whether the ▾ has to do with a host: it is connected and gave a function the menu uses, and the document is its own.
fn host_menu() -> bool {
    let caps = crate::host::capabilities();
    crate::host::is_connected() && (caps.rename_file || caps.get_file_location)
}

/// Target tab metadata for the single shared file-name menu (`K0267`).
/// Resolved from either the active document (mobile title tap) or any tab by immutable `document_id`
/// (desktop tab right-click), so inactive tabs and externally closed tabs are handled safely.
pub(crate) struct FileNameMenuTarget {
    pub(crate) document_id: u64,
    pub(crate) has_path: bool,
    pub(crate) host_bound: bool,
    pub(crate) read_only: bool,
    #[cfg(not(target_family = "wasm"))]
    pub(crate) has_law_source: bool,
    /// Omit inner separators between copy/rename/law items when embedded as the upper section of the tab context menu (`K0267` R2).
    pub(crate) compact_separators: bool,
}

/// Build the single shared file-name menu entries (`copy-name`, `copy-path`/`get-path`, `rename`, optional `compare.law-command`).
/// Shared between desktop tab right-click (`chrome/tab_bar.rs`) and mobile title name tap (`file_name_menu_button`, `K0088`).
pub(crate) fn file_name_menu_entries(target: FileNameMenuTarget) -> Vec<MenuEntry> {
    let on_host = host_menu();
    let caps = crate::host::capabilities();
    let doc_id = target.document_id;
    let items: Vec<MenuEntry> = if on_host && (target.host_bound || !target.has_path) {
        let mut v = vec![
            MenuItem::tr("shell.file-name-menu.copy-name")
                .icon("content_copy")
                .on(move |e, _, cx| e.copy_file_name_for_tab(doc_id, cx))
                .into(),
            MenuItem::tr("shell.file-name-menu.get-path")
                .icon("link")
                .disabled(!(caps.get_file_location && target.host_bound))
                .on(move |e, _, cx| e.host_get_file_location_for_tab(doc_id, cx))
                .into(),
        ];
        if !target.compact_separators {
            v.push(MenuEntry::Separator);
        }
        v.push(
            MenuItem::tr("shell.file-name-menu.rename")
                .icon("edit")
                .disabled(!(caps.rename_file && target.host_bound) || target.read_only)
                .on(move |e, window, cx| e.open_rename_file_dialog_for_tab(doc_id, window, cx))
                .into(),
        );
        v
    } else {
        let mut v = vec![
            MenuItem::tr("shell.file-name-menu.copy-name")
                .icon("content_copy")
                .on(move |e, _, cx| e.copy_file_name_for_tab(doc_id, cx))
                .into(),
            MenuItem::tr("shell.file-name-menu.copy-path")
                .icon("link")
                .disabled(!target.has_path)
                .on(move |e, _, cx| e.copy_file_path_for_tab(doc_id, cx))
                .into(),
        ];
        if !target.compact_separators {
            v.push(MenuEntry::Separator);
        }
        v.push(
            MenuItem::tr("shell.file-name-menu.rename")
                .icon("edit")
                .disabled(!target.has_path || target.read_only)
                .on(move |e, window, cx| e.open_rename_file_dialog_for_tab(doc_id, window, cx))
                .into(),
        );
        v
    };
    #[cfg(not(target_family = "wasm"))]
    let items = if !on_host && target.has_law_source {
        let mut items = items;
        if !target.compact_separators {
            items.push(MenuEntry::Separator);
        }
        items.push(
            MenuItem::tr("compare.law-command")
                .icon("compare")
                .on(move |e, window, cx| e.compare_documents_for_tab(doc_id, window, cx))
                .into(),
        );
        items
    } else {
        items
    };
    items
}

impl BaseEditor {
    /// Snapshot the active tab's file-name menu target metadata.
    fn file_name_menu_target_active(&self, compact_separators: bool) -> FileNameMenuTarget {
        #[cfg(not(target_family = "wasm"))]
        // A phone's working copy has no path of the user's to copy, and its name is not the original's: renaming it would leave the original as it is and lose the way back to it (K0305 A16).
        let has_path = self.path.as_deref().is_some_and(|path| !crate::working_copy::is_copy_path(path, crate::mobile_os::is_mobile_os()));
        #[cfg(target_family = "wasm")]
        let has_path = false;
        FileNameMenuTarget {
            document_id: self.active_document_id(),
            has_path,
            host_bound: self.is_host_bound(),
            read_only: self.is_read_only(),
            #[cfg(not(target_family = "wasm"))]
            has_law_source: self.has_law_source(),
            compact_separators,
        }
    }

    /// Build the shared file-name menu entries for the tab identified by immutable `document_id` (`K0267`).
    /// Works for both active and inactive tabs without changing the active tab.
    pub fn file_name_menu_entries_for_tab(&mut self, document_id: u64, compact_separators: bool) -> Option<Vec<MenuEntry>> {
        self.with_tab_active(document_id, |this| this.file_name_menu_target_active(compact_separators))
            .map(file_name_menu_entries)
    }

    /// Narrow (`< 720px`) title-row file-name button (`K0269` D1/D2/D6 / `K0088`):
    /// always rendered for saved and unsaved documents alike; tapping/clicking opens the shared `PopupMenu`
    /// (`chrome::tab_bar::open_narrow_title_tab_menu`) anchored directly below the button.
    pub(crate) fn narrow_title_file_name_button(&self, editor: &WeakEntity<BaseEditor>, name: SharedString, name_room: Option<f32>, cx: &App) -> AnyElement {
        let editor = editor.clone();
        let bounds_slot = self.title_file_name_bounds.clone();
        let bounds_for_click = bounds_slot.clone();
        let disabled = self.dialog_is_modal();
        let pressed = cx.theme().tokens.button_active;
        // The name is the button: its words, 28 points high, as wide as its words (the row truncates it).
        // Uses `div().id("title-file-name")` with explicit `on_mouse_down` stop-propagation + `on_click`
        // (matching `TitleButton` and `doc-tab-new-menu`) so both mouse clicks and raw `TouchEvent` taps
        // reliably trigger while drags/long-presses/modal overlays remain blocked (`K0088` FN5/FN6).
        let button = div()
            .id("title-file-name")
            .relative()
            .h(px(ibis_office_base::touch_mode::control_height(28.)))
            .px(px(6.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .text_size(px(15.))
            .text_color(rgb(crate::chrome::TEXT))
            .when_some(name_room, |d, room| d.max_w(px(room)))
            .child(div().min_w_0().whitespace_nowrap().truncate().child(name))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        bounds_slot.set(Some(bounds));
                    },
                )
                .absolute()
                .inset_0(),
            )
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(crate::palette::shade(0.27, 0.08)))
                    .active(move |s| s.bg(pressed))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, window, cx| {
                        let anchor = match bounds_for_click.get() {
                            Some(b) if f32::from(b.size.width) > 0.0 => point(b.left(), b.bottom() + px(4.)),
                            _ => point(event.position().x, px(crate::chrome::title_row_height() + 4.)),
                        };
                        let _ = editor.update(cx, |this, cx| {
                            crate::chrome::tab_bar::open_narrow_title_tab_menu(this, anchor, window, cx);
                        });
                        cx.stop_propagation();
                    })
            });
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let button = crate::scenario::button_probe::observe_control(button, "title-file-name".into());
        button.into_any_element()
    }

    /// Resolve the displayable file name (with extension, or tab display label for unsaved tabs) of the currently active tab.
    fn resolve_copy_file_name_active(&self) -> String {
        #[cfg(not(target_family = "wasm"))]
        let from_path = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        #[cfg(target_family = "wasm")]
        let from_path: Option<String> = None;
        from_path
            .or_else(|| self.file_name.as_ref().map(|n| n.to_string()))
            .unwrap_or_else(|| self.display_title_formatted())
    }

    /// ファイル名をコピー: the name with its extension (for the tab with `document_id`, without switching active tab).
    pub(crate) fn copy_file_name_for_tab(&mut self, document_id: u64, cx: &mut Context<Self>) {
        let Some(name) = self.with_tab_active(document_id, |this| this.resolve_copy_file_name_active()) else {
            return;
        };
        if name.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(name));
        self.show_toast(text("shell.toast.copied"), cx);
    }

    /// ファイルパスをコピー: the full path of the tab with `document_id`, without switching active tab.
    pub(crate) fn copy_file_path_for_tab(&mut self, document_id: u64, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(Some(path)) = self.with_tab_active(document_id, |this| {
                this.path.as_ref().map(|p| crate::plain_path::plain(p).to_string_lossy().into_owned())
            }) else {
                return;
            };
            cx.write_to_clipboard(ClipboardItem::new_string(path));
            self.show_toast(text("shell.toast.copied"), cx);
        }
        #[cfg(target_family = "wasm")]
        let _ = (document_id, cx);
    }

    /// パスの取得: the host's `getFileLocation` for the tab with `document_id` (without switching active tab).
    pub(crate) fn host_get_file_location_for_tab(&mut self, document_id: u64, cx: &mut Context<Self>) {
        let Some(bridge) = crate::host::bridge_with(|c| c.get_file_location) else { return };
        let Some(file_id) = self.with_tab_active(document_id, |this| this.host.binding.as_ref().and_then(|b| b.file_id.clone())) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = bridge.get_file_location(file_id).await;
            this.update(cx, |this, cx| match result {
                Ok(url) => {
                    // The browser can refuse the clipboard (no permission): that is told in the status bar, not left as an unhandled rejection.
                    #[cfg(not(target_family = "wasm"))]
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(url));
                        this.show_toast(text("shell.toast.copied"), cx);
                    }
                    #[cfg(target_family = "wasm")]
                    cx.spawn(async move |this, cx| {
                        let copied = crate::web::copy_text(&url).await;
                        this.update(cx, |this, cx| {
                            if copied {
                                this.show_toast(text("shell.toast.copied"), cx);
                            } else {
                                this.set_status(text("shell.file-name-menu.path-copy-failed").to_string(), cx);
                            }
                        })
                        .ok();
                    })
                    .detach();
                }
                Err(failure) => {
                    let message = failure.message.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| text("shell.host-file.error-path").to_string());
                    this.show_alert(text("shell.host-file.error-path-title"), message.into(), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// パスの取得 (active tab).
    pub fn host_get_file_location(&mut self, cx: &mut Context<Self>) {
        self.host_get_file_location_for_tab(self.active_document_id(), cx);
    }

    /// ファイル名を変更… for the tab with `document_id` (switches to that tab first if inactive; no-op if closed).
    pub(crate) fn open_rename_file_dialog_for_tab(&mut self, document_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.tab_index_by_document_id(document_id) else {
            return;
        };
        if idx != self.active_tab {
            self.select_tab(idx, window, cx);
        }
        self.open_rename_file_dialog(window, cx);
    }

    /// 法令比較 for the tab with `document_id` (switches to that tab first if inactive; no-op if closed).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn compare_documents_for_tab(&mut self, document_id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.tab_index_by_document_id(document_id) else {
            return;
        };
        if idx != self.active_tab {
            self.select_tab(idx, window, cx);
        }
        self.compare_documents(window, cx);
    }

    /// ファイル名を変更…: the dialog with the name (without its extension) to edit.
    pub fn open_rename_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        #[cfg(target_family = "wasm")]
        let name: Option<String> = None;
        // A host's document is renamed by the host: its name is the window's (the desktop's path is for the file system's).
        let Some(name) = (if self.is_host_bound() { self.file_name.as_ref().map(|n| n.to_string()) } else { name.or_else(|| self.file_name.as_ref().map(|n| n.to_string())) }) else { return };
        self.end_text_edit(window, cx);
        if self.dialog.active {
            self.close_dialog(window, cx);
        }
        let (stem, extension) = match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
            _ => (name.clone(), String::new()),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(stem));
        // The name opens all selected, so typing replaces it (K0040).
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.rename_file = Some(RenameFileState { input, extension });
        self.sidebar_open = true;
        cx.notify();
    }

    /// 名前を変更 of the dialog: with a host, its `renameFile`; else rename the file on disk, then make the window follow it. An error is
    /// told in the message box and the dialog stays, so the name can be corrected.
    pub fn apply_rename_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((typed, ext)) = self.rename_file.as_ref().map(|s| (s.input.read(cx).value().to_string(), s.extension.clone())) else { return };
        if self.is_host_bound() {
            return self.apply_rename_on_host(typed, ext, window, cx);
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(old) = self.path.clone() else { return };
            match rename_on_disk(&old, &typed, &ext) {
                Ok(None) => self.close_dialog(window, cx),
                Ok(Some(new)) => {
                    self.close_dialog(window, cx);
                    self.adopt_renamed_path(&old, &new, window, cx);
                    self.set_status(text("shell.file-name-menu.renamed").to_string(), cx);
                }
                Err(error) => self.show_alert(text("shell.rename-file.error-title"), error.message().into(), cx),
            }
        }
    }

    /// 名前を変更 with a host: the host renames (it holds the lock and the permission); the document keeps its edits, and the window
    /// takes the name and version the host gives back. A refusal is told in the message box with the host's words.
    fn apply_rename_on_host(&mut self, typed: String, ext: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = match check_name(&typed, &ext) {
            Ok(name) => name,
            Err(error) => return self.show_alert(text("shell.rename-file.error-title"), error.message().into(), cx),
        };
        if self.file_name.as_ref().is_some_and(|n| n.as_ref() == name) {
            return self.close_dialog(window, cx);
        }
        let Some(bridge) = crate::host::bridge_with(|c| c.rename_file) else { return };
        let Some((file_id, version)) = self.host.binding.as_ref().map(|b| (b.file_id.clone(), b.version.clone())) else { return };
        let doc_id = self.active_document_id();
        cx.spawn_in(window, async move |this, cx| {
            let result = bridge.rename_file(file_id, name, version).await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(renamed) => {
                    let still_active = this.active_document_id() == doc_id;
                    this.with_tab_active(doc_id, |this| {
                        if let Some(binding) = &mut this.host.binding {
                            binding.version = renamed.version.clone();
                        }
                        this.file_name = Some(renamed.name.clone().into());
                    });
                    if still_active {
                        window.set_window_title(&format!("{} - ibisOffice", renamed.name));
                        this.close_dialog(window, cx);
                        this.set_status(text("shell.file-name-menu.renamed").to_string(), cx);
                    }
                    this.sync_open_documents_now(window, cx);
                }
                Err(failure) => {
                    let message = failure.message.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| text("shell.host-file.error-rename").to_string());
                    this.show_alert(text("shell.rename-file.error-title"), message.into(), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The file at `old` is now at `new` (same folder): the path saving writes to, the name and title, the recent files, the watching for
    /// other apps' changes. The windows that show the same workbook or document (a second window) follow too.
    #[cfg(not(target_family = "wasm"))]
    fn adopt_renamed_path(&mut self, old: &Path, new: &Path, window: &mut Window, cx: &mut Context<Self>) {
        // The list keeps the path as `add` stored it (the absolute one).
        crate::recent_files::remove(old);
        if let Ok(absolute) = crate::plain_path::canonical(old) {
            crate::recent_files::remove(&absolute);
        }
        // K0170 (recent_files_rule): the file renamed is at its new path.
        self.recent_files = crate::recent_files::add(new);
        crate::app::set_app_menus(cx);
        self.follow_renamed_path(new, window, cx);
        let me = cx.entity_id();
        let peers = if self.format_info().several_windows.is_some() { Self::find_other_matching_windows(self.file_id, me, cx) } else { Vec::new() };
        for (handle, peer) in peers {
            let new = new.to_path_buf();
            let _ = handle.update(cx, |_, window, app| peer.update(app, |peer, cx| peer.follow_renamed_path(&new, window, cx)));
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn follow_renamed_path(&mut self, new: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let name: SharedString = new.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
        self.file_name = Some(name);
        // Updates the document's file, the stamp the watching compares with (a rename keeps the file's time and size) and the folder watched.
        self.set_file_path(Some(new.to_path_buf()));
        self.watch.asked = None;
        self.refresh_window_title(window);
        cx.notify();
    }

    /// The dialog's panel.
    pub(crate) fn rename_file_panel_if_open(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let state = self.rename_file.as_ref()?;
        let input = state.input.clone();
        let extension = state.extension.clone();
        let mut body = crate::chrome::panel_form().child(
            crate::chrome::text_field_row(text("shell.rename-file.name"), crate::chrome::transient_text_field(&input).full_width()),
        );
        if !extension.is_empty() {
            body = body.child(div().text_color(rgb(crate::chrome::TEXT_SECONDARY)).child(format("shell.rename-file.extension-note", &[("extension", &extension)])));
        }
        let actions = crate::chrome::action_bar()
            .action(ActionDefinition::new("rename-file-apply", text("shell.rename-file.apply"), ActionButtonKind::Primary).on_click(cx.listener(|e, _, w, cx| e.apply_rename_file(w, cx))))
            .action(crate::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(text("shell.rename-file.title"), body.into_any_element(), actions))
    }
}
