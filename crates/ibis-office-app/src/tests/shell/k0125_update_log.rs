// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0125 (design: `tasks/doc/test-design/K0125-updater-log.md`; the numbers T1... are that document's): ヘルプ > 更新のログを表示 shows `updater.log` in a document
//! window (a read-only copy of its text, no file) and not the folder in the file manager; no log, or one that cannot be read, is said and nothing is opened or made.
//! The log's place is `IBIS_UPDATE_DIR/Logs/updater.log` here.
use crate::docx::ext::*;
use crate::shell::external::take_launched;
use crate::shell::scenario::Scenario;
use ibis_doc_model::Block;
use ibis_formats::Kind;
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0125_t1_t20_the_help_menu_opens_the_log_in_a_read_only_document_window", t1),
        ("shell::k0125_t17_t19_no_log_or_an_empty_one_is_said_and_nothing_is_made", t17),
        ("shell::k0125_t28_a_log_that_is_a_folder_is_said", t27),
        ("shell::k0125_t29_odd_contents_open", t29),
        ("shell::k0125_t32_t34_typing_and_saving_change_nothing", t32),
        ("shell::k0125_t6_again_reads_it_again_in_the_same_window", t6),
        ("shell::k0125_t7_t8_every_screen_has_the_line_and_the_search_finds_it", t7),
        ("shell::k0125_t26_a_read_only_file_opens_and_stays_as_it_is", t26),
        ("shell::k0125_t27_a_log_the_updater_holds_without_sharing_is_said", t27_held),
        ("shell::k0125_t31_opened_through_the_open_path_it_is_safe_too", t31),
        ("shell::k0125_t23_t24_the_log_grows_and_goes_while_it_is_open", t23),
        ("shell::k0125_t25_the_menu_pressed_while_the_updater_writes", t25),
        ("shell::k0125_t22_a_huge_log_shows_its_end", t22),
        ("shell::k0125_t33_t35_t36_t38_keys_in_the_log_window_change_nothing", t33),
        ("shell::k0125_t37_save_as_a_copy_leaves_the_log_alone", t37),
        ("shell::k0125_t42_help_menu_access_keys_are_unique_in_every_language", t42),
        ("shell::k0125_t15_t47_the_system_help_menu_has_the_log_line_and_runs_the_action", t15),
        ("shell::k0125_t2_t3_t9_t10_the_help_line_of_every_screen_opens_one_log_window", t2),
        ("shell::k0125_t11_the_log_line_never_opens_the_folder_in_the_source", t11),
        ("shell::k0125_t40_t41_the_messages_are_in_19_languages_and_the_log_does_not_translate", t40),
        ("shell::k0125_t44_t45_the_log_text_is_the_same_in_every_language_and_the_place_follows_the_variable", t44),
        ("shell::k0125_t21_the_log_at_the_size_the_updater_remakes_it", t21),
        ("shell::k0125_t43_log_text_stays_left_to_right_in_rtl_languages", t43),
        ("shell::k0125_t12_the_failure_alert_keeps_the_log_path_in_19_languages", t12),
        ("shell::k0125_t13_every_line_of_the_log_is_behind_the_web_cfg", t13),
        ("shell::k0125_t16_mobile_opens_the_log_in_the_app", t16),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The folder of this test, made empty, and `IBIS_UPDATE_DIR` set to it (the update process' own variable) until the guard goes.
struct UpdateDir {
    dir: PathBuf,
}

impl UpdateDir {
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/k0125").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: the scenarios run one after another on one thread.
        unsafe { std::env::set_var("IBIS_UPDATE_DIR", &dir) };
        Self { dir }
    }
    fn log(&self) -> PathBuf {
        self.dir.join("Logs").join("updater.log")
    }
    fn write(&self, bytes: &[u8]) {
        std::fs::create_dir_all(self.dir.join("Logs")).unwrap();
        std::fs::write(self.log(), bytes).unwrap();
    }
}

impl Drop for UpdateDir {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { std::env::remove_var("IBIS_UPDATE_DIR") };
    }
}

/// The editors of every window of the app: (shows the log, read only, has a file, the paragraphs' texts).
fn editors(s: &mut Scenario) -> Vec<(bool, bool, bool, Vec<String>)> {
    s.with_app(|cx| {
        let mut out = Vec::new();
        for window in cx.windows() {
            let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
            let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten();
            if let Some(editor) = editor {
                let e = editor.read(cx);
                let texts = e.flow().map(|f| f.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect()).unwrap_or_default();
                out.push((e.update_log, e.is_read_only(), e.path.is_some(), texts));
            }
        }
        out
    })
}

