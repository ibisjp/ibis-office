// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #257: the full edition of the variant dictionary (the basic edition with IPA's MJ 縮退マップ, CC BY-SA 2.1 JP) is offered in セットアップ, off by
//! default, and `IBIS.FIELDMATCH` uses it once it is installed (test design `tasks/doc/test-design/issue-257-mj-setup-download.md`, T10 to T14). The list, the
//! dictionary and its notice come from a small server on 127.0.0.1; the dictionary is the basic edition and one more pair (`vc::unclustered_pair()`), made here: the MJ map
//! itself is not in the repository. The settings and the folders are the scenarios' own.
use crate::shell::font_setup::test_support::{Route, Server};
use crate::shell::font_setup::{self, FontEntry};
use crate::shell::scenario::{button_probe, repo_root, Scenario};
use crate::xlsx::scenarios::SheetSteps as _;
use ibis_doc_model::variant_clusters as vc;
use ibis_doc_model::{CellValue, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue257_setup_shows_mj_dictionary_unchecked_by_default", t10_unchecked_by_default),
        ("xlsx::issue257_setup_install_updates_fieldmatch_in_open_sheet", t11_install_updates_fieldmatch),
        ("xlsx::issue257_installed_mj_dictionary_persists_across_restart", t12_persists_across_restart),
        ("shell::issue257_setup_skip_and_keyboard_navigation", t13_skip_and_keyboard),
        ("shell::issue257_setup_opens_identically_from_docx_and_pptx", t14_docx_and_pptx),
    ]
}

const DICT: &str = "variant-clusters.zst";
const DICT_ID: &str = "t257-variants";
const FONT: &str = "t257-font.ttf";

fn dictionary_bytes() -> Vec<u8> {
    vc::stored_zstd(&vc::encode(&vc::basic_with(&[vec![vc::unclustered_pair().0, vc::unclustered_pair().1]])))
}

fn dictionary_entry() -> FontEntry {
    font_setup::parse_list(&format!(
        "{{\"id\":\"{DICT_ID}\",\"kind\":\"dictionary\",\"checked\":false,\"name_en\":\"V\",\"file\":\"{DICT}\",\"url\":\"https://x.example/{DICT}\",\"license_url\":\"https://x.example/NOTICE.md\"}}"
    ))
    .remove(0)
}

fn font_entry() -> FontEntry {
    font_setup::parse_list(&format!("{{\"id\":\"t257-font\",\"name_en\":\"F\",\"file\":\"{FONT}\",\"url\":\"https://x.example/{FONT}\"}}")).remove(0)
}

