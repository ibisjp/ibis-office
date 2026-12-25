// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0151 (design: `tasks/doc/test-design/K0151-table-borders-sidebar.md`, the numbers are that document's): 線種と網かけ, the sidebar of a
//! table's and a paragraph's borders and shading. The truth is this PC's Word: `scripts/corpus/k0151_word_truth.ps1` made each document of
//! `test/fixtures/office-truth/k0151/` from `k0151-base.docx` with one operation through COM; the same operation made through the panel,
//! saved and read back, must give the borders and the fill Word's document gives.

use super::scenarios::DocSteps;
use crate::borders_shading::{Edge, Scope, Setting, BOTTOM, COMMAND, DIAGONAL_DOWN, DIAGONAL_UP, INSIDE_H, INSIDE_V, LEFT, RIGHT, TOP};
use crate::ext::*;
use crate::shell::chrome::MenuEntry;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, BorderStyle, FlowBorder, FlowDocument, FlowPos, FlowTable, Rgb};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0151_t1_t2_t3_t4_t5_the_entries_open_the_panel", t1_t5_entries),
        ("docx::k0151_t9_every_entry_takes_the_one_way", t9_one_way),
        ("docx::k0151_t10_a_second_opening_reads_the_selection_again", t10_open_twice),
        ("docx::k0151_t11_t12_settings_by_scope_are_what_word_writes", t11_settings_by_scope),
        ("docx::k0151_t12_each_edge_alone_on_and_off", t12_custom_edges),
        ("docx::k0151_t19_a_recorded_change_keeps_the_borders_before", t19_tracked),
        ("docx::k0151_t13_the_widths_each_style_takes_are_words", t13_widths),
        ("docx::k0151_t14_t15_t17_colors_fills_and_special_tables_are_what_word_writes", t14_t15_t17_more),
        ("docx::k0151_t16_the_panel_shows_the_selections_borders", t16_reflects),
        ("docx::k0151_t18_one_apply_is_one_undo_step", t18_undo),
        ("docx::k0151_t21_the_panel_follows_edits_and_closes_with_esc", t21_lifecycle),
        ("docx::k0151_t22_saved_and_read_again_the_same", t22_save_reopen),
        ("docx::k0151_t27_more_colours_is_a_child_of_the_panel", t27_more_colours),
        ("docx::k0151_t28_t32_the_panel_fits_wide_narrow_dark_and_200", t28_t32_fits),
        ("docx::k0151_t33_names_and_words", t33_names),
        ("docx::k0151_t34_one_list_of_line_styles", t34_one_list),
        ("docx::k0151_t20_outside_a_table_the_paragraphs_only", t20_outside),
        ("docx::k0151_t29_phone_touch", t29_phone_touch),
        ("docx::k0151_t35_the_style_options_of_a_table_without_a_style", t35_options_without_a_style),
    ]
}

const DIR: &str = "test/fixtures/office-truth/k0151";

fn base() -> Scenario {
    // K0223: リアルタイム更新 is on by default; these scenarios are of 適用 (one undo step per press), so it is off here.
    crate::shell::settings::set(crate::borders_shading::LIVE_UPDATE_KEY, "0");
    let mut s = Scenario::open(&format!("{DIR}/k0151-base.docx"));
    s.size(1200., 900.);
    s
}

/// The body's tables, in order (`n` from 1, as `k0151_xml.py` counts them), and the first table of the first cell of table 5.
fn table(doc: &FlowDocument, n: usize) -> FlowTable {
    let tables: Vec<&FlowTable> = doc.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect();
    if n == 6 {
        let outer = tables[4];
        return outer.rows[0].cells[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None }).expect("the nested table");
    }
    tables[n - 1].clone()
}

fn cell_paragraph(doc: &FlowDocument, n: usize, r: usize, c: usize) -> u32 {
    match table(doc, n).rows[r].cells[c].blocks.first() {
        Some(Block::Paragraph(p)) => p.id,
        _ => panic!("a paragraph in the cell"),
    }
}

/// The caret in a cell of table `n`.
fn caret_in(s: &mut Scenario, n: usize, r: usize, c: usize) {
    let doc = s.document();
    let id = cell_paragraph(&doc, n, r, c);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
}

/// A selection from cell (r0, c0) to cell (r1, c1) of table `n`.
fn select(s: &mut Scenario, n: usize, (r0, c0): (usize, usize), (r1, c1): (usize, usize)) {
    let doc = s.document();
    let (a, b) = (cell_paragraph(&doc, n, r0, c0), cell_paragraph(&doc, n, r1, c1));
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(a, 0), false, cx);
        e.set_caret(FlowPos::new(b, 0), true, cx);
    });
    s.settle();
}

fn open_panel(s: &mut Scenario) {
    s.menu(COMMAND);
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "the panel is open");
}

fn panel<T>(s: &mut Scenario, f: impl FnOnce(&crate::borders_shading::BordersShadingState) -> T) -> T {
    s.with(|e, _| f(e.doc_state().and_then(|d| d.borders_shading.as_ref()).expect("the panel")))
}

fn apply(s: &mut Scenario) {
    s.update(|e, w, cx| e.apply_borders_shading(w, cx));
    s.settle();
}

/// The panel opened on the selection, `scope` and `setting` chosen (指定: the top and the inside horizontal lines, as the truth's
/// `custom`), applied.
fn set(s: &mut Scenario, scope: Scope, setting: &str) {
    open_panel(s);
    s.update(|e, _, cx| e.choose_borders_scope(scope, cx));
    match setting {
        "none" => s.update(|e, _, cx| e.choose_borders_setting(Setting::None, cx)),
        "box" => s.update(|e, _, cx| e.choose_borders_setting(Setting::Box, cx)),
        "all" => s.update(|e, _, cx| e.choose_borders_setting(Setting::All, cx)),
        "grid" => s.update(|e, _, cx| e.choose_borders_setting(Setting::Grid, cx)),
        "grid-wide" => s.update(|e, _, cx| {
            e.choose_borders_width(18, cx);
            e.choose_borders_setting(Setting::Grid, cx);
        }),
        "custom" => s.update(|e, _, cx| {
            e.choose_borders_setting(Setting::None, cx);
            e.toggle_borders_edge(TOP, cx);
            e.toggle_borders_edge(INSIDE_H, cx);
        }),
        other => panic!("{other}"),
    }
    apply(s);
}

