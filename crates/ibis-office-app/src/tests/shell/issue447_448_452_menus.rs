// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Scenario tests for GitHub issues #447 (localized menu access keys), #448 (menu width measurement & no false ellipsis),
//! and #452 (insert shape/chart tile caption layout), covering T08–T12 and T14–T23 of
//! `tasks/doc/test-design/issue-447-448-452-menu-insert-access-keys.md`.
use std::collections::{HashMap, HashSet};

use gpui_kit::{IntoElement as _, WindowAppearance};
use ibis_formats::Kind;

use crate::shell::access_key;
use crate::shell::chrome::{MenuEntry, MenuId, MenuItem};
use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::menu_bar::BarMenu;
use crate::shell::menu_tiles;
use crate::shell::scenario::{Scenario, button_probe as buttons};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue447_alt_translated_bar_and_item_keys_work", t08_alt_translated_bar_and_item_keys),
        ("shell::issue447_non_latin_and_rtl_access_keys_preserved", t09_non_latin_and_rtl_preserved),
        ("shell::issue447_access_keys_off_on_mac_all_scripts", t10_access_keys_off_on_mac),
        ("shell::issue447_all_five_screens_alt_bar_keys", t11_all_five_screens_alt_bar_keys),
        ("shell::issue448_known_pl_fr_ru_menus_and_submenus_not_cut", t12_known_pl_fr_ru_menus_not_cut),
        ("shell::issue448_narrow_window_and_themes_menu_fit", t14_narrow_window_and_themes),
        ("shell::issue448_menus_are_measured_in_the_font_they_are_drawn_in", menus_are_measured_in_the_font_they_are_drawn_in),
        ("shell::issue452_docx_insert_shapes_and_charts_tiles_fit", t15_docx_tiles_fit),
        ("shell::issue452_xlsx_insert_shapes_and_charts_tiles_fit", t16_xlsx_tiles_fit),
        ("shell::issue452_pptx_insert_shapes_and_charts_tiles_fit", t17_pptx_tiles_fit),
        ("shell::issue452_all_20_languages_tile_captions_no_clip", t18_all_20_languages_tiles_no_clip),
        ("shell::issue447_448_452_popup_outside_click_closes", t19_popup_outside_click_closes),
        ("shell::issue452_tile_keyboard_navigation_and_esc", t20_tile_keyboard_nav_and_esc),
        ("shell::issue447_448_452_cancel_leaves_document_and_settings_unchanged", t21_cancel_leaves_state_unchanged),
        ("shell::issue447_448_452_edge_cases_single_item_rtl_long_word", t22_edge_cases),
        ("shell::issue447_448_452_live_language_switch_updates_menus", t23_live_language_switch),
        ("shell::issue452_dark_line_tiles_stand_out", dark_line_tiles_stand_out),
        ("shell::issue452_wheel_takes_the_old_tile_tooltip_away", wheel_takes_the_old_tile_tooltip_away),
        ("shell::issue452_every_shape_tile_shows_the_whole_shape", every_shape_tile_shows_the_whole_shape),
        ("shell::issue447_448_452_menus_and_tiles_at_100_and_150_percent", t25_menus_and_tiles_at_100_and_150_percent),
    ]
}

/// The app's own choice of typeface for its chrome (Android and iOS make one; here a wider one, the theme's fixed-width family): the menus are as wide as the labels drawn in it, and cut none.
fn menus_are_measured_in_the_font_they_are_drawn_in() {
    use super::k0129_overflow::{candidates, language_labels};
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1280., 800.);
    let before = s.with_app(|app| {
        let theme = gpui_kit::component::Theme::global_mut(app);
        let wide = theme.mono_font_family.clone();
        std::mem::replace(&mut theme.font_family, wide)
    });
    let mut cut = Vec::new();
    for lang in [Language::English, Language::Russian, Language::TraditionalChinese] {
        set_lang(&mut s, lang);
        let (words, labels) = (candidates(lang), language_labels(lang));
        let count = s.with(|e, _| e.menu_bar_all().statics.menus.len());
        for ix in 0..count {
            s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
            for f in s.ui_text_findings_in(&words, false) {
                // (The popups only: the base screen's own lists keep their fixed width.)
                if (f.kind == "ellipsis" && f.at.1 > 60. && is_false_ellipsis(&f.text, &labels)) || f.kind == "cut" {
                    cut.push(format!("{} menu {ix}: {} {:?} at {:?}", lang.code(), f.kind, f.text, f.at));
                }
            }
            s.update(|e, _, cx| e.close_menu(cx));
        }
    }
    s.with_app(move |app| gpui_kit::component::Theme::global_mut(app).font_family = before);
    assert!(cut.is_empty(), "{}", cut.join("\n"));
}

fn set_lang(s: &mut Scenario, lang: Language) {
    s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
    s.settle();
}

fn set_appearance(s: &mut Scenario, appearance: WindowAppearance) {
    s.with_app(move |app| crate::shell::palette::follow(appearance, None, app));
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn open_menu_id(s: &mut Scenario) -> Option<MenuId> {
    s.with(|e, _| {
        let ix = e.open_menu.as_ref()?.index();
        match e.bar_items().get(ix)?.0 {
            BarMenu::Static(id) => Some(id),
            BarMenu::Context(_) => None,
        }
    })
}

fn candidates_for(language: Language) -> String {
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut out = String::new();
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                out.push_str(&std::fs::read_to_string(f.path()).unwrap_or_default());
            }
        }
    }
    out
}

fn labels_for(language: Language) -> HashSet<String> {
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut set = HashSet::new();
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                for line in std::fs::read_to_string(f.path()).unwrap_or_default().lines() {
                    if let Some((_, v)) = line.split_once('\t') {
                        set.insert(access_key::plain(v));
                    }
                }
            }
        }
    }
    set
}

