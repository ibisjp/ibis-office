// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app's windows: opening an editor window, the start windows, quitting, and the app's menu bar.

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::actions::*;
use crate::editor::BaseEditor;
use crate::linux_desktop;

/// Whether the app ends with its last window: on Windows and Linux it does; on a Mac it stays, as the document apps of macOS do (Pages, Word, TextEdit): the menu bar and the Dock's icon remain,
/// the Dock's icon brings the start window back (`reopen`), and the app ends with ⌘Q, ibisOffice > 終了 or the Dock's 終了 (K0150, 2026-12-02).
pub fn last_window_closed_ends_the_app() -> bool {
    !cfg!(target_os = "macos")
}

/// The Dock's icon pressed (macOS: the app is running with no window to show, or only minimised ones): a window is made when there is none, else the one in front comes forward.
pub fn reopen(cx: &mut App) {
    if let Some(window) = cx.windows().into_iter().next() {
        crate::front::by_user(cx, Some(window));
        return;
    }
    open_editor(None, None, cx);
}

/// A new file of `kind` in a window of its own (ファイル > 新規 with no window open: the menu bar of a Mac's app that has none, K0150).
#[cfg(not(target_family = "wasm"))]
pub fn new_file_window(kind: ibis_formats::Kind, cx: &mut App) {
    open_window_with(cx, move |editor, window, cx| editor.new_file(kind, window, cx));
}

/// ファイル > 開く… with no window open: the OS's picker, and the file in a window of its own.
#[cfg(not(target_family = "wasm"))]
pub fn open_file_dialog(cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        filters: crate::open_filters::open_document_filters(),
        multiple: false,
        prompt: Some(crate::i18n::text("_shell.open").into()),
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        cx.update(|cx| open_path_in_app(path, cx));
    })
    .detach();
}

/// The last window has closed (⌘W / ファイル > 閉じる on the start window, or the red button): the app ends with it, except on a Mac (`last_window_closed_ends_the_app`).
/// The scenarios record the request in `QUIT_REQUESTED` instead of ending.
pub fn quit_if_last_window_closed(cx: &mut App) {
    if !cx.windows().is_empty() {
        // K0214 Q9: if a quit sequence (`QUIT_PENDING`) just finished closing an unsaved window,
        // continue the quit flow so remaining clean windows close once all prompts are answered.
        if QUIT_PENDING.load(std::sync::atomic::Ordering::Relaxed) {
            cx.defer(quit_asking_to_save_now);
        }
        return;
    }
    // A Mac's app stays with its last window, unless ⌘Q (or the Dock's 終了) was waiting for the answers to the questions about unsaved work: the last answer ends it (`QUIT_PENDING`).
    if !(last_window_closed_ends_the_app() || QUIT_PENDING.load(std::sync::atomic::Ordering::Relaxed)) {
        return;
    }
    QUIT_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
    #[cfg(feature = "scenarios")]
    QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "scenarios"))]
    cx.quit();
}

/// ⌘Q asked a window whether to save, and the app ends when the last window has closed (on a Mac, where it stays with its last window otherwise; K0150). Cancelled by 「キャンセル」 (`cancel_pending_quit`).
static QUIT_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The question about unsaved work was answered with キャンセル: the quit that asked it is given up.
pub fn cancel_pending_quit() {
    QUIT_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(feature = "scenarios")]
pub(crate) static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A native quit request must not destroy windows before their save questions are answered.
/// Once all documents have been saved/discarded, the next request is allowed synchronously.
pub fn native_quit_allowed(cx: &mut App) -> bool {
    let mut unsaved = false;
    for handle in cx.windows() {
        let Some(root) = handle.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok());
        match editor {
            Ok(Some(editor)) => unsaved |= editor.read(cx).has_any_dirty_tab(),
            Ok(None) => {},
            // A borrowed window must never be mistaken for a clean window.
            Err(_) => unsaved = true,
        }
    }
    if unsaved {
        // The Dock can ask while the app is inactive; bring its save question into view.
        crate::front::by_user(cx, None);
        quit_asking_to_save(cx);
        false
    } else {
        true
    }
}

/// ibisOffice > 終了 (⌘Q): the windows with edits not saved stay and ask whether to save them (each goes once
/// answered); the others close. The app ends with its last window (`quit_if_last_window_closed`), or at once when
/// nothing is left to ask (GitHub issue #27).
pub fn quit_asking_to_save(cx: &mut App) {
    // iOS and Android: the app is not ended from inside (iOS froze; K0076). The key does nothing there either.
    if crate::mobile_os::is_mobile_os() {
        return;
    }
    // ⌘Q comes while the window with the keys is being updated, when its editor cannot be read (the window would be
    // passed over and the app end without asking): ask once the event is done.
    cx.defer(quit_asking_to_save_now);
}

fn quit_asking_to_save_now(cx: &mut App) {
    // The size and place last changed are kept (K0191 D7).
    #[cfg(not(target_family = "wasm"))]
    flush_pending_bounds();
    // K0214 Q9 / D33: check whether any window has unsaved tabs before closing any clean window,
    // so cancelling partway leaves clean windows/tabs untouched too.
    let mut windows_with_editors = Vec::new();
    let mut any_needs_confirm = false;
    for handle in cx.windows() {
        let Some(root) = handle.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        let Some(editor) = editor else { continue };
        let needs = editor.read(cx).has_any_tab_needing_close_confirm();
        any_needs_confirm |= needs;
        windows_with_editors.push((handle, editor, needs));
    }
    if any_needs_confirm {
        let mut asking = false;
        for (handle, editor, needs) in windows_with_editors {
            if !needs {
                continue;
            }
            let close = handle.update(cx, |_, window, cx| editor.update(cx, |editor, cx| editor.window_should_close(window, cx))).unwrap_or(true);
            if !close {
                asking = true;
                break;
            }
        }
        QUIT_PENDING.store(asking, std::sync::atomic::Ordering::Relaxed);
        if asking {
            return;
        }
        // All previously dirty windows turned out closable (e.g. shared views): re-run to close all cleanly.
        cx.defer(quit_asking_to_save_now);
        return;
    }
    for (handle, editor, _) in windows_with_editors {
        let (has_doc, last_state) = {
            let e = editor.read(cx);
            (e.has_document, e.last_visible_window_state)
        };
        let _ = handle.update(cx, |_, window, cx| close_editor_window(has_doc, last_state, window, cx));
    }
    QUIT_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
    #[cfg(feature = "scenarios")]
    QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "scenarios"))]
    cx.quit();
}

