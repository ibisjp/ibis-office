// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0210 (the Dock icon's right-click menu lists the open windows above its other items, the window last in front at the bottom): the scenarios of the design
//! `tasks/doc/test-design/K0210.md` (T1 to T10). What the Dock really shows, whether an item can carry the icon of its file format, and the Spaces are the Mac's own
//! (`tasks/doc/requests/K0210-mac-dock.md`); these scenarios are the part the app decides: which windows, in which order, with which names, and what a choice does.
//!
//! The window operations are the ones that exist (`open_path_or_raise`, `activate_window`, `close_window`). The one thing that does not exist yet is the way to READ the
//! Dock menu the app handed over: the test platform drops `set_dock_menu`. [`dock_entries`] is that one reader, a stub that panics with what it needs (design S0); the
//! implementation fills it in (the test platform keeping the last items, or the function that makes them being called directly), and then removes the `#[ignore]`s.
use super::Scenario;
use gpui_kit::AnyWindowHandle;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0210_t1_windows_are_listed_oldest_foreground_first", t1_order),
        ("shell::k0210_t2_bringing_a_window_to_the_front_moves_it_to_the_bottom", t2_reorder),
        ("shell::k0210_t3_a_new_window_is_at_the_bottom_and_a_closed_one_is_gone", t3_open_and_close),
        ("shell::k0210_t4_no_window_means_no_entries", t4_no_windows),
        ("shell::k0210_t5_an_entry_follows_the_title_of_its_window", t5_titles),
        ("shell::k0210_t6_two_windows_of_one_name_are_two_entries_and_each_raises_its_own", t6_same_name),
        ("shell::k0210_t7_choosing_an_entry_brings_that_window_and_the_app_to_the_front", t7_choose),
        ("shell::k0210_t8_the_entries_are_the_only_items_the_app_adds", t8_only_entries),
        ("shell::k0210_t10_background_start_is_ended_by_choosing_an_entry", t10_background),
    ]
}

/// T9 waits for the user's decision D1 and the Mac's check M2 (whether the Dock draws an item's image): until then an entry has no icon.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0210_t9_an_entry_has_the_icon_of_its_format", t9_icons)]
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"];

/// One entry of the Dock menu: the text, and the name of the icon (`None`: no icon).
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    title: String,
    icon: Option<String>,
}

/// S0: the entries the app's Dock menu has now, from the top: the items `dock_menu::items` makes (what `refresh` hands the system each time the Dock menu is shown). The icon is
/// not there yet (D1, M2): `None`.
fn dock_entries(s: &mut Scenario) -> Vec<Entry> {
    s.with_app(|cx| {
        crate::shell::dock_menu::items(cx)
            .into_iter()
            .filter_map(|item| match item {
                gpui_kit::MenuItem::Action { name, .. } => Some(Entry { title: name.to_string(), icon: None }),
                _ => None,
            })
            .collect()
    })
}

/// S1: choose the entry `index` of the Dock menu, as the system does: the item's action (carrying the document) is run by the handler `dock_menu::install` registers.
fn choose_entry(s: &mut Scenario, index: usize) {
    use crate::shell::dock_menu::ActivateDockWindow;
    s.with_app(|cx| {
        let items = crate::shell::dock_menu::items(cx);
        let gpui_kit::MenuItem::Action { action, .. } = &items[index] else { panic!("item {index} is not an action") };
        let chosen = action.as_any().downcast_ref::<ActivateDockWindow>().expect("the item's action is ActivateDockWindow");
        crate::shell::dock_menu::activate(chosen.document, cx);
    });
    s.settle();
}

fn name_of(file: &str) -> String {
    std::path::Path::new(file).file_name().unwrap().to_string_lossy().into_owned()
}

fn titles(s: &mut Scenario) -> Vec<String> {
    dock_entries(s).into_iter().map(|e| e.title).collect()
}

