// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #460 (design: `tasks/doc/test-design/issue-460.md`, the C plan the user chose on 2026-12-20): a file set to "Always open
//! read-only" (Excel's `fileSharing readOnlyRecommended`, Word's `w:writeProtection w:recommended`, PowerPoint's `p1710:readonlyRecommended`
//! in presProps.xml) opens, when a person opens it, with no question and an information bar as PowerPoint opens it (measured, Microsoft 365,
//! 2026-12-19), in the user's words (2026-12-20): 「ファイルに読み取り専用設定がされています。」 and the button ［編集］, on the three screens. While the bar is up the document is not edited, 読み取り専用 is in the title and every Save asks for another name;
//! ［編集］ takes the bar away, the document is edited and saved over the file, and the setting stays. Every way a person opens a file
//! shows it (the open dialog, the start window and the recent list, a drop, the launch). A file without the setting has no bar.
//!
//! The files are `test/editing/issue460/` (`scripts/test-data/make-issue460.py`). The bar is found by `infobar_kind` and by the words drawn
//! (`drawn_texts`); its button is pressed by its id `infobar-btn-enable-editing` (the bar's button id, as before the change).
//!
use crate::shell::infobar::InfoBarKind;
use crate::shell::scenario::{button_probe as buttons, Scenario};
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue460_t10_every_entry_shows_the_bar_on_the_three_screens", t10_every_entry_shows_the_bar as fn()),
        ("shell::issue460_t11_while_the_bar_is_up_nothing_is_edited_or_written", t11_while_the_bar_is_up),
        ("shell::issue460_t12_edit_lifts_the_bar_and_save_keeps_the_setting", t12_edit),
        ("shell::issue460_t13_opened_alone_changes_nothing", t13_opened_alone),
        ("shell::issue460_t14_the_bar_is_the_new_tabs_alone", t14_with_a_document),
        ("shell::issue460_t15_no_setting_no_bar", t15_no_setting),
        ("shell::issue460_t16_macro_enabled_files_show_the_bar_too", t16_macro),
        ("shell::issue460_t17_password_to_modify_settles_it_alone", t17_password),
        ("shell::issue460_t18_the_contents_are_the_files_before_and_after_edit", t18_untouched),
        ("shell::issue460_t19_save_as_copy_is_the_windows_file_and_keeps_the_setting", t19_save_as),
        ("shell::issue460_t20_setting_it_in_the_open_window_takes_effect_next_time", t20_set_in_the_open_window),
        ("shell::issue460_t21_export_from_the_command_line_does_not_ask", t21_export),
        ("shell::issue460_t22_opened_with_read_only_shows_no_edit_button", t22_read_only_flag),
        ("shell::issue460_t23_reading_the_file_again_keeps_the_state", t23_reload),
        ("shell::issue460_t24_the_sheet_screen_sets_and_clears_the_setting", t24_sheet_toggle),
    ]
}

const RO: [&str; 3] = ["test/editing/issue460/ro.xlsx", "test/editing/issue460/ro.docx", "test/editing/issue460/ro.pptx"];
const NO_SETTING: [&str; 5] = [
    "test/editing/issue460/plain.xlsx",
    "test/editing/issue460/ro-off.xlsx",
    "test/editing/issue460/plain.docx",
    "test/editing/issue460/plain.pptx",
    "test/editing/issue460/ro-off.pptx",
];

/// The bar's words (the user's, 2026-12-20: one sentence and the button, no title; the scenarios read the UI in Japanese).
const BAR_MESSAGE: &str = "ファイルに読み取り専用設定がされています。";
const BAR_BUTTON: &str = "編集";
/// The bar's button.
const EDIT_BUTTON: &str = "infobar-btn-enable-editing";

#[derive(Clone, Copy, Debug)]
enum Entry {
    /// ファイル > 開く… (`open_path`).
    Open,
    /// The start window's recent list, Explorer/Finder handing a file to the running app (`open_path_or_raise`).
    OpenOrRaise,
    /// A file dropped on the window (`open_dropped_files`).
    Drop,
    /// The launch with a file (`open_read`, as `lib.rs` opens the first file of the command line).
    Launch,
}
const ENTRIES: [Entry; 4] = [Entry::Open, Entry::OpenOrRaise, Entry::Drop, Entry::Launch];

