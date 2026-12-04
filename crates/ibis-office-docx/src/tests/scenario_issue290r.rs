// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #290 (reopened, 0.8.10): the colour pickers' tables of a document are made from the document's theme colours, at every entrance, and follow a colour scheme chosen on the
//! design tab. Test design: `tasks/doc/test-design/issue-290-reopen.md` (T8 to T12, T17, T20, T23, T25). The expected colours of "Office 2013 - 2022" and of Microsoft 365's "Office"
//! are the two schemes' own (read from Office's files: `tasks/doc/requests/2026-11-24-290-office-colour-scheme-result.md`); the values of the other schemes are not asserted here (T28 waits for the data's source).
use ibis_doc_model::Rgb;

use crate::ext::*;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::shell::scenario::Scenario;
use super::scenarios::DocSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue290r_t8_text_colour_table_is_the_documents_theme", t8),
        ("docx::issue290r_t10_t11_cell_and_paragraph_tables", t10_t11),
        ("docx::issue290r_t20_t23_every_table_follows_the_scheme", t20_t23),
        ("docx::issue290r_t17_picked_accent1_is_the_current_scheme_colour", t17),
        ("docx::issue290r_t25_text_and_table_agree_after_switch", t25),
        ("docx::issue290r_t9_t12_every_entrance_shows_the_documents_theme", t9_t12),
        ("docx::issue290r_t18_every_square_picks_what_word_writes", t18),
        ("docx::issue290r_t30_standard_and_highlight_colours_do_not_change", t30),
        ("docx::issue290r_t31_t33_files_show_their_own_theme", t31_t33),
        ("docx::issue290r_t36_grayscale_round_trip", t36),
        ("docx::issue290r_t38_t39_undo_and_redo_the_switch", t38_t39),
    ]
}

const OFFICE_365: [u32; 10] = [0xFFFFFF, 0x000000, 0xE8E8E8, 0x0E2841, 0x156082, 0xE97132, 0x196B24, 0x0F9ED5, 0xA02B93, 0x4EA72E];
const OFFICE_2013: [u32; 10] = [0xFFFFFF, 0x000000, 0xE7E6E6, 0x44546A, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47];

/// The first theme row of every palette in the entries (a palette may be in a submenu).
fn first_rows(entries: &[MenuEntry]) -> Vec<Vec<Rgb>> {
    let mut rows = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Palette(p) => rows.push(p.theme[0].iter().map(|s| s.rgb).collect()),
            MenuEntry::Submenu(sub) => rows.extend(first_rows(&sub.items)),
            _ => {}
        }
    }
    rows
}

fn first_row(entries: &[MenuEntry]) -> Vec<Rgb> {
    first_rows(entries).into_iter().next().expect("a palette")
}

/// A new document, as the menu makes it.
fn new_doc() -> Scenario {
    // A fresh install: no design set as the default (another scenario may have saved one in this process's settings).
    for key in ["docx.default.theme-colors", "docx.default.theme-fonts", "docx.default.style-set", "docx.default.theme-effects", "docx.default.paragraph-spacing"] {
        crate::shell::settings::remove(key);
    }
    let mut s = Scenario::start_view();
    s.menu("file.new.document");
    s
}

fn text_colour_table(s: &mut Scenario) -> Vec<Rgb> {
    let menu = s.with(|e, _| e.toolbar_items().into_iter().find_map(|t| match t { ToolItem::Button(b) if b.id == "text-color" => b.menu, _ => None })).expect("the text colour menu");
    first_row(&menu)
}

