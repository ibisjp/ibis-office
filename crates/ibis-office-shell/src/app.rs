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
    let mut asking = false;
    for handle in cx.windows() {
        let Some(root) = handle.downcast::<Root>() else { continue };
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten();
        let Some(editor) = editor else { continue };
        // A window that may close goes now; one that may not has opened the question.
        // (a window with the question is brought to the front, one after another, issue #201)
        let close = handle.update(cx, |_, window, cx| editor.update(cx, |editor, cx| editor.window_should_close(window, cx))).unwrap_or(true);
        if close {
            let _ = handle.update(cx, |_, window, cx| close_editor_window(editor.read(cx).has_document, window, cx));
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
        if let Some(handle)=existing{crate::front::bring_to_front(cx,Some(handle));return;}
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

/// Where a new document window opens from the window in front: a step right of and below it, `new_size` large (the settings' size, K0191) and shown as it is (a maximised one gives a maximised one); `Absent` when no window is in
/// front, or the one in front is a start window (those open where the last document window was, GitHub issue #353); `Busy` when the window in front cannot be asked now (see `FrontBounds::Busy`).
#[cfg(not(target_family = "wasm"))]
fn bounds_from_front_window(cx: &mut App, new_size: (f32, f32)) -> FrontBounds {
    use crate::window_cascade::{BaseState, Placement};
    let Some(front) = cx.active_window() else { return FrontBounds::Absent };
    if cx.try_global::<StartWindows>().is_some_and(|s| s.0.values().any(|(w, start)| *start && *w == front)) {
        return FrontBounds::Absent;
    }
    let Ok((base, state, scale, on)) = front.update(cx, |_, window, cx| {
        let (bounds, state) = match window.inner_window_bounds() {
            WindowBounds::Windowed(b) => (b, BaseState::Windowed),
            WindowBounds::Maximized(b) => (b, BaseState::Maximized),
            WindowBounds::Fullscreen(b) => (b, BaseState::Fullscreen),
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
        Placement::Fullscreen(r) => WindowBounds::Fullscreen(make(r)),
    };
    FrontBounds::Placed(bounds, Some(display.id()))
}

/// The key of the size and place of the last window that showed a file in the app's settings: `x,y,width,height` in logical pixels.
pub const WINDOW_BOUNDS_KEY: &str = "app.window-bounds";
/// The key of the display that window was on (`PlatformDisplay::uuid`: on Windows made from the display's name, `\\.\DISPLAY2`). It is kept beside the four numbers and not in them: the numbers alone do not say the
/// display (a Mac counts from the corner of the window's own display, and Windows divides by its display's scale), and an older version reads exactly four (GitHub issue #424).
pub const WINDOW_DISPLAY_KEY: &str = "app.window-display";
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
#[cfg(not(target_family = "wasm"))]
static BOUNDS_CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The size a window was just put to by the program (a start window that became a document): its bounds event is not the person's change.
#[cfg(not(target_family = "wasm"))]
static PROGRAM_SIZE: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);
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
fn record_bounds_change(bounds: Bounds<Pixels>, initial: Bounds<Pixels>, display: Option<String>) -> bool {
    let now = rounded(bounds);
    if now == rounded(initial) {
        // Cancel any transient intermediate bounds (e.g. X11 CSD inset applied moments before the WM's ConfigureNotify).
        clear_pending_bounds();
        return false;
    }
    if let Ok(mut program) = PROGRAM_SIZE.lock()
        && *program == Some((now.2, now.3))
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

/// A document window's size or place changed to `bounds`: the window's first place (`initial`) and the program's own resize (`PROGRAM_SIZE`) are not the person's change; any other is kept for the next window once it has stopped.
#[cfg(not(target_family = "wasm"))]
fn note_bounds_changed(bounds: Bounds<Pixels>, initial: Bounds<Pixels>, display: Option<String>, cx: &mut Context<BaseEditor>) {
    if !record_bounds_change(bounds, initial, display) {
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

/// Keep the size and place last changed, if one is waiting (the app quits, or the changing has stopped).
#[cfg(not(target_family = "wasm"))]
pub fn flush_pending_bounds() {
    let pending = PENDING_BOUNDS.lock().ok().and_then(|mut p| p.take());
    if let Some((bounds, display)) = pending {
        write_bounds(bounds, display);
    }
}

#[cfg(not(target_family = "wasm"))]
fn clear_pending_bounds() {
    if let Ok(mut pending) = PENDING_BOUNDS.lock() {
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
#[cfg(not(target_family = "wasm"))]
pub(crate) fn resize_to_document_size(window: &mut Window, cx: &mut App) {
    let inner_wb = window.inner_window_bounds();
    if crate::mobile_os::is_mobile_os() || !matches!(inner_wb, WindowBounds::Windowed(_)) {
        return;
    }
    let (w, h) = document_size(cx);
    let own = plain_bounds(inner_wb);
    let work = window.display(cx).map(|d| d.visible_bounds()).or_else(|| cx.primary_display().map(|d| d.visible_bounds()));
    let rect = |b: Bounds<Pixels>| (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let (x, y, w, h) = match work {
        Some(work) => fit_to_display((f32::from(own.origin.x), f32::from(own.origin.y), w, h), rect(work)),
        None => (f32::from(own.origin.x), f32::from(own.origin.y), w, h),
    };
    if (f32::from(own.size.width) - w).abs() < 0.5 && (f32::from(own.size.height) - h).abs() < 0.5 && (f32::from(own.origin.x) - x).abs() < 0.5 && (f32::from(own.origin.y) - y).abs() < 0.5 {
        return;
    }
    if let Ok(mut program) = PROGRAM_SIZE.lock() {
        *program = Some((w.round() as i32, h.round() as i32));
    }
    let (outer_x, outer_y, outer_w, outer_h) = outer_target_for_window(window, (x, y, w, h));
    window.resize(size(px(outer_w), px(outer_h)));
    if (f32::from(own.origin.x) - x).abs() >= 0.5 || (f32::from(own.origin.y) - y).abs() >= 0.5 {
        window.move_to(point(px(outer_x), px(outer_y)));
    }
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

/// The size, place and display of a window that is about to go are kept for the next one, when it shows a document (not the start window; a maximised or full screen window's are what it returns to).
/// Every way a window closes comes here: the system's close (`on_window_should_close`) and `close_editor_window`.
fn keep_place_of_closing_window(has_document: bool, window: &Window, cx: &App) {
    #[cfg(not(target_family = "wasm"))]
    if has_document && !crate::mobile_os::is_single_window() {
        keep_bounds(plain_bounds(window.inner_window_bounds()), window.display(cx).and_then(|d| display_name(d.as_ref())));
        clear_pending_bounds();
    }
    #[cfg(target_family = "wasm")]
    let _ = (has_document, window, cx);
}

/// The program itself closes an editor's window (the × it draws, ファイル > 閉じる, the answer to the save question, 終了). `Window::remove_window` alone does not call `on_window_should_close`: the × of 0.8.11
/// never kept the window's size (GitHub issue #424). `has_document`: whether the window showed a document (asked before the document was let go).
pub(crate) fn close_editor_window(has_document: bool, window: &mut Window, cx: &App) {
    keep_place_of_closing_window(has_document, window, cx);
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

/// The start window: as wide as its view needs (`START_WINDOW_WIDTH`, from the layout's own widths, K0190) and `START_WINDOW_HEIGHT` high, as far as the work area holds (`window_cascade::start_window_in`), centred on the
/// display of the window in front (else the one the last document window was on, #424, else the main one), and that display. One place for every way to the start view.
fn start_window_bounds(cx: &mut App) -> (Bounds<Pixels>, Option<DisplayId>) {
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
    let (first_bounds, display_id) = from_front.unwrap_or((WindowBounds::Windowed(own.0), own.1));
    let mut options = WindowOptions {
        window_bounds: Some(first_bounds),
        // The bounds are counted on this display. Without it the window goes to the main one, and on Windows bounds outside that one are dropped for the default size too (#424).
        display_id,
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            ..Default::default()
        }),
        // `--background`: the window opens behind, and is not the key window (front.rs).
        focus: !crate::front::background(),
        ..Default::default()
    };
    linux_desktop::identify(&mut options);
    cx.open_window(options, |window, cx| {
        crate::palette::watch(window, cx);
        let view = cx.new(|cx| {
            let mut editor = BaseEditor::new(ibis_doc_model::Presentation::new(), window, cx);
            // A start window takes a document window's size when a document is first shown in it.
            editor.resize_when_loaded = !remember;
            setup(&mut editor, window, cx);
            #[cfg(not(target_family = "wasm"))]
            if !crate::mobile_os::is_mobile_os() {
                let initial = plain_bounds(window.inner_window_bounds());
                cx.observe_window_bounds(window, move |editor, window, cx| {
                    if editor.has_document {
                        let display = window.display(cx).and_then(|d| display_name(d.as_ref()));
                        note_bounds_changed(plain_bounds(window.inner_window_bounds()), initial, display, cx);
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
        // The window's size and place (not maximized or full screen: the bounds it returns to) are kept for the next one when it closes (a window that shows a document, whether it began as the start window or not),
        // and while it is open when its size or place is changed (`note_bounds_changed`).
        window.on_window_should_close(cx, move |window, cx| {
            let closing = editor.update(cx, |editor, cx| editor.window_should_close(window, cx)).unwrap_or(true);
            if closing {
                keep_place_of_closing_window(editor.update(cx, |editor, _| editor.has_document).unwrap_or(false), window, cx);
            }
            closing
        });
        // Root hosts gpui-component's overlays (tooltips, popovers, dialogs).
        cx.new(|cx| Root::new(view, window, cx))
    })
    .expect("failed to open the editor window");
    crate::front::bring_to_front(cx, None);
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

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::{
        PENDING_BOUNDS, PROGRAM_SIZE, clear_pending_bounds, display_for, fit_to_display, outer_target_for_inner_bounds,
        record_bounds_change,
    };
    use gpui_kit::{Bounds, Pixels, point, px, size};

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
        clear_pending_bounds();
        if let Ok(mut p) = PROGRAM_SIZE.lock() {
            *p = None;
        }
        let initial = rect(100., 80., 1000., 700.);

        // 1. After CSD shadow expands outer to 1040x740, inner remains (100, 80, 1000, 700) == initial -> ignored.
        assert!(!record_bounds_change(rect(100., 80., 1000., 700.), initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());

        // 1b. Transient X11 state (inset set just before WM expands outer -> inner briefly 960x660, then back to initial 1000x700)
        // must cancel the stale pending save instead of flushing 960x660 after BOUNDS_QUIET.
        assert!(record_bounds_change(rect(100., 80., 960., 660.), initial, None));
        assert_eq!(*PENDING_BOUNDS.lock().unwrap(), Some(((100, 80, 960, 660), None)));
        assert!(!record_bounds_change(rect(100., 80., 1000., 700.), initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());

        // 2. Programmatic resize (start -> document) stores inner target (1000, 700) in PROGRAM_SIZE; matching event is ignored and clears PROGRAM_SIZE.
        let start_initial = rect(100., 80., 1088., 800.);
        *PROGRAM_SIZE.lock().unwrap() = Some((1000, 700));
        assert!(!record_bounds_change(rect(100., 80., 1000., 700.), start_initial, None));
        assert!(PENDING_BOUNDS.lock().unwrap().is_none());
        assert!(PROGRAM_SIZE.lock().unwrap().is_none());

        // 3. Genuine user resize to inner (100, 80, 1100, 750) -> queued in PENDING_BOUNDS.
        assert!(record_bounds_change(rect(100., 80., 1100., 750.), initial, None));
        assert_eq!(*PENDING_BOUNDS.lock().unwrap(), Some(((100, 80, 1100, 750), None)));

        clear_pending_bounds();
    }
}
