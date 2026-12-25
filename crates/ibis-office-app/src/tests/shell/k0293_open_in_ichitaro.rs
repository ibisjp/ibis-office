// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0293 (`tasks/doc/test-design/K0293.md`): when the document screen opens an Ichitaro file (`.jtd`, `.jtt`, `.jttc`),
//! the title-bar "Open in Word" button and the `File > Open in Word` menu item switch to "Open in Ichitaro" with a
//! self-drawn red "一" icon (no third-party brand logo) and launch Ichitaro instead of Word.

use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::shell::chrome::{MenuEntry, MenuId};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::shell::i18n::{Language, LanguageSetting};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::shell::scenario::{Scenario, find_item};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::shell::settings::{self, MultipleFilesMode};

/// All K0293 tests (T01..T17).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0293_t01_jtd_file_menu_label_and_enabled", t01_jtd_file_menu),
        ("shell::k0293_t02_jtt_and_jttc_also_switch_to_ichitaro", t02_jtt_and_jttc),
        ("shell::k0293_t03_jtd_title_bar_draws_red_icon_not_blue", t03_title_bar_red_icon),
        ("shell::k0293_t04_english_locale_shows_open_in_ichitaro", t04_english_locale),
        ("shell::k0293_t05_jtd_launches_ichitaro_setting_with_jtd_path", t05_launches_ichitaro),
        ("shell::k0293_t06_missing_ichitaro_opens_confirm_dialog_not_word", t06_missing_ichitaro_dialog),
        ("shell::k0293_t07_edit_as_docx_and_save_restores_word", t07_edit_as_docx_and_save),
        ("shell::k0293_t08_tab_switch_updates_icon_label_and_launcher", t08_tab_switch),
        ("shell::k0293_t09_dark_mode_keeps_red_icon_visible", t09_dark_mode_red_icon),
        ("shell::k0293_t10_unsaved_and_in_memory_jtd_disable_item", t10_unsaved_and_in_memory_jtd),
        ("shell::k0293_t11_file_menu_outside_click_dismisses", t11_file_menu_outside_click),
        ("shell::k0293_t12_file_menu_escape_dismisses", t12_file_menu_escape),
        ("shell::k0293_t13_file_menu_keyboard_executes_open_in_ichitaro", t13_file_menu_keyboard),
        ("shell::k0293_t14_i18n_twenty_languages_have_open_in_ichitaro", t14_i18n_twenty_languages),
        ("shell::k0293_t15_ichitaro_svg_asset_is_self_drawn_red_icon", t15_ichitaro_svg_asset),
        ("shell::k0293_t16_docx_md_and_oasys_stay_open_in_word", t16_non_jtd_stay_word),
        ("shell::k0293_t17_xlsx_and_pptx_menus_unchanged", t17_other_screens_unchanged),
    ]
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const ICHITARO_KEY: &str = "office_path.ichitaro";
#[cfg(any(target_os = "macos", target_os = "windows"))]
const WORD_KEY: &str = "office_path.word";
const TWENTY_LANGS: [&str; 20] = [
    "ar", "de", "en", "es", "fr", "he", "hi", "id", "it", "ja", "ko", "nl", "pl", "pt", "ru", "th", "tr", "vi", "zh-Hans", "zh-Hant",
];

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct SettingGuard {
    key: &'static str,
    prev: Option<String>,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl SettingGuard {
    fn set(key: &'static str, value: &str) -> Self {
        let prev = settings::get(key);
        settings::set(key, value);
        Self { key, prev }
    }

    fn remove(key: &'static str) -> Self {
        let prev = settings::get(key);
        settings::remove(key);
        Self { key, prev }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Drop for SettingGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => settings::set(self.key, v),
            None => settings::remove(self.key),
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn jtd_fixture(name: &str) -> Vec<u8> {
    std::fs::read(ibis_doc_model::test_fixture::require(&format!("fixtures/jtd/{name}"))).expect("jtd fixture")
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn open_disk_jtd(s: &mut Scenario, path: &Path) {
    let target = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(target.clone(), None, w, cx));
    for _ in 0..200 {
        s.wait(50);
        if s.with(|e, _| e.is_jtd() && e.path.as_deref() == Some(path)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(s.with(|e, _| e.is_jtd()), "expected .jtd to be opened as JTD: {}", path.display());
    assert_eq!(s.with(|e, _| e.path.clone()), Some(path.to_path_buf()), "expected disk path to be kept");
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn file_open_in_office_item(s: &mut Scenario) -> Option<(String, bool)> {
    s.with(|e, _| {
        let bar = e.menu_bar_menus().menus;
        let (_, entries) = bar.iter().find(|(id, _)| *id == MenuId::File)?;
        let item = find_item(entries, "window.open-in-office")?;
        Some((item.label.to_string(), item.disabled))
    })
}

/// Counts vivid blue pixels (Word badge `#185ABD`) and vivid red pixels (Ichitaro red badge/glyph) in the right half of the title bar.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn title_bar_right_blue_and_red_pixels(png_path: &Path) -> (usize, usize) {
    let img = image::open(png_path).expect("read screenshot png").to_rgba8();
    let (w, h) = img.dimensions();
    let x_start = w / 2;
    let y_end = h.min(96); // covers 1x (~38px) and 2x (~76px) title bar height
    let (mut blue, mut red) = (0usize, 0usize);
    for y in 0..y_end {
        for x in x_start..w {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            if a < 128 {
                continue;
            }
            if b > r.saturating_add(60) && b > g.saturating_add(40) {
                blue += 1;
            }
            if r > b.saturating_add(60) && r > g.saturating_add(40) {
                red += 1;
            }
        }
    }
    (blue, red)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn dummy_exe(s: &mut Scenario, name: &str) -> PathBuf {
    let p = s.screenshot_path(name).with_extension("exe");
    std::fs::write(&p, b"dummy").expect("write dummy exe");
    p
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn set_lang(s: &mut Scenario, lang: Language) {
    s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
    s.settle();
}

/// T01 (R1): `.jtd` opened from disk shows 「一太郎で開く」 and is enabled in the File menu.
fn t01_jtd_file_menu() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        set_lang(&mut s, Language::Japanese);
        let path = s.screenshot_path("k0293-t01").with_extension("jtd");
        std::fs::write(&path, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &path);
        let (label, disabled) = file_open_in_office_item(&mut s).expect("File > window.open-in-office");
        assert_eq!(label, "一太郎で開く", "T01: File menu label must switch to Ichitaro");
        assert!(!disabled, "T01: disk .jtd must enable Open in Ichitaro");
    }
}

/// T02 (R1): `.jtt` and `.jttc` also switch to 「一太郎で開く」 and stay enabled.
fn t02_jtt_and_jttc() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        set_lang(&mut s, Language::Japanese);
        for (ext, fixture) in [("jtt", "synthetic.jtd"), ("jttc", "synthetic.jttc")] {
            let path = s.screenshot_path(&format!("k0293-t02-{ext}")).with_extension(ext);
            std::fs::write(&path, jtd_fixture(fixture)).unwrap();
            open_disk_jtd(&mut s, &path);
            let (label, disabled) = file_open_in_office_item(&mut s).expect("File > window.open-in-office");
            assert_eq!(label, "一太郎で開く", "T02: .{ext} label must be Ichitaro");
            assert!(!disabled, "T02: .{ext} on disk must be enabled");
        }
    }
}

/// T03 (R2): Light mode title bar draws a red Ichitaro icon instead of Word's blue icon when `.jtd` is open.
fn t03_title_bar_red_icon() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 700.);
        s.update(|_, w, cx| {
            crate::shell::palette::force(false, cx);
            crate::shell::palette::apply_theme(Some(w), cx);
            cx.notify();
        });
        s.settle();
        let docx_shot = s.screenshot("k0293-t03-docx");
        let (docx_blue, docx_red) = title_bar_right_blue_and_red_pixels(&docx_shot);
        assert!(docx_blue >= 40, "T03 setup: expected Word blue icon pixels on .docx, got blue={docx_blue} red={docx_red}");

        let path = s.screenshot_path("k0293-t03-src").with_extension("jtd");
        std::fs::write(&path, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &path);
        s.settle();
        let jtd_shot = s.screenshot("k0293-t03-jtd");
        let (jtd_blue, jtd_red) = title_bar_right_blue_and_red_pixels(&jtd_shot);
        assert!(jtd_red >= 20, "T03: expected red Ichitaro icon pixels on .jtd, got blue={jtd_blue} red={jtd_red}");
        assert!(jtd_blue < docx_blue / 2, "T03: Word blue icon must be replaced on .jtd, got docx_blue={docx_blue} jtd_blue={jtd_blue}");
    }
}