/// What a table's look is made of: each cell's borders as drawn, its diagonals and fill, and each of its paragraphs' borders and fill.
type Look = Vec<(usize, usize, [Option<FlowBorder>; 4], [Option<FlowBorder>; 2], Option<Rgb>, Vec<([Option<FlowBorder>; 4], Option<FlowBorder>, Option<Rgb>)>)>;

fn look(doc: &FlowDocument, n: usize) -> Look {
    let t = table(doc, n);
    let mut out = Vec::new();
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let paragraphs = cell.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.borders, p.border_between, p.shading)) } else { None }).collect();
            out.push((r, c, cell.borders, cell.diagonals, cell.shading, paragraphs));
        }
    }
    out
}

/// Word's document `name`, read as a file is read (not in a second Scenario: one is alive at a time).
fn word_document(name: &str) -> FlowDocument {
    let data = std::fs::read(crate::shell::scenario::repo_root().join(format!("{DIR}/{name}.docx"))).expect("Word's document");
    ibis_formats::read_docx(&data).expect("read").flow.as_deref().expect("a document").clone()
}

/// The look of table `n` (and the first body paragraph's borders and fill) in Word's document `name` and in ours, saved and read back.
fn same_as_word(s: &mut Scenario, name: &str, tables: &[usize]) -> Result<(), String> {
    let saved = s.save_as(&format!("test-k0151-{name}.docx"));
    // (A copy for T23: `scripts/corpus/k0151_word_truth.ps1 -CheckDir target/k0151-ours` has Word read it back.)
    let ours_dir = crate::shell::scenario::repo_root().join("target/k0151-ours");
    let _ = std::fs::create_dir_all(&ours_dir);
    let _ = std::fs::copy(&saved, ours_dir.join(format!("{name}.docx")));
    s.reload_saved();
    let ours = s.document();
    let word = word_document(name);
    for &n in tables {
        let (a, b) = (look(&ours, n), look(&word, n));
        if a != b {
            let diff: Vec<_> = a.iter().zip(&b).filter(|(x, y)| x != y).map(|(x, y)| format!("cell {},{}: ours {:?} / Word {:?}", x.0, x.1, (x.2, x.3, x.4, &x.5), (y.2, y.3, y.4, &y.5))).take(3).collect();
            return Err(format!("{name}: table {n}: {}", diff.join("; ")));
        }
    }
    let first = |d: &FlowDocument| d.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some((p.borders, p.border_between, p.shading)) } else { None });
    if first(&ours) != first(&word) {
        return Err(format!("{name}: the first paragraph: ours {:?} / Word {:?}", first(&ours), first(&word)));
    }
    Ok(())
}

/// T1-T5 (R1-R3): the table design menu's first line, the right-click menu's first line (in a merged cell, a nested table, the repeated
/// heading row too), the last line of the toolbar's cell borders list and of the table menu: 線種と網かけ, and each opens the panel.
fn t1_t5_entries() {
    use crate::shell::menu_context::ContextMenu;
    let first_item = |entries: &[MenuEntry]| entries.iter().find_map(|e| if let MenuEntry::Item(i) = e { Some(i.clone()) } else { None });
    let last_item = |entries: &[MenuEntry]| entries.iter().rev().find_map(|e| if let MenuEntry::Item(i) = e { Some(i.clone()) } else { None });
    let mut s = base();
    caret_in(&mut s, 1, 1, 1);
    // T1: the table design menu of the menu bar.
    let bar = s.with(|e, _| e.menu_bar_all());
    let design = bar.contexts.iter().find(|(c, _)| *c == ContextMenu::TableDesign).map(|(_, items)| items.clone()).expect("T1: the table design menu is on the bar in a table");
    let item = first_item(&design).expect("T1: a line");
    assert_eq!(item.id, COMMAND, "T1: the first line of the table design menu");
    assert!(!item.disabled, "T1: enabled");
    let handler = item.handler.clone().expect("T1: a handler");
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some()) && e.sidebar_open), "T1: the panel is open in the sidebar");
    assert_eq!(panel(&mut s, |p| p.scope), Scope::Cell, "T1: in a cell, the panel is for the cell");
    s.update(|e, w, cx| {
        if let Some(d) = e.doc_state_mut() {
            d.borders_shading = None;
        }
        e.close_right_pane(w, cx);
    });
    // T2: the right-click menu's first line.
    let popup = s.with(|e, _| e.doc_body_popup_entries());
    let item = first_item(&popup).expect("T2: a line");
    assert_eq!(item.id, COMMAND, "T2: the first line of a table's right-click menu");
    let handler = item.handler.clone().expect("T2: a handler");
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T2: the panel is open");
    // T3: a merged cell (table 3), a nested table (the table in table 5's first cell), the heading row of the long table (table 4).
    for (what, n, r, c) in [("a merged cell", 3, 0, 0), ("a nested table", 6, 0, 0), ("the repeated heading row", 4, 0, 0), ("the long table's last row", 4, 39, 0)] {
        caret_in(&mut s, n, r, c);
        let popup = s.with(|e, _| e.doc_body_popup_entries());
        assert_eq!(first_item(&popup).map(|i| i.id), Some(COMMAND), "T3: {what}: the first line");
    }
    // Outside a table: not in the right-click menu (D2: it is in the paragraph borders list).
    let doc = s.document();
    let p = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).expect("P");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p, 0), false, cx));
    s.settle();
    let popup = s.with(|e, _| e.doc_body_popup_entries());
    assert!(first_item(&popup).is_some_and(|i| i.id != COMMAND), "T2: not the first line outside a table");
    let paragraph_list = s.with(|e, _| crate::paragraph_decorations::menu(e));
    let item = last_item(&paragraph_list).expect("D2: a line");
    assert_eq!(item.id, COMMAND, "D2: the paragraph borders list's last line");
    assert!(!item.disabled, "D2: enabled outside a table");
    // T4: the cell borders list of the toolbar; T5: the table menu (it holds that list).
    caret_in(&mut s, 1, 0, 0);
    let list = s.with(|e, _| crate::cell_borders::menu(e));
    assert_eq!(last_item(&list).map(|i| i.id), Some(COMMAND), "T4: the last line of the cell borders list");
    let (_, reg) = s.with(|e, _| e.menu_bar_menus_and_registry());
    assert!(matches!(reg.entry(COMMAND), Some(MenuEntry::Item(_))), "T5/T6/T8: a command of the screen (the toolbar's, the quick access toolbar's and the keys' list)");
}

