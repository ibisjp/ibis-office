// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 設定 > 拡張子の関連付け (Windows: K0106; Linux: K0111, `linux_associations`): the formats and their extensions, each a check box, and whether Explorer shows ibisOffice's
//! thumbnails and previews of them, and whether ibisOffice is among the programs each extension opens with (the program ID with its icon and
//! command, and the extension's `OpenWithProgids`). A change is written to the user's registry at once (HKCU; `ibis-office-shellext`) and to the
//! settings (`app.file-association.extensions`, `app.explorer.thumbnail`, `app.explorer.preview`). The default program is not taken over
//! (Windows keeps that for the user): a button opens Windows' own settings for it.
use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::chrome::data_table::DataTable;
use crate::chrome::virtual_table::{TableColumn, TableRow, TableState};
use crate::chrome::{action_button, panel_note};
use crate::editor::BaseEditor;
use crate::i18n::text;
pub use crate::default_app::{ANDROID_PACKAGE, IntentSpec, Platform, available_on, default_settings_intent, mac_formats};

/// The extensions ibisOffice draws in Explorer, by the format they belong to (the key of the format's name, and its extensions).
pub const FORMATS: &[(&str, &[&str])] = &[
    ("settings.assoc.docx", &["docx", "docm", "dotx", "dotm", "doc", "dot"]),
    ("settings.assoc.odt", &["odt", "ott"]),
    ("settings.assoc.rtf", &["rtf"]),
    ("settings.assoc.markdown", &["md", "markdown"]),
    ("settings.assoc.text", &["txt"]),
    ("settings.assoc.xlsx", &["xlsx", "xlsm", "xlsb", "xls", "xltx", "xltm", "xlk"]),
    ("settings.assoc.ods", &["ods", "ots"]),
    ("settings.assoc.csv", &["csv", "tsv", "tab"]),
    ("settings.assoc.pptx", &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "ppt", "pps", "pot"]),
    ("settings.assoc.odp", &["odp", "otp"]),
    ("settings.assoc.pdf", &["pdf"]),
    ("settings.assoc.xps", &["xps", "oxps"]),
    ("settings.assoc.ofd", &["ofd"]),
    ("settings.assoc.xdw", &["xdw", "xbd"]),
    ("settings.assoc.hangul", &["hwp", "hwpx"]),
    ("settings.assoc.epub", &["epub"]),
    ("settings.assoc.ichitaro", &["jtd", "jtt", "jttc"]),
    ("settings.assoc.oasys", &["oas", "oa2"]),
    ("settings.assoc.visio", &["vsdx"]),
];

/// The width of the table's check columns (the mock's 68 px).
pub const TABLE_COLUMN_WIDTH: f32 = 68.0;
/// The Mac table's columns: who opens the format now, and the buttons (both, side by side; one above the other in a narrow dialog).
const MAC_CURRENT: f32 = 130.0;
/// The buttons column's first width (the table makes it as wide as the widest button of the language: `fit_column`): the two buttons stand one above the other (two side by side do not leave the format's name room in the 720 px dialog).
const MAC_ACTIONS: f32 = 180.0;

/// The settings' keys (`commandNamingRule.md`, D).
pub const EXTENSIONS_KEY: &str = "app.file-association.extensions";
pub const THUMBNAIL_KEY: &str = "app.explorer.thumbnail";
pub const PREVIEW_KEY: &str = "app.explorer.preview";

/// Whether the page is for this OS: Windows (the shell extension, K0106) and Linux (the launcher, the default application and the thumbnailer, K0111).
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

/// Whether the page is offered now (K0111: on a Mac and on Android too; the scenarios may force the OS, `default_app::ForcedOs`).
pub fn available() -> bool {
    crate::default_app::available_on(crate::default_app::platform())
}

/// A switch of the settings (not set: on).
pub fn switch(key: &str) -> bool {
    crate::settings::get(key).is_none_or(|v| v.trim() != "false")
}

#[cfg(windows)]
mod windows_part {
    use std::path::PathBuf;

    use ibis_office_shellext::register::{self, Kind, State, Store};

    use crate::assoc_model::{self, Column};

    /// The environment variable that points the registrations at a branch of the registry that is not the user's (`HKCU\Software\ibisOffice\
    /// ShellExtTest\<its value>`): the checks that drive the real program through its settings page set it, so that nothing of the user's
    /// own "Open with" registrations is written (the app does not register itself at start either: `open_with.rs`).
    pub const TEST_BRANCH_ENV: &str = "IBIS_SHELLEXT_TEST_BRANCH";

    /// The branch the registrations are pointed at, if any.
    pub fn test_branch() -> Option<String> {
        #[cfg(feature = "scenarios")]
        if let Some(name) = TEST_BRANCH.with(|b| b.borrow().clone()) {
            return Some(name);
        }
        std::env::var(TEST_BRANCH_ENV).ok().filter(|v| !v.trim().is_empty())
    }

    /// Where the registry writes go: the user's own, or a branch (for the scenarios and the checks) that is removed afterwards.
    pub fn store() -> Store {
        match test_branch() {
            Some(name) => Store::test(&name),
            None => Store::user(),
        }
    }

