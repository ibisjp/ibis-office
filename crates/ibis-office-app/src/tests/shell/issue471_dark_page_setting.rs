// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #471: Document dark-page mode default setting in `ツール > 設定… > ドキュメント`
//! (`tasks/doc/test-design/issue-471.md`).
//!
//! - `all()`: Guard tests for existing behaviors that must remain intact (T01-T05).
//! - `ignored()`: Pre-fix failing tests waiting for #471 implementation (T06-T17).

use std::collections::BTreeMap;
use std::ffi::OsString;

use crate::docx::ext::*;
use crate::export::{Format, Options, export};
use crate::shell::i18n::{self, Language};
use crate::shell::palette;
use crate::shell::scenario::{Scenario, button_probe as buttons, repo_root, row_probe, scenario_dir};
use crate::shell::settings;
use crate::shell::settings_dialog::CATEGORY_DOCUMENT;
use gpui_kit::{WindowAppearance, point, px};
use ibis_formats::Kind;

const SETTING_KEY: &str = "docx.view.dark-page";
const LABEL_JA: &str = "ダークモード（ページ）"; // i18n-ok: Japanese label verified by test

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue471_t01_default_unset_opens_light_page_without_writing_setting", t01_default_unset as fn()),
        ("shell::issue471_t02_per_doc_menu_toggle_stays_clean_and_local", t02_per_doc_menu_toggle),
        ("shell::issue471_t03_dark_page_does_not_leak_to_pdf_or_saved_docx", t03_pdf_and_save_unaffected),
        ("shell::issue471_t04_xlsx_and_pptx_unaffected_in_both_appearances", t04_xlsx_pptx_unaffected),
        ("shell::issue471_t05_empty_narrow_and_web_layout_dark_page_safe", t05_empty_narrow_web_layout_safe),
        ("shell::issue471_t06_settings_document_row_exists_and_persists_three_modes", t06_settings_row_and_persist),
        ("shell::issue471_t07_follow_appearance_applies_on_new_and_open", t07_follow_appearance_new_and_open),
        ("shell::issue471_t08_always_and_off_modes_on_open", t08_always_and_off_on_open),
        ("shell::issue471_t09_setting_change_updates_all_open_docs_immediately", t09_immediate_all_open_docs),
        ("shell::issue471_t10_follow_appearance_tracks_live_os_appearance_changes", t10_tracks_live_appearance),
        ("shell::issue471_t11_per_doc_menu_override_is_local_and_keeps_setting", t11_per_doc_override_local),
        ("shell::issue471_t12_override_survives_appearance_flip_and_resets_on_setting_change", t12_override_vs_appearance_and_setting),
        ("shell::issue471_t13_setting_dark_page_never_leaks_to_pdf_or_saved_file", t13_setting_dark_page_pdf_and_save),
        ("shell::issue471_t14_setting_does_not_affect_xlsx_or_pptx", t14_setting_unaffects_xlsx_pptx),
        ("shell::issue471_t15_narrow_settings_and_web_layout_follow_setting", t15_narrow_settings_and_web_layout),
        ("shell::issue471_t16_invalid_values_fallback_to_off_and_other_settings_untouched", t16_invalid_values_and_other_keys),
        ("shell::issue471_t17_settings_dropdown_popup_contract", t17_settings_dropdown_popup_contract),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

// ----- Shared test isolation & probe helpers -----

