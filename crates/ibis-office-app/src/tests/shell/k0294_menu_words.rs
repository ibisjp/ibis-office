// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0294 (`tasks/doc/test-design/K0294.md`): on every screen, in every menu, in every language, a line shows the words of the language's
//! table, never a key of the tables (`menu.as.slide.edit.paste-plain`) or its command's id.
//!
//! What is checked is what a menu draws: `menu_item_display_label` for a line, and for a submenu the words `fill_menu_entries` puts on it
//! (its access key's text, else its label looked up), with the access keys of Windows and Linux on and with them off (macOS).
use ibis_doc_model::ShapeKind;

use super::Scenario;
use crate::docx::scenarios::DocSteps;
use crate::shell::access_key;
use crate::shell::chrome::{assign_access_keys, menu_item_display_label, MenuEntry};
use crate::shell::i18n::{self, Language};
use crate::shell::menu_layout::{with_planned, TitleMenu};
use crate::docx::ext::*;

const SCREENS: [(&str, &str); 5] = [
    ("docx", "test/editing/docx-report.docx"),
    ("xlsx", "test/editing/xlsx-compatibility-v1.xlsx"),
    ("pptx", "test/benchmark/earnings-presentation.pptx"),
    ("pdf", "test/editing/pdf-redaction/jp-horizontal.pdf"),
    ("vsdx", "test/editing/k0230/visio-authored-picture.vsdx"),
];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0294_t01_menus_show_words_planned_shown", || with_planned(true, menus_show_words)),
        ("shell::k0294_t02_menus_show_words_planned_hidden", || with_planned(false, menus_show_words)),
        ("shell::k0294_t03_the_check_finds_a_key", the_check_finds_a_key),
        ("shell::k0294_t04_paste_plain_shows_its_words", paste_plain_shows_its_words),
    ]
}

/// Whether `shown`, the words of the line `id`, is a key and not words: a key of the tables, a key of the menu layout's own tables
/// (`menu.as.…`, `menu.planned.…`, `menu.group.…`), or the line's command id.
fn is_a_key(id: &str, shown: &str) -> bool {
    let bare = shown.trim();
    i18n::is_known_id(bare)
        || ["menu.as.", "menu.planned.", "menu.group."].iter().any(|p| bare.starts_with(p))
        || (id.contains('.') && bare == id)
}

/// The words of every line and submenu of `entries` and below, as a menu draws them: (path, id, words).
fn shown(path: &str, entries: &[MenuEntry], out: &mut Vec<(String, String, String)>) {
    let mut level = entries.to_vec();
    assign_access_keys(&mut level);
    for entry in &level {
        match entry {
            MenuEntry::Item(item) => out.push((path.to_string(), item.id.to_string(), menu_item_display_label(item).to_string())),
            MenuEntry::Tiles(items) => {
                for item in items {
                    out.push((path.to_string(), item.id.to_string(), menu_item_display_label(item).to_string()));
                }
            }
            MenuEntry::Submenu(sub) => {
                let words = sub.access.as_ref().map_or_else(|| i18n::text(&sub.label).to_string(), |a| a.text.clone());
                out.push((path.to_string(), sub.id.to_string(), words.clone()));
                shown(&format!("{path} > {words}"), &sub.items, out);
            }
            _ => {}
        }
    }
}

/// Selections that bring the coloured menus: a caret in a table (document), all cells (workbook), a shape and a table (presentation).
fn states(s: &mut Scenario, name: &str) -> Vec<&'static str> {
    match name {
        "docx" => {
            let (id, _) = s.paragraph(2);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.update(|e, _, cx| e.insert_table(2, 2, cx));
            s.settle();
            vec!["caret in a table"]
        }
        "xlsx" => {
            s.key("cmd-a");
            vec!["all cells selected"]
        }
        "pptx" => {
            let mut names = Vec::new();
            for (state, is_kind) in [("a shape selected", (|k: &ShapeKind| matches!(k, ShapeKind::Auto(a) if a.text.is_some())) as fn(&ShapeKind) -> bool), ("a table selected", |k| matches!(k, ShapeKind::Table(_)))] {
                let found = s.with(|e, _| e.presentation().slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| is_kind(&sh.kind)).map(|j| (i + 1, j))));
                if let Some((page, shape)) = found {
                    s.page(page);
                    s.click_shape(shape);
                    names.push(state);
                }
            }
            names
        }
        _ => Vec::new(),
    }
}

