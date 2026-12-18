// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0202 (design `tasks/doc/test-design/K0202.md`; the numbers V1… are that document's): the drawing screen (.vsdx) has only ファイル, 編集, ウィンドウ and ヘルプ in its menu bar, in that order; the
//! four keep their lines (ページ設定 in ファイル, 元に戻す in 編集), the keys of the menus that went still work, and the other screens keep their menus.
use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all: Vec<(&'static str, fn())> = vec![
        ("shell::k0202_v4_the_other_screens_keep_their_menus", v4_other_screens),
        ("shell::k0202_v1_a_new_drawing_has_file_edit_window_help_only", v1_new_drawing),
        ("shell::k0202_v2_a_drawing_opened_from_its_file_has_the_same_four", v2_opened_drawing),
        ("shell::k0202_v3_the_four_menus_keep_their_lines", v3_lines_kept),
        ("shell::k0202_v5_the_zoom_key_still_works_on_the_drawing", v5_zoom_key),
        ("shell::k0202_v8_cmd_z_undoes_on_the_drawing", v8_undo_key),
        ("shell::k0202_v7_the_command_search_has_only_the_drawings_commands", v7_search),
    ];
    // V9 opens a Visio drawing that is fetched by `scripts/test-data/fetch-vsdx-samples.sh`: listed only where it is.
    if crate::shell::scenario::repo_root().join(VISIO_DRAWING).exists() {
        all.push(("shell::k0202_v9_a_visio_drawing_opened_from_its_file_has_the_same_four", v9_visio_drawing));
    }
    all
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const VISIO_DRAWING: &str = "test/vsdx-samples/01-basic-flowchart.vsdx";

const FOUR: [MenuId; 4] = [MenuId::File, MenuId::Edit, MenuId::Window, MenuId::Help];
/// K0230 Q1-B / RV2: editable drawings add 挿入 (containing 画像 > ファイルから…) between 編集 and ウィンドウ.
const FIVE_EDITABLE: [MenuId; 5] = [MenuId::File, MenuId::Edit, MenuId::Insert, MenuId::Window, MenuId::Help];

fn new_drawing() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.settle();
    s
}

fn bar(s: &mut Scenario) -> Vec<MenuId> {
    s.with(|e, _| e.menu_bar_menus().menus.iter().map(|(id, _)| *id).collect())
}

fn ids_in(entries: &[MenuEntry], out: &mut Vec<String>) {
    for e in entries {
        match e {
            MenuEntry::Item(i) => out.push(i.id.to_string()),
            MenuEntry::Submenu(sub) => ids_in(&sub.items, out),
            _ => {}
        }
    }
}

fn acting_ids(entries: &[MenuEntry], out: &mut Vec<String>) {
    for e in entries {
        match e {
            MenuEntry::Item(i) if i.handler.is_some() && !i.disabled && i.id != "help.search" => out.push(i.id.to_string()),
            MenuEntry::Submenu(sub) => acting_ids(&sub.items, out),
            _ => {}
        }
    }
}

fn lines_of(s: &mut Scenario, menu: MenuId) -> Vec<String> {
    s.with(|e, _| {
        let mut out = Vec::new();
        if let Some((_, entries)) = e.menu_bar_menus().menus.into_iter().find(|(id, _)| *id == menu) {
            ids_in(&entries, &mut out);
        }
        out
    })
}

/// V1: a new drawing's menu bar is ファイル, 編集, 挿入 (K0230 RV2), ウィンドウ, ヘルプ, in that order, and nothing else; in a wide and a narrow window alike.
fn v1_new_drawing() {
    let mut s = new_drawing();
    for width in [1400., 700.] {
        s.size(width, 800.);
        assert_eq!(bar(&mut s), FIVE_EDITABLE, "width {width}: the five editable drawing menus only");
    }
}