/// T04 (R1, R2, R8): English UI shows "Open in Ichitaro" for `.jtd` and "Open in Word" for `.docx`.
fn t04_english_locale() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        set_lang(&mut s, Language::English);
        let (docx_label, _) = file_open_in_office_item(&mut s).expect("File > window.open-in-office");
        assert_eq!(docx_label, "Open in Word", "T04: .docx in English");

        let path = s.screenshot_path("k0293-t04").with_extension("jtd");
        std::fs::write(&path, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &path);
        let (jtd_label, disabled) = file_open_in_office_item(&mut s).expect("File > window.open-in-office");
        set_lang(&mut s, Language::Japanese);
        assert_eq!(jtd_label, "Open in Ichitaro", "T04: .jtd in English");
        assert!(!disabled);
    }
}

/// T05 (R3): Executing `window.open-in-office` on `.jtd` launches the configured `office_path.ichitaro` with the `.jtd` path.
fn t05_launches_ichitaro() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        let fake_taro = dummy_exe(&mut s, "k0293-t05-taro");
        let fake_word = dummy_exe(&mut s, "k0293-t05-word");
        let _g_taro = SettingGuard::set(ICHITARO_KEY, &fake_taro.to_string_lossy());
        let _g_word = SettingGuard::set(WORD_KEY, &fake_word.to_string_lossy());

        let jtd = s.screenshot_path("k0293-t05-doc").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);

        let _ = crate::shell::external::take_launched();
        s.menu("window.open-in-office");
        s.settle();
        let launched = crate::shell::external::take_launched();
        assert_eq!(launched.len(), 1, "T05: expected single launch, got {launched:?}");
        assert!(launched[0].contains(&*fake_taro.to_string_lossy()), "T05: expected Ichitaro exe, got {:?}", launched[0]);
        assert!(launched[0].contains(&*jtd.to_string_lossy()), "T05: expected .jtd path, got {:?}", launched[0]);
        assert!(!launched[0].contains(&*fake_word.to_string_lossy()), "T05: must not launch Word: {:?}", launched[0]);
    }
}