    #[cfg(feature = "scenarios")]
    thread_local! {
        static TEST_BRANCH: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    /// The scenarios write to a branch of their own (`None`: the user's registry again).
    #[cfg(feature = "scenarios")]
    pub fn use_test_branch(name: Option<&str>) {
        TEST_BRANCH.with(|b| *b.borrow_mut() = name.map(str::to_string));
    }

    /// Whether the registry (the scenario's branch) has our handler for `ext` (either kind).
    #[cfg(feature = "scenarios")]
    pub fn is_ours(ext: &str) -> bool {
        state(ext, Kind::Thumbnail) == State::Ours || state(ext, Kind::Preview) == State::Ours
    }

    /// The scenario is done: its branch goes, and the user's registry is the target again.
    #[cfg(feature = "scenarios")]
    pub fn finish_test_branch(name: &str) {
        use_test_branch(None);
        Store::remove_test_branch(name);
    }

    /// The start's "Open with" (the app's `open_with.rs`, K0185): each kind and extension of the one list (`ibis_formats::document_types`: the program IDs and the
    /// extensions) added for `exe` in `store()` where it is not there yet or not what it should be. Other programs' entries stay. Returns the number of writes.
    pub fn add_open_with_all(exe: &std::path::Path) -> usize {
        let store = store();
        let mut writes = 0;
        for (_, extensions) in ibis_formats::document_types::windows_kinds() {
            for extension in extensions {
                writes += register::add_open_with(&store, exe, &extension).unwrap_or(0);
            }
        }
        writes
    }

    /// `ibisOffice.exe` (this program) and its DLL.
    pub fn paths() -> Option<(PathBuf, PathBuf)> {
        let exe = std::env::current_exe().ok()?;
        let dll = dll_for(exe.parent()?, |path| path.is_file());
        Some((dll, exe))
    }

    /// The DLL of the install folder `dir`: `bin\ibis_office_shellext.dll` (the distribution, K0112). A build that was not distributed (`cargo build`) has the DLL beside the exe in
    /// `target\release`: that one, when `bin\` has none. `exists` says whether a file is there.
    pub fn dll_for(dir: &std::path::Path, exists: impl Fn(&std::path::Path) -> bool) -> PathBuf {
        let in_bin = dir.join("bin").join("ibis_office_shellext.dll");
        if exists(&in_bin) {
            return in_bin;
        }
        let beside = dir.join("ibis_office_shellext.dll");
        if exists(&beside) { beside } else { in_bin }
    }

    pub fn state(ext: &str, kind: Kind) -> State {
        register::status_merged(&store(), ext, kind)
    }

    /// Whether ibisOffice is among the programs `ext` opens with.
    pub fn opens_with(ext: &str) -> bool {
        register::open_with_registered(&store(), ext)
    }

    /// `ext` on: ibisOffice among its programs, and the handlers `kinds` registered; off: all of it taken away (what another program had comes back).
    pub fn apply(ext: &str, on: bool, kinds: &[Kind]) -> Result<(), String> {
        let store = store();
        let (dll, exe) = paths().ok_or("the program's place is not known")?;
        register::unregister_with(&store, &[ext], &[Kind::Thumbnail, Kind::Preview]);
        register::unregister_open_with(&store, ext);
        if on {
            register::register_open_with(&store, &exe, ext)?;
            if !kinds.is_empty() {
                register::register_with(&store, &dll, &exe, &[ext], kinds)?;
            }
        }
        Ok(())
    }

    /// Whether ibisOffice's own entry is there for the format's cell `column`, for every extension of the format.
    pub fn cell_is_ours(id: &str, column: Column) -> bool {
        let exts = assoc_model::extensions_of(id);
        !exts.is_empty()
            && exts.iter().all(|ext| match column {
                Column::Open => opens_with(ext),
                Column::Thumbnail => state(ext, Kind::Thumbnail) == State::Ours,
                Column::Preview => state(ext, Kind::Preview) == State::Ours,
            })
    }

    /// Whether another program (Office's own) has the handler of the cell `column` (the thumbnail or the preview) for an extension of the format.
    pub fn other_has_handler(id: &str, column: Column) -> bool {
        let kind = match column {
            Column::Open => return false,
            Column::Thumbnail => Kind::Thumbnail,
            Column::Preview => Kind::Preview,
        };
        assoc_model::extensions_of(id).iter().any(|ext| matches!(state(ext, kind), State::Other(_)))
    }

    /// The registry for one extension's cell: on puts ibisOffice there (what another program had is kept first), off takes it away (what was
    /// there comes back).
    pub fn apply_cell(ext: &str, column: Column, on: bool) -> Result<(), String> {
        let store = store();
        let (dll, exe) = paths().ok_or("the program's place is not known")?;
        match (column, on) {
            (Column::Open, true) => register::register_open_with(&store, &exe, ext),
            (Column::Open, false) => {
                register::unregister_open_with(&store, ext);
                Ok(())
            }
            (Column::Thumbnail, true) => register::register_with(&store, &dll, &exe, &[ext], &[Kind::Thumbnail]),
            (Column::Preview, true) => register::register_with(&store, &dll, &exe, &[ext], &[Kind::Preview]),
            (Column::Thumbnail, false) => {
                register::unregister_with(&store, &[ext], &[Kind::Thumbnail]);
                Ok(())
            }
            (Column::Preview, false) => {
                register::unregister_with(&store, &[ext], &[Kind::Preview]);
                Ok(())
            }
        }
    }

    /// Make the registry what the table says, writing only where it differs (a start with nothing to do writes nothing). If the program was
    /// moved to another folder since it registered (the DLL and the commands point there), every cell that is on is written again. Returns the
    /// number of writes.
    pub fn sync() -> usize {
        let store = store();
        let Some((dll, exe)) = paths() else { return 0 };
        // A build with no DLL beside it (not distributed) has nothing for Explorer to load: the thumbnails and previews are left alone.
        let dll_there = dll.is_file() || test_branch().is_some();
        let moved = register::registered_exe_with(&store).is_some_and(|registered| registered != exe);
        let mut writes = 0;
        for id in assoc_model::ids() {
            for column in Column::ALL.into_iter().filter(|c| assoc_model::has_column(id, *c)) {
                let want = assoc_model::value(id, column, &other_has_handler);
                if want && column != Column::Open && !dll_there {
                    continue;
                }
                for ext in assoc_model::extensions_of(id) {
                    let now = match column {
                        Column::Open => opens_with(ext),
                        Column::Thumbnail => state(ext, Kind::Thumbnail) == State::Ours,
                        Column::Preview => state(ext, Kind::Preview) == State::Ours,
                    };
                    if (want != now || (want && moved)) && apply_cell(ext, column, want).is_ok() {
                        writes += 1;
                    }
                }
            }
        }
        if writes > 0 {
            notify();
        }
        writes
    }

    /// For the scenarios: another program's handler for `ext` in the scenario's branch.
    #[cfg(feature = "scenarios")]
    pub fn put_other_handler(ext: &str, kind: Kind, clsid: &str) {
        let _ = register::set_other_handler(&store(), ext, kind, clsid);
    }

    /// Explorer is told (not for a test branch).
    pub fn notify() {
        if test_branch().is_some() {
            return;
        }
        register::notify_changed();
    }
}

#[cfg(windows)]
pub use windows_part::*;
#[cfg(windows)]
pub use ibis_office_shellext::register::{Kind, State};
/// For the app's scenarios (K0185, `k0106_associations.rs`): the entries of a scenario's branch of the registry, read and set as an older version left them. The app
/// reaches the handler's crate through the shell only (tests/crate_layering.rs).
#[cfg(all(windows, feature = "scenarios"))]
pub use ibis_office_shellext::register as shellext_register;
use crate::assoc_model::{self, All, Column};

/// Whether ibisOffice's own entry of the cell is registered now (the migration keeps the replaced handlers of the Office formats).
pub fn handler_is_ours(id: &str, column: Column) -> bool {
    #[cfg(windows)]
    return windows_part::cell_is_ours(id, column);
    #[cfg(not(windows))]
    {
        let _ = (id, column);
        false
    }
}

/// Whether another program has the cell's handler (the thumbnail or preview of Office's own): the default of the cell, and the ※ of the row.
pub fn other_has(id: &str, column: Column) -> bool {
    #[cfg(windows)]
    return windows_part::other_has_handler(id, column);
    #[cfg(target_os = "linux")]
    return linux_part::other_has_thumbnailer(id, column);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (id, column);
        false
    }
}