pub(super) fn is_false_ellipsis(shown: &str, labels: &HashSet<String>) -> bool {
    let Some(stem) = shown.strip_suffix('…') else { return false };
    if stem.chars().count() < 4 || labels.contains(shown) {
        return false;
    }
    let stem_trim = stem.trim_end();
    // (The end of a label is whole too: where another font draws its first characters, the rest is a run of its own, 檢查 | 協助工具….)
    if labels.iter().any(|l| l.starts_with(shown) || l.ends_with(shown)) {
        return false;
    }
    labels.iter().any(|full| full.starts_with(stem_trim) && full.len() > stem_trim.len() + 2 && !full.starts_with(&format!("{stem_trim}…")))
}

fn path_to_sub(entries: &[MenuEntry], id: &str) -> Option<Vec<usize>> {
    let focusable = |e: &MenuEntry| match e {
        MenuEntry::Item(item) => item.enabled(),
        MenuEntry::Submenu(_) => true,
        _ => false,
    };
    for (i, entry) in entries.iter().enumerate() {
        if let MenuEntry::Submenu(sub) = entry {
            let downs = entries[..=i].iter().filter(|e| focusable(e)).count();
            if sub.id == id {
                return Some(vec![downs]);
            }
            if let Some(mut rest) = path_to_sub(&sub.items, id) {
                rest.insert(0, downs);
                return Some(rest);
            }
        }
    }
    None
}

fn find_sub_entries<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a [MenuEntry]> {
    entries.iter().find_map(|e| match e {
        MenuEntry::Submenu(sub) if sub.id == id => Some(sub.items.as_slice()),
        MenuEntry::Submenu(sub) => find_sub_entries(&sub.items, id),
        _ => None,
    })
}

fn open_submenu(s: &mut Scenario, menu: MenuId, sub_id: &str) {
    let (index, path) = s.with(|e, _| {
        let menus = e.menu_bar_menus();
        let index = menus.menus.iter().position(|(m, _)| *m == menu).unwrap_or_else(|| panic!("menu {menu:?} missing"));
        let path = path_to_sub(&menus.menus[index].1, sub_id).unwrap_or_else(|| panic!("submenu {sub_id} missing in {menu:?}"));
        (index, path)
    });
    s.hover((0., 0.));
    s.update(move |e, w, cx| e.open_menu_at(index, w, cx));
    for downs in path {
        for _ in 0..downs {
            s.key("down");
        }
        s.key("right");
    }
    s.settle();
}

/// T08 (#447 R01/R04): Latin-script languages (`pl`, `de`, `fr`, `es`) have no `(X)` suffix on menu bar tabs,
/// `Alt+<localized letter>` opens the translated menu, pressing an item key executes it, and `Esc` closes.
fn t08_alt_translated_bar_and_item_keys() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1600., 900.);
    for lang in [Language::Polish, Language::German, Language::French, Language::Spanish] {
        set_lang(&mut s, lang);
        // Every visible bar menu has no (X) suffix
        for menu in [MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::Design, MenuId::Layout, MenuId::Review, MenuId::View, MenuId::Window, MenuId::Help] {
            let disp = BarMenu::Static(menu).display();
            let plain = menu.label();
            assert_eq!(disp.text, plain.as_ref(), "{} {}: unexpected (X) suffix in {:?}", lang.code(), menu.key(), disp.text);
        }
        // Alt+<File>, Alt+<Insert>, Alt+<Edit> open the exact target menu
        for target in [MenuId::File, MenuId::Insert, MenuId::Design, MenuId::Edit] {
            let letter = target.access_letter().expect("bar access letter");
            s.key(&format!("alt-{letter}"));
            assert_eq!(open_menu_id(&mut s), Some(target), "{} Alt+{letter} should open {:?}", lang.code(), target);
            s.key("escape");
            assert_eq!(open_menu_id(&mut s), None, "{} Esc should close {:?}", lang.code(), target);
        }
        // Open Edit via localized Alt+<Edit> and run Select All via localized access.edit.select-all
        let edit_letter = MenuId::Edit.access_letter().unwrap();
        let select_all_letter = access_key::explicit_letter("edit.select-all").expect("access.edit.select-all");
        s.key(&format!("alt-{edit_letter}"));
        assert_eq!(open_menu_id(&mut s), Some(MenuId::Edit));
        s.key(&select_all_letter.to_string());
        assert_eq!(open_menu_id(&mut s), None, "{} pressing {select_all_letter:?} in Edit should execute Select All and close menu", lang.code());
    }
    set_lang(&mut s, Language::Japanese);
}

/// T09 (#447 R02/R04): Non-Latin (`ja`, `ru`) and RTL (`ar`, `he`) languages keep `(X)` suffix + `Alt+X`,
/// and RTL underline byte ranges remain valid UTF-8 boundaries on the underlined ASCII letter.
fn t09_non_latin_and_rtl_preserved() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1600., 900.);
    for lang in [Language::Japanese, Language::Russian, Language::Arabic, Language::Hebrew] {
        set_lang(&mut s, lang);
        let disp = BarMenu::Static(MenuId::File).display();
        assert_eq!(disp.key, Some('f'), "{}: File should keep Alt+F", lang.code());
        assert!(disp.text.ends_with("(F)"), "{}: expected (F) suffix, got {:?}", lang.code(), disp.text);
        let range = disp.underline.clone().expect("underline");
        assert_eq!(disp.text.get(range), Some("F"), "{}: underline range invalid on {:?}", lang.code(), disp.text);

        s.key("alt-f");
        assert_eq!(open_menu_id(&mut s), Some(MenuId::File), "{}: Alt+F opens File", lang.code());
        s.key("escape");
        assert_eq!(open_menu_id(&mut s), None);

        s.key("alt-e");
        assert_eq!(open_menu_id(&mut s), Some(MenuId::Edit), "{}: Alt+E opens Edit", lang.code());
        s.key("a");
        assert_eq!(open_menu_id(&mut s), None, "{}: A runs Select All in Edit", lang.code());
    }
    set_lang(&mut s, Language::Japanese);
}