/// T06 (R3, R4): When Ichitaro is not configured/installed, `.jtd` must never launch Word; if unfound, confirm dialog opens.
fn t06_missing_ichitaro_dialog() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        let fake_word = dummy_exe(&mut s, "k0293-t06-word");
        let _g_taro = SettingGuard::remove(ICHITARO_KEY);
        let _g_word = SettingGuard::set(WORD_KEY, &fake_word.to_string_lossy());

        let jtd = s.screenshot_path("k0293-t06-doc").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);

        let _ = crate::shell::external::take_launched();
        s.menu("window.open-in-office");
        s.settle();
        let launched = crate::shell::external::take_launched();
        let dialog_open = s.with(|e, _| e.office_path_confirm_dialog_open);
        for cmd in &launched {
            assert!(!cmd.contains(&*fake_word.to_string_lossy()) && !cmd.to_ascii_uppercase().contains("WINWORD"), "T06: must never launch Word for .jtd: {cmd}");
        }
        // On a machine without Ichitaro installed, confirm dialog opens; if Ichitaro IS installed on the host, it launches Ichitaro (not Word).
        if launched.is_empty() {
            assert!(dialog_open, "T06: when Ichitaro is not found, path confirm dialog must open");
        }
    }
}

/// T07 (R5, R6): Converting `.jtd` via `edit_foreign_as_docx` restores "Wordで開く" (disabled while unsaved), and saving as `.docx` re-enables Word + blue icon.
fn t07_edit_as_docx_and_save() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        s.size(1200., 700.);
        set_lang(&mut s, Language::Japanese);
        s.update(|_, w, cx| {
            crate::shell::palette::force(false, cx);
            crate::shell::palette::apply_theme(Some(w), cx);
            cx.notify();
        });
        let jtd = s.screenshot_path("k0293-t07-src").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);
        assert_eq!(file_open_in_office_item(&mut s), Some(("一太郎で開く".to_string(), false)));

        s.update(|e, w, cx| e.edit_foreign_as_docx(w, cx));
        s.settle();
        assert_eq!(file_open_in_office_item(&mut s), Some(("Wordで開く".to_string(), true)), "T07: unsaved converted docx must be disabled Word");

        let saved_docx = s.screenshot_path("k0293-t07-saved").with_extension("docx");
        std::fs::write(&saved_docx, ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
        s.update(|e, _, cx| {
            e.set_file_path(Some(saved_docx.clone()));
            cx.notify();
        });
        s.settle();
        assert_eq!(file_open_in_office_item(&mut s), Some(("Wordで開く".to_string(), false)), "T07: saved .docx must be enabled Word");
        let shot = s.screenshot("k0293-t07-after-docx");
        let (blue, _) = title_bar_right_blue_and_red_pixels(&shot);
        assert!(blue >= 40, "T07: expected blue Word icon after switching back to .docx, got blue={blue}");
    }
}

