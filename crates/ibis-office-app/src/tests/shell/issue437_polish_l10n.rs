// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #437 (`tasks/doc/test-design/issue-437-polish-l10n.md`):
//! - T09: Polish 18 diacritics across bundled fonts (`IBMPlexSans-Regular`, `Carlito` 4 faces),
//!   shaping, DOCX/XLSX/PPTX round-trip, and headless PDF export text extraction.
//! - T14: Settings > General > Language dropdown (21 items) K0256 popup contract
//!   (outside click close, Esc close without change, arrow + Enter selection of Polski).
//! - T17: Polish UI new DOCX/XLSX/PPTX default fonts (`Calibri` / `Calibri Light`), `#438` marks OFF,
//!   DOCX `pl-PL` round-trip, and XLSX `TEXT` with Polish LCID `0x0415`.

use super::{Scenario, button_probe as buttons};
use super::k0129_languages::{end_settings, settings_folder};
use crate::docx::scenarios::DocSteps as _;
use crate::shell::chrome::ToolItem;
use crate::shell::i18n::{self, Language, LanguageSetting};
use crate::xlsx::scenarios::SheetSteps as _;
use ibis_doc_model::ShapeKind;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue437_polish_diacritics_and_pdf", t09_polish_diacritics_and_pdf as fn()),
        ("shell::issue437_language_dropdown_popup_contract", t14_language_dropdown_popup_contract),
        ("shell::issue437_polish_new_documents_and_calc", t17_polish_new_documents_and_calc),
    ]
}

const POLISH_18_DIACRITICS: &str = "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ";

struct LangGuard(Language);

impl LangGuard {
    fn set(lang: Language) -> Self {
        let prev = i18n::language();
        i18n::show(lang);
        Self(prev)
    }
}

impl Drop for LangGuard {
    fn drop(&mut self) {
        i18n::show(self.0);
    }
}

fn new_file_in(lang: Language, kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    i18n::show(lang);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

fn toolbar_font(s: &mut Scenario) -> String {
    s.with(|e, _| match e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) {
        Some(ToolItem::Select { value, .. }) => value.to_string(),
        _ => panic!("no font toolbar item"),
    })
}

fn read_zip_part(path: &std::path::Path, part: &str) -> String {
    let pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).expect("read saved file")).expect("open zip");
    String::from_utf8(pkg.read(part).expect("read part")).expect("utf8 part")
}

fn export_and_extract_pdf_text(source_path: &std::path::Path, tag: &str) -> String {
    let bytes = std::fs::read(source_path).expect("read saved doc");
    let out_dir = crate::test_support::private_dir(tag);
    let file_name = source_path.file_name().unwrap().to_string_lossy().into_owned();
    let parsed = crate::parse_args_from(vec!["--export".into(), "pdf".into(), file_name.clone()]).unwrap();
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), tag.into(), Some(file_name), &bytes).unwrap();
    let pres = ibis_formats::read(&bytes).unwrap();
    crate::export::export(pres, &options).expect("export pdf");
    let pdf_bytes = std::fs::read(out_dir.join(format!("{tag}.pdf"))).unwrap();
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf_bytes).unwrap();
    let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).unwrap();
    scene.text_index.chars.iter().map(|c| c.ch).collect()
}