/// The app's menu bar (macOS's), in the UI's language: set again when the language changes and when the list of recent files does.
/// The start window has the same lines (`start_menu.rs`; on Windows and Linux in its own menu bar).
pub fn set_app_menus(cx: &mut App) {
    use crate::i18n::text;
    // ファイル > 最近使ったファイル: the start view's list (the files that were opened last).
    #[cfg(not(target_family = "wasm"))]
    let recent: Vec<MenuItem> = {
        let files = crate::recent_files::load();
        if files.is_empty() {
            vec![MenuItem::action(text("file.recent.none"), OpenStartWindow).disabled(true)]
        } else {
            files
                .into_iter()
                .take(10)
                .map(|path| MenuItem::action(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), OpenRecent { path }))
                .collect()
        }
    };
    #[cfg(target_family = "wasm")]
    let recent: Vec<MenuItem> = vec![MenuItem::action(text("file.recent.none"), OpenStartWindow).disabled(true)];
    // The update check, and its log (K0125: shown in a window); the browser has neither.
    #[allow(unused_mut)]
    let mut help_menu = vec![MenuItem::action(text("help.check-update"), CheckForUpdates)];
    #[cfg(not(target_family = "wasm"))]
    help_menu.push(MenuItem::action(text("help.update-log"), ShowUpdateLog));
    cx.set_menus([
        Menu::new("ibisOffice").items([
            MenuItem::action(text("help.about"), OpenAbout),
            MenuItem::separator(),
            MenuItem::action(text("app.settings"), OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu(text("app.services"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(text("app.hide"), HideApp),
            MenuItem::separator(),
            MenuItem::action(text("app.quit"), Quit),
        ]),
        Menu::new(text("menu.file")).items([
            MenuItem::action(text("file.start-window"), OpenStartWindow),
            MenuItem::separator(),
            MenuItem::action(text("file.new-document"), StartNewDocument),
            MenuItem::action(text("file.new-workbook"), StartNewWorkbook),
            MenuItem::action(text("file.new-presentation"), StartNewPresentation),
            MenuItem::action(text("file.new-drawing"), StartNewDrawing),
            MenuItem::action(text("app.file.open"), Open),
            MenuItem::submenu(Menu::new(text("file.recent")).items(recent)),
            MenuItem::separator(),
            MenuItem::action(text("app.file.save"), Save),
            MenuItem::action(text("app.file.save-as"), SaveAs),
            MenuItem::action(text("app.file.print"), Print),
            MenuItem::separator(),
            MenuItem::action(text("file.close-window"), CloseFile),
        ]),
        Menu::new(text("menu.window")).items([MenuItem::action(text("window.minimize"), MinimizeWindow), MenuItem::action(text("window.list"), WindowList)]),
        Menu::new(text("menu.help")).items(help_menu),
    ]);
}

/// The modifier of shortcuts such as undo: Command on a Mac, Control elsewhere.
/// GPUI's `secondary` picks it by the build target, so in the browser (not
/// macOS) it is always Control; ask the browser for its platform instead.
pub fn secondary_modifier() -> &'static str {
    #[cfg(target_family = "wasm")]
    return if crate::web::is_mac() { "cmd" } else { "ctrl" };
    #[cfg(not(target_family = "wasm"))]
    "secondary"
}

/// Whether the keys are a Mac's (the build target, or the browser's platform).
pub fn is_mac() -> bool {
    #[cfg(target_family = "wasm")]
    return crate::web::is_mac();
    #[cfg(not(target_family = "wasm"))]
    cfg!(target_os = "macos")
}

/// Open the editor window on `document` (a presentation and its file name),
/// showing slide number `slide` (1-based), or on the start view without one.
#[derive(Default)]
struct StartWindows(std::collections::HashMap<gpui_kit::EntityId,(gpui_kit::AnyWindowHandle,bool)>);
impl gpui_kit::Global for StartWindows {}
/// Keep start-view identity outside an editor borrow, so its own command can reuse it.
pub(crate) fn track_start_window(id:gpui_kit::EntityId,handle:Option<gpui_kit::AnyWindowHandle>,start:bool,cx:&mut App){
    if cx.try_global::<StartWindows>().is_none(){cx.set_global(StartWindows::default());}
    cx.update_global::<StartWindows,_>(|windows,_|{if let Some(handle)=handle{windows.0.insert(id,(handle,start));}else if let Some((_,state))=windows.0.get_mut(&id){*state=start;}});
}
pub fn open_editor(document: Option<(ibis_doc_model::Presentation, SharedString)>, slide: Option<usize>, cx: &mut App) {
    if document.is_none(){
        let alive=cx.windows();
        if cx.try_global::<StartWindows>().is_some(){cx.update_global::<StartWindows,_>(|s,_|s.0.retain(|_,(w,_)|alive.contains(w)));}
        let existing=cx.try_global::<StartWindows>().and_then(|s|s.0.values().find(|(w,start)|*start&&alive.contains(w)).map(|(w,_)|*w));
        if let Some(handle)=existing{crate::front::bring_to_front(cx,handle);return;}
    }
    // A start window looks for a newer version (its 「ibisOffice を更新する」 button), whatever the setting says.
    #[cfg(not(target_family = "wasm"))]
    if document.is_none() {
        crate::update::check_for_start_window(cx);
    }
    open_window_sized(document.is_some(), false, cx, move |editor, window, cx| {
        if let Some((presentation, name)) = document {
            editor.load(presentation, name, window, cx);
        }
        if let Some(number) = slide {
            editor.show_slide_number(number, window, cx);
        }
    });
}

/// ファイル > スタートウィンドウ. Where one window shows the start view and the file in turn (a phone, the browser) it is that window's, as the ＜ of its title row: another window has nowhere to be
/// (on Android the app's screen closed, K0305 A19).
pub fn show_start_window(cx: &mut App) {
    if !crate::mobile_os::is_single_window() {
        return open_editor(None, None, cx);
    }
    let Some(root) = cx.active_window().or_else(|| cx.windows().into_iter().next()).and_then(|w| w.downcast::<gpui_kit::component::Root>()) else { return };
    // (The command is being dispatched in the window: its update is not available now, and is after.)
    cx.defer(move |cx| {
        root.update(cx, |root, window, cx| {
            if let Ok(editor) = root.view().clone().downcast::<BaseEditor>() {
                editor.update(cx, |editor, cx| editor.back_to_start(window, cx));
            }
        })
        .ok();
    });
}

/// A start window (the start view in a window of its own: `start_window_bounds`), its editor set up by `setup`: how the app starts with no file and how a second start with none is answered (K0190: not a document's size).
pub fn open_start_window_with(cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_sized(false, false, cx, setup);
}

/// A new editor window, its editor set up by `setup`: a new document, a copy, the same document in another window. With a document window in front it opens a step right of and below it (GitHub issue #353).
pub fn open_window_with(cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_sized(true, true, cx, setup);
}

/// A new editor window for a file that is opened: where the last window was, not a step from the one in front (Word's `Documents.Open` does not move the window it opens: issue #353).
pub fn open_file_window_with(cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_sized(true, false, cx, setup);
}

/// What `bounds_from_front_window` found.
#[cfg(not(target_family = "wasm"))]
enum FrontBounds {
    /// No window is in front, or the one in front is a start window: the new window opens where the last one was.
    Absent,
    /// A step from the window in front (or the work area, as the style says), and the display of that window, which the bounds are counted on.
    Placed(WindowBounds, Option<DisplayId>),
    /// The window in front is being updated (the call comes from its own key, menu or command: the app has lent it out, and asking it for its bounds fails): ask again when the update is over.
    Busy,
}

/// Where a new document window opens from the window in front: a step right of and below it, `new_size` large (the settings' size, K0191) and shown maximised when the window in front is maximised or full screen (never full screen: K0233 Q2=(a), R9); `Absent` when no window is in
/// front, or the one in front is a start window (those open where the last document window was, GitHub issue #353); `Busy` when the window in front cannot be asked now (see `FrontBounds::Busy`).
#[cfg(not(target_family = "wasm"))]
fn bounds_from_front_window(cx: &mut App, new_size: (f32, f32)) -> FrontBounds {
    use crate::window_cascade::{BaseState, Placement};
    let Some(front) = cx.active_window() else { return FrontBounds::Absent };
    if cx.try_global::<StartWindows>().is_some_and(|s| s.0.values().any(|(w, start)| *start && *w == front)) {
        return FrontBounds::Absent;
    }
    let Ok((base, state, scale, on)) = front.update(cx, |_, window, cx| {
        let inner_wb = window.inner_window_bounds();
        let (bounds, state) = match inner_wb {
            WindowBounds::Fullscreen(b) => (b, BaseState::Fullscreen),
            WindowBounds::Maximized(b) => (b, BaseState::Maximized),
            WindowBounds::Windowed(b) if window.is_fullscreen() => (b, BaseState::Fullscreen),
            WindowBounds::Windowed(b) if window.is_maximized() => (b, BaseState::Maximized),
            WindowBounds::Windowed(b) => (b, BaseState::Windowed),
        };
        (bounds, state, window.scale_factor(), window.display(cx))
    }) else {
        return FrontBounds::Busy;
    };
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (x, y, w, h) = rect(base);
    let Some(display) = on.or_else(|| cx.primary_display()) else { return FrontBounds::Absent };
    let work = rect(display.visible_bounds());
    let make = |r: (f32, f32, f32, f32)| Bounds::new(point(px(r.0), px(r.1)), size(px(r.2), px(r.3)));
    let bounds = match crate::window_cascade::cascaded((x, y, w, h), new_size, state, work, crate::window_cascade::step_logical(scale)) {
        Placement::Windowed(r) => WindowBounds::Windowed(make(r)),
        Placement::Maximized(r) => WindowBounds::Maximized(make(r)),
    };
    FrontBounds::Placed(bounds, Some(display.id()))
}

/// The key of the size and place of the last window that showed a file in the app's settings: `x,y,width,height` in logical pixels.
pub const WINDOW_BOUNDS_KEY: &str = "app.window-bounds";
/// The key of the display that window was on (`PlatformDisplay::uuid`: on Windows made from the display's name, `\\.\DISPLAY2`). It is kept beside the four numbers and not in them: the numbers alone do not say the
/// display (a Mac counts from the corner of the window's own display, and Windows divides by its display's scale), and an older version reads exactly four (GitHub issue #424).
pub const WINDOW_DISPLAY_KEY: &str = "app.window-display";
/// The key of the presentation state of the last window that showed a file: `"normal"` or `"maximized"` (K0233, GitHub issue #353).
/// Kept beside `app.window-bounds` (restore bounds) so older versions still read the four restore numbers unchanged.
pub const WINDOW_STATE_KEY: &str = "app.window-state";

/// Persisted presentation state of the last document window (K0233).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowState {
    #[default]
    Normal,
    Maximized,
}

impl WindowState {
    /// Parse the setting value strictly: only exact `"maximized"` opens maximized; missing or unknown values are `Normal` (K0233 R10, T3).
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("maximized") => Self::Maximized,
            _ => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Maximized => "maximized",
        }
    }
}

/// Live presentation observed from a window before mapping to `WindowState` (K0233 T1).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ObservedWindow {
    Normal,
    Maximized,
    Fullscreen,
    Minimized,
}

/// OS family argument for `window_bounds_for_state` so every OS branch can be tested on any host (K0233 T2).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowOs {
    Windows,
    Mac,
    Linux,
}

#[cfg(not(target_family = "wasm"))]
fn current_window_os() -> WindowOs {
    if cfg!(windows) {
        WindowOs::Windows
    } else if cfg!(target_os = "macos") {
        WindowOs::Mac
    } else {
        WindowOs::Linux
    }
}

/// Classify a window's current presentation from its `inner_window_bounds()` and platform flags.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn observe_window_state(inner_wb: WindowBounds, is_maximized: bool, is_fullscreen: bool, is_visible: bool) -> ObservedWindow {
    if !is_visible {
        return ObservedWindow::Minimized;
    }
    if is_fullscreen || matches!(inner_wb, WindowBounds::Fullscreen(_)) {
        return ObservedWindow::Fullscreen;
    }
    if is_maximized || matches!(inner_wb, WindowBounds::Maximized(_)) {
        return ObservedWindow::Maximized;
    }
    ObservedWindow::Normal
}

/// Decide the `WindowState` to persist for `observed`: maximized and fullscreen (macOS) both persist `Maximized`;
/// normal and tiled/snapped persist `Normal`; minimized preserves `last_visible` so minimizing before close never saves minimized or erases maximized (K0233 R1, R3, R4, R5, R13, R13b).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn state_to_keep(observed: ObservedWindow, last_visible: WindowState) -> WindowState {
    match observed {
        ObservedWindow::Normal => WindowState::Normal,
        ObservedWindow::Maximized | ObservedWindow::Fullscreen => WindowState::Maximized,
        ObservedWindow::Minimized => last_visible,
    }
}

