// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0283 (`tasks/doc/test-design/K0283-menu-layout.md`): the menus as the screens show them do not change while the layout moves to
//! `crates/ibis-office-shell/menu-layout/*.tsv` (T02), and every command a screen has is on a line of the layout or in one of the two lists of
//! commands not shown (T30, waiting for the move).
use std::collections::{BTreeSet, HashSet};

use ibis_formats::Kind;

use crate::shell::chrome::MenuEntry;
use crate::shell::menu_layout::{with_planned, TitleMenu, RUBY_PREVIEW_BASE_POPUP, RUBY_PREVIEW_RUBY_POPUP};
use crate::shell::scenario::{repo_root, Scenario};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0283_t02_the_menus_the_screens_show_are_the_golden", menus_are_the_golden),
        ("shell::k0283_t50_the_first_entry_of_a_shared_id_or_shortcut_is_the_golden", first_entries_are_the_golden),
        ("shell::k0283_t51_every_coloured_tab_is_the_golden", contexts_are_the_golden),
        ("shell::k0283_t52_a_button_opens_a_submenu_as_the_menu_bar_shows_it", button_submenus_are_the_bars),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0283_t30_every_command_of_a_screen_is_placed_or_listed", every_command_is_placed_or_listed)]
}

/// Next to this file (not under `test/`: a scenario that changes a file there fails), one for each system (`os_golden`), written again with
/// `IBIS_K0283_WRITE_GOLDEN=os` (this system's).
const GOLDEN: &str = "crates/ibis-office-app/src/tests/shell/k0283-bar-golden.tsv";

/// T50's golden (the first entry of each id that more than one entry has, and the order of the lines that share a shortcut key), one for
/// each system (`os_golden`): the keys are not the same on each.
const FIRST_GOLDEN: &str = "crates/ibis-office-app/src/tests/shell/k0283-first-entry-golden.tsv";

/// T51's golden (every coloured tab of each screen, shown or not).
const CONTEXT_GOLDEN: &str = "crates/ibis-office-app/src/tests/shell/k0283-context-golden.tsv";

/// The screens: the three editors, the PDF screen, a Visio drawing in the PDF screen (its own bar) and a new drawing (the drawing screen).
const SCREENS: [(&str, &str); 5] = [
    ("docx", "test/editing/docx-report.docx"),
    ("xlsx", "test/editing/xlsx-compatibility-v1.xlsx"),
    ("pptx", "test/benchmark/earnings-presentation.pptx"),
    ("pdf", "test/editing/mac-office-shape.pdf"),
    ("visio", "test/editing/k0230/visio-authored-picture.vsdx"),
];

fn open(file: &str) -> Scenario {
    if file == "new-drawing" {
        let mut s = Scenario::start_view();
        s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
        s.settle();
        return s;
    }
    Scenario::open(file)
}

/// A line's words; 挿入 ▸ 日付と時刻 shows today's date and time in its formats (the numbers, 午前・午後, the day of the week, the month's
/// name), so its lines are put as one word: the golden does not depend on when it runs, nor on the computer's time zone (a fixed time would
/// still be another hour, or another day, in another zone). Their place, id and number are still compared.
fn words(id: &str, label: &str) -> String {
    if id.starts_with("docx.date.") { "<today>".to_string() } else { label.to_string() }
}

/// The golden `rel` of this system: `k0283-bar-golden.windows.tsv` and so on. The menus are not the same on each system, and not only
/// in their keys (次のウィンドウ is ⌃F6 on Windows and ⌘` on macOS, 表の分割 Ctrl+Shift+Enter and ⇧⌘↩: the code chooses them): some lines
/// are there on some systems only (Office で開く and its separator on Windows and macOS, whose words name the system's app; 図の圧縮 not on
/// Linux), and the lines after them are numbered on. So each system keeps its own goldens, whole. A system without its goldens yet, or
/// after a change of the menus, writes them with `IBIS_K0283_WRITE_GOLDEN=os`, and their diff is looked at.
fn os_golden(rel: &str) -> String {
    format!("{}.{}.tsv", rel.trim_end_matches(".tsv"), std::env::consts::OS)
}

// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
fn walk(out: &mut Vec<String>, at: &str, path: &str, entries: &[MenuEntry]) {
    for (n, entry) in entries.iter().enumerate() {
        match entry {
            MenuEntry::Item(i) => out.push(format!(
                "{at}\t{path}\t{n}\titem\t{}\t{}\t{}\t{}\t{}\t{}",
                i.id,
                words(i.id, &i.label),
                i.shortcut.unwrap_or(""),
                if i.disabled { "disabled" } else { "" },
                if i.checked { "checked" } else { "" },
                i.note.as_ref().map(|s| s.to_string()).unwrap_or_default()
            )),
            MenuEntry::Separator => out.push(format!("{at}\t{path}\t{n}\tsep")),
            MenuEntry::Submenu(sub) => {
                out.push(format!("{at}\t{path}\t{n}\tsub\t{}\t{}", sub.id, sub.label));
                walk(out, at, &if path.is_empty() { sub.label.to_string() } else { format!("{path}/{}", sub.label) }, &sub.items);
            }
            MenuEntry::Palette(_) => out.push(format!("{at}\t{path}\t{n}\tpalette")),
            MenuEntry::Tiles(items) => out.push(format!("{at}\t{path}\t{n}\ttiles\t{}", items.iter().map(|i| i.id).collect::<Vec<_>>().join(","))),
        }
    }
}

/// What a screen shows: every menu of the bar, the coloured tabs of what is selected when it opens, the Draw button's menu, and on the
/// document screen the right-click menus of the text and of the ruby dialog's preview.
fn shown(name: &str, s: &mut Scenario, planned: &str) -> Vec<String> {
    s.with(|e, _| {
        let mut out = Vec::new();
        let bar = e.menu_bar_all();
        for (menu, entries) in &bar.statics.menus {
            walk(&mut out, &format!("{name}\t{planned}\t{menu:?}"), "", entries);
        }
        for (ctx, entries) in &bar.contexts {
            walk(&mut out, &format!("{name}\t{planned}\tctx:{ctx:?}"), "", entries);
        }
        walk(&mut out, &format!("{name}\t{planned}\ttitle:Draw"), "", &e.title_menu_entries(TitleMenu::Draw));
        if name == "docx" {
            walk(&mut out, &format!("{name}\t{planned}\tpopup:doc-body"), "", &e.doc_body_popup_entries());
            walk(&mut out, &format!("{name}\t{planned}\tpopup:ruby-preview-base"), "", &e.layout_popup_entries(RUBY_PREVIEW_BASE_POPUP));
            walk(&mut out, &format!("{name}\t{planned}\tpopup:ruby-preview-ruby"), "", &e.layout_popup_entries(RUBY_PREVIEW_RUBY_POPUP));
        }
        out
    })
}

/// T02: on the five screens and the drawing screen, with the planned lines shown (a development build) and hidden (what is distributed),
/// the menus are, line for line, the golden of 2026-12-19 (id, words, nesting, separators, shortcut, grey, the planned lines' note).
fn menus_are_the_golden() {
    let mut now = vec!["screen\tplanned\tmenu\tpath\tn\tkind\tid\tlabel\tshortcut\tdisabled\tchecked\tnote".to_string()];
    let screens: Vec<(&str, &str)> = SCREENS.iter().copied().chain([("drawing", "new-drawing")]).collect();
    for (name, file) in screens {
        for show in [true, false] {
            let mut s = open(file);
            now.extend(with_planned(show, || shown(name, &mut s, if show { "shown" } else { "hidden" })));
            drop(s);
        }
    }
    compare_with_golden(&os_golden(GOLDEN), &now);
}

/// T51: every coloured tab of each screen (not only the ones its selection shows when it opens, which T02 has), with the planned lines shown
/// and hidden, is line for line the golden of 2026-12-19 (made before the submenus' lines moved to the table: K0283, the order of a
/// submenu's lines is the table's).
fn contexts_are_the_golden() {
    let mut now = vec!["screen\tplanned\tmenu\tpath\tn\tkind\tid\tlabel\tshortcut\tdisabled\tchecked\tnote".to_string()];
    for (name, file) in SCREENS {
        for show in [true, false] {
            let mut s = open(file);
            let planned = if show { "shown" } else { "hidden" };
            now.extend(with_planned(show, || {
                s.with(|e, _| {
                    let mut out = Vec::new();
                    for (ctx, entries) in e.every_context_menu_for_scenarios() {
                        walk(&mut out, &format!("{name}\t{planned}\tctx:{ctx:?}"), "", &entries);
                    }
                    out
                })
            }));
            drop(s);
        }
    }
    compare_with_golden(&os_golden(CONTEXT_GOLDEN), &now);
}