/// T9: every entry's line is made by `borders_shading::menu_item` (one handler, `open_borders_shading`), and the layouts name the one command.
fn t9_one_way() {
    let sources = [
        ("cell_borders.rs", include_str!("../cell_borders.rs")),
        ("paragraph_decorations.rs", include_str!("../paragraph_decorations.rs")),
    ];
    for (name, text) in sources {
        assert!(text.contains("borders_shading::menu_item(editor)"), "T9: {name} makes its line with menu_item");
    }
    let module = include_str!("../borders_shading.rs");
    assert_eq!(module.matches("open_borders_shading(w, cx)").count(), 1, "T9: one handler opens the panel");
    // (The menus are made from these files by the shell's build script, K0283.)
    let menus = include_str!("../../../ibis-office-shell/menu-layout/contexts.tsv");
    for menu in ["ctx:doc:TableDesign", "popup:doc-body-table-first"] {
        let named = menus.lines().map(|l| l.split('\t').collect::<Vec<_>>()).any(|f| f.first() == Some(&menu) && f.get(2) == Some(&"cmd") && f.get(3) == Some(&"docx.show-borders-and-shading"));
        assert!(named, "T9: {menu} names the command");
    }
    // The same state from two entries.
    let mut s = base();
    select(&mut s, 1, (0, 0), (1, 1));
    let read = |s: &mut Scenario| panel(s, |p| (p.scope, p.setting, p.edges, p.style, p.width, p.color, p.shading));
    open_panel(&mut s);
    let a = read(&mut s);
    let popup = s.with(|e, _| e.doc_body_popup_entries());
    let Some(MenuEntry::Item(item)) = popup.first() else { panic!("a line") };
    let handler = item.handler.clone().expect("a handler");
    s.update(|e, w, cx| handler(e, w, cx));
    assert_eq!(read(&mut s), a, "T9: the right-click menu's panel is the menu's");
}

/// T10: a second opening (from another entry) keeps one panel and reads the selection again.
fn t10_open_twice() {
    let mut s = base();
    caret_in(&mut s, 2, 1, 1);
    open_panel(&mut s);
    assert!(panel(&mut s, |p| matches!(p.edges[TOP], Edge::On(_))), "the Table Grid cell has its lines");
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    assert!(panel(&mut s, |p| p.edges[TOP] == Edge::Off), "T10: read again: table A's cell has none");
    // The panel follows the selection by itself too.
    caret_in(&mut s, 2, 1, 1);
    assert!(panel(&mut s, |p| matches!(p.edges[TOP], Edge::On(_))), "T10: the panel follows the caret");
}

/// T11, T12 (R4, R5, R8, R11): selection 4 x scope 3 x setting 4 (なし, 囲む, すべて, 指定; 格子 needs Word's dialog, W1's note) on table A,
/// as Word wrote them. `none` and `custom` start from the table with all its lines (as the truth's script does).
fn t11_settings_by_scope() {
    let mut failures = Vec::new();
    for sel in ["cell", "block", "row", "table"] {
        for (scope_name, scope) in [("cell", Scope::Cell), ("table", Scope::Table), ("paragraph", Scope::Paragraph)] {
            for setting in ["none", "box", "all", "custom"] {
                let name = format!("{sel}-{scope_name}-{setting}");
                // Word's COM refused the left line of the paragraphs of a 2 x 2 selection (`.borders.tsv`'s note): its document is not the dialog's.
                if name == "block-paragraph-box" || name == "block-paragraph-custom" {
                    continue;
                }
                let mut s = base();
                if setting == "none" || setting == "custom" {
                    caret_in(&mut s, 1, 0, 0);
                    set(&mut s, Scope::Table, "all");
                }
                match sel {
                    "cell" => caret_in(&mut s, 1, 1, 1),
                    "block" => select(&mut s, 1, (0, 0), (1, 1)),
                    "row" => select(&mut s, 1, (1, 0), (1, 2)),
                    _ => select(&mut s, 1, (0, 0), (2, 2)),
                }
                set(&mut s, scope, setting);
                if let Err(e) = same_as_word(&mut s, &name, &[1]) {
                    failures.push(e);
                }
            }
        }
    }
    assert!(failures.is_empty(), "T11: {} of 46 differ from Word:\n{}", failures.len(), failures.join("\n"));
}

/// T13 (R6): the widths each line style takes are the ones Word takes (`widths.tsv`); a width a style does not take is not chosen.
fn t13_widths() {
    let word = std::fs::read_to_string(crate::shell::scenario::repo_root().join(format!("{DIR}/widths.tsv"))).expect("widths.tsv");
    // WdLineStyle 1 to 24 (the numbers of `widths.tsv`).
    use BorderStyle::*;
    let word_order = [
        Single, Dotted, DashSmallGap, Dashed, DotDash, DotDotDash, Double, Triple, ThinThickSmallGap, ThickThinSmallGap, ThinThickThinSmallGap, ThinThickMediumGap, ThickThinMediumGap,
        ThinThickThinMediumGap, ThinThickLargeGap, ThickThinLargeGap, ThinThickThinLargeGap, Wave, DoubleWave, DashDotStroked, ThreeDEmboss, ThreeDEngrave, Outset, Inset,
    ];
    let panel_styles: Vec<BorderStyle> = crate::borders_shading::styles().map(|(s, _)| s).collect();
    assert_eq!(panel_styles.len(), 24, "T13: 24 line styles");
    assert!(word_order.iter().all(|s| panel_styles.contains(s)), "T13: Word's 24 line styles");
    for (i, style) in word_order.iter().enumerate() {
        let taken: Vec<i64> = word
            .lines()
            .map(|l| l.trim_start_matches('\u{feff}').trim_end().split('\t').collect::<Vec<_>>())
            .filter(|f| f[0] == (i + 1).to_string() && f[2] == f[0] && f[3] == f[1])
            .map(|f| f[1].parse().unwrap())
            .collect();
        assert_eq!(crate::borders_shading::widths_of(*style), &taken[..], "T13: {style:?}");
    }
    let mut s = base();
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    s.update(|e, _, cx| e.choose_borders_style(BorderStyle::DashDotStroked, cx));
    assert_eq!(panel(&mut s, |p| p.width), 24, "T13: a style that takes 3 pt only moves the width to it");
    s.update(|e, _, cx| e.choose_borders_width(4, cx));
    assert_eq!(panel(&mut s, |p| p.width), 24, "T13: a width the style does not take is not chosen");
}