fn settings_lines() -> BTreeMap<String, String> {
    let Some(dir) = ibis_office_base::settings::directory() else {
        return BTreeMap::new();
    };
    let text = std::fs::read_to_string(dir.join("settings.txt")).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn changed_keys(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Vec<String> {
    let mut keys: Vec<String> = a
        .keys()
        .chain(b.keys())
        .filter(|k| a.get(*k) != b.get(*k))
        .cloned()
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Isolates `IBIS_SETTINGS_DIR` to a clean scenario directory, enables `button_probe::Probe`,
/// and restores environment + UI language on drop.
struct TestEnv {
    _probe: buttons::Probe,
    prev_settings_dir: Option<OsString>,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let dir = scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create isolated settings dir");
        let prev_settings_dir = std::env::var_os("IBIS_SETTINGS_DIR");
        // SAFETY: scenarios run serially on the main thread.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        i18n::show(Language::Japanese);
        Self { _probe: buttons::Probe::new(), prev_settings_dir }
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        match &self.prev_settings_dir {
            // SAFETY: scenarios run serially on the main thread.
            Some(prev) => unsafe { std::env::set_var("IBIS_SETTINGS_DIR", prev) },
            None => unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") },
        }
        i18n::show(Language::Japanese);
    }
}

fn set_appearance(s: &mut Scenario, dark: bool) {
    let app = if dark { WindowAppearance::Dark } else { WindowAppearance::Light };
    s.with_app(move |cx| {
        palette::force(dark, cx);
        palette::follow(app, None, cx);
    });
    s.settle();
    assert_eq!(palette::is_dark(), dark, "appearance forced to dark={dark}");
}

fn release_appearance(s: &mut Scenario) {
    s.with_app(|cx| palette::release(cx));
    s.settle();
}

fn assert_dark_page_menu_state(s: &mut Scenario, want: bool, label: &str) {
    assert_eq!(
        s.menu_state("docx.view.dark-page"),
        Some((true, want)),
        "{label}: docx.view.dark-page menu checked state must be {want}"
    );
}

/// Sample RGB of the top-left page margin (paper background) on page 0 of the active DOCX.
fn sample_docx_paper_rgb(s: &mut Scenario) -> [u8; 3] {
    s.settle();
    let width_pt = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (origin, _) = s.with(|e, _| e.page_origin(0).expect("page 0 origin"));
    let (w_px, img) = s.picture();
    let scale = w_px as f32 / width_pt;
    let x_px = ((f32::from(origin.x) + 14.0) * scale).round() as u32;
    let y_px = ((f32::from(origin.y) + 14.0) * scale).round() as u32;
    let idx = ((y_px * w_px + x_px) * 4) as usize;
    [img[idx], img[idx + 1], img[idx + 2]]
}

fn assert_paper_dark(rgb: [u8; 3], label: &str) {
    assert!(
        rgb[0] < 70 && rgb[1] < 70 && rgb[2] < 70,
        "{label}: expected dark paper (~#262626), got RGB {rgb:?}"
    );
}

fn assert_paper_white(rgb: [u8; 3], label: &str) {
    assert!(
        rgb[0] > 235 && rgb[1] > 235 && rgb[2] > 235,
        "{label}: expected white paper (~#FFFFFF), got RGB {rgb:?}"
    );
}

fn rows_now(s: &mut Scenario) -> Vec<row_probe::RowRecord> {
    row_probe::start();
    for _ in 0..2 {
        s.update(|_, _, cx| cx.notify());
        s.settle();
    }
    let rows = row_probe::rows();
    row_probe::stop();
    rows.into_iter().filter(|r| r.row.is_some() && r.control.is_some()).collect()
}

fn open_document_settings(s: &mut Scenario) {
    s.update(|e, w, cx| e.open_settings(CATEGORY_DOCUMENT, w, cx));
    s.settle();
}

fn close_settings(s: &mut Scenario) {
    s.key("escape");
    s.settle();
    if s.with(|e, _| e.settings.is_some()) {
        s.key("escape");
        s.settle();
    }
}

fn show_dark_page_row(s: &mut Scenario) -> row_probe::RowRecord {
    open_document_settings(s);
    let find = |s: &mut Scenario| {
        rows_now(s)
            .into_iter()
            .find(|r| r.label == LABEL_JA)
            .unwrap_or_else(|| panic!("row {LABEL_JA:?} not found in settings > document"))
    };
    let row = find(s);
    let top = row.control.expect("dropdown control bounds").origin.y;
    s.update(move |e, _, cx| {
        if let Some((_, detail)) = e.settings_scrolls_for_scenarios() {
            let view = detail.bounds();
            let now = detail.offset().y;
            let want = now - (top - view.origin.y - px(24.));
            let max = detail.max_offset().y;
            detail.set_offset(point(px(0.), want.min(px(0.)).max(-max)));
        }
        cx.notify();
    });
    s.settle();
    find(s)
}

fn list_items() -> Vec<String> {
    let mut items: Vec<(usize, String)> = buttons::all()
        .into_iter()
        .filter(|id| id.contains("searchable-item-"))
        .filter_map(|id| {
            let n = id.rsplit(", ").next()?.trim_end_matches(')').trim().parse::<usize>().ok()?;
            Some((n, id))
        })
        .collect();
    items.sort();
    items.dedup_by(|a, b| a.0 == b.0);
    items.into_iter().map(|(_, id)| id).collect()
}

fn open_dark_page_dropdown(s: &mut Scenario) -> (row_probe::RowRecord, Vec<String>) {
    let row = show_dark_page_row(s);
    buttons::clear();
    let c = row.control.expect("dropdown bounds").center();
    s.click((f32::from(c.x), f32::from(c.y)));
    s.settle();
    (row, list_items())
}

/// Choose dropdown item `index` (0: off, 1: follow-appearance, 2: always) in `設定 > ドキュメント` and close settings.
fn choose_dark_page_mode(s: &mut Scenario, index: usize) {
    let (_, items) = open_dark_page_dropdown(s);
    assert_eq!(items.len(), 3, "expected 3 choices (off / follow-appearance / always), got {items:?}");
    buttons::click(s, &items[index]);
    s.settle();
    close_settings(s);
}

fn export_docx_to_pdf_bytes(path: &str, name: &str) -> Vec<u8> {
    let presentation = ibis_formats::read(&std::fs::read(repo_root().join(path)).expect("read docx")).expect("parse docx");
    let out_dir = crate::test_support::private_dir(name);
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: false,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(presentation, &options).expect("export PDF");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF")
}

/// Verify that the first page of the exported PDF renders with white paper (never dark-page `#262626`).
fn assert_pdf_has_no_dark_page_fill(pdf: &[u8], label: &str) {
    use ibis_office_pdf::ibis_pdf::{DisplayCmd, PdfContainer, PdfRect};
    assert!(pdf.starts_with(b"%PDF-"), "{label}: valid PDF header");
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("parse exported PDF");
    let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).expect("interpret page 0");
    let norm = |r: &PdfRect| PdfRect {
        x0: r.x0.min(r.x1),
        y0: r.y0.min(r.y1),
        x1: r.x0.max(r.x1),
        y1: r.y0.max(r.y1),
    };
    let mut fills: Vec<(f32, [u8; 3])> = Vec::new();
    for cmd in &scene.display_list {
        match cmd {
            DisplayCmd::DrawRect { rect, fill_rgba: Some(c) }
            | DisplayCmd::DrawPath { bounds: rect, fill_rgba: Some(c), .. } => {
                let r = norm(rect);
                fills.push((r.width() * r.height(), [c[0], c[1], c[2]]));
            }
            _ => {}
        }
    }
    // Any page-covering fill (>= 100,000 pt^2; A4 is ~500,000 pt^2) must be white paper, never dark-page #262626.
    let paper = fills
        .iter()
        .rev()
        .find(|(a, _)| *a >= 100_000.0)
        .map_or([255, 255, 255], |(_, c)| *c);
    assert_paper_white(paper, &format!("{label} exported PDF page 0"));
}

// =========================================================================
// Guard tests in all() — must PASS on current origin/main (T01-T05)
// =========================================================================

/// T01 (R1, R2): With `docx.view.dark-page` unset, both light and dark appearances open white pages
/// and reading never writes a new key to `settings.txt`.
fn t01_default_unset() {
    let _env = TestEnv::new("issue471-t01");
    let mut after_first: Option<BTreeMap<String, String>> = None;

    for dark_app in [false, true] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, dark_app);
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T01 unset dark_app={dark_app}: dark_page must default to false"
        );
        assert_dark_page_menu_state(&mut s, false, &format!("T01 dark_app={dark_app}"));
        assert_paper_white(sample_docx_paper_rgb(&mut s), &format!("T01 dark_app={dark_app}"));
        release_appearance(&mut s);
        if after_first.is_none() {
            after_first = Some(settings_lines());
        }
    }

    assert_eq!(settings::get(SETTING_KEY), None, "T01: reading unset default must not write {SETTING_KEY}");
    assert_eq!(
        changed_keys(after_first.as_ref().expect("snapshot"), &settings_lines()),
        Vec::<String>::new(),
        "T01: reading unset default in dark appearance must not modify settings.txt"
    );
}

