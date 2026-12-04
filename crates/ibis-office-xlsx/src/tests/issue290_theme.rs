// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #290: a new workbook has Microsoft 365's "Office" theme, and choosing another colour scheme changes the tables of the colour pickers
//! (文字の色・塗りつぶし), which are made from the workbook's theme colours.
use crate::ext::*;
use ibis_doc_model::Rgb;
use super::SheetSteps;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue290_v1_a_new_workbook_has_the_microsoft_365_colours", v1_new),
        ("xlsx::issue290_v2_a_colour_scheme_changes_the_colour_picker_tables", v2_switch),
        ("xlsx::issue290r_t5_checked_office_matches_the_pickers_colours", r_t5),
        ("xlsx::issue290r_t13_t21_t24_every_palette_shows_the_workbooks_theme", r_t13_t21),
        ("xlsx::issue290r_t26_t38_cell_follows_scheme_and_undoes", r_t26_t36_t38),
        ("xlsx::issue290r_t36_scheme_and_fill_round_trip", r_t36),
        ("xlsx::issue290r_t30_standard_colours_do_not_change", r_t30),
    ]
}

/// The pickers' theme rows (as `cell_color_menu` makes them) of the workbook's colours: row 0, accent 1 and the darkest tint of accent 1.
fn accent1_column(s: &mut crate::shell::scenario::Scenario) -> (Rgb, Rgb) {
    s.with(|e, _| {
        let colors = e.current_theme_palette_colors();
        (colors[4], ibis_formats::tinted(colors[4], -500_000))
    })
}

fn v1_new() {
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    let colors = s.with(|e, _| e.current_theme_palette_colors());
    assert_eq!(colors[4], Rgb(0x156082), "accent 1");
    assert_eq!(colors[3], Rgb(0x0E2841), "text 2");
    assert_eq!(colors[2], Rgb(0xE8E8E8), "background 2");
    assert_eq!(colors[9], Rgb(0x4EA72E), "accent 6");
}

fn v2_switch() {
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    let before = accent1_column(&mut s);
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("office_2013_2022", cx));
    let old = accent1_column(&mut s);
    assert_eq!(old.0, Rgb(0x4472C4));
    assert_ne!(old, before, "the picker's accent 1 column changed");
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("aspect", cx));
    assert_eq!(accent1_column(&mut s).0, Rgb(0xF0A22E));
    // The menu the toolbar shows is made from the same colours: it is made again for the new scheme, and the swatches' colours are the scheme's.
    let rows = s.with(|e, _| {
        let colors = e.current_theme_palette_colors();
        crate::shell::color_palette::theme_rows(&colors, &(std::rc::Rc::new(|_: &mut crate::shell::editor::BaseEditor, _: Option<Rgb>, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<crate::shell::editor::BaseEditor>| {}) as crate::shell::color_palette::PickColor), None).iter().map(|row| row.iter().map(|sw| sw.rgb).collect::<Vec<_>>()).collect::<Vec<_>>()
    });
    assert_eq!(rows[0][4], Rgb(0xF0A22E));
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("office", cx));
    assert_eq!(accent1_column(&mut s), before, "back to Office: the same table");
}

/// The scheme the list checks is the one whose colours the pickers show (GitHub issue #290, reopened): a new workbook checks "Office" and its accent 1 is 156082; after Office 2013 - 2022 the
/// list checks that one and the pickers show 4472C4; the check always agrees with the colours.
fn r_t5() {
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    assert!(s.with(|e, _| e.is_xlsx_theme_palette_active("office")));
    assert!(!s.with(|e, _| e.is_xlsx_theme_palette_active("office_2013_2022")));
    assert_eq!(s.with(|e, _| e.current_theme_palette_colors())[4], Rgb(0x156082));
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("office_2013_2022", cx));
    assert!(s.with(|e, _| e.is_xlsx_theme_palette_active("office_2013_2022")));
    assert!(!s.with(|e, _| e.is_xlsx_theme_palette_active("office")));
    assert_eq!(s.with(|e, _| e.current_theme_palette_colors())[4], Rgb(0x4472C4));
}

// ---- T13, T21, T24, T26, T30, T36, T38 ----

/// Every palette of the workbook's toolbar and menus that has theme rows: (where, its first row).
fn all_palettes(s: &mut crate::shell::scenario::Scenario) -> Vec<(String, Vec<Rgb>)> {
    use crate::shell::chrome::{MenuEntry, ToolItem};
    fn walk(entries: &[MenuEntry], at: &str, out: &mut Vec<(String, Vec<Rgb>)>) {
        for entry in entries {
            match entry {
                MenuEntry::Palette(p) if !p.theme.is_empty() => out.push((at.to_string(), p.theme[0].iter().map(|s| s.rgb).collect())),
                MenuEntry::Submenu(sub) => walk(&sub.items, &format!("{at}/{}", sub.id), out),
                _ => {}
            }
        }
    }
    s.with(|e, _| {
        let mut out = Vec::new();
        for item in e.toolbar_items() {
            match item {
                ToolItem::Button(b) => {
                    if let Some(menu) = &b.menu {
                        walk(menu, &format!("toolbar {}", b.id), &mut out);
                    }
                }
                ToolItem::Select { id, menu, .. } => walk(&menu, &format!("toolbar {id}"), &mut out),
                _ => {}
            }
        }
        for (id, items) in &e.menus().menus {
            walk(items, &format!("menu {id:?}"), &mut out);
        }
        out
    })
}