/// T09 (R09): Bundled UI (`IBMPlexSans-Regular`) and body (`Carlito` 4 faces) fonts cover all 18 Polish
/// diacritics without `.notdef`, and Polish new DOCX/XLSX/PPTX preserve all 18 characters across
/// typing, shaping, save/reopen, and PDF export text extraction.
fn t09_polish_diacritics_and_pdf() {
    let root = crate::shell::scenario::repo_root();
    for rel in [
        "crates/ibis-office-app/fonts/IBMPlexSans-Regular.ttf",
        "crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf",
        "crates/ibis-office-render/fonts/carlito/Carlito-Bold.ttf",
        "crates/ibis-office-render/fonts/carlito/Carlito-Italic.ttf",
        "crates/ibis-office-render/fonts/carlito/Carlito-BoldItalic.ttf",
    ] {
        let bytes = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let face = ttf_parser::Face::parse(&bytes, 0).unwrap_or_else(|e| panic!("{rel}: {e}"));
        for ch in POLISH_18_DIACRITICS.chars() {
            let gid = face.glyph_index(ch).map(|g| g.0).unwrap_or(0);
            assert_ne!(gid, 0, "T09: {rel} missing Polish diacritic U+{:04X} '{ch}'", ch as u32);
        }
    }

    let _guard = LangGuard::set(Language::Polish);
    let sample = format!("Polski 18: {POLISH_18_DIACRITICS}");

    // 1. DOCX: type -> shape check -> save -> reopen -> PDF extract
    {
        let mut s = new_file_in(Language::Polish, Kind::Document);
        s.type_text(&sample);
        s.settle();
        let line_ref = sample.clone();
        s.update(move |e, window, _| {
            let ts = window.text_system();
            let font = e.resources.font(&ibis_doc_model::TextStyle { font: Some("Calibri".into()), ..Default::default() });
            let run = gpui_kit::TextRun {
                len: line_ref.len(),
                font,
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = ts.shape_line(gpui_kit::SharedString::from(line_ref.clone()), gpui_kit::px(14.0), &[run], None);
            assert!(!shaped.runs.is_empty(), "T09 DOCX: shaped runs non-empty");
            for r in &shaped.runs {
                for g in &r.glyphs {
                    let ch = line_ref[g.index..].chars().next().unwrap_or(' ');
                    if !ch.is_whitespace() {
                        assert_ne!(g.id.0, 0, "T09 DOCX: .notdef glyph for U+{:04X} '{ch}'", ch as u32);
                    }
                }
            }
        });
        let saved = s.save_as("issue437-t09-pl.docx");
        drop(s);

        let mut reopened = Scenario::open(saved.to_str().unwrap());
        reopened.settle();
        assert_eq!(reopened.paragraph(0).1, sample, "T09 DOCX: reopened text matches");
        drop(reopened);

        let extracted = export_and_extract_pdf_text(&saved, "issue437_t09_docx_pdf");
        for ch in POLISH_18_DIACRITICS.chars() {
            assert!(extracted.contains(ch), "T09 DOCX PDF missing U+{:04X} '{ch}': {extracted}", ch as u32);
        }
    }

    // 2. XLSX: type into A1 -> save -> reopen -> PDF extract
    {
        let mut s = new_file_in(Language::Polish, Kind::Workbook);
        s.click_cell("A1");
        s.key("f2");
        s.type_text(&sample);
        s.key("enter");
        s.settle();
        let saved = s.save_as("issue437-t09-pl.xlsx");
        drop(s);

        let reread = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
        let ShapeKind::Sheet(sheet) = &reread.slides[0].shapes[0].kind else { panic!("sheet") };
        let cell_val = sheet.cell(0, 0).map(|c| c.text.as_str()).unwrap_or("");
        assert_eq!(cell_val, sample, "T09 XLSX: reopened A1 matches");

        let extracted = export_and_extract_pdf_text(&saved, "issue437_t09_xlsx_pdf");
        for ch in POLISH_18_DIACRITICS.chars() {
            assert!(extracted.contains(ch), "T09 XLSX PDF missing U+{:04X} '{ch}': {extracted}", ch as u32);
        }
    }

    // 3. PPTX: type into title shape -> save -> reopen -> PDF extract
    {
        let mut s = new_file_in(Language::Polish, Kind::Presentation);
        s.double_click_shape(0);
        s.settle();
        s.type_text(&sample);
        s.key("escape");
        s.settle();
        let saved = s.save_as("issue437-t09-pl.pptx");
        drop(s);

        let reread = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
        let title_text = reread.slides[0].shapes[0].text_body().map(|b| b.paragraphs[0].text()).unwrap_or_default();
        assert_eq!(title_text, sample, "T09 PPTX: reopened title matches");

        let extracted = export_and_extract_pdf_text(&saved, "issue437_t09_pptx_pdf");
        for ch in POLISH_18_DIACRITICS.chars() {
            assert!(extracted.contains(ch), "T09 PPTX PDF missing U+{:04X} '{ch}': {extracted}", ch as u32);
        }
    }
}

fn lang_popup_open() -> bool {
    buttons::all().iter().any(|id| id.contains("searchable-item-settings-language"))
}

/// T14 (R08): Settings > General > Language dropdown satisfies the K0256 popup contract:
/// (1) opens via shared `dropdown_list`, (2) outside click closes without changing language,
/// (3) `Esc` closes without changing language, (4) keyboard `down`/`up`/`enter` picks `Polski`.
fn t14_language_dropdown_popup_contract() {
    let _dir = settings_folder("issue437-t14");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 900.);
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::English), cx));
    s.menu("tools.settings");
    s.settle();
    assert_eq!(i18n::language(), Language::English);

    // 1. Open dropdown via click -> shared `searchable-item-settings-language` items appear.
    buttons::click(&mut s, "settings-language");
    s.settle();
    assert!(lang_popup_open(), "T14: language dropdown opened");

    // 2. Outside click closes popup without changing language.
    let btn = buttons::bounds("settings-language").expect("settings-language bounds");
    let out_x = (f32::from(btn.left()) - 180.0).max(20.0);
    let out_y = f32::from(btn.top()) + 10.0;
    buttons::clear();
    s.click((out_x, out_y));
    s.settle();
    assert!(!lang_popup_open(), "T14: outside click closed language dropdown");
    assert_eq!(i18n::language(), Language::English, "T14: outside click kept English");

    // 3. Reopen and press `Escape` -> closes without changing language.
    buttons::click(&mut s, "settings-language");
    s.settle();
    assert!(lang_popup_open(), "T14: reopened for Esc check");
    buttons::clear();
    s.key("escape");
    s.settle();
    assert!(!lang_popup_open(), "T14: Esc closed language dropdown");
    assert_eq!(i18n::language(), Language::English, "T14: Esc kept English");

    // 4. Reopen and navigate with Down / Up / Enter to pick `Polski`.
    // Order: 0=System, 1=English (current), 2=Japanese, 3=Indonesian, 4=German,
    // 5=Spanish, 6=French, 7=Italian, 8=Dutch, 9=Polish, 10=Portuguese.
    buttons::click(&mut s, "settings-language");
    s.settle();
    assert!(lang_popup_open(), "T14: reopened for keyboard navigation");
    // Move down 9 steps (1 -> 10 Portuguese), then up 1 step (10 -> 9 Polish), then Enter.
    for _ in 0..9 {
        s.key("down");
    }
    s.key("up");
    s.key("enter");
    s.settle();
    assert!(!lang_popup_open(), "T14: Enter closed language dropdown");
    assert_eq!(i18n::language(), Language::Polish, "T14: keyboard Down/Up/Enter selected Polish");
    assert_eq!(i18n::setting(), LanguageSetting::Fixed(Language::Polish));

    end_settings();
}