/// T02 (R5, R7): Per-document `docx.view.dark-page` menu toggles dark page cleanly without dirtying the document
/// or writing `settings.txt`.
fn t02_per_doc_menu_toggle() {
    let _env = TestEnv::new("issue471-t02");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, false);
    assert!(!s.with(|e, _| e.resources.dark_page));
    let before = settings_lines();

    s.menu("docx.view.dark-page");
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T02: menu toggled dark_page ON");
    assert_dark_page_menu_state(&mut s, true, "T02 toggled ON");
    assert_paper_dark(sample_docx_paper_rgb(&mut s), "T02 toggled ON");
    assert!(!s.with(|e, _| e.is_dirty()), "T02: toggle must not dirty document");
    assert!(!s.with(|e, _| e.document.can_undo()), "T02: toggle must not push undo");
    assert_eq!(settings::get(SETTING_KEY), None, "T02: per-doc toggle must not persist setting");

    s.menu("docx.view.dark-page");
    s.settle();
    assert!(!s.with(|e, _| e.resources.dark_page), "T02: menu toggled dark_page OFF");
    assert_dark_page_menu_state(&mut s, false, "T02 toggled OFF");
    assert_paper_white(sample_docx_paper_rgb(&mut s), "T02 toggled OFF");
    assert_eq!(changed_keys(&before, &settings_lines()), Vec::<String>::new(), "T02: settings.txt unchanged");
    release_appearance(&mut s);
}