/// T14, T15, T17, T12 (the diagonals): colours, fills, the styled, merged, nested and long tables, as Word wrote them.
fn t14_t15_t17_more() {
    let mut failures = Vec::new();
    let one_top = |s: &mut Scenario, color: Option<Rgb>| {
        caret_in(s, 1, 1, 1);
        open_panel(s);
        s.update(|e, _, cx| {
            e.choose_borders_color(color, cx);
            e.choose_borders_setting(Setting::None, cx);
            e.toggle_borders_edge(TOP, cx);
        });
        apply(s);
    };
    let cases: Vec<(&str, &[usize], Box<dyn Fn(&mut Scenario)>)> = vec![
        ("color-auto", &[1], Box::new(move |s| one_top(s, None))),
        ("color-red", &[1], Box::new(move |s| one_top(s, Some(Rgb(0xFF0000))))),
        ("color-3366cc", &[1], Box::new(move |s| one_top(s, Some(Rgb(0x3366CC))))),
        // Word's accent 1 darker 25% (the square of the palette: kept as the theme colour, `w:themeColor="accent1" w:themeShade="BF"`).
        ("color-accent1-25", &[1], Box::new(|s| {
            caret_in(s, 1, 1, 1);
            open_panel(s);
            s.update(|e, _, cx| {
                e.choose_borders_theme_color(Rgb(0x0F4761), ibis_doc_model::FlowThemeColor::new("accent1", None::<&str>, Some("BF")), cx);
                e.choose_borders_setting(Setting::None, cx);
                e.toggle_borders_edge(TOP, cx);
            });
            apply(s);
        })),
        ("shade-cell", &[1], Box::new(|s| {
            caret_in(s, 1, 1, 1);
            open_panel(s);
            s.update(|e, _, cx| e.choose_borders_shading(Some(Rgb(0xFFF2CC)), cx));
            apply(s);
        })),
        ("shade-table", &[1], Box::new(|s| {
            caret_in(s, 1, 1, 1);
            open_panel(s);
            s.update(|e, _, cx| {
                e.choose_borders_scope(Scope::Table, cx);
                e.choose_borders_shading(Some(Rgb(0xFFF2CC)), cx);
            });
            apply(s);
        })),
        ("shade-paragraph", &[1], Box::new(|s| {
            let doc = s.document();
            let p = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
            s.update(|e, _, cx| e.set_caret(FlowPos::new(p, 0), false, cx));
            s.settle();
            open_panel(s);
            s.update(|e, _, cx| e.choose_borders_shading(Some(Rgb(0xFFF2CC)), cx));
            apply(s);
        })),
        ("shade-cell-removed", &[1], Box::new(|s| {
            caret_in(s, 1, 1, 1);
            open_panel(s);
            s.update(|e, _, cx| e.choose_borders_shading(Some(Rgb(0xFFF2CC)), cx));
            apply(s);
            s.update(|e, _, cx| e.choose_borders_shading(None, cx));
            apply(s);
        })),
        ("styled-none", &[2], Box::new(|s| {
            caret_in(s, 2, 1, 1);
            set(s, Scope::Table, "none");
        })),
        ("styled-box", &[2], Box::new(|s| {
            caret_in(s, 2, 1, 1);
            set(s, Scope::Table, "box");
        })),
        ("merged-box", &[3], Box::new(|s| {
            caret_in(s, 3, 0, 0);
            set(s, Scope::Cell, "box");
        })),
        ("nested-box", &[6], Box::new(|s| {
            caret_in(s, 6, 0, 0);
            set(s, Scope::Table, "box");
        })),
        ("long-box", &[4], Box::new(|s| {
            caret_in(s, 4, 20, 0);
            set(s, Scope::Table, "box");
        })),
        // 格子 (W1: pressed in Word's dialog): the whole table, the 2 x 2 block (cells), and with the line 2 1/4 pt.
        ("grid-table", &[1], Box::new(|s| {
            select(s, 1, (0, 0), (2, 2));
            set(s, Scope::Table, "grid");
        })),
        ("grid-block", &[1], Box::new(|s| {
            select(s, 1, (0, 0), (1, 1));
            set(s, Scope::Cell, "grid");
        })),
        ("grid-table-wide", &[1], Box::new(|s| {
            select(s, 1, (0, 0), (2, 2));
            set(s, Scope::Table, "grid-wide");
        })),
        ("diagonals", &[1], Box::new(|s| {
            caret_in(s, 1, 1, 1);
            open_panel(s);
            s.update(|e, _, cx| {
                e.toggle_borders_edge(DIAGONAL_DOWN, cx);
                e.toggle_borders_edge(DIAGONAL_UP, cx);
            });
            apply(s);
        })),
    ];
    for (name, tables, run) in cases {
        let mut s = base();
        run(&mut s);
        if let Err(e) = same_as_word(&mut s, name, tables) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "T14/T15/T17: {} differ from Word:\n{}", failures.len(), failures.join("\n"));
}