/// A copy of the test file in the scenario's folder (the original is never written).
fn copy_in(s: &Scenario, file: &str) -> PathBuf {
    let src = crate::shell::scenario::fixture(file);
    let dst = s.dir().join(src.file_name().expect("a file name"));
    std::fs::copy(&src, &dst).unwrap_or_else(|e| panic!("{file}: {e}"));
    dst
}

fn open_by(s: &mut Scenario, entry: Entry, path: &Path) {
    let path = path.to_path_buf();
    // (The words drawn from here on: a line laid out before is kept by the text system's cache, not laid out again, so the record starts
    // before the bar is first drawn.)
    crate::shell::scenario::forget_drawn_texts();
    match entry {
        Entry::Open => s.update(move |e, w, cx| e.open_path(path, None, w, cx)),
        Entry::OpenOrRaise => s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx)),
        Entry::Drop => s.update(move |e, w, cx| e.open_dropped_files(&[path], w, cx)),
        Entry::Launch => s.update(move |e, w, cx| {
            let read_path = path.clone();
            e.open_read(path, move || crate::shell::read_file::read_file_staged(&read_path), None, w, cx)
        }),
    }
    s.wait(800);
}

fn bar_up(s: &mut Scenario) -> bool {
    s.with(|e, _| e.infobar_kind()) == Some(InfoBarKind::ReadOnlyRecommended)
}

/// Opened with no question, the bar up, and the bar's words are drawn on the screen.
fn assert_bar(s: &mut Scenario, what: &str) {
    assert!(s.with(|e, _| !e.ask_open()), "{what}: no question");
    assert!(s.with(|e, _| e.has_document), "{what}: the document is open");
    let kind = s.with(|e, _| e.infobar_kind());
    assert_eq!(kind, Some(InfoBarKind::ReadOnlyRecommended), "{what}: the bar of 「常に読み取り専用で開く」");
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let texts = crate::shell::scenario::drawn_texts();
    assert!(texts.iter().any(|t| t.contains(BAR_MESSAGE)), "{what}: the bar's words {BAR_MESSAGE}: {texts:?}");
    assert!(texts.iter().any(|t| t == BAR_BUTTON), "{what}: the bar's button {BAR_BUTTON}: {texts:?}");
    assert!(buttons::bounds(EDIT_BUTTON).is_some(), "{what}: the button {EDIT_BUTTON} is drawn: {:?}", buttons::all());
}

/// ［編集］.
fn press_edit(s: &mut Scenario) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::click(s, EDIT_BUTTON);
    s.wait(500);
}

fn read_only_word() -> String {
    crate::shell::i18n::text("shell.infobar.host.readonly.title").to_string()
}

fn title(s: &mut Scenario) -> String {
    s.with(|e, _| e.window_title_of(&e.display_title_formatted()))
}

/// Whether a keystroke reaches the document of `file` (the document's body and the sheet's cell take a typed letter; a slide with no shape
/// chosen takes none, so the presentation is checked by `is_uneditable` alone).
fn types_into(file: &str) -> bool {
    !file.ends_with(".pptx") && !file.ends_with(".pptm")
}

/// Types a letter and Enter: whether the document changed.
fn typing_changes(s: &mut Scenario) -> bool {
    s.type_text("x");
    s.key("enter");
    s.wait(300);
    s.with(|e, _| e.is_dirty())
}

/// The setting as the Office application writes it, read from the file on disk (not from the window).
fn setting_in_file(path: &Path) -> bool {
    let bytes = std::fs::read(path).expect("the file");
    let package = ibis_formats::ibis_ooxml::Package::open(bytes).expect("a package");
    let read = |name: &str| package.read(name).ok().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xlsm" => {
            let wb = read("xl/workbook.xml");
            wb.contains("readOnlyRecommended=\"1\"") || wb.contains("readOnlyRecommended=\"true\"")
        }
        "docx" | "docm" => {
            let st = read("word/settings.xml");
            st.contains("w:writeProtection") && (st.contains("w:recommended=\"1\"") || st.contains("w:recommended=\"true\""))
        }
        _ => {
            let pp = read("ppt/presProps.xml");
            pp.contains("{1BD7E111-0CB8-44D6-8891-C1BB2F81B7CC}") && pp.contains("readonlyRecommended") && pp.contains("val=\"1\"")
        }
    }
}

