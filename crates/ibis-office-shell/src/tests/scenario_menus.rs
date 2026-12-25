// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Scenarios of the menus: no menu of the menu bar and no drop-down of the
//! toolbar has a submenu with nothing in it (no items, or only separators).
//! The menus are made from the layout's table (K0283): every submenu the table
//! names for the bar and for the coloured tabs that show must be drawn with
//! lines (a submenu without any is left out of the bar without a word). The
//! commands as they are registered are no menu: a submenu is empty there when
//! its lines come from the table, or when nothing it works on is selected.
use ibis_doc_model::ShapeKind;

use crate::chrome::{MenuEntry, ToolItem};
use crate::menu_layout::{LayoutItem, bar_specs, layout_context};
use crate::scenario::Scenario;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::menus_docx_no_empty_submenu", menus_docx_no_empty_submenu),
        ("shell::menus_docx_no_dead_items", menus_docx_no_dead_items),
        ("shell::menus_xlsx_no_dead_items", menus_xlsx_no_dead_items),
        ("shell::menus_pptx_no_dead_items", menus_pptx_no_dead_items),
        ("shell::menus_xlsx_no_empty_submenu", menus_xlsx_no_empty_submenu),
        ("shell::menus_pptx_no_empty_submenu", menus_pptx_no_empty_submenu),
        ("shell::menus_pptx_selected_no_empty_submenu", menus_pptx_selected_no_empty_submenu),
        ("shell::menus_docx_no_duplicate_labels", menus_docx_no_duplicate_labels),
        ("shell::menus_xlsx_no_duplicate_labels", menus_xlsx_no_duplicate_labels),
        ("shell::menus_pptx_no_duplicate_labels", menus_pptx_no_duplicate_labels),
        ("shell::menus_pptx_selected_no_duplicate_labels", menus_pptx_selected_no_duplicate_labels),
    ]
}

fn is_blank(entries: &[MenuEntry]) -> bool {
    entries.iter().all(|e| matches!(e, MenuEntry::Separator))
}

/// The menus the user opens: the bar's, the coloured tabs of the selection and the Draw button's (K0283: the layout's table makes them;
/// `menus()` is the list of the registered commands, which nothing draws as it is).
fn drawn_menus(e: &crate::editor::BaseEditor) -> Vec<Vec<MenuEntry>> {
    let bar = e.menu_bar_all();
    let mut menus: Vec<Vec<MenuEntry>> = bar.statics.menus.into_iter().map(|(_, entries)| entries).collect();
    menus.extend(bar.contexts.into_iter().map(|(_, entries)| entries));
    menus.push(bar.draw);
    menus
}

/// The ids of the submenus that have a line, in `entries`.
fn filled_ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
    for entry in entries {
        if let MenuEntry::Submenu(sub) = entry {
            if !is_blank(&sub.items) {
                out.push(sub.id);
            }
            filled_ids(&sub.items, out);
        }
    }
}

/// The ids of the submenus with nothing in them, in `entries`.
fn empty_ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
    for entry in entries {
        if let MenuEntry::Submenu(sub) = entry {
            if is_blank(&sub.items) {
                out.push(sub.id);
            }
            empty_ids(&sub.items, out);
        }
    }
}

fn toolbar_menus(items: Vec<ToolItem>) -> Vec<Vec<MenuEntry>> {
    items
        .into_iter()
        .filter_map(|item| match item {
            ToolItem::Button(b) => b.menu,
            ToolItem::Select { menu, .. } => Some(menu),
            _ => None,
        })
        .collect()
}

/// The submenus `items` of the table name: the words' keys of the groups, the ids of the others.
fn table_submenus(items: &[LayoutItem], out: &mut Vec<&'static str>) {
    for item in items {
        if let LayoutItem::Sub { id, label_key, items, .. } = item {
            out.push(id.unwrap_or(label_key));
            table_submenus(items, out);
        }
    }
}