/// T10 (#447 R04): With access keys off (macOS / Web), no underline or `(X)` is added and `Alt+<letter>` does not open menus.
fn t10_access_keys_off_on_mac() {
    let _off = access_key::override_supported(false);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1600., 900.);
    for lang in [Language::Polish, Language::Japanese, Language::English] {
        set_lang(&mut s, lang);
        for menu in [MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::View] {
            let disp = BarMenu::Static(menu).display();
            assert_eq!(disp.key, None);
            assert_eq!(disp.underline, None);
            assert_eq!(disp.text, menu.label().as_ref());
        }
        let f_letter = MenuId::File.access_letter().unwrap();
        s.key(&format!("alt-{f_letter}"));
        assert_eq!(open_menu_id(&mut s), None, "{}: Alt+{f_letter} must not open menu when supported() is false", lang.code());
    }
    set_lang(&mut s, Language::Japanese);
}

/// T11 (#447 R01/R03/R04): Screen-specific bar menus across all 5 screens (DOCX, XLSX, PPTX, PDF, VSDX)
/// open via `Alt+<localized letter>` in `pl` and `de`.
fn t11_all_five_screens_alt_bar_keys() {
    let _on = access_key::override_supported(true);
    let cases: [(&str, Option<&str>, &[MenuId]); 5] = [
        ("docx", Some("test/editing/docx-report.docx"), &[MenuId::File, MenuId::Design, MenuId::Layout, MenuId::References, MenuId::Mailings]),
        ("xlsx", Some("test/editing/xlsx-compatibility-v1.xlsx"), &[MenuId::File, MenuId::PageLayout, MenuId::Formulas, MenuId::Data]),
        ("pptx", Some("test/benchmark/earnings-presentation.pptx"), &[MenuId::File, MenuId::Transitions, MenuId::Animations, MenuId::SlideShow]),
        ("pdf", Some("test/editing/pdf-redaction/jp-horizontal.pdf"), &[MenuId::File, MenuId::Tools, MenuId::View]),
        ("vsdx", None, &[MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::Window, MenuId::Help]),
    ];
    for (name, file, menus) in cases {
        let mut s = match file {
            Some(path) => Scenario::open(path),
            None => {
                let mut s = Scenario::new_document(Kind::Document);
                s.update(|e, w, cx| e.new_file(Kind::Diagram, w, cx));
                s.settle();
                s
            }
        };
        s.size(1600., 900.);
        for lang in [Language::Polish, Language::German] {
            set_lang(&mut s, lang);
            for &menu in menus {
                let letter = menu.access_letter().unwrap_or_else(|| panic!("{name} {}: {menu:?} has no letter", lang.code()));
                s.key(&format!("alt-{letter}"));
                assert_eq!(open_menu_id(&mut s), Some(menu), "{name} {}: Alt+{letter} should open {menu:?}", lang.code());
                s.key("escape");
                assert_eq!(open_menu_id(&mut s), None);
            }
        }
        set_lang(&mut s, Language::Japanese);
    }
}

/// T12 (#448 R07/R08/R09): Known Polish/French/Russian menu labels and submenus (including `pl`
/// `Projektowanie > Odstępy między akapitami > Bez odstępów między akapitami`) are rendered without false `…`.
fn t12_known_pl_fr_ru_menus_not_cut() {
    let checks: [(Language, Kind, MenuId, Option<&str>); 11] = [
        (Language::Polish, Kind::Document, MenuId::Design, None),
        (Language::Polish, Kind::Document, MenuId::Design, Some("docx.design.paragraph-spacing")),
        (Language::French, Kind::Document, MenuId::Insert, None),
        (Language::French, Kind::Workbook, MenuId::Insert, None),
        (Language::Russian, Kind::Document, MenuId::Layout, None),
        (Language::Russian, Kind::Document, MenuId::Review, None),
        (Language::Russian, Kind::Workbook, MenuId::Review, None),
        (Language::Russian, Kind::Presentation, MenuId::File, None),
        (Language::Russian, Kind::Presentation, MenuId::Insert, None),
        (Language::Russian, Kind::Presentation, MenuId::Animations, None),
        (Language::Russian, Kind::Presentation, MenuId::SlideShow, None),
    ];
    for (lang, kind, menu, sub) in checks {
        let mut s = Scenario::new_document(kind);
        s.size(1280., 800.);
        set_lang(&mut s, lang);
        let words = candidates_for(lang);
        let labels = labels_for(lang);
        if let Some(sub_id) = sub {
            open_submenu(&mut s, menu, sub_id);
        } else {
            let ix = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == menu).unwrap());
            s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
            s.settle();
        }
        let findings = s.ui_text_findings_in(&words, false);
        let mut bad = Vec::new();
        for f in findings {
            match f.kind {
                "cut" | "overlap" => bad.push(format!("{} {}: {:?}", f.kind, f.px, f.text)),
                "ellipsis" if is_false_ellipsis(&f.text, &labels) => bad.push(format!("false-ellipsis: {:?}", f.text)),
                _ => {}
            }
        }
        s.key("escape");
        s.update(|e, _, cx| e.close_menu(cx));
        assert!(bad.is_empty(), "T12 {} {kind:?} {menu:?} sub={sub:?} had findings:\n{}", lang.code(), bad.join("\n"));
        set_lang(&mut s, Language::Japanese);
    }
}

/// T14 (#448 R09/R10): Narrow window (640 x 600) and light/dark theme switching keep long menus (`ru`, `de`, `pl`)
/// inside the viewport with zero cut or overlap between item labels and right-side shortcuts/chevrons.
fn t14_narrow_window_and_themes() {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(640., 600.);
    for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
        set_appearance(&mut s, appearance);
        for lang in [Language::Russian, Language::German, Language::Polish] {
            set_lang(&mut s, lang);
            let words = candidates_for(lang);
            for menu in [MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::Design] {
                let ix = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == menu).unwrap());
                s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                s.settle();
                let findings = s.ui_text_findings_in(&words, false);
                let bad: Vec<String> = findings
                    .into_iter()
                    .filter(|f| matches!(f.kind, "cut" | "overlap"))
                    .map(|f| format!("{} ({:.1}px): {:?}", f.kind, f.px, f.text))
                    .collect();
                // (#459: a long menu reaches the window's bottom over the status bar. Under a margin there the status bar's words showed half under the menu: an `overlap` here.
                // The menu covers them whole, `popup_margins`.)
                s.update(|e, _, cx| e.close_menu(cx));
                assert!(bad.is_empty(), "T14 {appearance:?} {} {menu:?} at 640x600 had cut/overlap:\n{}", lang.code(), bad.join("\n"));
            }
        }
    }
    set_appearance(&mut s, WindowAppearance::Light);
    set_lang(&mut s, Language::Japanese);
}