/// Convert fitted restore bounds and persisted `WindowState` to the `WindowBounds` passed to `open_window`.
/// Never returns `WindowBounds::Fullscreen` on any OS: on macOS `Maximized` zooms to the work area (menu bar and Dock visible, restorable to `restore`: K0233 Q1=(a), R4, T2).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn window_bounds_for_state(restore: Bounds<Pixels>, state: WindowState, _os: WindowOs) -> WindowBounds {
    match state {
        WindowState::Normal => WindowBounds::Windowed(restore),
        WindowState::Maximized => WindowBounds::Maximized(restore),
    }
}

/// The ONE reader of `WINDOW_STATE_KEY` (K0233 T13). Mobile / single-window OSes always return `Normal` (R16).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn remembered_window_state() -> WindowState {
    if crate::mobile_os::is_single_window() {
        return WindowState::Normal;
    }
    WindowState::parse(crate::settings::get(WINDOW_STATE_KEY).as_deref())
}

/// The ONE writer of `WINDOW_STATE_KEY` (K0233 T13). Leaves `app.window-bounds`, `app.window-display`, and all other settings untouched (R11, T12).
#[cfg(not(target_family = "wasm"))]
fn write_window_state(state: WindowState) {
    if crate::mobile_os::is_single_window() {
        return;
    }
    crate::settings::set(WINDOW_STATE_KEY, state.as_str());
}
/// The smallest a remembered window is made.
const MIN_WINDOW: (f32, f32) = (480., 320.);

/// A remembered window `(x, y, width, height)` put inside `visible` (the display's usable area, the same four numbers): no larger than it
/// (nor smaller than a usable window), and moved in so that none of it is off the screen (GitHub issue #237).
pub(crate) fn fit_to_display(saved: (f32, f32, f32, f32), visible: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (vx, vy, vw, vh) = visible;
    let w = saved.2.max(MIN_WINDOW.0).min(vw);
    let h = saved.3.max(MIN_WINDOW.1).min(vh);
    let x = saved.0.min(vx + vw - w).max(vx);
    let y = saved.1.min(vy + vh - h).max(vy);
    (x, y, w, h)
}

/// Squared Euclidean distance from point `(px, py)` to rectangle `(rx, ry, rw, rh)` (0 when inside).
fn point_to_rect_dist_sq((px, py): (f32, f32), (rx, ry, rw, rh): (f32, f32, f32, f32)) -> f32 {
    let cx = px.clamp(rx, rx + rw);
    let cy = py.clamp(ry, ry + rh);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy
}

