// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #434 additional requirement (design: `tasks/doc/test-design/issue-434-locale-default-font.md`):
//! locale-aware default fonts, sizes, margins, row heights, BCP-47 language tags, and RTL across all
//! 20 UI languages × 3 formats (DOCX, XLSX, PPTX) + Markdown / TXT imports (T11, T13–T15, T17–T21, T23–T24).

use super::Scenario;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::chrome::ToolItem;
use crate::shell::i18n::{Language, language, show};
use crate::xlsx::scenarios::SheetSteps as _;
use ibis_doc_model::{Block, FlowPos, ShapeKind, flow_command};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue434_t11_txt_and_text_imports_follow_ui_language", t11_txt_imports as fn()),
        ("shell::issue434_t13_docx_new_toolbar_and_typing_in_vi_en", t13_docx_toolbar),
        ("shell::issue434_t14_xlsx_new_toolbar_and_edit_in_vi_en", t14_xlsx_toolbar),
        ("shell::issue434_t15_pptx_new_toolbar_and_typing_in_vi_en", t15_pptx_toolbar),
        ("docx::issue434_t17_complex_scripts_ar_he_hi_th_layout_no_tofu", t17_complex_scripts),
        ("shell::issue434_t18_vi_docx_roundtrip_and_pdf_export", t18_vi_pdf_export),
        ("shell::issue434_t19_locale_new_files_roundtrip_and_undo_redo", t19_roundtrip_undo_redo),
        ("shell::issue434_t20_switching_ui_language_does_not_mutate_open_doc", t20_lang_switch_keeps_open_doc),
        ("shell::issue434_t21_existing_files_unchanged_under_non_cjk_ui", t21_existing_files_unchanged),
        ("shell::issue434_t23_mixed_vi_cjk_typing_and_empty_save", t23_mixed_and_empty_save),
        ("shell::issue434_t24_all_new_file_entrypoints_and_multi_locale_tabs", t24_all_entrypoints_and_tabs),
    ]
}

const VIETNAMESE_49_TONES: &str = "ÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝàáâãèéêìíòóôõùúýĂăĐđĨĩŨũƠơƯưẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợỤụỦủỨứỪừỬửỮữỰựỲỳỴỵỶỷỸỹ";
const YU_MINCHO: &str = "游明朝"; // i18n-ok（書体名）
const YU_GOTHIC: &str = "游ゴシック"; // i18n-ok（書体名）

struct LangGuard(Language);

impl LangGuard {
    fn set(lang: Language) -> Self {
        let prev = language();
        show(lang);
        Self(prev)
    }
}

impl Drop for LangGuard {
    fn drop(&mut self) {
        show(self.0);
    }
}

fn new_file_in(lang: Language, kind: Kind) -> Scenario {
    // `Scenario::start_view()` resets `i18n` to Japanese, so set `lang` after creating the scenario.
    let mut s = Scenario::start_view();
    show(lang);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

fn open_path_in(lang: Language, path: std::path::PathBuf) -> Scenario {
    let mut s = Scenario::start_view();
    show(lang);
    s.update(move |e, w, cx| e.open_path(path, None, w, cx));
    s.settle();
    s
}

fn toolbar_font(s: &mut Scenario) -> String {
    s.with(|e, _| match e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) {
        Some(ToolItem::Select { value, .. }) => value.to_string(),
        _ => panic!("no font toolbar item"),
    })
}

fn toolbar_size(s: &mut Scenario) -> String {
    s.with(|e, _| match e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::FontSize { .. })) {
        Some(ToolItem::FontSize { value: Some(v), .. }) => v.to_string(),
        _ => panic!("no font-size toolbar item"),
    })
}

fn read_zip_part(path: &std::path::Path, part: &str) -> String {
    let pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).expect("read saved file")).expect("open zip");
    String::from_utf8(pkg.read(part).expect("read part")).expect("utf8 part")
}

