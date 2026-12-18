// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #293 (design `tasks/doc/design/293-xml-view.md`) and K0174 (`tasks/doc/test-design/K0174-xml-view-setting-page.md`):
//! an XML file opens as a read-only list of its fields; a display definition (`*.view.json`) next to it, or in the
//! shared folder, names the fields; shared definitions that conflict stop the open with a message box that opens the folder;
//! 設定 > ドキュメント opens the folder (moved from 設定 > 一般 in K0174).
//! The shared folder of a scenario is under `target/scenario-user-data` (never the user's own).

use super::Scenario;
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0293_an_xml_file_opens_as_a_read_only_list_saved_as_a_new_document", plain_list),
        ("shell::k0293_a_shared_definition_names_the_fields_and_a_sibling_one_comes_first", shared_and_sibling),
        ("shell::k0293_conflicting_shared_definitions_stop_the_open_and_offer_the_folder", conflict),
        ("shell::k0293_settings_document_has_the_button_to_open_the_definitions_folder", settings_button),
        ("shell::k0174_t01_t02_t06_t07_document_and_general_pages", k0174_t01_t02_t06_t07_document_and_general_pages),
        ("shell::k0174_t03_t04_open_folder_failure_and_settings_file", k0174_t03_t04_open_folder_failure_and_settings_file),
        ("shell::k0174_t08_t10_t11_screens_narrow_and_keyboard", k0174_t08_t10_t11_screens_narrow_and_keyboard),
        ("shell::k0174_t09_nineteen_languages_and_overflow", k0174_t09_nineteen_languages_and_overflow),
        ("shell::k0174_t12_t14_t15_t16_rules_and_search", k0174_t12_t14_t15_t16_rules_and_search),
    ]
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/structured-preview").join(name)
}

/// A folder of the scenario's own under `target/scenario/k0293`, emptied.
fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/k0293").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// The shared definitions folder (emptied) and a guard that empties it again.
struct Shared(PathBuf);

impl Shared {
    fn new() -> Self {
        let dir = ibis_office_base::app_data::base().expect("the scenario's data folder").join("ibisOffice").join("xml-views");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn paragraphs(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        e.presentation()
            .flow
            .as_ref()
            .map(|flow| flow.body.iter().filter_map(|b| if let ibis_doc_model::flow::Block::Paragraph(p) = b { Some(p.text().to_string()) } else { None }).collect())
            .unwrap_or_default()
    })
}

/// A window with a document in it; the XML is opened into it by the window's own open (the harness's `Scenario::open` copies the file away from its definition).
fn window() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s
}

fn open_xml(s: &mut Scenario, xml: &Path) {
    s.update(|e, w, cx| e.open_path(xml.to_path_buf(), None, w, cx));
    s.settle();
    s.wait(300);
    s.settle();
}

fn plain_list() {
    let _shared = Shared::new();
    let dir = work_dir("plain");
    let xml = dir.join("training.xml");
    std::fs::copy(fixture("training.xml"), &xml).unwrap();
    let mut s = window();
    open_xml(&mut s, &xml);
    s.screenshot("plain-list");
    let lines = paragraphs(&mut s);
    assert!(lines[0].contains("XML"), "the title says what it is: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("研修名") && l.contains("安全研修（サンプル）")), "an element and its text: {lines:?}");
    assert!(lines.iter().any(|l| l.contains("管理番号") && l.contains("00123")), "{lines:?}");
    // The XML is not the document's file: saving asks where (a new .docx), the XML stays as it is.
    let path = s.with(|e, _| e.file_path());
    assert!(path.is_none(), "the XML is not the file the window saves to: {path:?}");
    // The title keeps the opened XML file's name (K0173), while Save As offers the .docx target name.
    let name = s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string()).unwrap_or_default());
    assert_eq!(name, "training.xml");
    let save_name = s.with(|e, _| e.save_dialog_name().to_string());
    assert_eq!(save_name, "training.docx");
}