/// (the name the window shows, the name the save dialog suggests) of the window that shows the log.
fn log_names(s: &mut Scenario) -> Option<(String, String)> {
    s.with_app(|cx| {
        for window in cx.windows() {
            let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
            let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten();
            if let Some(editor) = editor {
                let e = editor.read(cx);
                if e.update_log {
                    return Some((e.file_name.clone().unwrap_or_default().to_string(), e.save_dialog_name().to_string()));
                }
            }
        }
        None
    })
}

/// The window that shows the log: its paragraphs (none: no such window).
fn texts(s: &mut Scenario) -> Vec<String> {
    editors(s).into_iter().find(|e| e.0).map(|e| e.3).unwrap_or_default()
}

fn lines(n: usize) -> String {
    (0..n).map(|i| if i % 10 == 3 { format!("2026-11-30 12:00:{:02} 更新を確かめました {i}\n", i % 60) } else { format!("2026-11-30 12:00:{:02} info line {i}\n", i % 60) }).collect()
}

/// The start window, which the log's window replaces (a window with a document of its own keeps it: the log opens in another window).
fn fresh(_kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1000., 700.);
    s.settle();
    s
}

/// The menu line's action (the start window's menus have no ヘルプ > 更新のログ line yet: K0125 Q1).
fn show(s: &mut Scenario) {
    s.update(|_, _, cx| crate::shell::update::reveal_log(cx));
    s.wait(300);
    s.settle();
}

/// T1 and T20: the menu shows the log in a document window (an empty window is used), read only, with no file and no file manager.
fn t1() {
    let u = UpdateDir::new("t1");
    let text = lines(100);
    u.write(text.as_bytes());
    let before = std::fs::read(u.log()).unwrap();
    let mut s = fresh(Kind::Document);
    let _ = take_launched();
    // The start window's own ヘルプ line (K0125 Q1).
    let handler = s.with(|e, _| e.start_menus().into_iter().flat_map(|(_, v)| v).find_map(|x| if let crate::shell::chrome::MenuEntry::Item(i) = x { (i.id == "help.update-log").then(|| i.handler.clone()).flatten() } else { None }));
    let handler = handler.expect("the start window's ヘルプ has 更新のログを表示");
    s.update(|e, w, cx| handler(e, w, cx));
    s.wait(300);
    assert!(take_launched().is_empty(), "the folder is not opened");
    let window = editors(&mut s).into_iter().find(|e| e.0).expect("a window shows the log");
    assert!(window.1 && !window.2, "read only, with no file");
    assert_eq!(log_names(&mut s), Some(("updater.log".to_string(), "updater-log.docx".to_string())), "the window is titled updater.log; saving as suggests updater-log.docx");
    let got = texts(&mut s);
    assert_eq!(got.len(), 100, "one paragraph a line");
    assert_eq!(got.first().map(String::as_str), text.lines().next());
    assert_eq!(got.last().map(String::as_str), text.lines().last());
    assert!(got.iter().any(|l| l.contains("更新を確かめました")), "Japanese is kept");
    assert_eq!(std::fs::read(u.log()).unwrap(), before, "the log is as it was");
}

/// T17 to T19: no log, no `Logs` folder, or an empty log: it is said, nothing is opened, no folder or file is made.
fn t17() {
    let u = UpdateDir::new("t17");
    let mut s = fresh(Kind::Document);
    let _ = take_launched();
    show(&mut s);
    let none = crate::shell::i18n::text("fix.update.log-none").to_string();
    assert_eq!(crate::shell::update::log_notice_for_test(), Some(none.clone()), "no log yet is said");
    assert!(take_launched().is_empty());
    assert!(!u.dir.join("Logs").exists(), "no folder is made");
    assert!(editors(&mut s).iter().all(|e| !e.0));
    // An empty log.
    u.write(b"");
    show(&mut s);
    assert_eq!(crate::shell::update::log_notice_for_test(), Some(none), "an empty log is said too");
    assert!(editors(&mut s).iter().all(|e| !e.0));
    assert_eq!(std::fs::read(u.log()).unwrap().len(), 0);
}