/// T11 (R5): `.txt` / `.log` (and shared `build_docx_from_blocks_for_locale` helper for `.eml`)
/// follow UI language (`vi`/`en` -> Calibri + BCP-47 `w:lang`, `ar` -> `<w:bidi/>`), and unmodified
/// `.docx` save preserves body text.
fn t11_txt_imports() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue434-t11");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    for (lang, bcp47, sample) in [
        (Language::Vietnamese, "vi-VN", "Xin chào Tiếng Việt: Ăă Ââ Đđ Êê Ôô Ơơ Ưư\nDòng hai."),
        (Language::English, "en-US", "Hello English plain text.\nSecond line."),
    ] {
        let _guard = LangGuard::set(lang);
        let txt_path = dir.join(format!("sample-{bcp47}.txt"));
        std::fs::write(&txt_path, sample).unwrap();
        let mut s = open_path_in(lang, txt_path);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T11 ({bcp47}): toolbar shows Calibri");
        let saved = s.save_as(&format!("issue434-t11-{bcp47}.docx"));
        let styles = read_zip_part(&saved, "word/styles.xml");
        assert!(styles.contains(r#"w:ascii="Calibri""#), "T11 ({bcp47}): saved Calibri");
        assert!(styles.contains(&format!(r#"w:val="{bcp47}""#)), "T11 ({bcp47}): saved w:lang {bcp47}");
        let reread = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
        let body_text: String = reread.flow.as_deref().unwrap().body.iter().filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            _ => None,
        }).collect::<Vec<_>>().join("\n");
        assert!(body_text.contains(sample.lines().next().unwrap()), "T11 ({bcp47}): body preserved on unmodified save");
    }

    // Arabic RTL `.txt`
    {
        let _guard = LangGuard::set(Language::Arabic);
        let ar_path = dir.join("sample-ar.txt");
        std::fs::write(&ar_path, "مرحبا بالعالم").unwrap();
        let mut s = open_path_in(Language::Arabic, ar_path);
        let bidi = s.with(|e, _| e.presentation().flow.as_ref().unwrap().styles.defaults_para.bidi.unwrap_or(false));
        assert!(bidi, "T11 (ar): RTL paragraph default");
        assert_eq!(toolbar_font(&mut s), "Calibri", "T11 (ar): toolbar shows Calibri");
    }

    // Shared helper contract for future `.eml` / converted text formats:
    let helper_bytes = ibis_formats::docx_convert::build_docx_from_blocks_for_locale(
        &[ibis_formats::docx_convert::ConvBlock::Para(ibis_formats::docx_convert::ConvPara {
            runs: vec![ibis_formats::docx_convert::ConvRun { text: "Mail body".into(), ..Default::default() }],
            ..Default::default()
        })],
        Some("Subject"),
        "vi",
    )
    .expect("shared helper");
    let pkg = ibis_formats::ibis_ooxml::Package::open(helper_bytes).unwrap();
    let styles = String::from_utf8(pkg.read("word/styles.xml").unwrap()).unwrap();
    assert!(styles.contains(r#"w:ascii="Calibri""#) && styles.contains(r#"w:val="vi-VN""#));

    let _ = std::fs::remove_dir_all(&dir);
}

/// T13 (R6): new DOCX in `vi` and `en` shows `Calibri` / `11` initially, while typing Vietnamese
/// tone letters, after typing, and after pressing Enter into a new empty paragraph (no rollback to Yu Mincho).
fn t13_docx_toolbar() {
    for lang in [Language::Vietnamese, Language::English] {
        let _guard = LangGuard::set(lang);
        let mut s = new_file_in(lang, Kind::Document);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T13 ({lang:?}): initial font is Calibri");
        assert_eq!(toolbar_size(&mut s), "11", "T13 ({lang:?}): initial size is 11");

        s.type_text("Tiếng Việt: Ăă Ââ Đđ Êê Ôô Ơơ Ưư");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T13 ({lang:?}): stays Calibri after typing Vietnamese");
        assert_ne!(toolbar_font(&mut s), YU_MINCHO);

        s.key("enter");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T13 ({lang:?}): stays Calibri on new empty paragraph after Enter");
        s.type_text("Line 2");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T13 ({lang:?}): stays Calibri on line 2");
    }
}

/// T14 (R6): new XLSX in `vi` and `en` shows `Calibri` / `11`, stays `Calibri` during and after
/// editing A1, and has default row height 15 pt.
fn t14_xlsx_toolbar() {
    for lang in [Language::Vietnamese, Language::English] {
        let _guard = LangGuard::set(lang);
        let mut s = new_file_in(lang, Kind::Workbook);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T14 ({lang:?}): initial font Calibri");
        assert_eq!(toolbar_size(&mut s), "11", "T14 ({lang:?}): initial size 11");

        let default_rh_pt = s.with(|e, _| {
            let ShapeKind::Sheet(sheet) = &e.presentation().slides[0].shapes[0].kind else { panic!("sheet") };
            sheet.default_row as f64 / ibis_doc_model::EMU_PER_POINT as f64
        });
        assert!((default_rh_pt - 15.0).abs() < 0.01, "T14 ({lang:?}): default row height 15 pt, got {default_rh_pt}");

        s.click_cell("A1");
        s.key("f2");
        s.type_text("Tiếng Việt");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T14 ({lang:?}): editing A1 keeps Calibri");
        assert_ne!(toolbar_font(&mut s), YU_GOTHIC);

        s.key("enter");
        s.click_cell("A1");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T14 ({lang:?}): committed A1 keeps Calibri");
    }
}

/// T15 (R6): new PPTX in `vi` and `en` shows `Calibri Light` on title placeholder and `Calibri` on
/// subtitle placeholder, and typed runs carry BCP-47 `lang` (`vi-VN` / `en-US`).
fn t15_pptx_toolbar() {
    for (lang, bcp47) in [(Language::Vietnamese, "vi-VN"), (Language::English, "en-US")] {
        let _guard = LangGuard::set(lang);
        let mut s = new_file_in(lang, Kind::Presentation);

        // Title placeholder (shape 0) -> major Latin (`Calibri Light`).
        s.double_click_shape(0);
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri Light", "T15 ({bcp47}): title placeholder shows Calibri Light");
        s.type_text("Tiêu đề");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri Light", "T15 ({bcp47}): typed title stays Calibri Light");
        s.key("escape");
        s.settle();

        // Subtitle placeholder (shape 1) -> minor Latin (`Calibri`).
        s.double_click_shape(1);
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T15 ({bcp47}): subtitle placeholder shows Calibri");
        s.type_text("Phụ đề");
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T15 ({bcp47}): typed subtitle stays Calibri");
        s.key("escape");
        s.settle();

        let (title_lang, sub_lang) = s.with(|e, _| {
            let slide = &e.presentation().slides[0];
            let l0 = slide.shapes[0].text_body().and_then(|b| b.paragraphs[0].runs.first()).and_then(|r| r.style.lang.clone());
            let l1 = slide.shapes[1].text_body().and_then(|b| b.paragraphs[0].runs.first()).and_then(|r| r.style.lang.clone());
            (l0, l1)
        });
        assert_eq!(title_lang.as_deref(), Some(bcp47), "T15 ({bcp47}): title run lang");
        assert_eq!(sub_lang.as_deref(), Some(bcp47), "T15 ({bcp47}): subtitle run lang");
    }
}

/// T17 (R7): complex scripts (`ar`, `he`, `hi`, `th`) in their locale's new DOCX lay out cleanly
/// with zero `.notdef` glyphs and without falling through Yu Mincho.
fn t17_complex_scripts() {
    let cases = [
        (Language::Arabic, "مرحبا بالعالم في مستند جديد"),
        (Language::Hebrew, "שלום עולם במסמך חדש"),
        (Language::Hindi, "नमस्ते दुनिया नए दस्तावेज़ में"),
        (Language::Thai, "สวัสดีชาวโลกในเอกสารใหม่"),
    ];
    for (lang, text) in cases {
        let _guard = LangGuard::set(lang);
        let mut s = new_file_in(lang, Kind::Document);
        assert_eq!(toolbar_font(&mut s), "Calibri", "T17 ({lang:?}): starts in Calibri");
        s.type_text(text);
        s.settle();
        // Verify shaping via GPUI TextSystem produces non-zero glyph IDs (0 .notdef) for every non-space character.
        s.update(move |e, window, _| {
            let ts = window.text_system();
            let font = e.resources.font(&ibis_doc_model::TextStyle { font: Some("Calibri".into()), ..Default::default() });
            let run = gpui_kit::TextRun {
                len: text.len(),
                font,
                color: gpui_kit::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = ts.shape_line(gpui_kit::SharedString::from(text), gpui_kit::px(14.0), &[run], None);
            assert!(!shaped.runs.is_empty(), "T17 ({lang:?}): shaped runs non-empty");
            for r in &shaped.runs {
                for g in &r.glyphs {
                    let ch = text[g.index..].chars().next().unwrap_or(' ');
                    if !ch.is_whitespace() {
                        assert_ne!(g.id.0, 0, "T17 ({lang:?}): .notdef glyph for U+{:04X} '{ch}'", ch as u32);
                    }
                }
            }
        });
    }
}

/// T18 (R7, R8): `vi` UI new DOCX with all 49 Vietnamese tone letters -> save -> reopen -> headless
/// PDF export; verify `w:rFonts`/`w:lang`/body preserved and exported PDF preserves all Vietnamese
/// characters without embedding Yu Mincho.
fn t18_vi_pdf_export() {
    let _guard = LangGuard::set(Language::Vietnamese);
    let mut s = new_file_in(Language::Vietnamese, Kind::Document);
    let line = format!("Tiếng Việt 49: {VIETNAMESE_49_TONES}");
    s.type_text(&line);
    s.settle();

    let saved_path = s.save_as("issue434-t18-vi.docx");
    let styles = read_zip_part(&saved_path, "word/styles.xml");
    assert!(styles.contains(r#"w:ascii="Calibri""#), "T18: styles keep Calibri");
    assert!(styles.contains(r#"w:val="vi-VN""#), "T18: styles keep vi-VN");
    drop(s);

    // Reopen saved file.
    let mut reopened = Scenario::open(saved_path.to_str().unwrap());
    reopened.settle();
    let (_, text) = reopened.paragraph(0);
    assert_eq!(text, line, "T18: reopened text matches all 49 tone letters");
    assert_eq!(toolbar_font(&mut reopened), "Calibri", "T18: reopened toolbar font is Calibri");
    drop(reopened);

    // Headless PDF export and inspection.
    let docx_bytes = std::fs::read(&saved_path).unwrap();
    let out_dir = crate::test_support::private_dir("issue434_t18_vi_pdf");
    let parsed = crate::parse_args_from(vec!["--export".into(), "pdf".into(), "t18.docx".into()]).unwrap();
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), "t18".into(), Some("t18.docx".into()), &docx_bytes).unwrap();
    let pres = ibis_formats::read(&docx_bytes).unwrap();
    crate::export::export(pres, &options).expect("T18: export pdf");
    let pdf_bytes = std::fs::read(out_dir.join("t18.pdf")).unwrap();

    // Check extracted PDF text has all 49 Vietnamese tone letters and no Yu Mincho font embedded.
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf_bytes.clone()).unwrap();
    let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).unwrap();
    let extracted: String = scene.text_index.chars.iter().map(|c| c.ch).collect();
    for ch in VIETNAMESE_49_TONES.chars() {
        assert!(extracted.contains(ch), "T18: PDF text missing Vietnamese char U+{:04X} '{ch}': {extracted}", ch as u32);
    }
    let pdf_latin = String::from_utf8_lossy(&pdf_bytes);
    assert!(
        !pdf_latin.contains("YuMincho") && !pdf_latin.contains("Yu Mincho"),
        "T18: exported Vietnamese PDF must not fall back to Yu Mincho"
    );
}

/// T19 (R8): 3 formats × (`vi`, `ar`, `zh-Hans`) create -> type -> Undo -> Redo -> save -> reopen.
fn t19_roundtrip_undo_redo() {
    for (lang, expected_docx_ea, expected_xlsx_font, expect_rtl, tag) in [
        (Language::Vietnamese, "Yu Mincho", "Calibri", false, "vi"),
        (Language::Arabic, "Yu Mincho", "Calibri", true, "ar"),
        (Language::SimplifiedChinese, "DengXian", "DengXian", false, "zh-hans"),
    ] {
        let _guard = LangGuard::set(lang);

        // DOCX
        {
            let mut s = new_file_in(lang, Kind::Document);
            s.type_text("ABC");
            s.settle();
            assert_eq!(s.paragraph(0).1, "ABC");
            for _ in 0..3 {
                s.key("cmd-z");
            }
            s.settle();
            assert_eq!(s.paragraph(0).1, "", "T19 ({tag}) DOCX undo");
            for _ in 0..3 {
                s.key("cmd-shift-z");
            }
            s.settle();
            assert_eq!(s.paragraph(0).1, "ABC", "T19 ({tag}) DOCX redo");
            let saved = s.save_as(&format!("issue434-t19-{tag}.docx"));
            drop(s);
            let reopened = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
            let flow = reopened.flow.as_deref().unwrap();
            assert_eq!(flow.styles.defaults_run.font.as_deref(), Some("Calibri"));
            assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some(expected_docx_ea));
            assert_eq!(flow.styles.defaults_para.bidi.unwrap_or(false), expect_rtl);
        }

        // XLSX
        {
            let mut s = new_file_in(lang, Kind::Workbook);
            s.click_cell("A1");
            s.type_text("Hi");
            s.key("enter");
            s.settle();
            s.key("cmd-z");
            s.settle();
            s.key("cmd-shift-z");
            s.settle();
            let saved = s.save_as(&format!("issue434-t19-{tag}.xlsx"));
            drop(s);
            let reopened = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
            let def = reopened.workbook.as_ref().and_then(|w| w.default_style.as_ref()).expect("default_style");
            let ShapeKind::Sheet(sheet) = &reopened.slides[0].shapes[0].kind else { panic!("sheet") };
            assert_eq!(def.font.as_deref(), Some(expected_xlsx_font), "T19 ({tag}) XLSX font");
            assert_eq!(sheet.right_to_left, expect_rtl, "T19 ({tag}) XLSX rtl");
        }

        // PPTX
        {
            let mut s = new_file_in(lang, Kind::Presentation);
            s.double_click_shape(0);
            s.type_text("Slide");
            s.key("escape");
            s.settle();
            s.key("cmd-z");
            s.settle();
            s.key("cmd-shift-z");
            s.settle();
            let saved = s.save_as(&format!("issue434-t19-{tag}.pptx"));
            drop(s);
            let reopened = ibis_formats::read(&std::fs::read(&saved).unwrap()).unwrap();
            let theme = reopened.theme_fonts.as_ref().unwrap();
            assert_eq!(theme.minor.latin.as_deref(), Some("Calibri"), "T19 ({tag}) PPTX minor latin");
            if tag == "zh-hans" {
                assert_eq!(theme.minor.east_asian.as_deref(), Some("DengXian"));
            }
        }
    }
}

/// T20 (R9): switching UI language from `ja` to `vi` while a `ja` DOCX is open does NOT mutate
/// the open tab's font/margins/lang/dirty state, while a subsequent new tab uses `vi` defaults.
fn t20_lang_switch_keeps_open_doc() {
    let _guard = LangGuard::set(Language::Japanese);
    let mut s = new_file_in(Language::Japanese, Kind::Document);
    let before = s.with(|e, _| {
        let f = e.presentation().flow.as_ref().unwrap();
        (f.styles.defaults_run.font.clone(), f.styles.defaults_run.size, f.page.top, e.is_dirty())
    });
    assert_eq!(before.0.as_deref(), Some(YU_MINCHO));
    assert_eq!(before.1, Some(1050));

    // Switch UI language to Vietnamese while tab 0 remains open.
    show(Language::Vietnamese);
    s.settle();
    let after_switch = s.with(|e, _| {
        let f = e.presentation().flow.as_ref().unwrap();
        (f.styles.defaults_run.font.clone(), f.styles.defaults_run.size, f.page.top, e.is_dirty())
    });
    assert_eq!(before, after_switch, "T20: switching UI language must not mutate open Japanese doc");

    // Open a second new tab under Vietnamese UI -> must get Calibri 11 pt 1-in margins.
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.settle();
    let tab2 = s.with(|e, _| {
        let f = e.presentation().flow.as_ref().unwrap();
        (f.styles.defaults_run.font.clone(), f.styles.defaults_run.size, f.page.top)
    });
    assert_eq!(tab2.0.as_deref(), Some("Calibri"), "T20: second tab gets Calibri");
    assert_eq!(tab2.1, Some(1100), "T20: second tab gets 11 pt");
    assert_eq!(tab2.2, 1440 * 635, "T20: second tab gets 1 in top margin");

    // Switch back to tab 0 -> still untouched Japanese defaults.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    let tab1_again = s.with(|e, _| {
        let f = e.presentation().flow.as_ref().unwrap();
        (f.styles.defaults_run.font.clone(), f.styles.defaults_run.size, f.page.top)
    });
    assert_eq!(tab1_again, (before.0, before.1, before.2), "T20: tab 0 unchanged");
}

/// T21 (R9): existing `.docx` / `.xlsx` / `.pptx` opened and saved under `vi` UI keep their original
/// styles, fonts, and margins intact (never overwritten with `Calibri`).
fn t21_existing_files_unchanged() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue434-t21");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Seed 3 Japanese-formatted existing files.
    let ja_docx = dir.join("ja-existing.docx");
    let ja_xlsx = dir.join("ja-existing.xlsx");
    let ja_pptx = dir.join("ja-existing.pptx");
    std::fs::write(&ja_docx, ibis_formats::blank_file_for_locale(Kind::Document, "ja").unwrap()).unwrap();
    std::fs::write(&ja_xlsx, ibis_formats::blank_file_for_locale(Kind::Workbook, "ja").unwrap()).unwrap();
    std::fs::write(&ja_pptx, ibis_formats::blank_file_for_locale(Kind::Presentation, "ja").unwrap()).unwrap();

    let _guard = LangGuard::set(Language::Vietnamese);

    // DOCX: open under `vi`, type 1 char, save -> defaults stay 游明朝 / 10.5 pt / 1985 twip.
    {
        let mut s = open_path_in(Language::Vietnamese, ja_docx.clone());
        s.type_text("X");
        s.settle();
        let saved = s.save_as("issue434-t21-docx.docx");
        let styles = read_zip_part(&saved, "word/styles.xml");
        let doc = read_zip_part(&saved, "word/document.xml");
        assert!(styles.contains(r#"w:ascii="游明朝""#), "T21 DOCX: original 游明朝 preserved"); // i18n-ok
        assert!(doc.contains(r#"w:top="1985""#), "T21 DOCX: original margin preserved");
    }

    // XLSX: open under `vi`, save -> default stays 游ゴシック / 11 pt.
    {
        let mut s = open_path_in(Language::Vietnamese, ja_xlsx.clone());
        let saved = s.save_as("issue434-t21-xlsx.xlsx");
        let styles = read_zip_part(&saved, "xl/styles.xml");
        assert!(styles.contains(r#"<name val="游ゴシック"/>"#), "T21 XLSX: original 游ゴシック preserved"); // i18n-ok
    }

    // PPTX: open under `vi`, save -> original `ja-JP` and `Aptos` theme preserved.
    {
        let mut s = open_path_in(Language::Vietnamese, ja_pptx.clone());
        let saved = s.save_as("issue434-t21-pptx.pptx");
        let pres = read_zip_part(&saved, "ppt/presentation.xml");
        let theme = read_zip_part(&saved, "ppt/theme/theme1.xml");
        assert!(pres.contains(r#"lang="ja-JP""#), "T21 PPTX: original ja-JP preserved");
        assert!(theme.contains(r#"Aptos Display"#), "T21 PPTX: original theme preserved");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// T23 (R10): mixed Vietnamese + CJK typing in a `vi` new DOCX switches toolbar slot by caret
/// position (Calibri on Vietnamese/Latin, eastAsia slot on 漢字), and saving an empty 0-char doc
/// preserves `Calibri` 11 pt `vi-VN`.
fn t23_mixed_and_empty_save() {
    let _guard = LangGuard::set(Language::Vietnamese);

    // Part 1: 0-char empty save -> reopen.
    {
        let mut s = new_file_in(Language::Vietnamese, Kind::Document);
        let saved = s.save_as("issue434-t23-empty.docx");
        drop(s);
        let styles = read_zip_part(&saved, "word/styles.xml");
        assert!(styles.contains(r#"w:ascii="Calibri""#) && styles.contains(r#"<w:sz w:val="22"/>"#) && styles.contains(r#"w:val="vi-VN""#));
        let mut reopened = open_path_in(Language::Vietnamese, saved);
        assert_eq!(toolbar_font(&mut reopened), "Calibri");
        assert_eq!(toolbar_size(&mut reopened), "11");
    }

    // Part 2: mixed Vietnamese + CJK text ("Xin chào 世界 Tiếng Việt").
    {
        let mut s = new_file_in(Language::Vietnamese, Kind::Document);
        s.type_text("Xin chào 世界 Tiếng Việt");
        s.settle();
        let (para, text) = s.paragraph(0);
        assert_eq!(text, "Xin chào 世界 Tiếng Việt");
        // Caret after Vietnamese at end -> Calibri.
        assert_eq!(toolbar_font(&mut s), "Calibri", "T23: caret after Vietnamese shows Calibri");
        // Caret after "世" (char index 10) -> eastAsia slot ("Yu Mincho").
        s.click_text(FlowPos::new(para, 10));
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Yu Mincho", "T23: caret after CJK shows eastAsia slot");
        // Caret after "Xin" (char index 3) -> Calibri.
        s.click_text(FlowPos::new(para, 3));
        s.settle();
        assert_eq!(toolbar_font(&mut s), "Calibri", "T23: caret after Latin shows Calibri");
        let doc = s.document();
        let p = flow_command::paragraph(&doc, para).unwrap();
        let (_, _, st) = p.format_at(1);
        assert_eq!(st.font.as_deref(), Some("Calibri"));
        assert_eq!(st.east_asian_font.as_deref(), Some("Yu Mincho"));
    }
}

/// T24 (R10, R11): single-session multi-locale sequence (`ja -> vi -> ar -> zh-Hans -> ko`) across
/// start-view new, `Ctrl+N` / `File > New`, and tab new-file entrypoints.
fn t24_all_entrypoints_and_tabs() {
    let _guard = LangGuard::set(Language::Japanese);

    // 1. Start view new (`e.new_file` from start view) + tab new (`e.new_file` with open doc) across 5 locales.
    let mut s = Scenario::start_view();
    let seq = [
        (Language::Japanese, YU_MINCHO, YU_MINCHO, false),
        (Language::Vietnamese, "Calibri", "Yu Mincho", false),
        (Language::Arabic, "Calibri", "Yu Mincho", true),
        (Language::SimplifiedChinese, "Calibri", "DengXian", false),
        (Language::Korean, "Calibri", "Malgun Gothic", false),
    ];
    for (idx, (lang, want_latin, want_ea, want_bidi)) in seq.into_iter().enumerate() {
        show(lang);
        s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
        s.settle();
        let (latin, ea, bidi) = s.with(|e, _| {
            let f = e.presentation().flow.as_ref().unwrap();
            (f.styles.defaults_run.font.clone(), f.styles.defaults_run.east_asian_font.clone(), f.styles.defaults_para.bidi.unwrap_or(false))
        });
        assert_eq!(latin.as_deref(), Some(want_latin), "T24 tab {idx} ({lang:?}) latin");
        assert_eq!(ea.as_deref(), Some(want_ea), "T24 tab {idx} ({lang:?}) ea");
        assert_eq!(bidi, want_bidi, "T24 tab {idx} ({lang:?}) bidi");
    }

    // Verify every earlier tab retained its own creation-time locale defaults.
    for (idx, (lang, want_latin, want_ea, want_bidi)) in seq.into_iter().enumerate() {
        s.update(move |e, w, cx| e.select_tab(idx, w, cx));
        s.settle();
        let (latin, ea, bidi) = s.with(|e, _| {
            let f = e.presentation().flow.as_ref().unwrap();
            (f.styles.defaults_run.font.clone(), f.styles.defaults_run.east_asian_font.clone(), f.styles.defaults_para.bidi.unwrap_or(false))
        });
        assert_eq!(latin.as_deref(), Some(want_latin), "T24 revisit tab {idx} ({lang:?}) latin");
        assert_eq!(ea.as_deref(), Some(want_ea), "T24 revisit tab {idx} ({lang:?}) ea");
        assert_eq!(bidi, want_bidi, "T24 revisit tab {idx} ({lang:?}) bidi");
    }

    // 2. Menu / action entrypoint (`file.new.workbook`, `file.new.presentation`) under `vi`.
    show(Language::Vietnamese);
    s.menu("file.new.workbook");
    s.settle();
    assert_eq!(toolbar_font(&mut s), "Calibri", "T24 menu file.new.workbook -> Calibri");
    s.menu("file.new.presentation");
    s.settle();
    let pptx_minor = s.with(|e, _| e.presentation().theme_fonts.as_ref().and_then(|t| t.minor.latin.clone()));
    assert_eq!(pptx_minor.as_deref(), Some("Calibri"), "T24 menu file.new.presentation -> Calibri");
}