/// T08 (R2, R3, R6): Switching tabs between `.docx` and `.jtd` dynamically switches label, icon (no stale Kind-only logo cache), and launched app.
fn t08_tab_switch() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let _mode = settings::MultipleFilesModeGuard::new(MultipleFilesMode::Tab);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 700.);
        set_lang(&mut s, Language::Japanese);
        s.update(|_, w, cx| {
            crate::shell::palette::force(false, cx);
            crate::shell::palette::apply_theme(Some(w), cx);
            cx.notify();
        });
        let fake_taro = dummy_exe(&mut s, "k0293-t08-taro");
        let fake_word = dummy_exe(&mut s, "k0293-t08-word");
        let _g_taro = SettingGuard::set(ICHITARO_KEY, &fake_taro.to_string_lossy());
        let _g_word = SettingGuard::set(WORD_KEY, &fake_word.to_string_lossy());

        // Tab 0 (.docx) warms the Word logo cache first.
        let shot_docx0 = s.screenshot("k0293-t08-tab0-initial");
        let (b0, _) = title_bar_right_blue_and_red_pixels(&shot_docx0);
        assert!(b0 >= 40, "T08 setup: tab 0 blue={b0}");

        // Open .jtd in Tab 1.
        let jtd = s.screenshot_path("k0293-t08-src").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        let jtd_clone = jtd.clone();
        s.update(|e, w, cx| {
            e.open_path_in_new_tab(jtd_clone.clone(), None, w, cx);
        });
        for _ in 0..200 {
            s.wait(50);
            if s.with(|e, _| e.tab_count() >= 2 && e.is_jtd()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(s.with(|e, _| e.is_jtd()), "T08: tab 1 must be .jtd");
        assert_eq!(file_open_in_office_item(&mut s), Some(("一太郎で開く".to_string(), false)));
        let shot_jtd = s.screenshot("k0293-t08-tab1-jtd");
        let (_, r1) = title_bar_right_blue_and_red_pixels(&shot_jtd);
        assert!(r1 >= 20, "T08: tab 1 must show red icon even after Word logo was cached, got red={r1}");

        let _ = crate::shell::external::take_launched();
        s.menu("window.open-in-office");
        s.settle();
        let l1 = crate::shell::external::take_launched();
        assert!(l1.len() == 1 && l1[0].contains(&*fake_taro.to_string_lossy()), "T08 tab 1 launch: {l1:?}");

        // Switch back to Tab 0 (.docx).
        s.update(|e, w, cx| e.select_tab(0, w, cx));
        s.settle();
        assert_eq!(file_open_in_office_item(&mut s), Some(("Wordで開く".to_string(), false)));
        let shot_docx1 = s.screenshot("k0293-t08-tab0-back");
        let (b2, _) = title_bar_right_blue_and_red_pixels(&shot_docx1);
        assert!(b2 >= 40, "T08: tab 0 back must show blue icon again, got blue={b2}");

        let _ = crate::shell::external::take_launched();
        s.menu("window.open-in-office");
        s.settle();
        let l2 = crate::shell::external::take_launched();
        assert!(l2.len() == 1 && l2[0].contains(&*fake_word.to_string_lossy()), "T08 tab 0 launch: {l2:?}");
    }
}