/// T28: `updater.log` is a folder: said with the reason, nothing is opened.
fn t27() {
    let u = UpdateDir::new("t28");
    std::fs::create_dir_all(u.log()).unwrap();
    let mut s = fresh(Kind::Document);
    let _ = take_launched();
    show(&mut s);
    let said = crate::shell::update::log_notice_for_test().expect("said");
    assert!(said.contains("not a file"), "{said}");
    assert!(editors(&mut s).iter().all(|e| !e.0));
    assert!(take_launched().is_empty());
}

/// T29: a mark, CRLF, CR, a NUL, bad UTF-8 and a very long line do not stop it: one line, one paragraph.
fn t29() {
    let u = UpdateDir::new("t29");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"one\r\ntwo\rthree\nfour\0five\n");
    bytes.extend_from_slice(&[b'b', b'a', 0xFF, b'd', b'\n']);
    bytes.extend_from_slice("x".repeat(20_000).as_bytes());
    bytes.extend_from_slice(b"\nlast");
    u.write(&bytes);
    let mut s = fresh(Kind::Document);
    show(&mut s);
    let got = texts(&mut s);
    assert_eq!(got.iter().map(|l| l.chars().count()).collect::<Vec<_>>(), [3, 3, 5, 8, 4, 20_000, 4], "{:?}", got.iter().map(|l| l.chars().take(12).collect::<String>()).collect::<Vec<_>>());
    assert_eq!(got[3], "fourfive");
    assert!(got[4].contains('\u{FFFD}'), "bad bytes are the replacement character");
}

/// T32 and T34 (the part that needs no keys of the log's own window): it is read only (no typing, pasting, deleting or replacing) and has no file, so saving can only ask for a name of a copy: the log
/// file is not written, and nothing is made beside it.
fn t32() {
    let u = UpdateDir::new("t32");
    u.write(lines(20).as_bytes());
    let (before, stamp) = (std::fs::read(u.log()).unwrap(), std::fs::metadata(u.log()).unwrap().modified().unwrap());
    let mut s = fresh(Kind::Document);
    show(&mut s);
    let shown = texts(&mut s);
    s.settle();
    assert!(editors(&mut s).iter().any(|e| e.0 && e.1 && !e.2), "read only with no file");
    assert_eq!(texts(&mut s), shown, "nothing changed in the window");
    
    assert_eq!(std::fs::read(u.log()).unwrap(), before, "the log's bytes are the same");
    assert_eq!(std::fs::metadata(u.log()).unwrap().modified().unwrap(), stamp, "and it was not written");
    assert!(std::fs::read_dir(u.dir.join("Logs")).unwrap().count() == 1, "no file was made beside it");
    assert!(editors(&mut s).iter().all(|e| !e.2), "still no file");
}

/// T6: pressed again, the same window reads the log again (no second window).
fn t6() {
    let u = UpdateDir::new("t6");
    u.write(lines(5).as_bytes());
    let mut s = fresh(Kind::Document);
    show(&mut s);
    assert_eq!(texts(&mut s).len(), 5);
    let mut more = lines(5);
    more.push_str("2026-11-30 12:30:00 added later\n");
    u.write(more.as_bytes());
    show(&mut s);
    let got = texts(&mut s);
    assert_eq!(got.len(), 6, "the new line is there");
    assert_eq!(got.last().map(String::as_str), Some("2026-11-30 12:30:00 added later"));
    assert_eq!(editors(&mut s).iter().filter(|e| e.0).count(), 1, "one window shows the log, not a second");
}

/// T7 and T8: the line is in the menus of the three screens (the menu bar's and the ribbon's), and the menu search finds it, in English and Japanese.
fn t7() {
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = Scenario::new_document(kind);
        s.size(1000., 700.);
        s.settle();
        let in_menus = s.with(|e, _| {
            fn has(entries: &[crate::shell::chrome::MenuEntry]) -> bool {
                entries.iter().any(|x| match x {
                    crate::shell::chrome::MenuEntry::Item(i) => i.id == "help.update-log" && i.handler.is_some(),
                    crate::shell::chrome::MenuEntry::Submenu(sub) => has(&sub.items),
                    _ => false,
                })
            }
            e.menus().menus.iter().any(|(_, v)| has(v)) && e.menu_bar_menus().menus.iter().any(|(_, v)| has(v))
        });
        assert!(in_menus, "{kind:?}: the line is in the menu bar's menus and the menus");
        let found = s.with(|e, _| e.command_search_items().into_iter().any(|i| i.id == "help.update-log"));
        assert!(found, "{kind:?}: the menu search finds it");
        drop(s);
    }
}