/// T03 (R6): Dark page enabled on screen never leaks into exported PDF or saved `.docx` (`page_color` remains `None`).
fn t03_pdf_and_save_unaffected() {
    let _env = TestEnv::new("issue471-t03");

    let (page_color_before, saved_str) = {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, true);
        let page_color_before = s.with(|e, _| e.document.presentation().flow.as_ref().and_then(|d| d.page_color));

        let pdf_light = export_docx_to_pdf_bytes("test/editing/docx-report.docx", "issue471-t03-light");
        assert_pdf_has_no_dark_page_fill(&pdf_light, "T03 light");

        s.menu("docx.view.dark-page");
        s.settle();
        assert!(s.with(|e, _| e.resources.dark_page), "T03: dark page active on screen");

        let saved = s.save_as("issue471-t03-saved.docx");
        let saved_str = saved.to_str().expect("utf8 path").to_string();
        let pdf_dark_screen = export_docx_to_pdf_bytes(&saved_str, "issue471-t03-dark");
        assert_pdf_has_no_dark_page_fill(&pdf_dark_screen, "T03 dark screen");
        release_appearance(&mut s);
        (page_color_before, saved_str)
    };

    // Reopen saved file and verify `page_color` was not mutated.
    let mut s2 = Scenario::open(&saved_str);
    s2.settle();
    let page_color_after = s2.with(|e, _| e.document.presentation().flow.as_ref().and_then(|d| d.page_color));
    assert_eq!(page_color_after, page_color_before, "T03: saving while dark_page=true must not alter page_color");
}

/// T04 (R8): XLSX and PPTX open cleanly in both light and dark appearances without dark_page side effects.
fn t04_xlsx_pptx_unaffected() {
    let _env = TestEnv::new("issue471-t04");

    for file in ["test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        for dark in [false, true] {
            let mut s = Scenario::open(file);
            s.size(1200., 800.);
            set_appearance(&mut s, dark);
            assert!(!s.with(|e, _| e.resources.dark_page), "T04 {file} dark={dark}: dark_page stays false");
            assert!(!s.with(|e, _| e.is_dirty()), "T04 {file} dark={dark}: document stays clean");
            release_appearance(&mut s);
        }
    }
}

/// T05 (R10): Empty DOCX, narrow window (640x480), and Web Layout handle dark-page toggle safely.
fn t05_empty_narrow_web_layout_safe() {
    let _env = TestEnv::new("issue471-t05");

    let mut s = Scenario::new_document(Kind::Document);
    s.size(640., 480.);
    set_appearance(&mut s, true);
    s.menu("docx.view.dark-page");
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T05 empty narrow: dark_page ON");

    s.menu("docx.view.web-layout");
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T05 web layout: dark_page stays ON");

    s.menu("docx.view.dark-page");
    s.settle();
    assert!(!s.with(|e, _| e.resources.dark_page), "T05 web layout: dark_page OFF");
    release_appearance(&mut s);
}

// =========================================================================
// Unimplemented #471 tests in ignored() — must FAIL on current origin/main (T06-T17)
// =========================================================================

/// T06 (R1, R9): `設定 > ドキュメント` has a single `*_row` dropdown row labelled 「ダークモード（ページ）」
/// with 3 choices (off / follow-appearance / always) that persist to `settings.txt` under `docx.view.dark-page`.
fn t06_settings_row_and_persist() {
    let _env = TestEnv::new("issue471-t06");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, false);

    open_document_settings(&mut s);
    let matches: Vec<_> = rows_now(&mut s).into_iter().filter(|r| r.label == LABEL_JA).collect();
    assert_eq!(matches.len(), 1, "T06: exactly one {LABEL_JA:?} *_row in settings > document, found {}", matches.len());
    close_settings(&mut s);

    // Select each of the 3 choices and verify persistence in `settings.txt`.
    choose_dark_page_mode(&mut s, 1); // follow-appearance
    assert_eq!(
        settings::get(SETTING_KEY).as_deref(),
        Some("follow-appearance"),
        "T06: choice 1 must persist follow-appearance"
    );

    choose_dark_page_mode(&mut s, 2); // always
    assert_eq!(
        settings::get(SETTING_KEY).as_deref(),
        Some("always"),
        "T06: choice 2 must persist always"
    );

    choose_dark_page_mode(&mut s, 0); // off
    assert_eq!(
        settings::get(SETTING_KEY).as_deref(),
        Some("off"),
        "T06: choice 0 must persist off"
    );
    release_appearance(&mut s);
}