/// A cell was pressed (Windows): the setting, then the registry, at once.
#[cfg(windows)]
pub fn set_cell(id: &str, column: Column, on: bool) {
    assoc_model::set_value(id, column, on);
    for ext in assoc_model::extensions_of(id) {
        let _ = windows_part::apply_cell(ext, column, on);
    }
    windows_part::notify();
}

/// A column's "すべて" check was pressed: every row of the column (Office's too).
#[cfg(windows)]
pub fn set_column(column: Column, on: bool) {
    for id in assoc_model::ids().into_iter().filter(|id| assoc_model::has_column(id, column)) {
        assoc_model::set_value(id, column, on);
        for ext in assoc_model::extensions_of(id) {
            let _ = windows_part::apply_cell(ext, column, on);
        }
    }
    windows_part::notify();
}

/// What pressing a column's "すべて" does: a column that is all on goes all off; one that is off or mixed goes all on.
pub fn all_press_target(state: All) -> bool {
    state != All::On
}

/// The check box of a table cell: the whole cell is the target of the press (K0114), the box is only its picture. It takes the keyboard focus (Tab
/// reaches it, a ring shows where it is) and Space presses it.
#[derive(IntoElement)]
struct TableCheck {
    id: ElementId,
    label: SharedString,
    state: All,
    width: f32,
    press: std::rc::Rc<dyn Fn(&mut Window, &mut App)>,
}