/// Check the open document's menus: `what` names the state.
fn check(s: &mut Scenario, what: &str) {
    let (named, shown, tools, filled) = s.with(|e, _| {
        let mut named = Vec::new();
        for (menu, extra, _) in bar_specs(e.kind(), e.document_bar_slots()) {
            table_submenus(menu.items, &mut named);
            table_submenus(extra, &mut named);
        }
        let shown_tabs: Vec<_> = e.menu_bar_all().contexts.into_iter().map(|(id, _)| id).collect();
        for tab in layout_context(e.kind()).iter().filter(|tab| shown_tabs.contains(&tab.id)) {
            table_submenus(tab.items, &mut named);
        }
        let mut shown = Vec::new();
        for (_, entries) in &e.menus().menus {
            empty_ids(entries, &mut shown);
        }
        let mut filled = Vec::new();
        for entries in &drawn_menus(e) {
            empty_ids(entries, &mut shown);
            filled_ids(entries, &mut filled);
        }
        let (mut tools, mut raw_tools) = (Vec::new(), Vec::new());
        for menu in toolbar_menus(e.toolbar_items()) {
            empty_ids(&menu, &mut raw_tools);
            empty_ids(&crate::chrome::prune_entries(menu), &mut tools);
        }
        named.extend(raw_tools);
        (named, shown, tools, filled)
    });
    assert!(shown.is_empty(), "{what}: the menu bar draws empty submenus {shown:?}");
    assert!(tools.is_empty(), "{what}: a toolbar drop-down draws empty submenus {tools:?}");
    assert!(named.len() > 20, "{what}: the table's submenus are read ({})", named.len());
    let unmade: Vec<_> = named.iter().filter(|id| !filled.contains(id)).collect();
    assert!(unmade.is_empty(), "{what}: submenus of the table with nothing in them, which the menus leave out: {unmade:?}");
}

fn menus_docx_no_empty_submenu() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    check(&mut s, "docx");
}

fn menus_xlsx_no_empty_submenu() {
    let mut s = Scenario::open("test/editing/xlsx-compatibility-v1.xlsx");
    check(&mut s, "xlsx");
}

fn menus_pptx_no_empty_submenu() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    check(&mut s, "pptx, nothing selected");
}

/// Text, a picture, a chart, a table, and two shapes together selected.
fn menus_pptx_selected_no_empty_submenu() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    let kinds: [(&str, fn(&ShapeKind) -> bool); 4] = [
        ("text", |k| matches!(k, ShapeKind::Auto(a) if a.text.is_some())),
        ("picture", |k| matches!(k, ShapeKind::Picture(_))),
        ("chart", |k| matches!(k, ShapeKind::Chart(_))),
        ("table", |k| matches!(k, ShapeKind::Table(_))),
    ];
    for (name, is_kind) in kinds {
        let found = s.with(|e, _| e.presentation().slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| is_kind(&sh.kind)).map(|j| (i + 1, j))));
        let Some((page, shape)) = found else {
            eprintln!("menus: no {name} in the file");
            continue;
        };
        s.page(page);
        s.click_shape(shape);
        check(&mut s, &format!("pptx, a {name} selected"));
    }
    s.key("cmd-a");
    check(&mut s, "pptx, everything selected");
}

/// Items of the menu bar that are shown but do nothing: no handler (the menu draws them greyed for good), not disabled by
/// the state. A menu item shown with a shortcut that is not bound is the same kind of fault (⌘⌥F of 脚注 was). The ids in the lists are the
/// ones known not to be made yet (take one out when it is); a new one fails the scenario. How to find them in another format: open a
/// file of it, list `e.menus().menus` with `dead_items`, and put what is not made into the list (2026-10-19).
const DOCX_DEAD: &[&str] = &["file.export.svg", "file.language", "edit.duplicate", "insert.video", "insert.audio", "format.options", "help.help", "help.shortcuts"];

fn dead_items(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(i) if i.handler.is_none() && !i.disabled => out.push(i.id),
            MenuEntry::Submenu(sub) => dead_items(&sub.items, out),
            _ => {}
        }
    }
}

fn check_dead(s: &mut Scenario, what: &str, known: &[&str]) {
    let dead = s.with(|e, _| {
        let mut out = Vec::new();
        for (_, entries) in &e.menus().menus {
            dead_items(entries, &mut out);
        }
        out
    });
    let new: Vec<_> = dead.iter().filter(|id| !known.contains(id)).collect();
    assert!(new.is_empty(), "{what}: menu items shown but with no handler (make them, or list them as not made): {new:?}");
    let made: Vec<_> = known.iter().filter(|id| !dead.contains(id)).collect();
    assert!(made.is_empty(), "{what}: these items work now, take them out of the list: {made:?}");
}

fn menus_docx_no_dead_items() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    check_dead(&mut s, "docx", DOCX_DEAD);
}

/// xlsx: the items not made yet (2026-10-19; the rest were connected: 書式に合わせて貼り付け, 書式のコピーと貼り付け, 保護, 区切り位置,
/// ユーザー補助). The scenario fails for a new one, and for one that works now (take it out).
const XLSX_DEAD: &[&str] = &["file.export.svg", "file.language", "edit.duplicate", "insert.video", "insert.audio", "insert.equation", "help.help", "help.shortcuts"];

/// pptx: not checked yet (the list is for its owner to go through: many are handled by other means, such as a selection's
/// context menu); the list is written to `target/menus-dead-<format>.txt`.
fn menus_xlsx_no_dead_items() {
    let mut s = Scenario::open("test/editing/xlsx-compatibility-v1.xlsx");
    check_dead(&mut s, "xlsx", XLSX_DEAD);
}