/// T16 (R9): the panel opens with the selection's borders: Word's documents read back (囲む of a cell, すべて of the table, the colours).
fn t16_reflects() {
    let open = |name: &str| {
        crate::shell::settings::set(crate::borders_shading::LIVE_UPDATE_KEY, "0"); // K0223
        let mut s = Scenario::open(&format!("{DIR}/{name}.docx"));
        s.size(1200., 900.);
        s
    };
    let mut s = open("cell-cell-box");
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    assert_eq!(panel(&mut s, |p| (p.scope, p.setting)), (Scope::Cell, Setting::Box), "T16: a boxed cell");
    drop(s);
    let mut s = open("table-table-all");
    select(&mut s, 1, (0, 0), (2, 2));
    open_panel(&mut s);
    assert_eq!(panel(&mut s, |p| (p.scope, p.setting)), (Scope::Table, Setting::All), "T16: the whole table selected is the table's");
    drop(s);
    let mut s = open("color-red");
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    assert_eq!(panel(&mut s, |p| (p.setting, p.color)), (Setting::Custom, Some(Rgb(0xFF0000))), "T16: a red top line");
    // まちまち: two cells whose top lines differ.
    drop(s);
    let mut s = open("color-red");
    select(&mut s, 1, (1, 0), (1, 1));
    open_panel(&mut s);
    assert_eq!(panel(&mut s, |p| p.edges[TOP]), Edge::Mixed, "T16: the top lines differ");
    assert_eq!(panel(&mut s, |p| p.edges[BOTTOM]), Edge::Off);
    let _ = (LEFT, RIGHT, DIAGONAL_UP);
}

/// T18 (R10): an Apply is one undo step; undo gives the document before, redo the one after.
fn t18_undo() {
    for (scope, setting) in [(Scope::Cell, "box"), (Scope::Table, "all"), (Scope::Paragraph, "box"), (Scope::Cell, "custom")] {
        let mut s = base();
        select(&mut s, 1, (0, 0), (1, 1));
        let before = s.document();
        let undo = s.with(|e, _| e.document.undo_len());
        set(&mut s, scope, setting);
        let after = s.document();
        assert_ne!(after, before, "T18: {scope:?} {setting}: changed");
        assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "T18: {scope:?} {setting}: one undo step");
        s.key("cmd-z");
        assert_eq!(s.document().body, before.body, "T18: {scope:?} {setting}: undone");
        s.key("cmd-shift-z");
        assert_eq!(s.document().body, after.body, "T18: {scope:?} {setting}: redone");
    }
}

/// T20 (R16): outside a table the panel is for the paragraphs, and the cell and table scopes are not taken.
fn t20_outside() {
    let mut s = base();
    let doc = s.document();
    let p = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p, 0), false, cx));
    s.settle();
    open_panel(&mut s);
    assert_eq!(panel(&mut s, |p| p.scope), Scope::Paragraph, "T20: the paragraph's");
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Table, cx));
    assert_eq!(panel(&mut s, |p| p.scope), Scope::Paragraph, "T20: no table to choose");
    s.update(|e, _, cx| e.choose_borders_setting(Setting::Box, cx));
    apply(&mut s);
    let doc = s.document();
    let first = doc.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None }).unwrap();
    assert!(first.borders.iter().all(Option::is_some), "T20: the paragraph is boxed");
    assert!(doc.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).all(|t| t.rows.iter().flat_map(|r| &r.cells).all(|c| c.own_borders.iter().all(Option::is_none))), "T20: no table changed");
}

/// Which sides of each cell of table `n` have a line as drawn (top, right, bottom, left) and its diagonals.
fn lines(doc: &FlowDocument, n: usize) -> Vec<Vec<([bool; 4], [bool; 2])>> {
    table(doc, n).rows.iter().map(|r| r.cells.iter().map(|c| (c.borders.map(|b| b.is_some()), c.diagonals.map(|b| b.is_some()))).collect()).collect()
}

/// T12 (R5): 指定, each edge alone: on changes that edge only (a 2 x 2 block of table A, cell scope; the diagonals of one cell), off
/// gives the table back as it was. The table scope has no diagonals, the paragraph scope no inside vertical line.
fn t12_custom_edges() {
    let o = ([false; 4], [false; 2]);
    let on = |sides: [usize; 2], k: usize| {
        let mut l = [false; 4];
        for s in sides.into_iter().take(k) {
            l[s] = true;
        }
        (l, [false; 2])
    };
    // The block (0,0)-(1,1) of the 3 x 3 table A: what each edge alone draws, rows 0 and 1, columns 0 to 2.
    let expected: [(usize, [[([bool; 4], [bool; 2]); 3]; 2]); 6] = [
        (TOP, [[on([TOP, 0], 1), on([TOP, 0], 1), o], [o, o, o]]),
        (BOTTOM, [[o, o, o], [on([BOTTOM, 0], 1), on([BOTTOM, 0], 1), o]]),
        (LEFT, [[on([LEFT, 0], 1), o, o], [on([LEFT, 0], 1), o, o]]),
        // (Word writes the shared edge on both cells: the cell beside the block has the line on its left.)
        (RIGHT, [[on([RIGHT, 0], 1), on([LEFT, 0], 1), o], [on([RIGHT, 0], 1), on([LEFT, 0], 1), o]]),
        (INSIDE_H, [[on([BOTTOM, 0], 1), on([BOTTOM, 0], 1), o], [on([TOP, 0], 1), on([TOP, 0], 1), o]]),
        (INSIDE_V, [[on([RIGHT, 0], 1), on([LEFT, 0], 1), o], [on([RIGHT, 0], 1), on([LEFT, 0], 1), o]]),
    ];
    for (edge, rows) in expected {
        let mut s = base();
        let before = lines(&s.document(), 1);
        select(&mut s, 1, (0, 0), (1, 1));
        open_panel(&mut s);
        s.update(|e, _, cx| {
            e.choose_borders_setting(Setting::None, cx);
            e.toggle_borders_edge(edge, cx);
        });
        apply(&mut s);
        let now = lines(&s.document(), 1);
        let mut want = before.clone();
        // The right edge also draws on the cell beside the block (row r, column 2) when the block's right is that cell's left.
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                want[r][c] = *cell;
            }
        }
        if edge == BOTTOM {
            // The block's bottom is row 2's top: written on both.
            want[2][0] = on([TOP, 0], 1);
            want[2][1] = on([TOP, 0], 1);
        }
        if edge == RIGHT || edge == INSIDE_V {
            // Column 1's right edge (the block's right) is column 2's left: Word writes it on both.
            if edge == RIGHT {
                for r in 0..2 {
                    want[r][0] = o;
                    want[r][1] = on([RIGHT, 0], 1);
                    want[r][2] = on([LEFT, 0], 1);
                }
            } else {
                for r in 0..2 {
                    want[r][0] = on([RIGHT, 0], 1);
                    want[r][1] = on([LEFT, 0], 1);
                    want[r][2] = o;
                }
            }
        }
        assert_eq!(now, want, "T12: edge {edge} alone");
        s.update(|e, _, cx| e.toggle_borders_edge(edge, cx));
        apply(&mut s);
        assert_eq!(lines(&s.document(), 1), before, "T12: edge {edge} off again: as before");
    }
    // The diagonals of one cell.
    let mut s = base();
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    for (k, edge) in [DIAGONAL_DOWN, DIAGONAL_UP].into_iter().enumerate() {
        s.update(|e, _, cx| e.toggle_borders_edge(edge, cx));
        apply(&mut s);
        let mut want = [false; 2];
        want[k] = true;
        if k == 1 {
            want[0] = true;
        }
        assert_eq!(lines(&s.document(), 1)[1][1].1, want, "T12: the diagonal {edge}");
    }
    // No diagonals for the table, no inside vertical line for paragraphs.
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Table, cx));
    let edges = panel(&mut s, |p| p.edges);
    s.update(|e, _, cx| e.toggle_borders_edge(DIAGONAL_DOWN, cx));
    assert_eq!(panel(&mut s, |p| p.edges), edges, "T12: the table scope has no diagonal");
    s.update(|e, _, cx| e.choose_borders_scope(Scope::Paragraph, cx));
    let edges = panel(&mut s, |p| p.edges);
    s.update(|e, _, cx| e.toggle_borders_edge(INSIDE_V, cx));
    assert_eq!(panel(&mut s, |p| p.edges), edges, "T12: the paragraph scope has no inside vertical line");
}