/// T52: a button that opens a submenu (the quick access toolbar's, a menu button of the toolbar, the toolbar's settings) has every line the
/// menu bar shows in it: a format registers the lines it adds to the shell's submenus (K0283, 12-19), so the code's own submenu has only the
/// shell's, and `menus_for_buttons` gives the bar's. 言語 (the table lifts 日本語 and 英語 out of it) keeps the code's lines, 日本語 first.
fn button_submenus_are_the_bars() {
    // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
    fn find(entries: &[MenuEntry], id: &str) -> Option<Vec<String>> {
        entries.iter().find_map(|e| match e {
            MenuEntry::Submenu(sub) if sub.id == id => Some(ids(&sub.items)),
            MenuEntry::Submenu(sub) => find(&sub.items, id),
            _ => None,
        })
    }
    fn ids(entries: &[MenuEntry]) -> Vec<String> {
        entries.iter().map(|e| match e {
            MenuEntry::Item(i) => i.id.to_string(),
            MenuEntry::Submenu(s) => format!("sub:{}", s.id),
            MenuEntry::Separator => "sep".to_string(),
            _ => "other".to_string(),
        }).collect()
    }
    for (name, file) in SCREENS {
        let mut s = open(file);
        let checked = s.with(|e, _| {
            let bar = e.menu_bar_menus();
            let buttons = e.menus_for_buttons();
            let mut checked = Vec::new();
            for id in ["file.export", "file.new", "docx.language", "insert.image", "insert.chart", "insert.table", "insert.smartart", "tools.spelling", "pptx.align", "pptx.merge"] {
                let Some(shown) = bar.menus.iter().find_map(|(_, entries)| find(entries, id)) else { continue };
                let found = match buttons.find_entry(id) {
                    Some(MenuEntry::Submenu(sub)) => ids(&sub.items),
                    other => panic!("{name}: {id} is not a submenu for a button ({})", other.is_some()),
                };
                let missing: Vec<&String> = shown.iter().filter(|l| *l != "sep" && !found.contains(l)).collect();
                assert!(missing.is_empty(), "{name}: the button's {id} misses the menu bar's {missing:?} (it has {found:?})");
                checked.push(id);
            }
            checked
        });
        assert!(checked.contains(&"file.export"), "{name}: no 書き出し in the menu bar ({checked:?})");
        if name == "docx" {
            let language = s.with(|e, _| match e.menus_for_buttons().find_entry("docx.language") {
                Some(MenuEntry::Submenu(sub)) => ids(&sub.items),
                _ => Vec::new(),
            });
            assert_eq!(language.first().map(String::as_str), Some("docx.language.ja"), "docx: the button's 言語 starts with 日本語 ({language:?})");
        }
    }
}

/// Compare `now` with the golden at `rel` line for line (or write it with `IBIS_K0283_WRITE_GOLDEN=1`).
fn compare_with_golden(rel: &str, now: &[String]) {
    let path = repo_root().join(rel);
    let mine = rel.ends_with(&format!(".{}.tsv", std::env::consts::OS));
    match std::env::var("IBIS_K0283_WRITE_GOLDEN").as_deref() {
        Ok("os") if !mine => {}
        Ok(_) => {
            std::fs::write(&path, now.join("\n") + "\n").unwrap();
            return;
        }
        Err(_) => {}
    }
    let golden = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}{}", path.display(), if mine { " (this system has no golden yet: write it with IBIS_K0283_WRITE_GOLDEN=os and look at it)" } else { "" }))
        .replace("\r\n", "\n");
    let g: Vec<&str> = golden.lines().collect();
    let mut diffs = Vec::new();
    for i in 0..g.len().max(now.len()) {
        let (a, b) = (g.get(i).copied().unwrap_or("<none>"), now.get(i).map(String::as_str).unwrap_or("<none>"));
        if a != b {
            diffs.push(format!("line {}:\n  golden: {a}\n  now:    {b}", i + 1));
        }
    }
    assert!(diffs.is_empty(), "{} lines differ from {rel} ({} golden, {} now); the first:\n{}", diffs.len(), g.len(), now.len(), diffs.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}