fn table_cell(id: impl Into<ElementId>, label: impl Into<SharedString>, state: All, width: f32, press: impl Fn(&mut Window, &mut App) + 'static) -> TableCheck {
    TableCheck { id: id.into(), label: label.into(), state, width, press: std::rc::Rc::new(press) }
}

impl RenderOnce for TableCheck {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state;
        let focus = window.use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone();
        let focused = focus.is_focused(window);
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        super::scenario::button_probe::record_focus(&match &self.id { ElementId::Name(n) => n.to_string(), other => format!("{other:?}") }, focus.clone());
        #[cfg_attr(not(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows))), allow(unused_variables))]
        let probe_id = self.id.clone();
        let picture = match state {
            All::Some => div()
                .w(px(14.))
                .h(px(14.))
                .rounded(px(3.))
                .bg(rgb(crate::chrome::PRIMARY_BUTTON_BG))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .child(div().w(px(8.)).h(px(2.)).bg(rgb(0xffffff))),
            other => crate::chrome::checkbox_box(other == All::On),
        };
        let (click, key, down_focus) = (self.press.clone(), self.press.clone(), focus.clone());
        let cell = h_flex()
            .id(self.id)
            .role(gpui_kit::Role::CheckBox)
            .aria_label(self.label)
            .aria_toggled(match state {
                All::On => gpui_kit::Toggled::True,
                All::Off => gpui_kit::Toggled::False,
                All::Some => gpui_kit::Toggled::Mixed,
            })
            .track_focus(&focus)
            .w(px(self.width))
            // 32 with a mouse, at least the touch height with fingers (the touch rule: B3-01).
            .h(px(ibis_office_base::touch_mode::control_height(32.)))
            .flex_none()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(4.))
            .when(focused, |d| d.border_2().border_color(rgb(crate::chrome::PRIMARY_BUTTON_BG)))
            .hover(|s| s.bg(crate::palette::shade(0.0, 0.05)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| down_focus.focus(window, cx))
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                // Space, as a check box does (Enter is the dialog's: its default button).
                if e.keystroke.key.as_str() == "space" {
                    key(window, cx);
                    cx.stop_propagation();
                }
            })
            .on_click(move |_, window, cx| click(window, cx))
            .child(picture);
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let cell = super::scenario::button_probe::observe_control(cell, probe_id);
        cell
    }
}

/// The extensions the setting lists.
pub fn chosen() -> Vec<String> {
    crate::settings::get(EXTENSIONS_KEY).map(|v| v.split(',').map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect()).unwrap_or_default()
}

/// The page has been used: the setting is there and says which extensions are associated (the app does not register them all itself at
/// start any more). Before that (an install that never opened the page) the app registers the "Open with" entries as it always did.
pub fn managed() -> bool {
    crate::settings::get(EXTENSIONS_KEY).is_some() || (cfg!(windows) && crate::settings::get(crate::assoc_model::MIGRATED_KEY).is_some())
}

/// Whether this build is the one that is distributed (`IBIS_OFFICE_DIST=1`, set by `scripts/dist-profile.sh` and `bundle-windows.ps1` for the build).
pub fn is_distributed_build() -> bool {
    matches!(option_env!("IBIS_OFFICE_DIST"), Some("1"))
}

/// Whether `exe` was made by cargo and is run where it was made: its folder is a cargo profile folder (`target/dist/release`, `target/release`: `build` and `deps` are in it). The exe of
/// an installed or unpacked distribution has neither next to it. A distribution-profile build in a worktree (a check of the agents) is a distributed build by its flag, but it is not
/// the one the user installed: it must not point the user's "Open with", icons, thumbnails and previews at the worktree's exe (gone when the worktree's `target` is cleaned), as
/// happened on 2026-12-01 (T67 of #323). Not a place of the user's: a folder is not named; the folder's own shape is looked at.
pub fn is_cargo_output(exe: &std::path::Path) -> bool {
    exe.parent().is_some_and(|dir| dir.join("build").is_dir() && dir.join("deps").is_dir())
}

/// Whether the running program is the one that is installed (a distribution, and not run from where cargo made it): the only one that registers the associations by itself.
pub fn installed_build() -> bool {
    is_distributed_build() && !std::env::current_exe().is_ok_and(|exe| is_cargo_output(&exe))
}

/// Whether a start registers the associations by itself (the table's defaults, the "Open with" entries): only a distributed build, and only an
/// ordinary start with a window (not `--export`, `--timing`, `--read-only`, `--quit-after-first-frame`). A development build (`target/release`, a
/// worktree's exe, the tools the agents run) must not do it: it would point the user's thumbnails, previews and "Open with" at that worktree's exe and
/// DLL (gone when the worktree is). What a person presses on the settings page is written in any build.
pub fn auto_registration_allowed(distributed: bool, ordinary_start: bool) -> bool {
    distributed && ordinary_start
}

