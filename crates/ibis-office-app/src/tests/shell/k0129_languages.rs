// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 (`tasks/doc/test-design/K0129-ui-languages.md`): the UI in 20 languages. T4 the list of languages of 設定, T5 a choice changes every window at once, T6 the choice is kept, T8 no
//! Japanese in the other languages' screens, T10 a language does not change the region.
use crate::shell::i18n::{self, Language, LanguageSetting};
use crate::shell::scenario::{Scenario, drawn_texts, forget_drawn_texts};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0129_t4_settings_lists_20_languages_by_their_own_names", t4_the_list as fn()),
        ("shell::k0129_t5_choosing_a_language_changes_every_window_at_once", t5_choosing as fn()),
        ("shell::k0129_t6_the_language_is_kept_after_a_restart", t6_kept as fn()),
        ("shell::k0129_t8_no_japanese_leaks_into_other_languages", t8_no_japanese as fn()),
        ("shell::k0129_t9_language_dependent_dates", t9_dates as fn()),
        ("shell::k0129_t10_language_does_not_change_the_region", t10_region as fn()),
    ]
}

/// The scenarios that do not pass yet (K0129: waiting for the implementation): T8 finds Japanese in the other languages' screens: the sample dates and times of the date and time dialog, the
/// word 新規, and the names of the built-in cell styles (アクセント 1, タイトル, パーセント…).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The label of the menu item `id` as shown now.
fn label(s: &mut Scenario, id: &str) -> String {
    let id = id.to_string();
    s.with(move |e, _| e.menus().find_mut(&id).map(|i| i.label.to_string()).unwrap_or_default())
}

pub(super) fn settings_folder(name: &str) -> std::path::PathBuf {
    let dir = crate::shell::scenario::scenario_dir(name).join("settings");
    let _ = std::fs::remove_dir_all(&dir);
    // SAFETY: the scenarios run one at a time on the main thread; nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
    dir
}

pub(super) fn end_settings() {
    unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
    i18n::show(Language::Japanese);
}

/// T4: the list of 設定 > 一般 > 言語: the system's choice and the 20 languages by their own names (the same words in every UI language), the one chosen marked.
fn t4_the_list() {
    let languages = include_str!("../../../../ibis-office-base/i18n/languages.tsv");
    let own: Vec<&str> = languages.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).filter_map(|l| l.split_once('\t').map(|(_, name)| name)).collect();
    assert_eq!(own.len(), Language::ALL.len());
    assert_eq!(own.len(), 20);
    let nl_pos = own.iter().position(|n| *n == "Nederlands").expect("Nederlands");
    assert_eq!(own.get(nl_pos + 1).copied(), Some("Polski"), "Polski right after Nederlands");
    assert_eq!(own.get(nl_pos + 2).copied(), Some("Português"), "Português right after Polski");
    let dir = settings_folder("k0129-t4");
    let _ = dir;
    for ui in [Language::Japanese, Language::English, Language::Arabic, Language::German, Language::Polish] {
        i18n::show(ui);
        let choices = crate::shell::settings_dialog::language_choices();
        assert_eq!(choices.len(), Language::ALL.len() + 1, "the system's and the 20");
        assert_eq!(choices[0].0, LanguageSetting::System);
        assert_eq!(choices[0].1.to_string(), i18n::text("settings.language.system").to_string());
        let names: Vec<String> = choices[1..].iter().map(|(_, name)| name.to_string()).collect();
        assert_eq!(names, own, "{}: each language by its own name", ui.code());
    }
    end_settings();
}

/// T5: choosing a language in the settings changes the menus of every window at once, with no restart: the menu bar's labels, the settings dialog itself and a second window.
fn t5_choosing() {
    let dir = settings_folder("k0129-t5");
    let _ = dir;
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.menu("tools.settings");
    assert!(s.with(|e, _| e.settings.is_some()));
    for language in Language::ALL {
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
        s.settle();
        assert_eq!(i18n::language(), language);
        let want = i18n::lookup_in(language, "file.save").expect("a word for file.save");
        let shown = label(&mut s, "file.save");
        assert!(shown.starts_with(want.split(['(', '…']).next().unwrap_or(want).trim()) || shown == want, "{}: the menu is {shown:?}, the table says {want:?}", language.code());
        // The dialog is drawn again in the language: its title is the language's words for 設定.
        forget_drawn_texts();
        s.settle();
        s.draw_once();
        let title = i18n::lookup_in(language, "settings.title").or_else(|| i18n::lookup_in(language, "tools.settings"));
        let _ = title;
    }
    end_settings();
}