/// T10: format × entry: no question, the document opens with the bar (the user's words) and 読み取り専用 in the title (all 3 × 4).
fn t10_every_entry_shows_the_bar() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for entry in ENTRIES {
            let what = format!("{file} by {entry:?}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            open_by(&mut s, entry, &path);
            assert_bar(&mut s, &what);
            let t = title(&mut s);
            assert!(t.contains(&read_only_word()), "{what}: 読み取り専用 in the title: {t}");
        }
    }
}

/// T11: while the bar is up, on the three screens and every entry: nothing is edited (PowerPoint greys its ribbon), the file is not
/// written over, Save asks for another name, and the file is as it was.
fn t11_while_the_bar_is_up() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for entry in ENTRIES {
            let what = format!("{file} by {entry:?}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            let before = std::fs::read(&path).unwrap();
            open_by(&mut s, entry, &path);
            assert!(bar_up(&mut s), "{what}: the bar");
            assert!(s.with(|e, _| e.is_uneditable()), "{what}: not edited while the bar is up");
            if types_into(file) {
                assert!(!typing_changes(&mut s), "{what}: a typed letter changes nothing");
            }
            assert!(s.with(|e, _| !e.can_overwrite_own_file()), "{what}: the file is not written over");
            buttons::catch_save_as(true);
            s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
            let asked = buttons::save_as_asks();
            buttons::catch_save_as(false);
            assert_eq!(asked, 1, "{what}: Save asks for another name");
            assert_eq!(std::fs::read(&path).unwrap(), before, "{what}: nothing is written to the file");
            assert!(bar_up(&mut s), "{what}: the bar stays");
        }
    }
}

/// T12: ［編集］: the bar goes, 読み取り専用 leaves the title, the document is edited, Save writes the file, and the file still has the
/// setting in the Office application's form (Excel keeps `readOnlyRecommended="1"` after an overwrite, measured).
fn t12_edit() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for entry in ENTRIES {
            let what = format!("{file} by {entry:?}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            open_by(&mut s, entry, &path);
            assert!(bar_up(&mut s), "{what}: the bar");
            press_edit(&mut s);
            assert!(!bar_up(&mut s), "{what}: the bar is gone");
            let t = title(&mut s);
            assert!(!t.contains(&read_only_word()), "{what}: no 読み取り専用: {t}");
            assert!(s.with(|e, _| !e.is_uneditable() && e.can_overwrite_own_file()), "{what}: edited and written over");
            if types_into(file) {
                assert!(typing_changes(&mut s), "{what}: a typed letter goes into the document");
            }
            let own = path.clone();
            s.update(move |e, w, _| e.save_to(own, w)).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(setting_in_file(&path), "{what}: the setting stays in the saved file");
        }
    }
}

/// T13: opened alone (［編集］ not pressed): the document is not changed (closing it asks nothing), it is in the recent list as any
/// opened file, and the file is as it was.
fn t13_opened_alone() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for entry in ENTRIES {
            let what = format!("{file} by {entry:?}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            let before = std::fs::read(&path).unwrap();
            open_by(&mut s, entry, &path);
            assert!(s.with(|e, _| !e.ask_open() && e.has_document), "{what}: opened with no question");
            assert!(s.with(|e, _| !e.is_dirty()), "{what}: not changed");
            assert!(s.with(|e, _| e.recent_files.contains(&path)), "{what}: in the recent list");
            assert_eq!(std::fs::read(&path).unwrap(), before, "{what}: the file is as it was");
        }
    }
}