/// The tags of `word/document.xml` of a saved file.
/// T35 (the Mac's T7): テーブル デザイン's options (表スタイルのオプション) on table A, which has no style, are open, as Word's ribbon is there, and
/// what they write is what Word writes (`look-header-on`, `look-all-on` of `k0151_word_truth.ps1`: a `w:tblLook` and no `w:tblStyle`). The bands' items
/// are checked where the bands are on (their "no" flags off).
fn t35_options_without_a_style() {
    let tbl_pr = |xml: &str| -> String {
        let start = xml.find("<w:tblPr>").expect("the first table's tblPr");
        xml[start..start + xml[start..].find("</w:tblPr>").unwrap()].to_string()
    };
    let look_of = |pr: &str| -> String {
        let start = pr.find("<w:tblLook").expect("a tblLook");
        pr[start..start + pr[start..].find("/>").unwrap() + 2].to_string()
    };
    let options = ["table.header-row", "table.total-row", "table.first-column", "table.last-column", "table.banded-rows", "table.banded-columns"];
    for (name, ids) in [("look-header-on", &options[..1]), ("look-all-on", &options[..4])] {
        let mut s = base();
        caret_in(&mut s, 1, 2, 2);
        assert!(s.document().body.iter().find_map(|b| if let Block::Table(t) = b { Some(t.style.is_none()) } else { None }).unwrap(), "table A has no style");
        let state = |s: &mut Scenario| s.with(|e, _| options.iter().map(|id| { let mut m = e.menus(); let i = m.find_mut(id).unwrap_or_else(|| panic!("no {id}")); (i.disabled, i.checked) }).collect::<Vec<_>>());
        // Word's table A (w:tblLook 0000): nothing on but the bands.
        assert_eq!(state(&mut s), vec![(false, false), (false, false), (false, false), (false, false), (false, true), (false, true)], "open, the bands checked");
        for id in ids {
            s.menu(id);
        }
        let after = state(&mut s);
        assert!(ids.iter().all(|id| after[options.iter().position(|o| o == id).unwrap()] == (false, true)), "{name}: checked after: {after:?}");
        let saved = s.save_as(&format!("t35-{name}.docx"));
        let ours = tbl_pr(&document_xml(&saved));
        let word = tbl_pr(&document_xml(&crate::shell::scenario::repo_root().join(format!("{DIR}/{name}.docx"))));
        assert!(!ours.contains("tblStyle") && !word.contains("tblStyle"), "{name}: no style: {ours}");
        assert_eq!(look_of(&ours), look_of(&word), "{name}: the options as Word writes them");
    }
}

fn document_xml(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
    String::from_utf8(archive.read(&entry).unwrap()).unwrap()
}

/// T19 (R10): with the changes recorded, 囲む of table A is recorded as Word records it (`tracked-box`): a `w:tblPrChange` holding the
/// table's formatting before (no `w:tblBorders`); 却下 gives the table back.
fn t19_tracked() {
    let mut s = base();
    s.menu("docx.track.record");
    assert!(s.document().track_changes, "recording");
    caret_in(&mut s, 1, 1, 1);
    let before = lines(&s.document(), 1);
    set(&mut s, Scope::Table, "box");
    let doc = s.document();
    assert!(table(&doc, 1).format_revision.is_some(), "T19: recorded");
    let path = s.save_as("test-k0151-tracked.docx");
    let ours = document_xml(&path);
    let word = document_xml(&crate::shell::scenario::repo_root().join(format!("{DIR}/tracked-box.docx")));
    let change = |xml: &str| xml.split("<w:tblPrChange ").nth(1).map(|x| x.split("</w:tblPrChange>").next().unwrap().to_string());
    let (a, b) = (change(&ours).expect("T19: ours has a w:tblPrChange"), change(&word).expect("Word's has one"));
    assert_eq!(a.contains("tblBorders"), b.contains("tblBorders"), "T19: the formatting before has no borders, as Word's: ours {a} / Word {b}");
    assert!(ours.split("<w:tblPrChange ").next().unwrap().matches("<w:tblBorders>").count() >= 1, "T19: the borders after");
    s.menu("docx.track.reject-all");
    assert_eq!(lines(&s.document(), 1), before, "T19: rejected, as before");
}

/// T34 (R3): the line styles are one list: the panel's, the toolbar's cell borders list and the paragraph borders list are made from
/// `paragraph_decorations::BORDERS` (no other list of the styles in the screen's code).
fn t34_one_list() {
    let sources = [
        ("borders_shading.rs", include_str!("../borders_shading.rs")),
        ("cell_borders.rs", include_str!("../cell_borders.rs")),
        ("paragraph_decorations.rs", include_str!("../paragraph_decorations.rs")),
        ("toolbar.rs", include_str!("../toolbar.rs")),
    ];
    for (name, text) in sources {
        let lists = text.matches("BorderStyle::ThinThickSmallGap").count();
        let allowed = usize::from(name == "paragraph_decorations.rs");
        assert!(lists <= allowed, "T34: {name} names the line styles itself ({lists})");
    }
    assert!(include_str!("../cell_borders.rs").contains("paragraph_decorations::BORDERS"), "T34: the cell borders list");
    assert!(include_str!("../borders_shading.rs").contains("paragraph_decorations::BORDERS"), "T34: the panel");
}