/// The three windows (the first is the scenario's), the one `last` in front, in the order of the files.
fn three_windows() -> (Scenario, Vec<AnyWindowHandle>) {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open(FILES[0]);
    s.size(1200., 800.);
    for file in &FILES[1..] {
        let path = crate::shell::scenario::fixture(file);
        s.update(|e, w, cx| e.open_path_or_raise(path.clone(), w, cx));
        s.wait(1500);
        s.settle();
    }
    assert_eq!(s.window_count(), 3, "three windows");
    let windows = s.with_app(|cx| cx.windows());
    (s, windows)
}

/// The window of `file` among `windows` (by the file name its editor has).
fn window_of(s: &mut Scenario, windows: &[AnyWindowHandle], file: &str) -> AnyWindowHandle {
    let want = name_of(file);
    for w in windows {
        let w = *w;
        let name = s.with_app(|cx| {
            let root = w.downcast::<gpui_kit::component::Root>()?;
            root.update(cx, |root, _, cx| {
                let editor = root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()?;
                let path = editor.read(cx).file_path()?;
                Some(path.file_name()?.to_string_lossy().into_owned())
            })
            .ok()
            .flatten()
        });
        if name.as_deref() == Some(want.as_str()) {
            return w;
        }
    }
    panic!("no window of {want}");
}

fn front(s: &mut Scenario, windows: &[AnyWindowHandle], file: &str) {
    let w = window_of(s, windows, file);
    s.update_window(w, |window, _| window.activate_window());
    s.settle();
}

/// T1 (R: the one in front last): the windows were brought to the front as docx, xlsx, pptx... then xlsx, docx? The list reads from the oldest in front to the newest.
fn t1_order() {
    let (mut s, windows) = three_windows();
    front(&mut s, &windows, FILES[0]);
    front(&mut s, &windows, FILES[2]);
    front(&mut s, &windows, FILES[1]);
    assert_eq!(titles(&mut s), [name_of(FILES[0]), name_of(FILES[2]), name_of(FILES[1])], "from the least recently in front (top) to the last in front (bottom)");
}

/// T2: bringing the topmost window to the front again puts it at the bottom; the others keep their order.
fn t2_reorder() {
    let (mut s, windows) = three_windows();
    front(&mut s, &windows, FILES[0]);
    front(&mut s, &windows, FILES[2]);
    front(&mut s, &windows, FILES[1]);
    front(&mut s, &windows, FILES[0]);
    assert_eq!(titles(&mut s), [name_of(FILES[2]), name_of(FILES[1]), name_of(FILES[0])]);
}

/// T3: a window opened now is in front: at the bottom. A closed window leaves the list and the others keep their order.
fn t3_open_and_close() {
    let (mut s, windows) = three_windows();
    front(&mut s, &windows, FILES[0]);
    front(&mut s, &windows, FILES[1]);
    let before = titles(&mut s);
    assert_eq!(before.last().map(String::as_str), Some(name_of(FILES[1]).as_str()));
    let doomed = window_of(&mut s, &windows, FILES[2]);
    s.close_window(doomed);
    let after = titles(&mut s);
    assert_eq!(after.len(), 2, "the closed window is gone");
    assert!(!after.contains(&name_of(FILES[2])));
    assert_eq!(after, before.into_iter().filter(|t| *t != name_of(FILES[2])).collect::<Vec<_>>(), "the others keep their order");
}

/// T4: with no window (the Mac's app stays running) there is nothing of the app's in the menu: no entry, no lone separator (the readers drop the separators, so the
/// implementation's own check of "no separator without an entry" is in the design's note N1).
fn t4_no_windows() {
    let (mut s, windows) = three_windows();
    for w in windows {
        s.close_window(w);
    }
    let left = s.window_count();
    let entries = dock_entries(&mut s);
    assert!(entries.is_empty(), "{left} windows are left, the entries are {entries:?}");
}

/// T5: the text of an entry is the window's name, and it follows the name: a new document has a name that is not a file's (one entry), and after Save As the entry has the file's name.
/// (Save As of a new document is not supported by the scenarios yet: a file that is open is saved under another name.)
fn t5_titles() {
    let untitled = {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        s.size(1200., 800.);
        s.type_text("x");
        titles(&mut s)
    };
    assert_eq!(untitled.len(), 1);
    assert!(!untitled[0].contains(".docx"), "a new document has no file's name yet: {untitled:?}");
    let mut s = Scenario::open(FILES[0]);
    s.size(1200., 800.);
    assert_eq!(titles(&mut s), [name_of(FILES[0])]);
    s.save_as("k0210-renamed.docx");
    assert_eq!(titles(&mut s), ["k0210-renamed.docx"], "the entry has the file's name after Save As");
}