/// Make the registry what the table says, after the first window (K0114: a new install registers its defaults by itself; a start that has nothing to
/// change writes nothing). The settings the table starts from are put right first (`settings::migrate_on_startup`). Returns the number of writes (0 where
/// [`auto_registration_allowed`] says no).
pub fn auto_sync(ordinary_start: bool) -> usize {
    if !auto_registration_allowed(installed_build(), ordinary_start) {
        return 0;
    }
    #[cfg(windows)]
    if AVAILABLE {
        return windows_part::sync();
    }
    #[cfg(target_os = "linux")]
    if AVAILABLE {
        return linux_part::sync();
    }
    0
}

/// [`auto_sync`] in the background.
pub fn start_sync(ordinary_start: bool) {
    if !auto_registration_allowed(installed_build(), ordinary_start) {
        return;
    }
    #[cfg(any(windows, target_os = "linux"))]
    std::thread::spawn(|| {
        let writes = auto_sync(true);
        log::info!("file associations: {writes} writes at start");
    });
}

/// The extensions that are checked now: the setting's; before the page was used, those the app has registered "Open with" for.
#[cfg(windows)]
pub fn effective() -> Vec<String> {
    if managed() {
        return chosen();
    }
    FORMATS.iter().flat_map(|(_, exts)| exts.iter()).filter(|e| windows_part::opens_with(e)).map(|e| e.to_string()).collect()
}

#[cfg(windows)]
fn kinds_now() -> Vec<ibis_office_shellext::register::Kind> {
    use ibis_office_shellext::register::Kind;
    let mut kinds = Vec::new();
    if switch(THUMBNAIL_KEY) {
        kinds.push(Kind::Thumbnail);
    }
    if switch(PREVIEW_KEY) {
        kinds.push(Kind::Preview);
    }
    kinds
}

/// An extension's check box was pressed: the other way round in the settings and in the registry.
#[cfg(windows)]
pub fn toggle(ext: &str) {
    let mut list = effective();
    if let Some(i) = list.iter().position(|c| c == ext) {
        list.remove(i);
    } else {
        list.push(ext.to_string());
    }
    crate::settings::set(EXTENSIONS_KEY, &list.join(","));
    let on = list.iter().any(|c| c == ext);
    let _ = windows_part::apply(ext, on, &kinds_now());
    windows_part::notify();
}

/// Make the registry what the settings say for every extension the page lists.
#[cfg(windows)]
pub fn apply_all() -> Result<(), String> {
    let chosen = effective();
    let kinds = kinds_now();
    for (_, exts) in FORMATS {
        for ext in *exts {
            windows_part::apply(ext, chosen.iter().any(|c| c == ext), &kinds)?;
        }
    }
    windows_part::notify();
    Ok(())
}

/// Linux (K0111, K0114): the user's files `linux_associations` writes, for the table's cells. The state is the settings' (`assoc_model`); the files follow it.
#[cfg(target_os = "linux")]
mod linux_part {
    use crate::assoc_model::{self, Column};
    use crate::linux_associations as la;

    /// The application's own launcher (the file the package ships): the text the user's copy is made from.
    const BASE_DESKTOP: &str = include_str!("../../ibis-office-app/linux/ibisoffice.desktop");

    /// Whether another program's thumbnailer draws a type of the format (H03: the thumbnail cell of an Office format starts off then); the other columns have no other maker.
    pub fn other_has_thumbnailer(id: &str, column: Column) -> bool {
        if column != Column::Thumbnail {
            return false;
        }
        let Some(dirs) = la::Dirs::of_user() else { return false };
        la::other_has_thumbnail(id, &la::thumbnailer_dirs(&dirs.data))
    }

    /// The formats whose cell of `column` is on now: the settings, else the default.
    fn on(column: Column) -> Vec<String> {
        assoc_model::ids().into_iter().filter(|id| assoc_model::has_column(id, column) && assoc_model::value(id, column, &super::other_has)).map(str::to_string).collect()
    }

    /// Make the user's files what the settings say; the number of files written or removed.
    pub fn write() -> Result<usize, String> {
        let dirs = la::Dirs::of_user().ok_or("the home folder is not known")?;
        let exe = la::running_program().ok_or("the program's place is not known")?;
        let (open, thumbnail) = (on(Column::Open), on(Column::Thumbnail));
        la::apply_table(&dirs, &mut la::System, BASE_DESKTOP, &exe, &la::Cells { open: &open, thumbnail: &thumbnail })
    }

    /// A cell of the table was pressed: the setting, then the files.
    pub fn apply_cell(id: &str, column: Column, on: bool) -> Result<(), String> {
        assoc_model::set_value(id, column, on);
        write().map(|_| ())
    }

    /// The start's sync: the files made what the settings say, writing only where they differ (a start with nothing to change writes nothing; a program that moved, the AppImage
    /// in another folder, has its `Exec` written again). Returns the number of writes.
    pub fn sync() -> usize {
        write().unwrap_or_else(|e| {
            log::warn!("file associations: {e}");
            0
        })
    }
}

/// A cell of the Linux table was pressed (K0114): the setting, then the files (`linux_part::apply_cell`: "プログラムから開く" is the launcher and `mimeapps.list`, サムネイル is the
/// thumbnailer). Off Linux only the setting changes.
pub(crate) fn linux_press(id: &str, column: Column, on: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if column != Column::Preview {
        return linux_part::apply_cell(id, column, on);
    }
    assoc_model::set_value(id, column, on);
    Ok(())
}