/// Compute `(clamped_bounds, display_index)` for a tab-detached window (or moved 1-tab window, D44)
/// dropped at global logical point `drop_pos` with pointer grab offset `grab_offset` and desired
/// `window_size`, fitted inside the usable work area of the display containing `drop_pos` (or the
/// nearest display when dropped outside all displays; `K0214` Q28 / Q29 / Q32).
pub(crate) fn place_detached_window(
    drop_pos: (f32, f32),
    grab_offset: (f32, f32),
    window_size: (f32, f32),
    displays: &[(f32, f32, f32, f32)],
) -> Option<((f32, f32, f32, f32), usize)> {
    if displays.is_empty()
        || !drop_pos.0.is_finite()
        || !drop_pos.1.is_finite()
        || !window_size.0.is_finite()
        || !window_size.1.is_finite()
    {
        return None;
    }
    let idx = displays
        .iter()
        .position(|&(dx, dy, dw, dh)| {
            drop_pos.0 >= dx && drop_pos.0 < dx + dw && drop_pos.1 >= dy && drop_pos.1 < dy + dh
        })
        .unwrap_or_else(|| {
            displays
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    point_to_rect_dist_sq(drop_pos, **a)
                        .total_cmp(&point_to_rect_dist_sq(drop_pos, **b))
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
    let gx = if grab_offset.0.is_finite() { grab_offset.0.max(0.0) } else { 0.0 };
    let gy = if grab_offset.1.is_finite() { grab_offset.1.max(0.0) } else { 0.0 };
    let desired = (drop_pos.0 - gx, drop_pos.1 - gy, window_size.0, window_size.1);
    Some((fit_to_display(desired, displays[idx]), idx))
}

/// Which of `displays` (each its uuid and usable area) a remembered window opens on: the one it was on, else (it is gone, or a version before #424 kept the bounds) the one that holds the window's middle.
fn display_for(kept: Option<&str>, saved: (f32, f32, f32, f32), displays: &[(Option<String>, (f32, f32, f32, f32))]) -> Option<usize> {
    let (cxm, cym) = (saved.0 + saved.2 / 2., saved.1 + saved.3 / 2.);
    kept.and_then(|kept| displays.iter().position(|(uuid, _)| uuid.as_deref() == Some(kept)))
        .or_else(|| displays.iter().position(|(_, (dx, dy, dw, dh))| cxm >= *dx && cxm < dx + dw && cym >= *dy && cym < dy + dh))
}

/// What `WINDOW_DISPLAY_KEY` keeps of a display.
fn display_name(display: &dyn PlatformDisplay) -> Option<String> {
    display.uuid().ok().map(|uuid| uuid.to_string())
}

/// The display the last window that showed a file was on, when it is there.
fn remembered_display(cx: &App) -> Option<std::rc::Rc<dyn PlatformDisplay>> {
    let kept = crate::settings::get(WINDOW_DISPLAY_KEY)?;
    cx.displays().into_iter().find(|d| display_name(d.as_ref()).as_deref() == Some(kept.as_str()))
}

/// The size and place kept for the next window, fitted to the display the window was on (`display_for`, else the main one), and that display: a window opened without it is put on the main display;
/// `None` when none was kept or no display can be asked.
fn remembered_bounds(cx: &App) -> Option<(Bounds<Pixels>, Option<DisplayId>)> {
    let text = crate::settings::get(WINDOW_BOUNDS_KEY)?;
    let v: Vec<f32> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let [x, y, w, h] = v[..] else { return None };
    if ![x, y, w, h].iter().all(|n| n.is_finite()) || w <= 0. || h <= 0. {
        return None;
    }
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let displays = cx.displays();
    let areas: Vec<_> = displays.iter().map(|d| (display_name(d.as_ref()), rect(d.visible_bounds()))).collect();
    let display = display_for(crate::settings::get(WINDOW_DISPLAY_KEY).as_deref(), (x, y, w, h), &areas).map(|i| displays[i].clone()).or_else(|| cx.primary_display())?;
    let (x, y, w, h) = fit_to_display((x, y, w, h), rect(display.visible_bounds()));
    Some((Bounds::new(point(px(x), px(y)), size(px(w), px(h))), Some(display.id())))
}

/// The bounds a window returns to (a maximised or full screen window's are its restore bounds).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn plain_bounds(bounds: WindowBounds) -> Bounds<Pixels> {
    match bounds {
        WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
    }
}

/// The last size or place a document window was changed to, not yet kept, and how many changes there have been: the settings are written when the changing has stopped (`BOUNDS_QUIET`), when the window closes
/// and when the app quits (K0191 D7), not at each pixel of a drag.
#[cfg(not(target_family = "wasm"))]
static PENDING_BOUNDS: std::sync::Mutex<Option<PendingBounds>> = std::sync::Mutex::new(None);
/// The rounded bounds and the display's uuid.
#[cfg(not(target_family = "wasm"))]
type PendingBounds = ((i32, i32, i32, i32), Option<String>);
/// Pending presentation state change (independent of `PENDING_BOUNDS` so maximizing never overwrites restore bounds, K0233 R2, R3, R15, T5).
#[cfg(not(target_family = "wasm"))]
static PENDING_STATE: std::sync::Mutex<Option<(WindowState, Option<String>)>> = std::sync::Mutex::new(None);
#[cfg(not(target_family = "wasm"))]
static BOUNDS_CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The size a window was just put to by the program (a start window that became a document): its bounds event is not the person's change.
#[cfg(not(target_family = "wasm"))]
static PROGRAM_SIZE: std::sync::Mutex<Option<ProgramSize>> = std::sync::Mutex::new(None);
/// The window and the size it was put to. (The window: where the system never reports exactly that size, the mark stays, and another window the person makes that size was taken for the program's, #424.)
#[cfg(not(target_family = "wasm"))]
type ProgramSize = (WindowId, (i32, i32));
/// How long the size or place stays unchanged before it is kept (a drag's pause; there is no OS event for the end of a resize that all platforms share).
#[cfg(not(target_family = "wasm"))]
const BOUNDS_QUIET: std::time::Duration = std::time::Duration::from_millis(500);

#[cfg(not(target_family = "wasm"))]
fn rounded(bounds: Bounds<Pixels>) -> (i32, i32, i32, i32) {
    let f = |v: Pixels| f32::from(v).round() as i32;
    (f(bounds.origin.x), f(bounds.origin.y), f(bounds.size.width), f(bounds.size.height))
}

/// Decide whether a document window's inner bounds change from `initial` to `bounds` is a user change
/// (not the first place and not the program's own `PROGRAM_SIZE`), and if so record it in `PENDING_BOUNDS`.
/// Returns `true` when `PENDING_BOUNDS` was updated and a debounced save should be scheduled.
#[cfg(not(target_family = "wasm"))]
fn record_bounds_change(window: WindowId, bounds: Bounds<Pixels>, initial: Bounds<Pixels>, display: Option<String>) -> bool {
    let now = rounded(bounds);
    if now == rounded(initial) {
        // Cancel any transient intermediate bounds (e.g. X11 CSD inset applied moments before the WM's ConfigureNotify).
        clear_pending_bounds();
        return false;
    }
    if let Ok(mut program) = PROGRAM_SIZE.lock()
        && *program == Some((window, (now.2, now.3)))
    {
        *program = None;
        clear_pending_bounds();
        return false;
    }
    if let Ok(mut pending) = PENDING_BOUNDS.lock() {
        *pending = Some((now, display));
    }
    true
}

/// Record a presentation state transition in `PENDING_STATE` (independent of `PENDING_BOUNDS`, K0233 T5).
/// Returns `true` when `last_visible` changed and a debounced save should be scheduled.
#[cfg(not(target_family = "wasm"))]
fn record_state_change(observed: ObservedWindow, last_visible: &mut WindowState, display: Option<String>) -> bool {
    if observed == ObservedWindow::Minimized {
        return false;
    }
    let next = state_to_keep(observed, *last_visible);
    if next == *last_visible {
        return false;
    }
    *last_visible = next;
    if let Ok(mut pending) = PENDING_STATE.lock() {
        *pending = Some((next, display));
    }
    true
}

/// A document window's size, place, or presentation state changed: normal-state bounds changes queue `PENDING_BOUNDS` (ignoring the window's initial place and `PROGRAM_SIZE`),
/// while maximize/fullscreen/restore transitions queue `PENDING_STATE` without overwriting restore bounds (K0191 D7, K0233 R2, R3, R15).
/// When `record_state` is false (a start window in `RememberAll` mode, #424), only normal-state bounds are persisted so `app.window-state` is untouched (K0233 R12).
#[cfg(not(target_family = "wasm"))]
fn note_bounds_changed(
    window: WindowId,
    inner_wb: WindowBounds,
    observed: ObservedWindow,
    initial: Bounds<Pixels>,
    display: Option<String>,
    record_state: bool,
    last_visible: &mut WindowState,
    awaiting_maximize: &mut bool,
    cx: &mut Context<BaseEditor>,
) {
    let bounds = plain_bounds(inner_wb);
    let mut dirty = false;
    match observed {
        ObservedWindow::Minimized => return,
        ObservedWindow::Maximized | ObservedWindow::Fullscreen => {
            *awaiting_maximize = false;
            if record_state {
                dirty |= record_state_change(observed, last_visible, display);
            } else {
                *last_visible = state_to_keep(observed, *last_visible);
            }
        }
        ObservedWindow::Normal => {
            if *awaiting_maximize {
                let now = rounded(bounds);
                let matches_program = PROGRAM_SIZE.lock().ok().is_some_and(|p| *p == Some((window, (now.2, now.3))));
                if now == rounded(initial) || matches_program {
                    return;
                }
                *awaiting_maximize = false;
            }
            dirty |= record_bounds_change(window, bounds, initial, display.clone());
            if record_state {
                dirty |= record_state_change(observed, last_visible, display);
            } else {
                *last_visible = state_to_keep(observed, *last_visible);
            }
        }
    }
    if !dirty {
        return;
    }
    let change = BOUNDS_CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    cx.spawn(async move |_, cx| {
        cx.background_executor().timer(BOUNDS_QUIET).await;
        if BOUNDS_CHANGES.load(std::sync::atomic::Ordering::Relaxed) == change {
            flush_pending_bounds();
        }
    })
    .detach();
}

/// Keep the size, place and presentation state last changed, if one is waiting (the app quits, or the changing has stopped).
#[cfg(not(target_family = "wasm"))]
pub fn flush_pending_bounds() {
    let pending_bounds = PENDING_BOUNDS.lock().ok().and_then(|mut p| p.take());
    if let Some((bounds, display)) = pending_bounds {
        write_bounds(bounds, display);
    }
    let pending_state = PENDING_STATE.lock().ok().and_then(|mut p| p.take());
    if let Some((state, display)) = pending_state {
        if let Some(display) = display {
            crate::settings::set(WINDOW_DISPLAY_KEY, &display);
        }
        write_window_state(state);
    }
}

#[cfg(not(target_family = "wasm"))]
fn clear_pending_bounds() {
    if let Ok(mut pending) = PENDING_BOUNDS.lock() {
        *pending = None;
    }
}

#[cfg(not(target_family = "wasm"))]
fn clear_pending_state() {
    if let Ok(mut pending) = PENDING_STATE.lock() {
        *pending = None;
    }
}

/// Dynamic CSD frame padding (`inset_x, inset_y, pad_w, pad_h`) between the window's outer bounds and its client (inner) bounds.
/// On platforms without client-side shadow insets (macOS, Windows, maximized/tiled windows) this is all zeros.
#[cfg(not(target_family = "wasm"))]
fn outer_target_for_inner_bounds(outer: Bounds<Pixels>, inner: Bounds<Pixels>, target_inner: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let inset_x = (f32::from(inner.origin.x) - f32::from(outer.origin.x)).max(0.0);
    let inset_y = (f32::from(inner.origin.y) - f32::from(outer.origin.y)).max(0.0);
    let pad_w = (f32::from(outer.size.width) - f32::from(inner.size.width)).max(0.0);
    let pad_h = (f32::from(outer.size.height) - f32::from(inner.size.height)).max(0.0);
    (target_inner.0 - inset_x, target_inner.1 - inset_y, target_inner.2 + pad_w, target_inner.3 + pad_h)
}

/// Convert a target client (inner) rectangle `(x, y, w, h)` to the outer coordinates expected by `window.move_to` / `window.resize`,
/// using the live `outer - inner` delta (the ONE place in `app.rs` that reads `window.window_bounds()`, K0191 T50).
#[cfg(not(target_family = "wasm"))]
fn outer_target_for_window(window: &Window, target_inner: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    outer_target_for_inner_bounds(plain_bounds(window.window_bounds()), plain_bounds(window.inner_window_bounds()), target_inner)
}

/// A window that showed the start view and now shows a document (a file made, opened, dropped, a template) becomes the size of any other document window (K0191): the settings' size from its own top left, and
/// moved only as far as the work area needs to hold it (the size stays the settings'; a work area smaller than that size gets its own). One call, when the window turns into a document.
/// When the saved state is `Maximized` and the window is not already maximized/fullscreen, maximizes it once after setting its restore size (K0233 R12, T9).
/// Returns `(current_visible_state, awaiting_maximize)`.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn resize_to_document_size(window: &mut Window, cx: &mut App) -> (WindowState, bool) {
    let inner_wb = window.inner_window_bounds();
    if crate::mobile_os::is_mobile_os() {
        return (WindowState::Normal, false);
    }
    let observed = observe_window_state(inner_wb, window.is_maximized(), window.is_fullscreen(), window.is_visible());
    if !matches!(inner_wb, WindowBounds::Windowed(_)) || matches!(observed, ObservedWindow::Maximized | ObservedWindow::Fullscreen) {
        // Already maximized or fullscreen: keep it as is without toggling zoom (K0233 R12, T9).
        return (state_to_keep(observed, WindowState::Normal), false);
    }
    let (w, h) = document_size(cx);
    let own = plain_bounds(inner_wb);
    let work = window.display(cx).map(|d| d.visible_bounds()).or_else(|| cx.primary_display().map(|d| d.visible_bounds()));
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (x, y, w, h) = match work {
        Some(work) => fit_to_display((f32::from(own.origin.x), f32::from(own.origin.y), w, h), rect(work)),
        None => (f32::from(own.origin.x), f32::from(own.origin.y), w, h),
    };
    let need_resize = (f32::from(own.size.width) - w).abs() >= 0.5
        || (f32::from(own.size.height) - h).abs() >= 0.5
        || (f32::from(own.origin.x) - x).abs() >= 0.5
        || (f32::from(own.origin.y) - y).abs() >= 0.5;
    if need_resize {
        if let Ok(mut program) = PROGRAM_SIZE.lock() {
            *program = Some((window.window_handle().window_id(), (w.round() as i32, h.round() as i32)));
        }
        let (outer_x, outer_y, outer_w, outer_h) = outer_target_for_window(window, (x, y, w, h));
        window.resize(size(px(outer_w), px(outer_h)));
        if (f32::from(own.origin.x) - x).abs() >= 0.5 || (f32::from(own.origin.y) - y).abs() >= 0.5 {
            window.move_to(point(px(outer_x), px(outer_y)));
        }
    }
    if remembered_window_state() == WindowState::Maximized {
        window.zoom_window();
        let awaiting = !window.is_maximized();
        return (WindowState::Maximized, awaiting);
    }
    (WindowState::Normal, false)
}

/// Keep `bounds` on `display` as the size and place of the next window.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn keep_bounds(bounds: Bounds<Pixels>, display: Option<String>) {
    write_bounds(rounded(bounds), display);
}

#[cfg(not(target_family = "wasm"))]
fn write_bounds((x, y, w, h): (i32, i32, i32, i32), display: Option<String>) {
    crate::settings::set(WINDOW_BOUNDS_KEY, &format!("{x},{y},{w},{h}"));
    match display {
        Some(display) => crate::settings::set(WINDOW_DISPLAY_KEY, &display),
        None => crate::settings::remove(WINDOW_DISPLAY_KEY),
    }
}

/// Whether a window's bounds (size, position, display) should be persisted on resize/move/close (#424).
/// Document windows always persist; start windows persist only when `StartupWindowSize::RememberAll` is active.
#[cfg(not(target_family = "wasm"))]
fn should_remember_window_bounds(has_document: bool) -> bool {
    has_document || crate::settings::remember_start_window_size()
}