/// Items of the pptx menus that are made in no state: the intersection of the dead items of nothing selected, a text shape
/// selected, text being edited, a picture, a chart, a table, and everything selected (an item that only a selection connects is
/// not dead). Not made yet; take an id out of the list when it is.
const PPTX_DEAD: &[&str] = &["file.export.svg", "file.language", "help.help", "help.shortcuts"];
/// Items only a state this check does not reach connects: an animation chosen in the animation pane, a vertex selected while the edit
/// points are on, a character format copied.
const PPTX_STATE_ONLY: &[&str] = &["pptx.animation.options-dialog", "pptx.edit-points.smooth", "pptx.edit-points.straight", "pptx.edit-points.corner", "edit.paste-format"];

fn menus_pptx_no_dead_items() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    let dead_now = |s: &mut Scenario| {
        s.with(|e, _| {
            let mut out = Vec::new();
            for (_, entries) in &e.menus().menus {
                dead_items(entries, &mut out);
            }
            out
        })
    };
    let mut states: Vec<(String, Vec<&'static str>)> = vec![("nothing selected".into(), dead_now(&mut s))];
    let kinds: [(&str, fn(&ShapeKind) -> bool); 4] = [
        ("text", |k| matches!(k, ShapeKind::Auto(a) if a.text.is_some())),
        ("picture", |k| matches!(k, ShapeKind::Picture(_))),
        ("chart", |k| matches!(k, ShapeKind::Chart(_))),
        ("table", |k| matches!(k, ShapeKind::Table(_))),
    ];
    for (name, is_kind) in kinds {
        let found = s.with(|e, _| e.presentation().slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| is_kind(&sh.kind)).map(|j| (i + 1, j))));
        let Some((page, shape)) = found else { continue };
        s.page(page);
        s.click_shape(shape);
        states.push((format!("a {name} selected"), dead_now(&mut s)));
        if name == "text" {
            s.double_click_shape(shape);
            states.push(("text being edited".into(), dead_now(&mut s)));
            s.key("escape");
            s.key("escape");
        }
    }
    // A shape with its edit points on (the smooth, straight and corner items).
    let auto = s.with(|e, _| e.presentation().slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| matches!(&sh.kind, ShapeKind::Auto(a) if a.text.is_none())).map(|j| (i + 1, j))));
    if let Some((page, shape)) = auto {
        s.page(page);
        s.click_shape(shape);
        let editable = s.with(|e, _| e.menus().find_mut("pptx.edit-points").is_some_and(|i| i.enabled()));
        if editable {
            s.menu("pptx.edit-points");
            states.push(("edit points".into(), dead_now(&mut s)));
            s.key("escape");
        }
    }
    s.key("cmd-a");
    states.push(("everything selected".into(), dead_now(&mut s)));
    // Two shapes grouped, the group selected.
    let grouped = s.with(|e, _| e.menus().find_mut("pptx.group").is_some_and(|i| i.enabled()));
    if grouped {
        s.menu("pptx.group");
        states.push(("a group selected".into(), dead_now(&mut s)));
    }
    // A SmartArt graphic made here (inserted, so selected).
    let insert_item = s.with(|e, _| e.menus().find_mut("pptx.insert.smartart.process").is_some_and(|i| i.enabled()));
    if insert_item {
        s.menu("pptx.insert.smartart.process");
        states.push(("a SmartArt graphic inserted".into(), dead_now(&mut s)));
    }
    // A SmartArt graphic of a file selected (the first scenario goes first: one scenario at a time).
    drop(s);
    let mut smart = Scenario::open("test/editing/pptx-smartart.pptx");
    let graphic = smart.with(|e, _| e.slide().shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram))));
    if let Some(graphic) = graphic {
        smart.click_shape(graphic);
        states.push(("a SmartArt graphic selected".into(), dead_now(&mut smart)));
        // One of its shapes (its items), as the SmartArt items of the menus work on.
        let part = smart.with(|e, _| e.slide().attached.get(&e.slide().shapes[graphic].id).and_then(|p| p.first().copied()));
        if let Some(part) = part {
            smart.update(|e, _, _| e.set_selection(vec![part]));
            states.push(("an item of a SmartArt graphic selected".into(), dead_now(&mut smart)));
        }
    }
    // Dead in every state.
    let mut never: Vec<&'static str> = states[0].1.clone();
    never.retain(|id| !PPTX_STATE_ONLY.contains(id));
    for (_, dead) in &states[1..] {
        never.retain(|id| dead.contains(id));
    }
    let mut report = String::new();
    for (what, dead) in &states {
        report.push_str(&format!("{what}: {}\n", dead.len()));
    }
    let _ = std::fs::write(crate::scenario::repo_root().join("target/menus-dead-pptx.txt"), format!("{report}\nnever made: {never:?}\nper state:\n{states:?}\n"));
    let new: Vec<_> = never.iter().filter(|id| !PPTX_DEAD.contains(id)).collect();
    assert!(new.is_empty(), "pptx: menu items shown but with no handler in any state (make them, or list them as not made): {new:?}");
    let made: Vec<_> = PPTX_DEAD.iter().filter(|id| !never.contains(id)).collect();
    assert!(made.is_empty(), "pptx: these items work now, take them out of the list: {made:?}");
}