/// T07 (R2): With `docx.view.dark-page = follow-appearance`, new and opened DOCX documents start dark
/// when the app appearance is dark, and white when the app appearance is light.
fn t07_follow_appearance_new_and_open() {
    let _env = TestEnv::new("issue471-t07");
    settings::set(SETTING_KEY, "follow-appearance");

    // 1. Dark appearance already active -> opened DOCX and new DOCX both start with dark_page = true.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, true);
        assert!(
            s.with(|e, _| e.resources.dark_page),
            "T07 dark appearance + follow-appearance: opened DOCX must have dark_page=true"
        );
        assert_dark_page_menu_state(&mut s, true, "T07 dark opened DOCX");
        assert_paper_dark(sample_docx_paper_rgb(&mut s), "T07 opened DOCX dark");

        // New DOCX tab created while dark appearance is already active.
        s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
        s.settle();
        assert!(
            s.with(|e, _| e.resources.dark_page),
            "T07 dark appearance + follow-appearance: new DOCX tab must start with dark_page=true"
        );
        assert_dark_page_menu_state(&mut s, true, "T07 dark new DOCX tab");
    }
    // Separate Scenario opened while `FORCED == dark` is already active (cold open under dark appearance).
    {
        let mut s_dark = Scenario::open("test/editing/docx-report.docx");
        s_dark.size(1200., 800.);
        assert!(palette::is_dark(), "T07 cold dark open precondition");
        assert!(
            s_dark.with(|e, _| e.resources.dark_page),
            "T07 cold open in dark appearance + follow-appearance must start with dark_page=true"
        );
        assert_paper_dark(sample_docx_paper_rgb(&mut s_dark), "T07 cold open dark");
        release_appearance(&mut s_dark);
    }

    // 2. Light appearance -> opened DOCX and new DOCX stay white (dark_page = false).
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, false);
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T07 light appearance + follow-appearance: opened DOCX must stay white (dark_page=false)"
        );
        assert_dark_page_menu_state(&mut s, false, "T07 light opened DOCX");
        assert_paper_white(sample_docx_paper_rgb(&mut s), "T07 opened DOCX light");

        s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
        s.settle();
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T07 light appearance + follow-appearance: new DOCX tab must stay white"
        );
        release_appearance(&mut s);
    }
}

/// T08 (R2): `always` opens dark in both light and dark appearances; `off` opens white in both.
fn t08_always_and_off_on_open() {
    let _env = TestEnv::new("issue471-t08");

    settings::set(SETTING_KEY, "always");
    for dark_app in [false, true] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, dark_app);
        assert!(
            s.with(|e, _| e.resources.dark_page),
            "T08 always + dark_app={dark_app}: DOCX must open with dark_page=true"
        );
        assert_dark_page_menu_state(&mut s, true, &format!("T08 always dark_app={dark_app}"));
        assert_paper_dark(sample_docx_paper_rgb(&mut s), &format!("T08 always dark_app={dark_app}"));
        release_appearance(&mut s);
    }

    settings::set(SETTING_KEY, "off");
    for dark_app in [false, true] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, dark_app);
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T08 off + dark_app={dark_app}: DOCX must open with dark_page=false"
        );
        assert_dark_page_menu_state(&mut s, false, &format!("T08 off dark_app={dark_app}"));
        assert_paper_white(sample_docx_paper_rgb(&mut s), &format!("T08 off dark_app={dark_app}"));
        release_appearance(&mut s);
    }
}