fn shared_and_sibling() {
    let shared = Shared::new();
    let dir = work_dir("shared");
    let xml = dir.join("sample.xml");
    std::fs::copy(fixture("etax/life-insurance.xml"), &xml).unwrap();
    let mut s = window();
    // Without a definition: the plain list (no Japanese names).
    open_xml(&mut s, &xml);
    assert!(!paragraphs(&mut s).iter().any(|l| l.contains("保険会社名")), "no definition yet");
    // A shared definition names the fields and keeps the repeated details.
    std::fs::copy(fixture("etax/life-insurance.view.json"), shared.0.join("life.view.json")).unwrap();
    std::fs::copy(fixture("etax/earthquake-insurance.view.json"), shared.0.join("earthquake.view.json")).unwrap();
    open_xml(&mut s, &xml);
    s.screenshot("shared-definition");
    let lines = paragraphs(&mut s);
    assert!(lines.iter().any(|l| l.contains("保険会社名") && l.contains("架空保険株式会社")), "{lines:?}");
    for amount in ["48,000 円", "126,000 円"] {
        assert!(lines.iter().any(|l| l.contains("保険料") && l.contains(amount)), "{amount}: {lines:?}");
    }
    assert!(lines.iter().any(|l| l.contains("明細 2")), "the repeated details stay separate: {lines:?}");
    // A definition next to the XML comes before the shared ones.
    let own = std::fs::read_to_string(fixture("etax/life-insurance.view.json")).unwrap().replace("合成サンプル", "個別定義");
    std::fs::write(dir.join("sample.view.json"), own).unwrap();
    open_xml(&mut s, &xml);
    assert!(paragraphs(&mut s)[2].contains("個別定義"), "the sibling definition wins: {:?}", paragraphs(&mut s));
}

fn conflict() {
    let shared = Shared::new();
    let dir = work_dir("conflict");
    let xml = dir.join("sample.xml");
    std::fs::copy(fixture("etax/life-insurance.xml"), &xml).unwrap();
    for name in ["profile-a.view.json", "duplicate.view.json"] {
        std::fs::copy(fixture("etax/life-insurance.view.json"), shared.0.join(name)).unwrap();
    }
    let mut s = window();
    open_xml(&mut s, &xml);
    s.screenshot("conflict");
    let (message, labels) = s.with(|e, _| e.ask.as_ref().map(|a| (a.message.to_string(), a.labels.clone().map(|(a, b)| (a.to_string(), b.to_string()))))).expect("the open stops with a question");
    assert!(message.contains("duplicate.view.json") && message.contains("profile-a.view.json"), "the conflicting files are named: {message}");
    assert!(message.contains("sample.xml"), "{message}");
    assert!(!message.contains('\u{1}'), "the mark of the conflict is not shown: {message}");
    let (open, close) = labels.expect("the buttons are named");
    assert!(open.contains("表示定義フォルダー") || open.contains("View Definitions"), "{open}");
    assert!(!close.is_empty());
    // Taking the extra one out lets the file open.
    std::fs::remove_file(shared.0.join("duplicate.view.json")).unwrap();
    s.update(|e, _, cx| e.answer_ask(false, cx));
    open_xml(&mut s, &xml);
    assert!(paragraphs(&mut s).iter().any(|l| l.contains("保険会社名")), "opens with the remaining definition");
}

/// K0174 T17 (updated from #293): the button lives on the Document settings page (`CATEGORY_DOCUMENT`), and is absent from General (0).
fn settings_button() {
    use crate::shell::scenario::button_probe as buttons;
    use crate::shell::settings_dialog as sd;
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
    s.settle();
    s.screenshot("settings-document");
    assert!(buttons::bounds("settings-xml-views-open").is_some(), "T17: Document page has the XML view definitions button: {:?}", buttons::all());

    buttons::clear();
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    assert!(buttons::bounds("settings-xml-views-open").is_none(), "T17: General page must not have the XML view definitions button: {:?}", buttons::all());
}