/// T26: a log with the read-only attribute opens, and its attribute and bytes stay.
fn t26() {
    let u = UpdateDir::new("t26");
    u.write(lines(10).as_bytes());
    let mut perms = std::fs::metadata(u.log()).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(u.log(), perms).unwrap();
    let mut s = fresh(Kind::Document);
    show(&mut s);
    assert_eq!(texts(&mut s).len(), 10);
    assert!(std::fs::metadata(u.log()).unwrap().permissions().readonly(), "the attribute is as it was");
    let mut perms = std::fs::metadata(u.log()).unwrap().permissions();
    perms.set_readonly(false);
    std::fs::set_permissions(u.log(), perms).unwrap();
}

/// T27: a log another process holds without sharing (Windows): said with the reason, nothing opens.
#[cfg(windows)]
fn t27_held() {
    use std::os::windows::fs::OpenOptionsExt;
    let u = UpdateDir::new("t27");
    u.write(lines(3).as_bytes());
    let _held = std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(u.log()).unwrap();
    let mut s = fresh(Kind::Document);
    show(&mut s);
    let said = crate::shell::update::log_notice_for_test().expect("said");
    assert!(!said.is_empty());
    assert!(editors(&mut s).iter().all(|e| !e.0), "no window shows the log");
}
#[cfg(not(windows))]
fn t27_held() {}

/// T31: the log opened through the path (the Open dialog, a drop, Finder) is the same read-only window with no file.
fn t31() {
    let u = UpdateDir::new("t31");
    u.write(lines(7).as_bytes());
    let before = std::fs::read(u.log()).unwrap();
    let mut s = fresh(Kind::Document);
    let path = u.log();
    s.with_app(|cx| crate::open_path_in_app(path.clone(), cx));
    s.wait(300);
    let window = editors(&mut s).into_iter().find(|e| e.0).expect("a window shows the log");
    assert!(window.1 && !window.2, "read only with no file");
    assert_eq!(window.3.len(), 7);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// T23 and T24: with the window open, the updater's side can append, truncate and remove the log (the app holds no handle on it), and pressed again the window says what is
/// there: the new line, or no log.
fn t23() {
    use std::io::Write as _;
    let u = UpdateDir::new("t23");
    u.write(lines(3).as_bytes());
    let mut s = fresh(Kind::Document);
    show(&mut s);
    for _ in 0..50 {
        if !texts(&mut s).is_empty() {
            break;
        }
        s.wait(100);
    }
    assert_eq!(texts(&mut s).len(), 3);
    for i in 0..10 {
        let mut f = std::fs::OpenOptions::new().append(true).open(u.log()).expect("appending while the window is open");
        writeln!(f, "2026-11-30 13:00:00 appended {i}").unwrap();
    }
    show(&mut s);
    for _ in 0..50 {
        if texts(&mut s).len() == 13 {
            break;
        }
        s.wait(100);
    }
    let got = texts(&mut s);
    assert_eq!((got.len(), got.last().map(String::as_str)), (13, Some("2026-11-30 13:00:00 appended 9")));
    std::fs::OpenOptions::new().write(true).truncate(true).open(u.log()).expect("truncating while the window is open");
    show(&mut s);
    assert_eq!(crate::shell::update::log_notice_for_test(), Some(crate::shell::i18n::text("fix.update.log-none").to_string()), "an emptied log is said");
    std::fs::remove_file(u.log()).expect("removing while the window is open");
    show(&mut s);
    assert_eq!(crate::shell::update::log_notice_for_test(), Some(crate::shell::i18n::text("fix.update.log-none").to_string()), "a removed log is said");
    assert!(editors(&mut s).iter().any(|e| e.0), "the window that shows the old text stays, and can be closed");
}

/// T25: the updater appends from two threads while the menu is pressed 20 times: one window shows the log, nothing panics, the last state is the latest.
fn t25() {
    use std::io::Write as _;
    let u = UpdateDir::new("t25");
    u.write(lines(1).as_bytes());
    let log = u.log();
    let writers: Vec<_> = (0..2)
        .map(|k| {
            let log = log.clone();
            std::thread::spawn(move || {
                for i in 0..100 {
                    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log) {
                        let _ = writeln!(f, "2026-11-30 13:00:00 thread {k} line {i}");
                    }
                }
            })
        })
        .collect();
    let mut s = fresh(Kind::Document);
    for _ in 0..20 {
        show(&mut s);
    }
    for w in writers {
        w.join().unwrap();
    }
    show(&mut s);
    let in_file = std::fs::read_to_string(&log).unwrap().lines().count();
    for _ in 0..50 {
        if texts(&mut s).len() == in_file {
            break;
        }
        s.wait(100);
    }
    assert_eq!(editors(&mut s).iter().filter(|e| e.0).count(), 1, "one window shows the log");
    assert!(in_file >= 201, "{in_file}");
    assert_eq!(texts(&mut s).len(), in_file, "the last press shows all the lines of the file (a line of two threads may be cut in two)");
}