/// T09 (R3, R7): Changing the setting in `設定 > ドキュメント` immediately updates all open DOCX tabs
/// without marking any document dirty or changing other settings keys.
fn t09_immediate_all_open_docs() {
    let _env = TestEnv::new("issue471-t09");
    settings::set(SETTING_KEY, "off");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, true);
    // Open a second DOCX tab in the same window.
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.tabs.len() >= 2), "T09 precondition: 2 open DOCX tabs");
    assert!(!s.with(|e, _| e.resources.dark_page), "T09 precondition: tab 1 starts white");
    let before = settings_lines();

    // Change setting via Settings > Document UI to `follow-appearance` (index 1).
    choose_dark_page_mode(&mut s, 1);

    // Tab 1 (currently active) immediately turns dark.
    assert!(s.with(|e, _| e.resources.dark_page), "T09: active tab immediately dark");
    assert_dark_page_menu_state(&mut s, true, "T09 active tab");
    assert!(!s.with(|e, _| e.is_dirty()), "T09: active tab stays clean");
    assert!(!s.with(|e, _| e.document.can_undo()), "T09: active tab undo empty");

    // Switch to tab 0: it must also have updated immediately.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T09: background tab 0 also updated immediately");
    assert_dark_page_menu_state(&mut s, true, "T09 background tab 0");
    assert!(!s.with(|e, _| e.is_dirty()), "T09: tab 0 stays clean");

    // Only `docx.view.dark-page` changed in settings.txt.
    let diff = changed_keys(&before, &settings_lines());
    assert_eq!(diff, vec![SETTING_KEY.to_string()], "T09: only {SETTING_KEY} changed, got {diff:?}");
    release_appearance(&mut s);
}

/// T10 (R4): With `follow-appearance`, live OS appearance transitions (Light -> Dark -> Light)
/// automatically toggle `resources.dark_page` (`false -> true -> false`); `always` and `off` ignore transitions.
fn t10_tracks_live_appearance() {
    let _env = TestEnv::new("issue471-t10");
    settings::set(SETTING_KEY, "follow-appearance");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, false);
    assert!(!s.with(|e, _| e.resources.dark_page), "T10 light -> false");
    assert_dark_page_menu_state(&mut s, false, "T10 initial light");

    set_appearance(&mut s, true);
    assert!(s.with(|e, _| e.resources.dark_page), "T10 light->dark must switch dark_page to true");
    assert_dark_page_menu_state(&mut s, true, "T10 live dark");
    assert_paper_dark(sample_docx_paper_rgb(&mut s), "T10 live dark");

    set_appearance(&mut s, false);
    assert!(!s.with(|e, _| e.resources.dark_page), "T10 dark->light must switch dark_page back to false");
    assert_dark_page_menu_state(&mut s, false, "T10 live light");
    assert_paper_white(sample_docx_paper_rgb(&mut s), "T10 live light");

    // `always` stays dark even after appearance flips to light.
    choose_dark_page_mode(&mut s, 2);
    assert!(s.with(|e, _| e.resources.dark_page), "T10 always turns dark immediately");
    set_appearance(&mut s, false);
    assert!(s.with(|e, _| e.resources.dark_page), "T10 always stays dark on light appearance");

    // `off` stays white even after appearance flips to dark.
    choose_dark_page_mode(&mut s, 0);
    assert!(!s.with(|e, _| e.resources.dark_page), "T10 off turns white immediately");
    set_appearance(&mut s, true);
    assert!(!s.with(|e, _| e.resources.dark_page), "T10 off stays white on dark appearance");
    release_appearance(&mut s);
}

/// T11 (R5): Per-document `docx.view.dark-page` menu override only affects the active document tab,
/// does not mutate `settings.txt`, and newly opened documents still follow the persisted setting.
fn t11_per_doc_override_local() {
    let _env = TestEnv::new("issue471-t11");
    settings::set(SETTING_KEY, "follow-appearance");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, true);
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T11 precondition: tab 1 starts dark under follow-appearance");

    // Temporarily override tab 1 OFF via View > Dark Mode (Page).
    s.menu("docx.view.dark-page");
    s.settle();
    assert!(!s.with(|e, _| e.resources.dark_page), "T11: tab 1 overridden OFF");
    assert_dark_page_menu_state(&mut s, false, "T11 tab 1 overridden OFF");
    assert_eq!(
        settings::get(SETTING_KEY).as_deref(),
        Some("follow-appearance"),
        "T11: per-doc toggle must NOT overwrite global setting"
    );

    // Tab 0 remains dark.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T11: tab 0 unaffected by tab 1 override");
    assert_dark_page_menu_state(&mut s, true, "T11 tab 0 unaffected");

    // A brand-new 3rd DOCX tab still follows the global setting (dark).
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page), "T11: newly opened tab 2 follows global setting");
    release_appearance(&mut s);
}