/// T14: a window with a document: the file opened into a new tab has the bar; the first tab has none, is not read-only and is written over;
/// each tab keeps its own state as the tabs are switched, ［編集］ pressed on the new tab or not.
fn t14_with_a_document() {
    let _probe = buttons::Probe::new();
    // (A file opened by hand over a document goes to a tab of the window: ファイル ▸ 開く, `open_path_or_raise`, with the files in tabs.)
    let _tabs = crate::shell::settings::MultipleFilesModeGuard::tabs();
    for (open, file) in [("test/editing/issue460/plain.xlsx", RO[0]), ("test/editing/issue460/plain.docx", RO[1]), ("test/editing/issue460/plain.pptx", RO[2])] {
        for pressed in [false, true] {
            let what = format!("{file} over {open}, ［編集］ {pressed}");
            let mut s = Scenario::open(open);
            let (tabs, own) = s.with(|e, _| (e.tab_count(), e.path.clone()));
            let path = copy_in(&s, file);
            open_by(&mut s, Entry::OpenOrRaise, &path);
            assert_eq!(s.with(|e, _| e.tab_count()), tabs + 1, "{what}: the file is added");
            assert_bar(&mut s, &what);
            if pressed {
                press_edit(&mut s);
            }
            let first = s.with(|e, _| e.tabs().iter().position(|t| t.path == own)).unwrap_or_else(|| panic!("{what}: the first tab"));
            let added = s.with(|e, _| e.tabs().iter().position(|t| t.path.as_deref() == Some(path.as_path()))).unwrap_or_else(|| panic!("{what}: the new tab"));
            s.update(move |e, w, cx| e.select_tab(first, w, cx));
            s.settle();
            assert!(!bar_up(&mut s), "{what}: no bar on the first tab");
            assert!(s.with(|e, _| !e.is_uneditable() && e.can_overwrite_own_file()), "{what}: the first tab is edited and written over");
            assert!(s.with(|e, _| e.tabs().iter().any(|t| t.path == own && !t.file_read_only)), "{what}: the first tab is not made read-only");
            let t = title(&mut s);
            assert!(!t.contains(&read_only_word()), "{what}: the first tab's title: {t}");
            s.update(move |e, w, cx| e.select_tab(added, w, cx));
            s.settle();
            assert_eq!(bar_up(&mut s), !pressed, "{what}: the new tab keeps its bar until ［編集］");
            assert_eq!(s.with(|e, _| e.can_overwrite_own_file()), pressed, "{what}: the new tab is written over after ［編集］ alone");
        }
    }
}

/// T15: a file without the setting (none, `readOnlyRecommended="0"`, `val="0"`) opens with no question and no bar, by every entry.
fn t15_no_setting() {
    let _probe = buttons::Probe::new();
    for file in NO_SETTING {
        for entry in ENTRIES {
            let what = format!("{file} by {entry:?}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            open_by(&mut s, entry, &path);
            assert!(s.with(|e, _| e.has_document && !e.ask_open()), "{what}: opened without a question");
            assert!(!bar_up(&mut s), "{what}: no bar");
            assert!(s.with(|e, _| !e.is_uneditable() && e.can_overwrite_own_file()), "{what}: edited and written over as usual");
        }
    }
}

/// T16: the macro-enabled files and the `true` spelling show the bar the same.
fn t16_macro() {
    let _probe = buttons::Probe::new();
    for file in ["test/editing/issue460/ro.xlsm", "test/editing/issue460/ro.docm", "test/editing/issue460/ro.pptm", "test/editing/issue460/ro-true.xlsx", "test/editing/issue460/ro-true.docx"] {
        let mut s = Scenario::start_view();
        let path = copy_in(&s, file);
        open_by(&mut s, Entry::Open, &path);
        assert!(s.with(|e, _| !e.ask_open() && e.has_document), "{file}: opened with no question");
        assert!(bar_up(&mut s), "{file}: the bar");
        let t = title(&mut s);
        assert!(t.contains(&read_only_word()), "{file}: 読み取り専用: {t}");
        assert!(s.with(|e, _| e.is_uneditable()), "{file}: not edited");
    }
}

/// T17: a book with a password to modify and the setting: the password window comes first (Excel, measured); 読み取り専用 there opens it
/// read-only with no bar of the recommendation over it. The right password opens it editable, written over, with no such bar either
/// (Excel asks once).
fn t17_password() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::start_view();
    let path = copy_in(&s, "test/editing/issue460/ro-password.xlsx");
    open_by(&mut s, Entry::Open, &path);
    assert!(s.with(|e, _| e.password_dialog_open() && !e.ask_open()), "the password window first, not a question");
    buttons::click(&mut s, "password-read-only");
    s.wait(500);
    assert!(s.with(|e, _| !e.ask_open() && !e.password_dialog_open() && e.has_document), "読み取り専用: opened, no question");
    assert!(!bar_up(&mut s), "読み取り専用: no bar of the recommendation over it");
    assert!(s.with(|e, _| !e.can_overwrite_own_file()), "not written over");
    drop(s);
    let mut s = Scenario::start_view();
    let path = copy_in(&s, "test/editing/issue460/ro-password.xlsx");
    open_by(&mut s, Entry::Open, &path);
    s.update(|e, w, cx| e.give_password("ibis460", w, cx));
    s.wait(500);
    assert!(s.with(|e, _| !e.ask_open() && !e.is_modify_locked()), "the password given: no question");
    assert!(!bar_up(&mut s), "the password given: no bar of the recommendation");
    assert!(s.with(|e, _| !e.is_uneditable() && e.can_overwrite_own_file()), "the password given: edited and written over");
}