/// The tables of the other entrances that can be made without a selection: a cell's border colour and a paragraph's shading and border colour.
fn other_tables(s: &mut Scenario) -> Vec<(&'static str, Vec<Rgb>)> {
    s.with(|e, _| {
        let mut out: Vec<(&'static str, Vec<Rgb>)> = Vec::new();
        out.extend(first_rows(&crate::cell_borders::menu(e)).into_iter().map(|r| ("cell border", r)));
        out.extend(first_rows(&crate::paragraph_decorations::menu(e)).into_iter().map(|r| ("paragraph shading or border", r)));
        out
    })
}

fn ten(c: [u32; 10]) -> Vec<Rgb> {
    c.iter().map(|&v| Rgb(v)).collect()
}

fn t8() {
    let mut s = new_doc();
    assert_eq!(text_colour_table(&mut s), ten(OFFICE_365), "a new document: the table is Microsoft 365's Office colours, not the 2013 ones");
}

fn t10_t11() {
    let mut s = new_doc();
    for (name, row) in other_tables(&mut s) {
        assert_eq!(row, ten(OFFICE_365), "{name}");
    }
}

fn t20_t23() {
    let mut s = new_doc();
    s.update(|e, _, cx| e.apply_docx_theme_colors("office_2013_2022", cx));
    assert_eq!(text_colour_table(&mut s), ten(OFFICE_2013), "Office 2013 - 2022: the table changes at once");
    for (name, row) in other_tables(&mut s) {
        assert_eq!(row, ten(OFFICE_2013), "{name} (2013)");
    }
    s.update(|e, _, cx| e.apply_docx_theme_colors("grayscale", cx));
    let theme = s.with(|e, _| ibis_formats::workbook_theme_colors_from_slice(&e.presentation().theme_colors).to_vec());
    assert_ne!(theme, ten(OFFICE_2013), "the scheme changed");
    assert_eq!(text_colour_table(&mut s), theme, "Grayscale: the table is the document's theme");
    for (name, row) in other_tables(&mut s) {
        assert_eq!(row, theme, "{name} (grayscale)");
    }
    s.update(|e, _, cx| e.apply_docx_theme_colors("office", cx));
    assert_eq!(text_colour_table(&mut s), ten(OFFICE_365), "back to Office");
}

/// Type a word and select it.
pub(crate) fn typed_word(s: &mut Scenario) -> u32 {
    let (id, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(id, 0));
    s.type_text("hello");
    s.key("home");
    for _ in 0..5 {
        s.key("shift-right");
    }
    id
}

fn t17() {
    let mut s = new_doc();
    typed_word(&mut s);
    let accent1 = {
        let menu = s.with(|e, _| e.toolbar_items().into_iter().find_map(|t| match t { ToolItem::Button(b) if b.id == "text-color" => b.menu, _ => None })).unwrap();
        let p = menu.iter().find_map(|e| match e { MenuEntry::Palette(p) => Some(p.clone()), _ => None }).unwrap();
        p.theme[0][4].clone()
    };
    s.update(|e, w, cx| (accent1.item.handler.clone().unwrap())(e, w, cx));
    let fmt = s.with(|e, _| e.current_format()).expect("a format");
    assert_eq!(fmt.1.color, Rgb(0x156082), "accent 1 of the document's theme, not 4472C4");
    assert_eq!(fmt.0.theme_color.as_ref().map(|t| t.name.as_str()), Some("accent1"));
}

fn t25() {
    let mut s = new_doc();
    typed_word(&mut s);
    let accent1 = {
        let menu = s.with(|e, _| e.toolbar_items().into_iter().find_map(|t| match t { ToolItem::Button(b) if b.id == "text-color" => b.menu, _ => None })).unwrap();
        let p = menu.iter().find_map(|e| match e { MenuEntry::Palette(p) => Some(p.clone()), _ => None }).unwrap();
        p.theme[0][4].clone()
    };
    s.update(|e, w, cx| (accent1.item.handler.clone().unwrap())(e, w, cx));
    s.update(|e, _, cx| e.apply_docx_theme_colors("grayscale", cx));
    let table = text_colour_table(&mut s);
    let fmt = s.with(|e, _| e.current_format()).expect("a format");
    assert_eq!(fmt.1.color, table[4], "the text and the table's accent 1 are the same colour after the switch");
}

// ---- every entrance, at run time (T9, T12) ----

/// Every palette of the document's toolbar and menus that has theme rows: (where, its first row).
fn all_palettes(s: &mut Scenario) -> Vec<(String, Vec<Rgb>)> {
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

fn the_theme(s: &mut Scenario) -> Vec<Rgb> {
    s.with(|e, _| ibis_formats::document_theme_colors(&e.presentation().theme_colors).to_vec())
}

/// All the palettes show the document's theme, in the schemes Office, Office 2013 - 2022, Grayscale and back, in four situations: the caret in text, in a table cell, a picture selected, a shape selected.
fn t9_t12() {
    let mut found_in_total = 0;
    for situation in ["text", "table", "picture", "shape"] {
        let mut s = match situation {
            "text" => {
                let mut s = new_doc();
                typed_word(&mut s);
                s
            }
            "table" => {
                let mut s = new_doc();
                s.update(|e, _, cx| e.insert_table(2, 2, cx));
                s.type_text("a");
                s
            }
            "picture" => {
                let mut s = Scenario::open("test/editing/docx-report.docx");
                let data: Vec<u8> = s.with(|e, _| e.presentation().media.iter().find(|m| m.format == ibis_doc_model::MediaFormat::Png).map(|m| m.data.to_vec())).expect("a PNG");
                let (id, _) = s.paragraph(0);
                s.click_text(ibis_doc_model::FlowPos::new(id, 0));
                s.update(|e, _, cx| e.doc_insert_picture(data.clone(), ibis_doc_model::MediaFormat::Png, cx));
                s
            }
            _ => {
                let mut s = Scenario::open("test/editing/docx-report.docx");
                let (id, _) = s.paragraph(0);
                s.click_text(ibis_doc_model::FlowPos::new(id, 0));
                s.menu("shape.rightArrow");
                s
            }
        };
        for scheme in [None, Some("office_2013_2022"), Some("grayscale"), Some("office")] {
            if let Some(id) = scheme {
                s.update(|e, _, cx| e.apply_docx_theme_colors(id, cx));
            }
            let theme = the_theme(&mut s);
            let palettes = all_palettes(&mut s);
            assert!(!palettes.is_empty(), "{situation}: some palette with a theme");
            for (at, row) in &palettes {
                assert_eq!(row, &theme, "{situation} {scheme:?}: {at} shows the document's theme");
            }
            found_in_total += palettes.len();
        }
    }
    assert!(found_in_total >= 4 * 4 * 3, "{found_in_total} palettes in all");
}

// ---- Word's own values (T18) ----

const WORD_TABLE: &str = include_str!("issue290_word_table.tsv");

fn text_colour_square(s: &mut Scenario, row: usize, column: usize) -> crate::shell::color_palette::Swatch {
    let menu = s.with(|e, _| e.toolbar_items().into_iter().find_map(|t| match t { ToolItem::Button(b) if b.id == "text-color" => b.menu, _ => None })).unwrap();
    let p = menu.iter().find_map(|e| match e { MenuEntry::Palette(p) => Some(p.clone()), _ => None }).unwrap();
    p.theme[row][column].clone()
}

fn t18() {
    let mut s = new_doc();
    typed_word(&mut s);
    let columns = ["background1", "text1", "background2", "text2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];
    let mut checked = 0;
    for line in WORD_TABLE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let (column, row, val, name, tint, shade) = (columns.iter().position(|c| *c == f[0]).expect("a column"), f[1].parse::<usize>().unwrap(), u32::from_str_radix(f[3], 16).unwrap(), f[4], f[5], f[6]);
        let square = text_colour_square(&mut s, row, column);
        s.update(|e, w, cx| (square.item.handler.clone().unwrap())(e, w, cx));
        let (f2, st) = s.with(|e, _| e.current_format()).expect("a format");
        let what = format!("{} row {row} (Word: {val:06X} {name} tint {tint} shade {shade})", f[0]);
        let tc = f2.theme_color.as_ref().unwrap_or_else(|| panic!("{what}: no theme reference"));
        assert_eq!((tc.name.as_str(), tc.tint.as_deref().unwrap_or(""), tc.shade.as_deref().unwrap_or("")), (name, tint, shade), "{what}: the reference");
        // Word's own HLS arithmetic rounds a channel one step either way in some squares (its integer steps are not known); the reference (themeColor, themeTint, themeShade) is exact.
        let near = |a: u32, b: u32| (0..3).all(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255) <= 1);
        assert!(near(st.color.0, val), "{what}: the colour is {:06X}", st.color.0);
        checked += 1;
    }
    assert_eq!(checked, 60, "every square of the table");
}

// ---- standard and highlight colours (T30) ----

fn standard_colours(s: &mut Scenario) -> Vec<Vec<Rgb>> {
    let mut out = Vec::new();
    s.with(|e, _| {
        for item in e.toolbar_items() {
            if let ToolItem::Button(b) = item {
                if let Some(menu) = &b.menu {
                    for entry in menu {
                        if let MenuEntry::Palette(p) = entry {
                            out.push(p.standard.iter().map(|s| s.rgb).collect());
                        }
                    }
                }
            }
        }
    });
    out
}

fn t30() {
    let mut s = new_doc();
    typed_word(&mut s);
    let before = standard_colours(&mut s);
    assert!(before.len() >= 2, "the text colour and the highlight palettes");
    s.update(|e, _, cx| e.apply_docx_theme_colors("grayscale", cx));
    assert_eq!(standard_colours(&mut s), before, "the standard colours and the highlight colours do not follow the scheme");
}

// ---- files, round trip, undo (T31 to T33, T36, T38, T39) ----

fn first_run(s: &mut Scenario) -> ibis_doc_model::FlowRun {
    s.with(|e, _| e.presentation().flow.as_ref().and_then(|f| f.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { p.runs.first().cloned() } else { None }))).expect("a run")
}