/// K0174 T01, T02, T06, T07:
/// - T01: Document page (`CATEGORY_DOCUMENT`) shows the heading, note, and open button in both Japanese and English.
/// - T02: Across every listed settings page on this OS, `settings-xml-views-open` appears only on `CATEGORY_DOCUMENT`.
/// - T06: Document page keeps its existing controls in D2-A order (marks -> snap-to-grid -> XML view definitions -> toolbar) and persists toggles.
/// - T07: General page keeps its existing controls in order and has no XML view heading/note/button.
fn k0174_t01_t02_t06_t07_document_and_general_pages() {
    use crate::shell::i18n::{self, Language};
    use crate::shell::scenario::{button_probe as buttons, drawn_texts, forget_drawn_texts};
    use crate::shell::settings_dialog as sd;

    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);

    // T01: Japanese and English heading, note, and button on Document page.
    for lang in [Language::Japanese, Language::English] {
        i18n::show(lang);
        buttons::clear();
        forget_drawn_texts();
        s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
        s.settle();
        assert!(buttons::bounds("settings-xml-views-open").is_some(), "T01 ({lang:?}): button missing");
        let drawn = drawn_texts().join("\n");
        let heading = i18n::text("settings.xml-views").to_string();
        let note_head: String = i18n::text("settings.xml-views.note").chars().take(12).collect();
        let btn_label = i18n::text("settings.xml-views.open").to_string();
        assert!(drawn.contains(&heading), "T01 ({lang:?}): heading {heading:?} not drawn");
        assert!(drawn.contains(&note_head), "T01 ({lang:?}): note prefix {note_head:?} not drawn");
        assert!(drawn.contains(&btn_label), "T01 ({lang:?}): button label {btn_label:?} not drawn");
    }
    i18n::show(Language::Japanese);

    // T02: scan every listed page -> only CATEGORY_DOCUMENT has the button.
    let mut pages_with_button = Vec::new();
    for page in 0..10 {
        if !sd::category_listed(page) {
            continue;
        }
        buttons::clear();
        s.update(move |e, w, cx| e.open_settings(page, w, cx));
        s.settle();
        if buttons::bounds("settings-xml-views-open").is_some() {
            pages_with_button.push(page);
        }
    }
    assert_eq!(pages_with_button, vec![sd::CATEGORY_DOCUMENT], "T02: XML view button must appear on Document page only");

    // T06: Document page order (marks -> snap-to-grid -> xml-views -> toolbar) and persistence.
    buttons::clear();
    s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
    s.settle();
    let y = |id: &str| f32::from(buttons::bounds(id).unwrap_or_else(|| panic!("T06: {id} missing: {:?}", buttons::all())).origin.y);
    let y_marks = y("settings-marks-0");
    let y_snap = y("settings-snap-to-grid");
    let y_xml = y("settings-xml-views-open");
    let y_toolbar = y("settings-toolbar-customize-docx");
    assert!(y_marks < y_snap && y_snap < y_xml && y_xml < y_toolbar, "T06 (D2-A): expected marks({y_marks}) < snap({y_snap}) < xml({y_xml}) < toolbar({y_toolbar})");
    let before_snap = sd::snap_to_grid();
    buttons::click(&mut s, "settings-snap-to-grid");
    s.settle();
    assert_eq!(sd::snap_to_grid(), !before_snap, "T06: snap-to-grid toggle still persists");
    buttons::click(&mut s, "settings-snap-to-grid");
    s.settle();
    assert_eq!(sd::snap_to_grid(), before_snap);

    // T07: General page keeps its existing controls and has no XML view heading/note/button.
    buttons::clear();
    forget_drawn_texts();
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    let gy = |id: &str| f32::from(buttons::bounds(id).unwrap_or_else(|| panic!("T07: {id} missing on General: {:?}", buttons::all())).origin.y);
    assert!(gy("settings-language") < gy("settings-region"));
    assert!(gy("settings-region") < gy("settings-touch-mode"));
    assert!(gy("settings-touch-mode") < gy("settings-scrollbars-always"));
    assert!(gy("settings-scrollbars-always") < gy("settings-check-updates"));
    assert!(buttons::bounds("settings-xml-views-open").is_none(), "T07: no XML button on General");
    let gen_drawn = drawn_texts().join("\n");
    assert!(!gen_drawn.contains(i18n::text("settings.xml-views").as_ref()), "T07: no XML heading on General");
    let note_head: String = i18n::text("settings.xml-views.note").chars().take(12).collect();
    assert!(!gen_drawn.contains(&note_head), "T07: no XML note on General");
}