/// T21 (R10, R12) & K0229: the panel open, the document edited: it shows the borders now (undo, another cell); Esc keeps the panel open
/// and gives focus back to the document (K0229 user decision 2026-12-11), and the top-right × closes it.
fn t21_lifecycle() {
    let mut s = base();
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    set(&mut s, Scope::Cell, "box");
    assert_eq!(panel(&mut s, |p| p.setting), Setting::Box, "T21: after the apply");
    s.key("cmd-z");
    s.with(|_, _| ());
    // (The panel reads the document again as it is drawn: a frame.)
    s.settle();
    s.update(|e, _, cx| {
        let _ = e.borders_shading_panel(cx);
    });
    assert_eq!(panel(&mut s, |p| p.edges[TOP]), Edge::Off, "T21: undone, the panel follows");
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.sidebar_open && e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T21/K0229: Esc keeps the panel open");
    assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "T21: the document has the focus");
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    crate::shell::scenario::button_probe::click(&mut s, crate::shell::chrome::PANEL_CLOSE_ID);
    s.settle();
    assert!(s.with(|e, _| !e.sidebar_open), "T21/K0229: top-right × closes the panel");
}

/// T22 (R11): what the panel made (T11's 4 settings x 3 scopes on a 2 x 2 block, a fill, the diagonals) saved and read again is the same.
fn t22_save_reopen() {
    for (scope, setting) in [(Scope::Cell, "box"), (Scope::Cell, "all"), (Scope::Cell, "custom"), (Scope::Table, "box"), (Scope::Table, "all"), (Scope::Table, "custom"), (Scope::Paragraph, "box"), (Scope::Paragraph, "all")] {
        let mut s = base();
        select(&mut s, 1, (0, 0), (1, 1));
        set(&mut s, scope, setting);
        let before = look(&s.document(), 1);
        s.save_as("test-k0151-t22.docx");
        s.reload_saved();
        assert_eq!(look(&s.document(), 1), before, "T22: {scope:?} {setting}");
    }
}

/// T27 (R12): "その他の色…" of the panel's colour opens the colour picker (the one of every palette) as a child of the panel: OK puts its
/// colour in the panel, which stays open; Esc closes the picker only and changes nothing.
fn t27_more_colours() {
    let mut s = base();
    caret_in(&mut s, 1, 1, 1);
    open_panel(&mut s);
    let pick = s.with(|e, _| match e.borders_palettes().0.first() {
        Some(MenuEntry::Palette(p)) => p.pick.clone().expect("T27: the palette has その他の色 (a pick)"),
        _ => panic!("T27: a palette"),
    });
    let opened = pick.clone();
    s.update(move |e, w, cx| e.open_color_picker_dialog(Rgb(0x336699), opened, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.picker_color().is_some()), "T27: the picker is open");
    // (The panel is a pane of the sidebar: its child is the dialog over it, the pane staying on screen behind it, as k0134's pane pairs.)
    assert!(s.with(|e, _| e.dialog.active && e.sidebar_open && e.right_pane.shown && e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T27: a child over the panel, which stays");
    s.update(|e, w, cx| e.commit_color_picker(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.picker_color().is_none()), "T27: OK closes the picker");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some()) && e.sidebar_open), "T27: the panel is still open");
    assert_eq!(panel(&mut s, |p| p.color), Some(Rgb(0x336699)), "T27: OK's colour is the panel's");
    s.update(move |e, w, cx| e.open_color_picker_dialog(Rgb(0xFF0000), pick, w, cx));
    s.settle();
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.picker_color().is_none()), "T27: Esc closes the picker");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T27: and only the picker");
    assert_eq!(panel(&mut s, |p| p.color), Some(Rgb(0x336699)), "T27: Esc changes nothing");
}

/// The panel's words (Japanese, as the scenarios show the UI).
fn panel_words() -> Vec<String> {
    let ids = [
        "docx.borders-shading.title", "docx.borders-shading.setting", "docx.borders-shading.box", "docx.borders-shading.all", "docx.borders-shading.grid",
        "docx.borders-shading.custom", "docx.borders-shading.edges", "docx.borders-shading.style", "docx.borders-shading.width", "docx.borders-shading.color",
        "docx.borders-shading.shading", "docx.borders-shading.apply-to", "docx.borders-shading.cell", "docx.borders-shading.table", "docx.borders-shading.paragraph",
    ];
    ids.iter().map(|id| crate::shell::i18n::text(id).to_string()).collect()
}

/// T28, T32 (R13, R14): the panel in a window of 1280 x 800 and a narrow one (600 x 800), light and dark, at the display scales 1 and 2:
/// none of its words is cut or overlaps another (`ui_text_findings_in`, the K0129 probe), and its title is drawn.
fn t28_t32_fits() {
    let words = panel_words();
    let candidates: String = words.concat() + "0123456789./ptPt";
    let mut bad = Vec::new();
    for scale in [1.0f32, 2.0] {
        for (w, h) in [(1280.0f32, 800.0f32), (600.0, 800.0)] {
            for dark in [false, true] {
                crate::shell::scenario::with_window_scale(scale, || {
                    crate::shell::settings::set(crate::borders_shading::LIVE_UPDATE_KEY, "0"); // K0223
                    let mut s = Scenario::open(&format!("{DIR}/k0151-base.docx"));
                    s.size(w, h);
                    let look = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
                    s.with_app(|app| crate::shell::palette::follow(look, None, app));
                    caret_in(&mut s, 1, 1, 1);
                    crate::shell::scenario::forget_drawn_texts();
                    open_panel(&mut s);
                    s.update(|_, _, cx| cx.notify());
                    s.settle();
                    let drawn = crate::shell::scenario::drawn_texts();
                    if !drawn.iter().any(|t| t.contains(&words[0])) {
                        bad.push(format!("scale {scale} {w}x{h} dark {dark}: the title is not drawn"));
                    }
                    for f in s.ui_text_findings_in(&candidates, false) {
                        if matches!(f.kind, "cut" | "overlap") && words.iter().any(|x| f.text.contains(x.as_str())) {
                            bad.push(format!("scale {scale} {w}x{h} dark {dark}: {} {:?} {:.1} px", f.kind, f.text, f.px));
                        }
                    }
                });
            }
        }
    }
    assert!(bad.is_empty(), "T28/T32:\n{}", bad.join("\n"));
}