/// Verify tile submenu captions on `s` (`Insert > Shapes` and `Insert > Chart`) in `lang`:
/// 1) 0 `cut`, 0 `overlap`, 0 `hidden` inside visible tile bounds, 0 bottom descender clip inside non-scroll-edge tiles;
/// 2) Distinct captions never collapse to identical truncated strings;
/// 3) Known German/Polish words are not split mid-word.
fn check_tiles_in_language(s: &mut Scenario, screen: &str, lang: Language, sub_id: &str, words: &str) {
    let _probe = buttons::Probe::new();
    // 1. Inspect full grid layout (every tile, including below-fold rows) with real Window text system
    let inspected = s.update(|e, w, _| {
        let menus = e.menu_bar_menus();
        let ins_ix = menus.menus.iter().position(|(m, _)| *m == MenuId::Insert).expect("Insert menu");
        let sub_items = find_sub_entries(&menus.menus[ins_ix].1, sub_id).unwrap_or_else(|| panic!("{screen}: no {sub_id}"));
        let max_w = (f32::from(w.viewport_size().width) - 24.0).clamp(1.0, 600.0);
        menu_tiles::inspect_tile_rows(sub_items, w, max_w)
    });
    assert!(!inspected.is_empty(), "{screen} {} {sub_id}: expected tile items", lang.code());

    // Check R12: distinct full labels must never collapse to identical rendered text
    let mut rendered_to_full: HashMap<String, String> = HashMap::new();
    for (id, full, lines, _tw, row_lines) in &inspected {
        assert!(!lines.is_empty() && lines.len() <= *row_lines, "{screen} {} {sub_id} {id}: invalid line count {:?} vs {row_lines}", lang.code(), lines);
        let rendered = lines.join(" ");
        if let Some(prev) = rendered_to_full.get(&rendered) {
            assert_eq!(prev, full, "{screen} {} {sub_id}: two distinct captions {prev:?} and {full:?} collapsed to identical {rendered:?}", lang.code());
        } else {
            rendered_to_full.insert(rendered, full.clone());
        }
        // Check R13: known German & Polish words never split mid-word
        let check_words: &[&str] = match lang {
            Language::German => &["Geschwungener", "Abgerundetes", "Rechtwinkliges", "Gleichschenkliges", "Sprechblase:", "Pfeilverbinder", "Drahtgitteroberfläche"],
            Language::Polish => &["zakrzywiony", "zaokrąglony", "prostokątny", "równoramienny"],
            _ => &[],
        };
        for word in check_words {
            if full.contains(word) {
                assert!(
                    lines.iter().any(|ln| ln.contains(word)),
                    "{screen} {} {sub_id} {id}: word {word:?} split mid-word in {lines:?} (full: {full:?})",
                    lang.code()
                );
            }
        }
    }

    // 2. Open the real submenu in GPUI and run `ui_text_probe`
    open_submenu(s, MenuId::Insert, sub_id);
    let scroll_track = buttons::bounds("submenu-scroll-track");
    let (vis_top, vis_bottom) = match scroll_track {
        Some(t) => (f32::from(t.top()) - 2.0, f32::from(t.bottom()) - 2.0),
        None => (0.0, 800.0),
    };
    // The picture (4:3) and the tile's padding above it (`menu_tiles.rs`): what is drawn in it, a chart's axis labels, is not the caption.
    let picture_bottom = 4.0 + if sub_id == "insert.shape" { 43.5_f32 } else { 87.0_f32 };
    let visible_tiles: Vec<(String, gpui_kit::Bounds<gpui_kit::Pixels>)> = buttons::all()
        .into_iter()
        .filter(|id| id.starts_with("menu-item-"))
        .filter_map(|id| buttons::bounds(&id).map(|b| (id, b)))
        .filter(|(_, b)| f32::from(b.top()) >= vis_top && f32::from(b.bottom()) <= vis_bottom)
        .collect();
    assert!(!visible_tiles.is_empty(), "{screen} {} {sub_id}: probed visible tiles empty", lang.code());
    let findings = s.ui_text_findings_in(words, false);
    let mut bad = Vec::new();
    for f in findings {
        // Only inspect runs inside the caption region (below the 4:3 thumbnail picture) of tiles wholly inside the scroll viewport
        let in_caption = visible_tiles.iter().find(|(_, b)| {
            f.at.0 >= f32::from(b.left()) - 2.0
                && f.at.0 <= f32::from(b.right()) + 2.0
                && f.at.1 >= f32::from(b.top()) + picture_bottom
                && f.at.1 <= f32::from(b.bottom()) + 2.0
        });
        match f.kind {
            "cut" | "overlap" => bad.push(format!("{} ({:.1}px): {:?}", f.kind, f.px, f.text)),
            "hidden" if in_caption.is_some() => bad.push(format!("hidden-in-tile-caption: {:?}", f.text)),
            "scrolled" if in_caption.is_some() => bad.push(format!("bottom-clipped-in-tile-caption ({:.1}px): {:?}", f.px, f.text)),
            _ => {}
        }
    }
    s.key("escape");
    s.key("escape");
    s.update(|e, _, cx| e.close_menu(cx));
    assert!(bad.is_empty(), "{screen} {} {sub_id}: tile probe failures:\n{}", lang.code(), bad.join("\n"));
}

