// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0301: the first Android edition has no AI Assistant, no download of fonts and no verifiable credentials (the user's decisions of 2026-12-23; design: `tasks/doc/test-design/K0301.md`,
//! the numbers G01, T01... are that document's). Android is `mobile_os::ForcedAndroidOs`; a computer and iOS (`ForcedMobileOs`) stay as they are. The list of fonts
//! comes from a server on 127.0.0.1, and the only connection to an AI service is a made-up one to a port nobody listens on: nothing goes to the internet.
use crate::shell::ai::connection::{self, Connection, Service, Status};
use crate::shell::chrome::MenuEntry;
use crate::shell::font_setup::test_support::{Route, Server};
use crate::shell::font_setup::{self, CHECKED_KEY};
use crate::shell::infobar::InfoBarKind;
use crate::shell::mobile_os::{ForcedAndroidOs, ForcedMobileOs};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings_dialog::{self, CATEGORY_AI};
use crate::xlsx::ext::*;
use ibis_formats::Kind;

const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];
/// The verifiable credentials of the spreadsheet screen: the command of データ > 検証可能な資格情報 and the row of the sidebar menu.
const VC_COMMAND: &str = "xlsx.show-verifiable-credentials";
const VC_ROW: &str = "sidebar.verifiable-credentials";
const AI_ROW: &str = "sidebar.ai-assistant";
/// The AI Assistant's keys on every system (`ai::panel::shortcut`: the first on a Mac, the second elsewhere).
const AI_KEYS: [&str; 2] = ["ctrl-cmd-a", "alt-shift-a"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0301_g01_a_computer_keeps_the_assistant", g01_computer_assistant),
        ("shell::k0301_g02_a_computer_keeps_the_font_setup", g02_computer_fonts),
        ("shell::k0301_g03_ios_is_as_it_was", g03_ios),
        ("shell::k0301_g04_a_missing_typeface_says_nothing_and_is_drawn_the_same", g04_missing_typeface),
        ("shell::k0301_g05_the_menus_have_no_empty_groups", g05_separators),
        ("shell::k0301_g06_a_computer_and_ios_keep_the_verifiable_credentials", g06_credentials),
        ("shell::k0301_t01_no_button_in_the_title_row", t01_title_button),
        ("shell::k0301_t02_no_row_in_the_menus_or_their_search", t02_menus),
        ("shell::k0301_t03_the_keys_and_the_command_do_not_open_the_panel", t03_keys_and_command),
        ("shell::k0301_t04_the_settings_have_no_ai_page", t04_settings),
        ("shell::k0301_t05_an_older_version_s_connection_brings_nothing_back", t05_old_settings),
        ("shell::k0301_t06_no_setup_in_the_help_menu", t06_help_setup),
        ("shell::k0301_t07_a_start_asks_for_no_list", t07_startup),
        ("shell::k0301_t08_a_pdf_without_its_fonts_offers_no_download", t08_pdf_bar),
        ("shell::k0301_t09_no_row_of_the_verifiable_credentials", t09_credential_rows),
        ("shell::k0301_t10_the_command_does_not_open_the_verifiable_credentials", t10_credential_command),
    ]
}

fn ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(i) => out.push(i.id),
            MenuEntry::Submenu(sub) => ids(&sub.items, out),
            _ => {}
        }
    }
}

/// Every line of the menus (the classic ones the keys use, and the menu bar's).
fn lines(s: &mut Scenario) -> Vec<&'static str> {
    s.with(|e, _| {
        let mut out = Vec::new();
        e.menus().menus.iter().chain(e.menu_bar_menus().menus.iter()).for_each(|(_, entries)| ids(entries, &mut out));
        out
    })
}

fn start_lines(s: &mut Scenario) -> Vec<&'static str> {
    s.with(|e, _| {
        let mut out = Vec::new();
        e.start_menus().iter().for_each(|(_, entries)| ids(entries, &mut out));
        out
    })
}

fn searched(s: &mut Scenario, id: &str) -> bool {
    s.with(|e, _| e.command_search_items().into_iter().any(|i| i.id == id))
}

fn document(kind: Kind) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(1200., 800.);
    s.settle();
    s
}

fn panel_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.ai_panel.is_some())
}

/// Whether the control `id` is drawn now.
fn drawn(s: &mut Scenario, id: &str) -> bool {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    buttons::bounds(id).is_some()
}

/// A connection as an older version left it in the settings file (made-up values; the port has no server).
struct OldConnection;
impl OldConnection {
    fn new() -> Self {
        connection::replace_vault_for_scenarios();
        connection::save(&Connection {
            id: "a1old".into(),
            name: "a1old".into(),
            service: Service::Compat,
            base_url: "http://127.0.0.1:9/v1".into(),
            env: None,
            status: Status::Untested,
            region: String::new(),
            api_format: Default::default(),
            reasoning: String::new(),
        });
        connection::select("a1old");
        Self
    }
}
impl Drop for OldConnection {
    fn drop(&mut self) {
        connection::delete("a1old");
    }
}