/// T12 (R4, R5): A per-document manual override survives an OS appearance flip, while changing the
/// global setting in `設定 > ドキュメント` re-syncs all open documents to the new default.
fn t12_override_vs_appearance_and_setting() {
    let _env = TestEnv::new("issue471-t12");
    settings::set(SETTING_KEY, "follow-appearance");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, true);
    assert!(s.with(|e, _| e.resources.dark_page), "T12 precondition: starts dark");

    // Manually override this doc OFF.
    s.menu("docx.view.dark-page");
    s.settle();
    assert!(!s.with(|e, _| e.resources.dark_page), "T12: manual override OFF");

    // Flip OS appearance Light -> Dark: manual override stays OFF.
    set_appearance(&mut s, false);
    set_appearance(&mut s, true);
    assert!(
        !s.with(|e, _| e.resources.dark_page),
        "T12: per-doc manual override must survive OS appearance flip"
    );

    // Explicit global setting change in Settings > Document (`always`, index 2) re-syncs open doc to ON.
    choose_dark_page_mode(&mut s, 2);
    assert!(
        s.with(|e, _| e.resources.dark_page),
        "T12: explicit Settings change must re-sync overridden doc to new default"
    );
    assert_dark_page_menu_state(&mut s, true, "T12 re-synced to always");
    release_appearance(&mut s);
}

/// T13 (R6): Even when `docx.view.dark-page = always` activates dark page automatically on open,
/// PDF export stays white-paper and saving does not write a dark `page_color` into `.docx`.
fn t13_setting_dark_page_pdf_and_save() {
    let _env = TestEnv::new("issue471-t13");
    settings::set(SETTING_KEY, "always");

    let saved_str = {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, false);
        assert!(
            s.with(|e, _| e.resources.dark_page),
            "T13 precondition: always setting must enable dark_page on open"
        );
        assert_paper_dark(sample_docx_paper_rgb(&mut s), "T13 screen dark");

        let saved = s.save_as("issue471-t13-saved.docx");
        let saved_str = saved.to_str().expect("utf8 path").to_string();
        let pdf = export_docx_to_pdf_bytes(&saved_str, "issue471-t13-pdf");
        assert_pdf_has_no_dark_page_fill(&pdf, "T13 PDF must stay white paper");
        release_appearance(&mut s);
        saved_str
    };

    settings::set(SETTING_KEY, "off");
    let mut reopened = Scenario::open(&saved_str);
    reopened.settle();
    assert_eq!(
        reopened.with(|e, _| e.document.presentation().flow.as_ref().and_then(|d| d.page_color)),
        None,
        "T13: saved docx must not gain a dark page_color"
    );
}

/// T14 (R8): Setting `docx.view.dark-page = always` enables dark page on DOCX while leaving XLSX and PPTX unaffected.
fn t14_setting_unaffects_xlsx_pptx() {
    let _env = TestEnv::new("issue471-t14");
    settings::set(SETTING_KEY, "always");

    // Confirm DOCX picks up the setting first.
    {
        let mut docx = Scenario::open("test/editing/docx-report.docx");
        docx.size(1200., 800.);
        set_appearance(&mut docx, false);
        assert!(
            docx.with(|e, _| e.resources.dark_page),
            "T14: DOCX must enable dark_page under always setting"
        );
        release_appearance(&mut docx);
    }

    // XLSX and PPTX must remain unaffected.
    for file in ["test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        set_appearance(&mut s, true);
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T14: {file} must NOT turn dark_page on from docx.view.dark-page"
        );
        release_appearance(&mut s);
    }
}

/// T15 (R9): Narrow window (640x480) `設定 > ドキュメント` still exposes the 「ダークモード（ページ）」 row,
/// and Web Layout DOCX follows the configured setting.
fn t15_narrow_settings_and_web_layout() {
    let _env = TestEnv::new("issue471-t15");
    settings::set(SETTING_KEY, "off");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(640., 480.);
    set_appearance(&mut s, true);
    s.menu("docx.view.web-layout");
    s.settle();
    assert!(!s.with(|e, _| e.resources.dark_page), "T15 precondition: off in web layout");

    // Change via narrow Settings > Document dialog to `follow-appearance` (index 1).
    choose_dark_page_mode(&mut s, 1);
    assert!(
        s.with(|e, _| e.resources.dark_page),
        "T15 narrow settings + web layout: follow-appearance in dark mode must enable dark_page"
    );
    release_appearance(&mut s);
}