fn r_t13_t21() {
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("A1");
    let mut found = 0;
    for scheme in [None, Some("office_2013_2022"), Some("aspect"), Some("office")] {
        if let Some(id) = scheme {
            s.update(|e, _, cx| e.apply_xlsx_theme_palette(id, cx));
        }
        let theme = s.with(|e, _| e.current_theme_palette_colors().to_vec());
        let palettes = all_palettes(&mut s);
        assert!(palettes.len() >= 3, "the text colour, fill and border colour palettes at least: {}", palettes.len());
        for (at, row) in &palettes {
            assert_eq!(row, &theme, "{scheme:?}: {at} shows the workbook's theme");
        }
        found += palettes.len();
    }
    assert!(found >= 4 * 3);
}

fn r_fill_square(s: &mut crate::shell::scenario::Scenario, column: usize) -> crate::shell::color_palette::Swatch {
    use crate::shell::chrome::{MenuEntry, ToolItem};
    let menu = s.with(|e, _| e.toolbar_items().into_iter().find_map(|t| match t { ToolItem::Button(b) if b.id == "fill" => b.menu, _ => None })).expect("the fill menu");
    let palette = menu.iter().find_map(|m| match m { MenuEntry::Palette(p) => Some(p.clone()), _ => None }).expect("a palette");
    palette.theme[0][column].clone()
}

/// T26, T36, T38: a cell filled with accent 1 follows a scheme change and is the table's accent 1; the scheme and the fill are saved and undone together.
fn r_t26_t36_t38() {
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("A1");
    s.enter("x", "enter");
    s.click_cell("A1");
    let square = r_fill_square(&mut s, 4);
    s.update(|e, w, cx| (square.item.handler.clone().unwrap())(e, w, cx));
    let style = |s: &mut crate::shell::scenario::Scenario| s.with(|e, _| {
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).unwrap();
        sheet.styles[sheet.cell(0, 0).or_else(|| sheet.cell(1, 1)).expect("a cell").style as usize].clone()
    });
    let theme = |s: &mut crate::shell::scenario::Scenario| s.with(|e, _| e.current_theme_palette_colors().to_vec());
    let before = (theme(&mut s), style(&mut s).fill);
    assert_eq!(before.1, Some(before.0[4]), "the fill is the theme's accent 1");
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("aspect", cx));
    let after = (theme(&mut s), style(&mut s).fill);
    assert_ne!(after.0, before.0);
    assert_eq!(after.1, Some(after.0[4]), "after the switch the cell and the table's accent 1 are the same colour");
    assert_eq!(r_fill_square(&mut s, 4).rgb, after.0[4]);
    // T38: undo and redo.
    s.key("cmd-z");
    assert_eq!((theme(&mut s), style(&mut s).fill), before, "undo: the theme and the cell's fill come back together");
    assert!(s.with(|e, _| e.is_xlsx_theme_palette_active("office")));
    s.key("cmd-shift-z");
    assert_eq!((theme(&mut s), style(&mut s).fill), after, "redo: they go on together");
}

/// T36: a workbook with a scheme chosen and a cell filled with accent 1, saved and opened again: the scheme, the list's check and the fill are the same.
fn r_t36() {
    let mut s = crate::shell::scenario::Scenario::open("test/editing/xlsx-sales.xlsx");
    s.click_cell("A1");
    s.enter("x", "enter");
    s.click_cell("A1");
    let square = r_fill_square(&mut s, 4);
    s.update(|e, w, cx| (square.item.handler.clone().unwrap())(e, w, cx));
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("aspect", cx));
    let fill = |s: &mut crate::shell::scenario::Scenario| s.with(|e, _| {
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).unwrap();
        sheet.styles[sheet.cell(0, 0).or_else(|| sheet.cell(1, 1)).expect("A1").style as usize].fill
    });
    let theme = |s: &mut crate::shell::scenario::Scenario| s.with(|e, _| e.current_theme_palette_colors().to_vec());
    let before = (theme(&mut s), fill(&mut s));
    assert_eq!(before.1, Some(before.0[4]), "the fill follows the scheme before saving");
    let path = s.save_as("issue290r-aspect.xlsx");
    drop(s);
    let mut opened = crate::shell::scenario::Scenario::open(path.to_str().unwrap());
    assert_eq!(theme(&mut opened), before.0, "the scheme is saved");
    assert!(opened.with(|e, _| e.is_xlsx_theme_palette_active("aspect")), "and the list checks it");
    assert_eq!(fill(&mut opened), before.1, "and the cell's fill is the same");
}

fn r_t30() {
    use crate::shell::chrome::{MenuEntry, ToolItem};
    let standard = |s: &mut crate::shell::scenario::Scenario| -> Vec<Vec<Rgb>> {
        s.with(|e, _| e.toolbar_items().into_iter().filter_map(|t| match t { ToolItem::Button(b) => b.menu, _ => None }).flat_map(|m| m.into_iter().filter_map(|x| match x { MenuEntry::Palette(p) => Some(p.standard.iter().map(|s| s.rgb).collect()), _ => None })).collect())
    };
    let mut s = crate::shell::scenario::Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("A1");
    let before = standard(&mut s);
    assert!(!before.is_empty());
    s.update(|e, _, cx| e.apply_xlsx_theme_palette("aspect", cx));
    assert_eq!(standard(&mut s), before);
}