/// K0174 T03 & T04:
/// - T03: clicking the button creates `<app_data>/ibisOffice/xml-views` when missing and asks the OS gate to open it;
///   when directory creation fails, the status bar reports `settings.xml-views.failure`.
/// - T04: opening Document -> clicking the button -> opening General -> closing does not add or change any keys in `settings.txt`.
fn k0174_t03_t04_open_folder_failure_and_settings_file() {
    use crate::shell::external;
    use crate::shell::scenario::button_probe as buttons;
    use crate::shell::settings_dialog as sd;

    let isolated = work_dir("k0174-t03-t04");
    let settings_dir = isolated.join("settings");
    std::fs::create_dir_all(&settings_dir).unwrap();
    // SAFETY: scenarios run serially on the main thread.
    unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &settings_dir) };
    struct RestoreEnv;
    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        }
    }
    let _restore_env = RestoreEnv;

    let xml_views_dir = ibis_office_base::app_data::base().expect("data base").join("ibisOffice").join("xml-views");
    let _ = std::fs::remove_dir_all(&xml_views_dir);
    let _ = std::fs::remove_file(&xml_views_dir);
    struct CleanXmlDir(PathBuf);
    impl Drop for CleanXmlDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _clean_xml = CleanXmlDir(xml_views_dir.clone());

    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);

    let settings_file = settings_dir.join("settings.txt");
    let before_settings = std::fs::read_to_string(&settings_file).unwrap_or_default();

    // T03 success: missing xml-views folder is created and passed to external::open_with_system.
    s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
    s.settle();
    external::take_launched();
    buttons::click(&mut s, "settings-xml-views-open");
    s.settle();
    assert!(xml_views_dir.is_dir(), "T03: xml-views folder must be created at {}", xml_views_dir.display());
    let launched = external::take_launched();
    assert!(launched.iter().any(|l| l.contains("xml-views")), "T03: open gate must receive xml-views path: {launched:?}");

    // T04: switching to General and closing must not add or change keys in settings.txt.
    s.update(|e, _, cx| e.settings_choose_category(0, cx));
    s.settle();
    s.key("escape");
    s.settle();
    let after_settings = std::fs::read_to_string(&settings_file).unwrap_or_default();
    assert_eq!(after_settings, before_settings, "T04: settings.txt must remain unchanged");

    // T03 failure: replace xml-views directory with a regular file so create_dir_all fails -> status reports failure.
    std::fs::remove_dir_all(&xml_views_dir).unwrap();
    std::fs::create_dir_all(xml_views_dir.parent().unwrap()).unwrap();
    std::fs::write(&xml_views_dir, b"blocker").unwrap();
    s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
    s.settle();
    external::take_launched();
    buttons::click(&mut s, "settings-xml-views-open");
    s.settle();
    assert!(external::take_launched().is_empty(), "T03 failure: OS open must not run when create_dir_all fails");
    let status = s.status_texts().join(" ");
    let prefix = crate::shell::i18n::format("settings.xml-views.failure", &[("error", &"")]);
    let head = prefix.split('(').next().unwrap_or(&prefix).split('（').next().unwrap_or(&prefix).trim();
    assert!(status.contains(head), "T03 failure: status should contain {head:?}, got {status:?}");
}