/// The columns of the Linux table: the file manager has no preview pane to give a preview to.
pub(crate) const LINUX_COLUMNS: [Column; 2] = [Column::Open, Column::Thumbnail];

/// What the check table (Windows and Linux) differs in: its columns, which rows carry the ※, the state of a column's "すべて", and what a press does.
pub(crate) struct CheckPage {
    columns: &'static [Column],
    /// Another program has the thumbnail (or preview) of the Office format: the row says so (※) and its cell is off by default.
    other_in_row: fn(&str) -> bool,
    all_state: fn(Column) -> All,
    /// A cell of a format's row was pressed to `on`.
    press_cell: fn(&Entity<BaseEditor>, &'static str, Column, bool, &mut App),
    /// A column's "すべて" was pressed (its state when it was).
    press_all: fn(&Entity<BaseEditor>, Column, All, &mut App),
}

/// The Windows page's table (the registry; `set_cell`, `set_column`).
#[cfg(windows)]
pub(crate) const WINDOWS_PAGE: CheckPage = CheckPage {
    columns: &Column::ALL,
    other_in_row: |id| other_has(id, Column::Thumbnail) || other_has(id, Column::Preview),
    all_state: |column| assoc_model::all_of(column, &other_has),
    press_cell: |this, id, column, _, app| {
        let now = assoc_model::value(id, column, &other_has);
        set_cell(id, column, !now);
        this.update(app, |_, cx| cx.notify());
    },
    press_all: |this, column, state, app| {
        set_column(column, all_press_target(state));
        this.update(app, |_, cx| cx.notify());
    },
};

/// The Linux page's table (the launcher, `mimeapps.list` and the thumbnailer; `linux_press`).
pub(crate) const LINUX_PAGE: CheckPage = CheckPage {
    columns: &LINUX_COLUMNS,
    other_in_row: |id| other_has(id, Column::Thumbnail),
    all_state: |column| {
        let values: Vec<bool> = assoc_model::ids().into_iter().map(|id| assoc_model::value(id, column, &other_has)).collect();
        if values.iter().all(|v| *v) {
            All::On
        } else if values.iter().all(|v| !*v) {
            All::Off
        } else {
            All::Some
        }
    },
    press_cell: |this, id, column, on, app| {
        if let Err(error) = linux_press(id, column, on) {
            this.update(app, |editor, cx| editor.set_status(crate::i18n::format("settings.assoc.linux-failure", &[("error", &error)]), cx));
        }
        this.update(app, |_, cx| cx.notify());
    },
    press_all: |this, column, state, app| {
        let on = all_press_target(state);
        for id in assoc_model::ids().into_iter().filter(|id| assoc_model::has_column(id, column)) {
            if let Err(error) = linux_press(id, column, on) {
                this.update(app, |editor, cx| editor.set_status(crate::i18n::format("settings.assoc.linux-failure", &[("error", &error)]), cx));
                break;
            }
        }
        this.update(app, |_, cx| cx.notify());
    },
};

/// One row of the page's table: the elements of its cells, one for each column (made when the row is drawn).
type RowCells = Rc<dyn Fn() -> Vec<AnyElement>>;

/// The table of the three pages (Windows, Linux, Mac): the shared `DataTable`, as high as its rows (the page scrolls, as the AI page's table does), with the heading row of `TABLE_HEADER_BG`.
/// The pages give the columns, the heading's elements, the rows and, when a row is higher than the table's own height, that.
fn associations_table(id: &'static str, columns: Vec<TableColumn>, header: Vec<AnyElement>, rows: Vec<RowCells>, row_height: Option<f32>, cx: &Context<BaseEditor>) -> DataTable {
    let count = rows.len();
    let build = move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> { range.filter_map(|i| rows.get(i)).map(|row| TableRow::new(row()).parts_hit()).collect() };
    let table = DataTable::virtualized(id, columns, header, TableState::default(), count, build, cx).auto_height();
    match row_height {
        Some(height) => table.row_height(height),
        None => table,
    }
}

/// The box a row's button takes in the layout (the button's own probe is inside its padding), measured by the scenario tests: `<key>-box`.
fn measured(key: String, button: gpui_kit::component::button::Button) -> AnyElement {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    {
        return div().relative().flex_none().child(button).child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0()).into_any_element();
    }
    #[allow(unreachable_code)]
    {
        let _ = key;
        button.into_any_element()
    }
}

/// A heading cell of a column of checks (centred, small) and of the format column.
fn heading(key: &str, centred: bool) -> AnyElement {
    let cell = div().text_color(crate::chrome::text_secondary()).child(text(key));
    if centred { cell.w_full().text_xs().text_center().into_any_element() } else { cell.text_sm().into_any_element() }
}