/// T50: where two entries have the same id, the first one is what the menus show and what runs (`CommandRegistry` and `Menus::find_mut`
/// take the first); where two lines have the same shortcut, the first enabled one runs when the key is pressed (`run_menu_shortcut`). Both
/// depend on the order the code registers its commands in, which the layout does not show: this golden (made from the menus before
/// K0283's step 5, 59b252e55b, and equal to them) catches a change of that order.
fn first_entries_are_the_golden() {
    use std::collections::BTreeMap;
    // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
    fn entries_by_id(out: &mut BTreeMap<String, Vec<String>>, entries: &[MenuEntry]) {
        for entry in entries {
            match entry {
                MenuEntry::Item(i) => out.entry(i.id.to_string()).or_default().push(format!(
                    "item\t{}\t{}\t{}\t{}\t{}\t{}",
                    words(i.id, &i.label),
                    i.icon.unwrap_or(""),
                    i.shortcut.unwrap_or(""),
                    if i.disabled { "disabled" } else { "" },
                    if i.checked { "checked" } else { "" },
                    if i.handler.is_some() { "handler" } else { "" }
                )),
                MenuEntry::Submenu(sub) => {
                    out.entry(sub.id.to_string()).or_default().push(format!("sub\t{}\t{}", sub.label, sub.items.len()));
                    entries_by_id(out, &sub.items);
                }
                _ => {}
            }
        }
    }
    // limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
    fn lines_by_key(out: &mut BTreeMap<String, Vec<String>>, entries: &[MenuEntry]) {
        for entry in entries {
            match entry {
                MenuEntry::Item(i) => {
                    if let Some(key) = i.shortcut {
                        out.entry(key.to_string()).or_default().push(format!("{}{}", i.id, if i.disabled { " (disabled)" } else { "" }));
                    }
                }
                MenuEntry::Submenu(sub) => lines_by_key(out, &sub.items),
                _ => {}
            }
        }
    }
    let mut now = vec!["screen\twhat\tid or key\tentries\tfirst entry, or the lines in order".to_string()];
    let screens: Vec<(&str, &str)> = SCREENS.iter().copied().chain([("drawing", "new-drawing")]).collect();
    for (name, file) in screens {
        let mut s = open(file);
        let (unpruned, pruned) = s.with(|e, _| {
            let unpruned: Vec<Vec<MenuEntry>> = e.menus_unpruned().menus.into_iter().map(|(_, v)| v).collect();
            let pruned: Vec<Vec<MenuEntry>> = e.menus().menus.into_iter().map(|(_, v)| v).collect();
            (unpruned, pruned)
        });
        let mut by_id = BTreeMap::new();
        for v in &unpruned {
            entries_by_id(&mut by_id, v);
        }
        for (id, all) in by_id.into_iter().filter(|(_, all)| all.len() > 1) {
            now.push(format!("{name}\tid\t{id}\t{}\t{}", all.len(), all[0]));
        }
        let mut by_key = BTreeMap::new();
        for v in &pruned {
            lines_by_key(&mut by_key, v);
        }
        for (key, lines) in by_key {
            let mut ids: Vec<String> = Vec::new();
            for line in lines {
                if !ids.contains(&line) {
                    ids.push(line);
                }
            }
            if ids.iter().map(|l| l.trim_end_matches(" (disabled)")).collect::<HashSet<_>>().len() > 1 {
                now.push(format!("{name}\tkey\t{key}\t{}\t{}", ids.len(), ids.join(" | ")));
            }
        }
        drop(s);
    }
    compare_with_golden(&os_golden(FIRST_GOLDEN), &now);
}

/// The ids of the column `id` of the TSV files of `dir` whose name passes `keep` (the layout's lines, or the lists of what is not shown).
fn ids_of(dir: &std::path::Path, keep: impl Fn(&str) -> bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(read) = std::fs::read_dir(dir) else { panic!("K0283: {} is not there (the layout's TSV files)", dir.display()) };
    for file in read.flatten() {
        let name = file.file_name().to_string_lossy().to_string();
        if !name.ends_with(".tsv") || !keep(&name) {
            continue;
        }
        let text = std::fs::read_to_string(file.path()).unwrap();
        let mut lines = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
        let header: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
        let col = header.iter().position(|h| *h == "id").unwrap_or_else(|| panic!("{name}: no column id"));
        for line in lines {
            if let Some(id) = line.split('\t').nth(col).filter(|id| !id.is_empty()) {
                out.insert(id.to_string());
            }
        }
    }
    out
}

/// T30: every command the screen has (the real command table: an id made from a variable is in it too, which a lint of the source cannot see)
/// is on a line of `menu-layout/<screen>.tsv` or `contexts.tsv`, or in `not-shown.tsv` (with its reason) or `pending.tsv` (the places the user
/// has not decided yet). Waiting for K0283 (the TSV files are not there yet).
fn every_command_is_placed_or_listed() {
    let dir = repo_root().join("crates/ibis-office-shell/menu-layout");
    let placed = ids_of(&dir, |n| n != "not-shown.tsv" && n != "pending.tsv");
    let listed = ids_of(&dir, |n| n == "not-shown.tsv" || n == "pending.tsv");
    let screens: Vec<(&str, &str)> = SCREENS.iter().copied().chain([("drawing", "new-drawing")]).collect();
    let mut lost = Vec::new();
    for (name, file) in screens {
        let mut s = open(file);
        let ids: HashSet<&'static str> = s.with(|e, _| e.menu_bar_menus_and_registry().1.commands.iter().map(|c| c.id).collect());
        for id in ids {
            if !placed.contains(id) && !listed.contains(id) && !id.starts_with("sidebar.") && id != "file.recent.item" {
                lost.push(format!("{name}: {id}"));
            }
        }
        drop(s);
    }
    lost.sort();
    assert!(lost.is_empty(), "{} commands are on no line of the layout and in no list:\n{}", lost.len(), lost.join("\n"));
}