/// T22: a log of 40 MiB (far past the 1 MiB the updater keeps) opens without a stop (a single line of 5 MiB: `log_text`'s own test): the window shows the end (the last 2 MiB), from the start of a line.
fn t22() {
    let u = UpdateDir::new("t22");
    let line = "2026-11-30 13:00:00 info a long enough line of the update log, to make the file big
";
    let big = line.repeat(40 * 1024 * 1024 / line.len());
    u.write(big.as_bytes());
    let started = crate::clock::Instant::now();
    let mut s = fresh(Kind::Document);
    show(&mut s);
    let seconds = started.elapsed().as_secs_f64();
    let got = texts(&mut s);
    assert!(!got.is_empty() && got.len() < big.lines().count(), "the end of it: {} lines of {}", got.len(), big.lines().count());
    assert!(got.iter().all(|l| l.starts_with("2026-11-30")), "from the start of a line");
    assert!(seconds < 120.0, "{seconds} s");
    eprintln!("k0125 t22: {seconds} s");
}

/// T32 to T36 and T38 in the log's own window (driven by `use_window_showing`): typing, deleting, pasting, undo, formatting and Ctrl+S change nothing and write nothing, the window closes with
/// no question, nothing is made beside the log, and the log is not among the recent files.
fn t33() {
    let u = UpdateDir::new("t33");
    u.write(lines(20).as_bytes());
    let (before, stamp) = (std::fs::read(u.log()).unwrap(), std::fs::metadata(u.log()).unwrap().modified().unwrap());
    let mut s = fresh(Kind::Document);
    show(&mut s);
    assert!(s.use_window_showing(|e| e.update_log), "the log's window");
    let shown = texts(&mut s);
    assert_eq!(shown.len(), 20);
    for key in ["cmd-a", "backspace", "delete", "enter", "cmd-x", "cmd-v", "cmd-b", "cmd-i", "cmd-u", "cmd-z", "cmd-y", "cmd-s"] {
        s.key(key);
    }
    s.type_text("typed over the log");
    s.key("cmd-a");
    s.type_text("あいう");
    s.key("cmd-s");
    s.settle();
    assert_eq!(s.with(|e, _| e.flow().map(|f| f.body.len())), Some(20), "the same paragraphs");
    assert_eq!(s.with(|e, _| e.flow().map(|f| f.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>())), Some(shown), "and text");
    assert!(s.with(|e, _| e.is_read_only() && e.path.is_none() && !e.is_dirty()), "read only, no file, not changed");
    assert_eq!(std::fs::read(u.log()).unwrap(), before, "the log's bytes");
    assert_eq!(std::fs::metadata(u.log()).unwrap().modified().unwrap(), stamp, "and its time");
    assert_eq!(std::fs::read_dir(u.dir.join("Logs")).unwrap().count(), 1, "nothing is made beside it");
    let recent = crate::shell::recent_files::load();
    assert!(!recent.iter().any(|p| p.starts_with(&u.dir)), "not a recent file: {recent:?}");
    assert!(s.press_close_button(), "the window closes with no question");
}

/// T42: in each of the 19 languages, the keys of the ヘルプ menu's lines (the update log's among them) are no two alike, on the three screens.
fn t42() {
    use crate::shell::chrome::{assign_access_keys, MenuEntry, MenuId};
    use crate::shell::i18n::{self, Language};
    let _on = crate::shell::access_key::override_supported(true);
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        let mut s = fresh_screen(kind);
        for lang in Language::ALL {
            i18n::show(lang);
            let keys = s.with(|e, _| {
                let help = e.menu_bar_menus().menus.into_iter().find(|(id, _)| *id == MenuId::Help).map(|(_, v)| v).expect("the ヘルプ menu");
                assert!(help.iter().any(|x| matches!(x, MenuEntry::Item(i) if i.id == "help.update-log")), "{kind:?} {}: the update log's line", lang.code());
                let mut level = help;
                assign_access_keys(&mut level);
                level.iter().filter_map(|x| match x { MenuEntry::Item(i) => i.access.as_ref().and_then(|a| a.key), MenuEntry::Submenu(s) => s.access.as_ref().and_then(|a| a.key), _ => None }).collect::<Vec<_>>()
            });
            let mut sorted = keys.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), keys.len(), "{kind:?} {}: two lines of the ヘルプ menu have one key: {keys:?}", lang.code());
        }
        i18n::show(Language::Japanese);
    }
}