impl BaseEditor {
    /// The check table of the Windows page and the Linux page (K0106, K0111, K0114): the format column, then a column of checks for each of `page.columns`; the first row is
    /// "すべて" (each column's check is every row of it at once). Compiled on every OS (so that it is checked everywhere); shown on Windows and Linux.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    fn check_table(&self, page: &'static CheckPage, cx: &mut Context<Self>) -> (DataTable, bool) {
        let width = TABLE_COLUMN_WIDTH;
        let secondary = crate::chrome::text_secondary();
        let mut columns = vec![TableColumn::flex("format")];
        let mut header = vec![heading("settings.assoc.col-format", false)];
        for column in page.columns {
            columns.push(TableColumn::fixed(column.name(), width));
            header.push(heading(&format!("settings.assoc.col-{}", column.name()), true));
        }
        let this = cx.entity();
        let mut rows: Vec<RowCells> = Vec::new();
        // The "すべて" row.
        {
            let this = this.clone();
            rows.push(Rc::new(move || {
                let mut cells = vec![div().px(px(4.)).text_sm().child(text("settings.assoc.all")).into_any_element()];
                for &column in page.columns {
                    let state = (page.all_state)(column);
                    let this = this.clone();
                    cells.push(
                        table_cell(
                            SharedString::from(format!("settings-assoc-all-{}", column.name())),
                            text(&format!("settings.assoc.aria-all-{}", column.name())),
                            state,
                            width,
                            move |_, app: &mut App| (page.press_all)(&this, column, state, app),
                        )
                        .into_any_element(),
                    );
                }
                cells
            }));
        }
        let mut any_other = false;
        for (name, exts) in FORMATS {
            let id: &'static str = assoc_model::id_of(name);
            // H03: another program's thumbnailer (Office's own handlers) has the Office format: the cell is off by default, and the row says so (※).
            let other = assoc_model::is_office(id) && (page.other_in_row)(id);
            any_other |= other;
            let extensions = exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(" ");
            let this = this.clone();
            rows.push(Rc::new(move || {
                let title = if other { format!("{} ※", text(name)) } else { text(name).to_string() };
                let mut cells = vec![v_flex().px(px(4.)).child(div().text_sm().child(title)).child(div().text_xs().text_color(secondary).child(extensions.clone())).into_any_element()];
                for &column in page.columns {
                    if !assoc_model::has_column(id, column) {
                        cells.push(div().into_any_element());
                        continue;
                    }
                    let on = assoc_model::value(id, column, &other_has);
                    let this = this.clone();
                    cells.push(
                        table_cell(
                            SharedString::from(format!("settings-assoc-{id}-{}", column.name())),
                            crate::i18n::format(&format!("settings.assoc.aria-{}", column.name()), &[("format", &text(name))]),
                            if on { All::On } else { All::Off },
                            width,
                            move |_, app: &mut App| (page.press_cell)(&this, id, column, !on, app),
                        )
                        .into_any_element(),
                    );
                }
                cells
            }));
        }
        (associations_table("settings-assoc-table", columns, header, rows, None, cx), any_other)
    }

    /// The Linux page (K0111, K0114): the table with two columns (プログラムから開く, サムネイル). Compiled on every OS, shown on Linux.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn settings_associations_linux(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let (table, any_other) = self.check_table(&LINUX_PAGE, cx);
        let mut body = v_flex().gap_2().child(panel_note(text("settings.assoc.linux-note"))).child(table);
        if any_other {
            body = body.child(panel_note(text("settings.assoc.footnote-linux")));
        }
        body.child(panel_note(text("settings.assoc.thumbnail-linux-note")))
    }
}

impl BaseEditor {
    /// The page: 拡張子の関連付け.
    pub(crate) fn settings_associations(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        match crate::default_app::platform() {
            Platform::Mac => self.mac_associations(cx),
            Platform::Android => self.android_associations(cx),
            _ => self.windows_associations(cx),
        }
    }