/// K0174 T08, T10, T11:
/// - T08: button appears on Document settings page from all 6 screens (DOCX, XLSX, PPTX, Start, XML, PDF).
/// - T10: narrow windows (<720 px tab layout and ~380 px phone width) scroll to and click the button.
/// - T11: keyboard navigation reaches Document page via arrow keys and activates the button via Tab + Space and Enter.
fn k0174_t08_t10_t11_screens_narrow_and_keyboard() {
    use crate::shell::external;
    use crate::shell::scenario::button_probe as buttons;
    use crate::shell::settings_dialog as sd;
    use ibis_formats::Kind;

    let _shared = Shared::new();
    let _probe = buttons::Probe::new();

    // T08: 6 screens.
    let xml_dir = work_dir("k0174-t08-xml");
    let xml_path = xml_dir.join("training.xml");
    std::fs::copy(fixture("training.xml"), &xml_path).unwrap();
    for screen_name in ["docx", "xlsx", "pptx", "start", "xml", "pdf"] {
        let mut s = match screen_name {
            "docx" => Scenario::new_document(Kind::Document),
            "xlsx" => Scenario::new_document(Kind::Workbook),
            "pptx" => Scenario::new_document(Kind::Presentation),
            "start" => Scenario::start_view(),
            "xml" => {
                let mut w = window();
                open_xml(&mut w, &xml_path);
                w
            }
            _ => Scenario::open("test/editing/docx-smartart-word-align.pdf"),
        };
        s.size(1200., 900.);
        buttons::clear();
        s.update(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
        s.settle();
        assert!(buttons::bounds("settings-xml-views-open").is_some(), "T08 ({screen_name}): XML button missing on Document page");
    }

    // T10: narrow windows (660x520 tab mode and 380x520 phone width) -> scroll detail pane and click button.
    for (w, h) in [(660., 520.), (380., 520.)] {
        let mut s = Scenario::new_document(Kind::Document);
        s.size(w, h);
        buttons::clear();
        s.update(|e, win, cx| e.open_settings(sd::CATEGORY_DOCUMENT, win, cx));
        s.settle();
        let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("settings open");
        let view = detail.bounds();
        let centre = (f32::from(view.center().x), f32::from(view.center().y));
        let safe_top = view.top() + gpui_kit::px(12.);
        let safe_bottom = view.bottom() - gpui_kit::px(12.);
        for _ in 0..25 {
            if let Some(b) = buttons::bounds("settings-xml-views-open")
                && b.origin.y >= safe_top
                && b.bottom() <= safe_bottom
            {
                break;
            }
            s.wheel(centre, -120.);
            s.advance_ms(300);
            buttons::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
        }
        let b = buttons::bounds("settings-xml-views-open").unwrap_or_else(|| panic!("T10 ({w}x{h}): button missing"));
        assert!(b.origin.y >= view.top() && b.bottom() <= view.bottom(), "T10 ({w}x{h}): button not in detail viewport {b:?} vs {view:?}");
        external::take_launched();
        buttons::click(&mut s, "settings-xml-views-open");
        s.settle();
        assert!(
            external::take_launched().iter().any(|l| l.contains("xml-views")),
            "T10 ({w}x{h}): clicking scrolled button at {b:?} (view {view:?}, offset {:?}) opens xml-views",
            detail.offset()
        );
    }

    // T11: arrow-key navigation to Document page + Tab to button + Space & Enter activation.
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    // Click the first category row (一般) to focus the left navigation list, then step down with arrow keys.
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("settings open");
    let row0 = nav.bounds_for_item(0).expect("row 0 bounds");
    let off = nav.offset();
    s.click((f32::from(row0.center().x + off.x), f32::from(row0.center().y + off.y)));
    s.settle();
    let listed: Vec<usize> = (0..10).filter(|i| sd::category_listed(*i)).collect();
    let steps = listed.iter().position(|i| *i == sd::CATEGORY_DOCUMENT).expect("Document listed");
    for _ in 0..steps {
        s.key("down");
        s.settle();
    }
    assert_eq!(s.with(|e, _| e.settings_category()), Some(sd::CATEGORY_DOCUMENT), "T11: arrow keys reach Document page");

    // Tab through the Document page controls until focus lands on `settings-snap-to-grid`,
    // then press Tab once more to reach `settings-xml-views-open` (immediately after snap-to-grid per D2-A),
    // and verify both Space and Enter activate it.
    let mut reached_snap = false;
    for _ in 0..30 {
        s.key("tab");
        s.settle();
        if buttons::focused(&mut s).as_deref() == Some("settings-snap-to-grid") {
            reached_snap = true;
            break;
        }
    }
    assert!(reached_snap, "T11: Tab must reach settings-snap-to-grid (last focused: {:?})", buttons::focused(&mut s));
    s.key("tab");
    s.settle();
    let release_key = |s: &mut Scenario, key: &str| {
        s.dispatch(vec![gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
        })]);
    };
    external::take_launched();
    s.key("space");
    release_key(&mut s, "space");
    s.settle();
    assert!(external::take_launched().iter().any(|l| l.contains("xml-views")), "T11: Space must activate focused settings-xml-views-open");
    external::take_launched();
    s.key("enter");
    release_key(&mut s, "enter");
    s.settle();
    assert!(external::take_launched().iter().any(|l| l.contains("xml-views")), "T11: Enter must also activate focused settings-xml-views-open");
}