/// T09 (R2): Dark mode keeps the red Ichitaro icon clearly visible in the title bar.
fn t09_dark_mode_red_icon() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        s.size(1200., 700.);
        let jtd = s.screenshot_path("k0293-t09-src").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);
        s.update(|_, w, cx| {
            crate::shell::palette::force(true, cx);
            crate::shell::palette::apply_theme(Some(w), cx);
            cx.notify();
        });
        s.settle();
        let shot = s.screenshot("k0293-t09-dark");
        s.update(|_, w, cx| {
            crate::shell::palette::force(false, cx);
            crate::shell::palette::apply_theme(Some(w), cx);
            cx.notify();
        });
        let (_, red) = title_bar_right_blue_and_red_pixels(&shot);
        assert!(red >= 20, "T09: expected visible red Ichitaro icon in dark mode, got red={red}");
    }
}

/// T10 (R5): Edge cases: unsaved new document and in-memory `.jtd` (`path == None`) disable `window.open-in-office`.
fn t10_unsaved_and_in_memory_jtd() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        set_lang(&mut s, Language::Japanese);
        assert_eq!(file_open_in_office_item(&mut s), Some(("Wordで開く".to_string(), true)), "T10: unsaved blank document");

        let bytes = jtd_fixture("synthetic.jtd");
        let (pres, gallery) = crate::shell::foreign::ForeignFormat::Jtd.read(&bytes).expect("read synthetic.jtd");
        s.update(|e, w, cx| {
            e.load_foreign(crate::shell::foreign::ForeignFormat::Jtd, pres, "memory.jtd".into(), bytes, gallery, w, cx);
        });
        s.settle();
        assert_eq!(file_open_in_office_item(&mut s), Some(("一太郎で開く".to_string(), true)), "T10: in-memory .jtd has Ichitaro label and is disabled");
    }
}

/// T11 (R10): Popup contract (1) — outside click dismisses the open File menu showing 「一太郎で開く」.
fn t11_file_menu_outside_click() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        s.size(1200., 700.);
        set_lang(&mut s, Language::Japanese);
        let jtd = s.screenshot_path("k0293-t11").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);
        assert_eq!(file_open_in_office_item(&mut s), Some(("一太郎で開く".to_string(), false)));

        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_some()), "T11: File menu must open");
        s.click((800.0, 450.0));
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_none()), "T11: outside click must dismiss File menu");
    }
}

/// T12 (R10): Popup contract (2) — Escape dismisses the open File menu without launching any external app.
fn t12_file_menu_escape() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        s.size(1200., 700.);
        set_lang(&mut s, Language::Japanese);
        let jtd = s.screenshot_path("k0293-t12").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);
        assert_eq!(file_open_in_office_item(&mut s), Some(("一太郎で開く".to_string(), false)));

        let _ = crate::shell::external::take_launched();
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_some()), "T12: File menu must open");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_none()), "T12: Escape must dismiss File menu");
        assert!(crate::shell::external::take_launched().is_empty(), "T12: Escape must not launch app");
    }
}