/// T6: two windows of one file name are two entries (nothing merges them), and choosing the top one raises that window (the first), not the one that is in front.
fn t6_same_name() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open(FILES[0]);
    s.size(1200., 800.);
    let path = crate::shell::scenario::fixture(FILES[0]);
    // A copy of the file in another folder: another file of the same name.
    let dir = crate::shell::scenario::scenario_dir("k0210_t6");
    std::fs::create_dir_all(dir.join("other")).unwrap();
    let copy = dir.join("other").join(name_of(FILES[0]));
    std::fs::copy(&path, &copy).unwrap();
    s.update(|e, w, cx| e.open_path_or_raise(copy.clone(), w, cx));
    s.wait(1500);
    s.settle();
    assert_eq!(titles(&mut s), [name_of(FILES[0]), name_of(FILES[0])], "two entries of one name");
    let ids = |s: &mut Scenario| s.with_app(|cx| crate::shell::dock_menu::entries(cx).into_iter().map(|(_, id)| id).collect::<Vec<u64>>());
    let before = ids(&mut s);
    assert_ne!(before[0], before[1], "two windows");
    // The entry of the window in front (the bottom one) raises that window: it stays last. The top one raises the first window, which becomes the last.
    choose_entry(&mut s, 1);
    assert_eq!(ids(&mut s), before, "choosing the bottom entry (the second window, in front) changes nothing");
    choose_entry(&mut s, 0);
    let after = ids(&mut s);
    assert_eq!(after.last(), Some(&before[0]), "the top entry's window (the first) is now the last in front: {before:?} -> {after:?}");
    choose_entry(&mut s, 0);
    assert_eq!(ids(&mut s).last(), Some(&before[1]), "and the top one again raises the second");
}

/// T7: choosing an entry brings that window to the front (it becomes the bottom entry) and the app is active.
fn t7_choose() {
    let (mut s, windows) = three_windows();
    front(&mut s, &windows, FILES[0]);
    front(&mut s, &windows, FILES[1]);
    front(&mut s, &windows, FILES[2]);
    let top = titles(&mut s)[0].clone();
    assert_eq!(top, name_of(FILES[0]));
    choose_entry(&mut s, 0);
    assert_eq!(titles(&mut s).last(), Some(&top), "the chosen window is now the last in front");
    assert!(s.with_app(|cx| cx.active_window().is_some()), "the app has an active window");
}

/// T8: the app adds nothing but the windows' entries (the options, Quit and the rest are the system's).
fn t8_only_entries() {
    let (mut s, _) = three_windows();
    assert_eq!(dock_entries(&mut s).len(), 3, "one entry per window, and nothing else");
}

/// T9 (the question: can an entry carry the file format's icon?): where it can, the entries of the three formats have an icon each, three different ones, and a second
/// window of a format has the same icon as the first. Where the Dock cannot show it (the Mac's check M2), the design's decision is no icon at all, and this test is dropped.
fn t9_icons() {
    let (mut s, _) = three_windows();
    let entries = dock_entries(&mut s);
    let icons: Vec<Option<String>> = entries.iter().map(|e| e.icon.clone()).collect();
    assert!(icons.iter().all(|i| i.is_some()), "every entry has an icon: {entries:?}");
    let mut distinct: Vec<_> = icons.iter().flatten().collect();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 3, "a different icon for docx, xlsx and pptx");
}

/// T10: `--background` (the app is not brought forward, `front.rs`) lists the windows too, and choosing an entry is the user's own act: it ends the mode.
fn t10_background() {
    let (mut s, _) = three_windows();
    crate::shell::front::set_background(true);
    assert_eq!(dock_entries(&mut s).len(), 3, "the windows are listed in the background mode");
    choose_entry(&mut s, 0);
    assert!(!crate::shell::front::background(), "choosing an entry from the Dock ends the background mode");
}