fn t31_t33() {
    for (scheme, expect_preset, expect_row) in [("office", Some("office"), OFFICE_365), ("office_2013_2022", Some("office_2013_2022"), OFFICE_2013)] {
        let mut s = new_doc();
        typed_word(&mut s);
        s.update(|e, _, cx| e.apply_docx_theme_colors(scheme, cx));
        let path = s.save_as(&format!("issue290r-{scheme}.docx"));
        drop(s);
        let mut opened = Scenario::open(path.to_str().unwrap());
        assert_eq!(text_colour_table(&mut opened), ten(expect_row), "{scheme}: a saved file shows its own theme");
        assert_eq!(opened.with(|e, _| e.current_docx_theme_colors_preset()), expect_preset, "{scheme}: and the list checks it");
    }
    // A scheme of its own colours: no item of the list is checked, and the table is the file's.
    let mut s = new_doc();
    typed_word(&mut s);
    let custom: Vec<(String, Rgb)> = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6"].iter().enumerate().map(|(i, n)| (n.to_string(), Rgb(0x102030 + (i as u32) * 0x010101))).collect();
    s.update(|e, _, cx| {
        let fonts = e.presentation().theme_fonts.clone();
        let _ = e.document.execute(vec![ibis_doc_model::Command::SetTheme { colors: custom.clone(), fonts }]);
        cx.notify();
    });
    let path = s.save_as("issue290r-custom.docx");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    let theme = the_theme(&mut opened);
    assert_eq!(text_colour_table(&mut opened), theme);
    assert_eq!(theme[4], Rgb(0x102030 + 4 * 0x010101), "accent 1 is the file's");
    assert_eq!(opened.with(|e, _| e.current_docx_theme_colors_preset()), None, "no item of the list is checked");
}