/// The size, place, display and presentation state of a window that is about to go are kept for the next one, when it shows a document (or is a start window under `RememberAll`, #424; a maximised or full screen window keeps its restore bounds untouched and records `maximized`, and a minimized window keeps its last visible state: K0233 R1, R3, R4, R13b).
/// Every way a window closes comes here: the system's close (`on_window_should_close`) and `close_editor_window`.
fn keep_place_of_closing_window(has_document: bool, last_visible_state: WindowState, window: &Window, cx: &App) {
    #[cfg(not(target_family = "wasm"))]
    if should_remember_window_bounds(has_document) && !crate::mobile_os::is_single_window() {
        let inner_wb = window.inner_window_bounds();
        let observed = observe_window_state(inner_wb, window.is_maximized(), window.is_fullscreen(), window.is_visible());
        let state = state_to_keep(observed, last_visible_state);
        let display = window.display(cx).and_then(|d| display_name(d.as_ref()));
        match observed {
            ObservedWindow::Normal => {
                keep_bounds(plain_bounds(inner_wb), display);
                if has_document {
                    write_window_state(WindowState::Normal);
                }
            }
            ObservedWindow::Maximized | ObservedWindow::Fullscreen => {
                // Flush any unsaved normal-state resize/move made just before maximizing, then preserve restore bounds without overwriting them with the work area.
                let pending_bounds = PENDING_BOUNDS.lock().ok().and_then(|mut p| p.take());
                if let Some((bounds, pending_display)) = pending_bounds {
                    write_bounds(bounds, display.clone().or(pending_display));
                } else if let Some(display) = display {
                    crate::settings::set(WINDOW_DISPLAY_KEY, &display);
                }
                if has_document {
                    write_window_state(WindowState::Maximized);
                }
            }
            ObservedWindow::Minimized => {
                // Keep any pending normal-state resize/move, do not overwrite bounds with minimized coordinates, and preserve pre-minimize state (R13b).
                let pending_bounds = PENDING_BOUNDS.lock().ok().and_then(|mut p| p.take());
                if let Some((bounds, pending_display)) = pending_bounds {
                    write_bounds(bounds, pending_display);
                }
                if has_document {
                    write_window_state(state);
                }
            }
        }
        clear_pending_bounds();
        if has_document {
            clear_pending_state();
        }
    }
    #[cfg(target_family = "wasm")]
    let _ = (has_document, last_visible_state, window, cx);
}

/// The program itself closes an editor's window (the × it draws, ファイル > 閉じる, the answer to the save question, 終了). `Window::remove_window` alone does not call `on_window_should_close`: the × of 0.8.11
/// never kept the window's size (GitHub issue #424). `has_document`: whether the window showed a document (asked before the document was let go).
pub(crate) fn close_editor_window(has_document: bool, last_visible_state: WindowState, window: &mut Window, cx: &App) {
    keep_place_of_closing_window(has_document, last_visible_state, window, cx);
    window.remove_window();
}

/// A new editor window, its editor set up by `setup`. A window that shows a file (`remember`) is the settings' size (`document_bounds`) wherever it is made from, at the place the last one was or a step from the one in
/// front (`cascade`); the start window is as wide as its view (`start_window_bounds`).
fn open_window_sized(remember: bool, cascade: bool, cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_at(remember, cascade, false, cx, setup);
}

/// The size a new document window has, `(width, height)`: the settings' one (`document_bounds`).
pub fn document_size(cx: &App) -> (f32, f32) {
    let (b, _) = document_bounds(cx);
    (f32::from(b.size.width), f32::from(b.size.height))
}

/// The first-run size of a document window (nothing is in the settings yet): the one place this number is, fitted to the display.
const DEFAULT_DOCUMENT_WINDOW: (f32, f32) = (1280., 800.);

/// The size and place of a new document window: the settings' (`app.window-bounds`, fitted to its display), else `DEFAULT_DOCUMENT_WINDOW` centred and fitted to the main display.
fn document_bounds(cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
    #[cfg(not(target_family = "wasm"))]
    if let Some(placed) = remembered_bounds(cx) {
        return placed;
    }
    let bounds = Bounds::centered(None, size(px(DEFAULT_DOCUMENT_WINDOW.0), px(DEFAULT_DOCUMENT_WINDOW.1)), cx);
    let Some(display) = cx.primary_display() else { return (bounds, None) };
    let visible = display.visible_bounds();
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (x, y, w, h) = fit_to_display(rect(bounds), rect(visible));
    (Bounds::new(point(px(x), px(y)), size(px(w), px(h))), Some(display.id()))
}

/// The start window: when `StartupWindowSize::RememberAll` is active (#424), shares the remembered document bounds (`document_bounds`);
/// otherwise as wide as its view needs (`START_WINDOW_WIDTH`, from the layout's own widths, K0190) and `START_WINDOW_HEIGHT` high, as far as the work area holds (`window_cascade::start_window_in`), centred on the
/// display of the window in front (else the one the last document window was on, #424, else the main one), and that display. One place for every way to the start view.
fn start_window_bounds(cx: &mut App) -> (Bounds<Pixels>, Option<DisplayId>) {
    if crate::settings::remember_start_window_size() {
        return document_bounds(cx);
    }
    let wanted = (crate::start_view::START_WINDOW_WIDTH, crate::start_view::START_WINDOW_HEIGHT);
    #[cfg(not(target_family = "wasm"))]
    let display_id = cx.active_window().and_then(|front| front.update(cx, |_, window, cx| window.display(cx).map(|d| d.id())).ok().flatten());
    #[cfg(target_family = "wasm")]
    let display_id = None;
    let display = display_id.and_then(|id| cx.find_display(id)).or_else(|| remembered_display(cx)).or_else(|| cx.primary_display());
    let Some(display) = display else { return (Bounds::centered(None, size(px(wanted.0), px(wanted.1)), cx), None) };
    let v = display.visible_bounds();
    let (x, y, w, h) = crate::window_cascade::start_window_in((f32::from(v.origin.x), f32::from(v.origin.y), f32::from(v.size.width), f32::from(v.size.height)), wanted);
    (Bounds::new(point(px(x), px(y)), size(px(w), px(h))), Some(display.id()))
}

/// `open_window_sized`, the one place every way to a new window goes through (⌘N, the menus, the command search, a file the system hands over, the MCP). A window that is to be a step from the one in
/// front needs that window's bounds; when the call comes from the front window's own processing (its key, menu or command) the window is lent out and cannot be asked, so the opening is put off to
/// the end of that update (`cx.defer`: `deferred` says it is the second time) and the bounds are read then (GitHub issue #353, the nested ⌘N). No entry passes a size or bounds of its own.
fn open_window_at(remember: bool, cascade: bool, deferred: bool, cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    // A phone's screen holds the one window (a second one takes the drawing surface of the first: a panic on Android, K0327): what would be in another window is in another tab of it.
    // (After the update the call may come from, in which that window is lent out.)
    #[cfg(not(target_family = "wasm"))]
    if crate::mobile_os::is_mobile_os() && !cx.windows().is_empty() {
        cx.defer(move |cx| {
            let Some((window, editor)) = front_editor_window(cx) else { return log::warn!("no window to open the document in") };
            window.update(cx, |_, window, cx| editor.update(cx, |editor, cx| editor.set_up_in_new_tab(setup, window, cx))).ok();
        });
        return;
    }
    #[cfg(not(target_family = "wasm"))]
    let from_front = if remember && cascade {
        match bounds_from_front_window(cx, document_size(cx)) {
            FrontBounds::Placed(bounds, display) => Some((bounds, display)),
            FrontBounds::Absent => None,
            FrontBounds::Busy if !deferred => {
                // limit-ok: it calls itself once, with `deferred` set, which stops the second call from deferring again (depth 2).
                cx.defer(move |cx| open_window_at(remember, cascade, true, cx, setup));
                return;
            }
            FrontBounds::Busy => None,
        }
    } else {
        None
    };
    #[cfg(target_family = "wasm")]
    let from_front: Option<(WindowBounds, Option<DisplayId>)> = {
        let _ = (cascade, deferred);
        None
    };
    // The browser's window is the page's: the default size, nothing remembered (`document_bounds`).
    let own = if remember { document_bounds(cx) } else { start_window_bounds(cx) };
    #[cfg(not(target_family = "wasm"))]
    let own_bounds = if remember {
        window_bounds_for_state(own.0, remembered_window_state(), current_window_os())
    } else {
        WindowBounds::Windowed(own.0)
    };
    #[cfg(target_family = "wasm")]
    let own_bounds = WindowBounds::Windowed(own.0);
    let (first_bounds, display_id) = from_front.unwrap_or((own_bounds, own.1));
    spawn_editor_window(remember, first_bounds, display_id, cx, setup);
}