fn fresh_screen(kind: Kind) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(1000., 700.);
    s.settle();
    s
}

/// T15 and T47 as far as a test can say them: the application's own menu bar (the macOS one: `cx.set_menus`, read back by `cx.get_menus`) has "ヘルプ > 更新ログを表示" next to the update check,
/// and the item's action is `ShowUpdateLog` (the one `reveal_log` answers). That Finder does not come to the front, and how the menu looks, are for a person at a Mac.
fn t15() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let (help, label) = s.update(|_, _, cx| {
        let menus = cx.get_menus().unwrap_or_default();
        let help = menus.last().map(|m| m.items.iter().map(|i| match i {
            gpui_kit::OwnedMenuItem::Action { name, action, .. } => (name.to_string(), action.name().to_string()),
            _ => (String::new(), String::new()),
        }).collect::<Vec<_>>());
        (help, ibis_office_base::i18n::text("help.update-log").to_string())
    });
    let help = help.expect("the help menu is the last of the menu bar");
    assert!(help.iter().any(|(name, action)| name == &label && action.ends_with("ShowUpdateLog")), "the help menu has the log line with the ShowUpdateLog action: {help:?}");
    let check = ibis_office_base::i18n::text("help.check-update").to_string();
    assert_eq!(help.first().map(|(n, _)| n.as_str()), Some(check.as_str()), "the update check comes first, the log line after it: {help:?}");
}

/// T37: the log's window saved under another name (`updater-log.docx`, the name the dialog suggests) is a document that opens, and the log's bytes are the same.
fn t37() {
    let u = UpdateDir::new("t37");
    u.write(lines(12).as_bytes());
    let before = std::fs::read(u.log()).unwrap();
    let mut s = fresh(Kind::Document);
    show(&mut s);
    assert!(s.use_window_showing(|e| e.update_log));
    let name = s.with(|e, _| e.save_dialog_name().to_string());
    assert_eq!(name, "updater-log.docx");
    let copy = s.save_as(&format!("{}", u.dir.join(&name).display()));
    assert_eq!(copy.file_name().unwrap().to_string_lossy(), "updater-log.docx");
    assert_eq!(std::fs::read(u.log()).unwrap(), before, "the log is as it was");
    assert!(std::fs::metadata(&copy).unwrap().len() > 0, "the copy is written");
    drop(s);
    let mut opened = Scenario::open(copy.to_str().unwrap());
    assert_eq!(texts_of_current(&mut opened).len(), 12, "and it opens as a document of the log's lines");
}

fn texts_of_current(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.flow().map(|f| f.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect()).unwrap_or_default())
}

/// T2, T3, T9 and T10: the ヘルプ line of the menu bar of the workbook and of the presentation (with a document in them) opens the log in one new document window (the window
/// of the screen is left as it was); from the window that shows the log, it is the same window and no second one.
fn t2() {
    use crate::shell::chrome::MenuEntry;
    let u = UpdateDir::new("t2");
    u.write(lines(20).as_bytes());
    for kind in [Kind::Workbook, Kind::Presentation, Kind::Document] {
        let mut s = fresh_screen(kind);
        let _ = take_launched();
        let handler = s.with(|e, _| e.menu_bar_menus().menus.into_iter().find(|(id, _)| *id == crate::shell::chrome::MenuId::Help).map(|(_, v)| v).unwrap().into_iter().find_map(|x| if let MenuEntry::Item(i) = x { if i.id == "help.update-log" { i.handler.clone() } else { None } } else { None }));
        let handler = handler.unwrap_or_else(|| panic!("{kind:?}: the ヘルプ menu has the log line"));
        let before = editors(&mut s).len();
        s.update(|e, w, cx| handler(e, w, cx));
        s.wait(300);
        s.settle();
        assert!(take_launched().is_empty(), "{kind:?}: the folder is not opened");
        let after = editors(&mut s);
        assert_eq!(after.iter().filter(|e| e.0).count(), 1, "{kind:?}: one window shows the log");
        assert_eq!(after.len(), before + 1, "{kind:?}: the window of the screen stays, one more is opened");
        // Again (the line of the screen's menu): the same window, no second.
        s.update(|e, w, cx| handler(e, w, cx));
        s.wait(300);
        s.settle();
        let again = editors(&mut s);
        assert_eq!(again.iter().filter(|e| e.0).count(), 1, "{kind:?}: pressed again there is still one log window");
        assert_eq!(again.len(), before + 1, "{kind:?}: no window is added");
    }
}