/// The list of fonts from a server on this computer; the settings are as at the first start of a version until it is dropped.
struct FontList(Server);
impl FontList {
    fn new() -> Self {
        let list = "{\"id\":\"a1-font\",\"name_en\":\"a1 en\",\"name_ja\":\"a1 ja\",\"file\":\"a1-font.ttf\",\"size\":10,\"url\":\"https://127.0.0.1:9/a1-font.ttf\",\"license\":\"SIL OFL 1.1\",\"license_url\":\"https://127.0.0.1:9/OFL.txt\"}\n";
        let server = Server::start(vec![("/font-list.txt", Route::Body(list.as_bytes().to_vec()))]);
        // Scenarios run one at a time on the main thread: nothing else reads the variable meanwhile.
        unsafe { std::env::set_var("IBIS_FONT_LIST_URL", server.url("/font-list.txt")) };
        crate::shell::settings::remove(CHECKED_KEY);
        font_setup::set_skipped("a1-font.ttf", false);
        Self(server)
    }
}
impl Drop for FontList {
    fn drop(&mut self) {
        unsafe { std::env::remove_var("IBIS_FONT_LIST_URL") };
        crate::shell::settings::remove(CHECKED_KEY);
    }
}

/// Give what runs in the background real time and the scenario's clock, for about five seconds of the latter.
fn let_it_run(s: &mut Scenario, mut done: impl FnMut(&mut Scenario) -> bool) -> bool {
    for _ in 0..60 {
        if done(s) {
            return true;
        }
        s.wait(100);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    done(s)
}

/// G01: on a computer the assistant has its button, its row and its settings page, and its key opens it.
fn g01_computer_assistant() {
    let _probe = buttons::Probe::new();
    assert!(settings_dialog::category_listed(CATEGORY_AI), "設定 > AI is listed");
    for kind in KINDS {
        let mut s = document(kind);
        assert!(drawn(&mut s, "ai-assistant"), "{kind:?}: the title row's button");
        assert!(lines(&mut s).contains(&AI_ROW), "{kind:?}: the Window menu's row");
        // On a Mac ⌃⌘A selects all the shapes while a slide has the keys (`slide_view.rs` takes any ⌘A), so a presentation opens it by its row here.
        if cfg!(target_os = "macos") && kind == Kind::Presentation {
            s.update(|e, window, cx| e.open_sidebar_row_for_scenarios(AI_ROW, window, cx));
        } else {
            s.key(if cfg!(target_os = "macos") { AI_KEYS[0] } else { AI_KEYS[1] });
        }
        s.settle();
        assert!(panel_open(&mut s), "{kind:?}: the panel opens");
    }
}

/// G02: on a computer ヘルプ > セットアップ is there and opens the dialog, and the first start of a version reads the list.
fn g02_computer_fonts() {
    let list = FontList::new();
    let mut s = document(Kind::Document);
    s.with_app(crate::shell::font_setup_dialog::start);
    assert!(let_it_run(&mut s, |s| s.with(|e, _| e.font_setup_open())), "the start opens the dialog");
    assert!(list.0.requests() > 0, "and read the list");
    drop(s);
    let mut s = document(Kind::Workbook);
    s.menu("help.setup");
    assert!(s.with(|e, _| e.font_setup_open()), "the Help menu opens the dialog");
}

/// G03: iOS is not part of the decision: the same entries as before.
fn g03_ios() {
    let _ios = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    assert!(settings_dialog::category_listed(CATEGORY_AI), "設定 > AI is listed");
    for kind in KINDS {
        let mut s = document(kind);
        assert!(drawn(&mut s, "ai-assistant"), "{kind:?}: the title row's button");
        let lines = lines(&mut s);
        assert!(lines.contains(&AI_ROW) && lines.contains(&"help.setup"), "{kind:?}: the rows");
    }
}

/// G04: a typeface the system lacks is drawn with its stand-in and nothing is said, on Android as on a computer (the same picture).
fn g04_missing_typeface() {
    let file = "test/corpus-report/pptx/missing-font-substitute-arial.pptx";
    if !crate::shell::scenario::repo_root().join(file).exists() {
        eprintln!("skipped: {file} is not here");
        return;
    }
    let open = || {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        s.settle();
        assert_eq!(s.with(|e, _| e.infobar_kind()), None, "no bar about the typeface");
        assert!(!s.with(|e, _| e.font_setup_open()) && s.with(|e, _| e.alert.is_none()), "no dialog about it");
        s.with(|e, _| e.missing_fonts())
    };
    let computer = open();
    assert!(!computer.is_empty(), "setup: the file names a typeface that is not here");
    let _android = ForcedAndroidOs::new();
    assert_eq!(open(), computer, "the same typefaces are stood in for");
}

/// G05: no menu begins or ends with a separator or has two in a row, on Android as on a computer.
fn g05_separators() {
    fn check(entries: &[MenuEntry], of: &str) {
        let separator = |e: Option<&MenuEntry>| matches!(e, Some(MenuEntry::Separator));
        assert!(!separator(entries.first()) && !separator(entries.last()), "{of}: a separator at an end");
        assert!(!entries.windows(2).any(|w| separator(w.first()) && separator(w.last())), "{of}: two separators in a row");
        for entry in entries {
            if let MenuEntry::Submenu(sub) = entry {
                assert!(!sub.items.is_empty(), "{of}: an empty submenu");
                check(&sub.items, of);
            }
        }
    }
    let _android = ForcedAndroidOs::new();
    for kind in KINDS {
        let mut s = document(kind);
        s.with(|e, _| e.menu_bar_menus().menus.iter().for_each(|(id, entries)| check(entries, &format!("{kind:?} {id:?}"))));
    }
    let mut s = Scenario::start_view();
    s.with(|e, _| e.start_menus().iter().for_each(|(id, entries)| check(entries, &format!("start {id:?}"))));
}

/// T01: no button of the assistant in the title row: a tablet's width and a phone's, with a document and with none.
fn t01_title_button() {
    let _android = ForcedAndroidOs::new();
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for (w, h) in [(1200., 800.), (402., 800.)] {
            let mut s = document(kind);
            s.size(w, h);
            assert!(!drawn(&mut s, "ai-assistant"), "{kind:?} at {w}: no button");
        }
    }
    let mut s = Scenario::start_view();
    assert!(!drawn(&mut s, "ai-assistant"), "the start window: no button");
}