/// Shared window creation routine used by [`open_window_at`] and detached-tab placement
/// ([`open_window_with_tab_at`]), keeping bounds observation, close confirmation, and `Root` setup in one place.
fn spawn_editor_window(
    remember: bool,
    first_bounds: WindowBounds,
    display_id: Option<DisplayId>,
    cx: &mut App,
    setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static,
) {
    let initial_window_state = match first_bounds {
        WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_) => WindowState::Maximized,
        WindowBounds::Windowed(_) => WindowState::Normal,
    };
    let opened_maximized = matches!(first_bounds, WindowBounds::Maximized(_));
    let mut options = WindowOptions {
        window_bounds: Some(first_bounds),
        // The bounds are counted on this display. Without it the window goes to the main one, and on Windows bounds outside that one are dropped for the default size too (#424).
        display_id,
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            ..Default::default()
        }),
        // K0214 Q20: the chrome title row hosts interactive tabs alongside empty drag spacers,
        // so macOS must not hijack drags across the whole transparent titlebar; empty areas call
        // `window.start_window_move()` explicitly via `chrome::apply_title_drag`.
        app_owns_titlebar_drag: true,
        // `--background`: the window opens behind, and is not the key window (front.rs).
        focus: !crate::front::background(),
        ..Default::default()
    };
    linux_desktop::identify(&mut options);
    let window = cx.open_window(options, |window, cx| {
        crate::palette::watch(window, cx);
        let view = cx.new(|cx| {
            let mut editor = BaseEditor::new(ibis_doc_model::Presentation::new(), window, cx);
            // A fixed-size start window takes a document window's size when a document is first shown in it;
            // under `RememberAll` (#424) it already has the remembered bounds and stays put.
            editor.resize_when_loaded = !remember && !crate::settings::remember_start_window_size();
            editor.last_visible_window_state = initial_window_state;
            editor.awaiting_maximize = opened_maximized && !window.is_maximized();
            setup(&mut editor, window, cx);
            #[cfg(not(target_family = "wasm"))]
            if !crate::mobile_os::is_mobile_os() {
                let initial = plain_bounds(window.inner_window_bounds());
                cx.observe_window_bounds(window, move |editor, window, cx| {
                    let inner_wb = window.inner_window_bounds();
                    let observed = observe_window_state(inner_wb, window.is_maximized(), window.is_fullscreen(), window.is_visible());
                    if should_remember_window_bounds(editor.has_document) {
                        let display = window.display(cx).and_then(|d| display_name(d.as_ref()));
                        let mut last_visible = editor.last_visible_window_state;
                        let mut awaiting = editor.awaiting_maximize;
                        note_bounds_changed(window.window_handle().window_id(), inner_wb, observed, initial, display, editor.has_document, &mut last_visible, &mut awaiting, cx);
                        editor.last_visible_window_state = last_visible;
                        editor.awaiting_maximize = awaiting;
                    } else if observed != ObservedWindow::Minimized {
                        editor.last_visible_window_state = state_to_keep(observed, editor.last_visible_window_state);
                    }
                })
                .detach();
            }
            editor
        });
        let focus = view.read(cx).focus_handle.clone();
        focus.focus(window, cx);
        // The window's close button asks whether to save edits not saved (GitHub issue #27).
        let editor = view.downgrade();
        // The window's size, place, display and presentation state are kept for the next one when it closes (a window that shows a document, whether it began as the start window or not),
        // and while it is open when its size, place or maximize state is changed (`note_bounds_changed`).
        window.on_window_should_close(cx, move |window, cx| {
            let closing = editor.update(cx, |editor, cx| editor.window_should_close(window, cx)).unwrap_or(true);
            if closing {
                let (has_doc, last_state) = editor.update(cx, |editor, _| (editor.has_document, editor.last_visible_window_state)).unwrap_or((false, WindowState::Normal));
                keep_place_of_closing_window(has_doc, last_state, window, cx);
            }
            closing
        });
        // Root hosts gpui-component's overlays (tooltips, popovers, dialogs).
        cx.new(|cx| Root::new(view, window, cx))
    })
    .expect("failed to open the editor window");
    crate::front::bring_to_front(cx, window.into());
}

/// Open `path` in the app: in the editor window if it shows no document
/// (the start view), else in a new window. A file a window already has open
/// is not opened again: that window is raised.
#[cfg(not(target_family = "wasm"))]
pub fn open_path_in_app(path: std::path::PathBuf, cx: &mut App) {
    open_path_with(path, false, cx);
}

/// `open_path_in_app` for a file the system hands over (a double-click in the Explorer, another launch of the program, the Finder): a window it opens is a step from the window in front, as
/// Word's is when `WINWORD.EXE <file>` runs while a Word window is open (GitHub issue #353, measured: `tasks/doc/test-design/issue-353-word-values.md`); a file opened from inside the program
/// (Word's Open and Recent: `Documents.Open`) is not moved.
#[cfg(not(target_family = "wasm"))]
pub fn open_path_from_launch(path: std::path::PathBuf, cx: &mut App) {
    open_path_with(path, true, cx);
}

/// Open a new document window seeded with an existing detached [`TabDocument`] (K0214 D36 / T20 / T28).
/// When `drop_placement` is `Some((drop_screen_pos, grab_offset, source_size))` and the platform allows
/// explicit window positioning (not Wayland), opens the new window at the clamped drop position with the
/// source window's size (`Q28` / `Q29`); otherwise falls back to standard cascaded document placement (`D47`).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn open_window_with_tab_at(
    tab: crate::tab_document::TabDocument,
    drop_placement: Option<(Point<Pixels>, Point<Pixels>, Size<Pixels>)>,
    cx: &mut App,
) {
    if let Some((drop_pos, grab_offset, source_size)) = drop_placement
        && !crate::mobile_os::is_wayland_compositor()
    {
        let displays = cx.displays();
        let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        let areas: Vec<_> = displays.iter().map(|d| rect(d.visible_bounds())).collect();
        if let Some(((x, y, w, h), idx)) = place_detached_window(
            (f32::from(drop_pos.x), f32::from(drop_pos.y)),
            (f32::from(grab_offset.x), f32::from(grab_offset.y)),
            (f32::from(source_size.width), f32::from(source_size.height)),
            &areas,
        ) {
            let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
            let display_id = displays.get(idx).map(|d| d.id());
            spawn_editor_window(true, WindowBounds::Windowed(bounds), display_id, cx, move |editor, window, cx| {
                editor.replace_initial_tab_with(tab, window, cx);
            });
            return;
        }
    }
    open_window_sized(true, true, cx, move |editor, window, cx| {
        editor.replace_initial_tab_with(tab, window, cx);
    });
}

/// Move an existing 1-tab window directly to the clamped drop position instead of creating a new window (`K0214` D44 / Q32).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn move_window_to_drop_position(
    window: &mut Window,
    drop_pos: Point<Pixels>,
    grab_offset: Point<Pixels>,
    cx: &App,
) -> bool {
    if crate::mobile_os::is_wayland_compositor() {
        return false;
    }
    let inner = plain_bounds(window.inner_window_bounds());
    let displays = cx.displays();
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let areas: Vec<_> = displays.iter().map(|d| rect(d.visible_bounds())).collect();
    let Some(((x, y, w, h), _)) = place_detached_window(
        (f32::from(drop_pos.x), f32::from(drop_pos.y)),
        (f32::from(grab_offset.x), f32::from(grab_offset.y)),
        (f32::from(inner.size.width), f32::from(inner.size.height)),
        &areas,
    ) else {
        return false;
    };
    let (outer_x, outer_y, _, _) = outer_target_for_window(window, (x, y, w, h));
    window.move_to(point(px(outer_x), px(outer_y)));
    true
}

/// Find the frontmost [`BaseEditor`] window (active window if it is an editor, else MRU document window, else any editor window).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn front_editor_window(cx: &mut App) -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
    let extract = |handle: AnyWindowHandle, cx: &mut App| -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
        let root = handle.downcast::<Root>()?;
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
        Some((handle, editor))
    };
    if let Some(found) = cx.active_window().and_then(|w| extract(w, cx)) {
        return Some(found);
    }
    if let Some(mru) = crate::open_documents::OpenDocuments::mru(cx).into_iter().next()
        && let Some(editor) = mru.editor.upgrade()
    {
        return Some((mru.window, editor));
    }
    cx.windows().into_iter().find_map(|w| extract(w, cx))
}

#[cfg(not(target_family = "wasm"))]
fn open_path_with(path: std::path::PathBuf, cascade: bool, cx: &mut App) {
    // A file already open is not opened again (each tab edits its own copy in memory, and saving one would
    // overwrite the other): its window comes to the front and its tab becomes active (K0214 Q45).
    if crate::open_guard::raise_if_open(&path, None, cx) {
        return;
    }
    for window in cx.windows() {
        let Some(root) = window.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        if let Some(editor) = editor
            && editor.read(cx).replaceable_by_open()
        {
            window
                .update(cx, |_, window, cx| editor.update(cx, |e, cx| e.open_path(path.clone(), None, window, cx)))
                .ok();
            // The start window may be behind another program, or minimized (#445).
            crate::front::bring_to_front(cx, window);
            return;
        }
    }
    // K0214 T2: in tab mode, open in a new tab of the frontmost editor window if one exists.
    if crate::settings::open_multiple_files_in_tabs()
        && let Some((window, editor)) = front_editor_window(cx)
    {
        let opened = window.update(cx, |_, window, cx| {
            editor.update(cx, |e, cx| {
                e.open_path_in_new_tab(path.clone(), None, window, cx);
            });
        });
        if opened.is_ok() {
            crate::front::bring_to_front(cx, window);
            return;
        }
    }
    if cascade {
        open_window_with(cx, move |editor, window, cx| editor.open_path(path, None, window, cx));
    } else {
        open_editor_for(path, None, cx);
    }
}

/// The Web version, opened as `?new=<ext>` (a new tab of ファイル > 新規作成): the page's editor shows a new file of `kind` (K0016).
#[cfg(target_family = "wasm")]
pub fn new_file_in_page(kind: ibis_formats::Kind, cx: &mut App) {
    for window in cx.windows() {
        let Some(root) = window.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        if let Some(editor) = editor {
            window.update(cx, |_, window, cx| editor.update(cx, |e, cx| e.new_file(kind, window, cx))).ok();
            return;
        }
    }
}