/// T16 (R1, R7, R10): Invalid/empty values for `docx.view.dark-page` safely fall back to `off` (white page),
/// and cycling the setting via UI leaves unrelated settings (`docx.marks.paragraph`) untouched.
fn t16_invalid_values_and_other_keys() {
    let _env = TestEnv::new("issue471-t16");
    settings::set("docx.marks.paragraph", "1");

    for bad in ["", "invalid", "1", "true", "dark"] {
        settings::set(SETTING_KEY, bad);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        set_appearance(&mut s, true);
        assert!(
            !s.with(|e, _| e.resources.dark_page),
            "T16 invalid value {bad:?} must fall back to off (dark_page=false)"
        );
        release_appearance(&mut s);
    }

    // Cycle UI through all 3 modes and verify unrelated key stays intact.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, true);
    for (idx, want_dark) in [(2, true), (1, true), (0, false)] {
        choose_dark_page_mode(&mut s, idx);
        assert_eq!(s.with(|e, _| e.resources.dark_page), want_dark, "T16 cycle idx={idx}");
    }
    assert_eq!(
        settings::get("docx.marks.paragraph").as_deref(),
        Some("1"),
        "T16: unrelated setting docx.marks.paragraph must remain unchanged"
    );
    release_appearance(&mut s);
}

/// T17 (R1, R9, K0256 popup contract): `設定 > ドキュメント` dark-page dropdown satisfies the shared popup contract:
/// (1) opens via shared `dropdown_list` (`searchable-item-*` 3 entries), (2) outside click dismisses only the dropdown
/// without changing the setting, (3) `Esc` dismisses only the dropdown without changing the setting,
/// (4) keyboard `down`/`up`/`enter` selects and persists the new mode.
fn t17_settings_dropdown_popup_contract() {
    let _env = TestEnv::new("issue471-t17");
    settings::set(SETTING_KEY, "off");

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    set_appearance(&mut s, true);

    // 1. Click opens shared `dropdown_list` with 3 items.
    let (row, items) = open_dark_page_dropdown(&mut s);
    assert_eq!(items.len(), 3, "T17: shared dropdown_list must render 3 choices, got {items:?}");

    // 2. Outside click closes only the dropdown (settings dialog stays open; setting unchanged).
    let btn = row.control.expect("dropdown bounds");
    let out_x = (f32::from(btn.left()) - 180.0).max(20.0);
    let out_y = f32::from(btn.top()) + 10.0;
    buttons::clear();
    s.click((out_x, out_y));
    s.settle();
    assert!(list_items().is_empty(), "T17: outside click must close dropdown list");
    assert!(s.with(|e, _| e.settings.is_some()), "T17: outside click must keep settings dialog open");
    assert_eq!(settings::get(SETTING_KEY).as_deref(), Some("off"), "T17: outside click must keep off");

    // 3. Reopen and press `Escape`: closes only the dropdown (settings dialog stays open; setting unchanged).
    let (_, items) = open_dark_page_dropdown(&mut s);
    assert_eq!(items.len(), 3, "T17: reopened for Esc check");
    buttons::clear();
    s.key("escape");
    s.settle();
    assert!(list_items().is_empty(), "T17: Esc must close dropdown list");
    assert!(s.with(|e, _| e.settings.is_some()), "T17: Esc must keep settings dialog open");
    assert_eq!(settings::get(SETTING_KEY).as_deref(), Some("off"), "T17: Esc must keep off");

    // 4. Reopen and navigate with keyboard `down` / `up` / `enter` to pick index 1 (`follow-appearance`).
    // Starting from index 0 (`off`): down -> 1 -> down -> 2 (`always`) -> up -> 1 (`follow-appearance`) -> enter.
    let (_, items) = open_dark_page_dropdown(&mut s);
    assert_eq!(items.len(), 3, "T17: reopened for keyboard navigation");
    buttons::clear();
    s.key("down");
    s.key("down");
    s.key("up");
    s.key("enter");
    s.settle();
    assert!(list_items().is_empty(), "T17: Enter must close dropdown list");
    assert_eq!(
        settings::get(SETTING_KEY).as_deref(),
        Some("follow-appearance"),
        "T17: keyboard Down/Down/Up/Enter must persist follow-appearance"
    );
    assert!(
        s.with(|e, _| e.resources.dark_page),
        "T17: dark appearance + keyboard-selected follow-appearance must turn dark_page ON"
    );
    close_settings(&mut s);
    release_appearance(&mut s);
}