/// T02: no row of the assistant in the menus, and the menu search does not find it.
fn t02_menus() {
    let _android = ForcedAndroidOs::new();
    for kind in KINDS {
        let mut s = document(kind);
        assert!(!lines(&mut s).contains(&AI_ROW), "{kind:?}: no row");
        assert!(!searched(&mut s, AI_ROW), "{kind:?}: not found by the search");
        assert!(!crate::shell::sidebars::of(kind).iter().any(|d| d.id == AI_ROW && d.listed()), "{kind:?}: not one of the listed sidebars");
    }
}

/// T03: neither the keys (a Mac's and the others'), nor the command by its id, nor the call every entry ends in opens the panel.
fn t03_keys_and_command() {
    let _android = ForcedAndroidOs::new();
    for kind in KINDS {
        let mut s = document(kind);
        for key in AI_KEYS {
            s.key(key);
            s.settle();
            assert!(!panel_open(&mut s), "{kind:?}: {key}");
        }
        s.update(|e, window, cx| e.open_sidebar_row_for_scenarios(AI_ROW, window, cx));
        assert!(!panel_open(&mut s), "{kind:?}: the command");
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        assert!(!panel_open(&mut s), "{kind:?}: the call itself");
    }
}

/// T04: the settings have no AI page: not listed, and asked for by its number (as an outside call could) another page is shown, wide and narrow.
fn t04_settings() {
    let _android = ForcedAndroidOs::new();
    let _probe = buttons::Probe::new();
    assert!(!settings_dialog::category_listed(CATEGORY_AI), "設定 > AI is not listed");
    for width in [1200., 402.] {
        let mut s = document(Kind::Document);
        s.size(width, 800.);
        s.update(|e, window, cx| settings_dialog::open_in_editor(e, CATEGORY_AI, window, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "setup: the settings are open");
        for id in ["settings-ai-apply-ask", "settings-ai-apply-auto", "settings-ai-send-log"] {
            assert!(!drawn(&mut s, id), "at {width}: {id} is not drawn");
        }
        settings_dialog::reset_last_category_for_test();
    }
}

/// T05: the settings of an older version that had a connection: nothing of the assistant shows or opens, and what the file has is not thrown away.
fn t05_old_settings() {
    let _old = OldConnection::new();
    let _android = ForcedAndroidOs::new();
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.settle();
    assert!(!panel_open(&mut s) && !drawn(&mut s, "ai-assistant"), "no panel, no button");
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    assert!(!panel_open(&mut s), "it does not open either");
    assert!(connection::list().iter().any(|c| c.id == "a1old"), "the connection is still in the settings file");
}

/// T06: no セットアップ in a document's ヘルプ menu, in the start window's, or in the search; the call it ends in opens nothing and asks for no list.
fn t06_help_setup() {
    let list = FontList::new();
    // The call every entry ends in, as the command of a computer's menu has it.
    let open = {
        let mut s = document(Kind::Document);
        s.with(|e, _| e.menus().find_mut("help.setup").and_then(|item| item.handler.clone())).expect("setup: a computer has the command")
    };
    let _android = ForcedAndroidOs::new();
    for kind in KINDS {
        let mut s = document(kind);
        assert!(!lines(&mut s).contains(&"help.setup"), "{kind:?}: no セットアップ");
        assert!(!searched(&mut s, "help.setup"), "{kind:?}: not found by the search");
        s.update(|e, window, cx| open(e, window, cx));
        assert!(!let_it_run(&mut s, |s| s.with(|e, _| e.font_setup_open())), "{kind:?}: the call opens nothing");
    }
    let mut s = Scenario::start_view();
    assert!(!start_lines(&mut s).contains(&"help.setup"), "the start window");
    assert_eq!(list.0.requests(), 0, "no list was asked for");
}

/// T07: the first start of a version, with a document and with none, asks for no list and opens nothing.
fn t07_startup() {
    let list = FontList::new();
    let _android = ForcedAndroidOs::new();
    for start in [true, false] {
        let mut s = if start { Scenario::start_view() } else { document(Kind::Document) };
        s.with_app(crate::shell::font_setup_dialog::start);
        assert!(!let_it_run(&mut s, |s| s.with(|e, _| e.font_setup_open())), "start window {start}: nothing opens");
        assert_eq!(list.0.requests(), 0, "start window {start}: no list was asked for");
    }
}

/// T08: a PDF whose Japanese font is neither embedded nor on the system: a computer offers the download, Android shows the page with no bar.
fn t08_pdf_bar() {
    struct NoFonts;
    impl Drop for NoFonts {
        fn drop(&mut self) {
            ibis_office_pdf::cjk_fallback::pretend_no_fonts(false);
        }
    }
    let file = super::issue235_viewer::cjk_pdf_file("android1-cjk.pdf");
    ibis_office_pdf::cjk_fallback::pretend_no_fonts(true);
    let _back = NoFonts;
    let kind = |file: &str| {
        let mut s = Scenario::open(file);
        s.settle();
        s.with(|e, _| (e.kind(), e.infobar_kind()))
    };
    assert_eq!(kind(&file), (Kind::Pdf, Some(InfoBarKind::MissingCjkFont)), "a computer: the bar");
    let _android = ForcedAndroidOs::new();
    assert_eq!(kind(&file), (Kind::Pdf, None), "Android: the page and no bar");
}

fn credentials_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.sheet_state().is_some_and(|st| st.panels.verifiable_credentials.is_some()))
}