/// T33 (R15): the command's id is commandNamingRule's (`docx.` and kebab-case words), every language has the panel's words and the
/// command's, none of them says "Word".
fn t33_names() {
    assert!(COMMAND.starts_with("docx.") && COMMAND[5..].split('-').all(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase())), "T33: {COMMAND}");
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let ids = ["docx.show-borders-and-shading", "docx.borders-shading.title", "docx.borders-shading.grid", "docx.borders-shading.no-color", "docx.borders-shading.apply-to"];
    let mut missing = Vec::new();
    for dir in std::fs::read_dir(&base).unwrap().flatten().filter(|d| d.path().is_dir()) {
        let docx = std::fs::read_to_string(dir.path().join("docx.tsv")).unwrap_or_default();
        let shell = std::fs::read_to_string(dir.path().join("shell.tsv")).unwrap_or_default();
        for id in ids {
            match docx.lines().find(|l| l.split('\t').next() == Some(id)) {
                None => missing.push(format!("{}: {id}", dir.file_name().to_string_lossy())),
                Some(l) => assert!(!l.contains("Word"), "T33: {l}"),
            }
        }
        if !shell.lines().any(|l| l.starts_with("sidebar.borders-shading\t")) {
            missing.push(format!("{}: sidebar.borders-shading", dir.file_name().to_string_lossy()));
        }
    }
    assert!(missing.is_empty(), "T33: missing {missing:?}");
}

/// The middle of a cell's first line of table `n`, in window pixels.
fn cell_point(s: &mut Scenario, n: usize, r: usize, c: usize) -> (f32, f32) {
    let doc = s.document();
    let id = cell_paragraph(&doc, n, r, c);
    s.with(|e, _| {
        let lines = e.flow_lines_arc();
        let (page, x, top, height) = e.caret_box(&lines, FlowPos::new(id, 0)).expect("the cell is laid out");
        let (origin, k) = e.page_origin_pane(page, false).expect("the page is laid out");
        (f32::from(origin.x) + x * k + 2.0, f32::from(origin.y) + (top + height / 2.0) * k)
    })
}

/// The panel's control whose probe key names `id` and ends with `index` (a segment's item, an edge's button), or the one named `id`.
fn control(id: &str, index: Option<usize>) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    use crate::shell::scenario::button_probe as buttons;
    let all = buttons::all();
    let key = all.iter().find(|k| match index {
        Some(i) => k.contains(&format!("\"{id}\"")) && k.trim_end_matches(')').ends_with(&format!(", {i}")),
        None => k.as_str() == id,
    });
    let key = key.unwrap_or_else(|| panic!("T29: {id} {index:?} is not drawn: {all:?}"));
    buttons::bounds(key).expect("bounds")
}

/// T29 (R13): a phone's width (390) and fingers. A long press on a cell opens the menu with 線種と網かけ at its top; the panel fits the
/// screen, its controls are a finger's height, and three of T11's cases made by taps are what Word writes.
fn t29_phone_touch() {
    let mut failures = Vec::new();
    for (name, sel, scope, setting) in [("cell-cell-box", "cell", 0usize, 1usize), ("table-table-all", "table", 1, 2), ("row-paragraph-box", "row", 2, 1)] {
        let _probe = crate::shell::scenario::button_probe::Probe::new();
        crate::shell::settings::set(crate::borders_shading::LIVE_UPDATE_KEY, "0"); // K0223: this one presses 適用
        let mut s = Scenario::open(&format!("{DIR}/k0151-base.docx"));
        s.size(390., 844.);
        s.fit_page_as_a_phone();
        let at = cell_point(&mut s, 1, 1, 1);
        s.finger_long_press(at, 800);
        s.settle();
        assert!(s.with(|e, _| e.link_popup.is_some()), "T29: the long press opens the menu");
        let popup = s.with(|e, _| e.doc_body_popup_entries());
        let first = popup.iter().find_map(|e| if let MenuEntry::Item(i) = e { Some(i.clone()) } else { None }).expect("a line");
        assert_eq!(first.id, COMMAND, "T29: the first line of the long press's menu");
        s.update(|e, _, cx| {
            e.link_popup = None;
            cx.notify();
        });
        match sel {
            "cell" => caret_in(&mut s, 1, 1, 1),
            "row" => select(&mut s, 1, (1, 0), (1, 2)),
            _ => select(&mut s, 1, (0, 0), (2, 2)),
        }
        let handler = first.handler.clone().expect("a handler");
        s.update(|e, w, cx| handler(e, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "T29: the panel is open");
        assert!(ibis_office_base::touch_mode::now(), "T29: the fingers' sizes");
        let finger = ibis_office_base::touch_mode::control_height(0.);
        for (id, index) in [("borders-scope", Some(scope)), ("borders-setting", Some(setting)), ("borders-shading-apply", None)] {
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let b = control(id, index);
            let (x, y) = (f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0));
            if f32::from(b.size.height) < finger - 0.5 {
                failures.push(format!("{name}: {id} is {:.1} px high (a finger's {finger})", f32::from(b.size.height)));
            }
            if !(0.0..390.0).contains(&x) || !(0.0..844.0).contains(&y) {
                failures.push(format!("{name}: {id} is off the screen at ({x:.0}, {y:.0})"));
                continue;
            }
            s.finger_tap((x, y));
            s.settle();
        }
        for f in s.ui_text_findings_in(&panel_words().concat(), false) {
            if matches!(f.kind, "cut" | "overlap") && panel_words().iter().any(|w| f.text.contains(w.as_str())) {
                failures.push(format!("{name}: {} {:?}", f.kind, f.text));
            }
        }
        if let Err(e) = same_as_word(&mut s, name, &[1]) {
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "T29:
{}", failures.join("
"));
}