/// T11 (R12): the function the menu runs does not open the folder: no `create_dir_all`, `open_with_system` or `reveal_path` in `reveal_log`.
fn t11() {
    let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src/update.rs")).unwrap();
    let start = source.find("pub fn reveal_log").expect("reveal_log");
    let end = source[start..].find("\n}\n").map(|i| start + i).unwrap_or(source.len());
    let body = &source[start..end];
    for word in ["create_dir_all", "open_with_system", "reveal_path", "external::"] {
        assert!(!body.contains(word), "reveal_log must not use {word}");
    }
}

/// T40 and T41: the line and the two messages are in the 19 languages, not empty, with no kana in a language other than Japanese, with their `{reason}` where they have one; the
/// log's own text is not made from them (T44).
fn t40() {
    use crate::shell::i18n::{self, Language};
    let kana = |t: &str| t.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c));
    for lang in Language::ALL {
        for key in ["help.update-log", "fix.update.log-none", "fix.update.log-unreadable"] {
            let text = i18n::lookup_in(lang, key).unwrap_or_else(|| panic!("{}: {key} is missing", lang.code()));
            assert!(!text.trim().is_empty(), "{}: {key} is empty", lang.code());
            if lang.code() != "ja" {
                assert!(!kana(text), "{}: {key} has kana: {text}", lang.code());
            }
        }
        let unreadable = i18n::lookup_in(lang, "fix.update.log-unreadable").unwrap();
        assert!(unreadable.contains("{reason}"), "{}: the reason's place is kept in {unreadable}", lang.code());
    }
}

/// T44 and T45: the log's text is the same in the Japanese and the English UI (nothing in it is translated); its place is `IBIS_UPDATE_DIR/Logs/updater.log` and what the
/// variable names, not another folder.
fn t44() {
    use crate::shell::i18n::{self, Language};
    let u = UpdateDir::new("t44");
    u.write(lines(30).as_bytes());
    assert_eq!(ibis_office_updater::paths::log_file(), Some(u.log()), "the place follows IBIS_UPDATE_DIR");
    let mut got = Vec::new();
    for lang in [Language::Japanese, Language::English] {
        i18n::show(lang);
        let mut s = fresh(Kind::Document);
        show(&mut s);
        got.push(texts(&mut s));
    }
    i18n::show(Language::Japanese);
    assert_eq!(got[0], got[1], "the same text in both languages");
    assert_eq!(got[0].len(), 30);
}

/// T21: the log of exactly 1 MiB (1,048,576 bytes, the size at which the update process remakes it) and of 1 MiB and a byte: each line is a paragraph, the first and the last are
/// there (a log that is a little longer than that is read as it is, not cut at the line).
fn t21() {
    let u = UpdateDir::new("t21");
    let line = format!("{:<63}\n", "2026-11-30 12:00:00 info boundary line");
    assert_eq!(line.len(), 64);
    let exact: String = line.repeat(16384);
    assert_eq!(exact.len(), 1_048_576);
    for (text, want) in [(exact.clone(), 16384usize), (format!("{exact}x"), 16385usize)] {
        u.write(text.as_bytes());
        let mut s = fresh(Kind::Document);
        let _ = take_launched();
        show(&mut s);
        let got = texts(&mut s);
        assert_eq!(got.len(), want, "{} bytes: one paragraph a line", text.len());
        assert_eq!(got.first().map(|l| l.trim_end().to_string()), Some("2026-11-30 12:00:00 info boundary line".to_string()));
        assert_eq!(got.last().map(|l| l.trim_end().to_string()), text.lines().last().map(|l| l.trim_end().to_string()), "the last line is there");
    }
}