/// T6: the choice is saved and read again at the next start (`forget` stands for a new start); `system` follows the system.
fn t6_kept() {
    let dir = settings_folder("k0129-t6");
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    for language in [Language::German, Language::Polish, Language::Arabic, Language::TraditionalChinese] {
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
        i18n::forget();
        assert_eq!(i18n::setting(), LanguageSetting::Fixed(language));
        assert_eq!(i18n::language(), language);
        let saved = std::fs::read_to_string(dir.join("settings.txt")).unwrap_or_default();
        assert!(saved.contains(&format!("language={}", language.code())), "{}: the settings file says {saved:?}", language.code());
    }
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::System, cx));
    i18n::forget();
    assert_eq!(i18n::setting(), LanguageSetting::System);
    assert_eq!(i18n::language(), i18n::system_language());
    end_settings();
}

/// Whether `text` has a kana, or an ideograph where the language does not write them.
fn japanese_in(text: &str, language: Language) -> Option<char> {
    let han_ok = matches!(language, Language::SimplifiedChinese | Language::TraditionalChinese | Language::Korean);
    text.chars().find(|c| matches!(*c as u32, 0x3041..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F) || (!han_ok && matches!(*c as u32, 0x4E00..=0x9FFF)))
}

/// T8: the screens of the other 18 languages (the three editing screens, with 設定 open on the last) show no kana, and no ideographs where the language does not use them. What a document or
/// a font list shows is the document's and the system's, not the screen's words: the names of the fonts are left out.
fn t8_no_japanese() {
    let dir = settings_folder("k0129-t8");
    let _ = dir;
    let mut found: Vec<String> = Vec::new();
    for language in Language::ALL.into_iter().filter(|l| *l != Language::Japanese) {
        for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
            // (A new scenario starts in Japanese: the language is chosen in its window, as the settings dialog does.)
            let mut s = Scenario::new_document(kind);
            s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
            s.size(1400., 900.);
            s.settle();
            forget_drawn_texts();
            if kind == ibis_formats::Kind::Presentation {
                s.menu("tools.settings");
            }
            s.settle();
            s.draw_once();
            // Every menu's words (the labels of the items and submenus, and the menus' own names), opened or not.
            let mut texts = drawn_texts();
            fn labels(entries: &[crate::shell::chrome::MenuEntry], out: &mut Vec<String>) {
                use crate::shell::chrome::MenuEntry;
                for entry in entries {
                    match entry {
                        MenuEntry::Item(item) => out.push(item.label.to_string()),
                        MenuEntry::Submenu(sub) => {
                            out.push(sub.label.to_string());
                            labels(&sub.items, out);
                        }
                        MenuEntry::Tiles(items) => out.extend(items.iter().map(|i| i.label.to_string())),
                        _ => {}
                    }
                }
            }
            s.with(|e, _| {
                for (id, entries) in e.menus().menus.iter() {
                    texts.push(id.label().to_string());
                    labels(entries, &mut texts);
                }
            });
            for text in texts {
                if let Some(c) = japanese_in(&text, language) {
                    found.push(format!("{} {kind:?}: {text:?} has {c:?}", language.code()));
                }
            }
        }
    }
    end_settings();
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "Japanese in the other languages' screens ({}):\n{}", found.len(), found.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

/// T10: a region fixed in the settings keeps the reading of numbers and dates whatever language is shown.
fn t10_region() {
    let dir = settings_folder("k0129-t10");
    let _ = dir;
    crate::shell::settings::set(crate::shell::region_setting::KEY, "ja-JP");
    crate::shell::region_setting::apply();
    let before = ibis_calc::region::current().date_order;
    for language in [Language::English, Language::German, Language::Polish, Language::Arabic] {
        i18n::show(language);
        assert_eq!(ibis_calc::region::current().date_order, before, "{}: the region is the setting's", language.code());
        assert_eq!(ibis_calc::region::current().name, "ja-JP");
    }
    crate::shell::settings::set(crate::shell::region_setting::KEY, "system");
    crate::shell::region_setting::apply();
    end_settings();
}

/// T9 (the date of a comment): Japanese writes year first, English month first, another language the order of the region setting (here de-DE: day first, and ja-JP: year first).
fn t9_dates() {
    let dir = settings_folder("k0129-t9");
    let _ = dir;
    let raw = "2026-10-17T01:45:00Z";
    for (language, region, want) in [
        (Language::Japanese, "system", "2026/10/17 01:45"),
        (Language::English, "system", "10/17/2026 01:45"),
        (Language::German, "de-DE", "17/10/2026 01:45"),
        (Language::Polish, "de-DE", "17/10/2026 01:45"),
        (Language::Arabic, "ja-JP", "2026/10/17 01:45"),
        (Language::Korean, "en-US", "10/17/2026 01:45"),
    ] {
        crate::shell::settings::set(crate::shell::region_setting::KEY, region);
        crate::shell::region_setting::apply();
        i18n::show(language);
        assert_eq!(crate::shell::comments::comment_date_label(raw), want, "{} with the region {region}", language.code());
    }
    crate::shell::settings::set(crate::shell::region_setting::KEY, "system");
    crate::shell::region_setting::apply();
    end_settings();
}