/// T15 (#452 R11–R14): DOCX `Insert > Shapes` & `Insert > Chart` across `pl`, `de`, `fr`, `ru`, `ja`, `en`.
fn t15_docx_tiles_fit() {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1280., 800.);
    for lang in [Language::Polish, Language::German, Language::French, Language::Russian, Language::Japanese, Language::English] {
        set_lang(&mut s, lang);
        let words = candidates_for(lang);
        check_tiles_in_language(&mut s, "docx", lang, "insert.shape", &words);
        check_tiles_in_language(&mut s, "docx", lang, "insert.chart", &words);
    }
    set_lang(&mut s, Language::Japanese);
}

/// T16 (#452 R11–R14): XLSX `Insert > Shapes` & `Insert > Chart` (incl. `chart_ex`) across `pl`, `de`, `ru`, `ja`, `ar`.
fn t16_xlsx_tiles_fit() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1280., 800.);
    for lang in [Language::Polish, Language::German, Language::Russian, Language::Japanese, Language::Arabic] {
        set_lang(&mut s, lang);
        let words = candidates_for(lang);
        check_tiles_in_language(&mut s, "xlsx", lang, "insert.shape", &words);
        check_tiles_in_language(&mut s, "xlsx", lang, "insert.chart", &words);
    }
    set_lang(&mut s, Language::Japanese);
}

/// T17 (#452 R11–R14): PPTX `Insert > Shapes` & `Insert > Chart` (incl. `chart_ex`) across `pl`, `de`, `ru`, `ja`, `ar`.
fn t17_pptx_tiles_fit() {
    let mut s = Scenario::new_document(Kind::Presentation);
    s.size(1280., 800.);
    for lang in [Language::Polish, Language::German, Language::Russian, Language::Japanese, Language::Arabic] {
        set_lang(&mut s, lang);
        let words = candidates_for(lang);
        check_tiles_in_language(&mut s, "pptx", lang, "insert.shape", &words);
        check_tiles_in_language(&mut s, "pptx", lang, "insert.chart", &words);
    }
    set_lang(&mut s, Language::Japanese);
}

/// T18 (#452 R11/R12/R14): All 20 languages `Insert > Shapes` & `Insert > Chart` tile caption probe (0 hidden, 0 cut, 0 bottom clip).
fn t18_all_20_languages_tiles_no_clip() {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1280., 800.);
    for lang in Language::ALL {
        set_lang(&mut s, lang);
        let words = candidates_for(lang);
        check_tiles_in_language(&mut s, "docx-20", lang, "insert.shape", &words);
        check_tiles_in_language(&mut s, "docx-20", lang, "insert.chart", &words);
    }
    set_lang(&mut s, Language::Japanese);
}

/// T19 (#447/#448/#452 R15/R16): Outside click closes normal menu, submenu, shapes tiles, and charts tiles.
fn t19_popup_outside_click_closes() {
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1280., 800.);
    set_lang(&mut s, Language::Polish);

    // 1. Normal menu closed by clicking body
    let ix = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::File).unwrap());
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "File menu open");
    s.click((1000., 500.));
    assert!(s.with(|e, _| e.open_menu.is_none()), "body click closes File menu");

    // 2. Submenu closed by clicking toolbar empty area
    open_submenu(&mut s, MenuId::Design, "docx.design.paragraph-spacing");
    assert!(s.with(|e, _| e.open_menu.is_some()));
    s.click((1150., 88.));
    assert!(s.with(|e, _| e.open_menu.is_none()), "toolbar click closes submenu");

    // 3. Shapes tile submenu closed by clicking body
    open_submenu(&mut s, MenuId::Insert, "insert.shape");
    assert!(s.with(|e, _| e.open_menu.is_some()));
    s.click((1150., 650.));
    assert!(s.with(|e, _| e.open_menu.is_none()), "body click closes Shapes tiles");

    // 4. Charts tile submenu closed by clicking titlebar empty area
    open_submenu(&mut s, MenuId::Insert, "insert.chart");
    assert!(s.with(|e, _| e.open_menu.is_some()));
    s.click((900., 16.));
    assert!(s.with(|e, _| e.open_menu.is_none()), "titlebar click closes Charts tiles");
    set_lang(&mut s, Language::Japanese);
}

/// T20 (#452 R15/R16): Keyboard navigation (`↑`/`↓`/`←`/`→`/`Enter`/`Esc`) works in normal menus and tile submenus,
/// left arrow in column 0 closes only the submenu, and `Enter` on a tile inserts the item.
fn t20_tile_keyboard_nav_and_esc() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1280., 800.);
    s.key("cmd-end");
    set_lang(&mut s, Language::Polish);

    // Left arrow in first column closes only the tile submenu (parent Insert menu stays open), then Esc closes Insert
    open_submenu(&mut s, MenuId::Insert, "insert.shape");
    s.key("down");
    s.key("right");
    s.key("left");
    s.key("left"); // column 0 -> closes submenu, parent remains open
    assert!(s.with(|e, _| e.open_menu.is_some()), "parent Insert menu remains open after Left at col 0");
    s.key("escape");
    assert!(s.with(|e, _| e.open_menu.is_none()), "Esc closes parent menu");

    // Open Shapes tile submenu, navigate right & down, press Enter (arms shape drawing & closes menu)
    open_submenu(&mut s, MenuId::Insert, "insert.shape");
    s.key("down");
    s.key("right");
    s.key("enter");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_none()), "Enter executes Shapes tile and closes menu");

    // Open Chart tile submenu, navigate across tiles with arrows, press Enter to insert a chart into the document
    open_submenu(&mut s, MenuId::Insert, "insert.chart");
    s.key("down");
    s.key("right");
    s.key("enter");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_none()), "Enter executes Chart tile and closes menu");
    assert!(s.with(|e, _| e.is_dirty() || e.document.can_undo()), "Enter on Chart tile should insert chart into document");
    set_lang(&mut s, Language::Japanese);
}