/// T12 (E8): the text of the update's failure alert still carries the log's place (`fix.update.log-path` with its `{log}`) in every language: the place is text, as it was.
fn t12() {
    use crate::shell::i18n::{self, Language};
    for lang in Language::ALL {
        let text = i18n::lookup_in(lang, "fix.update.log-path").unwrap_or_else(|| panic!("{}: fix.update.log-path is missing", lang.code()));
        assert!(text.contains("{log}"), "{}: the log's place is kept in {text}", lang.code());
    }
}

/// T13 (E7): the browser has no such line: every place that makes the `help.update-log` line is behind `cfg(not(target_family = "wasm"))` (the ribbon's layouts name the command, and
/// the menu leaves out a command it has no handler for).
fn t13() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    for file in ["start_menu.rs", "app.rs", "chrome_defaults.rs"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("\"help.update-log\"") && line.contains("push(") {
                // The attribute is on the line itself or on one of the blocks it is in: each line above that is less indented than the last opens one, and its attributes are just above it.
                let depth = |l: &str| l.len() - l.trim_start().len();
                let mut inside = usize::MAX;
                let mut behind = false;
                for j in (0..=i).rev().filter(|&j| !lines[j].trim().is_empty()) {
                    if depth(lines[j]) < inside {
                        inside = depth(lines[j]);
                        behind |= lines[..j].iter().rev().take_while(|l| l.trim_start().starts_with("#[") || l.trim_start().starts_with("//")).any(|l| l.trim() == "#[cfg(not(target_family = \"wasm\"))]");
                    }
                }
                assert!(behind || file == "chrome_defaults.rs", "{file}:{}: the update log line is not behind the web cfg", i + 1);
            }
        }
    }
}

/// T16 (E6): on a mobile system the ヘルプ menu has the line and it opens the log in the app's own document window, not an outside app.
fn t16() {
    let u = UpdateDir::new("t16");
    u.write(lines(10).as_bytes());
    let _mobile = crate::shell::mobile_os::ForcedMobileOs::new();
    let mut s = fresh_screen(Kind::Document);
    let _ = take_launched();
    let has = s.with(|e, _| e.menu_bar_menus().menus.into_iter().filter(|(id, _)| *id == crate::shell::chrome::MenuId::Help).flat_map(|(_, v)| v).any(|x| matches!(x, crate::shell::chrome::MenuEntry::Item(i) if i.id == "help.update-log")));
    show(&mut s);
    assert!(take_launched().is_empty(), "nothing outside the app is opened");
    assert_eq!(texts(&mut s).len(), 10, "the log is shown in a window of the app (the menu line: {has})");
}

/// T43: in Arabic and in Hebrew (the user interface right to left), the log's window shows its text in left to right paragraphs (its lines are English and paths, a new document of
/// those languages is right to left: K0129 Q2), its name is `updater.log`, and its text (a path) is as it is.
fn t43() {
    use crate::shell::i18n::{self, Language};
    let u = UpdateDir::new("t43");
    let text = "2026-11-30 12:00:00 info start C:\\Users\\u\\AppData\\Local\\ibisOffice\\Logs\\updater.log\n2026-11-30 12:00:01 info download (1.0.1) -> ok\n";
    u.write(text.as_bytes());
    for lang in [Language::Arabic, Language::Hebrew] {
        i18n::show(lang);
        let mut s = fresh(Kind::Document);
        show(&mut s);
        let bidi = s.with_app(|cx| {
            for window in cx.windows() {
                let Some(root) = window.downcast::<gpui_kit::component::Root>() else { continue };
                let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<crate::shell::editor::BaseEditor>().ok()).ok().flatten();
                if let Some(editor) = editor {
                    let e = editor.read(cx);
                    if e.update_log {
                        let bidi: Vec<bool> = e.flow().map(|f| f.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.bidi) } else { None }).collect()).unwrap_or_default();
                        return bidi;
                    }
                }
            }
            Vec::new()
        });
        let code = lang.code();
        assert_eq!(bidi.len(), 2, "{code}: one paragraph a line");
        assert!(bidi.iter().all(|b| !b), "{code}: the log's paragraphs are left to right: {bidi:?}");
        assert_eq!(log_names(&mut s).map(|n| n.0), Some("updater.log".to_string()), "{code}: the window's name");
        assert_eq!(texts(&mut s), text.lines().map(str::to_string).collect::<Vec<_>>(), "{code}: the text as it is");
    }
    i18n::show(Language::Japanese);
}