/// T13 (R3, R10): Popup contract (3) — keyboard navigation in the File menu reaches and executes 「一太郎で開く」.
fn t13_file_menu_keyboard() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::start_view();
        s.size(1200., 700.);
        set_lang(&mut s, Language::Japanese);
        let fake_taro = dummy_exe(&mut s, "k0293-t13-taro");
        let _g_taro = SettingGuard::set(ICHITARO_KEY, &fake_taro.to_string_lossy());
        let jtd = s.screenshot_path("k0293-t13").with_extension("jtd");
        std::fs::write(&jtd, jtd_fixture("synthetic.jtd")).unwrap();
        open_disk_jtd(&mut s, &jtd);

        // Compute the 0-based selectable row index of `window.open-in-office` inside the File menu.
        let (label, target_row) = s.with(|e, _| {
            let bar = e.menu_bar_menus().menus;
            let (_, entries) = bar.iter().find(|(id, _)| *id == MenuId::File).expect("File menu");
            let mut row = 0usize;
            for entry in entries {
                match entry {
                    MenuEntry::Item(it) => {
                        if it.id == "window.open-in-office" {
                            return Some((it.label.to_string(), row));
                        }
                        row += 1;
                    }
                    MenuEntry::Submenu(_) => row += 1,
                    MenuEntry::Separator | MenuEntry::Palette(_) | MenuEntry::Tiles(_) => {}
                }
            }
            None
        }).expect("window.open-in-office in File menu");
        assert_eq!(label, "一太郎で開く", "T13: menu label");

        let _ = crate::shell::external::take_launched();
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        for _ in 0..=target_row {
            s.key("down");
        }
        s.key("enter");
        s.settle();
        let launched = crate::shell::external::take_launched();
        assert!(
            launched.iter().any(|c| c.contains(&*fake_taro.to_string_lossy()) && c.contains(&*jtd.to_string_lossy())),
            "T13: keyboard Enter on File > 一太郎で開く must launch Ichitaro, got {launched:?}"
        );
    }
}

/// T14 (R8): All 20 language `shell.tsv` tables define `window.open-in-ichitaro` (non-empty, distinct from Word, exact ja/en).
fn t14_i18n_twenty_languages() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-base/i18n");
    for lang in TWENTY_LANGS {
        let path = base.join(lang).join("shell.tsv");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut word = None;
        let mut ichitaro = None;
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                if k == "window.open-in-word" {
                    word = Some(v.trim().to_string());
                } else if k == "window.open-in-ichitaro" {
                    ichitaro = Some(v.trim().to_string());
                }
            }
        }
        let val = ichitaro.unwrap_or_else(|| panic!("T14: missing `window.open-in-ichitaro` in {lang}/shell.tsv"));
        assert!(!val.is_empty(), "T14: empty `window.open-in-ichitaro` in {lang}/shell.tsv");
        assert_ne!(Some(&val), word.as_ref(), "T14: `{lang}` must not reuse Word label");
        assert!(!val.contains("Word"), "T14: `{lang}` must not mention Word: {val}");
        if lang == "ja" {
            assert_eq!(val, "一太郎で開く", "T14: ja label");
        } else if lang == "en" {
            assert_eq!(val, "Open in Ichitaro", "T14: en label");
        }
    }
}