/// T21 (#447/#448/#452 R17): Opening and cancelling menus (`Alt+letter` + tile submenu + `Esc`/outside click)
/// leaves document text, cell values, slide shapes, selection, zoom, and theme completely unchanged.
fn t21_cancel_leaves_state_unchanged() {
    let _on = access_key::override_supported(true);
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1280., 800.);
        set_lang(&mut s, Language::Polish);
        let before = s.with(|e, _| (e.presentation().slides.iter().map(|sl| sl.shapes.len()).sum::<usize>(), e.zoom, e.is_dirty(), e.document.can_undo(), crate::shell::palette::is_dark()));
        let ins_key = MenuId::Insert.access_letter().unwrap();
        s.key(&format!("alt-{ins_key}"));
        s.key("escape");
        open_submenu(&mut s, MenuId::Insert, "insert.shape");
        s.key("escape");
        s.key("escape");
        let after = s.with(|e, _| (e.presentation().slides.iter().map(|sl| sl.shapes.len()).sum::<usize>(), e.zoom, e.is_dirty(), e.document.can_undo(), crate::shell::palette::is_dark()));
        assert_eq!(before, after, "DOCX state changed after menu cancel");
        set_lang(&mut s, Language::Japanese);
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1280., 800.);
        set_lang(&mut s, Language::German);
        let before = s.with(|e, _| (crate::shell::editor::sheet_of(&e.presentation().slides[0]).map(|(_, sh)| sh.cells.len()), e.zoom, e.is_dirty(), e.document.can_undo(), crate::shell::palette::is_dark()));
        open_submenu(&mut s, MenuId::Insert, "insert.chart");
        s.click((1180., 700.));
        let after = s.with(|e, _| (crate::shell::editor::sheet_of(&e.presentation().slides[0]).map(|(_, sh)| sh.cells.len()), e.zoom, e.is_dirty(), e.document.can_undo(), crate::shell::palette::is_dark()));
        assert_eq!(before, after, "XLSX state changed after tile menu cancel");
        set_lang(&mut s, Language::Japanese);
    }
    // PPTX
    {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.size(1280., 800.);
        set_lang(&mut s, Language::Polish);
        let before = s.with(|e, _| (e.presentation().slides[0].shapes.len(), e.zoom, e.is_dirty(), crate::shell::palette::is_dark()));
        open_submenu(&mut s, MenuId::Insert, "insert.shape");
        s.key("escape");
        s.key("escape");
        let after = s.with(|e, _| (e.presentation().slides[0].shapes.len(), e.zoom, e.is_dirty(), crate::shell::palette::is_dark()));
        assert_eq!(before, after, "PPTX state changed after tile menu cancel");
        set_lang(&mut s, Language::Japanese);
    }
}

/// T22 (#447/#448/#452 R18): Edge cases — single-item menu (PDF `Tools > Redact…`), single-tile last row,
/// extreme single-word tile caption, and RTL (`ar`, `he`) submenus & tiles draw with no crash or overflow.
fn t22_edge_cases() {
    // 1. Single-item menu: PDF Tools menu
    {
        let mut s = Scenario::open("test/editing/pdf-redaction/jp-horizontal.pdf");
        s.size(1280., 800.);
        for lang in [Language::Polish, Language::Arabic, Language::Hebrew] {
            set_lang(&mut s, lang);
            let words = candidates_for(lang);
            let ix = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| *m == MenuId::Tools).expect("PDF Tools"));
            s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
            s.settle();
            let bad: Vec<_> = s.ui_text_findings_in(&words, false).into_iter().filter(|f| matches!(f.kind, "cut" | "overlap")).collect();
            s.update(|e, _, cx| e.close_menu(cx));
            assert!(bad.is_empty(), "T22 PDF Tools in {} had cut/overlap: {:?}", lang.code(), bad.iter().map(|f| &f.text).collect::<Vec<_>>());
        }
        set_lang(&mut s, Language::Japanese);
    }
    // 2. RTL (`ar`, `he`) tile grids + single-tile last row + extreme long single-word caption layout
    {
        let mut s = Scenario::new_document(Kind::Document);
        s.size(1280., 800.);
        for lang in [Language::Arabic, Language::Hebrew] {
            set_lang(&mut s, lang);
            let words = candidates_for(lang);
            check_tiles_in_language(&mut s, "rtl-edge", lang, "insert.shape", &words);
        }
        // Extreme single long word + 1-tile last row evaluated on the live Window text system
        let inspected = s.update(|_, w, _| {
            let mk = |id: &'static str, lbl: &str| -> MenuEntry {
                MenuItem::new(id, lbl.to_string())
                    .on(|_, _, _| {})
                    .thumb(|_, _| gpui_kit::div().into_any_element())
                    .tile_columns(4)
                    .tile_width(menu_tiles::SMALL_TILE_WIDTH)
                    .into()
            };
            let extreme = "Pneumonoultramicroscopicsilicovolcanoconiosis".repeat(3);
            let entries = vec![mk("a", "Short"), mk("b", "Medium label"), mk("c", "Two words"), mk("d", "Fourth"), mk("e", &extreme)];
            menu_tiles::inspect_tile_rows(&entries, w, 600.0)
        });
        assert_eq!(inspected.len(), 5);
        let (_, _, lines, tw, row_lines) = &inspected[4];
        assert!(*tw <= 144.0 && *row_lines <= 4 && lines.last().unwrap().ends_with('…'), "extreme single-word tile must clamp with ellipsis: {lines:?} tw={tw}");
        set_lang(&mut s, Language::Japanese);
    }
}

