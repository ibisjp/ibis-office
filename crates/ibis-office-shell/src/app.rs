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
        let _ = window.update(cx, |_, window, _| window.activate_window());
        cx.activate(true);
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
        extensions: ibis_formats::Kind::OPENABLE_EXTENSIONS.iter().map(|e| e.to_string()).collect(),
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
    // A Mac's app stays with its last window, unless ⌘Q (or the Dock's 終了) was waiting for the answers to the questions about unsaved work: the last answer ends it (`QUIT_PENDING`).
    if !cx.windows().is_empty() || !(last_window_closed_ends_the_app() || QUIT_PENDING.load(std::sync::atomic::Ordering::Relaxed)) {
        return;
    }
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
            Ok(Some(editor)) => unsaved |= editor.read(cx).is_dirty(),
            Ok(None) => {},
            // A borrowed window must never be mistaken for a clean window.
            Err(_) => unsaved = true,
        }
    }
    if unsaved {
        // The Dock can ask while the app is inactive; bring its save question into view.
        cx.activate(true);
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
    let mut asking = false;
    for handle in cx.windows() {
        let Some(root) = handle.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        let Some(editor) = editor else { continue };
        // A window that may close goes now; one that may not has opened the question.
        // (a window with the question is brought to the front, one after another, issue #201)
        let close = handle.update(cx, |_, window, cx| editor.update(cx, |editor, cx| editor.window_should_close(window, cx))).unwrap_or(true);
        if close {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        } else {
            asking = true;
        }
    }
    // A window that asks goes on asking: the app ends when the last one has closed (a Mac's app would otherwise stay, K0150).
    QUIT_PENDING.store(asking, std::sync::atomic::Ordering::Relaxed);
    if !asking {
        #[cfg(feature = "scenarios")]
        QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(feature = "scenarios"))]
        cx.quit();
    }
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
        if let Some(handle)=existing{let _=handle.update(cx,|_,w,_|w.activate_window());cx.activate(true);return;}
    }
    // A start window is as wide as its view (shell/start_view.rs).
    let width = if document.is_none() { crate::start_view::START_WINDOW_WIDTH } else { 1280. };
    // A start window looks for a newer version (its 「ibisOffice を更新する」 button), whatever the setting says.
    #[cfg(not(target_family = "wasm"))]
    if document.is_none() {
        crate::update::check_for_start_window(cx);
    }
    open_window_sized(width, document.is_some(), false, cx, move |editor, window, cx| {
        if let Some((presentation, name)) = document {
            editor.load(presentation, name, window, cx);
        }
        if let Some(number) = slide {
            editor.show_slide_number(number, window, cx);
        }
    });
}

/// A new editor window, its editor set up by `setup`: a new document, a copy, the same document in another window. With a document window in front it opens a step right of and below it (GitHub issue #353).
pub fn open_window_with(cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_sized(1280., true, true, cx, setup);
}

/// A new editor window for a file that is opened: where the last window was, not a step from the one in front (Word's `Documents.Open` does not move the window it opens: issue #353).
pub fn open_file_window_with(cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_sized(1280., true, false, cx, setup);
}

/// What `bounds_from_front_window` found.
#[cfg(not(target_family = "wasm"))]
enum FrontBounds {
    /// No window is in front, or the one in front is a start window: the new window opens where the last one was.
    Absent,
    /// A step from the window in front (or the work area, as the style says).
    Placed(WindowBounds),
    /// The window in front is being updated (the call comes from its own key, menu or command: the app has lent it out, and asking it for its bounds fails): ask again when the update is over.
    Busy,
}

/// Where a new document window opens from the window in front: a step right of and below it, in its size and shown as it is (a maximised one gives a maximised one); `Absent` when no window is in
/// front, or the one in front is a start window (those open where the last document window was, GitHub issue #353); `Busy` when the window in front cannot be asked now (see `FrontBounds::Busy`).
#[cfg(not(target_family = "wasm"))]
fn bounds_from_front_window(cx: &mut App) -> FrontBounds {
    use crate::window_cascade::{BaseState, Placement};
    let Some(front) = cx.active_window() else { return FrontBounds::Absent };
    if cx.try_global::<StartWindows>().is_some_and(|s| s.0.values().any(|(w, start)| *start && *w == front)) {
        return FrontBounds::Absent;
    }
    let Ok((base, state, scale)) = front.update(cx, |_, window, _| {
        let (bounds, state) = match window.window_bounds() {
            WindowBounds::Windowed(b) => (b, BaseState::Windowed),
            WindowBounds::Maximized(b) => (b, BaseState::Maximized),
            WindowBounds::Fullscreen(b) => (b, BaseState::Fullscreen),
        };
        (bounds, state, window.scale_factor())
    }) else {
        return FrontBounds::Busy;
    };
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (x, y, w, h) = rect(base);
    let (cxm, cym) = (x + w / 2., y + h / 2.);
    let displays = cx.displays();
    let display = displays
        .iter()
        .find(|d| {
            let (dx, dy, dw, dh) = rect(d.visible_bounds());
            cxm >= dx && cxm < dx + dw && cym >= dy && cym < dy + dh
        })
        .cloned()
        .or_else(|| cx.primary_display());
    let Some(display) = display else { return FrontBounds::Absent };
    let work = rect(display.visible_bounds());
    let make = |r: (f32, f32, f32, f32)| Bounds::new(point(px(r.0), px(r.1)), size(px(r.2), px(r.3)));
    FrontBounds::Placed(match crate::window_cascade::placed(crate::window_cascade::cascade_style(), (x, y, w, h), state, work, crate::window_cascade::step_logical(scale)) {
        Placement::Windowed(r) => WindowBounds::Windowed(make(r)),
        Placement::Maximized(r) => WindowBounds::Maximized(make(r)),
        Placement::Fullscreen(r) => WindowBounds::Fullscreen(make(r)),
    })
}