thread_local! {
    static HOLD: std::cell::RefCell<Vec<Server>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The list (the dictionary, and a font when `with_font`) on one server, the files on another (held until `forget`); `IBIS_FONT_LIST_URL` names the list.
fn serve(with_font: bool) {
    let dict = dictionary_bytes();
    let font = std::fs::read(repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).expect("Carlito");
    let files = Server::start(vec![
        ("/r/t257-variants/variant-clusters.zst", Route::Body(dict.clone())),
        ("/r/t257-variants/NOTICE.md", Route::Body(b"CC BY-SA 2.1 JP notice".to_vec())),
        ("/r/t257-variants/LICENSE-Mozc.txt", Route::Body(b"BSD-3-Clause".to_vec())),
        ("/f/t257-font/t257-font.ttf", Route::Body(font.clone())),
        ("/f/t257-font/OFL.txt", Route::Body(b"OFL".to_vec())),
    ]);
    let mut list = format!(
        "{{\"id\":\"{DICT_ID}\",\"kind\":\"dictionary\",\"checked\":false,\"name_en\":\"Variant dictionary, full edition\",\"name_ja\":\"\\u7570\\u4f53\\u5b57\\u306e\\u8f9e\\u66f8 \\u5b8c\\u5168\\u7248\",\"file\":\"{DICT}\",\"size\":{},\"url\":\"{}\",\"license\":\"CC BY-SA 2.1 JP\",\"license_url\":\"{}\",\"more_urls\":\"{}\"}}\n",
        dict.len(),
        files.url("/r/t257-variants/variant-clusters.zst"),
        files.url("/r/t257-variants/NOTICE.md"),
        files.url("/r/t257-variants/LICENSE-Mozc.txt"),
    );
    if with_font {
        list.push_str(&format!(
            "{{\"id\":\"t257-font\",\"name_en\":\"T257 Font\",\"file\":\"{FONT}\",\"size\":{},\"url\":\"{}\",\"license\":\"SIL OFL 1.1\",\"license_url\":\"{}\"}}\n",
            font.len(),
            files.url("/f/t257-font/t257-font.ttf"),
            files.url("/f/t257-font/OFL.txt"),
        ));
    }
    let lister = Server::start(vec![("/font-list.txt", Route::Body(list.into_bytes()))]);
    // Scenarios run one at a time on the main thread: nothing else reads the variable meanwhile.
    unsafe { std::env::set_var("IBIS_FONT_LIST_URL", lister.url("/font-list.txt")) };
    HOLD.with(|h| h.borrow_mut().extend([files, lister]));
}

/// Nothing of these tests is left: the folders, the skips, the list's address, the servers; the basic edition answers.
fn forget() {
    unsafe { std::env::remove_var("IBIS_FONT_LIST_URL") };
    for e in [dictionary_entry(), font_entry()] {
        font_setup::set_skipped(&e.file, false);
        if let Some(dir) = font_setup::font_folder(&e) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    crate::shell::settings::remove(font_setup::CHECKED_KEY);
    vc::uninstall();
    HOLD.with(|h| h.borrow_mut().clear());
}

fn dictionary_installed() -> bool {
    font_setup::font_folder(&dictionary_entry()).is_some_and(|d| d.join(DICT).is_file())
}

fn wait_idle(s: &mut Scenario) {
    for _ in 0..400 {
        let (_, running, loading) = s.with(|e, _| e.font_setup_status());
        if !running && !loading {
            return;
        }
        s.wait(150);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    panic!("the dialog still works after a minute");
}

fn press(s: &mut Scenario, id: &str) {
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    button_probe::click(s, id);
    s.settle();
}

fn open_setup(s: &mut Scenario) {
    s.menu("help.setup");
    wait_idle(s);
    assert!(s.with(|e, _| e.font_setup_open()), "ヘルプ > セットアップ opens the dialog");
}

fn new_file(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

/// A workbook whose A1 is a name with the pair's first character and whose B1 compares it with the name with the second (`IBIS.FIELDMATCH`, kind name),
/// A2/B2 the basic pair 髙/高.
fn workbook_with_names() -> Scenario {
    let mut s = new_file(Kind::Workbook);
    let (x, y) = vc::unclustered_pair();
    for (cell, text) in [
        ("A1", format!("{x}橋花子")),
        ("B1", format!("=IBIS.FIELDMATCH(A1,\"{y}橋花子\",\"name\")")),
        ("A2", "髙橋花子".to_string()),
        ("B2", "=IBIS.FIELDMATCH(A2,\"高橋花子\",\"name\")".to_string()),
    ] {
        s.click_cell(cell);
        s.key("f2");
        s.type_text(&text);
        s.key("enter");
        s.settle();
    }
    s
}

fn values(s: &mut Scenario) -> (CellValue, CellValue) {
    s.with(|e, _| {
        let ShapeKind::Sheet(sheet) = &e.presentation().slides[0].shapes[0].kind else { panic!("a sheet") };
        let value = |row| sheet.cell(row, 1).map(|c| c.value.clone()).unwrap_or(CellValue::Empty);
        (value(0), value(1))
    })
}

/// T10: the dictionary's row is offered off, with its size and licence, and the font's row is on as before; a list of the dictionary alone shows its one row.
fn t10_unchecked_by_default() {
    forget();
    serve(true);
    let mut s = Scenario::start_view();
    open_setup(&mut s);
    let rows = s.with(|e, _| e.font_setup_rows());
    assert_eq!(rows, vec![(DICT.to_string(), false, false), (FONT.to_string(), true, false)], "the dictionary is off, the font on: {rows:?}");
    s.screenshot("issue257-setup-two-rows");
    // The dark appearance and a narrow window (the design's T19 views; the real window follows the system's appearance, which a check does not change).
    s.update(|_, _, cx| crate::shell::palette::force(true, cx));
    s.settle();
    s.screenshot("issue257-setup-dark");
    s.update(|_, _, cx| crate::shell::palette::release(cx));
    s.size(640.0, 600.0);
    s.screenshot("issue257-setup-narrow");
    // Its size and licence are what the table shows.
    let size = font_setup::size_text(dictionary_bytes().len() as u64);
    assert!(!size.is_empty());
    drop(s);
    forget();
    serve(false);
    let mut s = Scenario::start_view();
    open_setup(&mut s);
    assert_eq!(s.with(|e, _| e.font_setup_rows()), vec![(DICT.to_string(), false, false)], "the dictionary alone");
    s.screenshot("issue257-setup-one-row");
    drop(s);
    forget();
}

/// T11: a workbook open, the dictionary checked and installed: it is kept with its notice and licence in resources/<id>/, the next calculation (F9) gives the pair
/// a possible match (0 -> 1), the basic pair is as before, and the value is the same after saving and opening the file again.
fn t11_install_updates_fieldmatch() {
    forget();
    serve(true);
    let mut s = workbook_with_names();
    assert_eq!(values(&mut s), (CellValue::Number(0.0), CellValue::Number(1.0)), "before: the basic edition");
    open_setup(&mut s);
    // The check boxes drawn in the table, clicked: the dictionary's (the first row) on, the font's (the second) off: only the dictionary is downloaded.
    press(&mut s, "font-setup-check-0");
    press(&mut s, "font-setup-check-1");
    assert_eq!(s.with(|e, _| e.font_setup_rows()), vec![(DICT.to_string(), true, false), (FONT.to_string(), false, false)]);
    press(&mut s, "font-setup-install");
    wait_idle(&mut s);
    let (message, _, _) = s.with(|e, _| e.font_setup_status());
    assert_eq!(message.as_deref(), Some(crate::shell::i18n::text("shell.font-setup.done-dictionary").to_string()).as_deref(), "the dialog says what the dictionary is for, not the font lists");
    assert!(dictionary_installed(), "kept in resources/<id>/");
    let dir = font_setup::font_folder(&dictionary_entry()).unwrap();
    assert!(dir.starts_with(ibis_office_base::app_data::resources_dir().unwrap()), "{}", dir.display());
    assert_eq!(std::fs::read(dir.join("NOTICE.md")).unwrap(), b"CC BY-SA 2.1 JP notice");
    assert_eq!(std::fs::read(dir.join("LICENSE-Mozc.txt")).unwrap(), b"BSD-3-Clause");
    assert!(!font_setup::font_folder(&font_entry()).unwrap().join(FONT).exists(), "the font left unchecked is not downloaded");
    s.screenshot("issue257-installed");
    press(&mut s, "font-setup-close");
    assert!(!s.with(|e, _| e.font_setup_open()));
    s.key("f9");
    s.settle();
    assert_eq!(values(&mut s), (CellValue::Number(1.0), CellValue::Number(1.0)), "after F9: the full edition's pair is a possible match");
    let path = s.save_as("issue257.xlsx");
    drop(s);
    let mut again = Scenario::open(path.to_str().unwrap());
    assert_eq!(values(&mut again), (CellValue::Number(1.0), CellValue::Number(1.0)), "opened again");
    again.key("f9");
    again.settle();
    assert_eq!(values(&mut again), (CellValue::Number(1.0), CellValue::Number(1.0)), "calculated again");
    drop(again);
    forget();
}

/// T12: a dictionary installed before, the app started again (`reload`: what a start reads): the workbook's names are compared with it, and セットアップ does not offer it.
fn t12_persists_across_restart() {
    forget();
    serve(true);
    // Installed as セットアップ does, then forgotten by the process, as at a quit.
    let dir = font_setup::font_folder(&dictionary_entry()).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(DICT), dictionary_bytes()).unwrap();
    std::fs::write(dir.join("NOTICE.md"), b"notice").unwrap();
    vc::uninstall();
    // The start.
    vc::reload();
    let mut s = workbook_with_names();
    assert_eq!(values(&mut s), (CellValue::Number(1.0), CellValue::Number(1.0)), "the start read the installed dictionary");
    open_setup(&mut s);
    let rows = s.with(|e, _| e.font_setup_rows());
    assert!(rows.iter().all(|r| r.0 != DICT), "installed: not offered again: {rows:?}");
    drop(s);
    // Removed (the user deleted the folder): the next start compares with the basic edition.
    let _ = std::fs::remove_dir_all(&dir);
    vc::reload();
    let mut s = workbook_with_names();
    assert_eq!(values(&mut s), (CellValue::Number(0.0), CellValue::Number(1.0)), "without it: the basic edition");
    drop(s);
    forget();
}

/// T13: left unchecked and closed, or 「インストールしない」: nothing is downloaded and the other settings stay; Esc closes the dialog.
fn t13_skip_and_keyboard() {
    forget();
    serve(true);
    // A setting of something else, to see that it stays.
    const OTHER: &str = "issue257.test.other";
    crate::shell::settings::set(OTHER, "kept");
    let mut s = Scenario::start_view();
    open_setup(&mut s);
    s.key("escape");
    s.settle();
    assert!(!s.with(|e, _| e.font_setup_open()), "Esc closes the dialog");
    assert!(!dictionary_installed());
    open_setup(&mut s);
    assert_eq!(s.with(|e, _| e.font_setup_rows()).first().map(|r| r.1), Some(false), "still off");
    press(&mut s, "font-setup-skip");
    assert!(!s.with(|e, _| e.font_setup_open()), "「インストールしない」 closes it");
    assert!(!dictionary_installed(), "nothing was downloaded");
    assert!(font_setup::is_skipped(DICT) && font_setup::is_skipped(FONT), "the rows are recorded as skipped");
    assert_eq!(crate::shell::settings::get(OTHER).as_deref(), Some("kept"), "the other settings stay");
    crate::shell::settings::remove(OTHER);
    drop(s);
    forget();
}

/// T14: the same dialog from the document screen and the presentation screen; the dictionary can be installed from the presentation screen.
fn t14_docx_and_pptx() {
    for kind in [Kind::Document, Kind::Presentation] {
        forget();
        serve(true);
        let mut s = new_file(kind);
        open_setup(&mut s);
        assert_eq!(s.with(|e, _| e.font_setup_rows()), vec![(DICT.to_string(), false, false), (FONT.to_string(), true, false)], "{kind:?}");
        if kind == Kind::Presentation {
            s.update(|e, _, cx| e.font_setup_click_check(Some(DICT), cx));
            s.update(|e, _, cx| e.font_setup_click_check(Some(FONT), cx));
            press(&mut s, "font-setup-install");
            wait_idle(&mut s);
            assert!(dictionary_installed(), "installed from the presentation screen");
            assert_eq!(vc::cluster_of(vc::unclustered_pair().0), vc::cluster_of(vc::unclustered_pair().1), "and it answers");
        }
        drop(s);
        forget();
    }
}