/// T23 (#447/#448/#452 R01/R06): Live language switching (`en` → `pl` → `ja` → `ar` → `de`) without restart
/// updates bar access letters, underlines, menu widths, and tile row heights immediately.
fn t23_live_language_switch() {
    let _on = access_key::override_supported(true);
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1280., 800.);

    let sequence: [(Language, char, bool); 5] = [
        (Language::English, 'f', false),
        (Language::Polish, 'p', false),
        (Language::Japanese, 'f', true),
        (Language::Arabic, 'f', true),
        (Language::German, 't', false),
    ];
    for (lang, expected_file_key, expect_paren) in sequence {
        set_lang(&mut s, lang);
        assert_eq!(MenuId::File.access_letter(), Some(expected_file_key), "{}: live File letter mismatch", lang.code());
        let disp = BarMenu::Static(MenuId::File).display();
        assert_eq!(disp.key, Some(expected_file_key));
        assert_eq!(disp.text.contains('('), expect_paren, "{}: paren mismatch in {:?}", lang.code(), disp.text);

        // Alt+<live File letter> opens File immediately
        s.key(&format!("alt-{expected_file_key}"));
        assert_eq!(open_menu_id(&mut s), Some(MenuId::File), "{}: Alt+{expected_file_key} should open File live", lang.code());
        s.key("escape");
        assert_eq!(open_menu_id(&mut s), None);

        // Tile layout reflects live language immediately
        let inspected = s.update(|e, w, _| {
            let menus = e.menu_bar_menus();
            let ins_ix = menus.menus.iter().position(|(m, _)| *m == MenuId::Insert).unwrap();
            let sub_items = find_sub_entries(&menus.menus[ins_ix].1, "insert.shape").unwrap();
            menu_tiles::inspect_tile_rows(sub_items, w, 600.0)
        });
        assert!(!inspected.is_empty(), "{}: live shapes tiles present", lang.code());
        if lang == Language::German {
            assert!(inspected.iter().any(|(_, full, _, _, _)| full.contains("Geschwungener")), "de live tiles should show German captions");
        } else if lang == Language::Polish {
            assert!(inspected.iter().any(|(_, full, _, _, _)| full.contains("Łącznik")), "pl live tiles should show Polish captions");
        }
    }
    set_lang(&mut s, Language::Japanese);
}