/// A new editor window that opens `path`, showing an empty document of its
/// kind while it loads, then slide `slide` (1-based) if given.
#[cfg(not(target_family = "wasm"))]
pub fn open_editor_for(path: std::path::PathBuf, slide: Option<usize>, cx: &mut App) {
    open_file_window_with(cx, move |editor, window, cx| editor.open_path(path, slide, window, cx));
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::{
        ObservedWindow, PENDING_BOUNDS, PENDING_STATE, PROGRAM_SIZE, WINDOW_BOUNDS_KEY, WINDOW_DISPLAY_KEY, WINDOW_STATE_KEY,
        WindowOs, WindowState, clear_pending_bounds, clear_pending_state, display_for, fit_to_display, observe_window_state,
        outer_target_for_inner_bounds, record_bounds_change, record_state_change,
        remembered_window_state, state_to_keep, window_bounds_for_state, write_window_state,
    };
    use gpui_kit::{Bounds, Pixels, WindowBounds, WindowId, point, px, size};

    static PENDING_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Pure display-selection + restore-bounds + state placement helper (K0233 R6, R7, T4).
    fn place_remembered_window(
        kept_display: Option<&str>,
        saved: (f32, f32, f32, f32),
        state: WindowState,
        os: WindowOs,
        displays: &[(Option<String>, (f32, f32, f32, f32))],
    ) -> Option<(WindowBounds, usize)> {
        let idx = display_for(kept_display, saved, displays).or_else(|| (!displays.is_empty()).then_some(0))?;
        let (x, y, w, h) = fit_to_display(saved, displays[idx].1);
        let restore = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        Some((window_bounds_for_state(restore, state, os), idx))
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    /// GitHub issue #424: the display a remembered window opens on is the one it was on, also where the numbers alone say another (a Mac's count from each display's own corner; Windows' at 150 % beside one at
    /// 100 %); a display that is gone, or bounds kept by a version that did not keep the display, go by the window's middle, and bounds on no display by none (the main one is taken).
    #[test]
    fn issue424_a_remembered_window_opens_on_the_display_it_was_on() {
        let one = |name: &str, r| (Some(name.to_string()), r);
        let mac = [one("a", (0., 25., 1440., 875.)), one("b", (0., 0., 1920., 1080.))];
        assert_eq!(display_for(Some("b"), (100., 100., 900., 600.), &mac), Some(1));
        assert_eq!(display_for(Some("a"), (100., 100., 900., 600.), &mac), Some(0));
        // 1800 x 1080 at 100 %, and on its right 2880 x 1620 at 150 % (1800 / 1.5 = 1200).
        let windows = [one("a", (0., 0., 1800., 1040.)), one("b", (1200., 0., 1920., 1040.))];
        assert_eq!(display_for(Some("b"), (1300., 50., 600., 400.), &windows), Some(1));
        assert_eq!(display_for(None, (2000., 50., 900., 600.), &windows), Some(1));
        assert_eq!(display_for(Some("gone"), (100., 50., 900., 600.), &windows), Some(0));
        assert_eq!(display_for(Some("gone"), (9000., 50., 900., 600.), &windows), None);
        assert_eq!(display_for(None, (100., 50., 900., 600.), &[]), None);
    }

    /// K0191 T50 L1 (R2, R5): dynamic `outer - inner` CSD shadow delta calculation.
    #[test]
    fn k0191_outer_target_for_inner_bounds_handles_csd_insets() {
        // 1. Symmetric CSD insets [20, 20, 20, 20] (e.g. Linux X11/Wayland).
        let outer = rect(30., 60., 1128., 840.);
        let inner = rect(50., 80., 1088., 800.);
        assert_eq!(outer_target_for_inner_bounds(outer, inner, (100., 80., 1000., 700.)), (80., 60., 1040., 740.));

        // 2. Asymmetric insets [left=16, right=24, top=10, bottom=30] -> pad=(40, 40), inset=(16, 10).
        let outer_asym = rect(10., 20., 840., 640.);
        let inner_asym = rect(26., 30., 800., 600.);
        assert_eq!(outer_target_for_inner_bounds(outer_asym, inner_asym, (100., 80., 1000., 700.)), (84., 70., 1040., 740.));

        // 3. No insets (macOS, Windows, maximized, tiled): outer == inner.
        let flat = rect(100., 80., 900., 650.);
        assert_eq!(outer_target_for_inner_bounds(flat, flat, (100., 80., 1000., 700.)), (100., 80., 1000., 700.));

        // 4. Work-area clamping (e.g. display width 1200, client overflows right edge) then outer conversion.
        let fitted = fit_to_display((400., 80., 1000., 700.), (0., 0., 1200., 900.));
        assert_eq!(fitted, (200., 80., 1000., 700.));
        assert_eq!(outer_target_for_inner_bounds(outer, inner, fitted), (180., 60., 1040., 740.));

        // 5. High DPI logical coordinates (scale_factor 1.25 / 1.5 / 2.0): fractional logical insets stay exact.
        let outer_hi = rect(24., 48., 832., 632.);
        let inner_hi = rect(40., 64., 800., 600.);
        assert_eq!(outer_target_for_inner_bounds(outer_hi, inner_hi, (100., 80., 1000., 700.)), (84., 64., 1032., 732.));

        // 6. Abnormal negative delta (inner > outer): clamps to 0 without panicking.
        let small_outer = rect(50., 80., 800., 600.);
        let big_inner = rect(30., 60., 840., 640.);
        assert_eq!(outer_target_for_inner_bounds(small_outer, big_inner, (100., 80., 1000., 700.)), (100., 80., 1000., 700.));
    }

    /// K0191 T50 L2 (R1, R3, R4): initial CSD expansion does not trigger a pending save, `PROGRAM_SIZE` matches inner target,
    /// and a genuine user resize queues `PENDING_BOUNDS`.
    #[test]
    fn k0191_bounds_observation_ignores_csd_expansion_and_matches_inner_program_size() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_pending_bounds();
        clear_pending_state();
        if let Ok(mut p) = PROGRAM_SIZE.lock() {
            *p = None;
        }
        let this = WindowId::from(1u64);
        let initial = rect(100., 80., 1000., 700.);

        // 1. After CSD shadow expands outer to 1040x740, inner remains (100, 80, 1000, 700) == initial -> ignored.
        assert!(!record_bounds_change(this, rect(100., 80., 1000., 700.), initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());

        // 1b. Transient X11 state (inset set just before WM expands outer -> inner briefly 960x660, then back to initial 1000x700)
        // must cancel the stale pending save instead of flushing 960x660 after BOUNDS_QUIET.
        assert!(record_bounds_change(this, rect(100., 80., 960., 660.), initial, None));
        assert_eq!(*PENDING_BOUNDS.lock().unwrap(), Some(((100, 80, 960, 660), None)));
        assert!(!record_bounds_change(this, rect(100., 80., 1000., 700.), initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());

        // 2. Programmatic resize (start -> document) stores inner target (1000, 700) in PROGRAM_SIZE; matching event is ignored and clears PROGRAM_SIZE.
        let start_initial = rect(100., 80., 1088., 800.);
        *PROGRAM_SIZE.lock().unwrap() = Some((this, (1000, 700)));
        // (Another window the person makes that size is the person's change, #424.)
        assert!(record_bounds_change(WindowId::from(2u64), rect(100., 80., 1000., 700.), start_initial, None));
        clear_pending_bounds();
        assert!(!record_bounds_change(this, rect(100., 80., 1000., 700.), start_initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());
        assert!(PROGRAM_SIZE.lock().unwrap().is_none());

        // 3. Genuine user resize to inner (100, 80, 1100, 750) -> queued in PENDING_BOUNDS.
        assert!(record_bounds_change(this, rect(100., 80., 1100., 750.), initial, None));
        assert_eq!(*PENDING_BOUNDS.lock().unwrap(), Some(((100, 80, 1100, 750), None)));

        clear_pending_bounds();
    }

    /// K0233 T1 (R1, R3, R4, R5, R13, R13b): every window presentation state maps to the expected persisted `WindowState`.
    #[test]
    fn k0233_state_kept_for_every_window_state() {
        let b = rect(100., 80., 1000., 700.);
        // (label, inner_wb, is_maximized, is_fullscreen, is_visible, last_visible, want_observed, want_state)
        let table = [
            ("normal", WindowBounds::Windowed(b), false, false, true, WindowState::Normal, ObservedWindow::Normal, WindowState::Normal),
            ("unmaximize -> normal", WindowBounds::Windowed(b), false, false, true, WindowState::Maximized, ObservedWindow::Normal, WindowState::Normal),
            ("win/linux maximize", WindowBounds::Maximized(b), true, false, true, WindowState::Normal, ObservedWindow::Maximized, WindowState::Maximized),
            ("macOS zoom (Windowed + is_maximized)", WindowBounds::Windowed(b), true, false, true, WindowState::Normal, ObservedWindow::Maximized, WindowState::Maximized),
            ("macOS fullscreen", WindowBounds::Fullscreen(b), false, true, true, WindowState::Normal, ObservedWindow::Fullscreen, WindowState::Maximized),
            ("fullscreen flag only", WindowBounds::Windowed(b), false, true, true, WindowState::Normal, ObservedWindow::Fullscreen, WindowState::Maximized),
            ("snapped / tiled -> normal", WindowBounds::Windowed(rect(0., 0., 960., 1032.)), false, false, true, WindowState::Maximized, ObservedWindow::Normal, WindowState::Normal),
            ("minimized after maximized -> keep maximized (R13b)", WindowBounds::Windowed(b), false, false, false, WindowState::Maximized, ObservedWindow::Minimized, WindowState::Maximized),
            ("minimized after normal -> keep normal (R13b)", WindowBounds::Windowed(b), false, false, false, WindowState::Normal, ObservedWindow::Minimized, WindowState::Normal),
        ];
        for (label, wb, max, fs, vis, last, want_obs, want_state) in table {
            let obs = observe_window_state(wb, max, fs, vis);
            assert_eq!(obs, want_obs, "{label}: observed");
            assert_eq!(state_to_keep(obs, last), want_state, "{label}: state_to_keep");
        }
    }

    /// K0233 T2 (R4, Q1=(a)): persisted `Maximized` opens as `WindowBounds::Maximized` on every OS and never `Fullscreen`.
    #[test]
    fn k0233_next_window_is_maximized_never_fullscreen() {
        let restore = rect(120., 90., 1000., 700.);
        for os in [WindowOs::Windows, WindowOs::Mac, WindowOs::Linux] {
            let max_wb = window_bounds_for_state(restore, WindowState::Maximized, os);
            assert_eq!(max_wb, WindowBounds::Maximized(restore), "{os:?}: maximized");
            assert!(!matches!(max_wb, WindowBounds::Fullscreen(_)), "{os:?}: never fullscreen");
            let norm_wb = window_bounds_for_state(restore, WindowState::Normal, os);
            assert_eq!(norm_wb, WindowBounds::Windowed(restore), "{os:?}: normal");
        }
    }

    /// K0233 T3 (R10, R16): missing or malformed `app.window-state` values fall back to `Normal`.
    #[test]
    fn k0233_state_setting_broken_values_are_normal() {
        assert_eq!(WindowState::parse(None), WindowState::Normal);
        assert_eq!(WindowState::parse(Some("normal")), WindowState::Normal);
        assert_eq!(WindowState::parse(Some("maximized")), WindowState::Maximized);
        for broken in ["Maximized", "", "2", "maximized ", " maximized", "fullscreen", "minimized"] {
            assert_eq!(WindowState::parse(Some(broken)), WindowState::Normal, "broken {broken:?}");
        }
        assert_eq!(WindowState::Normal.as_str(), "normal");
        assert_eq!(WindowState::Maximized.as_str(), "maximized");
    }

    /// K0233 T4 (R6, R7): maximized window opens on the remembered display (or primary when disconnected),
    /// with restore bounds fitted to that display's work area.
    #[test]
    fn k0233_maximized_on_the_kept_display() {
        let one = |name: &str, r| (Some(name.to_string()), r);
        let displays = [one("disp-1", (0., 0., 1920., 1040.)), one("disp-2", (1920., 0., 1360., 720.))];
        // 1. Primary display kept.
        let (wb, idx) = place_remembered_window(Some("disp-1"), (100., 80., 1000., 700.), WindowState::Maximized, WindowOs::Windows, &displays).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(wb, WindowBounds::Maximized(rect(100., 80., 1000., 700.)));
        // 2. Second (smaller) display kept: restore bounds are fitted into disp-2's work area (1360x720).
        let (wb, idx) = place_remembered_window(Some("disp-2"), (2000., 50., 1500., 900.), WindowState::Maximized, WindowOs::Mac, &displays).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(wb, WindowBounds::Maximized(rect(1920., 0., 1360., 720.)));
        // 3. Kept display disconnected (only disp-1 remains): falls back to primary (index 0) and fits restore bounds.
        let single = [one("disp-1", (0., 0., 1600., 900.))];
        let (wb, idx) = place_remembered_window(Some("disp-2"), (2000., 50., 1000., 700.), WindowState::Maximized, WindowOs::Windows, &single).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(wb, WindowBounds::Maximized(rect(600., 50., 1000., 700.)));
        // 4. No displays -> None.
        assert!(place_remembered_window(Some("disp-1"), (100., 80., 1000., 700.), WindowState::Maximized, WindowOs::Linux, &[]).is_none());
    }

    /// K0233 T5 (R3, R15): maximizing queues `PENDING_STATE` without disturbing `PENDING_BOUNDS` or restore bounds,
    /// and minimizing queues neither.
    #[test]
    fn k0233_maximize_keeps_the_restore_bounds() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear_pending_bounds();
        clear_pending_state();
        let this = WindowId::from(1u64);
        let initial = rect(100., 80., 1000., 700.);
        let mut last_visible = WindowState::Normal;

        // Maximizing without moving normal bounds leaves PENDING_BOUNDS empty and queues Maximized in PENDING_STATE.
        assert!(!record_bounds_change(this, initial, initial, Some("d1".into())));
        assert!(record_state_change(ObservedWindow::Maximized, &mut last_visible, Some("d1".into())));
        assert_eq!(last_visible, WindowState::Maximized);
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());
        assert_eq!(*PENDING_STATE.lock().unwrap(), Some((WindowState::Maximized, Some("d1".into()))));

        // Duplicate Maximized notification does not re-dirty.
        assert!(!record_state_change(ObservedWindow::Maximized, &mut last_visible, Some("d1".into())));

        // Minimizing from Maximized does not change `last_visible` or overwrite PENDING_STATE (R13b).
        assert!(!record_state_change(ObservedWindow::Minimized, &mut last_visible, Some("d1".into())));
        assert_eq!(last_visible, WindowState::Maximized);
        assert_eq!(*PENDING_STATE.lock().unwrap(), Some((WindowState::Maximized, Some("d1".into()))));

        // Restoring to Normal queues Normal while PENDING_BOUNDS stays untouched if bounds == initial.
        assert!(record_state_change(ObservedWindow::Normal, &mut last_visible, Some("d1".into())));
        assert_eq!(last_visible, WindowState::Normal);
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());
        assert_eq!(*PENDING_STATE.lock().unwrap(), Some((WindowState::Normal, Some("d1".into()))));

        clear_pending_bounds();
        clear_pending_state();
    }

    /// K0233 T6 (R14): with two windows A (Normal) and B (Maximized), whichever closes last determines the saved state.
    #[test]
    fn k0233_last_closed_window_decides_the_state() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ibis_office_base::settings::use_memory_only();
        // Close B (Maximized), then A (Normal) -> Normal wins.
        write_window_state(state_to_keep(ObservedWindow::Maximized, WindowState::Maximized));
        write_window_state(state_to_keep(ObservedWindow::Normal, WindowState::Normal));
        assert_eq!(remembered_window_state(), WindowState::Normal);

        // Close A (Normal), then B (Maximized) -> Maximized wins.
        write_window_state(state_to_keep(ObservedWindow::Normal, WindowState::Normal));
        write_window_state(state_to_keep(ObservedWindow::Maximized, WindowState::Maximized));
        assert_eq!(remembered_window_state(), WindowState::Maximized);

        crate::settings::remove(WINDOW_STATE_KEY);
    }

    /// K0233 T12 (R10, R11): writing `app.window-state` leaves `app.window-bounds`, `app.window-display`,
    /// and unrelated settings completely untouched.
    #[test]
    fn k0233_state_write_leaves_other_settings() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ibis_office_base::settings::use_memory_only();
        crate::settings::set(WINDOW_BOUNDS_KEY, "110,90,1111,777");
        crate::settings::set(WINDOW_DISPLAY_KEY, "disp-keep");
        crate::settings::set("app.language", "ja");
        crate::settings::remove(WINDOW_STATE_KEY);

        // Missing state key (0.8.11 settings) reads as Normal.
        assert_eq!(remembered_window_state(), WindowState::Normal);

        write_window_state(WindowState::Maximized);
        assert_eq!(remembered_window_state(), WindowState::Maximized);
        assert_eq!(crate::settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some("110,90,1111,777"));
        assert_eq!(crate::settings::get(WINDOW_DISPLAY_KEY).as_deref(), Some("disp-keep"));
        assert_eq!(crate::settings::get("app.language").as_deref(), Some("ja"));

        write_window_state(WindowState::Normal);
        assert_eq!(remembered_window_state(), WindowState::Normal);
        assert_eq!(crate::settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some("110,90,1111,777"));
        assert_eq!(crate::settings::get(WINDOW_DISPLAY_KEY).as_deref(), Some("disp-keep"));
        assert_eq!(crate::settings::get("app.language").as_deref(), Some("ja"));

        crate::settings::remove(WINDOW_STATE_KEY);
    }

    /// K0214 Q28 / Q29 (T20 / T21): detached window placement keeps source size, respects grab offset,
    /// clamps corners and off-screen drops inside the usable work area, and picks the target display
    /// on multi-display setups (including different scales / origins).
    #[test]
    fn k0214_q28_q29_place_detached_window_clamps_single_and_multi_display() {
        use super::place_detached_window;

        // Single display with top menu bar / bottom taskbar (usable 0, 30, 1920, 1010).
        let single = [(0., 30., 1920., 1010.)];
        // Center drop: placed at drop - grab_offset, preserving source size 900x650.
        let (placed, idx) = place_detached_window((500., 300.), (80., 16.), (900., 650.), &single).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(placed, (420., 284., 900., 650.));

        // Bottom-right corner drop (Q28): right/bottom stay inside usable work area.
        let (corner, idx) = place_detached_window((1910., 1030.), (40., 16.), (900., 650.), &single).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(corner, (1020., 390., 900., 650.));
        assert!(corner.0 + corner.2 <= 1920. && corner.1 + corner.3 <= 1040.);

        // Off-screen negative & far-right drops (Q28): clamped inside visible area.
        let (neg, idx) = place_detached_window((-200., -50.), (40., 16.), (900., 650.), &single).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(neg, (0., 30., 900., 650.));
        let (far, idx) = place_detached_window((4000., 2000.), (40., 16.), (900., 650.), &single).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(far, (1020., 390., 900., 650.));

        // Multi-display (Q29): primary 100% (0..1920x1040) + secondary 150% logical (1920..3200 x 0..720).
        let dual = [(0., 0., 1920., 1040.), (1920., 0., 1280., 720.)];
        // Drop onto secondary display: picks display 1 and fits oversized 1400x800 source window into 1280x720.
        let (on_second, idx) = place_detached_window((2400., 200.), (100., 16.), (1400., 800.), &dual).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(on_second, (1920., 0., 1280., 720.));

        // Drop right of secondary display: nearest display is display 1, x clamped to 2400 and y = 100 - 16 = 84.
        let (near_second, idx) = place_detached_window((3500., 100.), (50., 16.), (800., 500.), &dual).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(near_second, (2400., 84., 800., 500.));

        // Empty displays or non-finite inputs safely return None.
        assert!(place_detached_window((100., 100.), (0., 0.), (800., 600.), &[]).is_none());
        assert!(place_detached_window((f32::NAN, 100.), (0., 0.), (800., 600.), &single).is_none());
    }
}