fn t36() {
    let mut s = new_doc();
    typed_word(&mut s);
    let square = text_colour_square(&mut s, 3, 4);
    s.update(|e, w, cx| (square.item.handler.clone().unwrap())(e, w, cx));
    s.update(|e, _, cx| e.apply_docx_theme_colors("grayscale", cx));
    let (theme, fmt, table) = (the_theme(&mut s), s.with(|e, _| e.current_format()).unwrap(), text_colour_table(&mut s));
    let path = s.save_as("issue290r-grayscale.docx");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    assert_eq!(the_theme(&mut opened), theme, "the scheme is saved");
    assert_eq!(text_colour_table(&mut opened), table, "and the table is the same");
    let run = first_run(&mut opened);
    assert_eq!(run.style.color, fmt.1.color, "the text colour");
    assert_eq!(run.format.theme_color, fmt.0.theme_color, "and its theme reference (themeColor, themeTint)");
}

fn t38_t39() {
    let mut s = new_doc();
    typed_word(&mut s);
    let square = text_colour_square(&mut s, 0, 4);
    s.update(|e, w, cx| (square.item.handler.clone().unwrap())(e, w, cx));
    let state = |s: &mut Scenario| (the_theme(s), text_colour_table(s), s.with(|e, _| e.current_format()).unwrap().1.color);
    let before = state(&mut s);
    s.update(|e, _, cx| e.apply_docx_theme_colors("grayscale", cx));
    let after = state(&mut s);
    assert_ne!(after.0, before.0);
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(state(&mut s), before, "undo: the theme, the table and the text come back together");
    assert_eq!(s.with(|e, _| e.current_docx_theme_colors_preset()), Some("office"));
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    assert_eq!(state(&mut s), after, "redo: they go on together");
    // T39: saved after an undo, the file has the scheme as it was.
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    let path = s.save_as("issue290r-undone.docx");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    assert_eq!(the_theme(&mut opened), before.0, "saved after an undo");
}