/// T17 (R06, R09): Under `Language::Polish`, new DOCX/XLSX/PPTX use `Calibri` (`Calibri Light` for
/// PPTX title), `#438` formatting marks default OFF, DOCX saves `pl-PL`, and XLSX `TEXT` honors
/// Polish LCID `0x0415`.
fn t17_polish_new_documents_and_calc() {
    let _dir = settings_folder("issue437-t17");
    let _guard = LangGuard::set(Language::Polish);
    crate::shell::settings::remove("docx.marks.paragraph");

    // 1. DOCX: Calibri 11, #438 marks OFF, save/reopen keeps `pl-PL`.
    {
        let mut s = new_file_in(Language::Polish, Kind::Document);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T17 DOCX: default font Calibri");
        assert!(!crate::shell::settings_dialog::docx_mark_shown("docx.marks.paragraph"), "T17: #438 paragraph mark defaults OFF in Polish");
        s.type_text("Zażółć gęślą jaźń");
        s.settle();
        let saved = s.save_as("issue437-t17-pl.docx");
        let styles = read_zip_part(&saved, "word/styles.xml");
        assert!(styles.contains(r#"w:ascii="Calibri""#), "T17 DOCX: styles keep Calibri");
        assert!(styles.contains(r#"w:val="pl-PL""#), "T17 DOCX: styles keep pl-PL");
        drop(s);
        let mut reopened = Scenario::open(saved.to_str().unwrap());
        reopened.settle();
        assert_eq!(reopened.paragraph(0).1, "Zażółć gęślą jaźń");
    }

    // 2. PPTX: title placeholder `Calibri Light`, subtitle `Calibri`, `pl-PL`.
    {
        let mut s = new_file_in(Language::Polish, Kind::Presentation);
        s.double_click_shape(0);
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri Light", "T17 PPTX: title Calibri Light");
        s.type_text("Tytuł");
        s.key("escape");
        s.settle();
        s.double_click_shape(1);
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T17 PPTX: subtitle Calibri");
        s.type_text("Podtytuł");
        s.key("escape");
        s.settle();
        let title_lang = s.with(|e, _| e.presentation().slides[0].shapes[0].text_body().and_then(|b| b.paragraphs[0].runs.first()).and_then(|r| r.style.lang.clone()));
        assert_eq!(title_lang.as_deref(), Some("pl-PL"), "T17 PPTX: title lang pl-PL");
    }

    // 3. XLSX: Calibri, row height 15 pt, and `TEXT` with Polish LCID `[$-415]dddd` -> `wtorek` (2026-12-15 is Tuesday).
    {
        let mut s = new_file_in(Language::Polish, Kind::Workbook);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T17 XLSX: default font Calibri");
        let rh_pt = s.with(|e, _| {
            let ShapeKind::Sheet(sheet) = &e.presentation().slides[0].shapes[0].kind else { panic!("sheet") };
            sheet.default_row as f64 / ibis_doc_model::EMU_PER_POINT as f64
        });
        assert!((rh_pt - 15.0).abs() < 0.01, "T17 XLSX: default row height 15 pt, got {rh_pt}");
        s.click_cell("A1");
        s.key("f2");
        s.type_text("=TEXT(DATE(2026,12,15),\"[$-415]dddd\")");
        s.key("enter");
        s.settle();
        let shown = s.with(|e, _| {
            let ShapeKind::Sheet(sheet) = &e.presentation().slides[0].shapes[0].kind else { panic!("sheet") };
            sheet.cell(0, 0).map(|c| c.text.clone()).unwrap_or_default()
        });
        assert_eq!(shown.to_lowercase(), "wtorek", "T17 XLSX: Polish LCID 0x0415 weekday name, got {shown:?}");
    }

    end_settings();
}