/// Two entries of one list (a menu or a submenu) that show the same name: the user cannot tell them apart. Items of one id
/// repeated with their own names (the list of custom shows, the layouts) are told apart by their names, so they are not counted
/// unless the names are the same too. The same name in two lists (なし, 左揃え) is not counted: each sits under its own heading.
/// The pairs in the lists are known ones; a new pair fails the scenario (2026-11-04).
/// Looked at on 2026-11-04: the same command in two forms was merged into one, and two commands of one name were given
/// the names Office gives them (コントロールのグループ化 and グループ化 of shapes, the picture control's and the gallery's
/// reset, the PivotTable's グループ解除). What is left is only what is told apart by a heading: the animations of an
/// effect's entrance and exit. A new pair must be told apart by its name, not listed here.
const SAME_LABEL: &[(&str, &str)] = &[
    ("add.pptx.animation.in.fade", "add.pptx.animation.out.fade"),
    ("add.pptx.animation.in.wipe", "add.pptx.animation.out.wipe"),
    ("add.pptx.animation.in.zoom", "add.pptx.animation.out.zoom"),
    // The design's Animations menu names both the entrance class and the start timing 開始 (two submenus of two menus of the bar).
    ("pptx.animation.entrance", "pptx.animation.start"),
    // Excel's View > ウィンドウ枠の固定 > ウィンドウ枠の固定 (the design names the first line of the submenu as its parent): the old command
    // `xlsx.freeze-panes` and the layout's `xlsx.freeze-at-selection` run the same function, and the old construction lists both.
    ("xlsx.freeze-panes", "xlsx.freeze-at-selection"),
];

fn sibling_labels(entries: &[MenuEntry], found: &mut Vec<(String, &'static str, &'static str)>, total: &mut usize) {
    let mut seen: Vec<(String, &'static str)> = Vec::new();
    for entry in entries {
        let (label, id) = match entry {
            MenuEntry::Item(i) => (i.label.to_string(), i.id),
            MenuEntry::Submenu(sub) => (sub.label.to_string(), sub.id),
            _ => continue,
        };
        *total += 1;
        for (label2, id2) in &seen {
            if *label2 == label {
                found.push((label.clone(), id2, id));
            }
        }
        seen.push((label, id));
        if let MenuEntry::Submenu(sub) = entry {
            sibling_labels(&sub.items, found, total);
        }
    }
}

fn check_labels(s: &mut Scenario, what: &str) {
    let (found, total) = s.with(|e, _| {
        let (mut found, mut total) = (Vec::new(), 0);
        for entries in &drawn_menus(e) {
            sibling_labels(entries, &mut found, &mut total);
        }
        // The submenus as they are registered too: a button of the toolbar opens them. The top of that list is no menu (K0283): the
        // table picks a command from it by its id, and `k0283-first-entry-golden` holds the ids registered more than once.
        for (_, entries) in &e.menus().menus {
            for entry in entries {
                if let MenuEntry::Submenu(sub) = entry {
                    sibling_labels(&sub.items, &mut found, &mut total);
                }
            }
        }
        (found, total)
    });
    eprintln!("{what}: {total} entries, same names in one list: {found:?}");
    let unknown: Vec<_> = found.iter().filter(|(_, a, b)| !SAME_LABEL.contains(&(*a, *b)) && !SAME_LABEL.contains(&(*b, *a))).collect();
    assert!(unknown.is_empty(), "{what}: two entries of one list with the same name (rename one, or list the pair): {unknown:?}");
}

fn menus_docx_no_duplicate_labels() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    check_labels(&mut s, "docx");
}

fn menus_xlsx_no_duplicate_labels() {
    let mut s = Scenario::open("test/editing/xlsx-compatibility-v1.xlsx");
    check_labels(&mut s, "xlsx");
}

fn menus_pptx_no_duplicate_labels() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    check_labels(&mut s, "pptx, nothing selected");
}

fn menus_pptx_selected_no_duplicate_labels() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.key("cmd-a");
    check_labels(&mut s, "pptx, everything selected");
}