/// WCAG's contrast of two sRGB colours (`0xRRGGBB`): 1 (the same) to 21 (black on white).
fn contrast(a: u32, b: u32) -> f32 {
    let lum = |hex: u32| {
        let ch = |v: u32| {
            let c = v as f32 / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch((hex >> 16) & 255) + 0.7152 * ch((hex >> 8) & 255) + 0.0722 * ch(hex & 255)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The six line and connector tiles of 挿入 > 図形 (the same menu part on the three screens).
const LINE_TILES: [crate::shell::shape_items::ShapeThumb; 6] = {
    use crate::shell::shape_items::ShapeThumb::Line;
    [
        Line { preset: "line", arrow: false },
        Line { preset: "line", arrow: true },
        Line { preset: "bentConnector3", arrow: false },
        Line { preset: "bentConnector3", arrow: true },
        Line { preset: "curvedConnector3", arrow: false },
        Line { preset: "curvedConnector3", arrow: true },
    ]
};

/// #452 (found on Windows 2026-12-16): in the dark appearance the six line tiles were drawn in the theme's dark line on the picture's white turned dark, about as dark.
/// Each line keeps a contrast of at least 3:1 (WCAG 1.4.11, for the parts of a picture one must see) with the picture under it, in light and dark, with the default theme.
fn dark_line_tiles_stand_out() {
    let mut s = Scenario::new_document(Kind::Presentation);
    let ten = s.with(|e, _| crate::shell::format::theme_ten(e));
    for (appearance, name) in [(WindowAppearance::Light, "light"), (WindowAppearance::Dark, "dark")] {
        set_appearance(&mut s, appearance);
        assert_eq!(crate::shell::palette::is_dark(), name == "dark");
        // The picture's ground: `rgb(0xffffff)` of the chrome (`menu_tiles`), the colour it is in this appearance.
        let ground = {
            let c = crate::shell::palette::rgb(0xffffff);
            let byte = |v: f32| (v * 255.0).round() as u32;
            (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
        };
        for thumb in LINE_TILES {
            let shape = crate::shell::shape_items::thumb_shape(&ten, thumb);
            let stroke = match &shape.kind {
                ibis_doc_model::ShapeKind::Line(stroke) => stroke.clone(),
                ibis_doc_model::ShapeKind::Auto(auto) => auto.stroke.clone().expect("a line tile has a line"),
                _ => panic!("{thumb:?}: not a line"),
            };
            let line = stroke.color.rgb.0;
            let c = contrast(line, ground);
            assert!(c >= 3.0, "[{name}] {thumb:?}: the line {line:06x} on the picture's {ground:06x} has a contrast of {c:.2}, under 3");
        }
    }
    set_appearance(&mut s, WindowAppearance::Light);
}

/// #452 (found on Windows 2026-12-16): the tile list of 挿入 > 図形 scrolled by the wheel left the tooltip of the tile that was under the pointer over another tile. Right after
/// the wheel no tooltip is shown; after the delay, a tooltip that is shown is not the first tile's where it was.
fn wheel_takes_the_old_tile_tooltip_away() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(Kind::Document);
    // A short window, so that the tiles' list scrolls.
    s.size(900., 420.);
    set_lang(&mut s, Language::English);
    open_submenu(&mut s, MenuId::Insert, "insert.shape");
    let first = "menu-item-docx.shape.line";
    let at = buttons::bounds(first).unwrap_or_else(|| panic!("{first} is not drawn"));
    let point = (f32::from(at.center().x), f32::from(at.center().y));
    s.hover((point.0 - 1., point.1));
    s.hover(point);
    for _ in 0..14 {
        s.advance_ms(50);
    }
    s.settle();
    assert!(s.update(|_, w, _| w.tooltip_shown()), "no tooltip over the first tile");
    let line = crate::shell::i18n::text("docx.shape.line").to_string();
    let words = format!("{line} {}", candidates_for(Language::English));
    let before = s.ui_painted_runs(&words);
    s.wheel(point, -200.);
    s.advance_ms(30);
    s.settle();
    let moved = buttons::bounds(first).map(|b| (f32::from(b.top()) - f32::from(at.top())).abs()).unwrap_or(f32::MAX);
    assert!(moved > 10., "the tiles did not scroll (the first tile moved {moved} px)");
    assert!(!s.update(|_, w, _| w.tooltip_shown()), "after the wheel the old tile's tooltip is still shown");
    for _ in 0..14 {
        s.advance_ms(50);
    }
    s.settle();
    if s.update(|_, w, _| w.tooltip_shown()) {
        let after = s.ui_painted_runs(&words);
        let old: Vec<(i32, i32)> = before.iter().filter(|r| r.text.contains(&line) && !r.covered && !r.hidden).map(|r| (r.left.round() as i32, r.bottom.round() as i32)).collect();
        let still = after.iter().any(|r| r.text.contains(&line) && !r.covered && !r.hidden && old.contains(&(r.left.round() as i32, r.bottom.round() as i32)));
        assert!(!still, "the first tile's tooltip ({line:?}) is shown where it was before the wheel");
    }
    s.key("escape");
    s.key("escape");
}

/// #452 (found on Windows 2026-12-16): the point of the rectangular callout was cut off by its picture, so it looked a plain rectangle. Every shape tile's outline (every
/// point of every path) is inside the picture's room (its margin of a tenth), and the callout's point reaches below the rectangle's body.
fn every_shape_tile_shows_the_whole_shape() {
    use crate::shell::shape_items::{SHAPES, THUMB_WIDTH_EMU, ShapeThumb, thumb_shape};
    let mut s = Scenario::new_document(Kind::Presentation);
    let ten = s.with(|e, _| crate::shell::format::theme_ten(e));
    let (w, h) = (THUMB_WIDTH_EMU as f64, (THUMB_WIDTH_EMU * 3 / 4) as f64);
    // The picture's room: inside its margin of a tenth (the edge of a tile's picture is its border, so a point on the edge is not seen; 100 EMU for the frame rounded to whole EMU).
    let (left, top, right, bottom_edge) = (w / 10.0, h / 10.0, w - w / 10.0, h - h / 10.0);
    let mut callout_point_below = false;
    for &(preset, _, _) in SHAPES {
        let shape = thumb_shape(&ten, ShapeThumb::Preset(preset));
        let ibis_doc_model::ShapeKind::Auto(auto) = &shape.kind else { panic!("{preset}: not an auto shape") };
        let ibis_doc_model::Geometry::Formula(formula) = &auto.geometry else { continue };
        let f = shape.frame;
        let mut bottom = f64::MIN;
        for outline in formula.outline(f.width as f64, f.height as f64) {
            for &(x, y) in outline.subpaths.iter().flat_map(|p| p.points.iter()) {
                let (px, py) = (f.x as f64 + x, f.y as f64 + y);
                assert!((left - 100.0..=right + 100.0).contains(&px) && (top - 100.0..=bottom_edge + 100.0).contains(&py), "{preset}: the point ({px:.0}, {py:.0}) EMU is outside the picture's room ({left}, {top})-({right}, {bottom_edge})");
                bottom = bottom.max(py);
            }
        }
        if preset == "wedgeRectCallout" {
            // The body is the frame; the point (the default `adj2` 62 500: 112.5 % of the height down) reaches below it.
            callout_point_below = bottom > (f.y + f.height) as f64 + f.height as f64 * 0.05;
        }
    }
    assert!(callout_point_below, "the rectangular callout's point does not reach below its body");
}

/// T25 (#448 R07/R08, #452 R11-R13): the display scales of Windows (100% and 150%; the scenarios' own windows are at 200%), in the light and the
/// dark appearance: the menus with the long labels have no false `…`, and the tiles of `Insert > Shapes` and `Insert > Chart` keep whole captions.
fn t25_menus_and_tiles_at_100_and_150_percent() {
    let menus = [
        (Language::Polish, Kind::Document, MenuId::Design, Some("docx.design.paragraph-spacing")),
        (Language::French, Kind::Document, MenuId::Insert, None),
        (Language::French, Kind::Workbook, MenuId::Insert, None),
        (Language::Russian, Kind::Document, MenuId::Layout, None),
        (Language::Russian, Kind::Workbook, MenuId::Review, None),
        (Language::Russian, Kind::Presentation, MenuId::SlideShow, None),
    ];
    for scale in [1.0_f32, 1.5] {
        crate::shell::scenario::with_window_scale(scale, || {
            for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
                let mut s = Scenario::new_document(kind);
                s.size(1280., 800.);
                assert_eq!(s.update(|_, w, _| w.scale_factor()), scale, "T25: the scale of the window");
                for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
                    set_appearance(&mut s, appearance);
                    for (lang, _, menu, sub) in menus.iter().filter(|m| m.1 == kind) {
                        set_lang(&mut s, *lang);
                        let (words, labels) = (candidates_for(*lang), labels_for(*lang));
                        if let Some(sub) = sub {
                            open_submenu(&mut s, *menu, sub);
                        } else {
                            let ix = s.with(|e, _| e.menu_bar_menus().menus.iter().position(|(m, _)| m == menu).unwrap());
                            s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                            s.settle();
                        }
                        let bad: Vec<String> = s
                            .ui_text_findings_in(&words, false)
                            .into_iter()
                            .filter(|f| matches!(f.kind, "cut" | "overlap") || (f.kind == "ellipsis" && is_false_ellipsis(&f.text, &labels)))
                            .map(|f| format!("{} ({:.1}px): {:?}", f.kind, f.px, f.text))
                            .collect();
                        s.update(|e, _, cx| e.close_menu(cx));
                        assert!(bad.is_empty(), "T25 {scale} {appearance:?} {} {kind:?} {menu:?}:\n{}", lang.code(), bad.join("\n"));
                    }
                    for lang in [Language::Polish, Language::German] {
                        set_lang(&mut s, lang);
                        let words = candidates_for(lang);
                        for sub in ["insert.shape", "insert.chart"] {
                            check_tiles_in_language(&mut s, &format!("T25 {scale} {appearance:?} {kind:?}"), lang, sub, &words);
                            open_submenu(&mut s, MenuId::Insert, sub);
                            s.screenshot(&format!("t25-{}-{}-{kind:?}-{}-{sub}", (scale * 100.0) as i32, if appearance == WindowAppearance::Dark { "dark" } else { "light" }, lang.code()));
                            s.update(|e, _, cx| e.close_menu(cx));
                        }
                    }
                }
                set_appearance(&mut s, WindowAppearance::Light);
                set_lang(&mut s, Language::Japanese);
            }
        });
    }
}