/// K0174 T09 (R8): all 19 languages have translations for the 3 UI keys (not untranslated English copies unless listed in untranslated-ok.tsv),
/// and the Document settings page at 1100x800 has zero text cut or overlap findings.
fn k0174_t09_nineteen_languages_and_overflow() {
    use crate::shell::i18n::{Language, LanguageSetting};
    use crate::shell::scenario::button_probe as buttons;
    use crate::shell::settings_dialog as sd;

    let root = crate::shell::scenario::repo_root();
    let i18n_root = root.join("crates/ibis-office-base/i18n");
    let ok_tsv = std::fs::read_to_string(i18n_root.join("untranslated-ok.tsv")).unwrap_or_default();
    let read_key = |code: &str, key: &str| -> String {
        let tsv = std::fs::read_to_string(i18n_root.join(code).join("shell.tsv")).unwrap();
        tsv.lines().find_map(|l| l.split_once('\t').filter(|(k, _)| *k == key).map(|(_, v)| v.to_string())).unwrap_or_else(|| panic!("{code}: missing {key}"))
    };
    let keys = ["settings.xml-views", "settings.xml-views.note", "settings.xml-views.open"];
    let en_vals: Vec<String> = keys.iter().map(|k| read_key("en", k)).collect();
    for lang in Language::ALL {
        let code = lang.code();
        for (idx, key) in keys.iter().enumerate() {
            let val = read_key(code, key);
            assert!(!val.trim().is_empty(), "T09: {code} {key} is empty");
            if code != "en" && val == en_vals[idx] {
                let allowed = ok_tsv.lines().any(|l| l.starts_with(&format!("{key}\t{code}\t")) || l.starts_with(&format!("{key}\t*\t")));
                assert!(allowed, "T09: {code} {key} is an untranslated copy of English: {val:?}");
            }
        }
    }

    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1100., 800.);
    let mut bad = Vec::new();
    for lang in Language::ALL {
        let code = lang.code();
        let mut candidates = String::new();
        for dir in ["en", code] {
            if let Ok(entries) = std::fs::read_dir(i18n_root.join(dir)) {
                for entry in entries.flatten() {
                    candidates.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
                }
            }
        }
        s.update_without_settle(move |_, _, cx| sd::choose_language(LanguageSetting::Fixed(lang), cx));
        buttons::clear();
        s.update_without_settle(|e, w, cx| e.open_settings(sd::CATEGORY_DOCUMENT, w, cx));
        for f in s.ui_text_findings_in(&candidates, false) {
            if f.kind == "cut" || f.kind == "overlap" {
                bad.push(format!("{code} {} ({:.0},{:.0}) {:?}", f.kind, f.at.0, f.at.1, f.text));
            }
        }
        assert!(buttons::bounds("settings-xml-views-open").is_some(), "T09 ({code}): button not drawn");
    }
    s.update(|_, _, cx| sd::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    assert!(bad.is_empty(), "T09: Document settings page text cut/overlap in 19 languages:\n{}", bad.join("\n"));
}