/// T18: before ［編集］ and after it, the document is the file (the same sheets, slides, paragraphs as read directly).
fn t18_untouched() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for pressed in [false, true] {
            let what = format!("{file}, ［編集］ {pressed}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            let direct = crate::shell::read_file::read_file(&path).expect("read").presentation;
            open_by(&mut s, Entry::Open, &path);
            assert!(bar_up(&mut s), "{what}: the bar");
            if pressed {
                press_edit(&mut s);
            }
            s.update(|e, _, _| e.confirm_rows(None));
            let shown = s.with(|e, _| e.presentation().clone());
            assert_eq!(shown.slides.len(), direct.slides.len(), "{what}: the same sheets/slides");
            assert_eq!(shown.flow.as_ref().map(|f| f.body.len()), direct.flow.as_ref().map(|f| f.body.len()), "{what}: the same paragraphs");
            assert!(s.with(|e, _| !e.is_dirty()), "{what}: not changed");
        }
    }
}

/// T19: while the bar is up, 名前を付けて保存 writes a copy that becomes the window's file (written over, no 読み取り専用, no bar, edited), and
/// the copy keeps the setting (Excel's SaveAs keeps `readOnlyRecommended`, measured).
fn t19_save_as() {
    let _probe = buttons::Probe::new();
    for file in RO {
        let mut s = Scenario::start_view();
        let path = copy_in(&s, file);
        open_by(&mut s, Entry::Open, &path);
        assert!(bar_up(&mut s), "{file}: the bar");
        let copy = s.dir().join("copy-of-ro").with_extension(path.extension().unwrap());
        let to = copy.clone();
        s.update(move |e, w, _| e.save_to(to, w)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(s.with(|e, _| e.can_overwrite_own_file()), "{file}: the copy is the window's file");
        let t = title(&mut s);
        assert!(!t.contains(&read_only_word()), "{file}: the title is plain again: {t}");
        assert!(!bar_up(&mut s), "{file}: the bar is gone with the copy");
        assert!(s.with(|e, _| !e.is_uneditable()), "{file}: the copy is edited");
        assert!(setting_in_file(&copy), "{file}: the copy keeps the setting");
    }
}

/// T20 (R16): the setting turned on in the open window is for the next opening: the window shows no bar and stays editable; the file saved and
/// opened again shows the bar.
fn t20_set_in_the_open_window() {
    let _probe = buttons::Probe::new();
    let _tabs = crate::shell::settings::MultipleFilesModeGuard::tabs();
    for (file, menu) in [
        ("test/editing/issue460/plain.xlsx", "xlsx.read-only-recommended"),
        ("test/editing/issue460/plain.docx", "docx.read-only-recommended"),
        ("test/editing/issue460/plain.pptx", "pptx.read-only-recommended"),
    ] {
        let mut s = Scenario::start_view();
        let path = copy_in(&s, file);
        open_by(&mut s, Entry::Open, &path);
        s.menu(menu);
        assert_eq!(s.menu_state(menu), Some((true, true)), "{file}: {menu} is checked");
        assert!(!bar_up(&mut s), "{file}: no bar in the window it was set in");
        assert!(s.with(|e, _| !e.is_uneditable() && e.can_overwrite_own_file()), "{file}: still edited and written over");
        let t = title(&mut s);
        assert!(!t.contains(&read_only_word()), "{file}: the title is as it was: {t}");
        let own = path.clone();
        s.update(move |e, w, _| e.save_to(own, w)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(setting_in_file(&path), "{file}: the saved file has the setting");
        let again = s.dir().join("again").with_extension(path.extension().unwrap());
        std::fs::copy(&path, &again).unwrap();
        open_by(&mut s, Entry::OpenOrRaise, &again);
        assert_bar(&mut s, &format!("{file} opened again"));
    }
}

/// T21: `--export pdf` (no window, no person to answer) converts the file with no question and no bar (expected to pass before the change too:
/// a guard that nothing is put in the way of the conversion).
fn t21_export() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in RO {
        let out = root.join("target/issue460-export");
        let _ = std::fs::remove_dir_all(&out);
        let src = crate::shell::scenario::fixture(file);
        let args = crate::parse_args_from(vec!["--export".into(), "pdf".into(), "--out-dir".into(), out.display().to_string(), src.display().to_string()]).unwrap();
        crate::run_export(&args, "pdf").unwrap_or_else(|e| panic!("{file}: {e}"));
        let pdf = out.join(src.with_extension("pdf").file_name().unwrap());
        assert!(pdf.exists(), "{file}: the PDF is written");
    }
}

/// T22: a window opened with `--read-only` (it is read-only already) opens the file with no question and no bar of the recommendation (its
/// ［編集］ would take the window's read-only away), and stays read-only.
fn t22_read_only_flag() {
    let _probe = buttons::Probe::new();
    for file in RO {
        let mut s = Scenario::start_view();
        s.update(|e, _, _| e.read_only = true);
        let path = copy_in(&s, file);
        open_by(&mut s, Entry::Launch, &path);
        assert!(s.with(|e, _| e.has_document && !e.ask_open()), "{file}: no question with --read-only");
        assert!(!bar_up(&mut s), "{file}: no bar of the recommendation with --read-only");
        assert!(s.with(|e, _| e.is_read_only()), "{file}: still read-only");
    }
}

/// T23: the file read again in its window (changed by another program: 読み込み直す) keeps its state (design D4): before ［編集］ the bar
/// stays, after it the document stays edited and written over; no question either way.
fn t23_reload() {
    let _probe = buttons::Probe::new();
    for file in RO {
        for pressed in [false, true] {
            let what = format!("{file}, ［編集］ {pressed}");
            let mut s = Scenario::start_view();
            let path = copy_in(&s, file);
            open_by(&mut s, Entry::Open, &path);
            assert!(bar_up(&mut s), "{what}: the bar");
            if pressed {
                press_edit(&mut s);
            }
            s.update(|e, w, cx| e.reload_external_update(w, cx));
            s.wait(800);
            assert!(s.with(|e, _| !e.ask_open() && e.has_document), "{what}: no question");
            assert_eq!(bar_up(&mut s), !pressed, "{what}: the bar as it was");
            assert_eq!(s.with(|e, _| e.can_overwrite_own_file()), pressed, "{what}: written over as it was");
            assert_eq!(title(&mut s).contains(&read_only_word()), !pressed, "{what}: the title as it was");
        }
    }
}

/// T24 (design D2): ファイル ▸ ブックの保護 ▸ 読み取り専用を推奨 on the sheet screen, as the document's and the presentation's: on, the menu
/// line is checked and the saved file has the setting where Excel reads it; off again, it has nothing.
fn t24_sheet_toggle() {
    let mut s = Scenario::start_view();
    let path = copy_in(&s, "test/editing/issue460/plain.xlsx");
    open_by(&mut s, Entry::Open, &path);
    assert!(s.with(|e, _| e.has_document && !e.ask_open()), "opened without a question");
    assert_eq!(s.menu_state("xlsx.read-only-recommended"), Some((true, false)), "enabled, not checked");
    s.menu("xlsx.read-only-recommended");
    assert_eq!(s.menu_state("xlsx.read-only-recommended"), Some((true, true)), "checked");
    let own = path.clone();
    s.update(move |e, w, _| e.save_to(own, w)).unwrap_or_else(|e| panic!("{e}"));
    assert!(setting_in_file(&path), "the saved file has the setting");
    s.menu("xlsx.read-only-recommended");
    assert_eq!(s.menu_state("xlsx.read-only-recommended"), Some((true, false)), "not checked again");
    let own = path.clone();
    s.update(move |e, w, _| e.save_to(own, w)).unwrap_or_else(|e| panic!("{e}"));
    assert!(!setting_in_file(&path), "the saved file has it no more");
    let wb = String::from_utf8_lossy(&ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap().read("xl/workbook.xml").unwrap()).into_owned();
    assert!(!wb.contains("readOnlyRecommended"), "nothing is left: {wb}");
}