/// T15 (R2, R9): A self-drawn 20x20 red SVG asset exists for Ichitaro, distinct from `open_in_word.svg`, with no external URLs.
fn t15_ichitaro_svg_asset() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let candidates = [
        root.join("ibis-office-docx/logo/open_in_ichitaro.svg"),
        root.join("ibis-office-shell/logo/open_in_ichitaro.svg"),
        root.join("ibis-office-shell/icons/ibis/open_in_ichitaro.svg"),
    ];
    let svg_path = candidates.iter().find(|p| p.exists()).unwrap_or_else(|| {
        panic!("T15: expected self-drawn `open_in_ichitaro.svg` in one of {candidates:?}");
    });
    let svg = std::fs::read_to_string(svg_path).expect("read ichitaro svg");
    let word_svg = std::fs::read_to_string(root.join("ibis-office-docx/logo/open_in_word.svg")).expect("read word svg");
    assert_ne!(svg, word_svg, "T15: must differ from open_in_word.svg");
    assert!(svg.contains("<svg") && svg.contains("viewBox=\"0 0 20 20\""), "T15: must be 20x20 SVG");
    let stripped = svg.replace("http://www.w3.org/2000/svg", "");
    assert!(!stripped.contains("http://") && !stripped.contains("https://"), "T15: no external URLs");
    assert!(!svg.contains("<image"), "T15: must be self-drawn vector, not raster image");
    // Verify at least one red-dominant hex colour `#RRGGBB` (`R > B + 60 && R > G + 40`).
    let has_red_hex = svg.as_bytes().windows(7).any(|w| {
        if w[0] != b'#' {
            return false;
        }
        let Ok(hex) = std::str::from_utf8(&w[1..7]) else { return false };
        let Ok(v) = u32::from_str_radix(hex, 16) else { return false };
        let (r, g, b) = (((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8);
        r > b.saturating_add(60) && r > g.saturating_add(40)
    });
    assert!(has_red_hex, "T15: expected a vivid red hex colour in {}", svg_path.display());
}

/// T16 (R7): Non-Ichitaro document formats (`.docx`, `.md`, `.oas`) stay "Wordで開く".
fn t16_non_jtd_stay_word() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        set_lang(&mut s, Language::Japanese);
        assert_eq!(file_open_in_office_item(&mut s), Some(("Wordで開く".to_string(), false)), "T16: .docx stays Word");

        let md = s.screenshot_path("k0293-t16").with_extension("md");
        std::fs::write(&md, b"# Heading\n\nParagraph.\n").unwrap();
        let md_clone = md.clone();
        s.update(|e, w, cx| e.open_path(md_clone.clone(), None, w, cx));
        for _ in 0..100 {
            s.wait(50);
            if s.with(|e, _| e.file_name.as_deref().is_some_and(|n| n.ends_with(".md"))) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(file_open_in_office_item(&mut s).map(|(l, _)| l), Some("Wordで開く".to_string()), "T16: .md stays Word");

        let oas = s.screenshot_path("k0293-t16").with_extension("oas");
        let oas_bytes = ibis_formats::oasys::sample::online(20, &[(vec![[0x46, 0x7c]], true)]);
        std::fs::write(&oas, oas_bytes).unwrap();
        let oas_clone = oas.clone();
        s.update(|e, w, cx| e.open_path(oas_clone.clone(), None, w, cx));
        for _ in 0..200 {
            s.wait(50);
            if s.with(|e, _| e.is_foreign_read_only() && !e.is_jtd()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(file_open_in_office_item(&mut s).map(|(l, _)| l), Some("Wordで開く".to_string()), "T16: OASYS stays Word");
    }
}

/// T17 (R7): Other screens (XLSX, PPTX) keep "Excelで開く" and "PowerPointで開く".
fn t17_other_screens_unchanged() {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut sx = Scenario::open("test/editing/xlsx-sales.xlsx");
        set_lang(&mut sx, Language::Japanese);
        assert_eq!(file_open_in_office_item(&mut sx), Some(("Excelで開く".to_string(), false)), "T17: XLSX stays Excel");
        drop(sx);

        let mut sp = Scenario::open("test/editing/pptx-plan.pptx");
        set_lang(&mut sp, Language::Japanese);
        assert_eq!(file_open_in_office_item(&mut sp), Some(("PowerPointで開く".to_string(), false)), "T17: PPTX stays PowerPoint");
    }
}