/// K0174 T12, T14, T15, T16:
/// - T12: XML view definitions section is gated strictly to macOS/Windows/Linux (absent on wasm/iOS/Android).
/// - T14: `settings.xml-views.open` appears in exactly 2 production button sites (`settings_dialog.rs` Document section and `editor.rs` conflict alert) and `settings_general` does not mention `xml-views`.
/// - T15 (D1-A): Help > Search searches menus only and does not return settings sub-items for "表示定義" / "XML" / "View Definitions".
/// - T16: `tasks/doc/design/293-xml-view.md` and all `publish/**/*.md` contain zero lines placing XML view definitions under "設定 ＞ 一般" / "Settings > General".
fn k0174_t12_t14_t15_t16_rules_and_search() {
    use crate::shell::chrome::menu_search_rows;

    let root = crate::shell::scenario::repo_root();
    let settings_src = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/settings_dialog.rs")).unwrap();

    // T14: settings_general has no xml-views; production crates have exactly 2 `settings.xml-views.open` sites.
    let gen_start = settings_src.find("fn settings_general(").expect("settings_general");
    let gen_rest = &settings_src[gen_start..];
    let gen_end = gen_rest[1..].find("\n    fn ").map(|i| i + 1).unwrap_or(gen_rest.len());
    let gen_body = &gen_rest[..gen_end];
    assert!(!gen_body.contains("xml-views") && !gen_body.contains("xml_views"), "T14: settings_general must not mention xml-views");

    // T12: settings_xml_views_section and its call are gated strictly to macos/windows/linux.
    let xml_fn_pos = settings_src.find("fn settings_xml_views_section(").expect("settings_xml_views_section");
    let preceding = &settings_src[xml_fn_pos.saturating_sub(240)..xml_fn_pos];
    assert!(
        preceding.contains(r#"#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]"#),
        "T12: settings_xml_views_section must keep macOS/Windows/Linux-only cfg: {preceding}"
    );

    let mut open_sites = Vec::new();
    fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests" || n == "examples" || n == "benches") {
                    continue;
                }
                walk_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }
    let mut rs_files = Vec::new();
    walk_rs(&root.join("crates"), &mut rs_files);
    for path in rs_files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (idx, line) in text.lines().enumerate() {
            if line.trim().starts_with("//") {
                continue;
            }
            if line.contains("settings.xml-views.open") {
                open_sites.push(format!("{rel}:{}", idx + 1));
            }
        }
    }
    assert_eq!(open_sites.len(), 2, "T14: expected exactly 2 production sites for settings.xml-views.open: {open_sites:?}");
    assert!(open_sites.iter().any(|s| s.starts_with("crates/ibis-office-shell/src/settings_dialog.rs:")));
    assert!(open_sites.iter().any(|s| s.starts_with("crates/ibis-office-shell/src/editor.rs:")));

    // T15 (D1-A): Help > Search searches menu items only (does not index settings sub-items).
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let items: Vec<_> = s.with(|e, _| crate::shell::chrome::collect_searchable_menu_items(&e.menus()));
    for query in ["表示定義", "XML", "View Definitions"] {
        let hits = menu_search_rows(&items, query, &[]);
        assert!(hits.is_empty(), "T15 (D1-A): Help > Search is menu-only; unexpected hit for {query:?}: {:?}", hits.iter().map(|i| i.id).collect::<Vec<_>>());
    }

    // T16: 293-xml-view.md and publish/**/*.md must not place XML view definitions under General.
    let mut md_files = vec![root.join("tasks/doc/design/293-xml-view.md")];
    fn walk_md(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk_md(&p, out);
                } else if p.extension().is_some_and(|e| e == "md") {
                    out.push(p);
                }
            }
        }
    }
    walk_md(&root.join("publish"), &mut md_files);
    let mut stale = Vec::new();
    for path in md_files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (idx, line) in text.lines().enumerate() {
            let mentions_general = line.contains("設定 ＞ 一般") || line.contains("設定 > 一般") || line.contains("Settings > General");
            let mentions_xml = rel.ends_with("293-xml-view.md") || line.contains("xml-views") || line.contains("表示定義") || line.contains("View Definitions");
            if mentions_general && mentions_xml {
                stale.push(format!("{rel}:{}: {line}", idx + 1));
            }
        }
    }
    assert!(stale.is_empty(), "T16: stale General settings references remain:\n{}", stale.join("\n"));
}