/// V2: a drawing saved and opened again (from its file) has the same five (with a shape on it, the one just placed being selected: no menu of the shape comes back).
fn v2_opened_drawing() {
    let mut s = new_drawing();
    s.update(|e, _, cx| ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-process", cx));
    s.save_as("k0202.vsdx");
    s.reload_saved();
    assert_eq!(s.with(|e, _| e.format.kind()), Kind::Diagram, "setup: it opens for editing");
    assert_eq!(bar(&mut s), FIVE_EDITABLE, "the opened drawing");
    s.update(|e, _, cx| ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-decision", cx));
    assert_eq!(bar(&mut s), FIVE_EDITABLE, "with the shape just placed selected");
}

/// V3: the menus keep what they had: ファイル has ページ設定 (`file.page-setup`), 挿入 has 画像 > ファイルから… (`vsdx.picture.file`, K0230 RV2); 編集, ウィンドウ, ヘルプ are not empty.
fn v3_lines_kept() {
    let mut s = new_drawing();
    let file = lines_of(&mut s, MenuId::File);
    assert!(file.iter().any(|i| i == "file.page-setup"), "ファイル keeps ページ設定: {file:?}");
    assert!(file.iter().any(|i| i.contains("save")), "ファイル keeps save: {file:?}");
    let insert = lines_of(&mut s, MenuId::Insert);
    assert_eq!(insert, vec!["vsdx.picture.file"], "挿入 has only 画像 > ファイルから…: {insert:?}");
    for menu in [MenuId::Edit, MenuId::Window, MenuId::Help] {
        assert!(!lines_of(&mut s, menu).is_empty(), "{menu:?} has its lines");
    }
}

/// V4 (regression): the document, sheet and slide screens keep more menus than the four (挿入 among them).
fn v4_other_screens() {
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        let menus = bar(&mut s);
        assert!(menus.len() > 4 && menus.contains(&MenuId::Insert), "{file}: its menus stay: {menus:?}");
    }
}

/// V5: a key whose command was in a menu that goes (表示's zoom) still works on the drawing (the keys do not hang on the menu bar).
fn v5_zoom_key() {
    let mut s = new_drawing();
    s.update(|e, window, cx| e.set_zoom(Some(1.0), window, cx));
    s.key("cmd-=");
    let zoom = s.with(|e, _| e.zoom);
    assert!(zoom.is_some_and(|z| z > 1.0), "the zoom key zooms in: {zoom:?}");
}

/// V8: the keys of the app's table reach the drawing window: ⌘Z takes back the shape just placed, and ⌘⇧Z puts it back (the drawing's window had no element holding the keyboard, so none of them acted).
fn v8_undo_key() {
    let mut s = new_drawing();
    s.update(|e, _, cx| ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-process", cx));
    let n = |s: &mut Scenario| s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.len());
    assert_eq!(n(&mut s), 1, "setup");
    s.key("cmd-z");
    assert_eq!(n(&mut s), 0, "⌘Z takes it back");
    s.key("cmd-shift-z");
    assert_eq!(n(&mut s), 1, "⌘⇧Z puts it back");
}

/// V7 (the commander's answer 4, 2026-12-08): the command search of the drawing has the commands that work there (every line of the four menus, and the screen's own: the zoom), and none of the commands
/// of the document screen only (参考資料, 差し込み文書, レイアウト, デザイン, as the document screen's menu bar has them).
fn v7_search() {
    let mut doc = Scenario::open("test/editing/docx-report.docx");
    let doc_only: Vec<String> = doc.with(|e, _| {
        let mut out = Vec::new();
        for (id, entries) in e.menu_bar_menus().menus {
            if matches!(id, MenuId::References | MenuId::Mailings | MenuId::Layout | MenuId::Design) {
                ids_in(&entries, &mut out);
            }
        }
        out
    });
    assert!(!doc_only.is_empty(), "setup: the document screen has those menus");
    // Only one scenario window may be alive at a time.
    drop(doc);
    let mut s = new_drawing();
    // The lines that act now: the search leaves out a line with no action or a greyed one (元に戻す with nothing to undo, a "planned" line), and 検索 itself, as it does on every screen.
    let mut four = Vec::new();
    for menu in FIVE_EDITABLE {
        four.extend(s.with(|e, _| {
            let mut out = Vec::new();
            if let Some((_, entries)) = e.menu_bar_menus().menus.into_iter().find(|(id, _)| *id == menu) {
                acting_ids(&entries, &mut out);
            }
            out
        }));
    }
    let search: Vec<String> = s.with(|e, _| e.command_search_items().into_iter().map(|i| i.id.to_string()).collect());
    let missing: Vec<&String> = four.iter().filter(|id| !search.contains(id)).collect();
    assert!(missing.is_empty(), "the four menus' lines are searched: missing {missing:?}");
    assert!(search.iter().any(|id| id.contains("zoom")), "the zoom is searched: {search:?}");
    let wrong: Vec<&String> = search.iter().filter(|id| doc_only.contains(id) && !four.contains(id)).collect();
    assert!(wrong.is_empty(), "no command of the document screen only: {wrong:?}");
}

/// V9 (R7): a Visio drawing opened from its file (the preview screen, `Kind::Pdf`) has the same four menus; a PDF, which shares that screen, keeps its menus.
fn v9_visio_drawing() {
    let mut s = Scenario::open(VISIO_DRAWING);
    assert_eq!(s.with(|e, _| e.format.kind()), Kind::Pdf, "setup: Visio's drawing opens in the preview screen");
    for width in [1400., 700.] {
        s.size(width, 800.);
        assert_eq!(bar(&mut s), FOUR, "width {width}: the four menus only");
    }
    drop(s);
    let mut pdf = Scenario::open("test/editing/xlsb-sales.pdf");
    let menus = bar(&mut pdf);
    assert!(menus.len() > 4 && menus.contains(&MenuId::Insert), "a PDF keeps its menus: {menus:?}");
}