/// G06: a computer and iOS have both rows of the verifiable credentials, the search finds the command, and it opens the pane.
fn g06_credentials() {
    for ios in [false, true] {
        let _ios = ios.then(ForcedMobileOs::new);
        let mut s = document(Kind::Workbook);
        let rows = lines(&mut s);
        assert!(rows.contains(&VC_COMMAND) && rows.contains(&VC_ROW), "iOS {ios}: the rows");
        assert!(searched(&mut s, VC_COMMAND), "iOS {ios}: found by the search");
        s.menu(VC_COMMAND);
        assert!(credentials_open(&mut s), "iOS {ios}: the command opens the pane");
    }
}

/// T09: neither the Data menu's row nor the sidebar's, and the menu search finds neither.
fn t09_credential_rows() {
    let _android = ForcedAndroidOs::new();
    let mut s = document(Kind::Workbook);
    let rows = lines(&mut s);
    for id in [VC_COMMAND, VC_ROW] {
        assert!(!rows.contains(&id), "{id}: no row");
        assert!(!searched(&mut s, id), "{id}: not found by the search");
    }
    assert!(!crate::shell::sidebars::of(Kind::Workbook).iter().any(|d| d.id == VC_ROW && d.listed()), "not one of the listed sidebars");
    drop(s);
    let mut s = Scenario::start_view();
    assert!(!start_lines(&mut s).iter().any(|id| [VC_COMMAND, VC_ROW].contains(id)), "the start window");
}

/// T10: neither the row by its id nor the call every entry ends in opens the pane.
fn t10_credential_command() {
    let _android = ForcedAndroidOs::new();
    let mut s = document(Kind::Workbook);
    s.update(|e, window, cx| e.open_sidebar_row_for_scenarios(VC_ROW, window, cx));
    s.settle();
    assert!(!credentials_open(&mut s), "the row by its id");
    s.update(|e, window, cx| e.open_verifiable_credentials(window, cx));
    s.settle();
    assert!(!credentials_open(&mut s), "the call itself");
}