    /// The Mac's page (K0111): for each declared format who opens it now, and the buttons to make ibisOffice the default (and to put the previous one back): the same table as the other pages'.
    fn mac_associations(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        use crate::default_app::{self as da, SetOutcome};
        let can_set = da::mac_os().can_set();
        let mut body = v_flex().gap_2();
        for _ in 0..da::extra_rows() {
            body = body.child(panel_note(text("settings.assoc.mac-note")));
        }
        body = body.child(panel_note(text("settings.assoc.mac-note")));
        if !can_set {
            return body.child(panel_note(text("settings.assoc.mac-old-os")));
        }
        let narrow = self.settings_is_narrow();
        let secondary = crate::chrome::text_secondary();
        let report = |outcome: SetOutcome, this: &mut Self, cx: &mut Context<Self>| {
            if let SetOutcome::Failed(message) = outcome {
                this.show_alert(text("settings.associations"), message.into(), cx);
            }
            cx.notify();
        };
        // The format, who opens it now, the buttons (one above the other); in a narrow dialog (`settings_is_narrow`, K0061) who opens it goes under the format's name (two columns).
        let (columns, header) = if narrow {
            (vec![TableColumn::flex("format"), TableColumn::fixed("actions", MAC_ACTIONS)], vec![heading("settings.assoc.col-format", false), heading("settings.assoc.col-actions", false)])
        } else {
            (
                vec![TableColumn::flex("format"), TableColumn::fixed("current", MAC_CURRENT), TableColumn::fixed("actions", MAC_ACTIONS)],
                vec![heading("settings.assoc.col-format", false), heading("settings.assoc.col-current", false), heading("settings.assoc.col-actions", false)],
            )
        };
        let mut rows: Vec<RowCells> = Vec::new();
        for &(name, id, types) in da::mac_formats() {
            let state = da::row_state(types);
            let current: SharedString = match &state.current {
                Some(app) => format!("{}{}", text("settings.assoc.mac-current"), app.name).into(),
                None => text("settings.assoc.mac-none"),
            };
            let set: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
                let this = cx.entity();
                move |_, app: &mut App| {
                    let outcome = da::set_row_default(types);
                    this.update(app, |this, cx| report(outcome, this, cx));
                }
            });
            let restore: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
                let this = cx.entity();
                move |_, app: &mut App| {
                    let outcome = da::restore_row_default(types);
                    this.update(app, |this, cx| report(outcome, this, cx));
                }
            });
            let (is_own, can_restore) = (state.is_own, state.can_restore);
            rows.push(Rc::new(move || {
                let buttons = |stacked: bool| {
                    let mut buttons = if stacked { v_flex().gap_1().items_start() } else { h_flex().gap_2().items_center() };
                    if !is_own {
                        let set = set.clone();
                        buttons = buttons.child(measured(format!("settings-assoc-default-set-{id}-box"), action_button(SharedString::from(format!("settings-assoc-default-set-{id}"))).label(text("settings.assoc.mac-set-default")).on_click(move |_, w, cx| set(w, cx))));
                    }
                    if can_restore {
                        let restore = restore.clone();
                        buttons = buttons.child(measured(format!("settings-assoc-default-restore-{id}-box"), action_button(SharedString::from(format!("settings-assoc-default-restore-{id}"))).label(text("settings.assoc.mac-restore")).on_click(move |_, w, cx| restore(w, cx))));
                    }
                    buttons.into_any_element()
                };
                if narrow {
                    let name = v_flex().min_w_0().px(px(4.)).child(div().text_sm().child(text(name))).child(div().text_xs().text_color(secondary).child(current.clone())).into_any_element();
                    vec![name, buttons(true)]
                } else {
                    vec![div().min_w_0().px(px(4.)).text_sm().child(text(name)).into_any_element(), div().min_w_0().truncate().text_sm().child(current.clone()).into_any_element(), buttons(true)]
                }
            }));
        }
        // Two buttons one above the other: two of the shared table's rows high.
        let row_height = crate::chrome::data_table::table_row_height() * 2.;
        // The buttons column is as wide as the widest button of the language (`fit_button_column`), not a width written here.
        let table = associations_table("settings-assoc-table", columns, header, rows, Some(row_height), cx).fit_button_column("actions", vec![text("settings.assoc.mac-set-default"), text("settings.assoc.mac-restore")]);
        body = body.child(table);
        // K0183: the system's page where the Quick Look extension is turned on (opened only: no setting is changed).
        body.child(panel_note(text("settings.assoc.mac-quicklook-note"))).child(action_button("settings-assoc-open-quicklook").label(text("settings.assoc.mac-quicklook")).on_click(cx.listener(|_, _, _, _| {
            da::open_quick_look_settings(&mut da::open_url_with_system);
        })))
    }

    /// Android's page (K0111): the system's "Open by default" screen of the app (an association is undone only there).
    fn android_associations(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let mut body = v_flex().gap_2().items_start();
        for _ in 0..crate::default_app::extra_rows() {
            body = body.child(panel_note(text("settings.assoc.android-note")));
        }
        body.child(panel_note(text("settings.assoc.android-note"))).child(action_button("settings-assoc-open-by-default").label(text("settings.assoc.android-open")).on_click(cx.listener(|this, _, _, cx| {
            if let Err(message) = crate::default_app::open_android_default_settings() {
                this.show_alert(text("settings.associations"), message.into(), cx);
            }
        })))
    }

    fn windows_associations(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        #[cfg(windows)]
        {
            let (table, any_other) = self.check_table(&WINDOWS_PAGE, cx);
            let mut body = v_flex().gap_2().child(panel_note(text("settings.assoc.table-note"))).child(table);
            if any_other {
                body = body.child(panel_note(text("settings.assoc.footnote")));
            }
            body.child(v_flex().gap_1().items_start().child(action_button("settings-assoc-default-apps").label(text("settings.assoc.default-apps")).on_click(cx.listener(|_, _, _, cx| {
                // Windows keeps the choice of the default program for the user: its own settings page (no program may take it over).
                cx.open_url("ms-settings:defaultapps");
            }))))
        }
        #[cfg(target_os = "linux")]
        {
            self.settings_associations_linux(cx)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = cx;
            v_flex().gap_2().child(panel_note(text("settings.assoc.windows-only")))
        }
    }
}