/// The key of the size and place of the last window that showed a file in the app's settings: `x,y,width,height` in logical pixels.
pub(crate) const WINDOW_BOUNDS_KEY: &str = "app.window-bounds";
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

/// The size and place kept for the next window, fitted to the display the window was on (the one holding most of it, else the main one);
/// `None` when none was kept or no display can be asked.
fn remembered_bounds(cx: &App) -> Option<Bounds<Pixels>> {
    let text = crate::settings::get(WINDOW_BOUNDS_KEY)?;
    let v: Vec<f32> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let [x, y, w, h] = v[..] else { return None };
    if ![x, y, w, h].iter().all(|n| n.is_finite()) || w <= 0. || h <= 0. {
        return None;
    }
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (cxm, cym) = (x + w / 2., y + h / 2.);
    let displays = cx.displays();
    let display = displays
        .iter()
        .find(|d| {
            let (dx, dy, dw, dh) = rect(d.visible_bounds());
            cxm >= dx && cxm < dx + dw && cym >= dy && cym < dy + dh
        })
        .cloned()
        .or_else(|| cx.primary_display())?;
    let (x, y, w, h) = fit_to_display((x, y, w, h), rect(display.visible_bounds()));
    Some(Bounds::new(point(px(x), px(y)), size(px(w), px(h))))
}

/// Keep `bounds` as the size and place of the next window.
pub(crate) fn keep_bounds(bounds: Bounds<Pixels>) {
    let f = |v: Pixels| f32::from(v).round() as i32;
    crate::settings::set(WINDOW_BOUNDS_KEY, &format!("{},{},{},{}", f(bounds.origin.x), f(bounds.origin.y), f(bounds.size.width), f(bounds.size.height)));
}

/// A new editor window `width` pixels wide, its editor set up by `setup`. A window that shows a file (`remember`) opens where the last one was,
/// as large as it was (the start window is as wide as its view and centred).
fn open_window_sized(width: f32, remember: bool, cascade: bool, cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    open_window_at(width, remember, cascade, false, cx, setup);
}

/// `open_window_sized`, the one place every way to a new window goes through (⌘N, the menus, the command search, a file the system hands over, the MCP). A window that is to be a step from the one in
/// front needs that window's bounds; when the call comes from the front window's own processing (its key, menu or command) the window is lent out and cannot be asked, so the opening is put off to
/// the end of that update (`cx.defer`: `deferred` says it is the second time) and the bounds are read then (GitHub issue #353, the nested ⌘N). No entry passes bounds of its own.
fn open_window_at(width: f32, remember: bool, cascade: bool, deferred: bool, cx: &mut App, setup: impl FnOnce(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) + 'static) {
    #[cfg(not(target_family = "wasm"))]
    let from_front = if remember && cascade {
        match bounds_from_front_window(cx) {
            FrontBounds::Placed(bounds) => Some(bounds),
            FrontBounds::Absent => None,
            FrontBounds::Busy if !deferred => {
                // limit-ok: it calls itself once, with `deferred` set, which stops the second call from deferring again (depth 2).
                cx.defer(move |cx| open_window_at(width, remember, cascade, true, cx, setup));
                return;
            }
            FrontBounds::Busy => None,
        }
    } else {
        None
    };
    #[cfg(target_family = "wasm")]
    let from_front: Option<WindowBounds> = {
        let _ = (cascade, deferred);
        None
    };
    #[cfg(not(target_family = "wasm"))]
    let remembered = if remember { remembered_bounds(cx) } else { None };
    #[cfg(target_family = "wasm")]
    let remembered: Option<Bounds<Pixels>> = {
        // The browser's window is the page's: nothing is remembered.
        let _ = remember;
        None
    };
    let mut options = WindowOptions {
        window_bounds: Some(from_front.unwrap_or_else(|| WindowBounds::Windowed(remembered.unwrap_or_else(|| Bounds::centered(
            None,
            size(px(width), px(800.)),
            cx,
        ))))),
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    linux_desktop::identify(&mut options);
    cx.open_window(options, |window, cx| {
        crate::palette::watch(window, cx);
        let view = cx.new(|cx| {
            let mut editor = BaseEditor::new(ibis_doc_model::Presentation::new(), window, cx);
            setup(&mut editor, window, cx);
            editor
        });
        let focus = view.read(cx).focus_handle.clone();
        focus.focus(window, cx);
        // The window's close button asks whether to save edits not saved (GitHub issue #27).
        let editor = view.downgrade();
        // The window's size and place (not maximized or full screen: the bounds it returns to) are kept for the next one when it closes.
        window.on_window_should_close(cx, move |window, cx| {
            let closing = editor.update(cx, |editor, cx| editor.window_should_close(window, cx)).unwrap_or(true);
            #[cfg(not(target_family = "wasm"))]
            if closing && remember && editor.update(cx, |editor, _| editor.has_document).unwrap_or(false) {
                match window.window_bounds() {
                    WindowBounds::Windowed(bounds) => keep_bounds(bounds),
                    WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => keep_bounds(bounds),
                }
            }
            closing
        });
        // Root hosts gpui-component's overlays (tooltips, popovers, dialogs).
        cx.new(|cx| Root::new(view, window, cx))
    })
    .expect("failed to open the editor window");
    cx.activate(true);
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

#[cfg(not(target_family = "wasm"))]
fn open_path_with(path: std::path::PathBuf, cascade: bool, cx: &mut App) {
    // A file already open is not opened again (each window edits its own copy in memory, and saving one would
    // overwrite the other): its window comes to the front.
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