/// Every line a screen's menus draw now, in the language shown: the bar's menus, the coloured menus of the selection, the Draw
/// button's menu, the document's right-click menu, and the menu search's list.
fn all_lines(s: &mut Scenario, name: &str) -> Vec<(String, String, String)> {
    s.with(|e, _| {
        let mut out = Vec::new();
        let bar = e.menu_bar_all();
        for (menu, entries) in &bar.statics.menus {
            shown(&format!("menu {}", menu.key()), entries, &mut out);
        }
        for (context, entries) in &bar.contexts {
            shown(&format!("coloured menu {}", context.key()), entries, &mut out);
        }
        shown("Draw button", &e.title_menu_entries(TitleMenu::Draw), &mut out);
        if name == "docx" {
            shown("popup doc-body", &e.doc_body_popup_entries(), &mut out);
        }
        for item in e.command_search_items() {
            out.push(("menu search".to_string(), item.id.to_string(), menu_item_display_label(&item).to_string()));
        }
        out
    })
}

/// T01, T02: 5 screens × their selections × 20 languages × access keys on (Windows, Linux) and off (macOS): no line shows a key.
fn menus_show_words() {
    let mut wrong = Vec::new();
    let mut lines = 0usize;
    for (name, file) in SCREENS {
        let mut s = Scenario::open(file);
        let mut check = |s: &mut Scenario, state: &str| {
            for keys_on in [true, false] {
                let _keys = access_key::override_supported(keys_on);
                for lang in Language::ALL {
                    i18n::show(lang);
                    for (path, id, words) in all_lines(s, name) {
                        lines += 1;
                        if is_a_key(&id, &words) {
                            wrong.push(format!("{name} [{state}] {} keys={keys_on} {path}: {id} shows {words:?}", lang.code()));
                        }
                    }
                }
            }
            i18n::show(Language::Japanese);
        };
        check(&mut s, "nothing selected");
        for state in states(&mut s, name) {
            check(&mut s, state);
        }
    }
    i18n::show(Language::Japanese);
    assert!(lines > 100_000, "the lines looked at: {lines}");
    wrong.dedup();
    assert!(wrong.is_empty(), "{} lines show a key, not words:\n{}", wrong.len(), wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

/// T03: the check itself: a key of the tables, a layout key and a command id are found; words are not.
fn the_check_finds_a_key() {
    assert!(is_a_key("edit.paste-plain", "menu.as.slide.edit.paste-plain"));
    assert!(is_a_key("edit.paste", "edit.paste"));
    assert!(is_a_key("x.y", "menu.group.paste-special"));
    assert!(is_a_key("file.recent.item", "file.save"), "a key of the tables");
    assert!(!is_a_key("edit.paste-plain", "テキストのみ")); // i18n-ok: words of the table, in a test of the check
    assert!(!is_a_key("edit.paste-plain", "Keep Text Only"));
    assert!(!is_a_key("file.recent.item", "docx-report.docx"), "a document's name is not a key");
}

/// T04: the line of the report, the presentation screen's 編集 ＞ 形式を選択して貼り付け ＞ テキストのみ, shows the words of its table (the
/// key `menu.as.slide.edit.paste-plain` the menu layout gives it) in Japanese and English, with the access keys on and off.
fn paste_plain_shows_its_words() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    for keys_on in [true, false] {
        let _keys = access_key::override_supported(keys_on);
        for (lang, want) in [(Language::Japanese, "テキストのみ"), (Language::English, "Keep Text Only")] { // i18n-ok: the table's words, in a test of them
            i18n::show(lang);
            let lines = all_lines(&mut s, "pptx");
            let found: Vec<&(String, String, String)> = lines.iter().filter(|(path, id, _)| id == "edit.paste-plain" && path.starts_with(&format!("menu {} ", crate::shell::chrome::MenuId::Edit.key()))).collect();
            assert!(!found.is_empty(), "the line is in 編集: {:?}", lines.iter().filter(|(_, id, _)| id == "edit.paste-plain").collect::<Vec<_>>());
            for (path, _, words) in found {
                // With the access keys on, a Japanese line gets `(X)` after it.
                assert!(words.starts_with(want), "{} keys={keys_on} {path}: {words:?}, want {want:?}", lang.code());
            }
        }
    }
    i18n::show(Language::Japanese);
}
